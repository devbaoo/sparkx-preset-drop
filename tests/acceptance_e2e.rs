use glam::Vec3;
use invora_print_studio::{
    cut_from_stroke, load_colored_parts, load_parts, split, split_by_color, split_multi, split_multi_ex,
    split_parts, suggest_cuts, write_3mf, write_3mf_colored, write_stl_binary, ColorSplitParams, CutSpec,
    JointKind, Mesh, MultiCutItem, PartMesh, SmallPatchPolicy, SplitMode, SplitParams,
};
use serde_json::Value;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};

static SEQ: AtomicU64 = AtomicU64::new(0);

struct TempDir {
    path: PathBuf,
}

impl TempDir {
    fn new(label: &str) -> Self {
        let id = SEQ.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!(
            "invora_acceptance_{label}_{}_{}",
            std::process::id(),
            id
        ));
        std::fs::create_dir_all(&path).expect("create temp dir");
        Self { path }
    }

    fn join(&self, name: &str) -> PathBuf {
        self.path.join(name)
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.path);
    }
}

fn bin() -> &'static str {
    env!("CARGO_BIN_EXE_invora-studio")
}

fn fixture(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures")
        .join(name)
}

fn run_json(args: &[&str]) -> Value {
    let out = Command::new(bin())
        .args(args)
        .output()
        .expect("spawn invora-studio");
    assert!(
        out.status.success(),
        "invora-studio {:?} failed ({}):\nstdout: {}\nstderr: {}",
        args,
        out.status,
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    serde_json::from_slice(&out.stdout).expect("parse JSON stdout")
}

fn make_box(x0: f32, x1: f32, y0: f32, y1: f32, z0: f32, z1: f32) -> Mesh {
    let v = vec![
        Vec3::new(x0, y0, z0),
        Vec3::new(x1, y0, z0),
        Vec3::new(x1, y1, z0),
        Vec3::new(x0, y1, z0),
        Vec3::new(x0, y0, z1),
        Vec3::new(x1, y0, z1),
        Vec3::new(x1, y1, z1),
        Vec3::new(x0, y1, z1),
    ];
    let t = vec![
        [0, 2, 1],
        [0, 3, 2],
        [4, 5, 6],
        [4, 6, 7],
        [0, 1, 5],
        [0, 5, 4],
        [3, 7, 6],
        [3, 6, 2],
        [0, 4, 7],
        [0, 7, 3],
        [1, 2, 6],
        [1, 6, 5],
    ];
    Mesh { v, t }
}

fn write_ascii_stl(path: &Path, m: &Mesh) {
    let mut s = String::from("solid part\n");
    for tri in &m.t {
        s.push_str("facet normal 0 0 0\nouter loop\n");
        for &idx in tri {
            let p = m.v[idx as usize];
            s.push_str(&format!("vertex {} {} {}\n", p.x, p.y, p.z));
        }
        s.push_str("endloop\nendfacet\n");
    }
    s.push_str("endsolid part\n");
    std::fs::write(path, s).expect("write stl");
}

fn write_obj(path: &Path, m: &Mesh) {
    let mut s = String::from("o part\n");
    for p in &m.v {
        s.push_str(&format!("v {} {} {}\n", p.x, p.y, p.z));
    }
    for tri in &m.t {
        s.push_str(&format!("f {} {} {}\n", tri[0] + 1, tri[1] + 1, tri[2] + 1));
    }
    std::fs::write(path, s).expect("write obj");
}

#[test]
fn cli_help_and_version_branding() {
    let help = Command::new(bin()).arg("--help").output().expect("help");
    assert!(help.status.success());
    let help_txt = String::from_utf8_lossy(&help.stdout);
    assert!(help_txt.contains("Invora Print Studio"));
    assert!(help_txt.contains("split "));
    assert!(help_txt.contains("cost "));

    let ver = Command::new(bin()).arg("--version").output().expect("version");
    assert!(ver.status.success());
    let ver_txt = String::from_utf8_lossy(&ver.stdout);
    assert!(ver_txt.contains(concat!("invora-studio ", env!("CARGO_PKG_VERSION"))));
}

#[test]
fn cli_preset_export_and_validate_fixtures() {
    let tmp = TempDir::new("cli_preset");
    let out_json = tmp.join("figurine_preset.json");
    let fig = fixture("figurine_hair.3mf");
    let v = run_json(&[
        "--cli",
        fig.to_str().unwrap(),
        "--material",
        "pla-plus",
        "--out",
        out_json.to_str().unwrap(),
        "--overwrite",
        "--json",
    ]);
    assert_eq!(v["ok"], true);
    assert_eq!(v["analysis"]["classification"]["archetype"], "figurine-trophy");
    assert_eq!(v["validation"]["valid"], true);
    assert_eq!(v["preset"]["seam_slope_inner_walls"], "1");
    assert_eq!(v["preset"]["scarf_joint_speed"], "50%");

    let val = run_json(&["--validate", out_json.to_str().unwrap(), "--json"]);
    assert_eq!(val["valid"], true);

    let comb = fixture("comb_thin.3mf");
    let c = run_json(&["--cli", comb.to_str().unwrap(), "--json"]);
    assert_eq!(c["ok"], true);
    assert_eq!(c["analysis"]["classification"]["archetype"], "comb-thin-teeth");
    assert_eq!(c["preset"]["enable_support"], "0");
    assert_eq!(c["preset"]["ironing_type"], "no ironing");
    assert_eq!(c["validation"]["valid"], true);
}

#[test]
fn cli_cost_evn_tariffs_and_math() {
    let fig = fixture("figurine_hair.3mf");
    let v = run_json(&[
        "cost",
        fig.to_str().unwrap(),
        "--material",
        "pla-plus",
        "--tariff",
        "tier4",
        "--watts",
        "150",
        "--vat",
        "8",
        "--json",
    ]);
    assert_eq!(v["ok"], true);
    let cost = &v["cost"];
    assert_eq!(cost["rate_vnd_per_kwh"], 3456.0);
    assert_eq!(cost["source"], "Estimate");
    let fil_vnd = cost["filament_vnd"].as_f64().unwrap();
    let pwr_vnd = cost["power_vnd"].as_f64().unwrap();
    let tot_vnd = cost["total_vnd"].as_f64().unwrap();
    assert!(fil_vnd > 0.0 && pwr_vnd > 0.0);
    assert!((tot_vnd - (fil_vnd + pwr_vnd)).abs() < 0.05);
    assert!(v["tariff_effective"]
        .as_str()
        .unwrap()
        .contains("2892/QD-BCT"));
}

#[test]
fn cli_split_stl_and_obj_roundtrip() {
    let tmp = TempDir::new("cli_split");
    let prism = make_box(0.0, 32.0, 0.0, 32.0, 0.0, 100.0);

    let stl_path = tmp.join("prism.stl");
    write_ascii_stl(&stl_path, &prism);
    let stl_out = tmp.join("prism_stl_split.3mf");
    let s1 = run_json(&[
        "split",
        stl_path.to_str().unwrap(),
        "--mode",
        "z",
        "--z",
        "50",
        "--joint",
        "keyed",
        "--out",
        stl_out.to_str().unwrap(),
        "--json",
    ]);
    assert_eq!(s1["ok"], true);
    assert_eq!(s1["parts"], 2);
    assert_eq!(s1["reports"][0]["watertight_a"], true);
    assert_eq!(s1["reports"][0]["watertight_b"], true);
    assert_eq!(s1["reports"][0]["min_wall_ok"], true);
    assert!(s1["reports"][0]["cap_gap_mm"].as_f64().unwrap() < 0.01);
    assert!(s1["reports"][0]["volume_error_pct"].as_f64().unwrap() < 0.5);

    let reloaded = load_parts(&stl_out).expect("reload split 3mf");
    assert_eq!(reloaded.len(), 2);
    assert!(reloaded.iter().all(|p| p.mesh.is_watertight()));

    let obj_path = tmp.join("prism.obj");
    write_obj(&obj_path, &prism);
    let obj_out = tmp.join("prism_obj_split.3mf");
    let s2 = run_json(&[
        "split",
        obj_path.to_str().unwrap(),
        "--mode",
        "auto",
        "--joint",
        "dovetail",
        "--out",
        obj_out.to_str().unwrap(),
        "--json",
    ]);
    assert_eq!(s2["ok"], true);
    assert_eq!(s2["reports"][0]["watertight_a"], true);
    assert_eq!(s2["reports"][0]["watertight_b"], true);
}

#[test]
fn library_split_all_joints_watertight_and_interlocked() {
    let block = make_box(0.0, 40.0, 0.0, 40.0, 0.0, 90.0);
    for joint in [JointKind::TaperedPeg, JointKind::KeyedPeg, JointKind::Dovetail] {
        let params = SplitParams {
            mode: SplitMode::ManualPlane {
                origin: Vec3::new(20.0, 20.0, 45.0),
                normal: Vec3::Z,
            },
            joint,
            arrange_plate: false,
            ..Default::default()
        };
        let parts = vec![invora_print_studio::PartMesh {
            name: "block".to_string(),
            mesh: block.clone(),
        }];
        let (out_parts, reports) = split_parts(&parts, &params).expect("split block");
        assert_eq!(out_parts.len(), 2);
        let rep = &reports[0];
        assert!(rep.watertight_a && rep.watertight_b, "{joint:?} not watertight");
        assert!(rep.min_wall_ok, "{joint:?} min_wall failed");
        assert!(rep.interlock_depth_mm > 0.0, "{joint:?} zero interlock");
        assert!(rep.cap_gap_mm < 0.01, "{joint:?} cap_gap {}", rep.cap_gap_mm);
        assert!(rep.volume_error_pct < 0.5, "{joint:?} vol err {}", rep.volume_error_pct);
    }
}

#[test]
fn gui_headless_snapshot_split_view() {
    // The egui snapshot needs a GPU/window, which CI runners do not have.
    if std::env::var_os("CI").is_some() {
        return;
    }
    let tmp = TempDir::new("snapshot");
    let bmp_path = tmp.join("split_view.bmp");
    let fig = fixture("figurine_hair.3mf");
    let out = Command::new(bin())
        .arg(&fig)
        .env("INVORA_SNAPSHOT_BMP", &bmp_path)
        .env("INVORA_SNAPSHOT_TAB", "split")
        .env("INVORA_SNAPSHOT_SPLIT", "1")
        .env("INVORA_SNAPSHOT_WIDTH", "1050")
        .env("INVORA_SNAPSHOT_HEIGHT", "760")
        .output()
        .expect("run snapshot");
    assert!(
        out.status.success(),
        "snapshot exit {:?}: {}",
        out.status,
        String::from_utf8_lossy(&out.stderr)
    );
    let bytes = std::fs::read(&bmp_path).expect("read snapshot bmp");
    assert!(bytes.len() > 100_000, "unexpected small bmp {}", bytes.len());
    assert_eq!(&bytes[0..2], b"BM", "missing BMP magic");
}

fn roundtrip_3mf_watertight(dir: &TempDir, name: &str, parts: &[(&str, &Mesh)]) {
    let out_path = dir.join(name);
    write_3mf(&out_path, parts).expect("write_3mf");
    let reloaded = load_parts(&out_path).expect("load_parts roundtrip");
    assert_eq!(reloaded.len(), parts.len(), "roundtrip part count mismatch");
    for part in &reloaded {
        assert!(
            part.mesh.is_watertight(),
            "reloaded part '{}' is not watertight: {:?}",
            part.name,
            part.mesh.edge_stats()
        );
    }
}

#[test]
fn r2_free_plane_tilted_shifted_split_on_figurine() {
    let tmp = TempDir::new("r2_free_plane");
    let parts = load_parts(&fixture("figurine_hair.3mf")).expect("load figurine_hair.3mf");
    assert_eq!(parts.len(), 1);
    let orig = &parts[0].mesh;
    let (lo, hi) = orig.bbox().expect("figurine bbox");
    let shifted_origin = Vec3::new(
        0.5 * (lo.x + hi.x) + 1.5,
        0.5 * (lo.y + hi.y) - 1.0,
        lo.z + 0.37 * (hi.z - lo.z),
    );
    let oblique_normal = Vec3::new(0.25, -0.15, 1.0).normalize();

    for joint in [JointKind::TaperedPeg, JointKind::KeyedPeg, JointKind::Dovetail] {
        let params = SplitParams {
            mode: SplitMode::ManualPlane {
                origin: shifted_origin,
                normal: oblique_normal,
            },
            joint,
            arrange_plate: false,
            ..Default::default()
        };
        let res = split(orig, &params).expect("tilted free-plane split on figurine_hair");
        let rep = &res.report;
        assert!(
            (rep.plane_normal - oblique_normal).length() < 1e-4,
            "{joint:?}: plane_normal not preserved: {:?}",
            rep.plane_normal
        );
        assert!(
            rep.plane_normal.z < 0.99,
            "{joint:?}: expected non-Z oblique normal"
        );
        assert!(
            rep.watertight_a && rep.watertight_b,
            "{joint:?}: not watertight (a={}, b={})",
            rep.watertight_a,
            rep.watertight_b
        );
        assert!(
            !rep.joints.is_empty() && rep.min_wall_ok && rep.interlock_depth_mm > 0.0,
            "{joint:?}: invalid joint report {rep:?}"
        );
        assert!(
            rep.volume_error_pct <= 0.5,
            "{joint:?}: volume_error_pct={} > 0.5",
            rep.volume_error_pct
        );
        assert!(
            rep.cap_gap_mm < 0.01,
            "{joint:?}: cap_gap_mm={} >= 0.01",
            rep.cap_gap_mm
        );

        let file_name = format!("figurine_tilted_{joint:?}.3mf");
        roundtrip_3mf_watertight(
            &tmp,
            &file_name,
            &[("part_a", &res.part_a), ("part_b", &res.part_b)],
        );
    }
}

#[test]
fn r2_brush_stroke_and_multi_split_on_figurine() {
    let tmp = TempDir::new("r2_brush_stroke");
    let parts = load_parts(&fixture("figurine_hair.3mf")).expect("load figurine_hair.3mf");

    // Paint a ring stroke around the figurine torso stem (x in 12..33, y in 12..33, z = 55)
    let mut ring_pts = Vec::new();
    let mut ring_nrm = Vec::new();
    for i in 0..8 {
        let t = 13.0 + (i as f32 / 7.0) * 19.0;
        ring_pts.push(Vec3::new(t, 12.0, 55.0));
        ring_nrm.push(-Vec3::Y);
    }
    for i in 0..8 {
        let t = 13.0 + (i as f32 / 7.0) * 19.0;
        ring_pts.push(Vec3::new(33.0, t, 55.0));
        ring_nrm.push(Vec3::X);
    }
    for i in 0..8 {
        let t = 32.0 - (i as f32 / 7.0) * 19.0;
        ring_pts.push(Vec3::new(t, 33.0, 55.0));
        ring_nrm.push(Vec3::Y);
    }
    for i in 0..8 {
        let t = 32.0 - (i as f32 / 7.0) * 19.0;
        ring_pts.push(Vec3::new(12.0, t, 55.0));
        ring_nrm.push(-Vec3::X);
    }

    let ring_cut = cut_from_stroke(&parts, &ring_pts, &ring_nrm, Vec3::Y)
        .expect("cut_from_stroke ring on figurine");
    assert!(ring_cut.normal.z.abs() > 0.95, "{:?}", ring_cut.normal);
    assert!(ring_cut.radius_mm.unwrap_or(0.0) >= 10.0);

    // Also simulate a tilted line stroke across the front torso face
    let line_pts: Vec<Vec3> = (0..10)
        .map(|k| {
            let f = k as f32 / 9.0;
            Vec3::new(14.0 + 17.0 * f, 12.0, 52.0 + 6.0 * f)
        })
        .collect();
    let line_nrm = vec![-Vec3::Y; line_pts.len()];
    let line_cut = cut_from_stroke(&parts, &line_pts, &line_nrm, Vec3::Y)
        .expect("cut_from_stroke line on figurine");
    assert!(line_cut.normal.z.abs() > 0.5, "{:?}", line_cut.normal);

    for (cut_name, cut) in [("ring", &ring_cut), ("line", &line_cut)] {
        for arrange_plate in [false, true] {
            let res = split_multi(
                &parts,
                std::slice::from_ref(cut),
                arrange_plate,
                [260.0, 260.0, 255.0],
            )
            .expect("split_multi from brush stroke");
            assert!(
                res.warnings.is_empty(),
                "{cut_name} (arrange={arrange_plate}) unexpected warnings: {:?}",
                res.warnings
            );
            assert!(
                res.all_watertight,
                "{cut_name} (arrange={arrange_plate}) not all_watertight"
            );
            assert_eq!(res.parts.len(), 2, "{cut_name} expected 2 parts");
            assert_eq!(res.reports.len(), 1, "{cut_name} expected 1 report");
            let rep = &res.reports[0];
            assert!(
                !rep.joints.is_empty() && rep.min_wall_ok && rep.interlock_depth_mm > 0.0,
                "{cut_name} invalid joint report: {rep:?}"
            );
            assert!(rep.volume_error_pct <= 0.5);
            assert!(rep.cap_gap_mm < 0.01);

            if arrange_plate {
                for p in &res.parts {
                    let (lo, _) = p.part.mesh.bbox().expect("arranged bbox");
                    assert!(
                        lo.z.abs() < 1e-3,
                        "{cut_name} arranged part '{}' not resting on z=0: {lo:?}",
                        p.part.name
                    );
                }
            }

            let out_refs: Vec<(&str, &Mesh)> = res
                .parts
                .iter()
                .map(|p| (p.part.name.as_str(), &p.part.mesh))
                .collect();
            roundtrip_3mf_watertight(
                &tmp,
                &format!("brush_{cut_name}_plate_{arrange_plate}.3mf"),
                &out_refs,
            );
        }
    }

    // Verify split_multi reports non-empty warnings when a cut misses the mesh
    let miss_cut = CutSpec {
        id: 99,
        label: "missed_cut".into(),
        origin: Vec3::new(0.0, 0.0, 999.0),
        normal: Vec3::Z,
        radius_mm: None,
        joint: JointKind::TaperedPeg,
        radial_clear: 0.20,
        axial_clear: 0.25,
        chamfer: 0.60,
        min_wall: 1.60,
    };
    let miss_res = split_multi(&parts, &[miss_cut], false, [260.0, 260.0, 255.0])
        .expect("split_multi with non-intersecting cut");
    assert!(
        !miss_res.warnings.is_empty(),
        "expected non-empty warnings when cut misses model"
    );
    assert_eq!(miss_res.parts.len(), 1);
    assert!(miss_res.all_watertight);
}

/// Single-manifold watertight T-pose figurine (2 mm voxel surface) for testing local limb brush cuts.
fn make_watertight_figurine() -> PartMesh {
    use std::collections::HashMap;
    let boxes = [
        ([-20.0, -10.0, 60.0], [20.0, 10.0, 110.0]),
        ([-8.0, -8.0, 110.0], [8.0, 8.0, 120.0]),
        ([-12.0, -12.0, 120.0], [12.0, 12.0, 160.0]),
        ([-60.0, -8.0, 92.0], [-20.0, 8.0, 108.0]),
        ([20.0, -8.0, 92.0], [60.0, 8.0, 108.0]),
        ([-16.0, -8.0, 0.0], [-2.0, 8.0, 60.0]),
        ([2.0, -8.0, 0.0], [16.0, 8.0, 60.0]),
    ];
    let solid = |i: [i32; 3]| {
        let c = i.map(|k| 2.0 * k as f32 + 1.0);
        boxes
            .iter()
            .any(|(l, h)| (0..3).all(|a| c[a] > l[a] && c[a] < h[a]))
    };
    let (mut ids, mut m) = (HashMap::new(), Mesh::default());
    let mut vid = |p: [i32; 3], m: &mut Mesh| {
        *ids.entry(p).or_insert_with(|| {
            m.v.push(Vec3::new(p[0] as f32, p[1] as f32, p[2] as f32) * 2.0);
            m.v.len() as u32 - 1
        })
    };
    for x in -31..31 {
        for y in -7..7 {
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
                        base[a] += i32::from(s > 0);
                        let q = [(0, 0), (1, 0), (1, 1), (0, 1)].map(|(du, dv)| {
                            let mut p = base;
                            p[u] += du;
                            p[v] += dv;
                            vid(p, &mut m)
                        });
                        let w = if s > 0 {
                            [[q[0], q[1], q[2]], [q[0], q[2], q[3]]]
                        } else {
                            [[q[0], q[2], q[1]], [q[0], q[3], q[2]]]
                        };
                        m.t.extend(w);
                    }
                }
            }
        }
    }
    assert!(m.is_watertight());
    PartMesh {
        name: "humanoid_figurine".into(),
        mesh: m,
    }
}

#[test]
fn r2_brush_stroke_local_limb_and_tilted_humanoid_roundtrip() {
    let tmp = TempDir::new("r2_humanoid_brush");
    let fig = make_watertight_figurine();
    let parts = [fig];

    // Ring brush stroke around left arm at x = -41 (lateral limb cut)
    let ring_pts: Vec<Vec3> = (0..16)
        .map(|k| {
            let a = (k as f32 / 16.0) * std::f32::consts::TAU;
            Vec3::new(-41.0, 8.0 * a.cos(), 100.0 + 8.0 * a.sin())
        })
        .collect();
    let ring_nrm: Vec<Vec3> = ring_pts
        .iter()
        .map(|p| Vec3::new(0.0, p.y, p.z - 100.0).normalize())
        .collect();
    let arm_cut = cut_from_stroke(&parts, &ring_pts, &ring_nrm, Vec3::Y)
        .expect("cut_from_stroke ring on left arm");
    assert!(arm_cut.normal.x.abs() > 0.95, "{:?}", arm_cut.normal);
    assert!(arm_cut.radius_mm.is_some());

    // Tilted free-plane line stroke across the torso at z ~ 75.3 (clear of legs z<=60 and arms z>=92)
    let torso_pts: Vec<Vec3> = (0..10)
        .map(|k| {
            let f = k as f32 / 9.0;
            Vec3::new(-16.0 + 32.0 * f, -10.0, 72.3 + 5.7 * f)
        })
        .collect();
    let torso_nrm = vec![-Vec3::Y; torso_pts.len()];
    let torso_cut = cut_from_stroke(&parts, &torso_pts, &torso_nrm, Vec3::Y)
        .expect("cut_from_stroke tilted line on torso");

    for arrange_plate in [false, true] {
        let res = split_multi(
            &parts,
            &[arm_cut.clone(), torso_cut.clone()],
            arrange_plate,
            [260.0, 260.0, 255.0],
        )
        .expect("split_multi on humanoid");
        assert!(
            res.warnings.is_empty(),
            "arrange={arrange_plate} warnings: {:?}",
            res.warnings
        );
        assert!(res.all_watertight, "arrange={arrange_plate} not watertight");
        assert_eq!(res.parts.len(), 3);
        assert_eq!(res.reports.len(), 2);
        for rep in &res.reports {
            assert!(
                rep.watertight_a
                    && rep.watertight_b
                    && !rep.joints.is_empty()
                    && rep.min_wall_ok
                    && rep.interlock_depth_mm > 0.0
            );
            assert!(rep.volume_error_pct <= 0.5);
            assert!(rep.cap_gap_mm < 0.01);
        }
        if arrange_plate {
            for p in &res.parts {
                let (lo, _) = p.part.mesh.bbox().expect("arranged bbox");
                assert!(lo.z.abs() < 1e-3, "part not grounded: {lo:?}");
            }
        }
        let out_refs: Vec<(&str, &Mesh)> = res
            .parts
            .iter()
            .map(|p| (p.part.name.as_str(), &p.part.mesh))
            .collect();
        roundtrip_3mf_watertight(
            &tmp,
            &format!("humanoid_brush_plate_{arrange_plate}.3mf"),
            &out_refs,
        );
    }
}

fn sample_download(name: &str) -> Option<PathBuf> {
    let p = Path::new(r"C:\Users\Admin\Downloads").join(name);
    if p.exists() {
        Some(p)
    } else {
        eprintln!("skip: {} not found", p.display());
        None
    }
}

#[test]
fn m4_r1_r2_r4_refinement_acceptance() {
    // 1. Humanoid R1 regression: neck cut within (108..122) and >= 111.0 (above torso step 110.0).
    let fig = make_watertight_figurine();
    let h_cuts = suggest_cuts(std::slice::from_ref(&fig));
    let h_neck = h_cuts
        .iter()
        .find(|c| c.label.contains("Neck") || c.label.contains("Cổ"))
        .expect("humanoid neck cut");
    assert!(
        (108.0..122.0).contains(&h_neck.origin.z),
        "humanoid neck z out of range: {}",
        h_neck.origin.z
    );
    let h_split = split(&fig.mesh, &SplitParams::default()).expect("humanoid auto split");
    assert!(h_split.part_a.is_watertight() && h_split.part_b.is_watertight());
    assert!(
        (108.0..122.0).contains(&h_split.report.plane_origin.z),
        "humanoid auto split z={}",
        h_split.report.plane_origin.z
    );

    // 2. Thin-plate & Comb_Gia_Han regressions.
    let plate = PartMesh {
        name: "thin_plate".into(),
        mesh: make_box(0.0, 100.0, 0.0, 60.0, 0.0, 3.0),
    };
    let (plate_out, plate_reports) =
        split_parts(std::slice::from_ref(&plate), &SplitParams::default()).expect("thin plate Auto");
    assert_eq!(plate_out.len(), 2);
    assert!(plate_out.iter().all(|p| p.mesh.is_watertight()));
    assert!(plate_reports.iter().all(|r| r.joints.is_empty()));
    let manual_err = split(
        &plate.mesh,
        &SplitParams {
            mode: SplitMode::ManualPlane {
                origin: Vec3::new(50.0, 30.0, 1.5),
                normal: Vec3::X,
            },
            ..Default::default()
        },
    )
    .unwrap_err();
    assert!(manual_err.contains("No room"), "{manual_err}");

    if let Some(p) = sample_download("Comb_Gia_Han.3mf") {
        let comb_parts = load_parts(&p).expect("load Comb_Gia_Han.3mf");
        assert_eq!(comb_parts.len(), 4);
        let (out, reports) = split_parts(&comb_parts, &SplitParams::default()).expect("split Comb_Gia_Han.3mf");
        assert!(out.iter().all(|part| part.mesh.is_watertight()));
        assert!(reports.iter().all(|r| r.plane_normal.z.abs() < 0.5));
    }

    // 3. Goku+bust.3mf (R1 + R2): 2 cuts (Neck 85..=88, Pedestal ~27.4), 3 watertight parts with merged logo_0.
    if let Some(p) = sample_download("Goku+bust.3mf") {
        let parts = load_parts(&p).expect("load Goku+bust.3mf");
        let cuts = suggest_cuts(&parts);
        assert_eq!(cuts.len(), 2, "expected 2 cuts on Goku, got {cuts:?}");
        let neck = cuts
            .iter()
            .find(|c| c.label.starts_with("Neck /") || c.label.contains("Cổ"))
            .expect("Goku neck cut");
        assert!((85.0..=88.0).contains(&neck.origin.z), "Goku neck z={}", neck.origin.z);
        let ped = cuts
            .iter()
            .find(|c| c.label.starts_with("Neck/waist") || c.label.starts_with("Pedestal"))
            .expect("Goku pedestal cut");
        assert!((25.0..=30.0).contains(&ped.origin.z), "Goku pedestal z={}", ped.origin.z);

        let items: Vec<MultiCutItem> = cuts
            .iter()
            .map(|c| MultiCutItem::Plane { spec: c.clone(), allow_unjointed: false })
            .collect();
        let multi = split_multi_ex(&parts, &items, true, [260.0, 260.0, 255.0]).expect("Goku 3-part split");
        assert_eq!(multi.parts.len(), 3, "{:?}", multi.parts.iter().map(|p| &p.part.name).collect::<Vec<_>>());
        assert!(multi.all_watertight && multi.parts.iter().all(|p| p.part.mesh.is_watertight()));
        assert!(multi.parts.iter().all(|p| !p.part.name.starts_with("logo_0")));
        let bboxes: Vec<(Vec3, Vec3)> = multi.parts.iter().map(|p| p.part.mesh.bbox().unwrap()).collect();
        assert!(bboxes.iter().all(|(lo, _)| lo.z.abs() < 1e-3), "{bboxes:?}");
        for i in 0..bboxes.len() {
            for j in i + 1..bboxes.len() {
                assert!(
                    bboxes[i].1.x <= bboxes[j].0.x
                        || bboxes[j].1.x <= bboxes[i].0.x
                        || bboxes[i].1.y <= bboxes[j].0.y
                        || bboxes[j].1.y <= bboxes[i].0.y,
                    "XY overlap {i} vs {j}"
                );
            }
        }
        let dirs: Vec<Vec3> = multi.parts.iter().map(|p| p.explode_dir).collect();
        assert!(dirs.contains(&-Vec3::Z) && dirs.contains(&Vec3::ZERO) && dirs.contains(&Vec3::Z), "{dirs:?}");
    }

    // 4. dog+multicolor.3mf (R4): SeparateUnjointed -> 4 watertight parts, >= 1 joint >= 0.55 mm + smooth 3MF/STL roundtrip.
    let tmp = TempDir::new("m4_smooth_export");
    if let Some(p) = sample_download("dog+multicolor.3mf") {
        let model = load_colored_parts(&p).expect("load dog+multicolor.3mf");
        let res = split_by_color(
            &model,
            &ColorSplitParams {
                small_patch_policy: SmallPatchPolicy::SeparateUnjointed,
                arrange_plate: true,
                ..Default::default()
            },
        )
        .expect("split_by_color dog");
        assert_eq!(res.parts.len(), 4, "{:?}", res.warnings);
        assert!(res.all_watertight, "{:?}", res.warnings);
        let joints: Vec<_> = res.reports.iter().flat_map(|r| &r.joints).collect();
        assert!(!joints.is_empty(), "expected >= 1 micro-joint on dog");
        assert!(joints.iter().all(|j| j.radius_mm >= 0.55), "{joints:?}");

        let mut smoothed = res.parts.clone();
        for sp in &mut smoothed {
            sp.part.mesh.smooth_surface(4);
            assert!(sp.part.mesh.is_watertight());
            assert!(sp.part.mesh.bbox().unwrap().0.z.abs() < 1e-3);
        }
        let refs: Vec<(&str, &Mesh, u16, &str)> = smoothed
            .iter()
            .map(|sp| (sp.part.name.as_str(), &sp.part.mesh, sp.color_id, sp.color_hex.as_str()))
            .collect();
        let out_3mf = tmp.join("dog_smooth.3mf");
        write_3mf_colored(&out_3mf, &refs).expect("write_3mf_colored");
        let back_3mf = load_colored_parts(&out_3mf).expect("reload dog_smooth.3mf");
        assert_eq!(back_3mf.parts.len(), 4);
        assert!(back_3mf.parts.iter().all(|rp| rp.part.mesh.is_watertight()));
        assert!(back_3mf.parts.iter().all(|rp| rp.part.mesh.bbox().unwrap().0.z.abs() < 1e-3));

        for (i, sp) in smoothed.iter().enumerate() {
            let out_stl = tmp.join(&format!("dog_smooth_{i}.stl"));
            write_stl_binary(&out_stl, &sp.part.mesh).expect("write_stl_binary");
            let back_stl = Mesh::load(&out_stl).expect("reload stl");
            assert!(back_stl.is_watertight(), "dog STL {i} not watertight");
            assert!(back_stl.bbox().unwrap().0.z.abs() < 1e-3, "dog STL {i} lost bed contact");
        }
    } else {
        // Synthetic fallback verifying smooth_surface(4) + 3MF + STL roundtrip even without Downloads sample.
        let mut m = h_split.part_a.clone();
        let z_before = m.bbox().unwrap().0.z;
        m.smooth_surface(4);
        assert!(m.is_watertight());
        assert!((m.bbox().unwrap().0.z - z_before).abs() < 1e-5);
        let out_3mf = tmp.join("fig_smooth.3mf");
        write_3mf_colored(&out_3mf, &[("part_a", &m, 1, "#D8D3C6")]).expect("write_3mf_colored");
        let back_3mf = load_colored_parts(&out_3mf).expect("reload 3mf");
        assert!(back_3mf.parts[0].part.mesh.is_watertight());
        assert!((back_3mf.parts[0].part.mesh.bbox().unwrap().0.z - z_before).abs() < 1e-3);
        let out_stl = tmp.join("fig_smooth.stl");
        write_stl_binary(&out_stl, &m).expect("write_stl_binary");
        let back_stl = Mesh::load(&out_stl).expect("reload stl");
        assert!(back_stl.is_watertight());
        assert!((back_stl.bbox().unwrap().0.z - z_before).abs() < 1e-3);
    }

    assert!(h_neck.origin.z >= 111.0, "humanoid neck z={} < 111.0", h_neck.origin.z);
    assert!(
        h_split.report.plane_origin.z >= 111.0,
        "humanoid auto split z={} < 111.0",
        h_split.report.plane_origin.z
    );
}
