
pub mod analyze;
pub mod cost;
pub mod install;
pub mod preset;
pub mod split;

use super::i18n::Lang;
use invora_print_studio::{
    AnalysisReport, CalibrationStore, CrealityEnv, GeneratedPresetBundle, JointKind, PartMesh,
    PowerSettings, PresetRequest, PriceStore, SlicerBinary, SlicerMetrics, SplitResult, Viewport3D,
};
use std::path::PathBuf;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WorkflowTab {
    Analyze,
    Preset,
    Split,
    Cost,
    Install,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SplitUiMode {
    Auto,
    ManualZ,
    FreePlane,
}

/// What a tab asks the app shell to do; tabs only mutate `StudioState` fields directly.
pub enum TabAction {
    None,
    BrowseFile,
    RegeneratePreset,
    RunSplit,
    ExportSplit3mf,
    OpenSolidCraft,
    RunSlicerCost,
    RecordActuals { actual_g: f64, actual_h: f64 },
    SavePrices,
    InstallProcess,
    InstallFilament,
    ExportPresetNext,
    ExportPresetAs,
    RevealLastOutput,
}

pub struct StudioState {
    pub lang: Lang,
    pub reduced_motion: bool,
    pub active_tab: WorkflowTab,
    pub current_file: Option<PathBuf>,
    pub is_3mf: bool,
    pub analysis: Option<AnalysisReport>,
    pub req: PresetRequest,
    pub preset_name_input: String,
    pub overwrite: bool,
    pub bundle: Option<GeneratedPresetBundle>,
    pub gen_error: Option<String>,
    pub json_filter: String,
    pub env: CrealityEnv,
    pub parts: Vec<PartMesh>,
    pub split_mode: SplitUiMode,
    pub split_free_origin: [f32; 3],
    pub split_free_tilt: [f32; 2],
    pub split_free_flip: bool,
    pub split_z_mm: f32,
    pub split_joint: JointKind,
    pub split_radial_clear: f32,
    pub split_axial_clear: f32,
    pub split_min_wall: f32,
    pub split_arrange_plate: bool,
    pub split_result: Option<SplitResult>,
    pub split_error: Option<String>,
    pub viewport: Viewport3D,
    pub slicer_bin: Option<SlicerBinary>,
    pub slicer_metrics: Option<SlicerMetrics>,
    pub slicer_running: bool,
    pub prices: PriceStore,
    pub calibration: CalibrationStore,
    pub power: PowerSettings,
    pub actual_g_input: String,
    pub actual_h_input: String,
    pub last_output_path: Option<PathBuf>,
}

impl Default for StudioState {
    fn default() -> Self {
        Self {
            lang: Lang::default(),
            reduced_motion: false,
            active_tab: WorkflowTab::Analyze,
            current_file: None,
            is_3mf: false,
            analysis: None,
            req: PresetRequest::default(),
            preset_name_input: String::new(),
            overwrite: false,
            bundle: None,
            gen_error: None,
            json_filter: String::new(),
            env: CrealityEnv::default(),
            parts: Vec::new(),
            split_mode: SplitUiMode::Auto,
            split_free_origin: [0.0; 3],
            split_free_tilt: [0.0; 2],
            split_free_flip: false,
            split_z_mm: 0.0,
            split_joint: JointKind::TaperedPeg,
            split_radial_clear: 0.20,
            split_axial_clear: 0.25,
            split_min_wall: 1.60,
            split_arrange_plate: true,
            split_result: None,
            split_error: None,
            viewport: Viewport3D::default(),
            slicer_bin: None,
            slicer_metrics: None,
            slicer_running: false,
            prices: PriceStore::default(),
            calibration: CalibrationStore::default(),
            power: PowerSettings::default(),
            actual_g_input: String::new(),
            actual_h_input: String::new(),
            last_output_path: None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tabs_render_every_state_without_panic() {
        let ctx = eframe::egui::Context::default();
        let mut st = StudioState::default();
        let run = |st: &mut StudioState| {
            let _ = ctx.run(Default::default(), |ctx| {
                eframe::egui::CentralPanel::default().show(ctx, |ui| {
                    analyze::show(ui, st);
                    preset::show(ui, st);
                    install::show(ui, st);
                    split::show(ui, st);
                    cost::show(ui, st);
                });
            });
        };
        run(&mut st); // empty state
        st.current_file = Some("x.stl".into());
        run(&mut st); // loading / mesh-only without parts
    }
}
