use glam::Vec3;
use invora_print_studio::{
    arrange_surface_parts, load_parts, split_multi_ex, suggest_surface_seams,
    surface_seam_from_points, write_3mf, Mesh, MultiCutItem, PartMesh,
};
use std::path::PathBuf;

const BED: [f32; 3] = [260.0, 260.0, 255.0];

// Source-world witness patches: these are not candidate locations for the cutter.
#[test]
#[ignore = "local 3MF: cargo test --test surface_seams -- --ignored --nocapture"]
fn full_limbs_neck_root_and_five_sockets() {
    let path = PathBuf::from(
        std::env::var_os("INVORA_VEGETA_3MF")
            .unwrap_or_else(|| r"C:\Users\Admin\Downloads\Vegeta+Ultra+Ego+Angry.3mf".into()),
    );
    let parts = load_parts(&path).expect("provide the source model via INVORA_VEGETA_3MF");
    assert_eq!(parts[0].mesh.t.len(), 962120);
    let proposals = suggest_surface_seams(&parts);
    for s in &proposals {
        eprintln!(
            "{} {:?} {:?} {:?}",
            s.spec.label,
            s.spec.origin,
            s.spec.normal,
            s.points.iter().fold(
                (Vec3::splat(f32::MAX), Vec3::splat(f32::MIN)),
                |(l, h), &q| (l.min(q), h.max(q))
            )
        );
    }
    let seams: Vec<_> = proposals.into_iter().map(MultiCutItem::Seam).collect();
    assert_eq!(seams.len(), 5);
    let result = split_multi_ex(&parts, &seams, false, BED).unwrap();
    assert_eq!(result.parts.len(), 6);
    assert_eq!(result.reports.len(), 5);
    assert!(result.all_watertight);
    let meshes: Vec<_> = result.parts.iter().map(|p| &p.part.mesh).collect();
    // Check every original skin vertex, not any synthesized cap or peg.
    let key = |v: Vec3| v.to_array().map(f32::to_bits);
    let mut owner = std::collections::HashMap::new();
    for (index, m) in meshes.iter().enumerate() {
        for &p in &m.v {
            owner.insert(key(p), index);
        }
    }
    let mut count = [0usize; 10];
    for &p in &parts[0].mesh.v {
        let part = owner[&key(p)];
        let inside = |a: f32, b: f32| p.z > a && p.z < b;
        if inside(183., 185.) && p.x > 131. && p.x < 134. && p.y > 122. && p.y < 133. {
            count[0] += 1;
            assert_eq!(part, 1, "throat {p:?}");
        }
        if inside(190., 193.) && p.x < 116. && p.y > 123. && p.y < 132. {
            count[1] += 1;
            assert_eq!(part, 1, "nape {p:?}");
        }
        if inside(172., 180.) && p.y < 100. {
            count[2] += 1;
            assert_ne!(part, 1, "shoulder {p:?}");
        }
        if inside(172., 177.) && p.y > 110. && p.y < 117. && p.x > 140. {
            count[3] += 1;
            assert_ne!(part, 1, "chest {p:?}");
        }
        let i = usize::from(p.y > 128.);
        if (p.y < 91. || p.y > 165.) && inside(145., 156.) {
            count[4 + i] += 1;
            assert_eq!(part, 2 + i, "upper arm {p:?}");
        }
        if (p.y < 91. || p.y > 165.) && inside(161., 170.) {
            count[6 + i] += 1;
            assert_eq!(part, 2 + i, "deltoid {p:?}");
        }
        if (p.y - 128.).abs() > 13. && (p.y - 128.).abs() < 29. && inside(85., 95.) {
            count[8 + i] += 1;
            assert_eq!(part, 4 + i, "thigh {p:?}");
        }
    }
    assert!(count.iter().all(|n| *n > 0));
    eprintln!("Skin witnesses: {count:?}");
    assert!(meshes[1].v.iter().any(|v| v.z > 245.));
    for (i, d) in [-1.0, 1.0].into_iter().enumerate() {
        let side = |v: &Vec3| d * (v.y - 128.);
        assert!(
            meshes[2 + i]
                .v
                .iter()
                .any(|v| side(v) > 40. && (101.0..112.0).contains(&v.z)),
            "missing hand"
        );
        assert!(
            meshes[4 + i].v.iter().any(|v| side(v) > 14. && v.z < 5.),
            "missing foot"
        );
    }
    eprintln!("Insertion order: {:?}", result.assembly_order);
    let mut order = result.assembly_order.clone();
    order.sort_unstable();
    assert_eq!(order, [1, 2, 3, 4, 5]);
    for r in &result.reports {
        eprintln!("{r:?}");
        assert_eq!(r.joints.len(), 1);
        assert!(r.volume_error_pct <= 0.5 && r.min_measured_wall_mm >= 1.6 && r.cap_gap_mm < 0.001);
    }
    let mut arranged = result.clone();
    arrange_surface_parts(&mut arranged, BED).unwrap();
    for p in &arranged.parts {
        let (lo, hi) = p.part.mesh.bbox().unwrap();
        assert!(
            lo.z.abs() < 0.0001 && lo.min_element() >= -0.0001 && hi.cmple(Vec3::from(BED)).all()
        );
    }
    if let Some(file) = std::env::var_os("INVORA_SURFACE_OUT") {
        let named: Vec<_> = result
            .parts
            .iter()
            .map(|p| (p.part.name.as_str(), &p.part.mesh))
            .collect();
        write_3mf(&PathBuf::from(&file), &named).unwrap();
        let parts = load_parts(&PathBuf::from(file)).unwrap();
        assert_eq!(parts.len(), 6);
        assert!(parts.iter().all(|p| p.mesh.is_watertight()));
    }
}

fn prism() -> Vec<PartMesh> {
    let mut m = Mesh::default();
    for z in [-16., 16.] {
        for (x, y) in [(-12., -12.), (12., -12.), (12., 12.), (-12., 12.)] {
            m.v.push(Vec3::new(x, y, z));
        }
    }
    m.t.extend([[0, 2, 1], [0, 3, 2], [4, 5, 6], [4, 6, 7]]);
    for a in 0..4 {
        let b = (a + 1) % 4;
        m.t.extend([[a, b, b + 4], [a, b + 4, a + 4]]);
    }
    vec![PartMesh {
        name: "post".into(),
        mesh: m,
    }]
}

#[test]
fn full_resolution_cut_tracks_a_moved_handle_and_refuses_crossings() {
    let source = prism();
    assert!(suggest_surface_seams(&source).is_empty());
    let mut points = [
        Vec3::new(-12., -12., 2.),
        Vec3::new(12., -12., -2.),
        Vec3::new(12., 12., 2.),
        Vec3::new(-12., 12., -2.),
    ];
    let seam = surface_seam_from_points(&source, &points).unwrap();
    for z in [2., 3.5] {
        let mut edited = seam.clone();
        edited.points[0].z = z;
        let output = split_multi_ex(&source, &[MultiCutItem::Seam(edited)], false, BED).unwrap();
        assert_eq!(output.parts.len(), 2);
        for p in &output.parts {
            let m = &p.part.mesh;
            assert!(m.is_watertight());
            assert!(
                m.v.iter()
                    .any(|v| v.distance(Vec3::new(-12., -12., z)) < 0.02),
                "missing displaced handle"
            );
            for q in &points[1..] {
                assert!(m.v.iter().any(|v| v.distance(*q) < 0.02));
            }
        }
    }
    points.swap(1, 2);
    assert!(surface_seam_from_points(&source, &points).is_err());
    assert!(surface_seam_from_points(&source, &points[..3]).is_err());
    let mut bad = seam.clone();
    bad.points[1].x = f32::NAN;
    assert!(split_multi_ex(&source, &[MultiCutItem::Seam(bad)], false, BED).is_err());
    let mut bad = seam;
    bad.spec.min_wall = 20.;
    assert!(split_multi_ex(&source, &[MultiCutItem::Seam(bad)], false, BED).is_err());
}

#[test]
fn nested_loops_must_not_transfer_the_socket_to_another_part() {
    let mut source = prism();
    for v in &mut source[0].mesh.v {
        v.z *= 4.;
    }
    let knots = |z| {
        [
            Vec3::new(-12., -12., z),
            Vec3::new(12., -12., z),
            Vec3::new(12., 12., z),
            Vec3::new(-12., 12., z),
        ]
    };
    let cuts = [35., 10.]
        .map(|z| MultiCutItem::Seam(surface_seam_from_points(&source, &knots(z)).unwrap()));
    assert!(split_multi_ex(&source, &cuts, false, BED)
        .unwrap_err()
        .contains("earlier"));
    let mut several = source.clone();
    several.push(source[0].clone());
    assert!(surface_seam_from_points(&several, &knots(4.)).is_err());
}

#[test]
fn corner_arc_is_not_a_whole_perimeter() {
    let source = prism();
    let knots = [
        Vec3::new(-12., -5., 0.),
        Vec3::new(-12., -12., 0.),
        Vec3::new(-8., -12., 0.),
        Vec3::new(-5., -12., 0.),
    ];
    let cut = surface_seam_from_points(&source, &knots).unwrap();
    assert!(
        split_multi_ex(&source, &[MultiCutItem::Seam(cut)], false, BED)
            .unwrap_err()
            .contains("loop")
    );
}

#[test]
fn manual_raised_arm_uses_the_local_axis_not_world_height() {
    let mut source = prism();
    let q = glam::Quat::from_rotation_x(-1.1);
    for v in &mut source[0].mesh.v {
        *v = q * *v;
    }
    let knots = [
        Vec3::new(-12., -12., 3.),
        Vec3::new(12., -12., 1.),
        Vec3::new(12., 12., 3.),
        Vec3::new(-12., 12., 1.),
    ]
    .map(|p| q * p);
    let s = surface_seam_from_points(&source, &knots).unwrap();
    assert!(s.spec.normal.dot(q * Vec3::Z) > 0.99);
    let r = split_multi_ex(&source, &[MultiCutItem::Seam(s)], true, BED).unwrap();
    assert!(r.all_watertight);
    assert_eq!(r.assembly_order, vec![1]);
    assert_eq!(r.parts.len(), 2);
    let mut too_small = r.clone();
    assert!(arrange_surface_parts(&mut too_small, [12., 12., 12.]).is_err());
    assert_eq!(too_small.parts[0].part.mesh.v, r.parts[0].part.mesh.v);
}
