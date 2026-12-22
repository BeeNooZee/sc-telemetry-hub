//! HUD widget kit: chamfered holo panels, segmented gauges, arc gauges, LEDs, tags, charts,
//! compass and shield display. Every page builds on these so the whole app shares one look.

use egui::{
    Align2, Color32, FontId, Margin, Pos2, Rect, Response, RichText, Sense, Shape, Stroke, Ui, Vec2,
    WidgetText,
};
use egui_plot::{Line, Plot, PlotPoints};
use sc_core::History;

use crate::theme::{self, alpha};

// ============================================================ geometry helpers

/// Points of a rectangle with the top-left and bottom-right corners cut by `cut` px.
pub fn chamfer(rect: Rect, cut: f32) -> Vec<Pos2> {
    let c = cut.min(rect.width() / 3.0).min(rect.height() / 3.0);
    vec![
        rect.left_top() + Vec2::new(c, 0.0),
        rect.right_top(),
        rect.right_bottom() - Vec2::new(0.0, c),
        rect.right_bottom() - Vec2::new(c, 0.0),
        rect.left_bottom(),
        rect.left_top() + Vec2::new(0.0, c),
    ]
}

/// Paints a chamfered holo plate (fill, glow, border, corner accents) into `rect`.
pub fn paint_plate(rect: Rect, cut: f32, fill: Color32, border: Color32, accent: Color32) -> Vec<Shape> {
    let pts = chamfer(rect, cut);
    let mut shapes = vec![
        Shape::convex_polygon(pts.clone(), fill, Stroke::NONE),
        Shape::closed_line(pts.clone(), Stroke::new(5.0, alpha(border, 0.10))),
        Shape::closed_line(pts.clone(), Stroke::new(1.0, border)),
    ];
    // Bright segment along the cut corners.
    shapes.push(Shape::line_segment([pts[5], pts[0]], Stroke::new(2.0, accent)));
    shapes.push(Shape::line_segment([pts[2], pts[3]], Stroke::new(2.0, accent)));
    // L brackets on the two square corners.
    let l = 10.0_f32.min(rect.width() / 4.0);
    let s = Stroke::new(1.5, accent);
    let rt = rect.right_top();
    shapes.push(Shape::line(vec![rt + Vec2::new(-l, 0.0), rt, rt + Vec2::new(0.0, l)], s));
    let lb = rect.left_bottom();
    shapes.push(Shape::line(vec![lb + Vec2::new(0.0, -l), lb, lb + Vec2::new(l, 0.0)], s));
    shapes
}

// ============================================================ panels

/// Holo panel with a title strip and an optional right-aligned code (e.g. "SYS-01").
pub fn panel<R>(ui: &mut Ui, title: &str, code: &str, body: impl FnOnce(&mut Ui) -> R) -> R {
    panel_tinted(ui, title, code, theme::primary(), body)
}

/// [`panel`] with a custom accent color (e.g. red for alerts, amber for economy).
pub fn panel_tinted<R>(
    ui: &mut Ui,
    title: &str,
    code: &str,
    accent: Color32,
    body: impl FnOnce(&mut Ui) -> R,
) -> R {
    let bg = ui.painter().add(Shape::Noop);
    let inner = egui::Frame::new()
        .inner_margin(Margin { left: 14, right: 14, top: 10, bottom: 12 })
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            // Title strip.
            ui.horizontal(|ui| {
                let (r, _) = ui.allocate_exact_size(Vec2::new(10.0, 14.0), Sense::hover());
                let c = r.center();
                ui.painter().add(Shape::convex_polygon(
                    vec![c + Vec2::new(0.0, -5.0), c + Vec2::new(4.0, 0.0), c + Vec2::new(0.0, 5.0), c + Vec2::new(-4.0, 0.0)],
                    accent,
                    Stroke::NONE,
                ));
                ui.label(
                    RichText::new(title.to_uppercase())
                        .font(theme::font_display(12.5))
                        .color(theme::text_bright())
                        .extra_letter_spacing(1.6),
                );
                if !code.is_empty() {
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.label(RichText::new(code).font(theme::font_mono(11.5)).color(alpha(accent, 0.7)));
                    });
                }
            });
            // Underline: gradient fading to the right.
            let (line, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 1.0), Sense::hover());
            theme::horizontal_gradient(ui.painter(), line, alpha(accent, 0.8), Color32::TRANSPARENT);
            ui.add_space(6.0);
            body(ui)
        });
    let rect = inner.response.rect;
    let shapes = paint_plate(rect, 12.0, theme::panel(), theme::line(), accent);
    ui.painter().set(bg, Shape::Vec(shapes));
    inner.inner
}

/// Legacy name: a panel without code.
pub fn card<R>(ui: &mut Ui, title: &str, body: impl FnOnce(&mut Ui) -> R) -> R {
    panel(ui, title, "", body)
}

/// Small section label inside a panel: "— TITLE ———".
pub fn section(ui: &mut Ui, title: &str) {
    ui.add_space(4.0);
    ui.horizontal(|ui| {
        ui.label(
            RichText::new(title.to_uppercase())
                .font(theme::font_bold(12.5))
                .color(theme::muted())
                .extra_letter_spacing(1.2),
        );
        let (r, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 10.0), Sense::hover());
        ui.painter().line_segment(
            [Pos2::new(r.left(), r.center().y), Pos2::new(r.right(), r.center().y)],
            Stroke::new(1.0, theme::line()),
        );
    });
}

/// Lays out `n` equal columns that wrap to fewer columns when the width is small.
/// `min_col` is the minimum column width before wrapping.
pub fn responsive_columns(ui: &mut Ui, n: usize, min_col: f32, mut add: impl FnMut(&mut Ui, usize)) {
    let spacing = 12.0;
    let avail = ui.available_width();
    let per_row = ((avail + spacing) / (min_col + spacing)).floor().max(1.0) as usize;
    let per_row = per_row.min(n).max(1);
    let col_w = (avail - spacing * (per_row as f32 - 1.0)) / per_row as f32;
    let mut i = 0;
    while i < n {
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = spacing;
            for _ in 0..per_row {
                if i >= n {
                    break;
                }
                ui.allocate_ui_with_layout(
                    Vec2::new(col_w, 0.0),
                    egui::Layout::top_down(egui::Align::Min),
                    |ui| {
                        ui.set_width(col_w);
                        add(ui, i);
                    },
                );
                i += 1;
            }
        });
        ui.add_space(spacing);
    }
}

// ============================================================ gauges

/// How a gauge picks its color from the fill ratio.
#[derive(Clone, Copy)]
pub enum Tone {
    /// Low is bad (health, oxygen, fuel...)
    HighGood,
    /// High is bad (temperature excess, load...)
    LowGood,
    Fixed(Color32),
}

impl Tone {
    pub fn color(self, r: f32) -> Color32 {
        match self {
            Tone::HighGood => theme::ratio_color(r),
            Tone::LowGood => theme::ratio_color(1.0 - r),
            Tone::Fixed(c) => c,
        }
    }
}

/// Segmented bar of skewed blocks, `ratio` in 0..1.
pub fn seg_bar(ui: &mut Ui, ratio: f32, color: Color32, height: f32, segments: usize) -> Response {
    let ratio = if ratio.is_finite() { ratio.clamp(0.0, 1.0) } else { 0.0 };
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), height), Sense::hover());
    let p = ui.painter();
    let gap = 2.0;
    let n = segments.max(1);
    let w = (rect.width() - gap * (n as f32 - 1.0)) / n as f32;
    let skew = (height * 0.35).min(w * 0.4);
    let filled = ratio * n as f32;
    for i in 0..n {
        let x0 = rect.left() + i as f32 * (w + gap);
        let seg = Rect::from_min_size(Pos2::new(x0, rect.top()), Vec2::new(w, height));
        let pts = vec![
            seg.left_bottom(),
            seg.left_top() + Vec2::new(skew, 0.0),
            seg.right_top(),
            seg.right_bottom() - Vec2::new(skew, 0.0),
        ];
        let f = (filled - i as f32).clamp(0.0, 1.0);
        p.add(Shape::convex_polygon(pts.clone(), theme::off(), Stroke::NONE));
        if f > 0.0 {
            p.add(Shape::convex_polygon(pts.clone(), alpha(color, 0.35 + 0.65 * f), Stroke::NONE));
        }
    }
    // Glow under the filled part.
    if ratio > 0.0 {
        let glow = Rect::from_min_max(rect.left_top(), Pos2::new(rect.left() + rect.width() * ratio, rect.bottom()))
            .expand2(Vec2::new(0.0, 3.0));
        p.rect_filled(glow, 2.0, alpha(color, 0.07));
    }
    resp
}

/// Labeled segmented gauge: LABEL ……… value text, then the bar.
pub fn gauge(ui: &mut Ui, label: &str, value: f32, max: f32, text: &str, tone: Tone) {
    let r = if max > 0.0 && value.is_finite() { (value / max).clamp(0.0, 1.0) } else { 0.0 };
    let color = tone.color(r);
    ui.vertical(|ui| {
        ui.spacing_mut().item_spacing.y = 2.0;
        ui.horizontal(|ui| {
            ui.label(
                RichText::new(label.to_uppercase())
                    .font(theme::font_bold(12.5))
                    .color(theme::muted())
                    .extra_letter_spacing(0.8),
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.label(RichText::new(text).font(theme::font_mono(14.0)).color(color));
            });
        });
        seg_bar(ui, r, color, 9.0, 24);
    });
    ui.add_space(3.0);
}

/// Gauge for a 0..1 ratio, text = percent.
pub fn ratio_gauge(ui: &mut Ui, label: &str, ratio: f32, tone: Tone) {
    gauge(ui, label, ratio, 1.0, &crate::fmt::fmt_pct(ratio), tone);
}

/// Gauge for a proto `Gauge`, text = "cur / max".
pub fn proto_gauge(ui: &mut Ui, label: &str, g: Option<&sc_proto::Gauge>, unit: &str, tone: Tone) {
    match g {
        Some(g) => gauge(ui, label, g.current, g.max, &format!("{:.0} / {:.0}{unit}", g.current, g.max), tone),
        None => gauge(ui, label, 0.0, 1.0, "—", Tone::Fixed(theme::muted())),
    }
}

/// Circular 270° gauge with a big centered value and a caption below.
pub fn arc_gauge(ui: &mut Ui, ratio: f32, value: &str, caption: &str, color: Color32, size: f32) -> Response {
    let ratio = if ratio.is_finite() { ratio.clamp(0.0, 1.0) } else { 0.0 };
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(size, size * 0.86), Sense::hover());
    let p = ui.painter_at(rect.expand(8.0));
    let c = Pos2::new(rect.center().x, rect.top() + size * 0.5);
    let r = size * 0.40;
    let a0 = 135.0_f32;
    let sweep = 270.0_f32;
    let arc = |from: f32, to: f32, radius: f32| -> Vec<Pos2> {
        let n = ((to - from).abs() / 4.0).ceil().max(2.0) as usize;
        (0..=n)
            .map(|i| {
                let a = (from + (to - from) * i as f32 / n as f32).to_radians();
                c + Vec2::new(a.cos(), a.sin()) * radius
            })
            .collect()
    };
    // Outer thin ring + ticks.
    p.add(Shape::line(arc(a0, a0 + sweep, r + 9.0), Stroke::new(1.0, theme::line())));
    for i in 0..=10 {
        let a = (a0 + sweep * i as f32 / 10.0).to_radians();
        let dir = Vec2::new(a.cos(), a.sin());
        let len = if i % 5 == 0 { 6.0 } else { 3.0 };
        p.line_segment([c + dir * (r + 9.0), c + dir * (r + 9.0 + len)], Stroke::new(1.0, theme::line_bright()));
    }
    // Track and value.
    p.add(Shape::line(arc(a0, a0 + sweep, r), Stroke::new(7.0, theme::off())));
    if ratio > 0.0 {
        let end = a0 + sweep * ratio;
        p.add(Shape::line(arc(a0, end, r), Stroke::new(14.0, alpha(color, 0.12))));
        p.add(Shape::line(arc(a0, end, r), Stroke::new(7.0, color)));
        let a = end.to_radians();
        p.circle_filled(c + Vec2::new(a.cos(), a.sin()) * r, 4.5, theme::text_bright());
    }
    // Inner dashed ring.
    for i in 0..36 {
        let a = (i as f32 * 10.0).to_radians();
        let dir = Vec2::new(a.cos(), a.sin());
        p.line_segment([c + dir * (r - 12.0), c + dir * (r - 14.0)], Stroke::new(1.0, alpha(theme::primary(), 0.25)));
    }
    p.text(c, Align2::CENTER_CENTER, value, theme::font_display(size * 0.15), theme::text_bright());
    p.text(
        Pos2::new(c.x, rect.bottom() - size * 0.06),
        Align2::CENTER_CENTER,
        caption.to_uppercase(),
        theme::font_bold(size * 0.085),
        theme::muted(),
    );
    resp
}

/// Thin horizontal value bar 0..1 with a numeric label (force feedback etc.).
pub fn mini_bar(ui: &mut Ui, label: &str, v: f32, color: Color32) {
    let v = if v.is_finite() { v.clamp(0.0, 1.0) } else { 0.0 };
    gauge(ui, label, v, 1.0, &format!("{v:.2}"), Tone::Fixed(color));
}

// ============================================================ values & tags

/// Caption + big value.
pub fn stat(ui: &mut Ui, caption: &str, value: impl Into<String>, color: Color32) {
    ui.vertical(|ui| {
        ui.spacing_mut().item_spacing.y = 0.0;
        ui.label(
            RichText::new(caption.to_uppercase())
                .font(theme::font_bold(12.0))
                .color(theme::muted())
                .extra_letter_spacing(1.0),
        );
        ui.label(RichText::new(value.into()).font(theme::font_display(19.0)).color(color));
    });
}

/// Very large readout with a unit, e.g. "245" "m/s".
pub fn big_readout(ui: &mut Ui, value: &str, unit: &str, color: Color32, size: f32) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 4.0;
        ui.label(RichText::new(value).font(theme::font_display(size)).color(color));
        if !unit.is_empty() {
            ui.label(RichText::new(unit).font(theme::font_mono(size * 0.45)).color(theme::muted()));
        }
    });
}

/// Filled chamfered tag with dark text (status).
pub fn pill(ui: &mut Ui, text: &str, color: Color32) -> Response {
    let font = theme::font_bold(13.5);
    let galley = ui.painter().layout_no_wrap(text.to_uppercase(), font, theme::bg_deep());
    let size = galley.size() + Vec2::new(22.0, 6.0);
    let (rect, resp) = ui.allocate_exact_size(size, Sense::hover());
    let p = ui.painter();
    p.add(Shape::convex_polygon(chamfer(rect.expand(2.0), 7.0), alpha(color, 0.18), Stroke::NONE));
    p.add(Shape::convex_polygon(chamfer(rect, 6.0), color, Stroke::NONE));
    p.galley(rect.center() - galley.size() / 2.0, galley, theme::bg_deep());
    resp
}

/// Outlined bracket tag: [ TEXT ].
pub fn badge(ui: &mut Ui, text: &str, color: Color32) {
    let font = theme::font_bold(12.5);
    let galley = ui.painter().layout_no_wrap(text.to_uppercase(), font, color);
    let size = galley.size() + Vec2::new(18.0, 4.0);
    let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
    let p = ui.painter();
    p.rect_filled(rect, 0.0, alpha(color, 0.08));
    let s = Stroke::new(1.2, color);
    let b = 4.0;
    p.add(Shape::line(vec![rect.left_top() + Vec2::new(b, 0.0), rect.left_top(), rect.left_bottom(), rect.left_bottom() + Vec2::new(b, 0.0)], s));
    p.add(Shape::line(vec![rect.right_top() - Vec2::new(b, 0.0), rect.right_top(), rect.right_bottom(), rect.right_bottom() - Vec2::new(b, 0.0)], s));
    p.galley(rect.center() - galley.size() / 2.0, galley, color);
}

/// Glowing dot, optionally pulsing.
pub fn led_dot(ui: &mut Ui, color: Color32, pulsing: bool) {
    let (rect, _) = ui.allocate_exact_size(Vec2::splat(12.0), Sense::hover());
    let a = if pulsing {
        let t = ui.input(|i| i.time);
        ui.ctx().request_repaint_after(std::time::Duration::from_millis(50));
        0.45 + 0.55 * theme::pulse(t, 1.2)
    } else {
        1.0
    };
    let c = rect.center();
    ui.painter().circle_filled(c, 6.0, alpha(color, 0.18 * a));
    ui.painter().circle_filled(c, 3.5, alpha(color, a));
}

/// LED + label for a boolean state.
pub fn led(ui: &mut Ui, label: &str, on: bool) {
    ui.horizontal(|ui| {
        led_dot(ui, if on { theme::good() } else { theme::off() }, false);
        ui.label(RichText::new(label).color(if on { theme::text() } else { theme::muted() }));
    });
}

/// Two-column key/value grid.
pub fn kv_grid(ui: &mut Ui, id: &str, body: impl FnOnce(&mut Ui)) {
    egui::Grid::new(id).num_columns(2).spacing([18.0, 5.0]).show(ui, body);
}

/// One row inside [`kv_grid`]: muted uppercase key, bright value.
pub fn kv(ui: &mut Ui, key: &str, value: impl Into<WidgetText>) {
    ui.label(
        RichText::new(key.to_uppercase())
            .font(theme::font_bold(12.5))
            .color(theme::muted())
            .extra_letter_spacing(0.6),
    );
    ui.label(value);
    ui.end_row();
}

/// Monospace value text for [`kv`].
pub fn mono(text: impl Into<String>) -> RichText {
    RichText::new(text.into()).font(theme::font_mono(14.5)).color(theme::text_bright())
}

/// Waiting/empty-state message with a dim scanning bar.
pub fn placeholder(ui: &mut Ui, text: &str) {
    ui.add_space(6.0);
    ui.horizontal(|ui| {
        let t = ui.input(|i| i.time);
        let (r, _) = ui.allocate_exact_size(Vec2::new(18.0, 14.0), Sense::hover());
        let k = ((t * 2.0) % 3.0) as usize;
        for i in 0..3 {
            let a = if i == k { 0.9 } else { 0.25 };
            ui.painter().rect_filled(
                Rect::from_min_size(Pos2::new(r.left() + i as f32 * 6.0, r.top() + 4.0), Vec2::new(4.0, 6.0)),
                0.0,
                alpha(theme::primary(), a),
            );
        }
        ui.label(RichText::new(text).italics().color(theme::muted()));
    });
    ui.add_space(6.0);
}

/// Chamfered HUD button. `color` tints border/text; returns the click response.
pub fn hud_button(ui: &mut Ui, text: &str, color: Color32) -> Response {
    let font = theme::font_bold(14.5);
    let galley = ui.painter().layout_no_wrap(text.to_uppercase(), font, color);
    let size = galley.size() + Vec2::new(28.0, 10.0);
    let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
    let hovered = resp.hovered();
    let pressed = resp.is_pointer_button_down_on();
    let p = ui.painter();
    let fill = if pressed {
        alpha(color, 0.35)
    } else if hovered {
        alpha(color, 0.18)
    } else {
        alpha(color, 0.07)
    };
    let pts = chamfer(rect, 7.0);
    p.add(Shape::convex_polygon(pts.clone(), fill, Stroke::NONE));
    p.add(Shape::closed_line(pts, Stroke::new(if hovered { 1.5 } else { 1.0 }, color)));
    let text_color = if hovered { theme::text_bright() } else { color };
    p.galley_with_override_text_color(rect.center() - galley.size() / 2.0, galley, text_color);
    if hovered {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    resp
}

// ============================================================ charts

/// Line chart of a history (x = seconds since session start), filled under the curve.
pub fn history_plot(ui: &mut Ui, id: &str, title: &str, h: &History, color: Color32, unit: &'static str) {
    ui.horizontal(|ui| {
        ui.label(
            RichText::new(title.to_uppercase())
                .font(theme::font_bold(12.5))
                .color(theme::muted())
                .extra_letter_spacing(0.8),
        );
        if let Some(v) = h.last() {
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.label(RichText::new(format!("{v:.1} {unit}")).font(theme::font_mono(14.0)).color(color));
            });
        }
    });
    let points = h.as_vec();
    let bg = ui.painter().add(Shape::Noop);
    let resp = Plot::new(id)
        .height(130.0)
        .allow_zoom(false)
        .allow_drag(false)
        .allow_scroll(false)
        .allow_boxed_zoom(false)
        .allow_double_click_reset(false)
        .show_background(false)
        .show_x(false)
        .include_y(0.0)
        .set_margin_fraction(Vec2::new(0.0, 0.12))
        .x_axis_formatter(|m, _| crate::fmt::fmt_secs(m.value))
        .y_axis_min_width(36.0)
        .cursor_color(alpha(theme::primary(), 0.5))
        .label_formatter(move |pos| {
            let p = match pos {
                egui_plot::HoverPosition::NearDataPoint { position, .. } => *position,
                egui_plot::HoverPosition::Elsewhere { position } => *position,
            };
            Some(format!("{:.1} {unit}\nt = {}", p.y, crate::fmt::fmt_secs(p.x)))
        })
        .show(ui, |p| {
            if !points.is_empty() {
                p.line(
                    Line::new(title.to_string(), PlotPoints::from(points))
                        .color(color)
                        .width(1.8)
                        .fill(0.0)
                        .fill_alpha(0.12),
                );
            }
        });
    let rect = resp.response.rect;
    ui.painter().set(
        bg,
        Shape::Vec(vec![
            Shape::rect_filled(rect, 0.0, theme::dark(2, 8, 14, 140)),
            Shape::rect_stroke(rect, 0.0, Stroke::new(1.0, alpha(theme::line(), 0.6)), egui::StrokeKind::Inside),
        ]),
    );
}

// ============================================================ instruments

/// Compass ring with the heading (degrees) at the top.
pub fn compass(ui: &mut Ui, heading_deg: f32, size: f32) {
    let (rect, _) = ui.allocate_exact_size(Vec2::splat(size), Sense::hover());
    let p = ui.painter_at(rect.expand(4.0));
    let c = rect.center();
    let r = size * 0.44;
    p.circle_filled(c, r + 4.0, alpha(theme::primary(), 0.04));
    p.circle_stroke(c, r, Stroke::new(1.5, theme::line_bright()));
    p.circle_stroke(c, r * 0.62, Stroke::new(1.0, alpha(theme::primary(), 0.2)));
    let heading = if heading_deg.is_finite() { heading_deg } else { 0.0 };
    let at = |deg: f32, radius: f32| -> Pos2 {
        let a = (deg - heading).to_radians();
        c + Vec2::new(a.sin(), -a.cos()) * radius
    };
    for d in (0..360).step_by(5) {
        let df = d as f32;
        let (len, w, col) = if d % 30 == 0 {
            (10.0, 1.6, theme::primary())
        } else if d % 10 == 0 {
            (6.0, 1.0, theme::line_bright())
        } else {
            (3.0, 1.0, theme::line())
        };
        p.line_segment([at(df, r), at(df, r - len)], Stroke::new(w, col));
    }
    for (d, lbl) in [(0.0, "N"), (90.0, "E"), (180.0, "S"), (270.0, "O")] {
        p.text(
            at(d, r - 22.0),
            Align2::CENTER_CENTER,
            lbl,
            theme::font_display(13.0),
            if d == 0.0 { theme::accent() } else { theme::text() },
        );
    }
    let top = c - Vec2::new(0.0, r + 2.0);
    p.add(Shape::convex_polygon(
        vec![top + Vec2::new(-6.0, -8.0), top + Vec2::new(6.0, -8.0), top + Vec2::new(0.0, 4.0)],
        theme::accent(),
        Stroke::NONE,
    ));
    p.text(c, Align2::CENTER_CENTER, format!("{heading:03.0}°"), theme::font_display(18.0), theme::text_bright());
}

/// Shield faces drawn as glowing arcs around a ship silhouette.
/// Face order: Front, Back, Left, Right (1, 2 or 4 faces).
pub fn shield_faces(ui: &mut Ui, faces: &[f32], size: f32) {
    let (rect, _) = ui.allocate_exact_size(Vec2::splat(size), Sense::hover());
    let p = ui.painter_at(rect.expand(6.0));
    let c = rect.center();
    let r = size * 0.40;

    // Ship silhouette.
    let s = size * 0.15;
    let hull = vec![
        c + Vec2::new(0.0, -s * 1.6),
        c + Vec2::new(s * 0.45, -s * 0.2),
        c + Vec2::new(s * 1.2, s * 0.9),
        c + Vec2::new(s * 0.35, s * 0.7),
        c + Vec2::new(0.0, s * 1.1),
        c + Vec2::new(-s * 0.35, s * 0.7),
        c + Vec2::new(-s * 1.2, s * 0.9),
        c + Vec2::new(-s * 0.45, -s * 0.2),
    ];
    p.add(Shape::closed_line(hull.clone(), Stroke::new(1.5, theme::primary())));
    p.add(Shape::closed_line(hull, Stroke::new(5.0, alpha(theme::primary(), 0.12))));

    let spans: Vec<(f32, f32)> = match faces.len() {
        1 => vec![(0.0, 360.0)],
        2 => vec![(-90.0, 90.0), (90.0, 270.0)],
        4 => vec![(-45.0, 45.0), (135.0, 225.0), (225.0, 315.0), (45.0, 135.0)],
        _ => Vec::new(),
    };
    if spans.is_empty() {
        p.text(c + Vec2::new(0.0, r), Align2::CENTER_CENTER, "—", FontId::proportional(12.0), theme::muted());
        return;
    }
    for (&(a0, a1), &v) in spans.iter().zip(faces) {
        let v = if v.is_finite() { v.clamp(0.0, 1.0) } else { 0.0 };
        let color = if v <= 0.01 {
            theme::bad()
        } else if v < 0.35 {
            theme::warn()
        } else {
            theme::shield()
        };
        let gap = if faces.len() > 1 { 5.0 } else { 0.0 };
        let n = 28;
        let pts: Vec<Pos2> = (0..=n)
            .map(|i| {
                let d = a0 + gap + (a1 - a0 - 2.0 * gap) * (i as f32 / n as f32);
                let a = d.to_radians();
                c + Vec2::new(a.sin(), -a.cos()) * r
            })
            .collect();
        p.add(Shape::line(pts.clone(), Stroke::new(7.0, theme::off())));
        p.add(Shape::line(pts.clone(), Stroke::new(16.0, alpha(color, 0.10 * v))));
        p.add(Shape::line(pts, Stroke::new(7.0, alpha(color, 0.25 + 0.75 * v))));
        if faces.len() > 1 {
            let mid = ((a0 + a1) / 2.0).to_radians();
            let lp = c + Vec2::new(mid.sin(), -mid.cos()) * (r + 18.0);
            p.text(lp, Align2::CENTER_CENTER, format!("{:.0}", v * 100.0), theme::font_mono(12.0), theme::text());
        }
    }
}

// ============================================================ Xeneon Edge

/// True when the page area is very wide and short (Corsair Xeneon Edge, 2560x720 / 32:9):
/// pages should then lay out in wide rows of columns so they fit without vertical scrolling.
pub fn is_wide(ui: &Ui) -> bool {
    let r = ui.ctx().content_rect();
    r.width() / r.height().max(1.0) > 2.6
}

/// Usable page height below the top strip in the Xeneon Edge layout (for fitting rows).
pub fn page_height(ui: &Ui) -> f32 {
    ui.ctx().content_rect().height() - 64.0 - 14.0
}
