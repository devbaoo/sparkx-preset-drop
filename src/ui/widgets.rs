use super::anim::{animate, DEFAULT_DURATION_S};
use super::theme::*;
use eframe::egui::{
    self, Align2, Color32, FontId, Frame, Margin, Response, RichText, Rounding, Sense, Stroke, Ui,
    Vec2,
};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Tone {
    Ok,
    Warn,
    Err,
    Neutral,
}

fn lerp_color(a: Color32, b: Color32, t: f32) -> Color32 {
    let m = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
    Color32::from_rgb(m(a.r(), b.r()), m(a.g(), b.g()), m(a.b(), b.b()))
}

/// Colors: (rest, hover, press, ink, border). Press insets the rect 0.5..1.0px over 80 ms.
/// Click, or Enter/Space while focused (raw `allocate_exact_size` only reacts to the pointer).
pub fn clicked_or_key(ui: &Ui, resp: &Response) -> bool {
    resp.clicked() || (resp.has_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter) || i.key_pressed(egui::Key::Space)))
}

fn button(
    ui: &mut Ui,
    label: &str,
    enabled: bool,
    reduced_motion: bool,
    (rest, hover, press, ink, border): (Color32, Color32, Color32, Color32, Color32),
) -> bool {
    let font = FontId::proportional(FONT_SMALL);
    let galley = ui.painter().layout_no_wrap(label.to_owned(), font.clone(), ink);
    let size = galley.size() + Vec2::new(S16 * 2.0, S12);
    let sense = if enabled { Sense::click() } else { Sense::hover() };
    let (rect, resp) = ui.allocate_exact_size(size, sense);
    let id = resp.id;
    let hov = animate(
        ui.ctx(),
        id.with("h"),
        (enabled && resp.hovered()) as u8 as f32,
        DEFAULT_DURATION_S,
        reduced_motion,
    );
    let prs = animate(
        ui.ctx(),
        id.with("p"),
        (enabled && resp.is_pointer_button_down_on()) as u8 as f32,
        0.08,
        reduced_motion,
    );
    let fill = lerp_color(lerp_color(rest, hover, hov), press, prs);
    let r = rect.shrink(if prs > 0.0 { 0.5 + 0.5 * prs } else { 0.0 });
    let (fill, ink, border) = if enabled {
        (fill, ink, border)
    } else {
        (BG_SURFACE, TEXT_MUTED, BORDER_HAIRLINE)
    };
    let p = ui.painter();
    p.rect(r, Rounding::same(RADIUS), fill, Stroke::new(1.0_f32, border));
    p.text(r.center(), Align2::CENTER_CENTER, label, font, ink);
    if resp.has_focus() {
        p.rect_stroke(rect.expand(2.0), Rounding::same(RADIUS + 2.0), Stroke::new(2.0_f32, ACCENT_AMBER));
    }
    enabled && clicked_or_key(ui, &resp)
}

pub fn primary_button(ui: &mut Ui, label: &str, enabled: bool, reduced_motion: bool) -> bool {
    let press = lerp_color(ACCENT_AMBER_HOVER, BG_BASE, 0.25);
    button(
        ui,
        label,
        enabled,
        reduced_motion,
        (ACCENT_AMBER, ACCENT_AMBER_HOVER, press, BG_BASE, ACCENT_AMBER),
    )
}

pub fn secondary_button(ui: &mut Ui, label: &str, enabled: bool, reduced_motion: bool) -> bool {
    button(
        ui,
        label,
        enabled,
        reduced_motion,
        (BG_ELEVATED, BG_SURFACE, BG_BASE, TEXT_PRIMARY, BORDER_STRONG),
    )
}

pub fn stat_tile(ui: &mut Ui, label: &str, value: &str, unit_or_sub: &str) {
    Frame::none()
        .fill(BG_SURFACE)
        .stroke(Stroke::new(1.0_f32, BORDER_HAIRLINE))
        .rounding(Rounding::same(RADIUS))
        .inner_margin(Margin::same(S12))
        .show(ui, |ui| {
            ui.label(RichText::new(label).size(FONT_SMALL).color(TEXT_SECONDARY));
            ui.horizontal(|ui| {
                ui.label(RichText::new(value).size(FONT_HEADING).color(TEXT_PRIMARY));
                if !unit_or_sub.is_empty() {
                    ui.label(RichText::new(unit_or_sub).size(FONT_SMALL).color(TEXT_MUTED));
                }
            });
        });
}

pub fn field_row<R>(ui: &mut Ui, label: &str, add_contents: impl FnOnce(&mut Ui) -> R) -> R {
    ui.horizontal_wrapped(|ui| {
        ui.add_sized(
            [108.0, 20.0],
            egui::Label::new(RichText::new(label).size(FONT_SMALL).color(TEXT_SECONDARY)),
        );
        add_contents(ui)
    })
    .inner
}

pub fn status_pill(ui: &mut Ui, text: &str, tone: Tone) -> Response {
    let c = match tone {
        Tone::Ok => STATUS_GREEN,
        Tone::Warn => STATUS_WARN,
        Tone::Err => STATUS_RED,
        Tone::Neutral => TEXT_SECONDARY,
    };
    Frame::none()
        .fill(c.linear_multiply(0.14))
        .stroke(Stroke::new(1.0_f32, c.linear_multiply(0.5)))
        .rounding(Rounding::same(RADIUS))
        .inner_margin(Margin::symmetric(S8, S4 / 2.0))
        .show(ui, |ui| ui.add(egui::Label::new(RichText::new(text).size(FONT_SMALL).color(c)).extend()))
        .response
}

pub fn panel_card<R>(ui: &mut Ui, title: &str, add_contents: impl FnOnce(&mut Ui) -> R) -> R {
    Frame::none()
        .fill(BG_SURFACE)
        .stroke(Stroke::new(1.0_f32, BORDER_HAIRLINE))
        .rounding(Rounding::same(RADIUS))
        .inner_margin(Margin::same(S16))
        .show(ui, |ui| {
            ui.label(RichText::new(title).size(FONT_BODY).color(TEXT_PRIMARY).strong());
            ui.add_space(S8);
            add_contents(ui)
        })
        .inner
}
