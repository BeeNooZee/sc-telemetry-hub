//! "Personnage": vitals, environment, actor state, location and contract.

use egui::{RichText, Ui};
use sc_core::TelemetryState;

use crate::widgets::{self, Tone};
use crate::{data, fmt, theme};

pub fn show(ui: &mut Ui, s: &TelemetryState) {
    let Some(actor) = data::actor(s) else {
        widgets::placeholder(ui, "Aucun personnage (menu, chargement ou pas encore de données).");
        charts(ui, s);
        return;
    };

    ui.columns(2, |cols| {
        widgets::card(&mut cols[0], "Signes vitaux", |ui| match &actor.vitals {
            None => widgets::placeholder(ui, "En attente de données…"),
            Some(v) => {
                widgets::proto_gauge(ui, "Santé", v.health.as_ref(), "", Tone::HighGood);
                widgets::proto_gauge(ui, "Oxygène", v.oxygen.as_ref(), "", Tone::HighGood);
                widgets::proto_gauge(ui, "Faim", v.hunger.as_ref(), "", Tone::HighGood);
                widgets::proto_gauge(ui, "Soif", v.thirst.as_ref(), "", Tone::HighGood);
                match &v.body_temperature {
                    Some(t) => {
                        let hot = t.current > 38.5 || t.current < 35.0;
                        widgets::gauge(
                            ui,
                            "Température",
                            t.current,
                            t.max,
                            &format!("{:.1} °C (max {:.1})", t.current, t.max),
                            Tone::Fixed(if hot { theme::BAD } else { theme::INFO }),
                        );
                    }
                    None => widgets::proto_gauge(ui, "Température", None, "", Tone::HighGood),
                }
                ui.add_space(4.0);
                widgets::kv_grid(ui, "vitals_grid", |ui| {
                    widgets::kv(ui, "Rythme cardiaque", format!("{:.0} bpm", v.heart_rate));
                    widgets::kv(ui, "Gravité", format!("{:.2} G", v.gravity));
                    widgets::kv(ui, "Pression", format!("{:.2} atm", v.pressure));
                    let (lbl, c) = fmt::label_intoxication(v.intoxication_level);
                    widgets::kv(ui, "Intoxication", RichText::new(lbl).color(c));
                });
            }
        });
        cols[0].add_space(8.0);
        widgets::card(&mut cols[0], "Environnement", |ui| match &actor.environment {
            None => widgets::placeholder(ui, "En attente de données…"),
            Some(e) => widgets::kv_grid(ui, "env_grid", |ui| {
                widgets::kv(ui, "Température extérieure", format!("{:.1} °C", e.external_temperature));
                widgets::kv(ui, "Radiation ambiante", format!("{:.3}", e.ambient_radiation_rate));
                let (t, c) = if e.breathable_atmosphere {
                    ("Respirable", theme::GOOD)
                } else {
                    ("Non respirable", theme::BAD)
                };
                widgets::kv(ui, "Atmosphère", RichText::new(t).color(c));
            }),
        });

        widgets::card(&mut cols[1], "État", |ui| match &actor.state {
            None => widgets::placeholder(ui, "En attente de données…"),
            Some(st) => widgets::kv_grid(ui, "state_grid", |ui| {
                widgets::kv(
                    ui,
                    "Joueur",
                    if st.player_name.is_empty() { "—" } else { st.player_name.as_str() },
                );
                widgets::kv(ui, "Déplacement", fmt::label_locomotion(st.locomotion));
                widgets::kv(ui, "Rôle", fmt::label_crew_role(st.crew_role));
                widgets::kv(
                    ui,
                    "Siège",
                    if st.seat_name.is_empty() { "—" } else { st.seat_name.as_str() },
                );
                widgets::kv(
                    ui,
                    "Mode opérateur",
                    st.operator_mode.map(fmt::label_operator_mode).unwrap_or("—"),
                );
                widgets::kv(ui, "Solde", fmt::fmt_uec(st.uec_balance));
                let c = if st.crime_stat > 0 { theme::BAD } else { theme::GOOD };
                widgets::kv(ui, "CrimeStat", RichText::new(st.crime_stat.to_string()).color(c));
            }),
        });
        cols[1].add_space(8.0);
        location_card(&mut cols[1], s);
        cols[1].add_space(8.0);
        contract_card(&mut cols[1], s);
    });

    ui.add_space(8.0);
    charts(ui, s);
}

fn location_card(ui: &mut Ui, s: &TelemetryState) {
    widgets::card(ui, "Localisation", |ui| {
        let Some(loc) = data::location(s) else {
            widgets::placeholder(ui, "Position inconnue");
            return;
        };
        if loc.hierarchy.is_empty() {
            widgets::placeholder(ui, "Position inconnue");
        }
        for (i, l) in loc.hierarchy.iter().enumerate() {
            ui.horizontal(|ui| {
                ui.add_space(i as f32 * 14.0);
                ui.label(RichText::new(if i == 0 { "◆" } else { "└" }).color(theme::ACCENT));
                ui.label(data::location_name(l)).on_hover_text(&l.id);
            });
        }
        ui.add_space(4.0);
        ui.horizontal_wrapped(|ui| {
            match &loc.jurisdiction {
                Some(j) => {
                    ui.label(RichText::new("Juridiction :").color(theme::MUTED));
                    ui.label(data::location_name(j));
                }
                None => {
                    ui.label(RichText::new("Hors juridiction").color(theme::MUTED));
                }
            }
            if loc.armistice_zone {
                widgets::badge(ui, "ZONE D'ARMISTICE", theme::GOOD);
            }
        });
    });
}

fn contract_card(ui: &mut Ui, s: &TelemetryState) {
    widgets::card(ui, "Contrat suivi", |ui| {
        let Some(c) = data::contract(s) else {
            widgets::placeholder(ui, "Aucun contrat suivi");
            return;
        };
        let Some(d) = &c.details else {
            widgets::placeholder(ui, "Détails du contrat en attente…");
            return;
        };
        ui.label(RichText::new(&d.title).strong().size(15.0));
        widgets::kv_grid(ui, "contract_grid", |ui| {
            if !d.giver_name.is_empty() {
                widgets::kv(ui, "Donneur", d.giver_name.as_str());
            }
            if !d.contract_id.is_empty() {
                widgets::kv(ui, "Identifiant", d.contract_id.as_str());
            }
            widgets::kv(ui, "Révision", c.revision.to_string());
            if let Some(o) = &d.current_objective {
                widgets::kv(ui, "Objectif actuel", o.text.as_str());
            }
            widgets::kv(
                ui,
                "Objectifs",
                format!("{} / {}", d.objectives_completed, d.objectives_total),
            );
            if let Some(end) = d.ends_at_unix_ms {
                widgets::kv(ui, "Échéance", fmt::fmt_unix_ms(end));
                let left = data::ms_until(end);
                let txt = if left > 0 {
                    RichText::new(fmt::fmt_secs(left as f64 / 1000.0)).color(if left < 300_000 {
                        theme::WARN
                    } else {
                        theme::GOOD
                    })
                } else {
                    RichText::new("Expiré").color(theme::BAD)
                };
                widgets::kv(ui, "Temps restant", txt);
            }
        });
        if d.objectives_total > 0 {
            widgets::gauge(
                ui,
                "Progression",
                d.objectives_completed as f32,
                d.objectives_total as f32,
                &format!("{} / {}", d.objectives_completed, d.objectives_total),
                Tone::Fixed(theme::ACCENT),
            );
        }
    });
}

fn charts(ui: &mut Ui, s: &TelemetryState) {
    widgets::card(ui, "Historique", |ui| {
        ui.columns(2, |c| {
            widgets::history_plot(&mut c[0], "ch_health", "Santé", &s.health, theme::GOOD, "");
            widgets::history_plot(&mut c[0], "ch_hr", "Rythme cardiaque", &s.heart_rate, theme::BAD, "bpm");
            widgets::history_plot(&mut c[1], "ch_o2", "Oxygène", &s.oxygen, theme::INFO, "");
            widgets::history_plot(&mut c[1], "ch_temp", "Température corporelle", &s.body_temp, theme::ACCENT, "°C");
        });
    });
}
