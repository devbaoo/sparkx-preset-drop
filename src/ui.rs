use eframe::egui::{
    self, Align, Align2, Color32, FontData, FontDefinitions, FontFamily, FontId, Frame, IconData,
    Id, Layout, Margin, Order, Pos2, Rect, Response, RichText, Rounding, ScrollArea, Sense, Shape,
    Stroke, TextStyle, Ui, Vec2,
};
use serde_json::{Map, Value};
use sparkx_preset_drop::{
    analyze_3mf, discover_creality_env, export_next_to_3mf, export_preset_json,
    generate_companion_filament_preset, generate_process_preset, install_filament_preset,
    install_process_preset, reveal_in_explorer, sanitize_preset_name_from_path, AnalysisReport,
    Archetype, CrealityEnv, GeneratedPresetBundle, LayerHeightChoice, Material, OrientationMode,
    PresetRequest, SupportInterfaceMaterial, SupportModeOverride,
};
use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver};
use std::sync::Arc;
use std::thread;

// ============================================================================
// Precision Obsidian Design System
// ============================================================================
const BG_CANVAS: Color32 = Color32::from_rgb(11, 13, 18); // #0B0D12
const BG_PANEL: Color32 = Color32::from_rgb(14, 17, 24); // #0E1118
const BG_CARD: Color32 = Color32::from_rgb(18, 22, 32); // #121620
const BG_INTERACTIVE: Color32 = Color32::from_rgb(24, 30, 43); // #181E2B
const BG_HOVER: Color32 = Color32::from_rgb(33, 41, 59); // #21293B
const BG_SELECTED: Color32 = Color32::from_rgb(23, 37, 59); // #17253B
const BG_TRACK: Color32 = Color32::from_rgb(13, 16, 23); // #0D1017

const BORDER_HAIRLINE: Color32 = Color32::from_rgb(31, 38, 54); // #1F2636
const BORDER_STRONG: Color32 = Color32::from_rgb(44, 54, 76); // #2C364C

const TEXT_PRIMARY: Color32 = Color32::from_rgb(241, 245, 249); // #F1F5F9
const TEXT_SECONDARY: Color32 = Color32::from_rgb(148, 163, 184); // #94A3B8
const TEXT_MUTED: Color32 = Color32::from_rgb(100, 116, 139); // #64748B

const ACCENT_CYAN: Color32 = Color32::from_rgb(56, 189, 248); // #38BDF8
const ACCENT_EMERALD: Color32 = Color32::from_rgb(16, 185, 129); // #10B981
const ACCENT_EMERALD_HOVER: Color32 = Color32::from_rgb(5, 150, 105); // #059669
const ACCENT_EMERALD_TEXT: Color32 = Color32::from_rgb(52, 211, 153); // #34D399
const ACCENT_VIOLET: Color32 = Color32::from_rgb(167, 139, 250); // #A78BFA
const ACCENT_AMBER: Color32 = Color32::from_rgb(245, 158, 11); // #F59E0B
const ACCENT_GOLD: Color32 = Color32::from_rgb(251, 191, 36); // #FBBF24
const ACCENT_ROSE: Color32 = Color32::from_rgb(251, 113, 133); // #FB7185

const SPARKX_BED_X: f64 = 260.0;
const SPARKX_BED_Y: f64 = 260.0;
const SPARKX_BED_Z: f64 = 255.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum MainTab {
    Overview,
    Checklist,
    Json,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum FeedbackKind {
    Success,
    Error,
}

#[derive(Debug, Clone)]
struct FeedbackToast {
    kind: FeedbackKind,
    title: String,
    details: String,
}

struct AnalysisJobResult {
    job_id: u64,
    path: PathBuf,
    result: Result<AnalysisReport, String>,
}

pub struct SparkxPresetApp {
    env: CrealityEnv,
    req: PresetRequest,
    preset_name_input: String,
    overwrite: bool,
    show_advanced: bool,
    show_reasons: bool,
    active_tab: MainTab,
    json_filter: String,

    current_file: Option<PathBuf>,
    analysis: Option<AnalysisReport>,
    bundle: Option<GeneratedPresetBundle>,
    gen_error: Option<String>,

    is_analyzing: bool,
    analyzing_file: Option<PathBuf>,
    job_counter: u64,
    rx: Option<Receiver<AnalysisJobResult>>,

    feedback: Option<FeedbackToast>,
    last_output_path: Option<PathBuf>,
    initial_file_pending: Option<PathBuf>,
    snapshot_out: Option<PathBuf>,
    snapshot_wait_for_load: bool,
    snapshot_ready_frames: u32,
    snapshot_requested: bool,
}

impl SparkxPresetApp {
    pub fn new(cc: &eframe::CreationContext<'_>, initial_file: Option<PathBuf>) -> Self {
        install_studio_fonts(&cc.egui_ctx);
        apply_obsidian_theme(&cc.egui_ctx);

        let env = discover_creality_env();
        let req = PresetRequest::default();
        let snapshot_out = std::env::var_os("SPARKX_SNAPSHOT_BMP").map(PathBuf::from);
        let snapshot_wait_for_load = initial_file.is_some();

        Self {
            env,
            req,
            preset_name_input: String::new(),
            overwrite: false,
            show_advanced: false,
            show_reasons: false,
            active_tab: MainTab::Overview,
            json_filter: String::new(),
            current_file: None,
            analysis: None,
            bundle: None,
            gen_error: None,
            is_analyzing: false,
            analyzing_file: None,
            job_counter: 0,
            rx: None,
            feedback: None,
            last_output_path: None,
            initial_file_pending: initial_file,
            snapshot_out,
            snapshot_wait_for_load,
            snapshot_ready_frames: 0,
            snapshot_requested: false,
        }
    }

    fn start_analysis(&mut self, path: PathBuf, ctx: &egui::Context) {
        let ext_ok = path
            .extension()
            .and_then(|e| e.to_str())
            .map(|s| s.eq_ignore_ascii_case("3mf"))
            .unwrap_or(false);
        if !ext_ok {
            self.feedback = Some(FeedbackToast {
                kind: FeedbackKind::Error,
                title: "Định dạng file không hỗ trợ".to_string(),
                details: format!("Vui lòng chọn hoặc kéo thả file .3mf ({}).", path.display()),
            });
            return;
        }

        if !path.exists() {
            self.feedback = Some(FeedbackToast {
                kind: FeedbackKind::Error,
                title: "Không tìm thấy file".to_string(),
                details: format!("Đường dẫn không tồn tại: {}", path.display()),
            });
            return;
        }

        self.job_counter = self.job_counter.wrapping_add(1);
        let job_id = self.job_counter;
        let mat_class = self.req.material.process_class().to_string();
        let hint_arch = self.req.archetype_override;
        let path_for_thread = path.clone();
        let ctx_clone = ctx.clone();

        let (tx, rx) = mpsc::channel();
        self.rx = Some(rx);
        self.is_analyzing = true;
        self.analyzing_file = Some(path);
        self.feedback = None;
        self.last_output_path = None;

        thread::spawn(move || {
            let res = analyze_3mf(&path_for_thread, &mat_class, 0.4, hint_arch);
            let _ = tx.send(AnalysisJobResult {
                job_id,
                path: path_for_thread,
                result: res,
            });
            ctx_clone.request_repaint();
        });
    }

    fn poll_analysis(&mut self) {
        let msg = match &self.rx {
            Some(rx) => match rx.try_recv() {
                Ok(m) => Some(m),
                Err(mpsc::TryRecvError::Empty) => None,
                Err(mpsc::TryRecvError::Disconnected) => {
                    self.is_analyzing = false;
                    self.rx = None;
                    None
                }
            },
            None => None,
        };

        if let Some(done) = msg {
            if done.job_id != self.job_counter {
                return;
            }
            self.is_analyzing = false;
            self.analyzing_file = None;
            self.rx = None;

            match done.result {
                Ok(report) => {
                    let auto_name = sanitize_preset_name_from_path(&done.path);
                    self.preset_name_input = auto_name.clone();
                    self.req.preset_name = Some(auto_name);
                    self.current_file = Some(done.path);
                    self.analysis = Some(report);
                    self.active_tab = MainTab::Overview;
                    self.regenerate_preset();
                }
                Err(err) => {
                    self.feedback = Some(FeedbackToast {
                        kind: FeedbackKind::Error,
                        title: "Lỗi phân tích file .3mf".to_string(),
                        details: err,
                    });
                }
            }
        }
    }

    fn regenerate_preset(&mut self) {
        let trimmed = self.preset_name_input.trim();
        self.req.preset_name = if trimmed.is_empty() {
            self.current_file
                .as_deref()
                .map(sanitize_preset_name_from_path)
        } else {
            Some(trimmed.to_string())
        };

        match generate_process_preset(&self.req, self.analysis.as_ref(), &self.env) {
            Ok(b) => {
                self.bundle = Some(b);
                self.gen_error = None;
            }
            Err(e) => {
                self.gen_error = Some(e);
            }
        }
    }

    fn select_material(&mut self, mat: Material) -> bool {
        if self.req.material == mat {
            return false;
        }
        self.req.material = mat;
        let mc = mat.process_class();
        if (self.req.support_interface_material == SupportInterfaceMaterial::PlaForPetg
            && mc.starts_with("PLA"))
            || (self.req.support_interface_material == SupportInterfaceMaterial::PetgForPla
                && mc == "PETG")
        {
            self.req.support_interface_material = SupportInterfaceMaterial::Same;
        }
        true
    }

    fn open_file_dialog(&mut self, ctx: &egui::Context) {
        if let Some(path) = rfd::FileDialog::new()
            .set_title("Chọn file mô hình .3mf cho SPARKX i7")
            .add_filter("3MF Models", &["3mf"])
            .pick_file()
        {
            self.start_analysis(path, ctx);
        }
    }

    fn handle_install_process(&mut self) {
        let Some(bundle) = &self.bundle else {
            return;
        };
        if !bundle.validation.valid {
            self.feedback = Some(FeedbackToast {
                kind: FeedbackKind::Error,
                title: "Preset chưa vượt qua Schema 7.3".to_string(),
                details: bundle.validation.errors.join("\n"),
            });
            return;
        }
        match install_process_preset(&bundle.preset, &self.env, self.overwrite) {
            Ok(rep) => {
                self.last_output_path = rep.written_json_paths.first().cloned();
                let count = rep.written_json_paths.len();
                let paths = rep
                    .written_json_paths
                    .iter()
                    .map(|p| p.display().to_string())
                    .collect::<Vec<_>>()
                    .join("\n");
                self.feedback = Some(FeedbackToast {
                    kind: FeedbackKind::Success,
                    title: format!("Đã cài vào Creality Print {} ({count} hồ sơ)", self.env.version_label),
                    details: format!(
                        "{paths}\nMở lại Creality Print {} để nạp preset mới.",
                        self.env.version_label
                    ),
                });
            }
            Err(e) => {
                self.feedback = Some(FeedbackToast {
                    kind: FeedbackKind::Error,
                    title: "Cài Process Preset thất bại".to_string(),
                    details: e,
                });
            }
        }
    }

    fn handle_install_filament(&mut self) {
        let fp = generate_companion_filament_preset(
            self.req.material,
            &self.req.printer,
            &self.req.nozzle,
            &self.env,
        );
        match install_filament_preset(&fp.preset, &self.env, self.overwrite) {
            Ok(rep) => {
                self.last_output_path = rep.written_json_paths.first().cloned();
                let paths = rep
                    .written_json_paths
                    .iter()
                    .map(|p| p.display().to_string())
                    .collect::<Vec<_>>()
                    .join("\n");
                self.feedback = Some(FeedbackToast {
                    kind: FeedbackKind::Success,
                    title: format!("Đã cài Filament Easy-Peel ({})", self.req.material.display_name()),
                    details: format!(
                        "{}\n{paths}\nChọn filament này ở tab Filament để quạt Support Interface đạt 100%.",
                        fp.name
                    ),
                });
            }
            Err(e) => {
                self.feedback = Some(FeedbackToast {
                    kind: FeedbackKind::Error,
                    title: "Cài Filament Easy-Peel thất bại".to_string(),
                    details: e,
                });
            }
        }
    }

    fn handle_export_next(&mut self) {
        let (Some(bundle), Some(src_path)) = (&self.bundle, &self.current_file) else {
            return;
        };
        match export_next_to_3mf(&bundle.preset, src_path, self.overwrite) {
            Ok(dest) => {
                self.last_output_path = Some(dest.clone());
                self.feedback = Some(FeedbackToast {
                    kind: FeedbackKind::Success,
                    title: "Đã xuất .json cạnh file .3mf".to_string(),
                    details: dest.display().to_string(),
                });
            }
            Err(e) => {
                self.feedback = Some(FeedbackToast {
                    kind: FeedbackKind::Error,
                    title: "Xuất file .json thất bại".to_string(),
                    details: e,
                });
            }
        }
    }

    fn handle_save_as(&mut self) {
        let Some(bundle) = &self.bundle else {
            return;
        };
        let default_name = format!(
            "{}.json",
            sanitize_filename_preview(&bundle.effective.preset_name)
        );
        let mut dialog = rfd::FileDialog::new()
            .set_title("Lưu Creality Print 7.3 Process Preset (.json)")
            .set_file_name(&default_name)
            .add_filter("Creality Preset JSON", &["json"]);
        if let Some(dir) = self.current_file.as_deref().and_then(|p| p.parent()) {
            dialog = dialog.set_directory(dir);
        }
        if let Some(dest) = dialog.save_file() {
            match export_preset_json(&bundle.preset, &dest, true) {
                Ok(written) => {
                    self.last_output_path = Some(written.clone());
                    self.feedback = Some(FeedbackToast {
                        kind: FeedbackKind::Success,
                        title: "Đã lưu Preset JSON thành công".to_string(),
                        details: written.display().to_string(),
                    });
                }
                Err(e) => {
                    self.feedback = Some(FeedbackToast {
                        kind: FeedbackKind::Error,
                        title: "Lưu file thất bại".to_string(),
                        details: e,
                    });
                }
            }
        }
    }

    fn count_active_advanced_overrides(&self) -> usize {
        let mut n = 0;
        if self.req.archetype_override.is_some() {
            n += 1;
        }
        if self.req.orientation_mode != OrientationMode::Auto {
            n += 1;
        }
        if self.req.support_mode != SupportModeOverride::Auto {
            n += 1;
        }
        if self.req.support_interface_material != SupportInterfaceMaterial::Same {
            n += 1;
        }
        if self.req.batch_qty > 1 {
            n += 1;
        }
        n
    }

    // ========================================================================
    // Slim Top Header Bar (54px)
    // ========================================================================
    fn render_top_bar(&mut self, ctx: &egui::Context, loaded: bool) {
        egui::TopBottomPanel::top("studio_top_bar")
            .exact_height(54.0)
            .frame(
                Frame::none()
                    .fill(BG_PANEL)
                    .inner_margin(Margin::symmetric(18.0, 0.0)),
            )
            .show(ctx, |ui| {
                // Bottom 1px hairline separator
                let rect = ui.max_rect();
                ui.painter().line_segment(
                    [
                        Pos2::new(rect.min.x - 18.0, rect.max.y - 0.5),
                        Pos2::new(rect.max.x + 18.0, rect.max.y - 0.5),
                    ],
                    Stroke::new(1.0_f32, BORDER_HAIRLINE),
                );

                ui.horizontal_centered(|ui| {
                    ui.spacing_mut().item_spacing = Vec2::new(10.0, 0.0);

                    // Brand emblem + title
                    let (emblem_rect, _) =
                        ui.allocate_exact_size(Vec2::splat(28.0), Sense::hover());
                    paint_brand_emblem_small(ui.painter(), emblem_rect);

                    ui.label(semibold("SPARKX i7 Preset Drop", 15.0, TEXT_PRIMARY));

                    if loaded {
                        // Subtle vertical divider
                        let (sep_rect, _) =
                            ui.allocate_exact_size(Vec2::new(1.0, 20.0), Sense::hover());
                        ui.painter().line_segment(
                            [sep_rect.center_top(), sep_rect.center_bottom()],
                            Stroke::new(1.0_f32, BORDER_HAIRLINE),
                        );

                        // Loaded file pill
                        if let Some(path) = self.current_file.clone() {
                            let fname = path
                                .file_name()
                                .and_then(|s| s.to_str())
                                .unwrap_or("model.3mf");
                            let display_name = truncate_middle(fname, 34);
                            Frame::none()
                                .fill(BG_INTERACTIVE)
                                .stroke(Stroke::new(1.0_f32, BORDER_HAIRLINE))
                                .rounding(Rounding::same(8.0))
                                .inner_margin(Margin::symmetric(10.0, 5.0))
                                .show(ui, |ui| {
                                    ui.horizontal(|ui| {
                                        ui.spacing_mut().item_spacing.x = 6.0;
                                        let (ic_rect, _) = ui
                                            .allocate_exact_size(Vec2::splat(13.0), Sense::hover());
                                        paint_cube_wire_icon(ui.painter(), ic_rect, ACCENT_CYAN);
                                        ui.label(regular(&display_name, 12.5, TEXT_PRIMARY));
                                    });
                                })
                                .response
                                .on_hover_text(path.display().to_string());
                        }

                        if studio_secondary_button(
                            ui,
                            "Đổi file...",
                            None,
                            !self.is_analyzing,
                            Vec2::new(0.0, 28.0),
                        )
                        .clicked()
                        {
                            self.open_file_dialog(ctx);
                        }
                    } else {
                        status_pill(
                            ui,
                            &format!("v{}", env!("CARGO_PKG_VERSION")),
                            None,
                            BG_INTERACTIVE,
                            BORDER_HAIRLINE,
                            TEXT_SECONDARY,
                        );
                    }

                    // Right-aligned status pills
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.spacing_mut().item_spacing.x = 8.0;

                        // Creality Print environment pill
                        if self.env.installed {
                            let label = format!("Creality Print {}", self.env.version_label);
                            let tip = format!(
                                "Đã kết nối Creality Print {} ({} hồ sơ người dùng)\nThư mục cài đặt: {}\nThư mục người dùng:\n{}",
                                self.env.version_label,
                                self.env.user_dirs.len(),
                                self.env
                                    .ver_dir
                                    .as_ref()
                                    .map(|p| p.display().to_string())
                                    .unwrap_or_default(),
                                self.env
                                    .user_dirs
                                    .iter()
                                    .map(|p| p.display().to_string())
                                    .collect::<Vec<_>>()
                                    .join("\n")
                            );
                            status_pill(
                                ui,
                                &label,
                                Some(ACCENT_EMERALD_TEXT),
                                Color32::from_rgb(13, 35, 29),
                                Color32::from_rgb(22, 74, 58),
                                ACCENT_EMERALD_TEXT,
                            )
                            .on_hover_text(tip);
                        } else {
                            status_pill(
                                ui,
                                "Chế độ độc lập",
                                Some(ACCENT_AMBER),
                                Color32::from_rgb(41, 29, 13),
                                Color32::from_rgb(92, 62, 20),
                                ACCENT_AMBER,
                            )
                            .on_hover_text(
                                "Chưa phát hiện %APPDATA%\\Creality\\Creality Print\\. Bạn vẫn có thể xuất file .json độc lập.",
                            );
                        }

                        // Schema 7.3 badge (when loaded)
                        if loaded {
                            if let Some(bundle) = &self.bundle {
                                if bundle.validation.valid {
                                    status_pill(
                                        ui,
                                        "Schema 7.3 PASS",
                                        Some(ACCENT_CYAN),
                                        Color32::from_rgb(14, 33, 49),
                                        Color32::from_rgb(26, 76, 108),
                                        ACCENT_CYAN,
                                    )
                                    .on_hover_text(format!(
                                        "Đã kiểm định hợp lệ {} khóa theo Schema Creality Print 7.3",
                                        bundle.preset.len()
                                    ));
                                } else {
                                    status_pill(
                                        ui,
                                        &format!("Schema FAIL ({})", bundle.validation.errors.len()),
                                        Some(ACCENT_ROSE),
                                        Color32::from_rgb(48, 17, 25),
                                        Color32::from_rgb(112, 34, 50),
                                        ACCENT_ROSE,
                                    );
                                }
                            }
                        }
                    });
                });
            });
    }

    // ========================================================================
    // State A — Empty / Welcome Hero (Zero Clutter)
    // ========================================================================
    fn render_empty_hero(&mut self, ui: &mut Ui, ctx: &egui::Context) {
        let avail = ui.available_size();
        let card_w = (avail.x - 48.0).clamp(520.0, 668.0);
        let est_card_h = 472.0;
        let top_pad = ((avail.y - est_card_h) * 0.42).max(20.0);

        ScrollArea::vertical()
            .id_salt("empty_hero_scroll")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.vertical_centered(|ui| {
                    ui.add_space(top_pad);

                    // Studio dashed hero card
                    let card_resp = Frame::none()
                        .fill(BG_CARD)
                        .rounding(Rounding::same(16.0))
                        .inner_margin(Margin::symmetric(34.0, 30.0))
                        .show(ui, |ui| {
                            ui.set_width(card_w - 68.0);

                            ui.vertical_centered(|ui| {
                                // Custom-painted isometric 3D cube & build-plate emblem
                                let (hero_rect, _) =
                                    ui.allocate_exact_size(Vec2::splat(88.0), Sense::hover());
                                paint_hero_isometric_emblem(ui.painter(), hero_rect);

                                ui.add_space(14.0);
                                ui.label(semibold("Kéo thả file .3mf vào đây", 23.0, TEXT_PRIMARY));
                                ui.add_space(6.0);
                                ui.label(regular(
                                    "Phân tích hình học 3D tức thì & xuất Preset chuẩn Creality Print 7.3 cho SPARKX i7",
                                    13.5,
                                    TEXT_SECONDARY,
                                ));

                                ui.add_space(20.0);
                                if studio_primary_button(
                                    ui,
                                    "Chọn file .3mf...",
                                    true,
                                    Vec2::new(224.0, 42.0),
                                )
                                .clicked()
                                {
                                    self.open_file_dialog(ctx);
                                }

                                ui.add_space(24.0);
                                horizontal_hairline(ui, card_w - 68.0);
                                ui.add_space(18.0);

                                // Compact default Material selector
                                ui.label(micro_label_text("VẬT LIỆU MẶC ĐỊNH"));
                                ui.add_space(8.0);
                                let mats = Material::ALL;
                                let gap = 8.0;
                                let inner_w = card_w - 68.0;
                                let chip_w = (inner_w - gap * (mats.len() as f32 - 1.0))
                                    / mats.len() as f32;
                                ui.horizontal(|ui| {
                                    ui.spacing_mut().item_spacing.x = gap;
                                    for mat in mats {
                                        if material_swatch_chip(
                                            ui,
                                            mat,
                                            self.req.material == mat,
                                            Vec2::new(chip_w, 34.0),
                                        ) {
                                            self.select_material(mat);
                                        }
                                    }
                                });

                                ui.add_space(14.0);

                                // Compact default Layer Height segmented bar
                                ui.label(micro_label_text("ĐỘ CAO LỚP"));
                                ui.add_space(8.0);
                                let lh_items = [
                                    (LayerHeightChoice::Auto, "Auto"),
                                    (LayerHeightChoice::Lh008, "0.08"),
                                    (LayerHeightChoice::Lh012, "0.12"),
                                    (LayerHeightChoice::Lh016, "0.16"),
                                    (LayerHeightChoice::Lh020, "0.20"),
                                ];
                                if let Some(next_lh) = segmented_pill_bar(
                                    ui,
                                    "hero_lh_seg",
                                    &lh_items,
                                    self.req.layer_height,
                                    (inner_w * 0.72).min(420.0),
                                    32.0,
                                ) {
                                    self.req.layer_height = next_lh;
                                }

                                ui.add_space(22.0);

                                // 3 clean feature pills (exact measured centering)
                                let feat_pills = [
                                    ("#1 Bề mặt siêu mịn", ACCENT_CYAN),
                                    ("#2 Support dễ bẻ", ACCENT_VIOLET),
                                    ("#3 Tiết kiệm nhựa", ACCENT_EMERALD_TEXT),
                                ];
                                let pill_gap = 10.0;
                                let total_pills_w: f32 = feat_pills
                                    .iter()
                                    .map(|(txt, _)| measure_status_pill_width(ui, txt, true))
                                    .sum::<f32>()
                                    + pill_gap * (feat_pills.len() as f32 - 1.0);
                                ui.allocate_ui_with_layout(
                                    Vec2::new(inner_w, 26.0),
                                    Layout::left_to_right(Align::Center),
                                    |ui| {
                                        let pad_left = ((inner_w - total_pills_w) * 0.5).max(0.0);
                                        ui.add_space(pad_left);
                                        ui.spacing_mut().item_spacing.x = pill_gap;
                                        for (txt, col) in feat_pills {
                                            status_pill(
                                                ui,
                                                txt,
                                                Some(col),
                                                BG_TRACK,
                                                BORDER_HAIRLINE,
                                                TEXT_SECONDARY,
                                            );
                                        }
                                    },
                                );
                            });
                        })
                        .response;

                    // Paint subtle dashed rounded border around the hero card
                    paint_dashed_rounded_rect(
                        ui.painter(),
                        card_resp.rect,
                        16.0,
                        Stroke::new(1.5_f32, Color32::from_rgba_unmultiplied(56, 189, 248, 110)),
                        9.0,
                        6.0,
                    );

                    ui.add_space(14.0);
                    ui.label(regular(
                        "Mẹo: Kéo file .3mf thả trực tiếp lên cửa sổ hoặc lên biểu tượng sparkx-preset-drop.exe",
                        11.5,
                        TEXT_MUTED,
                    ));

                    if let Some(fb) = &self.feedback {
                        ui.add_space(12.0);
                        ui.allocate_ui(Vec2::new(card_w, 0.0), |ui| {
                            render_toast_banner(ui, fb);
                        });
                    }
                    ui.add_space(20.0);
                });
            });
    }

    // ========================================================================
    // Analyzing State
    // ========================================================================
    fn render_analyzing_state(&self, ui: &mut Ui) {
        let avail = ui.available_size();
        let top_pad = ((avail.y - 200.0) * 0.42).max(40.0);

        ui.vertical_centered(|ui| {
            ui.add_space(top_pad);
            Frame::none()
                .fill(BG_CARD)
                .stroke(Stroke::new(1.0_f32, BORDER_HAIRLINE))
                .rounding(Rounding::same(14.0))
                .inner_margin(Margin::symmetric(40.0, 32.0))
                .show(ui, |ui| {
                    ui.set_max_width(460.0);
                    ui.vertical_centered(|ui| {
                        ui.add(egui::Spinner::new().size(34.0).color(ACCENT_CYAN));
                        ui.add_space(14.0);
                        ui.label(semibold("Đang phân tích hình học .3mf...", 17.0, TEXT_PRIMARY));
                        if let Some(p) = &self.analyzing_file {
                            let name = p
                                .file_name()
                                .and_then(|s| s.to_str())
                                .unwrap_or("model.3mf");
                            ui.add_space(4.0);
                            ui.label(semibold(name, 13.0, ACCENT_CYAN));
                        }
                        ui.add_space(6.0);
                        ui.label(regular(
                            "Đang đọc lưới tam giác, lọc mặt ghép đa thân, đo overhang & ước tính CFS...",
                            12.0,
                            TEXT_SECONDARY,
                        ));
                    });
                });
        });
    }

    // ========================================================================
    // Sticky Bottom Action Footer (60px)
    // ========================================================================
    fn render_bottom_footer(&mut self, ctx: &egui::Context) {
        let Some(bundle) = self.bundle.clone() else {
            return;
        };

        egui::TopBottomPanel::bottom("studio_bottom_footer")
            .exact_height(60.0)
            .frame(
                Frame::none()
                    .fill(BG_PANEL)
                    .inner_margin(Margin::symmetric(18.0, 0.0)),
            )
            .show(ctx, |ui| {
                // Top 1px hairline border
                let rect = ui.max_rect();
                ui.painter().line_segment(
                    [
                        Pos2::new(rect.min.x - 18.0, rect.min.y + 0.5),
                        Pos2::new(rect.max.x + 18.0, rect.min.y + 0.5),
                    ],
                    Stroke::new(1.0_f32, BORDER_HAIRLINE),
                );

                ui.horizontal_centered(|ui| {
                    ui.spacing_mut().item_spacing.x = 10.0;

                    // Left: live status toast + Open Folder button, or subtle inherits info
                    if let Some(fb) = self.feedback.clone() {
                        let (dot_col, bg_col, brd_col, txt_col) = match fb.kind {
                            FeedbackKind::Success => (
                                ACCENT_EMERALD_TEXT,
                                Color32::from_rgb(13, 35, 29),
                                Color32::from_rgb(24, 78, 60),
                                ACCENT_EMERALD_TEXT,
                            ),
                            FeedbackKind::Error => (
                                ACCENT_ROSE,
                                Color32::from_rgb(48, 17, 25),
                                Color32::from_rgb(112, 34, 50),
                                ACCENT_ROSE,
                            ),
                        };
                        Frame::none()
                            .fill(bg_col)
                            .stroke(Stroke::new(1.0_f32, brd_col))
                            .rounding(Rounding::same(8.0))
                            .inner_margin(Margin::symmetric(10.0, 6.0))
                            .show(ui, |ui| {
                                ui.horizontal(|ui| {
                                    ui.spacing_mut().item_spacing.x = 7.0;
                                    let (d_rect, _) =
                                        ui.allocate_exact_size(Vec2::splat(8.0), Sense::hover());
                                    ui.painter().circle_filled(d_rect.center(), 3.5, dot_col);
                                    ui.label(semibold(&truncate_end(&fb.title, 48), 12.5, txt_col));
                                });
                            })
                            .response
                            .on_hover_text(&fb.details);

                        if let Some(out_path) = self.last_output_path.clone() {
                            if studio_secondary_button(
                                ui,
                                "Mở thư mục",
                                None,
                                true,
                                Vec2::new(0.0, 32.0),
                            )
                            .on_hover_text(format!("Mở trong File Explorer:\n{}", out_path.display()))
                            .clicked()
                            {
                                if let Err(e) = reveal_in_explorer(&out_path) {
                                    self.feedback = Some(FeedbackToast {
                                        kind: FeedbackKind::Error,
                                        title: "Không thể mở File Explorer".to_string(),
                                        details: e,
                                    });
                                }
                            }
                        }
                    } else {
                        ui.label(regular(
                            &format!(
                                "Kế thừa: {}  ·  {} khóa JSON",
                                bundle.effective.inherits,
                                bundle.preset.len()
                            ),
                            12.0,
                            TEXT_MUTED,
                        ));
                    }

                    // Right: Primary & Secondary action CTAs
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.spacing_mut().item_spacing.x = 10.0;

                        let can_install = self.env.installed && bundle.validation.valid;
                        let install_resp = studio_primary_button(
                            ui,
                            &format!("Cài vào Creality Print {}", self.env.version_label),
                            can_install,
                            Vec2::new(204.0, 36.0),
                        )
                        .on_disabled_hover_text(if !self.env.installed {
                            "Chưa phát hiện Creality Print 7.3 trên máy này."
                        } else {
                            "Preset chưa đạt Creality Print 7.3 Schema Validation."
                        });
                        if install_resp.clicked() {
                            self.handle_install_process();
                        }

                        let can_export_next =
                            self.current_file.is_some() && bundle.validation.valid;
                        if studio_secondary_button(
                            ui,
                            "Xuất cạnh .3mf",
                            Some(ACCENT_CYAN),
                            can_export_next,
                            Vec2::new(124.0, 36.0),
                        )
                        .clicked()
                        {
                            self.handle_export_next();
                        }

                        if studio_secondary_button(
                            ui,
                            "Lưu .json...",
                            None,
                            bundle.validation.valid,
                            Vec2::new(102.0, 36.0),
                        )
                        .clicked()
                        {
                            self.handle_save_as();
                        }
                    });
                });
            });
    }

    // ========================================================================
    // Left Configuration Rail (296px)
    // ========================================================================
    fn render_left_rail(&mut self, ctx: &egui::Context) {
        let mut changed = false;

        egui::SidePanel::left("studio_left_rail")
            .exact_width(296.0)
            .resizable(false)
            .frame(
                Frame::none()
                    .fill(BG_PANEL)
                    .inner_margin(Margin::symmetric(16.0, 14.0)),
            )
            .show(ctx, |ui| {
                // Right 1px hairline border
                let panel_rect = ui.max_rect();
                ui.painter().line_segment(
                    [
                        Pos2::new(panel_rect.max.x + 15.5, panel_rect.min.y - 14.0),
                        Pos2::new(panel_rect.max.x + 15.5, panel_rect.max.y + 14.0),
                    ],
                    Stroke::new(1.0_f32, BORDER_HAIRLINE),
                );

                let inner_w = ui.available_width();

                ScrollArea::vertical()
                    .id_salt("left_rail_scroll")
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        ui.spacing_mut().item_spacing = Vec2::new(0.0, 14.0);

                        // ── Section 1: Preset Name ─────────────────────────
                        ui.vertical(|ui| {
                            ui.spacing_mut().item_spacing.y = 6.0;
                            ui.label(micro_label_text("TÊN PRESET"));
                            let edit = egui::TextEdit::singleline(&mut self.preset_name_input)
                                .desired_width(inner_w)
                                .margin(Margin::symmetric(10.0, 8.0))
                                .hint_text("Tự động từ tên file .3mf")
                                .font(FontId::new(13.0, FontFamily::Proportional));
                            if ui.add(edit).changed() {
                                changed = true;
                            }
                        });

                        // ── Section 2: Material (2x3 Swatch Chip Grid) ────
                        ui.vertical(|ui| {
                            ui.spacing_mut().item_spacing.y = 7.0;
                            ui.label(micro_label_text("VẬT LIỆU"));
                            let gap = 8.0;
                            let col_w = (inner_w - gap) * 0.5;
                            let rows = [
                                [Material::EnderPla, Material::Pla],
                                [Material::PlaMatte, Material::PlaSilk],
                                [Material::Petg, Material::Tpu],
                            ];
                            for row in rows {
                                ui.horizontal(|ui| {
                                    ui.spacing_mut().item_spacing.x = gap;
                                    for mat in row {
                                        if material_swatch_chip(
                                            ui,
                                            mat,
                                            self.req.material == mat,
                                            Vec2::new(col_w, 34.0),
                                        ) && self.select_material(mat)
                                        {
                                            changed = true;
                                        }
                                    }
                                });
                            }
                        });

                        // ── Section 3: Layer Height Segmented Bar ─────────
                        ui.vertical(|ui| {
                            ui.spacing_mut().item_spacing.y = 7.0;
                            ui.horizontal(|ui| {
                                ui.label(micro_label_text("ĐỘ CAO LỚP"));
                                if let Some(b) = &self.bundle {
                                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                        ui.label(regular(
                                            &format!("{} mm", b.effective.layer_height_mm),
                                            11.0,
                                            ACCENT_CYAN,
                                        ));
                                    });
                                }
                            });
                            let lh_items = [
                                (LayerHeightChoice::Auto, "Auto"),
                                (LayerHeightChoice::Lh008, "0.08"),
                                (LayerHeightChoice::Lh012, "0.12"),
                                (LayerHeightChoice::Lh016, "0.16"),
                                (LayerHeightChoice::Lh020, "0.20"),
                            ];
                            if let Some(next_lh) = segmented_pill_bar(
                                ui,
                                "rail_lh_seg",
                                &lh_items,
                                self.req.layer_height,
                                inner_w,
                                32.0,
                            ) {
                                self.req.layer_height = next_lh;
                                changed = true;
                            }
                        });

                        // ── Section 4: Quick Toggles ──────────────────────
                        ui.vertical(|ui| {
                            ui.spacing_mut().item_spacing.y = 6.0;
                            ui.label(micro_label_text("TÙY CHỌN NHANH"));
                            if toggle_switch_row(
                                ui,
                                "toggle_light_colors",
                                "Màu sáng (chống lem)",
                                Some("Tắt flush_into_infill bảo vệ tường trắng/pastel"),
                                &mut self.req.light_colors,
                                ACCENT_CYAN,
                            ) {
                                changed = true;
                            }
                            toggle_switch_row(
                                ui,
                                "toggle_overwrite",
                                "Ghi đè file cũ",
                                Some("Cho phép ghi đè nếu tên preset đã tồn tại"),
                                &mut self.overwrite,
                                ACCENT_EMERALD,
                            );
                        });

                        // ── Section 5: Collapsible Advanced Inspector ─────
                        ui.vertical(|ui| {
                            ui.spacing_mut().item_spacing.y = 8.0;
                            let adv_count = self.count_active_advanced_overrides();
                            let header_resp = collapsible_header_row(
                                ui,
                                "Tùy chỉnh nâng cao",
                                adv_count,
                                self.show_advanced,
                                inner_w,
                            );
                            if header_resp.clicked() {
                                self.show_advanced = !self.show_advanced;
                            }

                            if self.show_advanced {
                                Frame::none()
                                    .fill(BG_CARD)
                                    .stroke(Stroke::new(1.0_f32, BORDER_HAIRLINE))
                                    .rounding(Rounding::same(10.0))
                                    .inner_margin(Margin::same(12.0))
                                    .show(ui, |ui| {
                                        let ctrl_w = inner_w - 24.0;
                                        ui.set_width(ctrl_w);
                                        ui.spacing_mut().item_spacing.y = 10.0;

                                        // Archetype
                                        ui.vertical(|ui| {
                                            ui.spacing_mut().item_spacing.y = 4.0;
                                            ui.label(regular("Phân loại mẫu", 11.5, TEXT_SECONDARY));
                                            let arch_txt = match self.req.archetype_override {
                                                None => "Auto (từ .3mf)",
                                                Some(a) => a.display_name(),
                                            };
                                            egui::ComboBox::from_id_salt("rail_archetype")
                                                .width(ctrl_w)
                                                .selected_text(arch_txt)
                                                .show_ui(ui, |ui| {
                                                    if ui
                                                        .selectable_value(
                                                            &mut self.req.archetype_override,
                                                            None,
                                                            "Auto (từ .3mf)",
                                                        )
                                                        .changed()
                                                    {
                                                        changed = true;
                                                    }
                                                    for a in Archetype::ALL {
                                                        if ui
                                                            .selectable_value(
                                                                &mut self.req.archetype_override,
                                                                Some(a),
                                                                a.display_name(),
                                                            )
                                                            .changed()
                                                        {
                                                            changed = true;
                                                        }
                                                    }
                                                });
                                        });

                                        // Orientation
                                        ui.vertical(|ui| {
                                            ui.spacing_mut().item_spacing.y = 4.0;
                                            ui.label(regular("Hướng đặt mẫu", 11.5, TEXT_SECONDARY));
                                            let orient_txt = match self.req.orientation_mode {
                                                OrientationMode::Auto => "Auto",
                                                OrientationMode::FaceDown => "Face-Down (Úp mặt)",
                                                OrientationMode::FaceUp => "Face-Up (Ngửa mặt)",
                                            };
                                            egui::ComboBox::from_id_salt("rail_orient")
                                                .width(ctrl_w)
                                                .selected_text(orient_txt)
                                                .show_ui(ui, |ui| {
                                                    for o in OrientationMode::ALL {
                                                        if ui
                                                            .selectable_value(
                                                                &mut self.req.orientation_mode,
                                                                o,
                                                                o.label(),
                                                            )
                                                            .changed()
                                                        {
                                                            changed = true;
                                                        }
                                                    }
                                                });
                                        });

                                        // Support style
                                        ui.vertical(|ui| {
                                            ui.spacing_mut().item_spacing.y = 4.0;
                                            ui.label(regular("Kiểu Support", 11.5, TEXT_SECONDARY));
                                            let sup_txt = match self.req.support_mode {
                                                SupportModeOverride::Auto => "Auto (từ .3mf)",
                                                SupportModeOverride::Off => "Tắt (Support-Free)",
                                                SupportModeOverride::TreeOrganic => "Tree Organic",
                                                SupportModeOverride::TreeSlim => "Tree Slim",
                                                SupportModeOverride::TreeHybrid => "Tree Hybrid",
                                                SupportModeOverride::NormalSnug => "Normal Snug",
                                            };
                                            egui::ComboBox::from_id_salt("rail_support")
                                                .width(ctrl_w)
                                                .selected_text(sup_txt)
                                                .show_ui(ui, |ui| {
                                                    for s in SupportModeOverride::ALL {
                                                        if ui
                                                            .selectable_value(
                                                                &mut self.req.support_mode,
                                                                s,
                                                                s.label(),
                                                            )
                                                            .changed()
                                                        {
                                                            changed = true;
                                                        }
                                                    }
                                                });
                                        });

                                        // CFS Interface
                                        ui.vertical(|ui| {
                                            ui.spacing_mut().item_spacing.y = 4.0;
                                            ui.label(regular("CFS Interface", 11.5, TEXT_SECONDARY));
                                            let iface_items = [
                                                (SupportInterfaceMaterial::Same, "Same"),
                                                (SupportInterfaceMaterial::PetgForPla, "PETG→PLA"),
                                                (SupportInterfaceMaterial::PlaForPetg, "PLA→PETG"),
                                            ];
                                            if let Some(next_iface) = segmented_pill_bar(
                                                ui,
                                                "rail_cfs_iface",
                                                &iface_items,
                                                self.req.support_interface_material,
                                                ctrl_w,
                                                28.0,
                                            ) {
                                                self.req.support_interface_material = next_iface;
                                                changed = true;
                                            }
                                        });

                                        if self.req.support_interface_material
                                            != SupportInterfaceMaterial::Same
                                        {
                                            let mut slot = self
                                                .req
                                                .support_interface_filament_slot
                                                .unwrap_or(2)
                                                as u32;
                                            ui.horizontal(|ui| {
                                                ui.label(regular("Khe CFS", 12.0, TEXT_SECONDARY));
                                                ui.with_layout(
                                                    Layout::right_to_left(Align::Center),
                                                    |ui| {
                                                        if stepper_control(
                                                            ui,
                                                            "cfs_slot_stepper",
                                                            &mut slot,
                                                            1,
                                                            16,
                                                        ) {
                                                            self.req
                                                                .support_interface_filament_slot =
                                                                Some(slot as u8);
                                                            changed = true;
                                                        }
                                                    },
                                                );
                                            });
                                        }

                                        // Batch Quantity stepper
                                        ui.horizontal(|ui| {
                                            ui.label(regular(
                                                "Số lượng / bàn",
                                                12.0,
                                                TEXT_SECONDARY,
                                            ));
                                            ui.with_layout(
                                                Layout::right_to_left(Align::Center),
                                                |ui| {
                                                    if stepper_control(
                                                        ui,
                                                        "batch_qty_stepper",
                                                        &mut self.req.batch_qty,
                                                        1,
                                                        64,
                                                    ) {
                                                        changed = true;
                                                    }
                                                },
                                            );
                                        });
                                    });
                            }
                        });

                        // ── Bottom Utility Card: Easy-Peel Filament ───────
                        let fp_preview = generate_companion_filament_preset(
                            self.req.material,
                            &self.req.printer,
                            &self.req.nozzle,
                            &self.env,
                        );
                        Frame::none()
                            .fill(BG_CARD)
                            .stroke(Stroke::new(1.0_f32, Color32::from_rgb(24, 62, 50)))
                            .rounding(Rounding::same(12.0))
                            .inner_margin(Margin::same(12.0))
                            .show(ui, |ui| {
                                ui.set_width(inner_w - 24.0);
                                ui.spacing_mut().item_spacing.y = 6.0;
                                ui.horizontal(|ui| {
                                    let (d, _) =
                                        ui.allocate_exact_size(Vec2::splat(8.0), Sense::hover());
                                    ui.painter()
                                        .circle_filled(d.center(), 3.5, ACCENT_EMERALD_TEXT);
                                    ui.add_space(5.0);
                                    ui.label(micro_label_text("FILAMENT ĐI KÈM"));
                                });
                                ui.label(semibold(
                                    &format!("{} Easy-Peel", self.req.material.display_name()),
                                    13.0,
                                    TEXT_PRIMARY,
                                ));
                                ui.label(regular(
                                    "Quạt Support Interface 100% · Chống dính support trên Textured PEI",
                                    11.5,
                                    TEXT_SECONDARY,
                                ));
                                ui.add_space(2.0);
                                let resp = studio_secondary_button(
                                    ui,
                                    "Cài Filament Easy-Peel",
                                    Some(ACCENT_EMERALD_TEXT),
                                    self.env.installed,
                                    Vec2::new(inner_w - 24.0, 32.0),
                                )
                                .on_hover_text(format!("Cài vào Creality Print: {}", fp_preview.name))
                                .on_disabled_hover_text(
                                    "Chưa phát hiện Creality Print 7.3 để cài Filament preset.",
                                );
                                if resp.clicked() {
                                    self.handle_install_filament();
                                }
                            });
                    });
            });

        if changed && self.analysis.is_some() {
            self.regenerate_preset();
        }
    }

    // ========================================================================
    // Main Workspace Canvas (Right Side)
    // ========================================================================
    fn render_main_canvas(&mut self, ui: &mut Ui, ctx: &egui::Context) {
        if let Some(err) = &self.gen_error {
            let fb = FeedbackToast {
                kind: FeedbackKind::Error,
                title: "Cấu hình Preset chưa hợp lệ".to_string(),
                details: err.clone(),
            };
            render_toast_banner(ui, &fb);
            ui.add_space(10.0);
        }

        let (Some(analysis), Some(bundle)) = (self.analysis.clone(), self.bundle.clone()) else {
            return;
        };

        // ── Top 4-Card KPI Row ────────────────────────────────────────────
        render_kpi_row(ui, &analysis, &bundle);
        ui.add_space(10.0);

        // ── Segmented Main View Tabs ──────────────────────────────────────
        let checklist_count = count_checklist_items(&bundle);
        let tab_checklist_label = if checklist_count > 0 {
            format!("Checklist Filament ({checklist_count})")
        } else {
            "Checklist Filament".to_string()
        };
        let tab_json_label = format!("JSON Preset ({})", bundle.preset.len());

        let tabs = [
            (MainTab::Overview, "Tổng quan & Tối ưu"),
            (MainTab::Checklist, tab_checklist_label.as_str()),
            (MainTab::Json, tab_json_label.as_str()),
        ];

        ui.horizontal(|ui| {
            let tab_w = ui.available_width().min(540.0);
            if let Some(next_tab) =
                segmented_pill_bar(ui, "main_view_tabs", &tabs, self.active_tab, tab_w, 34.0)
            {
                self.active_tab = next_tab;
            }
        });

        ui.add_space(8.0);

        // ── Tab Content Area ──────────────────────────────────────────────
        match self.active_tab {
            MainTab::Overview => {
                ScrollArea::vertical()
                    .id_salt("overview_tab_scroll")
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        self.render_tab_overview(ui, &analysis, &bundle);
                    });
            }
            MainTab::Checklist => {
                ScrollArea::vertical()
                    .id_salt("checklist_tab_scroll")
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        self.render_tab_checklist(ui, &bundle);
                    });
            }
            MainTab::Json => {
                self.render_tab_json(ui, ctx, &bundle);
            }
        }
    }

    // ── Tab 1: Overview & Engineering Optimization ────────────────────────
    fn render_tab_overview(
        &mut self,
        ui: &mut Ui,
        analysis: &AnalysisReport,
        bundle: &GeneratedPresetBundle,
    ) {
        let p = &bundle.preset;
        let eff = &bundle.effective;
        let avail_w = ui.available_width();

        // 3 Engineering Pillar Cards side-by-side (strictly bounded vertical columns)
        let col_gap = 12.0;
        let card_w = ((avail_w - col_gap * 2.0) / 3.0).floor().max(200.0);

        // Pillar 1 data: Surface Quality
        let outer_spd = format!("{} mm/s", preset_str(p, "outer_wall_speed"));
        let outer_acc = format!("{} mm/s²", preset_str(p, "outer_wall_acceleration"));
        let ov_speeds = format!(
            "{} / {} / {} mm/s",
            preset_str(p, "overhang_1_4_speed"),
            preset_str(p, "overhang_2_4_speed"),
            preset_str(p, "overhang_3_4_speed")
        );
        let wall_seq = format!("{} · {}W", eff.wall_sequence, eff.wall_loops);
        let finish_str = format!(
            "{} · {}",
            if eff.iron_flat_top {
                "Ironing Bật"
            } else {
                "Ironing Tắt"
            },
            if eff.enable_scarf {
                "Scarf Bật"
            } else {
                "Scarf Tắt"
            }
        );

        // Pillar 2 data: Easy-Breakaway Supports
        let sup_on = preset_str(p, "enable_support") == "1";
        let sup_style = if sup_on {
            pretty_support_mode(&eff.support_mode)
        } else {
            "Tắt (Support-Free)".to_string()
        };
        let top_z = if sup_on {
            format!("{} mm", preset_str(p, "support_top_z_distance"))
        } else {
            "—".to_string()
        };
        let iface_sp = if sup_on {
            format!("{} mm", preset_str(p, "support_interface_spacing"))
        } else {
            "—".to_string()
        };
        let sup_lw = if sup_on {
            format!("{} mm", preset_str(p, "support_line_width"))
        } else {
            "—".to_string()
        };
        let sup_core = if sup_on {
            let base = preset_str(p, "support_base_pattern");
            let tw = preset_str(p, "tree_support_wall_count");
            let wall_tag = if tw == "0" {
                "Auto-2W"
            } else if tw == "—" {
                "Snug"
            } else {
                "1W"
            };
            let scope = if eff.support_on_build_plate_only {
                "Bàn in"
            } else {
                "Everywhere"
            };
            format!("{base} {wall_tag} · {scope}")
        } else {
            "Không cần đỡ".to_string()
        };

        // Pillar 3 data: Material & Time Savings
        let infill_str = format!("{} · {}%", eff.infill_pattern, eff.infill_density_pct);
        let brim_str = if eff.brim_type == "no_brim" {
            "Không Brim".to_string()
        } else {
            format!("{} ({:.0} mm)", eff.brim_type, eff.brim_width_mm)
        };
        let prime_tower = if preset_str(p, "enable_prime_tower") == "1" {
            format!("Bật ({} mm)", preset_str(p, "prime_tower_width"))
        } else {
            "Tắt (1 màu)".to_string()
        };
        let flush_infill = if preset_str(p, "flush_into_infill") == "1" {
            "Infill ✓"
        } else {
            "Infill ✕"
        };
        let flush_sup = if preset_str(p, "flush_into_support") == "1" {
            "Sup ✓"
        } else {
            "Sup ✕"
        };
        let flush_str = format!("{flush_infill} · {flush_sup}");
        let color_str = format!("{} (~{} swaps)", eff.color_mode, eff.estimated_swaps);

        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = col_gap;

            engineering_pillar_card(
                ui,
                card_w,
                ACCENT_CYAN,
                "#1",
                "Bề mặt siêu mịn",
                &[
                    ("Tường ngoài", &outer_spd),
                    ("Gia tốc ngoài", &outer_acc),
                    ("Overhang speed", &ov_speeds),
                    ("Thứ tự & Vỏ", &wall_seq),
                    ("Hoàn thiện", &finish_str),
                ],
            );

            engineering_pillar_card(
                ui,
                card_w,
                ACCENT_VIOLET,
                "#2",
                "Support dễ bẻ",
                &[
                    ("Kiểu Support", &sup_style),
                    ("Top Z Gap", &top_z),
                    ("Interface Spacing", &iface_sp),
                    ("Line Width", &sup_lw),
                    ("Lõi & Phạm vi", &sup_core),
                ],
            );

            engineering_pillar_card(
                ui,
                card_w,
                ACCENT_EMERALD_TEXT,
                "#3",
                "Tiết kiệm nhựa",
                &[
                    ("Infill", &infill_str),
                    ("Brim bàn in", &brim_str),
                    ("Prime Tower", &prime_tower),
                    ("Flush tối ưu", &flush_str),
                    ("Màu sắc / CFS", &color_str),
                ],
            );
        });

        ui.add_space(8.0);

        // ── Card 4: Phân tích hình học .3mf (Overhang + Build Plate Bars) ─
        studio_card_fixed(ui, avail_w, BORDER_HAIRLINE, Margin::symmetric(14.0, 12.0), |ui| {
            let inner_w = avail_w - 28.0;
            ui.set_width(inner_w);
            ui.set_max_width(inner_w);

            ui.horizontal(|ui| {
                ui.set_width(inner_w);
                ui.label(semibold("Phân tích hình học .3mf", 13.5, TEXT_PRIMARY));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    if analysis.mesh_bloat {
                        status_pill(
                            ui,
                            "Mesh nặng (>250k tris)",
                            Some(ACCENT_AMBER),
                            Color32::from_rgb(41, 29, 13),
                            Color32::from_rgb(92, 62, 20),
                            ACCENT_AMBER,
                        );
                    }
                    if analysis.overhangs.mating_filtered_mm2 > 5.0 {
                        status_pill(
                            ui,
                            "Đã lọc mặt ghép đa thân",
                            Some(ACCENT_CYAN),
                            Color32::from_rgb(14, 33, 49),
                            Color32::from_rgb(26, 76, 108),
                            ACCENT_CYAN,
                        );
                    }
                    if analysis.thin_features.has_thin_teeth_or_fins {
                        status_pill(
                            ui,
                            "Chi tiết răng/mảnh",
                            Some(ACCENT_AMBER),
                            Color32::from_rgb(41, 29, 13),
                            Color32::from_rgb(92, 62, 20),
                            ACCENT_AMBER,
                        );
                    }
                    if analysis.color_analysis.recommend_face_down {
                        status_pill(
                            ui,
                            "Gợi ý Face-Down",
                            Some(ACCENT_CYAN),
                            Color32::from_rgb(14, 33, 49),
                            Color32::from_rgb(26, 76, 108),
                            ACCENT_CYAN,
                        );
                    }
                });
            });

            ui.add_space(10.0);

            let split_gap = 22.0;
            let left_w = ((inner_w - split_gap) * 0.51).floor();
            let right_w = (inner_w - split_gap - left_w).floor();

            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = split_gap;

                // Left column: Overhang Distribution & Bed Contact
                ui.allocate_ui_with_layout(
                    Vec2::new(left_w, 0.0),
                    Layout::top_down(Align::LEFT),
                    |ui| {
                        ui.set_width(left_w);
                        ui.set_max_width(left_w);
                        ui.spacing_mut().item_spacing.y = 7.0;
                        ui.label(micro_label_text("PHÂN BỐ OVERHANG & TIẾP XÚC BÀN"));

                        let ov = &analysis.overhangs;
                        let max_ov = (ov.true_overhang_45_55_mm2
                            + ov.true_overhang_55_65_mm2
                            + ov.true_overhang_65_plus_mm2)
                            .max(100.0);

                        metric_progress_bar(
                            ui,
                            left_w,
                            "Overhang 45–55°",
                            &format!("{:.1} mm²", ov.true_overhang_45_55_mm2),
                            (ov.true_overhang_45_55_mm2 / max_ov) as f32,
                            ACCENT_CYAN,
                        );
                        metric_progress_bar(
                            ui,
                            left_w,
                            "Overhang 55–65°",
                            &format!("{:.1} mm²", ov.true_overhang_55_65_mm2),
                            (ov.true_overhang_55_65_mm2 / max_ov) as f32,
                            ACCENT_AMBER,
                        );
                        metric_progress_bar(
                            ui,
                            left_w,
                            "Overhang ≥65° (cần đỡ)",
                            &format!("{:.1} mm²", ov.true_overhang_65_plus_mm2),
                            (ov.true_overhang_65_plus_mm2 / max_ov) as f32,
                            ACCENT_ROSE,
                        );

                        let bed_pct = (analysis.bed_contact_ratio * 100.0).clamp(0.0, 100.0);
                        metric_progress_bar(
                            ui,
                            left_w,
                            "Tiếp xúc bàn in (Bed)",
                            &format!("{bed_pct:.0}% · {:.0} mm²", analysis.bed_contact_mm2),
                            (bed_pct / 100.0) as f32,
                            if bed_pct < 25.0 {
                                ACCENT_AMBER
                            } else {
                                ACCENT_EMERALD_TEXT
                            },
                        );

                        // Floating-over-model indicator strip
                        ui.add_space(2.0);
                        ui.allocate_ui_with_layout(
                            Vec2::new(left_w, 24.0),
                            Layout::left_to_right(Align::Center),
                            |ui| {
                                ui.set_width(left_w);
                                ui.label(regular(
                                    &format!(
                                        "Trên thân: {:.1} mm²",
                                        ov.overhangs_over_model_mm2
                                    ),
                                    12.0,
                                    TEXT_SECONDARY,
                                ));
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    if ov.needs_everywhere_support {
                                        status_pill(
                                            ui,
                                            "Support Everywhere",
                                            Some(ACCENT_AMBER),
                                            Color32::from_rgb(41, 29, 13),
                                            Color32::from_rgb(92, 62, 20),
                                            ACCENT_AMBER,
                                        );
                                    } else if ov.needs_support {
                                        status_pill(
                                            ui,
                                            "Chỉ từ bàn in",
                                            Some(ACCENT_VIOLET),
                                            Color32::from_rgb(31, 24, 52),
                                            Color32::from_rgb(76, 56, 126),
                                            ACCENT_VIOLET,
                                        );
                                    } else {
                                        status_pill(
                                            ui,
                                            "Không cần Support",
                                            Some(ACCENT_EMERALD_TEXT),
                                            Color32::from_rgb(13, 35, 29),
                                            Color32::from_rgb(22, 74, 58),
                                            ACCENT_EMERALD_TEXT,
                                        );
                                    }
                                });
                            },
                        );
                    },
                );

                // Right column: SPARKX i7 Build Volume Headroom (260x260x255)
                ui.allocate_ui_with_layout(
                    Vec2::new(right_w, 0.0),
                    Layout::top_down(Align::LEFT),
                    |ui| {
                        ui.set_width(right_w);
                        ui.set_max_width(right_w);
                        ui.spacing_mut().item_spacing.y = 7.0;
                        ui.label(micro_label_text("KHỔ BÀN IN SPARKX i7 (260×260×255)"));

                        let b = &analysis.bbox_mm;
                        let fit_ok =
                            b.x <= SPARKX_BED_X && b.y <= SPARKX_BED_Y && b.z <= SPARKX_BED_Z;

                        let axis_bar = |ui: &mut Ui, axis: &str, val: f64, max_v: f64| {
                            let ratio = (val / max_v) as f32;
                            let col = if val > max_v {
                                ACCENT_ROSE
                            } else if ratio > 0.85 {
                                ACCENT_AMBER
                            } else {
                                ACCENT_CYAN
                            };
                            metric_progress_bar(
                                ui,
                                right_w,
                                axis,
                                &format!("{val:.1} / {max_v:.0} mm ({:.0}%)", (val / max_v) * 100.0),
                                ratio.clamp(0.0, 1.0),
                                col,
                            );
                        };

                        axis_bar(ui, "Trục X (Rộng)", b.x, SPARKX_BED_X);
                        axis_bar(ui, "Trục Y (Sâu)", b.y, SPARKX_BED_Y);
                        axis_bar(ui, "Trục Z (Cao)", b.z, SPARKX_BED_Z);

                        ui.add_space(4.0);
                        ui.allocate_ui_with_layout(
                            Vec2::new(right_w, 24.0),
                            Layout::left_to_right(Align::Center),
                            |ui| {
                                ui.set_width(right_w);
                                if fit_ok {
                                    status_pill(
                                        ui,
                                        "Vừa bàn in",
                                        Some(ACCENT_EMERALD_TEXT),
                                        Color32::from_rgb(13, 35, 29),
                                        Color32::from_rgb(22, 74, 58),
                                        ACCENT_EMERALD_TEXT,
                                    );
                                } else {
                                    status_pill(
                                        ui,
                                        "Vượt khổ in!",
                                        Some(ACCENT_ROSE),
                                        Color32::from_rgb(48, 17, 25),
                                        Color32::from_rgb(112, 34, 50),
                                        ACCENT_ROSE,
                                    );
                                }
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    ui.label(regular(
                                        &format!(
                                            "H/C {:.2} · {} body",
                                            analysis.height_to_contact_ratio, analysis.body_count
                                        ),
                                        11.5,
                                        TEXT_MUTED,
                                    ));
                                });
                            },
                        );

                        // Collapsible classification reasons
                        if !analysis.classification.reasons.is_empty() {
                            ui.add_space(2.0);
                            let toggle_lbl = if self.show_reasons {
                                format!(
                                    "Ẩn lý do phân loại ({}) ▾",
                                    analysis.classification.reasons.len()
                                )
                            } else {
                                format!(
                                    "Xem lý do phân loại ({}) ▸",
                                    analysis.classification.reasons.len()
                                )
                            };
                            if ui
                                .add(
                                    egui::Label::new(regular(&toggle_lbl, 11.5, ACCENT_CYAN))
                                        .sense(Sense::click()),
                                )
                                .on_hover_cursor(egui::CursorIcon::PointingHand)
                                .clicked()
                            {
                                self.show_reasons = !self.show_reasons;
                            }
                            if self.show_reasons {
                                for r in &analysis.classification.reasons {
                                    ui.add(
                                        egui::Label::new(regular(
                                            &format!("• {r}"),
                                            11.5,
                                            TEXT_SECONDARY,
                                        ))
                                        .wrap(),
                                    );
                                }
                            }
                        }
                    },
                );
            });
        });

        // Subtle warning summary callout if warnings exist
        let warn_count = bundle.warnings.len() + bundle.validation.warnings.len();
        if warn_count > 0 {
            ui.add_space(8.0);
            Frame::none()
                .fill(Color32::from_rgb(33, 25, 13))
                .stroke(Stroke::new(1.0_f32, Color32::from_rgb(88, 61, 20)))
                .rounding(Rounding::same(10.0))
                .inner_margin(Margin::symmetric(14.0, 8.0))
                .show(ui, |ui| {
                    ui.set_width(avail_w - 28.0);
                    ui.set_max_width(avail_w - 28.0);
                    ui.horizontal(|ui| {
                        ui.set_width(avail_w - 28.0);
                        let (d, _) = ui.allocate_exact_size(Vec2::splat(8.0), Sense::hover());
                        ui.painter().circle_filled(d.center(), 3.5, ACCENT_AMBER);
                        ui.add_space(6.0);
                        let first_warn = bundle
                            .warnings
                            .first()
                            .or_else(|| bundle.validation.warnings.first())
                            .map(|s| s.as_str())
                            .unwrap_or("");
                        ui.label(regular(
                            &format!("Có {warn_count} lưu ý kỹ thuật: {}", truncate_end(first_warn, 62)),
                            12.0,
                            TEXT_PRIMARY,
                        ));
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if ui
                                .add(
                                    egui::Label::new(semibold("Mở Checklist →", 12.0, ACCENT_AMBER))
                                        .sense(Sense::click()),
                                )
                                .on_hover_cursor(egui::CursorIcon::PointingHand)
                                .clicked()
                            {
                                self.active_tab = MainTab::Checklist;
                            }
                        });
                    });
                });
        }
    }

    // ── Tab 2: Checklist Filament & Print Prep ────────────────────────────
    fn render_tab_checklist(&mut self, ui: &mut Ui, bundle: &GeneratedPresetBundle) {
        ui.spacing_mut().item_spacing.y = 12.0;

        // Top 1-Click Companion Easy-Peel Filament Card
        let fp = generate_companion_filament_preset(
            self.req.material,
            &self.req.printer,
            &self.req.nozzle,
            &self.env,
        );
        Frame::none()
            .fill(Color32::from_rgb(13, 27, 36))
            .stroke(Stroke::new(1.0_f32, Color32::from_rgb(28, 74, 98)))
            .rounding(Rounding::same(12.0))
            .inner_margin(Margin::symmetric(16.0, 14.0))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing.y = 4.0;
                        ui.label(semibold(
                            "Cài tự động Companion Filament Easy-Peel",
                            14.0,
                            ACCENT_CYAN,
                        ));
                        ui.label(regular(
                            &format!(
                                "{} · Quạt Support Interface 100%, chống dính support trên Textured PEI",
                                fp.name
                            ),
                            12.0,
                            TEXT_SECONDARY,
                        ));
                    });
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let resp = studio_primary_button(
                            ui,
                            "Cài ngay Filament Easy-Peel",
                            self.env.installed,
                            Vec2::new(196.0, 34.0),
                        )
                        .on_disabled_hover_text(
                            "Chưa phát hiện Creality Print 7.3 để cài Filament preset.",
                        );
                        if resp.clicked() {
                            self.handle_install_filament();
                        }
                    });
                });
            });

        // Warnings Card (if any)
        let mut all_warnings: Vec<String> = Vec::new();
        all_warnings.extend(bundle.warnings.iter().cloned());
        all_warnings.extend(bundle.validation.warnings.iter().cloned());
        if let Some(c) = &bundle.cost_estimate {
            all_warnings.extend(c.warnings.iter().cloned());
        }
        if !all_warnings.is_empty() {
            checklist_section_card(
                ui,
                "Cảnh báo & Lưu ý kỹ thuật",
                "Kiểm tra trước khi cắt lớp",
                ACCENT_AMBER,
                &all_warnings,
            );
        }

        if !bundle.companion_checks.filament_tab.is_empty() {
            checklist_section_card(
                ui,
                "Tab Filament",
                "Bắt buộc cho bề mặt mượt & support dễ bẻ",
                ACCENT_CYAN,
                &bundle.companion_checks.filament_tab,
            );
        }

        if !bundle.companion_checks.bed_and_plate.is_empty() {
            checklist_section_card(
                ui,
                "Bàn in & Căn chỉnh",
                "Textured PEI & hướng đặt mô hình",
                ACCENT_EMERALD_TEXT,
                &bundle.companion_checks.bed_and_plate,
            );
        }

        if !bundle.companion_checks.cfs_and_multicolor.is_empty() {
            checklist_section_card(
                ui,
                "CFS / Đa màu",
                "Tối ưu purge & chống lem màu",
                ACCENT_VIOLET,
                &bundle.companion_checks.cfs_and_multicolor,
            );
        }

        if !bundle.companion_checks.post_print.is_empty() {
            checklist_section_card(
                ui,
                "Sau khi in",
                "Tháo support & hoàn thiện sản phẩm",
                TEXT_SECONDARY,
                &bundle.companion_checks.post_print,
            );
        }
    }

    // ── Tab 3: Searchable JSON Preset Viewer ──────────────────────────────
    fn render_tab_json(&mut self, ui: &mut Ui, ctx: &egui::Context, bundle: &GeneratedPresetBundle) {
        // Validation summary & toolbar
        studio_card(ui, BORDER_HAIRLINE, Margin::symmetric(14.0, 11.0), |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 10.0;

                if bundle.validation.valid {
                    status_pill(
                        ui,
                        "Schema 7.3 PASS",
                        Some(ACCENT_EMERALD_TEXT),
                        Color32::from_rgb(13, 35, 29),
                        Color32::from_rgb(22, 74, 58),
                        ACCENT_EMERALD_TEXT,
                    );
                } else {
                    status_pill(
                        ui,
                        &format!("Schema FAIL ({} lỗi)", bundle.validation.errors.len()),
                        Some(ACCENT_ROSE),
                        Color32::from_rgb(48, 17, 25),
                        Color32::from_rgb(112, 34, 50),
                        ACCENT_ROSE,
                    );
                }

                // Filter input
                let filter_w = (ui.available_width() - 230.0).clamp(150.0, 320.0);
                ui.add(
                    egui::TextEdit::singleline(&mut self.json_filter)
                        .desired_width(filter_w)
                        .margin(Margin::symmetric(10.0, 6.0))
                        .hint_text("Lọc khóa JSON (vd: support, wall, overhang)..."),
                );

                if !self.json_filter.is_empty()
                    && studio_secondary_button(ui, "Xóa lọc", None, true, Vec2::new(0.0, 28.0))
                        .clicked()
                {
                    self.json_filter.clear();
                }

                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if studio_secondary_button(
                        ui,
                        "Copy JSON",
                        Some(ACCENT_CYAN),
                        true,
                        Vec2::new(96.0, 28.0),
                    )
                    .clicked()
                    {
                        ctx.copy_text(bundle.preset_json_pretty.clone());
                        self.feedback = Some(FeedbackToast {
                            kind: FeedbackKind::Success,
                            title: "Đã sao chép Preset JSON vào clipboard".to_string(),
                            details: format!(
                                "{} ({} khóa)",
                                bundle.effective.preset_name,
                                bundle.preset.len()
                            ),
                        });
                    }
                });
            });

            if !bundle.validation.errors.is_empty() {
                ui.add_space(8.0);
                for err in &bundle.validation.errors {
                    ui.label(regular(&format!("✕ {err}"), 12.0, ACCENT_ROSE));
                }
            }
        });

        ui.add_space(10.0);

        // Compute displayed JSON (full or filtered by key/value)
        let query = self.json_filter.trim().to_lowercase();
        let (display_json, match_count) = if query.is_empty() {
            (bundle.preset_json_pretty.clone(), bundle.preset.len())
        } else {
            let mut filtered = Map::new();
            for (k, v) in &bundle.preset {
                if k.to_lowercase().contains(&query)
                    || v.to_string().to_lowercase().contains(&query)
                {
                    filtered.insert(k.clone(), v.clone());
                }
            }
            let cnt = filtered.len();
            let text = serde_json::to_string_pretty(&filtered).unwrap_or_else(|_| "{}".to_string());
            (text, cnt)
        };

        // Code block frame
        Frame::none()
            .fill(BG_TRACK)
            .stroke(Stroke::new(1.0_f32, BORDER_HAIRLINE))
            .rounding(Rounding::same(12.0))
            .inner_margin(Margin::same(12.0))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(regular(
                        &format!("{}.json", bundle.effective.preset_name),
                        11.5,
                        TEXT_SECONDARY,
                    ));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let meta = if query.is_empty() {
                            format!(
                                "{} khóa · {} dòng",
                                bundle.preset.len(),
                                display_json.lines().count()
                            )
                        } else {
                            format!("Đang lọc: {match_count} / {} khóa", bundle.preset.len())
                        };
                        ui.label(regular(&meta, 11.5, TEXT_MUTED));
                    });
                });
                ui.add_space(6.0);
                horizontal_hairline(ui, ui.available_width());
                ui.add_space(6.0);

                let avail_h = ui.available_height().max(180.0);
                ScrollArea::both()
                    .id_salt("json_code_scroll")
                    .max_height(avail_h)
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        let mut preview = display_json;
                        ui.add(
                            egui::TextEdit::multiline(&mut preview)
                                .font(TextStyle::Monospace)
                                .code_editor()
                                .desired_width(f32::INFINITY)
                                .frame(false)
                                .interactive(true),
                        );
                    });
            });
    }

    // ========================================================================
    // Full-Window Frosted Drag-and-Drop Overlay
    // ========================================================================
    fn render_drag_overlay(&self, ctx: &egui::Context) {
        let hovering = ctx.input(|i| !i.raw.hovered_files.is_empty());
        if !hovering {
            return;
        }
        let screen = ctx.screen_rect();
        egui::Area::new(Id::new("frosted_drag_overlay"))
            .fixed_pos(screen.min)
            .order(Order::Foreground)
            .interactable(false)
            .show(ctx, |ui| {
                let painter = ui.painter();
                // Frosted deep obsidian dim
                painter.rect_filled(
                    screen,
                    Rounding::ZERO,
                    Color32::from_rgba_unmultiplied(11, 13, 18, 222),
                );

                let card_size = Vec2::new(500.0_f32.min(screen.width() - 64.0), 248.0);
                let card_rect = Rect::from_center_size(screen.center(), card_size);

                // Soft outer cyan glow
                painter.rect_stroke(
                    card_rect.expand(4.0),
                    Rounding::same(20.0),
                    Stroke::new(4.0_f32, Color32::from_rgba_unmultiplied(56, 189, 248, 38)),
                );
                painter.rect_filled(card_rect, Rounding::same(16.0), BG_CARD);
                paint_dashed_rounded_rect(
                    painter,
                    card_rect,
                    16.0,
                    Stroke::new(2.0_f32, ACCENT_CYAN),
                    10.0,
                    6.0,
                );

                // Painted isometric cube emblem
                let emblem_rect = Rect::from_center_size(
                    Pos2::new(card_rect.center().x, card_rect.min.y + 76.0),
                    Vec2::splat(72.0),
                );
                paint_hero_isometric_emblem(painter, emblem_rect);

                painter.text(
                    Pos2::new(card_rect.center().x, card_rect.min.y + 150.0),
                    Align2::CENTER_CENTER,
                    "Thả file .3mf vào đây để phân tích ngay",
                    FontId::new(20.0, semibold_family()),
                    TEXT_PRIMARY,
                );
                painter.text(
                    Pos2::new(card_rect.center().x, card_rect.min.y + 184.0),
                    Align2::CENTER_CENTER,
                    "SPARKX i7 Preset Drop · Creality Print 7.3",
                    FontId::new(13.0, FontFamily::Proportional),
                    ACCENT_CYAN,
                );
            });
    }
}

impl eframe::App for SparkxPresetApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        if let Some(init_path) = self.initial_file_pending.take() {
            self.start_analysis(init_path, ctx);
        }

        self.poll_analysis();

        // Handle dropped files anywhere on the window
        let dropped = ctx.input(|i| i.raw.dropped_files.clone());
        if let Some(file) = dropped.into_iter().next() {
            if let Some(path) = file.path {
                self.start_analysis(path, ctx);
            }
        }

        let is_loaded = self.analysis.is_some() && !self.is_analyzing;

        // 1. Slim Top Header Bar
        self.render_top_bar(ctx, is_loaded);

        if is_loaded {
            // 2. Sticky Bottom Action Footer (rendered before side/central for clean framing)
            self.render_bottom_footer(ctx);

            // 3. Left Configuration Rail (296px)
            self.render_left_rail(ctx);

            // 4. Main Workspace Canvas
            egui::CentralPanel::default()
                .frame(Frame::none().fill(BG_CANVAS).inner_margin(Margin::symmetric(16.0, 13.0)))
                .show(ctx, |ui| {
                    self.render_main_canvas(ui, ctx);
                });
        } else {
            // State A: Empty Hero or Analyzing Spinner
            egui::CentralPanel::default()
                .frame(Frame::none().fill(BG_CANVAS).inner_margin(Margin::same(16.0)))
                .show(ctx, |ui| {
                    if self.is_analyzing {
                        self.render_analyzing_state(ui);
                    } else {
                        self.render_empty_hero(ui, ctx);
                    }
                });
        }

        // Full-window frosted drag-and-drop overlay
        self.render_drag_overlay(ctx);

        // Optional automated GPU framebuffer snapshot hook (only active when SPARKX_SNAPSHOT_BMP is set)
        if let Some(out_path) = self.snapshot_out.clone() {
            let captured = ctx.input(|i| {
                i.raw.events.iter().find_map(|ev| match ev {
                    egui::Event::Screenshot { image, .. } => Some(Arc::clone(image)),
                    _ => None,
                })
            });
            if let Some(img) = captured {
                let _ = write_color_image_bmp(&out_path, &img);
                self.snapshot_out = None;
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            } else {
                let ready = if self.snapshot_wait_for_load {
                    is_loaded
                } else {
                    !self.is_analyzing
                };
                if ready {
                    self.snapshot_ready_frames += 1;
                    if self.snapshot_ready_frames >= 6 && !self.snapshot_requested {
                        self.snapshot_requested = true;
                        ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot);
                    }
                    ctx.request_repaint();
                }
            }
        }
    }
}

// ============================================================================
// Top 4-Card KPI Row
// ============================================================================
fn render_kpi_row(ui: &mut Ui, analysis: &AnalysisReport, bundle: &GeneratedPresetBundle) {
    let gap = 10.0;
    let avail_w = ui.available_width();
    let card_w = ((avail_w - gap * 3.0) / 4.0).floor().max(140.0);
    let card_h = 78.0;

    let conf_pct = (analysis.classification.confidence * 100.0).round() as u32;
    let arch_short = short_archetype_name(bundle.effective.archetype);
    let dims_str = format!(
        "{:.0} × {:.0} × {:.0} mm",
        analysis.bbox_mm.x, analysis.bbox_mm.y, analysis.bbox_mm.z
    );
    let vol_sub = format!(
        "{:.1} cm³ · {} tris",
        analysis.volume_cm3,
        format_compact_int(analysis.triangle_count as u64)
    );

    let (mat_val, mat_sub, mat_sub_col) = if let Some(c) = &bundle.cost_estimate {
        let sup_pct = if c.total_g > 0.1 {
            ((c.support_g / c.total_g) * 100.0).round() as u32
        } else {
            0
        };
        let main = format!("{:.1} g", c.total_g);
        let batch_tag = if c.batch_qty > 1 {
            format!(" (×{})", c.batch_qty)
        } else {
            String::new()
        };
        let sub = format!(
            "Support {sup_pct}% · ~{} đ{batch_tag}",
            format_vnd(c.total_cost_vnd)
        );
        (main, sub, ACCENT_EMERALD_TEXT)
    } else {
        ("—".to_string(), "Chưa có ước tính".to_string(), TEXT_MUTED)
    };

    let (time_val, time_sub) = if let Some(c) = &bundle.cost_estimate {
        let main = if c.total_print_hours >= 1.0 {
            format!("{:.1} giờ", c.total_print_hours)
        } else {
            format!("{:.0} phút", c.total_print_minutes)
        };
        let sup_short = if preset_str(&bundle.preset, "enable_support") == "1" {
            short_support_mode(&bundle.effective.support_mode)
        } else {
            "No Support"
        };
        let sub = format!(
            "{} {}% · {sup_short}",
            capitalize_first(&bundle.effective.infill_pattern),
            bundle.effective.infill_density_pct
        );
        (main, sub)
    } else {
        (
            "—".to_string(),
            format!("{} {}%", bundle.effective.infill_pattern, bundle.effective.infill_density_pct),
        )
    };

    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = gap;

        kpi_card(
            ui,
            card_w,
            card_h,
            "PHÂN LOẠI",
            arch_short,
            ACCENT_CYAN,
            &format!("{conf_pct}% tin cậy · {} ms", analysis.parse_ms),
            TEXT_SECONDARY,
        );
        kpi_card(
            ui,
            card_w,
            card_h,
            "KÍCH THƯỚC",
            &dims_str,
            TEXT_PRIMARY,
            &vol_sub,
            TEXT_SECONDARY,
        );
        kpi_card(
            ui,
            card_w,
            card_h,
            "NHỰA & RÁC",
            &mat_val,
            TEXT_PRIMARY,
            &mat_sub,
            mat_sub_col,
        );
        kpi_card(
            ui,
            card_w,
            card_h,
            "THỜI GIAN IN",
            &time_val,
            TEXT_PRIMARY,
            &time_sub,
            TEXT_SECONDARY,
        );
    });
}

#[allow(clippy::too_many_arguments)]
fn kpi_card(
    ui: &mut Ui,
    width: f32,
    height: f32,
    micro: &str,
    value: &str,
    val_color: Color32,
    caption: &str,
    cap_color: Color32,
) {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, height), Sense::hover());
    let painter = ui.painter();

    painter.rect_filled(rect, Rounding::same(12.0), BG_CARD);
    painter.rect_stroke(rect, Rounding::same(12.0), Stroke::new(1.0_f32, BORDER_HAIRLINE));

    let pad_x = 14.0;
    let clip_painter = painter.with_clip_rect(rect.shrink(4.0));

    clip_painter.text(
        Pos2::new(rect.min.x + pad_x, rect.min.y + 17.0),
        Align2::LEFT_CENTER,
        micro,
        FontId::new(10.0, semibold_family()),
        TEXT_MUTED,
    );
    clip_painter.text(
        Pos2::new(rect.min.x + pad_x, rect.min.y + 41.0),
        Align2::LEFT_CENTER,
        value,
        FontId::new(16.5, semibold_family()),
        val_color,
    );
    clip_painter.text(
        Pos2::new(rect.min.x + pad_x, rect.min.y + 62.0),
        Align2::LEFT_CENTER,
        caption,
        FontId::new(11.5, FontFamily::Proportional),
        cap_color,
    );
}

// ============================================================================
// Engineering Pillar Card (#1, #2, #3) with Left/Top Colored Accent Bar
// ============================================================================
fn engineering_pillar_card(
    ui: &mut Ui,
    width: f32,
    accent: Color32,
    index: &str,
    title: &str,
    rows: &[(&str, &str)],
) {
    let inner_w = width - 30.0;
    let resp = ui
        .allocate_ui_with_layout(Vec2::new(width, 0.0), Layout::top_down(Align::LEFT), |ui| {
            ui.set_width(width);
            ui.set_max_width(width);
            Frame::none()
                .fill(BG_CARD)
                .stroke(Stroke::new(1.0_f32, BORDER_HAIRLINE))
                .rounding(Rounding::same(12.0))
                .inner_margin(Margin {
                    left: 16.0,
                    right: 14.0,
                    top: 12.0,
                    bottom: 12.0,
                })
                .show(ui, |ui| {
                    ui.set_width(inner_w);
                    ui.set_max_width(inner_w);
                    ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing.y = 6.5;

                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 7.0;
                            Frame::none()
                                .fill(accent.linear_multiply(0.16))
                                .rounding(Rounding::same(6.0))
                                .inner_margin(Margin::symmetric(6.0, 2.0))
                                .show(ui, |ui| {
                                    ui.label(semibold(index, 11.0, accent));
                                });
                            ui.label(semibold(title, 13.5, TEXT_PRIMARY));
                        });

                        horizontal_hairline(ui, inner_w);

                        for (k, v) in rows {
                            ui.allocate_ui_with_layout(
                                Vec2::new(inner_w, 18.0),
                                Layout::left_to_right(Align::Center),
                                |ui| {
                                    ui.set_width(inner_w);
                                    ui.label(regular(k, 11.8, TEXT_SECONDARY));
                                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                        ui.label(semibold(v, 11.8, TEXT_PRIMARY));
                                    });
                                },
                            );
                        }
                    });
                })
                .response
        })
        .inner;

    // Crisp left accent bar inside card
    let bar_rect = Rect::from_min_max(
        Pos2::new(resp.rect.min.x + 1.0, resp.rect.min.y + 12.0),
        Pos2::new(resp.rect.min.x + 4.0, resp.rect.max.y - 12.0),
    );
    ui.painter()
        .rect_filled(bar_rect, Rounding::same(2.0), accent);
}

// ============================================================================
// Checklist Section Card (Tab 2)
// ============================================================================
fn checklist_section_card(
    ui: &mut Ui,
    title: &str,
    subtitle: &str,
    accent: Color32,
    items: &[String],
) {
    let resp = Frame::none()
        .fill(BG_CARD)
        .stroke(Stroke::new(1.0_f32, BORDER_HAIRLINE))
        .rounding(Rounding::same(12.0))
        .inner_margin(Margin {
            left: 18.0,
            right: 16.0,
            top: 14.0,
            bottom: 14.0,
        })
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing.y = 7.0;

            ui.horizontal(|ui| {
                ui.label(semibold(title, 14.0, accent));
                ui.add_space(6.0);
                ui.label(regular(subtitle, 12.0, TEXT_MUTED));
            });

            for item in items {
                ui.horizontal_top(|ui| {
                    ui.spacing_mut().item_spacing.x = 8.0;
                    let (d, _) = ui.allocate_exact_size(Vec2::new(8.0, 16.0), Sense::hover());
                    ui.painter().circle_filled(
                        Pos2::new(d.center().x, d.min.y + 8.5),
                        2.5,
                        accent.linear_multiply(0.85),
                    );
                    ui.add(egui::Label::new(regular(item, 12.5, TEXT_PRIMARY)).wrap());
                });
            }
        })
        .response;

    let bar_rect = Rect::from_min_max(
        Pos2::new(resp.rect.min.x + 1.0, resp.rect.min.y + 12.0),
        Pos2::new(resp.rect.min.x + 4.0, resp.rect.max.y - 12.0),
    );
    ui.painter()
        .rect_filled(bar_rect, Rounding::same(2.0), accent);
}

// ============================================================================
// Custom-Painted Precision Controls (egui::Painter)
// ============================================================================

/// Custom iOS/Linear-style animated pill toggle switch row.
fn toggle_switch_row(
    ui: &mut Ui,
    id_salt: &str,
    label: &str,
    tooltip: Option<&str>,
    on: &mut bool,
    accent: Color32,
) -> bool {
    let w = ui.available_width();
    let row_h = 34.0;
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, row_h), Sense::click());
    let resp = if let Some(tip) = tooltip {
        resp.on_hover_text(tip)
    } else {
        resp
    };

    let changed = resp.clicked();
    if changed {
        *on = !*on;
    }

    let painter = ui.painter();
    if resp.hovered() {
        painter.rect_filled(rect, Rounding::same(8.0), Color32::from_rgb(20, 25, 36));
    }

    // Label text
    painter.text(
        Pos2::new(rect.min.x + 6.0, rect.center().y),
        Align2::LEFT_CENTER,
        label,
        FontId::new(12.5, FontFamily::Proportional),
        if *on { TEXT_PRIMARY } else { TEXT_SECONDARY },
    );

    // Toggle track (36x20)
    let track_size = Vec2::new(36.0, 20.0);
    let track_rect = Rect::from_center_size(
        Pos2::new(rect.max.x - 22.0, rect.center().y),
        track_size,
    );
    let t = ui.ctx().animate_bool(Id::new(id_salt), *on);
    let track_fill = lerp_color(BG_INTERACTIVE, accent, t);
    let track_border = lerp_color(BORDER_STRONG, accent, t);
    painter.rect_filled(track_rect, Rounding::same(10.0), track_fill);
    painter.rect_stroke(track_rect, Rounding::same(10.0), Stroke::new(1.0_f32, track_border));

    // Thumb circle
    let thumb_x = egui::lerp((track_rect.min.x + 10.0)..=(track_rect.max.x - 10.0), t);
    let thumb_col = lerp_color(TEXT_SECONDARY, Color32::WHITE, t);
    painter.circle_filled(Pos2::new(thumb_x, track_rect.center().y), 7.0, thumb_col);

    if resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }

    changed
}

/// Connected rounded pill segmented control track (#0D1017 + raised active pill).
fn segmented_pill_bar<T: Copy + PartialEq>(
    ui: &mut Ui,
    id_salt: &str,
    items: &[(T, &str)],
    current: T,
    width: f32,
    height: f32,
) -> Option<T> {
    let mut picked = None;
    let (track_rect, _) = ui.allocate_exact_size(Vec2::new(width, height), Sense::hover());
    let painter = ui.painter();

    painter.rect_filled(track_rect, Rounding::same(9.0), BG_TRACK);
    painter.rect_stroke(
        track_rect,
        Rounding::same(9.0),
        Stroke::new(1.0_f32, BORDER_HAIRLINE),
    );

    let pad = 3.0;
    let inner = track_rect.shrink(pad);
    let seg_w = inner.width() / items.len().max(1) as f32;

    for (idx, (val, label)) in items.iter().enumerate() {
        let seg_rect = Rect::from_min_max(
            Pos2::new(inner.min.x + idx as f32 * seg_w, inner.min.y),
            Pos2::new(inner.min.x + (idx + 1) as f32 * seg_w, inner.max.y),
        );
        let resp = ui.interact(seg_rect, Id::new((id_salt, idx)), Sense::click());
        let selected = *val == current;

        if selected {
            painter.rect_filled(seg_rect, Rounding::same(6.5), BG_SELECTED);
            painter.rect_stroke(
                seg_rect,
                Rounding::same(6.5),
                Stroke::new(1.1_f32, ACCENT_CYAN.linear_multiply(0.85)),
            );
        } else if resp.hovered() {
            painter.rect_filled(seg_rect, Rounding::same(6.5), Color32::from_rgb(20, 26, 38));
        }

        let txt_col = if selected {
            TEXT_PRIMARY
        } else if resp.hovered() {
            Color32::from_rgb(203, 213, 225)
        } else {
            TEXT_SECONDARY
        };
        let font = if selected {
            FontId::new(12.0, semibold_family())
        } else {
            FontId::new(12.0, FontFamily::Proportional)
        };

        painter.text(seg_rect.center(), Align2::CENTER_CENTER, *label, font, txt_col);

        if resp.hovered() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        if resp.clicked() && !selected {
            picked = Some(*val);
        }
    }

    picked
}

/// Custom Material Swatch Chip with crisp colored dot and cyan selected border.
fn material_swatch_chip(ui: &mut Ui, mat: Material, selected: bool, size: Vec2) -> bool {
    let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
    let painter = ui.painter();

    let (dot_col, short_lbl) = match mat {
        Material::EnderPla => (ACCENT_CYAN, "Ender-PLA"),
        Material::Pla => (ACCENT_EMERALD_TEXT, "PLA"),
        Material::PlaMatte => (TEXT_SECONDARY, "Matte"),
        Material::PlaSilk => (ACCENT_GOLD, "Silk"),
        Material::Petg => (ACCENT_VIOLET, "PETG"),
        Material::Tpu => (ACCENT_ROSE, "TPU"),
    };

    let (fill, stroke, txt_col) = if selected {
        (BG_SELECTED, Stroke::new(1.5_f32, ACCENT_CYAN), TEXT_PRIMARY)
    } else if resp.hovered() {
        (BG_HOVER, Stroke::new(1.0_f32, BORDER_STRONG), TEXT_PRIMARY)
    } else {
        (BG_INTERACTIVE, Stroke::new(1.0_f32, BORDER_HAIRLINE), TEXT_SECONDARY)
    };

    painter.rect_filled(rect, Rounding::same(8.0), fill);
    painter.rect_stroke(rect, Rounding::same(8.0), stroke);

    // Colored swatch dot + soft halo when selected
    let dot_center = Pos2::new(rect.min.x + 14.0, rect.center().y);
    if selected {
        painter.circle_filled(dot_center, 6.5, dot_col.linear_multiply(0.26));
    }
    painter.circle_filled(dot_center, 3.8, dot_col);

    let font = if selected {
        FontId::new(12.0, semibold_family())
    } else {
        FontId::new(12.0, FontFamily::Proportional)
    };
    painter.text(
        Pos2::new(rect.min.x + 25.0, rect.center().y),
        Align2::LEFT_CENTER,
        short_lbl,
        font,
        txt_col,
    );

    if resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }

    resp.clicked()
}

/// Custom grouped `- / N / +` stepper control.
fn stepper_control(ui: &mut Ui, id_salt: &str, value: &mut u32, min_v: u32, max_v: u32) -> bool {
    let mut changed = false;
    let total = Vec2::new(96.0, 26.0);
    let (rect, _) = ui.allocate_exact_size(total, Sense::hover());
    let painter = ui.painter();

    painter.rect_filled(rect, Rounding::same(7.0), BG_TRACK);
    painter.rect_stroke(rect, Rounding::same(7.0), Stroke::new(1.0_f32, BORDER_HAIRLINE));

    let btn_w = 28.0;
    let minus_rect = Rect::from_min_max(rect.min, Pos2::new(rect.min.x + btn_w, rect.max.y));
    let plus_rect = Rect::from_min_max(Pos2::new(rect.max.x - btn_w, rect.min.y), rect.max);

    let minus_resp = ui.interact(minus_rect, Id::new((id_salt, "m")), Sense::click());
    let plus_resp = ui.interact(plus_rect, Id::new((id_salt, "p")), Sense::click());

    if minus_resp.hovered() && *value > min_v {
        painter.rect_filled(minus_rect.shrink(1.5), Rounding::same(5.5), BG_HOVER);
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    if plus_resp.hovered() && *value < max_v {
        painter.rect_filled(plus_rect.shrink(1.5), Rounding::same(5.5), BG_HOVER);
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }

    painter.text(
        minus_rect.center(),
        Align2::CENTER_CENTER,
        "−",
        FontId::new(14.0, semibold_family()),
        if *value > min_v { TEXT_PRIMARY } else { TEXT_MUTED },
    );
    painter.text(
        rect.center(),
        Align2::CENTER_CENTER,
        &value.to_string(),
        FontId::new(12.5, semibold_family()),
        TEXT_PRIMARY,
    );
    painter.text(
        plus_rect.center(),
        Align2::CENTER_CENTER,
        "+",
        FontId::new(14.0, semibold_family()),
        if *value < max_v { TEXT_PRIMARY } else { TEXT_MUTED },
    );

    if minus_resp.clicked() && *value > min_v {
        *value -= 1;
        changed = true;
    }
    if plus_resp.clicked() && *value < max_v {
        *value += 1;
        changed = true;
    }

    changed
}

/// Collapsible section header row for Advanced Inspector.
fn collapsible_header_row(
    ui: &mut Ui,
    title: &str,
    badge_count: usize,
    expanded: bool,
    width: f32,
) -> Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(width, 32.0), Sense::click());
    let painter = ui.painter();

    let fill = if resp.hovered() {
        BG_HOVER
    } else if expanded {
        BG_INTERACTIVE
    } else {
        BG_CARD
    };
    let border = if badge_count > 0 {
        ACCENT_CYAN.linear_multiply(0.45)
    } else {
        BORDER_HAIRLINE
    };

    painter.rect_filled(rect, Rounding::same(8.0), fill);
    painter.rect_stroke(rect, Rounding::same(8.0), Stroke::new(1.0_f32, border));

    let label = if badge_count > 0 {
        format!("{title} ({badge_count})")
    } else {
        title.to_string()
    };
    painter.text(
        Pos2::new(rect.min.x + 12.0, rect.center().y),
        Align2::LEFT_CENTER,
        &label,
        FontId::new(12.5, semibold_family()),
        if badge_count > 0 { ACCENT_CYAN } else { TEXT_PRIMARY },
    );

    // Painted chevron
    let chev_c = Pos2::new(rect.max.x - 16.0, rect.center().y);
    let chev_stroke = Stroke::new(1.6_f32, TEXT_SECONDARY);
    if expanded {
        painter.line_segment(
            [Pos2::new(chev_c.x - 4.0, chev_c.y - 2.0), Pos2::new(chev_c.x, chev_c.y + 2.5)],
            chev_stroke,
        );
        painter.line_segment(
            [Pos2::new(chev_c.x, chev_c.y + 2.5), Pos2::new(chev_c.x + 4.0, chev_c.y - 2.0)],
            chev_stroke,
        );
    } else {
        painter.line_segment(
            [Pos2::new(chev_c.x - 2.0, chev_c.y - 4.0), Pos2::new(chev_c.x + 2.5, chev_c.y)],
            chev_stroke,
        );
        painter.line_segment(
            [Pos2::new(chev_c.x + 2.5, chev_c.y), Pos2::new(chev_c.x - 2.0, chev_c.y + 4.0)],
            chev_stroke,
        );
    }

    if resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    resp
}

/// Thin rounded progress / telemetry distribution bar.
fn metric_progress_bar(
    ui: &mut Ui,
    width: f32,
    label: &str,
    right_val: &str,
    fraction: f32,
    fill_color: Color32,
) {
    ui.vertical(|ui| {
        ui.set_width(width);
        ui.set_max_width(width);
        ui.spacing_mut().item_spacing.y = 4.0;
        ui.allocate_ui_with_layout(
            Vec2::new(width, 16.0),
            Layout::left_to_right(Align::Center),
            |ui| {
                ui.set_width(width);
                ui.label(regular(label, 12.0, TEXT_SECONDARY));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.label(semibold(right_val, 11.5, TEXT_PRIMARY));
                });
            },
        );
        let (bar_rect, _) = ui.allocate_exact_size(Vec2::new(width, 6.0), Sense::hover());
        let painter = ui.painter();
        painter.rect_filled(bar_rect, Rounding::same(3.0), BG_TRACK);
        painter.rect_stroke(
            bar_rect,
            Rounding::same(3.0),
            Stroke::new(0.5_f32, BORDER_HAIRLINE),
        );
        let frac = fraction.clamp(0.0, 1.0);
        if frac > 0.005 {
            let fill_w = (bar_rect.width() * frac).max(6.0);
            let fill_rect = Rect::from_min_size(bar_rect.min, Vec2::new(fill_w, bar_rect.height()));
            painter.rect_filled(fill_rect, Rounding::same(3.0), fill_color);
        }
    });
}

/// Electric Emerald primary CTA button with subtle top-highlight feel.
fn studio_primary_button(ui: &mut Ui, label: &str, enabled: bool, min_size: Vec2) -> Response {
    let sense = if enabled {
        Sense::click()
    } else {
        Sense::hover()
    };
    let (rect, resp) = ui.allocate_exact_size(min_size, sense);
    let painter = ui.painter();

    let (fill, top_hi, txt_col) = if !enabled {
        (
            Color32::from_rgb(24, 34, 32),
            Color32::TRANSPARENT,
            TEXT_MUTED,
        )
    } else if resp.is_pointer_button_down_on() {
        (
            Color32::from_rgb(4, 120, 87),
            Color32::from_rgba_unmultiplied(255, 255, 255, 22),
            Color32::WHITE,
        )
    } else if resp.hovered() {
        (
            ACCENT_EMERALD_HOVER,
            Color32::from_rgba_unmultiplied(255, 255, 255, 42),
            Color32::WHITE,
        )
    } else {
        (
            ACCENT_EMERALD,
            Color32::from_rgba_unmultiplied(255, 255, 255, 58),
            Color32::from_rgb(4, 22, 16),
        )
    };

    painter.rect_filled(rect, Rounding::same(9.0), fill);
    if enabled {
        // Subtle 1px top specular highlight inside button
        painter.line_segment(
            [
                Pos2::new(rect.min.x + 8.0, rect.min.y + 1.0),
                Pos2::new(rect.max.x - 8.0, rect.min.y + 1.0),
            ],
            Stroke::new(1.0_f32, top_hi),
        );
    } else {
        painter.rect_stroke(rect, Rounding::same(9.0), Stroke::new(1.0_f32, BORDER_HAIRLINE));
    }

    painter.text(
        rect.center(),
        Align2::CENTER_CENTER,
        label,
        FontId::new(13.0, semibold_family()),
        txt_col,
    );

    if enabled && resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }

    resp
}

/// Crisp dark studio secondary button with optional subtle accent border.
fn studio_secondary_button(
    ui: &mut Ui,
    label: &str,
    accent: Option<Color32>,
    enabled: bool,
    min_size: Vec2,
) -> Response {
    let galley = ui.painter().layout_no_wrap(
        label.to_string(),
        FontId::new(12.5, semibold_family()),
        TEXT_PRIMARY,
    );
    let desired_w = (galley.size().x + 24.0).max(min_size.x);
    let desired_h = min_size.y.max(28.0);
    let sense = if enabled {
        Sense::click()
    } else {
        Sense::hover()
    };
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(desired_w, desired_h), sense);
    let painter = ui.painter();

    let (fill, stroke_col, txt_col) = if !enabled {
        (BG_CARD, BORDER_HAIRLINE, TEXT_MUTED)
    } else if resp.hovered() {
        let brd = accent.unwrap_or(BORDER_STRONG);
        (BG_HOVER, brd, accent.unwrap_or(TEXT_PRIMARY))
    } else {
        let brd = accent
            .map(|c| c.linear_multiply(0.45))
            .unwrap_or(BORDER_STRONG);
        (BG_INTERACTIVE, brd, accent.unwrap_or(TEXT_PRIMARY))
    };

    painter.rect_filled(rect, Rounding::same(8.0), fill);
    painter.rect_stroke(rect, Rounding::same(8.0), Stroke::new(1.0_f32, stroke_col));

    painter.text(
        rect.center(),
        Align2::CENTER_CENTER,
        label,
        FontId::new(12.5, semibold_family()),
        txt_col,
    );

    if enabled && resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }

    resp
}

// ============================================================================
// Custom-Painted Vector Emblems & Dashed Borders (egui::Painter)
// ============================================================================

/// Precision small isometric 3D cube badge for top bar (28x28).
fn paint_brand_emblem_small(painter: &egui::Painter, rect: Rect) {
    painter.rect_filled(rect, Rounding::same(7.0), Color32::from_rgb(17, 24, 39));
    painter.rect_stroke(
        rect,
        Rounding::same(7.0),
        Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(56, 189, 248, 95)),
    );

    let c = rect.center() + Vec2::new(0.0, 0.5);
    let r = rect.width() * 0.31;
    let dx = r * 0.866;
    let dy = r * 0.5;

    let top = Pos2::new(c.x, c.y - r);
    let ru = Pos2::new(c.x + dx, c.y - dy);
    let rd = Pos2::new(c.x + dx, c.y + dy);
    let bot = Pos2::new(c.x, c.y + r);
    let ld = Pos2::new(c.x - dx, c.y + dy);
    let lu = Pos2::new(c.x - dx, c.y - dy);

    painter.add(Shape::convex_polygon(
        vec![top, ru, c, lu],
        ACCENT_CYAN,
        Stroke::NONE,
    ));
    painter.add(Shape::convex_polygon(
        vec![lu, c, bot, ld],
        ACCENT_EMERALD,
        Stroke::NONE,
    ));
    painter.add(Shape::convex_polygon(
        vec![c, ru, rd, bot],
        Color32::from_rgb(20, 74, 110),
        Stroke::NONE,
    ));

    let wire = Stroke::new(0.9_f32, Color32::from_rgba_unmultiplied(235, 248, 255, 210));
    for (a, b) in [
        (top, ru),
        (ru, rd),
        (rd, bot),
        (bot, ld),
        (ld, lu),
        (lu, top),
        (lu, c),
        (ru, c),
        (c, bot),
    ] {
        painter.line_segment([a, b], wire);
    }
}

/// Precision Isometric 3D Cube + Build-Plate Vector Emblem for Empty Hero (88x88).
fn paint_hero_isometric_emblem(painter: &egui::Painter, rect: Rect) {
    let center = rect.center();

    // Subtle concentric radial halo rings
    painter.circle_filled(
        center,
        rect.width() * 0.48,
        Color32::from_rgba_unmultiplied(56, 189, 248, 12),
    );
    painter.circle_stroke(
        center,
        rect.width() * 0.45,
        Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(56, 189, 248, 32)),
    );

    // Isometric build-plate diamond base below cube
    let plate_c = Pos2::new(center.x, center.y + rect.height() * 0.22);
    let pw = rect.width() * 0.36;
    let ph = rect.height() * 0.16;
    let p_top = Pos2::new(plate_c.x, plate_c.y - ph);
    let p_right = Pos2::new(plate_c.x + pw, plate_c.y);
    let p_bot = Pos2::new(plate_c.x, plate_c.y + ph);
    let p_left = Pos2::new(plate_c.x - pw, plate_c.y);

    painter.add(Shape::convex_polygon(
        vec![p_top, p_right, p_bot, p_left],
        Color32::from_rgba_unmultiplied(56, 189, 248, 18),
        Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(56, 189, 248, 85)),
    ));

    // Subtle 2x2 build-plate grid lines
    let grid_stroke = Stroke::new(0.75_f32, Color32::from_rgba_unmultiplied(56, 189, 248, 45));
    let mid_tr = p_top.lerp(p_right, 0.5);
    let mid_lb = p_left.lerp(p_bot, 0.5);
    let mid_tl = p_top.lerp(p_left, 0.5);
    let mid_rb = p_right.lerp(p_bot, 0.5);
    painter.line_segment([mid_tr, mid_lb], grid_stroke);
    painter.line_segment([mid_tl, mid_rb], grid_stroke);

    // Floating precision isometric 3D cube
    let c = Pos2::new(center.x, center.y - rect.height() * 0.04);
    let r = rect.width() * 0.27;
    let dx = r * 0.866;
    let dy = r * 0.5;

    let top = Pos2::new(c.x, c.y - r);
    let ru = Pos2::new(c.x + dx, c.y - dy);
    let rd = Pos2::new(c.x + dx, c.y + dy);
    let bot = Pos2::new(c.x, c.y + r);
    let ld = Pos2::new(c.x - dx, c.y + dy);
    let lu = Pos2::new(c.x - dx, c.y - dy);

    painter.add(Shape::convex_polygon(
        vec![top, ru, c, lu],
        Color32::from_rgba_unmultiplied(56, 189, 248, 220),
        Stroke::NONE,
    ));
    painter.add(Shape::convex_polygon(
        vec![lu, c, bot, ld],
        Color32::from_rgba_unmultiplied(16, 185, 129, 215),
        Stroke::NONE,
    ));
    painter.add(Shape::convex_polygon(
        vec![c, ru, rd, bot],
        Color32::from_rgba_unmultiplied(24, 68, 108, 235),
        Stroke::NONE,
    ));

    let edge_stroke = Stroke::new(1.25_f32, Color32::from_rgba_unmultiplied(226, 245, 255, 230));
    for (a, b) in [
        (top, ru),
        (ru, rd),
        (rd, bot),
        (bot, ld),
        (ld, lu),
        (lu, top),
        (lu, c),
        (ru, c),
        (c, bot),
    ] {
        painter.line_segment([a, b], edge_stroke);
    }

    // Crisp specular vertex highlight
    painter.circle_filled(c, 2.2, Color32::WHITE);
}

/// Tiny wireframe cube icon for loaded .3mf file pill.
fn paint_cube_wire_icon(painter: &egui::Painter, rect: Rect, color: Color32) {
    let c = rect.center();
    let r = rect.width() * 0.44;
    let dx = r * 0.866;
    let dy = r * 0.5;
    let top = Pos2::new(c.x, c.y - r);
    let ru = Pos2::new(c.x + dx, c.y - dy);
    let rd = Pos2::new(c.x + dx, c.y + dy);
    let bot = Pos2::new(c.x, c.y + r);
    let ld = Pos2::new(c.x - dx, c.y + dy);
    let lu = Pos2::new(c.x - dx, c.y - dy);
    let s = Stroke::new(1.1_f32, color);
    for (a, b) in [
        (top, ru),
        (ru, rd),
        (rd, bot),
        (bot, ld),
        (ld, lu),
        (lu, top),
        (lu, c),
        (ru, c),
        (c, bot),
    ] {
        painter.line_segment([a, b], s);
    }
}

/// Paints a crisp dashed rounded rectangle border around `rect`.
fn paint_dashed_rounded_rect(
    painter: &egui::Painter,
    rect: Rect,
    radius: f32,
    stroke: Stroke,
    dash: f32,
    gap: f32,
) {
    let r = radius.min(rect.width() * 0.5).min(rect.height() * 0.5);
    let draw_dashed_seg = |a: Pos2, b: Pos2| {
        let len = a.distance(b);
        if len <= 0.1 {
            return;
        }
        let step = dash + gap;
        let mut t = 0.0;
        while t < len {
            let t_end = (t + dash).min(len);
            let p1 = a.lerp(b, t / len);
            let p2 = a.lerp(b, t_end / len);
            painter.line_segment([p1, p2], stroke);
            t += step;
        }
    };

    // 4 straight edges
    draw_dashed_seg(
        Pos2::new(rect.min.x + r, rect.min.y),
        Pos2::new(rect.max.x - r, rect.min.y),
    );
    draw_dashed_seg(
        Pos2::new(rect.max.x, rect.min.y + r),
        Pos2::new(rect.max.x, rect.max.y - r),
    );
    draw_dashed_seg(
        Pos2::new(rect.max.x - r, rect.max.y),
        Pos2::new(rect.min.x + r, rect.max.y),
    );
    draw_dashed_seg(
        Pos2::new(rect.min.x, rect.max.y - r),
        Pos2::new(rect.min.x, rect.min.y + r),
    );

    // 4 subtle corner arcs
    let corners = [
        (
            Pos2::new(rect.min.x + r, rect.min.y + r),
            std::f32::consts::PI,
            1.5 * std::f32::consts::PI,
        ),
        (
            Pos2::new(rect.max.x - r, rect.min.y + r),
            1.5 * std::f32::consts::PI,
            2.0 * std::f32::consts::PI,
        ),
        (
            Pos2::new(rect.max.x - r, rect.max.y - r),
            0.0,
            0.5 * std::f32::consts::PI,
        ),
        (
            Pos2::new(rect.min.x + r, rect.max.y - r),
            0.5 * std::f32::consts::PI,
            std::f32::consts::PI,
        ),
    ];
    for (center, a0, a1) in corners {
        let steps = 6;
        for i in 0..steps {
            let t0 = a0 + (a1 - a0) * (i as f32 / steps as f32);
            let t1 = a0 + (a1 - a0) * ((i + 1) as f32 / steps as f32);
            let p0 = Pos2::new(center.x + r * t0.cos(), center.y + r * t0.sin());
            let p1 = Pos2::new(center.x + r * t1.cos(), center.y + r * t1.sin());
            painter.line_segment([p0, p1], stroke);
        }
    }
}

// ============================================================================
// Reusable Layout & Typography Helpers
// ============================================================================
fn studio_card_fixed<R>(
    ui: &mut Ui,
    total_width: f32,
    border: Color32,
    padding: Margin,
    add_contents: impl FnOnce(&mut Ui) -> R,
) -> egui::InnerResponse<R> {
    let inner_w = total_width - padding.left - padding.right;
    Frame::none()
        .fill(BG_CARD)
        .stroke(Stroke::new(1.0_f32, border))
        .rounding(Rounding::same(12.0))
        .inner_margin(padding)
        .show(ui, |ui| {
            ui.set_width(inner_w);
            ui.set_max_width(inner_w);
            add_contents(ui)
        })
}

fn studio_card<R>(
    ui: &mut Ui,
    border: Color32,
    padding: Margin,
    add_contents: impl FnOnce(&mut Ui) -> R,
) -> egui::InnerResponse<R> {
    Frame::none()
        .fill(BG_CARD)
        .stroke(Stroke::new(1.0_f32, border))
        .rounding(Rounding::same(12.0))
        .inner_margin(padding)
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            add_contents(ui)
        })
}

fn measure_status_pill_width(ui: &Ui, text: &str, has_dot: bool) -> f32 {
    let galley = ui.painter().layout_no_wrap(
        text.to_string(),
        FontId::new(11.5, semibold_family()),
        TEXT_PRIMARY,
    );
    let pad_x = 10.0;
    let dot_space = if has_dot { 13.0 } else { 0.0 };
    (galley.size().x + pad_x * 2.0 + dot_space).ceil()
}

fn status_pill(
    ui: &mut Ui,
    text: &str,
    dot_color: Option<Color32>,
    fill: Color32,
    border: Color32,
    text_color: Color32,
) -> Response {
    let has_dot = dot_color.is_some();
    let w = measure_status_pill_width(ui, text, has_dot);
    let h = 24.0;
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, h), Sense::hover());
    let painter = ui.painter();

    painter.rect_filled(rect, Rounding::same(12.0), fill);
    painter.rect_stroke(rect, Rounding::same(12.0), Stroke::new(1.0_f32, border));

    let text_x = if let Some(dc) = dot_color {
        let dot_c = Pos2::new(rect.min.x + 12.0, rect.center().y);
        painter.circle_filled(dot_c, 3.2, dc);
        rect.min.x + 21.0
    } else {
        rect.min.x + 10.0
    };

    painter.text(
        Pos2::new(text_x, rect.center().y),
        Align2::LEFT_CENTER,
        text,
        FontId::new(11.5, semibold_family()),
        text_color,
    );

    resp
}

fn render_toast_banner(ui: &mut Ui, fb: &FeedbackToast) {
    let (bg, border, accent) = match fb.kind {
        FeedbackKind::Success => (
            Color32::from_rgb(13, 35, 29),
            Color32::from_rgb(24, 78, 60),
            ACCENT_EMERALD_TEXT,
        ),
        FeedbackKind::Error => (
            Color32::from_rgb(48, 17, 25),
            Color32::from_rgb(112, 34, 50),
            ACCENT_ROSE,
        ),
    };
    Frame::none()
        .fill(bg)
        .stroke(Stroke::new(1.0_f32, border))
        .rounding(Rounding::same(10.0))
        .inner_margin(Margin::symmetric(14.0, 10.0))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(semibold(&fb.title, 12.5, accent));
            if !fb.details.is_empty() {
                ui.add_space(2.0);
                ui.label(regular(&fb.details, 11.5, TEXT_PRIMARY));
            }
        });
}

fn horizontal_hairline(ui: &mut Ui, width: f32) {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, 1.0), Sense::hover());
    ui.painter().line_segment(
        [
            Pos2::new(rect.min.x, rect.center().y),
            Pos2::new(rect.max.x, rect.center().y),
        ],
        Stroke::new(1.0_f32, BORDER_HAIRLINE),
    );
}

fn semibold_family() -> FontFamily {
    FontFamily::Name("semibold".into())
}

fn semibold(text: &str, size: f32, color: Color32) -> RichText {
    RichText::new(text)
        .font(FontId::new(size, semibold_family()))
        .color(color)
}

fn regular(text: &str, size: f32, color: Color32) -> RichText {
    RichText::new(text)
        .font(FontId::new(size, FontFamily::Proportional))
        .color(color)
}

fn micro_label_text(text: &str) -> RichText {
    RichText::new(text)
        .font(FontId::new(10.5, semibold_family()))
        .color(TEXT_MUTED)
}

fn lerp_color(a: Color32, b: Color32, t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    Color32::from_rgba_unmultiplied(
        (a.r() as f32 + (b.r() as f32 - a.r() as f32) * t).round() as u8,
        (a.g() as f32 + (b.g() as f32 - a.g() as f32) * t).round() as u8,
        (a.b() as f32 + (b.b() as f32 - a.b() as f32) * t).round() as u8,
        (a.a() as f32 + (b.a() as f32 - a.a() as f32) * t).round() as u8,
    )
}

// ============================================================================
// Formatting, Data & Explorer Helpers
// ============================================================================
fn count_checklist_items(bundle: &GeneratedPresetBundle) -> usize {
    let c = &bundle.companion_checks;
    bundle.warnings.len()
        + bundle.validation.warnings.len()
        + c.filament_tab.len()
        + c.bed_and_plate.len()
        + c.cfs_and_multicolor.len()
        + c.post_print.len()
}

fn preset_str<'a>(preset: &'a Map<String, Value>, key: &str) -> &'a str {
    match preset.get(key) {
        Some(Value::String(s)) => s.as_str(),
        Some(Value::Array(arr)) => arr.first().and_then(|v| v.as_str()).unwrap_or("—"),
        _ => "—",
    }
}

fn short_archetype_name(arch: Archetype) -> &'static str {
    match arch {
        Archetype::FigurineTrophy => "Figurine / Trophy",
        Archetype::KeychainFlat => "Keychain / Badge",
        Archetype::Charm3d => "3D Puffy Charm",
        Archetype::CombThinTeeth => "Comb / Thin Teeth",
        Archetype::FunctionalCase => "Functional Case",
        Archetype::MechanismClicker => "Mechanism / Clicker",
        Archetype::StructuralBracket => "Structural Bracket",
        Archetype::FineDetail => "Fine Detail / Mini",
    }
}

fn pretty_support_mode(raw: &str) -> String {
    match raw {
        "tree-organic" | "organic" => "Tree Organic".to_string(),
        "tree-slim" | "slim" => "Tree Slim".to_string(),
        "tree-hybrid" | "hybrid" => "Tree Hybrid".to_string(),
        "normal-snug" | "snug" => "Normal Snug".to_string(),
        "off" => "Tắt (Support-Free)".to_string(),
        other => other.to_string(),
    }
}

fn short_support_mode(raw: &str) -> &str {
    match raw {
        "tree-organic" | "organic" => "Tree Organic",
        "tree-slim" | "slim" => "Tree Slim",
        "tree-hybrid" | "hybrid" => "Tree Hybrid",
        "normal-snug" | "snug" => "Normal Snug",
        "off" => "No Support",
        other => other,
    }
}

fn capitalize_first(s: &str) -> String {
    let mut chars = s.chars();
    match chars.next() {
        None => String::new(),
        Some(first) => first.to_uppercase().collect::<String>() + chars.as_str(),
    }
}

fn sanitize_filename_preview(name: &str) -> String {
    name.chars()
        .map(|c| match c {
            '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*' => '_',
            _ => c,
        })
        .collect()
}

fn truncate_end(s: &str, max_chars: usize) -> String {
    let count = s.chars().count();
    if count <= max_chars {
        s.to_string()
    } else {
        let mut out: String = s.chars().take(max_chars.saturating_sub(1)).collect();
        out.push('…');
        out
    }
}

fn truncate_middle(s: &str, max_chars: usize) -> String {
    let chars: Vec<char> = s.chars().collect();
    if chars.len() <= max_chars || max_chars < 8 {
        return s.to_string();
    }
    let keep_left = (max_chars - 1) * 3 / 5;
    let keep_right = max_chars - 1 - keep_left;
    let mut out = String::with_capacity(s.len());
    for &c in &chars[..keep_left] {
        out.push(c);
    }
    out.push('…');
    for &c in &chars[chars.len() - keep_right..] {
        out.push(c);
    }
    out
}

fn format_int(n: u64) -> String {
    let s = n.to_string();
    let bytes = s.as_bytes();
    let mut out = String::with_capacity(s.len() + s.len() / 3);
    for (i, &b) in bytes.iter().enumerate() {
        if i > 0 && (bytes.len() - i) % 3 == 0 {
            out.push(',');
        }
        out.push(b as char);
    }
    out
}

fn format_compact_int(n: u64) -> String {
    if n >= 1_000_000 {
        format!("{:.2}M", n as f64 / 1_000_000.0)
    } else if n >= 10_000 {
        format!("{:.1}k", n as f64 / 1_000.0)
    } else {
        format_int(n)
    }
}

fn format_vnd(v: f64) -> String {
    format_int(v.max(0.0).round() as u64)
}

fn write_color_image_bmp(path: &std::path::Path, image: &egui::ColorImage) -> std::io::Result<()> {
    let [w, h] = image.size;
    let row_stride = (w * 3 + 3) & !3;
    let pixel_bytes = row_stride * h;
    let file_size = 54 + pixel_bytes;

    let mut buf = Vec::with_capacity(file_size);
    // BITMAPFILEHEADER (14 bytes)
    buf.extend_from_slice(b"BM");
    buf.extend_from_slice(&(file_size as u32).to_le_bytes());
    buf.extend_from_slice(&0u32.to_le_bytes());
    buf.extend_from_slice(&54u32.to_le_bytes());
    // BITMAPINFOHEADER (40 bytes)
    buf.extend_from_slice(&40u32.to_le_bytes());
    buf.extend_from_slice(&(w as i32).to_le_bytes());
    buf.extend_from_slice(&(h as i32).to_le_bytes());
    buf.extend_from_slice(&1u16.to_le_bytes());
    buf.extend_from_slice(&24u16.to_le_bytes());
    buf.extend_from_slice(&0u32.to_le_bytes());
    buf.extend_from_slice(&(pixel_bytes as u32).to_le_bytes());
    buf.extend_from_slice(&2835i32.to_le_bytes());
    buf.extend_from_slice(&2835i32.to_le_bytes());
    buf.extend_from_slice(&0u32.to_le_bytes());
    buf.extend_from_slice(&0u32.to_le_bytes());

    let pad = row_stride - w * 3;
    for y in (0..h).rev() {
        let row_start = y * w;
        for x in 0..w {
            let px = image.pixels[row_start + x];
            buf.push(px.b());
            buf.push(px.g());
            buf.push(px.r());
        }
        for _ in 0..pad {
            buf.push(0);
        }
    }
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    std::fs::write(path, buf)
}

// ============================================================================
// Fonts & Precision Obsidian Theme Setup
// ============================================================================
fn install_studio_fonts(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();

    // 1. Regular Proportional (Segoe UI)
    let mut has_regular = false;
    for path in [
        r"C:\Windows\Fonts\segoeui.ttf",
        r"C:\Windows\Fonts\tahoma.ttf",
        r"C:\Windows\Fonts\arial.ttf",
    ] {
        if let Ok(bytes) = std::fs::read(path) {
            fonts
                .font_data
                .insert("studio_regular".to_owned(), FontData::from_owned(bytes));
            fonts
                .families
                .entry(FontFamily::Proportional)
                .or_default()
                .insert(0, "studio_regular".to_owned());
            has_regular = true;
            break;
        }
    }

    // 2. Semibold Dedicated Family (Segoe UI Semibold)
    let mut semibold_list: Vec<String> = Vec::new();
    for path in [
        r"C:\Windows\Fonts\seguisb.ttf",
        r"C:\Windows\Fonts\segoeuib.ttf",
    ] {
        if let Ok(bytes) = std::fs::read(path) {
            fonts
                .font_data
                .insert("studio_semibold".to_owned(), FontData::from_owned(bytes));
            semibold_list.push("studio_semibold".to_owned());
            break;
        }
    }
    if has_regular {
        semibold_list.push("studio_regular".to_owned());
    }
    if let Some(default_prop) = fonts.families.get(&FontFamily::Proportional) {
        for f in default_prop {
            if !semibold_list.contains(f) {
                semibold_list.push(f.clone());
            }
        }
    }
    fonts.families.insert(semibold_family(), semibold_list);

    // 3. Monospace (Consolas + Segoe UI Vietnamese fallback)
    for path in [
        r"C:\Windows\Fonts\consola.ttf",
        r"C:\Windows\Fonts\lucon.ttf",
    ] {
        if let Ok(bytes) = std::fs::read(path) {
            fonts
                .font_data
                .insert("studio_mono".to_owned(), FontData::from_owned(bytes));
            fonts
                .families
                .entry(FontFamily::Monospace)
                .or_default()
                .insert(0, "studio_mono".to_owned());
            break;
        }
    }
    if has_regular {
        fonts
            .families
            .entry(FontFamily::Monospace)
            .or_default()
            .push("studio_regular".to_owned());
    }

    // 4. Symbol fallback (Segoe UI Symbol) to prevent missing glyph boxes
    if let Ok(bytes) = std::fs::read(r"C:\Windows\Fonts\seguisym.ttf") {
        fonts
            .font_data
            .insert("studio_sym".to_owned(), FontData::from_owned(bytes));
        for fam in [
            FontFamily::Proportional,
            semibold_family(),
            FontFamily::Monospace,
        ] {
            fonts
                .families
                .entry(fam)
                .or_default()
                .push("studio_sym".to_owned());
        }
    }

    ctx.set_fonts(fonts);
}

fn apply_obsidian_theme(ctx: &egui::Context) {
    let mut visuals = egui::Visuals::dark();
    visuals.window_fill = BG_CANVAS;
    visuals.panel_fill = BG_CANVAS;
    visuals.faint_bg_color = BG_PANEL;
    visuals.extreme_bg_color = BG_TRACK;
    visuals.override_text_color = Some(TEXT_PRIMARY);
    visuals.selection.bg_fill = ACCENT_CYAN.linear_multiply(0.28);
    visuals.selection.stroke = Stroke::new(1.0_f32, ACCENT_CYAN);
    visuals.popup_shadow = egui::epaint::Shadow {
        offset: Vec2::new(0.0, 8.0),
        blur: 20.0,
        spread: 0.0,
        color: Color32::from_black_alpha(120),
    };
    visuals.window_rounding = Rounding::same(10.0);
    visuals.window_stroke = Stroke::new(1.0_f32, BORDER_STRONG);
    visuals.menu_rounding = Rounding::same(8.0);

    visuals.widgets.noninteractive.bg_fill = BG_CARD;
    visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, BORDER_HAIRLINE);
    visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0_f32, TEXT_PRIMARY);
    visuals.widgets.noninteractive.rounding = Rounding::same(8.0);

    visuals.widgets.inactive.bg_fill = BG_INTERACTIVE;
    visuals.widgets.inactive.bg_stroke = Stroke::new(1.0_f32, BORDER_HAIRLINE);
    visuals.widgets.inactive.fg_stroke = Stroke::new(1.0_f32, TEXT_PRIMARY);
    visuals.widgets.inactive.rounding = Rounding::same(8.0);

    visuals.widgets.hovered.bg_fill = BG_HOVER;
    visuals.widgets.hovered.bg_stroke = Stroke::new(1.0_f32, ACCENT_CYAN.linear_multiply(0.7));
    visuals.widgets.hovered.fg_stroke = Stroke::new(1.0_f32, TEXT_PRIMARY);
    visuals.widgets.hovered.rounding = Rounding::same(8.0);

    visuals.widgets.active.bg_fill = BG_SELECTED;
    visuals.widgets.active.bg_stroke = Stroke::new(1.2_f32, ACCENT_CYAN);
    visuals.widgets.active.fg_stroke = Stroke::new(1.0_f32, TEXT_PRIMARY);
    visuals.widgets.active.rounding = Rounding::same(8.0);

    visuals.widgets.open.bg_fill = BG_SELECTED;
    visuals.widgets.open.bg_stroke = Stroke::new(1.2_f32, ACCENT_CYAN);
    visuals.widgets.open.fg_stroke = Stroke::new(1.0_f32, TEXT_PRIMARY);
    visuals.widgets.open.rounding = Rounding::same(8.0);

    let mut style = (*ctx.style()).clone();
    style.visuals = visuals;
    style.spacing.button_padding = Vec2::new(10.0, 6.0);
    style.spacing.item_spacing = Vec2::new(8.0, 8.0);
    style.spacing.scroll = egui::style::ScrollStyle {
        bar_width: 6.0,
        handle_min_length: 28.0,
        bar_inner_margin: 4.0,
        bar_outer_margin: 2.0,
        floating: true,
        ..egui::style::ScrollStyle::solid()
    };
    style.text_styles.insert(
        TextStyle::Body,
        FontId::new(13.0, FontFamily::Proportional),
    );
    style.text_styles.insert(
        TextStyle::Button,
        FontId::new(12.5, semibold_family()),
    );
    style.text_styles.insert(
        TextStyle::Small,
        FontId::new(11.5, FontFamily::Proportional),
    );
    style.text_styles.insert(
        TextStyle::Heading,
        FontId::new(18.0, semibold_family()),
    );
    style.text_styles.insert(
        TextStyle::Monospace,
        FontId::new(12.0, FontFamily::Monospace),
    );
    ctx.set_style(style);
}

pub fn run_gui(
    initial_file: Option<PathBuf>,
    icon: IconData,
    initial_size: [f32; 2],
    min_size: [f32; 2],
) -> Result<(), String> {
    let native_options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("SPARKX i7 Preset Drop — Creality Print 7.3")
            .with_icon(Arc::new(icon))
            .with_inner_size(initial_size)
            .with_min_inner_size(min_size)
            .with_drag_and_drop(true),
        ..Default::default()
    };

    eframe::run_native(
        "SPARKX i7 Preset Drop",
        native_options,
        Box::new(move |cc| Ok(Box::new(SparkxPresetApp::new(cc, initial_file)))),
    )
    .map_err(|e| format!("Failed to launch GUI: {e}"))
}
