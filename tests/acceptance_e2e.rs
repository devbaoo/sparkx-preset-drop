use glam::Vec3;
use invora_print_studio::{
    load_parts, split_parts, JointKind, Mesh, SplitMode, SplitParams,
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
    assert!(ver_txt.contains("invora-studio 0.3.0"));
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
