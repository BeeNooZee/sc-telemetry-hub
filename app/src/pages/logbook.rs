//! "Carnet de vol": timeline of one session, from the events written during play.

use chrono::{DateTime, Local};
use egui::{Align2, Color32, Pos2, Rect, RichText, Sense, Shape, Stroke, Ui, Vec2};
use sc_core::i18n::tr;
use sc_core::{trf, EventLogEntry, EventTag, SessionSummary};

use super::dashboard::{wide_fit_height, wide_row, Slot};
use super::edge_hud::text;
use super::journal::{kind_color, toggle_switch, touch_button};
use super::session::{signed_short, stat_tile, Glyph};
use crate::theme::{self, alpha};
use crate::{fmt, widgets};

pub struct Logbook {
    pub summary: SessionSummary,
    pub entries: Vec<EventLogEntry>,
    pub error: Option<String>,
    /// Every event instead of the milestones.
    all: bool,
}

fn tag_color(t: EventTag) -> Color32 {
    use EventTag::*;
    match t {
        Arrival => theme::primary(),
        VehicleEnter | VehicleExit | TakeOff | Landing => theme::shield(),
        JumpStart | JumpEnd => theme::violet(),
        Damage | Crime => theme::warn(),
        Death | Downed => theme::bad(),
        Respawn => theme::good(),
        ContractStart | ContractDone | Money => theme::accent(),
    }
}

fn color(e: &EventLogEntry) -> Color32 {
    e.tag.map_or_else(|| kind_color(e.kind), tag_color)
}

impl Logbook {
    pub fn new(summary: SessionSummary, entries: Vec<EventLogEntry>) -> Self {
        // Sessions logged before the milestones existed only have plain events.
        let all = !entries.iter().any(|e| e.tag.is_some());
        Self { summary, entries, error: None, all }
    }

    /// Made-up log for the sessions of the demo mode.
    pub fn sample(s: &SessionSummary) -> Vec<EventLogEntry> {
        use EventTag::*;
        let Some(t0) = s.started_at else { return Vec::new() };
        let ship = s.vehicles_used.first().map_or("Gladius", String::as_str);
        let a = s.locations_visited.first().map_or("Lorville", String::as_str);
        let b = s.locations_visited.last().map_or("Area18", String::as_str);
        let mut list = vec![
            (0.01, Arrival, trf!("Arrivée : {a}", "Arrived: {a}")),
            (0.06, VehicleEnter, trf!("Véhicule : {ship}", "Vehicle: {ship}")),
            (0.08, TakeOff, tr("Décollage").to_string()),
            (0.10, ContractStart, trf!("Nouveau contrat suivi : {}", "New tracked contract: {}", tr("Livraison"))),
            (0.18, JumpStart, trf!("Saut quantique vers {b}", "Quantum jump to {b}")),
            (0.27, JumpEnd, trf!("Fin du saut quantique : {b}", "Quantum jump ended: {b}")),
            (0.29, Arrival, trf!("Arrivée : {b}", "Arrived: {b}")),
            (0.42, Damage, trf!("Boucliers faibles ({})", "Shields low ({})", "18 %")),
        ];
        if s.deaths > 0 {
            list.push((0.47, Death, tr("Mort du personnage").to_string()));
            list.push((0.49, Respawn, tr("Réapparition").to_string()));
        }
        list.push((0.71, Landing, tr("Atterrissage").to_string()));
        list.push((0.78, ContractDone, trf!("Contrat terminé : {}", "Contract completed: {}", tr("Livraison"))));
        list.push((0.785, Money, signed_short(s.uec_delta.abs())));
        list.push((0.96, VehicleExit, trf!("Sortie du véhicule : {ship}", "Left the vehicle: {ship}")));
        let kind = |t| match t {
            Arrival => sc_core::EventKind::Location,
            Death | Respawn | Downed => sc_core::EventKind::Game,
            ContractStart | ContractDone | Money | Crime => sc_core::EventKind::Economy,
            _ => sc_core::EventKind::Vehicle,
        };
        list.into_iter()
            .map(|(r, tag, message)| EventLogEntry {
                at: t0 + chrono::Duration::milliseconds((r * s.duration_s * 1000.0) as i64),
                kind: kind(tag),
                tag: Some(tag),
                message,
            })
            .collect()
    }
}

/// Returns true to go back to the list of sessions.
pub fn show(ui: &mut Ui, b: &mut Logbook) -> bool {
    let mut back = false;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 12.0;
        back = touch_button(ui, tr("< Retour"), theme::primary(), Vec2::new(0.0, 38.0)).clicked();
        let date = b.summary.started_at.map_or("—".into(), |d| d.format("%d/%m/%Y · %H:%M").to_string());
        ui.label(RichText::new(tr("Carnet de vol")).font(theme::font_display(18.0)).color(theme::text_bright()));
        ui.label(RichText::new(date).font(theme::font_mono(16.0)).color(theme::accent()));
    });
    ui.add_space(8.0);
    if widgets::is_wide(ui) {
        let h = wide_fit_height(ui);
        wide_row(ui, &[0.9, 1.6], h, |ui, i, slot| match i {
            0 => summary_panel(ui, b, slot),
            _ => timeline_panel(ui, b, Some(slot)),
        });
    } else {
        summary_panel(ui, b, &mut Slot::loose(ui));
        ui.add_space(12.0);
        timeline_panel(ui, b, None);
    }
    back
}

fn summary_panel(ui: &mut Ui, b: &Logbook, slot: &mut Slot) {
    widgets::panel(ui, tr("Bilan"), "LOG-01", |ui| {
        let s = &b.summary;
        let tiles = [
            (Glyph::Clock, tr("Durée"), fmt::fmt_secs(s.duration_s), theme::primary()),
            (Glyph::Coin, tr("Gain"), signed_short(s.uec_delta), if s.uec_delta < 0 { theme::bad() } else { theme::good() }),
            (Glyph::Path, "Distance", fmt::fmt_distance(s.distance_flown_m), theme::shield()),
            (Glyph::Quantum, tr("Sauts"), s.quantum_jumps.to_string(), theme::violet()),
            (Glyph::Contract, tr("Contrats"), s.contracts_completed.to_string(), theme::accent()),
            (Glyph::Cross, tr("Morts"), s.deaths.to_string(), if s.deaths > 0 { theme::bad() } else { theme::muted() }),
        ];
        let gap = 8.0;
        let cols = if ui.available_width() > 900.0 { 6 } else { 3 };
        let w = (ui.available_width() - gap * (cols as f32 - 1.0)) / cols as f32;
        ui.spacing_mut().item_spacing = Vec2::splat(gap);
        for r in tiles.chunks(cols) {
            ui.horizontal(|ui| {
                for (g, cap, val, c) in r {
                    stat_tile(ui, w, *g, cap, val, "", *c);
                }
            });
        }
        for (cap, list) in [(tr("VÉHICULES"), &s.vehicles_used), (tr("LIEUX"), &s.locations_visited)] {
            if !list.is_empty() {
                ui.label(RichText::new(cap).font(theme::font_bold(12.5)).color(theme::muted()));
                ui.label(RichText::new(list.join("  ›  ")).font(theme::font_body(15.5)).color(theme::text()));
            }
        }
        slot.fill(ui);
    });
}

fn timeline_panel(ui: &mut Ui, b: &mut Logbook, slot: Option<&mut Slot>) {
    widgets::panel(ui, tr("Chronologie"), "LOG-02", |ui| {
        if let Some(e) = &b.error {
            ui.label(RichText::new(trf!("Journal illisible : {e}", "Unreadable log: {e}")).color(theme::bad()));
        }
        if b.entries.is_empty() {
            widgets::placeholder(ui, tr("Aucun événement enregistré pour cette session. Le journal de session doit être activé dans Paramètres."));
            if let Some(s) = slot {
                s.fill(ui);
            }
            return;
        }
        ribbon(ui, b);
        ui.add_space(4.0);
        toggle_switch(ui, &mut b.all, tr("Tous les événements"));
        ui.add_space(4.0);
        match slot {
            Some(s) => s.fill_with(ui, 160.0, |ui, h| {
                egui::ScrollArea::vertical().id_salt("logbook").max_height(h).min_scrolled_height(h).auto_shrink([false, false]).show(ui, |ui| rows(ui, b));
            }),
            None => rows(ui, b),
        }
    });
}

/// The whole session on one line: jumps as bands, milestones as ticks.
fn ribbon(ui: &mut Ui, b: &Logbook) {
    let (r, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 58.0), Sense::hover());
    let p = ui.painter();
    let bar = Rect::from_min_max(Pos2::new(r.left() + 4.0, r.top() + 6.0), Pos2::new(r.right() - 4.0, r.top() + 36.0));
    p.rect_filled(bar, 0.0, theme::dark(2, 8, 14, 200));
    p.rect_stroke(bar, 0.0, Stroke::new(1.0, theme::line()), egui::StrokeKind::Inside);
    let first = b.entries[0].at;
    let t0 = b.summary.started_at.unwrap_or(first).min(first);
    let last = b.entries[b.entries.len() - 1].at;
    let end = last.max(t0 + chrono::Duration::milliseconds((b.summary.duration_s * 1000.0) as i64));
    let span = ((end - t0).num_milliseconds() as f32).max(1.0);
    let x = |t: DateTime<Local>| bar.left() + (t - t0).num_milliseconds() as f32 / span * bar.width();
    let mut jump = None;
    for e in &b.entries {
        match e.tag {
            Some(EventTag::JumpStart) => jump = Some(e.at),
            Some(EventTag::JumpEnd) => {
                if let Some(s) = jump.take() {
                    let band = Rect::from_min_max(Pos2::new(x(s), bar.top()), Pos2::new(x(e.at).max(x(s) + 2.0), bar.bottom()));
                    p.rect_filled(band, 0.0, alpha(theme::violet(), 0.3));
                }
            }
            _ => {}
        }
    }
    let mouse = resp.hover_pos();
    let mut near: Option<(&EventLogEntry, f32)> = None;
    for e in b.entries.iter().filter(|e| e.tag.is_some()) {
        let ex = x(e.at);
        p.line_segment([Pos2::new(ex, bar.top() + 3.0), Pos2::new(ex, bar.bottom() - 3.0)], Stroke::new(2.0, color(e)));
        if let Some(d) = mouse.map(|m| (m.x - ex).abs()).filter(|d| *d < 8.0) {
            if near.is_none_or(|(_, best)| d < best) {
                near = Some((e, d));
            }
        }
    }
    let y = bar.bottom() + 11.0;
    let hm = |t: DateTime<Local>| t.format("%H:%M").to_string();
    p.text(Pos2::new(bar.left(), y), Align2::LEFT_CENTER, hm(t0), theme::font_mono(12.0), theme::muted());
    p.text(Pos2::new(bar.right(), y), Align2::RIGHT_CENTER, hm(end), theme::font_mono(12.0), theme::muted());
    if let Some((e, _)) = near {
        resp.on_hover_text(format!("{} · {}", hm(e.at), e.message));
    }
}

fn rows(ui: &mut Ui, b: &Logbook) {
    ui.spacing_mut().item_spacing.y = 0.0;
    let list: Vec<_> = b.entries.iter().filter(|e| b.all || e.tag.is_some()).collect();
    for (i, e) in list.iter().enumerate() {
        // A new place opens a chapter.
        let chapter = e.tag == Some(EventTag::Arrival);
        let h = if chapter { 42.0 } else { 30.0 };
        let (r, _) = ui.allocate_exact_size(Vec2::new(ui.available_width() - 6.0, h), Sense::hover());
        if !ui.is_rect_visible(r) {
            continue;
        }
        let p = ui.painter();
        let c = color(e);
        if chapter {
            theme::horizontal_gradient(p, r.shrink2(Vec2::new(0.0, 4.0)), alpha(c, 0.18), Color32::TRANSPARENT);
        }
        let t = p.text(Pos2::new(r.left() + 6.0, r.center().y), Align2::LEFT_CENTER, e.at.format("%H:%M:%S").to_string(), theme::font_mono(14.0), theme::muted());
        let rail = t.right() + 20.0;
        let top = if i == 0 { r.center().y } else { r.top() };
        let bottom = if i + 1 == list.len() { r.center().y } else { r.bottom() };
        p.line_segment([Pos2::new(rail, top), Pos2::new(rail, bottom)], Stroke::new(1.0, theme::line_bright()));
        let k = if chapter { 6.5 } else { 4.5 };
        let at = Pos2::new(rail, r.center().y);
        let d = |x: f32, y: f32| at + Vec2::new(x, y);
        p.add(Shape::convex_polygon(vec![d(0.0, -k), d(k, 0.0), d(0.0, k), d(-k, 0.0)], c, Stroke::NONE));
        let (font, tc) = if chapter { (theme::font_bold(19.0), theme::text_bright()) } else { (theme::font_body(16.0), theme::text()) };
        text(p, Pos2::new(rail + 18.0, r.center().y), Align2::LEFT_CENTER, &e.message, font, tc, r.right() - rail - 24.0);
    }
}
