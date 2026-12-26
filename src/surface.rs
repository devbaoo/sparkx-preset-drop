//! A surface seam is local to one closed branch. Its pull direction does not
//! flatten the visible cut: it only defines the projection for a height field.
use super::*;
use glam::Vec2;

#[derive(Clone, Debug)]
pub struct SurfaceSeam {
    pub spec: CutSpec,
    /// Cyclic, ordered world-space surface knots. Do not repeat the first knot.
    pub points: Vec<Vec3>,
}

fn seam(label: &str, points: Vec<Vec3>, normal: Vec3) -> SurfaceSeam {
    let p = SplitParams::default();
    let origin = points.iter().sum::<Vec3>() / points.len() as f32;
    SurfaceSeam {
        spec: CutSpec {
            id: 0,
            label: label.to_owned(),
            origin,
            normal,
            radius_mm: None,
            joint: JointKind::KeyedPeg,
            radial_clear: p.radial_clear,
            axial_clear: p.axial_clear,
            chamfer: p.chamfer,
            min_wall: p.min_wall,
        },
        points,
    }
}

fn check_points(points: &[Vec3]) -> Result<(), String> {
    if !(4..=128).contains(&points.len()) || !points.iter().all(|p| p.is_finite()) {
        return Err("A closed seam needs 4–128 finite points".into());
    }
    Ok(())
}

/// Use PCA only to initialize the joint direction. All original heights survive.
pub fn surface_seam_from_points(
    parts: &[PartMesh],
    points: &[Vec3],
) -> Result<SurfaceSeam, String> {
    let [source] = parts else {
        return Err("Select one connected body".into());
    };
    check_points(points)?;
    let (c, ev, axes) = stroke_pca(points);
    let (lo, hi) = source.mesh.bbox().ok_or("Empty body")?;
    if ev[1] < 1e-4 {
        return Err("Trace around the joint, not along a line".into());
    }
    let mut n = axes[0];
    if n.dot(c - (lo + hi) * 0.5) < 0. {
        n = -n;
    }
    let s = seam("Manual seam", points.to_vec(), n);
    Field::fit(&s)?;
    Ok(s)
}

// A quadratic trend keeps large-scale bends smooth. Interpolating its residual
// separately lets a dragged knot change the boundary locally without flattening
// all other knots. Coordinates are normalized for tiny and large models alike.
struct Field {
    origin: Vec3,
    n: Vec3,
    u: Vec3,
    v: Vec3,
    scale: f32,
    limit: f32,
    coeff: [f32; 6],
    offsets: Vec<(Vec2, f32)>,
}
fn terms(p: Vec2) -> [f32; 6] {
    [1., p.x, p.y, p.x * p.y, p.x * p.x, p.y * p.y]
}
impl Field {
    fn xy(&self, d: Vec3) -> Vec2 {
        Vec2::new(d.dot(self.u), d.dot(self.v)) / self.scale
    }
    fn base(&self, p: Vec2) -> f32 {
        self.coeff
            .into_iter()
            .zip(terms(p))
            .map(|(a, b)| a * b)
            .sum()
    }
    fn fit(s: &SurfaceSeam) -> Result<Self, String> {
        check_points(&s.points)?;
        let n = s
            .spec
            .normal
            .try_normalize()
            .ok_or("Invalid insertion axis")?;
        let origin = s.points.iter().sum::<Vec3>() / s.points.len() as f32;
        let scale = s
            .points
            .iter()
            .map(|p| p.distance(origin))
            .fold(0., f32::max);
        if !scale.is_finite() || scale < 1. || !s.spec.origin.is_finite() {
            return Err("Invalid seam bounds".into());
        }
        let [u, v, _] = plane_basis(n);
        let mut f = Self {
            origin,
            n,
            u,
            v,
            scale,
            limit: 0.,
            coeff: [0.; 6],
            offsets: vec![],
        };
        let mut m = [[0f64; 7]; 6];
        for &p in &s.points {
            let d = p - origin;
            let q = f.xy(d);
            let z = d.dot(n);
            f.limit = f.limit.max(z.abs());
            if f.offsets.iter().any(|&(r, _)| q.distance(r) * scale < 0.04) {
                return Err("Duplicate or folded seam point".into());
            }
            f.offsets.push((q, z));
            let a = terms(q).map(f64::from);
            for i in 0..6 {
                for j in 0..6 {
                    m[i][j] += a[i] * a[j]
                }
                m[i][6] += a[i] * z as f64;
            }
        }
        let poly: Vec<_> = f.offsets.iter().map(|p| p.0.as_dvec2()).collect();
        let cross = |x: DVec2, y: DVec2, a: DVec2, b: DVec2| {
            (y - x).perp_dot(a - x) * (y - x).perp_dot(b - x) <= 0.
        };
        for (i, (a, b)) in edges(&poly).enumerate() {
            for (j, (c, d)) in edges(&poly).enumerate().skip(i + 2) {
                if i == 0 && j + 1 == poly.len() {
                    continue;
                }
                if a.min(b).cmple(c.max(d)).all()
                    && c.min(d).cmple(a.max(b)).all()
                    && cross(a, b, c, d)
                    && cross(c, d, a, b)
                {
                    return Err("Seam crosses itself; edit knots or change pull direction".into());
                }
            }
        }
        if loop_area(&poly) * f64::from(scale).powi(2) < 1. {
            return Err("Seam is degenerate".into());
        }
        // Ridge regularisation also covers four-point loops and circular sections.
        for (i, row) in m.iter_mut().enumerate() {
            row[i] += 1e-5;
        }
        for i in 0..6 {
            let divisor = m[i][i];
            for x in &mut m[i][i..] {
                *x /= divisor;
            }
            for j in 0..6 {
                if j == i {
                    continue;
                }
                let factor = m[j][i];
                for k in i..7 {
                    m[j][k] -= factor * m[i][k];
                }
            }
        }
        f.coeff = m.map(|row| row[6] as f32);
        for i in 0..f.offsets.len() {
            f.offsets[i].1 -= f.base(f.offsets[i].0)
        }
        f.limit += scale * 0.25;
        Ok(f)
    }
    fn signed(&self, p: Vec3) -> f32 {
        let d = p - self.origin;
        let z = d.dot(self.n);
        let q = self.xy(d);
        if q.length_squared() > 6.25 {
            return z;
        }
        let mut num = 0.;
        let mut den = 0.;
        for &(r, h) in &self.offsets {
            let w = 1. / q.distance_squared(r).max(1e-12);
            num += h * w;
            den += w;
        }
        let fade = (2.5 - q.length()).clamp(0., 1.);
        z - fade * (self.base(q) + num / den).clamp(-self.limit, self.limit)
    }
}

type Edge = (u32, u32);
fn edge(a: u32, b: u32) -> Edge {
    (a.min(b), a.max(b))
}
fn crossing(m: &Mesh, d: &[f32], (i, j): Edge) -> Vec3 {
    let (a, b) = (d[i as usize], d[j as usize]);
    m.v[i as usize].lerp(m.v[j as usize], a / (a - b))
}

/// Trace by source edge identity, not by quantized point position. A second
/// branch crossing the same implicit sheet has its own independent cycle.
fn rings(m: &Mesh, d: &[f32]) -> Result<Vec<Vec<Edge>>, String> {
    let mut next = HashMap::new();
    let mut starts = vec![];
    for &[a, b, c] in &m.t {
        let (i, j, k) = (d[a as usize] > 0., d[b as usize] > 0., d[c as usize] > 0.);
        if i == j && j == k {
            continue;
        }
        let (x, y, z, positive) = if i == j {
            (c, a, b, k)
        } else if i == k {
            (b, c, a, j)
        } else {
            (a, b, c, i)
        };
        let (s, e) = if positive {
            (edge(x, y), edge(x, z))
        } else {
            (edge(x, z), edge(x, y))
        };
        if next.insert(s, e).is_some() {
            return Err("Branched seam on non-manifold surface".into());
        }
        starts.push(s);
    }
    let mut out = vec![];
    for start in starts {
        if !next.contains_key(&start) {
            continue;
        }
        let mut current = start;
        let mut ring = vec![];
        loop {
            ring.push(current);
            current = next
                .remove(&current)
                .ok_or("Open seam; repair the source mesh")?;
            if current == start {
                break;
            }
        }
        out.push(ring);
    }
    Ok(out)
}
fn distances(m: &Mesh, f: impl Fn(Vec3) -> f32) -> Vec<f32> {
    m.v.iter()
        .map(|&p| {
            let v = f(p);
            if v.abs() < 0.00015 {
                0.00015
            } else {
                v
            }
        })
        .collect()
}

// Map handles to cumulative arc distance. Only one complete, monotonic trip
// around the rim is a loop; clicking a short open arc must not detach a limb.
fn follows_ring(points: &[Vec3], ring: &[Vec3]) -> bool {
    let mut distances = vec![];
    let mut total = 0.;
    for (&a, &b) in ring.iter().zip(ring.iter().cycle().skip(1)) {
        distances.push(total);
        total += a.distance(b);
    }
    if total < 1. {
        return false;
    }
    let mut at = vec![];
    for &p in points {
        let mut best = (f32::MAX, 0.);
        for (i, &a) in ring.iter().enumerate() {
            let d = ring[(i + 1) % ring.len()] - a;
            let t = ((p - a).dot(d) / d.length_squared().max(1e-14)).clamp(0., 1.);
            let error = (a + d * t).distance_squared(p);
            if error < best.0 {
                best = (error, distances[i] + d.length() * t);
            }
        }
        if best.0 > 0.35 * 0.35 {
            return false;
        }
        at.push(best.1 / total);
    }
    let mut winding = 0.;
    for (&a, &b) in at.iter().zip(at.iter().cycle().skip(1)) {
        let d = (b - a + 0.5).rem_euclid(1.) - 0.5;
        if d.abs() > 0.45 || d.abs() < 1e-6 || winding * d < 0. {
            return false;
        }
        winding += d;
    }
    (winding.abs() - 1.).abs() < 1e-4
}

fn resolve(m: &Mesh, s: &SurfaceSeam) -> Result<(Mesh, Mesh, Vec<u32>), String> {
    let f = Field::fit(s)?;
    let d = distances(m, |p| f.signed(p));
    let mut matches = vec![];
    for ring in rings(m, &d)? {
        let q: Vec<_> = ring.iter().map(|&e| crossing(m, &d, e)).collect();
        // No section may steal a handle. Require every click on the same rim.
        if follows_ring(&s.points, &q) {
            matches.push(ring);
        }
    }
    let [ring] = matches.as_slice() else {
        return Err(
            "Knots must follow a single separating loop. Adjust the path or pull direction".into(),
        );
    };
    // Vertex components across uncut edges identify the two sides even when a
    // bent limb crosses the sheet again far from the selected joint.
    let nv = m.v.len() as u32;
    let ids: HashMap<_, _> = ring
        .iter()
        .enumerate()
        .map(|(k, &e)| (e, nv + k as u32))
        .collect();
    let mut up: Vec<_> = (0..nv).collect();
    fn root(parent: &mut [u32], mut i: u32) -> u32 {
        while i != parent[i as usize] {
            parent[i as usize] = parent[parent[i as usize] as usize];
            i = parent[i as usize];
        }
        i
    }
    let opposite = |a: u32, b: u32| (d[a as usize] > 0.) != (d[b as usize] > 0.);
    for &t in &m.t {
        for k in 0..3 {
            let (a, b) = (t[k], t[(k + 1) % 3]);
            if opposite(a, b) && ids.contains_key(&edge(a, b)) {
                continue;
            }
            let r = root(&mut up, a);
            up[r as usize] = root(&mut up, b);
        }
    }
    let (a, b) = ring[0];
    let (a, b) = if d[a as usize] < 0. { (a, b) } else { (b, a) };
    let (a, b) = (root(&mut up, a), root(&mut up, b));
    if a == b {
        return Err("This seam does not separate the body".into());
    }
    for k in 0..nv {
        up[k as usize] = root(&mut up, k);
    }
    let mut left = Mesh {
        v: m.v.clone(),
        t: vec![],
    };
    left.v.extend(ring.iter().map(|&e| crossing(m, &d, e)));
    let mut right = Mesh {
        v: left.v.clone(),
        t: vec![],
    };
    for &t in &m.t {
        let side = t.map(|k| up[k as usize]);
        if side[0] == side[1] && side[1] == side[2] {
            if side[0] == a {
                left.t.push(t)
            } else if side[0] == b {
                right.t.push(t)
            } else {
                return Err("Select one connected solid".into());
            }
            continue;
        }
        let k = if side[0] == side[1] {
            2
        } else if side[0] == side[2] {
            1
        } else {
            0
        };
        let (i, j, l) = (t[k], t[(k + 1) % 3], t[(k + 2) % 3]);
        let x = *ids.get(&edge(i, j)).ok_or("Open seam")?;
        let y = *ids.get(&edge(i, l)).ok_or("Open seam")?;
        let (one, two) = if side[k] == a {
            (&mut left, &mut right)
        } else {
            (&mut right, &mut left)
        };
        one.t.push([i, x, y]);
        two.t.extend([[x, j, l], [x, l, y]]);
    }
    let rim = (nv..left.v.len() as u32).collect();
    Ok((left, right, rim))
}

fn proposal(
    m: &Mesh,
    label: &str,
    center: Vec3,
    n: Vec3,
    radius: f32,
    shape: impl Fn(Vec3) -> f32,
) -> Option<SurfaceSeam> {
    let distances = distances(m, shape);
    let ring = rings(m, &distances)
        .ok()?
        .into_iter()
        .filter_map(|r| {
            let q: Vec<_> = r.into_iter().map(|e| crossing(m, &distances, e)).collect();
            let mut lo = q[0];
            let mut hi = q[0];
            for &p in &q {
                lo = lo.min(p);
                hi = hi.max(p);
            }
            let span = (hi - lo).length();
            let score = center.distance((lo + hi) * 0.5);
            (span > radius * 1.3 && span < radius * 4.6 && score < radius).then_some((score, q))
        })
        .min_by(|a, b| a.0.total_cmp(&b.0))?
        .1;
    // Keep a sparse, ordered set of real surface points, not a projection or
    // straight chords through detail. Uniform arc distance avoids density bias.
    let mut lengths = Vec::with_capacity(ring.len());
    let mut length = 0.;
    for (&a, &b) in ring.iter().zip(ring.iter().cycle().skip(1)) {
        lengths.push(length);
        length += a.distance(b);
    }
    let mut points = vec![];
    for k in 0..24 {
        let target = length * k as f32 / 24.;
        let i = lengths.partition_point(|&d| d < target).min(ring.len() - 1);
        if points.last() != Some(&ring[i]) {
            points.push(ring[i]);
        }
    }
    let cut = seam(label, points, n);
    Field::fit(&cut).ok()?;
    Some(cut)
}

/// Upright figures only. Detect the crotch and armpits as merges in the section
/// tree. Unlike a widest/narrowest caliper, this cannot reward a glove or boot.
pub fn suggest_surface_seams(parts: &[PartMesh]) -> Vec<SurfaceSeam> {
    let [source] = parts else { return vec![] };
    let m = &source.mesh;
    let Some((lo, hi)) = m.bbox() else {
        return vec![];
    };
    if !character_sized(hi - lo) {
        return vec![];
    }
    let zs = z_profile(m);
    fn pair(s: &ZSlice) -> Option<[&Vec<DVec2>; 2]> {
        let other = s.others.iter().max_by(|a, b| a.0.total_cmp(&b.0))?;
        (s.major_islands >= 2 && other.0 > 0.50 * s.area).then_some([&s.lp, &other.1])
    }
    // Follow two persistent, similarly sized sections into a common pelvis.
    let Some(hip) = (2..zs.len() - 1).rev().find(|&i| {
        (0.22..0.53).contains(&zs[i].f)
            && (i - 2..=i).all(|j| pair(&zs[j]).is_some())
            && pair(&zs[i + 1]).is_none()
    }) else {
        return vec![];
    };
    let mut thighs = pair(&zs[hip]).unwrap();
    let mid = |l: &Vec<DVec2>| {
        let (a, b) = loop_bbox(l);
        ((a + b) * 0.5).as_vec2().extend(0.)
    };
    let between = mid(thighs[0]) - mid(thighs[1]);
    let axis = if between.x.abs() > between.y.abs() {
        0
    } else {
        1
    };
    let across = Vec3::AXES[axis];
    thighs.sort_by(|a, b| mid(a)[axis].total_cmp(&mid(b)[axis]));
    let neck_index = (hip + 2..zs.len() - 1)
        .filter(|&i| {
            let s = &zs[i];
            (0.55..0.86).contains(&s.f)
                && s.area > 0.
                && s.major_islands == 1
                && s.area < zs[i - 1].area
                && s.area < zs[i + 1].area
                && zs[i + 1..].iter().any(|t| t.area > s.area * 1.25)
        })
        .min_by(|&i, &j| zs[i].area.total_cmp(&zs[j].area));
    let Some(neck) = neck_index else {
        return vec![];
    };
    let valley = &zs[neck];
    let neck_c = valley.bbox_mid().as_vec2().extend(valley.z);
    let (l, h) = loop_bbox(&valley.lp);
    let nr = ((h - l)[axis] as f32) * 0.5;
    if nr < 3. || nr > (hi.z - lo.z) * 0.11 {
        return vec![];
    }
    // Toes generally project forward of the ankles. Infer handedness from the
    // two lower leg profiles, not the camera, the file axes or a fixed pose.
    let mut front = across.cross(Vec3::Z);
    let foot = |s: &ZSlice| pair(s).map(|q| (mid(q[0]) + mid(q[1])) * 0.5);
    // The first profile slice is already above the sole on many figures.
    let sole = z_section_at(m, lo.z + 0.01 * (hi.z - lo.z), lo.z, hi.z - lo.z);
    if foot(&sole)
        .zip(foot(&zs[hip / 2]))
        .is_some_and(|(toe, ankle)| (toe - ankle).dot(front) < 0.)
    {
        front = -front;
    }
    let left = Vec3::Z.cross(front);
    let mut out = vec![];
    // Saddle: dip into the throat in front, rise over the clavicles and
    // follow the nape behind. The circumference is sampled on the actual skin.
    let base = neck_c - Vec3::Z * (0.91 * nr);
    let normal = (Vec3::Z + front * 0.32).normalize();
    if let Some(cut) = proposal(
        m,
        "Neck",
        base - front * (0.25 * nr) + Vec3::Z * (0.3 * nr),
        normal,
        nr,
        |p| {
            let q = p - base;
            q.dot(normal) - 0.26 * q.dot(across).powi(2) / nr
        },
    ) {
        out.push(cut)
    }
    let (pelvis_low, pelvis_high) = (loop_bbox(thighs[0]).1[axis], loop_bbox(thighs[1]).0[axis]);
    let sagittal = ((pelvis_low + pelvis_high) * 0.5) as f32;
    for side in [-1., 1.] {
        let lateral = left * side;
        let sign = lateral[axis];
        let branch = |j: usize| {
            let s = &zs[j];
            s.others
                .iter()
                .filter(|(a, p)| *a < s.area * 0.46 && (mid(p)[axis] - sagittal) * sign > nr * 1.5)
                .max_by(|a, b| a.0.total_cmp(&b.0))
                .map(|t| &t.1)
        };
        let Some(i) = (hip + 2..neck)
            .rev()
            .find(|&i| zs[i].f > 0.46 && (i - 2..=i).all(|j| branch(j).is_some()))
        else {
            continue;
        };
        let arm = branch(i).unwrap();
        let (low, high) = loop_bbox(arm);
        let r = 0.5 * (high - low)[axis] as f32;
        let body = loop_bbox(&zs[i].lp);
        let root = if sign > 0. {
            (low[axis] + body.1[axis]) * 0.5
        } else {
            (high[axis] + body.0[axis]) * 0.5
        };
        let mut c = mid(arm);
        c[axis] = root as f32;
        c.z = zs[i].z + 1.45 * r;
        let label = if side < 0. {
            "Right shoulder"
        } else {
            "Left shoulder"
        };
        // Tight lateral cut rising from the axilla; bow out around both
        // pectoral and back muscles rather than cutting into the torso.
        if let Some(cut) = proposal(m, label, c, lateral, r * 1.5, |p| {
            let q = p - c;
            q.dot(lateral) - 0.08 * q.dot(front).powi(2) / r
        }) {
            out.push(cut)
        }
    }
    for side in [-1., 1.] {
        let lateral = left * side;
        let thigh = thighs[usize::from(lateral[axis] > 0.)];
        let r = (loop_area(thigh) / std::f64::consts::PI).sqrt() as f32;
        let mut c = mid(thigh);
        c[axis] = sagittal;
        c.z = zs[hip].z - r * 0.05;
        let n = (lateral * 0.40 - Vec3::Z).normalize();
        let label = if side < 0. { "Right hip" } else { "Left hip" };
        // The inside edge terminates below the merge; the outside follows
        // the trousers up the hip. Keep a bridge between the two rims.
        if let Some(cut) = proposal(
            m,
            label,
            c + lateral * r + Vec3::Z * (0.35 * r),
            n,
            r,
            |p| {
                let q = p - c;
                q.dot(n) - 0.10 * q.dot(front).powi(2) / r
            },
        ) {
            out.push(cut)
        }
    }
    for (i, s) in out.iter_mut().enumerate() {
        s.spec.id = i;
    }
    out
}

/// Arrange on a copy of the assembled result. Keep the parent upright and
/// rotate each detached part peg-up. Fail rather than placing outside the bed.
pub fn arrange_surface_parts(result: &mut MultiSplitResult, build: [f32; 3]) -> Result<(), String> {
    if result.parts.len() != result.reports.len() + 1
        || build.iter().any(|x| !x.is_finite() || *x <= 0.)
    {
        return Err("Invalid bed or assembly".into());
    }
    let mut poses = vec![];
    let mut order = vec![];
    for (i, p) in result.parts.iter().enumerate() {
        let rot = if i > 0 {
            Quat::from_rotation_arc(-result.reports[i - 1].plane_normal, Vec3::Z)
        } else {
            Quat::IDENTITY
        };
        let (lo, hi) = p.part.mesh.v.iter().map(|&q| rot * q).fold(
            (Vec3::splat(f32::MAX), Vec3::splat(f32::MIN)),
            |(l, h), q| (l.min(q), h.max(q)),
        );
        if !lo.is_finite() || !hi.is_finite() || (hi - lo).cmpgt(Vec3::from(build)).any() {
            return Err("Part exceeds build volume".into());
        }
        poses.push((rot, -lo));
        order.push((i, hi - lo));
    }
    order.sort_by(|a, b| b.1.y.total_cmp(&a.1.y));
    let (mut x, mut y, mut row) = (0f32, 0f32, 0f32);
    for (i, size) in order {
        if x + size.x > build[0] {
            x = 0.;
            y += row + PLATE_GAP;
            row = 0.;
        }
        if y + size.y > build[1] {
            return Err(
                "Parts do not fit the plate; export assembled and use multiple plates".into(),
            );
        }
        poses[i].1 += Vec3::new(x, y, 0.);
        x += size.x + PLATE_GAP;
        row = row.max(size.y);
    }
    for (p, (rotation, translation)) in result.parts.iter_mut().zip(poses) {
        for v in &mut p.part.mesh.v {
            *v = rotation * *v + translation;
        }
    }
    Ok(())
}

pub(crate) fn split_seams(
    parts: &[PartMesh],
    items: &[MultiCutItem],
    arrange: bool,
    build: [f32; 3],
) -> Result<MultiSplitResult, String> {
    let [source] = parts else {
        return Err("Select one connected solid for surface seams".into());
    };
    if !source.mesh.is_watertight() || source.mesh.volume_mm3() <= 0. {
        return Err("Repair or orient the solid before cutting seams".into());
    }
    let mut torso = source.mesh.clone();
    let mut reports = vec![];
    let mut detached = vec![];
    let mut protected = HashSet::new();
    let mut guards = vec![];
    let key = |v: Vec3| v.to_array().map(f32::to_bits);
    for item in items {
        let MultiCutItem::Seam(s) = item else {
            return Err("Do not mix surfaces with plane or patch cuts".into());
        };
        let mut spec = s.spec.clone();
        spec.normal = spec
            .normal
            .try_normalize()
            .ok_or("Invalid pull direction")?;
        let context = |e: String| format!("{}: {e}", spec.label);
        let (a, b, rim) = resolve(&torso, s).map_err(context)?;
        // A subsequent cut must leave the entire earlier seat on part zero.
        // Compact() renumbers vertices, so track exact world coordinates.
        if !protected.is_empty()
            && b.t
                .iter()
                .flatten()
                .any(|&i| protected.contains(&key(b.v[i as usize])))
        {
            return Err(context(
                "This cut moves or damages an earlier socket; use disjoint loops".into(),
            ));
        }
        let cap_start = a.t.len();
        let r = crate::seam_seat::close_seam(&torso, a, b, &rim, &spec).map_err(context)?;
        if !r.report.watertight_a
            || !r.report.watertight_b
            || !r.report.min_wall_ok
            || r.report.joints.len() != 1
            || !(0.0..=0.5).contains(&r.report.volume_error_pct)
            || !(0.0..0.001).contains(&r.report.cap_gap_mm)
        {
            return Err(context(
                "Joint or mating surface failed verification".into(),
            ));
        }
        guards.push(crate::seam_seat::SocketGuard::capture(
            &r,
            cap_start,
            spec.min_wall,
        ));
        for face in &r.part_a.t[cap_start..] {
            protected.extend(face.map(|i| key(r.part_a.v[i as usize])));
        }
        let name = match spec.label.as_str() {
            "Neck" => "Head",
            "Right shoulder" => "Right arm",
            "Left shoulder" => "Left arm",
            "Right hip" => "Right leg",
            "Left hip" => "Left leg",
            s => s,
        };
        torso = r.part_a;
        reports.push(r.report);
        detached.push(MultiSplitPart {
            part: PartMesh {
                name: name.into(),
                mesh: r.part_b,
            },
            explode_dir: spec.normal,
        });
    }
    for (guard, report) in guards.iter().zip(&mut reports) {
        guard.recheck(&torso, report)?;
    }
    let limbs: Vec<_> = detached
        .iter()
        .map(|p| (&p.part.mesh, p.explode_dir))
        .collect();
    let assembly_order = crate::seam_sweep::check_assembly(&torso, &limbs)?
        .into_iter()
        .map(|i| i + 1)
        .collect();
    detached.insert(
        0,
        MultiSplitPart {
            part: PartMesh {
                name: "Torso".into(),
                mesh: torso,
            },
            explode_dir: Vec3::ZERO,
        },
    );
    let mut res = MultiSplitResult {
        parts: detached,
        reports,
        all_watertight: true,
        warnings: vec![],
        assembly_order,
    };
    if arrange {
        arrange_surface_parts(&mut res, build)?;
    }
    Ok(res)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    #[ignore = "needs INVORA_VEGETA_3MF"]
    fn all_five_cyclic_paths_separate_their_branch() {
        let path = std::env::var_os("INVORA_VEGETA_3MF").expect("set INVORA_VEGETA_3MF");
        let parts = crate::load_parts(std::path::Path::new(&path)).unwrap();
        let m = &parts[0].mesh;
        let suggestions = suggest_surface_seams(&parts);
        assert_eq!(suggestions.len(), 5);
        for s in suggestions {
            let (a, b, r) = resolve(m, &s).unwrap();
            let pts: Vec<_> = r.iter().map(|&k| b.v[k as usize]).collect();
            let (_, _, axes) = stroke_pca(&pts);
            let delta = pts
                .iter()
                .map(|&q| axes[0].dot(q - s.spec.origin))
                .collect::<Vec<_>>();
            let relief = delta.iter().copied().fold(f32::MIN, f32::max)
                - delta.iter().copied().fold(f32::MAX, f32::min);
            eprintln!(
                "{}: {} faces, {} rim points, {} mm relief",
                s.spec.label,
                b.t.len(),
                r.len(),
                relief
            );
            let [u, v, _] = plane_basis(s.spec.normal);
            let projected: Vec<_> = pts
                .iter()
                .map(|&p| {
                    DVec2::new(
                        (p - s.spec.origin).dot(u) as f64,
                        (p - s.spec.origin).dot(v) as f64,
                    )
                })
                .collect();
            let mut collisions = 0;
            for (i, (p, q)) in edges(&projected).enumerate() {
                for (j, (x, y)) in edges(&projected).enumerate().skip(i + 2) {
                    if i == 0 && j + 1 == projected.len() {
                        continue;
                    }
                    if (q - p).perp_dot(x - p) * (q - p).perp_dot(y - p) < 0.
                        && (y - x).perp_dot(p - x) * (y - x).perp_dot(q - x) < 0.
                    {
                        collisions += 1;
                    }
                }
            }
            assert_eq!(collisions, 0);
            assert_eq!(
                crate::seam_sweep::check_assembly(&a, &[(&b, s.spec.normal)]).unwrap(),
                [0]
            );
            assert!(relief > 0.2);
            assert!(b.t.len() < a.t.len());
            assert_eq!(a.t.len() + b.t.len(), m.t.len() + 2 * r.len());
        }
    }
}
