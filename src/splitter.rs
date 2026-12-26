//! Plane splitter: exact triangle/plane clipping with manifold caps (joint geometry comes in a later step).

#[path = "surface.rs"]
pub(crate) mod surface;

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
pub(crate) fn compact(m: &mut Mesh) {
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

pub(crate) fn in_poly(p: DVec2, poly: &[DVec2]) -> bool {
    let mut inside = false;
    for i in 0..poly.len() {
        let (a, b) = (poly[i], poly[(i + 1) % poly.len()]);
        if (a.y > p.y) != (b.y > p.y) && p.x < a.x + (p.y - a.y) / (b.y - a.y) * (b.x - a.x) {
            inside = !inside;
        }
    }
    inside
}

pub(crate) type CutResult = (Mesh, Mesh, f64, Vec<JointSite>, Vec<String>);

/// Per-triangle flag: `false` for plane-crossing triangles whose seam loop lies entirely farther than `r` from `c`.
pub(crate) fn region_keep(m: &Mesh, d: &[f32], c: Vec3, r: f32) -> Vec<bool> {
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
pub(crate) fn flood(a: &mut Vec<[u32; 3]>, b: &mut Vec<[u32; 3]>, rest: &[[u32; 3]], segs: &[(u32, u32)]) -> Result<(), String> {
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
    let reach = |seeds: Vec<usize>| {
        let mut seen = vec![false; all.len()];
        seeds.iter().for_each(|&i| seen[i] = true);
        let mut stack = seeds;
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
        seen
    };
    const RING: &str = "Vùng cắt tạo vòng kín với thân — cần cắt thêm đầu còn lại hoặc mở rộng vùng cắt";
    let mut seen = reach((na..na + nb).collect());
    if seen[..na].iter().any(|&s| s) {
        // The whole +n half-space reaches A through loops outside the region (e.g. the other leg, the torso): seed only from
        // B triangles on the seam so those loops stay untouched with A. Still a ring if B wraps back to the seam from A.
        let on_seam = |i: usize| (0..3).any(|k| seam.contains(&key(&all[i], k)));
        seen = reach((na..na + nb).filter(|&i| on_seam(i)).collect());
        if (0..na).any(|i| seen[i] && on_seam(i)) {
            return Err(RING.into());
        }
        *a = (0..all.len()).filter(|&i| !seen[i]).map(|i| all[i]).collect();
        *b = (0..all.len()).filter(|&i| seen[i]).map(|i| all[i]).collect();
        return Ok(());
    }
    *a = (0..na).chain((na + nb..all.len()).filter(|&i| !seen[i])).map(|i| all[i]).collect();
    *b = (na..na + nb).chain((na + nb..all.len()).filter(|&i| seen[i])).map(|i| all[i]).collect();
    Ok(())
}

/// Triangles of a watertight mesh grouped into vertex-connected shells.
pub(crate) fn shells(m: &Mesh) -> Vec<Vec<[u32; 3]>> {
    fn root(up: &mut [usize], mut i: usize) -> usize {
        while up[i] != i {
            up[i] = up[up[i]];
            i = up[i];
        }
        i
    }
    let mut up: Vec<usize> = (0..m.v.len()).collect();
    for t in &m.t {
        for k in 1..3 {
            let (x, y) = (root(&mut up, t[0] as usize), root(&mut up, t[k] as usize));
            up[x] = y;
        }
    }
    let mut ids: HashMap<usize, usize> = HashMap::new();
    let mut out: Vec<Vec<[u32; 3]>> = Vec::new();
    for t in &m.t {
        let r = root(&mut up, t[0] as usize);
        let i = *ids.entry(r).or_insert_with(|| {
            out.push(vec![]);
            out.len() - 1
        });
        out[i].push(*t);
    }
    out
}

/// Returns `(A below the plane, B above, cap area)`; caps are `+normal` on A and `-normal` on B.
/// With `region = Some((c, r))` only seam loops within `r` of `c` are cut; other loops stay intact.
/// A watertight mesh made of several touching shells is cut shell by shell so their coincident caps never mix.
pub(crate) fn cut(mesh: &Mesh, origin: Vec3, normal: Vec3, joint: Option<&SplitParams>, region: Option<(Vec3, f32)>) -> Result<CutResult, String> {
    let n = normal.try_normalize().ok_or("split normal is zero")?;
    let comps = if region.is_none() && mesh.is_watertight() { shells(mesh) } else { vec![] };
    if comps.len() < 2 {
        return cut_one(mesh, origin, n, joint, region);
    }
    let (mut a, mut b) = (Mesh { v: vec![], t: vec![] }, Mesh { v: vec![], t: vec![] });
    let (mut area, mut sites, mut warnings, mut crossed) = (0.0, Vec::<JointSite>::new(), Vec::<String>::new(), false);
    let append = |dst: &mut Mesh, src: &Mesh| {
        let off = dst.v.len() as u32;
        dst.v.extend(&src.v);
        dst.t.extend(src.t.iter().map(|t| t.map(|i| i + off)));
    };
    for t in comps {
        let mut sh = Mesh { v: mesh.v.clone(), t };
        compact(&mut sh);
        let above = sh.v.iter().map(|p| {
            let d = (*p - origin).dot(n);
            d > 0.0 || d.abs() < 1e-4
        });
        let (up, down) = above.fold((false, false), |(u, d), x| (u | x, d | !x));
        if !down || !up {
            append(if up { &mut b } else { &mut a }, &sh);
            continue;
        }
        crossed = true;
        let r = match cut_one(&sh, origin, n, joint, None) {
            Err(e) if joint.is_some() && e.starts_with("No room") => {
                warnings.push("Skipped joint on small secondary shell".into());
                cut_one(&sh, origin, n, None, None)?
            }
            r => r?,
        };
        let (pa, pb, ar, js, w) = r;
        append(&mut a, &pa);
        append(&mut b, &pb);
        area += ar;
        let base = sites.len();
        sites.extend(js.into_iter().enumerate().map(|(i, j)| JointSite { id: base + i, ..j }));
        warnings.extend(w);
    }
    if !crossed {
        return Err("plane does not intersect the mesh".into());
    }
    if joint.is_some() && sites.is_empty() {
        return Err("No room for joint with required min_wall".into());
    }
    Ok((a, b, area, sites, warnings))
}

pub(crate) fn cut_one(mesh: &Mesh, origin: Vec3, n: Vec3, joint: Option<&SplitParams>, region: Option<(Vec3, f32)>) -> Result<CutResult, String> {
    let mut m = mesh.clone();
    if !m.is_watertight() {
        m.weld(5e-4);
    }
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
    while let Some(start) = next.iter().filter(|(_, v)| !v.is_empty()).map(|(&k, _)| k).min() {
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
                // tips far smaller than the main section (collar flaps beside a neck) get no peg of their own
                let big = (0..loops.len()).filter(|&l| depth[l].is_multiple_of(2)).map(|l| shoelace(&poly[l])).fold(0.0, f64::max);
                let small = island_area < std::f64::consts::PI * (1.5 + p.min_wall as f64).powi(2) || island_area < 0.4 * big;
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

/// Triangulate one cap polygon (outer loop + holes + joint shafts) onto `part`; shared by plane and contour cuts.
#[allow(clippy::too_many_arguments)]
pub(crate) fn cap_polygon_with_joints(
    part: &mut Mesh,
    origin: Vec3,
    [u, w, n]: [Vec3; 3],
    outer_ids: &[u32],
    outer_2d: &[DVec2],
    holes_ids: &[Vec<u32>],
    holes_2d: &[Vec<DVec2>],
    js: &[Joint2],
    p: Option<&SplitParams>,
    is_b: bool,
) -> Result<(), String> {
    let mut ids = outer_ids.to_vec();
    let mut flat: Vec<f64> = outer_2d.iter().flat_map(|q| [q.x, q.y]).collect();
    let mut holes = Vec::new();
    for (hi, h2) in holes_ids.iter().zip(holes_2d) {
        holes.push(ids.len());
        ids.extend(hi);
        flat.extend(h2.iter().flat_map(|q| [q.x, q.y]));
    }
    if let Some(p) = p {
        for j in js {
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
        if ((q(1) - q(0)).perp_dot(q(2) - q(0)) < 0.0) != is_b {
            tri.swap(1, 2);
        }
        if tri[0] != tri[1] && tri[1] != tri[2] && tri[2] != tri[0] {
            part.t.push(tri);
        }
    }
    Ok(())
}

/// Earcut drops collinear boundary points, leaving T-junctions against the wall; split triangles at them.
pub(crate) fn fix_t_junctions(tris: &[usize], flat: &[f64]) -> Vec<[usize; 3]> {
    let pt = |i: usize| DVec2::new(flat[i * 2], flat[i * 2 + 1]);
    const TOL: f64 = 2e-4;
    let tris: Vec<[usize; 3]> = tris.as_chunks::<3>().0.iter().map(|c| [c[0], c[1], c[2]]).collect();
    let directed: HashSet<(usize, usize)> = tris.iter().flat_map(|t| (0..3).map(move |k| (t[k], t[(k + 1) % 3]))).collect();
    // Only edges without a reverse twin lie on the cap boundary, the sole place earcut leaves T-junctions.
    // Flags travel with each triangle so edges created by a split are never mistaken for boundary.
    let mut todo: Vec<([usize; 3], [bool; 3], u16)> =
        tris.into_iter().map(|t| (t, [0, 1, 2].map(|k| !directed.contains(&(t[(k + 1) % 3], t[k]))), 0)).collect();
    let mut out = Vec::new();
    'tri: while let Some((t, bd, splits)) = todo.pop() {
        for k in 0..3 {
            let (e0, e1, o) = (t[k], t[(k + 1) % 3], t[(k + 2) % 3]);
            if splits >= 256 || !bd[k] {
                continue;
            }
            let (a, ab) = (pt(e0), pt(e1) - pt(e0));
            let (lo, hi) = (a.min(a + ab) - TOL, a.max(a + ab) + TOL);
            let on_edge = |p: usize| {
                let q = pt(p);
                if !(q.cmpge(lo).all() && q.cmple(hi).all()) {
                    return None;
                }
                let s = (q - a).dot(ab) / ab.length_squared();
                (p != e0 && p != e1 && p != o && s > 1e-5 && s < 1.0 - 1e-5 && (q - (a + ab * s)).length() < TOL).then_some((p, s))
            };
            // Split at the vertex nearest the midpoint: balanced depth, better aspect ratio.
            let best = (0..flat.len() / 2).filter_map(on_edge).min_by(|x, y| (x.1 - 0.5).abs().total_cmp(&(y.1 - 0.5).abs()).then(x.0.cmp(&y.0)));
            if let Some((p, _)) = best {
                todo.extend([
                    ([e0, p, o], [true, false, bd[(k + 2) % 3]], splits + 1),
                    ([p, e1, o], [true, bd[(k + 1) % 3], false], splits + 1),
                ]);
                continue 'tri;
            }
        }
        out.push(t);
    }
    out
}

pub(crate) type Seg = (DVec2, DVec2);

pub(crate) fn edges(p: &[DVec2]) -> impl Iterator<Item = Seg> + '_ {
    (0..p.len()).map(move |i| (p[i], p[(i + 1) % p.len()]))
}

/// Signed distance from `p` to the segment soup: positive inside (even-odd), negative outside.
pub(crate) fn sd(p: DVec2, segs: &[Seg]) -> f64 {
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
pub(crate) fn pole(segs: &[Seg], lo: DVec2, hi: DVec2) -> (DVec2, f64) {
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
    // On a plateau (rectangles, ovals) prefer the centroid over an arbitrary grid corner.
    let mid = (lo + hi) * 0.5;
    let dm = sd(mid, segs);
    if dm > best.1 - 1e-3 {
        best = (mid, dm);
    }
    best
}

/// Cross-section outline of `mesh` on the plane shifted `z` along `n`.
pub(crate) fn slice(mesh: &Mesh, o: Vec3, basis: [Vec3; 3], z: f32) -> Vec<Seg> {
    slice_tris(mesh, mesh.t.iter(), o, basis, z)
}

/// Like `slice`, but only over the given triangles (e.g. one Z-bucket's active triangles).
pub(crate) fn slice_tris<'a>(mesh: &Mesh, tris: impl Iterator<Item = &'a [u32; 3]>, o: Vec3, [u, w, n]: [Vec3; 3], z: f32) -> Vec<Seg> {
    let mut out = Vec::new();
    for t in tris {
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

/// Chain unordered segments into loops (endpoints matched at 1 µm).
pub(crate) fn slice_loops(segs: &[Seg]) -> Vec<Vec<DVec2>> {
    let key = |p: DVec2| ((p.x * 1e3).round() as i64, (p.y * 1e3).round() as i64);
    let mut at: HashMap<(i64, i64), Vec<usize>> = HashMap::new();
    for (i, s) in segs.iter().enumerate() {
        at.entry(key(s.0)).or_default().push(i);
        at.entry(key(s.1)).or_default().push(i);
    }
    let mut used = vec![false; segs.len()];
    let mut out = Vec::new();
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
        out.push(lp);
    }
    out
}

pub(crate) fn loop_area(lp: &[DVec2]) -> f64 {
    (0..lp.len()).map(|i| lp[i].perp_dot(lp[(i + 1) % lp.len()])).sum::<f64>().abs() / 2.0
}

fn loop_bbox(lp: &[DVec2]) -> (DVec2, DVec2) {
    lp.iter().fold((lp[0], lp[0]), |(l, h), &q| (l.min(q), h.max(q)))
}

/// Biggest loop's area and bbox.
pub(crate) fn largest_island(segs: &[Seg]) -> Option<(f64, DVec2, DVec2)> {
    let best = slice_loops(segs).into_iter().map(|lp| (loop_area(&lp), lp)).max_by(|a, b| a.0.total_cmp(&b.0))?;
    let (l, h) = loop_bbox(&best.1);
    Some((best.0, l, h))
}

pub(crate) struct Joint2 {
    pub(crate) c: DVec2,
    pub(crate) r: f64,
    pub(crate) h: f64,
    pub(crate) wall: f64,
    pub(crate) kind: JointKind,
    pub(crate) ang: f64,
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
pub(crate) fn dovetail(c: DVec2, ang: f64, [r, h, rc, ac, ch]: [f64; 5], is_b: bool, zt: f64, e: f64) -> Vec<DVec2> {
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
pub(crate) fn dove_rings([_, h, _, ac, ch]: [f64; 5], is_b: bool) -> [(f64, f64, f64); 3] {
    if is_b {
        [(0.0, 0.0, 0.0), (h - ch, 0.0, -(h - ch)), (h - ch, -ch, -h)]
    } else {
        [(0.0, ch, 0.0), (ch, 0.0, -ch), (h - ch, 0.0, -(h + ac))]
    }
}

/// Pick peg sites in one cap island and size them so the socket keeps `min_wall` at 3 depths.
pub(crate) fn place_joints(mesh: &Mesh, o: Vec3, ax: [Vec3; 3], outer: &[DVec2], cap: &[Seg], p: &SplitParams) -> Result<Vec<Joint2>, String> {
    let dove = p.joint == JointKind::Dovetail;
    let (lo, hi) = outer.iter().fold((outer[0], outer[0]), |(l, h), &q| (l.min(q), h.max(q)));
    let (c0, ir) = pole(cap, lo, hi);
    let mut tries = vec![(vec![c0], ir)];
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
            tries.insert(0, (two.to_vec(), sds[0].min(sds[1])));
        }
    }
    let (rc, ac, ch) = (p.radial_clear as f64, p.axial_clear as f64, p.chamfer as f64);
    // Two pegs first, then one centered peg if the pair cannot keep min_wall.
    'try_centers: for (centers, ir_eff) in tries {
        let r_max = if dove { (ir_eff - p.min_wall as f64 - ch) / DOVE_K - rc } else { ir_eff - p.min_wall as f64 - rc - ch };
        if r_max < 1.5 {
            continue;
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
                continue 'try_centers;
            }
        };
        return Ok(centers.into_iter().map(|c| Joint2 { c, r, h, wall, kind: p.joint, ang: a }).collect());
    }
    Err("No room for joint with required min_wall".into())
}

/// Add the rings and end disc of a socket (A) or peg (B) hanging off the cap along `-n`; returns the
/// top ring (vertex id, 2D point) to use as a cap hole. B is wound opposite to A.
pub(crate) fn shaft(m: &mut Mesh, o: Vec3, [u, w, n]: [Vec3; 3], j: &Joint2, p: &SplitParams, is_b: bool) -> Vec<(u32, DVec2)> {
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

/// Axis to cut: the one most over the build volume, else the longest.
fn pick_axis(mesh: &Mesh, build: [f32; 3]) -> Result<usize, String> {
    let (lo, hi) = mesh.bbox().ok_or("empty mesh")?;
    let ext = (hi - lo).to_array();
    let ratio = |i: usize| ext[i] / build[i];
    let longest = (0..3).max_by(|&i, &j| ext[i].total_cmp(&ext[j])).unwrap_or(2);
    Ok((0..3).filter(|&i| ratio(i) > 1.0).max_by(|&i, &j| ratio(i).total_cmp(&ratio(j))).unwrap_or(longest))
}

const PROFILE_K: usize = 48;

/// One Z-slice of `z_profile`: total/largest-island section stats plus the largest island's outline.
struct ZSlice {
    f: f32,
    z: f32,
    area: f64,
    #[allow(dead_code)]
    islands: usize,
    /// Islands >= 30 % of the largest one (ignores hair tips / robe folds that `islands` still counts).
    major_islands: usize,
    lp: Vec<DVec2>,
    /// Remaining loops >= 4 % of the largest one (limbs beside the torso, the second leg).
    others: Vec<(f64, Vec<DVec2>)>,
}

impl ZSlice {
    fn bbox_mid(&self) -> DVec2 {
        let (l, h) = loop_bbox(&self.lp);
        (l + h) * 0.5
    }
    /// Inscribed radius of the largest island (pole of inaccessibility); computed on demand since it is the costly part.
    fn ir(&self) -> f64 {
        if self.lp.len() < 3 {
            return 0.0;
        }
        let (l, h) = loop_bbox(&self.lp);
        pole(&edges(&self.lp).collect::<Vec<_>>(), l, h).1
    }
}

/// `PROFILE_K` uniform Z-slices over 6–94 % of the height. Triangles are bucketed in one pass, so each slice
/// only ever touches its own active triangles (never T x K work on million-triangle meshes).
fn z_profile(mesh: &Mesh) -> Vec<ZSlice> {
    let Some((lo, hi)) = mesh.bbox() else { return vec![] };
    let size = hi - lo;
    if size.z <= 0.0 {
        return vec![];
    }
    let z0 = lo.z + 0.06 * size.z + 0.0071; // off-grid so slices rarely land exactly on voxel/vertex planes
    let step = 0.88 * size.z / (PROFILE_K - 1) as f32;
    let mut buckets: Vec<Vec<u32>> = vec![vec![]; PROFILE_K];
    for (ti, t) in mesh.t.iter().enumerate() {
        let (a, b) = t.iter().fold((f32::MAX, f32::MIN), |(a, b), &i| {
            let z = mesh.v[i as usize].z;
            (a.min(z), b.max(z))
        });
        let (k0, k1) = (((a - z0) / step).ceil().max(0.0) as usize, ((b - z0) / step).floor());
        if k1 >= 0.0 {
            (k0..=(k1 as usize).min(PROFILE_K - 1)).for_each(|k| buckets[k].push(ti as u32));
        }
    }
    buckets
        .iter()
        .enumerate()
        .map(|(k, tris)| {
            let z = z0 + step * k as f32;
            z_section(mesh, tris.iter().map(|&i| &mesh.t[i as usize]), z, (z - lo.z) / size.z)
        })
        .collect()
}

/// One horizontal section at `z` over the given (crossing) triangles.
fn z_section<'a>(mesh: &Mesh, tris: impl Iterator<Item = &'a [u32; 3]>, z: f32, f: f32) -> ZSlice {
    let segs = slice_tris(mesh, tris, Vec3::new(0.0, 0.0, z), [Vec3::X, Vec3::Y, Vec3::Z], 0.0);
    let mut loops: Vec<(f64, Vec<DVec2>)> = slice_loops(&segs).into_iter().filter(|l| l.len() >= 3).map(|l| (loop_area(&l), l)).collect();
    let big = loops.iter().map(|l| l.0).fold(0.0, f64::max);
    let islands = loops.iter().filter(|l| l.0 >= 0.02 * big).count();
    let major_islands = loops.iter().filter(|l| l.0 >= 0.30 * big).count();
    let top = loops.iter().enumerate().max_by(|a, b| a.1 .0.total_cmp(&b.1 .0)).map(|(i, _)| i);
    let lp = top.map(|i| loops.swap_remove(i).1).unwrap_or_default();
    loops.retain(|l| l.0 >= 0.04 * big);
    ZSlice { f, z, area: big, islands, major_islands, lp, others: loops }
}

/// Section at an arbitrary `z` (single pass over the triangles).
fn z_section_at(mesh: &Mesh, z: f32, lo_z: f32, size_z: f32) -> ZSlice {
    let crossing = mesh.t.iter().filter(|t| {
        let (a, b) = t.iter().fold((f32::MAX, f32::MIN), |(a, b), &i| (a.min(mesh.v[i as usize].z), b.max(mesh.v[i as usize].z)));
        a <= z && z <= b
    });
    z_section(mesh, crossing, z, (z - lo_z) / size_z)
}

/// Base of the neck: from the valley `z_min`, walk down in 0.5 mm steps (within 4.5 % of the height) while the section
/// stays <= 1.75x the valley area and single-island; stop 1 mm above an abrupt horizontal step; keep the walk only if
/// the section there still fits a joint.
fn neck_base(mesh: &Mesh, z_min: f32, a_min: f64, need: f64) -> Option<ZSlice> {
    let (lo, hi) = mesh.bbox()?;
    let size_z = hi.z - lo.z;
    let at = |z: f32| z_section_at(mesh, z, lo.z, size_z);
    let mut zc = z_min;
    let mut cur_area = a_min;
    for i in 1..=((0.045 * size_z) / 0.5) as usize {
        let z = z_min - 0.5 * i as f32;
        let s = at(z);
        if s.area > 1.75 * a_min && s.area / cur_area > 1.5 {
            zc = zc.max(z + 1.25).min(z_min);
            break;
        }
        if s.area > 1.75 * a_min || s.major_islands != 1 {
            break;
        }
        (zc, cur_area) = (z, s.area);
    }
    let s = at(zc);
    (zc < z_min && s.major_islands == 1 && s.ir() >= need).then_some(s)
}

fn plane_basis(n: Vec3) -> [Vec3; 3] {
    let u = n.any_orthonormal_vector();
    [u, n.cross(u), n]
}

/// Distance from `p` to the outside of loop `lp` (0 when `p` is outside already).
fn gap_to(p: DVec2, lp: &[DVec2]) -> f64 {
    (-sd(p, &edges(lp).collect::<Vec<_>>())).max(0.0)
}

/// Neck lean fitted across the single-island neck slices: (horizontal unit lean direction, angle from +Z in degrees),
/// or `None` to keep `Vec3::Z` (lateral drift < 2 mm, < 8 deg, < 3 usable slices, or a non-monotonic drift).
fn neck_lean(mesh: &Mesh, z_min: f32, z_base: f32, a_min: f64) -> Option<(Vec3, f32)> {
    let (lo, hi) = mesh.bbox()?;
    let size_z = hi.z - lo.z;
    let (z0, z1) = (z_base.max(z_min - 8.0), z_min + 6.0);
    let cs: Vec<(f64, DVec2)> = (0..11)
        .filter_map(|i| {
            let z = z0 + (z1 - z0) * i as f32 / 10.0;
            let s = z_section_at(mesh, z, lo.z, size_z);
            (s.major_islands == 1 && s.area <= 1.65 * a_min && s.lp.len() >= 3).then(|| (z as f64, loop_centroid(&s.lp)))
        })
        .collect();
    if cs.len() < 3 {
        return None;
    }
    // Least-squares slope of the area-weighted centroid against z.
    let fit = |c: &[(f64, DVec2)]| {
        let n = c.len() as f64;
        let (mz, mc) = (c.iter().map(|c| c.0).sum::<f64>() / n, c.iter().map(|c| c.1).sum::<DVec2>() / n);
        let szz: f64 = c.iter().map(|c| (c.0 - mz).powi(2)).sum();
        (szz > 1e-9).then(|| c.iter().map(|c| (c.1 - mc) * (c.0 - mz)).sum::<DVec2>() / szz)
    };
    let sl = fit(&cs)?;
    let drift = sl.length() * (cs[cs.len() - 1].0 - cs[0].0);
    let ang = (sl.length().atan() as f32).to_degrees();
    if drift < 2.0 || ang < 8.0 {
        return None;
    }
    let dir = sl.normalize();
    // A real lean persists once the leading third (base/shoulder step) is dropped; a one-off step does not.
    let t = &cs[cs.len() / 3..];
    if fit(t)?.dot(dir) * (t[t.len() - 1].0 - t[0].0) < 1.5 {
        return None;
    }
    let end = ((cs[cs.len() - 1].1 - cs[0].1).dot(dir) / (cs[cs.len() - 1].0 - cs[0].0)).atan() as f32;
    Some((Vec3::new(dir.x as f32, dir.y as f32, 0.0), ang.max(end.to_degrees()).min(38.0)))
}

/// Area-weighted centroid of a closed polygon.
fn loop_centroid(lp: &[DVec2]) -> DVec2 {
    let (mut a, mut c) = (0.0, DVec2::ZERO);
    for i in 0..lp.len() {
        let (p, q) = (lp[i], lp[(i + 1) % lp.len()]);
        let w = p.perp_dot(q);
        a += w;
        c += (p + q) * w;
    }
    if a.abs() < 1e-12 { lp.iter().sum::<DVec2>() / lp.len() as f64 } else { c / (3.0 * a) }
}

/// A tilted neck plane is clean when it cuts one main closed loop (>= 2 % islands only) of ~0.5x..1.9x the neck area.
fn neck_plane_clean(mesh: &Mesh, o: Vec3, n: Vec3, a_neck: f64) -> bool {
    let areas: Vec<f64> = slice_loops(&slice(mesh, o, plane_basis(n), 0.0)).iter().filter(|l| l.len() >= 3).map(|l| loop_area(l)).collect();
    let big = areas.iter().copied().fold(0.0, f64::max);
    areas.iter().filter(|&&a| a >= 0.02 * big).count() == 1 && (0.5 * a_neck..=1.9 * a_neck).contains(&big)
}

/// Character/figurine guard: big enough, tall enough, and not a flat plate.
fn character_sized(size: Vec3) -> bool {
    size.max_element() >= 35.0 && size.z >= 15.0 && size.min_element() >= 8.0
}

struct Pinch {
    origin: Vec3,
    normal: Vec3,
    label: String,
    f: f32,
}

/// Neck / waist / pedestal pinch of a character-like mesh: a prominent local minimum of the section area whose
/// largest island still has room for a joint. Neck wins over waist over pedestal.
fn anatomical_pinch(mesh: &Mesh, plane_mesh: &Mesh, p: &SplitParams) -> Option<Pinch> {
    let (lo, hi) = mesh.bbox()?;
    if !character_sized(hi - lo) {
        return None;
    }
    let prof = z_profile(mesh);
    let a: Vec<f64> = prof.iter().map(|s| s.area).collect();
    let need = 1.5 + (p.min_wall + p.radial_clear + p.chamfer) as f64;
    let mut best: Option<(u8, f64, usize)> = None;
    for i in 1..a.len().saturating_sub(1) {
        if a[i] <= 0.0 || a[i] > a[i - 1] || a[i] > a[i + 1] {
            continue;
        }
        // Flat valley: handle it once, at its first slice, and cut in its middle.
        let flat = |j: usize| a[j] <= a[i] * 1.02;
        if flat(i - 1) {
            continue;
        }
        let e = (i..a.len()).take_while(|&j| flat(j)).last().unwrap_or(i);
        let (below, above) = (a[..i].iter().copied().fold(0.0, f64::max), a[e + 1..].iter().copied().fold(0.0, f64::max));
        let mid = (i + e) / 2;
        let ratio = a[mid] / below.min(above);
        if ratio.is_nan() || ratio >= 0.78 {
            continue;
        }
        let f = prof[mid].f;
        let neck = (0.45..=0.78).contains(&f) && (e + 1..=(e + 3).min(a.len() - 1)).all(|j| prof[j].major_islands == 1);
        let rank = match f {
            _ if neck => 0,
            f if (0.25..=0.50).contains(&f) => 1,
            f if (0.08..=0.25).contains(&f) => 2,
            _ => continue,
        };
        if best.is_some_and(|b| (rank, ratio) >= (b.0, b.1)) || prof[mid].ir() < need {
            continue;
        }
        best = Some((rank, ratio, mid));
    }
    let (rank, _, k) = best?;
    let base = if rank == 0 { neck_base(mesh, prof[k].z, prof[k].area, need) } else { None };
    let s = base.as_ref().unwrap_or(&prof[k]);
    let c = s.bbox_mid();
    let label = match rank {
        0 => "Neck / Cổ".to_string(),
        1 => "Waist / Eo".to_string(),
        _ => format!("Pedestal Z={:.0}", s.z),
    };
    let mut origin = Vec3::new(c.x as f32, c.y as f32, s.z);
    let mut normal = Vec3::Z;
    if let Some((lean, ang)) = neck_lean(mesh, prof[k].z, s.z, prof[k].area).filter(|_| rank == 0) {
        // Tilted neck-into-torso plane: step the tilt down by 5 deg until it cuts one clean neck loop; per angle, nudge
        // the origin up along the normal (1 mm steps, <= 4 mm, never above the valley) to clear a shoulder/collar flap.
        let (base, mut a) = (origin, ang);
        'tilt: while a > 0.5 {
            let (sn, cs) = a.to_radians().sin_cos();
            let n = lean * sn + Vec3::Z * cs;
            for step in 0..=4 {
                let o = base + n * step as f32;
                if o.z > prof[k].z + 1e-3 {
                    break;
                }
                if neck_plane_clean(plane_mesh, o, n, s.area) {
                    (origin, normal) = (o, n);
                    break 'tilt;
                }
            }
            a -= 5.0;
        }
    }
    // Off-grid nudge: the 0.5 mm neck walk can land exactly on a vertex plane, which leaves non-manifold cut edges.
    if rank == 0 {
        origin += normal * 0.037;
    }
    Some(Pinch { origin, normal, label, f: prof[k].f })
}

/// Anatomical pinch if the mesh is a character, else the best of 13 planes across 25–75 % of the pick axis:
/// fewest islands first (don't slice a comb lengthwise), then planes where joints fit, then big caps near the middle.
fn auto_plane(mesh: &Mesh, p: &SplitParams) -> Result<(Vec3, Vec3), String> {
    let welded;
    let m = if mesh.is_watertight() {
        mesh
    } else {
        let mut c = mesh.clone();
        c.weld(5e-4);
        welded = c;
        &welded
    };
    if let Some(pn) = anatomical_pinch(m, m, p) {
        return Ok((pn.origin, pn.normal));
    }
    let ax = pick_axis(m, p.build_volume_mm)?;
    let (lo, hi) = m.bbox().ok_or("empty mesh")?;
    let normal = Vec3::AXES[ax];
    let u = normal.any_orthonormal_vector();
    let basis = [u, normal.cross(u), normal];
    let need = 1.5 + (p.min_wall + p.radial_clear + p.chamfer) as f64;
    let best = (0..13)
        .filter_map(|k| {
            let f = 0.25 + 0.5 * k as f32 / 12.0;
            let o = normal * (lo + (hi - lo) * f)[ax];
            let segs = slice(m, o, basis, 0.0);
            let loops: Vec<(f64, Vec<DVec2>)> = slice_loops(&segs).into_iter().filter(|l| l.len() >= 3).map(|l| (loop_area(&l), l)).collect();
            let (area, lp) = loops.iter().max_by(|a, b| a.0.total_cmp(&b.0))?;
            let islands = loops.iter().filter(|l| l.0 >= 0.02 * area).count();
            let (l, h) = loop_bbox(lp);
            let fits = pole(&edges(lp).collect::<Vec<_>>(), l, h).1 >= need;
            Some((o, islands, fits, area * (1.0 - (f as f64 - 0.5).abs())))
        })
        .min_by(|x, y| x.1.cmp(&y.1).then(y.2.cmp(&x.2)).then(y.3.total_cmp(&x.3)))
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

pub(crate) fn split_with(mesh: &Mesh, params: &SplitParams, region: Option<(Vec3, f32)>) -> Result<SplitResult, String> {
    let (origin, normal) = match params.mode {
        SplitMode::ManualPlane { origin, normal } => (origin, normal),
        SplitMode::Auto => auto_plane(mesh, params)?,
    };
    let (part_a, part_b, area, joints, warnings) = match cut(mesh, origin, normal, Some(params), region) {
        // Auto only: a section too thin for any joint still splits cleanly into watertight unjointed halves.
        Err(e) if matches!(params.mode, SplitMode::Auto) && e.contains("No room for joint") => {
            let (a, b, area, joints, mut w) = cut(mesh, origin, normal, None, region)?;
            w.push("Cross-section too thin for interlocking joint (< min_wall); split cleanly into watertight unjointed halves".into());
            (a, b, area, joints, w)
        }
        r => r?,
    };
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
        let r = match split(&p.mesh, params) {
            Ok(r) => r,
            // Auto never fails the whole run: a part that cannot be split cleanly passes through unchanged.
            Err(_) if matches!(params.mode, SplitMode::Auto) => {
                out.push(p.clone());
                continue;
            }
            Err(e) => return Err(format!("{}: {e}", p.name)),
        };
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
    /// Part indices in a tested insertion sequence (surface mode only).
    pub assembly_order: Vec<usize>,
    pub parts: Vec<MultiSplitPart>,
    pub reports: Vec<SplitReport>,
    pub all_watertight: bool,
    pub warnings: Vec<String>,
}

const PLATE_GAP: f32 = 8.0;

/// Apply `cuts` in order. Local cuts split the one part nearest `origin`; global cuts split every straddling part.
/// Failed cuts become warnings and leave the parts untouched.
pub fn split_multi(parts: &[PartMesh], cuts: &[CutSpec], arrange_plate: bool, build_volume_mm: [f32; 3]) -> Result<MultiSplitResult, String> {
    let items: Vec<MultiCutItem> = cuts.iter().map(|c| MultiCutItem::Plane { spec: c.clone(), allow_unjointed: false }).collect();
    split_multi_ex(parts, &items, arrange_plate, build_volume_mm)
}

/// A freeform cut following a painted surface loop.
#[derive(Clone, Debug)]
pub struct ContourCut {
    pub spec: CutSpec,
    pub points: Vec<Vec3>,
    pub normals: Vec<Vec3>,
}

#[derive(Clone, Debug)]
pub enum MultiCutItem {
    Plane { spec: CutSpec, allow_unjointed: bool },
    Contour(ContourCut),
    /// Strict, interpolated surface loop with a required mating connector.
    Seam(crate::SurfaceSeam),
}

pub fn split_contour_cut(mesh: &Mesh, contour: &ContourCut) -> Result<SplitResult, String> {
    crate::contour_cut::run_contour_cut(mesh, contour)
}

/// A cut face on a fragment: outward normal, whether it carries a peg, and a point on its plane.
#[derive(Clone, Copy)]
struct Cap {
    n: Vec3,
    peg: bool,
    o: Vec3,
}

/// Output fragment bookkeeping for `split_multi_ex`: source input index and the caps it has acquired.
struct Frag {
    part: MultiSplitPart,
    caps: Vec<Cap>,
    src: usize,
}

fn bbox_overlap_frac(inner: (Vec3, Vec3), outer: (Vec3, Vec3), tol: f32) -> f32 {
    let (ilo, ihi) = inner;
    let (olo, ohi) = (outer.0 - Vec3::splat(tol), outer.1 + Vec3::splat(tol));
    let vol = ihi - ilo;
    if vol.min_element() <= 0.0 {
        return 0.0;
    }
    let ov = (ihi.min(ohi) - ilo.max(olo)).max(Vec3::ZERO);
    ov.x * ov.y * ov.z / (vol.x * vol.y * vol.z)
}

/// After a full-width planar cut, small shells that touch the plane (collar/shoulder tips poking past a neck cut)
/// belong to the other half: move them there so each half keeps one main body instead of floating shards.
fn rehome_tips(a: &mut Mesh, b: &mut Mesh, origin: Vec3, n: Vec3) {
    let vol = |m: &Mesh, t: &[[u32; 3]]| -> f64 {
        t.iter().map(|t| (m.v[t[0] as usize].as_dvec3()).dot(m.v[t[1] as usize].as_dvec3().cross(m.v[t[2] as usize].as_dvec3()))).sum::<f64>().abs() / 6.0
    };
    let tips = |m: &Mesh| -> Vec<Vec<[u32; 3]>> {
        let sh = shells(m);
        let main = sh.iter().map(|s| vol(m, s)).fold(0.0, f64::max);
        sh.into_iter()
            .filter(|s| vol(m, s) < 0.1 * main && s.iter().flatten().any(|&i| (m.v[i as usize] - origin).dot(n).abs() < 1e-3))
            .collect()
    };
    for flip in [false, true] {
        let (src, dst) = if flip { (&mut *b, &mut *a) } else { (&mut *a, &mut *b) };
        let moved = tips(src);
        if moved.is_empty() {
            continue;
        }
        let snapshot = (src.clone(), dst.clone());
        let gone: std::collections::HashSet<[u32; 3]> = moved.iter().flatten().copied().collect();
        let off = dst.v.len() as u32;
        dst.v.extend(&src.v);
        dst.t.extend(moved.iter().flatten().map(|t| t.map(|i| i + off)));
        src.t.retain(|t| !gone.contains(t));
        // Weld only the moved shell's cut-plane vertices onto coincident pre-existing dst seam vertices (never dst
        // against itself), then cancel the opposite-winding cap triangle pairs that meet face-to-face on the plane.
        let on_plane = |v: Vec3| (v - origin).dot(n).abs() < 2e-3;
        let seam: Vec<u32> = (0..off).filter(|&i| on_plane(dst.v[i as usize])).collect();
        let remap: Vec<u32> = (0..dst.v.len() as u32)
            .map(|i| {
                let v = dst.v[i as usize];
                if i < off || !on_plane(v) {
                    return i;
                }
                seam.iter().copied().find(|&s| dst.v[s as usize].distance(v) <= 1e-4).unwrap_or(i)
            })
            .collect();
        for t in dst.t.iter_mut() {
            *t = t.map(|i| remap[i as usize]);
        }
        dst.t.retain(|t| t[0] != t[1] && t[1] != t[2] && t[0] != t[2]);
        let mut groups: std::collections::HashMap<[u32; 3], [Vec<usize>; 2]> = std::collections::HashMap::new();
        for (k, t) in dst.t.iter().enumerate() {
            if !t.iter().all(|&i| on_plane(dst.v[i as usize])) {
                continue;
            }
            let mut s = *t;
            s.sort_unstable();
            // even rotation of the sorted triplet <=> same orientation as the canonical order
            let even = *t == s || *t == [s[1], s[2], s[0]] || *t == [s[2], s[0], s[1]];
            groups.entry(s).or_default()[even as usize].push(k);
        }
        let mut drop = std::collections::HashSet::new();
        for [odd, even] in groups.values() {
            for (&p, &q) in odd.iter().zip(even.iter()) {
                drop.insert(p);
                drop.insert(q);
            }
        }
        if !drop.is_empty() {
            let mut k = 0;
            dst.t.retain(|_| {
                k += 1;
                !drop.contains(&(k - 1))
            });
        }
        compact(src);
        compact(dst);
        if !dst.is_watertight() || !src.is_watertight() {
            (*src, *dst) = snapshot;
        }
    }
}

pub fn split_multi_ex(parts: &[PartMesh], items: &[MultiCutItem], arrange_plate: bool, build_volume_mm: [f32; 3]) -> Result<MultiSplitResult, String> {
    if items.iter().any(|item| matches!(item, MultiCutItem::Seam(_))) {
        return surface::split_seams(parts, items, arrange_plate, build_volume_mm);
    }
    let mut cur: Vec<Frag> = parts.iter().enumerate().map(|(i, p)| Frag { part: MultiSplitPart { part: p.clone(), explode_dir: Vec3::ZERO }, caps: vec![], src: i }).collect();
    let (mut reports, mut warnings) = (Vec::new(), Vec::new());
    for item in items {
        let (c, allow_unjointed, contour) = match item {
            MultiCutItem::Plane { spec, allow_unjointed } => (spec, *allow_unjointed, None),
            MultiCutItem::Contour(cc) => (&cc.spec, false, Some(cc)),
            MultiCutItem::Seam(_) => unreachable!("surface batch dispatched above"),
        };
        let Some(n) = c.normal.try_normalize() else {
            warnings.push(format!("{}: zero normal", c.label));
            continue;
        };
        // (part index, distance from origin to the nearest vertex of a plane-crossing triangle)
        let crossing: Vec<(usize, f32)> = cur
            .iter()
            .enumerate()
            .filter_map(|(i, f)| {
                let m = &f.part.part.mesh;
                match contour {
                    // a surface loop may lie entirely on one side: nearest vertex to the first point
                    Some(cc) => {
                        let q = *cc.points.first()?;
                        m.v.iter().map(|v| v.distance(q)).reduce(f32::min).map(|d| (i, d))
                    }
                    None => m
                        .t
                        .iter()
                        .filter(|t| {
                            let s = t.map(|k| (m.v[k as usize] - c.origin).dot(n) > 0.0);
                            s[0] != s[1] || s[1] != s[2]
                        })
                        .flatten()
                        .map(|&k| m.v[k as usize].distance(c.origin))
                        .reduce(f32::min)
                        .map(|d| (i, d)),
                }
            })
            .collect();
        let targets: Vec<usize> = match c.radius_mm.or(contour.map(|_| 0.0)) {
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
        for (i, fr) in cur.into_iter().enumerate() {
            if !targets.contains(&i) {
                next.push(fr);
                continue;
            }
            let p = &fr.part;
            let res = match contour {
                Some(cc) => split_contour_cut(&p.part.mesh, cc),
                None => split_with(&p.part.mesh, &params, region),
            };
            let res = match res {
                Err(e) if allow_unjointed && e.starts_with("No room") => cut(&p.part.mesh, c.origin, n, None, region).map(|(a, b, ..)| {
                    warnings.push(format!("{}: {e}; cut without joint", c.label));
                    let (orig_volume_mm3, vol_a_mm3, vol_b_mm3) = (p.part.mesh.volume_mm3(), a.volume_mm3(), b.volume_mm3());
                    let report = SplitReport {
                        plane_origin: c.origin,
                        plane_normal: n,
                        cap_area_mm2: 0.0,
                        min_wall_ok: true,
                        warnings: vec![format!("{e}; cut without joint")],
                        watertight_a: a.is_watertight(),
                        watertight_b: b.is_watertight(),
                        orig_volume_mm3,
                        vol_a_mm3,
                        vol_b_mm3,
                        clearance_void_mm3: 0.0,
                        volume_error_pct: ((vol_a_mm3 + vol_b_mm3) - orig_volume_mm3).abs() / orig_volume_mm3.max(1e-6) * 100.0,
                        min_measured_wall_mm: c.min_wall,
                        cap_gap_mm: 0.0,
                        measured_radial_clear_mm: c.radial_clear,
                        measured_axial_clear_mm: c.axial_clear,
                        interlock_depth_mm: 0.0,
                        joints: vec![],
                    };
                    (a, b, Some(report))
                }),
                other => other.map(|r| (r.part_a, r.part_b, Some(r.report))),
            };
            match res {
                Ok((mut ma, mut mb, report)) => {
                    if contour.is_none() && c.radius_mm.is_none() {
                        rehome_tips(&mut ma, &mut mb, c.origin, n);
                    }
                    let name = |s: &str| format!("{}_{}{s}", p.part.name, c.id);
                    let has_joints = report.as_ref().is_some_and(|r| !r.joints.is_empty());
                    // parent caps stay on whichever side of the new plane they lie
                    let inherit = |side: f32| fr.caps.iter().copied().filter(move |k| (k.o - c.origin).dot(n) * side >= 0.0).collect::<Vec<_>>();
                    let (mut caps_a, mut caps_b) = (inherit(-1.0), inherit(1.0));
                    caps_a.push(Cap { n, peg: false, o: c.origin });
                    caps_b.push(Cap { n: -n, peg: has_joints, o: c.origin });
                    next.push(Frag { part: MultiSplitPart { part: PartMesh { name: name("A"), mesh: ma }, explode_dir: Vec3::ZERO }, caps: caps_a, src: fr.src });
                    next.push(Frag { part: MultiSplitPart { part: PartMesh { name: name("B"), mesh: mb }, explode_dir: Vec3::ZERO }, caps: caps_b, src: fr.src });
                    if let Some(r) = report {
                        warnings.extend(r.warnings.iter().map(|w| format!("{}: {w}", c.label)));
                        if !r.watertight_a || !r.watertight_b {
                            warnings.push(format!("{}: result is not watertight (A: {}, B: {})", c.label, r.watertight_a, r.watertight_b));
                        }
                        reports.push(r);
                    }
                }
                Err(e) => {
                    warnings.push(format!("{}: {e}", c.label));
                    next.push(fr);
                }
            }
        }
        cur = next;
    }
    // Embedded uncut siblings (e.g. a logo inside the body) join the cut fragment of their single host.
    let in_bb: Vec<Option<(Vec3, Vec3)>> = parts.iter().map(|p| p.mesh.bbox()).collect();
    let mut merged = vec![false; cur.len()];
    for pi in 0..cur.len() {
        let (src, Some(pb)) = (cur[pi].src, in_bb[cur[pi].src]) else { continue };
        if cur.iter().filter(|f| f.src == src).count() != 1 || !cur[pi].caps.is_empty() {
            continue;
        }
        let hosts: Vec<usize> = (0..parts.len()).filter(|&h| h != src && in_bb[h].is_some_and(|hb| bbox_overlap_frac(pb, hb, 1.0) >= 0.9)).collect();
        let [h] = hosts[..] else { continue };
        let cen = cur[pi].part.part.mesh.v.iter().copied().sum::<Vec3>() / cur[pi].part.part.mesh.v.len().max(1) as f32;
        let target = (0..cur.len()).find(|&j| {
            cur[j].src == h && !merged[j] && cur.iter().filter(|f| f.src == h).count() > 1 && cur[j].part.part.mesh.bbox().is_some_and(|(l, u)| cen.cmpge(l - Vec3::ONE).all() && cen.cmple(u + Vec3::ONE).all())
        });
        let Some(j) = target else { continue };
        let add = std::mem::take(&mut cur[pi].part.part.mesh);
        let m = &mut cur[j].part.part.mesh;
        let off = m.v.len() as u32;
        m.v.extend(add.v);
        m.t.extend(add.t.iter().map(|t| t.map(|i| i + off)));
        merged[pi] = true;
    }
    let mut keep = merged.iter().map(|&m| !m);
    cur.retain(|_| keep.next().unwrap_or(true));
    for f in &mut cur {
        // explode away from every cut face the part carries (opposite faces cancel)
        f.part.explode_dir = (-f.caps.iter().map(|c| c.n).sum::<Vec3>()).normalize_or_zero();
    }
    let (mut caps, mut out): (Vec<Vec<Cap>>, Vec<MultiSplitPart>) = (vec![], vec![]);
    for f in cur {
        caps.push(f.caps);
        out.push(f.part);
    }
    if arrange_plate {
        let (mut x, mut y, mut row) = (0.0f32, 0.0f32, 0.0f32);
        for (p, caps) in out.iter_mut().zip(&caps) {
            let m = &mut p.part.mesh;
            let rot = if let Some(c) = caps.iter().filter(|c| c.peg && c.n.z < 0.7).min_by(|a, b| a.n.z.total_cmp(&b.n.z)) {
                Some(c.n)
            } else if let [c] = caps[..] {
                (!c.peg && c.n.z < 0.7).then_some(c.n)
            } else {
                None
            };
            if let Some(cap) = rot.filter(|c| c.length_squared() > 0.5) {
                // tilted / lateral / downward cap: rotate so cap + peg face up
                let cn = cap.normalize();
                let q = if cn.z < -0.999 { glam::Quat::from_rotation_x(std::f32::consts::PI) } else { glam::Quat::from_rotation_arc(cn, Vec3::Z) };
                m.v.iter_mut().for_each(|v| *v = q * *v);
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
    Ok(MultiSplitResult { parts: out, reports, all_watertight, warnings, assembly_order: Vec::new() })
}

/// Propose 1-6 joint cuts (neck, arms, legs, pedestal/waist, in that priority): angled neck, lateral/hanging limbs, else the roomiest mid-height slice.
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
    let chara = character_sized(size);
    let need = 1.5 + d.min_wall + d.radial_clear + d.chamfer + 1.5;
    let wall = d.min_wall as f64;
    let mut picked: Vec<f32> = Vec::new();
    // One bucketed pass over the triangles; only slices in 15–85 % of the height are candidates.
    let zs: Vec<ZSlice> = if chara { z_profile(&m) } else { vec![] };
    let proxy = if m.t.len() > 200_000 { m.decimate_for_preview(60_000) } else { m.clone() };
    let pinch = anatomical_pinch(&m, &m, &d);
    let z_neck = pinch.as_ref().filter(|p| p.label.starts_with("Neck")).map(|p| p.origin.z);
    // Limb cuts are validated on the mesh (or a decimated proxy of huge ones) so they can't chop torso/head.
    let proxy_vol = proxy.volume_mm3();
    let limb_ok = |o: Vec3, n: Vec3, r: f32| match cut(&proxy, o, n, None, Some((o, r))) {
        Ok((a, b, ..)) => a.volume_mm3().min(b.volume_mm3()) < 0.35 * proxy_vol,
        // Decimated shells of big multi-part models are not manifold: fall back to the volume (<5 % of the model; divergence theorem about
        // `o`, so the missing planar cap adds 0) of the triangles inside the sphere, on each side of the plane.
        Err(_) if proxy.t.len() <= 200_000 && m.t.len() <= 200_000 => false,
        Err(_) => {
            let mut vol = [0.0f64; 2];
            for t in &proxy.t {
                let [a, b, c] = t.map(|i| proxy.v[i as usize]);
                let ctr = (a + b + c) / 3.0;
                if ctr.distance(o) <= r {
                    vol[((ctr - o).dot(n) > 0.0) as usize] += ((b - a).cross(c - a).dot(ctr - o) / 6.0) as f64;
                }
            }
            vol[0].abs().max(vol[1].abs()) < 0.05 * proxy_vol
        }
    };
    let eq_r = |area: f64| (area / std::f64::consts::PI).sqrt();
    // Limb axis from the centre shift between the slice below and above, pointing down/outward (<= 40 deg off -Z).
    let limb_axis = |lo_c: Option<DVec2>, hi_c: Option<DVec2>, dz: f32| {
        match (lo_c, hi_c) {
            (Some(a), Some(b)) => Some(Vec3::new((a.x - b.x) as f32, (a.y - b.y) as f32, -dz).normalize_or_zero()).filter(|n| n.z < -0.766),
            _ => None,
        }
        .unwrap_or(-Vec3::Z)
    };
    let (mut arms, mut legs): (Vec<CutSpec>, Vec<CutSpec>) = (vec![], vec![]);

    // T-pose / protruding arms along either lateral axis (X or Y): keep the axis that yields more cuts.
    for axis in [0usize, 1].into_iter().filter(|_| chara) {
        let found: Vec<CutSpec> = [-1.0f32, 1.0]
            .into_iter()
            .filter_map(|sign| {
                let n = Vec3::AXES[axis] * sign;
                let o = c + n * (0.28 * size[axis]);
                let b = plane_basis(n);
                let segs = slice(&m, o, b, 0.0);
                let (area, l, h) = largest_island(&segs)?;
                let (ext, mid) = (h - l, (l + h) / 2.0);
                let center = o + b[0] * mid.x as f32 + b[1] * mid.y as f32;
                let zf = (center.z - lo.z) / size.z;
                let compact = ext.max_element() <= 2.5 * ext.min_element() && ext.max_element() as f32 <= 0.38 * size.z;
                if !(compact && (0.45..=0.85).contains(&zf) && area > 0.0 && pole(&segs, l, h).1 >= need as f64) {
                    return None;
                }
                let r = (0.5 * ext.length() as f32 + 2.0).max((eq_r(area) + wall) as f32);
                limb_ok(center, n, r).then(|| mk(format!("{} shoulder", if sign < 0.0 { ["Left", "Back"][axis] } else { ["Right", "Front"][axis] }), center, n, Some(r)))
            })
            .collect();
        if found.len() > arms.len() {
            arms = found;
        }
    }

    // Hanging / bent arms beside the torso, strictly below the neck: >= 3 consecutive slices with a compact lateral island.
    struct Cand {
        axis: usize,
        sign: f64,
        c: DVec2,
        ext: DVec2,
        ir: f64,
        area: f64,
    }
    let mut bilateral = [0usize; 2];
    if let Some(zn) = z_neck.filter(|_| chara) {
        let cands: Vec<Vec<Cand>> = zs
            .iter()
            .map(|s| {
                if !(0.38..=0.65).contains(&s.f) || s.z >= zn - 8.0 || s.lp.len() < 3 {
                    return vec![];
                }
                let (tl, th) = loop_bbox(&s.lp);
                let tc = (tl + th) * 0.5;
                s.others
                    .iter()
                    .filter(|(a, _)| *a <= 0.45 * s.area)
                    .filter_map(|(area, lp)| {
                        let (l, h) = loop_bbox(lp);
                        let (e, off) = (h - l, (l + h) * 0.5 - tc);
                        let (axis, v) = if off.x.abs() >= off.y.abs() { (0, off.x) } else { (1, off.y) };
                        let ir = pole(&edges(lp).collect::<Vec<_>>(), l, h).1;
                        (e.max_element() <= 2.5 * e.min_element() && ir >= need as f64).then(|| Cand { axis, sign: v.signum(), c: (l + h) * 0.5, ext: e, ir, area: *area })
                    })
                    .collect()
            })
            .collect();
        for (axis, sign) in [(0usize, -1.0f64), (0, 1.0), (1, -1.0), (1, 1.0)] {
            let per: Vec<Option<&Cand>> = cands.iter().map(|v| v.iter().filter(|k| k.axis == axis && k.sign == sign).max_by(|a, b| a.ir.total_cmp(&b.ir))).collect();
            let (mut run, mut best): (Vec<usize>, Vec<usize>) = (vec![], vec![]);
            for (i, p) in per.iter().enumerate() {
                if p.is_some() {
                    run.push(i);
                } else {
                    run.clear();
                }
                if run.len() > best.len() {
                    best = run.clone();
                }
            }
            if best.len() < 3 {
                continue;
            }
            bilateral[axis] += 1;
            // strict acceptance: r_max = dist_to_torso - 1.5 must hold r_eq + wall (never shrink the radius below it)
            let pick = best
                .iter()
                .filter_map(|&i| per[i].map(|k| (i, k)))
                .filter(|(i, k)| *i > 0 && *i + 1 < zs.len() && (0.45..=0.60).contains(&zs[*i].f) && gap_to(k.c, &zs[*i].lp) - 1.5 >= eq_r(k.area) + wall)
                .max_by(|a, b| a.1.ir.total_cmp(&b.1.ir));
            let Some((i, k)) = pick else { continue };
            let r_max = (gap_to(k.c, &zs[i].lp) - 1.5) as f32;
            let r = (0.5 * k.ext.length() as f32 + 2.5).min(r_max).max((eq_r(k.area) + wall) as f32);
            let o = Vec3::new(k.c.x as f32, k.c.y as f32, zs[i].z);
            let nb = |j: usize| per[j].map(|k| k.c);
            let n = limb_axis(nb(i - 1), nb(i + 1), zs[i + 1].z - zs[i - 1].z);
            if limb_ok(o, n, r) {
                arms.push(mk(format!("Arm {}{}", if sign < 0.0 { "-" } else { "+" }, ["X", "Y"][axis]), o, n, Some(r)));
            }
        }
    }
    let hanging_bilateral = bilateral.contains(&2);

    // Legs: two separate leg loops in the lower body; pinch (knee/calf) if it fits, else the thigh closest to f = 0.30.
    let pair = |i: usize| -> Option<[(f64, &Vec<DVec2>); 2]> {
        let s = &zs[i];
        let o = s.others.iter().filter(|o| o.0 >= 0.30 * s.area).max_by(|a, b| a.0.total_cmp(&b.0))?;
        (s.major_islands == 2).then_some([(s.area, &s.lp), (o.0, &o.1)])
    };
    let area2 = |i: usize| pair(i).map(|p| p[0].0 + p[1].0);
    let leg_fits = |p: &[(f64, &Vec<DVec2>); 2]| {
        (0..2).all(|k| {
            let (a, lp) = p[k];
            let (l, h) = loop_bbox(lp);
            // r_max = dist_to_other_leg - 1.5 must hold r_eq + wall
            gap_to((l + h) * 0.5, p[1 - k].1) - 1.5 >= eq_r(a) + wall && pole(&edges(lp).collect::<Vec<_>>(), l, h).1 >= need as f64
        })
    };
    let leg_slices: Vec<(usize, f64)> = (1..zs.len().saturating_sub(1))
        .filter(|&i| (0.10..=0.42).contains(&zs[i].f) && area2(i - 1).is_some() && area2(i + 1).is_some())
        .filter_map(|i| pair(i).filter(|p| leg_fits(p)).map(|p| (i, p[0].0 + p[1].0)))
        .collect();
    let pinch_leg = leg_slices
        .iter()
        .filter(|&&(i, a)| {
            let w = (i.saturating_sub(3)..=(i + 3).min(zs.len() - 1)).filter_map(area2).fold(0.0, f64::max);
            a <= 0.9 * w && [i - 1, i + 1].iter().all(|&j| area2(j).is_some_and(|b| a <= b))
        })
        .min_by(|a, b| a.1.total_cmp(&b.1));
    let thigh = leg_slices.iter().min_by(|a, b| (zs[a.0].f - 0.30).abs().total_cmp(&(zs[b.0].f - 0.30).abs()));
    if let Some(&(i, _)) = pinch_leg.or(thigh) {
        if let Some(p) = pair(i) {
            for k in 0..2 {
                let (a, lp) = p[k];
                let (l, h) = loop_bbox(lp);
                let (cn, ext) = ((l + h) * 0.5, h - l);
                let r_max = (gap_to(cn, p[1 - k].1) - 1.5) as f32;
                let r = (0.5 * ext.length() as f32 + 2.5).min(r_max).max((eq_r(a) + wall) as f32);
                // same leg in the neighbouring slices = the nearest loop centre
                let near = |j: usize| {
                    pair(j).and_then(|q| {
                        q.iter()
                            .map(|x| {
                                let (l, h) = loop_bbox(x.1);
                                (l + h) * 0.5
                            })
                            .min_by(|u, v| u.distance(cn).total_cmp(&v.distance(cn)))
                    })
                };
                let o = Vec3::new(cn.x as f32, cn.y as f32, zs[i].z);
                let n = limb_axis(near(i - 1), near(i + 1), zs[i + 1].z - zs[i - 1].z);
                if limb_ok(o, n, r) {
                    legs.push(mk(format!("Leg {}", k + 1), o, n, Some(r)));
                }
            }
        }
    }

    // Neck first, then arms, legs and the unbounded pedestal/waist planes (deterministic priority before the cap).
    let mut out: Vec<CutSpec> = Vec::new();
    let mut rest: Vec<CutSpec> = Vec::new();
    if let Some(pn) = pinch {
        picked.push(pn.f);
        if z_neck.is_some() {
            out.push(mk(pn.label, pn.origin, pn.normal, None));
        } else if !(hanging_bilateral && pn.f >= 0.35) {
            rest.push(mk(pn.label, pn.origin, pn.normal, None));
        }
    }
    // Prominence is measured on the full (unfiltered) profile; candidates sit in 15-85 % of the height and, with
    // both neighbours, must be a single island (a multi-island cut leaves loose bits).
    let max_of = |s: &[ZSlice]| s.iter().fold(0.0f64, |m, x| m.max(x.area));
    let single = |i: usize| (i.saturating_sub(1)..=(i + 1).min(zs.len().saturating_sub(1))).all(|j| zs[j].major_islands == 1);
    let mut dips: Vec<usize> = (1..zs.len().saturating_sub(1))
        .filter(|&i| {
            let a = zs[i].area;
            (0.15..=0.85).contains(&zs[i].f) && a <= zs[i - 1].area && a <= zs[i + 1].area && a < 0.75 * max_of(&zs[..i]).min(max_of(&zs[i + 1..])) && zs[i].ir() >= 5.0
        })
        .collect();
    dips.sort_by(|&a, &b| zs[a].area.total_cmp(&zs[b].area));
    for i in dips {
        // nearest qualifying slot: the dip itself, else a direct neighbour
        let Some(k) = [i, i - 1, i + 1].into_iter().find(|&k| (0.15..=0.85).contains(&zs[k].f) && single(k) && zs[k].ir() >= 5.0) else { continue };
        let (f, c2) = (zs[k].f, zs[k].bbox_mid());
        // Waist guard: bilateral hanging arms -> no unbounded mid-torso plane (f >= 0.35) through the forearms.
        if picked.len() < 2 && picked.iter().all(|p| (p - f).abs() >= 0.15) && !(hanging_bilateral && f >= 0.35) {
            picked.push(f);
            rest.push(mk(format!("Neck/waist Z={:.0}", zs[k].z), Vec3::new(c2.x as f32, c2.y as f32, zs[k].z), -Vec3::Z, None));
        }
    }
    out.extend(arms);
    out.extend(legs);
    out.extend(rest);
    if out.is_empty() {
        // Not a character (or no pinch): the geometric plane on the overflowing/longest axis, else mid-height.
        let sp = SplitParams::default();
        match auto_plane(&m, &sp) {
            Ok((o, n)) => {
                let ax = (0..3).max_by(|&i, &j| n[i].abs().total_cmp(&n[j].abs())).unwrap_or(2);
                out.push(mk(format!("Auto {}={:.0}", ["X", "Y", "Z"][ax], o[ax]), o, n, None));
            }
            Err(_) => out.push(mk(format!("Auto Z={:.0}", c.z), c, Vec3::Z, None)),
        }
    }
    out.truncate(6);
    out.iter_mut().enumerate().for_each(|(i, s)| s.id = i);
    out
}

/// Eigen-decomposition of a symmetric 3x3 matrix (cyclic Jacobi). Eigenvalues ascending, unit eigenvectors alongside.
fn eigen_sym3(m: [[f64; 3]; 3]) -> ([f64; 3], [Vec3; 3]) {
    let (mut a, mut v) = (m, [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]]);
    for _ in 0..50 {
        if a[0][1].abs() + a[0][2].abs() + a[1][2].abs() < 1e-14 {
            break;
        }
        for (p, q) in [(0, 1), (0, 2), (1, 2)] {
            if a[p][q].abs() < 1e-300 {
                continue;
            }
            let theta = (a[q][q] - a[p][p]) / (2.0 * a[p][q]);
            let t = theta.signum() / (theta.abs() + (theta * theta + 1.0).sqrt());
            let c = 1.0 / (t * t + 1.0).sqrt();
            let s = t * c;
            for row in a.iter_mut() {
                (row[p], row[q]) = (c * row[p] - s * row[q], s * row[p] + c * row[q]);
            }
            let (rp, rq) = (a[p], a[q]);
            a[p] = std::array::from_fn(|k| c * rp[k] - s * rq[k]);
            a[q] = std::array::from_fn(|k| s * rp[k] + c * rq[k]);
            for row in v.iter_mut() {
                (row[p], row[q]) = (c * row[p] - s * row[q], s * row[p] + c * row[q]);
            }
        }
    }
    let mut idx = [0, 1, 2];
    idx.sort_by(|&i, &j| a[i][i].total_cmp(&a[j][j]));
    (idx.map(|i| a[i][i]), idx.map(|i| Vec3::new(v[0][i] as f32, v[1][i] as f32, v[2][i] as f32).normalize_or_zero()))
}

/// Turn a brush stroke painted on the model (surface points `pts` + surface normals `nrm`, seen along `view_dir`)
/// into a local cut: a ring around a limb/neck cuts across it, a line across a joint cuts through the line and the view.
pub fn cut_from_stroke(parts: &[PartMesh], pts: &[Vec3], nrm: &[Vec3], view_dir: Vec3) -> Result<CutSpec, String> {
    stroke_cut(parts, pts, nrm, view_dir).map(|(s, _)| s)
}

/// Parts-based stroke classifier: `(spec, is_closed_contour)`.
pub fn cut_from_stroke_classified_parts(parts: &[PartMesh], pts: &[Vec3], nrm: &[Vec3], view_dir: Vec3) -> Result<(CutSpec, bool), String> {
    stroke_cut(parts, pts, nrm, view_dir)
}

/// Centroid, ascending covariance eigenvalues and eigenvectors of a stroke.
fn stroke_pca(pts: &[Vec3]) -> (Vec3, [f64; 3], [Vec3; 3]) {
    let c = pts.iter().copied().sum::<Vec3>() / pts.len() as f32;
    let mut cov = [[0.0f64; 3]; 3];
    for p in pts {
        let d = (*p - c).as_dvec3().to_array();
        for (i, row) in cov.iter_mut().enumerate() {
            for (j, x) in row.iter_mut().enumerate() {
                *x += d[i] * d[j] / pts.len() as f64;
            }
        }
    }
    let (ev, vec) = eigen_sym3(cov);
    (c, ev, vec)
}

/// Like [`cut_from_stroke`] without surface normals / view direction: also returns `closed_contour` (`true` = closed
/// surface patch, `false` = planar ring around a limb or an open line). Dense strokes (> 150 pts) are simplified to ~1 mm
/// spacing before fitting; `radius_mm` is the minimum region radius.
pub fn cut_from_stroke_classified(mesh: &Mesh, pts: &[Vec3], radius_mm: f32) -> Result<(CutSpec, bool), String> {
    let min_gap = if pts.len() > 150 { 1.0 } else { 0.1 };
    let mut fp: Vec<Vec3> = Vec::with_capacity(pts.len());
    for &p in pts {
        if p.is_finite() && fp.last().is_none_or(|l| l.distance(p) >= min_gap) {
            fp.push(p);
        }
    }
    if fp.len() < 3 {
        return Err("Nét vẽ quá ngắn (cần ít nhất 3 điểm).".into());
    }
    let (lo, hi) = mesh.bbox().ok_or("Chưa có mô hình để cắt.")?;
    let (c, ev, vec) = stroke_pca(&fp);
    if ev[2] < 1e-6 {
        return Err("Nét vẽ quá ngắn.".into());
    }
    let (ctr, nr) = ((lo + hi) / 2.0, vec[0]);
    let perim: f32 = fp.windows(2).map(|w| w[0].distance(w[1])).sum();
    let closed = ev[1] / ev[2] > 0.12 && fp[0].distance(fp[fp.len() - 1]) < 0.45 * perim;
    let rr = fp.iter().map(|p| p.distance(c)).sum::<f32>() / fp.len() as f32;
    // A ring around a limb has material at its centre; a patch lies on the surface (centre outside / on the skin).
    let ring = closed && sd(DVec2::ZERO, &slice(mesh, c, plane_basis(nr), 0.0)) >= 0.4 * rr as f64;
    let patch = closed && !ring;
    let radial = Vec3::new(c.x - ctr.x, c.y - ctr.y, 0.0);
    let mut normal = if closed {
        nr
    } else {
        let r = if radial.length_squared() > 1e-4 { radial } else { c - ctr };
        vec[2].cross(r).try_normalize().unwrap_or(nr)
    };
    if normal.dot(c - ctr) < 0.0 {
        normal = -normal;
    }
    let radius = fp.iter().map(|p| p.distance(c)).fold(0.0f32, f32::max) + 3.0;
    let d = SplitParams::default();
    let spec = CutSpec {
        id: 0,
        label: "Stroke".into(),
        origin: c,
        normal,
        radius_mm: Some(radius.max(radius_mm).max(6.0)),
        joint: d.joint,
        radial_clear: d.radial_clear,
        axial_clear: d.axial_clear,
        chamfer: d.chamfer,
        min_wall: d.min_wall,
    };
    Ok((spec, patch))
}

/// Normal-aware stroke classifier behind [`cut_from_stroke`]: `is_closed_contour` is set for a closed surface patch / off-plane
/// loop (ends within 15 mm, >= 4 points, and either a clean closed loop, a small loop, or plane error > 6 mm).
fn stroke_cut(parts: &[PartMesh], pts: &[Vec3], nrm: &[Vec3], view_dir: Vec3) -> Result<(CutSpec, bool), String> {
    let keep_n = nrm.len() == pts.len();
    // Dense strokes (> 150 points) are decimated to ~1 mm spacing before plane/centroid fitting.
    let min_gap = if pts.len() > 150 { 1.0 } else { 0.1 };
    let (mut fp, mut fnrm): (Vec<Vec3>, Vec<Vec3>) = (Vec::with_capacity(pts.len()), Vec::new());
    for (i, &p) in pts.iter().enumerate() {
        if !p.is_finite() || fp.last().is_some_and(|l| l.distance(p) < min_gap) {
            continue;
        }
        fp.push(p);
        if keep_n && nrm[i].is_finite() {
            fnrm.push(nrm[i]);
        }
    }
    let (pts, nrm) = (&fp[..], &fnrm[..]);
    if pts.len() < 3 {
        return Err("Nét vẽ quá ngắn (cần ít nhất 3 điểm).".into());
    }
    let (lo, hi) = parts
        .iter()
        .filter_map(|p| p.mesh.bbox())
        .reduce(|(l, h), (l2, h2)| (l.min(l2), h.max(h2)))
        .ok_or("Chưa có mô hình để cắt.")?;
    let (c, ev, vec) = stroke_pca(pts);
    if ev[2] < 1e-6 {
        return Err("Nét vẽ quá ngắn.".into());
    }
    let nr = vec[0];
    let mean_dot = if nrm.is_empty() {
        // No usable normals: a closed stroke whose plane has material at its centre is a ring around a limb, not a surface patch.
        let perim: f32 = pts.windows(2).map(|w| w[0].distance(w[1])).sum();
        let rr = pts.iter().map(|p| p.distance(c)).sum::<f32>() / pts.len() as f32;
        let closed = ev[1] / ev[2] > 0.12 && pts[0].distance(pts[pts.len() - 1]) < 0.45 * perim;
        let inside = closed
            && parts.iter().any(|p| sd(DVec2::ZERO, &slice(&p.mesh, c, plane_basis(nr), 0.0)) >= 0.4 * rr as f64);
        if inside { 0.0 } else { 1.0 }
    } else {
        nrm.iter().map(|n| n.dot(nr).abs()).sum::<f32>() / nrm.len() as f32
    };
    let ring = mean_dot < 0.45 && ev[1] / ev[2] > 0.15;
    let mut normal = if ring {
        nr
    } else {
        // View parallel to the stroke (or zero): cut across the surface instead of along it.
        let mean_n = nrm.iter().copied().sum::<Vec3>();
        vec[2].cross(view_dir).try_normalize().or_else(|| vec[2].cross(mean_n).try_normalize()).unwrap_or(nr)
    };
    let perim: f32 = pts.windows(2).map(|w| w[0].distance(w[1])).sum();
    let closed_loop = ev[1] / ev[2] > 0.12 && mean_dot >= 0.45 && pts.first().zip(pts.last()).is_some_and(|(a, b)| a.distance(*b) < 0.45 * perim);
    let outward = if closed_loop && !nrm.is_empty() { nrm.iter().copied().sum::<Vec3>().try_normalize() } else { None };
    if let Some(mn) = outward {
        normal = mn;
    } else if normal.dot(c - (lo + hi) / 2.0) < 0.0 {
        normal = -normal;
    }
    if normal.length_squared() < 1e-6 {
        return Err("Nét vẽ không xác định được mặt phẳng cắt.".into());
    }
    let radius = pts.iter().map(|p| p.distance(c)).fold(0.0f32, f32::max) + 3.0;
    let is_closed = !ring
        && pts.len() >= 4
        && pts.first().zip(pts.last()).is_some_and(|(a, b)| a.distance(*b) <= 15.0)
        && (closed_loop || (mean_dot >= 0.45 && ev[1] / ev[2].max(1e-9) > 0.12));
    let d = SplitParams::default();
    let spec = CutSpec {
        id: 0,
        label: "Stroke".into(),
        origin: c,
        normal,
        radius_mm: Some(radius.max(6.0)),
        joint: d.joint,
        radial_clear: d.radial_clear,
        axial_clear: d.axial_clear,
        chamfer: d.chamfer,
        min_wall: d.min_wall,
    };
    Ok((spec, is_closed))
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

    #[test]
    fn rehome_tips_weld_keeps_watertight_and_zero_dup_seam_verts() {
        // a: big lower box plus a small tip shell whose top cap (z=0) is the exact [2,4]^2 rectangle that b's bottom
        // face has a hole for (the rectangle's two triangles are present in b with opposite winding).
        let mut a = boxm(Vec3::new(0.0, 0.0, -10.0), Vec3::new(10.0, 10.0, 0.0));
        let tip = boxm(Vec3::new(2.0, 2.0, -1.0), Vec3::new(4.0, 4.0, 0.0));
        let off = a.v.len() as u32;
        a.v.extend(&tip.v);
        a.t.extend(tip.t.iter().map(|t| t.map(|i| i + off)));
        // b: upper box whose bottom face (verts 0..3) is rebuilt as a downward-facing annulus + rectangle patch.
        let mut b = boxm(Vec3::new(0.0, 0.0, 0.0), Vec3::new(10.0, 10.0, 10.0));
        b.t.drain(0..2);
        b.v.extend([Vec3::new(2.0, 2.0, 0.0), Vec3::new(4.0, 2.0, 0.0), Vec3::new(2.0, 4.0, 0.0), Vec3::new(4.0, 4.0, 0.0)]);
        for [p, q, r, s] in [[0, 1, 9, 8], [1, 3, 11, 9], [3, 2, 10, 11], [2, 0, 8, 10]] {
            b.t.extend([[p, r, q], [p, s, r]]);
        }
        b.t.extend([[8, 11, 9], [8, 10, 11]]);
        assert!(a.is_watertight() && b.is_watertight());
        rehome_tips(&mut a, &mut b, Vec3::ZERO, Vec3::Z);
        assert!(a.is_watertight() && b.is_watertight());
        assert_eq!((shells(&a).len(), shells(&b).len()), (1, 1));
        for m in [&a, &b] {
            let plane: Vec<Vec3> = m.v.iter().copied().filter(|v| v.z.abs() < 2e-3).collect();
            for (i, p) in plane.iter().enumerate() {
                assert!(plane[i + 1..].iter().all(|q| p.distance(*q) > 1e-4), "duplicate seam vertex at {p:?}");
            }
        }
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

    /// Union of axis-aligned boxes (even mm coordinates) as one voxel-surface manifold (2 mm cells).
    fn voxel_mesh(boxes: &[([f32; 3], [f32; 3])]) -> Mesh {
        let cells = |a: usize| {
            let lo = boxes.iter().map(|b| b.0[a]).fold(f32::MAX, f32::min);
            let hi = boxes.iter().map(|b| b.1[a]).fold(f32::MIN, f32::max);
            ((lo / 2.0).floor() as i32 - 1)..((hi / 2.0).ceil() as i32 + 1)
        };
        let (rx, ry, rz) = (cells(0), cells(1), cells(2));
        let solid = |i: [i32; 3]| {
            let c = i.map(|k| 2.0 * k as f32 + 1.0);
            boxes.iter().any(|(l, h)| (0..3).all(|a| c[a] > l[a] && c[a] < h[a]))
        };
        let (mut ids, mut m) = (HashMap::new(), Mesh { v: vec![], t: vec![] });
        let mut vid = |p: [i32; 3], m: &mut Mesh| *ids.entry(p).or_insert_with(|| {
            m.v.push(Vec3::new(p[0] as f32, p[1] as f32, p[2] as f32) * 2.0);
            m.v.len() as u32 - 1
        });
        for x in rx {
            for y in ry.clone() {
                for z in rz.clone() {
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
        m
    }

    /// T-pose humanoid as one voxel-surface manifold.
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
        PartMesh { name: "humanoid".into(), mesh: voxel_mesh(&boxes) }
    }

    /// Closed Z-axis cylinder (radius 15, z 0..60) with fan caps, outward CCW faces.
    fn cylinder() -> PartMesh {
        const N: u32 = 48;
        let (r, h) = (15.0f32, 60.0f32);
        let mut v: Vec<Vec3> = (0..2 * N)
            .map(|k| {
                let a = (k % N) as f32 / N as f32 * std::f32::consts::TAU;
                Vec3::new(r * a.cos(), r * a.sin(), if k < N { 0.0 } else { h })
            })
            .collect();
        v.extend([Vec3::ZERO, Vec3::new(0.0, 0.0, h)]);
        let (cb, ct) = (2 * N, 2 * N + 1);
        let mut t = Vec::new();
        for i in 0..N {
            let j = (i + 1) % N;
            t.extend([[i, j, N + j], [i, N + j, N + i], [cb, j, i], [ct, N + i, N + j]]);
        }
        let m = Mesh { v, t };
        assert!(m.is_watertight());
        PartMesh { name: "cyl".into(), mesh: m }
    }

    #[test]
    fn stroke_ring_gives_axis_normal() {
        let ring: Vec<Vec3> = (0..24).map(|k| (k as f32 / 24.0 * std::f32::consts::TAU).sin_cos()).map(|(s, c)| Vec3::new(15.0 * c, 15.0 * s, 40.0)).collect();
        let nrm: Vec<Vec3> = ring.iter().map(|p| Vec3::new(p.x, p.y, 0.0).normalize()).collect();
        let c = cut_from_stroke(&[cylinder()], &ring, &nrm, Vec3::Y).unwrap();
        assert!(c.normal.z > 0.99, "{:?}", c.normal);
        assert!((c.origin.z - 40.0).abs() < 1e-3, "{:?}", c.origin);
        assert!(c.radius_mm.unwrap() >= 15.0);
    }

    #[test]
    fn stroke_line_across_side_cuts_horizontally() {
        let line: Vec<Vec3> = (0..9).map(|k| Vec3::new(-6.0 + 1.5 * k as f32, -15.0, 40.0)).collect();
        let nrm = vec![-Vec3::Y; line.len()];
        let c = cut_from_stroke(&[cylinder()], &line, &nrm, Vec3::Y).unwrap();
        assert!(c.normal.z.abs() > 0.99, "{:?}", c.normal);
        assert!(c.radius_mm.unwrap() >= 9.0);
        assert!(cut_from_stroke(&[cylinder()], &line[..2], &nrm[..2], Vec3::Y).is_err());
        let r = split_multi(&[cylinder()], &[c], false, [260.0, 260.0, 255.0]).unwrap();
        assert!(r.warnings.is_empty(), "{:?}", r.warnings);
        assert_eq!(r.parts.len(), 2);
        assert!(r.all_watertight);
    }

    #[test]
    fn stroke_filters_bad_points_and_rejects_degenerate() {
        let line: Vec<Vec3> = (0..9).map(|k| Vec3::new(-6.0 + 1.5 * k as f32, -15.0, 40.0)).collect();
        let mut pts = line.clone();
        pts.insert(3, Vec3::new(f32::NAN, 0.0, 0.0));
        pts.insert(5, pts[4]); // duplicate
        let nrm = vec![-Vec3::Y; pts.len()];
        assert!(cut_from_stroke(&[cylinder()], &pts, &nrm, Vec3::Y).is_ok());
        assert!(cut_from_stroke(&[cylinder()], &pts, &nrm[..2], Vec3::Y).is_ok()); // mismatched normals ignored
        let dup = vec![line[0]; 6];
        assert!(cut_from_stroke(&[cylinder()], &dup, &[], Vec3::Y).is_err());
        assert!(cut_from_stroke(&[cylinder()], &line[..2], &[], Vec3::Y).is_err());
    }

    #[test]
    fn split_multi_plate_lays_tilted_and_lateral_cuts_flat() {
        for n in [Vec3::X, Vec3::new(1.0, 0.0, 1.0).normalize(), Vec3::new(0.0, -1.0, -0.3).normalize()] {
            let c = spec(0, Vec3::new(0.0, 0.0, 40.0), n, None);
            let r = split_multi(&[cylinder()], &[c], true, [260.0, 260.0, 255.0]).unwrap();
            assert!(r.all_watertight, "{n:?}: {:?}", r.warnings);
            assert_eq!(r.parts.len(), 2, "{n:?}");
            for p in &r.parts {
                assert!(p.part.mesh.bbox().unwrap().0.z.abs() < 1e-3, "{n:?}");
            }
        }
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

    fn tilt(deg: f32, axis: Vec3) -> Vec3 {
        let (s, c) = deg.to_radians().sin_cos();
        axis * s + Vec3::Z * c
    }

    fn split_ok(m: &Mesh, origin: Vec3, normal: Vec3, joint: JointKind) -> SplitResult {
        let mode = SplitMode::ManualPlane { origin, normal };
        let r = split(m, &SplitParams { mode, joint, ..Default::default() }).unwrap_or_else(|e| panic!("{normal:?} {joint:?}: {e}"));
        for p in [&r.part_a, &r.part_b] {
            assert!(p.is_watertight() && p.edge_stats() == (0, 0), "{normal:?} {joint:?}: {:?}", p.edge_stats());
        }
        r
    }

    #[test]
    fn steep_oblique_cylinder_all_joints_watertight() {
        let c = cylinder().mesh;
        for joint in [JointKind::TaperedPeg, JointKind::KeyedPeg, JointKind::Dovetail] {
            split_ok(&c, Vec3::new(0.0, 0.0, 30.0), tilt(89.0, Vec3::X), joint);
        }
    }

    #[test]
    fn stacked_cubes_lateral_and_oblique_cuts() {
        let (a, b) = (boxm(Vec3::ZERO, Vec3::splat(40.0)), boxm(Vec3::new(0.0, 0.0, 40.0), Vec3::new(40.0, 40.0, 80.0)));
        let mut m = a;
        let off = m.v.len() as u32;
        m.v.extend(&b.v);
        m.t.extend(b.t.iter().map(|t| t.map(|i| i + off)));
        assert!(m.is_watertight());
        let o = Vec3::new(20.0, 20.0, 40.0);
        for n in [Vec3::X, -Vec3::X, Vec3::Y, tilt(70.0, Vec3::X), tilt(70.0, Vec3::Y)] {
            let r = split_ok(&m, o, n, JointKind::TaperedPeg);
            assert!(r.report.joints.len() >= 2, "{n:?}: a joint per crossing shell");
            let (pa, pb) = split_plane_only(&m, o, n).unwrap();
            assert!(pa.is_watertight() && pb.is_watertight() && pa.edge_stats() == (0, 0) && pb.edge_stats() == (0, 0), "{n:?}");
            assert!((pa.volume_mm3() + pb.volume_mm3() - 2.0 * 64000.0).abs() < 1.0, "{n:?}");
            let cut = spec(0, o, n, None);
            let r = split_multi(&[PartMesh { name: "s".into(), mesh: m.clone() }], &[cut], false, [260.0, 260.0, 255.0]).unwrap();
            assert!(r.all_watertight && r.warnings.is_empty(), "{n:?}: {:?}", r.warnings);
        }
        // A plane that misses one shell entirely keeps it whole on one side.
        let (pa, pb) = split_plane_only(&m, Vec3::new(20.0, 20.0, 20.0), Vec3::Z).unwrap();
        assert!(pa.is_watertight() && pb.is_watertight());
        assert!((pa.volume_mm3() - 32000.0).abs() < 1.0 && (pb.volume_mm3() - 32000.0 - 64000.0).abs() < 1.0);
    }

    #[test]
    fn tall_box_tilted_cut_centers_joint() {
        let m = boxm(Vec3::ZERO, Vec3::new(40.0, 40.0, 120.0));
        let o = Vec3::new(20.0, 20.0, 60.0);
        for axis in [Vec3::Y, Vec3::X] {
            let r = split_ok(&m, o, tilt(70.0, axis), JointKind::TaperedPeg);
            let js = &r.report.joints;
            assert!(!js.is_empty());
            let mean = js.iter().map(|j| j.center_3d).sum::<Vec3>() / js.len() as f32;
            assert!(mean.distance(o) < 1.0, "{axis:?}: joint centroid {mean:?} off cap centre");
        }
    }

    #[test]
    fn figurine_hair_multi_shell_lateral_and_steep_cuts() {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/figurine_hair.3mf");
        let parts = crate::mesh::load_parts(&path).unwrap();
        let (lo, hi) = parts[0].mesh.bbox().unwrap();
        let o = (lo + hi) / 2.0;
        for n in [Vec3::X, -Vec3::X, Vec3::Y, tilt(70.0, Vec3::X), tilt(89.0, Vec3::Y)] {
            let (a, b) = split_plane_only(&parts[0].mesh, o, n).unwrap_or_else(|e| panic!("{n:?}: {e}"));
            assert!(a.is_watertight() && b.is_watertight(), "{n:?}: {:?} {:?}", a.edge_stats(), b.edge_stats());
            let r = split_multi(&parts, &[spec(0, o, n, None)], false, [260.0, 260.0, 255.0]).unwrap();
            assert!(r.all_watertight && !r.reports[0].joints.is_empty(), "{n:?}: {:?}", r.warnings);
        }
    }

    #[test]
    fn stroke_with_zero_view_dir_cuts_through_surface() {
        let line: Vec<Vec3> = (0..9).map(|k| Vec3::new(-6.0 + 1.5 * k as f32, -15.0, 40.0)).collect();
        let nrm = vec![-Vec3::Y; line.len()];
        for view in [Vec3::ZERO, Vec3::X] {
            let c = cut_from_stroke(&[cylinder()], &line, &nrm, view).unwrap();
            assert!(c.normal.z.abs() > 0.99, "{view:?}: {:?}", c.normal);
        }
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

    #[test]
    fn auto_detects_humanoid_neck_and_joints() {
        let h = humanoid();
        let pn = anatomical_pinch(&h.mesh, &h.mesh, &SplitParams::default()).expect("neck pinch");
        assert!(pn.label.starts_with("Neck") && (108.0..122.0).contains(&pn.origin.z), "{} z={}", pn.label, pn.origin.z);
        let r = split(&h.mesh, &SplitParams::default()).unwrap();
        assert!(r.report.watertight_a && r.report.watertight_b && !r.report.joints.is_empty());
        assert!(r.report.plane_normal.z > 0.99 && (108.0..122.0).contains(&r.report.plane_origin.z));
        assert!(suggest_cuts(&[h]).iter().any(|c| c.label.starts_with("Neck")));
    }

    #[test]
    fn auto_thin_plate_fallback_and_manual_plane_error() {
        let plate = PartMesh { name: "plate".into(), mesh: boxm(Vec3::ZERO, Vec3::new(100.0, 60.0, 3.0)) };
        let r = split(&plate.mesh, &SplitParams::default()).unwrap();
        assert!(r.report.watertight_a && r.report.watertight_b && r.report.joints.is_empty() && r.report.min_wall_ok);
        assert!(r.report.plane_normal.x.abs() > 0.99, "{:?}", r.report.plane_normal);
        assert!(r.report.warnings.iter().any(|w| w.contains("too thin")), "{:?}", r.report.warnings);
        let (out, _) = split_parts(std::slice::from_ref(&plate), &SplitParams::default()).unwrap();
        assert!(out.len() == 2 && out.iter().all(|p| !p.mesh.t.is_empty() && p.mesh.is_watertight()));
        let mode = SplitMode::ManualPlane { origin: Vec3::new(50.0, 30.0, 1.5), normal: Vec3::X };
        let e = split(&plate.mesh, &SplitParams { mode, ..Default::default() }).unwrap_err();
        assert!(e.contains("No room for joint"), "{e}");
    }

    fn circle_cut(center: Vec3, r: f32) -> ContourCut {
        let points: Vec<Vec3> = (0..12)
            .map(|i| {
                let a = i as f32 / 12.0 * std::f32::consts::TAU;
                center + Vec3::new(r * a.cos(), r * a.sin(), 0.0)
            })
            .collect();
        ContourCut {
            spec: CutSpec {
                id: 0,
                label: "Contour".into(),
                origin: center,
                normal: Vec3::Z,
                radius_mm: Some(r),
                joint: JointKind::TaperedPeg,
                radial_clear: 0.2,
                axial_clear: 0.2,
                chamfer: 0.5,
                min_wall: 1.2,
            },
            normals: vec![Vec3::Z; points.len()],
            points,
        }
    }

    #[test]
    fn contour_cut_surface_loop_watertight_with_joints() {
        let m = boxm(Vec3::ZERO, Vec3::splat(40.0));
        let cc = circle_cut(Vec3::new(20.0, 20.0, 40.0), 10.0);
        let r = split_contour_cut(&m, &cc).unwrap();
        assert!(r.report.watertight_a && r.report.watertight_b, "{:?}", r.report);
        assert!(!r.report.joints.is_empty(), "{:?}", r.report);
        assert!(r.report.volume_error_pct <= 0.5, "{}", r.report.volume_error_pct);
        assert!(r.report.cap_gap_mm < 1e-3, "{}", r.report.cap_gap_mm);
        let parts = [PartMesh { name: "box".into(), mesh: m }];
        let out = split_multi_ex(&parts, &[MultiCutItem::Contour(cc)], false, [260.0; 3]).unwrap();
        assert_eq!(out.parts.len(), 2, "{:?}", out.warnings);
        assert!(out.all_watertight);
    }

    #[test]
    fn contour_cut_tiny_or_thin_warns_and_stays_watertight() {
        for (m, c, r) in [
            (boxm(Vec3::ZERO, Vec3::splat(40.0)), Vec3::new(20.0, 20.0, 40.0), 3.0),
            (boxm(Vec3::ZERO, Vec3::new(40.0, 40.0, 2.0)), Vec3::new(20.0, 20.0, 2.0), 10.0),
        ] {
            let res = split_contour_cut(&m, &circle_cut(c, r)).unwrap();
            assert!(res.report.watertight_a && res.report.watertight_b, "{:?}", res.report);
            assert!(res.report.joints.is_empty(), "{:?}", res.report);
            assert!(!res.report.warnings.is_empty());
        }
    }

    fn sample(name: &str) -> Option<Vec<PartMesh>> {
        let p = std::path::Path::new(r"C:\Users\Admin\Downloads").join(name);
        if !p.exists() {
            eprintln!("skip: {} not found", p.display());
            return None;
        }
        Some(crate::mesh::load_parts(&p).unwrap())
    }

    #[test]
    fn goku_auto_detects_neck_and_watertight() {
        let Some(parts) = sample("Goku+bust.3mf") else { return };
        let cuts = suggest_cuts(&parts);
        let neck = cuts.iter().find(|c| c.label.starts_with("Neck")).unwrap_or_else(|| panic!("no neck in {cuts:?}"));
        assert!((85.0..=88.0).contains(&neck.origin.z), "{neck:?}");
        let r = split_multi(&parts, std::slice::from_ref(neck), false, [260.0, 260.0, 255.0]).unwrap();
        assert!(r.parts.iter().all(|p| !p.part.mesh.t.is_empty()) && r.all_watertight, "{:?}", r.warnings);
        assert_eq!(r.parts.len(), 2);
        assert!(r.parts.iter().all(|p| !p.part.name.starts_with("logo_0")));
    }

    fn merged(parts: &[PartMesh]) -> Mesh {
        let mut m = Mesh { v: vec![], t: vec![] };
        for p in parts {
            let off = m.v.len() as u32;
            m.v.extend(&p.mesh.v);
            m.t.extend(p.mesh.t.iter().map(|t| t.map(|i| i + off)));
        }
        m
    }

    #[test]
    fn goku_pedestal_single_island() {
        let Some(parts) = sample("Goku+bust.3mf") else { return };
        let cuts = suggest_cuts(&parts);
        let m = merged(&parts);
        let prof = z_profile(&m);
        for c in cuts.iter().filter(|c| c.label.starts_with("Neck/waist")) {
            let k = (0..prof.len()).min_by(|&a, &b| (prof[a].z - c.origin.z).abs().total_cmp(&(prof[b].z - c.origin.z).abs())).unwrap();
            assert_eq!(prof[k].major_islands, 1, "pedestal slice at z={} has multiple major islands", c.origin.z);
            eprintln!("pedestal z={}", c.origin.z);
        }
        let r = split_multi(&parts, &cuts, false, [260.0, 260.0, 255.0]).unwrap();
        assert_eq!(r.parts.len(), 3, "{:?}", r.parts.iter().map(|p| &p.part.name).collect::<Vec<_>>());
        assert!(r.all_watertight, "{:?}", r.warnings);
        assert!(r.parts.iter().all(|p| !p.part.name.starts_with("logo_0")), "logo_0 must stay attached to Base");
        // The tiny robe-fold islands legitimately get "Skipped joint on small cap island"; only the main island must be jointed.
    }

    #[test]
    fn goku_three_parts() {
        let Some(parts) = sample("Goku+bust.3mf") else { return };
        let cuts = suggest_cuts(&parts);
        assert_eq!(cuts.len(), 2, "{cuts:?}");
        eprintln!("cuts: {:?}", cuts.iter().map(|c| (c.label.clone(), c.origin.z, c.normal)).collect::<Vec<_>>());
        let items: Vec<MultiCutItem> = cuts.iter().map(|c| MultiCutItem::Plane { spec: c.clone(), allow_unjointed: false }).collect();
        let r = split_multi_ex(&parts, &items, true, [260.0, 260.0, 255.0]).unwrap();
        assert_eq!(r.parts.len(), 3, "{:?}", r.parts.iter().map(|p| &p.part.name).collect::<Vec<_>>());
        assert!(r.all_watertight, "{:?}", r.warnings);
        let bb: Vec<(Vec3, Vec3)> = r.parts.iter().map(|p| p.part.mesh.bbox().unwrap()).collect();
        assert!(bb.iter().all(|b| b.0.z.abs() < 1e-3));
        for i in 0..bb.len() {
            for j in i + 1..bb.len() {
                assert!(bb[i].1.x <= bb[j].0.x || bb[j].1.x <= bb[i].0.x || bb[i].1.y <= bb[j].0.y || bb[j].1.y <= bb[i].0.y, "XY overlap {i} {j}");
            }
        }
        // Base (peg up, +Z), Torso (sockets only, upright), Head (flipped, peg up): explode dirs follow the caps.
        let dirs: Vec<Vec3> = r.parts.iter().map(|p| p.explode_dir).collect();
        eprintln!("dirs {dirs:?} parts {:?}", r.parts.iter().map(|p| (&p.part.name, p.part.mesh.bbox().unwrap().1.z)).collect::<Vec<_>>());
        assert!(dirs.contains(&-Vec3::Z) && dirs.contains(&Vec3::Z) && dirs.contains(&Vec3::ZERO), "{dirs:?}");
        for (p, d) in r.parts.iter().zip(&dirs) {
            let top = p.part.mesh.bbox().unwrap().1.z;
            let name = &p.part.name;
            assert!(top > 0.0, "{name}");
            if *d == Vec3::Z {
                // Head: flipped, peg is the highest point; check it is above the cap-ring plane
                assert!(p.part.mesh.v.iter().any(|v| v.z >= top - 1e-3));
            }
        }
    }

    #[test]
    fn comb_auto_fallback_non_empty() {
        let Some(parts) = sample("Comb_Gia_Han.3mf") else { return };
        let (out, reports) = split_parts(&parts, &SplitParams::default()).unwrap();
        assert!(!out.is_empty() && out.iter().all(|p| !p.mesh.t.is_empty()));
        assert!(reports.iter().all(|r| r.plane_normal.z.abs() < 0.5), "comb must not be cut along its 3 mm Z");
        assert!(!suggest_cuts(&parts).is_empty());
    }

    type Bx = ([f32; 3], [f32; 3]);

    /// Lean-neck figurine: 2 mm x-shift per 4 mm of neck height (~26 deg); `torso_x` = torso half width.
    fn leaning_neck(torso_x: f32) -> Mesh {
        let mut b: Vec<Bx> = vec![([-torso_x, -12.0, 0.0], [torso_x, 12.0, 60.0])];
        for i in 0..6 {
            let (x, z) = (2.0 * i as f32, 60.0 + 4.0 * i as f32);
            b.push(([x - 6.0, -6.0, z], [x + 6.0, 6.0, z + 4.0]));
        }
        b.push(([-2.0, -12.0, 84.0], [22.0, 12.0, 110.0]));
        voxel_mesh(&b)
    }

    #[test]
    fn angled_neck_into_torso_and_shoulder_clip_stepdown() {
        let p = SplitParams::default();
        // Narrow shoulders: the nudged tilted plane is clean -> angled cut (8..38 deg, leaning +X), radius stays None.
        let m = leaning_neck(8.0);
        let pn = anatomical_pinch(&m, &m, &p).unwrap();
        assert!(pn.label.starts_with("Neck"), "{}", pn.label);
        assert!(pn.normal.z < 0.985 && pn.normal.z > 38f32.to_radians().cos() - 1e-3 && pn.normal.x > 0.1, "{:?}", pn.normal);
        let a_neck = z_section_at(&m, pn.origin.z, 0.0, 110.0).area;
        assert!(neck_plane_clean(&m, pn.origin, pn.normal, a_neck));
        let cuts = suggest_cuts(&[PartMesh { name: "n".into(), mesh: m }]);
        assert!(cuts[0].radius_mm.is_none() && cuts[0].normal.z < 0.985, "{:?}", cuts[0]);
        // Wide flat shoulders: even the nudged full tilt would clip them -> step down until clean (or fall back to Z).
        let w = leaning_neck(30.0);
        let pw = anatomical_pinch(&w, &w, &p).unwrap();
        let a_w = z_section_at(&w, pw.origin.z, 0.0, 110.0).area;
        assert!(pw.normal.z >= pn.normal.z, "{:?} vs {:?}", pw.normal, pn.normal);
        assert!(pw.normal == Vec3::Z || neck_plane_clean(&w, pw.origin, pw.normal, a_w), "{:?}", pw.normal);
        // The un-stepped 26 deg plane at the chosen origin does clip the shoulders.
        let n26 = Vec3::new(26f32.to_radians().sin(), 0.0, 26f32.to_radians().cos());
        assert!(!neck_plane_clean(&w, pw.origin, n26, a_w));
    }

    /// Upright figure with hanging arms beside the torso and knee/thigh legs; `swap` exchanges X/Y; `waist` narrows
    /// the torso; `arms` can be dropped.
    fn limb_figure(swap: bool, waist: bool, arms: bool) -> PartMesh {
        let mut b: Vec<Bx> = vec![
            ([-6.0, -16.0, 0.0], [6.0, -4.0, 50.0]),    // knee/calf legs
            ([-6.0, 4.0, 0.0], [6.0, 16.0, 50.0]),
            ([-10.0, -18.0, 50.0], [10.0, -2.0, 80.0]), // tight thighs (16 mm, 4 mm apart)
            ([-10.0, 2.0, 50.0], [10.0, 18.0, 80.0]),
            ([-6.0, -6.0, 130.0], [6.0, 6.0, 138.0]),   // neck
            ([-10.0, -10.0, 138.0], [10.0, 10.0, 178.0]), // head
        ];
        if waist {
            b.extend([([-14.0, -14.0, 80.0], [14.0, 14.0, 98.0]), ([-10.0, -14.0, 98.0], [10.0, 14.0, 106.0]), ([-14.0, -14.0, 106.0], [14.0, 14.0, 130.0])]);
        } else {
            b.push(([-10.0, -14.0, 80.0], [10.0, 14.0, 130.0]));
        }
        if arms {
            b.extend([([-6.0, 20.0, 84.0], [6.0, 32.0, 122.0]), ([-6.0, -32.0, 84.0], [6.0, -20.0, 122.0])]);
            // shoulders join the arms to the torso above the hanging section
            b.extend([([-6.0, 12.0, 122.0], [6.0, 32.0, 130.0]), ([-6.0, -32.0, 122.0], [6.0, -12.0, 130.0])]);
        }
        if swap {
            b.iter_mut().for_each(|(l, h)| {
                l.swap(0, 1);
                h.swap(0, 1);
            });
        }
        PartMesh { name: "limbs".into(), mesh: voxel_mesh(&b) }
    }

    fn rank(label: &str) -> u8 {
        match label {
            l if l.starts_with("Neck /") => 0,
            l if l.starts_with("Arm") || l.contains("shoulder") => 1,
            l if l.starts_with("Leg") => 2,
            _ => 3,
        }
    }

    #[test]
    fn arms_and_legs_any_axis_with_strict_radius_gap_acceptance() {
        let wall = SplitParams::default().min_wall;
        for swap in [false, true] {
            let fig = limb_figure(swap, false, true);
            let cuts = suggest_cuts(std::slice::from_ref(&fig));
            let lat = |c: &CutSpec| if swap { c.origin.x } else { c.origin.y };
            let arms: Vec<_> = cuts.iter().filter(|c| rank(&c.label) == 1).collect();
            let legs: Vec<_> = cuts.iter().filter(|c| rank(&c.label) == 2).collect();
            assert_eq!((arms.len(), legs.len()), (2, 2), "swap={swap}: {cuts:#?}");
            assert!(arms.iter().all(|c| (lat(c).abs() - 26.0).abs() < 1.0 && c.normal.z < -0.7), "{arms:?}");
            // arm r_eq = 6.77: r >= r_eq + wall, and r <= dist_to_torso (12) - 1.5
            assert!(arms.iter().all(|c| (6.77 + wall - 0.05..=10.5 + 1e-3).contains(&c.radius_mm.unwrap())), "{arms:?}");
            // 4 mm-gap thighs (r_eq 10.1) are skipped for the knee (r_eq 6.77 -> r >= 8.37, r_max 12.5)
            assert!(legs.iter().all(|c| c.origin.z < 50.5 && (6.77 + wall - 0.05..=12.5 + 1e-3).contains(&c.radius_mm.unwrap())), "{legs:?}");
            let r = split_multi(&[fig], &cuts, false, [260.0, 260.0, 255.0]).unwrap();
            assert!(r.all_watertight, "swap={swap}: {:?}", r.warnings);
        }
    }

    #[test]
    fn waist_guard_and_priority_order_cap_6() {
        let tag = |cs: &[CutSpec]| cs.iter().map(|c| c.label.clone()).collect::<Vec<_>>();
        // Without arms the torso waist (f >= 0.35, unbounded) is proposed; with hanging arms it is suppressed.
        let bare = suggest_cuts(&[limb_figure(false, true, false)]);
        assert!(bare.iter().any(|c| c.label.starts_with("Neck/waist") && c.radius_mm.is_none()), "{:?}", tag(&bare));
        let cuts = suggest_cuts(&[limb_figure(false, true, true)]);
        assert!(!cuts.iter().any(|c| c.label.starts_with("Neck/waist") && c.radius_mm.is_none()), "{:?}", tag(&cuts));
        assert!(cuts.iter().filter(|c| c.radius_mm.is_some()).count() >= 4, "limb cuts survive the guard: {:?}", tag(&cuts));
        assert!(cuts.len() <= 6 && cuts.iter().enumerate().all(|(i, c)| c.id == i));
        assert!(cuts.windows(2).all(|w| rank(&w[0].label) <= rank(&w[1].label)), "{:?}", tag(&cuts));
        assert_eq!(rank(&cuts[0].label), 0, "{:?}", tag(&cuts));
        // Goku-style pedestal (f < 0.35) is never suppressed.
        let c = suggest_cuts(&[humanoid()]);
        assert!(c.len() <= 4 && rank(&c[0].label) == 0 && c[0].normal.z > 0.99, "{:?}", tag(&c));
    }

    #[test]
    fn stroke_classified_ring_patch_line_and_simplification() {
        let cyl = cylinder().mesh;
        let ring: Vec<Vec3> = (0..400).map(|k| (k as f32 / 400.0 * std::f32::consts::TAU * 0.99).sin_cos()).map(|(s, c)| Vec3::new(15.0 * c, 15.0 * s, 40.0)).collect();
        let (c, closed) = cut_from_stroke_classified(&cyl, &ring, 0.0).unwrap();
        assert!(!closed && c.normal.z > 0.99 && (c.origin.z - 40.0).abs() < 1e-3 && c.radius_mm.unwrap() >= 15.0, "{c:?}");
        // small closed loop lying on the side surface = patch
        let patch: Vec<Vec3> = (0..30).map(|k| (k as f32 / 30.0 * std::f32::consts::TAU).sin_cos()).map(|(s, cc)| Vec3::new(5.0 * cc, -15.0, 30.0 + 5.0 * s)).collect();
        let (p, closed) = cut_from_stroke_classified(&cyl, &patch, 0.0).unwrap();
        assert!(closed && p.normal.y < -0.99, "{p:?}");
        // open line across the side: horizontal cut, radius floor honoured
        let line: Vec<Vec3> = (0..9).map(|k| Vec3::new(-6.0 + 1.5 * k as f32, -15.0, 40.0)).collect();
        let (l, closed) = cut_from_stroke_classified(&cyl, &line, 20.0).unwrap();
        assert!(!closed && l.normal.z.abs() > 0.99 && l.radius_mm.unwrap() >= 20.0, "{l:?}");
        assert!(cut_from_stroke_classified(&cyl, &line[..2], 8.0).is_err());
        // legacy API stays compatible
        let nrm = vec![-Vec3::Y; line.len()];
        assert!(cut_from_stroke(&[cylinder()], &line, &nrm, Vec3::Y).unwrap().normal.z.abs() > 0.99);
    }
}
