use eframe::egui::{self, Color32, Rounding, Stroke, Vec2};

pub const BG_BASE: Color32 = Color32::from_rgb(22, 24, 27);
pub const BG_SURFACE: Color32 = Color32::from_rgb(30, 33, 37);
pub const BG_ELEVATED: Color32 = Color32::from_rgb(37, 41, 46);
pub const BORDER_HAIRLINE: Color32 = Color32::from_rgb(42, 46, 51);
pub const BORDER_STRONG: Color32 = Color32::from_rgb(58, 64, 72);
pub const TEXT_PRIMARY: Color32 = Color32::from_rgb(230, 227, 220);
pub const TEXT_SECONDARY: Color32 = Color32::from_rgb(155, 161, 168);
pub const TEXT_MUTED: Color32 = Color32::from_rgb(110, 116, 124);
pub const ACCENT_AMBER: Color32 = Color32::from_rgb(224, 162, 59);
pub const ACCENT_AMBER_HOVER: Color32 = Color32::from_rgb(201, 142, 43);
pub const STATUS_GREEN: Color32 = Color32::from_rgb(63, 185, 124);
pub const STATUS_RED: Color32 = Color32::from_rgb(224, 93, 93);
pub const STATUS_WARN: Color32 = Color32::from_rgb(224, 162, 59);

pub const S4: f32 = 4.0;
pub const S8: f32 = 8.0;
pub const S12: f32 = 12.0;
pub const S16: f32 = 16.0;
pub const S24: f32 = 24.0;

pub const FONT_SMALL: f32 = 13.0;
pub const FONT_BODY: f32 = 15.0;
pub const FONT_TITLE: f32 = 18.0;
pub const FONT_HEADING: f32 = 22.0;

pub const RADIUS: f32 = 4.0;

/// Sets graphite visuals and spacing only; fonts and text styles stay as the caller configured them.
pub fn apply_invora_theme(ctx: &egui::Context) {
    let r = Rounding::same(RADIUS);
    let mut v = egui::Visuals::dark();
    v.window_fill = BG_BASE;
    v.panel_fill = BG_BASE;
    v.faint_bg_color = BG_SURFACE;
    v.extreme_bg_color = BG_BASE;
    v.override_text_color = Some(TEXT_PRIMARY);
    v.selection.bg_fill = ACCENT_AMBER.linear_multiply(0.28);
    v.selection.stroke = Stroke::new(1.0_f32, ACCENT_AMBER);
    v.window_rounding = r;
    v.menu_rounding = r;
    v.window_stroke = Stroke::new(1.0_f32, BORDER_STRONG);
    v.window_shadow = egui::epaint::Shadow::NONE;
    v.popup_shadow = egui::epaint::Shadow::NONE;

    let w = &mut v.widgets;
    for (s, bg, stroke) in [
        (&mut w.noninteractive, BG_SURFACE, BORDER_HAIRLINE),
        (&mut w.inactive, BG_ELEVATED, BORDER_HAIRLINE),
        (&mut w.hovered, BG_ELEVATED, BORDER_STRONG),
        (&mut w.active, BG_BASE, ACCENT_AMBER),
        (&mut w.open, BG_ELEVATED, BORDER_STRONG),
    ] {
        s.bg_fill = bg;
        s.weak_bg_fill = bg;
        s.bg_stroke = Stroke::new(1.0_f32, stroke);
        s.fg_stroke = Stroke::new(1.0_f32, TEXT_PRIMARY);
        s.rounding = r;
        s.expansion = 0.0;
    }

    ctx.style_mut(|st| {
        st.visuals = v;
        st.spacing.item_spacing = Vec2::splat(S8);
        st.spacing.button_padding = Vec2::new(S12, S8 - S4 / 2.0);
    });
}
