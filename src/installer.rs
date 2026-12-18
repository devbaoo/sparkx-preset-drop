use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CrealityEnv {
    pub installed: bool,
    pub version_label: String,
    pub ver_dir: Option<PathBuf>,
    pub system_process_dir: Option<PathBuf>,
    pub system_filament_dir: Option<PathBuf>,
    pub user_dirs: Vec<PathBuf>,
    pub preset_version: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InstallReport {
    pub written_json_paths: Vec<PathBuf>,
    pub written_info_paths: Vec<PathBuf>,
}

impl Default for CrealityEnv {
    fn default() -> Self {
        Self {
            installed: false,
            version_label: "7.3".to_string(),
            ver_dir: None,
            system_process_dir: None,
            system_filament_dir: None,
            user_dirs: Vec::new(),
            preset_version: "26.11.25.20".to_string(),
        }
    }
}

/// Discover the installed Creality Print 7.3 environment under `%APPDATA%\Creality\Creality Print\`.
pub fn discover_creality_env() -> CrealityEnv {
    let mut info = CrealityEnv::default();

    let appdata = match env::var_os("APPDATA") {
        Some(v) if !v.is_empty() => PathBuf::from(v),
        _ => return info,
    };

    let base_root = appdata.join("Creality").join("Creality Print");
    if !base_root.exists() {
        return info;
    }

    let mut ver_dirs: Vec<PathBuf> = match fs::read_dir(&base_root) {
        Ok(rd) => rd
            .filter_map(|e| e.ok().map(|e| e.path()))
            .filter(|p| p.is_dir())
            .collect(),
        Err(_) => return info,
    };

    if ver_dirs.is_empty() {
        return info;
    }

    // Prefer 7.3 explicitly if present, otherwise highest version dir lexicographically descending
    ver_dirs.sort_by(|a, b| b.file_name().cmp(&a.file_name()));
    let ver_dir = ver_dirs
        .iter()
        .find(|p| p.file_name().and_then(|n| n.to_str()) == Some("7.3"))
        .cloned()
        .unwrap_or_else(|| ver_dirs[0].clone());

    info.installed = true;
    info.version_label = ver_dir
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("7.3")
        .to_string();
    info.system_process_dir = Some(ver_dir.join("system").join("Creality").join("process"));
    info.system_filament_dir = Some(ver_dir.join("system").join("Creality").join("filament"));

    let user_root = ver_dir.join("user");
    if user_root.exists() {
        if let Ok(rd) = fs::read_dir(&user_root) {
            let mut subs: Vec<PathBuf> = rd
                .filter_map(|e| e.ok().map(|e| e.path()))
                .filter(|p| p.is_dir())
                .collect();
            subs.sort();

            let mut found_version = false;
            for sub in subs {
                let proc_dir = sub.join("process");
                if !found_version && proc_dir.exists() {
                    if let Ok(prd) = fs::read_dir(&proc_dir) {
                        for entry in prd.filter_map(|e| e.ok()) {
                            let path = entry.path();
                            if path.extension().and_then(|e| e.to_str()) == Some("json") {
                                if let Ok(txt) = fs::read_to_string(&path) {
                                    let trimmed = txt.trim_start_matches('\u{feff}');
                                    if let Ok(val) = serde_json::from_str::<Value>(trimmed) {
                                        if let Some(vs) =
                                            val.get("version").and_then(|v| v.as_str())
                                        {
                                            if !vs.is_empty() {
                                                info.preset_version = vs.to_string();
                                                found_version = true;
                                                break;
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
                info.user_dirs.push(sub);
            }
        }
        let has_default = info
            .user_dirs
            .iter()
            .any(|p| p.file_name().and_then(|n| n.to_str()) == Some("default"));
        if !has_default {
            info.user_dirs.push(user_root.join("default"));
        }
    }

    info.ver_dir = Some(ver_dir);
    info
}

/// Resolve the exact Creality Print 7.3 system `inherits` name and `base_id` for a layer height.
/// For `0.12`, strictly prefers `0.12mm Fine @SPARKX i7 0.4 nozzle` over `0.12mm Standard`.
pub fn resolve_inherits(
    layer_height: &str,
    printer: &str,
    nozzle: &str,
    sys_dir: Option<&Path>,
) -> (String, String) {
    let printer_label = format!("{printer} {nozzle} nozzle");
    let candidates = if layer_height == "0.12" {
        vec![
            format!("{layer_height}mm Fine @{printer_label}"),
            format!("{layer_height}mm Standard @{printer_label}"),
            format!("{layer_height}mm Fast @{printer_label}"),
        ]
    } else {
        vec![
            format!("{layer_height}mm Standard @{printer_label}"),
            format!("{layer_height}mm Fine @{printer_label}"),
            format!("{layer_height}mm Fast @{printer_label}"),
        ]
    };

    if let Some(dir) = sys_dir {
        if dir.exists() {
            for cand in &candidates {
                let p = dir.join(format!("{cand}.json"));
                if p.exists() {
                    if let Ok(txt) = fs::read_to_string(&p) {
                        let trimmed = txt.trim_start_matches('\u{feff}');
                        if let Ok(val) = serde_json::from_str::<Value>(trimmed) {
                            let sid = val
                                .get("setting_id")
                                .and_then(|v| v.as_str())
                                .unwrap_or("GP004")
                                .to_string();
                            return (cand.clone(), sid);
                        }
                    }
                    return (cand.clone(), "GP004".to_string());
                }
            }
        }
    }

    let default_name = if layer_height == "0.12" {
        format!("{layer_height}mm Fine @{printer_label}")
    } else {
        format!("{layer_height}mm Standard @{printer_label}")
    };
    (default_name, "GP004".to_string())
}

/// Resolve `base_id` (`setting_id`) for a system filament preset (defaults to `GFSA04`).
pub fn resolve_filament_base_id(inherits_name: &str, sys_filament_dir: Option<&Path>) -> String {
    if let Some(dir) = sys_filament_dir {
        let p = dir.join(format!("{inherits_name}.json"));
        if p.exists() {
            if let Ok(txt) = fs::read_to_string(&p) {
                let trimmed = txt.trim_start_matches('\u{feff}');
                if let Ok(val) = serde_json::from_str::<Value>(trimmed) {
                    if let Some(sid) = val.get("setting_id").and_then(|v| v.as_str()) {
                        if !sid.is_empty() {
                            return sid.to_string();
                        }
                    }
                }
            }
        }
    }
    "GFSA04".to_string()
}

/// Serialize a preset map using 4-space indentation matching Creality Print 7.3 formatting.
pub fn format_preset_json_pretty(preset: &Map<String, Value>) -> Result<String, String> {
    let mut buf = Vec::new();
    let formatter = serde_json::ser::PrettyFormatter::with_indent(b"    ");
    let mut ser = serde_json::Serializer::with_formatter(&mut buf, formatter);
    serde::Serialize::serialize(preset, &mut ser)
        .map_err(|e| format!("Failed to serialize preset JSON: {e}"))?;
    let mut s = String::from_utf8(buf).map_err(|e| format!("UTF-8 serialization error: {e}"))?;
    s.push('\n');
    Ok(s)
}

fn build_info_sidecar(base_id: &str) -> String {
    let ts = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    format!(
        "sync_info = \nuser_id = \nsetting_id = \nbase_id = {base_id}\nupdated_time = {ts}\n"
    )
}

fn sanitize_windows_filename(name: &str) -> String {
    name.chars()
        .map(|c| match c {
            '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*' => '_',
            _ => c,
        })
        .collect()
}

fn install_into_subfolder(
    preset: &Map<String, Value>,
    env: &CrealityEnv,
    subfolder: &str,
    default_base_id: &str,
    overwrite: bool,
) -> Result<InstallReport, String> {
    if !env.installed || env.user_dirs.is_empty() {
        return Err(
            "Creality Print 7.3 user directory was not found under %APPDATA%\\Creality\\Creality Print\\."
                .to_string(),
        );
    }

    let name = preset
        .get("name")
        .and_then(|v| v.as_str())
        .filter(|s| !s.trim().is_empty())
        .ok_or_else(|| "Preset is missing a valid 'name' field.".to_string())?;
    let safe_name = sanitize_windows_filename(name);
    let base_id = preset
        .get("base_id")
        .and_then(|v| v.as_str())
        .filter(|s| !s.is_empty())
        .unwrap_or(default_base_id);

    let json_text = format_preset_json_pretty(preset)?;
    let info_text = build_info_sidecar(base_id);

    let mut planned: Vec<(PathBuf, PathBuf)> = Vec::new();
    for user_dir in &env.user_dirs {
        let target_dir = user_dir.join(subfolder);
        let json_path = target_dir.join(format!("{safe_name}.json"));
        let info_path = target_dir.join(format!("{safe_name}.info"));
        planned.push((json_path, info_path));
    }

    if !overwrite {
        let existing: Vec<String> = planned
            .iter()
            .filter(|(jp, _)| jp.exists())
            .map(|(jp, _)| jp.display().to_string())
            .collect();
        if !existing.is_empty() {
            return Err(format!(
                "Preset file already exists ({}). Enable overwrite or choose a different preset name.",
                existing.join(", ")
            ));
        }
    }

    let mut report = InstallReport {
        written_json_paths: Vec::new(),
        written_info_paths: Vec::new(),
    };

    for (json_path, info_path) in planned {
        if let Some(parent) = json_path.parent() {
            fs::create_dir_all(parent)
                .map_err(|e| format!("Failed to create directory {}: {e}", parent.display()))?;
        }
        fs::write(&json_path, json_text.as_bytes())
            .map_err(|e| format!("Failed to write {}: {e}", json_path.display()))?;
        fs::write(&info_path, info_text.as_bytes())
            .map_err(|e| format!("Failed to write {}: {e}", info_path.display()))?;
        report.written_json_paths.push(json_path);
        report.written_info_paths.push(info_path);
    }

    Ok(report)
}

/// Install a validated Process preset (`.json` + `.info`) into all detected Creality Print 7.3 user `process\` folders.
pub fn install_process_preset(
    preset: &Map<String, Value>,
    env: &CrealityEnv,
    overwrite: bool,
) -> Result<InstallReport, String> {
    install_into_subfolder(preset, env, "process", "GP004", overwrite)
}

/// Install a Companion Easy-Peel Filament preset (`.json` + `.info`) into all detected Creality Print 7.3 user `filament\` folders.
pub fn install_filament_preset(
    preset: &Map<String, Value>,
    env: &CrealityEnv,
    overwrite: bool,
) -> Result<InstallReport, String> {
    install_into_subfolder(preset, env, "filament", "GFSA04", overwrite)
}

/// Export a standalone `.json` preset file to a chosen destination path.
pub fn export_preset_json(
    preset: &Map<String, Value>,
    dest_path: &Path,
    overwrite: bool,
) -> Result<PathBuf, String> {
    if !overwrite && dest_path.exists() {
        return Err(format!(
            "File already exists: {}. Enable overwrite or pick another destination.",
            dest_path.display()
        ));
    }
    let json_text = format_preset_json_pretty(preset)?;
    if let Some(parent) = dest_path.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent)
                .map_err(|e| format!("Failed to create directory {}: {e}", parent.display()))?;
        }
    }
    fs::write(dest_path, json_text.as_bytes())
        .map_err(|e| format!("Failed to write {}: {e}", dest_path.display()))?;
    Ok(dest_path.to_path_buf())
}

/// Export a standalone `.json` preset file directly next to the source `.3mf` file.
pub fn export_next_to_3mf(
    preset: &Map<String, Value>,
    three_mf_path: &Path,
    overwrite: bool,
) -> Result<PathBuf, String> {
    let name = preset
        .get("name")
        .and_then(|v| v.as_str())
        .filter(|s| !s.trim().is_empty())
        .unwrap_or("SPARKX_i7_Preset");
    let safe_name = sanitize_windows_filename(name);
    let parent = three_mf_path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    let dest = parent.join(format!("{safe_name}.json"));
    export_preset_json(preset, &dest, overwrite)
}

/// Open a directory in the OS file manager, or reveal and highlight a file inside its parent folder.
pub fn reveal_in_explorer(path: &Path) -> Result<(), String> {
    if !path.exists() {
        return Err(format!("Path does not exist: {}", path.display()));
    }

    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        let win_path = path.to_string_lossy().replace('/', "\\");
        let mut cmd = std::process::Command::new("explorer.exe");
        if path.is_dir() {
            cmd.arg(&win_path);
        } else {
            cmd.raw_arg(format!("/select,\"{win_path}\""));
        }
        cmd.spawn()
            .map_err(|e| format!("Failed to launch Explorer for {}: {e}", path.display()))?;
        Ok(())
    }

    #[cfg(target_os = "macos")]
    {
        let mut cmd = std::process::Command::new("open");
        if !path.is_dir() {
            cmd.arg("-R");
        }
        cmd.arg(path);
        cmd.spawn()
            .map_err(|e| format!("Failed to reveal {}: {e}", path.display()))?;
        Ok(())
    }

    #[cfg(all(not(target_os = "windows"), not(target_os = "macos")))]
    {
        let target = if path.is_dir() {
            path
        } else {
            path.parent().unwrap_or(path)
        };
        std::process::Command::new("xdg-open")
            .arg(target)
            .spawn()
            .map_err(|e| format!("Failed to open file manager for {}: {e}", target.display()))?;
        Ok(())
    }
}
