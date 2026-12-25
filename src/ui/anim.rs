use eframe::egui;

pub const DEFAULT_DURATION_S: f32 = 0.14;

pub fn ease_out_cubic(t: f32) -> f32 {
    1.0 - (1.0 - t.clamp(0.0, 1.0)).powi(3)
}

/// Animates toward `target`; with `reduced_motion` it snaps immediately.
pub fn animate(
    ctx: &egui::Context,
    id: egui::Id,
    target: f32,
    duration_s: f32,
    reduced_motion: bool,
) -> f32 {
    ctx.animate_value_with_time(id, target, if reduced_motion { 0.0 } else { duration_s })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ease_out_cubic_bounds_and_clamp() {
        assert_eq!(ease_out_cubic(0.0), 0.0);
        assert_eq!(ease_out_cubic(1.0), 1.0);
        assert_eq!(ease_out_cubic(2.0), 1.0);
        assert_eq!(ease_out_cubic(-1.0), 0.0);
        assert!(ease_out_cubic(0.5) > 0.5);
    }
}
