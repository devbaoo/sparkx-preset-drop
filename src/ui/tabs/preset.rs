use super::{StudioState, TabAction};
use crate::ui::i18n::{archetype_name, color_mode_name, tr, Key};
use crate::ui::theme::*;
use crate::ui::widgets::{field_row, panel_card, status_pill, Tone};
use eframe::egui::{self, RichText, ScrollArea, TextEdit};
use invora_print_studio::{
    BrimOverride, LayerHeightChoice, Material, OrientationMode, SupportInterfaceMaterial,
    SupportModeOverride, ToggleOverride,
};

fn combo<T: Copy + PartialEq>(
    ui: &mut egui::Ui,
    id: &str,
    cur: &mut T,
    items: &[T],
    label: impl Fn(T) -> String,
) -> bool {
    let mut changed = false;
    egui::ComboBox::from_id_salt(id).selected_text(label(*cur)).width(260.0).show_ui(ui, |ui| {
        for &it in items {
            changed |= ui.selectable_value(cur, it, label(it)).changed();
        }
    });
    changed
}

fn toggle_label(t: ToggleOverride) -> String {
    format!("{t:?}")
}

pub fn show(ui: &mut egui::Ui, st: &mut StudioState) -> TabAction {
    let mut changed = false;
    let l = st.lang;
    let r = &mut st.req;
    panel_card(ui, tr(l, Key::PresetOptions), |ui| {
        field_row(ui, tr(l, Key::Material), |ui| {
            ui.horizontal_wrapped(|ui| {
                for m in Material::ALL {
                    changed |= ui.selectable_value(&mut r.material, m, m.display_name()).changed();
                }
            });
        });
        field_row(ui, tr(l, Key::LayerHeight), |ui| {
            changed |= combo(ui, "lh", &mut r.layer_height, &LayerHeightChoice::ALL, |v| v.label().into());
        });
        field_row(ui, tr(l, Key::SupportOverride), |ui| {
            changed |= combo(ui, "sup", &mut r.support_mode, &SupportModeOverride::ALL, |v| v.label().into());
        });
        field_row(ui, tr(l, Key::SupportInterface), |ui| {
            changed |= combo(ui, "sif", &mut r.support_interface_material, &SupportInterfaceMaterial::ALL, |v| {
                v.label().into()
            });
            if r.support_interface_material != SupportInterfaceMaterial::Same {
                let mut slot = r.support_interface_filament_slot.unwrap_or(2);
                ui.label(RichText::new("CFS slot").size(FONT_SMALL).color(TEXT_SECONDARY));
                if ui.add(egui::DragValue::new(&mut slot).range(1..=4)).changed() {
                    r.support_interface_filament_slot = Some(slot);
                    changed = true;
                }
            }
        });
        field_row(ui, tr(l, Key::Orientation), |ui| {
            changed |= combo(ui, "ori", &mut r.orientation_mode, &OrientationMode::ALL, |v| v.label().into());
        });
        field_row(ui, tr(l, Key::Brim), |ui| {
            let items = [
                BrimOverride::Auto,
                BrimOverride::NoBrim,
                BrimOverride::OuterOnly,
                BrimOverride::AutoBrim,
                BrimOverride::BrimEars,
                BrimOverride::OuterAndInner,
            ];
            changed |= combo(ui, "brim", &mut r.brim_override, &items, |v| {
                v.as_str().unwrap_or("auto").to_string()
            });
        });
        let tog = [ToggleOverride::Auto, ToggleOverride::On, ToggleOverride::Off];
        field_row(ui, tr(l, Key::Ironing), |ui| changed |= combo(ui, "iron", &mut r.ironing, &tog, toggle_label));
        field_row(ui, tr(l, Key::ScarfSeam), |ui| changed |= combo(ui, "scarf", &mut r.scarf_seam, &tog, toggle_label));
        field_row(ui, tr(l, Key::LightGuard), |ui| changed |= ui.checkbox(&mut r.light_colors, "").changed());
        field_row(ui, tr(l, Key::BatchQty), |ui| {
            changed |= ui.add(egui::DragValue::new(&mut r.batch_qty).range(1..=999)).changed();
        });
        field_row(ui, tr(l, Key::PresetName), |ui| {
            if ui.add(TextEdit::singleline(&mut st.preset_name_input).desired_width(260.0)).changed() {
                r.preset_name = Some(st.preset_name_input.trim().to_string()).filter(|s| !s.is_empty());
                changed = true;
            }
        });
    });

    ui.add_space(S12);
    if let Some(e) = &st.gen_error {
        status_pill(ui, e, Tone::Err);
    }
    if let Some(b) = &st.bundle {
        let e = &b.effective;
        panel_card(ui, tr(l, Key::EffectiveSettings), |ui| {
            ui.horizontal(|ui| {
                let (t, tone) = if b.validation.valid { (tr(l, Key::Pass), Tone::Ok) } else { (tr(l, Key::Fail), Tone::Err) };
                status_pill(ui, t, tone);
                ui.label(RichText::new(&e.preset_name).size(FONT_SMALL).color(TEXT_PRIMARY));
            });
            let rows = [
                (tr(l, Key::Archetype), archetype_name(l, e.archetype).to_string()),
                (tr(l, Key::LayerHeight), format!("{} mm", e.layer_height_mm)),
                (tr(l, Key::SupportOverride), e.support_mode.clone()),
                (tr(l, Key::Brim), format!("{} ({} mm)", e.brim_type, e.brim_width_mm)),
                (tr(l, Key::WallsInfill), format!("{} loops · {} {}%", e.wall_loops, e.infill_pattern, e.infill_density_pct)),
                (tr(l, Key::Color), format!("{} · ~{} swaps", color_mode_name(l, &e.color_mode), e.estimated_swaps)),
            ];
            for (k, v) in rows {
                field_row(ui, k, |ui| ui.label(RichText::new(v).size(FONT_SMALL).color(TEXT_PRIMARY)));
            }
            for msg in b.validation.errors.iter().chain(&b.validation.warnings).chain(&b.warnings) {
                ui.label(RichText::new(format!("! {msg}")).size(FONT_SMALL).color(STATUS_WARN));
            }
        });
        ui.add_space(S12);
        let c = &b.companion_checks;
        panel_card(ui, tr(l, Key::CompanionChecks), |ui| {
            for (title, items) in [
                (tr(l, Key::CkFilament), &c.filament_tab),
                (tr(l, Key::CkBed), &c.bed_and_plate),
                (tr(l, Key::CkCfs), &c.cfs_and_multicolor),
                (tr(l, Key::CkPost), &c.post_print),
            ] {
                if items.is_empty() {
                    continue;
                }
                ui.label(RichText::new(title).size(FONT_SMALL).color(TEXT_SECONDARY).strong());
                for i in items {
                    ui.label(RichText::new(format!("☐ {i}")).size(FONT_SMALL).color(TEXT_PRIMARY));
                }
            }
        });
        ui.add_space(S12);
        panel_card(ui, tr(l, Key::PresetJson), |ui| {
            ui.add(TextEdit::singleline(&mut st.json_filter).hint_text(tr(l, Key::FilterHint)).desired_width(260.0));
            let q = st.json_filter.trim().to_lowercase();
            ScrollArea::vertical().max_height(300.0).show(ui, |ui| {
                for line in b.preset_json_pretty.lines().filter(|x| q.is_empty() || x.to_lowercase().contains(&q)) {
                    ui.label(RichText::new(line).monospace().size(FONT_SMALL).color(TEXT_SECONDARY));
                }
            });
        });
    }
    if changed { TabAction::RegeneratePreset } else { TabAction::None }
}
