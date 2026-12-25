//! Headless slicing via Orca/Bambu/Prusa CLIs to get real filament/time metrics.
//! CrealityPrint.exe is deliberately never invoked: it is GUI-only (no CLI slicing).
use crate::preset::GeneratedPresetBundle;
use serde_json::{json, Value};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SlicerKind {
    OrcaSlicer,
    BambuStudio,
    PrusaSlicer,
}

#[derive(Debug, Clone)]
pub struct SlicerBinary {
    pub kind: SlicerKind,
    pub path: PathBuf,
}

#[derive(Debug, Clone, PartialEq)]
pub struct SlicerMetrics {
    pub filament_g: f64,
    pub filament_mm: Option<f64>,
    pub print_hours: f64,
    pub source_label: String,
}

const KNOWN: [(&str, SlicerKind, &str); 3] = [
    (r"C:\Program Files\OrcaSlicer\orca-slicer.exe", SlicerKind::OrcaSlicer, "orca-slicer"),
    (r"C:\Program Files\Bambu Studio\bambu-studio.exe", SlicerKind::BambuStudio, "bambu-studio"),
    (
        r"C:\Program Files\Prusa3D\PrusaSlicer\prusa-slicer-console.exe",
        SlicerKind::PrusaSlicer,
        "prusa-slicer-console",
    ),
];

fn kind_of(p: &Path) -> SlicerKind {
    let n = p.file_name().and_then(|s| s.to_str()).unwrap_or("").to_ascii_lowercase();
    if n.contains("prusa") {
        SlicerKind::PrusaSlicer
    } else if n.contains("bambu") {
        SlicerKind::BambuStudio
    } else {
        SlicerKind::OrcaSlicer // shortcut: unknown custom names get Orca CLI flags
    }
}

pub fn discover_slicer(custom_path: Option<&Path>) -> Option<SlicerBinary> {
    let env = std::env::var_os("INVORA_SLICER").map(PathBuf::from);
    for p in custom_path.map(Path::to_path_buf).into_iter().chain(env) {
        if p.is_file() {
            return Some(SlicerBinary { kind: kind_of(&p), path: p });
        }
    }
    for (p, kind, _) in KNOWN {
        if Path::new(p).is_file() {
            return Some(SlicerBinary { kind, path: p.into() });
        }
    }
    let dirs: Vec<PathBuf> = std::env::var_os("PATH")
        .map(|v| std::env::split_paths(&v).collect())
        .unwrap_or_default();
    for (_, kind, name) in KNOWN {
        for d in &dirs {
            for f in [name.to_string(), format!("{name}.exe")] {
                let p = d.join(f);
                if p.is_file() {
                    return Some(SlicerBinary { kind, path: p });
                }
            }
        }
    }
    None
}

/// Sum of comma-separated numbers ("12.3, 4.5" -> 16.8).
fn sum_list(v: &str) -> Option<f64> {
    v.split(',').map(|s| s.trim().parse::<f64>().ok()).sum()
}

/// "1d 2h 3m 4s" (any subset) -> hours.
fn parse_duration_hours(v: &str) -> Option<f64> {
    let mut secs = 0.0;
    let mut any = false;
    for tok in v.split_whitespace() {
        let unit = tok.chars().last()?;
        let n: f64 = tok[..tok.len() - unit.len_utf8()].parse().ok()?;
        secs += n * match unit {
            'd' => 86400.0,
            'h' => 3600.0,
            'm' => 60.0,
            's' => 1.0,
            _ => return None,
        };
        any = true;
    }
    any.then_some(secs / 3600.0)
}

pub const LIVE_SLICE_LABEL: &str = "live slicer G-code";

pub fn parse_gcode_footer(text: &str) -> Option<SlicerMetrics> {
    let (mut total_g, mut sum_g, mut mm, mut hours) = (None, None, None, 0.0);
    for line in text.lines() {
        let Some((k, v)) = line.trim().strip_prefix(';').and_then(|l| l.split_once('=')) else {
            continue;
        };
        match k.trim() {
            "total filament used [g]" => total_g = sum_list(v),
            "filament used [g]" => sum_g = sum_list(v),
            "filament used [mm]" => mm = sum_list(v),
            "estimated printing time (normal mode)" => {
                hours = parse_duration_hours(v.trim()).unwrap_or(hours)
            }
            _ => {}
        }
    }
    Some(SlicerMetrics {
        filament_g: total_g.or(sum_g)?,
        filament_mm: mm,
        print_hours: hours,
        source_label: "slicer G-code footer".into(),
    })
}

/// Value of `<metadata key="K" value="V"/>` in slice_info.config.
fn xml_meta(text: &str, key: &str) -> Option<f64> {
    let rest = &text[text.find(&format!("key=\"{key}\""))?..];
    let rest = &rest[rest.find("value=\"")? + 7..];
    rest[..rest.find('"')?].trim().parse().ok()
}

pub fn parse_3mf_slicer_metadata(path: &Path) -> Option<SlicerMetrics> {
    let mut zip = zip::ZipArchive::new(std::fs::File::open(path).ok()?).ok()?;
    let mut read = |name: &str| {
        let mut buf = Vec::new();
        zip.by_name(name).ok()?.read_to_end(&mut buf).ok()?;
        Some(String::from_utf8_lossy(&buf).into_owned())
    };
    if let Some(mut m) = read("Metadata/plate_1.gcode").and_then(|t| parse_gcode_footer(&t)) {
        m.source_label = "3MF embedded G-code".into();
        return Some(m);
    }
    let t = read("Metadata/slice_info.config")?;
    Some(SlicerMetrics {
        filament_g: xml_meta(&t, "weight")?,
        filament_mm: None,
        print_hours: xml_meta(&t, "prediction").unwrap_or(0.0) / 3600.0,
        source_label: "3MF slice_info.config".into(),
    })
}

struct TmpDir(PathBuf);
impl TmpDir {
    fn new() -> Result<Self, String> {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_nanos());
        let p = std::env::temp_dir().join(format!("invora-slice-{}-{nanos}", std::process::id()));
        std::fs::create_dir_all(&p).map_err(|e| format!("temp dir: {e}"))?;
        Ok(Self(p))
    }
}
impl Drop for TmpDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn write_json(p: &Path, v: &Value) -> Result<(), String> {
    std::fs::write(p, serde_json::to_string_pretty(v).map_err(|e| e.to_string())?)
        .map_err(|e| format!("write {}: {e}", p.display()))
}

pub fn slice_with_cli(
    slicer: &SlicerBinary,
    model: &Path,
    bundle: &GeneratedPresetBundle,
    timeout_secs: u64,
) -> Result<SlicerMetrics, String> {
    let tmp = TmpDir::new()?;
    let d = &tmp.0;
    let eff = &bundle.effective;
    let lh = bundle
        .preset
        .get("layer_height")
        .and_then(Value::as_str)
        .unwrap_or(&eff.layer_height_mm)
        .to_string();
    let mut cmd = Command::new(&slicer.path);
    if slicer.kind == SlicerKind::PrusaSlicer {
        let ini = d.join("config.ini");
        let txt = format!(
            "bed_shape = 0x0,260x0,260x260,0x260\nmax_print_height = 255\nnozzle_diameter = 0.4\n\
             layer_height = {lh}\nperimeters = {}\nfill_density = {}%\ngcode_flavor = klipper\n",
            eff.wall_loops, eff.infill_density_pct
        );
        std::fs::write(&ini, txt).map_err(|e| format!("write ini: {e}"))?;
        cmd.args(["--export-gcode", "--load"]).arg(&ini).arg("-o").arg(d.join("out.gcode"));
    } else {
        write_json(
            &d.join("machine.json"),
            &json!({
                "type": "machine", "name": "Invora SPARKX i7", "from": "User", "version": "1.9.0.0",
                "printer_technology": "FFF", "gcode_flavor": "klipper",
                "printable_area": ["0x0", "260x0", "260x260", "0x260"],
                "printable_height": "255", "nozzle_diameter": ["0.4"],
            }),
        )?;
        let mut process = bundle.preset.clone();
        process.remove("inherits"); // Creality parent profiles don't exist in Orca/Bambu
        process.insert("type".into(), "process".into());
        process.insert("from".into(), "User".into());
        process.insert("name".into(), eff.preset_name.clone().into());
        process.insert("layer_height".into(), lh.into());
        write_json(&d.join("process.json"), &Value::Object(process))?;
        write_json(
            &d.join("filament.json"),
            &json!({
                "type": "filament", "name": "Invora filament", "from": "User", "version": "1.9.0.0",
                "filament_type": [eff.material.process_class()],
            }),
        )?;
        cmd.current_dir(d)
            .args(["--slice", "0", "--load-settings", "machine.json;process.json"])
            .args(["--load-filaments", "filament.json"])
            .arg("--outputdir")
            .arg(d)
            .arg("--export-3mf")
            .arg(d.join("out.3mf"));
    }
    cmd.arg(model).stdout(Stdio::null()).stderr(Stdio::piped());
    let mut child = cmd.spawn().map_err(|e| format!("spawn {}: {e}", slicer.path.display()))?;
    let start = Instant::now();
    let status = loop {
        if let Some(s) = child.try_wait().map_err(|e| e.to_string())? {
            break s;
        }
        if start.elapsed() > Duration::from_secs(timeout_secs) {
            let _ = child.kill();
            let _ = child.wait();
            return Err(format!("slicer timed out after {timeout_secs}s"));
        }
        std::thread::sleep(Duration::from_millis(200));
    };
    if !status.success() {
        let mut err = String::new();
        if let Some(mut e) = child.stderr.take() {
            let _ = e.read_to_string(&mut err);
        }
        return Err(format!("slicer exited with {status}: {}", err.trim()));
    }
    let metrics = if slicer.kind == SlicerKind::PrusaSlicer {
        std::fs::read_to_string(d.join("out.gcode")).ok().and_then(|t| parse_gcode_footer(&t))
    } else {
        parse_3mf_slicer_metadata(&d.join("out.3mf"))
    };
    let mut m = metrics.ok_or("slicer finished but no filament/time metrics found in output")?;
    m.source_label = LIVE_SLICE_LABEL.into();
    Ok(m)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    #[test]
    fn orca_footer() {
        let t = "; filament used [mm] = 5000.5\n; filament used [g] = 15.2\n; total filament used [g] = 15.2\n; estimated printing time (normal mode) = 1h 2m 3s\n";
        let m = parse_gcode_footer(t).unwrap();
        assert_eq!((m.filament_g, m.filament_mm), (15.2, Some(5000.5)));
        assert!((m.print_hours - 3723.0 / 3600.0).abs() < 1e-9);
    }

    #[test]
    fn prusa_multi_day_and_multi_extruder() {
        let t = "; filament used [g] = 12.3, 4.5\n; estimated printing time (normal mode) = 1d 2h 3m 4s\n";
        let m = parse_gcode_footer(t).unwrap();
        assert!((m.filament_g - 16.8).abs() < 1e-9);
        assert!((m.print_hours - (86400.0 + 7200.0 + 180.0 + 4.0) / 3600.0).abs() < 1e-9);
        // total wins over per-extruder sum
        let t = "; filament used [g] = 1, 2\n; total filament used [g] = 9\n";
        assert_eq!(parse_gcode_footer(t).unwrap().filament_g, 9.0);
    }

    #[test]
    fn bambu_partial_durations_and_garbage() {
        let m = parse_gcode_footer(";total filament used [g] = 3\n; estimated printing time (normal mode) = 45m 10s\n").unwrap();
        assert!((m.print_hours - 2710.0 / 3600.0).abs() < 1e-9);
        let m = parse_gcode_footer("; total filament used [g] = 3\n; estimated printing time (normal mode) = 2d\n").unwrap();
        assert_eq!(m.print_hours, 48.0);
        assert!(parse_gcode_footer("G1 X0\n; nothing here\n").is_none());
    }

    #[test]
    fn slice_info_config_in_3mf() {
        let p = std::env::temp_dir().join(format!("invora-si-{}.3mf", std::process::id()));
        let mut z = zip::ZipWriter::new(std::fs::File::create(&p).unwrap());
        z.start_file("Metadata/slice_info.config", zip::write::SimpleFileOptions::default()).unwrap();
        z.write_all(br#"<config><plate><metadata key="prediction" value="7200"/><metadata key="weight" value="21.5"/></plate></config>"#).unwrap();
        z.finish().unwrap();
        let m = parse_3mf_slicer_metadata(&p).unwrap();
        let _ = std::fs::remove_file(&p);
        assert_eq!((m.filament_g, m.print_hours), (21.5, 2.0));
    }

    #[test]
    fn missing_3mf_has_no_metrics() {
        assert!(parse_3mf_slicer_metadata(Path::new("does-not-exist.3mf")).is_none());
    }

    #[test]
    fn discover_custom_missing_falls_back() {
        let missing = Path::new("Z:/nope/orca-slicer.exe");
        let found = discover_slicer(Some(missing));
        assert!(found.is_none_or(|b| b.path != missing));
    }

    #[test]
    fn discover_custom_existing_wins_and_kind_from_name() {
        let p = std::env::temp_dir().join(format!("prusa-slicer-console-{}.exe", std::process::id()));
        std::fs::write(&p, b"").unwrap();
        let b = discover_slicer(Some(&p)).unwrap();
        let _ = std::fs::remove_file(&p);
        assert_eq!(b.kind, SlicerKind::PrusaSlicer);
    }
}
