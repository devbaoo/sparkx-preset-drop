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
