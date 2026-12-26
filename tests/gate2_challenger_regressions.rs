//! Gate 2 challenger regression tests for reproducible scope bugs.

use glam::Vec3;
use invora_print_studio::{
    cut_from_stroke_classified_parts, load_parts, split_contour_cut, suggest_cuts, ContourCut, Mesh,
    PartMesh,
};
use std::path::PathBuf;

fn boxm(lo: Vec3, hi: Vec3) -> Mesh {
    let v = (0..8)
        .map(|i| {
            Vec3::new(
                if i & 1 == 0 { lo.x } else { hi.x },
                if i & 2 == 0 { lo.y } else { hi.y },
                if i & 4 == 0 { lo.z } else { hi.z },
            )
        })
        .collect();
    let t = [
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
    Mesh { v, t: t.to_vec() }
}

/// Regression: `cut_from_stroke_classified_parts` must not misclassify a 7 mm wrist ring as a
/// closed surface patch when normals are all-NaN (or empty).
#[test]
fn wrist_ring_with_all_nan_normals_is_not_classified_as_patch() {
    let col = boxm(Vec3::new(-10.0, -10.0, 0.0), Vec3::new(10.0, 10.0, 100.0));
    let parts = [PartMesh {
        name: "col".into(),
        mesh: col.clone(),
    }];
    let wrist: Vec<Vec3> = (0..60)
        .map(|i| {
            let a = std::f32::consts::TAU * i as f32 / 60.0;
            Vec3::new(7.0 * a.cos(), 7.0 * a.sin(), 50.0 + 0.3 * (2.0 * a).sin())
        })
        .collect();
    let all_nan = vec![Vec3::NAN; wrist.len()];
    let (spec, is_patch) =
        cut_from_stroke_classified_parts(&parts, &wrist, &all_nan, Vec3::X)
            .expect("wrist ring with all-NaN normals should still produce a cut");
    assert!(spec.normal.is_finite(), "normal must be finite: {:?}", spec.normal);
    assert!(
        !is_patch,
        "7 mm wrist ring with all-NaN normals must classify as planar ring, not surface patch (if treated as patch: {:?})",
        split_contour_cut(
            &col,
            &ContourCut {
                spec,
                points: wrist,
                normals: all_nan,
            },
        )
        .err()
    );
}

/// Regression (SPEC.md §6.3): Vegeta's neck-into-torso auto-split cut must remain meaningfully
/// angled (`normal.z < 0.985`, >= ~10 deg) rather than stepping down to <5 deg on a shredded
/// decimated preview proxy.
#[test]
fn vegeta_neck_cut_meets_spec_tilt_angle() {
    let path = PathBuf::from(
        std::env::var("INVORA_VEGETA_3MF")
            .unwrap_or_else(|_| r"C:\Users\Admin\Downloads\Vegeta+Ultra+Ego+Angry.3mf".into()),
    );
    if !path.exists() {
        eprintln!("skip: {} not found", path.display());
        return;
    }
    let parts = load_parts(&path).expect("load vegeta 3mf");
    let cuts = suggest_cuts(&parts);
    let neck = cuts
        .iter()
        .find(|c| c.label.contains("Neck"))
        .expect("neck cut");
    let n = neck.normal.normalize();
    let tilt_deg = n.z.clamp(-1.0, 1.0).acos().to_degrees();
    assert!(
        n.z < 0.985,
        "SPEC.md §6.3 requires angled Vegeta neck cut with normal.z < 0.985 (>= 9.9 deg), got {n:?} ({tilt_deg:.2} deg)"
    );
}
