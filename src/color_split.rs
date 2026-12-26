//! Colour split: turns a painted multi-colour model into one watertight single-colour part per colour region.
//! Each secondary colour patch is lifted out with a skirt + back cap (same recipe as `contour_cut`), leaving a
//! matching cavity in the base body; big patches get interlocking joints, tiny ones are flush/unjointed or merged.

use crate::mesh::{ColoredPart, LoadedModelColors, Mesh, PartMesh};
use crate::splitter::{
    cap_polygon_with_joints, compact, cut, edges, in_poly, loop_area, pole, Joint2, JointKind, JointSite, Seg, SplitMode, SplitParams,
    SplitReport,
};
use glam::{DVec2, Vec3};
use std::collections::{HashMap, HashSet};

/// Mirrors the private `DOVE_K` in `splitter.rs`.
const DOVE_K: f64 = 2.4;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SmallPatchPolicy {
    #[default]
    SeparateUnjointed,
    MergeAdjacent,
}

#[derive(Clone, Debug)]
pub struct ColorSplitParams {
    pub joint: JointKind,
    pub radial_clear: f32,
    pub axial_clear: f32,
    pub chamfer: f32,
    pub min_wall: f32,
    pub arrange_plate: bool,
    pub build_volume_mm: [f32; 3],
    pub small_patch_policy: SmallPatchPolicy,
    pub min_patch_area_mm2: f32,
}

impl Default for ColorSplitParams {
    fn default() -> Self {
        let s = SplitParams::default();
        Self {
            joint: s.joint,
            radial_clear: s.radial_clear,
            axial_clear: s.axial_clear,
            chamfer: s.chamfer,
            min_wall: s.min_wall,
            arrange_plate: false,
            build_volume_mm: s.build_volume_mm,
            small_patch_policy: SmallPatchPolicy::default(),
            min_patch_area_mm2: 40.0,
        }
    }
}

#[derive(Clone, Debug)]
pub struct ColorSplitPart {
    pub part: PartMesh,
    pub color_id: u16,
    pub color_hex: String,
    pub explode_dir: Vec3,
    pub has_joints: bool,
}

#[derive(Clone, Debug)]
pub struct ColorSplitResult {
    pub parts: Vec<ColorSplitPart>,
    pub reports: Vec<SplitReport>,
    pub all_watertight: bool,
    pub warnings: Vec<String>,
    pub color_count: usize,
    pub merged_patch_count: usize,
    pub unjointed_patch_count: usize,
}

type SlabOut = (Vec<(Mesh, Vec<JointSite>)>, Vec<SplitReport>);

fn hex_of(model: &LoadedModelColors, id: u16) -> String {
    model.palette.iter().find(|p| p.id == id).map(|p| p.hex.clone()).unwrap_or_else(|| {
        const FALLBACK: [&str; 8] = ["#D8D3C6", "#E53935", "#1E88E5", "#43A047", "#FDD835", "#8E24AA", "#FB8C00", "#00ACC1"];
        FALLBACK[id as usize % FALLBACK.len()].into()
    })
}

fn colors_of(p: &ColoredPart) -> Vec<u16> {
    if p.tri_colors.len() == p.part.mesh.t.len() {
        p.tri_colors.clone()
    } else {
        vec![p.default_color_id; p.part.mesh.t.len()]
    }
}

fn tri_area(m: &Mesh, t: &[u32; 3]) -> f64 {
    let [a, b, c] = t.map(|i| m.v[i as usize]);
    (b - a).cross(c - a).length() as f64 / 2.0
}

/// Connected components of equal colour over shared-edge adjacency, plus per-component neighbour edge-length table.
struct Comps {
    tris: Vec<Vec<usize>>,
    /// (comp, neighbour comp) -> shared boundary length
    shared: HashMap<(usize, usize), f64>,
}

fn components(m: &Mesh, col: &[u16]) -> Comps {
    let mut emap: HashMap<(u32, u32), Vec<usize>> = HashMap::new();
    for (i, t) in m.t.iter().enumerate() {
        for k in 0..3 {
            let (a, b) = (t[k], t[(k + 1) % 3]);
            emap.entry((a.min(b), a.max(b))).or_default().push(i);
        }
    }
    let mut id = vec![usize::MAX; m.t.len()];
    let mut tris: Vec<Vec<usize>> = Vec::new();
    for s in 0..m.t.len() {
        if id[s] != usize::MAX {
            continue;
        }
        let c = tris.len();
        let mut list = vec![];
        let mut stack = vec![s];
        id[s] = c;
        while let Some(i) = stack.pop() {
            list.push(i);
            let t = m.t[i];
            for k in 0..3 {
                let (a, b) = (t[k], t[(k + 1) % 3]);
                for &j in &emap[&(a.min(b), a.max(b))] {
                    if id[j] == usize::MAX && col[j] == col[i] {
                        id[j] = c;
                        stack.push(j);
                    }
                }
            }
        }
        tris.push(list);
    }
    let mut shared: HashMap<(usize, usize), f64> = HashMap::new();
    for (&(a, b), ts) in &emap {
        let len = m.v[a as usize].distance(m.v[b as usize]) as f64;
        for &i in ts {
            for &j in ts {
                if id[i] != id[j] {
                    *shared.entry((id[i], id[j])).or_default() += len;
                }
            }
        }
    }
    Comps { tris, shared }
}

struct Patch {
    loops: Vec<(Vec<u32>, Vec<DVec2>, f64)>,
    n: Vec3,
    u: Vec3,
    w: Vec3,
    o: Vec3,
    min_d: f32,
    ir: f64,
    cj: DVec2,
    nested: bool,
}

fn analyze_patch(m: &Mesh, tris: &[[u32; 3]], base_centroid: Vec3) -> Option<Patch> {
    let mut nsum = Vec3::ZERO;
    let mut cen = Vec3::ZERO;
    let mut cnt = 0.0;
    for t in tris {
        let [a, b, c] = t.map(|i| m.v[i as usize]);
        nsum += (b - a).cross(c - a);
        cen += a + b + c;
        cnt += 3.0;
    }
    cen /= cnt;
    let asum: f32 = tris
        .iter()
        .map(|t| {
            let [a, b, c] = t.map(|i| m.v[i as usize]);
            (b - a).cross(c - a).length()
        })
        .sum();
    // Opposite normals cancel for a 360° band; fall back to a direction from the boundary loops.
    let sym = nsum.length() < 1e-3 * asum.max(1e-9);
    let mut n = if sym { (cen - base_centroid).try_normalize().unwrap_or(Vec3::X) } else { nsum.normalize() };
    let mut u = n.any_orthonormal_vector();
    let mut w = n.cross(u);
    let dir: HashSet<(u32, u32)> = tris.iter().flat_map(|t| (0..3).map(move |k| (t[k], t[(k + 1) % 3]))).collect();
    let mut next: HashMap<u32, Vec<u32>> = HashMap::new();
    for &(a, b) in &dir {
        if !dir.contains(&(b, a)) {
            next.entry(a).or_default().push(b);
        }
    }
    let bverts: Vec<u32> = next.keys().copied().collect();
    if bverts.is_empty() {
        return None;
    }
    let o = bverts.iter().fold(Vec3::ZERO, |s, &i| s + m.v[i as usize]) / bverts.len() as f32;
    let mut raw: Vec<Vec<u32>> = Vec::new();
    let pv0 = |i: u32| DVec2::new((m.v[i as usize] - o).dot(u) as f64, (m.v[i as usize] - o).dot(w) as f64);
    while let Some(start) = next.iter().filter(|(_, v)| !v.is_empty()).map(|(&k, _)| k).min() {
        let mut lp = vec![start];
        let (mut cur, mut prev) = (start, None::<u32>);
        let closed = loop {
            let Some(cands) = next.get_mut(&cur).filter(|v| !v.is_empty()) else { break false };
            let pick = match prev {
                Some(pr) if cands.len() > 1 => {
                    let din = pv0(cur) - pv0(pr);
                    (0..cands.len())
                        .min_by(|&x, &y| {
                            let ang = |i: usize| {
                                let dout = pv0(cands[i]) - pv0(cur);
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
    raw.retain(|l| l.len() >= 3);
    let mut band = false;
    if sym && raw.len() >= 2 {
        if let Some(d) = (loop_centroid(m, &raw[1]) - loop_centroid(m, &raw[0])).try_normalize() {
            n = d;
            u = n.any_orthonormal_vector();
            w = n.cross(u);
            band = true;
        }
    }
    let to2 = |p: Vec3| DVec2::new((p - o).dot(u) as f64, (p - o).dot(w) as f64);
    let pv = |i: u32| to2(m.v[i as usize]);
    let mut loops: Vec<(Vec<u32>, Vec<DVec2>, f64)> = raw
        .into_iter()
        .filter(|l| l.len() >= 3)
        .map(|l| {
            let p: Vec<DVec2> = l.iter().map(|&i| pv(i)).collect();
            let a = loop_area(&p);
            (l, p, a)
        })
        .filter(|x| x.2 >= 1e-6)
        .collect();
    if loops.is_empty() {
        return None;
    }
    loops.sort_by(|a, b| b.2.total_cmp(&a.2));
    let nested = !(band && loops.len() >= 2) && loops[1..].iter().all(|h| in_poly(h.1[0], &loops[0].1));
    let is_band = band && loops.len() >= 2;
    let segs: Vec<Seg> = if is_band { edges(&loops[0].1).collect() } else { loops.iter().flat_map(|l| edges(&l.1)).collect() };
    let (lo, hi) = loops[0].1.iter().fold((loops[0].1[0], loops[0].1[0]), |(l, h), &q| (l.min(q), h.max(q)));
    let (cj, ir) = pole(&segs, lo, hi);
    let min_d = tris.iter().flatten().map(|&i| (m.v[i as usize] - o).dot(n)).fold(f32::MAX, f32::min);
    Some(Patch { loops, n, u, w, o, min_d, ir, cj, nested })
}

#[allow(clippy::too_many_arguments)]
fn make_report(orig: &Mesh, a: &Mesh, b: &Mesh, joints: Vec<JointSite>, warnings: Vec<String>, o: Vec3, n: Vec3, p: &SplitParams) -> SplitReport {
    let (ov, va, vb) = (orig.volume_mm3(), a.volume_mm3(), b.volume_mm3());
    let (rc, ac) = (p.radial_clear as f64, p.axial_clear as f64);
    let void: f64 = joints
        .iter()
        .map(|j| std::f64::consts::PI * ((j.radius_mm as f64 + rc).powi(2) * (j.depth_mm as f64 + ac) - (j.radius_mm as f64).powi(2) * j.depth_mm as f64))
        .sum();
    SplitReport {
        plane_origin: o,
        plane_normal: n,
        cap_area_mm2: 0.0,
        min_wall_ok: true,
        warnings,
        watertight_a: a.is_watertight(),
        watertight_b: b.is_watertight(),
        orig_volume_mm3: ov,
        vol_a_mm3: va,
        vol_b_mm3: vb,
        clearance_void_mm3: void,
        volume_error_pct: ((va + vb + void) - ov).abs() / ov.abs().max(1e-6) * 100.0,
        min_measured_wall_mm: joints.iter().map(|j| j.wall_mm).reduce(f32::min).unwrap_or(p.min_wall),
        cap_gap_mm: 0.0,
        measured_radial_clear_mm: p.radial_clear,
        measured_axial_clear_mm: p.axial_clear,
        interlock_depth_mm: joints.iter().map(|j| j.depth_mm).fold(0.0, f32::max),
        joints,
    }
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

/// Local wall thickness along -n under interior samples of the patch (opposite-wall raycast).
fn local_thickness(m: &Mesh, pt: &Patch) -> f32 {
    let (o, n, u, w) = (pt.o, pt.n, pt.u, pt.w);
    let to2 = |p: Vec3| DVec2::new((p - o).dot(u) as f64, (p - o).dot(w) as f64);
    let outer = &pt.loops[0].1;
    let centroid = outer.iter().sum::<DVec2>() / outer.len() as f64;
    let mut best = f32::MAX;
    for s in [pt.cj, centroid] {
        if !in_poly(s, outer) {
            continue;
        }
        let (mut front, mut backs) = (f32::MIN, Vec::new());
        for t in &m.t {
            let [a, b, c] = t.map(|i| m.v[i as usize]);
            let Some(bw) = bary(s, to2(a), to2(b), to2(c)) else { continue };
            if bw.iter().any(|&x| x < -1e-9) {
                continue;
            }
            let d = bw[0] as f32 * (a - o).dot(n) + bw[1] as f32 * (b - o).dot(n) + bw[2] as f32 * (c - o).dot(n);
            let nn = (b - a).cross(c - a).normalize_or_zero().dot(n);
            if nn > 0.1 {
                front = front.max(d);
            } else if nn < -0.1 {
                backs.push(d);
            }
        }
        if let Some(bk) = backs.into_iter().filter(|&d| d < front - 0.05).reduce(f32::max) {
            best = best.min(front - bk);
        }
    }
    best
}

/// True when the wall directly behind the patch (along -n) belongs to a non-body colour.
fn opposite_patch(m: &Mesh, col: &[u16], pt: &Patch, dom_color: u16) -> bool {
    let (o, n, u, w) = (pt.o, pt.n, pt.u, pt.w);
    let to2 = |p: Vec3| DVec2::new((p - o).dot(u) as f64, (p - o).dot(w) as f64);
    let (mut front, mut backs) = (f32::MIN, Vec::new());
    for (i, t) in m.t.iter().enumerate() {
        let [a, b, c] = t.map(|k| m.v[k as usize]);
        let Some(bw) = bary(pt.cj, to2(a), to2(b), to2(c)) else { continue };
        if bw.iter().any(|&x| x < -1e-9) {
            continue;
        }
        let d = bw[0] as f32 * (a - o).dot(n) + bw[1] as f32 * (b - o).dot(n) + bw[2] as f32 * (c - o).dot(n);
        let nn = (b - a).cross(c - a).normalize_or_zero().dot(n);
        if nn > 0.1 {
            front = front.max(d);
        } else if nn < -0.1 {
            backs.push((d, i));
        }
    }
    backs.into_iter().filter(|&(d, _)| d < front - 0.05).max_by(|a, b| a.0.total_cmp(&b.0)).is_some_and(|(_, i)| col[i] != dom_color)
}

/// True when `pts` is a simple CCW polygon and earcut triangulates it completely with positive triangles.
pub(crate) fn has_clean_earcut(pts: &[DVec2]) -> bool {
    let n = pts.len();
    if n < 3 || pts.iter().enumerate().map(|(i, q)| q.perp_dot(pts[(i + 1) % n])).sum::<f64>() <= 0.0 {
        return false;
    }
    let orient = |a: DVec2, b: DVec2, c: DVec2| (b - a).perp_dot(c - a);
    for i in 0..n {
        let (a, b) = (pts[i], pts[(i + 1) % n]);
        for j in i + 2..n {
            if i == 0 && j == n - 1 {
                continue;
            }
            let (c, d) = (pts[j], pts[(j + 1) % n]);
            if orient(a, b, c) * orient(a, b, d) <= 0.0 && orient(c, d, a) * orient(c, d, b) <= 0.0 {
                return false;
            }
        }
    }
    let flat: Vec<f64> = pts.iter().flat_map(|q| [q.x, q.y]).collect();
    let Ok(tris) = earcutr::earcut(&flat, &[], 2) else { return false };
    tris.len() == (n - 2) * 3 && tris.chunks(3).all(|t| orient(pts[t[0]], pts[t[1]], pts[t[2]]) > 1e-9)
}

/// Untangle the back ring (the 3D surface ring is untouched): Laplacian smoothing, then blend toward an ellipse.
pub(crate) fn untangle_back(pts: &mut [DVec2]) {
    let n = pts.len();
    if n < 4 || has_clean_earcut(pts) {
        return;
    }
    for _ in 0..40 {
        let old = pts.to_vec();
        for i in 0..n {
            pts[i] = 0.5 * old[i] + 0.25 * (old[(i + n - 1) % n] + old[(i + 1) % n]);
        }
        if has_clean_earcut(pts) {
            return;
        }
    }
    let c = pts.iter().fold(DVec2::ZERO, |a, &q| a + q) / n as f64;
    let (lo, hi) = pts.iter().fold((pts[0], pts[0]), |(l, h), &q| (l.min(q), h.max(q)));
    let (rx, ry) = ((hi.x - lo.x) / 2.0, (hi.y - lo.y) / 2.0);
    let ccw = pts.iter().enumerate().map(|(i, q)| q.perp_dot(pts[(i + 1) % n])).sum::<f64>() > 0.0;
    let ell: Vec<DVec2> = (0..n)
        .map(|i| {
            let a = std::f64::consts::TAU * i as f64 / n as f64 * if ccw { 1.0 } else { -1.0 };
            c + DVec2::new(rx * a.cos(), ry * a.sin())
        })
        .collect();
    let base = pts.to_vec();
    for s in 1..=10 {
        let t = s as f64 / 10.0;
        for i in 0..n {
            pts[i] = base[i].lerp(ell[i], t);
        }
        if has_clean_earcut(pts) {
            return;
        }
    }
}

/// Cut a patch out of `pm`; returns the watertight patch mesh, updates `pm` into the parent with a cavity.
#[allow(clippy::too_many_arguments)]
fn extract_patch(
    pm: &mut Mesh,
    patch_tris: Vec<[u32; 3]>,
    pt: &Patch,
    is_primary: bool,
    p: &ColorSplitParams,
    sp: &SplitParams,
    opp: bool,
    t_local: f32,
    warnings: &mut Vec<String>,
) -> Result<(Mesh, Vec<JointSite>, Vec3, SplitParams), String> {
    let (o, n, u, w) = (pt.o, pt.n, pt.u, pt.w);
    let desired = 6.0f32.max(p.min_wall + 4.0 + p.axial_clear);
    let mut recess = desired.min(0.65 * t_local);
    let flush = !is_primary || recess < 0.6;
    if flush {
        recess = (0.65 * t_local).clamp(0.05, 0.5);
    }
    let (rc, ch, mw) = (p.radial_clear as f64, p.chamfer as f64, p.min_wall as f64);
    let need_ir = 1.5 + mw + rc + ch;
    let depth_cap = (recess - p.axial_clear - 1.2).max(0.0) as f64;
    let full = !flush && recess >= 4.0 + p.axial_clear && pt.ir >= need_ir && depth_cap >= 2.5;
    // Adaptive scaled micro-joint for patches too small/shallow for the full-size joint.
    let mut micro: Option<(Joint2, SplitParams)> = None;
    if !full && p.small_patch_policy == SmallPatchPolicy::SeparateUnjointed && pt.ir >= 1.25 && t_local >= 3.2 {
        let ir = pt.ir;
        let t = t_local as f64;
        let max_depth = if opp { 0.42 * t } else { 0.65 * t };
        let rec = (0.4 * max_depth).clamp(1.0, 3.5);
        let rc_eff = rc.min(if ir < 2.0 { 0.15 } else { 0.20 });
        let ac_eff = (p.axial_clear as f64).min(0.20);
        let r_guess = (0.40 * ir).clamp(0.55, 1.2);
        let ch0 = ch.min(0.25 * r_guess).max(0.15);
        let r = r_guess.min(ir - 0.40 - rc_eff - ch0);
        let ch_eff = ch.min(0.25 * r).max(0.15);
        let h_max = max_depth - rec - ac_eff;
        if r >= 0.55 && h_max >= 1.2 {
            let h = (1.5 * r).clamp(1.2, h_max);
            if h > 2.0 * ch_eff && rec + h + ac_eff <= max_depth {
                let kind = if p.joint == JointKind::Dovetail && r < 1.5 { JointKind::TaperedPeg } else { p.joint };
                let wall = if kind == JointKind::Dovetail { ir - DOVE_K * (r + rc_eff) - ch_eff } else { ir - r - rc_eff - ch_eff };
                let sp_eff = SplitParams { chamfer: ch_eff as f32, radial_clear: rc_eff as f32, axial_clear: ac_eff as f32, ..sp.clone() };
                recess = rec as f32;
                micro = Some((Joint2 { c: pt.cj, r, h, wall, kind, ang: 0.0 }, sp_eff));
            }
        }
    }
    let o_back = o + n * (pt.min_d - recess);

    let mut back_2d: Vec<Vec<DVec2>> = pt.loops.iter().map(|l| l.1.clone()).collect();
    untangle_back(&mut back_2d[0]);

    let mut part_b = Mesh { v: pm.v.clone(), t: patch_tris };
    let mut back_ids: Vec<(Vec<u32>, Vec<u32>)> = Vec::new();
    for (li, (bd, _, _)) in pt.loops.iter().enumerate() {
        let (mut ba, mut bb) = (Vec::new(), Vec::new());
        for &q in &back_2d[li] {
            let pos = o_back + u * q.x as f32 + w * q.y as f32;
            pm.v.push(pos);
            ba.push(pm.v.len() as u32 - 1);
            part_b.v.push(pos);
            bb.push(part_b.v.len() as u32 - 1);
        }
        for i in 0..bd.len() {
            let j = (i + 1) % bd.len();
            let (a, b) = (bd[i], bd[j]);
            part_b.t.push([b, a, bb[i]]);
            part_b.t.push([b, bb[i], bb[j]]);
            pm.t.push([a, b, ba[j]]);
            pm.t.push([a, ba[j], ba[i]]);
        }
        back_ids.push((ba, bb));
    }

    let mut js: Vec<Joint2> = Vec::new();
    let mut sp_eff = sp.clone();
    if let Some((j, s)) = micro.take() {
        js.push(j);
        sp_eff = s;
    } else if full {
        let ir = pt.ir;
        let mut r = (0.35 * ir).clamp(1.5, 6.0).min(ir - mw - rc - ch);
        let h = (1.5 * r).clamp(2.5, depth_cap);
        let mut kind = p.joint;
        if kind == JointKind::Dovetail {
            let r_dove = (ir - mw - ch) / DOVE_K - rc;
            if r_dove >= 1.5 {
                r = r.min(r_dove);
            } else {
                kind = JointKind::TaperedPeg;
            }
        }
        let wall = if kind == JointKind::Dovetail { ir - DOVE_K * (r + rc) - ch } else { ir - r - rc - ch };
        js.push(Joint2 { c: pt.cj, r, h, wall, kind, ang: 0.0 });
    }
    let is_micro = !full && !js.is_empty();
    let backup = is_micro.then(|| (pm.clone(), part_b.clone()));
    let holes_2d: Vec<Vec<DVec2>> = back_2d[1..].to_vec();
    let cap = |js: &[Joint2], sp_use: &SplitParams, pm: &mut Mesh, part_b: &mut Mesh| -> Result<(), String> {
        for is_b in [false, true] {
            let pick = |q: &(Vec<u32>, Vec<u32>)| if is_b { q.1.clone() } else { q.0.clone() };
            let outer_ids = pick(&back_ids[0]);
            let holes_ids: Vec<Vec<u32>> = back_ids[1..].iter().map(pick).collect();
            let part = if is_b { &mut *part_b } else { &mut *pm };
            cap_polygon_with_joints(part, o_back, [u, w, n], &outer_ids, &back_2d[0], &holes_ids, &holes_2d, js, Some(sp_use), is_b)?;
        }
        Ok(())
    };
    let capped = cap(&js, &sp_eff, pm, &mut part_b);
    if let Some((pm0, pb0)) = backup {
        if capped.is_err() || !pm.is_watertight() || !part_b.is_watertight() {
            *pm = pm0;
            part_b = pb0;
            js.clear();
            sp_eff = sp.clone();
            cap(&js, &sp_eff, pm, &mut part_b)?;
            warnings.push("micro-joint fell back to flush".into());
        }
    } else {
        capped?;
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
    compact(&mut part_b);
    if js.is_empty() {
        warnings.push("Colour patch emitted flush/unjointed (small, shallow or thin region)".into());
    }
    Ok((part_b, sites, o_back, sp_eff))
}

pub fn split_by_color(model: &LoadedModelColors, params: &ColorSplitParams) -> Result<ColorSplitResult, String> {
    let nonempty: Vec<&ColoredPart> = model.parts.iter().filter(|p| !p.part.mesh.t.is_empty()).collect();
    if nonempty.is_empty() {
        return Err("Model has no triangles".into());
    }
    let distinct: HashSet<u16> = nonempty.iter().flat_map(|p| colors_of(p)).collect();
    let mut warnings: Vec<String> = Vec::new();
    let sp = SplitParams {
        mode: SplitMode::Auto,
        joint: params.joint,
        radial_clear: params.radial_clear,
        axial_clear: params.axial_clear,
        chamfer: params.chamfer,
        min_wall: params.min_wall,
        build_volume_mm: [f32::MAX; 3],
        arrange_plate: false,
    };
    let mut out: Vec<ColorSplitPart> = Vec::new();
    let mut reports: Vec<SplitReport> = Vec::new();
    let (mut merged, mut unjointed) = (0usize, 0usize);

    for cp in &nonempty {
        let mut col = colors_of(cp);
        let first = col[0];
        if col.iter().all(|&c| c == first) {
            out.push(ColorSplitPart {
                part: cp.part.clone(),
                color_id: first,
                color_hex: hex_of(model, first),
                explode_dir: Vec3::ZERO,
                has_joints: false,
            });
            continue;
        }
        let m = &cp.part.mesh;
        let bc = m.v.iter().fold(Vec3::ZERO, |s, &v| s + v) / m.v.len().max(1) as f32;
        let tri_of = |idx: &[usize]| -> Vec<[u32; 3]> { idx.iter().map(|&i| m.t[i]).collect() };

        // Merge pass: reassign sub-threshold patches to the neighbour sharing their longest boundary.
        let mut guard = 0;
        let mut comps = components(m, &col);
        // Speckle pre-pass: absorb paint noise (< 0.5 mm²) into the neighbour with the longest shared edge.
        while comps.tris.len() > 1 {
            let speck = (0..comps.tris.len()).find_map(|c| {
                let a: f64 = comps.tris[c].iter().map(|&i| tri_area(m, &m.t[i])).sum();
                if a >= 0.5 {
                    return None;
                }
                let nb = comps.shared.iter().filter(|(k, _)| k.0 == c).max_by(|a, b| a.1.total_cmp(b.1)).map(|(k, _)| k.1)?;
                Some((c, nb))
            });
            let Some((c, nb)) = speck else { break };
            let nc = col[comps.tris[nb][0]];
            for &i in &comps.tris[c] {
                col[i] = nc;
            }
            comps = components(m, &col);
        }
        if params.small_patch_policy == SmallPatchPolicy::MergeAdjacent {
            'again: loop {
                guard += 1;
                let areas: Vec<f64> = comps.tris.iter().map(|l| l.iter().map(|&i| tri_area(m, &m.t[i])).sum()).collect();
                let dom = (0..areas.len()).max_by(|&a, &b| areas[a].total_cmp(&areas[b])).unwrap();
                let mut order: Vec<usize> = (0..areas.len()).filter(|&c| c != dom).collect();
                order.sort_by(|&a, &b| areas[a].total_cmp(&areas[b]));
                let need_ir = (1.5 + params.min_wall + params.radial_clear + params.chamfer) as f64;
                for c in order {
                    let ir = analyze_patch(m, &tri_of(&comps.tris[c]), bc).map(|p| p.ir).unwrap_or(0.0);
                    if areas[c] >= params.min_patch_area_mm2 as f64 && ir >= need_ir {
                        continue;
                    }
                    let nb = comps.shared.iter().filter(|(k, _)| k.0 == c).max_by(|a, b| a.1.total_cmp(b.1)).map(|(k, _)| k.1);
                    if let Some(nb) = nb {
                        let nc = col[comps.tris[nb][0]];
                        for &i in &comps.tris[c] {
                            col[i] = nc;
                        }
                        merged += 1;
                        comps = components(m, &col);
                        if guard < 256 {
                            continue 'again;
                        }
                    }
                }
                break;
            }
        }

        let areas: Vec<f64> = comps.tris.iter().map(|l| l.iter().map(|&i| tri_area(m, &m.t[i])).sum()).collect();
        let dom = (0..areas.len()).max_by(|&a, &b| areas[a].total_cmp(&areas[b])).unwrap();
        let dom_color = col[comps.tris[dom][0]];
        let mut pm = Mesh { v: m.v.clone(), t: comps.tris[dom].iter().map(|&i| m.t[i]).collect() };
        // Secondary patches stay in the parent until extracted (largest first).
        let mut sec: Vec<usize> = (0..areas.len()).filter(|&c| c != dom).collect();
        sec.sort_by(|&a, &b| areas[b].total_cmp(&areas[a]));
        for &c in &sec {
            pm.t.extend(comps.tris[c].iter().map(|&i| m.t[i]));
        }
        // Co-axial bands (e.g. slabs along one axis): cut the whole mesh monotonically along the axis, one slice per slab.
        let band_axis = |pt: &Patch| -> Vec3 {
            if pt.loops.len() >= 2 {
                (loop_centroid(m, &pt.loops[1].0) - loop_centroid(m, &pt.loops[0].0)).try_normalize().unwrap_or(pt.n)
            } else {
                pt.n
            }
        };
        let infos: Vec<Option<Patch>> = sec.iter().map(|&c| analyze_patch(m, &tri_of(&comps.tris[c]), bc)).collect();
        let axis0 = infos.iter().flatten().find(|p| !p.nested && p.loops.len() >= 2).map(band_axis);
        let all_bands = axis0.is_some_and(|a0| {
            let band_count = infos.iter().filter(|p| p.as_ref().is_some_and(|p| !p.nested && p.loops.len() >= 2 && band_axis(p).dot(a0).abs() > 0.95)).count();
            band_count >= 2 && infos.iter().all(|p| p.as_ref().is_some_and(|p| band_axis(p).dot(a0).abs() > 0.95))
        });
        if all_bands {
            let axis = axis0.unwrap();
            let proj = |i: u32| m.v[i as usize].dot(axis);
            let (gmin, gmax) = m.v.iter().fold((f32::MAX, f32::MIN), |(l, h), v| (l.min(v.dot(axis)), h.max(v.dot(axis))));
            let mut ps: Vec<f32> = comps.tris.iter().flat_map(|l| {
                let (lo, hi) = l.iter().flat_map(|&i| m.t[i]).fold((f32::MAX, f32::MIN), |(lo, hi), v| (lo.min(proj(v)), hi.max(proj(v))));
                [lo, hi]
            }).filter(|&p| p > gmin + 0.1 && p < gmax - 0.1).collect();
            ps.sort_by(f32::total_cmp);
            let mut planes: Vec<f32> = Vec::new();
            for p in ps {
                if planes.last().is_none_or(|&l| p - l > 0.1) {
                    planes.push(p);
                }
            }
            let slab = |joint: bool| -> Result<SlabOut, String> {
                let mut rest = m.clone();
                let mut slices = Vec::new();
                let mut reps = Vec::new();
                for (i, &pl) in planes.iter().enumerate() {
                    let prev = if i == 0 { gmin } else { planes[i - 1] };
                    let next = planes.get(i + 1).copied().unwrap_or(gmax);
                    let j = (joint && pl - prev >= 6.0 && next - pl >= 6.0).then_some(&sp);
                    let (a, b, _, sites, _) = cut(&rest, axis * pl, axis, j, None)?;
                    let top = |q: &Mesh| q.v.iter().map(|v| v.dot(axis)).fold(f32::MIN, f32::max);
                    let (lo, hi) = if top(&a) <= top(&b) { (a, b) } else { (b, a) };
                    reps.push(make_report(&rest, &lo, &hi, sites.clone(), vec![], axis * pl, axis, &sp));
                    slices.push((lo, sites));
                    rest = hi;
                }
                slices.push((rest, vec![]));
                if slices.iter().all(|(q, _)| !q.t.is_empty() && q.is_watertight()) { Ok((slices, reps)) } else { Err("slice not watertight".into()) }
            };
            if let Ok((slices, reps)) = slab(true).or_else(|_| slab(false)) {
                reports.extend(reps);
                let mut prev_joint = false;
                let mut votes: Vec<HashMap<u16, f64>> = vec![HashMap::new(); slices.len()];
                for (i, t) in m.t.iter().enumerate() {
                    let cp_ = t.iter().map(|&v| proj(v)).sum::<f32>() / 3.0;
                    *votes[planes.partition_point(|&p| p < cp_)].entry(col[i]).or_default() += tri_area(m, t);
                }
                for (k, (mesh, sites)) in slices.into_iter().enumerate() {
                    let color = votes[k].iter().max_by(|a, b| a.1.total_cmp(b.1)).map(|(&c, _)| c).unwrap_or(dom_color);
                    let has_joints = !sites.is_empty() || prev_joint;
                    if !has_joints {
                        unjointed += 1;
                    }
                    prev_joint = !sites.is_empty();
                    out.push(ColorSplitPart {
                        part: PartMesh { name: format!("{}_{}_{}", cp.part.name, hex_of(model, color).trim_start_matches('#'), k), mesh },
                        color_id: color,
                        color_hex: hex_of(model, color),
                        explode_dir: Vec3::ZERO,
                        has_joints,
                    });
                }
                continue;
            }
        }
        #[allow(clippy::type_complexity)]
        let mut done: Vec<(Mesh, u16, Vec<JointSite>, Vec3, Vec3, Vec<String>, SplitParams)> = Vec::new();
        let need_ir = (1.5 + params.min_wall + params.radial_clear + params.chamfer) as f64;
        for &c in &sec {
            let ptris = tri_of(&comps.tris[c]);
            let pset: HashSet<[u32; 3]> = ptris.iter().copied().collect();
            let color = col[comps.tris[c][0]];
            let pdir: HashSet<(u32, u32)> = ptris.iter().flat_map(|t| (0..3).map(move |k| (t[k], t[(k + 1) % 3]))).collect();
            if !ptris.is_empty() && pdir.iter().all(|&(a, b)| pdir.contains(&(b, a))) {
                // Closed disconnected shell: no boundary to cut along, so lift it out whole.
                pm.t.retain(|t| !pset.contains(t));
                let mut shell = Mesh { v: m.v.clone(), t: ptris };
                compact(&mut shell);
                unjointed += 1;
                let msg = format!("Disconnected single-colour shell {} separated without joints", hex_of(model, color));
                if !warnings.contains(&msg) {
                    warnings.push(msg);
                }
                done.push((shell, color, vec![], Vec3::ZERO, Vec3::Z, vec![], sp.clone()));
                continue;
            }
            let Some(pt) = analyze_patch(m, &ptris, bc) else {
                warnings.push(format!("Colour patch {} has no closed boundary; left in the body", hex_of(model, color)));
                continue;
            };
            if !pt.nested && pt.loops.len() >= 2 {
                // Band-like region (several disjoint boundary loops): slice it out with two parallel planes.
                let (c1, c2) = (loop_centroid(m, &pt.loops[0].0), loop_centroid(m, &pt.loops[1].0));
                let axis = (c2 - c1).try_normalize().unwrap_or(pt.n);
                let (lo, hi) = if c1.dot(axis) <= c2.dot(axis) { (c1, c2) } else { (c2, c1) };
                let is_primary = areas[c] >= params.min_patch_area_mm2 as f64 && pt.ir >= need_ir;
                let ext = |q: &Mesh, f: fn(f32, f32) -> f32, init: f32| q.v.iter().map(|p| p.dot(axis)).fold(init, f);
                // Cut `src` at `at`, returning (low side, high side); a plane missing the mesh leaves it whole on one side.
                let split_at = |src: &Mesh, at: Vec3, joint: Option<&SplitParams>| -> Result<(Mesh, Mesh, Vec<JointSite>), String> {
                    let d = at.dot(axis);
                    let (emin, emax) = (ext(src, f32::min, f32::MAX), ext(src, f32::max, f32::MIN));
                    if src.t.is_empty() || emin >= d - 5e-3 {
                        return Ok((Mesh { v: vec![], t: vec![] }, src.clone(), vec![]));
                    }
                    if emax <= d + 5e-3 {
                        return Ok((src.clone(), Mesh { v: vec![], t: vec![] }, vec![]));
                    }
                    let joint = if d - emin >= 6.0 && emax - d >= 6.0 { joint } else { None };
                    let (a, b, _, sites, _) = cut(src, at, axis, joint, None)?;
                    Ok(if ext(&a, f32::max, f32::MIN) <= ext(&b, f32::max, f32::MIN) { (a, b, sites) } else { (b, a, sites) })
                };
                let run = |joint: Option<&SplitParams>| -> Result<(Mesh, Mesh, Mesh, Vec<JointSite>), String> {
                    let (below, above, mut s1) = split_at(&pm, lo, joint)?;
                    let (mid, top, s2) = split_at(&above, hi, joint)?;
                    s1.extend(s2);
                    Ok((below, mid, top, s1))
                };
                let mut band = run(if is_primary { Some(&sp) } else { None });
                let bad = match &band {
                    Err(_) => true,
                    Ok((a, b, c, _)) => ![a, b, c].iter().all(|q| q.t.is_empty() || q.is_watertight()),
                };
                if bad && is_primary {
                    band = run(None);
                }
                match band {
                    Ok((below, mid, top, sites)) if !mid.t.is_empty() && [&below, &mid, &top].iter().all(|q| q.t.is_empty() || q.is_watertight()) => {
                        if sites.is_empty() {
                            warnings.push(format!("Band-shaped colour region {} split with two planar cuts (unjointed)", hex_of(model, color)));
                            unjointed += 1;
                        }
                        done.push((mid, color, sites, pt.o, pt.n, vec![], sp.clone()));
                        let mut joined = below;
                        let off = joined.v.len() as u32;
                        joined.v.extend(top.v.iter().copied());
                        joined.t.extend(top.t.iter().map(|t| t.map(|i| i + off)));
                        pm = joined;
                    }
                    _ => warnings.push(format!("Band-shaped colour region {} could not be isolated; left in the body", hex_of(model, color))),
                }
                continue;
            }
            let area = areas[c];
            let is_primary = area >= params.min_patch_area_mm2 as f64 && pt.ir >= need_ir;
            let patch_tris: Vec<[u32; 3]> = ptris.clone();
            if pm.t.iter().filter(|t| pset.contains(*t)).count() < pset.len() {
                warnings.push(format!("Colour patch {} was altered by an earlier cut; left in the body", hex_of(model, color)));
                continue;
            }
            // Measure thickness while the patch's own front surface is still in `pm`.
            let t_local = {
                let v = local_thickness(&pm, &pt);
                if v == f32::MAX { 1e3 } else { v }
            };
            pm.t.retain(|t| !pset.contains(t));
            let mut w = Vec::new();
            let opp = opposite_patch(m, &col, &pt, dom_color);
            match extract_patch(&mut pm, patch_tris, &pt, is_primary, params, &sp, opp, t_local, &mut w) {
                Ok((mesh, sites, ob, sp_eff)) => {
                    if sites.is_empty() {
                        unjointed += 1;
                    }
                    done.push((mesh, color, sites, ob, pt.n, w, sp_eff));
                }
                Err(e) => return Err(format!("Colour patch {}: {e}", hex_of(model, color))),
            }
        }
        compact(&mut pm);
        let dir_body = Vec3::ZERO;
        for (mesh, color, sites, ob, n, w, sp_eff) in done {
            for msg in &w {
                if !warnings.contains(msg) {
                    warnings.push(msg.clone());
                }
            }
            reports.push(make_report(m, &pm, &mesh, sites.clone(), w, ob, n, &sp_eff));
            out.push(ColorSplitPart {
                part: PartMesh { name: format!("{}_{}", cp.part.name, hex_of(model, color).trim_start_matches('#')), mesh },
                color_id: color,
                color_hex: hex_of(model, color),
                explode_dir: n,
                has_joints: !sites.is_empty(),
            });
        }
        if pm.t.is_empty() {
            continue;
        }
        out.push(ColorSplitPart {
            part: PartMesh { name: cp.part.name.clone(), mesh: pm },
            color_id: dom_color,
            color_hex: hex_of(model, dom_color),
            explode_dir: dir_body,
            has_joints: false,
        });
    }

    if distinct.len() <= 1 {
        warnings.push("Model has a single colour; nothing to split by colour".into());
    }
    if params.arrange_plate {
        arrange(&mut out, params.build_volume_mm);
    }
    // Body first, then plugs.
    for pr in &mut out {
        debug_assert!(pr.part.mesh.t.len() >= 4);
    }
    let all_watertight = out.iter().all(|p| p.part.mesh.is_watertight());
    if !all_watertight {
        warnings.push("Some colour parts are not watertight".into());
    }
    Ok(ColorSplitResult {
        color_count: out.iter().map(|p| p.color_id).collect::<HashSet<_>>().len(),
        parts: out,
        reports,
        all_watertight,
        warnings,
        merged_patch_count: merged,
        unjointed_patch_count: unjointed,
    })
}

fn loop_centroid(m: &Mesh, l: &[u32]) -> Vec3 {
    l.iter().fold(Vec3::ZERO, |s, &i| s + m.v[i as usize]) / l.len().max(1) as f32
}

/// Shelf-pack parts on XY with z_min = 0.
fn arrange(parts: &mut [ColorSplitPart], vol: [f32; 3]) {
    let (gap, mut x, mut y, mut row_h) = (5.0f32, 0.0f32, 0.0f32, 0.0f32);
    for p in parts.iter_mut() {
        let Some((lo, hi)) = p.part.mesh.bbox() else { continue };
        let sz = hi - lo;
        if x > 0.0 && x + sz.x > vol[0] {
            x = 0.0;
            y += row_h + gap;
            row_h = 0.0;
        }
        let d = Vec3::new(x - lo.x, y - lo.y, -lo.z);
        p.part.mesh.v.iter_mut().for_each(|q| *q += d);
        x += sz.x + gap;
        row_h = row_h.max(sz.y);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mesh::{load_colored_parts, write_3mf_colored, ColorPaletteItem};

    /// 30 mm box, each face a 6x6 grid; `color(face, i, j)` picks the colour of cell (i, j).
    fn box_model(color: impl Fn(usize, usize, usize) -> u16) -> LoadedModelColors {
        box_model_sized(1.0, color)
    }

    /// Same box with Z scaled by `zs` (e.g. 0.1 -> 30x30x3 mm slab).
    fn box_model_sized(zs: f32, color: impl Fn(usize, usize, usize) -> u16) -> LoadedModelColors {
        let s = 30.0f32;
        let faces: [(Vec3, Vec3, Vec3); 6] = [
            (Vec3::new(0., 0., s), Vec3::X, Vec3::Y),
            (Vec3::ZERO, Vec3::Y, Vec3::X),
            (Vec3::new(s, 0., 0.), Vec3::Y, Vec3::Z),
            (Vec3::ZERO, Vec3::Z, Vec3::Y),
            (Vec3::new(0., s, 0.), Vec3::Z, Vec3::X),
            (Vec3::ZERO, Vec3::X, Vec3::Z),
        ];
        let n = 6usize;
        let step = s / n as f32;
        let mut v: Vec<Vec3> = Vec::new();
        let mut map: HashMap<[i32; 3], u32> = HashMap::new();
        let mut vid = |p: Vec3, v: &mut Vec<Vec3>| -> u32 {
            let k = [(p.x * 100.0).round() as i32, (p.y * 100.0).round() as i32, (p.z * 100.0).round() as i32];
            *map.entry(k).or_insert_with(|| {
                v.push(p);
                v.len() as u32 - 1
            })
        };
        let (mut t, mut tc) = (Vec::new(), Vec::new());
        for (f, (o, a, b)) in faces.iter().enumerate() {
            for i in 0..n {
                for j in 0..n {
                    let p = |di: usize, dj: usize| *o + *a * (step * (i + di) as f32) + *b * (step * (j + dj) as f32);
                    let ids = [vid(p(0, 0), &mut v), vid(p(1, 0), &mut v), vid(p(1, 1), &mut v), vid(p(0, 1), &mut v)];
                    t.push([ids[0], ids[1], ids[2]]);
                    t.push([ids[0], ids[2], ids[3]]);
                    let c = color(f, i, j);
                    tc.extend([c, c]);
                }
            }
        }
        // Faces are wound by (a x b); fix orientation by volume sign.
        v.iter_mut().for_each(|p| p.z *= zs);
        let mut mesh = Mesh { v, t };
        if mesh.volume_mm3() < 0.0 {
            mesh.t.iter_mut().for_each(|x| x.swap(1, 2));
        }
        let palette = (1..=8u16).map(|id| ColorPaletteItem { id, hex: format!("#{:02X}{:02X}{:02X}", id * 30, 100, 255 - id * 20), label: format!("C{id}") }).collect();
        LoadedModelColors { palette, parts: vec![ColoredPart { part: PartMesh { name: "box".into(), mesh }, default_color_id: 1, tri_colors: tc }] }
    }

    #[test]
    fn synthetic_multicolor_8_color_and_threshold() {
        // Big 3x3 patch on top (colour 2), one small cell on +X (colour 3).
        let model = box_model(|f, i, j| match (f, i, j) {
            (0, 2..=4, 2..=4) => 2,
            (2, 2, 2) => 3,
            _ => 1,
        });
        let r = split_by_color(&model, &ColorSplitParams::default()).unwrap();
        assert_eq!(r.parts.len(), 3, "{:?}", r.warnings);
        assert!(r.all_watertight, "{:?}", r.warnings);
        assert_eq!(r.unjointed_patch_count, 0, "{:?}", r.warnings);
        assert!(r.parts.iter().any(|p| p.color_id == 2 && p.has_joints));
        assert!(r.parts.iter().any(|p| p.color_id == 3 && p.has_joints), "{:?}", r.warnings);

        let r2 = split_by_color(&model, &ColorSplitParams { small_patch_policy: SmallPatchPolicy::MergeAdjacent, ..Default::default() }).unwrap();
        assert_eq!(r2.merged_patch_count, 1);
        assert_eq!(r2.parts.len(), 2);

        let path = std::env::temp_dir().join("color_split_roundtrip.3mf");
        let refs: Vec<(&str, &Mesh, u16, &str)> = r.parts.iter().map(|p| (p.part.name.as_str(), &p.part.mesh, p.color_id, p.color_hex.as_str())).collect();
        write_3mf_colored(&path, &refs).unwrap();
        let back = load_colored_parts(&path).unwrap();
        assert_eq!(back.parts.len(), r.parts.len());
        assert!(back.parts.iter().all(|p| p.tri_colors.is_empty() || p.tri_colors.iter().all(|&c| c == p.tri_colors[0])));
        assert!(!String::from_utf8_lossy(&std::fs::read(&path).unwrap()).contains("paint_color"));
    }

    #[test]
    fn micro_patch_too_thin_stays_flush() {
        let model = box_model_sized(0.1, |f, i, j| if (f, i, j) == (0, 2, 2) { 3 } else { 1 });
        let r = split_by_color(&model, &ColorSplitParams::default()).unwrap();
        assert_eq!(r.unjointed_patch_count, 1, "{:?}", r.warnings);
        assert!(r.all_watertight, "{:?}", r.warnings);
    }

    #[test]
    fn dog_multicolor_both_policies() {
        let path = std::path::Path::new(r"C:\Users\Admin\Downloads\dog+multicolor.3mf");
        if !path.exists() {
            return;
        }
        let model = load_colored_parts(path).unwrap();
        let r = split_by_color(&model, &ColorSplitParams::default()).unwrap();
        assert_eq!(r.parts.len(), 4, "{:?}", r.warnings);
        assert!(r.all_watertight);
        assert!(r.unjointed_patch_count < 3, "{:?}", r.warnings);
        assert!(r.parts.iter().filter(|p| p.has_joints).count() >= 1);
        assert!(r.reports.iter().flat_map(|x| &x.joints).all(|j| j.radius_mm >= 0.55));
        let r = split_by_color(&model, &ColorSplitParams { small_patch_policy: SmallPatchPolicy::MergeAdjacent, ..Default::default() }).unwrap();
        assert_eq!(r.parts.len(), 1);
        assert_eq!(r.merged_patch_count, 3);
    }

    #[test]
    fn goku_single_color_guard() {
        let path = std::path::Path::new(r"C:\Users\Admin\Downloads\Goku+bust.3mf");
        if !path.exists() {
            return;
        }
        let model = load_colored_parts(path).unwrap();
        let r = split_by_color(&model, &ColorSplitParams::default()).unwrap();
        assert_eq!(r.color_count, 1);
        assert!(!r.parts.is_empty() && r.all_watertight);
        assert!(!r.warnings.is_empty());
    }
}
