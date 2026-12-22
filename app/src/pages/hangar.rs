//! "Hangar": one sheet per vehicle, over every recorded session.

use egui::{Align2, Pos2, Rect, Sense, Ui, Vec2};
use sc_core::i18n::tr;
use sc_core::{trf, vehicle_totals, SessionSummary, TelemetryState, VehicleTotals};

use super::edge_hud::{seg_bar, text};
use crate::theme::{self, alpha};
use crate::{data, fmt, widgets};

const GAP: f32 = 12.0;
const CARD_H: f32 = 252.0;

pub fn show(ui: &mut Ui, s: &TelemetryState, running: &SessionSummary, past: &[SessionSummary], sample: bool) {
    let all = vehicle_totals(past.iter().chain([running]));
    if sample {
        widgets::badge(ui, tr("Données de démonstration"), theme::violet());
        ui.add_space(6.0);
    }
    if all.is_empty() {
        widgets::panel(ui, "Hangar", "SHP-00", |ui| {
            widgets::placeholder(ui, tr("Aucun vaisseau pour l'instant : une fiche est créée dès que vous prenez les commandes."));
        });
        return;
    }
    let current = data::vehicle(s).map(|v| if v.name.is_empty() { v.class_name.as_str() } else { v.name.as_str() });
    let longest = all.iter().map(|v| v.stats.time_s).fold(1.0, f64::max);
    let w = ui.available_width();
    let cols = ((w + GAP) / (360.0 + GAP)).floor().clamp(1.0, 7.0) as usize;
    let cw = (w - GAP * (cols as f32 - 1.0)) / cols as f32;
    ui.spacing_mut().item_spacing = Vec2::splat(GAP);
    for row in all.chunks(cols) {
        ui.horizontal(|ui| {
            for v in row {
                card(ui, cw, v, longest, current == Some(v.stats.name.as_str()));
            }
        });
    }
}

fn card(ui: &mut Ui, w: f32, v: &VehicleTotals, longest: f64, current: bool) {
    let (r, _) = ui.allocate_exact_size(Vec2::new(w, CARD_H), Sense::hover());
    if !ui.is_rect_visible(r) {
        return;
    }
    let p = ui.painter();
    let x = &v.stats;
    let accent = if current { theme::accent() } else { theme::primary() };
    p.extend(widgets::paint_plate(r, 13.0, theme::panel(), if current { theme::accent() } else { theme::line() }, accent));
    let (l, rr) = (r.left() + 18.0, r.right() - 16.0);
    let mut right = rr;
    if current {
        right = p.text(Pos2::new(rr, r.top() + 24.0), Align2::RIGHT_CENTER, tr("AUX COMMANDES"), theme::font_bold(12.0), accent).left() - 8.0;
    }
    text(p, Pos2::new(l, r.top() + 24.0), Align2::LEFT_CENTER, &x.name, theme::font_bold(21.0), theme::text_bright(), right - l);
    let maker = if x.manufacturer.is_empty() { "—" } else { &x.manufacturer };
    text(p, Pos2::new(l, r.top() + 45.0), Align2::LEFT_CENTER, maker, theme::font_body(14.5), theme::muted(), rr - l);

    // Flight time, compared with the most flown one.
    p.text(Pos2::new(l, r.top() + 72.0), Align2::LEFT_CENTER, fmt::fmt_secs(x.time_s), theme::font_mono(20.0), accent);
    p.text(Pos2::new(rr, r.top() + 72.0), Align2::RIGHT_CENTER, tr("TEMPS AUX COMMANDES"), theme::font_bold(11.5), theme::muted());
    let bar = Rect::from_min_max(Pos2::new(l, r.top() + 88.0), Pos2::new(rr, r.top() + 97.0));
    seg_bar(p, bar, (x.time_s / longest) as f32, accent, 32);

    let deaths = if x.deaths > 0 { theme::bad() } else { theme::text_bright() };
    let cells = [
        ("Distance", fmt::fmt_distance(x.distance_m), theme::text_bright()),
        (tr("Vitesse max"), fmt::fmt_speed(x.max_speed), theme::text_bright()),
        ("G max", format!("{:.1} g", x.max_g), theme::warn()),
        (tr("Sauts"), x.quantum_jumps.to_string(), theme::violet()),
        (tr("Atterrissages"), x.landings.to_string(), theme::text_bright()),
        (tr("Morts"), x.deaths.to_string(), deaths),
    ];
    let cw = (rr - l) / 3.0;
    for (i, (cap, val, c)) in cells.iter().enumerate() {
        let at = Pos2::new(l + (i % 3) as f32 * cw, r.top() + 116.0 + (i / 3) as f32 * 48.0);
        text(p, at, Align2::LEFT_CENTER, &cap.to_uppercase(), theme::font_bold(11.5), theme::muted(), cw - 6.0);
        text(p, at + Vec2::new(0.0, 19.0), Align2::LEFT_CENTER, val, theme::font_mono(17.0), *c, cw - 6.0);
    }
    let last = v.last_used.map_or("—".into(), |d| d.format("%d/%m/%y").to_string());
    let foot = trf!("{} session(s) · dernière le {last}", "{} session(s) · last on {last}", v.sessions);
    text(p, Pos2::new(l, r.bottom() - 18.0), Align2::LEFT_CENTER, &foot, theme::font_mono(12.5), alpha(theme::muted(), 0.9), rr - l);
}
