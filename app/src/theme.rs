//! "Holo-HUD" theme: deep-space background, cyan holographic lines, amber highlights,
//! sci-fi fonts (Orbitron / Rajdhani / Share Tech Mono, all SIL OFL).

use std::sync::Arc;

use egui::epaint::{Mesh, Vertex, WHITE_UV};
use egui::{
    Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, LayerId, Painter, Pos2,
    Rect, Stroke, TextStyle, Vec2, Visuals,
};

// ---------------------------------------------------------------- palette

/// Deepest background (window clear color).
pub const BG_DEEP: Color32 = Color32::from_rgb(3, 6, 12);
/// Background gradient top.
pub const BG_TOP: Color32 = Color32::from_rgb(8, 16, 30);
/// Panel fill (slightly translucent so the starfield shows through).
pub const PANEL: Color32 = Color32::from_rgba_premultiplied(8, 17, 30, 225);
/// Raised panel / header strip fill.
pub const PANEL_HI: Color32 = Color32::from_rgba_premultiplied(14, 30, 50, 235);
/// Panel border.
pub const LINE: Color32 = Color32::from_rgb(26, 58, 84);
/// Brighter border / hover.
pub const LINE_BRIGHT: Color32 = Color32::from_rgb(46, 112, 150);

/// Main holographic color.
pub const PRIMARY: Color32 = Color32::from_rgb(62, 230, 255);
pub const PRIMARY_DIM: Color32 = Color32::from_rgb(24, 110, 135);
/// Amber highlight (money, player, emphasis).
pub const ACCENT: Color32 = Color32::from_rgb(255, 178, 62);
pub const ACCENT_DIM: Color32 = Color32::from_rgb(120, 78, 22);

pub const GOOD: Color32 = Color32::from_rgb(60, 240, 160);
pub const WARN: Color32 = Color32::from_rgb(255, 200, 69);
pub const BAD: Color32 = Color32::from_rgb(255, 77, 94);
pub const INFO: Color32 = PRIMARY;
pub const SHIELD: Color32 = Color32::from_rgb(90, 184, 255);
pub const VIOLET: Color32 = Color32::from_rgb(170, 120, 255);

pub const TEXT: Color32 = Color32::from_rgb(196, 222, 238);
pub const TEXT_BRIGHT: Color32 = Color32::from_rgb(236, 249, 255);
pub const MUTED: Color32 = Color32::from_rgb(104, 136, 162);
/// Unlit segment / LED.
pub const OFF: Color32 = Color32::from_rgb(22, 38, 54);

// Legacy names kept for the pages.
pub const PANEL_BG: Color32 = BG_DEEP;
pub const CARD_BG: Color32 = PANEL;
pub const CARD_STROKE: Color32 = LINE;

// ---------------------------------------------------------------- fonts

/// Orbitron: titles, big numbers.
pub fn display() -> FontFamily {
    FontFamily::Name("display".into())
}
/// Rajdhani Bold: emphasized labels.
pub fn bold() -> FontFamily {
    FontFamily::Name("bold".into())
}

pub fn font_display(size: f32) -> FontId {
    FontId::new(size, display())
}
pub fn font_bold(size: f32) -> FontId {
    FontId::new(size, bold())
}
pub fn font_mono(size: f32) -> FontId {
    FontId::monospace(size)
}
pub fn font_body(size: f32) -> FontId {
    FontId::proportional(size)
}

fn install_fonts(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();
    let add = |fonts: &mut FontDefinitions, name: &str, bytes: &'static [u8]| {
        fonts.font_data.insert(name.to_owned(), Arc::new(FontData::from_static(bytes)));
    };
    add(&mut fonts, "orbitron", include_bytes!("../assets/fonts/Orbitron.ttf"));
    add(&mut fonts, "rajdhani", include_bytes!("../assets/fonts/Rajdhani-SemiBold.ttf"));
    add(&mut fonts, "rajdhani-bold", include_bytes!("../assets/fonts/Rajdhani-Bold.ttf"));
    add(&mut fonts, "sharetech", include_bytes!("../assets/fonts/ShareTechMono.ttf"));

    // Keep egui's default fonts as fallbacks (symbols, emoji, accents).
    let defaults_prop = fonts.families.get(&FontFamily::Proportional).cloned().unwrap_or_default();
    let defaults_mono = fonts.families.get(&FontFamily::Monospace).cloned().unwrap_or_default();
    let with = |first: &str, rest: &[String]| {
        let mut v = vec![first.to_owned()];
        v.extend(rest.iter().cloned());
        v
    };
    fonts.families.insert(FontFamily::Proportional, with("rajdhani", &defaults_prop));
    fonts.families.insert(FontFamily::Monospace, with("sharetech", &defaults_mono));
    fonts.families.insert(display(), with("orbitron", &defaults_prop));
    fonts.families.insert(bold(), with("rajdhani-bold", &defaults_prop));
    ctx.set_fonts(fonts);
}

// ---------------------------------------------------------------- style

pub fn apply(ctx: &egui::Context) {
    install_fonts(ctx);

    let mut v = Visuals::dark();
    v.panel_fill = Color32::TRANSPARENT;
    v.window_fill = PANEL_HI;
    v.window_stroke = Stroke::new(1.0, LINE_BRIGHT);
    v.window_corner_radius = CornerRadius::same(2);
    v.extreme_bg_color = Color32::from_rgb(4, 10, 18);
    v.faint_bg_color = Color32::from_rgba_premultiplied(20, 40, 60, 60);
    v.hyperlink_color = PRIMARY;
    v.selection.bg_fill = PRIMARY_DIM;
    v.selection.stroke = Stroke::new(1.0, PRIMARY);
    v.override_text_color = Some(TEXT);
    v.warn_fg_color = WARN;
    v.error_fg_color = BAD;

    let r = CornerRadius::same(2);
    let w = &mut v.widgets;
    w.noninteractive.corner_radius = r;
    w.noninteractive.bg_fill = PANEL;
    w.noninteractive.weak_bg_fill = PANEL;
    w.noninteractive.bg_stroke = Stroke::new(1.0, LINE);
    w.noninteractive.fg_stroke = Stroke::new(1.0, TEXT);

    w.inactive.corner_radius = r;
    w.inactive.bg_fill = Color32::from_rgb(12, 28, 44);
    w.inactive.weak_bg_fill = Color32::from_rgb(12, 28, 44);
    w.inactive.bg_stroke = Stroke::new(1.0, LINE);
    w.inactive.fg_stroke = Stroke::new(1.0, TEXT);

    w.hovered.corner_radius = r;
    w.hovered.bg_fill = Color32::from_rgb(18, 46, 68);
    w.hovered.weak_bg_fill = Color32::from_rgb(18, 46, 68);
    w.hovered.bg_stroke = Stroke::new(1.0, PRIMARY);
    w.hovered.fg_stroke = Stroke::new(1.5, TEXT_BRIGHT);

    w.active.corner_radius = r;
    w.active.bg_fill = PRIMARY_DIM;
    w.active.weak_bg_fill = PRIMARY_DIM;
    w.active.bg_stroke = Stroke::new(1.0, PRIMARY);
    w.active.fg_stroke = Stroke::new(1.5, TEXT_BRIGHT);

    w.open.corner_radius = r;
    w.open.bg_fill = Color32::from_rgb(18, 46, 68);
    w.open.weak_bg_fill = Color32::from_rgb(18, 46, 68);
    w.open.bg_stroke = Stroke::new(1.0, PRIMARY);

    ctx.set_visuals_of(egui::Theme::Dark, v);
    ctx.set_theme(egui::ThemePreference::Dark);

    ctx.all_styles_mut(|s| {
        s.text_styles = [
            (TextStyle::Heading, font_display(20.0)),
            (TextStyle::Body, font_body(16.0)),
            (TextStyle::Button, font_bold(15.5)),
            (TextStyle::Small, font_body(13.0)),
            (TextStyle::Monospace, font_mono(14.5)),
        ]
        .into();
        s.spacing.item_spacing = egui::vec2(8.0, 6.0);
        s.spacing.button_padding = egui::vec2(12.0, 5.0);
        s.spacing.interact_size.y = 24.0;
        s.spacing.scroll.bar_width = 6.0;
        s.spacing.scroll.floating = true;
    });
}

/// Status color for a 0..1 ratio where high is good.
pub fn ratio_color(r: f32) -> Color32 {
    if r < 0.25 {
        BAD
    } else if r < 0.5 {
        WARN
    } else {
        GOOD
    }
}

/// Same hue, scaled alpha (works on opaque colors).
pub fn alpha(c: Color32, a: f32) -> Color32 {
    c.gamma_multiply(a.clamp(0.0, 1.0))
}

/// 0..1 pulse at `hz`, for blinking/glowing effects.
pub fn pulse(time: f64, hz: f64) -> f32 {
    (0.5 + 0.5 * (time * hz * std::f64::consts::TAU).sin()) as f32
}

// ---------------------------------------------------------------- background

/// Paints the deep-space backdrop: vertical gradient, faint holo grid, twinkling starfield,
/// slow horizontal scan line and a vignette. Call once per frame before the panels.
pub fn paint_background(ctx: &egui::Context) {
    let rect = ctx.content_rect();
    let painter = ctx.layer_painter(LayerId::background());
    let time = ctx.input(|i| i.time);

    // Gradient.
    vertical_gradient(&painter, rect, BG_TOP, BG_DEEP);

    // Grid (perspective-free, very faint).
    let grid = Color32::from_rgba_unmultiplied(62, 230, 255, 7);
    let step = 48.0;
    let mut x = rect.left() - (rect.left() % step);
    while x < rect.right() {
        painter.line_segment([Pos2::new(x, rect.top()), Pos2::new(x, rect.bottom())], Stroke::new(1.0, grid));
        x += step;
    }
    let mut y = rect.top() - (rect.top() % step);
    while y < rect.bottom() {
        painter.line_segment([Pos2::new(rect.left(), y), Pos2::new(rect.right(), y)], Stroke::new(1.0, grid));
        y += step;
    }

    // Stars: deterministic pseudo-random positions, twinkling alpha.
    let mut seed: u32 = 0x9E37_79B9;
    let mut rnd = || {
        seed ^= seed << 13;
        seed ^= seed >> 17;
        seed ^= seed << 5;
        (seed as f32) / (u32::MAX as f32)
    };
    let count = ((rect.width() * rect.height()) / 5200.0) as usize;
    for _ in 0..count.min(600) {
        let p = Pos2::new(rect.left() + rnd() * rect.width(), rect.top() + rnd() * rect.height());
        let size = 0.4 + rnd() * rnd() * 1.4;
        let phase = rnd() as f64 * 10.0;
        let speed = 0.2 + rnd() as f64 * 0.8;
        let tw = 0.35 + 0.65 * pulse(time + phase, speed * 0.3);
        let tint = if rnd() > 0.85 { Color32::from_rgb(160, 220, 255) } else { Color32::WHITE };
        painter.circle_filled(p, size, alpha(tint, 0.15 + 0.55 * tw * size / 1.8));
    }

    // Slow scan line.
    let period = 9.0;
    let t = ((time % period) / period) as f32;
    let sy = rect.top() + t * rect.height();
    let band = Rect::from_min_max(Pos2::new(rect.left(), sy - 40.0), Pos2::new(rect.right(), sy));
    vertical_gradient(&painter, band, Color32::TRANSPARENT, Color32::from_rgba_unmultiplied(62, 230, 255, 10));

    // Vignette (top/bottom darkening).
    let h = rect.height() * 0.18;
    vertical_gradient(
        &painter,
        Rect::from_min_size(rect.left_top(), Vec2::new(rect.width(), h)),
        Color32::from_rgba_unmultiplied(0, 0, 0, 90),
        Color32::TRANSPARENT,
    );
    vertical_gradient(
        &painter,
        Rect::from_min_max(Pos2::new(rect.left(), rect.bottom() - h), rect.right_bottom()),
        Color32::TRANSPARENT,
        Color32::from_rgba_unmultiplied(0, 0, 0, 110),
    );
}

/// Fills `rect` with a top→bottom gradient.
pub fn vertical_gradient(painter: &Painter, rect: Rect, top: Color32, bottom: Color32) {
    let mut mesh = Mesh::default();
    let i = mesh.vertices.len() as u32;
    mesh.vertices.push(Vertex { pos: rect.left_top(), uv: WHITE_UV, color: top });
    mesh.vertices.push(Vertex { pos: rect.right_top(), uv: WHITE_UV, color: top });
    mesh.vertices.push(Vertex { pos: rect.right_bottom(), uv: WHITE_UV, color: bottom });
    mesh.vertices.push(Vertex { pos: rect.left_bottom(), uv: WHITE_UV, color: bottom });
    mesh.indices.extend_from_slice(&[i, i + 1, i + 2, i, i + 2, i + 3]);
    painter.add(mesh);
}

/// Fills `rect` with a left→right gradient.
pub fn horizontal_gradient(painter: &Painter, rect: Rect, left: Color32, right: Color32) {
    let mut mesh = Mesh::default();
    mesh.vertices.push(Vertex { pos: rect.left_top(), uv: WHITE_UV, color: left });
    mesh.vertices.push(Vertex { pos: rect.right_top(), uv: WHITE_UV, color: right });
    mesh.vertices.push(Vertex { pos: rect.right_bottom(), uv: WHITE_UV, color: right });
    mesh.vertices.push(Vertex { pos: rect.left_bottom(), uv: WHITE_UV, color: left });
    mesh.indices.extend_from_slice(&[0, 1, 2, 0, 2, 3]);
    painter.add(mesh);
}
