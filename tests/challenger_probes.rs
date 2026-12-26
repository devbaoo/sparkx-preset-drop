use glam::Vec3;
use invora_print_studio::*;
use std::collections::HashMap;
use std::path::Path;

fn inspect_bad_edges(m: &Mesh, label: &str) {
    let mut map: HashMap<(u32, u32), [u32; 2]> = HashMap::new();
    for t in &m.t {
        for k in 0..3 {
            let (u, v) = (t[k], t[(k + 1) % 3]);
            let (key, dir) = if u < v { ((u, v), 0) } else { ((v, u), 1) };
            map.entry(key).or_default()[dir] += 1;
        }
    }
    let mut boundary = 0usize;
    let mut non_man = 0usize;
    let mut samples = Vec::new();
    for ((u, v), [f, r]) in map {
        match (f, r) {
            (1, 1) => {}
            (1, 0) | (0, 1) => {
                boundary += 1;
                if samples.len() < 8 {
                    samples.push(("boundary", f, r, m.v[u as usize], m.v[v as usize]));
                }
            }
            _ => {
                non_man += 1;
                if samples.len() < 8 {
                    samples.push(("non_man", f, r, m.v[u as usize], m.v[v as usize]));
                }
            }
        }
    }
    eprintln!("{label}: tris={}, boundary={boundary}, non_man={non_man}", m.t.len());
    for s in samples {
        eprintln!("   {s:?}");
    }
}

#[test]
#[ignore]
fn diagnose_tt_and_goku_watertightness() {
    for path in [r"C:\Users\Admin\Downloads\tt.stl", r"C:\Users\Admin\Downloads\Goku+bust_200mm.3mf"] {
        let parts = load_parts(Path::new(path)).unwrap();
        let big = parts.iter().max_by_key(|p| p.mesh.t.len()).unwrap();
        eprintln!("=== {path} ({}, {} tris) ===", big.name, big.mesh.t.len());
        let (lo, hi) = big.mesh.bbox().unwrap();
        let mid = (lo + hi) * 0.5;
        let (pa, pb) = split_plane_only(&big.mesh, mid, Vec3::Z).unwrap();
        inspect_bad_edges(&pa, "plane_only A");
        inspect_bad_edges(&pb, "plane_only B");
        assert!(pa.is_watertight() && pb.is_watertight(), "plane_only split not watertight for {path}");

        let res = split(&big.mesh, &SplitParams {
            mode: SplitMode::ManualPlane { origin: mid, normal: Vec3::Z },
            joint: JointKind::TaperedPeg,
            ..Default::default()
        }).unwrap();
        inspect_bad_edges(&res.part_a, "tapered A");
        inspect_bad_edges(&res.part_b, "tapered B");
        assert!(res.part_a.is_watertight() && res.part_b.is_watertight(), "tapered split not watertight for {path}");
    }
}

fn make_box(lo: Vec3, hi: Vec3) -> Mesh {
    let v = (0..8)
        .map(|i| {
            Vec3::new(
                if i & 1 == 0 { lo.x } else { hi.x },
                if i & 2 == 0 { lo.y } else { hi.y },
                if i & 4 == 0 { lo.z } else { hi.z },
            )
        })
        .collect();
    let t = vec![
        [0, 2, 3],
        [0, 3, 1],
        [4, 5, 7],
        [4, 7, 6],
        [0, 1, 5],
        [0, 5, 4],
        [2, 6, 7],
        [2, 7, 3],
        [0, 4, 6],
        [0, 6, 2],
        [1, 3, 7],
        [1, 7, 5],
    ];
    Mesh { v, t }
}

/// Watertight rectangular frustum from half-width `w_bot` at `z0` to `w_top` at `z1`.
fn make_frustum(w_bot: f32, w_top: f32, z0: f32, z1: f32) -> Mesh {
    let v = vec![
        Vec3::new(-w_bot, -w_bot, z0),
        Vec3::new(w_bot, -w_bot, z0),
        Vec3::new(w_bot, w_bot, z0),
        Vec3::new(-w_bot, w_bot, z0),
        Vec3::new(-w_top, -w_top, z1),
        Vec3::new(w_top, -w_top, z1),
        Vec3::new(w_top, w_top, z1),
        Vec3::new(-w_top, w_top, z1),
    ];
    let t = vec![
        [0, 2, 1],
        [0, 3, 2],
        [4, 5, 6],
        [4, 6, 7],
        [0, 1, 5],
        [0, 5, 4],
        [1, 2, 6],
        [1, 6, 5],
        [2, 3, 7],
        [2, 7, 6],
        [3, 0, 4],
        [3, 4, 7],
    ];
    Mesh { v, t }
}

fn transform_mesh(m: &Mesh, rot: glam::Quat, offset: Vec3) -> Mesh {
    Mesh {
        v: m.v.iter().map(|&p| rot * p + offset).collect(),
        t: m.t.clone(),
    }
}

#[test]
fn dovetail_drop_and_slide_watertight_and_plate_flip() {
    let m = make_box(Vec3::ZERO, Vec3::new(40.0, 40.0, 60.0));
    let mode = SplitMode::ManualPlane {
        origin: Vec3::new(20.0, 20.0, 30.0),
        normal: Vec3::Z,
    };
    let r = split(
        &m,
        &SplitParams {
            mode,
            joint: JointKind::Dovetail,
            ..Default::default()
        },
    )
    .expect("dovetail split on 40x40x60 box");

    assert!(r.part_a.is_watertight(), "dovetail A edge_stats={:?}", r.part_a.edge_stats());
    assert!(r.part_b.is_watertight(), "dovetail B edge_stats={:?}", r.part_b.edge_stats());
    assert!(r.report.watertight_a && r.report.watertight_b);
    assert!(r.report.min_wall_ok && r.report.min_measured_wall_mm >= 1.6);
    assert!(r.report.interlock_depth_mm > 0.0);
    assert!(r.report.cap_gap_mm < 1e-4, "cap_gap={}", r.report.cap_gap_mm);
    assert!(r.report.volume_error_pct < 0.5, "vol_err={}", r.report.volume_error_pct);
    assert!((r.report.measured_radial_clear_mm - 0.20).abs() < 1e-3);
    assert!((r.report.measured_axial_clear_mm - 0.25).abs() < 1e-3);

    let (pa, pb) = arrange_for_plate(&r.part_a, &r.part_b, r.report.plane_normal);
    assert!(pa.is_watertight() && pb.is_watertight());
    let (alo, ahi) = pa.bbox().unwrap();
    let (blo, bhi) = pb.bbox().unwrap();
    assert!(alo.z.abs() < 1e-3, "part A not grounded: {alo:?}");
    assert!(blo.z.abs() < 1e-3, "part B not grounded: {blo:?}");
    assert!(blo.x - ahi.x >= 11.9, "plate gap too small: {} -> {}", ahi.x, blo.x);
    // Part B flipped 180 deg: 30mm body on bed, rail protruding above z=30
    assert!(
        (bhi.z - (30.0 + r.report.interlock_depth_mm)).abs() < 1e-2,
        "Part B rail should point up above z=30: bhi={bhi:?}, depth={}",
        r.report.interlock_depth_mm
    );

    // Narrow mesh must reject Dovetail cleanly instead of violating min_wall
    // (12x12 -> ir_eff=6.0 -> r_max = (6.0 - 1.6 - 0.6)/2.4 - 0.2 = 1.38 < 1.5)
    let narrow = make_box(Vec3::ZERO, Vec3::new(12.0, 12.0, 40.0));
    let narrow_mode = SplitMode::ManualPlane {
        origin: Vec3::new(6.0, 6.0, 20.0),
        normal: Vec3::Z,
    };
    assert!(
        split(
            &narrow,
            &SplitParams {
                mode: narrow_mode,
                joint: JointKind::Dovetail,
                ..Default::default()
            }
        )
        .is_err(),
        "12x12 mesh should reject dovetail due to min_wall"
    );
}

#[test]
fn arrange_for_plate_flips_part_b_across_all_joints_and_oblique_normal() {
    let base = make_box(Vec3::new(-20.0, -20.0, -35.0), Vec3::new(20.0, 20.0, 35.0));
    for joint in [JointKind::TaperedPeg, JointKind::KeyedPeg, JointKind::Dovetail] {
        let r = split(
            &base,
            &SplitParams {
                mode: SplitMode::ManualPlane {
                    origin: Vec3::ZERO,
                    normal: Vec3::Z,
                },
                joint,
                ..Default::default()
            },
        )
        .unwrap();
        let (pa, pb) = arrange_for_plate(&r.part_a, &r.part_b, r.report.plane_normal);
        let ((alo, ahi), (blo, bhi)) = (pa.bbox().unwrap(), pb.bbox().unwrap());
        assert!(alo.z.abs() < 1e-3 && blo.z.abs() < 1e-3, "{joint:?}");
        assert!(blo.x - ahi.x >= 11.9, "{joint:?}");
        assert!((bhi.z - (35.0 + r.report.interlock_depth_mm)).abs() < 1e-2, "{joint:?}");
        assert!((pb.volume_mm3() - r.part_b.volume_mm3()).abs() < 1e-1, "{joint:?}");
    }

    // Oblique cut plane
    let oblique_n = Vec3::new(0.25, -0.35, 0.90).normalize();
    let r = split(
        &base,
        &SplitParams {
            mode: SplitMode::ManualPlane {
                origin: Vec3::ZERO,
                normal: oblique_n,
            },
            joint: JointKind::KeyedPeg,
            ..Default::default()
        },
    )
    .unwrap();
    let (pa, pb) = arrange_for_plate(&r.part_a, &r.part_b, r.report.plane_normal);
    assert!(pa.is_watertight() && pb.is_watertight());
    let ((alo, ahi), (blo, _)) = (pa.bbox().unwrap(), pb.bbox().unwrap());
    assert!(alo.z.abs() < 1e-3 && blo.z.abs() < 1e-3);
    assert!(blo.x - ahi.x >= 11.9);
    assert!((pb.volume_mm3() - r.part_b.volume_mm3()).abs() < 1e-1);
}

#[test]
fn rotated_and_offset_mesh_all_joints_watertight_and_verified() {
    let raw = make_box(Vec3::new(-22.0, -22.0, -40.0), Vec3::new(22.0, 22.0, 40.0));
    let rot = glam::Quat::from_euler(glam::EulerRot::XYZ, 0.43, -0.31, 0.67);
    let offset = Vec3::new(135.0, -72.0, 95.0);
    let mesh = transform_mesh(&raw, rot, offset);
    assert!(mesh.is_watertight());

    let local_z = (rot * Vec3::Z).normalize();
    let oblique = Vec3::new(0.2, -0.3, 0.93).normalize();

    for (label, normal) in [("rotated_local_z", local_z), ("oblique_world", oblique)] {
        for joint in [JointKind::TaperedPeg, JointKind::KeyedPeg, JointKind::Dovetail] {
            let r = split(
                &mesh,
                &SplitParams {
                    mode: SplitMode::ManualPlane {
                        origin: offset,
                        normal,
                    },
                    joint,
                    ..Default::default()
                },
            )
            .unwrap_or_else(|e| panic!("{label} {joint:?} failed: {e}"));

            let rep = &r.report;
            assert!(rep.watertight_a && rep.watertight_b, "{label} {joint:?}: {rep:?}");
            assert_eq!(r.part_a.edge_stats(), (0, 0), "{label} {joint:?} A edges");
            assert_eq!(r.part_b.edge_stats(), (0, 0), "{label} {joint:?} B edges");
            assert!(rep.min_wall_ok && rep.min_measured_wall_mm >= 1.6, "{label} {joint:?}: {rep:?}");
            assert!(rep.volume_error_pct <= 0.5, "{label} {joint:?}: vol_err={}", rep.volume_error_pct);
            assert!(rep.cap_gap_mm < 1e-3, "{label} {joint:?}: cap_gap={}", rep.cap_gap_mm);
            assert!(rep.interlock_depth_mm > 0.0, "{label} {joint:?}");
            assert!(
                (rep.measured_radial_clear_mm - 0.20).abs() < 0.02,
                "{label} {joint:?}: radial={}",
                rep.measured_radial_clear_mm
            );
            assert!(
                (rep.measured_axial_clear_mm - 0.25).abs() < 0.02,
                "{label} {joint:?}: axial={}",
                rep.measured_axial_clear_mm
            );

            let (pa, pb) = arrange_for_plate(&r.part_a, &r.part_b, rep.plane_normal);
            assert!(pa.is_watertight() && pb.is_watertight(), "{label} {joint:?} arranged");
        }
    }
}

#[test]
fn inward_narrowing_overhang_mesh_wall_checks_and_rejection() {
    // Gradual inward taper going downward: z=0 has half-width 14 (28x28), z=40 has half-width 25 (50x50).
    // Cut at z=25: cross-section is ~41.75x41.75, tapering inward below the cut.
    let gradual = make_frustum(14.0, 25.0, 0.0, 40.0);
    assert!(gradual.is_watertight());
    for joint in [JointKind::TaperedPeg, JointKind::KeyedPeg, JointKind::Dovetail] {
        let r = split(
            &gradual,
            &SplitParams {
                mode: SplitMode::ManualPlane {
                    origin: Vec3::new(0.0, 0.0, 25.0),
                    normal: Vec3::Z,
                },
                joint,
                ..Default::default()
            },
        )
        .unwrap_or_else(|e| panic!("gradual frustum {joint:?} failed: {e}"));

        assert!(r.report.watertight_a && r.report.watertight_b, "{joint:?}");
        assert!(r.report.min_wall_ok && r.report.min_measured_wall_mm >= 1.6, "{joint:?}");
        assert!(r.report.volume_error_pct <= 0.5, "{joint:?}: {}", r.report.volume_error_pct);
        // Verify no vertex of Part A (including socket floor) breaches the frustum's outer sloped boundary
        for p in &r.part_a.v {
            let t = (p.z / 40.0).clamp(0.0, 1.0);
            let allowed_half = 14.0 + (25.0 - 14.0) * t + 1e-3;
            assert!(
                p.x.abs() <= allowed_half && p.y.abs() <= allowed_half,
                "{joint:?} socket vertex escaped inward-narrowing wall at {p:?} (allowed {allowed_half})"
            );
        }
    }

    // Steep inward-narrowing overhang: z=0 is only 3x3 (half-width 1.5), z=40 is 50x50 (half-width 25).
    // At cut z=6.0, half-width is 5.025 (cap alone fits r=1.5), but by z=1.75 (socket floor for h=4.0, ac=0.25),
    // half-width shrinks to 2.528 -> wall = 2.528 - 1.7 = 0.828 < 1.6 -> multi-depth wall check must reject cleanly!
    let steep = make_frustum(1.5, 25.0, 0.0, 40.0);
    assert!(steep.is_watertight());
    for joint in [JointKind::TaperedPeg, JointKind::KeyedPeg, JointKind::Dovetail] {
        let res = split(
            &steep,
            &SplitParams {
                mode: SplitMode::ManualPlane {
                    origin: Vec3::new(0.0, 0.0, 6.0),
                    normal: Vec3::Z,
                },
                joint,
                ..Default::default()
            },
        );
        assert!(
            res.is_err(),
            "steep inward-narrowing overhang must reject {joint:?} when lower cross-section violates min_wall"
        );
    }
}

#[test]
fn non_manifold_open_and_degenerate_mesh_error_handling() {
    // Open box missing front wall (open cut loop across Z=15)
    let mut open_box = make_box(Vec3::ZERO, Vec3::new(30.0, 30.0, 30.0));
    open_box.t.retain(|tri| {
        // Drop the y=0 face triangles (indices 0,1,4,5)
        !tri.iter().all(|&i| open_box.v[i as usize].y == 0.0)
    });
    assert!(!open_box.is_watertight());
    let mode = SplitMode::ManualPlane {
        origin: Vec3::new(15.0, 15.0, 15.0),
        normal: Vec3::Z,
    };
    let err_plane = split_plane_only(&open_box, Vec3::new(15.0, 15.0, 15.0), Vec3::Z)
        .expect_err("open mesh must error on split_plane_only");
    assert!(err_plane.contains("open cut loop"), "unexpected error: {err_plane}");

    let err_joint = split(&open_box, &SplitParams { mode, ..Default::default() })
        .expect_err("open mesh must error on split");
    assert!(err_joint.contains("open cut loop"), "unexpected error: {err_joint}");

    // Empty mesh
    assert!(split(&Mesh::default(), &SplitParams::default()).is_err());

    // Zero split normal
    let box_m = make_box(Vec3::ZERO, Vec3::splat(30.0));
    assert!(
        split(
            &box_m,
            &SplitParams {
                mode: SplitMode::ManualPlane {
                    origin: Vec3::splat(15.0),
                    normal: Vec3::ZERO,
                },
                ..Default::default()
            }
        )
        .is_err()
    );

    // Non-intersecting plane
    assert!(
        split(
            &box_m,
            &SplitParams {
                mode: SplitMode::ManualPlane {
                    origin: Vec3::new(0.0, 0.0, 100.0),
                    normal: Vec3::Z,
                },
                ..Default::default()
            }
        )
        .is_err()
    );
}

#[test]
fn calibration_and_price_store_corrupt_json_recovery_and_guards() {
    let dir = std::env::temp_dir().join(format!("invora_challenger_stores_{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();

    for (idx, bad_payload) in [
        "",
        "not json at all",
        "{\"prices\":{\"Pla\":15",
        "[1, 2, 3]",
        "null",
        "\"string\"",
    ]
    .iter()
    .enumerate()
    {
        let cal_p = dir.join(format!("cal_{idx}.json"));
        let pri_p = dir.join(format!("pri_{idx}.json"));
        std::fs::write(&cal_p, bad_payload).unwrap();
        std::fs::write(&pri_p, bad_payload).unwrap();

        assert_eq!(CalibrationStore::load_at(&cal_p), CalibrationStore::default());
        assert_eq!(PriceStore::load_at(&pri_p), PriceStore::default());
    }

    // Non-positive price override in JSON falls back to material default
    let neg_price_path = dir.join("neg_prices.json");
    std::fs::write(&neg_price_path, r#"{"prices":{"Pla":-120000.0,"Petg":0.0,"PlaPlus":168000.0}}"#).unwrap();
    let ps = PriceStore::load_at(&neg_price_path);
    assert_eq!(ps.price_per_kg(Material::Pla), Material::Pla.default_price_per_kg_vnd());
    assert_eq!(ps.price_per_kg(Material::Petg), Material::Petg.default_price_per_kg_vnd());
    assert_eq!(ps.price_per_kg(Material::PlaPlus), 168_000.0);

    // CalibrationStore rejects NaN / non-positive estimates or actuals
    let mut cal = CalibrationStore::default();
    cal.record_actual("PLA", 0.12, f64::NAN, 50.0, 2.0, f64::NAN);
    cal.record_actual("PLA", 0.12, 0.0, 50.0, -1.0, 2.0);
    assert_eq!(cal.factor("PLA", 0.12), CalFactor::default());

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn validate_filament_preset_range_and_structural_errors() {
    let env = CrealityEnv::default();
    let base = generate_companion_filament_preset(Material::Petg, "SPARKX i7", "0.4", &env).preset;
    assert!(validate_filament_preset(&base).valid);

    // Exact boundary values must succeed
    let mut valid_edges = base.clone();
    valid_edges.insert("fan_min_speed".into(), serde_json::json!(["0"]));
    valid_edges.insert("fan_max_speed".into(), serde_json::json!(["100"]));
    valid_edges.insert("nozzle_temperature".into(), serde_json::json!(["150"]));
    valid_edges.insert("nozzle_temperature_initial_layer".into(), serde_json::json!(["320"]));
    assert!(validate_filament_preset(&valid_edges).valid, "{:?}", validate_filament_preset(&valid_edges).errors);

    // Out-of-range values must fail
    for (key, bad_val) in [
        ("fan_min_speed", "-0.1"),
        ("fan_max_speed", "100.1"),
        ("overhang_fan_speed", "120"),
        ("support_material_interface_fan_speed", "-5"),
        ("nozzle_temperature", "149.9"),
        ("nozzle_temperature", "320.1"),
        ("nozzle_temperature_initial_layer", "99"),
        ("nozzle_temperature_initial_layer", "not-a-num"),
    ] {
        let mut p = base.clone();
        p.insert(key.into(), serde_json::json!([bad_val]));
        let res = validate_filament_preset(&p);
        assert!(!res.valid, "{key}={bad_val} should be rejected");
        assert!(res.errors.iter().any(|e| e.contains(key)), "{key}: {:?}", res.errors);
    }

    // Structural & type errors must fail
    let mut wrong_type = base.clone();
    wrong_type.insert("type".into(), serde_json::json!("process"));
    assert!(!validate_filament_preset(&wrong_type).valid);

    let mut bad_ver = base.clone();
    bad_ver.insert("version".into(), serde_json::json!("26.11.25"));
    assert!(!validate_filament_preset(&bad_ver).valid);

    let mut multi_elem = base.clone();
    multi_elem.insert("fan_min_speed".into(), serde_json::json!(["30", "40"]));
    assert!(!validate_filament_preset(&multi_elem).valid);

    let mut missing_req = base;
    missing_req.remove("overhang_fan_threshold");
    assert!(!validate_filament_preset(&missing_req).valid);
}

#[test]
fn parse_gcode_footer_malformed_and_multi_extruder_cases() {
    assert!(parse_gcode_footer("").is_none());
    assert!(parse_gcode_footer("; generated by slicer\nG28\n").is_none());
    assert!(parse_gcode_footer("; estimated printing time (normal mode) = 1h 20m\n").is_none());
    assert!(parse_gcode_footer("; total filament used [g] = not_a_number\n").is_none());
    assert!(parse_gcode_footer("; filament used [g] = 12.5, invalid\n").is_none());

    // Multi-extruder sum + multi-day duration + comma-separated mm
    let multi = "\
; filament used [mm] = 4100.25, 1900.75\n\
; filament used [g] = 12.34, 5.66, 0.50\n\
; estimated printing time (normal mode) = 2d 3h 4m 5s\n";
    let m = parse_gcode_footer(multi).expect("valid multi-extruder footer");
    assert!((m.filament_g - 18.50).abs() < 1e-9);
    assert!((m.filament_mm.unwrap() - 6001.0).abs() < 1e-9);
    let expected_h = (2.0 * 86400.0 + 3.0 * 3600.0 + 4.0 * 60.0 + 5.0) / 3600.0;
    assert!((m.print_hours - expected_h).abs() < 1e-9);

    // total filament used [g] overrides per-extruder sum regardless of line order
    let override_order = "\
; total filament used [g] = 25.0\n\
; filament used [g] = 10.0, 10.0\n\
; estimated printing time (normal mode) = invalid_token\n";
    let m2 = parse_gcode_footer(override_order).expect("total filament override");
    assert_eq!(m2.filament_g, 25.0);
    assert_eq!(m2.print_hours, 0.0);
}

fn fixture_path(name: &str) -> std::path::PathBuf {
    std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures")
        .join(name)
}

fn make_cylinder(r: f32, h: f32, segs: u32) -> Mesh {
    let mut v: Vec<Vec3> = (0..2 * segs)
        .map(|k| {
            let a = (k % segs) as f32 / segs as f32 * std::f32::consts::TAU;
            Vec3::new(r * a.cos(), r * a.sin(), if k < segs { 0.0 } else { h })
        })
        .collect();
    v.extend([Vec3::ZERO, Vec3::new(0.0, 0.0, h)]);
    let (cb, ct) = (2 * segs, 2 * segs + 1);
    let mut t = Vec::new();
    for i in 0..segs {
        let j = (i + 1) % segs;
        t.extend([[i, j, segs + j], [i, segs + j, segs + i], [cb, j, i], [ct, segs + i, segs + j]]);
    }
    Mesh { v, t }
}

#[test]
#[ignore]
fn probe_real_downloads_models() {
    for path in [
        r"C:\Users\Admin\Downloads\Goku+bust.3mf",
        r"C:\Users\Admin\Downloads\Comb_Gia_Han.3mf",
    ] {
        let p = Path::new(path);
        if !p.exists() {
            eprintln!("SKIP missing: {path}");
            continue;
        }
        let parts = load_parts(p).expect("load download 3mf");
        eprintln!("=== {path}: {} parts ===", parts.len());
        for (idx, part) in parts.iter().enumerate() {
            let (lo, hi) = part.mesh.bbox().unwrap();
            eprintln!(
                "  part[{idx}] '{}': tris={}, wt={}, edge_stats={:?}, bbox={lo:?}..{hi:?}",
                part.name,
                part.mesh.t.len(),
                part.mesh.is_watertight(),
                part.mesh.edge_stats()
            );
            if part.mesh.t.len() > 80_000 {
                let dec = part.mesh.decimate_for_preview(80_000);
                let finite = dec.v.iter().all(|v| v.is_finite());
                eprintln!(
                    "    decimate(80k) -> tris={}, verts={}, finite={finite}, edge_stats={:?}",
                    dec.t.len(),
                    dec.v.len(),
                    dec.edge_stats()
                );
                assert!(finite && !dec.t.is_empty());
            }
        }
        let big = parts.iter().max_by_key(|p| p.mesh.t.len()).unwrap();
        let (lo, hi) = big.mesh.bbox().unwrap();
        let mid = (lo + hi) * 0.5;
        let z_res = split(
            &big.mesh,
            &SplitParams {
                mode: SplitMode::ManualPlane { origin: mid, normal: Vec3::Z },
                joint: JointKind::TaperedPeg,
                arrange_plate: false,
                ..Default::default()
            },
        );
        match &z_res {
            Ok(r) => eprintln!(
                "  Z-split: wt=({}, {}), joints={}, vol_err={:.3}%, cap_gap={:.4}",
                r.report.watertight_a,
                r.report.watertight_b,
                r.report.joints.len(),
                r.report.volume_error_pct,
                r.report.cap_gap_mm
            ),
            Err(e) => eprintln!("  Z-split ERR: {e}"),
        }

        // Tilted 75 deg split
        let ang = 75.0_f32.to_radians();
        let n75 = Vec3::new(ang.sin(), 0.0, ang.cos()).normalize();
        let t75 = split(
            &big.mesh,
            &SplitParams {
                mode: SplitMode::ManualPlane { origin: mid, normal: n75 },
                joint: JointKind::TaperedPeg,
                arrange_plate: false,
                ..Default::default()
            },
        );
        match &t75 {
            Ok(r) => eprintln!(
                "  75deg-split: wt=({}, {}), joints={}, vol_err={:.3}%, cap_gap={:.4}",
                r.report.watertight_a,
                r.report.watertight_b,
                r.report.joints.len(),
                r.report.volume_error_pct,
                r.report.cap_gap_mm
            ),
            Err(e) => eprintln!("  75deg-split ERR: {e}"),
        }

        // Brush stroke on front surface
        let front_y = lo.y;
        let line: Vec<Vec3> = (0..10)
            .map(|k| {
                let f = k as f32 / 9.0;
                Vec3::new(
                    mid.x - 0.2 * (hi.x - lo.x) + 0.4 * (hi.x - lo.x) * f,
                    front_y,
                    mid.z - 4.0 + 8.0 * f,
                )
            })
            .collect();
        let nrms = vec![-Vec3::Y; line.len()];
        match cut_from_stroke(&parts, &line, &nrms, Vec3::Y) {
            Ok(cut) => {
                for arr in [false, true] {
                    match split_multi(&parts, std::slice::from_ref(&cut), arr, [260.0, 260.0, 255.0]) {
                        Ok(ms) => eprintln!(
                            "  brush split_multi(arr={arr}): parts={}, all_wt={}, warnings={:?}",
                            ms.parts.len(),
                            ms.all_watertight,
                            ms.warnings
                        ),
                        Err(e) => eprintln!("  brush split_multi(arr={arr}) ERR: {e}"),
                    }
                }
            }
            Err(e) => eprintln!("  cut_from_stroke ERR: {e}"),
        }
    }
}

#[test]
fn cut_from_stroke_edge_cases_and_degenerates() {
    let cyl = vec![PartMesh { name: "cyl".into(), mesh: make_cylinder(15.0, 60.0, 48) }];

    // Empty parts slice -> Err
    let line: Vec<Vec3> = (0..8).map(|k| Vec3::new(-7.0 + k as f32 * 2.0, -15.0, 30.0)).collect();
    let line_nrm = vec![-Vec3::Y; line.len()];
    assert!(cut_from_stroke(&[], &line, &line_nrm, Vec3::Y).is_err());

    // Half-ring (180 deg) and quarter-ring (90 deg) around cylinder still produce Z-axis normal
    let half_ring: Vec<Vec3> = (0..12)
        .map(|k| {
            let a = (k as f32 / 11.0) * std::f32::consts::PI;
            Vec3::new(15.0 * a.cos(), 15.0 * a.sin(), 30.0)
        })
        .collect();
    let half_nrm: Vec<Vec3> = half_ring.iter().map(|p| Vec3::new(p.x, p.y, 0.0).normalize()).collect();
    let half_cut = cut_from_stroke(&cyl, &half_ring, &half_nrm, Vec3::Y).expect("half-ring cut");
    assert!(half_cut.normal.z.abs() > 0.99, "{:?}", half_cut.normal);
    assert!(half_cut.radius_mm.unwrap_or(0.0) >= 15.0);

    let q_ring: Vec<Vec3> = (0..8)
        .map(|k| {
            let a = (k as f32 / 7.0) * std::f32::consts::FRAC_PI_2;
            Vec3::new(15.0 * a.cos(), 15.0 * a.sin(), 30.0)
        })
        .collect();
    let q_nrm: Vec<Vec3> = q_ring.iter().map(|p| Vec3::new(p.x, p.y, 0.0).normalize()).collect();
    let q_cut = cut_from_stroke(&cyl, &q_ring, &q_nrm, Vec3::Y).expect("quarter-ring cut");
    assert!(q_cut.normal.z.abs() > 0.99, "{:?}", q_cut.normal);

    // Non-finite + near-duplicate points (< 0.1 mm) leave < 3 distinct points -> Err
    let near_dup = vec![
        Vec3::new(0.0, -15.0, 30.0),
        Vec3::new(f32::INFINITY, 0.0, 0.0),
        Vec3::new(0.05, -15.0, 30.0),
        Vec3::new(10.0, -15.0, 30.0),
        Vec3::new(10.02, -15.0, 30.0),
    ];
    assert!(cut_from_stroke(&cyl, &near_dup, &[], Vec3::Y).is_err());
}

#[test]
fn steep_oblique_and_sequential_multi_cut_plate_packing() {
    // Clean single-manifold box across steep oblique planes (70..89 deg) along X
    let box_mesh = make_box(Vec3::ZERO, Vec3::new(40.0, 40.0, 120.0));
    let mid = Vec3::new(20.0, 20.0, 60.0);
    for deg in [70.0f32, 80.0, 85.0, 89.0] {
        let rad = deg.to_radians();
        let n = Vec3::new(rad.sin(), 0.0, rad.cos()).normalize();
        for joint in [JointKind::TaperedPeg, JointKind::KeyedPeg, JointKind::Dovetail] {
            let r = split(
                &box_mesh,
                &SplitParams {
                    mode: SplitMode::ManualPlane { origin: mid, normal: n },
                    joint,
                    arrange_plate: false,
                    ..Default::default()
                },
            )
            .unwrap_or_else(|e| panic!("box {deg}deg {joint:?} failed: {e}"));
            assert!(r.report.watertight_a && r.report.watertight_b, "{deg}deg {joint:?}");
            assert!(r.report.volume_error_pct <= 0.5, "{deg}deg {joint:?}");
            assert!(r.report.cap_gap_mm < 1e-3, "{deg}deg {joint:?}");
        }
    }

    // Sequential multi-cut (Z40, Z80, X20) with narrow build plate forcing row wrapping
    let tall = vec![PartMesh { name: "tall".into(), mesh: box_mesh }];
    let mk_cut = |id: usize, label: &str, origin: Vec3, normal: Vec3, joint: JointKind| CutSpec {
        id,
        label: label.into(),
        origin,
        normal,
        radius_mm: None,
        joint,
        radial_clear: 0.20,
        axial_clear: 0.25,
        chamfer: 0.60,
        min_wall: 1.60,
    };
    let cuts = vec![
        mk_cut(0, "Z40", Vec3::new(20.0, 20.0, 40.0), Vec3::Z, JointKind::TaperedPeg),
        mk_cut(1, "Z80", Vec3::new(20.0, 20.0, 80.0), Vec3::Z, JointKind::KeyedPeg),
        mk_cut(2, "X20", Vec3::new(20.0, 20.0, 100.0), Vec3::X, JointKind::TaperedPeg),
    ];
    let res = split_multi(&tall, &cuts, true, [95.0, 260.0, 255.0]).expect("sequential multi-cut");
    assert!(res.warnings.is_empty(), "{:?}", res.warnings);
    assert!(res.all_watertight);
    assert_eq!(res.parts.len(), 6);

    // Every part grounded at z_min == 0 and no XY bbox overlaps on the wrapped build plate
    let bboxes: Vec<(Vec3, Vec3)> = res
        .parts
        .iter()
        .map(|p| {
            assert!(p.part.mesh.is_watertight(), "{} not watertight", p.part.name);
            let (lo, hi) = p.part.mesh.bbox().unwrap();
            assert!(lo.z.abs() < 1e-3, "{} not grounded: {lo:?}", p.part.name);
            (lo, hi)
        })
        .collect();
    assert!(bboxes.iter().any(|(lo, _)| lo.y > 10.0), "expected wrapped second row on 95mm bed");
    for i in 0..bboxes.len() {
        for j in (i + 1)..bboxes.len() {
            let (al, ah) = bboxes[i];
            let (bl, bh) = bboxes[j];
            let overlap_x = al.x < bh.x - 1e-3 && ah.x > bl.x + 1e-3;
            let overlap_y = al.y < bh.y - 1e-3 && ah.y > bl.y + 1e-3;
            assert!(!(overlap_x && overlap_y), "plate parts {i} and {j} overlap: {al:?}..{ah:?} vs {bl:?}..{bh:?}");
        }
    }
}

#[test]
fn split_multi_lateral_downward_and_mixed_failed_cuts() {
    let fig = load_parts(&fixture_path("figurine_hair.3mf")).unwrap();
    let (lo, hi) = fig[0].mesh.bbox().unwrap();
    let mid = (lo + hi) * 0.5;

    // Downward normal (-Z) and -Y lateral cut on figurine_hair with arrange_plate = true
    for (label, n) in [("-Z", -Vec3::Z), ("-Y", -Vec3::Y)] {
        let cut = CutSpec {
            id: 0,
            label: label.into(),
            origin: mid,
            normal: n,
            radius_mm: None,
            joint: JointKind::TaperedPeg,
            radial_clear: 0.20,
            axial_clear: 0.25,
            chamfer: 0.60,
            min_wall: 1.60,
        };
        let res = split_multi(&fig, &[cut], true, [260.0, 260.0, 255.0]).unwrap();
        assert!(res.warnings.is_empty(), "{label}: {:?}", res.warnings);
        assert!(res.all_watertight, "{label} not watertight");
        assert_eq!(res.parts.len(), 2);
        for p in &res.parts {
            let (plo, _) = p.part.mesh.bbox().unwrap();
            assert!(plo.z.abs() < 1e-3, "{label} part '{}' not grounded: {plo:?}", p.part.name);
        }
    }

    // Mix a zero-normal cut + a valid Z-cut: valid cut must still succeed and warnings must report the invalid one
    let zero_cut = CutSpec {
        id: 0,
        label: "bad_zero".into(),
        origin: mid,
        normal: Vec3::ZERO,
        radius_mm: None,
        joint: JointKind::TaperedPeg,
        radial_clear: 0.20,
        axial_clear: 0.25,
        chamfer: 0.60,
        min_wall: 1.60,
    };
    let good_cut = CutSpec {
        id: 1,
        label: "good_z".into(),
        origin: mid,
        normal: Vec3::Z,
        radius_mm: None,
        joint: JointKind::KeyedPeg,
        radial_clear: 0.20,
        axial_clear: 0.25,
        chamfer: 0.60,
        min_wall: 1.60,
    };
    let mixed = split_multi(&fig, &[zero_cut, good_cut], true, [260.0, 260.0, 255.0]).unwrap();
    assert!(mixed.all_watertight);
    assert_eq!(mixed.parts.len(), 2);
    assert!(mixed.warnings.iter().any(|w| w.contains("bad_zero")), "{:?}", mixed.warnings);

    // Thin fixture comb_thin (4 mm tall) cleanly rejects Z joint cut due to min_wall
    let comb = load_parts(&fixture_path("comb_thin.3mf")).unwrap();
    let (clo, chi) = comb[0].mesh.bbox().unwrap();
    assert!(
        split(
            &comb[0].mesh,
            &SplitParams {
                mode: SplitMode::ManualPlane { origin: (clo + chi) * 0.5, normal: Vec3::Z },
                ..Default::default()
            }
        )
        .is_err()
    );
}

fn count_degenerate_tris(m: &Mesh) -> usize {
    m.t.iter()
        .filter(|t| {
            let [a, b, c] = t.map(|i| m.v[i as usize]);
            !a.is_finite()
                || !b.is_finite()
                || !c.is_finite()
                || (b - a).cross(c - a).length_squared() < 1e-20
        })
        .count()
}

fn connected_shells(m: &Mesh) -> Vec<(usize, Vec3, Vec3, Vec3)> {
    let mut up: Vec<usize> = (0..m.v.len()).collect();
    fn find(up: &mut [usize], mut i: usize) -> usize {
        while up[i] != i {
            up[i] = up[up[i]];
            i = up[i];
        }
        i
    }
    for t in &m.t {
        let r0 = find(&mut up, t[0] as usize);
        for &k in &t[1..] {
            let rk = find(&mut up, k as usize);
            up[rk] = r0;
        }
    }
    let mut by_root: HashMap<usize, (usize, Vec3, Vec3, Vec3, usize)> = HashMap::new();
    for t in &m.t {
        let r = find(&mut up, t[0] as usize);
        let e = by_root.entry(r).or_insert((0, Vec3::splat(f32::MAX), Vec3::splat(f32::MIN), Vec3::ZERO, 0));
        e.0 += 1;
        for &k in t {
            let p = m.v[k as usize];
            e.1 = e.1.min(p);
            e.2 = e.2.max(p);
            e.3 += p;
            e.4 += 1;
        }
    }
    by_root
        .into_values()
        .map(|(tris, lo, hi, sum, cnt)| (tris, lo, hi, sum / cnt as f32))
        .collect()
}

fn x_span_in_z_band(m: &Mesh, z_lo: f32, z_hi: f32) -> f32 {
    let (mut mn, mut mx) = (f32::MAX, f32::MIN);
    for v in &m.v {
        if v.z >= z_lo && v.z <= z_hi {
            mn = mn.min(v.x);
            mx = mx.max(v.x);
        }
    }
    mx - mn
}

#[test]
fn probe_gate2_goku_3part_emblem_alignment_and_smooth_surface() {
    let path = Path::new(r"C:\Users\Admin\Downloads\Goku+bust.3mf");
    if !path.exists() {
        eprintln!("SKIP missing: {}", path.display());
        return;
    }
    let parts = load_parts(path).expect("load Goku+bust.3mf");
    assert_eq!(parts.len(), 2, "expected main body + logo_0");
    let logo_in = parts.iter().find(|p| p.name.starts_with("logo_0")).expect("logo_0 input part");
    let logo_tris = logo_in.mesh.t.len();
    let (logo_lo, logo_hi) = logo_in.mesh.bbox().unwrap();
    let main_in = parts.iter().max_by_key(|p| p.mesh.t.len()).unwrap();
    let (main_lo, main_hi) = main_in.mesh.bbox().unwrap();
    eprintln!(
        "Goku input: main='{}' tris={} bbox={main_lo:?}..{main_hi:?}, logo='{}' tris={logo_tris} bbox={logo_lo:?}..{logo_hi:?}",
        main_in.name, main_in.mesh.t.len(), logo_in.name
    );

    let cuts = suggest_cuts(&parts);
    assert_eq!(cuts.len(), 2, "expected Neck + Pedestal cuts, got {cuts:?}");
    let neck = cuts.iter().find(|c| c.label.starts_with("Neck /") || c.label.contains("Cổ")).expect("neck cut");
    let ped = cuts.iter().find(|c| c.label.starts_with("Neck/waist") || c.label.starts_with("Pedestal")).expect("pedestal cut");
    assert!((85.0..=88.0).contains(&neck.origin.z), "neck z={} out of 85..=88", neck.origin.z);
    assert!(neck.origin.z < 90.0, "neck z={} not below 90.0", neck.origin.z);
    assert!((25.0..=30.0).contains(&ped.origin.z), "pedestal z={} out of 25..=30", ped.origin.z);
    assert!(ped.normal.z < -0.99, "pedestal normal should be -Z, got {:?}", ped.normal);

    let items: Vec<MultiCutItem> = cuts
        .iter()
        .map(|c| MultiCutItem::Plane { spec: c.clone(), allow_unjointed: false })
        .collect();
    let multi = split_multi_ex(&parts, &items, true, [260.0, 260.0, 255.0]).expect("Goku 3-part split");
    assert_eq!(multi.parts.len(), 3, "expected 3 parts, got {:?}", multi.parts.iter().map(|p| &p.part.name).collect::<Vec<_>>());
    assert!(multi.all_watertight, "Goku 3-part split not all watertight: {:?}", multi.warnings);

    // Check every report: joints present, min_wall >= 1.6, cap_gap < 0.01, vol_err <= 0.5
    assert_eq!(multi.reports.len(), 2);
    for rep in &multi.reports {
        eprintln!(
            "  report z={:.2} n={:?}: joints={}, min_wall={:.3}, cap_gap={:.5}, vol_err={:.4}%, radial={:.3}, axial={:.3}, depth={:.2}",
            rep.plane_origin.z, rep.plane_normal, rep.joints.len(), rep.min_measured_wall_mm,
            rep.cap_gap_mm, rep.volume_error_pct, rep.measured_radial_clear_mm, rep.measured_axial_clear_mm, rep.interlock_depth_mm
        );
        assert!(rep.watertight_a && rep.watertight_b);
        assert!(!rep.joints.is_empty(), "expected joints on cut z={}", rep.plane_origin.z);
        assert!(rep.min_wall_ok && rep.min_measured_wall_mm >= 1.6);
        assert!(rep.cap_gap_mm < 0.01, "cap_gap={}", rep.cap_gap_mm);
        assert!(rep.volume_error_pct <= 0.5, "vol_err={}", rep.volume_error_pct);
    }

    let base = multi.parts.iter().find(|p| p.explode_dir == -Vec3::Z).expect("Base part");
    let torso = multi.parts.iter().find(|p| p.explode_dir == Vec3::ZERO).expect("Torso part");
    let head = multi.parts.iter().find(|p| p.explode_dir == Vec3::Z).expect("Head part");

    for (label, p) in [("Base", base), ("Torso", torso), ("Head", head)] {
        let m = &p.part.mesh;
        assert!(m.is_watertight(), "{label} not watertight: {:?}", m.edge_stats());
        assert_eq!(m.edge_stats(), (0, 0), "{label} edge_stats");
        let (lo, hi) = m.bbox().unwrap();
        assert!(lo.z.abs() < 1e-3, "{label} z_min={}", lo.z);
        eprintln!("  {label} '{}': tris={}, bbox={lo:?}..{hi:?}", p.part.name, m.t.len());
    }

    // Base must contain logo_0 attached inside Base's XY/Z bbox (not floating on its own plate cell)
    let base_shells = connected_shells(&base.part.mesh);
    eprintln!("  Base shells: {:?}", base_shells);
    assert!(base_shells.len() >= 2, "expected Base main shell + logo_0 shells, got {}", base_shells.len());
    let (base_lo, base_hi) = base.part.mesh.bbox().unwrap();
    let logo_shells: Vec<_> = base_shells
        .iter()
        .filter(|s| s.0 != base_shells.iter().map(|x| x.0).max().unwrap())
        .collect();
    let logo_tri_sum: usize = logo_shells.iter().map(|s| s.0).sum();
    assert_eq!(logo_tri_sum, logo_tris, "logo_0 total tris {logo_tri_sum} != {logo_tris}");
    for ls in &logo_shells {
        assert!(
            ls.1.x >= base_lo.x && ls.2.x <= base_hi.x,
            "logo X {:?}..{:?} outside Base X {}..{}",
            ls.1.x, ls.2.x, base_lo.x, base_hi.x
        );
        assert!(
            ls.1.y >= base_lo.y - 1.0 && ls.2.y <= base_hi.y,
            "logo Y {:?}..{:?} detached from Base Y {}..{}",
            ls.1.y, ls.2.y, base_lo.y, base_hi.y
        );
        assert!(
            ls.1.z >= 8.0 && ls.2.z <= ped.origin.z,
            "logo Z {:?}..{:?} unexpected on Base",
            ls.1.z, ls.2.z
        );
    }
    // Base top must include the upward peg above ped.origin.z
    assert!(base_hi.z > ped.origin.z + 3.0, "Base missing upward peg: z_max={}", base_hi.z);

    // The robe rises above the neck plane. Measure the opposing horizontal
    // cap faces, not the bounding box (which includes the three fold tips).
    let body = &torso.part.mesh;
    let expected_torso_h = neck.origin.z - ped.origin.z;
    for (z, sign) in [(0., -1.), (expected_torso_h, 1.)] {
        let area: f32 = body.t.iter().filter_map(|t| {
            let [a, b, c] = t.map(|i| body.v[i as usize]);
            [a, b, c].iter().all(|p| (p.z - z).abs() < 1e-3)
                .then(|| (sign * (b - a).cross(c - a).z).max(0.) * 0.5)
        }).sum();
        assert!(area > 20., "Missing torso cap at Z={z} (area {area} mm²)");
    }
    // Plate layout translates the upright torso. Recover XY from the unchanged
    // waist band; all three original fold peaks must still be attached to it.
    let waist_min = |m: &Mesh, bottom: f32| m.v.iter()
        .filter(|p| (10.0..20.0).contains(&(p.z - bottom)))
        .fold(Vec3::splat(f32::MAX), |lo, &p| lo.min(p));
    let mut shift = waist_min(body, 0.) - waist_min(&main_in.mesh, ped.origin.z);
    shift.z = -ped.origin.z;
    assert_eq!(connected_shells(body).len(), 1, "Loose robe fold on torso");
    for tip in [[106.568, 151.941, 91.917], [158.412, 145.491, 91.076], [166.249, 134.992, 89.301]] {
        let expected = Vec3::from(tip) + shift;
        assert!(body.v.iter().any(|p| p.distance(expected) < 0.01), "Missing robe fold at {expected:?}");
    }
    let waist_w = x_span_in_z_band(&torso.part.mesh, 2.0, 8.0);
    let chest_w = x_span_in_z_band(&torso.part.mesh, 32.0, 42.0);
    eprintln!("  Torso width check: waist(z=2..8)={waist_w:.2} mm, chest(z=32..42)={chest_w:.2} mm");
    assert!(chest_w > waist_w + 15.0, "Torso appears upside down! waist={waist_w}, chest={chest_w}");

    // Head must be flipped with upward peg above (main_hi.z - neck_z)
    let (_, head_hi) = head.part.mesh.bbox().unwrap();
    let head_body_h = main_hi.z - neck.origin.z;
    assert!(head_hi.z > head_body_h + 3.0, "Head missing upward peg: head_hi.z={}, head_body_h={head_body_h}", head_hi.z);

    // Smooth_surface(4) on Goku's 1.45M-tri main mesh + all 3 split parts
    let mut full_smooth = main_in.mesh.clone();
    let full_deg_before = count_degenerate_tris(&full_smooth);
    let full_zlo_before = full_smooth.bbox().unwrap().0.z;
    let t0 = std::time::Instant::now();
    full_smooth.smooth_surface(4);
    let full_smooth_s = t0.elapsed().as_secs_f64();
    let full_deg_after = count_degenerate_tris(&full_smooth);
    eprintln!(
        "  Goku full 1.45M-tri smooth_surface(4): {:.3}s, wt={}, deg={} -> {}",
        full_smooth_s, full_smooth.is_watertight(), full_deg_before, full_deg_after
    );
    assert!(full_smooth.is_watertight(), "Goku full smoothed mesh not watertight: {:?}", full_smooth.edge_stats());
    assert_eq!(full_smooth.edge_stats(), (0, 0));
    assert!(full_deg_after <= full_deg_before, "smoothing introduced degenerate tris: {full_deg_before} -> {full_deg_after}");
    assert!((full_smooth.bbox().unwrap().0.z - full_zlo_before).abs() < 1e-4);

    let mut cap_shifts = Vec::new();
    for (label, p, cap_z) in [
        ("Base", base, ped.origin.z),
        ("Torso", torso, expected_torso_h),
        ("Head", head, head_body_h),
    ] {
        let mut sm = p.part.mesh.clone();
        let deg0 = count_degenerate_tris(&sm);
        let (lo0, hi0) = sm.bbox().unwrap();
        let ts = std::time::Instant::now();
        sm.smooth_surface(4);
        let dt = ts.elapsed().as_secs_f64();
        let (lo1, hi1) = sm.bbox().unwrap();
        let deg1 = count_degenerate_tris(&sm);
        // Identify vertices belonging to actual flat cut-cap triangles at `cap_z` (normal along +/-Z).
        let mut is_cap_vert = vec![false; p.part.mesh.v.len()];
        for tri in &p.part.mesh.t {
            let [a, b, c] = tri.map(|i| p.part.mesh.v[i as usize]);
            if (a.z - cap_z).abs() < 1e-3 && (b.z - cap_z).abs() < 1e-3 && (c.z - cap_z).abs() < 1e-3 {
                let n = (b - a).cross(c - a).normalize_or_zero();
                if n.z.abs() > 0.99 {
                    tri.iter().for_each(|&i| is_cap_vert[i as usize] = true);
                }
            }
        }
        for (vi, (a, b)) in p.part.mesh.v.iter().zip(&sm.v).enumerate() {
            if (a.z - cap_z).abs() < 1e-3 && a.distance(*b) > 1e-5 {
                let inc_nz: Vec<f32> = p.part.mesh.t.iter()
                    .filter(|t| t.contains(&(vi as u32)))
                    .map(|t| {
                        let [p0, p1, p2] = t.map(|i| p.part.mesh.v[i as usize]);
                        (p1 - p0).cross(p2 - p0).normalize_or_zero().z
                    })
                    .collect();
                eprintln!("    [{label}] moved near cap_z v[{vi}]: is_cap={}, old={a:?}, new={b:?}, inc_nz={inc_nz:?}", is_cap_vert[vi]);
            }
        }
        let moved_cap = p.part.mesh.v.iter().zip(&sm.v).enumerate().filter(|&(i, (a, b))| is_cap_vert[i] && a.distance(*b) > 1e-5).count();
        let max_cap_dz = p.part.mesh.v.iter().zip(&sm.v).enumerate().filter(|&(i, _)| is_cap_vert[i]).map(|(_, (a, b))| (b.z - a.z).abs()).fold(0.0f32, f32::max);
        let max_bot_dz = p.part.mesh.v.iter().zip(&sm.v).filter(|(a, _)| (a.z - lo0.z).abs() < 1e-4).map(|(a, b)| (b.z - a.z).abs()).fold(0.0f32, f32::max);
        eprintln!("  Goku {label} smooth_surface(4): {dt:.3}s, wt={}, z=({:.4}..{:.4})->({:.4}..{:.4}), deg={deg0}->{deg1}, cap_z={cap_z:.3} moved_cap={moved_cap} max_cap_dz={max_cap_dz:.6} max_bot_dz={max_bot_dz:.6}",
            sm.is_watertight(), lo0.z, hi0.z, lo1.z, hi1.z);
        assert!(sm.is_watertight(), "smoothed {label} not watertight: {:?}", sm.edge_stats());
        assert_eq!(sm.edge_stats(), (0, 0));
        assert!(lo1.z.abs() < 1e-3 && (lo1.z - lo0.z).abs() < 1e-5, "{label} bed contact shifted");
        assert!(deg1 <= deg0, "{label} introduced degenerate tris: {deg0} -> {deg1}");
        if max_cap_dz >= 1e-4 || max_bot_dz >= 1e-4 {
            cap_shifts.push(format!("{label}: cap_dz={max_cap_dz:.6} (moved={moved_cap}), bot_dz={max_bot_dz:.6}"));
        }
    }
    assert!(cap_shifts.is_empty(), "Goku cut cap vertices shifted during smooth_surface(4): {cap_shifts:?}");
    if !cfg!(debug_assertions) {
        assert!(full_smooth_s < 2.0, "Goku 1.45M smooth_surface(4) took {full_smooth_s:.3}s (>= 2.0s)");
    }
}

#[test]
fn probe_gate2_dog_multicolor_microjoints_clearances_smooth_roundtrip() {
    let path = Path::new(r"C:\Users\Admin\Downloads\dog+multicolor.3mf");
    if !path.exists() {
        eprintln!("SKIP missing: {}", path.display());
        return;
    }
    let model = load_colored_parts(path).expect("load dog+multicolor.3mf");
    let res = split_by_color(
        &model,
        &ColorSplitParams {
            small_patch_policy: SmallPatchPolicy::SeparateUnjointed,
            arrange_plate: true,
            ..Default::default()
        },
    )
    .expect("split_by_color dog");
    eprintln!(
        "dog+multicolor: parts={}, unjointed={}, all_wt={}, warnings={:?}",
        res.parts.len(), res.unjointed_patch_count, res.all_watertight, res.warnings
    );
    for (i, p) in res.parts.iter().enumerate() {
        let (lo, hi) = p.part.mesh.bbox().unwrap();
        eprintln!(
            "  part[{i}] '{}' color={} tris={} has_joints={} dir={:?} bbox={lo:?}..{hi:?}",
            p.part.name, p.color_hex, p.part.mesh.t.len(), p.has_joints, p.explode_dir
        );
    }
    for (i, r) in res.reports.iter().enumerate() {
        eprintln!(
            "  report[{i}] n={:?} joints={:?} radial={:.3} axial={:.3} vol_err={:.3}%",
            r.plane_normal, r.joints, r.measured_radial_clear_mm, r.measured_axial_clear_mm, r.volume_error_pct
        );
    }
    assert_eq!(res.parts.len(), 4);
    assert!(res.all_watertight);
    let total_joints: usize = res.reports.iter().map(|r| r.joints.len()).sum();
    assert!(total_joints >= 1, "expected >= 1 micro-joint on dog+multicolor.3mf");
    assert!(res.reports.iter().flat_map(|r| &r.joints).all(|j| j.radius_mm >= 0.55));

    // Verify smooth_surface(4) preserves watertightness, non-degeneracy, z_min, and peg/cap geometry!
    let dir = std::env::temp_dir().join(format!("invora_gate2_dog_{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let mut smoothed = res.parts.clone();
    for (i, sp) in smoothed.iter_mut().enumerate() {
        let deg0 = count_degenerate_tris(&sp.part.mesh);
        let (lo0, hi0) = sp.part.mesh.bbox().unwrap();
        // Record planar/peg vertices (all vertices with extreme normal angles or planar cap neighborhoods)
        let before_v = sp.part.mesh.v.clone();
        sp.part.mesh.smooth_surface(4);
        let deg1 = count_degenerate_tris(&sp.part.mesh);
        let (lo1, hi1) = sp.part.mesh.bbox().unwrap();
        let moved_cnt = before_v.iter().zip(&sp.part.mesh.v).filter(|(a, b)| a.distance(**b) > 1e-6).count();
        eprintln!(
            "  dog smooth[{i}] '{}': wt={}, moved={}/{}, deg={deg0}->{deg1}, z=({:.4}..{:.4})->({:.4}..{:.4})",
            sp.part.name, sp.part.mesh.is_watertight(), moved_cnt, before_v.len(), lo0.z, hi0.z, lo1.z, hi1.z
        );
        assert!(sp.part.mesh.is_watertight(), "smoothed dog part {i} not watertight: {:?}", sp.part.mesh.edge_stats());
        assert_eq!(sp.part.mesh.edge_stats(), (0, 0));
        assert!(deg1 <= deg0, "dog part {i} introduced degenerate tris: {deg0} -> {deg1}");
        assert!(lo1.z.abs() < 1e-3 && (lo1.z - lo0.z).abs() < 1e-5);
    }

    // Check that peg & socket vertices in the unarranged pre-smooth vs post-smooth meshes keep exact clearances
    let unarranged = split_by_color(
        &model,
        &ColorSplitParams {
            small_patch_policy: SmallPatchPolicy::SeparateUnjointed,
            arrange_plate: false,
            ..Default::default()
        },
    )
    .unwrap();
    for (p_idx, part) in unarranged.parts.iter().enumerate() {
        if !part.has_joints {
            continue;
        }
        // Find matching report (same order as non-body parts)
        let rep = &unarranged.reports[p_idx];
        let j = &rep.joints[0];
        let n = rep.plane_normal.normalize();
        let body = unarranged.parts.last().unwrap();
        let measure_clear = |body_m: &Mesh, plug_m: &Mesh| -> (f32, f32) {
            let zlo = -(j.depth_mm + rep.measured_axial_clear_mm + 0.05);
            let sample = |m: &Mesh| -> Vec<(f32, f32)> {
                m.v.iter()
                    .map(|p| {
                        let q = *p - j.center_3d;
                        let z = q.dot(n);
                        ((q - n * z).length(), z)
                    })
                    .filter(|&(r, z)| z < -1e-3 && z >= zlo && r < j.radius_mm + rep.measured_radial_clear_mm + 0.5)
                    .collect()
            };
            let (pa, pb) = (sample(body_m), sample(plug_m));
            let za = pa.iter().fold(f32::MAX, |m, x| m.min(x.1));
            let zb = pb.iter().fold(f32::MAX, |m, x| m.min(x.1));
            let ra = pa.iter().filter(|x| x.1 <= za + 1e-3).fold(0.0f32, |m, x| m.max(x.0));
            let rb = pb.iter().fold(0.0f32, |m, x| m.max(x.0));
            (ra - rb, zb - za)
        };
        let (rc0, ac0) = measure_clear(&body.part.mesh, &part.part.mesh);
        let mut sm_body = body.part.mesh.clone();
        let mut sm_plug = part.part.mesh.clone();
        sm_body.smooth_surface(4);
        sm_plug.smooth_surface(4);
        let (rc1, ac1) = measure_clear(&sm_body, &sm_plug);
        eprintln!(
            "  dog joint clearance before/after smooth: radial {rc0:.4} -> {rc1:.4} mm, axial {ac0:.4} -> {ac1:.4} mm"
        );
        assert!((rc1 - rc0).abs() < 1e-4, "radial clearance changed after smooth: {rc0} -> {rc1}");
        assert!((ac1 - ac0).abs() < 1e-4, "axial clearance changed after smooth: {ac0} -> {ac1}");
    }

    // 3MF roundtrip
    let refs: Vec<(&str, &Mesh, u16, &str)> = smoothed
        .iter()
        .map(|sp| (sp.part.name.as_str(), &sp.part.mesh, sp.color_id, sp.color_hex.as_str()))
        .collect();
    let out_3mf = dir.join("dog_gate2.3mf");
    write_3mf_colored(&out_3mf, &refs).unwrap();
    let back_3mf = load_colored_parts(&out_3mf).unwrap();
    assert_eq!(back_3mf.parts.len(), 4);
    for rp in &back_3mf.parts {
        assert!(rp.part.mesh.is_watertight());
        assert_eq!(count_degenerate_tris(&rp.part.mesh), 0);
        assert!(rp.part.mesh.bbox().unwrap().0.z.abs() < 1e-3);
    }

    // STL roundtrip
    for (i, sp) in smoothed.iter().enumerate() {
        let out_stl = dir.join(format!("dog_gate2_{i}.stl"));
        write_stl_binary(&out_stl, &sp.part.mesh).unwrap();
        let back_stl = Mesh::load(&out_stl).unwrap();
        assert!(back_stl.is_watertight(), "STL {i} not watertight: {:?}", back_stl.edge_stats());
        assert_eq!(count_degenerate_tris(&back_stl), 0);
        assert!(back_stl.bbox().unwrap().0.z.abs() < 1e-3);
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn probe_gate2_comb_and_thin_plate_with_smooth() {
    let plate = PartMesh { name: "thin_plate".into(), mesh: make_box(Vec3::ZERO, Vec3::new(100.0, 60.0, 3.0)) };
    let (out, reports) = split_parts(std::slice::from_ref(&plate), &SplitParams::default()).unwrap();
    assert_eq!(out.len(), 2);
    assert!(reports.iter().all(|r| r.joints.is_empty()));
    for mut p in out {
        assert!(p.mesh.is_watertight());
        let before = p.mesh.v.clone();
        p.mesh.smooth_surface(4);
        assert_eq!(p.mesh.v, before, "axis-aligned thin plate halves must stay bitwise unchanged after smooth_surface");
    }

    let comb_path = Path::new(r"C:\Users\Admin\Downloads\Comb_Gia_Han.3mf");
    if !comb_path.exists() {
        eprintln!("SKIP missing: {}", comb_path.display());
        return;
    }
    let comb_parts = load_parts(comb_path).unwrap();
    assert_eq!(comb_parts.len(), 4);
    let (cout, creports) = split_parts(&comb_parts, &SplitParams::default()).unwrap();
    assert!(creports.iter().all(|r| r.plane_normal.z.abs() < 0.5), "comb cut along Z: {creports:?}");
    for mut p in cout {
        assert!(p.mesh.is_watertight(), "comb part '{}' not watertight", p.name);
        let z0 = p.mesh.bbox().unwrap().0.z;
        p.mesh.smooth_surface(4);
        assert!(p.mesh.is_watertight(), "smoothed comb '{}' not watertight", p.name);
        assert!((p.mesh.bbox().unwrap().0.z - z0).abs() < 1e-4, "comb z_min shifted");
    }
}

#[test]
fn probe_gate2_shallow_cap_smoothing_warps_cut_plane() {
    // Sphere of radius 20 centered at (0, 0, 20), cut at z = 37.5 (cos(angle) = 17.5/20 = 0.875 > 0.848 -> 29° angle).
    let (r, rings, segs) = (20.0f32, 24usize, 36usize);
    let mut v = vec![Vec3::new(0.0, 0.0, 0.0)];
    for ri in 1..rings {
        let th = ri as f32 * std::f32::consts::PI / rings as f32;
        for j in 0..segs {
            let ph = j as f32 * std::f32::consts::TAU / segs as f32;
            v.push(Vec3::new(r * th.sin() * ph.cos(), r * th.sin() * ph.sin(), r - r * th.cos()));
        }
    }
    v.push(Vec3::new(0.0, 0.0, 2.0 * r));
    let ring = |ri: usize, j: usize| (1 + (ri - 1) * segs + j % segs) as u32;
    let top = (v.len() - 1) as u32;
    let mut t = Vec::new();
    for j in 0..segs {
        t.push([0, ring(1, j + 1), ring(1, j)]);
        t.push([top, ring(rings - 1, j), ring(rings - 1, j + 1)]);
    }
    for ri in 1..rings - 1 {
        for j in 0..segs {
            t.push([ring(ri, j), ring(ri, j + 1), ring(ri + 1, j + 1)]);
            t.push([ring(ri, j), ring(ri + 1, j + 1), ring(ri + 1, j)]);
        }
    }
    let sphere = Mesh { v, t };
    assert!(sphere.is_watertight());
    let z_cut = 37.5f32;
    let (mut lower, _) = split_plane_only(&sphere, Vec3::new(0.0, 0.0, z_cut), Vec3::Z).unwrap();
    let cap_verts_before: Vec<(usize, Vec3)> = lower
        .v
        .iter()
        .enumerate()
        .filter(|(_, p)| (p.z - z_cut).abs() < 1e-4)
        .map(|(i, p)| (i, *p))
        .collect();
    assert!(cap_verts_before.len() >= 10);
    lower.smooth_surface(4);
    let max_dz = cap_verts_before
        .iter()
        .map(|(i, p0)| (lower.v[*i].z - p0.z).abs())
        .fold(0.0f32, f32::max);
    eprintln!("shallow-cap sphere (z_cut={z_cut}, ~29 deg wall): cap verts={}, max_dz={max_dz:.6} mm", cap_verts_before.len());
    assert!(max_dz < 1e-4, "shallow-angle cut cap warped out of plane by {max_dz} mm!");
}
