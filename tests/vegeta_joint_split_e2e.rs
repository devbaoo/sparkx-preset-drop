//! Vegeta-style joint split E2E: tilted neck + Y-spread limbs, stroke classification, real-model auto split + .3mf round trip.

use glam::Vec3;
use invora_print_studio::{
    cut_from_stroke_classified, cut_from_stroke_classified_parts, load_parts, split_multi_ex, suggest_cuts, write_3mf, CutSpec, Mesh, MultiCutItem,
    MultiSplitResult, PartMesh,
};
use std::collections::HashMap;
use std::path::PathBuf;

const BUILD: [f32; 3] = [260.0, 260.0, 255.0];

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

/// Standing +Z humanoid (2 mm voxel surface): head/neck sheared ~22 deg toward +X, arms and legs spread along Y.
fn tilted_humanoid() -> PartMesh {
    let shear = 22.0f32.to_radians().tan();
    let solid = |i: [i32; 3]| {
        let c = i.map(|k| 2.0 * k as f32 + 1.0);
        let (x, y, z) = (c[0], c[1], c[2]);
        let xs = if z > 110.0 { x - (z - 110.0) * shear } else { x };
        let torso = x.abs() < 10.0 && y.abs() < 20.0 && z > 60.0 && z < 110.0;
        let neck = xs.abs() < 6.0 && y.abs() < 6.0 && (110.0..120.0).contains(&z);
        let head = xs.abs() < 10.0 && y.abs() < 10.0 && (120.0..150.0).contains(&z);
        let arm = x.abs() < 8.0 && y.abs() >= 20.0 && y.abs() < 60.0 && z > 92.0 && z < 108.0;
        let leg = x.abs() < 8.0 && y.abs() > 4.0 && y.abs() < 16.0 && z > 0.0 && z <= 60.0;
        torso || neck || head || arm || leg
    };
    let (mut ids, mut m) = (HashMap::new(), Mesh::default());
    let mut vid = |p: [i32; 3], m: &mut Mesh| {
        *ids.entry(p).or_insert_with(|| {
            m.v.push(Vec3::new(p[0] as f32, p[1] as f32, p[2] as f32) * 2.0);
            m.v.len() as u32 - 1
        })
    };
    for x in -31..31 {
        for y in -31..31 {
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
    PartMesh { name: "tilted_humanoid".into(), mesh: m }
}

fn run(parts: &[PartMesh], cuts: &[CutSpec]) -> MultiSplitResult {
    let items: Vec<MultiCutItem> = cuts.iter().map(|c| MultiCutItem::Plane { spec: c.clone(), allow_unjointed: false }).collect();
    split_multi_ex(parts, &items, false, BUILD).expect("split_multi_ex")
}

fn check_result(res: &MultiSplitResult, cuts: usize) {
    assert!(res.parts.len() > cuts, "piece count must grow with every cut: {} parts / {cuts} cuts", res.parts.len());
    for p in &res.parts {
        assert!(!p.part.mesh.t.is_empty(), "empty part {}", p.part.name);
        assert!(p.part.mesh.is_watertight(), "part {} not watertight", p.part.name);
    }
    for r in &res.reports {
        assert!(r.cap_gap_mm < 1e-3, "cap gap {}", r.cap_gap_mm);
        assert!(r.min_wall_ok, "min wall violated: {:?}", r.warnings);
        assert!(!r.joints.is_empty(), "jointed cut has no joints");
        assert!(r.volume_error_pct <= 0.5, "volume error {}%", r.volume_error_pct);
    }
}

#[test]
fn synthetic_tilted_neck_and_y_spread_limbs() {
    let pm = tilted_humanoid();
    let parts = [pm];
    let cuts = suggest_cuts(&parts);
    for c in &cuts {
        eprintln!("{} o={:?} n={:?} r={:?}", c.label, c.origin, c.normal, c.radius_mm);
    }
    assert!(cuts.len() >= 5, "expected neck + bilateral arms/legs, got {}", cuts.len());
    let neck = cuts.iter().find(|c| c.label.contains("Neck")).expect("neck cut");
    let n = neck.normal.normalize();
    assert!(n.z < 0.99 && n.z > 0.70, "neck normal not tilted: {n:?}");
    assert!(glam::Vec2::new(n.x, n.y).length() > 0.1);
    let res = run(&parts, &cuts);
    assert_eq!(res.parts.len(), cuts.len() + 1);
    check_result(&res, cuts.len());
}

#[test]
fn stroke_classification_ring_vs_closed_contour() {
    let col = boxm(Vec3::new(-10.0, -10.0, 0.0), Vec3::new(10.0, 10.0, 100.0));
    let ring = |n: usize| -> Vec<Vec3> {
        (0..n)
            .map(|i| {
                let a = std::f32::consts::TAU * i as f32 / n as f32;
                Vec3::new(14.0 * a.cos(), 14.0 * a.sin(), 50.0 + 0.5 * (2.0 * a).sin())
            })
            .collect()
    };
    let (spec, patch) = cut_from_stroke_classified(&col, &ring(40), 6.0).expect("ring stroke");
    assert!(!patch, "ring around a limb is not a surface patch");
    assert!(spec.radius_mm.is_some() && spec.normal.z.abs() > 0.9, "ring normal {:?}", spec.normal);

    let loop_on_face: Vec<Vec3> = (0..60)
        .map(|i| {
            let a = std::f32::consts::TAU * i as f32 / 60.0;
            Vec3::new(10.0 + 0.5 * (2.0 * a).sin(), 5.0 * a.cos(), 50.0 + 5.0 * a.sin())
        })
        .collect();
    let (_, patch) = cut_from_stroke_classified(&col, &loop_on_face, 6.0).expect("closed contour stroke");
    assert!(patch, "closed loop on the skin is a contour patch");

    let (spec, _) = cut_from_stroke_classified(&col, &ring(400), 6.0).expect("dense stroke");
    assert!(spec.normal.is_finite() && spec.radius_mm.is_some());

    // Exact API used by `stroke_to_cut_cmd`.
    let parts = [PartMesh { name: "col".into(), mesh: col }];
    let view = Vec3::new(1.0, 0.0, 0.0);
    let radial = |pts: &[Vec3], cx: f32, cy: f32| -> Vec<Vec3> {
        pts.iter().map(|p| Vec3::new(p.x - cx, p.y - cy, 0.0).normalize_or_zero()).collect()
    };
    // (a) thin wrist ring r = 7 mm (perimeter ~44 mm < 60 mm) is still a ring.
    let wrist: Vec<Vec3> = (0..48)
        .map(|i| {
            let a = std::f32::consts::TAU * i as f32 / 48.0;
            Vec3::new(7.0 * a.cos(), 7.0 * a.sin(), 50.0 + 0.3 * (2.0 * a).sin())
        })
        .collect();
    let (spec, patch) = cut_from_stroke_classified_parts(&parts, &wrist, &radial(&wrist, 0.0, 0.0), view).expect("wrist ring");
    assert!(!patch, "thin wrist ring must not be a patch");
    assert!(spec.normal.z.abs() > 0.9, "wrist ring normal {:?}", spec.normal);
    // (b) closed surface loop on the skin.
    let skin: Vec<Vec3> = (0..60)
        .map(|i| {
            let a = std::f32::consts::TAU * i as f32 / 60.0;
            Vec3::new(10.0, 5.0 * a.cos(), 50.0 + 5.0 * a.sin())
        })
        .collect();
    let nrm = vec![Vec3::X; skin.len()];
    let (_, patch) = cut_from_stroke_classified_parts(&parts, &skin, &nrm, view).expect("skin loop");
    assert!(patch, "closed surface loop must be a patch");
    // (c) dense > 200-point stroke.
    let dense: Vec<Vec3> = (0..400)
        .map(|i| {
            let a = std::f32::consts::TAU * i as f32 / 400.0;
            Vec3::new(14.0 * a.cos(), 14.0 * a.sin(), 50.0)
        })
        .collect();
    let (spec, _) = cut_from_stroke_classified_parts(&parts, &dense, &radial(&dense, 0.0, 0.0), view).expect("dense stroke parts");
    assert!(spec.normal.is_finite());
}

/// Weld at 1e-5 and require every edge to be shared by exactly two triangles (no 4-valent seam edges).
fn assert_manifold_after_weld(name: &str, m: &Mesh) {
    assert!(m.is_watertight(), "{name} not watertight");
    let q = |p: Vec3| [(p.x * 1e5).round() as i64, (p.y * 1e5).round() as i64, (p.z * 1e5).round() as i64];
    let mut ids: HashMap<[i64; 3], u32> = HashMap::new();
    let w: Vec<u32> = m.v.iter().map(|&p| { let n = ids.len() as u32; *ids.entry(q(p)).or_insert(n) }).collect();
    let mut edges: HashMap<(u32, u32), u32> = HashMap::new();
    for t in &m.t {
        let t = [w[t[0] as usize], w[t[1] as usize], w[t[2] as usize]];
        if t[0] == t[1] || t[1] == t[2] || t[0] == t[2] {
            continue;
        }
        for k in 0..3 {
            let (a, b) = (t[k], t[(k + 1) % 3]);
            *edges.entry((a.min(b), a.max(b))).or_default() += 1;
        }
    }
    if let Some((e, n)) = edges.iter().find(|(_, &n)| n != 2) {
        panic!("{name}: edge {e:?} has valence {n} after weld");
    }
}

#[test]
fn vegeta_auto_split_and_3mf_roundtrip() {
    let path = PathBuf::from(std::env::var("INVORA_VEGETA_3MF").unwrap_or_else(|_| r"C:\Users\Admin\Downloads\Vegeta+Ultra+Ego+Angry.3mf".into()));
    if !path.exists() {
        eprintln!("skip: {} not found", path.display());
        return;
    }
    let parts = load_parts(&path).expect("load vegeta 3mf");
    let cuts = suggest_cuts(&parts);
    for c in &cuts {
        eprintln!("{} origin={:?} normal={:?} radius={:?} joint={:?}", c.label, c.origin, c.normal, c.radius_mm, c.joint);
    }
    assert!(cuts.len() >= 5, "got {} cuts", cuts.len());
    let neck = cuts.iter().find(|c| c.label.contains("Neck")).expect("neck cut");
    assert!(neck.normal.normalize().z < 0.9999, "neck cut should be tilted: {:?}", neck.normal);
    for key in ["Arm", "Leg"] {
        assert!(cuts.iter().any(|c| c.label.contains(key) && c.radius_mm.is_some()), "no local {key} cut");
    }
    let res = run(&parts, &cuts);
    check_result(&res, cuts.len());

    let out = std::env::var("INVORA_VEGETA_OUT_3MF").map(PathBuf::from).unwrap_or_else(|_| std::env::temp_dir().join("vegeta_split_e2e.3mf"));
    let named: Vec<(&str, &Mesh)> = res.parts.iter().map(|p| (p.part.name.as_str(), &p.part.mesh)).collect();
    write_3mf(&out, &named).expect("write 3mf");
    for r in &res.reports {
        assert!(r.cap_gap_mm < 1e-3 && r.volume_error_pct <= 0.5);
    }
    eprintln!(
        "max cap_gap_mm={} max volume_error_pct={}",
        res.reports.iter().map(|r| r.cap_gap_mm).fold(0.0_f64, |a, b| a.max(b as f64)),
        res.reports.iter().map(|r| r.volume_error_pct).fold(0.0_f64, |a, b| a.max(b)),
    );
    let back = load_parts(&out).expect("reload 3mf");
    assert_eq!(back.len(), res.parts.len());
    for p in &back {
        assert_manifold_after_weld(&p.name, &p.mesh);
    }
}
