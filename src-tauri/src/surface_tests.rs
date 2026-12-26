use super::*;
use invora_print_studio::JointSite;

fn seam() -> CutSpecDto {
    serde_json::from_value(serde_json::json!({
        "id":1, "label":"Manual seam", "enabled":true, "origin":[0,0,0], "normal":[0,0,1],
        "joint":"keyed", "radial_clear":0.2, "axial_clear":0.25, "min_wall":1.6, "chamfer":0.6,
        "closed_contour":true, "stroke_kind":"seam",
        "stroke":[[-12,-12,2],[12,-12,-2],[12,12,2],[-12,12,-2]]
    }))
    .unwrap()
}

#[test]
fn seam_dto_carries_edited_knots_without_reclassifying_as_patch() {
    let mut edited = seam();
    edited.stroke.as_mut().unwrap()[0][2] = 3.5;
    edited.radial_clear = 0.3;
    let (surface, items) = cut_items(vec![edited]).unwrap();
    assert!(surface);
    let [MultiCutItem::Seam(cut)] = &items[..] else {
        panic!("must not flatten a seam")
    };
    assert_eq!(cut.points[0], Vec3::new(-12., -12., 3.5));
    assert_eq!(cut.spec.radial_clear, 0.3);
    assert_eq!(cut.spec.joint, JointKind::KeyedPeg);
    let dto = CutSpecDto::from(cut);
    assert_eq!(dto.stroke_kind.as_deref(), Some("seam"));
    assert_eq!(dto.stroke.unwrap()[0][2], 3.5);
    assert!(dto.closed_contour && !dto.allow_unjointed);
}

#[test]
fn invalid_seams_and_mixed_modes_are_not_silently_downgraded() {
    let patch = CutSpecDto {
        stroke_kind: Some("patch".into()),
        ..seam()
    };
    let ring = CutSpecDto {
        stroke_kind: Some("ring".into()),
        closed_contour: false,
        ..seam()
    };
    assert!(cut_items(vec![seam(), patch.clone()]).is_err());
    for bad in [
        CutSpecDto {
            stroke: None,
            ..seam()
        },
        CutSpecDto {
            closed_contour: false,
            ..seam()
        },
        CutSpecDto {
            joint: "dovetail".into(),
            ..seam()
        },
        CutSpecDto {
            allow_unjointed: true,
            ..seam()
        },
        CutSpecDto {
            axial_clear: -0.5,
            ..seam()
        },
        CutSpecDto {
            normal: [0.; 3],
            ..seam()
        },
        CutSpecDto {
            stroke: Some(vec![[1.; 3]; 3]),
            ..seam()
        },
        CutSpecDto {
            stroke_kind: Some("unknown".into()),
            ..seam()
        },
    ] {
        assert!(cut_items(vec![bad]).is_err());
    }
    let (surface, items) = cut_items(vec![
        patch,
        ring,
        CutSpecDto {
            enabled: false,
            ..seam()
        },
    ])
    .unwrap();
    assert!(!surface);
    assert!(matches!(
        &items[..],
        [MultiCutItem::Contour(_), MultiCutItem::Plane { .. }]
    ));
}

fn tetra(dx: f32) -> Mesh {
    Mesh {
        v: vec![Vec3::new(dx, 0., 0.), Vec3::new(dx + 1., 0., 0.), Vec3::new(dx, 1., 0.), Vec3::new(dx, 0., 1.)],
        t: vec![[0, 2, 1], [0, 1, 3], [1, 2, 3], [0, 3, 2]],
    }
}

/// Torso plus `detached` parts, each paired with one reported joint.
fn surface_result(detached: usize) -> MultiSplitResult {
    let part = |name: String, dx| MultiSplitPart {
        part: PartMesh { name, mesh: tetra(dx) },
        explode_dir: Vec3::Z,
    };
    let mut parts = vec![part("torso".into(), 0.)];
    parts.extend((1..=detached).map(|i| part(format!("limb{i}"), 10. * i as f32)));
    let joint = JointSite { id: 0, center_3d: Vec3::ZERO, radius_mm: 4., depth_mm: 6., wall_mm: 2., kind: JointKind::KeyedPeg };
    let report = SplitReport {
        plane_origin: Vec3::ZERO, plane_normal: Vec3::Z, cap_area_mm2: 1., joints: vec![joint], min_wall_ok: true,
        warnings: vec![], watertight_a: true, watertight_b: true, orig_volume_mm3: 1., vol_a_mm3: 1., vol_b_mm3: 1.,
        clearance_void_mm3: 0., volume_error_pct: 0., min_measured_wall_mm: 2., cap_gap_mm: 0.,
        measured_radial_clear_mm: 0.2, measured_axial_clear_mm: 0.25, interlock_depth_mm: 6.,
    };
    MultiSplitResult {
        assembly_order: (1..=detached).rev().collect(),
        parts,
        reports: vec![report; detached],
        all_watertight: true,
        warnings: vec![],
    }
}

#[test]
fn complete_surface_result_is_published_with_its_id_order_and_source_frame() {
    let (dto, out) = prepare_multi(surface_result(2), true, false, 77).unwrap();
    assert_eq!((dto.result_id, dto.part_count), (77, 3));
    assert_eq!(dto.assembly_order, [2, 1]);
    assert!(out.surface && out.parts.len() == 3 && out.colors.is_none());
    assert_eq!(dto.preview_parts[1].bbox_min[0], 10.);
    assert!(dto.reports.iter().all(|r| r.joints.len() == 1));
}

#[test]
fn unverified_surface_results_are_never_offered_for_export() {
    let bad: [fn(&mut MultiSplitResult); 7] = [
        |r| r.assembly_order.clear(),
        |r| r.assembly_order = vec![1, 1],
        |r| r.assembly_order = vec![0, 1],
        |r| r.assembly_order = vec![1, 2, 3],
        |r| r.reports[0].joints.clear(),
        |r| r.reports[1].min_wall_ok = false,
        |r| r.all_watertight = false,
    ];
    for (i, break_it) in bad.into_iter().enumerate() {
        let mut r = surface_result(2);
        break_it(&mut r);
        assert!(prepare_multi(r, true, false, 5).is_err(), "case {i} was accepted");
    }
    let mut missing_report = surface_result(2);
    missing_report.reports.pop();
    assert!(prepare_multi(missing_report, true, false, 5).is_err());
    // Legacy plane/patch results carry no insertion order and keep their old contract.
    let mut legacy = surface_result(2);
    legacy.assembly_order.clear();
    let (_, out) = prepare_multi(legacy, false, false, 6).unwrap();
    assert!(!out.surface);
}

#[test]
fn export_must_not_overwrite_the_original_file() {
    let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("Cargo.toml");
    assert!(check_destination(Some(&src), &src).is_err());
    assert!(check_destination(Some(&src), &src.with_extension("3mf")).is_ok());
}

#[test]
#[ignore = "Set INVORA_VEGETA_3MF and INVORA_BRIDGE_OUT to a model and a scratch directory"]
fn surface_desktop_roundtrip() {
    let input = PathBuf::from(std::env::var_os("INVORA_VEGETA_3MF").unwrap());
    let dir = PathBuf::from(std::env::var_os("INVORA_BRIDGE_OUT").unwrap());
    let model = load_colored_parts(&input).unwrap();
    let source: Vec<_> = model.parts.into_iter().map(|p| p.part).collect();
    let cuts = suggest_surface_seams(&source)
        .iter()
        .map(CutSpecDto::from)
        .collect::<Vec<_>>();
    assert_eq!(cuts.len(), 5);
    let cuts = serde_json::from_slice(&serde_json::to_vec(&cuts).unwrap()).unwrap();
    let (surface, items) = cut_items(cuts).unwrap();
    let result = split_multi_ex(&source, &items, false, BED).unwrap();
    let original = result
        .parts
        .iter()
        .map(|p| (p.part.name.as_str(), &p.part.mesh))
        .collect::<Vec<_>>();
    write_3mf(&dir.join("unarranged.3mf"), &original).unwrap();
    let (preview, export) = prepare_multi(result, surface, true, 42).unwrap();
    assert!(export.surface && preview.all_watertight);
    assert_eq!(preview.part_count, 6);
    assert_eq!(preview.reports.len(), 5);
    assert_eq!(preview.assembly_order.len(), 5);
    for (idx, p) in preview.preview_parts.iter().enumerate() {
        assert_eq!(p.positions.len(), p.triangle_count * 9);
        assert_eq!(p.part_index, idx);
    }
    assert!(preview.preview_parts[1].bbox_max[2] > 245.0);
    assert!(preview.reports.iter().all(|r| r.joints.len() == 1));
    let path = dir.join("arranged.3mf");
    let parts = export.export_parts(true);
    assert!(matches!(parts, std::borrow::Cow::Borrowed(_)));
    let named: Vec<_> = parts.iter().map(|p| (p.name.as_str(), &p.mesh)).collect();
    write_3mf(&path, &named).unwrap();
    let restored = invora_print_studio::load_parts(&path).unwrap();
    assert_eq!(restored.len(), 6);
    for p in restored {
        let (lo, hi) = p.mesh.bbox().unwrap();
        assert!(p.mesh.is_watertight());
        assert!(lo.min_element() >= -1e-4 && lo.z.abs() < 1e-4 && hi.cmple(Vec3::from(BED)).all());
    }
    let packet = preview_packet(preview, |r| &mut r.preview_parts).unwrap();
    std::fs::write(dir.join("packet.bin"), packet).unwrap();
}
