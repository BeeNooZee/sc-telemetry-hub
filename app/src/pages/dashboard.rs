//! "Tableau de bord": cockpit overview — hero radial gauges, economy, character, vehicle,
//! position path, tracked contract and a mini event feed.

use sc_core::i18n::tr;
use egui::{Align2, Color32, Pos2, Rect, RichText, Sense, Shape, Stroke, Ui, Vec2};
use sc_core::{EventKind, History, TelemetryState};

use crate::theme::{self, alpha};
use crate::widgets::{self, Tone};
use crate::{data, fmt};

/// Bottom inner margin of `widgets::panel` (used to equalize panel heights).
const PANEL_BOTTOM: f32 = 12.0;
const GAP: f32 = 12.0;

pub fn show(ui: &mut Ui, s: &TelemetryState) {
    let time = ui.input(|i| i.time);
    if s.latest.is_none() {
        widgets::placeholder(ui, tr("En attente de données… Vérifiez la connexion dans Paramètres."));
    }

    if widgets::is_wide(ui) {
        show_wide(ui, s, time);
        return;
    }

    hud_row(ui, "dash_row_hero", &[1.85, 1.0], 940.0, |ui, i, slot| match i {
        0 => hero_panel(ui, s, slot),
        _ => economy_panel(ui, s, slot, time),
    });
    hud_row(ui, "dash_row_main", &[1.0, 1.0, 1.0], 880.0, |ui, i, slot| match i {
        0 => character_panel(ui, s, slot),
        1 => vehicle_panel(ui, s, slot, time),
        _ => {
            position_panel(ui, s, time);
            ui.add_space(GAP);
            contract_panel(ui, s, slot);
        }
    });
    hud_row(ui, "dash_row_low", &[1.45, 1.0], 900.0, |ui, i, slot| match i {
        0 => events_panel(ui, s, slot),
        _ => trends_panel(ui, s, slot),
    });
}

/// Xeneon Edge (2560x720) layout: one row of five full-height columns, no scrolling.
fn show_wide(ui: &mut Ui, s: &TelemetryState, time: f64) {
    let h = wide_fit_height(ui);
    wide_row(ui, &[1.75, 1.0, 0.95, 0.95, 1.05], h, |ui, i, slot| match i {
        0 => {
            hero_panel(ui, s, &mut Slot::loose(ui));
            ui.add_space(GAP);
            events_panel(ui, s, slot);
        }
        1 => {
            economy_panel(ui, s, &mut Slot::loose(ui), time);
            ui.add_space(GAP);
            trends_panel(ui, s, slot);
        }
        2 => character_panel(ui, s, slot),
        3 => vehicle_panel(ui, s, slot, time),
        _ => {
            position_panel(ui, s, time);
            ui.add_space(GAP);
            contract_panel(ui, s, slot);
        }
    });
}

// ============================================================ layout helpers

/// Where a panel of a [`hud_row`] starts and how tall the row wants it.
pub(crate) struct Slot {
    top: f32,
    target: f32,
    natural: f32,
    /// True when `target` is a fixed page height (wide layout) rather than the measured
    /// tallest panel: panels may then grow their content to fill it.
    fixed: bool,
}

impl Slot {
    /// A slot that does not stretch (for panels stacked above the last one of a column).
    pub(crate) fn loose(ui: &Ui) -> Self {
        Slot { top: ui.cursor().top(), target: 0.0, natural: 0.0, fixed: false }
    }

    /// True in the wide layout, where the slot height is fixed by the screen.
    pub(crate) fn fixed(&self) -> bool {
        self.fixed
    }

    /// Height still free in the slot below the cursor (0 when the slot does not stretch).
    pub(crate) fn remaining(&self, ui: &Ui) -> f32 {
        if self.target > 0.0 {
            (self.target - (ui.cursor().top() - self.top) - PANEL_BOTTOM).max(0.0)
        } else {
            0.0
        }
    }
}

impl Slot {
    /// Call at the very end of a panel body: records the natural height and stretches the
    /// panel to the row height so every panel of the row lines up.
    pub(crate) fn fill(&mut self, ui: &mut Ui) {
        self.natural = ui.min_rect().bottom() - self.top + PANEL_BOTTOM;
        // `set_min_height` extends from the cursor, which sits one item spacing below the
        // last widget.
        let extra = self.target - self.natural - ui.spacing().item_spacing.y;
        if extra > 0.0 {
            ui.set_min_height(extra);
        }
    }
}

impl Slot {
    /// Ends a panel body with a widget that stretches to the row height (at least `min_h`).
    pub(crate) fn fill_with(&mut self, ui: &mut Ui, min_h: f32, add: impl FnOnce(&mut Ui, f32)) {
        let used = ui.cursor().top() - self.top + PANEL_BOTTOM;
        self.natural = used + min_h;
        add(ui, (self.target - used).max(min_h));
    }
}

/// Height left below the cursor for a wide (Xeneon Edge) page body so it fits on screen
/// without scrolling (accounts for the central panel margin and the page's trailing space).
pub(crate) fn wide_fit_height(ui: &Ui) -> f32 {
    (ui.ctx().content_rect().bottom() - ui.cursor().top() - 24.0).max(280.0)
}

/// One row of weighted columns whose last panels stretch to exactly `height` (wide layout).
pub(crate) fn wide_row(ui: &mut Ui, weights: &[f32], height: f32, mut add: impl FnMut(&mut Ui, usize, &mut Slot)) {
    let total_w: f32 = weights.iter().sum();
    let usable = ui.available_width() - GAP * (weights.len() as f32 - 1.0);
    ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing.x = GAP;
        for (i, w) in weights.iter().enumerate() {
            let col_w = (usable * w / total_w).floor();
            ui.allocate_ui_with_layout(Vec2::new(col_w, height), egui::Layout::top_down(egui::Align::Min), |ui| {
                ui.set_width(col_w);
                let mut slot = Slot { top: ui.cursor().top(), target: height, natural: 0.0, fixed: true };
                add(ui, i, &mut slot);
            });
        }
    });
}

/// [`widgets::history_plot`] with a caller-chosen chart height (wide layout fills columns).
pub(crate) fn history_plot_h(
    ui: &mut Ui,
    id: &str,
    title: &str,
    h: &History,
    color: Color32,
    unit: &'static str,
    height: f32,
) {
    use egui_plot::{Line, Plot, PlotPoints};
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
        .height(height)
        .allow_zoom(false)
        .allow_drag(false)
        .allow_scroll(false)
        .allow_boxed_zoom(false)
        .allow_double_click_reset(false)
        .show_background(false)
        .show_x(false)
        .include_y(0.0)
        .set_margin_fraction(Vec2::new(0.0, 0.12))
        .x_axis_formatter(|m, _| fmt::fmt_secs(m.value))
        .y_axis_min_width(36.0)
        .cursor_color(alpha(theme::primary(), 0.5))
        .label_formatter(move |pos| {
            let p = match pos {
                egui_plot::HoverPosition::NearDataPoint { position, .. } => *position,
                egui_plot::HoverPosition::Elsewhere { position } => *position,
            };
            Some(format!("{:.1} {unit}\nt = {}", p.y, fmt::fmt_secs(p.x)))
        })
        .show(ui, |p| {
            if !points.is_empty() {
                p.line(Line::new(title.to_string(), PlotPoints::from(points)).color(color).width(1.8).fill(0.0).fill_alpha(0.12));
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

/// One row of weighted columns with equal panel heights; stacks when narrower than `min_total`.
pub(crate) fn hud_row(
    ui: &mut Ui,
    id: &str,
    weights: &[f32],
    min_total: f32,
    mut add: impl FnMut(&mut Ui, usize, &mut Slot),
) {
    let avail = ui.available_width();
    let id = ui.scope_id().with(id);
    if avail < min_total {
        for i in 0..weights.len() {
            let mut slot = Slot { top: ui.cursor().top(), target: 0.0, natural: 0.0, fixed: false };
            add(ui, i, &mut slot);
            ui.add_space(GAP);
        }
        return;
    }
    let target: f32 = ui.ctx().data(|d| d.get_temp(id)).unwrap_or(0.0);
    let total_w: f32 = weights.iter().sum();
    let usable = avail - GAP * (weights.len() as f32 - 1.0);
    let mut max_nat = 0.0_f32;
    ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing.x = GAP;
        for (i, w) in weights.iter().enumerate() {
            let col_w = (usable * w / total_w).floor();
            ui.allocate_ui_with_layout(Vec2::new(col_w, 0.0), egui::Layout::top_down(egui::Align::Min), |ui| {
                ui.set_width(col_w);
                let mut slot = Slot { top: ui.cursor().top(), target, natural: 0.0, fixed: false };
                add(ui, i, &mut slot);
                let nat = if slot.natural > 0.0 { slot.natural } else { ui.min_rect().height() };
                max_nat = max_nat.max(nat);
            });
        }
    });
    if (max_nat - target).abs() > 0.5 {
        ui.ctx().data_mut(|d| d.insert_temp(id, max_nat));
        ui.ctx().request_repaint();
    }
    ui.add_space(GAP);
}

// ============================================================ small private widgets

/// Uppercase muted micro label.
fn caption(ui: &mut Ui, text: &str) {
    ui.label(
        RichText::new(text.to_uppercase())
            .font(theme::font_bold(12.0))
            .color(theme::muted())
            .extra_letter_spacing(1.0),
    );
}

/// Speed split as (value, unit), scaling to km/s / Mm/s for quantum speeds.
fn speed_parts(ms: f32) -> (String, &'static str) {
    let a = ms.abs();
    if !a.is_finite() {
        ("—".into(), "")
    } else if a < 1_000.0 {
        (format!("{ms:.0}"), "m/s")
    } else if a < 1_000_000.0 {
        (format!("{:.1}", ms / 1e3), "km/s")
    } else {
        (format!("{:.1}", ms / 1e6), "Mm/s")
    }
}

/// 270° radial gauge with a monospace value, unit, caption and a sub-line.
#[allow(clippy::too_many_arguments)]
fn hud_arc(ui: &mut Ui, ratio: Option<f32>, value: &str, unit: &str, label: &str, sub: &str, color: Color32, size: f32) {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(size, size * 1.02), Sense::hover());
    let p = ui.painter_at(rect.expand(6.0));
    let c = Pos2::new(rect.center().x, rect.top() + size * 0.47);
    let r = size * 0.36;
    let (a0, sweep) = (135.0_f32, 270.0_f32);
    let arc = |from: f32, to: f32, radius: f32| -> Vec<Pos2> {
        let n = ((to - from).abs() / 3.0).ceil().max(2.0) as usize;
        (0..=n)
            .map(|i| {
                let a = (from + (to - from) * i as f32 / n as f32).to_radians();
                c + Vec2::new(a.cos(), a.sin()) * radius
            })
            .collect()
    };
    let col = if ratio.is_some() { color } else { theme::muted() };
    // Faint disc + outer ring with ticks.
    p.circle_filled(c, r + 14.0, alpha(col, 0.035));
    p.add(Shape::line(arc(a0, a0 + sweep, r + 10.0), Stroke::new(1.0, theme::line())));
    for i in 0..=20 {
        let a = (a0 + sweep * i as f32 / 20.0).to_radians();
        let dir = Vec2::new(a.cos(), a.sin());
        let (len, st) = if i % 5 == 0 { (6.0, theme::line_bright()) } else { (3.0, theme::line()) };
        p.line_segment([c + dir * (r + 10.0), c + dir * (r + 10.0 + len)], Stroke::new(1.0, st));
    }
    // Segmented track.
    let segs = 36;
    let seg_sweep = sweep / segs as f32;
    let filled = ratio.unwrap_or(0.0).clamp(0.0, 1.0) * segs as f32;
    for i in 0..segs {
        let from = a0 + i as f32 * seg_sweep + 0.9;
        let to = a0 + (i + 1) as f32 * seg_sweep - 0.9;
        let f = (filled - i as f32).clamp(0.0, 1.0);
        let pts = arc(from, to, r);
        p.add(Shape::line(pts.clone(), Stroke::new(8.0, theme::off())));
        if f > 0.0 {
            p.add(Shape::line(pts.clone(), Stroke::new(16.0, alpha(col, 0.10 * f))));
            p.add(Shape::line(pts, Stroke::new(8.0, alpha(col, 0.35 + 0.65 * f))));
        }
    }
    if let Some(rt) = ratio {
        let a = (a0 + sweep * rt.clamp(0.0, 1.0)).to_radians();
        let tip = c + Vec2::new(a.cos(), a.sin()) * r;
        p.circle_filled(tip, 6.0, alpha(col, 0.25));
        p.circle_filled(tip, 3.0, theme::text_bright());
    }
    // Inner dashed ring.
    for i in 0..48 {
        let a = (i as f32 * 7.5).to_radians();
        let dir = Vec2::new(a.cos(), a.sin());
        p.line_segment([c + dir * (r - 11.0), c + dir * (r - 13.5)], Stroke::new(1.0, alpha(theme::primary(), 0.22)));
    }
    let vc = if ratio.is_some() { theme::text_bright() } else { theme::muted() };
    p.text(c - Vec2::new(0.0, size * 0.03), Align2::CENTER_CENTER, value, theme::font_mono(size * 0.2), vc);
    if !unit.is_empty() && ratio.is_some() {
        p.text(c + Vec2::new(0.0, size * 0.11), Align2::CENTER_CENTER, unit, theme::font_mono(size * 0.075), col);
    }
    // Caption below the arc opening.
    let ly = rect.top() + size * 0.86;
    p.text(
        Pos2::new(c.x, ly),
        Align2::CENTER_CENTER,
        label.to_uppercase(),
        theme::font_bold(size * 0.095),
        theme::text(),
    );
    if !sub.is_empty() {
        p.text(Pos2::new(c.x, ly + size * 0.1), Align2::CENTER_CENTER, sub, theme::font_mono(size * 0.07), theme::muted());
    }
}

/// Compact sparkline of a history (filled area + line + last point).
fn sparkline(ui: &mut Ui, h: &History, color: Color32, height: f32) {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), height), Sense::hover());
    let p = ui.painter_at(rect);
    p.rect_filled(rect, 0.0, theme::dark(2, 8, 14, 120));
    // Faint horizontal guides.
    for k in 1..4 {
        let y = rect.top() + rect.height() * k as f32 / 4.0;
        p.line_segment([Pos2::new(rect.left(), y), Pos2::new(rect.right(), y)], Stroke::new(1.0, alpha(theme::line(), 0.45)));
    }
    p.rect_stroke(rect, 0.0, Stroke::new(1.0, alpha(theme::line(), 0.7)), egui::StrokeKind::Inside);
    let pts = h.as_vec();
    if pts.len() < 2 {
        p.text(rect.center(), Align2::CENTER_CENTER, tr("PAS DE DONNÉES"), theme::font_bold(11.0), theme::muted());
        return;
    }
    let (x0, x1) = (pts[0][0], pts[pts.len() - 1][0]);
    let (mut lo, mut hi) = h.min_max().unwrap_or((0.0, 1.0));
    if (hi - lo).abs() < 1e-9 {
        lo -= 1.0;
        hi += 1.0;
    }
    let pad = (hi - lo) * 0.12;
    let (lo, hi) = (lo - pad, hi + pad);
    let map = |q: &[f64; 2]| -> Pos2 {
        let tx = if x1 > x0 { (q[0] - x0) / (x1 - x0) } else { 1.0 };
        let ty = (q[1] - lo) / (hi - lo);
        Pos2::new(rect.left() + tx as f32 * rect.width(), rect.bottom() - ty as f32 * rect.height())
    };
    // Decimate to ~1 point per 2 px.
    let step = (pts.len() as f32 / (rect.width() / 2.0)).ceil().max(1.0) as usize;
    let line: Vec<Pos2> = pts.iter().step_by(step).chain(pts.last()).map(map).collect();
    // Fill under the curve with thin vertical strips (works for non-convex shapes).
    let mut mesh = egui::epaint::Mesh::default();
    let top_c = alpha(color, 0.22);
    let bot_c = alpha(color, 0.0);
    for w in line.windows(2) {
        let i = mesh.vertices.len() as u32;
        let v = |pos: Pos2, color: Color32| egui::epaint::Vertex { pos, uv: egui::epaint::WHITE_UV, color };
        mesh.vertices.push(v(w[0], top_c));
        mesh.vertices.push(v(w[1], top_c));
        mesh.vertices.push(v(Pos2::new(w[1].x, rect.bottom()), bot_c));
        mesh.vertices.push(v(Pos2::new(w[0].x, rect.bottom()), bot_c));
        mesh.indices.extend_from_slice(&[i, i + 1, i + 2, i, i + 2, i + 3]);
    }
    p.add(mesh);
    p.add(Shape::line(line.clone(), Stroke::new(1.6, color)));
    if let Some(last) = line.last() {
        p.circle_filled(*last, 4.5, alpha(color, 0.3));
        p.circle_filled(*last, 2.2, theme::text_bright());
    }
}

/// Pill whose glow pulses (alerts, armistice zone...).
fn pulsing_pill(ui: &mut Ui, text: &str, color: Color32, time: f64) {
    let k = theme::pulse(time, 0.8);
    ui.ctx().request_repaint_after(std::time::Duration::from_millis(50));
    let font = theme::font_bold(13.0);
    let galley = ui.painter().layout_no_wrap(text.to_uppercase(), font, color);
    let size = galley.size() + Vec2::new(26.0, 6.0);
    let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
    let p = ui.painter();
    p.add(Shape::convex_polygon(widgets::chamfer(rect.expand(3.0), 8.0), alpha(color, 0.06 + 0.16 * k), Stroke::NONE));
    p.add(Shape::convex_polygon(widgets::chamfer(rect, 6.0), alpha(color, 0.14), Stroke::NONE));
    p.add(Shape::closed_line(widgets::chamfer(rect, 6.0), Stroke::new(1.2, alpha(color, 0.55 + 0.45 * k))));
    p.circle_filled(Pos2::new(rect.left() + 9.0, rect.center().y), 3.0, alpha(color, 0.4 + 0.6 * k));
    p.galley(Pos2::new(rect.left() + 17.0, rect.center().y - galley.size().y / 2.0), galley, color);
}

/// Small "LABEL  value" readout cell (label on top, mono value below).
fn mini_readout(ui: &mut Ui, label: &str, value: &str, color: Color32) {
    ui.vertical(|ui| {
        ui.spacing_mut().item_spacing.y = 0.0;
        caption(ui, label);
        ui.label(RichText::new(value).font(theme::font_mono(17.0)).color(color));
    });
}

fn kind_style(k: EventKind) -> (&'static str, Color32) {
    match k {
        EventKind::Game => (tr("JEU"), theme::bad()),
        EventKind::Location => (tr("LIEU"), theme::primary()),
        EventKind::Vehicle => (tr("VÉHIC"), theme::shield()),
        EventKind::Economy => (tr("ÉCO"), theme::accent()),
        EventKind::Vitals => (tr("SANTÉ"), theme::good()),
        EventKind::System => ("SYS", theme::muted()),
    }
}

/// Row of small instrument cells under the hero gauges.
fn telemetry_strip(ui: &mut Ui, s: &TelemetryState) {
    let ins = data::instruments(s);
    let env = data::actor(s).and_then(|a| a.environment.as_ref());
    let dash = || "—".to_string();
    let cells: [(&str, String, Color32); 6] = [
        (tr("Cap"), ins.map(|i| format!("{:03.0}°", i.heading)).unwrap_or_else(dash), theme::primary()),
        (
            "Altitude",
            ins.and_then(|i| i.altitude).map(|a| fmt::fmt_distance(a as f64)).unwrap_or_else(dash),
            theme::primary(),
        ),
        (tr("V. verticale"), ins.map(|i| format!("{:+.0} m/s", i.vertical_speed_indicator)).unwrap_or_else(dash), theme::primary()),
        (
            tr("G-mètre"),
            ins.and_then(|i| i.g_meter.as_ref()).map(|g| format!("{:.1} G", g.current)).unwrap_or_else(dash),
            theme::accent(),
        ),
        (tr("Temp. ext."), env.map(|e| format!("{:.0} °C", e.external_temperature)).unwrap_or_else(dash), theme::text_bright()),
        (
            tr("Atmosphère"),
            env.map(|e| if e.breathable_atmosphere { tr("RESPIRABLE") } else { tr("TOXIQUE") }.to_string()).unwrap_or_else(dash),
            match env.map(|e| e.breathable_atmosphere) {
                Some(true) => theme::good(),
                Some(false) => theme::warn(),
                None => theme::muted(),
            },
        ),
    ];
    let w = ui.available_width();
    let per_row = if w > 620.0 { 6 } else { 3 };
    for chunk in cells.chunks(per_row) {
        let (rect, _) = ui.allocate_exact_size(Vec2::new(w, 44.0), Sense::hover());
        let p = ui.painter();
        p.rect_filled(rect, 0.0, theme::dark(4, 12, 22, 150));
        p.line_segment([rect.left_top(), rect.right_top()], Stroke::new(1.0, alpha(theme::primary(), 0.35)));
        let cw = rect.width() / chunk.len() as f32;
        for (k, (label, value, color)) in chunk.iter().enumerate() {
            let x = rect.left() + k as f32 * cw;
            if k > 0 {
                p.line_segment(
                    [Pos2::new(x, rect.top() + 8.0), Pos2::new(x, rect.bottom() - 8.0)],
                    Stroke::new(1.0, theme::line()),
                );
            }
            p.text(
                Pos2::new(x + 12.0, rect.top() + 12.0),
                Align2::LEFT_CENTER,
                label.to_uppercase(),
                theme::font_bold(11.5),
                theme::muted(),
            );
            let vc = if value == "—" { theme::muted() } else { *color };
            p.text(Pos2::new(x + 12.0, rect.top() + 30.0), Align2::LEFT_CENTER, value, theme::font_mono(16.0), vc);
        }
    }
}

/// A deferred hero gauge.
type ArcCell = Box<dyn Fn(&mut Ui)>;

// ============================================================ panels

fn hero_panel(ui: &mut Ui, s: &TelemetryState, slot: &mut Slot) {
    widgets::panel(ui, tr("Télémétrie principale"), "HUD-01", |ui| {
        let vitals = data::actor(s).and_then(|a| a.vitals.as_ref());
        let veh = data::vehicle(s);
        let gauge_ratio = |g: Option<&sc_proto::Gauge>| g.filter(|g| g.max > 0.0).map(|g| (g.current / g.max).clamp(0.0, 1.0));

        let n = 5;
        let avail = ui.available_width();
        let size = ((avail - 8.0 * (n as f32 - 1.0)) / n as f32).clamp(110.0, 170.0);
        let per_row = (((avail + 8.0) / (size + 8.0)).floor() as usize).clamp(1, n);
        let mut items: Vec<ArcCell> = Vec::new();

        // Santé
        let hr = gauge_ratio(vitals.and_then(|v| v.health.as_ref()));
        let bpm = vitals.map(|v| format!("{:.0} BPM", v.heart_rate)).unwrap_or_default();
        items.push(Box::new(move |ui| {
            let v = hr.map(|r| format!("{:.0}", r * 100.0)).unwrap_or_else(|| "—".into());
            hud_arc(ui, hr, &v, "%", tr("Santé"), &bpm, hr.map(theme::ratio_color).unwrap_or(theme::muted()), size);
        }));
        // Oxygène
        let ox = gauge_ratio(vitals.and_then(|v| v.oxygen.as_ref()));
        let press = vitals.map(|v| format!("{:.2} atm", v.pressure)).unwrap_or_default();
        items.push(Box::new(move |ui| {
            let v = ox.map(|r| format!("{:.0}", r * 100.0)).unwrap_or_else(|| "—".into());
            let c = ox.map(|r| if r < 0.5 { theme::ratio_color(r) } else { theme::primary() }).unwrap_or(theme::muted());
            hud_arc(ui, ox, &v, "%", tr("Oxygène"), &press, c, size);
        }));
        // Vitesse
        let speed = data::instruments(s).map(|i| i.speed);
        let quantum = veh
            .and_then(|v| v.quantum_travel.as_ref())
            .is_some_and(|q| q.state == sc_proto::QuantumTravelState::Traveling as i32);
        let alt = data::instruments(s).and_then(|i| i.altitude).map(|a| format!("ALT {}", fmt::fmt_distance(a as f64)));
        items.push(Box::new(move |ui| {
            let (v, u) = speed.map(speed_parts).unwrap_or(("—".into(), ""));
            let ratio = speed.map(|sp| if quantum { 1.0 } else { (sp.abs() / 1250.0).clamp(0.0, 1.0) });
            let c = if quantum { theme::violet() } else { theme::primary() };
            let sub = if quantum { tr("QUANTIQUE").to_string() } else { alt.clone().unwrap_or_default() };
            hud_arc(ui, ratio, &v, u, tr("Vitesse"), &sub, c, size);
        }));
        // Boucliers
        let sh = veh.and_then(|v| v.shields.as_ref()).map(|s| s.level);
        let faces = veh.and_then(|v| v.shields.as_ref()).map(|s| format!("{} FACES", s.faces.len())).unwrap_or_default();
        items.push(Box::new(move |ui| {
            let v = sh.map(|r| format!("{:.0}", r * 100.0)).unwrap_or_else(|| "—".into());
            let c = sh.map(|r| if r < 0.35 { theme::ratio_color(r) } else { theme::shield() }).unwrap_or(theme::muted());
            hud_arc(ui, sh, &v, "%", tr("Boucliers"), &faces, c, size);
        }));
        // Coque
        let hull = veh.and_then(|v| v.health);
        let fuel = data::instruments(s).map(|i| format!("H2 {:.0} %", i.hydrogen_fuel * 100.0)).unwrap_or_default();
        items.push(Box::new(move |ui| {
            let v = hull.map(|r| format!("{:.0}", r * 100.0)).unwrap_or_else(|| "—".into());
            hud_arc(ui, hull, &v, "%", tr("Coque"), &fuel, hull.map(theme::ratio_color).unwrap_or(theme::muted()), size);
        }));

        for chunk in items.chunks(per_row) {
            ui.horizontal(|ui| {
                let used = chunk.len() as f32 * size;
                let gap = ((ui.available_width() - used) / (chunk.len() as f32)).max(0.0);
                ui.spacing_mut().item_spacing.x = 0.0;
                for f in chunk {
                    ui.add_space(gap / 2.0);
                    f(ui);
                    ui.add_space(gap / 2.0);
                }
            });
        }
        ui.add_space(4.0);
        telemetry_strip(ui, s);
        slot.fill(ui);
    });
}

fn economy_panel(ui: &mut Ui, s: &TelemetryState, slot: &mut Slot, time: f64) {
    widgets::panel_tinted(ui, tr("Économie"), "ECO-03", theme::accent(), |ui| {
        let ses = &s.session;
        let st = data::actor_state(s);
        caption(ui, tr("Solde du compte"));
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            let bal = st.map(|a| fmt::group_digits(a.uec_balance)).unwrap_or_else(|| "—".into());
            ui.label(RichText::new(bal).font(theme::font_mono(34.0)).color(theme::accent()));
            ui.label(RichText::new("aUEC").font(theme::font_bold(15.0)).color(alpha(theme::accent(), 0.7)));
        });
        ui.add_space(4.0);
        ui.columns(2, |c| {
            let col = if ses.uec_delta >= 0 { theme::good() } else { theme::bad() };
            mini_readout(&mut c[0], tr("Gain de session"), &fmt::fmt_uec_signed(ses.uec_delta), col);
            mini_readout(&mut c[1], "aUEC / h", &fmt::group_digits(ses.uec_per_hour.round() as i64), theme::text_bright());
        });
        ui.add_space(6.0);
        sparkline(ui, &s.uec, theme::accent(), 56.0);
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            match st.map(|a| a.crime_stat) {
                Some(0) => widgets::badge(ui, tr("CrimeStat 0 · Citoyen en règle"), theme::good()),
                Some(n) => pulsing_pill(ui, &format!("CrimeStat {n}"), theme::bad(), time),
                None => widgets::badge(ui, "CrimeStat —", theme::muted()),
            }
        });
        slot.fill(ui);
    });
}

fn character_panel(ui: &mut Ui, s: &TelemetryState, slot: &mut Slot) {
    widgets::panel(ui, tr("Personnage"), "BIO-02", |ui| {
        let st = data::actor_state(s);
        let name = st.map(|a| a.player_name.as_str()).filter(|n| !n.is_empty()).unwrap_or(tr("Pilote inconnu"));
        ui.label(RichText::new(name.to_uppercase()).font(theme::font_display(15.0)).color(theme::accent()).extra_letter_spacing(1.0));
        ui.add_space(2.0);
        let Some(v) = data::actor(s).and_then(|a| a.vitals.as_ref()) else {
            widgets::placeholder(ui, tr("Aucun personnage"));
            slot.fill(ui);
            return;
        };
        widgets::proto_gauge(ui, tr("Santé"), v.health.as_ref(), "", Tone::HighGood);
        widgets::proto_gauge(ui, tr("Oxygène"), v.oxygen.as_ref(), "", Tone::HighGood);
        widgets::proto_gauge(ui, tr("Faim"), v.hunger.as_ref(), "", Tone::HighGood);
        widgets::proto_gauge(ui, tr("Soif"), v.thirst.as_ref(), "", Tone::HighGood);
        ui.add_space(2.0);
        ui.columns(3, |c| {
            mini_readout(&mut c[0], tr("Pouls"), &format!("{:.0} bpm", v.heart_rate), theme::text_bright());
            let temp = v.body_temperature.as_ref().map(|g| format!("{:.1} °C", g.current)).unwrap_or_else(|| "—".into());
            mini_readout(&mut c[1], "Temp.", &temp, theme::text_bright());
            mini_readout(&mut c[2], tr("Gravité"), &format!("{:.2} G", v.gravity), theme::text_bright());
        });
        if let Some(st) = st {
            ui.add_space(4.0);
            ui.horizontal_wrapped(|ui| {
                widgets::pill(ui, fmt::label_locomotion(st.locomotion), theme::primary());
                let role = fmt::label_crew_role(st.crew_role);
                if role != "—" {
                    widgets::badge(ui, role, theme::accent());
                }
                if let Some(m) = st.operator_mode {
                    widgets::badge(ui, fmt::label_operator_mode(m), theme::violet());
                }
                if !st.seat_name.is_empty() {
                    widgets::badge(ui, &st.seat_name, theme::muted());
                }
                let (intox, ic) = fmt::label_intoxication(v.intoxication_level);
                if v.intoxication_level > 0 {
                    widgets::badge(ui, intox, ic);
                }
            });
        }
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            caption(ui, tr("Pouls · historique"));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.label(RichText::new(format!("{:.0} bpm", v.heart_rate)).font(theme::font_mono(14.0)).color(theme::bad()));
            });
        });
        slot.fill_with(ui, 40.0, |ui, h| sparkline(ui, &s.heart_rate, theme::bad(), h));
    });
}

fn vehicle_panel(ui: &mut Ui, s: &TelemetryState, slot: &mut Slot, time: f64) {
    widgets::panel_tinted(ui, tr("Vaisseau"), "NAV-04", theme::shield(), |ui| {
        let Some(v) = data::vehicle(s) else {
            ui.label(RichText::new(tr("AUCUN VÉHICULE")).font(theme::font_display(15.0)).color(theme::muted()).extra_letter_spacing(1.0));
            widgets::placeholder(ui, tr("Pas dans un véhicule"));
            if let Some(last) = s.session.vehicles_used.last() {
                ui.horizontal(|ui| {
                    caption(ui, tr("Dernier véhicule"));
                    ui.label(RichText::new(last).font(theme::font_bold(14.5)).color(theme::text()));
                });
            }
            ui.add_space(4.0);
            caption(ui, tr("Vitesse · historique"));
            slot.fill_with(ui, 48.0, |ui, h| sparkline(ui, &s.speed, theme::primary(), h));
            return;
        };
        let name = if v.name.is_empty() { &v.class_name } else { &v.name };
        ui.label(RichText::new(name.to_uppercase()).font(theme::font_display(15.0)).color(theme::text_bright()).extra_letter_spacing(1.0));
        if !v.manufacturer.is_empty() {
            ui.label(RichText::new(v.manufacturer.to_uppercase()).font(theme::font_bold(12.5)).color(theme::muted()).extra_letter_spacing(1.2));
        }
        ui.add_space(2.0);
        ui.horizontal_wrapped(|ui| {
            if let Some(m) = &v.master_mode {
                let label = fmt::label_master_mode(m.mode);
                if m.spooled {
                    widgets::pill(ui, label, theme::accent());
                } else {
                    pulsing_pill(ui, &format!("{label} · spool"), theme::warn(), time);
                }
            }
            if let Some(q) = &v.quantum_travel {
                let c = fmt::quantum_color(q.state);
                if q.state == sc_proto::QuantumTravelState::Traveling as i32 {
                    pulsing_pill(ui, fmt::label_quantum(q.state), theme::violet(), time);
                } else {
                    widgets::badge(ui, &format!("QT · {}", fmt::label_quantum(q.state)), c);
                }
            }
        });
        if let Some(q) = &v.quantum_travel {
            if let Some(dest) = &q.destination {
                ui.horizontal(|ui| {
                    caption(ui, "Destination");
                    ui.label(RichText::new(data::location_name(dest)).font(theme::font_bold(14.5)).color(theme::violet()));
                });
            }
            if q.eta_seconds.is_some() || q.remaining_distance_m.is_some() {
                ui.horizontal(|ui| {
                    if let Some(eta) = q.eta_seconds {
                        caption(ui, "ETA");
                        ui.label(widgets::mono(fmt::fmt_secs(eta as f64)));
                        ui.add_space(8.0);
                    }
                    if let Some(d) = q.remaining_distance_m {
                        caption(ui, tr("Reste"));
                        ui.label(widgets::mono(fmt::fmt_distance(d)));
                    }
                });
            }
        }
        ui.add_space(2.0);
        match &v.shields {
            Some(sh) => widgets::ratio_gauge(ui, tr("Boucliers"), sh.level, Tone::Fixed(theme::shield())),
            None => widgets::gauge(ui, tr("Boucliers"), 0.0, 1.0, "—", Tone::Fixed(theme::muted())),
        }
        match v.health {
            Some(h) => widgets::ratio_gauge(ui, tr("Coque"), h, Tone::HighGood),
            None => widgets::gauge(ui, tr("Coque"), 0.0, 1.0, "—", Tone::Fixed(theme::muted())),
        }
        if let Some(i) = data::instruments(s) {
            widgets::ratio_gauge(ui, tr("Hydrogène"), i.hydrogen_fuel, Tone::HighGood);
            if let Some(q) = i.quantum_fuel {
                widgets::ratio_gauge(ui, tr("Carburant QT"), q, Tone::Fixed(theme::violet()));
            }
        }
        ui.add_space(2.0);
        ui.horizontal(|ui| {
            caption(ui, tr("Vitesse · historique"));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let (val, unit) = data::instruments(s).map(|i| speed_parts(i.speed)).unwrap_or(("—".into(), ""));
                ui.label(RichText::new(format!("{val} {unit}")).font(theme::font_mono(14.0)).color(theme::primary()));
            });
        });
        slot.fill_with(ui, 48.0, |ui, h| sparkline(ui, &s.speed, theme::primary(), h));
    });
}

fn position_panel(ui: &mut Ui, s: &TelemetryState, time: f64) {
    widgets::panel(ui, tr("Position"), "LOC-05", |ui| {
        let Some(loc) = data::location(s) else {
            widgets::placeholder(ui, tr("Position inconnue"));
            return;
        };
        if loc.hierarchy.is_empty() {
            widgets::placeholder(ui, tr("Position inconnue"));
        }
        // Vertical path: one node per hierarchy level, the current one highlighted.
        let n = loc.hierarchy.len();
        let k = theme::pulse(time, 0.7);
        if n > 0 {
            ui.ctx().request_repaint_after(std::time::Duration::from_millis(50));
        }
        let row_h = 30.0;
        for (i, l) in loc.hierarchy.iter().enumerate() {
            let last = i + 1 == n;
            let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), row_h), Sense::hover());
            let p = ui.painter();
            let indent = (i as f32 * 10.0).min(40.0);
            let node = Pos2::new(rect.left() + 10.0 + indent, rect.center().y);
            if i + 1 < n {
                let next = Pos2::new(rect.left() + 10.0 + ((i + 1) as f32 * 10.0).min(40.0), rect.bottom() + row_h / 2.0);
                p.add(Shape::line(
                    vec![node, Pos2::new(node.x, rect.bottom()), Pos2::new(next.x, rect.bottom() + 6.0), next],
                    Stroke::new(1.2, alpha(theme::primary(), 0.45)),
                ));
            }
            let c = if last { theme::accent() } else { theme::primary() };
            let d = if last { 6.0 } else { 4.5 };
            let diamond = vec![node + Vec2::new(0.0, -d), node + Vec2::new(d, 0.0), node + Vec2::new(0.0, d), node + Vec2::new(-d, 0.0)];
            if last {
                p.circle_stroke(node, 9.0 + 3.0 * k, Stroke::new(1.0, alpha(c, 0.6 * (1.0 - k) + 0.1)));
                p.add(Shape::convex_polygon(diamond, c, Stroke::NONE));
            } else {
                p.add(Shape::convex_polygon(diamond, theme::bg_deep(), Stroke::new(1.3, c)));
            }
            let name = data::location_name(l);
            let tx = node.x + 16.0;
            p.text(
                Pos2::new(tx, rect.center().y),
                Align2::LEFT_CENTER,
                format!("{:02}", i + 1),
                theme::font_mono(11.0),
                alpha(c, 0.6),
            );
            p.text(
                Pos2::new(tx + 22.0, rect.center().y),
                Align2::LEFT_CENTER,
                name,
                if last { theme::font_bold(16.5) } else { theme::font_bold(14.5) },
                if last { theme::text_bright() } else { theme::text() },
            );
        }
        ui.add_space(6.0);
        widgets::section(ui, tr("Juridiction"));
        match &loc.jurisdiction {
            Some(j) => {
                ui.label(RichText::new(data::location_name(j)).font(theme::font_bold(15.5)).color(theme::text_bright()));
            }
            None => {
                ui.label(RichText::new(tr("Hors juridiction")).font(theme::font_bold(15.0)).color(theme::warn()));
            }
        }
        ui.add_space(4.0);
        if loc.armistice_zone {
            pulsing_pill(ui, tr("Zone d'armistice"), theme::good(), time);
        } else {
            widgets::badge(ui, tr("Armes autorisées"), theme::muted());
        }
    });
}

fn contract_panel(ui: &mut Ui, s: &TelemetryState, slot: &mut Slot) {
    widgets::panel_tinted(ui, tr("Contrat suivi"), "CTR-06", theme::accent(), |ui| {
        let Some(d) = data::contract_details(s) else {
            if data::contract(s).is_some() {
                widgets::placeholder(ui, tr("Détails du contrat en attente…"));
            } else {
                widgets::placeholder(ui, tr("Aucun contrat suivi"));
            }
            slot.fill(ui);
            return;
        };
        ui.label(RichText::new(&d.title).font(theme::font_bold(18.0)).color(theme::text_bright()));
        if !d.giver_name.is_empty() {
            ui.horizontal(|ui| {
                caption(ui, tr("Donneur"));
                ui.label(RichText::new(&d.giver_name).color(theme::accent()));
            });
        }
        ui.add_space(4.0);
        if let Some(o) = &d.current_objective {
            // Objective plate with an amber marker bar.
            let galley = ui.painter().layout(
                o.text.clone(),
                theme::font_body(15.5),
                theme::text_bright(),
                ui.available_width() - 24.0,
            );
            let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), galley.size().y + 12.0), Sense::hover());
            let p = ui.painter();
            theme::horizontal_gradient(p, rect, alpha(theme::accent(), 0.14), Color32::TRANSPARENT);
            p.rect_filled(Rect::from_min_size(rect.left_top(), Vec2::new(3.0, rect.height())), 0.0, theme::accent());
            p.text(Pos2::new(rect.left() + 10.0, rect.center().y), Align2::LEFT_CENTER, "›", theme::font_bold(18.0), theme::accent());
            p.galley(Pos2::new(rect.left() + 22.0, rect.top() + 6.0), galley, theme::text_bright());
            ui.add_space(4.0);
        }
        if d.objectives_total > 0 {
            widgets::gauge(
                ui,
                tr("Objectifs"),
                d.objectives_completed as f32,
                d.objectives_total as f32,
                &format!("{} / {}", d.objectives_completed, d.objectives_total),
                Tone::Fixed(theme::accent()),
            );
        }
        ui.horizontal(|ui| {
            caption(ui, tr("Temps restant"));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| match d.ends_at_unix_ms {
                Some(end) => {
                    let left = data::ms_until(end);
                    if left > 0 {
                        let c = if left < 10 * 60_000 { theme::warn() } else { theme::text_bright() };
                        let secs = left / 1000;
                        let txt = format!("{:02}:{:02}:{:02}", secs / 3600, (secs / 60) % 60, secs % 60);
                        ui.label(RichText::new(txt).font(theme::font_mono(24.0)).color(c));
                    } else {
                        ui.label(RichText::new(tr("DÉLAI EXPIRÉ")).font(theme::font_bold(16.0)).color(theme::bad()));
                    }
                }
                None => {
                    ui.label(RichText::new(tr("Sans limite")).font(theme::font_mono(15.0)).color(theme::muted()));
                }
            });
        });
        slot.fill(ui);
    });
}

fn events_panel(ui: &mut Ui, s: &TelemetryState, slot: &mut Slot) {
    widgets::panel(ui, tr("Derniers événements"), "LOG-07", |ui| {
        if s.events.is_empty() {
            widgets::placeholder(ui, tr("Aucun événement pour l'instant"));
        }
        let width = ui.available_width();
        let row_step = 26.0 + ui.spacing().item_spacing.y;
        let rows = if slot.fixed { ((slot.remaining(ui) / row_step).floor() as usize).clamp(7, 30) } else { 7 };
        for (i, e) in s.events.iter().rev().take(rows).enumerate() {
            let (label, color) = kind_style(e.kind);
            let (rect, _) = ui.allocate_exact_size(Vec2::new(width, 26.0), Sense::hover());
            let p = ui.painter_at(rect);
            let fade = 1.0 - i as f32 * 0.63 / rows as f32;
            if i == 0 {
                theme::horizontal_gradient(&p, rect, alpha(color, 0.12), Color32::TRANSPARENT);
            } else if i % 2 == 0 {
                p.rect_filled(rect, 0.0, theme::dark(10, 22, 36, 70));
            }
            p.rect_filled(Rect::from_min_size(rect.left_top(), Vec2::new(3.0, rect.height())), 0.0, alpha(color, fade));
            let y = rect.center().y;
            p.text(
                Pos2::new(rect.left() + 10.0, y),
                Align2::LEFT_CENTER,
                e.at.format("%H:%M:%S").to_string(),
                theme::font_mono(13.0),
                alpha(theme::muted(), fade.max(0.5)),
            );
            // Kind tag.
            let tag = Rect::from_min_size(Pos2::new(rect.left() + 86.0, y - 8.0), Vec2::new(52.0, 16.0));
            p.rect_filled(tag, 0.0, alpha(color, 0.14));
            p.rect_stroke(tag, 0.0, Stroke::new(1.0, alpha(color, 0.6)), egui::StrokeKind::Inside);
            p.text(tag.center(), Align2::CENTER_CENTER, label, theme::font_bold(11.5), color);
            p.text(
                Pos2::new(tag.right() + 10.0, y),
                Align2::LEFT_CENTER,
                e.message.replace('→', "›"),
                theme::font_body(15.0),
                alpha(if i == 0 { theme::text_bright() } else { theme::text() }, fade.max(0.55)),
            );
        }
        slot.fill(ui);
    });
}

fn trends_panel(ui: &mut Ui, s: &TelemetryState, slot: &mut Slot) {
    widgets::panel(ui, tr("Tendances"), "TRD-08", |ui| {
        let rows: [(&str, &History, Color32, &str); 4] = [
            (tr("Santé"), &s.health, theme::good(), "%"),
            (tr("Boucliers"), &s.shields, theme::shield(), "%"),
            (tr("Coque"), &s.hull, theme::accent(), "%"),
            (tr("Facteur G"), &s.g_force, theme::violet(), "G"),
        ];
        // Each row = caption + sparkline + 2 px (+ item spacing); stretch the sparklines in the
        // wide layout.
        let overhead = 27.0 + 3.0 * ui.spacing().item_spacing.y;
        let spark_h = if slot.fixed { (slot.remaining(ui) / 4.0 - overhead).clamp(18.0, 110.0) } else { 30.0 };
        for (label, h, color, unit) in rows {
            ui.horizontal(|ui| {
                caption(ui, label);
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let txt = h.last().map(|v| format!("{v:.1} {unit}")).unwrap_or_else(|| "—".into());
                    ui.label(RichText::new(txt).font(theme::font_mono(13.5)).color(color));
                });
            });
            sparkline(ui, h, color, spark_h);
            ui.add_space(2.0);
        }
        slot.fill(ui);
    });
}
