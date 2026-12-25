use super::{StudioState, TabAction};
use crate::ui::i18n::{tr, Key};
use crate::ui::theme::*;
use crate::ui::widgets::{field_row, panel_card, primary_button, secondary_button, status_pill, Tone};
use eframe::egui::{self, RichText};

pub fn show(ui: &mut egui::Ui, st: &mut StudioState) -> TabAction {
    let mut action = TabAction::None;
    let rm = st.reduced_motion;
    let l = st.lang;
    panel_card(ui, tr(l, Key::CrealityPrint), |ui| {
        let (t, tone) = if st.env.installed { (tr(l, Key::Installed), Tone::Ok) } else { (tr(l, Key::NotFound), Tone::Err) };
        status_pill(ui, t, tone);
        ui.add_space(S8);
        let dir = |p: &std::path::Path| p.display().to_string();
        field_row(ui, tr(l, Key::VersionDir), |ui| {
            ui.label(RichText::new(st.env.ver_dir.as_deref().map_or("-".into(), dir)).size(FONT_SMALL));
        });
        for u in &st.env.user_dirs {
            field_row(ui, tr(l, Key::UserDir), |ui| ui.label(RichText::new(dir(u)).size(FONT_SMALL)));
        }
    });

    ui.add_space(S12);
    ui.checkbox(&mut st.overwrite, tr(l, Key::Overwrite));
    ui.add_space(S8);
    let ready = st.env.installed && st.bundle.is_some();
    let exportable = st.bundle.is_some();
    ui.horizontal_wrapped(|ui| {
        if primary_button(ui, tr(l, Key::InstallProcess), ready, rm) {
            action = TabAction::InstallProcess;
        }
        if primary_button(ui, tr(l, Key::InstallFilament), ready, rm) {
            action = TabAction::InstallFilament;
        }
        if secondary_button(ui, tr(l, Key::ExportNext), exportable && st.is_3mf, rm) {
            action = TabAction::ExportPresetNext;
        }
        if secondary_button(ui, tr(l, Key::SaveJsonAs), exportable, rm) {
            action = TabAction::ExportPresetAs;
        }
    });

    if let Some(p) = &st.last_output_path {
        ui.add_space(S12);
        ui.horizontal(|ui| {
            ui.label(RichText::new(p.display().to_string()).size(FONT_SMALL).color(TEXT_SECONDARY));
            if secondary_button(ui, tr(l, Key::Reveal), true, rm) {
                action = TabAction::RevealLastOutput;
            }
        });
        ui.label(RichText::new(tr(l, Key::Restart)).size(FONT_SMALL).color(STATUS_WARN));
    }
    action
}
