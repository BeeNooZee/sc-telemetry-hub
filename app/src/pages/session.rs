//! "Session": session statistics as HUD tiles, time breakdown, UEC chart, visited locations,
//! vehicles, export / reset.

use sc_core::i18n::tr;
use sc_core::trf;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use egui::{Align2, Color32, Pos2, Rect, RichText, Sense, Shape, Stroke, Ui, Vec2};
use sc_core::TelemetryState;

use super::dashboard::{history_plot_h, hud_row, wide_fit_height, wide_row, Slot};
use super::journal::touch_button;
use crate::theme::{self, alpha};
use crate::{data, fmt, widgets};

const GAP: f32 = 12.0;
/// Height of the summary row in the wide (Xeneon Edge) layout.
const WIDE_TOP_H: f32 = 296.0;

#[derive(Default)]
pub struct SessionUi {
    export_path: String,
    message: Option<(String, bool)>,
    confirm_reset: bool,
    /// The app archives the session, then resets it.
    pub reset_requested: bool,
}

fn default_export_path() -> String {
    let dir = directories::UserDirs::new()
        .and_then(|u| u.document_dir().or(u.desktop_dir()).map(|p| p.to_path_buf()))
        .unwrap_or_else(|| PathBuf::from("."));
    let name = format!(
        "sc-telemetry-session-{}.json",
        chrono::Local::now().format("%Y%m%d-%H%M%S")
    );
    dir.join(name).to_string_lossy().into_owned()
}

pub fn show(ui: &mut Ui, s: &mut TelemetryState, st: &mut SessionUi, now: Instant) {
    if st.export_path.is_empty() {
        st.export_path = default_export_path();
    }
    let time = ui.input(|i| i.time);
    let ses = s.session.clone();
    let elapsed = ses.started.map(|t| now.saturating_duration_since(t));

    if widgets::is_wide(ui) {
        let h = wide_fit_height(ui);
        wide_row(ui, &[2.3, 1.0], WIDE_TOP_H, |ui, i, slot| match i {
            0 => summary_panel(ui, &ses, elapsed, slot),
            _ => time_panel(ui, &ses, elapsed, slot),
        });
        ui.add_space(GAP);
        let h2 = (h - WIDE_TOP_H - GAP).max(240.0);
        wide_row(ui, &[1.45, 1.3, 0.95], h2, |ui, i, slot| match i {
            0 => economy_panel(ui, s, slot),
            1 => {
                places_panel(ui, &ses.locations_visited, &mut Slot::loose(ui), time);
                ui.add_space(GAP);
                vehicles_panel(ui, s, &ses.vehicles_used, slot);
            }
            _ => actions_panel(ui, s, st, Some(slot)),
        });
        return;
    }

    summary_panel(ui, &ses, elapsed, &mut Slot::loose(ui));
    ui.add_space(GAP);

    // ---------------------------------------------------------------- time + economy
    hud_row(ui, "ses_row_time", &[1.0, 1.25], 860.0, |ui, i, slot| match i {
        0 => time_panel(ui, &ses, elapsed, slot),
        _ => economy_panel(ui, s, slot),
    });

    // ---------------------------------------------------------------- places + vehicles
    hud_row(ui, "ses_row_places", &[1.5, 1.0], 860.0, |ui, i, slot| match i {
        0 => places_panel(ui, &ses.locations_visited, slot, time),
        _ => vehicles_panel(ui, s, &ses.vehicles_used, slot),
    });

    // ---------------------------------------------------------------- actions
    actions_panel(ui, s, st, None);
}

// ============================================================ panels

fn summary_panel(ui: &mut Ui, ses: &sc_core::SessionStats, elapsed: Option<Duration>, slot: &mut Slot) {
    widgets::panel(ui, tr("Résumé de session"), "SES-01", |ui| {
        ui.horizontal(|ui| {
            let live = ses.started.is_some();
            widgets::led_dot(ui, if live { theme::good() } else { theme::off() }, live);
            let txt = if live { tr("ENREGISTREMENT EN COURS") } else { tr("SESSION INACTIVE") };
            ui.label(
                RichText::new(txt)
                    .font(theme::font_bold(13.0))
                    .color(if live { theme::good() } else { theme::muted() })
                    .extra_letter_spacing(1.2),
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let start = ses
                    .started_at
                    .map(|t| t.format("%d/%m/%Y %H:%M:%S").to_string())
                    .unwrap_or_else(|| "—".into());
                ui.label(RichText::new(start).font(theme::font_mono(14.0)).color(theme::text_bright()));
                caption(ui, tr("Début"));
            });
        });
        ui.add_space(6.0);

        let gain_c = if ses.uec_delta >= 0 { theme::good() } else { theme::bad() };
        let tiles: Vec<(Glyph, &str, String, String, Color32)> = vec![
            (
                Glyph::Clock,
                tr("Durée"),
                elapsed.map(hms).unwrap_or_else(|| "—".into()),
                elapsed.map(fmt::fmt_duration).unwrap_or_default(),
                theme::primary(),
            ),
            (Glyph::Coin, tr("Gain"), signed_short(ses.uec_delta), "aUEC".into(), gain_c),
            (
                Glyph::Rate,
                "aUEC / h",
                fmt::group_digits(ses.uec_per_hour.round() as i64),
                tr("rythme moyen").into(),
                theme::accent(),
            ),
            (Glyph::Path, tr("Distance parcourue"), fmt::fmt_distance(ses.distance_flown_m), tr("en vol").into(), theme::primary()),
            (Glyph::Speed, tr("Vitesse max"), speed_text(ses.max_speed), "record".into(), theme::shield()),
            (Glyph::GForce, "G max", format!("{:.1} G", ses.max_g), tr("accélération").into(), theme::violet()),
            (Glyph::Quantum, tr("Sauts quantiques"), ses.quantum_jumps.to_string(), tr("sauts").into(), theme::violet()),
            (Glyph::Contract, tr("Contrats terminés"), ses.contracts_completed.to_string(), "missions".into(), theme::good()),
            (Glyph::Cross, tr("Morts"), ses.deaths.to_string(), tr("décès").into(), theme::bad()),
            (Glyph::Down, tr("À terre"), ses.downs.to_string(), tr("incapacités").into(), theme::warn()),
            (Glyph::Respawn, tr("Réapparitions"), ses.respawns.to_string(), "respawns".into(), theme::primary()),
            (
                Glyph::Crime,
                "CrimeStat max",
                ses.max_crime_stat.to_string(),
                "niveau".into(),
                if ses.max_crime_stat > 0 { theme::bad() } else { theme::muted() },
            ),
        ];
        let avail = ui.available_width();
        let per_row = if avail >= 6.0 * 150.0 + 5.0 * GAP {
            6
        } else if avail >= 4.0 * 150.0 + 3.0 * GAP {
            4
        } else if avail >= 3.0 * 150.0 + 2.0 * GAP {
            3
        } else {
            2
        };
        let w = (avail - GAP * (per_row as f32 - 1.0)) / per_row as f32;
        for row in tiles.chunks(per_row) {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = GAP;
                for (g, cap, val, sub, c) in row {
                    stat_tile(ui, w, *g, cap, val, sub, *c);
                }
            });
            ui.add_space(GAP - ui.spacing().item_spacing.y);
        }
        slot.fill(ui);
    });

}


fn time_panel(ui: &mut Ui, ses: &sc_core::SessionStats, elapsed: Option<Duration>, slot: &mut Slot) {
    widgets::panel(ui, tr("Répartition du temps"), "TPS-02", |ui| {
        let quantum = ses.time_in_quantum;
        let vehicle_only = ses.time_in_vehicle.saturating_sub(quantum);
        let tracked = ses.time_on_foot + ses.time_in_vehicle + ses.time_eva;
        let total = elapsed.unwrap_or(tracked).max(tracked);
        let other = total.saturating_sub(tracked);
        let parts: [(&str, Duration, Color32); 5] = [
            (tr("À pied"), ses.time_on_foot, theme::good()),
            (tr("Véhicule"), vehicle_only, theme::shield()),
            (tr("Quantique"), quantum, theme::violet()),
            ("EVA", ses.time_eva, theme::accent()),
            (tr("Hors jeu / menus"), other, theme::off()),
        ];
        stacked_bar(ui, &parts, total);
        ui.add_space(8.0);
        let rows: [(&str, Duration, Color32, &str); 5] = [
            (tr("Temps à pied"), ses.time_on_foot, theme::good(), ""),
            (tr("Temps en véhicule"), ses.time_in_vehicle, theme::shield(), tr("quantique inclus")),
            (tr("Temps en quantique"), quantum, theme::violet(), ""),
            (tr("Temps en EVA"), ses.time_eva, theme::accent(), ""),
            (tr("Hors jeu / menus"), other, theme::muted(), ""),
        ];
        let tot = total.as_secs_f64().max(1e-6);
        for (label, d, c, note) in rows {
            let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 26.0), Sense::hover());
            let p = ui.painter();
            let y = rect.center().y;
            p.rect_filled(Rect::from_center_size(Pos2::new(rect.left() + 6.0, y), Vec2::new(8.0, 8.0)), 0.0, c);
            let lr = p.text(
                Pos2::new(rect.left() + 18.0, y),
                Align2::LEFT_CENTER,
                label.to_uppercase(),
                theme::font_bold(13.0),
                theme::text(),
            );
            if !note.is_empty() {
                p.text(Pos2::new(lr.right() + 8.0, y), Align2::LEFT_CENTER, note, theme::font_body(12.5), theme::muted());
            }
            let pct = d.as_secs_f64() / tot * 100.0;
            p.text(
                Pos2::new(rect.right(), y),
                Align2::RIGHT_CENTER,
                format!("{pct:>3.0} %"),
                theme::font_mono(13.5),
                c,
            );
            p.text(
                Pos2::new(rect.right() - 54.0, y),
                Align2::RIGHT_CENTER,
                fmt::fmt_duration(d),
                theme::font_mono(14.5),
                theme::text_bright(),
            );
            p.line_segment(
                [Pos2::new(rect.left(), rect.bottom()), Pos2::new(rect.right(), rect.bottom())],
                Stroke::new(1.0, alpha(theme::line(), 0.5)),
            );
        }
        slot.fill(ui);
    });
}

fn economy_panel(ui: &mut Ui, s: &TelemetryState, slot: &mut Slot) {
    let ses = &s.session;
    widgets::panel_tinted(ui, tr("Solde dans le temps"), "ECO-03", theme::accent(), |ui| {
        let opt = |v: Option<i64>| v.map(fmt::group_digits).unwrap_or_else(|| "—".into());
        ui.horizontal(|ui| {
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                caption(ui, tr("Solde initial"));
                ui.label(RichText::new(opt(ses.uec_start)).font(theme::font_mono(20.0)).color(theme::text()));
            });
            ui.add_space(6.0);
            ui.label(RichText::new("›").font(theme::font_bold(26.0)).color(theme::accent()));
            ui.add_space(6.0);
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                caption(ui, tr("Solde actuel"));
                ui.label(RichText::new(opt(ses.uec_current)).font(theme::font_mono(20.0)).color(theme::accent()));
            });
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let c = if ses.uec_delta >= 0 { theme::good() } else { theme::bad() };
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 0.0;
                    ui.with_layout(egui::Layout::top_down(egui::Align::Max), |ui| {
                        caption(ui, tr("Gain de session"));
                        ui.label(RichText::new(fmt::fmt_uec_signed(ses.uec_delta)).font(theme::font_mono(20.0)).color(c));
                    });
                });
            });
        });
        ui.add_space(6.0);
        if slot.fixed() {
            // Wide layout: let the chart take the whole remaining panel height.
            let h = (slot.remaining(ui) - 30.0).max(130.0);
            history_plot_h(ui, "s_uec_wide", "aUEC", &s.uec, theme::accent(), "aUEC", h);
        } else {
            widgets::history_plot(ui, "s_uec", "aUEC", &s.uec, theme::accent(), "aUEC");
        }
        slot.fill(ui);
    });
}

fn places_panel(ui: &mut Ui, places: &[String], slot: &mut Slot, time: f64) {
    widgets::panel(ui, tr("Lieux visités"), "NAV-04", |ui| {
        ui.horizontal(|ui| {
            caption(ui, tr("Itinéraire"));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.label(RichText::new(trf!("{} LIEUX", "{} PLACES", places.len())).font(theme::font_mono(13.0)).color(theme::primary()));
            });
        });
        if places.is_empty() {
            widgets::placeholder(ui, tr("Aucun lieu pour l'instant"));
            slot.fill(ui);
            return;
        }
        ui.ctx().request_repaint_after(Duration::from_millis(50));
        let k = theme::pulse(time, 0.7);
        // Wrapping horizontal route: node + index + name, linked by a line.
        let width = ui.available_width();
        let row_h = 46.0;
        let font = theme::font_bold(14.5);
        let items: Vec<(f32, std::sync::Arc<egui::Galley>)> = places
            .iter()
            .map(|n| {
                let g = ui.painter().layout_no_wrap(n.clone(), font.clone(), theme::text());
                ((g.size().x + 46.0).max(90.0).min(width), g)
            })
            .collect();
        // Rows of indices.
        let mut rows: Vec<Vec<usize>> = vec![Vec::new()];
        let mut x = 0.0;
        for (i, (w, _)) in items.iter().enumerate() {
            if x + w > width && !rows.last().is_some_and(|r| r.is_empty()) {
                rows.push(Vec::new());
                x = 0.0;
            }
            rows.last_mut().unwrap().push(i);
            x += w;
        }
        let (area, _) = ui.allocate_exact_size(Vec2::new(width, row_h * rows.len() as f32), Sense::hover());
        let p = ui.painter();
        let last_i = places.len() - 1;
        let mut prev: Option<Pos2> = None;
        for (r, row) in rows.iter().enumerate() {
            let y = area.top() + r as f32 * row_h + 14.0;
            let mut x = area.left();
            for &i in row {
                let (w, g) = &items[i];
                let node = Pos2::new(x + 8.0, y);
                if let Some(pv) = prev {
                    let s = Stroke::new(1.2, alpha(theme::primary(), 0.45));
                    if (pv.y - node.y).abs() < 1.0 {
                        p.line_segment([pv + Vec2::new(8.0, 0.0), node - Vec2::new(8.0, 0.0)], s);
                    } else {
                        // Row break: go down from the previous node's right, back to the left.
                        let mid = (pv.y + node.y) / 2.0 + 6.0;
                        p.add(Shape::line(
                            vec![
                                pv + Vec2::new(8.0, 0.0),
                                Pos2::new(area.right() - 2.0, pv.y),
                                Pos2::new(area.right() - 2.0, mid),
                                Pos2::new(area.left() + 8.0 - 10.0, mid),
                                Pos2::new(area.left() + 8.0 - 10.0, node.y),
                                node - Vec2::new(8.0, 0.0),
                            ],
                            Stroke::new(1.0, alpha(theme::primary(), 0.22)),
                        ));
                    }
                }
                let last = i == last_i;
                let c = if last { theme::accent() } else { theme::primary() };
                let d = if last { 6.5 } else { 5.0 };
                let diamond = vec![node + Vec2::new(0.0, -d), node + Vec2::new(d, 0.0), node + Vec2::new(0.0, d), node + Vec2::new(-d, 0.0)];
                if last {
                    p.circle_stroke(node, 10.0 + 3.0 * k, Stroke::new(1.0, alpha(c, 0.6 * (1.0 - k) + 0.1)));
                    p.add(Shape::convex_polygon(diamond, c, Stroke::NONE));
                } else {
                    p.add(Shape::convex_polygon(diamond, theme::bg_deep(), Stroke::new(1.4, c)));
                }
                p.text(
                    Pos2::new(node.x + 14.0, y - 1.0),
                    Align2::LEFT_BOTTOM,
                    format!("{:02}", i + 1),
                    theme::font_mono(11.0),
                    alpha(c, 0.7),
                );
                p.galley_with_override_text_color(
                    Pos2::new(node.x + 14.0, y + 1.0),
                    g.clone(),
                    if last { theme::text_bright() } else { theme::text() },
                );
                prev = Some(node);
                x += w;
            }
        }
        slot.fill(ui);
    });
}

fn vehicles_panel(ui: &mut Ui, s: &TelemetryState, vehicles: &[String], slot: &mut Slot) {
    widgets::panel_tinted(ui, tr("Véhicules utilisés"), "VHC-05", theme::shield(), |ui| {
        if vehicles.is_empty() {
            widgets::placeholder(ui, tr("Aucun véhicule pour l'instant"));
        }
        let current = data::vehicle(s).map(|v| if v.name.is_empty() { v.class_name.clone() } else { v.name.clone() });
        for (i, v) in vehicles.iter().enumerate() {
            let active = current.as_deref() == Some(v.as_str());
            let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 38.0), Sense::hover());
            let p = ui.painter();
            let c = if active { theme::accent() } else { theme::shield() };
            p.add(Shape::convex_polygon(widgets::chamfer(rect, 8.0), alpha(c, 0.07), Stroke::NONE));
            p.add(Shape::closed_line(widgets::chamfer(rect, 8.0), Stroke::new(1.0, alpha(c, 0.45))));
            glyph(p, Pos2::new(rect.left() + 20.0, rect.center().y), 9.0, Glyph::Ship, c);
            p.text(
                Pos2::new(rect.left() + 40.0, rect.center().y),
                Align2::LEFT_CENTER,
                format!("VHC-{:02}", i + 1),
                theme::font_mono(11.5),
                alpha(c, 0.7),
            );
            p.text(
                Pos2::new(rect.left() + 100.0, rect.center().y),
                Align2::LEFT_CENTER,
                v,
                theme::font_bold(15.5),
                theme::text_bright(),
            );
            if active {
                let tag = Rect::from_min_size(Pos2::new(rect.right() - 68.0, rect.center().y - 9.0), Vec2::new(58.0, 18.0));
                p.add(Shape::convex_polygon(widgets::chamfer(tag, 5.0), theme::accent(), Stroke::NONE));
                p.text(tag.center(), Align2::CENTER_CENTER, tr("ACTIF"), theme::font_bold(12.0), theme::bg_deep());
            }
        }
        slot.fill(ui);
    });
}

fn actions_panel(ui: &mut Ui, s: &mut TelemetryState, st: &mut SessionUi, slot: Option<&mut Slot>) {
    if let Some(slot) = slot {
        actions_panel_touch(ui, s, st, slot);
        return;
    }
    widgets::panel_tinted(ui, "Actions", "CMD-06", theme::warn(), |ui| {
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 10.0;
            if st.confirm_reset {
                ui.label(
                    RichText::new(tr("RÉINITIALISER TOUTES LES STATISTIQUES ?"))
                        .font(theme::font_bold(14.0))
                        .color(theme::warn())
                        .extra_letter_spacing(0.8),
                );
                if widgets::hud_button(ui, tr("Confirmer"), theme::bad()).clicked() {
                    st.reset_requested = true;
                    st.confirm_reset = false;
                    st.message = Some((tr("Session archivée et réinitialisée.").into(), true));
                }
                if widgets::hud_button(ui, tr("Annuler"), theme::muted()).clicked() {
                    st.confirm_reset = false;
                }
            } else if widgets::hud_button(ui, tr("Réinitialiser la session"), theme::warn()).clicked() {
                st.confirm_reset = true;
            }
        });
        ui.add_space(8.0);
        widgets::section(ui, tr("Export JSON"));
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 10.0;
            caption(ui, tr("Fichier"));
            let w = (ui.available_width() - 330.0).clamp(200.0, 640.0);
            ui.add(
                egui::TextEdit::singleline(&mut st.export_path)
                    .font(theme::font_mono(14.0))
                    .desired_width(w),
            );
            if widgets::hud_button(ui, tr("Nouveau nom"), theme::primary()).on_hover_text(tr("Générer un nom horodaté")).clicked() {
                st.export_path = default_export_path();
            }
            if widgets::hud_button(ui, tr("Exporter (JSON)"), theme::good()).clicked() {
                let path = PathBuf::from(st.export_path.trim());
                st.message = Some(match s.export_session(&path) {
                    Ok(()) => (trf!("Session exportée vers {}", "Session exported to {}", path.display()), true),
                    Err(e) => (trf!("Échec de l'export : {e:#}", "Export failed: {e:#}"), false),
                });
            }
        });
        if let Some((m, ok)) = &st.message {
            ui.add_space(6.0);
            message_plate(ui, m, *ok);
        }
    });
}

/// Touch version of the actions panel for the wide layout: large stacked buttons.
fn actions_panel_touch(ui: &mut Ui, s: &mut TelemetryState, st: &mut SessionUi, slot: &mut Slot) {
    widgets::panel_tinted(ui, "Actions", "CMD-06", theme::warn(), |ui| {
        let w = ui.available_width();
        let half = Vec2::new((w - 10.0) / 2.0, 44.0);
        if st.confirm_reset {
            ui.label(
                RichText::new(tr("RÉINITIALISER TOUTES LES STATISTIQUES ?"))
                    .font(theme::font_bold(14.0))
                    .color(theme::warn())
                    .extra_letter_spacing(0.8),
            );
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 10.0;
                if touch_button(ui, tr("Confirmer"), theme::bad(), half).clicked() {
                    st.reset_requested = true;
                    st.confirm_reset = false;
                    st.message = Some((tr("Session archivée et réinitialisée.").into(), true));
                }
                if touch_button(ui, tr("Annuler"), theme::muted(), half).clicked() {
                    st.confirm_reset = false;
                }
            });
        } else if touch_button(ui, tr("Réinitialiser la session"), theme::warn(), Vec2::new(w, 44.0)).clicked() {
            st.confirm_reset = true;
        }
        ui.add_space(4.0);
        widgets::section(ui, tr("Export JSON"));
        ui.add(
            egui::TextEdit::singleline(&mut st.export_path)
                .font(theme::font_mono(14.0))
                .margin(egui::Margin::symmetric(8, 9))
                .desired_width(w),
        );
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 10.0;
            if touch_button(ui, tr("Nouveau nom"), theme::primary(), half).on_hover_text(tr("Générer un nom horodaté")).clicked() {
                st.export_path = default_export_path();
            }
            if touch_button(ui, tr("Exporter (JSON)"), theme::good(), half).clicked() {
                let path = PathBuf::from(st.export_path.trim());
                st.message = Some(match s.export_session(&path) {
                    Ok(()) => (trf!("Session exportée vers {}", "Session exported to {}", path.display()), true),
                    Err(e) => (trf!("Échec de l'export : {e:#}", "Export failed: {e:#}"), false),
                });
            }
        });
        if let Some((m, ok)) = &st.message {
            ui.add_space(6.0);
            message_plate(ui, m, *ok);
        }
        slot.fill(ui);
    });
}

/// Result line with a colored marker bar (export / reset feedback).
fn message_plate(ui: &mut Ui, m: &str, ok: bool) {
    let c = if ok { theme::good() } else { theme::bad() };
    let galley = ui.painter().layout(m.to_owned(), theme::font_body(15.0), c, ui.available_width() - 40.0);
    let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), galley.size().y + 12.0), Sense::hover());
    let p = ui.painter();
    theme::horizontal_gradient(p, rect, alpha(c, 0.16), Color32::TRANSPARENT);
    p.rect_filled(Rect::from_min_size(rect.left_top(), Vec2::new(3.0, rect.height())), 0.0, c);
    p.circle_filled(Pos2::new(rect.left() + 16.0, rect.center().y), 4.0, c);
    p.circle_filled(Pos2::new(rect.left() + 16.0, rect.center().y), 8.0, alpha(c, 0.2));
    p.galley(Pos2::new(rect.left() + 30.0, rect.top() + 6.0), galley, c);
}

// ============================================================ helpers & widgets

fn caption(ui: &mut Ui, text: &str) {
    ui.label(
        RichText::new(text.to_uppercase())
            .font(theme::font_bold(12.0))
            .color(theme::muted())
            .extra_letter_spacing(1.0),
    );
}

fn hms(d: Duration) -> String {
    let s = d.as_secs();
    format!("{:02}:{:02}:{:02}", s / 3600, (s / 60) % 60, s % 60)
}

pub(crate) fn signed_short(n: i64) -> String {
    if n > 0 {
        format!("+{}", fmt::group_digits(n))
    } else {
        fmt::group_digits(n)
    }
}

fn speed_text(ms: f32) -> String {
    let a = ms.abs();
    if !a.is_finite() {
        "—".into()
    } else if a < 1_000.0 {
        format!("{ms:.0} m/s")
    } else if a < 1_000_000.0 {
        format!("{:.1} km/s", ms / 1e3)
    } else {
        format!("{:.1} Mm/s", ms / 1e6)
    }
}

/// Stacked segmented bar: each part gets a share of `segs` skewed blocks.
fn stacked_bar(ui: &mut Ui, parts: &[(&str, Duration, Color32)], total: Duration) {
    let height = 22.0;
    let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), height), Sense::hover());
    let p = ui.painter();
    let segs = 40usize;
    let gap = 2.0;
    let w = (rect.width() - gap * (segs as f32 - 1.0)) / segs as f32;
    let skew = (height * 0.3).min(w * 0.4);
    let tot = total.as_secs_f64();
    // Cumulative boundaries in segment units.
    let mut bounds = Vec::with_capacity(parts.len());
    let mut acc = 0.0;
    for (_, d, c) in parts {
        let share = if tot > 0.0 { d.as_secs_f64() / tot } else { 0.0 };
        acc += share * segs as f64;
        bounds.push((acc, *c));
    }
    for i in 0..segs {
        let mid = i as f64 + 0.5;
        let color = bounds.iter().find(|(b, _)| mid < *b).map(|(_, c)| *c).unwrap_or(theme::off());
        let x0 = rect.left() + i as f32 * (w + gap);
        let seg = Rect::from_min_size(Pos2::new(x0, rect.top()), Vec2::new(w, height));
        let pts = vec![
            seg.left_bottom(),
            seg.left_top() + Vec2::new(skew, 0.0),
            seg.right_top(),
            seg.right_bottom() - Vec2::new(skew, 0.0),
        ];
        p.add(Shape::convex_polygon(pts, color, Stroke::NONE));
    }
    // Tick scale under the bar.
    let (scale, _) = ui.allocate_exact_size(Vec2::new(rect.width(), 14.0), Sense::hover());
    let p = ui.painter();
    for k in 0..=4 {
        let x = scale.left() + scale.width() * k as f32 / 4.0;
        p.line_segment([Pos2::new(x, scale.top()), Pos2::new(x, scale.top() + 4.0)], Stroke::new(1.0, theme::line_bright()));
        let align = match k {
            0 => Align2::LEFT_TOP,
            4 => Align2::RIGHT_TOP,
            _ => Align2::CENTER_TOP,
        };
        p.text(Pos2::new(x, scale.top() + 4.0), align, format!("{}%", k * 25), theme::font_mono(10.5), theme::muted());
    }
}

#[derive(Clone, Copy)]
pub(crate) enum Glyph {
    Clock,
    Coin,
    Rate,
    Path,
    Speed,
    GForce,
    Quantum,
    Contract,
    Cross,
    Down,
    Respawn,
    Crime,
    Ship,
}

/// Little line-art icon drawn with the painter, centered at `c` with radius `r`.
fn glyph(p: &egui::Painter, c: Pos2, r: f32, g: Glyph, color: Color32) {
    let s = Stroke::new(1.6, color);
    let arc = |from: f32, to: f32, rad: f32| -> Vec<Pos2> {
        let n = 24;
        (0..=n)
            .map(|i| {
                let a = (from + (to - from) * i as f32 / n as f32).to_radians();
                c + Vec2::new(a.cos(), a.sin()) * rad
            })
            .collect()
    };
    let v = |x: f32, y: f32| c + Vec2::new(x * r, y * r);
    match g {
        Glyph::Clock => {
            p.circle_stroke(c, r, s);
            p.line_segment([c, v(0.0, -0.65)], s);
            p.line_segment([c, v(0.5, 0.15)], s);
        }
        Glyph::Coin => {
            p.circle_stroke(c, r, s);
            p.circle_stroke(c, r * 0.6, Stroke::new(1.0, alpha(color, 0.6)));
            p.line_segment([v(0.0, -0.35), v(0.0, 0.35)], s);
        }
        Glyph::Rate => {
            p.add(Shape::line(vec![v(-1.0, 0.7), v(-0.35, 0.0), v(0.1, 0.35), v(0.9, -0.6)], s));
            p.add(Shape::line(vec![v(0.35, -0.65), v(0.9, -0.6), v(0.85, -0.05)], s));
        }
        Glyph::Path => {
            p.add(Shape::line(vec![v(-0.9, 0.8), v(-0.3, 0.1), v(0.3, 0.5), v(0.9, -0.6)], s));
            p.circle_filled(v(-0.9, 0.8), 2.2, color);
            p.circle_stroke(v(0.9, -0.6), 3.0, s);
        }
        Glyph::Speed => {
            p.add(Shape::line(arc(180.0, 360.0, r), s));
            p.line_segment([v(0.0, 0.2), v(0.6, -0.55)], s);
            p.circle_filled(v(0.0, 0.2), 2.2, color);
        }
        Glyph::GForce => {
            p.circle_stroke(c, r, s);
            p.add(Shape::line(arc(200.0, 520.0, r * 0.5), s));
            p.line_segment([v(0.1, 0.0), v(0.5, 0.0)], s);
        }
        Glyph::Quantum => {
            let d = vec![v(0.0, -1.0), v(0.7, 0.0), v(0.0, 1.0), v(-0.7, 0.0)];
            p.add(Shape::closed_line(d, s));
            p.line_segment([v(-1.1, 0.0), v(1.1, 0.0)], Stroke::new(1.0, alpha(color, 0.6)));
        }
        Glyph::Contract => {
            p.rect_stroke(Rect::from_center_size(c, Vec2::splat(r * 1.8)), 0.0, s, egui::StrokeKind::Middle);
            p.add(Shape::line(vec![v(-0.45, 0.0), v(-0.1, 0.4), v(0.5, -0.4)], s));
        }
        Glyph::Cross => {
            p.circle_stroke(c, r, Stroke::new(1.0, alpha(color, 0.5)));
            p.line_segment([v(-0.5, -0.5), v(0.5, 0.5)], s);
            p.line_segment([v(0.5, -0.5), v(-0.5, 0.5)], s);
        }
        Glyph::Down => {
            p.line_segment([v(0.0, -0.9), v(0.0, 0.6)], s);
            p.add(Shape::line(vec![v(-0.5, 0.15), v(0.0, 0.65), v(0.5, 0.15)], s));
            p.line_segment([v(-0.8, 0.95), v(0.8, 0.95)], s);
        }
        Glyph::Respawn => {
            p.add(Shape::line(arc(-60.0, 230.0, r * 0.85), s));
            let tip = c + Vec2::new((-60f32).to_radians().cos(), (-60f32).to_radians().sin()) * r * 0.85;
            p.add(Shape::line(vec![tip + Vec2::new(-r * 0.5, -r * 0.1), tip, tip + Vec2::new(-r * 0.05, r * 0.5)], s));
        }
        Glyph::Crime => {
            let t = vec![v(0.0, -1.0), v(0.95, 0.75), v(-0.95, 0.75)];
            p.add(Shape::closed_line(t, s));
            p.line_segment([v(0.0, -0.35), v(0.0, 0.25)], s);
            p.circle_filled(v(0.0, 0.5), 1.5, color);
        }
        Glyph::Ship => {
            let hull = vec![v(1.1, 0.0), v(-0.3, -0.45), v(-0.9, -0.9), v(-0.6, 0.0), v(-0.9, 0.9), v(-0.3, 0.45)];
            p.add(Shape::closed_line(hull, s));
        }
    }
}

/// HUD stat tile: chamfered plate, glyph badge, caption, big value, small sub-line.
pub(crate) fn stat_tile(ui: &mut Ui, w: f32, g: Glyph, caption: &str, value: &str, sub: &str, color: Color32) {
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, 84.0), Sense::hover());
    let p = ui.painter();
    let hovered = resp.hovered();
    let plate = widgets::paint_plate(
        rect,
        10.0,
        theme::dark(6, 14, 26, 210),
        if hovered { theme::line_bright() } else { theme::line() },
        alpha(color, 0.85),
    );
    p.extend(plate);
    // Left glow wash.
    let wash = Rect::from_min_max(rect.left_top() + Vec2::new(1.0, 1.0), Pos2::new(rect.left() + w * 0.55, rect.bottom() - 1.0));
    theme::horizontal_gradient(p, wash, alpha(color, 0.07), Color32::TRANSPARENT);
    // Glyph badge (hexagon).
    let gc = Pos2::new(rect.left() + 28.0, rect.top() + 30.0);
    let hex: Vec<Pos2> = (0..6)
        .map(|i| {
            let a = (60.0 * i as f32 + 30.0).to_radians();
            gc + Vec2::new(a.cos(), a.sin()) * 17.0
        })
        .collect();
    p.add(Shape::convex_polygon(hex.clone(), alpha(color, 0.10), Stroke::NONE));
    p.add(Shape::closed_line(hex, Stroke::new(1.0, alpha(color, 0.55))));
    glyph(p, gc, 8.0, g, color);
    // Texts.
    let tx = rect.left() + 54.0;
    let mut cap_size = 12.0;
    let mut cap = ui.painter().layout_no_wrap(caption.to_uppercase(), theme::font_bold(cap_size), theme::muted());
    while cap.size().x > rect.right() - tx - 6.0 && cap_size > 9.5 {
        cap_size -= 0.5;
        cap = ui.painter().layout_no_wrap(caption.to_uppercase(), theme::font_bold(cap_size), theme::muted());
    }
    p.galley(Pos2::new(tx, rect.top() + 16.0 - cap.size().y / 2.0), cap, theme::muted());
    let vc = if color == theme::muted() { theme::text() } else { theme::text_bright() };
    let max_w = rect.right() - tx - 8.0;
    let mut size = 24.0;
    let mut galley = ui.painter().layout_no_wrap(value.to_owned(), theme::font_mono(size), vc);
    while galley.size().x > max_w && size > 13.0 {
        size -= 1.5;
        galley = ui.painter().layout_no_wrap(value.to_owned(), theme::font_mono(size), vc);
    }
    p.galley(Pos2::new(tx, rect.top() + 40.0 - galley.size().y / 2.0), galley, vc);
    if !sub.is_empty() {
        p.text(
            Pos2::new(tx, rect.bottom() - 15.0),
            Align2::LEFT_CENTER,
            sub,
            theme::font_mono(11.5),
            alpha(color, 0.8),
        );
    }
    // Underline accent bar.
    let bar = Rect::from_min_size(Pos2::new(rect.left() + 12.0, rect.bottom() - 4.0), Vec2::new(28.0, 2.0));
    p.rect_filled(bar, 0.0, color);
}
