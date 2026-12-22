//! "Vaisseau": cockpit MFD — identity header, flight instrument cluster, caution/warning panel,
//! shields & hull, flight state, power grid, quantum travel, IFCS and history charts.

use sc_core::i18n::tr;
use sc_core::trf;
use egui::{Align2, Color32, Margin, Painter, Pos2, Rect, RichText, Sense, Shape, Stroke, Ui, Vec2};
use sc_core::TelemetryState;
use sc_proto::{
    Availability, QuantumTravelState, VehicleComponentDeploymentState, VehicleFlightInstruments,
    VehicleMasterMode, VehicleState,
};

use crate::theme::{self, alpha};
use crate::widgets::{self, Tone};
use crate::{data, fmt};

const GAP: f32 = 12.0;

pub fn show(ui: &mut Ui, s: &TelemetryState) {
    if widgets::is_wide(ui) {
        show_wide(ui, s);
        return;
    }
    let Some(v) = data::vehicle(s) else {
        no_vehicle(ui);
        ui.add_space(GAP);
        charts(ui, s);
        return;
    };

    header_plate(ui, v);
    ui.add_space(GAP);

    split(
        ui,
        0.58,
        900.0,
        |ui| {
            instruments_card(ui, s, v, None);
            ui.add_space(GAP);
            flight_state_card(ui, s, v, None);
        },
        |ui| {
            annunciator_card(ui, v);
            ui.add_space(GAP);
            shields_card(ui, v, None);
        },
    );
    ui.add_space(GAP);

    widgets::responsive_columns(ui, 2, 360.0, |ui, i| match i {
        0 => power_card(ui, v),
        _ => quantum_card(ui, v, s.qt_distance_m, None),
    });

    ifcs_card(ui, v, None);
    ui.add_space(GAP);
    charts(ui, s);
}

// ============================================================ Xeneon Edge (wide) layout

/// Ultra-wide layout (2560x720): one row of six columns sized to fit the page height.
fn show_wide(ui: &mut Ui, s: &TelemetryState) {
    let top = ui.cursor().top();
    let bottom = top + widgets::page_height(ui).min(ui.clip_rect().bottom() - top) - 4.0;
    let Some(v) = data::vehicle(s) else {
        no_vehicle(ui);
        ui.add_space(GAP);
        let until = bottom - 14.0;
        widgets::panel(ui, tr("Historique de vol"), "REC-08", |ui| {
            fill_to(ui, Some(bottom));
            wide_row(ui, &[1.0; 5], |ui, i| chart(ui, s, i, until));
        });
        return;
    };
    wide_row(ui, &[1.05, 1.35, 1.25, 1.05, 1.1, 0.95], |ui, col| match col {
        0 => {
            header_plate_wide(ui, v);
            ui.add_space(GAP);
            flight_state_card(ui, s, v, Some(bottom));
        }
        1 => instruments_card(ui, s, v, Some(bottom)),
        2 => {
            annunciator_card(ui, v);
            ui.add_space(GAP);
            shields_card(ui, v, Some(bottom));
        }
        3 => {
            power_card(ui, v);
            ui.add_space(GAP);
            quantum_card(ui, v, s.qt_distance_m, Some(bottom));
        }
        4 => ifcs_card(ui, v, Some(bottom)),
        _ => {
            // Five stacked compact charts filling the column.
            widgets::panel(ui, tr("Historique de vol"), "REC-08", |ui| {
                fill_to(ui, Some(bottom));
                for i in 0..5 {
                    if i > 0 {
                        ui.add_space(4.0);
                    }
                    // Share what is left between the remaining charts.
                    let left = bottom - 12.0 - ui.cursor().top();
                    let until = ui.cursor().top() + left / (5 - i) as f32 - 4.0;
                    chart(ui, s, i, until);
                }
            });
        }
    });
}

/// Inside a panel body: grow the body so the panel ends at `bottom` (panel bottom margin = 12).
fn fill_to(ui: &mut Ui, bottom: Option<f32>) {
    if let Some(b) = bottom {
        let h = b - 12.0 - ui.cursor().top();
        if h > 0.0 {
            ui.set_min_height(h);
        }
    }
}

/// Side-by-side columns with relative widths.
fn wide_row(ui: &mut Ui, weights: &[f32], mut add: impl FnMut(&mut Ui, usize)) {
    let avail = ui.available_width();
    let total: f32 = weights.iter().sum();
    let free = avail - GAP * (weights.len() as f32 - 1.0);
    ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing.x = GAP;
        for (i, w) in weights.iter().enumerate() {
            let cw = (free * w / total).floor();
            ui.allocate_ui_with_layout(Vec2::new(cw, 0.0), egui::Layout::top_down(egui::Align::Min), |ui| {
                ui.set_width(cw);
                add(ui, i);
            });
        }
    });
}

/// Header plate compacted into a column: title block then a grid of status chips.
fn header_plate_wide(ui: &mut Ui, v: &VehicleState) {
    plate(ui, theme::primary(), |ui| {
        let w = ui.available_width();
        ui.spacing_mut().item_spacing.y = 2.0;
        ui.label(RichText::new(trf!("VÉHICULE ACTIF · {}", "ACTIVE VEHICLE · {}", fmt::label_vehicle_type(v.r#type).to_uppercase())).font(theme::font_mono(12.0)).color(alpha(theme::primary(), 0.75)));
        let name = if v.name.is_empty() { v.class_name.as_str() } else { v.name.as_str() };
        let upper = name.to_uppercase();
        // Shrink the display font until the name fits the column.
        let mut size = 26.0;
        while size > 16.0 {
            let gw = ui.painter().layout_no_wrap(upper.clone(), theme::font_display(size), theme::text_bright()).size().x
                + upper.chars().count() as f32 * 2.0;
            if gw <= w {
                break;
            }
            size -= 1.0;
        }
        ui.label(RichText::new(upper).font(theme::font_display(size)).color(theme::text_bright()).extra_letter_spacing(2.0));
        ui.horizontal_wrapped(|ui| {
            if !v.manufacturer.is_empty() {
                ui.label(caps(&v.manufacturer, 13.5, theme::accent()));
                ui.label(RichText::new("·").color(theme::muted()));
            }
            ui.label(RichText::new(&v.class_name).font(theme::font_mono(13.0)).color(theme::muted()));
        });
        ui.add_space(8.0);
        let gap = 8.0;
        let half = ((w - gap) / 2.0).floor();
        ui.spacing_mut().item_spacing = Vec2::new(gap, gap);
        ui.horizontal(|ui| {
            hull_chip(ui, v, half);
            mode_block(ui, v, half);
        });
        ui.horizontal(|ui| doors_chip(ui, v, w));
        ui.horizontal(|ui| lights_chip(ui, v, w));
    });
}

fn chart(ui: &mut Ui, s: &TelemetryState, i: usize, until: f32) {
    match i {
        0 => compact_plot(ui, "v_speed", tr("Vitesse"), &s.speed, theme::primary(), "m/s", until),
        1 => compact_plot(ui, "v_alt", "Altitude", &s.altitude, theme::violet(), "m", until),
        2 => compact_plot(ui, "v_g", tr("Facteur de charge"), &s.g_force, theme::warn(), "G", until),
        3 => compact_plot(ui, "v_shields", tr("Boucliers"), &s.shields, theme::shield(), "", until),
        _ => compact_plot(ui, "v_hull", tr("Coque"), &s.hull, theme::good(), "", until),
    }
}

/// [`widgets::history_plot`] whose plot ends at the y coordinate `until` (wide layout).
fn compact_plot(ui: &mut Ui, id: &str, title: &str, h: &sc_core::History, color: Color32, unit: &'static str, until: f32) {
    ui.horizontal(|ui| {
        ui.label(RichText::new(title.to_uppercase()).font(theme::font_bold(12.5)).color(theme::muted()).extra_letter_spacing(0.8));
        if let Some(v) = h.last() {
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.label(RichText::new(format!("{v:.1} {unit}")).font(theme::font_mono(14.0)).color(color));
            });
        }
    });
    let points = h.as_vec();
    let height = (until - ui.cursor().top()).max(50.0);
    let bg = ui.painter().add(Shape::Noop);
    let resp = egui_plot::Plot::new(id)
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
                p.line(egui_plot::Line::new(title.to_string(), egui_plot::PlotPoints::from(points)).color(color).width(1.8).fill(0.0).fill_alpha(0.12));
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

// ============================================================ layout helpers

/// Two columns with a `ratio` split when the width allows it, stacked otherwise.
fn split(ui: &mut Ui, ratio: f32, min_total: f32, left: impl FnOnce(&mut Ui), right: impl FnOnce(&mut Ui)) {
    let avail = ui.available_width();
    if avail < min_total {
        left(ui);
        ui.add_space(GAP);
        right(ui);
        return;
    }
    let lw = ((avail - GAP) * ratio).floor();
    let rw = avail - GAP - lw;
    ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing.x = GAP;
        ui.allocate_ui_with_layout(Vec2::new(lw, 0.0), egui::Layout::top_down(egui::Align::Min), |ui| {
            ui.set_width(lw);
            left(ui);
        });
        ui.allocate_ui_with_layout(Vec2::new(rw, 0.0), egui::Layout::top_down(egui::Align::Min), |ui| {
            ui.set_width(rw);
            right(ui);
        });
    });
}

/// Chamfered plate without title strip (header plates).
fn plate<R>(ui: &mut Ui, accent: Color32, body: impl FnOnce(&mut Ui) -> R) -> R {
    let bg = ui.painter().add(Shape::Noop);
    let inner = egui::Frame::new()
        .inner_margin(Margin { left: 18, right: 18, top: 12, bottom: 12 })
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            body(ui)
        });
    let rect = inner.response.rect;
    let mut shapes = widgets::paint_plate(rect, 16.0, theme::panel_hi(), theme::line_bright(), accent);
    // Holo sheen on the left third.
    let sheen = Rect::from_min_max(rect.left_top() + Vec2::new(16.0, 1.0), Pos2::new(rect.left() + rect.width() * 0.45, rect.bottom() - 1.0));
    let mut mesh = egui::epaint::Mesh::default();
    let l = alpha(accent, 0.10);
    for (pos, c) in [
        (sheen.left_top(), l),
        (sheen.right_top(), Color32::TRANSPARENT),
        (sheen.right_bottom(), Color32::TRANSPARENT),
        (sheen.left_bottom(), l),
    ] {
        mesh.vertices.push(egui::epaint::Vertex { pos, uv: egui::epaint::WHITE_UV, color: c });
    }
    mesh.indices.extend_from_slice(&[0, 1, 2, 0, 2, 3]);
    shapes.push(Shape::mesh(mesh));
    ui.painter().set(bg, Shape::Vec(shapes));
    inner.inner
}

/// Dark recessed cell (instrument bezel) with a thin border.
fn recess(p: &Painter, rect: Rect, border: Color32) {
    let pts = widgets::chamfer(rect, 6.0);
    p.add(Shape::convex_polygon(pts.clone(), theme::dark(2, 6, 12, 215), Stroke::NONE));
    let shade = Rect::from_min_max(rect.left_top() + Vec2::new(6.0, 1.0), Pos2::new(rect.right() - 1.0, rect.top() + 7.0));
    theme::vertical_gradient(p, shade, theme::dark(0, 0, 0, 110), Color32::TRANSPARENT);
    p.add(Shape::closed_line(pts, Stroke::new(1.0, border)));
}

fn caps(text: &str, size: f32, color: Color32) -> RichText {
    RichText::new(text.to_uppercase()).font(theme::font_bold(size)).color(color).extra_letter_spacing(1.0)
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

/// Distance split into value + unit (for large readouts).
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

fn time_now(ui: &Ui) -> f64 {
    ui.input(|i| i.time)
}

fn animate(ui: &Ui) {
    ui.ctx().request_repaint_after(std::time::Duration::from_millis(50));
}

// ============================================================ custom instruments

/// Cockpit radial gauge: lit tick ring, needle, optional peak marker and red zone,
/// mono value + unit under the hub and a caption at the bottom.
#[allow(clippy::too_many_arguments)]
fn instrument_arc(
    ui: &mut Ui,
    size: f32,
    ratio: f32,
    value: &str,
    unit: &str,
    caption: &str,
    color: Color32,
    peak: Option<f32>,
    red_from: Option<f32>,
) {
    let ratio = if ratio.is_finite() { ratio.clamp(0.0, 1.0) } else { 0.0 };
    let (rect, _) = ui.allocate_exact_size(Vec2::new(size, size), Sense::hover());
    let p = ui.painter_at(rect.expand(4.0));
    let c = Pos2::new(rect.center().x, rect.top() + size * 0.47);
    let r = size * 0.38;
    let (a0, sweep) = (135.0_f32, 270.0_f32);
    let pt = |deg: f32, rad: f32| {
        let a = deg.to_radians();
        c + Vec2::new(a.cos(), a.sin()) * rad
    };
    let arc = |from: f32, to: f32, rad: f32| -> Vec<Pos2> {
        let n = ((to - from).abs() / 3.0).ceil().max(2.0) as usize;
        (0..=n).map(|i| pt(from + (to - from) * i as f32 / n as f32, rad)).collect()
    };

    // Bezel.
    p.circle_filled(c, r + 16.0, theme::dark(2, 7, 14, 200));
    p.circle_stroke(c, r + 16.0, Stroke::new(1.0, theme::line()));
    p.circle_stroke(c, r + 19.0, Stroke::new(1.0, alpha(theme::line(), 0.4)));
    if let Some(rf) = red_from {
        p.add(Shape::line(arc(a0 + sweep * rf, a0 + sweep, r + 12.0), Stroke::new(3.0, alpha(theme::bad(), 0.75))));
    }
    // Tick ring, lit up to the value.
    let n = 40;
    for i in 0..=n {
        let f = i as f32 / n as f32;
        let a = a0 + sweep * f;
        let major = i % 5 == 0;
        let len = if major { 8.0 } else { 4.0 };
        let col = if f <= ratio + 1e-4 && ratio > 0.0 { alpha(color, if major { 1.0 } else { 0.75 }) } else if major { theme::line_bright() } else { theme::line() };
        p.line_segment([pt(a, r + 2.0), pt(a, r + 2.0 + len)], Stroke::new(if major { 1.8 } else { 1.0 }, col));
    }
    // Track and value arc.
    p.add(Shape::line(arc(a0, a0 + sweep, r - 5.0), Stroke::new(5.0, theme::off())));
    if ratio > 0.0 {
        let end = a0 + sweep * ratio;
        p.add(Shape::line(arc(a0, end, r - 5.0), Stroke::new(13.0, alpha(color, 0.12))));
        p.add(Shape::line(arc(a0, end, r - 5.0), Stroke::new(5.0, color)));
    }
    // Peak marker.
    if let Some(pk) = peak.filter(|v| v.is_finite() && *v > 0.0) {
        let a = a0 + sweep * pk.clamp(0.0, 1.0);
        let tip = pt(a, r + 1.0);
        let dir = (tip - c).normalized();
        let perp = Vec2::new(-dir.y, dir.x);
        p.add(Shape::convex_polygon(
            vec![tip, tip + dir * 9.0 + perp * 5.0, tip + dir * 9.0 - perp * 5.0],
            theme::accent(),
            Stroke::NONE,
        ));
    }
    // Needle.
    let na = a0 + sweep * ratio;
    let dir = (pt(na, 1.0) - c).normalized();
    let perp = Vec2::new(-dir.y, dir.x);
    p.add(Shape::convex_polygon(
        vec![c + perp * 3.5, c + dir * (r - 14.0), c - perp * 3.5, c - dir * 8.0],
        alpha(theme::text_bright(), 0.92),
        Stroke::NONE,
    ));
    p.circle_filled(c, 6.0, theme::bg_deep());
    p.circle_stroke(c, 6.0, Stroke::new(1.5, color));
    // Value and caption.
    p.text(c + Vec2::new(0.0, r * 0.66), Align2::CENTER_CENTER, value, theme::font_mono(size * 0.15), theme::text_bright());
    p.text(c + Vec2::new(0.0, r * 0.66 + size * 0.095), Align2::CENTER_CENTER, unit, theme::font_mono(size * 0.07), theme::muted());
    p.text(
        Pos2::new(c.x, rect.bottom() - size * 0.035),
        Align2::CENTER_CENTER,
        caption.to_uppercase(),
        theme::font_bold(size * 0.08),
        alpha(color, 0.85),
    );
}

/// Up/down chevron arrow.
fn paint_arrow(p: &Painter, c: Pos2, up: bool, color: Color32, s: f32) {
    let k = if up { -1.0 } else { 1.0 };
    for (j, a) in [(0.0, 1.0), (s * 0.7, 0.45)] {
        let tip = c + Vec2::new(0.0, k * (s - j));
        p.add(Shape::line(
            vec![tip + Vec2::new(-s * 0.8, -k * s * 0.7), tip, tip + Vec2::new(s * 0.8, -k * s * 0.7)],
            Stroke::new(2.0, alpha(color, a)),
        ));
    }
}

/// Recessed digital readout: caption, large mono value + unit, optional trend arrow.
fn readout_cell(ui: &mut Ui, w: f32, caption: &str, value: &str, unit: &str, color: Color32, arrow: Option<bool>) {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(w, 58.0), Sense::hover());
    let p = ui.painter();
    recess(p, rect, theme::line());
    p.text(rect.left_top() + Vec2::new(10.0, 8.0), Align2::LEFT_TOP, caption.to_uppercase(), theme::font_bold(11.5), theme::muted());
    let g = p.layout_no_wrap(value.to_owned(), theme::font_mono(23.0), color);
    let vpos = Pos2::new(rect.left() + 10.0, rect.bottom() - 8.0 - g.size().y);
    let vw = g.size().x;
    p.galley(vpos, g, color);
    p.text(Pos2::new(vpos.x + vw + 4.0, rect.bottom() - 11.0), Align2::LEFT_BOTTOM, unit, theme::font_mono(12.0), theme::muted());
    if let Some(up) = arrow {
        paint_arrow(p, Pos2::new(rect.right() - 16.0, rect.center().y + 4.0), up, color, 6.0);
    }
}

/// Animated deployment indicator for gear / VTOL / transformation.
fn deploy_row(ui: &mut Ui, label: &str, state: Option<i32>) {
    let t = time_now(ui);
    let st = state.and_then(|v| VehicleComponentDeploymentState::try_from(v).ok());
    let (fill, color, moving, reverse) = match st {
        Some(VehicleComponentDeploymentState::Deployed) => (1.0, theme::good(), false, false),
        Some(VehicleComponentDeploymentState::Deploying) => (0.0, theme::warn(), true, false),
        Some(VehicleComponentDeploymentState::Retracting) => (0.0, theme::warn(), true, true),
        Some(VehicleComponentDeploymentState::Retracted) => (0.0, theme::primary(), false, false),
        _ => (0.0, theme::muted(), false, false),
    };
    if moving {
        animate(ui);
    }
    let txt = state.map(fmt::label_deployment).unwrap_or("—");
    let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 30.0), Sense::hover());
    let p = ui.painter();
    recess(p, rect, alpha(color, 0.35));
    let lr = p.text(rect.left_center() + Vec2::new(10.0, 0.0), Align2::LEFT_CENTER, label.to_uppercase(), theme::font_bold(12.5), theme::text());
    p.text(rect.right_center() - Vec2::new(10.0, 0.0), Align2::RIGHT_CENTER, txt.to_uppercase(), theme::font_bold(12.5), color);
    // Chevron track in the middle.
    let x0 = (rect.left() + rect.width() * 0.30).max(lr.right() + 14.0);
    let x1 = rect.right() - rect.width() * 0.30;
    let n = 8;
    let step = (x1 - x0) / n as f32;
    let phase = ((t * 1.6).fract() * n as f64) as usize;
    for i in 0..n {
        let x = x0 + step * (i as f32 + 0.5);
        let cy = rect.center().y;
        let h = 6.0;
        let on = if moving {
            let k = if reverse { n - 1 - i } else { i };
            let d = (phase + n - k) % n;
            if d < 3 { 1.0 - d as f32 * 0.3 } else { 0.12 }
        } else if fill > 0.0 {
            0.95
        } else if st.is_some() {
            0.18
        } else {
            0.08
        };
        let dirx = if reverse { -1.0 } else { 1.0 };
        p.add(Shape::line(
            vec![Pos2::new(x - 3.0 * dirx, cy - h), Pos2::new(x + 3.0 * dirx, cy), Pos2::new(x - 3.0 * dirx, cy + h)],
            Stroke::new(2.0, alpha(color, on)),
        ));
    }
}

// ============================================================ empty state

fn no_vehicle(ui: &mut Ui) {
    plate(ui, theme::muted(), |ui| {
        ui.horizontal(|ui| {
            let (r, _) = ui.allocate_exact_size(Vec2::new(64.0, 64.0), Sense::hover());
            let p = ui.painter();
            let c = r.center();
            let t = time_now(ui);
            animate(ui);
            p.circle_stroke(c, 28.0, Stroke::new(1.0, theme::line()));
            p.circle_stroke(c, 18.0, Stroke::new(1.0, alpha(theme::line(), 0.6)));
            let a = (t * 1.5) as f32;
            p.line_segment([c, c + Vec2::new(a.cos(), a.sin()) * 28.0], Stroke::new(1.5, alpha(theme::primary(), 0.7)));
            p.circle_filled(c, 3.0, theme::primary());
            ui.add_space(8.0);
            ui.vertical(|ui| {
                ui.add_space(6.0);
                ui.label(caps(tr("Aucun véhicule · liaison MFD en attente"), 12.0, theme::muted()));
                ui.label(RichText::new(tr("PAS DANS UN VÉHICULE")).font(theme::font_display(22.0)).color(theme::text_bright()).extra_letter_spacing(2.0));
                ui.label(RichText::new(tr("Montez à bord et prenez un siège pour activer les instruments.")).color(theme::muted()));
            });
        });
    });
}

// ============================================================ header

fn header_plate(ui: &mut Ui, v: &VehicleState) {
    plate(ui, theme::primary(), |ui| {
        let name = if v.name.is_empty() { v.class_name.as_str() } else { v.name.as_str() };
        let name_w = ui
            .painter()
            .layout_no_wrap(name.to_uppercase(), theme::font_display(26.0), theme::text_bright())
            .size()
            .x
            + name.chars().count() as f32 * 2.0;
        if ui.available_width() >= name_w + 640.0 {
            ui.horizontal(|ui| {
                header_title(ui, v);
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| header_chips(ui, v));
            });
        } else {
            header_title(ui, v);
            ui.add_space(6.0);
            let w = ui.available_width();
            ui.allocate_ui_with_layout(Vec2::new(w, 64.0), egui::Layout::right_to_left(egui::Align::Center), |ui| header_chips(ui, v));
        }
    });
}

fn header_title(ui: &mut Ui, v: &VehicleState) {
    ui.vertical(|ui| {
        ui.spacing_mut().item_spacing.y = 2.0;
        ui.label(RichText::new(trf!("VÉHICULE ACTIF · {}", "ACTIVE VEHICLE · {}", fmt::label_vehicle_type(v.r#type).to_uppercase())).font(theme::font_mono(12.0)).color(alpha(theme::primary(), 0.75)));
        let name = if v.name.is_empty() { v.class_name.as_str() } else { v.name.as_str() };
        ui.label(RichText::new(name.to_uppercase()).font(theme::font_display(26.0)).color(theme::text_bright()).extra_letter_spacing(2.0));
        ui.horizontal(|ui| {
            if !v.manufacturer.is_empty() {
                ui.label(caps(&v.manufacturer, 13.5, theme::accent()));
                ui.label(RichText::new("·").color(theme::muted()));
            }
            ui.label(RichText::new(&v.class_name).font(theme::font_mono(13.0)).color(theme::muted()));
        });
    });
}

/// Chips in right-to-left order (hull, mode, doors, lights).
fn header_chips(ui: &mut Ui, v: &VehicleState) {
    ui.spacing_mut().item_spacing.x = 10.0;
    hull_chip(ui, v, 150.0);

    // Master mode.
    mode_block(ui, v, 124.0);

    // Status chips.
    doors_chip(ui, v, 0.0);
    lights_chip(ui, v, 0.0);
}

/// Hull integrity readout with a vertical bar.
fn hull_chip(ui: &mut Ui, v: &VehicleState, w: f32) {
    let hull = v.health;
    let hc = hull.map(theme::ratio_color).unwrap_or(theme::muted());
    let (r, _) = ui.allocate_exact_size(Vec2::new(w, 64.0), Sense::hover());
    let p = ui.painter();
    recess(p, r, alpha(hc, 0.5));
    p.text(r.left_top() + Vec2::new(10.0, 7.0), Align2::LEFT_TOP, tr("INTÉGRITÉ COQUE"), theme::font_bold(11.5), theme::muted());
    let txt = hull.map(|h| format!("{:.0}", h * 100.0)).unwrap_or_else(|| "—".into());
    let g = p.layout_no_wrap(txt, theme::font_mono(28.0), hc);
    let gp = Pos2::new(r.left() + 10.0, r.bottom() - 10.0 - g.size().y);
    let gw = g.size().x;
    p.galley(gp, g, hc);
    p.text(Pos2::new(gp.x + gw + 3.0, r.bottom() - 13.0), Align2::LEFT_BOTTOM, "%", theme::font_mono(13.0), theme::muted());
    if let Some(h) = hull {
        let bar = Rect::from_min_max(Pos2::new(r.right() - 12.0, r.top() + 10.0), Pos2::new(r.right() - 7.0, r.bottom() - 10.0));
        p.rect_filled(bar, 0.0, theme::off());
        let fill = Rect::from_min_max(Pos2::new(bar.left(), bar.bottom() - bar.height() * h.clamp(0.0, 1.0)), bar.right_bottom());
        p.rect_filled(fill, 0.0, hc);
    }
}

fn doors_chip(ui: &mut Ui, v: &VehicleState, min_w: f32) {
    let (dtxt, dcol) = match &v.doors {
        Some(d) => (
            format!("{} · {}", fmt::label_door_open(d.open_state), fmt::label_door_lock(d.lock_state)),
            theme::primary(),
        ),
        None => ("—".into(), theme::muted()),
    };
    status_chip(ui, ChipIcon::Door, tr("Portes"), &dtxt, dcol, min_w);
}

fn lights_chip(ui: &mut Ui, v: &VehicleState, min_w: f32) {
    status_chip(
        ui,
        ChipIcon::Light,
        tr("Feux extérieurs"),
        fmt::on_off(v.lights_enabled),
        if v.lights_enabled { theme::accent() } else { theme::muted() },
        min_w,
    );
}

fn mode_block(ui: &mut Ui, v: &VehicleState, w: f32) {
    let (r, _) = ui.allocate_exact_size(Vec2::new(w, 64.0), Sense::hover());
    let t = time_now(ui);
    let p = ui.painter();
    let (label, spooled, color) = match &v.master_mode {
        Some(m) => {
            let c = match VehicleMasterMode::try_from(m.mode) {
                Ok(VehicleMasterMode::Scm) => theme::accent(),
                Ok(VehicleMasterMode::Navigation) => theme::primary(),
                Ok(VehicleMasterMode::Stealth) => theme::violet(),
                _ => theme::muted(),
            };
            (fmt::label_master_mode(m.mode), m.spooled, c)
        }
        None => ("—", true, theme::muted()),
    };
    let k = if spooled { 1.0 } else { 0.35 + 0.65 * theme::pulse(t, 1.5) };
    if !spooled {
        animate(ui);
    }
    let pts = widgets::chamfer(r, 9.0);
    p.add(Shape::convex_polygon(pts.clone(), alpha(color, 0.14 * k), Stroke::NONE));
    p.add(Shape::closed_line(pts, Stroke::new(1.5, alpha(color, k))));
    p.text(r.center_top() + Vec2::new(0.0, 6.0), Align2::CENTER_TOP, tr("MODE MAÎTRE"), theme::font_bold(11.0), theme::muted());
    p.text(r.center() + Vec2::new(0.0, 1.0), Align2::CENTER_CENTER, label.to_uppercase(), theme::font_display(19.0), alpha(color, 0.4 + 0.6 * k));
    let sub = if spooled { tr("ENGAGÉ") } else { tr("BASCULE EN COURS…") };
    p.text(r.center_bottom() - Vec2::new(0.0, 4.0), Align2::CENTER_BOTTOM, sub, theme::font_bold(10.5), if spooled { alpha(color, 0.7) } else { theme::warn() });
}

#[derive(Clone, Copy)]
enum ChipIcon {
    Light,
    Door,
}

fn status_chip(ui: &mut Ui, icon: ChipIcon, caption: &str, value: &str, color: Color32, min_w: f32) {
    let font = theme::font_bold(13.0);
    let vg = ui.painter().layout_no_wrap(value.to_uppercase(), font, color);
    let w = (vg.size().x + 52.0).max(120.0).max(min_w);
    let (r, _) = ui.allocate_exact_size(Vec2::new(w, 64.0), Sense::hover());
    let p = ui.painter();
    recess(p, r, alpha(color, 0.45));
    let ic = Pos2::new(r.left() + 20.0, r.center().y + 2.0);
    match icon {
        ChipIcon::Light => {
            p.circle_stroke(ic, 5.0, Stroke::new(1.5, color));
            if color != theme::muted() {
                p.circle_filled(ic, 9.0, alpha(color, 0.15));
                p.circle_filled(ic, 3.0, color);
            }
            for i in 0..8 {
                let a = (i as f32 * 45.0).to_radians();
                let d = Vec2::new(a.cos(), a.sin());
                p.line_segment([ic + d * 8.0, ic + d * 11.0], Stroke::new(1.2, color));
            }
        }
        ChipIcon::Door => {
            let dr = Rect::from_center_size(ic, Vec2::new(14.0, 20.0));
            p.rect_stroke(dr, 0.0, Stroke::new(1.5, color), egui::StrokeKind::Inside);
            p.circle_filled(Pos2::new(dr.right() - 4.0, ic.y), 1.6, color);
        }
    }
    p.text(r.left_top() + Vec2::new(38.0, 9.0), Align2::LEFT_TOP, caption.to_uppercase(), theme::font_bold(11.0), theme::muted());
    p.galley(Pos2::new(r.left() + 38.0, r.bottom() - 10.0 - vg.size().y), vg, color);
}

// ============================================================ flight instruments

fn instruments_card(ui: &mut Ui, s: &TelemetryState, v: &VehicleState, bottom: Option<f32>) {
    widgets::panel(ui, tr("Instruments de vol"), "NAV-01", |ui| {
        fill_to(ui, bottom);
        let Some(i) = data::instruments(s) else {
            widgets::placeholder(ui, tr("Instruments indisponibles"));
            return;
        };
        cluster(ui, i, v);
        ui.add_space(8.0);
        readouts(ui, i);
        ui.add_space(8.0);
        fuel_row(ui, i);
    });
}

fn cluster(ui: &mut Ui, i: &VehicleFlightInstruments, v: &VehicleState) {
    let avail = ui.available_width();
    let size = ((avail - 2.0 * 16.0) / 3.0).clamp(110.0, 190.0);
    let total = size * 3.0 + 32.0;
    let quantum = v
        .quantum_travel
        .as_ref()
        .is_some_and(|q| q.state == QuantumTravelState::Traveling as i32)
        || i.speed.abs() > 5_000.0;
    let nav = v.master_mode.as_ref().is_some_and(|m| m.mode == VehicleMasterMode::Navigation as i32);
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 16.0;
        ui.add_space(((avail - total) / 2.0).max(0.0));
        // Speed.
        let (val, unit) = speed_parts(i.speed);
        if quantum {
            instrument_arc(ui, size, 1.0, &val, unit, tr("Vitesse · QT"), theme::violet(), None, None);
        } else {
            let max = if nav { 1_300.0 } else { 300.0 };
            let caption = if nav { tr("Vitesse · NAV") } else { tr("Vitesse · SCM") };
            instrument_arc(ui, size, i.speed.abs() / max, &val, unit, caption, theme::primary(), None, Some(0.85));
        }
        // Heading.
        ui.vertical(|ui| {
            ui.add_space(size * 0.04);
            widgets::compass(ui, i.heading, size * 0.92);
        });
        // G-meter.
        match &i.g_meter {
            Some(g) => {
                let a = g.current.abs();
                let c = if a > 6.0 {
                    theme::bad()
                } else if a > 3.0 {
                    theme::warn()
                } else {
                    theme::good()
                };
                instrument_arc(
                    ui,
                    size,
                    a / 10.0,
                    &format!("{:+.1}", g.current),
                    &trf!("G · PIC {:.1}", "G · PEAK {:.1}", g.max),
                    tr("Facteur de charge"),
                    c,
                    Some(g.max.abs() / 10.0),
                    Some(0.6),
                );
            }
            None => instrument_arc(ui, size, 0.0, "—", "G", tr("Facteur de charge"), theme::muted(), None, None),
        }
    });
}

fn readouts(ui: &mut Ui, i: &VehicleFlightInstruments) {
    let avail = ui.available_width();
    let per_row = if avail > 520.0 { 4 } else { 2 };
    let w = (avail - 8.0 * (per_row as f32 - 1.0)) / per_row as f32;
    let (alt_v, alt_u) = i.altitude.map(|a| distance_parts(a as f64)).unwrap_or(("—".into(), ""));
    let (ra_v, ra_u) = distance_parts(i.radar_altitude as f64);
    let vsi = i.vertical_speed_indicator;
    let vsi_c = if vsi < -20.0 {
        theme::warn()
    } else if vsi.abs() < 0.5 {
        theme::text()
    } else {
        theme::good()
    };
    let (vsi_v, vsi_u) = if vsi.abs() < 10_000.0 { (format!("{vsi:+.1}"), "m/s") } else { (format!("{:+.1}", vsi / 1e3), "km/s") };
    let arrow = if vsi.abs() < 0.5 { None } else { Some(vsi > 0.0) };
    let cells: [(&str, String, &str, Color32, Option<bool>); 4] = [
        (tr("Altitude (niveau de la mer)"), alt_v, alt_u, theme::text_bright(), None),
        (tr("Altitude radar"), ra_v, ra_u, theme::text_bright(), None),
        (tr("Vitesse verticale"), vsi_v, vsi_u, vsi_c, arrow),
        (tr("Densité atmosphérique"), format!("{:.3}", i.atmospheric_density), "kg/m³", theme::shield(), None),
    ];
    for row in cells.chunks(per_row) {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            for (cap, val, unit, col, arr) in row {
                readout_cell(ui, w, cap, val, unit, *col, *arr);
            }
        });
    }
}

fn fuel_row(ui: &mut Ui, i: &VehicleFlightInstruments) {
    widgets::responsive_columns(ui, 3, 160.0, |ui, k| match k {
        0 => widgets::ratio_gauge(ui, tr("Hydrogène"), i.hydrogen_fuel, Tone::HighGood),
        1 => match i.quantum_fuel {
            Some(q) => widgets::ratio_gauge(ui, tr("Carburant QT"), q, Tone::HighGood),
            None => widgets::proto_gauge(ui, tr("Carburant QT"), None, "", Tone::HighGood),
        },
        _ => match &i.boost {
            Some(b) => {
                let c = if b.critical {
                    theme::bad()
                } else if b.engaged {
                    theme::accent()
                } else {
                    theme::primary()
                };
                widgets::gauge(ui, tr("Réserve boost"), b.reserves, 1.0, &fmt::fmt_pct(b.reserves), Tone::Fixed(c));
                ui.horizontal(|ui| {
                    if b.engaged {
                        widgets::badge(ui, &trf!("Poussée {}", "Thrust {}", fmt::fmt_pct(b.output)), theme::accent());
                    }
                    if b.critical {
                        widgets::badge(ui, tr("Critique"), theme::bad());
                    }
                    if !b.engaged && !b.critical {
                        ui.label(caps(tr("Boost en veille"), 11.5, theme::muted()));
                    }
                });
            }
            None => widgets::gauge(ui, tr("Réserve boost"), 0.0, 1.0, "—", Tone::Fixed(theme::muted())),
        },
    });
}

// ============================================================ caution / warning

fn annunciator_card(ui: &mut Ui, v: &VehicleState) {
    let Some(a) = &v.annunciators else {
        widgets::panel(ui, tr("Panneau d'alarmes"), "CWS-02", |ui| widgets::placeholder(ui, tr("Indisponible")));
        return;
    };
    let lights = [
        ("PWR", a.pwr, tr("Alimentation"), tr("Alim.")),
        ("WPN", a.wpn, tr("Armes"), tr("Armes")),
        ("THR", a.thr, tr("Propulseurs"), tr("Propuls.")),
        ("SHLD", a.shld, tr("Boucliers"), tr("Boucliers")),
        ("COOL", a.cool, tr("Refroidissement"), tr("Refroid.")),
        ("QDRV", a.qdrv, tr("Moteur quantique"), tr("Quantique")),
        ("RADR", a.radr, "Radar", "Radar"),
        ("PROX", a.prox, tr("Proximité"), tr("Proximité")),
        ("HIT", a.hit, "Impact", "Impact"),
        ("MISL", a.misl, "Missile", "Missile"),
    ];
    let majors = lights.iter().filter(|l| fmt::annunciator(l.1).0 == theme::bad()).count();
    let minors = lights.iter().filter(|l| fmt::annunciator(l.1).0 == theme::warn()).count();
    let accent = if majors > 0 {
        theme::bad()
    } else if minors > 0 {
        theme::warn()
    } else {
        theme::primary()
    };
    widgets::panel_tinted(ui, tr("Panneau d'alarmes"), "CWS-02", accent, |ui| {
        let t = time_now(ui);
        if lights.iter().any(|l| fmt::annunciator(l.1).1) {
            animate(ui);
        }
        // Master warning / caution.
        let avail = ui.available_width();
        let mw = (avail - 8.0) / 2.0;
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            master_light(ui, mw, tr("Alerte majeure"), majors, theme::bad(), t);
            master_light(ui, mw, tr("Alerte mineure"), minors, theme::warn(), t);
        });
        ui.add_space(6.0);
        let gap = 6.0;
        let per_row = (((avail + gap) / (80.0 + gap)).floor() as usize).clamp(2, 5);
        let w = (avail - gap * (per_row as f32 - 1.0)) / per_row as f32;
        for row in lights.chunks(per_row) {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = gap;
                for (code, st, name, short) in row {
                    annunciator_cell(ui, w, code, name, short, *st, t);
                }
            });
            ui.add_space(gap - ui.spacing().item_spacing.y);
        }
    });
}

fn master_light(ui: &mut Ui, w: f32, label: &str, count: usize, color: Color32, t: f64) {
    let (r, _) = ui.allocate_exact_size(Vec2::new(w, 30.0), Sense::hover());
    let p = ui.painter();
    let lit = count > 0;
    let k = if lit { 0.55 + 0.45 * theme::pulse(t, 1.0) } else { 0.0 };
    recess(p, r, if lit { alpha(color, 0.5 + 0.5 * k) } else { alpha(theme::line(), 0.7) });
    if lit {
        p.rect_filled(r.shrink(3.0), 0.0, alpha(color, 0.10 + 0.12 * k));
    }
    let tc = if lit { color } else { alpha(theme::muted(), 0.6) };
    p.text(r.left_center() + Vec2::new(12.0, 0.0), Align2::LEFT_CENTER, label.to_uppercase(), theme::font_bold(13.5), tc);
    p.text(r.right_center() - Vec2::new(12.0, 0.0), Align2::RIGHT_CENTER, format!("{count:02}"), theme::font_mono(15.0), tc);
}

fn annunciator_cell(ui: &mut Ui, w: f32, code: &str, name: &str, short: &str, st: i32, t: f64) {
    let (color, flashing, desc) = fmt::annunciator(st);
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, 46.0), Sense::hover());
    let p = ui.painter();
    let off = color == theme::off();
    let nominal = color == theme::good();
    // Intensity 0..1.
    let k = if off {
        0.0
    } else if nominal {
        0.35
    } else if flashing {
        0.25 + 0.75 * theme::pulse(t, 2.0)
    } else {
        1.0
    };
    // Recessed cell.
    p.rect_filled(rect, 2.0, theme::dark(1, 4, 9, 230));
    let inner = rect.shrink(3.0);
    if !off && !nominal {
        p.rect_filled(inner, 1.0, alpha(color, 0.06 + 0.18 * k));
        theme::vertical_gradient(p, Rect::from_min_max(inner.left_top(), Pos2::new(inner.right(), inner.center().y)), alpha(color, 0.12 * k), Color32::TRANSPARENT);
        // Outer glow.
        p.rect_stroke(rect.expand(1.5), 3.0, Stroke::new(3.0, alpha(color, 0.12 * k)), egui::StrokeKind::Outside);
    }
    let border = if off { alpha(theme::line(), 0.45) } else { alpha(color, 0.25 + 0.6 * k) };
    p.rect_stroke(rect, 2.0, Stroke::new(1.0, border), egui::StrokeKind::Inside);
    p.rect_stroke(inner, 1.0, Stroke::new(1.0, theme::dark(0, 0, 0, 120)), egui::StrokeKind::Inside);
    let tc = if off { alpha(theme::muted(), 0.35) } else if nominal { alpha(color, 0.65) } else { alpha(color, 0.45 + 0.55 * k) };
    let name_fits = {
        let g = p.layout_no_wrap(short.to_uppercase(), theme::font_bold(10.5), tc);
        g.size().x < w - 8.0
    };
    let cy = if name_fits { rect.center().y - 6.0 } else { rect.center().y };
    p.text(Pos2::new(rect.center().x, cy), Align2::CENTER_CENTER, code, theme::font_display(14.0), tc);
    if name_fits {
        p.text(Pos2::new(rect.center().x, rect.bottom() - 11.0), Align2::CENTER_CENTER, short.to_uppercase(), theme::font_bold(10.5), alpha(tc, 0.8));
    }
    resp.on_hover_text(format!("{name} : {desc}"));
}

// ============================================================ shields & hull

fn shields_card(ui: &mut Ui, v: &VehicleState, bottom: Option<f32>) {
    widgets::panel_tinted(ui, tr("Boucliers & coque"), "DEF-03", theme::shield(), |ui| {
        fill_to(ui, bottom);
        match &v.shields {
            None => widgets::placeholder(ui, tr("Ce véhicule n'a pas de boucliers")),
            Some(sh) => {
                let avail = ui.available_width();
                let size = (avail * 0.5).clamp(150.0, 230.0);
                ui.horizontal(|ui| {
                    widgets::shield_faces(ui, &sh.faces, size);
                    ui.add_space(6.0);
                    ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing.y = 3.0;
                        ui.label(caps(tr("Niveau global"), 12.0, theme::muted()));
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 4.0;
                            ui.label(RichText::new(format!("{:.0}", sh.level * 100.0)).font(theme::font_mono(34.0)).color(theme::shield()));
                            ui.label(RichText::new("%").font(theme::font_mono(15.0)).color(theme::muted()));
                        });
                        ui.add_space(2.0);
                        let names: &[&str] = match sh.faces.len() {
                            1 => &[tr("Bulle")],
                            2 => &[tr("Avant"), tr("Arrière")],
                            _ => &[tr("Avant"), tr("Arrière"), tr("Gauche"), tr("Droite")],
                        };
                        for (n, f) in names.iter().zip(&sh.faces) {
                            face_row(ui, n, *f);
                        }
                    });
                });
                widgets::ratio_gauge(ui, tr("Boucliers"), sh.level, Tone::Fixed(theme::shield()));
            }
        }
        match v.health {
            Some(h) => widgets::ratio_gauge(ui, tr("Intégrité de la coque"), h, Tone::HighGood),
            None => widgets::placeholder(ui, tr("Santé de la coque indisponible")),
        }
    });
}

fn face_row(ui: &mut Ui, name: &str, f: f32) {
    let c = if f <= 0.01 {
        theme::bad()
    } else if f < 0.35 {
        theme::warn()
    } else {
        theme::shield()
    };
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 6.0;
        let (r, _) = ui.allocate_exact_size(Vec2::new(62.0, 16.0), Sense::hover());
        ui.painter().text(r.left_center(), Align2::LEFT_CENTER, name.to_uppercase(), theme::font_bold(12.0), theme::text());
        let (r2, _) = ui.allocate_exact_size(Vec2::new(46.0, 16.0), Sense::hover());
        ui.painter().text(r2.right_center(), Align2::RIGHT_CENTER, fmt::fmt_pct(f), theme::font_mono(13.5), c);
        ui.vertical(|ui| {
            ui.add_space(4.0);
            widgets::seg_bar(ui, f, c, 7.0, 10);
        });
    });
}

// ============================================================ flight state / power / quantum

fn flight_state_card(ui: &mut Ui, s: &TelemetryState, v: &VehicleState, bottom: Option<f32>) {
    widgets::panel(ui, tr("État de vol"), "FLT-04", |ui| {
        fill_to(ui, bottom);
        let Some(st) = v.flight.as_ref().and_then(|f| f.state.as_ref()) else {
            widgets::placeholder(ui, tr("Indisponible"));
            return;
        };
        let (t, c) = if st.is_landed { (tr("Posé"), theme::good()) } else { (tr("En vol"), theme::primary()) };
        let (r, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 54.0), Sense::hover());
        let p = ui.painter();
        recess(p, r, alpha(c, 0.5));
        p.rect_filled(Rect::from_min_size(r.left_top() + Vec2::new(0.0, 8.0), Vec2::new(3.0, r.height() - 16.0)), 0.0, c);
        p.text(r.left_top() + Vec2::new(14.0, 8.0), Align2::LEFT_TOP, "SITUATION", theme::font_bold(11.0), theme::muted());
        p.text(r.left_bottom() + Vec2::new(14.0, -8.0), Align2::LEFT_BOTTOM, t.to_uppercase(), theme::font_display(19.0), c);
        if let Some(i) = data::instruments(s) {
            let (val, unit) = distance_parts(i.radar_altitude as f64);
            p.text(r.right_top() + Vec2::new(-12.0, 8.0), Align2::RIGHT_TOP, tr("ALT. RADAR"), theme::font_bold(11.0), theme::muted());
            p.text(r.right_bottom() + Vec2::new(-12.0, -9.0), Align2::RIGHT_BOTTOM, format!("{val} {unit}"), theme::font_mono(17.0), theme::text_bright());
        }
        ui.add_space(4.0);
        deploy_row(ui, tr("Train d'atterrissage"), st.gear);
        deploy_row(ui, "VTOL", st.vtol);
        deploy_row(ui, "Transformation", st.transformation);
    });
}

fn power_card(ui: &mut Ui, v: &VehicleState) {
    widgets::panel(ui, tr("Alimentation"), "PWR-05", |ui| {
        let Some(pw) = &v.power else {
            widgets::placeholder(ui, tr("Indisponible"));
            return;
        };
        let items = [
            (tr("Réacteurs"), pw.powerplants),
            (tr("Moteurs"), pw.engines),
            (tr("Armes"), pw.weapons),
            (tr("Refroid."), pw.coolers),
            (tr("Survie"), pw.life_support),
            (tr("Gravité"), pw.gravity_generators),
            (tr("Capteurs"), pw.sensors),
            (tr("Gén. boucliers"), pw.shield_generators),
            (tr("Ém. boucliers"), pw.shield_emitters),
        ];
        let full = [
            tr("Réacteurs"),
            tr("Moteurs"),
            tr("Armes"),
            tr("Refroidisseurs"),
            tr("Support de vie"),
            tr("Gravité"),
            tr("Capteurs"),
            tr("Générateurs boucliers"),
            tr("Émetteurs boucliers"),
        ];
        let on = items.iter().filter(|i| i.1).count();
        ui.horizontal(|ui| {
            ui.label(caps(tr("Systèmes alimentés"), 12.0, theme::muted()));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let c = if on == items.len() { theme::good() } else { theme::warn() };
                ui.label(RichText::new(format!("{on}/{}", items.len())).font(theme::font_mono(15.0)).color(c));
            });
        });
        widgets::seg_bar(ui, on as f32 / items.len() as f32, theme::good(), 5.0, items.len());
        ui.add_space(6.0);
        let gap = 6.0;
        let avail = ui.available_width();
        let w = (avail - 2.0 * gap) / 3.0;
        for (ri, row) in items.chunks(3).enumerate() {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = gap;
                for (ci, (lbl, on)) in row.iter().enumerate() {
                    let (r, resp) = ui.allocate_exact_size(Vec2::new(w, 44.0), Sense::hover());
                    let p = ui.painter();
                    let c = if *on { theme::good() } else { theme::bad() };
                    recess(p, r, if *on { alpha(c, 0.45) } else { alpha(theme::line(), 0.8) });
                    let led = Pos2::new(r.left() + 12.0, r.top() + 13.0);
                    if *on {
                        p.circle_filled(led, 7.0, alpha(c, 0.18));
                        p.circle_filled(led, 3.5, c);
                    } else {
                        p.circle_filled(led, 3.5, theme::off());
                        p.circle_stroke(led, 3.5, Stroke::new(1.0, alpha(c, 0.5)));
                    }
                    p.text(Pos2::new(r.right() - 8.0, led.y), Align2::RIGHT_CENTER, if *on { "ON" } else { "OFF" }, theme::font_mono(11.0), if *on { alpha(c, 0.8) } else { alpha(theme::bad(), 0.7) });
                    p.text(r.left_bottom() + Vec2::new(8.0, -7.0), Align2::LEFT_BOTTOM, lbl.to_uppercase(), theme::font_bold(12.0), if *on { theme::text() } else { theme::muted() });
                    resp.on_hover_text(format!("{} : {}", full[ri * 3 + ci], fmt::on_off(*on)));
                }
            });
            ui.add_space(gap - ui.spacing().item_spacing.y);
        }
    });
}

fn quantum_card(ui: &mut Ui, v: &VehicleState, trip_m: Option<f64>, bottom: Option<f32>) {
    widgets::panel_tinted(ui, tr("Voyage quantique"), "QDR-06", theme::violet(), |ui| {
        fill_to(ui, bottom);
        let Some(q) = &v.quantum_travel else {
            widgets::placeholder(ui, tr("Pas de moteur quantique"));
            return;
        };
        let traveling = q.state == QuantumTravelState::Traveling as i32;
        let t = time_now(ui);
        ui.horizontal(|ui| {
            widgets::pill(ui, fmt::label_quantum(q.state), fmt::quantum_color(q.state));
            if traveling {
                animate(ui);
                widgets::led_dot(ui, theme::violet(), true);
            }
        });
        ui.add_space(2.0);
        // Destination.
        let dest = q.destination.as_ref().map(data::location_name);
        ui.horizontal(|ui| {
            ui.label(caps("Destination", 11.5, theme::muted()));
            ui.label(RichText::new("›").color(theme::muted()));
            match dest {
                Some(d) => ui.label(RichText::new(d.to_uppercase()).font(theme::font_display(14.0)).color(theme::text_bright())),
                None => ui.label(RichText::new("—").font(theme::font_mono(14.0)).color(theme::muted())),
            };
        });
        ui.add_space(4.0);
        // ETA & distance, large.
        let avail = ui.available_width();
        let w = (avail - 8.0) / 2.0;
        let eta = q.eta_seconds.map(|e| fmt::fmt_secs(e as f64)).unwrap_or_else(|| "—".into());
        let (dv, du) = q.remaining_distance_m.map(distance_parts).unwrap_or(("—".into(), ""));
        let col = if traveling { theme::violet() } else { theme::text() };
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            readout_cell(ui, w, tr("Arrivée estimée"), &eta, "", col, None);
            readout_cell(ui, w, tr("Distance restante"), &dv, du, col, None);
        });
        // Travel progress (relative to the distance at the start of the jump).
        let progress = q
            .remaining_distance_m
            .zip(trip_m)
            .filter(|(rem, max)| rem.is_finite() && *max > 0.0)
            .map(|(rem, max)| (1.0 - rem / max) as f32);
        ui.add_space(4.0);
        progress_line(ui, progress, t);
        ui.add_space(2.0);
        widgets::ratio_gauge(ui, tr("Mise en route"), q.spool_ratio, Tone::Fixed(theme::primary()));
        widgets::ratio_gauge(ui, "Calibration", q.calibration_ratio, Tone::Fixed(theme::accent()));
    });
}

/// Origin ─────●──── destination line with a moving streak while traveling.
fn progress_line(ui: &mut Ui, progress: Option<f32>, t: f64) {
    let (r, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 24.0), Sense::hover());
    let p = ui.painter();
    let y = r.center().y;
    let x0 = r.left() + 8.0;
    let x1 = r.right() - 8.0;
    p.line_segment([Pos2::new(x0, y), Pos2::new(x1, y)], Stroke::new(2.0, theme::off()));
    for k in 0..=10 {
        let x = x0 + (x1 - x0) * k as f32 / 10.0;
        p.line_segment([Pos2::new(x, y - 3.0), Pos2::new(x, y + 3.0)], Stroke::new(1.0, theme::line()));
    }
    p.circle_stroke(Pos2::new(x0, y), 4.0, Stroke::new(1.5, theme::muted()));
    p.add(Shape::convex_polygon(
        vec![Pos2::new(x1, y - 5.0), Pos2::new(x1 + 5.0, y), Pos2::new(x1, y + 5.0), Pos2::new(x1 - 5.0, y)],
        Color32::TRANSPARENT,
        Stroke::new(1.5, theme::violet()),
    ));
    match progress {
        Some(pr) => {
            let pr = pr.clamp(0.0, 1.0);
            let xp = x0 + (x1 - x0) * pr;
            p.line_segment([Pos2::new(x0, y), Pos2::new(xp, y)], Stroke::new(6.0, alpha(theme::violet(), 0.15)));
            p.line_segment([Pos2::new(x0, y), Pos2::new(xp, y)], Stroke::new(2.0, theme::violet()));
            // Moving streak.
            let sx = x0 + (xp - x0) * ((t * 0.8).fract() as f32);
            p.line_segment([Pos2::new((sx - 30.0).max(x0), y), Pos2::new(sx, y)], Stroke::new(2.5, alpha(theme::text_bright(), 0.6)));
            p.circle_filled(Pos2::new(xp, y), 7.0, alpha(theme::violet(), 0.25));
            p.circle_filled(Pos2::new(xp, y), 3.5, theme::text_bright());
            let lbl = format!("{:.0} %", pr * 100.0);
            let lx = xp.clamp(x0 + 20.0, x1 - 20.0);
            p.text(Pos2::new(lx, r.top() - 1.0), Align2::CENTER_TOP, lbl, theme::font_mono(11.0), theme::violet());
        }
        None => {
            p.text(r.center() - Vec2::new(0.0, 8.0), Align2::CENTER_CENTER, tr("AUCUN SAUT EN COURS"), theme::font_bold(10.5), alpha(theme::muted(), 0.8));
        }
    }
}

// ============================================================ IFCS

fn ifcs_card(ui: &mut Ui, v: &VehicleState, bottom: Option<f32>) {
    widgets::panel(ui, tr("Réglages IFCS"), "IFC-07", |ui| {
        fill_to(ui, bottom);
        let Some(fs) = v.flight.as_ref().and_then(|f| f.settings.as_ref()) else {
            widgets::placeholder(ui, tr("Indisponible"));
            return;
        };
        let avail: [(&str, Option<&Availability>); 12] = [
            (tr("IFCS (cœur)"), fs.ifcs_core.as_ref()),
            (tr("Mode couplé"), fs.ifcs_coupled.as_ref()),
            ("ESP", fs.ifcs_esp.as_ref()),
            (tr("Compensation gravité"), fs.ifcs_gravity_compensation.as_ref()),
            ("G-Safe", fs.ifcs_g_safe.as_ref()),
            (tr("Régulateur (cruise)"), fs.ifcs_cruise_mode.as_ref()),
            (tr("Limiteur de vitesse"), fs.ifcs_speed_limiter.as_ref()),
            (tr("Assistance proximité"), fs.ifcs_proximity_assist.as_ref()),
            (tr("Assist. proximité (atterrissage)"), fs.ifcs_proximity_assist_landing.as_ref()),
            (tr("Assistance stabilité"), fs.ifcs_stability.as_ref()),
            (tr("Compensation du vent"), fs.ifcs_wind_compensation.as_ref()),
            (tr("Comportement commandé"), fs.ifcs_command_behaviour.as_ref()),
        ];
        let flags = [
            (tr("Frein spatial active le boost"), fs.ifcs_spacebreak_enables_boost),
            (tr("G-Safe désactivé par le boost"), fs.ifcs_g_safe_disabled_by_boost),
            (tr("HUD avancé (SCM)"), fs.advanced_hud_enabled_scm),
            (tr("HUD avancé (NAV)"), fs.advanced_hud_enabled_nav),
            (tr("Étiquettes HUD avancées"), fs.advanced_hud_labels),
            (tr("Prédiction de trajectoire"), fs.course_prediction),
            (tr("Amplification de lumière"), fs.flight_light_amplification),
        ];
        if bottom.is_some() {
            // Wide layout: one compact list (systems, then flight options).
            ui.spacing_mut().item_spacing.y = 2.0;
            ifcs_header(ui);
            for (name, a) in &avail {
                ifcs_row(ui, name, *a, 24.0);
            }
            ui.add_space(6.0);
            let (r, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 18.0), Sense::hover());
            ui.painter().text(r.left_center() + Vec2::new(4.0, 0.0), Align2::LEFT_CENTER, tr("OPTIONS DE VOL"), theme::font_bold(11.5), theme::muted());
            for (n, on) in &flags {
                flag_row(ui, n, *on, 24.0);
            }
            return;
        }
        widgets::responsive_columns(ui, 3, 300.0, |ui, col| match col {
            0 | 1 => {
                ifcs_header(ui);
                for (name, a) in &avail[col * 6..col * 6 + 6] {
                    ifcs_row(ui, name, *a, 26.0);
                }
            }
            _ => {
                let (r, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 18.0), Sense::hover());
                ui.painter().text(r.left_center() + Vec2::new(4.0, 0.0), Align2::LEFT_CENTER, tr("OPTIONS DE VOL"), theme::font_bold(11.5), theme::muted());
                for (n, on) in &flags {
                    flag_row(ui, n, *on, 26.0);
                }
            }
        });
    });
}

fn ifcs_header(ui: &mut Ui) {
    let (r, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 18.0), Sense::hover());
    let p = ui.painter();
    p.text(r.left_center() + Vec2::new(4.0, 0.0), Align2::LEFT_CENTER, tr("SYSTÈME"), theme::font_bold(11.5), theme::muted());
    p.text(Pos2::new(r.right() - 92.0, r.center().y), Align2::CENTER_CENTER, tr("DISPONIBLE"), theme::font_bold(11.0), theme::muted());
    p.text(Pos2::new(r.right() - 26.0, r.center().y), Align2::CENTER_CENTER, tr("ACTIF"), theme::font_bold(11.0), theme::muted());
}

fn row_led(p: &Painter, c: Pos2, on: bool, color: Color32) {
    if on {
        p.circle_filled(c, 7.0, alpha(color, 0.18));
        p.circle_filled(c, 3.8, color);
    } else {
        p.circle_filled(c, 3.8, theme::off());
        p.circle_stroke(c, 3.8, Stroke::new(1.0, alpha(theme::line_bright(), 0.6)));
    }
}

fn ifcs_row(ui: &mut Ui, name: &str, a: Option<&Availability>, h: f32) {
    let (r, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), h), Sense::hover());
    let p = ui.painter();
    let active = a.is_some_and(|a| a.active);
    let enabled = a.is_some_and(|a| a.enabled);
    let bg = if active { alpha(theme::primary(), 0.07) } else { theme::dark(2, 6, 12, 120) };
    p.rect_filled(r.shrink2(Vec2::new(0.0, 1.0)), 0.0, bg);
    let edge = if active { theme::primary() } else if enabled { theme::line_bright() } else { theme::off() };
    p.rect_filled(Rect::from_min_size(r.left_top() + Vec2::new(0.0, 3.0), Vec2::new(2.0, r.height() - 6.0)), 0.0, edge);
    let tc = if active { theme::text_bright() } else if a.is_some() { theme::text() } else { theme::muted() };
    p.text(r.left_center() + Vec2::new(10.0, 0.0), Align2::LEFT_CENTER, name, theme::font_body(14.5), tc);
    match a {
        Some(a) => {
            row_led(p, Pos2::new(r.right() - 92.0, r.center().y), a.enabled, theme::good());
            row_led(p, Pos2::new(r.right() - 26.0, r.center().y), a.active, theme::primary());
        }
        None => {
            p.text(Pos2::new(r.right() - 92.0, r.center().y), Align2::CENTER_CENTER, "—", theme::font_mono(12.0), theme::muted());
            p.text(Pos2::new(r.right() - 26.0, r.center().y), Align2::CENTER_CENTER, "—", theme::font_mono(12.0), theme::muted());
        }
    }
}

fn flag_row(ui: &mut Ui, name: &str, on: bool, h: f32) {
    let (r, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), h), Sense::hover());
    let p = ui.painter();
    p.rect_filled(r.shrink2(Vec2::new(0.0, 1.0)), 0.0, if on { alpha(theme::good(), 0.05) } else { theme::dark(2, 6, 12, 120) });
    // Toggle switch.
    let sw = Rect::from_center_size(Pos2::new(r.left() + 22.0, r.center().y), Vec2::new(26.0, 12.0));
    p.rect_filled(sw, 6.0, if on { alpha(theme::good(), 0.25) } else { theme::off() });
    p.rect_stroke(sw, 6.0, Stroke::new(1.0, if on { theme::good() } else { theme::line() }), egui::StrokeKind::Inside);
    let kx = if on { sw.right() - 6.0 } else { sw.left() + 6.0 };
    p.circle_filled(Pos2::new(kx, sw.center().y), 4.0, if on { theme::good() } else { theme::muted() });
    p.text(r.left_center() + Vec2::new(44.0, 0.0), Align2::LEFT_CENTER, name, theme::font_body(14.5), if on { theme::text_bright() } else { theme::muted() });
}

// ============================================================ charts

fn charts(ui: &mut Ui, s: &TelemetryState) {
    widgets::panel(ui, tr("Historique de vol"), "REC-08", |ui| {
        widgets::responsive_columns(ui, 3, 280.0, |ui, i| match i {
            0 => widgets::history_plot(ui, "v_speed", tr("Vitesse"), &s.speed, theme::primary(), "m/s"),
            1 => widgets::history_plot(ui, "v_alt", "Altitude", &s.altitude, theme::violet(), "m"),
            _ => widgets::history_plot(ui, "v_g", tr("Facteur de charge"), &s.g_force, theme::warn(), "G"),
        });
        widgets::responsive_columns(ui, 2, 280.0, |ui, i| match i {
            0 => widgets::history_plot(ui, "v_shields", tr("Boucliers"), &s.shields, theme::shield(), ""),
            _ => widgets::history_plot(ui, "v_hull", tr("Coque"), &s.hull, theme::good(), ""),
        });
    });
}
