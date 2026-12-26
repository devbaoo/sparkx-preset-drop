use super::{SplitUiMode, StudioState, TabAction};
use crate::ui::i18n::{tr, Key};
use crate::ui::theme::*;
use crate::ui::widgets::{field_row, panel_card, primary_button, secondary_button, status_pill, Tone};
use eframe::egui::{self, RichText};
use invora_print_studio::JointKind;

fn pill(ui: &mut egui::Ui, label: &str, ok: bool) {
    status_pill(ui, &format!("{label} {}", if ok { "OK" } else { "FAIL" }), if ok { Tone::Ok } else { Tone::Err });
}

fn controls(ui: &mut egui::Ui, st: &mut StudioState) -> TabAction {
    let mut action = TabAction::None;
    let rm = st.reduced_motion;
    let l = st.lang;
    panel_card(ui, tr(l, Key::SplitSettings), |ui| {
        ui.spacing_mut().slider_width = 100.0; // label 108 + slider must fit the 340px column
        field_row(ui, tr(l, Key::CutMode), |ui| {
            ui.selectable_value(&mut st.split_mode, SplitUiMode::Auto, tr(l, Key::Auto));
            ui.selectable_value(&mut st.split_mode, SplitUiMode::ManualZ, tr(l, Key::ManualZ));
            ui.selectable_value(&mut st.split_mode, SplitUiMode::FreePlane, tr(l, Key::FreePlane));
        });
        match st.split_mode {
            SplitUiMode::Auto => {}
            SplitUiMode::ManualZ => {
                field_row(ui, "Z (mm)", |ui| {
                    ui.add(egui::DragValue::new(&mut st.split_z_mm).range(0.0..=1000.0).speed(0.5).suffix(" mm"));
                });
            }
            SplitUiMode::FreePlane => {
                field_row(ui, tr(l, Key::OriginPos), |ui| {
                    for v in st.split_free_origin.iter_mut() {
                        ui.add(egui::DragValue::new(v).speed(0.5));
                    }
                });
                field_row(ui, tr(l, Key::TiltDeg), |ui| {
                    for v in st.split_free_tilt.iter_mut() {
                        ui.add(egui::DragValue::new(v).range(-85.0..=85.0).speed(0.5).suffix("°"));
                    }
                });
                field_row(ui, tr(l, Key::FlipNormal), |ui| ui.checkbox(&mut st.split_free_flip, ""));
            }
        }
        field_row(ui, tr(l, Key::Joint), |ui| {
            for (k, n) in [(JointKind::TaperedPeg, tr(l, Key::Tapered)), (JointKind::KeyedPeg, tr(l, Key::Keyed)), (JointKind::Dovetail, tr(l, Key::Dovetail))] {
                ui.selectable_value(&mut st.split_joint, k, n);
            }
        });
        field_row(ui, tr(l, Key::RadialClear), |ui| {
            ui.add(egui::Slider::new(&mut st.split_radial_clear, 0.10..=0.40).suffix(" mm"));
        });
        field_row(ui, tr(l, Key::AxialClear), |ui| {
            ui.add(egui::Slider::new(&mut st.split_axial_clear, 0.10..=0.50).suffix(" mm"));
        });
        field_row(ui, tr(l, Key::MinWall), |ui| {
            ui.add(egui::Slider::new(&mut st.split_min_wall, 1.0..=4.0).suffix(" mm"));
        });
        field_row(ui, tr(l, Key::Arrange), |ui| ui.checkbox(&mut st.split_arrange_plate, ""));
        let has_result = st.split_result.is_some();
        ui.horizontal_wrapped(|ui| {
            if primary_button(ui, tr(l, Key::SplitModel), !st.parts.is_empty(), rm) {
                action = TabAction::RunSplit;
            }
            if secondary_button(ui, tr(l, Key::Export3mf), has_result, rm) {
                action = TabAction::ExportSplit3mf;
            }
            if secondary_button(ui, tr(l, Key::OpenSolidCraft), has_result, rm) {
                action = TabAction::OpenSolidCraft;
            }
        });
    });
    if let Some(e) = &st.split_error {
        ui.label(RichText::new(e).size(FONT_SMALL).color(STATUS_RED));
    }
    action
}

fn viewport(ui: &mut egui::Ui, st: &mut StudioState, width: f32, height: f32) {
    let l = st.lang;
    st.viewport.hint_override = Some(tr(l, Key::ViewportHint).to_string());
    ui.horizontal_wrapped(|ui| {
        ui.label(RichText::new(tr(l, Key::Explode)).size(FONT_SMALL).color(TEXT_SECONDARY));
        ui.add(egui::Slider::new(&mut st.viewport.explode_mm, 0.0..=30.0).suffix(" mm"));
        ui.checkbox(&mut st.viewport.wireframe_overlay, tr(l, Key::Wireframe));
    });
    st.viewport.show(ui, egui::vec2(width, height));
}

fn verification(ui: &mut egui::Ui, st: &mut StudioState) {
    let l = st.lang;
    if let Some(res) = &st.split_result {
        let r = &res.report;
        // Pin wrap width to the column so pills wrap instead of clipping.
        ui.set_max_width(ui.available_width());
        // Fixed 2-per-row layout: never exceeds the 340px column, so nothing clips.
        ui.horizontal(|ui| {
            pill(ui, tr(l, Key::WatertightA), r.watertight_a);
            pill(ui, tr(l, Key::WatertightB), r.watertight_b);
        });
        let rows = [
            [format!("{} {:.3}%", tr(l, Key::VolumeErr), r.volume_error_pct), format!("{} {:.2} mm", tr(l, Key::MinWall), r.min_measured_wall_mm)],
            [format!("{} {:.3} mm", tr(l, Key::CapGap), r.cap_gap_mm), format!("{} {:.2} mm", tr(l, Key::Interlock), r.interlock_depth_mm)],
        ];
        for row in &rows {
            ui.horizontal(|ui| {
                for t in row {
                    status_pill(ui, t, Tone::Neutral);
                }
            });
        }
        status_pill(ui, &format!("{} R {:.2} / A {:.2} mm", tr(l, Key::Clearance), r.measured_radial_clear_mm, r.measured_axial_clear_mm), Tone::Neutral);
        ui.add_space(S8);
        ui.vertical(|ui| {
            for j in &r.joints {
                let sel = st.viewport.selected_joint == Some(j.id);
                if ui.selectable_label(sel, format!("{} {} · {:?} · r{:.1} d{:.1}", tr(l, Key::Joint), j.id, j.kind, j.radius_mm, j.depth_mm)).clicked() {
                    st.viewport.selected_joint = Some(j.id);
                }
            }
            if let Some(j) = r.joints.iter().find(|j| st.viewport.selected_joint == Some(j.id)) {
                let t = format!(
                    "{} {}: r {:.1} · d {:.1} · {} {:.2} · R {:.2} / A {:.2} mm",
                    tr(l, Key::Joint), j.id, j.radius_mm, j.depth_mm, tr(l, Key::MinWall), j.wall_mm,
                    r.measured_radial_clear_mm, r.measured_axial_clear_mm
                );
                ui.label(RichText::new(t).size(FONT_SMALL).color(TEXT_SECONDARY));
            }
        });
    }
}

pub fn show(ui: &mut egui::Ui, st: &mut StudioState) -> TabAction {
    let action;
    if ui.available_width() >= 720.0 {
        // Controls + verification left, viewport right: both visible without scrolling.
        // Explicit child rects: wrapped content can't widen the left column and push the viewport off-screen.
        let total_w = ui.available_width();
        let left_w = 340.0_f32.min(total_w * 0.42);
        let right_w = (total_w - left_w - S12).max(260.0);
        let row_h = (ui.available_height() - 8.0).max(440.0);
        let (outer, _) = ui.allocate_exact_size(egui::vec2(total_w, row_h), egui::Sense::hover());
        let left_rect = egui::Rect::from_min_size(outer.min, egui::vec2(left_w, row_h));
        let right_rect = egui::Rect::from_min_size(egui::pos2(outer.min.x + left_w + S12, outer.min.y), egui::vec2(right_w, row_h));
        let mut left_ui = ui.new_child(egui::UiBuilder::new().max_rect(left_rect));
        let mut right_ui = ui.new_child(egui::UiBuilder::new().max_rect(right_rect));
        left_ui.set_clip_rect(left_rect);
        right_ui.set_clip_rect(right_rect);
        left_ui.set_max_width(left_w);
        action = egui::ScrollArea::vertical()
            .auto_shrink([false; 2])
            .show(&mut left_ui, |ui| {
                let a = controls(ui, st);
                ui.add_space(S12);
                verification(ui, st);
                a
            })
            .inner;
        viewport(&mut right_ui, st, right_w, (row_h - 42.0).max(380.0));
    } else {
        action = controls(ui, st);
        ui.add_space(S12);
        let w = ui.available_width();
        viewport(ui, st, w, 380.0);
        ui.add_space(S8);
        verification(ui, st);
    }
    action
}
