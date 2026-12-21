//! Xeneon Edge HUD: everything important on one 2560x720 screen, no scrolling.
//!
//! The page is split into seven fixed-proportion vertical modules that fill the full height
//! (pilot, flight, defense, alarms, navigation, mission/economy, event feed). Everything is
//! painted into computed rects so the layout never overflows. On a non-ultra-wide window the
//! same modules are laid out in a wrapping grid inside a vertical scroll area.

use std::sync::Arc;

use egui::text::{LayoutJob, TextWrapping};
use egui::{Align2, Color32, FontId, Galley, Painter, Pos2, Rect, Sense, Shape, Stroke, TextFormat, Ui, Vec2};
use sc_core::{EventKind, History, TelemetryState};
use sc_proto::{
    ActorLocomotionState, GameState, QuantumTravelState, VehicleComponentDeploymentState, VehicleMasterMode,
};

use crate::theme::{self, alpha};
use crate::widgets;
use crate::{data, fmt};

/// Gap between modules.
const GAP: f32 = 10.0;
/// Relative module widths (left to right).
const WEIGHTS: [f32; 7] = [340.0, 400.0, 320.0, 340.0, 380.0, 360.0, 340.0];
/// Module height in the scrolling (non-wide) fallback.
const FALLBACK_H: f32 = 610.0;

pub fn show(ui: &mut Ui, s: &TelemetryState) {
    ui.ctx().request_repaint_after(std::time::Duration::from_millis(50));
    let t = ui.input(|i| i.time);
    if widgets::is_wide(ui) {
        let rect = ui.available_rect_before_wrap();
        ui.allocate_rect(rect, Sense::hover());
        let p = ui.painter_at(rect.expand(6.0));
        let total: f32 = WEIGHTS.iter().sum();
        let usable = rect.width() - GAP * (WEIGHTS.len() as f32 - 1.0);
        let mut x = rect.left();
        for (k, w) in WEIGHTS.iter().enumerate() {
            let mw = usable * w / total;
            let r = Rect::from_min_size(Pos2::new(x, rect.top()), Vec2::new(mw, rect.height()));
            draw_module(&p, k, r, s, t);
            x += mw + GAP;
        }
        waiting_overlay(&p, rect, s, t);
    } else {
        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            let w = ui.available_width() - 10.0;
            let cols = ((w + GAP) / (380.0 + GAP)).floor().clamp(1.0, 4.0) as usize;
            let rows = WEIGHTS.len().div_ceil(cols);
            let mw = (w - GAP * (cols as f32 - 1.0)) / cols as f32;
            let (rect, _) =
                ui.allocate_exact_size(Vec2::new(w, rows as f32 * (FALLBACK_H + GAP)), Sense::hover());
            let p = ui.painter_at(rect.expand(6.0));
            for k in 0..WEIGHTS.len() {
                let (row, col) = (k / cols, k % cols);
                let r = Rect::from_min_size(
                    Pos2::new(rect.left() + col as f32 * (mw + GAP), rect.top() + row as f32 * (FALLBACK_H + GAP)),
                    Vec2::new(mw, FALLBACK_H),
                );
                draw_module(&p, k, r, s, t);
            }
            let first_row = Rect::from_min_size(rect.min, Vec2::new(w, FALLBACK_H));
            waiting_overlay(&p, first_row, s, t);
        });
    }
}

fn draw_module(p: &Painter, k: usize, r: Rect, s: &TelemetryState, t: f64) {
    match k {
        0 => pilot_module(p, r, s, t),
        1 => flight_module(p, r, s, t),
        2 => defense_module(p, r, s, t),
        3 => alarms_module(p, r, s, t),
        4 => nav_module(p, r, s, t),
        5 => mission_module(p, r, s, t),
        _ => feed_module(p, r, s),
    }
}

// ============================================================ text & primitives

fn job(text: &str, font: FontId, color: Color32, spacing: f32, max_w: f32, rows: usize) -> LayoutJob {
    let mut j = LayoutJob::default();
    j.append(text, 0.0, TextFormat { font_id: font, color, extra_letter_spacing: spacing, ..Default::default() });
    j.wrap = TextWrapping { max_width: max_w, max_rows: rows, break_anywhere: false, overflow_character: Some('…') };
    j
}

fn put(p: &Painter, pos: Pos2, align: Align2, g: Arc<Galley>) -> Rect {
    let r = align.anchor_size(pos, g.size());
    p.galley(r.min, g, theme::TEXT);
    r
}

/// Single line of text, elided to `max_w`.
fn text(p: &Painter, pos: Pos2, align: Align2, s: &str, font: FontId, color: Color32, max_w: f32) -> Rect {
    put(p, pos, align, p.layout_job(job(s, font, color, 0.0, max_w, 1)))
}

/// Wrapped text block (at most `rows` lines), top-left anchored. Returns its rect.
fn wrapped(p: &Painter, pos: Pos2, s: &str, font: FontId, color: Color32, max_w: f32, rows: usize) -> Rect {
    put(p, pos, Align2::LEFT_TOP, p.layout_job(job(s, font, color, 0.0, max_w, rows)))
}

/// Uppercase spaced caption (Rajdhani bold).
fn caps(p: &Painter, pos: Pos2, align: Align2, s: &str, size: f32, color: Color32) -> Rect {
    put(p, pos, align, p.layout_job(job(&s.to_uppercase(), theme::font_bold(size), color, 1.2, f32::INFINITY, 1)))
}

/// Big monospace value followed by a small unit, baseline-ish aligned. Anchored by `align`.
#[allow(clippy::too_many_arguments)]
fn value_unit(p: &Painter, pos: Pos2, align: Align2, value: &str, size: f32, unit: &str, color: Color32, unit_color: Color32) -> Rect {
    let gv = p.layout_no_wrap(value.to_owned(), theme::font_mono(size), color);
    let gu = p.layout_no_wrap(unit.to_owned(), theme::font_mono(size * 0.42), unit_color);
    let gap = if unit.is_empty() { 0.0 } else { 5.0 };
    let size_all = Vec2::new(gv.size().x + gap + gu.size().x, gv.size().y);
    let r = align.anchor_size(pos, size_all);
    let gu_h = gu.size().y;
    let gv_w = gv.size().x;
    p.galley(r.min, gv, color);
    p.galley(Pos2::new(r.min.x + gv_w + gap, r.max.y - gu_h - size * 0.12), gu, unit_color);
    r
}

/// Outlined bracket tag; returns its rect.
fn tag(p: &Painter, pos: Pos2, s: &str, color: Color32, size: f32) -> Rect {
    let g = p.layout_no_wrap(s.to_uppercase(), theme::font_bold(size), color);
    let r = Rect::from_min_size(pos, g.size() + Vec2::new(18.0, 6.0));
    p.rect_filled(r, 0.0, alpha(color, 0.10));
    let st = Stroke::new(1.3, color);
    let b = 5.0;
    p.add(Shape::line(vec![r.left_top() + Vec2::new(b, 0.0), r.left_top(), r.left_bottom(), r.left_bottom() + Vec2::new(b, 0.0)], st));
    p.add(Shape::line(vec![r.right_top() - Vec2::new(b, 0.0), r.right_top(), r.right_bottom(), r.right_bottom() - Vec2::new(b, 0.0)], st));
    p.galley(r.center() - g.size() / 2.0, g, color);
    r
}

/// Filled chamfered pill with dark text; returns its rect.
fn pill(p: &Painter, pos: Pos2, s: &str, color: Color32, size: f32) -> Rect {
    let g = p.layout_no_wrap(s.to_uppercase(), theme::font_bold(size), theme::BG_DEEP);
    let r = Rect::from_min_size(pos, g.size() + Vec2::new(24.0, 6.0));
    p.add(Shape::convex_polygon(widgets::chamfer(r.expand(2.0), 7.0), alpha(color, 0.2), Stroke::NONE));
    p.add(Shape::convex_polygon(widgets::chamfer(r, 6.0), color, Stroke::NONE));
    p.galley(r.center() - g.size() / 2.0, g, theme::BG_DEEP);
    r
}

/// Dark recessed box (instrument cell background).
fn recess(p: &Painter, r: Rect, border: Color32) {
    p.rect_filled(r, 2.0, Color32::from_rgba_premultiplied(1, 5, 10, 210));
    p.rect_stroke(r, 2.0, Stroke::new(1.0, border), egui::StrokeKind::Inside);
}

/// Skewed segmented bar, `ratio` in 0..1.
fn seg_bar(p: &Painter, rect: Rect, ratio: f32, color: Color32, segments: usize) {
    let ratio = if ratio.is_finite() { ratio.clamp(0.0, 1.0) } else { 0.0 };
    let gap = 2.0;
    let n = segments.max(1);
    let w = (rect.width() - gap * (n as f32 - 1.0)) / n as f32;
    let skew = (rect.height() * 0.35).min(w * 0.4);
    let filled = ratio * n as f32;
    if ratio > 0.0 {
        let glow = Rect::from_min_max(rect.left_top(), Pos2::new(rect.left() + rect.width() * ratio, rect.bottom()))
            .expand2(Vec2::new(0.0, 3.0));
        p.rect_filled(glow, 2.0, alpha(color, 0.08));
    }
    for i in 0..n {
        let x0 = rect.left() + i as f32 * (w + gap);
        let seg = Rect::from_min_size(Pos2::new(x0, rect.top()), Vec2::new(w, rect.height()));
        let pts = vec![
            seg.left_bottom(),
            seg.left_top() + Vec2::new(skew, 0.0),
            seg.right_top(),
            seg.right_bottom() - Vec2::new(skew, 0.0),
        ];
        let f = (filled - i as f32).clamp(0.0, 1.0);
        p.add(Shape::convex_polygon(pts.clone(), theme::OFF, Stroke::NONE));
        if f > 0.0 {
            p.add(Shape::convex_polygon(pts, alpha(color, 0.35 + 0.65 * f), Stroke::NONE));
        }
    }
}

/// Caption + value on one line, then a segmented bar. Returns the bottom y.
#[allow(clippy::too_many_arguments)]
fn labeled_bar(p: &Painter, x0: f32, x1: f32, y: f32, label: &str, value: &str, unit: &str, ratio: f32, color: Color32) -> f32 {
    caps(p, Pos2::new(x0, y + 16.0), Align2::LEFT_CENTER, label, 15.0, theme::MUTED);
    value_unit(p, Pos2::new(x1, y + 16.0), Align2::RIGHT_CENTER, value, 22.0, unit, color, alpha(color, 0.7));
    let bar = Rect::from_min_max(Pos2::new(x0, y + 32.0), Pos2::new(x1, y + 44.0));
    seg_bar(p, bar, ratio, color, 24);
    bar.bottom()
}

/// Thin horizontal separator with a caption.
fn section(p: &Painter, x0: f32, x1: f32, y: f32, label: &str) {
    let r = caps(p, Pos2::new(x0, y), Align2::LEFT_CENTER, label, 13.0, alpha(theme::PRIMARY, 0.8));
    p.line_segment([Pos2::new(r.right() + 8.0, y), Pos2::new(x1, y)], Stroke::new(1.0, theme::LINE));
}

fn ratio_of(g: Option<&sc_proto::Gauge>) -> Option<f32> {
    g.filter(|g| g.max > 0.0 && g.current.is_finite()).map(|g| (g.current / g.max).clamp(0.0, 1.0))
}

/// Points of an arc (screen angles in degrees, 0 = +x, clockwise).
fn arc_pts(c: Pos2, r: f32, from: f32, to: f32) -> Vec<Pos2> {
    let n = ((to - from).abs() / 3.0).ceil().max(2.0) as usize;
    (0..=n)
        .map(|i| {
            let a = (from + (to - from) * i as f32 / n as f32).to_radians();
            c + Vec2::new(a.cos(), a.sin()) * r
        })
        .collect()
}

/// 270° dial ring: tick ring lit up to the value, track and glowing value arc.
fn dial(p: &Painter, c: Pos2, r: f32, ratio: f32, color: Color32, width: f32, ticks: usize) {
    let ratio = if ratio.is_finite() { ratio.clamp(0.0, 1.0) } else { 0.0 };
    let (a0, sweep) = (135.0_f32, 270.0_f32);
    p.circle_filled(c, r + width + 2.0, Color32::from_rgba_premultiplied(2, 7, 14, 170));
    for i in 0..=ticks {
        let f = i as f32 / ticks as f32;
        let a = (a0 + sweep * f).to_radians();
        let dir = Vec2::new(a.cos(), a.sin());
        let major = i % 5 == 0;
        let len = if major { 9.0 } else { 4.5 };
        let lit = ratio > 0.0 && f <= ratio + 1e-4;
        let col = if lit { alpha(color, if major { 1.0 } else { 0.7 }) } else if major { theme::LINE_BRIGHT } else { theme::LINE };
        let r0 = r + width * 0.5 + 3.0;
        p.line_segment([c + dir * r0, c + dir * (r0 + len)], Stroke::new(if major { 2.0 } else { 1.0 }, col));
    }
    p.add(Shape::line(arc_pts(c, r, a0, a0 + sweep), Stroke::new(width, theme::OFF)));
    if ratio > 0.0 {
        let end = a0 + sweep * ratio;
        p.add(Shape::line(arc_pts(c, r, a0, end), Stroke::new(width * 2.2, alpha(color, 0.12))));
        p.add(Shape::line(arc_pts(c, r, a0, end), Stroke::new(width, color)));
        let a = end.to_radians();
        p.circle_filled(c + Vec2::new(a.cos(), a.sin()) * r, width * 0.6, theme::TEXT_BRIGHT);
    }
    for i in 0..48 {
        let a = (i as f32 * 7.5).to_radians();
        let dir = Vec2::new(a.cos(), a.sin());
        p.line_segment([c + dir * (r - width - 4.0), c + dir * (r - width - 7.0)], Stroke::new(1.0, alpha(theme::PRIMARY, 0.22)));
    }
}

/// Module plate with a title strip. Returns the content rect.
fn frame(p: &Painter, rect: Rect, title: &str, code: &str, accent: Color32) -> Rect {
    p.extend(widgets::paint_plate(rect, 14.0, theme::PANEL, theme::LINE, accent));
    let ty = rect.top() + 22.0;
    let dc = Pos2::new(rect.left() + 22.0, ty);
    p.add(Shape::convex_polygon(
        vec![dc + Vec2::new(0.0, -6.0), dc + Vec2::new(5.0, 0.0), dc + Vec2::new(0.0, 6.0), dc + Vec2::new(-5.0, 0.0)],
        accent,
        Stroke::NONE,
    ));
    put(
        p,
        Pos2::new(rect.left() + 34.0, ty),
        Align2::LEFT_CENTER,
        p.layout_job(job(&title.to_uppercase(), theme::font_display(15.0), theme::TEXT_BRIGHT, 2.0, f32::INFINITY, 1)),
    );
    if !code.is_empty() {
        text(p, Pos2::new(rect.right() - 16.0, ty), Align2::RIGHT_CENTER, code, theme::font_mono(13.0), alpha(accent, 0.75), 120.0);
    }
    let line = Rect::from_min_size(Pos2::new(rect.left() + 14.0, rect.top() + 40.0), Vec2::new(rect.width() - 28.0, 1.0));
    theme::horizontal_gradient(p, line, alpha(accent, 0.85), Color32::TRANSPARENT);
    Rect::from_min_max(Pos2::new(rect.left() + 16.0, rect.top() + 52.0), Pos2::new(rect.right() - 16.0, rect.bottom() - 14.0))
}

/// Which vehicle module a "no vehicle" ghost stands in for.
#[derive(Clone, Copy)]
enum Ghost {
    Flight,
    Defense,
    Alarms,
}

/// Dim placeholder for vehicle modules when the player is not in a vehicle: a faded
/// skeleton of the module's main instrument plus "PAS DE VÉHICULE".
fn vehicle_absent(p: &Painter, cr: Rect, s: &TelemetryState, ghost: Ghost) {
    let c = cr.center() - Vec2::new(0.0, 40.0);
    let k = (cr.width() * 0.36).min(130.0);
    let dim = alpha(theme::LINE_BRIGHT, 0.55);
    match ghost {
        Ghost::Flight => {
            dial(p, c, k, 0.0, theme::MUTED, 10.0, 40);
            text(p, c, Align2::CENTER_CENTER, "—", theme::font_mono(60.0), alpha(theme::MUTED, 0.5), k);
            text(p, c + Vec2::new(0.0, k * 0.34), Align2::CENTER_CENTER, "m/s", theme::font_mono(20.0), alpha(theme::MUTED, 0.5), k);
        }
        Ghost::Defense => {
            for (a0, a1) in [(-45.0_f32, 45.0_f32), (45.0, 135.0), (135.0, 225.0), (225.0, 315.0)] {
                let pts: Vec<Pos2> = (0..=24)
                    .map(|i| {
                        let a = (a0 + 6.0 + (a1 - a0 - 12.0) * i as f32 / 24.0).to_radians();
                        c + Vec2::new(a.sin(), -a.cos()) * k * 0.85
                    })
                    .collect();
                p.add(Shape::line(pts, Stroke::new(10.0, theme::OFF)));
            }
            ship_silhouette(p, c, k * 0.3, dim);
        }
        Ghost::Alarms => {
            let gap = 6.0;
            let w = (cr.width() - gap) / 2.0;
            let h = 40.0;
            let top = c.y - 2.5 * (h + gap) + 10.0;
            for (i, code) in ["PWR", "WPN", "THR", "SHLD", "COOL", "QDRV", "RADR", "PROX", "HIT", "MISL"].iter().enumerate() {
                let r = Rect::from_min_size(
                    Pos2::new(cr.left() + (i % 2) as f32 * (w + gap), top + (i / 2) as f32 * (h + gap)),
                    Vec2::new(w, h),
                );
                p.rect_stroke(r, 2.0, Stroke::new(1.0, alpha(theme::LINE, 0.5)), egui::StrokeKind::Inside);
                text(p, Pos2::new(r.left() + 12.0, r.center().y), Align2::LEFT_CENTER, code, theme::font_bold(22.0), alpha(theme::MUTED, 0.25), w);
            }
        }
    }
    let y = c.y + k + 40.0;
    put(
        p,
        Pos2::new(cr.center().x, y),
        Align2::CENTER_CENTER,
        p.layout_job(job("PAS DE VÉHICULE", theme::font_display(18.0), theme::MUTED, 2.0, cr.width(), 1)),
    );
    let sub = match data::actor_state(s).map(|a| a.locomotion) {
        Some(l) if l == ActorLocomotionState::OnFoot as i32 => "Joueur à pied",
        Some(l) if l == ActorLocomotionState::Eva as i32 => "Joueur en EVA",
        _ => "Aucun véhicule contrôlé",
    };
    caps(p, Pos2::new(cr.center().x, y + 28.0), Align2::CENTER_CENTER, sub, 15.0, alpha(theme::MUTED, 0.7));
}

/// Dim message centered in an area.
fn dim_center(p: &Painter, r: Rect, s: &str) {
    p.rect_stroke(r, 2.0, Stroke::new(1.0, alpha(theme::LINE, 0.5)), egui::StrokeKind::Inside);
    caps(p, r.center(), Align2::CENTER_CENTER, s, 15.0, alpha(theme::MUTED, 0.8));
}

/// Speed split into value + unit; quantum speeds become km/s or Mm/s.
fn speed_parts(ms: f32) -> (String, &'static str) {
    let a = ms.abs();
    if !a.is_finite() {
        ("—".into(), "")
    } else if a < 10_000.0 {
        (format!("{ms:.0}"), "m/s")
    } else if a < 1_000_000.0 {
        (format!("{:.1}", ms / 1e3), "km/s")
    } else {
        (format!("{:.2}", ms / 1e6), "Mm/s")
    }
}

fn distance_parts(m: f64) -> (String, &'static str) {
    let a = m.abs();
    if !a.is_finite() {
        ("—".into(), "")
    } else if a < 1_000.0 {
        (format!("{m:.0}"), "m")
    } else if a < 1_000_000.0 {
        (format!("{:.2}", m / 1e3), "km")
    } else if a < 1e9 {
        (format!("{:.2}", m / 1e6), "Mm")
    } else {
        (format!("{:.2}", m / 1e9), "Gm")
    }
}

fn countdown(secs: i64) -> String {
    let secs = secs.max(0);
    let (h, m, s) = (secs / 3600, (secs % 3600) / 60, secs % 60);
    if h > 0 {
        format!("{h:02}:{m:02}:{s:02}")
    } else {
        format!("{m:02}:{s:02}")
    }
}

// ============================================================ waiting overlay

fn waiting_overlay(p: &Painter, rect: Rect, s: &TelemetryState, t: f64) {
    let sub = match data::game(s) {
        None if s.latest.is_none() => "Aucune télémétrie reçue · vérifiez la connexion",
        None => "En attente de l'état du jeu",
        Some(g) if g.state != GameState::InGame as i32 => fmt::label_game_state(g.state),
        Some(_) if data::actor(s).is_none() => "En attente du joueur",
        Some(_) => return,
    };
    p.rect_filled(rect.expand(4.0), 0.0, alpha(theme::BG_DEEP, 0.55));
    let plate = Rect::from_center_size(rect.center(), Vec2::new(760.0_f32.min(rect.width() - 40.0), 170.0));
    p.extend(widgets::paint_plate(plate, 18.0, theme::PANEL_HI, theme::LINE_BRIGHT, theme::PRIMARY));
    let k = 0.55 + 0.45 * theme::pulse(t, 0.6);
    put(
        p,
        plate.center() - Vec2::new(0.0, 22.0),
        Align2::CENTER_CENTER,
        p.layout_job(job("EN ATTENTE DU JEU", theme::font_display(38.0), alpha(theme::PRIMARY, k), 5.0, plate.width(), 1)),
    );
    caps(p, plate.center() + Vec2::new(0.0, 34.0), Align2::CENTER_CENTER, sub, 20.0, theme::TEXT);
    // Scanning dots.
    let n = ((t * 2.0) % 3.0) as usize;
    for i in 0..3 {
        let c = Pos2::new(plate.center().x - 16.0 + i as f32 * 16.0, plate.bottom() - 18.0);
        p.circle_filled(c, 4.0, alpha(theme::PRIMARY, if i == n { 0.9 } else { 0.25 }));
    }
}

// ============================================================ 1. pilot / bio

fn pilot_module(p: &Painter, rect: Rect, s: &TelemetryState, t: f64) {
    let actor = data::actor(s);
    let st = data::actor_state(s);
    let v = actor.and_then(|a| a.vitals.as_ref());
    let crit = v.is_some_and(|v| {
        ratio_of(v.health.as_ref()).is_some_and(|r| r < 0.25) || ratio_of(v.oxygen.as_ref()).is_some_and(|r| r < 0.25)
    });
    let accent = if crit { theme::BAD } else { theme::ACCENT };
    let cr = frame(p, rect, "Pilote", "BIO-01", accent);
    let (x0, x1) = (cr.left(), cr.right());
    let mut y = cr.top();

    // Name + status tags.
    let name = st.map(|a| a.player_name.as_str()).filter(|n| !n.is_empty()).unwrap_or("—");
    text(p, Pos2::new(x0, y - 2.0), Align2::LEFT_TOP, name, theme::font_bold(32.0), theme::ACCENT, cr.width());
    y += 40.0;
    let mut tx = x0;
    if let Some(a) = st {
        let loco = fmt::label_locomotion(a.locomotion);
        let lc = if a.locomotion == ActorLocomotionState::Eva as i32 { theme::VIOLET } else { theme::PRIMARY };
        tx = tag(p, Pos2::new(tx, y), loco, lc, 15.0).right() + 8.0;
        if a.locomotion == ActorLocomotionState::Seated as i32 {
            let role = fmt::label_crew_role(a.crew_role);
            tx = tag(p, Pos2::new(tx, y), role, theme::SHIELD, 15.0).right() + 8.0;
        }
        if let Some(m) = a.operator_mode {
            let lbl = fmt::label_operator_mode(m);
            if tx + 90.0 < x1 && lbl != "—" && lbl != "Inactif" && lbl.len() <= 12 {
                tag(p, Pos2::new(tx, y), lbl, theme::MUTED, 15.0);
            }
        }
    } else {
        tag(p, Pos2::new(tx, y), "Hors ligne", theme::MUTED, 15.0);
    }
    y += 40.0;

    // Health & oxygen dials.
    let r = ((cr.width() - 24.0) / 4.0 - 14.0).min(66.0);
    let cy = y + r + 14.0;
    let gauges = [
        ("Santé", v.and_then(|v| ratio_of(v.health.as_ref()))),
        ("Oxygène", v.and_then(|v| ratio_of(v.oxygen.as_ref()))),
    ];
    for (i, (label, ratio)) in gauges.iter().enumerate() {
        let cx = cr.left() + cr.width() * (0.25 + 0.5 * i as f32);
        let c = Pos2::new(cx, cy);
        let color = match ratio {
            Some(r) => theme::ratio_color(*r),
            None => theme::MUTED,
        };
        let blink = ratio.is_some_and(|r| r < 0.25);
        let col = if blink { alpha(color, 0.45 + 0.55 * theme::pulse(t, 1.5)) } else { color };
        dial(p, c, r, ratio.unwrap_or(0.0), col, 8.0, 20);
        let val = ratio.map(|r| format!("{:.0}", r * 100.0)).unwrap_or_else(|| "—".into());
        text(p, c - Vec2::new(0.0, 4.0), Align2::CENTER_CENTER, &val, theme::font_mono(r * 0.62), theme::TEXT_BRIGHT, 2.0 * r);
        text(p, c + Vec2::new(0.0, r * 0.38), Align2::CENTER_CENTER, "%", theme::font_mono(15.0), color, r);
        caps(p, c + Vec2::new(0.0, r + 6.0), Align2::CENTER_CENTER, label, 15.0, theme::TEXT);
    }
    y = cy + r + 26.0;

    // Heart rate + ECG.
    let bpm = v.map(|v| v.heart_rate).unwrap_or(0.0);
    let hr_c = if bpm > 150.0 || (bpm > 0.0 && bpm < 45.0) { theme::BAD } else if bpm > 115.0 { theme::WARN } else { theme::GOOD };
    caps(p, Pos2::new(x0, y + 14.0), Align2::LEFT_CENTER, "Rythme cardiaque", 15.0, theme::MUTED);
    let hv = if bpm > 0.0 { format!("{bpm:.0}") } else { "—".into() };
    value_unit(p, Pos2::new(x1, y + 14.0), Align2::RIGHT_CENTER, &hv, 30.0, "BPM", hr_c, alpha(hr_c, 0.7));
    y += 34.0;
    let ecg_h = 54.0;
    ecg(p, Rect::from_min_size(Pos2::new(x0, y), Vec2::new(cr.width(), ecg_h)), bpm, hr_c, t);
    y += ecg_h + 10.0;

    // Hunger / thirst / temperature.
    for (label, g) in [("Faim", v.and_then(|v| v.hunger.as_ref())), ("Soif", v.and_then(|v| v.thirst.as_ref()))] {
        let r = ratio_of(g);
        let (val, col) = match r {
            Some(r) => (format!("{:.0}", r * 100.0), theme::ratio_color(r)),
            None => ("—".into(), theme::MUTED),
        };
        y = labeled_bar(p, x0, x1, y, label, &val, "%", r.unwrap_or(0.0), col) + 6.0;
    }
    match v.and_then(|v| v.body_temperature.as_ref()) {
        Some(g) => {
            let out = g.current > 38.5 || g.current < 35.0;
            let col = if out { theme::BAD } else { theme::PRIMARY };
            let lo = 30.0;
            let hi = g.max.max(lo + 1.0);
            let r = (g.current - lo) / (hi - lo);
            labeled_bar(p, x0, x1, y, "Température", &format!("{:.1}", g.current), "°C", r, col);
        }
        None => {
            labeled_bar(p, x0, x1, y, "Température", "—", "", 0.0, theme::MUTED);
        }
    }

    // CrimeStat (anchored at the bottom).
    let by = cr.bottom() - 18.0;
    p.line_segment([Pos2::new(x0, by - 26.0), Pos2::new(x1, by - 26.0)], Stroke::new(1.0, theme::LINE));
    caps(p, Pos2::new(x0, by), Align2::LEFT_CENTER, "CrimeStat", 16.0, theme::MUTED);
    let n = st.map(|a| a.crime_stat).unwrap_or(0);
    let glow = 0.55 + 0.45 * theme::pulse(t, 1.4);
    let size = 22.0;
    for i in 0..5u32 {
        let c = Pos2::new(x1 - 40.0 - (4 - i) as f32 * (size + 5.0), by);
        star(p, c, size * 0.5, i < n, glow);
    }
    let nc = if n > 0 { theme::BAD } else if st.is_some() { theme::GOOD } else { theme::MUTED };
    text(p, Pos2::new(x1, by), Align2::RIGHT_CENTER, &st.map(|a| a.crime_stat.to_string()).unwrap_or("—".into()), theme::font_mono(26.0), nc, 40.0);
}

fn star(p: &Painter, c: Pos2, ro: f32, lit: bool, glow: f32) {
    let ri = ro * 0.45;
    let pt = |k: usize| -> Pos2 {
        let a = (-90.0 + 36.0 * k as f32).to_radians();
        let r = if k.is_multiple_of(2) { ro } else { ri };
        c + Vec2::new(a.cos(), a.sin()) * r
    };
    let outline: Vec<Pos2> = (0..10).map(pt).collect();
    if lit {
        p.circle_filled(c, ro + 3.0, alpha(theme::BAD, 0.18 * glow));
        let fill = alpha(theme::BAD, glow);
        p.add(Shape::convex_polygon((0..5).map(|k| pt(2 * k + 1)).collect(), fill, Stroke::NONE));
        for k in 0..5 {
            p.add(Shape::convex_polygon(vec![pt((2 * k + 9) % 10), pt(2 * k), pt(2 * k + 1)], fill, Stroke::NONE));
        }
        p.add(Shape::closed_line(outline, Stroke::new(1.0, theme::BAD)));
    } else {
        p.add(Shape::closed_line(outline, Stroke::new(1.0, theme::LINE_BRIGHT)));
    }
}

fn ecg_wave(tau: f32, period: f32) -> f32 {
    let g = |m: f32, s: f32| (-((tau - m) / s).powi(2) * 0.5).exp();
    let k = (period / 0.8).clamp(0.45, 1.0);
    0.12 * g(0.08 * k, 0.022 * k) - 0.12 * g(0.165 * k, 0.008) + 1.0 * g(0.19 * k, 0.011) - 0.28 * g(0.215 * k, 0.010)
        + 0.26 * g(0.40 * k, 0.045 * k)
}

/// Sweeping monitor trace (cursor runs left to right, erasing ahead of itself).
fn ecg(p: &Painter, rect: Rect, bpm: f32, color: Color32, t: f64) {
    let p = p.with_clip_rect(rect);
    p.rect_filled(rect, 0.0, Color32::from_rgba_premultiplied(2, 8, 14, 160));
    let step = 10.0;
    let mut x = rect.left();
    let mut i = 0;
    while x <= rect.right() {
        let a = if i % 5 == 0 { 0.5 } else { 0.18 };
        p.line_segment([Pos2::new(x, rect.top()), Pos2::new(x, rect.bottom())], Stroke::new(1.0, alpha(theme::LINE, a)));
        x += step;
        i += 1;
    }
    p.rect_stroke(rect, 0.0, Stroke::new(1.0, alpha(theme::LINE, 0.8)), egui::StrokeKind::Inside);
    let now = t as f32;
    let window = 3.0_f32;
    let cursor = (now % window) / window;
    let base_y = rect.center().y + rect.height() * 0.2;
    let amp = rect.height() * 0.62;
    let period = if bpm > 1.0 { 60.0 / bpm } else { f32::INFINITY };
    let n = (rect.width() / 1.5).max(2.0) as usize;
    let gap = 0.06;
    let mut lines: Vec<(Vec<Pos2>, f32)> = Vec::new();
    let mut seg: Vec<Pos2> = Vec::new();
    let mut seg_age = 0.0;
    for k in 0..=n {
        let fx = k as f32 / n as f32;
        let age = if fx <= cursor { cursor - fx } else { cursor - fx + 1.0 };
        if age > 1.0 - gap {
            if seg.len() > 1 {
                lines.push((std::mem::take(&mut seg), seg_age));
            }
            seg.clear();
            continue;
        }
        let tt = now - age * window;
        let v = if period.is_finite() { ecg_wave(tt.rem_euclid(period), period) } else { 0.0 };
        let pt = Pos2::new(rect.left() + fx * rect.width(), base_y - v * amp);
        if seg.len() >= 12 {
            let last = *seg.last().unwrap_or(&pt);
            lines.push((std::mem::take(&mut seg), seg_age));
            seg.push(last);
        }
        if seg.len() <= 1 {
            seg_age = age;
        }
        seg.push(pt);
    }
    if seg.len() > 1 {
        lines.push((seg, seg_age));
    }
    for (pts, age) in lines {
        let a = 1.0 - 0.8 * age;
        p.add(Shape::line(pts.clone(), Stroke::new(5.0, alpha(color, 0.12 * a))));
        p.add(Shape::line(pts, Stroke::new(1.8, alpha(color, a))));
    }
}

// ============================================================ 2. flight

fn flight_module(p: &Painter, rect: Rect, s: &TelemetryState, t: f64) {
    let v = data::vehicle(s);
    let cr = frame(p, rect, "Vol", "FLT-02", theme::PRIMARY);
    let Some(v) = v else {
        vehicle_absent(p, cr, s, Ghost::Flight);
        return;
    };
    let inst = data::instruments(s);
    let (x0, x1) = (cr.left(), cr.right());
    let mut y = cr.top();

    // Flight mode.
    let qt = v.quantum_travel.as_ref().map(|q| q.state).unwrap_or(0);
    let traveling = qt == QuantumTravelState::Traveling as i32;
    let mm = v.master_mode.as_ref().map(|m| m.mode).unwrap_or(0);
    let (mode, mcol, vmax) = if traveling {
        ("Quantum", theme::VIOLET, 7.0e7)
    } else if mm == VehicleMasterMode::Navigation as i32 {
        ("NAV", theme::ACCENT, 1500.0)
    } else if mm == VehicleMasterMode::Scm as i32 {
        ("SCM", theme::PRIMARY, 350.0)
    } else if mm == VehicleMasterMode::Stealth as i32 {
        ("Furtif", theme::SHIELD, 350.0)
    } else {
        ("—", theme::MUTED, 350.0)
    };
    let mr = pill(p, Pos2::new(x0, y), mode, mcol, 17.0);
    if let Some(b) = inst.and_then(|i| i.boost.as_ref()) {
        if b.critical {
            tag(p, Pos2::new(mr.right() + 10.0, y + 1.0), "Boost critique", theme::BAD, 15.0);
        } else if b.engaged {
            tag(p, Pos2::new(mr.right() + 10.0, y + 1.0), "Boost", theme::ACCENT, 15.0);
        }
    }
    if let Some(fs) = data::flight(s).and_then(|f| f.state.as_ref()) {
        let (lbl, c) = if fs.is_landed { ("Posé", theme::GOOD) } else { ("En vol", theme::PRIMARY) };
        caps(p, Pos2::new(x1, y + 14.0), Align2::RIGHT_CENTER, lbl, 17.0, c);
    }
    y += 40.0;

    // Big speed dial.
    let speed = inst.map(|i| i.speed).unwrap_or(0.0);
    let r = (cr.width() * 0.36).min(150.0);
    let c = Pos2::new(cr.center().x, y + r + 18.0);
    dial(p, c, r, speed.abs() / vmax, mcol, 12.0, 40);
    // Boost reserve inner ring (bottom-left quarter).
    if let Some(b) = inst.and_then(|i| i.boost.as_ref()) {
        let ri = r - 34.0;
        p.add(Shape::line(arc_pts(c, ri, 135.0, 405.0), Stroke::new(4.0, theme::OFF)));
        let bc = if b.critical { theme::BAD } else { theme::ACCENT };
        if b.reserves > 0.0 {
            p.add(Shape::line(arc_pts(c, ri, 135.0, 135.0 + 270.0 * b.reserves.clamp(0.0, 1.0)), Stroke::new(4.0, alpha(bc, 0.85))));
        }
        caps(p, c + Vec2::new(0.0, r * 0.62), Align2::CENTER_CENTER, &format!("Boost {:.0} %", b.reserves * 100.0), 14.0, alpha(bc, 0.9));
    }
    let (sv, su) = speed_parts(speed);
    caps(p, c - Vec2::new(0.0, r * 0.42), Align2::CENTER_CENTER, "Vitesse", 15.0, theme::MUTED);
    text(p, c - Vec2::new(0.0, r * 0.06), Align2::CENTER_CENTER, &sv, theme::font_mono(r * 0.48), theme::TEXT_BRIGHT, 2.0 * r - 40.0);
    text(p, c + Vec2::new(0.0, r * 0.30), Align2::CENTER_CENTER, su, theme::font_mono(22.0), mcol, r);
    // Scale ends.
    let lo = c + Vec2::new(-r * 0.80, r * 0.92);
    let hi = c + Vec2::new(r * 0.80, r * 0.92);
    let (mv, mu) = speed_parts(vmax);
    text(p, lo, Align2::CENTER_CENTER, "0", theme::font_mono(13.0), theme::MUTED, 60.0);
    text(p, hi, Align2::CENTER_CENTER, &format!("{mv} {mu}"), theme::font_mono(13.0), theme::MUTED, 120.0);
    y = c.y + r * 0.92 + 16.0;

    // Readout cells: G, altitude, VSI.
    let cw = (cr.width() - 16.0) / 3.0;
    let ch = 82.0;
    let cells = Rect::from_min_size(Pos2::new(x0, y), Vec2::new(cr.width(), ch));
    let cell = |k: usize| Rect::from_min_size(Pos2::new(cells.left() + k as f32 * (cw + 8.0), cells.top()), Vec2::new(cw, ch));
    // G meter.
    {
        let r = cell(0);
        recess(p, r, theme::LINE);
        caps(p, r.left_top() + Vec2::new(10.0, 14.0), Align2::LEFT_CENTER, "Charge G", 14.0, theme::MUTED);
        match inst.and_then(|i| i.g_meter.as_ref()) {
            Some(g) => {
                let gc = if g.current.abs() > 7.0 { theme::BAD } else if g.current.abs() > 4.5 { theme::WARN } else { theme::TEXT_BRIGHT };
                value_unit(p, Pos2::new(r.left() + 10.0, r.center().y + 6.0), Align2::LEFT_CENTER, &format!("{:.1}", g.current), 30.0, "g", gc, theme::MUTED);
                text(p, Pos2::new(r.left() + 10.0, r.bottom() - 12.0), Align2::LEFT_CENTER, &format!("pic {:.1} g", g.max), theme::font_mono(13.0), theme::MUTED, cw - 16.0);
            }
            None => {
                text(p, Pos2::new(r.left() + 10.0, r.center().y + 6.0), Align2::LEFT_CENTER, "—", theme::font_mono(30.0), theme::MUTED, cw);
            }
        }
    }
    // Altitude.
    {
        let r = cell(1);
        recess(p, r, theme::LINE);
        caps(p, r.left_top() + Vec2::new(10.0, 14.0), Align2::LEFT_CENTER, "Altitude", 14.0, theme::MUTED);
        let (av, au) = inst.and_then(|i| i.altitude).map(|a| distance_parts(a as f64)).unwrap_or(("—".into(), ""));
        value_unit(p, Pos2::new(r.left() + 10.0, r.center().y + 6.0), Align2::LEFT_CENTER, &av, 30.0, au, theme::TEXT_BRIGHT, theme::MUTED);
        if let Some(i) = inst {
            let (rv, ru) = distance_parts(i.radar_altitude as f64);
            text(p, Pos2::new(r.left() + 10.0, r.bottom() - 12.0), Align2::LEFT_CENTER, &format!("radar {rv} {ru}"), theme::font_mono(13.0), theme::MUTED, cw - 16.0);
        }
    }
    // Vertical speed.
    {
        let r = cell(2);
        recess(p, r, theme::LINE);
        caps(p, r.left_top() + Vec2::new(10.0, 14.0), Align2::LEFT_CENTER, "Vit. vert.", 14.0, theme::MUTED);
        match inst {
            Some(i) => {
                let vsi = i.vertical_speed_indicator;
                let col = if vsi < -20.0 { theme::WARN } else if vsi.abs() < 0.5 { theme::TEXT_BRIGHT } else { theme::GOOD };
                let (vv, vu) = if vsi.abs() < 10_000.0 { (format!("{vsi:+.0}"), "m/s") } else { (format!("{:+.1}", vsi / 1e3), "km/s") };
                let vr = value_unit(p, Pos2::new(r.left() + 10.0, r.center().y + 6.0), Align2::LEFT_CENTER, &vv, 30.0, vu, col, theme::MUTED);
                if vsi.abs() >= 0.5 {
                    let ac = Pos2::new((vr.right() + 14.0).min(r.right() - 12.0), r.bottom() - 14.0);
                    let up = vsi > 0.0;
                    let k = if up { -1.0 } else { 1.0 };
                    p.add(Shape::convex_polygon(
                        vec![ac + Vec2::new(0.0, 7.0 * k), ac + Vec2::new(-7.0, -5.0 * k), ac + Vec2::new(7.0, -5.0 * k)],
                        col,
                        Stroke::NONE,
                    ));
                }
            }
            None => {
                text(p, Pos2::new(r.left() + 10.0, r.center().y + 6.0), Align2::LEFT_CENTER, "—", theme::font_mono(30.0), theme::MUTED, cw);
            }
        }
    }
    y += ch + 12.0;

    // Heading tape (fills the rest, anchored at the bottom).
    let th = 76.0_f32.min(cr.bottom() - y);
    if th > 30.0 {
        heading_tape(p, Rect::from_min_max(Pos2::new(x0, cr.bottom() - th), Pos2::new(x1, cr.bottom())), inst.map(|i| i.heading), t);
    }
}

fn heading_tape(p: &Painter, rect: Rect, heading: Option<f32>, _t: f64) {
    recess(p, rect, theme::LINE);
    let pc = p.with_clip_rect(rect.shrink(1.0));
    let Some(h) = heading.filter(|h| h.is_finite()) else {
        caps(p, rect.center(), Align2::CENTER_CENTER, "Cap indisponible", 14.0, theme::MUTED);
        return;
    };
    let h = h.rem_euclid(360.0);
    let ppd = 3.2; // pixels per degree
    let cx = rect.center().x;
    let base = rect.bottom() - 4.0;
    let span = (rect.width() / 2.0 / ppd) as i32 + 6;
    let start = (h as i32 - span).div_euclid(5) * 5;
    let mut d = start;
    while d <= h as i32 + span {
        let x = cx + (d as f32 - h) * ppd;
        let dd = d.rem_euclid(360);
        let (len, col) = if dd % 30 == 0 { (14.0, theme::PRIMARY) } else if dd % 10 == 0 { (9.0, theme::LINE_BRIGHT) } else { (5.0, theme::LINE) };
        pc.line_segment([Pos2::new(x, base), Pos2::new(x, base - len)], Stroke::new(1.5, col));
        if dd % 30 == 0 {
            let (lbl, c, f) = match dd {
                0 => ("N".to_string(), theme::ACCENT, theme::font_bold(20.0)),
                90 => ("E".to_string(), theme::TEXT, theme::font_bold(20.0)),
                180 => ("S".to_string(), theme::TEXT, theme::font_bold(20.0)),
                270 => ("O".to_string(), theme::TEXT, theme::font_bold(20.0)),
                _ => (format!("{:02}", dd / 10), theme::MUTED, theme::font_mono(14.0)),
            };
            pc.text(Pos2::new(x, base - 24.0), Align2::CENTER_CENTER, lbl, f, c);
        }
        d += 5;
    }
    // Center marker + heading box.
    p.add(Shape::convex_polygon(
        vec![Pos2::new(cx - 7.0, base - 18.0), Pos2::new(cx + 7.0, base - 18.0), Pos2::new(cx, base - 4.0)],
        theme::ACCENT,
        Stroke::NONE,
    ));
    let bx = Rect::from_center_size(Pos2::new(cx, rect.top() + 14.0), Vec2::new(70.0, 24.0));
    p.rect_filled(bx, 2.0, theme::BG_DEEP);
    p.rect_stroke(bx, 2.0, Stroke::new(1.0, theme::ACCENT), egui::StrokeKind::Inside);
    p.text(bx.center(), Align2::CENTER_CENTER, format!("{h:03.0}°"), theme::font_mono(19.0), theme::TEXT_BRIGHT);
    caps(p, Pos2::new(rect.left() + 8.0, rect.top() + 14.0), Align2::LEFT_CENTER, "Cap", 13.0, theme::MUTED);
}

// ============================================================ 3. defense

fn defense_module(p: &Painter, rect: Rect, s: &TelemetryState, t: f64) {
    let v = data::vehicle(s);
    let low = v.is_some_and(|v| v.shields.as_ref().is_some_and(|sh| sh.level < 0.25) || v.health.is_some_and(|h| h < 0.5));
    let cr = frame(p, rect, "Défense", "DEF-03", if low { theme::BAD } else { theme::SHIELD });
    let Some(v) = v else {
        vehicle_absent(p, cr, s, Ghost::Defense);
        return;
    };
    let (x0, x1) = (cr.left(), cr.right());
    let mut y = cr.top();

    // Ship identity.
    let name = if v.name.is_empty() { v.class_name.as_str() } else { v.name.as_str() };
    text(p, Pos2::new(x0, y - 2.0), Align2::LEFT_TOP, name, theme::font_bold(28.0), theme::TEXT_BRIGHT, cr.width());
    y += 32.0;
    let sub = if v.manufacturer.is_empty() { fmt::label_vehicle_type(v.r#type).to_string() } else { v.manufacturer.clone() };
    caps(p, Pos2::new(x0, y + 8.0), Align2::LEFT_CENTER, &sub, 14.0, theme::MUTED);
    y += 26.0;

    // Master mode.
    if let Some(m) = &v.master_mode {
        let lbl = fmt::label_master_mode(m.mode);
        let c = if m.mode == VehicleMasterMode::Navigation as i32 { theme::ACCENT } else { theme::PRIMARY };
        let r = pill(p, Pos2::new(x0, y), lbl, c, 17.0);
        let (st, sc) = if m.spooled { ("Prêt", theme::GOOD) } else { ("Transition…", theme::WARN) };
        caps(p, Pos2::new(r.right() + 12.0, r.center().y), Align2::LEFT_CENTER, st, 16.0, sc);
    }
    y += 40.0;

    // Shield faces.
    let hull_y = cr.bottom() - 2.0 * 54.0;
    let area_h = (hull_y - y - 6.0).max(80.0);
    let rad = (cr.width() / 2.0 - 40.0).min(area_h / 2.0 - 26.0).max(30.0);
    let c = Pos2::new(cr.center().x, y + area_h / 2.0);
    match &v.shields {
        Some(sh) => shield_faces(p, c, rad, &sh.faces, t),
        None => {
            p.circle_stroke(c, rad, Stroke::new(1.0, alpha(theme::LINE, 0.6)));
            ship_silhouette(p, c, rad * 0.38, alpha(theme::MUTED, 0.6));
            caps(p, c + Vec2::new(0.0, rad + 18.0), Align2::CENTER_CENTER, "Boucliers hors ligne", 15.0, theme::WARN);
        }
    }

    // Shield level + hull.
    let mut by = hull_y;
    match &v.shields {
        Some(sh) => {
            let c = if sh.level <= 0.01 { theme::BAD } else if sh.level < 0.35 { theme::WARN } else { theme::SHIELD };
            by = labeled_bar(p, x0, x1, by, "Boucliers", &format!("{:.0}", sh.level * 100.0), "%", sh.level, c) + 8.0;
        }
        None => {
            by = labeled_bar(p, x0, x1, by, "Boucliers", "—", "", 0.0, theme::MUTED) + 8.0;
        }
    }
    match v.health {
        Some(h) => {
            let c = theme::ratio_color(h);
            labeled_bar(p, x0, x1, by, "Coque", &format!("{:.0}", h * 100.0), "%", h, c);
        }
        None => {
            labeled_bar(p, x0, x1, by, "Coque", "—", "", 0.0, theme::MUTED);
        }
    }
}

fn ship_silhouette(p: &Painter, c: Pos2, s: f32, color: Color32) {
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
    p.add(Shape::closed_line(hull.clone(), Stroke::new(1.8, color)));
    p.add(Shape::closed_line(hull, Stroke::new(6.0, alpha(color, 0.12))));
}

/// Shield faces as glowing arcs around a ship silhouette, with big per-face percentages.
/// Face order: front, back, left, right (1, 2 or 4 faces).
fn shield_faces(p: &Painter, c: Pos2, r: f32, faces: &[f32], t: f64) {
    p.circle_filled(c, r + 12.0, Color32::from_rgba_premultiplied(2, 7, 14, 150));
    p.circle_stroke(c, r + 12.0, Stroke::new(1.0, alpha(theme::LINE, 0.7)));
    ship_silhouette(p, c, r * 0.36, theme::PRIMARY);
    let spans: Vec<(f32, f32, &str)> = match faces.len() {
        1 => vec![(0.0, 360.0, "")],
        2 => vec![(-90.0, 90.0, "AV"), (90.0, 270.0, "AR")],
        4 => vec![(-45.0, 45.0, "AV"), (135.0, 225.0, "AR"), (225.0, 315.0, "G"), (45.0, 135.0, "D")],
        _ => Vec::new(),
    };
    if spans.is_empty() {
        caps(p, c + Vec2::new(0.0, r), Align2::CENTER_CENTER, "—", 14.0, theme::MUTED);
        return;
    }
    for (&(a0, a1, lbl), &v) in spans.iter().zip(faces) {
        let v = if v.is_finite() { v.clamp(0.0, 1.0) } else { 0.0 };
        let mut color = if v <= 0.01 { theme::BAD } else if v < 0.35 { theme::WARN } else { theme::SHIELD };
        if v <= 0.01 {
            color = alpha(color, 0.4 + 0.6 * theme::pulse(t, 2.0));
        }
        let gap = if faces.len() > 1 { 6.0 } else { 0.0 };
        let n = 30;
        let pts: Vec<Pos2> = (0..=n)
            .map(|i| {
                let d = a0 + gap + (a1 - a0 - 2.0 * gap) * (i as f32 / n as f32);
                let a = d.to_radians();
                c + Vec2::new(a.sin(), -a.cos()) * r
            })
            .collect();
        p.add(Shape::line(pts.clone(), Stroke::new(11.0, theme::OFF)));
        p.add(Shape::line(pts.clone(), Stroke::new(24.0, alpha(color, 0.10 * v.max(0.3)))));
        p.add(Shape::line(pts, Stroke::new(11.0, alpha(color, 0.25 + 0.75 * v))));
        if faces.len() > 1 {
            let mid = ((a0 + a1) / 2.0).to_radians();
            let dir = Vec2::new(mid.sin(), -mid.cos());
            // Inside the ring, next to the silhouette.
            let lp = c + dir * (r * 0.70);
            let vc = if v <= 0.01 { theme::BAD } else if v < 0.35 { theme::WARN } else { theme::TEXT_BRIGHT };
            p.text(lp, Align2::CENTER_CENTER, format!("{:.0}", v * 100.0), theme::font_mono(20.0), vc);
            let op = c + dir * (r + 22.0);
            p.text(op, Align2::CENTER_CENTER, lbl, theme::font_bold(14.0), theme::MUTED);
        }
    }
}

// ============================================================ 4. alarms & systems

fn alarms_module(p: &Painter, rect: Rect, s: &TelemetryState, t: f64) {
    let v = data::vehicle(s);
    let ann = v.and_then(|v| v.annunciators.as_ref());
    let lights: Vec<(&str, &str, i32)> = match ann {
        Some(a) => vec![
            ("PWR", "Alim.", a.pwr),
            ("WPN", "Armes", a.wpn),
            ("THR", "Propuls.", a.thr),
            ("SHLD", "Boucliers", a.shld),
            ("COOL", "Refroid.", a.cool),
            ("QDRV", "Quantique", a.qdrv),
            ("RADR", "Radar", a.radr),
            ("PROX", "Proximité", a.prox),
            ("HIT", "Impact", a.hit),
            ("MISL", "Missile", a.misl),
        ],
        None => Vec::new(),
    };
    let majors = lights.iter().filter(|l| fmt::annunciator(l.2).0 == theme::BAD).count();
    let minors = lights.iter().filter(|l| fmt::annunciator(l.2).0 == theme::WARN).count();
    let accent = if majors > 0 {
        alpha(theme::BAD, 0.5 + 0.5 * theme::pulse(t, 1.0))
    } else if minors > 0 {
        theme::WARN
    } else {
        theme::PRIMARY
    };
    let cr = frame(p, rect, "Alarmes & systèmes", "CWS-04", accent);
    let Some(v) = v else {
        vehicle_absent(p, cr, s, Ghost::Alarms);
        return;
    };
    let (x0, x1) = (cr.left(), cr.right());
    let mut y = cr.top();

    // Master warning / caution.
    let mw = (cr.width() - 8.0) / 2.0;
    master_light(p, Rect::from_min_size(Pos2::new(x0, y), Vec2::new(mw, 38.0)), "Majeure", majors, theme::BAD, t);
    master_light(p, Rect::from_min_size(Pos2::new(x0 + mw + 8.0, y), Vec2::new(mw, 38.0)), "Mineure", minors, theme::WARN, t);
    y += 46.0;

    // Annunciator grid 2 x 5.
    let gap = 6.0;
    let cw = (cr.width() - gap) / 2.0;
    let chh = 44.0;
    if lights.is_empty() {
        dim_center(p, Rect::from_min_size(Pos2::new(x0, y), Vec2::new(cr.width(), 5.0 * (chh + gap) - gap)), "Panneau indisponible");
    } else {
        for (i, (code, short, st)) in lights.iter().enumerate() {
            let (row, col) = (i / 2, i % 2);
            let r = Rect::from_min_size(Pos2::new(x0 + col as f32 * (cw + gap), y + row as f32 * (chh + gap)), Vec2::new(cw, chh));
            annunciator_cell(p, r, code, short, *st, t);
        }
    }
    y += 5.0 * (chh + gap) + 8.0;

    // Power LEDs 3 x 3.
    section(p, x0, x1, y, "Alimentation");
    y += 14.0;
    let pw = v.power.as_ref();
    let flags: [(&str, Option<bool>); 9] = [
        ("Centrale", pw.map(|p| p.powerplants)),
        ("Moteurs", pw.map(|p| p.engines)),
        ("Armes", pw.map(|p| p.weapons)),
        ("Refroid.", pw.map(|p| p.coolers)),
        ("Vie", pw.map(|p| p.life_support)),
        ("Gravité", pw.map(|p| p.gravity_generators)),
        ("Capteurs", pw.map(|p| p.sensors)),
        ("Gén. bouc.", pw.map(|p| p.shield_generators)),
        ("Émett.", pw.map(|p| p.shield_emitters)),
    ];
    let lw = cr.width() / 3.0;
    for (i, (lbl, on)) in flags.iter().enumerate() {
        let (row, col) = (i / 3, i % 3);
        let c = Pos2::new(x0 + col as f32 * lw + 7.0, y + 12.0 + row as f32 * 24.0);
        let lc = match on {
            Some(true) => theme::GOOD,
            Some(false) => theme::BAD,
            None => theme::OFF,
        };
        p.circle_filled(c, 7.0, alpha(lc, 0.18));
        p.circle_filled(c, 4.0, lc);
        let tc = if *on == Some(true) { theme::TEXT } else { theme::MUTED };
        text(p, c + Vec2::new(12.0, 0.0), Align2::LEFT_CENTER, lbl, theme::font_bold(16.0), tc, lw - 22.0);
    }
    y += 3.0 * 24.0 + 10.0;

    // Gear / VTOL / landed / lights / doors.
    section(p, x0, x1, y, "État");
    y += 12.0;
    let fs = data::flight(s).and_then(|f| f.state.as_ref());
    let dep = |st: Option<i32>| -> (String, Color32) {
        match st.and_then(|v| VehicleComponentDeploymentState::try_from(v).ok()) {
            Some(VehicleComponentDeploymentState::Deployed) => ("Sorti".into(), theme::GOOD),
            Some(VehicleComponentDeploymentState::Retracted) => ("Rentré".into(), theme::TEXT),
            Some(VehicleComponentDeploymentState::Deploying) | Some(VehicleComponentDeploymentState::Retracting) => {
                ("Transit".into(), theme::WARN)
            }
            _ => ("—".into(), theme::MUTED),
        }
    };
    let (gear, gc) = dep(fs.and_then(|f| f.gear));
    let (vtol, vc) = dep(fs.and_then(|f| f.vtol));
    let (landed, lc) = match fs {
        Some(f) if f.is_landed => ("Posé".to_string(), theme::GOOD),
        Some(_) => ("En vol".to_string(), theme::PRIMARY),
        None => ("—".to_string(), theme::MUTED),
    };
    let (lights_s, lic) = if v.lights_enabled { ("On".to_string(), theme::ACCENT) } else { ("Off".to_string(), theme::MUTED) };
    let (doors, dc) = match &v.doors {
        Some(d) => (
            fmt::label_door_open(d.open_state).to_string(),
            if d.open_state == 1 { theme::WARN } else { theme::TEXT },
        ),
        None => ("—".to_string(), theme::MUTED),
    };
    let (lock, lkc) = match &v.doors {
        Some(d) if d.lock_state == 2 => ("Verrou".to_string(), theme::GOOD),
        Some(d) if d.lock_state == 1 => ("Libre".to_string(), theme::WARN),
        _ => ("—".to_string(), theme::MUTED),
    };
    let chips: [(&str, String, Color32); 6] = [
        ("Train", gear, gc),
        ("VTOL", vtol, vc),
        ("Assiette", landed, lc),
        ("Feux", lights_s, lic),
        ("Portes", doors, dc),
        ("Accès", lock, lkc),
    ];
    let chw = (cr.width() - 2.0 * 6.0) / 3.0;
    let chh = ((cr.bottom() - y) / 2.0 - 4.0).clamp(30.0, 50.0);
    for (i, (cap, val, col)) in chips.iter().enumerate() {
        let (row, coln) = (i / 3, i % 3);
        let r = Rect::from_min_size(Pos2::new(x0 + coln as f32 * (chw + 6.0), y + row as f32 * (chh + 6.0)), Vec2::new(chw, chh));
        recess(p, r, alpha(*col, 0.35));
        caps(p, Pos2::new(r.left() + 8.0, r.top() + 11.0), Align2::LEFT_CENTER, cap, 12.0, theme::MUTED);
        text(p, Pos2::new(r.left() + 8.0, r.bottom() - 13.0), Align2::LEFT_CENTER, &val.to_uppercase(), theme::font_bold(17.0), *col, chw - 12.0);
    }
}

fn master_light(p: &Painter, r: Rect, label: &str, count: usize, color: Color32, t: f64) {
    let lit = count > 0;
    let k = if lit { 0.55 + 0.45 * theme::pulse(t, 1.0) } else { 0.0 };
    recess(p, r, if lit { alpha(color, 0.5 + 0.5 * k) } else { alpha(theme::LINE, 0.7) });
    if lit {
        p.rect_filled(r.shrink(3.0), 0.0, alpha(color, 0.12 + 0.15 * k));
    }
    let tc = if lit { color } else { alpha(theme::MUTED, 0.6) };
    caps(p, r.left_center() + Vec2::new(12.0, 0.0), Align2::LEFT_CENTER, label, 16.0, tc);
    text(p, r.right_center() - Vec2::new(12.0, 0.0), Align2::RIGHT_CENTER, &format!("{count:02}"), theme::font_mono(22.0), tc, 50.0);
}

fn annunciator_cell(p: &Painter, rect: Rect, code: &str, short: &str, st: i32, t: f64) {
    let (color, flashing, _) = fmt::annunciator(st);
    let off = color == theme::OFF;
    let nominal = color == theme::GOOD;
    let k = if off {
        0.0
    } else if nominal {
        0.35
    } else if flashing {
        0.2 + 0.8 * theme::pulse(t, 2.0)
    } else {
        1.0
    };
    p.rect_filled(rect, 2.0, Color32::from_rgba_premultiplied(1, 4, 9, 230));
    let inner = rect.shrink(3.0);
    if !off && !nominal {
        p.rect_filled(inner, 1.0, alpha(color, 0.10 + 0.25 * k));
        p.rect_stroke(rect.expand(1.5), 3.0, Stroke::new(3.0, alpha(color, 0.15 * k)), egui::StrokeKind::Outside);
    }
    let border = if off { alpha(theme::LINE, 0.45) } else { alpha(color, 0.3 + 0.6 * k) };
    p.rect_stroke(rect, 2.0, Stroke::new(1.2, border), egui::StrokeKind::Inside);
    let tc = if off { alpha(theme::MUTED, 0.4) } else if nominal { alpha(color, 0.75) } else { alpha(color, 0.5 + 0.5 * k) };
    text(p, Pos2::new(rect.left() + 12.0, rect.center().y), Align2::LEFT_CENTER, code, theme::font_bold(24.0), tc, rect.width() * 0.45);
    text(
        p,
        Pos2::new(rect.right() - 10.0, rect.center().y + 1.0),
        Align2::RIGHT_CENTER,
        &short.to_uppercase(),
        theme::font_bold(14.0),
        alpha(tc, 0.85),
        rect.width() * 0.55 - 14.0,
    );
}

// ============================================================ 5. navigation

fn nav_module(p: &Painter, rect: Rect, s: &TelemetryState, t: f64) {
    let v = data::vehicle(s);
    let q = v.and_then(|v| v.quantum_travel.as_ref());
    let traveling = q.is_some_and(|q| q.state == QuantumTravelState::Traveling as i32);
    let cr = frame(p, rect, "Navigation", "NAV-05", if traveling { theme::VIOLET } else { theme::PRIMARY });
    let (x0, x1) = (cr.left(), cr.right());
    let mut y = cr.top();
    let loc = data::location(s);

    // Location path (last 4 levels as a tree).
    let levels: Vec<&str> = loc.map(|l| l.hierarchy.iter().map(data::location_name).collect()).unwrap_or_default();
    let shown: Vec<&str> = levels.iter().rev().take(4).rev().copied().collect();
    let path_h = 4.0 * 28.0 + 8.0;
    if shown.is_empty() {
        dim_center(p, Rect::from_min_size(Pos2::new(x0, y), Vec2::new(cr.width(), path_h - 8.0)), "Position inconnue");
    } else {
        let n = shown.len();
        for (i, name) in shown.iter().enumerate() {
            let last = i + 1 == n;
            let ix = x0 + i as f32 * 16.0;
            let cy = y + 13.0 + i as f32 * 28.0;
            if i > 0 {
                let px = ix - 16.0 + 5.0;
                p.add(Shape::line(vec![Pos2::new(px, cy - 22.0), Pos2::new(px, cy), Pos2::new(ix, cy)], Stroke::new(1.0, theme::LINE_BRIGHT)));
            }
            let (font, col) = if last { (theme::font_bold(26.0), theme::PRIMARY) } else { (theme::font_bold(19.0), theme::TEXT) };
            let mk = Pos2::new(ix + 5.0, cy);
            if last {
                p.circle_filled(mk, 7.0, alpha(theme::PRIMARY, 0.25 + 0.2 * theme::pulse(t, 0.8)));
                p.circle_filled(mk, 4.0, theme::PRIMARY);
            } else {
                p.rect_filled(Rect::from_center_size(mk, Vec2::splat(6.0)), 0.0, theme::LINE_BRIGHT);
            }
            text(p, Pos2::new(ix + 18.0, cy), Align2::LEFT_CENTER, name, font, col, x1 - ix - 18.0);
        }
    }
    y += path_h + 4.0;

    // Jurisdiction + armistice.
    let jur = loc.and_then(|l| l.jurisdiction.as_ref()).map(data::location_name).unwrap_or("—");
    caps(p, Pos2::new(x0, y + 8.0), Align2::LEFT_CENTER, "Juridiction", 13.0, theme::MUTED);
    text(p, Pos2::new(x0, y + 32.0), Align2::LEFT_CENTER, jur, theme::font_bold(20.0), theme::TEXT_BRIGHT, cr.width() - 150.0);
    match loc.map(|l| l.armistice_zone) {
        Some(true) => {
            let g = p.layout_no_wrap("ZONE ARMISTICE".into(), theme::font_bold(15.0), theme::GOOD);
            let w = g.size().x + 18.0;
            tag(p, Pos2::new(x1 - w, y + 18.0), "Zone armistice", theme::GOOD, 15.0);
        }
        Some(false) => {
            let g = p.layout_no_wrap("ZONE LIBRE".into(), theme::font_bold(15.0), theme::MUTED);
            let w = g.size().x + 18.0;
            tag(p, Pos2::new(x1 - w, y + 18.0), "Zone libre", theme::MUTED, 15.0);
        }
        None => {}
    }
    y += 62.0;

    // Quantum travel.
    section(p, x0, x1, y, "Voyage quantique");
    y += 16.0;
    let fuel_top = cr.bottom() - 2.0 * 50.0 + 4.0;
    match (v, q) {
        (None, _) => dim_center(p, Rect::from_min_max(Pos2::new(x0, y), Pos2::new(x1, fuel_top - 10.0)), "Pas de véhicule"),
        (Some(_), None) => dim_center(p, Rect::from_min_max(Pos2::new(x0, y), Pos2::new(x1, fuel_top - 10.0)), "Pas de moteur quantique"),
        (Some(_), Some(q)) => {
            let qc = fmt::quantum_color(q.state);
            let pr = pill(p, Pos2::new(x0, y), fmt::label_quantum(q.state), if traveling { theme::VIOLET } else { qc }, 16.0);
            if traveling {
                let k = theme::pulse(t, 1.2);
                p.circle_filled(Pos2::new(pr.right() + 16.0, pr.center().y), 8.0, alpha(theme::VIOLET, 0.2 * k));
                p.circle_filled(Pos2::new(pr.right() + 16.0, pr.center().y), 4.5, alpha(theme::VIOLET, 0.5 + 0.5 * k));
            }
            y += 34.0;
            let dest = q.destination.as_ref().map(data::location_name);
            caps(p, Pos2::new(x0, y + 8.0), Align2::LEFT_CENTER, "Destination", 13.0, theme::MUTED);
            text(
                p,
                Pos2::new(x0, y + 34.0),
                Align2::LEFT_CENTER,
                &dest.unwrap_or("—").to_uppercase(),
                theme::font_bold(24.0),
                if dest.is_some() { theme::TEXT_BRIGHT } else { theme::MUTED },
                cr.width(),
            );
            y += 52.0;
            // ETA + distance cells.
            let cw = (cr.width() - 8.0) / 2.0;
            let ch = 58.0;
            let col = if traveling { theme::VIOLET } else { theme::TEXT_BRIGHT };
            let r1 = Rect::from_min_size(Pos2::new(x0, y), Vec2::new(cw, ch));
            let r2 = Rect::from_min_size(Pos2::new(x0 + cw + 8.0, y), Vec2::new(cw, ch));
            recess(p, r1, theme::LINE);
            recess(p, r2, theme::LINE);
            caps(p, r1.left_top() + Vec2::new(10.0, 12.0), Align2::LEFT_CENTER, "Arrivée", 13.0, theme::MUTED);
            caps(p, r2.left_top() + Vec2::new(10.0, 12.0), Align2::LEFT_CENTER, "Distance", 13.0, theme::MUTED);
            let eta = q.eta_seconds.filter(|e| e.is_finite() && *e >= 0.0).map(|e| countdown(e.round() as i64)).unwrap_or_else(|| "—".into());
            value_unit(p, Pos2::new(r1.left() + 10.0, r1.bottom() - 18.0), Align2::LEFT_CENTER, &eta, 26.0, "", col, col);
            let (dv, du) = q.remaining_distance_m.map(distance_parts).unwrap_or(("—".into(), ""));
            value_unit(p, Pos2::new(r2.left() + 10.0, r2.bottom() - 18.0), Align2::LEFT_CENTER, &dv, 26.0, du, col, theme::MUTED);
            y += ch + 8.0;
            // Spool + calibration.
            let half = (cr.width() - 12.0) / 2.0;
            let avail = fuel_top - y - 10.0;
            if avail > 40.0 {
                labeled_bar(p, x0, x0 + half, y, "Spool", &format!("{:.0}", q.spool_ratio * 100.0), "%", q.spool_ratio, theme::PRIMARY);
                labeled_bar(p, x0 + half + 12.0, x1, y, "Calib.", &format!("{:.0}", q.calibration_ratio * 100.0), "%", q.calibration_ratio, theme::ACCENT);
            }
        }
    }

    // Fuel (anchored at the bottom).
    let inst = data::instruments(s);
    let mut fy = fuel_top;
    match inst {
        Some(i) => {
            let h = i.hydrogen_fuel;
            fy = labeled_bar(p, x0, x1, fy, "Hydrogène", &format!("{:.0}", h * 100.0), "%", h, theme::ratio_color(h)) + 6.0;
            match i.quantum_fuel {
                Some(qf) => {
                    labeled_bar(p, x0, x1, fy, "Carburant QT", &format!("{:.0}", qf * 100.0), "%", qf, theme::ratio_color(qf));
                }
                None => {
                    labeled_bar(p, x0, x1, fy, "Carburant QT", "—", "", 0.0, theme::MUTED);
                }
            }
        }
        None => {
            fy = labeled_bar(p, x0, x1, fy, "Hydrogène", "—", "", 0.0, theme::MUTED) + 6.0;
            labeled_bar(p, x0, x1, fy, "Carburant QT", "—", "", 0.0, theme::MUTED);
        }
    }
}

// ============================================================ 6. mission / economy

fn mission_module(p: &Painter, rect: Rect, s: &TelemetryState, t: f64) {
    let cr = frame(p, rect, "Mission & économie", "ECO-06", theme::ACCENT);
    let (x0, x1) = (cr.left(), cr.right());
    let mut y = cr.top();
    let eco_top = cr.bottom() - 292.0;

    // Tracked contract.
    match data::contract_details(s).filter(|_| data::contract(s).is_some()) {
        None => {
            dim_center(p, Rect::from_min_max(Pos2::new(x0, y), Pos2::new(x1, eco_top - 14.0)), "Aucun contrat suivi");
        }
        Some(c) => {
            let tr = wrapped(p, Pos2::new(x0, y - 2.0), &c.title, theme::font_bold(24.0), theme::TEXT_BRIGHT, cr.width(), 2);
            y = tr.bottom() + 2.0;
            if !c.giver_name.is_empty() {
                caps(p, Pos2::new(x0, y + 8.0), Align2::LEFT_CENTER, &c.giver_name, 14.0, theme::ACCENT);
                y += 22.0;
            }
            y += 6.0;
            caps(p, Pos2::new(x0, y + 7.0), Align2::LEFT_CENTER, "Objectif", 13.0, theme::MUTED);
            y += 16.0;
            let obj = c.current_objective.as_ref().map(|o| o.text.as_str()).unwrap_or("—");
            p.line_segment([Pos2::new(x0, y + 2.0), Pos2::new(x0, y + 44.0)], Stroke::new(2.0, theme::ACCENT));
            let or = wrapped(p, Pos2::new(x0 + 10.0, y), obj, theme::font_body(19.0), theme::TEXT, cr.width() - 10.0, 3);
            y = or.bottom().max(y + 44.0) + 10.0;
            // Progress.
            let total = c.objectives_total.max(1);
            let done = c.objectives_completed.min(total);
            caps(p, Pos2::new(x0, y + 10.0), Align2::LEFT_CENTER, "Progression", 13.0, theme::MUTED);
            text(p, Pos2::new(x1, y + 10.0), Align2::RIGHT_CENTER, &format!("{done} / {total}"), theme::font_mono(20.0), theme::ACCENT, 100.0);
            y += 24.0;
            let gw = (cr.width() - 6.0 * (total as f32 - 1.0)) / total as f32;
            for i in 0..total {
                let r = Rect::from_min_size(Pos2::new(x0 + i as f32 * (gw + 6.0), y), Vec2::new(gw, 12.0));
                let col = if i < done {
                    theme::ACCENT
                } else if i == done {
                    alpha(theme::ACCENT, 0.25 + 0.3 * theme::pulse(t, 1.0))
                } else {
                    theme::OFF
                };
                p.add(Shape::convex_polygon(widgets::chamfer(r, 4.0), col, Stroke::NONE));
            }
            y += 22.0;
            // Countdown.
            if let Some(end) = c.ends_at_unix_ms {
                let secs = data::ms_until(end) / 1000;
                let col = if secs < 300 { theme::BAD } else if secs < 900 { theme::WARN } else { theme::TEXT_BRIGHT };
                if y + 30.0 < eco_top {
                    caps(p, Pos2::new(x0, y + 14.0), Align2::LEFT_CENTER, "Temps restant", 13.0, theme::MUTED);
                    text(p, Pos2::new(x1, y + 14.0), Align2::RIGHT_CENTER, &countdown(secs), theme::font_mono(28.0), col, 160.0);
                }
            }
        }
    }

    // Economy (anchored at the bottom).
    let mut y = eco_top;
    section(p, x0, x1, y, "Économie");
    y += 16.0;
    let bal = data::actor_state(s).map(|a| a.uec_balance);
    caps(p, Pos2::new(x0, y + 8.0), Align2::LEFT_CENTER, "Solde", 13.0, theme::MUTED);
    y += 18.0;
    let bs = bal.map(fmt::group_digits).unwrap_or_else(|| "—".into());
    let size = if bs.len() > 11 { 34.0 } else { 40.0 };
    value_unit(p, Pos2::new(x0, y + 22.0), Align2::LEFT_CENTER, &bs, size, "aUEC", theme::ACCENT, alpha(theme::ACCENT, 0.7));
    y += 50.0;
    let cw = (cr.width() - 8.0) / 2.0;
    let r1 = Rect::from_min_size(Pos2::new(x0, y), Vec2::new(cw, 60.0));
    let r2 = Rect::from_min_size(Pos2::new(x0 + cw + 8.0, y), Vec2::new(cw, 60.0));
    recess(p, r1, theme::LINE);
    recess(p, r2, theme::LINE);
    let d = s.session.uec_delta;
    let dc = if d > 0 { theme::GOOD } else if d < 0 { theme::BAD } else { theme::TEXT };
    let ds = if d > 0 { format!("+{}", fmt::group_digits(d)) } else { fmt::group_digits(d) };
    caps(p, r1.left_top() + Vec2::new(10.0, 12.0), Align2::LEFT_CENTER, "Gain session", 13.0, theme::MUTED);
    text(p, Pos2::new(r1.left() + 10.0, r1.bottom() - 18.0), Align2::LEFT_CENTER, &ds, theme::font_mono(24.0), dc, cw - 16.0);
    let ph = s.session.uec_per_hour;
    let phs = if ph.is_finite() && ph.abs() >= 1.0 { fmt::group_digits(ph.round() as i64) } else { "0".into() };
    caps(p, r2.left_top() + Vec2::new(10.0, 12.0), Align2::LEFT_CENTER, "aUEC / heure", 13.0, theme::MUTED);
    text(p, Pos2::new(r2.left() + 10.0, r2.bottom() - 18.0), Align2::LEFT_CENTER, &phs, theme::font_mono(24.0), theme::ACCENT, cw - 16.0);
    y += 68.0;
    // Session stats.
    let dur = s.session.started.map(|st| st.elapsed().as_secs() as i64).unwrap_or(0);
    let stats: [(&str, String); 3] = [
        ("Session", countdown(dur)),
        ("Sauts QT", s.session.quantum_jumps.to_string()),
        ("Contrats", s.session.contracts_completed.to_string()),
    ];
    let sw = cr.width() / 3.0;
    for (i, (cap, val)) in stats.iter().enumerate() {
        let sx = x0 + i as f32 * sw;
        caps(p, Pos2::new(sx, y + 8.0), Align2::LEFT_CENTER, cap, 13.0, theme::MUTED);
        text(p, Pos2::new(sx, y + 32.0), Align2::LEFT_CENTER, val, theme::font_mono(22.0), theme::TEXT_BRIGHT, sw - 6.0);
    }
    y += 54.0;
    let spark = Rect::from_min_max(Pos2::new(x0, y), Pos2::new(x1, cr.bottom()));
    if spark.height() > 20.0 {
        sparkline(p, spark, &s.uec, theme::ACCENT);
    }
}

fn sparkline(p: &Painter, rect: Rect, h: &History, color: Color32) {
    p.rect_filled(rect, 0.0, Color32::from_rgba_premultiplied(2, 8, 14, 140));
    p.rect_stroke(rect, 0.0, Stroke::new(1.0, alpha(theme::LINE, 0.6)), egui::StrokeKind::Inside);
    let pts = h.as_vec();
    let Some((lo, hi)) = h.min_max() else {
        return;
    };
    if pts.len() < 2 {
        return;
    }
    let (t0, t1) = (pts[0][0], pts[pts.len() - 1][0]);
    let span_t = (t1 - t0).max(1e-6);
    let span_v = (hi - lo).max(1.0);
    let inner = rect.shrink2(Vec2::new(4.0, 6.0));
    let line: Vec<Pos2> = pts
        .iter()
        .map(|q| {
            Pos2::new(
                inner.left() + ((q[0] - t0) / span_t) as f32 * inner.width(),
                inner.bottom() - ((q[1] - lo) / span_v) as f32 * inner.height(),
            )
        })
        .collect();
    p.add(Shape::line(line.clone(), Stroke::new(5.0, alpha(color, 0.12))));
    p.add(Shape::line(line, Stroke::new(1.8, color)));
}

// ============================================================ 7. event feed

fn kind_style(k: EventKind) -> (&'static str, Color32) {
    match k {
        EventKind::Game => ("JEU", theme::BAD),
        EventKind::Location => ("LIEU", theme::PRIMARY),
        EventKind::Vehicle => ("VÉHIC", theme::SHIELD),
        EventKind::Economy => ("ÉCO", theme::ACCENT),
        EventKind::Vitals => ("SANTÉ", theme::GOOD),
        EventKind::System => ("SYS", theme::MUTED),
    }
}

fn feed_module(p: &Painter, rect: Rect, s: &TelemetryState) {
    let cr = frame(p, rect, "Flux", "LOG-07", theme::PRIMARY);
    if s.events.is_empty() {
        dim_center(p, cr, "Aucun événement");
        return;
    }
    let row_h = 54.0;
    let n = ((cr.height() + 4.0) / row_h).floor().max(1.0) as usize;
    for (i, e) in s.events.iter().rev().take(n).enumerate() {
        let y = cr.top() + i as f32 * row_h;
        let fade = if i == 0 { 1.0 } else { (1.0 - i as f32 * 0.07).max(0.45) };
        let (lbl, col) = kind_style(e.kind);
        let r = Rect::from_min_size(Pos2::new(cr.left(), y), Vec2::new(cr.width(), row_h - 6.0));
        if i == 0 {
            p.rect_filled(r, 2.0, alpha(col, 0.08));
        }
        p.rect_filled(Rect::from_min_size(r.left_top(), Vec2::new(3.0, r.height())), 0.0, alpha(col, fade));
        text(p, Pos2::new(r.left() + 12.0, r.top() + 12.0), Align2::LEFT_CENTER, &e.at.format("%H:%M:%S").to_string(), theme::font_mono(15.0), alpha(theme::MUTED, fade), 90.0);
        caps(p, Pos2::new(r.left() + 96.0, r.top() + 12.0), Align2::LEFT_CENTER, lbl, 14.0, alpha(col, fade));
        text(
            p,
            Pos2::new(r.left() + 12.0, r.bottom() - 13.0),
            Align2::LEFT_CENTER,
            &e.message,
            theme::font_body(18.0),
            alpha(if i == 0 { theme::TEXT_BRIGHT } else { theme::TEXT }, fade),
            r.width() - 18.0,
        );
    }
}
