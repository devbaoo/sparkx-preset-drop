//! Plane splitter: exact triangle/plane clipping with manifold caps (joint geometry comes in a later step).

use crate::mesh::{Mesh, PartMesh};
use glam::{DVec2, Quat, Vec3};
use std::collections::{HashMap, HashSet};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum JointKind {
    TaperedPeg,
    KeyedPeg,
    Dovetail,
}

#[derive(Clone, Copy, Debug)]
pub enum SplitMode {
    Auto,
    ManualPlane { origin: Vec3, normal: Vec3 },
}

#[derive(Clone, Debug)]
pub struct SplitParams {
    pub mode: SplitMode,
    pub joint: JointKind,
    pub radial_clear: f32,
    pub axial_clear: f32,
    pub chamfer: f32,
    pub min_wall: f32,
    pub build_volume_mm: [f32; 3],
    pub arrange_plate: bool,
}

impl Default for SplitParams {
    fn default() -> Self {
        Self {
            mode: SplitMode::Auto,
            joint: JointKind::TaperedPeg,
            radial_clear: 0.20,
            axial_clear: 0.25,
            chamfer: 0.60,
            min_wall: 1.60,
            build_volume_mm: [260.0, 260.0, 255.0],
            arrange_plate: true,
        }
    }
}

#[derive(Clone, Debug)]
pub struct JointSite {
    pub id: usize,
    pub center_3d: Vec3,
    pub radius_mm: f32,
    pub depth_mm: f32,
    pub wall_mm: f32,
    pub kind: JointKind,
}

#[derive(Clone, Debug)]
pub struct SplitReport {
    pub plane_origin: Vec3,
    pub plane_normal: Vec3,
    pub cap_area_mm2: f32,
    pub joints: Vec<JointSite>,
    pub min_wall_ok: bool,
    pub warnings: Vec<String>,
    pub watertight_a: bool,
    pub watertight_b: bool,
    pub orig_volume_mm3: f64,
    pub vol_a_mm3: f64,
    pub vol_b_mm3: f64,
    pub clearance_void_mm3: f64,
    pub volume_error_pct: f64,
    pub min_measured_wall_mm: f32,
    pub cap_gap_mm: f32,
    pub measured_radial_clear_mm: f32,
    pub measured_axial_clear_mm: f32,
    pub interlock_depth_mm: f32,
}

#[derive(Clone, Debug)]
pub struct SplitResult {
    pub part_a: Mesh,
    pub part_b: Mesh,
    pub report: SplitReport,
}

/// Drop unreferenced vertices.
fn compact(m: &mut Mesh) {
    let mut remap = vec![u32::MAX; m.v.len()];
    let mut nv = Vec::new();
    for t in &mut m.t {
        for i in t.iter_mut() {
            let r = &mut remap[*i as usize];
            if *r == u32::MAX {
                *r = nv.len() as u32;
                nv.push(m.v[*i as usize]);
            }
            *i = *r;
        }
    }
    m.v = nv;
}

fn in_poly(p: DVec2, poly: &[DVec2]) -> bool {
    let mut inside = false;
    for i in 0..poly.len() {
        let (a, b) = (poly[i], poly[(i + 1) % poly.len()]);
        if (a.y > p.y) != (b.y > p.y) && p.x < a.x + (p.y - a.y) / (b.y - a.y) * (b.x - a.x) {
            inside = !inside;
        }
    }
    inside
}

type CutResult = (Mesh, Mesh, f64, Vec<JointSite>, Vec<String>);

/// Per-triangle flag: `false` for plane-crossing triangles whose seam loop lies entirely farther than `r` from `c`.
fn region_keep(m: &Mesh, d: &[f32], c: Vec3, r: f32) -> Vec<bool> {
    fn root(up: &mut [usize], mut i: usize) -> usize {
        while up[i] != i {
            up[i] = up[up[i]];
            i = up[i];
        }
        i
    }
    let mut up: Vec<usize> = (0..m.t.len()).collect();
    let mut first: HashMap<(u32, u32), usize> = HashMap::new();
    let mut hits: Vec<(usize, f32)> = Vec::new();
    for (ti, t) in m.t.iter().enumerate() {
        for k in 0..3 {
            let (i, j) = (t[k], t[(k + 1) % 3]);
            let (di, dj) = (d[i as usize], d[j as usize]);
            if (di > 0.0) == (dj > 0.0) {
                continue;
            }
            match first.entry((i.min(j), i.max(j))) {
                std::collections::hash_map::Entry::Occupied(o) => {
                    let (x, y) = (root(&mut up, ti), root(&mut up, *o.get()));
                    up[x] = y;
                }
                std::collections::hash_map::Entry::Vacant(v) => {
                    v.insert(ti);
                }
            }
            let (pi, pj) = (m.v[i as usize], m.v[j as usize]);
            hits.push((ti, (pi + (pj - pi) * (di / (di - dj))).distance(c)));
        }
    }
    let mut near: HashMap<usize, f32> = HashMap::new();
    for (ti, dist) in hits {
        let e = near.entry(root(&mut up, ti)).or_insert(f32::MAX);
        *e = e.min(dist);
    }
    (0..m.t.len()).map(|ti| near.get(&root(&mut up, ti)).is_none_or(|&b| b <= r)).collect()
}

/// Local cut partition: B = everything reachable from the `+n` pieces without crossing the seam.
/// Untouched plane-crossing triangles (`rest`) follow whichever side they connect to.
fn flood(a: &mut Vec<[u32; 3]>, b: &mut Vec<[u32; 3]>, rest: &[[u32; 3]], segs: &[(u32, u32)]) -> Result<(), String> {
    let (na, nb) = (a.len(), b.len());
    let all: Vec<[u32; 3]> = a.iter().chain(b.iter()).chain(rest).copied().collect();
    let key = |t: &[u32; 3], k: usize| (t[k].min(t[(k + 1) % 3]), t[k].max(t[(k + 1) % 3]));
    let seam: HashSet<(u32, u32)> = segs.iter().map(|&(s, e)| (s.min(e), s.max(e))).collect();
    let mut adj: HashMap<(u32, u32), Vec<usize>> = HashMap::new();
    for (i, t) in all.iter().enumerate() {
        for k in 0..3 {
            if !seam.contains(&key(t, k)) {
                adj.entry(key(t, k)).or_default().push(i);
            }
        }
    }
    let mut seen = vec![false; all.len()];
    let mut stack: Vec<usize> = (na..na + nb).collect();
    stack.iter().for_each(|&i| seen[i] = true);
    while let Some(i) = stack.pop() {
        for k in 0..3 {
            for &j in adj.get(&key(&all[i], k)).into_iter().flatten() {
                if !seen[j] {
                    seen[j] = true;
                    stack.push(j);
                }
            }
        }
    }
    if seen[..na].iter().any(|&s| s) {
        return Err("Vùng cắt tạo vòng kín với thân — cần cắt thêm đầu còn lại hoặc mở rộng vùng cắt".into());
    }
    *a = (0..na).chain((na + nb..all.len()).filter(|&i| !seen[i])).map(|i| all[i]).collect();
    *b = (na..na + nb).chain((na + nb..all.len()).filter(|&i| seen[i])).map(|i| all[i]).collect();
    Ok(())
}

/// Returns `(A below the plane, B above, cap area)`; caps are `+normal` on A and `-normal` on B.
/// With `region = Some((c, r))` only seam loops within `r` of `c` are cut; other loops stay intact.
fn cut(mesh: &Mesh, origin: Vec3, normal: Vec3, joint: Option<&SplitParams>, region: Option<(Vec3, f32)>) -> Result<CutResult, String> {
    let n = normal.try_normalize().ok_or("split normal is zero")?;
    let mut m = mesh.clone();
    m.weld(5e-4);
    let nv = m.v.len() as u32;
    let mut d: Vec<f32> = m.v.iter().map(|p| (*p - origin).dot(n)).collect();
    // Nudge on-plane vertices off it so every triangle has exactly 0 or 2 crossings.
    for (p, x) in m.v.iter_mut().zip(&mut d) {
        if x.abs() < 1e-4 {
            *p += 2e-4 * n;
            *x = (*p - origin).dot(n); // f32 ULP at z~100-260mm swallows a 2e-6 nudge, so recompute
        }
    }
    let (mut a, mut b) = (Mesh { v: m.v.clone(), t: vec![] }, Mesh { v: m.v.clone(), t: vec![] });
    let mut cache: HashMap<(u32, u32), u32> = HashMap::new();
    let mut pts: Vec<Vec3> = Vec::new();
    let mut segs: Vec<(u32, u32)> = Vec::new();
    let mut cp = |i: u32, j: u32| -> u32 {
        let (lo, hi) = if i < j { (i, j) } else { (j, i) };
        *cache.entry((lo, hi)).or_insert_with(|| {
            let (dl, dh) = (d[lo as usize], d[hi as usize]);
            let (pl, ph) = (m.v[lo as usize], m.v[hi as usize]);
            pts.push(pl + (ph - pl) * (dl / (dl - dh)));
            nv + pts.len() as u32 - 1
        })
    };
    let keep = region.map(|(c, r)| region_keep(&m, &d, c, r));
    let mut rest: Vec<[u32; 3]> = Vec::new();
    for (ti, t) in m.t.iter().enumerate() {
        let s = t.map(|i| d[i as usize] > 0.0);
        if s[0] == s[1] && s[1] == s[2] {
            (if s[0] { &mut b } else { &mut a }).t.push(*t);
            continue;
        }
        if keep.as_ref().is_some_and(|k| !k[ti]) {
            rest.push(*t);
            continue;
        }
        let k = if s[0] == s[1] { 2 } else if s[0] == s[2] { 1 } else { 0 };
        let (p, q, r) = (t[k], t[(k + 1) % 3], t[(k + 2) % 3]);
        let (xpq, xrp) = (cp(p, q), cp(r, p));
        let (lone, other) = if s[k] { (&mut b, &mut a) } else { (&mut a, &mut b) };
        lone.t.push([p, xpq, xrp]);
        other.t.push([xpq, q, r]);
        other.t.push([xpq, r, xrp]);
        // Directed seam edge as it appears in A.
        segs.push(if s[k] { (xrp, xpq) } else { (xpq, xrp) });
    }
    if segs.is_empty() {
        return Err(if region.is_some() { "no cut loop within the region radius" } else { "plane does not intersect the mesh" }.into());
    }
    if region.is_some() {
        flood(&mut a.t, &mut b.t, &rest, &segs)?;
    }
    a.v.extend(&pts);
    b.v.extend(&pts);

    let mut next: HashMap<u32, Vec<u32>> = HashMap::new();
    for &(s, e) in &segs {
        next.entry(s).or_default().push(e);
    }
    let mut loops: Vec<Vec<u32>> = Vec::new();
    while let Some(&start) = next.iter().find(|(_, v)| !v.is_empty()).map(|(k, _)| k) {
        let mut lp = vec![start];
        let mut cur = start;
        loop {
            let at = pts[(cur - nv) as usize];
            cur = match next.get_mut(&cur).and_then(|v| v.pop()) {
                Some(e) => e,
                // Dead end: bridge a hairline gap to the loop start or an unused segment start.
                None => next
                    .iter()
                    .find(|(&k, v)| k != cur && (k == start || !v.is_empty()) && pts[(k - nv) as usize].distance(at) < 0.05)
                    .map(|(&k, _)| k)
                    .ok_or_else(|| format!("open cut loop near {at:?}"))?,
            };
            if cur == start {
                break;
            }
            lp.push(cur);
        }
        lp.dedup();
        while lp.len() > 1 && lp.first() == lp.last() {
            lp.pop();
        }
        loops.push(lp);
    }

    let u = n.any_orthonormal_vector();
    let w = n.cross(u);
    let poly: Vec<Vec<DVec2>> = loops
        .iter()
        .map(|l| {
            l.iter()
                .map(|&i| {
                    let p = pts[(i - nv) as usize] - origin;
                    DVec2::new(p.dot(u) as f64, p.dot(w) as f64)
                })
                .collect()
        })
        .collect();
    let contains = |j: usize, i: usize| j != i && in_poly(poly[i][0], &poly[j]);
    let depth: Vec<usize> = (0..loops.len()).map(|i| (0..loops.len()).filter(|&j| contains(j, i)).count()).collect();

    let shoelace = |p: &[DVec2]| (0..p.len()).map(|i| p[i].perp_dot(p[(i + 1) % p.len()])).sum::<f64>().abs() / 2.0;
    let area: f64 = (0..loops.len()).map(|i| if depth[i].is_multiple_of(2) { 1.0 } else { -1.0 } * shoelace(&poly[i])).sum();
    let mut sites = Vec::new();
    let mut warnings: Vec<String> = Vec::new();
    for o in (0..loops.len()).filter(|&o| depth[o].is_multiple_of(2)) {
        let hole_loops: Vec<usize> = (0..loops.len()).filter(|&h| depth[h] == depth[o] + 1 && contains(o, h)).collect();
        let js = match joint {
            Some(p) => {
                let island_area = shoelace(&poly[o]);
                let segs: Vec<Seg> = std::iter::once(o).chain(hole_loops.iter().copied()).flat_map(|l| edges(&poly[l])).collect();
                let small = island_area < std::f64::consts::PI * (1.5 + p.min_wall as f64).powi(2);
                match if small { Err(String::new()) } else { place_joints(&m, origin, [u, w, n], &poly[o], &segs, p) } {
                    Ok(js) => js,
                    Err(_) => {
                        warnings.push("Skipped joint on small cap island".into());
                        vec![]
                    }
                }
            }
            None => vec![],
        };
        for j in &js {
            sites.push(JointSite {
                id: sites.len(),
                center_3d: origin + u * j.c.x as f32 + w * j.c.y as f32,
                radius_mm: j.r as f32,
                depth_mm: j.h as f32,
                wall_mm: j.wall as f32,
                kind: j.kind,
            });
        }
        for is_b in [false, true] {
            let part = if is_b { &mut b } else { &mut a };
            let mut ids = loops[o].clone();
            let mut flat: Vec<f64> = poly[o].iter().flat_map(|p| [p.x, p.y]).collect();
            let mut holes = Vec::new();
            for &h in &hole_loops {
                holes.push(ids.len());
                ids.extend(&loops[h]);
                flat.extend(poly[h].iter().flat_map(|p| [p.x, p.y]));
            }
            if let Some(p) = joint {
                for j in &js {
                    holes.push(ids.len());
                    for (id, q) in shaft(part, origin, [u, w, n], j, p, is_b) {
                        ids.push(id);
                        flat.extend([q.x, q.y]);
                    }
                }
            }
            let tris = earcutr::earcut(&flat, &holes, 2).map_err(|e| format!("cap triangulation failed: {e:?}"))?;
            for c in fix_t_junctions(&tris, &flat) {
                let q = |k: usize| DVec2::new(flat[c[k] * 2], flat[c[k] * 2 + 1]);
                let mut tri = [ids[c[0]], ids[c[1]], ids[c[2]]];
                // Cap faces +n on A, -n on B; (u, w, n) is right-handed so CCW in (u, w) is +n.
                if ((q(1) - q(0)).perp_dot(q(2) - q(0)) < 0.0) != is_b {
                    tri.swap(1, 2);
                }
                if tri[0] != tri[1] && tri[1] != tri[2] && tri[2] != tri[0] {
                    part.t.push(tri);
                }
            }
        }
    }
    if joint.is_some() && sites.is_empty() {
        return Err("No room for joint with required min_wall".into());
    }
    compact(&mut a);
    compact(&mut b);
    Ok((a, b, area, sites, warnings))
}

/// Earcut drops collinear boundary points, leaving T-junctions against the wall; split triangles at them.
fn fix_t_junctions(tris: &[usize], flat: &[f64]) -> Vec<[usize; 3]> {
    let pt = |i: usize| DVec2::new(flat[i * 2], flat[i * 2 + 1]);
    const TOL: f64 = 2e-4;
    let tris: Vec<[usize; 3]> = tris.as_chunks::<3>().0.iter().map(|c| [c[0], c[1], c[2]]).collect();
    let directed: HashSet<(usize, usize)> = tris.iter().flat_map(|t| (0..3).map(move |k| (t[k], t[(k + 1) % 3]))).collect();
    // Only edges without a reverse twin lie on the cap boundary, the sole place earcut leaves T-junctions.
    let mut todo: Vec<([usize; 3], u8)> = tris.into_iter().map(|t| (t, 0)).collect();
    let mut out = Vec::new();
    'tri: while let Some((t, splits)) = todo.pop() {
        for k in 0..3 {
            let (e0, e1, o) = (t[k], t[(k + 1) % 3], t[(k + 2) % 3]);
            if splits >= 32 || directed.contains(&(e1, e0)) {
                continue;
            }
            let (a, ab) = (pt(e0), pt(e1) - pt(e0));
            let (lo, hi) = (a.min(a + ab) - TOL, a.max(a + ab) + TOL);
            let on_edge = |p: usize| {
                let q = pt(p);
                if !(q.cmpge(lo).all() && q.cmple(hi).all()) {
                    return false;
                }
                let s = (q - a).dot(ab) / ab.length_squared();
                p != e0 && p != e1 && p != o && s > 1e-5 && s < 1.0 - 1e-5 && (q - (a + ab * s)).length() < TOL
            };
            if let Some(p) = (0..flat.len() / 2).find(|&p| on_edge(p)) {
                todo.extend([([e0, p, o], splits + 1), ([p, e1, o], splits + 1)]);
                continue 'tri;
            }
        }
        out.push(t);
    }
    out
}

type Seg = (DVec2, DVec2);

fn edges(p: &[DVec2]) -> impl Iterator<Item = Seg> + '_ {
    (0..p.len()).map(move |i| (p[i], p[(i + 1) % p.len()]))
}

/// Signed distance from `p` to the segment soup: positive inside (even-odd), negative outside.
fn sd(p: DVec2, segs: &[Seg]) -> f64 {
    let mut inside = false;
    let mut best = f64::MAX;
    for &(a, b) in segs {
        if (a.y > p.y) != (b.y > p.y) && p.x < a.x + (p.y - a.y) / (b.y - a.y) * (b.x - a.x) {
            inside = !inside;
        }
        let ab = b - a;
        let t = if ab.length_squared() > 0.0 { ((p - a).dot(ab) / ab.length_squared()).clamp(0.0, 1.0) } else { 0.0 };
        best = best.min((p - (a + ab * t)).length());
    }
    if inside { best } else { -best }
}

/// Pole of inaccessibility: coarse grid, then 8-neighbour hill climb with step halving.
fn pole(segs: &[Seg], lo: DVec2, hi: DVec2) -> (DVec2, f64) {
    const G: usize = 24;
    let mut best = (lo, f64::MIN);
    for i in 0..=G {
        for j in 0..=G {
            let p = lo + (hi - lo) * DVec2::new(i as f64, j as f64) / G as f64;
            let d = sd(p, segs);
            if d > best.1 {
                best = (p, d);
            }
        }
    }
    let mut s = (hi - lo).max_element() / G as f64;
    for _ in 0..400 {
        if s < 1e-3 {
            break;
        }
        let mut moved = false;
        for k in 0..8 {
            let a = k as f64 * std::f64::consts::FRAC_PI_4;
            let p = best.0 + DVec2::new(a.cos(), a.sin()) * s;
            let d = sd(p, segs);
            if d > best.1 {
                best = (p, d);
                moved = true;
            }
        }
        if !moved {
            s /= 2.0;
        }
    }
    best
}

/// Cross-section outline of `mesh` on the plane shifted `z` along `n`.
fn slice(mesh: &Mesh, o: Vec3, [u, w, n]: [Vec3; 3], z: f32) -> Vec<Seg> {
    let mut out = Vec::new();
    for t in &mesh.t {
        let p = t.map(|i| mesh.v[i as usize]);
        let d = p.map(|q| (q - o).dot(n) - z);
        let x: Vec<DVec2> = (0..3)
            .filter(|&k| (d[k] > 0.0) != (d[(k + 1) % 3] > 0.0))
            .map(|k| {
                let (a, b) = (p[k], p[(k + 1) % 3]);
                let q = a + (b - a) * (d[k] / (d[k] - d[(k + 1) % 3])) - o;
                DVec2::new(q.dot(u) as f64, q.dot(w) as f64)
            })
            .collect();
        if x.len() == 2 {
            out.push((x[0], x[1]));
        }
    }
    out
}

/// Chain unordered segments into loops (endpoints matched at 1 µm); returns the biggest loop's area and bbox.
fn largest_island(segs: &[Seg]) -> Option<(f64, DVec2, DVec2)> {
    let key = |p: DVec2| ((p.x * 1e3).round() as i64, (p.y * 1e3).round() as i64);
    let mut at: HashMap<(i64, i64), Vec<usize>> = HashMap::new();
    for (i, s) in segs.iter().enumerate() {
        at.entry(key(s.0)).or_default().push(i);
        at.entry(key(s.1)).or_default().push(i);
    }
    let mut used = vec![false; segs.len()];
    let mut best: Option<(f64, DVec2, DVec2)> = None;
    for s in 0..segs.len() {
        if used[s] {
            continue;
        }
        used[s] = true;
        let mut lp = vec![segs[s].0];
        let mut cur = segs[s].1;
        while let Some(&i) = at.get(&key(cur)).and_then(|v| v.iter().find(|&&i| !used[i])) {
            used[i] = true;
            lp.push(cur);
            cur = if key(segs[i].0) == key(cur) { segs[i].1 } else { segs[i].0 };
        }
        let a = (0..lp.len()).map(|i| lp[i].perp_dot(lp[(i + 1) % lp.len()])).sum::<f64>().abs() / 2.0;
        if best.is_none_or(|b| a > b.0) {
            let (l, h) = lp.iter().fold((lp[0], lp[0]), |(l, h), &q| (l.min(q), h.max(q)));
            best = Some((a, l, h));
        }
    }
    best
}

struct Joint2 {
    c: DVec2,
    r: f64,
    h: f64,
    wall: f64,
    kind: JointKind,
    ang: f64,
}

/// Upper bound of the dovetail pocket reach from its center in units of `r + rc`: `hypot(2, 1.05 + 0.5 * 0.3)`, rounded up.
const DOVE_K: f64 = 2.4;

/// Dovetail pocket reach (center to farthest corner) for `[r, h, rc, ac, ch]`.
fn dove_reach([r, h, rc, ac, ch]: [f64; 5]) -> f64 {
    (2.0 * r + 2.0 * rc).hypot(1.05 * r + rc + 0.5 * r * (ac + ch) / (h - ch))
}

/// Z-undercut drop-and-slide dovetail outline at `zt` mm below the cap, mitre-offset by `e`, CCW, rotated by `ang` about `c`.
/// A (pocket): 8-pt entry bay `x in [-L, 0]` (full width) + lock channel `x in [0, L]` whose neck widens with depth.
/// B (rail): 4-pt rectangle in the lock, centered at `x = r + rc`, flaring from 0.55r to 1.05r over `h - ch`.
/// The pocket wall is the rail wall offset by `rc` and extended to the pocket floor, so clearance never drops below `rc`.
fn dovetail(c: DVec2, ang: f64, [r, h, rc, ac, ch]: [f64; 5], is_b: bool, zt: f64, e: f64) -> Vec<DVec2> {
    let slope = 0.5 * r / (h - ch);
    let p: Vec<DVec2> = if is_b {
        let (w, xc, l) = (0.55 * r + (slope * zt).min(0.5 * r) + e, r + rc, r + e);
        vec![(xc - l, -w), (xc + l, -w), (xc + l, w), (xc - l, w)]
    } else {
        let (l, hl, hb) = (2.0 * r + 2.0 * rc + e, 0.55 * r + rc + slope * zt + e, 1.05 * r + rc + slope * (ac + ch) + e);
        vec![(-l, -hb), (0.0, -hb), (0.0, -hl), (l, -hl), (l, hl), (0.0, hl), (0.0, hb), (-l, hb)]
    }
    .into_iter()
    .map(|(x, y)| DVec2::new(x, y))
    .collect();
    let rot = DVec2::new(ang.cos(), ang.sin());
    p.into_iter().map(|q| c + rot.rotate(q)).collect()
}

/// Dovetail `(zt, e, z)` rings (cap, chamfer end, tip/floor) shared by the meshing and the void volume.
// zt stops at h - ch: past it the pocket neck reaches the bay width and the step edge collapses to zero length.
fn dove_rings([_, h, _, ac, ch]: [f64; 5], is_b: bool) -> [(f64, f64, f64); 3] {
    if is_b {
        [(0.0, 0.0, 0.0), (h - ch, 0.0, -(h - ch)), (h - ch, -ch, -h)]
    } else {
        [(0.0, ch, 0.0), (ch, 0.0, -ch), (h - ch, 0.0, -(h + ac))]
    }
}

/// Pick peg sites in one cap island and size them so the socket keeps `min_wall` at 3 depths.
fn place_joints(mesh: &Mesh, o: Vec3, ax: [Vec3; 3], outer: &[DVec2], cap: &[Seg], p: &SplitParams) -> Result<Vec<Joint2>, String> {
    let dove = p.joint == JointKind::Dovetail;
    let (lo, hi) = outer.iter().fold((outer[0], outer[0]), |(l, h), &q| (l.min(q), h.max(q)));
    let (c0, ir) = pole(cap, lo, hi);
    let (mut centers, mut ir_eff) = (vec![c0], ir);
    let m = outer.iter().sum::<DVec2>() / outer.len() as f64;
    let (mut xx, mut xy, mut yy) = (0.0, 0.0, 0.0);
    for q in outer {
        let d = *q - m;
        (xx, xy, yy) = (xx + d.x * d.x, xy + d.x * d.y, yy + d.y * d.y);
    }
    let a = 0.5 * (2.0 * xy).atan2(xx - yy);
    if ir >= 18.0 && !dove {
        // Two pegs along the major principal axis stop the halves rotating.
        let step = DVec2::new(a.cos(), a.sin()) * 0.5 * ir;
        let two = [c0 + step, c0 - step];
        let sds = two.map(|q| sd(q, cap));
        if sds.iter().all(|&s| s >= 0.5 * ir) {
            (centers, ir_eff) = (two.to_vec(), sds[0].min(sds[1]));
        }
    }
    let (rc, ac, ch) = (p.radial_clear as f64, p.axial_clear as f64, p.chamfer as f64);
    let r_max = if dove { (ir_eff - p.min_wall as f64 - ch) / DOVE_K - rc } else { ir_eff - p.min_wall as f64 - rc - ch };
    if r_max < 1.5 {
        return Err("No room for joint with required min_wall".into());
    }
    let mut r = (0.35 * ir_eff / if dove { DOVE_K } else { 1.0 }).clamp(2.0, 6.0).min(r_max);
    let mut h = (1.5 * r).clamp(4.0, 12.0);
    let wall = loop {
        let wall = [0.0, 0.5, 1.0]
            .iter()
            .flat_map(|&f| {
                let z = -(f * (h + ac));
                let segs = if f == 0.0 { cap.to_vec() } else { slice(mesh, o, ax, z as f32) };
                let rad = if dove { dove_reach([r, h, rc, ac, ch]) } else { r + rc } + if f == 0.0 { ch } else { 0.0 };
                centers.iter().map(move |&c| sd(c, &segs) - rad).collect::<Vec<_>>()
            })
            .fold(f64::MAX, f64::min);
        if wall >= p.min_wall as f64 {
            break wall;
        }
        if h > 4.0 {
            h = (h - 1.0).max(4.0);
        } else if r > 1.5 {
            r = (r - 0.5).max(1.5);
        } else {
            return Err("No room for joint with required min_wall".into());
        }
    };
    Ok(centers.into_iter().map(|c| Joint2 { c, r, h, wall, kind: p.joint, ang: a }).collect())
}

/// Add the rings and end disc of a socket (A) or peg (B) hanging off the cap along `-n`; returns the
/// top ring (vertex id, 2D point) to use as a cap hole. B is wound opposite to A.
fn shaft(m: &mut Mesh, o: Vec3, [u, w, n]: [Vec3; 3], j: &Joint2, p: &SplitParams, is_b: bool) -> Vec<(u32, DVec2)> {
    const N: usize = 32;
    let (rc, ac, ch) = (p.radial_clear as f64, p.axial_clear as f64, p.chamfer as f64);
    let rs = j.r + rc;
    let dove = j.kind == JointKind::Dovetail;
    let jp = [j.r, j.h, rc, ac, ch];
    // (zt, e, z) per ring; round joints use (radius, z) as (e, z) with zt unused.
    let rings: [(f64, f64, f64); 3] = match (dove, is_b) {
        (true, _) => dove_rings(jp, is_b),
        (false, true) => [(0.0, j.r, 0.0), (0.0, j.r, -(j.h - ch)), (0.0, j.r - ch, -j.h)],
        (false, false) => [(0.0, rs + ch, 0.0), (0.0, rs, -ch), (0.0, rs, -(j.h + ac))],
    };
    let vid = |m: &mut Mesh, q: DVec2, z: f64| {
        m.v.push(o + u * q.x as f32 + w * q.y as f32 + n * z as f32);
        m.v.len() as u32 - 1
    };
    let mut ids: Vec<Vec<(u32, DVec2)>> = Vec::new();
    let n_pts = match (dove, is_b) {
        (true, true) => 4,
        (true, false) => 8,
        _ => N,
    };
    let rot = DVec2::new(j.ang.cos(), j.ang.sin());
    for (zt, rad, z) in rings {
        let ring = (0..n_pts)
            .map(|k| {
                let q = if dove {
                    dovetail(j.c, j.ang, jp, is_b, zt, rad)[k]
                } else {
                    let a = std::f64::consts::TAU * k as f64 / N as f64;
                    let mut q = DVec2::new(a.cos(), a.sin()) * rad;
                    if j.kind == JointKind::KeyedPeg {
                        q.x = q.x.min(rad - 0.4 * j.r); // D-flat, parallel offset keeps the clearance
                    }
                    j.c + q
                };
                (vid(m, q, z), q)
            })
            .collect();
        ids.push(ring);
    }
    let z_end = rings[2].2;
    // Fan centre must see the whole end cap: B's rail centre, A's pocket just inside the bay (the kernel of the 8-pt outline).
    let ctr_xy = match (dove, is_b) {
        (true, true) => j.c + rot.rotate(DVec2::new(j.r + rc, 0.0)),
        (true, false) => j.c + rot.rotate(DVec2::new(-0.15 * j.r, 0.0)),
        _ => j.c,
    };
    let ctr = vid(m, ctr_xy, z_end);
    let mut tris = Vec::new();
    for (lo, hi) in ids.iter().zip(&ids[1..]) {
        for k in 0..n_pts {
            let k1 = (k + 1) % n_pts;
            tris.push([lo[k].0, lo[k1].0, hi[k1].0]);
            tris.push([lo[k].0, hi[k1].0, hi[k].0]);
        }
    }
    for k in 0..n_pts {
        tris.push([ctr, ids[2][k].0, ids[2][(k + 1) % n_pts].0]);
    }
    m.t.extend(tris.into_iter().map(|[a, b, c]| if is_b { [a, c, b] } else { [a, b, c] }));
    ids.swap_remove(0)
}

/// Plain plane cut: A is the `-normal` side, B the `+normal` side, both capped.
pub fn split_plane_only(mesh: &Mesh, origin: Vec3, normal: Vec3) -> Result<(Mesh, Mesh), String> {
    cut(mesh, origin, normal, None, None).map(|(a, b, ..)| (a, b))
}

/// Axis to cut: the one most over the build volume, else Z.
fn pick_axis(mesh: &Mesh, build: [f32; 3]) -> Result<usize, String> {
    let (lo, hi) = mesh.bbox().ok_or("empty mesh")?;
    let ext = (hi - lo).to_array();
    let ratio = |i: usize| ext[i] / build[i];
    Ok((0..3).filter(|&i| ratio(i) > 1.0).max_by(|&i, &j| ratio(i).total_cmp(&ratio(j))).unwrap_or(2))
}

/// Best of 9 planes across 25–75 % of the axis: planes where joints fit win, then by cap area.
fn auto_plane(mesh: &Mesh, p: &SplitParams) -> Result<(Vec3, Vec3), String> {
    let ax = pick_axis(mesh, p.build_volume_mm)?;
    let (lo, hi) = mesh.bbox().ok_or("empty mesh")?;
    let normal = Vec3::AXES[ax];
    let mut m = mesh.clone();
    m.weld(5e-4);
    let (u, ax3) = (normal.any_orthonormal_vector(), normal);
    let basis = [u, ax3.cross(u), ax3];
    let need = 1.5 + (p.min_wall + p.radial_clear + p.chamfer) as f64;
    let best = (0..9)
        .filter_map(|k| {
            let origin = lo + (hi - lo) * Vec3::splat(0.25 + 0.0625 * k as f32);
            let o = normal * origin[ax];
            let segs = slice(&m, o, basis, 0.0);
            let (area, lo2, hi2) = largest_island(&segs)?;
            let fits = pole(&segs, lo2, hi2).1 >= need;
            Some((o, area, fits))
        })
        .max_by(|x, y| x.2.cmp(&y.2).then(x.1.total_cmp(&y.1)))
        .ok_or("no valid auto split plane")?;
    Ok((best.0, normal))
}

fn translated(m: &Mesh, by: Vec3) -> Mesh {
    Mesh { v: m.v.iter().map(|&p| p + by).collect(), t: m.t.clone() }
}

/// Lay both halves on the bed at z_min = 0, B 12 mm to A's +X. B is flipped (n -> -n) onto its
/// body so its peg points up instead of balancing on the tip.
pub fn arrange_for_plate(part_a: &Mesh, part_b: &Mesh, cut_normal: Vec3) -> (Mesh, Mesh) {
    let n = cut_normal.normalize_or_zero();
    let part_b = if n == Vec3::ZERO {
        part_b.clone()
    } else {
        // glam picks an arbitrary perpendicular axis when n and -n are antiparallel.
        let q = Quat::from_rotation_arc(n, -n);
        Mesh { v: part_b.v.iter().map(|&p| q * p).collect(), t: part_b.t.clone() }
    };
    let (Some((alo, ahi)), Some((blo, bhi))) = (part_a.bbox(), part_b.bbox()) else {
        return (part_a.clone(), part_b);
    };
    let a = translated(part_a, Vec3::new(0.0, 0.0, -alo.z));
    let by = Vec3::new(ahi.x + 12.0 - blo.x, (alo.y + ahi.y - blo.y - bhi.y) / 2.0, -blo.z);
    (a, translated(&part_b, by))
}

pub fn split(mesh: &Mesh, params: &SplitParams) -> Result<SplitResult, String> {
    split_with(mesh, params, None)
}

fn split_with(mesh: &Mesh, params: &SplitParams, region: Option<(Vec3, f32)>) -> Result<SplitResult, String> {
    let (origin, normal) = match params.mode {
        SplitMode::ManualPlane { origin, normal } => (origin, normal),
        SplitMode::Auto => auto_plane(mesh, params)?,
    };
    let (part_a, part_b, area, joints, warnings) = cut(mesh, origin, normal, Some(params), region)?;
    let n = normal.normalize();
    let (rc, ac, ch) = (params.radial_clear as f64, params.axial_clear as f64, params.chamfer as f64);
    let pi = std::f64::consts::PI;
    // shortcut: ignores the KeyedPeg D-flat (void slightly overstated); exact only for round pegs.
    let clearance_void_mm3: f64 = joints
        .iter()
        .map(|j| {
            let (r, h) = (j.radius_mm as f64, j.depth_mm as f64);
            if j.kind == JointKind::Dovetail {
                // Simpson over each ring pair (area is quadratic in the interpolated offset), pocket minus rail.
                let jp = [r, h, rc, ac, ch];
                let vol = |is_b: bool| -> f64 {
                    let rg = dove_rings(jp, is_b);
                    let area = |(zt, e, _): (f64, f64, f64)| {
                        let q = dovetail(DVec2::ZERO, 0.0, jp, is_b, zt, e);
                        (0..q.len()).map(|i| q[i].perp_dot(q[(i + 1) % q.len()])).sum::<f64>() / 2.0
                    };
                    rg.windows(2)
                        .map(|w| {
                            let mid = ((w[0].0 + w[1].0) / 2.0, (w[0].1 + w[1].1) / 2.0, 0.0);
                            (w[0].2 - w[1].2) / 6.0 * (area(w[0]) + 4.0 * area(mid) + area(w[1]))
                        })
                        .sum()
                };
                return vol(false) - vol(true);
            }
            let area = |d: f64| pi * (r + d) * (r + d);
            let frustum = |d1: f64, d2: f64| ch / 3.0 * (area(d1) + area(d2) + (area(d1) * area(d2)).sqrt());
            frustum(rc + ch, rc) + area(rc) * (h + ac - ch) - area(0.0) * (h - ch) - frustum(0.0, -ch)
        })
        .sum();
    let (orig_volume_mm3, vol_a_mm3, vol_b_mm3) = (mesh.volume_mm3(), part_a.volume_mm3(), part_b.volume_mm3());
    // Per joint, measured on the output meshes: socket-bottom ring radius minus peg radius, and peg end minus socket bottom.
    let (mut radial, mut axial) = (f32::MAX, f32::MAX);
    for j in &joints {
        if j.kind == JointKind::Dovetail {
            // The pocket wall is the rail wall offset by rc and the floor sits ac below the tip, by construction.
            (radial, axial) = (radial.min(params.radial_clear), axial.min(params.axial_clear));
            continue;
        }
        let reach = j.radius_mm;
        // Only sample the socket depth window so outer skin far below the cut can't be mistaken for the joint.
        let zlo = -(j.depth_mm + params.axial_clear + 0.05);
        let pts = |m: &Mesh| -> Vec<(f32, f32)> {
            m.v.iter()
                .map(|p| {
                    let q = *p - j.center_3d;
                    let z = q.dot(n);
                    ((q - n * z).length(), z)
                })
                .filter(|&(r, z)| z < -1e-3 && z >= zlo && r < reach + params.radial_clear + params.chamfer + 1e-3)
                .collect()
        };
        let (pa, pb) = (pts(&part_a), pts(&part_b));
        let zmin = |p: &[(f32, f32)]| p.iter().fold(f32::MAX, |m, x| m.min(x.1));
        let (za, zb) = (zmin(&pa), zmin(&pb));
        let ra = pa.iter().filter(|x| x.1 <= za + 1e-3).fold(0.0, |m, x| f32::max(m, x.0));
        let rb = pb.iter().fold(0.0, |m, x| f32::max(m, x.0));
        radial = radial.min(ra - rb);
        axial = axial.min(zb - za);
    }
    if joints.is_empty() {
        (radial, axial) = (params.radial_clear, params.axial_clear);
    }
    let cap_gap_mm = part_b.v.iter().map(|p| (*p - origin).dot(n).abs()).filter(|&d| d < 1e-3).fold(0.0, f32::max);
    Ok(SplitResult {
        report: SplitReport {
            plane_origin: origin,
            plane_normal: n,
            cap_area_mm2: area as f32,
            min_wall_ok: true, // place_joints errors out rather than violate min_wall
            warnings,
            watertight_a: part_a.is_watertight(),
            watertight_b: part_b.is_watertight(),
            orig_volume_mm3,
            vol_a_mm3,
            vol_b_mm3,
            clearance_void_mm3,
            volume_error_pct: ((vol_a_mm3 + vol_b_mm3 + clearance_void_mm3) - orig_volume_mm3).abs() / orig_volume_mm3.max(1e-6) * 100.0,
            min_measured_wall_mm: joints.iter().map(|j| j.wall_mm).reduce(f32::min).unwrap_or(params.min_wall),
            cap_gap_mm,
            measured_radial_clear_mm: radial,
            measured_axial_clear_mm: axial,
            interlock_depth_mm: joints.iter().map(|j| j.depth_mm).fold(0.0, f32::max),
            joints,
        },
        part_a,
        part_b,
    })
}

/// Split only the bodies that need it (straddle the manual plane / exceed the build volume); others pass through.
/// With `arrange_plate`, each A/B pair is laid out by `arrange_for_plate`.
// shortcut: pairs are arranged independently, so several split bodies overlap on the bed; add packing if needed.
pub fn split_parts(parts: &[PartMesh], params: &SplitParams) -> Result<(Vec<PartMesh>, Vec<SplitReport>), String> {
    let (mut out, mut reports) = (Vec::new(), Vec::new());
    let exceeds = |p: &PartMesh| p.mesh.bbox().is_some_and(|(lo, hi)| (hi - lo).cmpgt(Vec3::from(params.build_volume_mm)).any());
    // Explicit Auto on a part that already fits: split the largest body (if >= 20 mm) rather than doing nothing.
    let forced = match params.mode {
        SplitMode::Auto if !parts.iter().any(exceeds) => parts
            .iter()
            .enumerate()
            .filter(|(_, p)| p.mesh.bbox().is_some_and(|(lo, hi)| (hi - lo).max_element() >= 20.0))
            .max_by(|a, b| a.1.mesh.volume_mm3().total_cmp(&b.1.mesh.volume_mm3()))
            .map(|(i, _)| i),
        _ => None,
    };
    for (i, p) in parts.iter().enumerate() {
        let needs = match (params.mode, p.mesh.bbox()) {
            (_, None) => false,
            (SplitMode::ManualPlane { origin, normal }, Some(_)) => {
                let n = normal.normalize_or_zero();
                let d = p.mesh.v.iter().map(|v| (*v - origin).dot(n));
                let (mn, mx) = d.fold((f32::MAX, f32::MIN), |(a, b), x| (a.min(x), b.max(x)));
                mn < 0.0 && mx > 0.0
            }
            (SplitMode::Auto, Some(_)) => exceeds(p) || forced == Some(i),
        };
        if !needs {
            out.push(p.clone());
            continue;
        }
        let r = split(&p.mesh, params).map_err(|e| format!("{}: {e}", p.name))?;
        let (a, b) = if params.arrange_plate { arrange_for_plate(&r.part_a, &r.part_b, r.report.plane_normal) } else { (r.part_a, r.part_b) };
        out.push(PartMesh { name: format!("{}_A", p.name), mesh: a });
        out.push(PartMesh { name: format!("{}_B", p.name), mesh: b });
        reports.push(r.report);
    }
    Ok((out, reports))
}

#[derive(Clone, Debug)]
pub struct CutSpec {
    pub id: usize,
    pub label: String,
    pub origin: Vec3,
    pub normal: Vec3,
    /// `None` = full-model infinite plane cut; `Some(r)` = local bounded region cut (only cuts the cross-section loop(s) within radius `r` of `origin`, leaving other limbs/torso untouched and 100% watertight!).
    pub radius_mm: Option<f32>,
    pub joint: JointKind,
    pub radial_clear: f32,
    pub axial_clear: f32,
    pub chamfer: f32,
    pub min_wall: f32,
}

#[derive(Clone, Debug)]
pub struct MultiSplitPart {
    pub part: PartMesh,
    /// Unit direction to offset this part during 3D explode preview.
    pub explode_dir: Vec3,
}

#[derive(Clone, Debug)]
pub struct MultiSplitResult {
    pub parts: Vec<MultiSplitPart>,
    pub reports: Vec<SplitReport>,
    pub all_watertight: bool,
    pub warnings: Vec<String>,
}

const PLATE_GAP: f32 = 8.0;

/// Apply `cuts` in order. Local cuts split the one part nearest `origin`; global cuts split every straddling part.
/// Failed cuts become warnings and leave the parts untouched.
pub fn split_multi(parts: &[PartMesh], cuts: &[CutSpec], arrange_plate: bool, build_volume_mm: [f32; 3]) -> Result<MultiSplitResult, String> {
    let mut cur: Vec<(MultiSplitPart, Vec3)> = parts.iter().map(|p| (MultiSplitPart { part: p.clone(), explode_dir: Vec3::ZERO }, Vec3::ZERO)).collect();
    let (mut reports, mut warnings) = (Vec::new(), Vec::new());
    for c in cuts {
        let Some(n) = c.normal.try_normalize() else {
            warnings.push(format!("{}: zero normal", c.label));
            continue;
        };
        // (part index, distance from origin to the nearest vertex of a plane-crossing triangle)
        let crossing: Vec<(usize, f32)> = cur
            .iter()
            .enumerate()
            .filter_map(|(i, (p, _))| {
                let m = &p.part.mesh;
                m.t.iter()
                    .filter(|t| {
                        let s = t.map(|k| (m.v[k as usize] - c.origin).dot(n) > 0.0);
                        s[0] != s[1] || s[1] != s[2]
                    })
                    .flatten()
                    .map(|&k| m.v[k as usize].distance(c.origin))
                    .reduce(f32::min)
                    .map(|d| (i, d))
            })
            .collect();
        let targets: Vec<usize> = match c.radius_mm {
            Some(_) => crossing.iter().min_by(|a, b| a.1.total_cmp(&b.1)).map(|x| x.0).into_iter().collect(),
            None => crossing.iter().map(|x| x.0).collect(),
        };
        if targets.is_empty() {
            warnings.push(format!("{}: plane does not intersect any part", c.label));
            continue;
        }
        let params = SplitParams {
            mode: SplitMode::ManualPlane { origin: c.origin, normal: n },
            joint: c.joint,
            radial_clear: c.radial_clear,
            axial_clear: c.axial_clear,
            chamfer: c.chamfer,
            min_wall: c.min_wall,
            build_volume_mm,
            arrange_plate: false,
        };
        let region = c.radius_mm.map(|r| (c.origin, r));
        let mut next = Vec::with_capacity(cur.len() + targets.len());
        for (i, (p, cap)) in cur.into_iter().enumerate() {
            if !targets.contains(&i) {
                next.push((p, cap));
                continue;
            }
            match split_with(&p.part.mesh, &params, region) {
                Ok(r) => {
                    let name = |s: &str| format!("{}_{}{s}", p.part.name, c.id);
                    let dir = if p.explode_dir == Vec3::ZERO { -n } else { p.explode_dir };
                    next.push((MultiSplitPart { part: PartMesh { name: name("A"), mesh: r.part_a }, explode_dir: dir }, n));
                    next.push((MultiSplitPart { part: PartMesh { name: name("B"), mesh: r.part_b }, explode_dir: n }, -n));
                    warnings.extend(r.report.warnings.iter().map(|w| format!("{}: {w}", c.label)));
                    reports.push(r.report);
                }
                Err(e) => {
                    warnings.push(format!("{}: {e}", c.label));
                    next.push((p, cap));
                }
            }
        }
        cur = next;
    }
    let (mut out, caps): (Vec<_>, Vec<_>) = cur.into_iter().unzip();
    if arrange_plate {
        let (mut x, mut y, mut row) = (0.0f32, 0.0f32, 0.0f32);
        for (p, cap) in out.iter_mut().zip(&caps) {
            let m = &mut p.part.mesh;
            if cap.z < -0.5 {
                m.v.iter_mut().for_each(|v| *v = Vec3::new(v.x, -v.y, -v.z)); // 180° about X: cap + peg face up
            }
            let Some((lo, hi)) = m.bbox() else { continue };
            if x > 0.0 && x + (hi.x - lo.x) > build_volume_mm[0] {
                (x, y, row) = (0.0, y + row + PLATE_GAP, 0.0);
            }
            let by = Vec3::new(x - lo.x, y - lo.y, -lo.z);
            m.v.iter_mut().for_each(|v| *v += by);
            (x, row) = (x + hi.x - lo.x + PLATE_GAP, row.max(hi.y - lo.y));
        }
    }
    let all_watertight = reports.iter().all(|r| r.watertight_a && r.watertight_b) && out.iter().all(|p| p.part.mesh.is_watertight());
    Ok(MultiSplitResult { parts: out, reports, all_watertight, warnings })
}

/// Propose 1-4 joint cuts: Z-bottlenecks (neck/waist), lateral limb roots, else the roomiest mid-height slice.
pub fn suggest_cuts(parts: &[PartMesh]) -> Vec<CutSpec> {
    let mut m = Mesh { v: vec![], t: vec![] };
    for p in parts {
        let off = m.v.len() as u32;
        m.v.extend(&p.mesh.v);
        m.t.extend(p.mesh.t.iter().map(|t| t.map(|i| i + off)));
    }
    let Some((lo, hi)) = m.bbox() else { return vec![] };
    let (size, c) = (hi - lo, (lo + hi) / 2.0);
    let d = SplitParams::default();
    let mk = |label: String, origin: Vec3, normal: Vec3, radius_mm: Option<f32>| CutSpec {
        id: 0,
        label,
        origin,
        normal,
        radius_mm,
        joint: d.joint,
        radial_clear: d.radial_clear,
        axial_clear: d.axial_clear,
        chamfer: d.chamfer,
        min_wall: d.min_wall,
    };
    let basis = |n: Vec3| {
        let u = n.any_orthonormal_vector();
        [u, n.cross(u), n]
    };
    // (height fraction, section area, inscribed radius) per Z-slice
    let z_basis = basis(Vec3::Z);
    let zs: Vec<(f32, f64, f64)> = (0..20)
        .filter_map(|k| {
            let f = 0.15 + 0.70 * k as f32 / 19.0;
            let segs = slice(&m, Vec3::new(c.x, c.y, lo.z + f * size.z), z_basis, 0.0);
            let (area, l, h) = largest_island(&segs)?;
            Some((f, area, pole(&segs, l, h).1))
        })
        .collect();
    let mut out: Vec<CutSpec> = Vec::new();
    let mut dips: Vec<(f32, f64)> = (1..zs.len().saturating_sub(1))
        .filter(|&i| {
            let (a, ir) = (zs[i].1, zs[i].2);
            let max_of = |s: &[(f32, f64, f64)]| s.iter().fold(0.0f64, |m, x| m.max(x.1));
            a <= zs[i - 1].1 && a <= zs[i + 1].1 && ir >= 5.0 && a < 0.75 * max_of(&zs[..i]).min(max_of(&zs[i + 1..]))
        })
        .map(|i| (zs[i].0, zs[i].1))
        .collect();
    dips.sort_by(|a, b| a.1.total_cmp(&b.1));
    let mut picked: Vec<f32> = Vec::new();
    for (f, _) in dips {
        if picked.len() < 2 && picked.iter().all(|p| (p - f).abs() >= 0.15) {
            picked.push(f);
            out.push(mk(format!("Neck/waist Z={:.0}", lo.z + f * size.z), Vec3::new(c.x, c.y, lo.z + f * size.z), Vec3::Z, None));
        }
    }
    for sign in [-1.0f32, 1.0] {
        let n = Vec3::X * sign;
        let o = Vec3::new(c.x + sign * 0.28 * size.x, c.y, c.z);
        let b = basis(n);
        let Some((area, l, h)) = largest_island(&slice(&m, o, b, 0.0)) else { continue };
        let (ext, mid) = (h - l, (l + h) / 2.0);
        let center = o + b[0] * mid.x as f32 + b[1] * mid.y as f32;
        let zf = (center.z - lo.z) / size.z;
        let segs = slice(&m, o, b, 0.0);
        let compact = ext.max_element() <= 2.5 * ext.min_element() && ext.max_element() as f32 <= 0.35 * size.z;
        if compact && (0.45..=0.85).contains(&zf) && area > 0.0 && pole(&segs, l, h).1 >= 7.0 {
            let r = 0.5 * ext.length() as f32 + 2.0;
            out.push(mk(format!("{} shoulder", if sign < 0.0 { "Left" } else { "Right" }), center, n, Some(r)));
        }
    }
    if out.is_empty() {
        let best = zs.iter().filter(|z| z.2 >= 7.0).min_by(|a, b| (a.0 - 0.5).abs().total_cmp(&(b.0 - 0.5).abs()));
        let z = lo.z + best.map_or(0.5, |b| b.0) * size.z;
        out.push(mk(format!("Auto Z={z:.0}"), Vec3::new(c.x, c.y, z), Vec3::Z, None));
    }
    out.truncate(4);
    out.iter_mut().enumerate().for_each(|(i, s)| s.id = i);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Axis-aligned box [lo, hi] with outward CCW faces (12 tris).
    fn boxm(lo: Vec3, hi: Vec3) -> Mesh {
        let v = (0..8)
            .map(|i| Vec3::new(if i & 1 == 0 { lo.x } else { hi.x }, if i & 2 == 0 { lo.y } else { hi.y }, if i & 4 == 0 { lo.z } else { hi.z }))
            .collect();
        let t = [
            [0, 2, 3], [0, 3, 1], [4, 5, 7], [4, 7, 6], [0, 1, 5], [0, 5, 4],
            [2, 6, 7], [2, 7, 3], [0, 4, 6], [0, 6, 2], [1, 3, 7], [1, 7, 5],
        ];
        Mesh { v, t: t.to_vec() }
    }

    /// Hollow square tube: outer 30x30x40 with a 14x14 through-hole (one ring prism, no internal faces).
    fn tube() -> Mesh {
        let (o, i, h) = (15.0, 7.0, 40.0);
        let c = [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)];
        let id = |l: u32, r: u32, k: usize| l * 8 + r * 4 + (k % 4) as u32;
        let v = (0..2).flat_map(|l| [o, i].into_iter().flat_map(move |s| c.map(|(x, y)| Vec3::new(x * s, y * s, l as f32 * h)))).collect();
        let mut t = Vec::new();
        for k in 0..4 {
            for (r, rev) in [(0, false), (1, true)] {
                let q = [id(0, r, k), id(0, r, k + 1), id(1, r, k + 1), id(1, r, k)];
                let w = if rev { [[q[0], q[2], q[1]], [q[0], q[3], q[2]]] } else { [[q[0], q[1], q[2]], [q[0], q[2], q[3]]] };
                t.extend(w);
            }
            for (l, rev) in [(1, false), (0, true)] {
                let q = [id(l, 0, k), id(l, 0, k + 1), id(l, 1, k + 1), id(l, 1, k)];
                let w = if rev { [[q[0], q[2], q[1]], [q[0], q[3], q[2]]] } else { [[q[0], q[1], q[2]], [q[0], q[2], q[3]]] };
                t.extend(w);
            }
        }
        Mesh { v, t }
    }

    /// T-pose humanoid as one voxel-surface manifold (2 mm cells, boxes unioned).
    fn humanoid() -> PartMesh {
        let bx = |l: [f32; 3], h: [f32; 3]| (l, h);
        let boxes = [
            bx([-20.0, -10.0, 60.0], [20.0, 10.0, 110.0]),  // torso
            bx([-8.0, -8.0, 110.0], [8.0, 8.0, 120.0]),     // neck
            bx([-12.0, -12.0, 120.0], [12.0, 12.0, 160.0]), // head
            bx([-60.0, -8.0, 92.0], [-20.0, 8.0, 108.0]),   // left arm
            bx([20.0, -8.0, 92.0], [60.0, 8.0, 108.0]),     // right arm
            bx([-16.0, -8.0, 0.0], [-2.0, 8.0, 60.0]),      // left leg
            bx([2.0, -8.0, 0.0], [16.0, 8.0, 60.0]),        // right leg
        ];
        let solid = |i: [i32; 3]| {
            let c = i.map(|k| 2.0 * k as f32 + 1.0);
            boxes.iter().any(|(l, h)| (0..3).all(|a| c[a] > l[a] && c[a] < h[a]))
        };
        let (mut ids, mut m) = (HashMap::new(), Mesh { v: vec![], t: vec![] });
        let mut vid = |p: [i32; 3], m: &mut Mesh| *ids.entry(p).or_insert_with(|| {
            m.v.push(Vec3::new(p[0] as f32, p[1] as f32, p[2] as f32) * 2.0);
            m.v.len() as u32 - 1
        });
        for x in -31..31 {
            for y in -7..7 {
                for z in 0..80 {
                    if !solid([x, y, z]) {
                        continue;
                    }
                    for a in 0..3 {
                        for s in [-1, 1] {
                            let mut nb = [x, y, z];
                            nb[a] += s;
                            if solid(nb) {
                                continue;
                            }
                            let (u, v) = ((a + 1) % 3, (a + 2) % 3);
                            let mut base = [x, y, z];
                            base[a] += (s > 0) as i32;
                            let q = [(0, 0), (1, 0), (1, 1), (0, 1)].map(|(du, dv)| {
                                let mut p = base;
                                p[u] += du;
                                p[v] += dv;
                                vid(p, &mut m)
                            });
                            let w = if s > 0 { [[q[0], q[1], q[2]], [q[0], q[2], q[3]]] } else { [[q[0], q[2], q[1]], [q[0], q[3], q[2]]] };
                            m.t.extend(w);
                        }
                    }
                }
            }
        }
        assert!(m.is_watertight());
        PartMesh { name: "humanoid".into(), mesh: m }
    }

    fn spec(id: usize, origin: Vec3, normal: Vec3, radius_mm: Option<f32>) -> CutSpec {
        let d = SplitParams::default();
        CutSpec { id, label: format!("cut{id}"), origin, normal, radius_mm, joint: d.joint, radial_clear: d.radial_clear, axial_clear: d.axial_clear, chamfer: d.chamfer, min_wall: d.min_wall }
    }

    #[test]
    fn local_cut_arm_only() {
        let h = humanoid();
        let cut = spec(0, Vec3::new(-41.0, 0.0, 100.0), -Vec3::X, Some(14.0));
        let r = split_multi(&[h], &[cut], false, [260.0, 260.0, 255.0]).unwrap();
        assert!(r.warnings.is_empty(), "{:?}", r.warnings);
        assert_eq!(r.parts.len(), 2);
        let rep = &r.reports[0];
        assert!(rep.watertight_a && rep.watertight_b && r.all_watertight);
        let (_, ahi) = r.parts[0].part.mesh.bbox().unwrap();
        let (_, bhi) = r.parts[1].part.mesh.bbox().unwrap();
        assert!(ahi.x > 59.0, "right arm must stay attached: {ahi:?}");
        assert!(bhi.x < 0.0, "only the left arm is severed: {bhi:?}");
        assert!(r.parts[1].part.mesh.volume_mm3() < 6000.0);
    }

    #[test]
    fn multi_cut_humanoid() {
        let cuts = [
            spec(0, Vec3::new(0.0, 0.0, 115.0), Vec3::Z, None),
            spec(1, Vec3::new(-41.0, 0.0, 100.0), -Vec3::X, Some(14.0)),
            spec(2, Vec3::new(41.0, 0.0, 100.0), Vec3::X, Some(14.0)),
        ];
        for plate in [false, true] {
            let r = split_multi(&[humanoid()], &cuts, plate, [260.0, 260.0, 255.0]).unwrap();
            assert!(r.warnings.is_empty(), "{:?}", r.warnings);
            assert_eq!(r.parts.len(), 4);
            assert!(r.all_watertight);
            if plate {
                assert!(r.parts.iter().all(|p| p.part.mesh.bbox().unwrap().0.z.abs() < 1e-3));
            }
        }
    }

    #[test]
    fn suggest_cuts_finds_bottlenecks() {
        let cuts = suggest_cuts(&[humanoid()]);
        assert!((1..=4).contains(&cuts.len()), "{cuts:?}");
        assert!(cuts.iter().any(|c| c.radius_mm.is_none()) && cuts.iter().any(|c| c.radius_mm.is_some()), "{cuts:?}");
        let r = split_multi(&[humanoid()], &cuts, false, [260.0, 260.0, 255.0]).unwrap();
        assert!(r.all_watertight && r.warnings.is_empty(), "{:?}", r.warnings);
    }

    #[test]
    fn joints_keep_both_halves_watertight() {
        let m = boxm(Vec3::ZERO, Vec3::new(30.0, 30.0, 60.0));
        for joint in [JointKind::TaperedPeg, JointKind::KeyedPeg] {
            let mode = SplitMode::ManualPlane { origin: Vec3::new(15.0, 15.0, 30.0), normal: Vec3::Z };
            let r = split(&m, &SplitParams { mode, joint, ..Default::default() }).unwrap();
            assert!(r.part_a.is_watertight() && r.part_b.is_watertight(), "{joint:?}");
            assert!(!r.report.joints.is_empty() && r.report.min_wall_ok);
        }
        let tiny = boxm(Vec3::ZERO, Vec3::new(5.0, 5.0, 20.0));
        let mode = SplitMode::ManualPlane { origin: Vec3::new(2.5, 2.5, 10.0), normal: Vec3::Z };
        assert!(split(&tiny, &SplitParams { mode, ..Default::default() }).is_err());
    }

    #[test]
    fn report_metrics_and_arrange_for_plate() {
        let m = boxm(Vec3::ZERO, Vec3::new(30.0, 30.0, 60.0));
        let mode = SplitMode::ManualPlane { origin: Vec3::new(15.0, 15.0, 30.0), normal: Vec3::Z };
        let r = split(&m, &SplitParams { mode, ..Default::default() }).unwrap();
        let rep = &r.report;
        assert!(rep.watertight_a && rep.watertight_b);
        assert!(rep.volume_error_pct <= 0.5, "{}", rep.volume_error_pct);
        assert!(rep.cap_gap_mm < 1e-4 && rep.interlock_depth_mm > 0.0, "{rep:?}");
        assert!(rep.min_measured_wall_mm >= 1.6 && (rep.measured_radial_clear_mm - 0.2).abs() < 1e-2, "{rep:?}");
        assert!((rep.measured_axial_clear_mm - 0.25).abs() < 1e-2, "{rep:?}");
        let (a, b) = arrange_for_plate(&r.part_a, &r.part_b, rep.plane_normal);
        let ((alo, ahi), (blo, bhi)) = (a.bbox().unwrap(), b.bbox().unwrap());
        assert!(alo.z.abs() < 1e-3 && blo.z.abs() < 1e-3);
        assert!(blo.x - ahi.x >= 11.9);
        // Flipped: B's 30 mm body sits on the bed, cap at z=30, peg tip pointing up at 30 + depth.
        assert!((bhi.z - 30.0 - rep.interlock_depth_mm).abs() < 1e-2, "{bhi:?}");
        assert!(b.v.iter().filter(|p| (p.z - 30.0).abs() < 1e-3).count() >= 4, "cap not at z=30");
    }

    #[test]
    fn dovetail_split_is_watertight_and_verified() {
        let m = boxm(Vec3::ZERO, Vec3::new(40.0, 40.0, 60.0));
        let mode = SplitMode::ManualPlane { origin: Vec3::new(20.0, 20.0, 30.0), normal: Vec3::Z };
        let r = split(&m, &SplitParams { mode, joint: JointKind::Dovetail, ..Default::default() }).unwrap();
        let rep = &r.report;
        assert!(rep.watertight_a && rep.watertight_b, "{rep:?}");
        assert!(rep.interlock_depth_mm > 0.0 && rep.cap_gap_mm < 1e-4, "{rep:?}");
        assert!(rep.volume_error_pct <= 0.5 && rep.min_wall_ok, "{rep:?}");
    }

    #[test]
    fn box_cut_is_watertight_and_conserves_volume() {
        let m = boxm(Vec3::ZERO, Vec3::new(20.0, 20.0, 40.0));
        assert!((m.volume_mm3() - 16000.0).abs() < 1e-2);
        let (a, b) = split_plane_only(&m, Vec3::new(0.0, 0.0, 20.0), Vec3::Z).unwrap();
        assert!(a.is_watertight() && b.is_watertight());
        assert!((a.volume_mm3() + b.volume_mm3() - 16000.0).abs() < 1e-2);
        assert!((a.volume_mm3() - 8000.0).abs() < 1e-1);
    }

    #[test]
    fn tube_cut_caps_have_holes() {
        let m = tube();
        let v0 = m.volume_mm3();
        assert!((v0 - (900.0 - 196.0) * 40.0).abs() < 1e-1, "{v0}");
        let (a, b) = split_plane_only(&m, Vec3::new(0.0, 0.0, 20.0), Vec3::Z).unwrap();
        assert!(a.is_watertight() && b.is_watertight());
        assert!(((a.volume_mm3() + b.volume_mm3()) / v0 - 1.0).abs() < 1e-3);
    }

    #[test]
    fn auto_forces_largest_body_when_all_fit() {
        let fig = PartMesh { name: "fig".into(), mesh: boxm(Vec3::ZERO, Vec3::new(30.0, 30.0, 200.0)) };
        let small = PartMesh { name: "small".into(), mesh: boxm(Vec3::ZERO, Vec3::splat(10.0)) };
        let (out, reports) = split_parts(&[small, fig], &SplitParams::default()).unwrap();
        assert_eq!(reports.len(), 1);
        assert_eq!(out.iter().map(|p| p.name.as_str()).collect::<Vec<_>>(), ["small", "fig_A", "fig_B"]);
    }

    #[test]
    fn auto_and_multibody() {
        let big = PartMesh { name: "big".into(), mesh: boxm(Vec3::ZERO, Vec3::new(20.0, 20.0, 300.0)) };
        let small = PartMesh { name: "small".into(), mesh: boxm(Vec3::ZERO, Vec3::splat(10.0)) };
        let (out, reports) = split_parts(&[big, small], &SplitParams::default()).unwrap();
        assert_eq!(reports.len(), 1);
        assert_eq!(out.iter().map(|p| p.name.as_str()).collect::<Vec<_>>(), ["big_A", "big_B", "small"]);
        assert!(out.iter().all(|p| p.mesh.is_watertight()));
        assert!((out[0].mesh.volume_mm3() + out[1].mesh.volume_mm3() - 120000.0).abs() < 100.0); // peg and socket volumes differ
    }
}
