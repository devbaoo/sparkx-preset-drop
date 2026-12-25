use super::{StudioState, TabAction};
use crate::ui::i18n::{tr, Key};
use crate::ui::theme::*;
use crate::ui::widgets::{field_row, panel_card, secondary_button, stat_tile, status_pill, Tone};
use eframe::egui::{self, RichText, TextEdit};
use invora_print_studio::{
    compute_cost_breakdown, filament_catalog, CostEstimate, CostSource, EvnTariff, SlicerKind, EVN_TARIFF_EFFECTIVE,
};

/// Tier number; 0 = commercial.
const TARIFFS: [(EvnTariff, u8); 6] = [
    (EvnTariff::Tier1, 1),
    (EvnTariff::Tier2, 2),
    (EvnTariff::Tier3, 3),
    (EvnTariff::Tier4, 4),
    (EvnTariff::Tier5, 5),
    (EvnTariff::Commercial, 0),
];

/// Heuristic for meshes with no slice; same constants as the CLI path in main.rs.
pub(crate) fn mesh_estimate(st: &StudioState) -> Option<CostEstimate> {
    const FILL: f64 = 0.35;
    const FLOW_MM3_S: f64 = 9.2;
    if st.parts.is_empty() {
        return None;
    }
    let (q, mat) = (st.req.batch_qty.max(1), st.req.material);
    let vol: f64 = st.parts.iter().map(|p| p.mesh.volume_mm3().abs()).sum();
    let g = vol * FILL / 1000.0 * mat.density_g_cm3() * q as f64;
    let min = vol * FILL * q as f64 / FLOW_MM3_S / 60.0;
    Some(CostEstimate {
        material: mat.display_name().into(),
        layer_height_mm: 0.2,
        batch_qty: q,
        part_g: g,
        support_g: 0.0,
        purge_g: 0.0,
        total_g: g,
        per_unit_g: g / q as f64,
        waste_pct: 0.0,
        extrusion_minutes: min,
        cfs_swap_minutes: 0.0,
        total_print_minutes: min,
        total_print_hours: min / 60.0,
        total_cost_vnd: g / 1000.0 * st.prices.price_per_kg(mat),
        cost_per_unit_vnd: g / q as f64 / 1000.0 * st.prices.price_per_kg(mat),
        warnings: vec![],
    })
}

fn vnd(v: f64) -> String {
    format!("{v:.0}")
}

pub fn show(ui: &mut egui::Ui, st: &mut StudioState) -> TabAction {
    let mut action = TabAction::None;
    let rm = st.reduced_motion;
    let l = st.lang;
    panel_card(ui, tr(l, Key::SlicerCli), |ui| {
        ui.horizontal(|ui| match &st.slicer_bin {
            Some(b) => {
                let n = match b.kind {
                    SlicerKind::OrcaSlicer => "OrcaSlicer",
                    SlicerKind::BambuStudio => "Bambu Studio",
                    SlicerKind::PrusaSlicer => "PrusaSlicer",
                };
                ui.label(RichText::new(format!("{n} · {}", b.path.display())).size(FONT_SMALL).color(TEXT_PRIMARY));
                let ready = st.current_file.is_some() && !st.slicer_running;
                if secondary_button(ui, if st.slicer_running { tr(l, Key::Slicing) } else { tr(l, Key::SliceCli) }, ready, rm) {
                    action = TabAction::RunSlicerCost;
                }
            }
            None => {
                ui.label(RichText::new(tr(l, Key::GuiOnly)).size(FONT_SMALL).color(TEXT_SECONDARY));
            }
        });
    });
    ui.add_space(S12);

    panel_card(ui, tr(l, Key::PowerTariff), |ui| {
        ui.label(RichText::new(format!("{} {EVN_TARIFF_EFFECTIVE}", tr(l, Key::EvnTariffEffective))).size(FONT_SMALL).color(TEXT_MUTED));
        field_row(ui, tr(l, Key::PrinterWatts), |ui| {
            ui.add(egui::Slider::new(&mut st.power.printer_watts, 50.0..=700.0).suffix(" W"));
            ui.label(RichText::new(tr(l, Key::SteadyAvg)).size(FONT_SMALL).color(TEXT_MUTED));
        });
        field_row(ui, tr(l, Key::Tariff), |ui| {
            ui.horizontal_wrapped(|ui| {
                for (t, n) in TARIFFS {
                    let name = if n == 0 { tr(l, Key::Commercial).to_string() } else { format!("{} {n}", tr(l, Key::Tier)) };
                    ui.selectable_value(&mut st.power.tariff, t, format!("{name} ({:.0})", t.vnd_per_kwh()));
                }
                let custom = matches!(st.power.tariff, EvnTariff::Custom(_));
                if ui.selectable_label(custom, tr(l, Key::Custom)).clicked() && !custom {
                    st.power.tariff = EvnTariff::Custom(st.power.tariff.vnd_per_kwh());
                }
                if let EvnTariff::Custom(r) = &mut st.power.tariff {
                    ui.add(egui::DragValue::new(r).range(0.0..=20000.0).suffix(" VND/kWh"));
                }
            });
        });
        field_row(ui, "VAT", |ui| {
            for v in [8.0, 10.0] {
                ui.selectable_value(&mut st.power.vat_pct, v, format!("{v:.0}%"));
            }
            ui.label(RichText::new(tr(l, Key::Custom)).size(FONT_SMALL).color(TEXT_SECONDARY));
            ui.add(egui::DragValue::new(&mut st.power.vat_pct).range(0.0..=30.0).suffix(" %"));
        });
    });
    ui.add_space(S12);

    let material = st.req.material;
    let est = st.bundle.as_ref().and_then(|b| b.cost_estimate.clone()).or_else(|| mesh_estimate(st).filter(|_| st.bundle.is_none()));
    if let Some(est) = &est {
        let cb = compute_cost_breakdown(est, material, None, &st.prices, &st.calibration, st.slicer_metrics.as_ref(), &st.power);
        let (badge, tone) = match cb.source {
            CostSource::Slicer => (tr(l, Key::SrcSlicer), Tone::Ok),
            CostSource::SlicerMetadata3mf => (tr(l, Key::Src3mf), Tone::Ok),
            CostSource::Calibrated => (tr(l, Key::SrcCalibrated), Tone::Ok),
            CostSource::Estimate => (tr(l, Key::SrcEstimate), Tone::Warn),
        };
        panel_card(ui, tr(l, Key::CostBreakdown), |ui| {
            ui.horizontal(|ui| {
                status_pill(ui, badge, tone);
                ui.label(RichText::new(&cb.source_detail).size(FONT_SMALL).color(TEXT_SECONDARY));
            });
            let tiles = [
                (tr(l, Key::FilamentMass), format!("{:.1}", cb.filament_g), "g".to_string()),
                (tr(l, Key::PrintTime), format!("{:.2}", cb.print_hours), "h".to_string()),
                (tr(l, Key::FilamentCost), vnd(cb.filament_vnd), "VND".to_string()),
                (tr(l, Key::Electricity), format!("{:.2} kWh", cb.kwh), format!("{} VND", vnd(cb.power_vnd))),
                (tr(l, Key::TotalCost), vnd(cb.total_vnd), "VND".to_string()),
                (tr(l, Key::PerUnit), vnd(cb.per_unit_vnd), "VND".to_string()),
            ];
            let per_row = if ui.available_width() < 600.0 { 2 } else { 3 };
            for row in tiles.chunks(per_row) {
                ui.columns(per_row, |c| {
                    for (col, (k, v, u)) in c.iter_mut().zip(row) {
                        stat_tile(col, k, v, u);
                    }
                });
            }
        });
    } else {
        ui.label(RichText::new(tr(l, Key::CostHint)).size(FONT_SMALL).color(TEXT_SECONDARY));
    }
    ui.add_space(S12);

    panel_card(ui, tr(l, Key::FilamentPrices), |ui| {
        for s in filament_catalog() {
            ui.horizontal(|ui| {
                let color = if s.material == material { ACCENT_AMBER } else { TEXT_PRIMARY };
                ui.add_sized([140.0, 20.0], egui::Label::new(RichText::new(s.name).size(FONT_SMALL).color(color)));
                let mut p = st.prices.price_per_kg(s.material);
                if ui.add(egui::DragValue::new(&mut p).range(0.0..=2_000_000.0).speed(1000.0)).changed() {
                    st.prices.set(s.material, p);
                }
                let range = if s.min_vnd_per_kg == s.max_vnd_per_kg {
                    format!("{}k", s.min_vnd_per_kg / 1000.0)
                } else {
                    format!("{}k-{}k", s.min_vnd_per_kg / 1000.0, s.max_vnd_per_kg / 1000.0)
                };
                ui.label(RichText::new(format!("{} {range}", tr(l, Key::VnMarket))).size(FONT_SMALL).color(TEXT_MUTED));
            });
        }
        if secondary_button(ui, tr(l, Key::SavePrices), true, rm) {
            action = TabAction::SavePrices;
        }
    });
    ui.add_space(S12);

    panel_card(ui, tr(l, Key::Calibration), |ui| {
        field_row(ui, tr(l, Key::ActualGrams), |ui| ui.add(TextEdit::singleline(&mut st.actual_g_input).desired_width(100.0)));
        field_row(ui, tr(l, Key::ActualHours), |ui| ui.add(TextEdit::singleline(&mut st.actual_h_input).desired_width(100.0)));
        let g = st.actual_g_input.trim().parse::<f64>().ok().filter(|v| *v > 0.0);
        let h = st.actual_h_input.trim().parse::<f64>().ok().filter(|v| *v > 0.0);
        let ready = g.is_some() && h.is_some();
        if secondary_button(ui, tr(l, Key::RecordActual), ready, rm) {
            if let (Some(actual_g), Some(actual_h)) = (g, h) {
                action = TabAction::RecordActuals { actual_g, actual_h };
            }
        }
    });
    action
}
