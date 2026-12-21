//! Dark theme with an amber accent.

use egui::{Color32, Rounding, Stroke, Visuals};

pub const ACCENT: Color32 = Color32::from_rgb(255, 166, 43);
pub const ACCENT_DIM: Color32 = Color32::from_rgb(140, 88, 20);
pub const GOOD: Color32 = Color32::from_rgb(80, 200, 120);
pub const WARN: Color32 = Color32::from_rgb(240, 190, 60);
pub const BAD: Color32 = Color32::from_rgb(230, 70, 60);
pub const INFO: Color32 = Color32::from_rgb(90, 170, 240);
pub const SHIELD: Color32 = Color32::from_rgb(80, 200, 235);
pub const MUTED: Color32 = Color32::from_rgb(130, 136, 148);
pub const PANEL_BG: Color32 = Color32::from_rgb(18, 20, 25);
pub const CARD_BG: Color32 = Color32::from_rgb(27, 30, 37);
pub const CARD_STROKE: Color32 = Color32::from_rgb(48, 53, 63);
pub const OFF: Color32 = Color32::from_rgb(55, 58, 66);

pub fn apply(ctx: &egui::Context) {
    let mut v = Visuals::dark();
    v.panel_fill = PANEL_BG;
    v.window_fill = CARD_BG;
    v.extreme_bg_color = Color32::from_rgb(12, 13, 17);
    v.faint_bg_color = Color32::from_rgb(24, 27, 33);
    v.hyperlink_color = ACCENT;
    v.selection.bg_fill = ACCENT_DIM;
    v.selection.stroke = Stroke::new(1.0_f32, ACCENT);
    v.window_rounding = Rounding::same(8.0);

    let r = Rounding::same(5.0);
    v.widgets.noninteractive.rounding = r;
    v.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, CARD_STROKE);
    v.widgets.inactive.rounding = r;
    v.widgets.inactive.weak_bg_fill = Color32::from_rgb(38, 42, 51);
    v.widgets.inactive.bg_fill = Color32::from_rgb(38, 42, 51);
    v.widgets.hovered.rounding = r;
    v.widgets.hovered.weak_bg_fill = Color32::from_rgb(54, 58, 70);
    v.widgets.hovered.bg_stroke = Stroke::new(1.0_f32, ACCENT_DIM);
    v.widgets.active.rounding = r;
    v.widgets.active.weak_bg_fill = ACCENT_DIM;
    v.widgets.active.bg_stroke = Stroke::new(1.0_f32, ACCENT);
    v.widgets.open.rounding = r;
    ctx.set_visuals(v);

    ctx.style_mut(|s| {
        s.spacing.item_spacing = egui::vec2(8.0, 6.0);
        s.spacing.button_padding = egui::vec2(10.0, 4.0);
    });
}

/// Linear red -> amber -> green for a 0..1 ratio where high is good.
pub fn ratio_color(r: f32) -> Color32 {
    if r < 0.25 {
        BAD
    } else if r < 0.5 {
        WARN
    } else {
        GOOD
    }
}
