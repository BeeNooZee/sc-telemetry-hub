//! Reusable UI widgets.

use egui::{Align2, Color32, FontId, Margin, Pos2, RichText, Rounding, Sense, Shape, Stroke, Ui, Vec2};
use egui_plot::{Line, Plot, PlotPoints};
use sc_core::History;

use crate::theme;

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
    fn color(self, r: f32) -> Color32 {
        match self {
            Tone::HighGood => theme::ratio_color(r),
            Tone::LowGood => theme::ratio_color(1.0 - r),
            Tone::Fixed(c) => c,
        }
    }
}

/// Labeled progress bar. `value / max` is clamped to 0..1; `text` is drawn inside the bar.
pub fn gauge(ui: &mut Ui, label: &str, value: f32, max: f32, text: &str, tone: Tone) {
    let r = if max > 0.0 && value.is_finite() {
        (value / max).clamp(0.0, 1.0)
    } else {
        0.0
    };
    ui.horizontal(|ui| {
        ui.add_sized(
            [110.0, 18.0],
            egui::Label::new(RichText::new(label).color(theme::MUTED)).truncate(),
        );
        ui.add(
            egui::ProgressBar::new(r)
                .desired_height(16.0)
                .fill(tone.color(r))
                .rounding(Rounding::same(3.0))
                .text(RichText::new(text).color(Color32::BLACK).strong()),
        );
    });
}

/// Gauge for a 0..1 ratio, text = percent.
pub fn ratio_gauge(ui: &mut Ui, label: &str, ratio: f32, tone: Tone) {
    gauge(ui, label, ratio, 1.0, &crate::fmt::fmt_pct(ratio), tone);
}

/// Gauge for a proto `Gauge`, text = "cur / max".
pub fn proto_gauge(ui: &mut Ui, label: &str, g: Option<&sc_proto::Gauge>, unit: &str, tone: Tone) {
    match g {
        Some(g) => gauge(
            ui,
            label,
            g.current,
            g.max,
            &format!("{:.0} / {:.0}{unit}", g.current, g.max),
            tone,
        ),
        None => {
            ui.horizontal(|ui| {
                ui.add_sized([110.0, 18.0], egui::Label::new(RichText::new(label).color(theme::MUTED)));
                ui.weak("—");
            });
        }
    }
}

/// Framed card with an amber title.
pub fn card<R>(ui: &mut Ui, title: &str, body: impl FnOnce(&mut Ui) -> R) -> R {
    egui::Frame::none()
        .fill(theme::CARD_BG)
        .stroke(Stroke::new(1.0_f32, theme::CARD_STROKE))
        .rounding(Rounding::same(8.0))
        .inner_margin(Margin::same(12.0))
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.label(RichText::new(title.to_uppercase()).color(theme::ACCENT).strong().size(13.0));
            ui.add_space(4.0);
            body(ui)
        })
        .inner
}

/// Big number with a small caption.
pub fn stat(ui: &mut Ui, caption: &str, value: impl Into<String>, color: Color32) {
    ui.vertical(|ui| {
        ui.label(RichText::new(caption).color(theme::MUTED).size(11.0));
        ui.label(RichText::new(value.into()).color(color).size(20.0).strong());
    });
}

/// Rounded colored pill with dark text.
pub fn pill(ui: &mut Ui, text: &str, color: Color32) -> egui::Response {
    let galley = ui.painter().layout_no_wrap(
        text.to_owned(),
        FontId::proportional(12.5),
        Color32::BLACK,
    );
    let size = galley.size() + Vec2::new(16.0, 6.0);
    let (rect, resp) = ui.allocate_exact_size(size, Sense::hover());
    ui.painter().rect_filled(rect, Rounding::same(size.y / 2.0), color);
    ui.painter().galley(rect.center() - galley.size() / 2.0, galley, Color32::BLACK);
    resp
}

/// Outlined badge (for booleans / tags).
pub fn badge(ui: &mut Ui, text: &str, color: Color32) {
    egui::Frame::none()
        .stroke(Stroke::new(1.0_f32, color))
        .rounding(Rounding::same(4.0))
        .inner_margin(Margin::symmetric(6.0, 1.0))
        .show(ui, |ui| {
            ui.label(RichText::new(text).color(color).size(12.0));
        });
}

/// Small colored dot + label for a boolean state.
pub fn led(ui: &mut Ui, label: &str, on: bool) {
    ui.horizontal(|ui| {
        let (rect, _) = ui.allocate_exact_size(Vec2::splat(12.0), Sense::hover());
        ui.painter().circle_filled(
            rect.center(),
            5.0,
            if on { theme::GOOD } else { theme::OFF },
        );
        ui.label(label);
    });
}

/// Two-column key/value grid.
pub fn kv_grid(ui: &mut Ui, id: &str, body: impl FnOnce(&mut Ui)) {
    egui::Grid::new(id)
        .num_columns(2)
        .spacing([16.0, 4.0])
        .striped(true)
        .show(ui, body);
}

/// One row inside [`kv_grid`].
pub fn kv(ui: &mut Ui, key: &str, value: impl Into<egui::WidgetText>) {
    ui.label(RichText::new(key).color(theme::MUTED));
    ui.label(value);
    ui.end_row();
}

/// Centered placeholder text.
pub fn placeholder(ui: &mut Ui, text: &str) {
    ui.add_space(6.0);
    ui.label(RichText::new(text).italics().color(theme::MUTED));
    ui.add_space(6.0);
}

/// Line chart of a history (x = seconds since session start).
pub fn history_plot(ui: &mut Ui, id: &str, title: &str, h: &History, color: Color32, unit: &'static str) {
    ui.label(RichText::new(title).color(theme::MUTED).size(12.0));
    let points = h.as_vec();
    Plot::new(id)
        .height(140.0)
        .allow_zoom(false)
        .allow_drag(false)
        .allow_scroll(false)
        .allow_boxed_zoom(false)
        .show_x(false)
        .include_y(0.0)
        .x_axis_formatter(|m, _| crate::fmt::fmt_secs(m.value))
        .label_formatter(move |_, v| format!("{:.1} {unit}\nt = {}", v.y, crate::fmt::fmt_secs(v.x)))
        .show(ui, |p| {
            if !points.is_empty() {
                p.line(Line::new(PlotPoints::from(points)).color(color).width(1.6_f32));
            }
        });
}

/// Draw a compass rose with the given heading (degrees) at the top.
pub fn compass(ui: &mut Ui, heading_deg: f32, size: f32) {
    let (rect, _) = ui.allocate_exact_size(Vec2::splat(size), Sense::hover());
    let p = ui.painter_at(rect);
    let c = rect.center();
    let r = size * 0.45;
    p.circle_filled(c, r, theme::PANEL_BG);
    p.circle_stroke(c, r, Stroke::new(1.5_f32, theme::CARD_STROKE));
    let heading = if heading_deg.is_finite() { heading_deg } else { 0.0 };
    let at = |deg: f32, radius: f32| -> Pos2 {
        let a = (deg - heading).to_radians();
        c + Vec2::new(a.sin(), -a.cos()) * radius
    };
    for d in (0..360).step_by(10) {
        let df = d as f32;
        let major = d % 30 == 0;
        let len = if major { 10.0 } else { 5.0 };
        p.line_segment(
            [at(df, r), at(df, r - len)],
            Stroke::new(if major { 1.5 } else { 1.0_f32 }, theme::MUTED),
        );
    }
    for (d, lbl) in [(0.0, "N"), (90.0, "E"), (180.0, "S"), (270.0, "O")] {
        p.text(
            at(d, r - 20.0),
            Align2::CENTER_CENTER,
            lbl,
            FontId::proportional(14.0),
            if d == 0.0 { theme::ACCENT } else { Color32::LIGHT_GRAY },
        );
    }
    // Fixed lubber line at the top.
    let top = c - Vec2::new(0.0, r + 2.0);
    p.add(Shape::convex_polygon(
        vec![top + Vec2::new(-6.0, -6.0), top + Vec2::new(6.0, -6.0), top + Vec2::new(0.0, 6.0)],
        theme::ACCENT,
        Stroke::NONE,
    ));
    p.text(
        c,
        Align2::CENTER_CENTER,
        format!("{heading:03.0}°"),
        FontId::monospace(18.0),
        Color32::WHITE,
    );
}

/// Shield faces drawn as arcs around a ship silhouette.
/// Face order: Front, Back, Left, Right (1, 2 or 4 faces).
pub fn shield_faces(ui: &mut Ui, faces: &[f32], size: f32) {
    let (rect, _) = ui.allocate_exact_size(Vec2::splat(size), Sense::hover());
    let p = ui.painter_at(rect);
    let c = rect.center();
    let r = size * 0.42;

    // Ship silhouette (arrow pointing up = front).
    let s = size * 0.16;
    p.add(Shape::convex_polygon(
        vec![
            c + Vec2::new(0.0, -s * 1.4),
            c + Vec2::new(s, s),
            c + Vec2::new(0.0, s * 0.5),
            c + Vec2::new(-s, s),
        ],
        theme::CARD_STROKE,
        Stroke::new(1.0_f32, theme::MUTED),
    ));

    // (start_deg, end_deg) with 0 = up, clockwise.
    let spans: Vec<(f32, f32)> = match faces.len() {
        1 => vec![(0.0, 360.0)],
        2 => vec![(-90.0, 90.0), (90.0, 270.0)],
        4 => vec![(-45.0, 45.0), (135.0, 225.0), (225.0, 315.0), (45.0, 135.0)],
        _ => Vec::new(),
    };
    if spans.is_empty() {
        p.text(c + Vec2::new(0.0, r), Align2::CENTER_CENTER, "—", FontId::proportional(12.0), theme::MUTED);
        return;
    }
    for (&(a0, a1), &v) in spans.iter().zip(faces) {
        let v = if v.is_finite() { v.clamp(0.0, 1.0) } else { 0.0 };
        let color = if v <= 0.01 {
            theme::BAD.gamma_multiply(0.6)
        } else if v < 0.35 {
            theme::WARN
        } else {
            theme::SHIELD
        };
        let gap = if faces.len() > 1 { 4.0 } else { 0.0 };
        let n = 24;
        let pts: Vec<Pos2> = (0..=n)
            .map(|i| {
                let d = a0 + gap + (a1 - a0 - 2.0 * gap) * (i as f32 / n as f32);
                let a = d.to_radians();
                c + Vec2::new(a.sin(), -a.cos()) * r
            })
            .collect();
        p.add(Shape::line(pts.clone(), Stroke::new(8.0_f32, theme::OFF)));
        let alpha = 0.25 + 0.75 * v;
        p.add(Shape::line(pts, Stroke::new(8.0_f32, color.gamma_multiply(alpha))));
        // Percentage label at the arc middle.
        let mid = ((a0 + a1) / 2.0).to_radians();
        let lp = c + Vec2::new(mid.sin(), -mid.cos()) * (r - 18.0);
        if faces.len() > 1 {
            p.text(lp, Align2::CENTER_CENTER, format!("{:.0}", v * 100.0), FontId::proportional(11.0), Color32::LIGHT_GRAY);
        }
    }
}

/// Horizontal bar centered on zero for -1..1 or plain 0..1 values (force feedback).
pub fn mini_bar(ui: &mut Ui, label: &str, v: f32, color: Color32) {
    let v = if v.is_finite() { v.clamp(0.0, 1.0) } else { 0.0 };
    ui.horizontal(|ui| {
        ui.add_sized([120.0, 16.0], egui::Label::new(RichText::new(label).color(theme::MUTED)));
        ui.add(
            egui::ProgressBar::new(v)
                .desired_width(180.0)
                .desired_height(12.0)
                .fill(color)
                .text(RichText::new(format!("{v:.2}")).size(11.0).color(Color32::BLACK)),
        );
    });
}
