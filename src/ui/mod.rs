use eframe::egui::{
    self, Align, FontData, FontDefinitions, FontFamily, IconData, Id, Layout, RichText,
    Sense, Vec2,
};
use glam::Vec3;
use invora_print_studio::{
    analyze_3mf, compute_cost_breakdown, discover_creality_env, discover_slicer, export_and_launch_solidcraft,
    export_next_to_3mf, export_preset_json, generate_companion_filament_preset, generate_process_preset,
    install_filament_preset, install_process_preset, load_parts, parse_3mf_slicer_metadata, reveal_in_explorer,
    slice_with_cli, split_parts, write_3mf, AnalysisReport, CalibrationStore, CrealityEnv, GeneratedPresetBundle,
    JointSite, PartMesh, PresetRequest, PreviewPart, PriceStore, SlicerMetrics, SplitMode,
    SplitParams, SplitReport, SplitResult,
};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::Arc;
use std::thread;
use std::time::Duration;

pub mod anim;
pub mod i18n;
pub mod tabs;
pub mod theme;
pub mod widgets;

use i18n::{tr, Key, Lang};
use tabs::{SplitUiMode, StudioState, TabAction, WorkflowTab};
use theme::*;
use widgets::{clicked_or_key, secondary_button, status_pill, Tone};

const RAIL_TABS: [(WorkflowTab, Key); 5] = [
    (WorkflowTab::Analyze, Key::TabAnalyze),
    (WorkflowTab::Preset, Key::TabPreset),
    (WorkflowTab::Split, Key::TabSplit3d),
    (WorkflowTab::Cost, Key::TabCostSlicer),
    (WorkflowTab::Install, Key::TabInstall),
];

struct Loaded {
    path: PathBuf,
    is_3mf: bool,
    parts: Vec<PartMesh>,
    analysis: Option<AnalysisReport>,
    metrics: Option<SlicerMetrics>,
    bundle: Option<Result<GeneratedPresetBundle, String>>,
}

#[allow(clippy::large_enum_variant)] // shortcut: one-shot channel message, boxing buys nothing
enum Msg {
    Load(Result<Loaded, String>),
    Split(Result<(Vec<PartMesh>, Vec<SplitReport>), String>),
    Slice(Result<SlicerMetrics, String>),
}

pub struct InvoraApp {
    st: StudioState,
    tx: Sender<Msg>,
    rx: Receiver<Msg>,
    loading: bool,
    splitting: bool,
    /// Full split output (all parts); `st.split_result` only holds the first A/B pair.
    split_out: Vec<PartMesh>,
    fb: Option<(String, Tone)>,
    snapshot_out: Option<PathBuf>,
    snapshot_split: bool,
    snapshot_requested: bool,
    settled_frames: u32,
}

fn supported(p: &Path) -> bool {
    p.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| ["3mf", "stl", "obj"].iter().any(|x| e.eq_ignore_ascii_case(x)))
}

fn parts_bbox(parts: &[PartMesh]) -> Option<(Vec3, Vec3)> {
    parts.iter().filter_map(|p| p.mesh.bbox()).reduce(|a, b| (a.0.min(b.0), a.1.max(b.1)))
}

fn preview(parts: &[PartMesh]) -> Vec<PreviewPart> {
    parts
        .iter()
        .map(|p| PreviewPart { name: p.name.clone(), mesh: p.mesh.clone(), is_part_b: p.name.ends_with("_B") })
        .collect()
}

fn load_job(path: PathBuf, req: PresetRequest, env: CrealityEnv) -> Result<Loaded, String> {
    let is_3mf = path.extension().and_then(|e| e.to_str()).is_some_and(|e| e.eq_ignore_ascii_case("3mf"));
    let parts = load_parts(&path)?;
    if !is_3mf {
        return Ok(Loaded { path, is_3mf, parts, analysis: None, metrics: None, bundle: None });
    }
    let analysis = analyze_3mf(&path, req.material.process_class(), 0.4, None)?;
    let metrics = parse_3mf_slicer_metadata(&path);
    let bundle = Some(generate_process_preset(&req, Some(&analysis), &env));
    Ok(Loaded { path, is_3mf, parts, analysis: Some(analysis), metrics, bundle })
}

impl InvoraApp {
    fn new(cc: &eframe::CreationContext<'_>, initial_file: Option<PathBuf>) -> Self {
        install_studio_fonts(&cc.egui_ctx);
        theme::apply_invora_theme(&cc.egui_ctx);
        let (tx, rx) = mpsc::channel();
        let var = |k: &str| std::env::var(k).ok().filter(|v| !v.is_empty());
        let snapshot_out = var("INVORA_SNAPSHOT_BMP").or_else(|| var("SPARKX_SNAPSHOT_BMP")).map(PathBuf::from);
        let mut st = StudioState {
            env: discover_creality_env(),
            slicer_bin: discover_slicer(None),
            prices: PriceStore::load(),
            calibration: CalibrationStore::load(),
            ..Default::default()
        };
        st.viewport.use_cpu_fallback = snapshot_out.is_some();
        st.active_tab = match var("INVORA_SNAPSHOT_TAB").as_deref() {
            Some("preset") => WorkflowTab::Preset,
            Some("split") => WorkflowTab::Split,
            Some("cost") => WorkflowTab::Cost,
            Some("install") => WorkflowTab::Install,
            _ => WorkflowTab::Analyze,
        };
        let mut app = Self {
            st,
            tx,
            rx,
            loading: false,
            splitting: false,
            split_out: Vec::new(),
            fb: None,
            snapshot_out,
            snapshot_split: var("INVORA_SNAPSHOT_SPLIT").as_deref() == Some("1"),
            snapshot_requested: false,
            settled_frames: 0,
        };
        if let Some(p) = initial_file {
            app.open(p);
        }
        app
    }

    fn say(&mut self, tone: Tone, msg: impl Into<String>) {
        self.fb = Some((msg.into(), tone));
    }

    fn open(&mut self, path: PathBuf) {
        if !supported(&path) {
            return self.say(Tone::Err, format!("{}: {}", tr(self.st.lang, Key::ErrorPrefix), tr(self.st.lang, Key::DropHint)));
        }
        self.loading = true;
        self.st.current_file = Some(path.clone());
        self.say(Tone::Neutral, tr(self.st.lang, Key::Working));
        let (tx, req, env) = (self.tx.clone(), self.st.req.clone(), self.st.env.clone());
        thread::spawn(move || {
            let _ = tx.send(Msg::Load(load_job(path, req, env)));
        });
    }

    fn browse(&mut self) {
        if let Some(p) = rfd::FileDialog::new().add_filter("3D model", &["3mf", "stl", "obj"]).pick_file() {
            self.open(p);
        }
    }

    fn regenerate(&mut self) {
        let r = generate_process_preset(&self.st.req, self.st.analysis.as_ref(), &self.st.env);
        self.apply_bundle(r);
    }

    fn apply_bundle(&mut self, r: Result<GeneratedPresetBundle, String>) {
        match r {
            Ok(b) => {
                self.st.preset_name_input = b.effective.preset_name.clone();
                self.st.bundle = Some(b);
                self.st.gen_error = None;
            }
            Err(e) => {
                self.st.bundle = None;
                self.st.gen_error = Some(e);
            }
        }
    }

    fn run_split(&mut self) {
        let Some((lo, _)) = parts_bbox(&self.st.parts) else { return };
        let mode = match self.st.split_mode {
            SplitUiMode::Auto => SplitMode::Auto,
            SplitUiMode::ManualZ => SplitMode::ManualPlane { origin: Vec3::new(0.0, 0.0, lo.z + self.st.split_z_mm), normal: Vec3::Z },
            SplitUiMode::FreePlane => {
                let [tx, ty] = self.st.split_free_tilt;
                let n = glam::Quat::from_euler(glam::EulerRot::XYZ, tx.to_radians(), ty.to_radians(), 0.0) * Vec3::Z;
                SplitMode::ManualPlane { origin: Vec3::from(self.st.split_free_origin), normal: if self.st.split_free_flip { -n } else { n } }
            }
        };
        let params = SplitParams {
            mode,
            joint: self.st.split_joint,
            radial_clear: self.st.split_radial_clear,
            axial_clear: self.st.split_axial_clear,
            min_wall: self.st.split_min_wall,
            arrange_plate: self.st.split_arrange_plate,
            ..Default::default()
        };
        self.splitting = true;
        self.st.split_error = None;
        let (tx, parts) = (self.tx.clone(), self.st.parts.clone());
        thread::spawn(move || {
            let _ = tx.send(Msg::Split(split_parts(&parts, &params)));
        });
    }

    fn run_slicer(&mut self) {
        let (Some(bin), Some(path), Some(bundle)) =
            (self.st.slicer_bin.clone(), self.st.current_file.clone(), self.st.bundle.clone())
        else {
            return;
        };
        self.st.slicer_running = true;
        let tx = self.tx.clone();
        thread::spawn(move || {
            let _ = tx.send(Msg::Slice(slice_with_cli(&bin, &path, &bundle, 300)));
        });
    }

    fn on_loaded(&mut self, l: Loaded) {
        let st = &mut self.st;
        st.is_3mf = l.is_3mf;
        st.current_file = Some(l.path);
        st.analysis = l.analysis;
        st.slicer_metrics = l.metrics;
        st.split_result = None;
        st.split_error = None;
        st.bundle = None;
        st.gen_error = None;
        self.split_out.clear();
        if let Some((lo, hi)) = parts_bbox(&l.parts) {
            st.split_z_mm = (hi.z - lo.z) / 2.0;
            st.split_free_origin = [0.5 * (lo.x + hi.x), 0.5 * (lo.y + hi.y), 0.5 * (lo.z + hi.z)];
        }
        st.viewport.set_scene(preview(&l.parts), Vec::new(), Vec3::ZERO, Vec3::Z);
        st.parts = l.parts;
        if let Some(b) = l.bundle {
            self.apply_bundle(b);
        }
        self.say(Tone::Ok, tr(self.st.lang, Key::Done));
    }

    fn on_split(&mut self, r: Result<(Vec<PartMesh>, Vec<SplitReport>), String>) {
        match r {
            Ok((parts, reports)) => {
                let find = |s: &str| parts.iter().find(|p| p.name.ends_with(s)).map(|p| p.mesh.clone());
                let (Some(report), Some(a), Some(b)) = (reports.first().cloned(), find("_A"), find("_B")) else {
                    self.st.split_result = None;
                    self.st.split_error = Some("No body needed splitting".into());
                    return;
                };
                let joints: Vec<JointSite> = reports.iter().flat_map(|r| r.joints.clone()).collect();
                self.st.viewport.set_scene(preview(&parts), joints, report.plane_origin, report.plane_normal);
                self.st.split_result = Some(SplitResult { part_a: a, part_b: b, report });
                self.split_out = parts;
                self.say(Tone::Ok, tr(self.st.lang, Key::Done));
            }
            Err(e) => {
                self.st.split_result = None;
                self.st.split_error = Some(e);
            }
        }
    }

    fn poll(&mut self) {
        while let Ok(m) = self.rx.try_recv() {
            match m {
                Msg::Load(r) => {
                    self.loading = false;
                    match r {
                        Ok(l) => self.on_loaded(l),
                        Err(e) => {
                            self.st.current_file = None;
                            self.say(Tone::Err, format!("{}: {e}", tr(self.st.lang, Key::ErrorPrefix)));
                        }
                    }
                }
                Msg::Split(r) => {
                    self.splitting = false;
                    self.on_split(r);
                }
                Msg::Slice(r) => {
                    self.st.slicer_running = false;
                    match r {
                        Ok(m) => {
                            self.st.slicer_metrics = Some(m);
                            self.say(Tone::Ok, tr(self.st.lang, Key::Done));
                        }
                        Err(e) => self.say(Tone::Err, format!("{}: {e}", tr(self.st.lang, Key::ErrorPrefix))),
                    }
                }
            }
        }
    }

    fn handle(&mut self, action: TabAction) {
        let lang = self.st.lang;
        let err = |e: String| (Tone::Err, format!("{}: {e}", tr(lang, Key::ErrorPrefix)));
        let split_parts_ref = if self.split_out.is_empty() { &self.st.parts } else { &self.split_out };
        let named: Vec<(&str, &invora_print_studio::Mesh)> = split_parts_ref.iter().map(|p| (p.name.as_str(), &p.mesh)).collect();
        let out_3mf = |suffix: &str, cur: &Option<PathBuf>| {
            let cur = cur.clone().unwrap_or_else(|| PathBuf::from("model.3mf"));
            let stem = cur.file_stem().map_or("model".into(), |s| s.to_string_lossy().into_owned());
            cur.with_file_name(format!("{stem}{suffix}.3mf"))
        };
        let result: Option<(Tone, String)> = match action {
            TabAction::None => None,
            TabAction::BrowseFile => {
                self.browse();
                None
            }
            TabAction::RegeneratePreset => {
                self.regenerate();
                None
            }
            TabAction::RunSplit => {
                self.run_split();
                None
            }
            TabAction::RunSlicerCost => {
                self.run_slicer();
                None
            }
            TabAction::ExportSplit3mf => {
                let dest = out_3mf("_split", &self.st.current_file);
                Some(match write_3mf(&dest, &named) {
                    Ok(()) => {
                        self.st.last_output_path = Some(dest.clone());
                        (Tone::Ok, dest.display().to_string())
                    }
                    Err(e) => err(e),
                })
            }
            TabAction::OpenSolidCraft => {
                let dest = std::env::temp_dir().join(out_3mf("_solidcraft", &self.st.current_file).file_name().unwrap_or_default());
                Some(match export_and_launch_solidcraft(&named, &dest, true) {
                    Ok(o) => (if o.launched { Tone::Ok } else { Tone::Warn }, o.message),
                    Err(e) => err(e),
                })
            }
            TabAction::RecordActuals { actual_g, actual_h } => {
                let st = &mut self.st;
                Some(match st.bundle.as_ref().and_then(|b| b.cost_estimate.as_ref()) {
                    // Raw estimate (not calibrated) so the EMA ratio does not compound.
                    Some(e) => {
                        st.calibration.record_actual(st.req.material.process_class(), e.layer_height_mm, e.total_g, actual_g, e.total_print_hours, actual_h);
                        match st.calibration.save() {
                            Ok(()) => (Tone::Ok, tr(lang, Key::Done).to_string()),
                            Err(e) => err(e.to_string()),
                        }
                    }
                    None => err("No cost estimate; generate a preset first".into()),
                })
            }
            TabAction::SavePrices => Some(match self.st.prices.save() {
                Ok(()) => (Tone::Ok, tr(lang, Key::Done).to_string()),
                Err(e) => err(e.to_string()),
            }),
            TabAction::InstallProcess | TabAction::InstallFilament => {
                let st = &self.st;
                let r = match (&action, &st.bundle) {
                    (_, None) => Err("No preset generated".to_string()),
                    (TabAction::InstallProcess, Some(b)) => install_process_preset(&b.preset, &st.env, st.overwrite),
                    (_, Some(_)) => {
                        let f = generate_companion_filament_preset(st.req.material, &st.req.printer, &st.req.nozzle, &st.env);
                        install_filament_preset(&f.preset, &st.env, st.overwrite)
                    }
                };
                Some(match r {
                    Ok(rep) => {
                        self.st.last_output_path = rep.written_json_paths.first().cloned();
                        (Tone::Ok, tr(lang, Key::InstallOk).to_string())
                    }
                    Err(e) => (Tone::Err, format!("{}: {e}", tr(lang, Key::InstallFailed))),
                })
            }
            TabAction::ExportPresetNext | TabAction::ExportPresetAs => {
                let st = &self.st;
                let r = match (&action, &st.bundle, &st.current_file) {
                    (_, None, _) => Err("No preset generated".to_string()),
                    (TabAction::ExportPresetNext, Some(b), Some(f)) => export_next_to_3mf(&b.preset, f, st.overwrite),
                    (TabAction::ExportPresetNext, _, None) => Err(tr(lang, Key::NoFile).to_string()),
                    (_, Some(b), _) => match rfd::FileDialog::new()
                        .set_file_name(format!("{}.json", b.effective.preset_name))
                        .add_filter("JSON", &["json"])
                        .save_file()
                    {
                        Some(p) => export_preset_json(&b.preset, &p, st.overwrite),
                        None => return,
                    },
                };
                Some(match r {
                    Ok(p) => {
                        self.st.last_output_path = Some(p.clone());
                        (Tone::Ok, p.display().to_string())
                    }
                    Err(e) => err(e),
                })
            }
            TabAction::RevealLastOutput => self.st.last_output_path.as_deref().and_then(|p| reveal_in_explorer(p).err()).map(err),
        };
        if let Some((t, m)) = result {
            self.say(t, m);
        }
    }

    fn top_bar(&mut self, ctx: &egui::Context) -> TabAction {
        let mut action = TabAction::None;
        let rm = self.st.reduced_motion;
        egui::TopBottomPanel::top("top").show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.label(RichText::new("Invora Print Studio").size(FONT_TITLE).color(ACCENT_AMBER).strong());
                let name = self.st.current_file.as_deref().and_then(Path::file_name).map(|n| n.to_string_lossy().into_owned());
                status_pill(ui, name.as_deref().unwrap_or(tr(self.st.lang, Key::NoFile)), Tone::Neutral);
                if secondary_button(ui, tr(self.st.lang, Key::Open), !self.loading, rm) {
                    action = TabAction::BrowseFile;
                }
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.checkbox(&mut self.st.reduced_motion, tr(self.st.lang, Key::ReducedMotion));
                    let (label, next) = if self.st.lang == Lang::Vi { ("VI", Lang::En) } else { ("EN", Lang::Vi) };
                    if secondary_button(ui, label, true, rm) {
                        self.st.lang = next;
                    }
                    ui.label(RichText::new(self.st.req.material.display_name()).size(FONT_SMALL).color(TEXT_PRIMARY));
                    ui.label(RichText::new("SPARKX i7 · 0.4mm").size(FONT_SMALL).color(TEXT_SECONDARY));
                });
            });
        });
        action
    }

    fn rail(&mut self, ctx: &egui::Context) {
        let (rm, lang) = (self.st.reduced_motion, self.st.lang);
        egui::SidePanel::left("rail").exact_width(168.0).show(ctx, |ui| {
            ui.add_space(S8);
            for (tab, key) in RAIL_TABS {
                let (rect, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 34.0), Sense::click());
                let sel = (self.st.active_tab == tab) as u8 as f32;
                let t = anim::ease_out_cubic(anim::animate(ctx, Id::new(("rail", tab as u8)), sel, anim::DEFAULT_DURATION_S, rm));
                let hover = if resp.hovered() { 0.06 } else { 0.0 };
                let p = ui.painter();
                p.rect_filled(rect, RADIUS, ACCENT_AMBER.linear_multiply(0.18 * t + hover));
                p.rect_filled(egui::Rect::from_min_size(rect.min, Vec2::new(3.0 * t, rect.height())), 0.0, ACCENT_AMBER);
                let ink = if self.st.active_tab == tab { TEXT_PRIMARY } else { TEXT_SECONDARY };
                if resp.has_focus() {
                    p.rect_stroke(rect.shrink(1.0), RADIUS, egui::Stroke::new(2.0_f32, ACCENT_AMBER));
                }
                p.text(rect.left_center() + Vec2::new(S12, 0.0), egui::Align2::LEFT_CENTER, tr(lang, key), egui::FontId::proportional(FONT_BODY), ink);
                if clicked_or_key(ui, &resp) {
                    self.st.active_tab = tab;
                }
            }
        });
    }

    fn inspector_ui(&self, ui: &mut egui::Ui) {
        let st = &self.st;
        let row = |ui: &mut egui::Ui, k: &str, v: String| {
            ui.horizontal(|ui| {
                ui.label(RichText::new(k).size(FONT_SMALL).color(TEXT_SECONDARY));
                ui.label(RichText::new(v).size(FONT_SMALL));
            });
        };
        let file = st.current_file.as_deref().and_then(Path::file_name).map(|n| n.to_string_lossy().into_owned());
        row(ui, tr(st.lang, Key::File), file.unwrap_or_else(|| tr(st.lang, Key::NoFile).into()));
        row(ui, tr(st.lang, Key::Preset), st.bundle.as_ref().map_or("-".into(), |b| b.effective.preset_name.clone()));
        row(ui, tr(st.lang, Key::Split), st.split_result.as_ref().map_or("-".into(), |r| format!("{} {}", r.report.joints.len(), tr(st.lang, Key::Joints))));
        let est = match st.bundle.as_ref() {
            Some(b) => b.cost_estimate.clone(),
            None => tabs::cost::mesh_estimate(st),
        };
        let cost = est.as_ref().map(|e| {
            let cb = compute_cost_breakdown(e, st.req.material, None, &st.prices, &st.calibration, st.slicer_metrics.as_ref(), &st.power);
            format!("{:.1} g · {:.2} h · {:.0} VND", cb.filament_g, cb.print_hours, cb.total_vnd)
        });
        row(ui, tr(st.lang, Key::Cost), cost.unwrap_or_else(|| "-".into()));
        if self.loading || self.splitting || st.slicer_running {
            ui.add(egui::Spinner::new());
        }
        if let Some((msg, tone)) = &self.fb {
            ui.add_space(S8);
            status_pill(ui, msg, *tone);
        }
    }

    fn inspector(&self, ctx: &egui::Context) {
        if ctx.screen_rect().width() >= 1100.0 {
            egui::SidePanel::right("inspector").default_width(276.0).show(ctx, |ui| self.inspector_ui(ui));
        } else {
            egui::TopBottomPanel::bottom("inspector_drawer").max_height(175.0).show(ctx, |ui| self.inspector_ui(ui));
        }
    }

    fn central(&mut self, ctx: &egui::Context) -> TabAction {
        let (tab, rm) = (self.st.active_tab, self.st.reduced_motion);
        let t = anim::ease_out_cubic(anim::animate(ctx, Id::new(("rail", tab as u8)), 1.0, anim::DEFAULT_DURATION_S, rm));
        let mut action = TabAction::None;
        egui::CentralPanel::default().show(ctx, |ui| {
            ui.set_opacity(0.4 + 0.6 * t);
            ui.add_space(8.0 * (1.0 - t));
            egui::ScrollArea::vertical().auto_shrink([false; 2]).show(ui, |ui| {
                let st = &mut self.st;
                action = match tab {
                    WorkflowTab::Analyze => tabs::analyze::show(ui, st),
                    WorkflowTab::Preset => tabs::preset::show(ui, st),
                    WorkflowTab::Split => tabs::split::show(ui, st),
                    WorkflowTab::Cost => tabs::cost::show(ui, st),
                    WorkflowTab::Install => tabs::install::show(ui, st),
                };
            });
        });
        action
    }

    /// Screenshot once load (+ optional split) finished and 2 frames settled.
    fn snapshot_step(&mut self, ctx: &egui::Context) {
        let Some(out) = self.snapshot_out.clone() else { return };
        let shots: Vec<_> = ctx.input(|i| {
            i.events.iter().filter_map(|e| if let egui::Event::Screenshot { image, .. } = e { Some(image.clone()) } else { None }).collect()
        });
        if let Some(img) = shots.first() {
            if let Err(e) = write_color_image_bmp(&out, img) {
                eprintln!("snapshot failed: {e}");
            }
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            return;
        }
        let loaded = !self.loading && (self.st.current_file.is_none() || !self.st.parts.is_empty());
        if loaded && self.snapshot_split && self.st.split_result.is_none() && self.st.split_error.is_none() && !self.splitting {
            return self.run_split();
        }
        let ready = loaded && !self.splitting && (!self.snapshot_split || self.st.split_result.is_some() || self.st.split_error.is_some());
        self.settled_frames = if ready { self.settled_frames + 1 } else { 0 };
        if self.settled_frames >= 2 && !self.snapshot_requested {
            self.snapshot_requested = true;
            ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot);
        }
        ctx.request_repaint();
    }
}

impl eframe::App for InvoraApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.poll();
        if let Some(p) = ctx.input(|i| i.raw.dropped_files.iter().find_map(|f| f.path.clone())) {
            self.open(p);
        }
        let mut action = self.top_bar(ctx);
        self.rail(ctx);
        self.inspector(ctx);
        let tab_action = self.central(ctx);
        if matches!(action, TabAction::None) {
            action = tab_action;
        }
        self.handle(action);
        self.snapshot_step(ctx);
        if self.loading || self.splitting || self.st.slicer_running {
            ctx.request_repaint_after(Duration::from_millis(50));
        }
    }
}

fn semibold_family() -> FontFamily {
    FontFamily::Name("semibold".into())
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
        buf.resize(buf.len() + pad, 0);
    }
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    std::fs::write(path, buf)
}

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

pub fn run_gui(
    initial_file: Option<PathBuf>,
    icon: IconData,
    initial_size: [f32; 2],
    min_size: [f32; 2],
) -> Result<(), String> {
    let env_px = |k: &str| std::env::var(k).ok().and_then(|v| v.parse::<f32>().ok()).filter(|v| *v > 0.0);
    let initial_size = match (env_px("INVORA_SNAPSHOT_WIDTH"), env_px("INVORA_SNAPSHOT_HEIGHT")) {
        (Some(w), Some(h)) => [w, h],
        _ => initial_size,
    };
    let native_options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("Invora Print Studio — Creality SPARKX i7")
            .with_icon(Arc::new(icon))
            .with_inner_size(initial_size)
            .with_min_inner_size(min_size)
            .with_drag_and_drop(true),
        depth_buffer: 24,
        ..Default::default()
    };

    eframe::run_native(
        "Invora Print Studio",
        native_options,
        Box::new(move |cc| Ok(Box::new(InvoraApp::new(cc, initial_file)))),
    )
    .map_err(|e| format!("Failed to launch GUI: {e}"))
}
