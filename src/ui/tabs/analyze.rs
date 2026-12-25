use super::{StudioState, TabAction};
use crate::ui::i18n::{archetype_name, color_mode_name, tr, Key};
use crate::ui::theme::*;
use crate::ui::widgets::{panel_card, primary_button, stat_tile, status_pill, Tone};
use eframe::egui::{self, RichText};

const BED_MM: [f64; 3] = [260.0, 260.0, 255.0];

pub fn show(ui: &mut egui::Ui, st: &mut StudioState) -> TabAction {
    let mut action = TabAction::None;
    let l = st.lang;
    if st.current_file.is_none() {
        ui.vertical_centered(|ui| {
            ui.add_space(S24 * 2.0);
            ui.label(RichText::new(tr(st.lang, Key::NoFile)).size(FONT_TITLE).color(TEXT_PRIMARY));
            ui.label(
                RichText::new(tr(st.lang, Key::DropHint)).size(FONT_SMALL).color(TEXT_SECONDARY),
            );
            ui.add_space(S16);
            if primary_button(ui, tr(st.lang, Key::Browse), true, st.reduced_motion) {
                action = TabAction::BrowseFile;
            }
        });
        return action;
    }

    if let (true, Some(a)) = (st.is_3mf, st.analysis.as_ref()) {
        let b = &a.bbox_mm;
        let overhang = a.overhangs.true_overhang_55_65_mm2 + a.overhangs.true_overhang_65_plus_mm2;
        ui.columns(4, |c| {
            stat_tile(&mut c[0], tr(l, Key::Dimensions), &format!("{:.0} x {:.0} x {:.0}", b.x, b.y, b.z), "mm");
            stat_tile(&mut c[1], tr(l, Key::Volume), &format!("{:.1}", a.volume_cm3), "cm³");
            stat_tile(&mut c[2], tr(l, Key::Overhangs), &format!("{overhang:.0}"), "mm²");
            stat_tile(
                &mut c[3],
                tr(l, Key::SwapsPerColor),
                &a.color_analysis.estimated_swaps.to_string(),
                color_mode_name(l, &a.color_analysis.color_mode),
            );
        });
        ui.add_space(S12);
        let cls = &a.classification;
        panel_card(ui, archetype_name(l, cls.archetype), |ui| {
            let tone = if cls.confidence >= 0.7 { Tone::Ok } else { Tone::Warn };
            status_pill(ui, &format!("{:.0}% {}", cls.confidence * 100.0, tr(l, Key::Confidence)), tone);
            ui.add_space(S8);
            for r in &cls.reasons {
                ui.label(RichText::new(format!("• {r}")).size(FONT_SMALL).color(TEXT_SECONDARY));
            }
        });
        ui.add_space(S12);
        let fits = b.x <= BED_MM[0] && b.y <= BED_MM[1] && b.z <= BED_MM[2];
        ui.horizontal(|ui| {
            let (txt, tone) =
                if fits { (tr(l, Key::FitsPlate), Tone::Ok) } else { (tr(l, Key::ExceedsPlate), Tone::Err) };
            status_pill(ui, txt, tone);
            ui.label(RichText::new("260 x 260 x 255 mm").size(FONT_SMALL).color(TEXT_MUTED));
        });
    } else if !st.parts.is_empty() {
        let tris: usize = st.parts.iter().map(|p| p.mesh.t.len()).sum();
        let tight = st.parts.iter().all(|p| p.mesh.is_watertight());
        let (mut lo, mut hi) = (glam::Vec3::splat(f32::MAX), glam::Vec3::splat(f32::MIN));
        for (a, b) in st.parts.iter().filter_map(|p| p.mesh.bbox()) {
            lo = lo.min(a);
            hi = hi.max(b);
        }
        let d = (hi - lo).max(glam::Vec3::ZERO);
        panel_card(ui, tr(l, Key::MeshOnly), |ui| {
            ui.label(
                RichText::new(tr(l, Key::MeshHint))
                    .size(FONT_SMALL)
                    .color(TEXT_SECONDARY),
            );
            ui.add_space(S8);
            ui.horizontal(|ui| {
                ui.label(format!(
                    "{} part(s)  ·  {tris} triangles  ·  {:.0} x {:.0} x {:.0} mm",
                    st.parts.len(),
                    d.x,
                    d.y,
                    d.z
                ));
                let (t, tone) =
                    if tight { (tr(l, Key::Watertight), Tone::Ok) } else { (tr(l, Key::NotWatertight), Tone::Warn) };
                status_pill(ui, t, tone);
            });
        });
    } else {
        ui.label(RichText::new(tr(st.lang, Key::Working)).color(TEXT_SECONDARY));
    }
    action
}
