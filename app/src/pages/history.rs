//! "Historique": past sessions kept from one run to the next, with totals and records.

use sc_core::i18n::tr;
use sc_core::trf;
use egui::{Align2, Color32, Pos2, Rect, RichText, Sense, Shape, Stroke, Ui, Vec2};
use sc_core::{ContractRecord, HistoryTotals, SessionSummary, VehicleStats};

use super::dashboard::{wide_fit_height, wide_row, Slot};
use super::session::{signed_short, stat_tile, Glyph};
use crate::theme::{self, alpha};
use crate::{fmt, widgets};

const GAP: f32 = 12.0;
const CHART_SESSIONS: usize = 24;
const ROW_H: f32 = 40.0;

#[derive(Default)]
pub struct HistoryUi {
    /// Oldest first.
    sessions: Vec<SessionSummary>,
    totals: HistoryTotals,
    error: Option<String>,
    /// Made-up sessions (demo mode).
    sample: bool,
    /// Row opened to show places and vehicles.
    open: Option<usize>,
    /// Statistics instead of the sessions.
    pub show_stats: bool,
    stats: super::stats::StatsUi,
    /// Log on screen instead of the list.
    pub logbook: Option<super::logbook::Logbook>,
    /// Log the app must load.
    pub logbook_request: Option<LogbookRequest>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LogbookRequest {
    Running,
    Past(usize),
}

impl HistoryUi {
    pub fn set(&mut self, sessions: Vec<SessionSummary>) {
        self.totals = HistoryTotals::of(&sessions);
        self.sessions = sessions;
        self.open = None;
        self.error = None;
    }

    pub fn sessions(&self) -> &[SessionSummary] {
        &self.sessions
    }

    pub fn is_sample(&self) -> bool {
        self.sample
    }

    pub fn set_error(&mut self, e: String) {
        self.error = Some(e);
    }

    /// Made-up history for the demo mode; never written to disk.
    pub fn sample() -> Self {
        let ships = [
            ("Gladius", "Aegis Dynamics"),
            ("Cutlass Black", "Drake Interplanetary"),
            ("Prospector", "MISC"),
            ("Constellation Andromeda", "Roberts Space Industries"),
        ];
        let places = ["Lorville", "Area18", "New Babbage", "Everus Harbor", "Grim HEX"];
        let now = chrono::Local::now();
        let sessions = (0..16_i64)
            .map(|i| {
                let k = (i * 37 + 11) % 23;
                let duration_s = 2400.0 + 620.0 * k as f64;
                let uec_delta = (k - 5) * 9_350 + i * 1_210;
                let vehicles_used: Vec<String> =
                    (0..=k % 2).map(|j| ships[((i + j) % 4) as usize].0.to_string()).collect();
                let vehicles = vehicles_used
                    .iter()
                    .enumerate()
                    .map(|(j, name)| VehicleStats {
                        name: name.clone(),
                        manufacturer: ships.iter().find(|s| s.0 == name).map_or("", |s| s.1).to_string(),
                        time_s: duration_s * if j == 0 { 0.5 } else { 0.2 },
                        quantum_s: duration_s * 0.08,
                        distance_m: 40_000.0 * (k + 2) as f64,
                        max_speed: 640.0 + 24.0 * k as f32 - 90.0 * j as f32,
                        max_g: 4.0 + 0.3 * k as f32,
                        quantum_jumps: (k / 4 + 1) as u32,
                        landings: (k / 5 + 1) as u32,
                        deaths: if j == 0 { (k % 4 / 2) as u32 } else { 0 },
                    })
                    .collect();
                let started = now - chrono::Duration::hours((16 - i) * 41 + k);
                let jobs = [
                    (tr("Livraison"), 14_500, "Covalex Shipping", 0.6),
                    (tr("Prime de sécurité"), 32_000, "Bounty Hunters Guild", 1.5),
                    (tr("Minage"), 21_800, "Shubin Interstellar", 1.1),
                ];
                let contracts = (0..k / 3)
                    .map(|j| {
                        let (title, pay, giver, slow) = jobs[((i + j) % 3) as usize];
                        ContractRecord {
                            at: Some(started + chrono::Duration::minutes(18 * (j + 1))),
                            title: title.to_string(),
                            payout: Some(pay + (k * 137 + j * 911) % 4_000),
                            duration_s: slow * (620.0 + 97.0 * ((k + 3 * j) % 11) as f64),
                            contract_id: String::new(),
                            giver: giver.to_string(),
                        }
                    })
                    .collect();
                SessionSummary {
                    vehicles,
                    contracts,
                    started_at: Some(started),
                    duration_s,
                    uec_delta,
                    uec_per_hour: uec_delta as f64 / (duration_s / 3600.0),
                    deaths: (k % 4) as u32,
                    quantum_jumps: (k / 2 + 1) as u32,
                    distance_flown_m: 85_000.0 * (k + 2) as f64,
                    max_speed: 640.0 + 24.0 * k as f32,
                    max_g: 4.0 + 0.3 * k as f32,
                    contracts_completed: (k / 3) as u32,
                    locations_visited: (0..=k % 4).map(|j| places[((i + j) % 5) as usize].to_string()).collect(),
                    vehicles_used,
                    ..Default::default()
                }
            })
            .collect();
        let mut h = Self { sample: true, ..Default::default() };
        h.set(sessions);
        h
    }
}

pub fn show(ui: &mut Ui, st: &mut HistoryUi) {
    if let Some(b) = &mut st.logbook {
        if super::logbook::show(ui, b) {
            st.logbook = None;
        }
        return;
    }
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 8.0;
        for (on, label) in [(false, "Sessions"), (true, tr("Statistiques"))] {
            let c = if st.show_stats == on { theme::primary() } else { theme::muted() };
            if super::journal::touch_button(ui, label, c, Vec2::new(130.0, 38.0)).clicked() {
                st.show_stats = on;
            }
        }
    });
    ui.add_space(8.0);
    if st.show_stats {
        super::stats::show(ui, &mut st.stats, &st.sessions);
        return;
    }
    if widgets::is_wide(ui) {
        let h = wide_fit_height(ui);
        wide_row(ui, &[1.0, 1.35], h, |ui, i, slot| match i {
            0 => {
                totals_panel(ui, st, &mut Slot::loose(ui));
                ui.add_space(GAP);
                chart_panel(ui, st, Some(slot));
            }
            _ => list_panel(ui, st, Some(slot)),
        });
        return;
    }
    totals_panel(ui, st, &mut Slot::loose(ui));
    ui.add_space(GAP);
    chart_panel(ui, st, None);
    ui.add_space(GAP);
    list_panel(ui, st, None);
}

fn totals_panel(ui: &mut Ui, st: &HistoryUi, slot: &mut Slot) {
    widgets::panel(ui, tr("Carrière"), "HIS-01", |ui| {
        let t = &st.totals;
        if st.sample {
            widgets::badge(ui, tr("Données de démonstration"), theme::violet());
            ui.add_space(4.0);
        }
        let uec_color = if t.uec_delta < 0 { theme::bad() } else { theme::good() };
        let tiles = [
            (Glyph::Clock, tr("Temps de jeu"), fmt::fmt_secs(t.duration_s), format!("{} sessions", t.sessions), theme::primary()),
            (Glyph::Coin, tr("Gain total"), fmt::fmt_uec_signed(t.uec_delta), String::new(), uec_color),
            (Glyph::Path, "Distance", fmt::fmt_distance(t.distance_flown_m), String::new(), theme::shield()),
            (Glyph::Quantum, tr("Sauts"), t.quantum_jumps.to_string(), String::new(), theme::violet()),
            (Glyph::Contract, tr("Contrats"), t.contracts_completed.to_string(), String::new(), theme::accent()),
            (Glyph::Cross, tr("Morts"), t.deaths.to_string(), String::new(), if t.deaths > 0 { theme::bad() } else { theme::muted() }),
            (Glyph::Rate, tr("Meilleur gain"), fmt::fmt_uec_signed(t.best_uec), "record".into(), theme::good()),
            (Glyph::Clock, tr("Plus longue"), fmt::fmt_secs(t.longest_s), "record".into(), theme::primary()),
            (Glyph::Speed, tr("Vitesse max"), fmt::fmt_speed(t.max_speed), "record".into(), theme::accent()),
            (Glyph::GForce, "G max", format!("{:.1} g", t.max_g), "record".into(), theme::warn()),
        ];
        let gap = 8.0;
        let w = ui.available_width();
        let cols = ((w + gap) / (175.0 + gap)).floor().clamp(1.0, 5.0) as usize;
        let tw = (w - gap * (cols as f32 - 1.0)) / cols as f32;
        ui.spacing_mut().item_spacing = Vec2::splat(gap);
        for row in tiles.chunks(cols) {
            ui.horizontal(|ui| {
                for (g, cap, val, sub, c) in row {
                    stat_tile(ui, tw, *g, cap, val, sub, *c);
                }
            });
        }
        slot.fill(ui);
    });
}

fn chart_panel(ui: &mut Ui, st: &HistoryUi, slot: Option<&mut Slot>) {
    widgets::panel(ui, tr("Gain par session"), "HIS-02", |ui| {
        let draw = |ui: &mut Ui, h: f32| {
            let last = &st.sessions[st.sessions.len().saturating_sub(CHART_SESSIONS)..];
            if last.is_empty() {
                widgets::placeholder(ui, tr("Le graphique apparaîtra après la première session."));
                return;
            }
            let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), h), Sense::hover());
            let label = |s: &SessionSummary| s.started_at.map_or(String::new(), |d| d.format("%d/%m").to_string());
            let list: Vec<_> = last.iter().map(|s| (label(s), s.uec_delta as f64)).collect();
            value_bars(ui, rect, &list, |v| signed_short(v as i64));
        };
        match slot {
            Some(s) => s.fill_with(ui, 120.0, draw),
            None => draw(ui, 170.0),
        }
    });
}

/// Bars around zero: (label, value), `show` writes a value.
pub(crate) fn value_bars(ui: &Ui, rect: Rect, list: &[(String, f64)], show: fn(f64) -> String) {
    let p = ui.painter();
    let hi = list.iter().map(|b| b.1).fold(0.0, f64::max);
    let lo = list.iter().map(|b| b.1).fold(0.0, f64::min);
    let span = (hi - lo).max(1e-6);
    let plot = Rect::from_min_max(rect.min + Vec2::new(78.0, 10.0), rect.max - Vec2::new(6.0, 24.0));
    let y = |v: f64| plot.bottom() - ((v - lo) / span) as f32 * plot.height();
    let mut levels = vec![0.0];
    levels.extend([hi, lo].into_iter().filter(|v| (y(*v) - y(0.0)).abs() > 16.0));
    for v in levels {
        let c = if v == 0.0 { theme::line_bright() } else { theme::line() };
        p.line_segment([Pos2::new(plot.left(), y(v)), Pos2::new(plot.right(), y(v))], Stroke::new(1.0, c));
        let txt = if v == 0.0 { "0".to_string() } else { show(v) };
        p.text(Pos2::new(plot.left() - 8.0, y(v)), Align2::RIGHT_CENTER, txt, theme::font_mono(12.0), theme::muted());
    }
    let step = plot.width() / list.len() as f32;
    let bw = (step * 0.62).min(46.0);
    let label_every = (56.0 / step).ceil().max(1.0) as usize;
    let mouse = ui.input(|i| i.pointer.hover_pos()).filter(|m| rect.contains(*m));
    for (i, (label, v)) in list.iter().enumerate() {
        let x = plot.left() + (i as f32 + 0.5) * step;
        let v = *v;
        let c = if v < 0.0 { theme::bad() } else { theme::good() };
        let hot = mouse.is_some_and(|m| (m.x - x).abs() < step / 2.0);
        let mut bar = Rect::from_two_pos(Pos2::new(x - bw / 2.0, y(0.0)), Pos2::new(x + bw / 2.0, y(v)));
        if bar.height() < 2.0 {
            bar = Rect::from_center_size(bar.center(), Vec2::new(bw, 2.0));
        }
        p.rect_filled(bar, 0.0, alpha(c, if hot { 0.75 } else { 0.45 }));
        p.line_segment([Pos2::new(bar.left(), y(v)), Pos2::new(bar.right(), y(v))], Stroke::new(2.0, c));
        if i % label_every == 0 {
            let at = Pos2::new(x, rect.bottom() - 10.0);
            p.text(at, Align2::CENTER_CENTER, label, theme::font_mono(12.0), theme::muted());
        }
        if hot {
            let above = Pos2::new(x.clamp(plot.left() + 50.0, plot.right() - 50.0), (y(v.max(0.0)) - 4.0).max(rect.top() + 14.0));
            p.text(above, Align2::CENTER_BOTTOM, show(v), theme::font_mono(14.0), theme::text_bright());
        }
    }
}

/// Column titles and their right edge, as a fraction of the row width.
const COLS: [(&str, f32); 8] = [
    ("Date", 0.0),
    ("Durée", 0.32),
    ("Gain", 0.49),
    ("UEC / h", 0.62),
    ("Distance", 0.76),
    ("Sauts", 0.84),
    ("Contrats", 0.93),
    ("Morts", 1.0),
];

fn list_panel(ui: &mut Ui, st: &mut HistoryUi, slot: Option<&mut Slot>) {
    widgets::panel(ui, tr("Sessions passées"), "HIS-03", |ui| {
        if let Some(e) = &st.error {
            ui.label(RichText::new(trf!("Historique : {e}", "History: {e}")).color(theme::bad()));
        }
        ui.horizontal(|ui| {
            if widgets::hud_button(ui, tr("Carnet de la session en cours"), theme::accent()).clicked() {
                st.logbook_request = Some(LogbookRequest::Running);
            }
            ui.label(RichText::new(tr("Touchez une session pour ouvrir son carnet de vol.")).color(theme::muted()));
        });
        ui.add_space(4.0);
        if st.sessions.is_empty() {
            widgets::placeholder(ui, tr("Aucune session enregistrée. Une session d'au moins une minute est ajoutée ici à la fermeture."));
            if let Some(s) = slot {
                s.fill(ui);
            }
            return;
        }
        let (head, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 22.0), Sense::hover());
        let cells = COLS.map(|(t, _)| (tr(t).to_uppercase(), theme::muted()));
        paint_cells(ui, head, &cells, theme::font_bold(12.0));
        match slot {
            Some(s) => s.fill_with(ui, 200.0, |ui, h| {
                egui::ScrollArea::vertical()
                    .id_salt("history_rows")
                    .max_height(h)
                    .min_scrolled_height(h)
                    .auto_shrink([false, false])
                    .show(ui, |ui| rows(ui, st));
            }),
            None => rows(ui, st),
        }
    });
}

fn paint_cells(ui: &Ui, rect: Rect, cells: &[(String, Color32)], font: egui::FontId) {
    let inner = rect.shrink2(Vec2::new(14.0, 0.0));
    for ((txt, c), (_, x)) in cells.iter().zip(COLS) {
        let (pos, align) = if x == 0.0 {
            (inner.left_center(), Align2::LEFT_CENTER)
        } else {
            (Pos2::new(inner.left() + x * inner.width(), inner.center().y), Align2::RIGHT_CENTER)
        };
        ui.painter().text(pos, align, txt, font.clone(), *c);
    }
}

fn rows(ui: &mut Ui, st: &mut HistoryUi) {
    ui.spacing_mut().item_spacing.y = 4.0;
    for (i, s) in st.sessions.iter().enumerate().rev() {
        let open = st.open == Some(i);
        let (rect, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), ROW_H), Sense::click());
        if resp.hovered() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        let gain = match s.uec_delta {
            d if d < 0 => theme::bad(),
            0 => theme::muted(),
            _ => theme::good(),
        };
        if ui.is_rect_visible(rect) {
            let p = ui.painter();
            let a = if open { 0.16 } else if resp.hovered() { 0.10 } else { 0.05 };
            theme::horizontal_gradient(p, rect, alpha(theme::primary(), a), alpha(theme::primary(), a * 0.3));
            p.add(Shape::line_segment([rect.left_top(), rect.left_bottom()], Stroke::new(3.0, gain)));
            let date = s.started_at.map(|d| d.format("%d/%m/%y %H:%M").to_string()).unwrap_or_else(|| "—".into());
            let count = |n: u32, c: Color32| (n.to_string(), if n == 0 { theme::muted() } else { c });
            let cells = [
                (date, theme::text_bright()),
                (fmt::fmt_secs(s.duration_s), theme::text()),
                (signed_short(s.uec_delta), gain),
                (signed_short(s.uec_per_hour as i64), theme::text()),
                (fmt::fmt_distance(s.distance_flown_m), theme::text()),
                count(s.quantum_jumps, theme::violet()),
                count(s.contracts_completed, theme::accent()),
                count(s.deaths, theme::bad()),
            ];
            paint_cells(ui, rect, &cells, theme::font_mono(13.5));
        }
        if resp.clicked() {
            st.open = if open { None } else { Some(i) };
        }
        if open {
            egui::Frame::new().inner_margin(egui::Margin::symmetric(16, 4)).show(ui, |ui| {
                if widgets::hud_button(ui, tr("Carnet de vol"), theme::primary()).clicked() {
                    st.logbook_request = Some(LogbookRequest::Past(i));
                }
                for (cap, list) in [(tr("VÉHICULES"), &s.vehicles_used), (tr("LIEUX"), &s.locations_visited)] {
                    let txt = if list.is_empty() { "—".to_string() } else { list.join(" · ") };
                    ui.horizontal_wrapped(|ui| {
                        ui.label(RichText::new(cap).font(theme::font_bold(12.5)).color(theme::muted()));
                        ui.label(RichText::new(txt).font(theme::font_body(15.0)).color(theme::text()));
                    });
                }
            });
        }
    }
}
