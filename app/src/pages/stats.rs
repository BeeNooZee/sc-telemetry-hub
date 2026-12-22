//! Statistics over time, in the history page: weeks and vehicles compared.

use egui::{Align2, Color32, Pos2, Rect, Sense, Ui, Vec2};
use sc_core::i18n::tr;
use sc_core::{vehicle_totals, weekly, HistoryTotals, SessionSummary, VehicleStats};

use super::dashboard::{wide_fit_height, wide_row, Slot};
use super::edge_hud::{seg_bar, text};
use super::history::value_bars;
use super::journal::touch_button;
use super::session::signed_short;
use crate::theme;
use crate::{fmt, widgets};

const WEEKS: usize = 12;

#[derive(Default)]
pub struct StatsUi {
    week: usize,
    ship: usize,
}

type WeekMetric = (&'static str, fn(&HistoryTotals) -> f64, fn(f64) -> String);
const WEEK_METRICS: [WeekMetric; 5] = [
    ("Gain", |t| t.uec_delta as f64, |v| signed_short(v as i64)),
    ("Temps de jeu", |t| t.duration_s / 3600.0, |v| format!("{v:.1} h")),
    (
        "Gain par heure",
        |t| if t.duration_s > 0.0 { t.uec_delta as f64 / (t.duration_s / 3600.0) } else { 0.0 },
        |v| signed_short(v as i64),
    ),
    ("Contrats", |t| f64::from(t.contracts_completed), |v| format!("{v:.0}")),
    ("Morts", |t| f64::from(t.deaths), |v| format!("{v:.0}")),
];

type ShipMetric = (&'static str, fn(&VehicleStats) -> f64, fn(f64) -> String);
const SHIP_METRICS: [ShipMetric; 6] = [
    ("Temps", |v| v.time_s, fmt::fmt_secs),
    ("Distance", |v| v.distance_m, fmt::fmt_distance),
    ("Vitesse max", |v| f64::from(v.max_speed), |v| fmt::fmt_speed(v as f32)),
    ("G max", |v| f64::from(v.max_g), |v| format!("{v:.1} g")),
    ("Sauts", |v| f64::from(v.quantum_jumps), |v| format!("{v:.0}")),
    ("Morts", |v| f64::from(v.deaths), |v| format!("{v:.0}")),
];

pub fn show(ui: &mut Ui, st: &mut StatsUi, sessions: &[SessionSummary]) {
    if widgets::is_wide(ui) {
        let h = wide_fit_height(ui);
        wide_row(ui, &[1.3, 1.0], h, |ui, i, slot| match i {
            0 => weeks_panel(ui, st, sessions, Some(slot)),
            _ => ships_panel(ui, st, sessions, Some(slot)),
        });
        return;
    }
    weeks_panel(ui, st, sessions, None);
    ui.add_space(12.0);
    ships_panel(ui, st, sessions, None);
}

fn picker<'a>(ui: &mut Ui, names: impl Iterator<Item = &'a str>, selected: &mut usize) {
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = Vec2::splat(6.0);
        for (i, n) in names.enumerate() {
            let c = if i == *selected { theme::primary() } else { theme::muted() };
            if touch_button(ui, &sc_core::i18n::tr_dyn(n), c, Vec2::new(0.0, 36.0)).clicked() {
                *selected = i;
            }
        }
    });
    ui.add_space(6.0);
}

fn weeks_panel(ui: &mut Ui, st: &mut StatsUi, sessions: &[SessionSummary], slot: Option<&mut Slot>) {
    widgets::panel(ui, tr("Douze dernières semaines"), "STA-01", |ui| {
        picker(ui, WEEK_METRICS.iter().map(|m| m.0), &mut st.week);
        let (_, get, show) = WEEK_METRICS[st.week.min(WEEK_METRICS.len() - 1)];
        let weeks = weekly(sessions, chrono::Local::now().date_naive(), WEEKS);
        let draw = |ui: &mut Ui, h: f32| {
            let (r, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), h), Sense::hover());
            let bars: Vec<_> = weeks.iter().map(|w| (w.monday.format("%d/%m").to_string(), get(&w.totals))).collect();
            value_bars(ui, r, &bars, show);
            if weeks.iter().all(|w| w.totals.sessions == 0) {
                let msg = tr("Aucune session sur cette période");
                ui.painter().text(r.center(), Align2::CENTER_CENTER, msg, theme::font_bold(16.0), theme::muted());
            }
        };
        // This week against the one before, the question asked most often.
        let (now, before) = (get(&weeks[WEEKS - 1].totals), get(&weeks[WEEKS - 2].totals));
        let line = format!("{} : {}   ·   {} : {}", tr("Cette semaine"), show(now), tr("Semaine précédente"), show(before));
        ui.label(egui::RichText::new(line).font(theme::font_bold(16.0)).color(theme::text()));
        match slot {
            Some(s) => s.fill_with(ui, 140.0, draw),
            None => draw(ui, 260.0),
        }
    });
}

fn ships_panel(ui: &mut Ui, st: &mut StatsUi, sessions: &[SessionSummary], slot: Option<&mut Slot>) {
    widgets::panel(ui, tr("Vaisseaux comparés"), "STA-02", |ui| {
        picker(ui, SHIP_METRICS.iter().map(|m| m.0), &mut st.ship);
        let (_, get, show) = SHIP_METRICS[st.ship.min(SHIP_METRICS.len() - 1)];
        let mut ships = vehicle_totals(sessions);
        ships.sort_by(|a, b| get(&b.stats).total_cmp(&get(&a.stats)));
        let top = ships.first().map_or(1.0, |v| get(&v.stats)).max(1e-6);
        let rows = |ui: &mut Ui| {
            for (i, v) in ships.iter().enumerate() {
                let (r, _) = ui.allocate_exact_size(Vec2::new(ui.available_width() - 6.0, 46.0), Sense::hover());
                let p = ui.painter();
                let x = get(&v.stats);
                let c: Color32 = if i == 0 { theme::accent() } else { theme::primary() };
                let right = Pos2::new(r.right(), r.top() + 13.0);
                let vr = text(p, right, Align2::RIGHT_CENTER, &show(x), theme::font_mono(16.0), c, r.width() * 0.5);
                let w = vr.left() - r.left() - 10.0;
                text(p, Pos2::new(r.left(), r.top() + 13.0), Align2::LEFT_CENTER, &v.stats.name, theme::font_bold(17.0), theme::text_bright(), w);
                let bar = Rect::from_min_size(Pos2::new(r.left(), r.top() + 28.0), Vec2::new(r.width(), 9.0));
                seg_bar(p, bar, (x / top) as f32, c, 40);
            }
            if ships.is_empty() {
                widgets::placeholder(ui, tr("Aucun vaisseau enregistré pour l'instant."));
            }
        };
        match slot {
            Some(s) => s.fill_with(ui, 140.0, |ui, h| {
                egui::ScrollArea::vertical().id_salt("stat_ships").max_height(h).min_scrolled_height(h).auto_shrink([false, false]).show(ui, rows);
            }),
            None => rows(ui),
        }
    });
}
