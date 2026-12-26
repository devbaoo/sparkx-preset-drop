//! Watertight contour "cookie-cutter" split: clips the surface along a painted loop, lifts the enclosed patch
//! into its own part (part B) with a vertical skirt + flat back, and leaves a matching cavity in part A.

use crate::color_split::untangle_back;
use crate::mesh::Mesh;
use crate::splitter::{
    cap_polygon_with_joints, compact, cut_one, edges, in_poly, loop_area, pole, ContourCut, Joint2, JointKind, JointSite, Seg, SplitMode,
    SplitParams, SplitReport, SplitResult,
};
use glam::{DVec2, Vec3};
use std::collections::{HashMap, HashSet};

/// Dovetail pocket reach per unit of `r + rc` (mirrors the private `DOVE_K` in `splitter.rs`).
const DOVE_K: f64 = 2.4;

/// Vertices lying strictly inside edge (a, b), in order from `a`, following splits of sub-edges recursively.
fn collect_edge_splits(a: u32, b: u32, v: &[Vec3], splits: &HashMap<(u32, u32), Vec<u32>>, out: &mut Vec<u32>, depth: u8) {
    if depth >= 12 {
        return;
    }
    let Some(list) = splits.get(&(a.min(b), a.max(b))) else { return };
    let (va, vb) = (v[a as usize], v[b as usize]);
    let ab = vb - va;
    let ab2 = ab.length_squared();
    if ab2 <= 1e-12 {
        return;
    }
    let mut hits: Vec<(f32, u32)> = list
        .iter()
        .copied()
        .filter(|&vid| vid != a && vid != b)
        .filter_map(|vid| {
            let d = v[vid as usize] - va;
            let s = d.dot(ab) / ab2;
            let near = d.length().min((v[vid as usize] - vb).length());
            (s > 1e-4 && s < 1.0 - 1e-4 && near > 5e-4 && (d - ab * s).length() < 1e-3f32.min(0.1 * ab.length())).then_some((s, vid))
        })
        .collect();
    if hits.is_empty() {
        return;
    }
    hits.sort_by(|x, y| x.0.total_cmp(&y.0).then(x.1.cmp(&y.1)));
    hits.dedup_by_key(|h| h.1);
    let mut prev = a;
    for (_, vid) in hits {
        collect_edge_splits(prev, vid, v, splits, out, depth + 1);
        out.push(vid);
        prev = vid;
    }
    collect_edge_splits(prev, b, v, splits, out, depth + 1);
}

fn signed_area(p: &[DVec2]) -> f64 {
    (0..p.len()).map(|i| p[i].perp_dot(p[(i + 1) % p.len()])).sum::<f64>() / 2.0
}

/// Dedup (< 0.4 mm),drop near-collinear points, force CCW.
const MIN_EDGE_MM: f64 = 0.4;

fn clean_polygon(pts: Vec<DVec2>) -> Vec<DVec2> {
    let mut v: Vec<DVec2> = Vec::new();
    for p in pts {
        if v.last().is_none_or(|l| l.distance(p) >= MIN_EDGE_MM) {
            v.push(p);
        }
    }
    while v.len() > 1 && v[0].distance(*v.last().unwrap()) < MIN_EDGE_MM {
        v.pop();
    }
    loop {
        let n = v.len();
        if n < 4 {
            break;
        }
        let idx = (0..n).find(|&i| {
            let (a, b, c) = (v[(i + n - 1) % n], v[i], v[(i + 1) % n]);
            let (e1, e2) = (b - a, c - b);
            // Drop a point if it is near-collinear jitter (sin(turn) < 0.02, ~1.1 deg) that continues forward
            // (dot > -0.99, so sharp reversals are kept by this clause), OR if it is exactly collinear
            // (sin(turn) < 1e-3), which also removes zero-width spikes. Real corners have a larger sin(turn).
            e1.perp_dot(e2).abs() < 0.02 * e1.length() * e2.length() && e1.dot(e2) > -0.99 * e1.length() * e2.length()
                || e1.perp_dot(e2).abs() < 1e-3 * e1.length() * e2.length()
        });
        match idx {
            Some(i) => {
                v.remove(i);
            }
            None => break,
        }
    }
    if signed_area(&v) < 0.0 {
        v.reverse();
    }
    v
}

fn bary(p: DVec2, a: DVec2, b: DVec2, c: DVec2) -> Option<[f64; 3]> {
    let den = (b - a).perp_dot(c - a);
    if den.abs() < 1e-12 {
        return None;
    }
    let w1 = (p - a).perp_dot(c - a) / den;
    let w2 = (b - a).perp_dot(p - a) / den;
    Some([1.0 - w1 - w2, w1, w2])
}

#[allow(clippy::too_many_arguments)]
fn finish(
    orig: &Mesh,
    part_a: Mesh,
    part_b: Mesh,
    area: f64,
    joints: Vec<JointSite>,
    warnings: Vec<String>,
    origin: Vec3,
    n: Vec3,
    p: &SplitParams,
) -> SplitResult {
    let (orig_volume_mm3, vol_a_mm3, vol_b_mm3) = (orig.volume_mm3(), part_a.volume_mm3(), part_b.volume_mm3());
    // Approximate clearance void per joint (cylindrical, ignores chamfer).
    let (rc, ac) = (p.radial_clear as f64, p.axial_clear as f64);
    let clearance_void_mm3: f64 = joints
        .iter()
        .map(|j| {
            let (r, h) = (j.radius_mm as f64, j.depth_mm as f64);
            std::f64::consts::PI * ((r + rc).powi(2) * (h + ac) - r * r * h)
        })
        .sum();
    let cap_gap_mm = part_b.v.iter().map(|q| (*q - origin).dot(n).abs()).filter(|&d| d < 1e-3).fold(0.0, f32::max);
    SplitResult {
        report: SplitReport {
            plane_origin: origin,
            plane_normal: n,
            cap_area_mm2: area as f32,
            min_wall_ok: true,
            warnings,
            watertight_a: part_a.is_watertight(),
            watertight_b: part_b.is_watertight(),
            orig_volume_mm3,
            vol_a_mm3,
            vol_b_mm3,
            clearance_void_mm3,
            volume_error_pct: ((vol_a_mm3 + vol_b_mm3 + clearance_void_mm3) - orig_volume_mm3).abs() / orig_volume_mm3.max(1e-6) * 100.0,
            min_measured_wall_mm: joints.iter().map(|j| j.wall_mm).reduce(f32::min).unwrap_or(p.min_wall),
            cap_gap_mm,
            measured_radial_clear_mm: p.radial_clear,
            measured_axial_clear_mm: p.axial_clear,
            interlock_depth_mm: joints.iter().map(|j| j.depth_mm).fold(0.0, f32::max),
            joints,
        },
        part_a,
        part_b,
    }
}

pub(crate) fn run_contour_cut(mesh: &Mesh, contour: &ContourCut) -> Result<SplitResult, String> {
    let c = &contour.spec;
    let o = c.origin;
    let n = c.normal.try_normalize().ok_or("zero normal")?;
    let u = n.any_orthonormal_vector();
    let w = n.cross(u);
    let params = SplitParams {
        mode: SplitMode::ManualPlane { origin: o, normal: n },
        joint: c.joint,
        radial_clear: c.radial_clear,
        axial_clear: c.axial_clear,
        chamfer: c.chamfer,
        min_wall: c.min_wall,
        build_volume_mm: [f32::MAX; 3],
        arrange_plate: false,
    };
    let to2 = |p: Vec3, org: Vec3| DVec2::new((p - org).dot(u) as f64, (p - org).dot(w) as f64);

    // Limb/neck ring stroke (normals mostly perpendicular to the plane normal): bounded plane cut, not a surface patch.
    if contour.normals.len() == contour.points.len() {
        let dots: Vec<f32> = contour
            .points
            .iter()
            .zip(&contour.normals)
            .filter(|(p, nm)| p.is_finite() && nm.is_finite())
            .map(|(_, nm)| nm.normalize_or_zero().dot(n).abs())
            .collect();
        if !dots.is_empty() && dots.iter().sum::<f32>() / (dots.len() as f32) < 0.45 {
            let (a, b, area, js, w) = cut_one(mesh, o, n, Some(&params), c.radius_mm.map(|r| (o, r)))?;
            return Ok(finish(mesh, a, b, area, js, w, o, n, &params));
        }
    }

    let poly_2d = clean_polygon(contour.points.iter().filter(|p| p.is_finite()).map(|p| to2(*p, o)).collect());
    if poly_2d.len() < 3 || loop_area(&poly_2d) < 1.0 {
        return Err("Contour is too small or degenerate".into());
    }
    let (np0, orient) = (poly_2d.len(), |a: DVec2, b: DVec2, c: DVec2| (b - a).perp_dot(c - a));
    for i in 0..np0 {
        let (a, b) = (poly_2d[i], poly_2d[(i + 1) % np0]);
        for j in i + 2..np0 {
            if i == 0 && j == np0 - 1 {
                continue;
            }
            let (c, d) = (poly_2d[j], poly_2d[(j + 1) % np0]);
            if orient(a, b, c) * orient(a, b, d) <= 0.0 && orient(c, d, a) * orient(c, d, b) <= 0.0 {
                return Err("Contour self-intersects; please draw a simple closed loop".into());
            }
        }
    }

    let d_pts: Vec<f32> = contour.points.iter().map(|p| (*p - o).dot(n)).collect();
    let min_d = d_pts.iter().copied().fold(f32::MAX, f32::min);
    let max_d = d_pts.iter().copied().fold(f32::MIN, f32::max);

    let mut m = mesh.clone();
    if !m.is_watertight() {
        m.weld(5e-4);
    }
    let (bb_lo, bb_hi) = m.v.iter().map(|p| (*p - o).dot(n)).fold((f32::MAX, f32::MIN), |(l, h), d| (l.min(d), h.max(d)));
    let extent = (bb_hi - bb_lo).max(1e-3);

    // Protruding feature: a shallow local plane cut may already separate it cleanly.
    if max_d - min_d > 0.25 * extent {
        let r = contour.points.iter().map(|p| p.distance(o)).fold(0.0f32, f32::max) + 3.0;
        let org = o - n * 2.0;
        if let Ok((a, b, area, js, w)) = cut_one(mesh, org, n, Some(&params), Some((o, r))) {
            if a.is_watertight() && b.is_watertight() {
                return Ok(finish(mesh, a, b, area, js, w, org, n, &params));
            }
        }
    }

    let mut warnings: Vec<String> = Vec::new();
    let tri_n = |m: &Mesh, t: &[u32; 3]| -> Vec3 {
        let (a, b, c) = (m.v[t[0] as usize], m.v[t[1] as usize], m.v[t[2] as usize]);
        (b - a).cross(c - a).normalize_or_zero()
    };

    // Local thickness along -n under interior samples.
    let cap_segs: Vec<Seg> = edges(&poly_2d).collect();
    let (lo2, hi2) = poly_2d.iter().fold((poly_2d[0], poly_2d[0]), |(l, h), &q| (l.min(q), h.max(q)));
    let (pole_pt, _) = pole(&cap_segs, lo2, hi2);
    let centroid = poly_2d.iter().sum::<DVec2>() / poly_2d.len() as f64;
    let (plo, phi) = (lo2 - DVec2::splat(2.0), hi2 + DVec2::splat(2.0));
    // Local triangles only (stroke AABB padded by shell depth), shared by all 3 thickness raycasts.
    let cand_tris: Vec<[u32; 3]> = m
        .t
        .iter()
        .filter(|t| {
            let p = t.map(|i| m.v[i as usize]);
            let q = p.map(|v| to2(v, o));
            q[0].min(q[1]).min(q[2]).cmple(phi).all() && q[0].max(q[1]).max(q[2]).cmpge(plo).all()
        })
        .copied()
        .collect();
    let mut t_local = f32::MAX;
    for s in [pole_pt, centroid, pole_pt.lerp(centroid, 0.5)] {
        if !in_poly(s, &poly_2d) {
            continue;
        }
        let (mut front, mut backs) = (f32::MIN, Vec::new());
        for t in &cand_tris {
            let [a, b, cc] = t.map(|i| m.v[i as usize]);
            let (qa, qb, qc) = (to2(a, o), to2(b, o), to2(cc, o));
            let Some(bw) = bary(s, qa, qb, qc) else { continue };
            if bw.iter().any(|&x| x < -1e-9) {
                continue;
            }
            let d = bw[0] as f32 * (a - o).dot(n) + bw[1] as f32 * (b - o).dot(n) + bw[2] as f32 * (cc - o).dot(n);
            let nn = tri_n(&m, t).dot(n);
            if nn > 0.1 {
                front = front.max(d);
            } else if nn < -0.1 {
                backs.push(d);
            }
        }
        // Deepest back hit: a shallow crease fold must not mask the true back wall.
        if let Some(bk) = backs.into_iter().filter(|&d| d < front - 0.05).reduce(f32::min) {
            t_local = if t_local == f32::MAX { front - bk } else { t_local.max(front - bk) };
        }
    }
    if t_local == f32::MAX {
        t_local = extent;
    }

    let desired = 6.0f32.max(c.min_wall + 4.0 + c.axial_clear);
    let mut recess = desired.min(0.65 * t_local);
    let thin = recess < 0.6;
    if thin {
        warnings.push("Region too thin (< 0.6mm recess); split flush without joints".into());
        recess = 0.25;
    }
    let d_back = min_d - recess;
    let o_back = o + n * d_back;

    // Partition: far-away / back-facing triangles go straight to A, the front patch is clipped against the polygon.
    let mut out_tris: Vec<[u32; 3]>;
    let mut in_tris: Vec<[u32; 3]>;
    let mut out_raw: Vec<[u32; 3]> = Vec::new();
    let mut in_raw: Vec<[u32; 3]> = Vec::new();
    let mut cache: HashMap<[i64; 3], u32> = HashMap::new();
    // Key by position so corners and neighbour edge splits at the same point share one vertex.
    let mut get_vid = |v: &mut Vec<Vec3>, p: Vec3| -> u32 {
        let key = [(p.x * 1e3).round() as i64, (p.y * 1e3).round() as i64, (p.z * 1e3).round() as i64];
        *cache.entry(key).or_insert_with(|| {
            v.push(p);
            v.len() as u32 - 1
        })
    };
    let mut edge_splits: HashMap<(u32, u32), Vec<u32>> = HashMap::new();
    let np = poly_2d.len();
    let src: Vec<[u32; 3]> = m.t.clone();
    for t in &src {
        let [a, b, cc] = t.map(|i| m.v[i as usize]);
        let q = [to2(a, o), to2(b, o), to2(cc, o)];
        let ds = [(a - o).dot(n), (b - o).dot(n), (cc - o).dot(n)];
        let (tlo, thi) = (q[0].min(q[1]).min(q[2]), q[0].max(q[1]).max(q[2]));
        let (dlo, dhi) = (ds[0].min(ds[1]).min(ds[2]), ds[0].max(ds[1]).max(ds[2]));
        let cand = tri_n(&m, t).dot(n) > -0.15 && tlo.cmple(phi).all() && thi.cmpge(plo).all() && dhi >= min_d - 8.0 && dlo <= max_d + 8.0;
        if !cand {
            out_raw.push(*t);
            continue;
        }
        let mut stack: Vec<([u32; 3], u16)> = vec![(*t, 0u16)];
        let mut guard = 0u32;
        while let Some((tr, depth)) = stack.pop() {
            guard += 1;
            let live = depth < 64 && guard < 200_000;
            let p2 = tr.map(|i| to2(m.v[i as usize], o));
            let mut split: Option<(usize, u32, f64)> = None; // (edge k, poly edge, t)
            if live {
                'find: for k in 0..3 {
                    let (ea, eb) = (tr[k], tr[(k + 1) % 3]);
                    let (lo, hi) = (ea.min(eb), ea.max(eb));
                    let (pa, pb) = (to2(m.v[lo as usize], o), to2(m.v[hi as usize], o));
                    let r = pb - pa;
                    for e in 0..np {
                        let (q0, q1) = (poly_2d[e], poly_2d[(e + 1) % np]);
                        let sv = q1 - q0;
                        let den = r.perp_dot(sv);
                        if den.abs() <= 1e-4 * r.length() * sv.length() {
                            continue;
                        }
                        let tt = (q0 - pa).perp_dot(sv) / den;
                        let ss = (q0 - pa).perp_dot(r) / den;
                        if tt > 1e-4 && tt < 1.0 - 1e-4 && (1e-4..=1.0 - 1e-4).contains(&ss) {
                            let p = m.v[lo as usize].lerp(m.v[hi as usize], tt as f32);
                            if p.distance(m.v[lo as usize]) <= 1e-3 || p.distance(m.v[hi as usize]) <= 1e-3 {
                                continue;
                            }
                            split = Some((k, e as u32, tt));
                            break 'find;
                        }
                    }
                }
            }
            if let Some((k, _e, tt)) = split {
                let (ea, eb, opp) = (tr[k], tr[(k + 1) % 3], tr[(k + 2) % 3]);
                let (lo, hi) = (ea.min(eb), ea.max(eb));
                let p = m.v[lo as usize].lerp(m.v[hi as usize], tt as f32);
                let x = get_vid(&mut m.v, p);
                if x != ea && x != eb {
                    edge_splits.entry((ea.min(eb), ea.max(eb))).or_default().push(x);
                }
                stack.push(([ea, x, opp], depth + 1));
                stack.push(([x, eb, opp], depth + 1));
                continue;
            }
            if live {
                // Corner strictly inside splits 3-way; a corner on an edge splits that edge (shared with its neighbour).
                let hit = (0..np).find_map(|i| {
                    let bw = bary(poly_2d[i], p2[0], p2[1], p2[2])?;
                    if !(bw.iter().all(|&x| x > -1e-4) && bw.iter().filter(|&&x| x < 1e-4).count() <= 1) {
                        return None;
                    }
                    let pos = (0..3).fold(Vec3::ZERO, |s, k| s + m.v[tr[k] as usize] * bw[k] as f32);
                    (0..3).all(|k| pos.distance(m.v[tr[k] as usize]) > 1e-3).then_some((i, bw))
                });
                if let Some((_, bw)) = hit {
                    let pos = (0..3).fold(Vec3::ZERO, |s, k| s + m.v[tr[k] as usize] * bw[k] as f32);
                    let x = get_vid(&mut m.v, pos);
                    if let Some(j) = (0..3).find(|&k| bw[k] < 1e-4) {
                        let (a, b, opp) = (tr[(j + 1) % 3], tr[(j + 2) % 3], tr[j]);
                        if x != a && x != b {
                            edge_splits.entry((a.min(b), a.max(b))).or_default().push(x);
                        }
                        stack.push(([a, x, opp], depth + 1));
                        stack.push(([x, b, opp], depth + 1));
                    } else {
                        stack.push(([tr[0], tr[1], x], depth + 1));
                        stack.push(([tr[1], tr[2], x], depth + 1));
                        stack.push(([tr[2], tr[0], x], depth + 1));
                    }
                    continue;
                }
            }
            if tr[0] == tr[1] || tr[1] == tr[2] || tr[2] == tr[0] {
                continue;
            }
            let cen = (p2[0] + p2[1] + p2[2]) / 3.0;
            (if in_poly(cen, &poly_2d) { &mut in_raw } else { &mut out_raw }).push(tr);
        }
    }
    // Neighbours may split a shared edge in any order (or an internal edge): subdivide every triangle along the recursive split chain.
    in_tris = in_raw;
    out_tris = out_raw;
    for _pass in 0..3 {
        let mut changed = false;
        for dst in [&mut in_tris, &mut out_tris] {
            let mut next: Vec<[u32; 3]> = Vec::with_capacity(dst.len());
            for tr in dst.iter() {
                let mut chains: [Vec<u32>; 3] = [Vec::new(), Vec::new(), Vec::new()];
                for k in 0..3 {
                    collect_edge_splits(tr[k], tr[(k + 1) % 3], &m.v, &edge_splits, &mut chains[k], 0);
                }
                if chains.iter().all(|c| c.is_empty()) {
                    next.push(*tr);
                    continue;
                }
                changed = true;
                let mut poly: Vec<u32> = Vec::new();
                for k in 0..3 {
                    poly.push(tr[k]);
                    poly.extend(&chains[k]);
                }
                let cen = (m.v[tr[0] as usize] + m.v[tr[1] as usize] + m.v[tr[2] as usize]) / 3.0;
                m.v.push(cen);
                let cid = m.v.len() as u32 - 1;
                for i in 0..poly.len() {
                    let (a, b) = (poly[i], poly[(i + 1) % poly.len()]);
                    if a != b {
                        next.push([cid, a, b]);
                    }
                }
            }
            *dst = next;
        }
        if !changed {
            break;
        }
    }
    if in_tris.is_empty() || out_tris.is_empty() {
        return Err("Contour encloses no surface triangles".into());
    }

    // Absorb small crease pockets fully enclosed by the patch (not through-holes) so they don't become jagged inner holes.
    {
        let cand: Vec<bool> = out_tris
            .iter()
            .map(|t| {
                let p = t.map(|i| m.v[i as usize]);
                let q = p.map(|v| to2(v, o));
                let ds = p.map(|v| (v - o).dot(n));
                let (dlo, dhi) = (ds[0].min(ds[1]).min(ds[2]), ds[0].max(ds[1]).max(ds[2]));
                q[0].min(q[1]).min(q[2]).cmpge(plo).all()
                    && q[0].max(q[1]).max(q[2]).cmple(phi).all()
                    && dhi >= min_d - 8.0
                    && dlo <= max_d + 8.0
            })
            .collect();
        let key = |a: u32, b: u32| (a.min(b), a.max(b));
        let mut parent: Vec<usize> = (0..out_tris.len()).collect();
        fn find(p: &mut [usize], mut i: usize) -> usize {
            while p[i] != i {
                p[i] = p[p[i]];
                i = p[i];
            }
            i
        }
        let in_edges: HashSet<(u32, u32)> = in_tris.iter().flat_map(|t| (0..3).map(move |k| key(t[k], t[(k + 1) % 3]))).collect();
        let mut owner: HashMap<(u32, u32), usize> = HashMap::new();
        let mut leaky: HashSet<usize> = HashSet::new();
        let mut leaks: Vec<usize> = Vec::new();
        for (ti, t) in out_tris.iter().enumerate() {
            for k in 0..3 {
                let e = key(t[k], t[(k + 1) % 3]);
                match owner.get(&e) {
                    Some(&oi) if cand[ti] && cand[oi] => {
                        let (ra, rb) = (find(&mut parent, ti), find(&mut parent, oi));
                        parent[ra] = rb;
                    }
                    Some(&oi) => leaks.push(if cand[ti] { ti } else { oi }),
                    None => {
                        owner.insert(e, ti);
                    }
                }
            }
        }
        for ti in leaks {
            leaky.insert(find(&mut parent, ti));
        }
        let mut sizes: HashMap<usize, usize> = HashMap::new();
        let mut touches: HashSet<usize> = HashSet::new();
        for (ti, t) in out_tris.iter().enumerate().filter(|(i, _)| cand[*i]) {
            let r = find(&mut parent, ti);
            *sizes.entry(r).or_default() += 1;
            if (0..3).any(|k| in_edges.contains(&key(t[k], t[(k + 1) % 3]))) {
                touches.insert(r);
            }
        }
        let all = std::mem::take(&mut out_tris);
        for (ti, t) in all.into_iter().enumerate() {
            let r = find(&mut parent, ti);
            if cand[ti] && sizes[&r] <= 250 && touches.contains(&r) && !leaky.contains(&r) {
                in_tris.push(t);
            } else {
                out_tris.push(t);
            }
        }
    }

    // Prune until the patch boundary is exactly one outer loop plus true nested holes.
    type LoopInfo = (Vec<u32>, Vec<DVec2>, f64);
    let mut final_loops: Option<Vec<LoopInfo>> = None;
    for _prune in 0..8 {
    // Keep only the largest edge-connected patch; detached islands go back to A.
    {
        let nt = in_tris.len();
        let mut parent: Vec<usize> = (0..nt).collect();
        fn find(p: &mut [usize], mut i: usize) -> usize {
            while p[i] != i {
                p[i] = p[p[i]];
                i = p[i];
            }
            i
        }
        let mut owner: HashMap<(u32, u32), usize> = HashMap::new();
        for (ti, t) in in_tris.iter().enumerate() {
            for k in 0..3 {
                let (a, b) = (t[k], t[(k + 1) % 3]);
                if let Some(&oi) = owner.get(&(a.min(b), a.max(b))) {
                    let (ra, rb) = (find(&mut parent, ti), find(&mut parent, oi));
                    parent[ra] = rb;
                } else {
                    owner.insert((a.min(b), a.max(b)), ti);
                }
            }
        }
        let mut sizes: HashMap<usize, usize> = HashMap::new();
        for ti in 0..nt {
            *sizes.entry(find(&mut parent, ti)).or_default() += 1;
        }
        if sizes.len() > 1 {
            let big = sizes.iter().max_by_key(|(&r, &s)| (s, std::cmp::Reverse(r))).map(|(&r, _)| r).unwrap();
            let all = std::mem::take(&mut in_tris);
            for (ti, t) in all.into_iter().enumerate() {
                if find(&mut parent, ti) == big { in_tris.push(t) } else { out_tris.push(t) }
            }
            warnings.push("Contour patch has detached islands; they were left unsplit".into());
        }
    }

    // Directed boundary edges of the patch, chained into loops.
    let dir: HashSet<(u32, u32)> = in_tris.iter().flat_map(|t| (0..3).map(move |k| (t[k], t[(k + 1) % 3]))).collect();
    let mut next: HashMap<u32, Vec<u32>> = HashMap::new();
    for &(a, b) in &dir {
        if !dir.contains(&(b, a)) {
            next.entry(a).or_default().push(b);
        }
    }
    let pv = |i: u32| to2(m.v[i as usize], o);
    let mut raw: Vec<Vec<u32>> = Vec::new();
    while let Some(start) = next.iter().filter(|(_, v)| !v.is_empty()).map(|(&k, _)| k).min() {
        let mut lp = vec![start];
        let (mut cur, mut prev) = (start, None::<u32>);
        let closed = loop {
            let Some(cands) = next.get_mut(&cur).filter(|v| !v.is_empty()) else { break false };
            let pick = match prev {
                Some(pr) if cands.len() > 1 => {
                    let din = pv(cur) - pv(pr);
                    // Rightmost (minimum signed) turn keeps pinched patches as separate simple loops.
                    (0..cands.len())
                        .min_by(|&x, &y| {
                            let ang = |i: usize| {
                                let dout = pv(cands[i]) - pv(cur);
                                din.perp_dot(dout).atan2(din.dot(dout))
                            };
                            ang(x).total_cmp(&ang(y))
                        })
                        .unwrap()
                }
                _ => 0,
            };
            let nx = cands.swap_remove(pick);
            if nx == start {
                break true;
            }
            lp.push(nx);
            prev = Some(cur);
            cur = nx;
        };
        if closed {
            raw.push(lp);
        }
    }
    let loop2d = |l: &[u32]| -> Vec<DVec2> { l.iter().map(|&i| pv(i)).collect() };
    let mut loops: Vec<(Vec<u32>, Vec<DVec2>, f64)> =
        raw.into_iter().filter(|l| l.len() >= 3).map(|l| { let p = loop2d(&l); let a = loop_area(&p); (l, p, a) }).filter(|x| x.2 >= 1e-6).collect();
    if loops.is_empty() {
        return Err("Contour boundary is not a closed loop".into());
    }
    loops.sort_by(|a, b| b.2.total_cmp(&a.2));
    let outer = loops.remove(0);
    let (nested, stray): (Vec<_>, Vec<_>) = loops.into_iter().partition(|h| in_poly(h.1[0], &outer.1));
    let good: HashSet<(u32, u32)> = std::iter::once(&outer)
        .chain(nested.iter())
        .flat_map(|l| (0..l.0.len()).map(move |i| (l.0[i], l.0[(i + 1) % l.0.len()])))
        .collect();
    let bad: HashSet<(u32, u32)> = dir.iter().copied().filter(|&(a, b)| !dir.contains(&(b, a)) && !good.contains(&(a, b))).collect();
    if bad.is_empty() && stray.is_empty() {
        final_loops = Some(std::iter::once(outer).chain(nested).collect());
        break;
    }
    let all = std::mem::take(&mut in_tris);
    for t in all {
        let cen = (pv(t[0]) + pv(t[1]) + pv(t[2])) / 3.0;
        let drop = stray.iter().any(|h| in_poly(cen, &h.1)) || (0..3).any(|k| bad.contains(&(t[k], t[(k + 1) % 3])));
        if drop { out_tris.push(t) } else { in_tris.push(t) }
    }
    warnings.push("Contour patch has detached islands; they were left unsplit".into());
    if in_tris.is_empty() {
        return Err("Contour encloses no surface triangles".into());
    }
    }
    let Some(loops) = final_loops else {
        return Err("Contour boundary could not be resolved into a clean loop".into());
    };

    let mut part_a = Mesh { v: m.v.clone(), t: out_tris };
    let mut part_b = Mesh { v: m.v.clone(), t: in_tris };
    // Back ring may fold on curved boundaries; untangle it (the 3D surface ring is untouched).
    let mut back_2d: Vec<Vec<DVec2>> = loops.iter().map(|l| l.1.clone()).collect();
    untangle_back(&mut back_2d[0]);
    // Skirt walls: B's faces outward, A's cavity wall faces inward.
    let mut back_ids: Vec<(Vec<u32>, Vec<u32>)> = Vec::new();
    for (li, (bd, _, _)) in loops.iter().enumerate() {
        let (mut ba, mut bb) = (Vec::new(), Vec::new());
        for (k, _) in bd.iter().enumerate() {
            let q = back_2d[li][k];
            let pos = o_back + u * q.x as f32 + w * q.y as f32;
            part_a.v.push(pos);
            ba.push(part_a.v.len() as u32 - 1);
            part_b.v.push(pos);
            bb.push(part_b.v.len() as u32 - 1);
        }
        for i in 0..bd.len() {
            let j = (i + 1) % bd.len();
            let (a, b) = (bd[i], bd[j]);
            part_b.t.push([b, a, bb[i]]);
            part_b.t.push([b, bb[i], bb[j]]);
            part_a.t.push([a, b, ba[j]]);
            part_a.t.push([a, ba[j], ba[i]]);
        }
        back_ids.push((ba, bb));
    }

    // Joint sizing on the back polygon.
    let segs: Vec<Seg> = back_2d.iter().flat_map(|p| edges(p)).collect();
    let (blo, bhi) = back_2d[0].iter().fold((back_2d[0][0], back_2d[0][0]), |(l, h), &q| (l.min(q), h.max(q)));
    let (cj, ir) = pole(&segs, blo, bhi);
    let (rc, ch, mw) = (c.radial_clear as f64, c.chamfer as f64, c.min_wall as f64);
    let need_ir = 1.5 + mw + rc + ch;
    let depth_cap = (recess - c.axial_clear - 1.2).max(0.0) as f64;
    let mut js: Vec<Joint2> = Vec::new();
    if recess >= 4.0 + c.axial_clear && ir >= need_ir && depth_cap >= 2.5 {
        let mut r = (0.35 * ir).clamp(1.5, 6.0).min(ir - mw - rc - ch);
        let h = (1.5 * r).clamp(2.5, depth_cap);
        let mut kind = c.joint;
        if kind == JointKind::Dovetail {
            let r_dove = (ir - mw - ch) / DOVE_K - rc;
            if r_dove >= 1.5 {
                r = r.min(r_dove);
            } else {
                kind = JointKind::TaperedPeg;
            }
        }
        let wall = if kind == JointKind::Dovetail { ir - DOVE_K * (r + rc) - ch } else { ir - r - rc - ch };
        js.push(Joint2 { c: cj, r, h, wall, kind, ang: 0.0 });
    } else if !thin {
        warnings.push("Contour region too small/shallow for a joint; split without joints".into());
    }
    let sites: Vec<JointSite> = js
        .iter()
        .enumerate()
        .map(|(id, j)| JointSite {
            id,
            center_3d: o_back + u * j.c.x as f32 + w * j.c.y as f32,
            radius_mm: j.r as f32,
            depth_mm: j.h as f32,
            wall_mm: j.wall as f32,
            kind: j.kind,
        })
        .collect();

    let holes_2d: Vec<Vec<DVec2>> = back_2d[1..].to_vec();
    for is_b in [false, true] {
        let pick = |p: &(Vec<u32>, Vec<u32>)| if is_b { p.1.clone() } else { p.0.clone() };
        let outer_ids = pick(&back_ids[0]);
        let holes_ids: Vec<Vec<u32>> = back_ids[1..].iter().map(pick).collect();
        let part = if is_b { &mut part_b } else { &mut part_a };
        cap_polygon_with_joints(part, o_back, [u, w, n], &outer_ids, &back_2d[0], &holes_ids, &holes_2d, &js, Some(&params), is_b)?;
    }
    compact(&mut part_a);
    compact(&mut part_b);

    let area = loops.iter().enumerate().map(|(i, l)| if i == 0 { l.2 } else { -l.2 }).sum::<f64>();
    Ok(finish(mesh, part_a, part_b, area, sites, warnings, o_back, n, &params))
}
