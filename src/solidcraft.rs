use crate::mesh::Mesh;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

#[derive(Debug, Clone)]
pub struct SolidCraftLaunchOutcome {
    pub exe_path: Option<PathBuf>,
    pub exported_3mf: PathBuf,
    pub launched: bool,
    pub revealed_in_explorer: bool,
    pub message: String,
}

/// `INVORA_SOLIDCRAFT`, the default install dir, then `PATH`.
pub fn find_solidcraft() -> Option<PathBuf> {
    let env = std::env::var_os("INVORA_SOLIDCRAFT").map(PathBuf::from);
    let default = PathBuf::from(r"C:\Program Files\SolidCraft\solidcraft.exe");
    let on_path = std::env::var_os("PATH").into_iter().flat_map(|p| std::env::split_paths(&p).collect::<Vec<_>>()).flat_map(|d| [d.join("solidcraft.exe"), d.join("solidcraft")]);
    env.into_iter().chain([default]).chain(on_path).find(|p| p.is_file())
}

/// Writes `dest_3mf`; with `launch_app`, also reveals it in Explorer and starts SolidCraft (its CLI only opens .sc/.step, so no file arg).
pub fn export_and_launch_solidcraft(parts: &[(&str, &Mesh)], dest_3mf: &Path, launch_app: bool) -> Result<SolidCraftLaunchOutcome, String> {
    crate::mesh::write_3mf(dest_3mf, parts)?;
    let exe_path = find_solidcraft();
    let (mut launched, mut revealed_in_explorer) = (false, false);
    if launch_app {
        revealed_in_explorer = crate::installer::reveal_in_explorer(dest_3mf).is_ok();
        if let Some(exe) = &exe_path {
            launched = Command::new(exe).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn().is_ok();
        }
    }
    let mut message = format!("Exported {}. Drag into SolidCraft or use File > Import", dest_3mf.display());
    if launch_app && exe_path.is_none() {
        message.push_str(" (SolidCraft not found; set INVORA_SOLIDCRAFT)");
    }
    Ok(SolidCraftLaunchOutcome { exe_path, exported_3mf: dest_3mf.to_path_buf(), launched, revealed_in_explorer, message })
}

#[cfg(test)]
mod tests {
    use super::*;
    use glam::Vec3;

    #[test]
    fn export_roundtrip_without_launch() {
        let m = Mesh { v: vec![Vec3::ZERO, Vec3::X, Vec3::Y, Vec3::Z], t: vec![[0, 2, 1], [0, 1, 3], [0, 3, 2], [1, 2, 3]] };
        let dest = std::env::temp_dir().join(format!("solidcraft_test_{}.3mf", std::process::id()));
        let out = export_and_launch_solidcraft(&[("tet", &m)], &dest, false).unwrap();
        assert!(!out.launched && !out.revealed_in_explorer && out.message.contains("File > Import"));
        let back = crate::mesh::load_parts(&dest).unwrap();
        let _ = std::fs::remove_file(&dest);
        assert_eq!((back.len(), back[0].mesh.t.len()), (1, 4));
        let _ = find_solidcraft();
    }
}
