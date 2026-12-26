//! Close an exact non-planar seam with complementary keyed or tapered seats.
//!
//! One frame: `normal` points from the socket half A to the peg half B and the
//! rim is counter-clockwise seen from +normal. A transition leaves the rim,
//! reaches a hidden flat seat and is reused (reversed) by B, so the two caps
//! coincide. A socket is cut into the seat and B's peg enters it with the
//! requested radial and axial clearance. Clearance, cap gap and wall checks use
//! the finished triangles rather than the configuration.
use crate::mesh::Mesh;
use crate::splitter::{compact, edges, pole, fix_t_junctions, CutSpec, JointKind, JointSite, SplitReport, SplitResult};
use glam::{DVec2, DVec3};
use std::collections::{BTreeSet, HashMap, HashSet};
use std::f64::consts::{PI, TAU};
use std::ops::Range;

const KEY_SEGMENTS: usize = 40;
/// D-flat chord position as a fraction of the key radius.
const FLAT: f64 = 0.6;
const TAPER_DEG: f64 = 3.0;
/// Socket depth tried first, as a multiple of the key radius, then shorter.
const DEPTHS: [f64; 5] = [1.2, 1.0, 0.8, 0.6, 0.4];
const CAP_TOL_MM: f64 = 1e-3;
const CLEAR_TOL_MM: f64 = 1e-3;
const VOLUME_TOL_PCT: f64 = 0.01;

type Tri = [DVec3; 3];

enum Fail {
    /// A shorter key may still fit.
    Wall(String),
    Fatal(String),
}

pub(crate) fn close_seam(original: &Mesh, a: Mesh, b: Mesh, rim: &[u32], spec: &CutSpec) -> Result<SplitResult, String> {
    let [radial, axial, chamfer, wall] = [spec.radial_clear, spec.axial_clear, spec.chamfer, spec.min_wall].map(f64::from);
    if !(0. < radial && radial <= 2. && 0. < axial && axial <= 2.) {
        return Err("Radial and axial clearance must be between 0 and 2 mm".into());
    }
    if !(chamfer >= 0. && chamfer.is_finite() && wall > 0. && wall.is_finite()) {
        return Err("Chamfer must not be negative and the minimum wall must be positive".into());
    }
    let tapered = match spec.joint {
        JointKind::KeyedPeg => false,
        JointKind::TaperedPeg => true,
        JointKind::Dovetail => return Err("Dovetail is not a seam joint; choose a keyed or tapered peg".into()),
    };
    let n = spec.normal.as_dvec3().try_normalize().ok_or("Invalid pull direction")?;
    check_rim(&a, &b, rim)?;
    let plan = Plan::new(&a, rim, n, [radial, axial, chamfer, wall], tapered)?;
    let mut wall_error = None;
    for f in DEPTHS {
        let depth = plan.k * f;
        if depth - axial - chamfer < 1. {
            continue;
        }
        match plan.attempt(original, &a, &b, rim, depth, spec.joint) {
            Ok(done) => return Ok(done),
            Err(Fail::Wall(e)) => wall_error = Some(e),
            Err(Fail::Fatal(e)) => return Err(e),
        }
    }
    Err(wall_error.unwrap_or_else(|| "Key is too shallow for the requested clearances".into()))
}

/// Both halves must hold every rim edge exactly once: A against the rim
/// order, B along it, so that closing triangles can follow the rim CCW (A)
/// or reversed (B).
fn check_rim(a: &Mesh, b: &Mesh, rim: &[u32]) -> Result<(), String> {
    let k = rim.len();
    let distinct: BTreeSet<_> = rim.iter().collect();
    if k < 4 || distinct.len() != k || rim.iter().any(|&i| i as usize >= a.v.len().min(b.v.len())) {
        return Err("Seam rim is missing or repeats a vertex".into());
    }
    let forward: BTreeSet<_> = (0..k).map(|i| (rim[i], rim[(i + 1) % k])).collect();
    let count = |m: &Mesh, along: bool| {
        m.t.iter()
            .flat_map(|t| (0..3).map(move |e| (t[e], t[(e + 1) % 3])))
            .filter(|&(x, y)| forward.contains(&if along { (x, y) } else { (y, x) }))
            .count()
    };
    if count(a, false) != k || count(a, true) != 0 || count(b, true) != k || count(b, false) != 0 {
        return Err("Seam rim does not match the oriented boundary of both halves".into());
    }
    Ok(())
}

struct Plan {
    o: DVec3,
    u: DVec3,
    v: DVec3,
    n: DVec3,
    /// Pole of the projected rim, in (u, v).
    c: DVec2,
    /// Rim relative to `c`.
    rim: Vec<DVec2>,
    z_seat: f64,
    seat_radius: f64,
    k: f64,
    /// Horizontal socket offset whose perpendicular gap to a tapered wall is the radial clearance.
    gap: f64,
    tau: f64,
    tapered: bool,
    axial: f64,
    chamfer: f64,
    wall: f64,
}

impl Plan {
    fn new(a: &Mesh, rim: &[u32], n: DVec3, [radial, axial, chamfer, wall]: [f64; 4], tapered: bool) -> Result<Self, String> {
        let bad = || "Seam rim cannot be projected along the pull direction; adjust the seam or axis".to_string();
        let pts: Vec<DVec3> = rim.iter().map(|&i| a.v[i as usize].as_dvec3()).collect();
        let o = pts.iter().sum::<DVec3>() / pts.len() as f64;
        let u = n.any_orthonormal_vector();
        let v = n.cross(u);
        let flat: Vec<DVec2> = pts.iter().map(|&p| DVec2::new((p - o).dot(u), (p - o).dot(v))).collect();
        let segs = edges(&flat).collect::<Vec<_>>();
        if segs.iter().map(|(a,b)| a.perp_dot(*b)).sum::<f64>() <= 1e-6 {
            return Err(bad());
        }
        let (lo, hi) = flat.iter().fold((flat[0],flat[0]), |(l,h), &p| (l.min(p),h.max(p)));
        let (c, rho) = pole(&segs, lo, hi);
        let rel: Vec<DVec2> = flat.iter().map(|&p| p - c).collect();
        let tau = if tapered { TAPER_DEG.to_radians().tan() } else { 0. };
        let gap = radial * (1. + tau * tau).sqrt();
        // Leave a flat landing around the socket and room for a sloped transition.
        let k = (rho * 0.4).clamp(2.0, 6.0).min(rho - wall - gap - 0.6);
        if k < 1.5 || k * (1. - FLAT) <= gap {
            return Err(format!("Seam rim is too small for a peg with {wall:.2} mm walls"));
        }
        let seat_radius = k + wall + gap + 0.1;
        let inradius = if tapered { k * (PI / KEY_SEGMENTS as f64).cos() } else { FLAT * k };
        if DEPTHS[0] * k * tau + chamfer > 0.8 * inradius {
            return Err("Chamfer is too large for the key".into());
        }
        Ok(Self { o, u, v, n, c, rim: rel, z_seat: 0., seat_radius, k, gap, tau, tapered, axial, chamfer, wall })
    }

    fn at(&self, p: DVec2, z: f64) -> DVec3 {
        self.o + self.u * (p.x + self.c.x) + self.v * (p.y + self.c.y) + self.n * z
    }

    fn attempt(&self, original: &Mesh, a0: &Mesh, b0: &Mesh, rim: &[u32], depth: f64, kind: JointKind) -> Result<SplitResult, Fail> {
        let (dw, tau) = (depth - self.axial - self.chamfer, self.tau);
        let outline = key_outline(self.k, self.tapered);
        let ring = |off: f64, t: f64| -> Vec<DVec3> { offset(&outline, off).iter().map(|&p| self.at(p, self.z_seat - t)).collect() };
        let q_top = ring(self.gap, 0.);
        let q_floor = ring(self.gap - depth * tau, depth);
        let p_top = ring(0., 0.);
        let p_wall = ring(-dw * tau, dw);
        let p_tip = (self.chamfer > 0.).then(|| ring(-dw * tau - self.chamfer, dw + self.chamfer));
        let seat_xy = key_outline(self.seat_radius, true);
        let seat: Vec<DVec3> = seat_xy.iter().map(|&p| self.at(p, self.z_seat)).collect();
        let (top_c, floor_c, tip_c) = (self.at(DVec2::ZERO, self.z_seat), self.at(DVec2::ZERO, self.z_seat - depth), self.at(DVec2::ZERO, self.z_seat - depth + self.axial));
        let (hole_a, hole_b) = (offset(&outline, self.gap), outline.clone());

        // The socket must lie inside the body, clear of the skin by the minimum wall.
        let m = q_top.len();
        let dir = (-self.n + self.u * 0.0113 + self.v * 0.0071).normalize();
        let too_thin = || Fail::Wall(format!("Socket wall would be thinner than {:.2} mm at {depth:.1} mm depth; move the seam or shorten the key", self.wall));
        if !inside(original, floor_c, dir) {
            return Err(too_thin());
        }

        let (mut a, mut b) = (a0.clone(), b0.clone());
        let (sa, qa, fa, ca) = (add(&mut a, &seat), add(&mut a, &q_top), add(&mut a, &q_floor), add(&mut a, &[floor_c]));
        let cap_a = a.t.len();
        annulus(&mut a, rim, &self.rim, &sa, &seat_xy, false)?;
        let transition_end = a.t.len();
        annulus(&mut a, &sa, &seat_xy, &qa, &hole_a, false)?;
        let wall_a = a.t.len();
        band(&mut a.t, &qa, &fa, false);
        let floor_start = a.t.len();
        fan(&mut a.t, ca[0], &fa, false);
        let ranges_a = (cap_a..wall_a, wall_a..floor_start, floor_start..a.t.len());

        let wall_mm = wall_distance(&tris(&a, wall_a..a.t.len()).collect::<Vec<_>>(), tris(&a, 0..cap_a));
        if !wall_mm.is_finite() || wall_mm < self.wall {
            return Err(too_thin());
        }
        let (sb, pt, pw) = (add(&mut b, &seat), add(&mut b, &p_top), add(&mut b, &p_wall));
        let cap_b = b.t.len();
        // A and B start with the same vertex array, so the rim and seat IDs coincide.
        if sa != sb { return Err(Fail::Fatal("Seat index mismatch".into())); }
        b.t.extend(a.t[cap_a..transition_end].iter().map(|&[i,j,k]| [i,k,j]));
        annulus(&mut b, &sb, &seat_xy, &pt, &hole_b, true)?;
        let wall_b = b.t.len();
        band(&mut b.t, &pt, &pw, true);
        let tip_start = b.t.len();
        let tip_ring = match &p_tip {
            Some(ring) => {
                let ids = add(&mut b, ring);
                band(&mut b.t, &pw, &ids, true);
                ids
            }
            None => pw.clone(),
        };
        let fan_start = b.t.len();
        let tc = add(&mut b, &[tip_c]);
        fan(&mut b.t, tc[0], &tip_ring, true);
        let ranges_b = (cap_b..wall_b, wall_b..tip_start, fan_start..b.t.len());

        let fatal = |s: &str| Fail::Fatal(s.to_string());
        let up = |m: &Mesh, r: &Range<usize>, sign: f64| tris(m, r.clone()).all(|[p, q, s]| (q - p).cross(s - p).dot(self.n) * sign > 1e-9);
        if !(up(&a, &ranges_a.0, 1.) && up(&a, &ranges_a.2, 1.) && up(&b, &ranges_b.0, -1.) && up(&b, &ranges_b.2, -1.)) {
            return Err(fatal("Seat triangulation folded; the rim is too irregular for a keyed seat"));
        }

        // Everything below is measured from the finished triangles.
        let used = |m: &Mesh, r: &Range<usize>| -> BTreeSet<u32> { m.t[r.clone()].iter().flatten().copied().collect() };
        let pos = |m: &Mesh, ids: BTreeSet<u32>| -> Vec<DVec3> { ids.into_iter().map(|i| m.v[i as usize].as_dvec3()).collect() };
        let soup = |m: &Mesh, r: &Range<usize>| Soup::new(tris(m, r.clone()));
        let (a_cap, b_cap) = (used(&a, &ranges_a.0), used(&b, &ranges_b.0));
        let b_cap_open: BTreeSet<u32> = b_cap.difference(&used(&b, &ranges_b.1)).copied().collect();
        let n_rim = rim.len() + seat.len();
        if a_cap.len() != n_rim + m || b_cap_open.len() != n_rim {
            return Err(fatal("Cap gap could not be sampled completely"));
        }
        let (cap_a_soup, cap_b_soup) = (soup(&a, &ranges_a.0), soup(&b, &ranges_b.0));
        let cap_gap = [
            pos(&a, a_cap).into_iter().map(|p| cap_b_soup.dist(p, f64::INFINITY)).fold(0., f64::max),
            pos(&b, b_cap_open).into_iter().map(|p| cap_a_soup.dist(p, f64::INFINITY)).fold(0., f64::max),
        ]
        .into_iter()
        .fold(0., f64::max);
        let (socket_wall, peg_wall) = (soup(&a, &ranges_a.1), soup(&b, &ranges_b.1));
        let radial_mm = peg_wall.min_dist(pos(&a, used(&a, &ranges_a.1)).into_iter(), f64::INFINITY).min(socket_wall.min_dist(pos(&b, used(&b, &ranges_b.1)).into_iter(), f64::INFINITY));
        let axial_mm = soup(&a, &ranges_a.2).min_dist(pos(&b, used(&b, &ranges_b.2)).into_iter(), f64::INFINITY);
        let radial_cfg = self.gap / (1. + tau * tau).sqrt();
        if cap_gap >= CAP_TOL_MM {
            return Err(fatal("Mating caps do not coincide"));
        }
        if (radial_mm - radial_cfg).abs() > CLEAR_TOL_MM || (axial_mm - self.axial).abs() > CLEAR_TOL_MM {
            return Err(Fail::Fatal(format!("Measured clearance {radial_mm:.3}/{axial_mm:.3} mm differs from the requested {radial_cfg:.3}/{:.3} mm", self.axial)));
        }
        if !a.is_watertight() || !b.is_watertight() {
            return Err(fatal("Seat construction is not watertight"));
        }
        let height = |m: &Mesh, ids: BTreeSet<u32>, pick: fn(f64, f64) -> f64, start: f64| ids.into_iter().fold(start, |h, i| pick(h, m.v[i as usize].as_dvec3().dot(self.n)));
        let seat_h = height(&b, BTreeSet::from([sb[0]]), f64::min, f64::MAX);
        let peg_len = seat_h - height(&b, used(&b, &ranges_b.2), f64::min, f64::MAX);
        let socket_depth = seat_h - height(&a, used(&a, &ranges_a.2), f64::min, f64::MAX);

        // The void is the cavity minus the peg, built independently of A and B.
        let mut peg_rings = vec![&p_top, &p_wall];
        peg_rings.extend(p_tip.as_ref());
        let void = column(&[&q_top, &q_floor], top_c, floor_c) - column(&peg_rings, top_c, tip_c);
        let (vol_o, vol_a, vol_b) = (original.volume_mm3(), a.volume_mm3(), b.volume_mm3());
        let error = (vol_o - vol_a - vol_b - void).abs() / vol_o.abs() * 100.;
        if vol_a <= 0. || vol_b <= 0. || error > VOLUME_TOL_PCT {
            return Err(Fail::Fatal(format!("Seam volumes do not balance ({error:.4} % off)")));
        }

        let report = SplitReport {
            plane_origin: top_c.as_vec3(),
            plane_normal: self.n.as_vec3(),
            cap_area_mm2: tris(&a, ranges_a.0.clone()).map(|[p, q, s]| 0.5 * (q - p).cross(s - p).length()).sum::<f64>() as f32,
            joints: vec![JointSite { id: 0, center_3d: top_c.as_vec3(), radius_mm: self.k as f32, depth_mm: socket_depth as f32, wall_mm: wall_mm as f32, kind }],
            min_wall_ok: wall_mm >= self.wall,
            warnings: vec![],
            watertight_a: true,
            watertight_b: true,
            orig_volume_mm3: vol_o,
            vol_a_mm3: vol_a,
            vol_b_mm3: vol_b,
            clearance_void_mm3: void,
            volume_error_pct: error,
            min_measured_wall_mm: wall_mm as f32,
            cap_gap_mm: cap_gap as f32,
            measured_radial_clear_mm: radial_mm as f32,
            measured_axial_clear_mm: axial_mm as f32,
            interlock_depth_mm: peg_len as f32,
        };
        compact(&mut a);
        compact(&mut b);
        Ok(SplitResult { part_a: a, part_b: b, report })
    }
}

/// CCW key outline: a D (flat chord on +u, blocks rotation) or a plain circle.
fn key_outline(k: f64, tapered: bool) -> Vec<DVec2> {
    let at = |a: f64| DVec2::new(k * a.cos(), k * a.sin());
    if tapered {
        (0..KEY_SEGMENTS).map(|i| at(TAU * i as f64 / KEY_SEGMENTS as f64)).collect()
    } else {
        let a0 = FLAT.acos();
        (0..=KEY_SEGMENTS).map(|i| at(a0 + (TAU - 2. * a0) * i as f64 / KEY_SEGMENTS as f64)).collect()
    }
}

/// Mitred parallel offset of a CCW polygon (positive = outward); every edge moves exactly `d`.
fn offset(ring: &[DVec2], d: f64) -> Vec<DVec2> {
    let m = ring.len();
    let normal = |i: usize| {
        let e = ring[(i + 1) % m] - ring[i];
        DVec2::new(e.y, -e.x).normalize()
    };
    (0..m)
        .map(|i| {
            let (p, q) = (normal((i + m - 1) % m), normal(i));
            ring[i] + (p + q) * (d / (1. + p.dot(q)))
        })
        .collect()
}

fn add(m: &mut Mesh, pts: &[DVec3]) -> Vec<u32> {
    let s = m.v.len() as u32;
    m.v.extend(pts.iter().map(|p| p.as_vec3()));
    (s..s + pts.len() as u32).collect()
}

fn emit(t: &mut Vec<[u32; 3]>, [a, b, c]: [u32; 3], flip: bool) {
    t.push(if flip { [a, c, b] } else { [a, b, c] });
}

/// Quads between aligned rings; unflipped faces point into the socket.
fn band(t: &mut Vec<[u32; 3]>, top: &[u32], bot: &[u32], flip: bool) {
    let m = top.len();
    for j in 0..m {
        let k = (j + 1) % m;
        emit(t, [top[j], top[k], bot[k]], flip);
        emit(t, [top[j], bot[k], bot[j]], flip);
    }
}

fn fan(t: &mut Vec<[u32; 3]>, centre: u32, ring: &[u32], flip: bool) {
    for j in 0..ring.len() {
        emit(t, [centre, ring[j], ring[(j + 1) % ring.len()]], flip);
    }
}

/// An annulus can have a concave exterior. Keep every cut edge, including
/// collinear points that ear clipping may omit; no fan/star convexity required.
fn annulus(mesh: &mut Mesh, outer: &[u32], xy: &[DVec2], inner: &[u32], hole: &[DVec2], flip: bool) -> Result<(), Fail> {
    let ids: Vec<_> = outer.iter().chain(inner).copied().collect();
    let flat: Vec<_> = xy.iter().chain(hole).flat_map(|p| [p.x,p.y]).collect();
    let raw = earcutr::earcut(&flat, &[outer.len()], 2).map_err(|_| Fail::Fatal("Cannot triangulate seam rim".into()))?;
    let mut tris = if raw.len() == 3 * ids.len() {
        raw.as_chunks::<3>().0.to_vec()
    } else {
        fix_t_junctions(&raw, &flat)
    };
    if tris.len() != ids.len() { return Err(Fail::Fatal("Seam rim crosses itself in the insertion frame".into())); }
    improve_diagonals(&flat, &mut tris);
    for t in tris { emit(&mut mesh.t, t.map(|i| ids[i]), flip); }
    Ok(())
}

/// Ear clipping across a dense, curved rim produces nearly collinear ears.
/// Flip interior edges only if both new faces are CCW and the smaller
/// altitude improves. This preserves all boundary edges on both mates.
fn improve_diagonals(xy: &[f64], tris: &mut [[usize;3]]) {
    let p = |i:usize| DVec2::new(xy[i*2],xy[i*2+1]);
    let quality = |[i,j,k]:[usize;3]| {
        let (a,b,c)=(p(i),p(j),p(k));
        (b-a).perp_dot(c-a) / a.distance_squared(b).max(a.distance_squared(c)).max(b.distance_squared(c)).sqrt()
    };
    let mut adj = HashMap::with_capacity(3*tris.len());
    let mut flipped = vec![false; tris.len()];
    for _ in 0..64 {
        adj.clear();
        flipped.fill(false);
        for i in 0..tris.len() {
            for e in 0..3 {
                let (a,b,c) = (tris[i][e],tris[i][(e+1)%3],tris[i][(e+2)%3]);
                if let Some(&(j,d)) = adj.get(&(b,a)) {
                    if flipped[j] {continue;}
                    let (first,second) = ([a,d,c],[b,c,d]);
                    let current = quality(tris[i]).min(quality(tris[j]));
                    if quality(first).min(quality(second)) > current.max(0.) + 1e-12 {
                        tris[i] = first;
                        tris[j] = second;
                        flipped[i] = true;
                        flipped[j] = true;
                        break;
                    }
                } else { adj.insert((a,b),(i,c)); }
            }
        }
        if !flipped.iter().any(|&b|b) { break; }
    }
}

/// Volume of a closed solid hung from `top` (flat cap) through `rings` to a point `bottom`.
fn column(rings: &[&Vec<DVec3>], top: DVec3, bottom: DVec3) -> f64 {
    let mut m = Mesh::default();
    let ids: Vec<Vec<u32>> = rings.iter().map(|r| add(&mut m, r)).collect();
    for w in ids.windows(2) {
        band(&mut m.t, &w[0], &w[1], true);
    }
    let (t, b) = (add(&mut m, &[top])[0], add(&mut m, &[bottom])[0]);
    fan(&mut m.t, t, &ids[0], false);
    fan(&mut m.t, b, &ids[ids.len() - 1], true);
    m.volume_mm3()
}

fn tris(m: &Mesh, r: Range<usize>) -> impl Iterator<Item = Tri> + '_ {
    m.t[r].iter().map(move |t| t.map(|i| m.v[i as usize].as_dvec3()))
}

/// Odd number of surface crossings along `dir`; the slanted ray avoids exact edge hits.
fn inside(m: &Mesh, p: DVec3, dir: DVec3) -> bool {
    m.t.iter()
        .filter(|t| {
            let [a, b, c] = t.map(|i| m.v[i as usize].as_dvec3());
            let (e1, e2) = (b - a, c - a);
            let h = dir.cross(e2);
            let det = e1.dot(h);
            if det.abs() < 1e-14 {
                return false;
            }
            let (s, f) = (p - a, 1. / det);
            let u = f * s.dot(h);
            let q = s.cross(e1);
            let v = f * dir.dot(q);
            (0. ..=1.).contains(&u) && v >= 0. && u + v <= 1. && f * e2.dot(q) > 1e-9
        })
        .count()
        % 2
        == 1
}

/// Triangles with their bounding boxes for exact nearest-distance queries.
struct Soup(Vec<(DVec3, DVec3, Tri)>);

impl Soup {
    fn new(tris: impl Iterator<Item = Tri>) -> Self {
        Soup(tris.map(|t| (t[0].min(t[1]).min(t[2]), t[0].max(t[1]).max(t[2]), t)).collect())
    }

    /// Distance to the nearest triangle, or `limit` when none is closer.
    fn dist(&self, p: DVec3, limit: f64) -> f64 {
        let mut best = limit * limit;
        for (lo, hi, t) in &self.0 {
            if p.clamp(*lo, *hi).distance_squared(p) < best {
                best = best.min(tri_dist2(p, *t));
            }
        }
        best.sqrt()
    }

    fn min_dist(&self, pts: impl Iterator<Item = DVec3>, limit: f64) -> f64 {
        pts.map(|p| self.dist(p, limit)).fold(limit, f64::min)
    }
}

fn tri_dist2(p: DVec3, [a, b, c]: Tri) -> f64 {
    let (ab, ac, ap) = (b - a, c - a, p - a);
    let (d1, d2) = (ab.dot(ap), ac.dot(ap));
    if d1 <= 0. && d2 <= 0. {
        return ap.length_squared();
    }
    let bp = p - b;
    let (d3, d4) = (ab.dot(bp), ac.dot(bp));
    if d3 >= 0. && d4 <= d3 {
        return bp.length_squared();
    }
    let vc = d1 * d4 - d3 * d2;
    if vc <= 0. && d1 >= 0. && d3 <= 0. {
        return (p - (a + ab * (d1 / (d1 - d3)))).length_squared();
    }
    let cp = p - c;
    let (d5, d6) = (ab.dot(cp), ac.dot(cp));
    if d6 >= 0. && d5 <= d6 {
        return cp.length_squared();
    }
    let vb = d5 * d2 - d1 * d6;
    if vb <= 0. && d2 >= 0. && d6 <= 0. {
        return (p - (a + ac * (d2 / (d2 - d6)))).length_squared();
    }
    let va = d3 * d6 - d5 * d4;
    if va <= 0. && d4 - d3 >= 0. && d5 - d6 >= 0. {
        return (p - (b + (c - b) * ((d4 - d3) / ((d4 - d3) + (d5 - d6))))).length_squared();
    }
    let s = 1. / (va + vb + vc);
    (p - (a + ab * (vb * s) + ac * (vc * s))).length_squared()
}

/// Preserve exact oriented coordinates, not vertex IDs, across later compaction.
pub(crate) struct SocketGuard {
    faces: HashSet<[[u32; 3]; 3]>,
    bore: Vec<Tri>,
    required: f32,
}

fn face_key(m: &Mesh, t: [u32; 3]) -> [[u32; 3]; 3] {
    t.map(|i| m.v[i as usize].to_array().map(f32::to_bits))
}

impl SocketGuard {
    pub(crate) fn capture(r: &SplitResult, cap_start: usize, required: f32) -> Self {
        let m = &r.part_a;
        let faces = m.t[cap_start..].iter().map(|&t| face_key(m,t)).collect();
        // Last faces are the two triangles per wall segment plus the floor fan.
        let n = KEY_SEGMENTS + usize::from(r.report.joints[0].kind == JointKind::KeyedPeg);
        let bore = tris(m, m.t.len()-3*n..m.t.len()).collect();
        Self { faces, bore, required }
    }

    pub(crate) fn recheck(&self, m: &Mesh, report: &mut SplitReport) -> Result<(), String> {
        let mut missing = self.faces.clone();
        let skin = m.t.iter().filter(|&&t| !missing.remove(&face_key(m,t)))
            .map(|t| t.map(|i| m.v[i as usize].as_dvec3()));
        let wall = wall_distance(&self.bore, skin) as f32;
        if !missing.is_empty() { return Err("An earlier socket or mating surface was cut away".into()); }
        if !wall.is_finite() || wall < self.required {
            return Err(format!("An earlier socket wall is too thin ({wall:.3} mm)"));
        }
        report.min_measured_wall_mm = wall;
        report.joints[0].wall_mm = wall;
        Ok(())
    }
}

/// Exact triangle distance. An edge can pierce a face with all vertices clear;
/// otherwise a nearest pair contains a vertex or two interior edge points.
fn triangle_distance2(a: Tri, b: Tri) -> f64 {
    let edges = |[x,y,z]:Tri| [(x,y-x),(y,z-y),(z,x-z)];
    let pierces = |(p,e):(DVec3,DVec3), [x,y,z]:Tri| {
        let (u,v,d) = (y-x,z-x,p-x);
        let h = e.cross(v);
        let det = u.dot(h);
        if det == 0. { return false; }
        let (s,t,r) = (d.dot(h)/det, e.dot(d.cross(u))/det, v.dot(d.cross(u))/det);
        (0. ..=1.).contains(&r) && s>=0. && t>=0. && s+t<=1.
    };
    if edges(a).into_iter().any(|e| pierces(e,b)) || edges(b).into_iter().any(|e| pierces(e,a)) { return 0.; }
    let mut best = a.into_iter().map(|v|tri_dist2(v,b)).chain(b.into_iter().map(|v|tri_dist2(v,a))).fold(f64::INFINITY, f64::min);
    for (p,e) in edges(a) {
        for (q,f) in edges(b) {
            let n = e.cross(f);
            let d = n.length_squared();
            if d == 0. {continue;}
            let (s,t) = ((q-p).cross(f).dot(n)/d, (q-p).cross(e).dot(n)/d);
            if (0. ..=1.).contains(&s) && (0. ..=1.).contains(&t) {
                best = best.min((p+s*e).distance_squared(q+t*f));
            }
        }
    }
    best
}

fn wall_distance(bore:&[Tri], skin: impl Iterator<Item=Tri>) -> f64 {
    let bounds = |[a,b,c]:Tri| (a.min(b).min(c),a.max(b).max(c));
    let (lo, hi) = bore.iter().flatten().fold((DVec3::MAX,DVec3::MIN), |(l,h),&p| (l.min(p),h.max(p)));
    let boxes = Soup::new(bore.iter().copied());
    let mut best = f64::INFINITY;
    for t in skin {
        let (l,h) = bounds(t);
        let gap2 = |a:DVec3,b:DVec3| (l-b).max(a-h).max(DVec3::ZERO).length_squared();
        if gap2(lo,hi) >= best { continue; }
        for &(a,b,face) in &boxes.0 {
            if gap2(a,b) < best { best = best.min(triangle_distance2(face,t)); }
        }
    }
    best.sqrt()
}

#[cfg(test)]
mod tests {
    use super::*;
    use glam::Vec3;

    #[test]
    fn avoids_a_nearly_collinear_ear_without_moving_the_rim() {
        let xy = [0.,0., 1.,-0.000005, 2.,0., 1.,1.];
        let mut faces = [[0,1,2],[0,2,3]];
        improve_diagonals(&xy, &mut faces);
        for [a,b,c] in faces {
            let p = |i:usize| DVec2::new(xy[2*i],xy[2*i+1]);
            assert!((p(b)-p(a)).perp_dot(p(c)-p(a)) > 0.99);
        }
    }

    #[test]
    fn final_body_must_retain_the_socket_and_floor_wall() {
        let (orig,a,b,spec) = fixture(-16.);
        let mut r = close_seam(&orig,a,b,&[0,1,2,3],&spec).unwrap();
        let guard = SocketGuard::capture(&r, 10, spec.min_wall);
        guard.recheck(&r.part_a, &mut r.report).unwrap();
        let floor = r.report.plane_origin.z - r.report.joints[0].depth_mm;
        for v in &mut r.part_a.v { if v.z < floor - 0.5 { v.z = floor - 1.75; } }
        guard.recheck(&r.part_a, &mut r.report).unwrap();
        assert!((r.report.min_measured_wall_mm - 1.75).abs() < 1e-4);
        for v in &mut r.part_a.v { if v.z < floor - 0.5 { v.z = floor - 1.25; } }
        assert!(guard.recheck(&r.part_a, &mut r.report).is_err());
        assert!(guard.recheck(&orig, &mut r.report).is_err());
    }

    #[test]
    fn simple_rim_with_a_reentrant_fold_still_seats() {
        let (mut orig,mut a,mut b,spec) = fixture(-16.);
        // Shallow notch into one side; the adjacent edge points past the centre.
        for m in [&mut orig, &mut a, &mut b] {
            m.v.extend([Vec3::new(1.,-10.,0.),Vec3::new(2.,-8.,1.),Vec3::new(2.,-10.,0.)]);
        }
        a.t.splice(3..4, [[4,1,14],[4,14,13],[4,13,12],[4,12,0]]);
        b.t.splice(2..3, [[0,12,9],[12,13,9],[13,14,9],[14,1,9]]);
        orig.t = [a.t.clone(),b.t.clone()].concat();
        let r = close_seam(&orig,a,b,&[0,12,13,14,1,2,3],&spec).unwrap();
        assert!(r.part_a.is_watertight() && r.part_b.is_watertight());
    }

    // A square prism with a saddle-shaped, shared rim; orientation is +Z out of A.
    fn fixture(floor: f32) -> (Mesh, Mesh, Mesh, CutSpec) {
        let mut v = vec![Vec3::new(-10., -10., 1.), Vec3::new(10., -10., -1.),
                         Vec3::new(10., 10., 1.), Vec3::new(-10., 10., -1.)];
        for z in [floor, 16.] {
            for i in 0..4 { v.push(v[i].truncate().extend(z)); }
        }
        let mut a = Mesh { v: v.clone(), t: vec![[4,6,5],[4,7,6]] };
        let mut b = Mesh { v: v.clone(), t: vec![[8,9,10],[8,10,11]] };
        for i in 0..4 {
            let j = (i+1)%4;
            a.t.extend([[4+i,4+j,j],[4+i,j,i]]);
            b.t.extend([[i,j,8+j],[i,8+j,8+i]]);
        }
        let orig = Mesh { v, t: [a.t.clone(), b.t.clone()].concat() };
        let spec = CutSpec { id: 1, label: "saddle".into(), origin: Vec3::ZERO, normal: Vec3::Z,
            radius_mm: None, joint: JointKind::KeyedPeg, radial_clear: 0.2, axial_clear: 0.25,
            chamfer: 0.6, min_wall: 1.6 };
        (orig,a,b,spec)
    }

    #[test]
    fn saddle_mates_with_real_socket_and_peg() {
        for (kind, radial, axial) in [(JointKind::KeyedPeg, 0.2, 0.25), (JointKind::TaperedPeg, 0.32, 0.41)] {
            let (orig,a,b,mut spec) = fixture(-16.);
            spec.joint = kind;
            spec.radial_clear = radial;
            spec.axial_clear = axial;
            let pair = close_seam(&orig,a,b,&[0,1,2,3],&spec).unwrap();
            let r = &pair.report;
            assert_eq!(r.joints.len(),1);
            assert!(pair.part_a.is_watertight() && pair.part_b.is_watertight());
            let bottom = |m:&Mesh| m.v.iter().filter(|v| v.truncate().length() < 9.9)
                .map(|v|v.z).reduce(f32::min).unwrap();
            assert!((bottom(&pair.part_b)-bottom(&pair.part_a)-axial).abs() < 1e-4);
            assert!(bottom(&pair.part_b) < -2. && r.min_measured_wall_mm >= 1.6);
            assert!((r.measured_radial_clear_mm-radial).abs() < 1e-4);
            assert!((r.measured_axial_clear_mm-axial).abs() < 1e-4);
            assert!(r.cap_gap_mm < 1e-4 && r.clearance_void_mm3 > 0. && r.volume_error_pct < 0.001);
        }
    }

    #[test]
    fn thin_socket_floor_is_rejected() {
        let (orig,a,b,spec) = fixture(-2.);
        assert!(close_seam(&orig,a,b,&[0,1,2,3],&spec).unwrap_err().contains("wall"));
    }

    #[test]
    fn crossed_projection_and_negative_clearance_are_rejected() {
        let (orig,a,b,mut spec) = fixture(-16.);
        assert!(close_seam(&orig,a.clone(),b.clone(),&[0,2,1,3],&spec).unwrap_err().contains("rim"));
        spec.radial_clear = -0.1;
        assert!(close_seam(&orig,a,b,&[0,1,2,3],&spec).unwrap_err().contains("clearance"));
    }

    // A round limb with 96 rim knots on a wavy rim: far denser than the prism.
    #[test]
    fn wavy_round_limb_closes_with_both_joints() {
        const N: u32 = 96;
        let mut v: Vec<Vec3> = (0..N).map(|i| { let a = std::f32::consts::TAU * i as f32 / N as f32;
            Vec3::new(12. * a.cos(), 12. * a.sin(), 1.5 * (3. * a).sin()) }).collect();
        for z in [-30., 30.] { for i in 0..N as usize { v.push(v[i].truncate().extend(z)); } }
        v.extend([Vec3::new(0., 0., -30.), Vec3::new(0., 0., 30.)]);
        let (lo, hi, cl, ch) = (N, 2 * N, 3 * N, 3 * N + 1);
        let (mut a, mut b) = (Mesh { v: v.clone(), t: vec![] }, Mesh { v: v.clone(), t: vec![] });
        for i in 0..N {
            let j = (i + 1) % N;
            a.t.extend([[cl, lo + j, lo + i], [lo + i, lo + j, j], [lo + i, j, i]]);
            b.t.extend([[ch, hi + i, hi + j], [i, j, hi + j], [i, hi + j, hi + i]]);
        }
        let orig = Mesh { v, t: [a.t.clone(), b.t.clone()].concat() };
        let rim: Vec<u32> = (0..N).collect();
        for joint in [JointKind::KeyedPeg, JointKind::TaperedPeg] {
            let spec = CutSpec { id: 0, label: "limb".into(), origin: Vec3::ZERO, normal: Vec3::Z, radius_mm: None,
                joint, radial_clear: 0.2, axial_clear: 0.25, chamfer: 0.6, min_wall: 1.6 };
            let r = close_seam(&orig, a.clone(), b.clone(), &rim, &spec).unwrap();
            assert!(r.part_a.is_watertight() && r.part_b.is_watertight());
            let rep = &r.report;
            assert!(rep.cap_gap_mm < 1e-4 && rep.volume_error_pct < 0.001 && rep.min_measured_wall_mm >= 1.6);
            assert!((rep.measured_radial_clear_mm - 0.2).abs() < 1e-4 && (rep.measured_axial_clear_mm - 0.25).abs() < 1e-4);
        }
    }

    #[test]
    fn swapped_halves_and_dovetail_are_rejected() {
        let (orig,a,b,mut spec) = fixture(-16.);
        assert!(close_seam(&orig,b.clone(),a.clone(),&[0,1,2,3],&spec).unwrap_err().contains("rim"));
        spec.joint = JointKind::Dovetail;
        assert!(close_seam(&orig,a,b,&[0,1,2,3],&spec).unwrap_err().contains("Dovetail"));
    }
}
