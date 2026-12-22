//! "Holo-HUD" theme: deep-space background, cyan holographic lines, amber highlights,
//! sci-fi fonts (Orbitron / Rajdhani / Share Tech Mono, all SIL OFL).

use std::cell::Cell;
use std::sync::Arc;

use egui::epaint::{Mesh, Vertex, WHITE_UV};
use sc_core::i18n::tr;
use sc_core::{AppConfig, ThemeId};
use egui::{
    Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, LayerId, Painter, Pos2,
    Rect, Stroke, TextStyle, Vec2, Visuals,
};

// ---------------------------------------------------------------- palette

/// Colors of a theme. Status colors (good / warn / bad) are the same everywhere.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Palette {
    bg_deep: Color32,
    bg_top: Color32,
    panel: Color32,
    panel_hi: Color32,
    line: Color32,
    line_bright: Color32,
    primary: Color32,
    primary_dim: Color32,
    accent: Color32,
    shield: Color32,
    violet: Color32,
    text: Color32,
    text_bright: Color32,
    muted: Color32,
    off: Color32,
    /// Channel weights of the dark surfaces; None keeps the original deep blue.
    tint: Option<[f32; 3]>,
    background_fx: bool,
}

/// The original cyan and amber look.
const HOLO: Palette = Palette {
    bg_deep: Color32::from_rgb(3, 6, 12),
    bg_top: Color32::from_rgb(8, 16, 30),
    panel: Color32::from_rgba_premultiplied(8, 17, 30, 225),
    panel_hi: Color32::from_rgba_premultiplied(14, 30, 50, 235),
    line: Color32::from_rgb(26, 58, 84),
    line_bright: Color32::from_rgb(46, 112, 150),
    primary: Color32::from_rgb(62, 230, 255),
    primary_dim: Color32::from_rgb(24, 110, 135),
    accent: Color32::from_rgb(255, 178, 62),
    shield: Color32::from_rgb(90, 184, 255),
    violet: Color32::from_rgb(170, 120, 255),
    text: Color32::from_rgb(196, 222, 238),
    text_bright: Color32::from_rgb(236, 249, 255),
    muted: Color32::from_rgb(104, 136, 162),
    off: Color32::from_rgb(22, 38, 54),
    tint: None,
    background_fx: true,
};

thread_local!(static CURRENT: Cell<Palette> = const { Cell::new(HOLO) });

fn mix(a: [u8; 3], b: [u8; 3], t: f32) -> Color32 {
    let m = |i: usize| (f32::from(a[i]) * (1.0 - t) + f32::from(b[i]) * t).round() as u8;
    Color32::from_rgb(m(0), m(1), m(2))
}

/// Dark surface color `(r, g, b)` with the hue of a theme and the same brightness.
fn tinted(tint: [f32; 3], r: u8, g: u8, b: u8, a: u8) -> Color32 {
    let v = (f32::from(r) + f32::from(g) + f32::from(b)) / 3.0;
    let c = |k: f32| (v * k).round().min(f32::from(a)) as u8;
    Color32::from_rgba_premultiplied(c(tint[0]), c(tint[1]), c(tint[2]), a)
}

impl Palette {
    /// Builds a whole palette from its main and highlight colors.
    fn from_colors(primary: [u8; 3], accent: [u8; 3]) -> Self {
        // Surfaces take a third of the main hue on top of a neutral dark.
        let sum = primary.iter().map(|c| f32::from(*c)).sum::<f32>().max(1.0);
        let tint = primary.map(|c| 0.55 + 0.45 * 3.0 * f32::from(c) / sum);
        let t = |r, g, b, a| tinted(tint, r, g, b, a);
        let black = [6, 8, 12];
        Self {
            bg_deep: t(3, 6, 12, 255),
            bg_top: t(8, 16, 30, 255),
            panel: t(8, 17, 30, 225),
            panel_hi: t(14, 30, 50, 235),
            line: mix(black, primary, 0.27),
            line_bright: mix(black, primary, 0.52),
            primary: mix(primary, primary, 0.0),
            primary_dim: mix(black, primary, 0.45),
            accent: mix(accent, accent, 0.0),
            text: mix([212, 220, 228], primary, 0.12),
            text_bright: mix([246, 250, 255], primary, 0.05),
            muted: mix([126, 134, 144], primary, 0.18),
            off: t(22, 38, 54, 255),
            tint: Some(tint),
            ..HOLO
        }
    }

    fn of(cfg: &AppConfig) -> Self {
        let mut p = match cfg.theme {
            ThemeId::Holo => HOLO,
            ThemeId::Custom => Self::from_colors(cfg.custom_primary, cfg.custom_accent),
            id => {
                let (primary, accent) = swatch(id);
                Self::from_colors(primary, accent)
            }
        };
        p.background_fx = cfg.background_fx;
        if cfg.high_contrast {
            let [r, g, b, _] = p.panel.to_array();
            p.panel = Color32::from_rgb(r, g, b);
            let [r, g, b, _] = p.panel_hi.to_array();
            p.panel_hi = Color32::from_rgb(r, g, b);
            p.muted = p.muted.lerp_to_gamma(Color32::WHITE, 0.35);
            p.text = p.text.lerp_to_gamma(Color32::WHITE, 0.5);
        }
        p
    }
}

/// Main and highlight colors of a built-in theme.
pub fn swatch(id: ThemeId) -> ([u8; 3], [u8; 3]) {
    match id {
        ThemeId::Holo | ThemeId::Custom => ([62, 230, 255], [255, 178, 62]),
        ThemeId::Amber => ([255, 158, 54], [92, 214, 232]),
        ThemeId::Emerald => ([96, 226, 142], [226, 190, 120]),
        ThemeId::Platinum => ([206, 222, 240], [232, 190, 104]),
        ThemeId::Nebula => ([198, 132, 255], [94, 226, 240]),
        ThemeId::Abyss => ([84, 148, 255], [255, 140, 82]),
    }
}

pub fn theme_name(id: ThemeId) -> &'static str {
    match id {
        ThemeId::Holo => "Holo",
        ThemeId::Amber => tr("Ambre industriel"),
        ThemeId::Emerald => tr("Émeraude militaire"),
        ThemeId::Platinum => tr("Platine"),
        ThemeId::Nebula => tr("Nébuleuse"),
        ThemeId::Abyss => tr("Abysse"),
        ThemeId::Custom => tr("Personnalisé"),
    }
}

/// Where the colors come from, in a few words.
pub fn theme_hint(id: ThemeId) -> &'static str {
    match id {
        ThemeId::Holo => tr("L'original"),
        ThemeId::Amber => tr("Esprit Drake"),
        ThemeId::Emerald => tr("Esprit Anvil"),
        ThemeId::Platinum => tr("Esprit Origin"),
        ThemeId::Nebula => tr("Esprit xéno"),
        ThemeId::Abyss => tr("Esprit RSI"),
        ThemeId::Custom => tr("Vos deux couleurs"),
    }
}

/// Uses the theme of `cfg`; returns true when the colors changed (the egui style follows).
pub fn select(ctx: &egui::Context, cfg: &AppConfig) -> bool {
    let p = Palette::of(cfg);
    let changed = CURRENT.replace(p) != p;
    if changed {
        apply_visuals(ctx);
    }
    changed
}

/// Dark surface: written with the colors of the original theme, tinted for the others.
pub fn dark(r: u8, g: u8, b: u8, a: u8) -> Color32 {
    match CURRENT.get().tint {
        None => Color32::from_rgba_premultiplied(r, g, b, a),
        Some(t) => tinted(t, r, g, b, a),
    }
}

macro_rules! colors {
    ($($(#[$doc:meta])* $name:ident),* $(,)?) => {
        $($(#[$doc])* pub fn $name() -> Color32 { CURRENT.get().$name })*
    };
}

colors! {
    /// Deepest background (window clear color).
    bg_deep,
    /// Background gradient top.
    bg_top,
    /// Panel fill (slightly translucent so the starfield shows through).
    panel,
    /// Raised panel / header strip fill.
    panel_hi,
    /// Panel border.
    line,
    /// Brighter border / hover.
    line_bright,
    /// Main holographic color.
    primary,
    primary_dim,
    /// Highlight (money, player, emphasis).
    accent,
    shield,
    violet,
    text,
    text_bright,
    muted,
    /// Unlit segment / LED.
    off,
}

pub fn good() -> Color32 {
    Color32::from_rgb(60, 240, 160)
}
pub fn warn() -> Color32 {
    Color32::from_rgb(255, 200, 69)
}
pub fn bad() -> Color32 {
    Color32::from_rgb(255, 77, 94)
}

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
    apply_visuals(ctx);
}

fn apply_visuals(ctx: &egui::Context) {
    let mut v = Visuals::dark();
    v.panel_fill = Color32::TRANSPARENT;
    v.window_fill = panel_hi();
    v.window_stroke = Stroke::new(1.0, line_bright());
    v.window_corner_radius = CornerRadius::same(2);
    v.extreme_bg_color = dark(4, 10, 18, 255);
    v.faint_bg_color = dark(20, 40, 60, 60);
    v.hyperlink_color = primary();
    v.selection.bg_fill = primary_dim();
    v.selection.stroke = Stroke::new(1.0, primary());
    v.override_text_color = Some(text());
    v.warn_fg_color = warn();
    v.error_fg_color = bad();

    let r = CornerRadius::same(2);
    let w = &mut v.widgets;
    w.noninteractive.corner_radius = r;
    w.noninteractive.bg_fill = panel();
    w.noninteractive.weak_bg_fill = panel();
    w.noninteractive.bg_stroke = Stroke::new(1.0, line());
    w.noninteractive.fg_stroke = Stroke::new(1.0, text());

    w.inactive.corner_radius = r;
    w.inactive.bg_fill = dark(12, 28, 44, 255);
    w.inactive.weak_bg_fill = dark(12, 28, 44, 255);
    w.inactive.bg_stroke = Stroke::new(1.0, line());
    w.inactive.fg_stroke = Stroke::new(1.0, text());

    w.hovered.corner_radius = r;
    w.hovered.bg_fill = dark(18, 46, 68, 255);
    w.hovered.weak_bg_fill = dark(18, 46, 68, 255);
    w.hovered.bg_stroke = Stroke::new(1.0, primary());
    w.hovered.fg_stroke = Stroke::new(1.5, text_bright());

    w.active.corner_radius = r;
    w.active.bg_fill = primary_dim();
    w.active.weak_bg_fill = primary_dim();
    w.active.bg_stroke = Stroke::new(1.0, primary());
    w.active.fg_stroke = Stroke::new(1.5, text_bright());

    w.open.corner_radius = r;
    w.open.bg_fill = dark(18, 46, 68, 255);
    w.open.weak_bg_fill = dark(18, 46, 68, 255);
    w.open.bg_stroke = Stroke::new(1.0, primary());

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
        bad()
    } else if r < 0.5 {
        warn()
    } else {
        good()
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
    vertical_gradient(&painter, rect, bg_top(), bg_deep());

    // Grid (perspective-free, very faint).
    let grid = alpha(primary(), 0.028);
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

    if !CURRENT.get().background_fx {
        return;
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
    vertical_gradient(&painter, band, Color32::TRANSPARENT, alpha(primary(), 0.04));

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
