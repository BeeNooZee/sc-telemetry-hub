//! "Tableau de bord": overview cards.

use egui::{RichText, Ui};
use sc_core::TelemetryState;

use crate::widgets::{self, Tone};
use crate::{data, fmt, theme};

pub fn show(ui: &mut Ui, s: &TelemetryState) {
    if s.latest.is_none() {
        widgets::placeholder(ui, "En attente de données… Vérifiez la connexion dans Paramètres.");
    }
    ui.columns(2, |cols| {
        character_card(&mut cols[0], s);
        cols[0].add_space(8.0);
        position_card(&mut cols[0], s);
        cols[0].add_space(8.0);
        contract_card(&mut cols[0], s);

        vehicle_card(&mut cols[1], s);
        cols[1].add_space(8.0);
        economy_card(&mut cols[1], s);
    });
}

fn character_card(ui: &mut Ui, s: &TelemetryState) {
    widgets::card(ui, "Personnage", |ui| {
        let Some(v) = data::actor(s).and_then(|a| a.vitals.as_ref()) else {
            widgets::placeholder(ui, "Aucun personnage");
            return;
        };
        widgets::proto_gauge(ui, "Santé", v.health.as_ref(), "", Tone::HighGood);
        widgets::proto_gauge(ui, "Oxygène", v.oxygen.as_ref(), "", Tone::HighGood);
        widgets::proto_gauge(ui, "Faim", v.hunger.as_ref(), "", Tone::HighGood);
        widgets::proto_gauge(ui, "Soif", v.thirst.as_ref(), "", Tone::HighGood);
        if let Some(st) = data::actor_state(s) {
            ui.horizontal(|ui| {
                widgets::badge(ui, fmt::label_locomotion(st.locomotion), theme::INFO);
                if !st.seat_name.is_empty() {
                    widgets::badge(ui, &st.seat_name, theme::MUTED);
                }
            });
        }
    });
}

fn position_card(ui: &mut Ui, s: &TelemetryState) {
    widgets::card(ui, "Position", |ui| {
        let Some(loc) = data::location(s) else {
            widgets::placeholder(ui, "Position inconnue");
            return;
        };
        ui.label(RichText::new(data::breadcrumb(loc)).size(15.0).strong());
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

fn vehicle_card(ui: &mut Ui, s: &TelemetryState) {
    widgets::card(ui, "Vaisseau", |ui| {
        let Some(v) = data::vehicle(s) else {
            widgets::placeholder(ui, "Pas dans un véhicule");
            return;
        };
        ui.label(RichText::new(&v.name).size(16.0).strong());
        if !v.manufacturer.is_empty() {
            ui.label(RichText::new(&v.manufacturer).color(theme::MUTED));
        }
        ui.horizontal(|ui| {
            let speed = data::instruments(s).map(|i| i.speed).unwrap_or(0.0);
            widgets::stat(ui, "Vitesse", fmt::fmt_speed(speed), egui::Color32::WHITE);
            ui.add_space(16.0);
            if let Some(m) = &v.master_mode {
                let txt = if m.spooled {
                    fmt::label_master_mode(m.mode).to_string()
                } else {
                    format!("{}…", fmt::label_master_mode(m.mode))
                };
                widgets::stat(ui, "Mode", txt, theme::ACCENT);
                ui.add_space(16.0);
            }
            if let Some(q) = &v.quantum_travel {
                widgets::stat(ui, "Quantique", fmt::label_quantum(q.state), fmt::quantum_color(q.state));
            }
        });
        match &v.shields {
            Some(sh) => widgets::ratio_gauge(ui, "Boucliers", sh.level, Tone::Fixed(theme::SHIELD)),
            None => widgets::placeholder(ui, "Pas de boucliers"),
        }
        if let Some(h) = v.health {
            widgets::ratio_gauge(ui, "Coque", h, Tone::HighGood);
        }
        if let Some(i) = data::instruments(s) {
            widgets::ratio_gauge(ui, "Hydrogène", i.hydrogen_fuel, Tone::HighGood);
            if let Some(q) = i.quantum_fuel {
                widgets::ratio_gauge(ui, "Carburant QT", q, Tone::HighGood);
            }
        }
    });
}

fn economy_card(ui: &mut Ui, s: &TelemetryState) {
    widgets::card(ui, "Économie", |ui| {
        let ses = &s.session;
        ui.horizontal(|ui| {
            let bal = data::actor_state(s)
                .map(|a| fmt::fmt_uec(a.uec_balance))
                .unwrap_or_else(|| "—".into());
            widgets::stat(ui, "Solde", bal, theme::ACCENT);
            ui.add_space(16.0);
            let c = if ses.uec_delta >= 0 { theme::GOOD } else { theme::BAD };
            widgets::stat(ui, "Gain de session", fmt::fmt_uec_signed(ses.uec_delta), c);
            ui.add_space(16.0);
            widgets::stat(
                ui,
                "aUEC / h",
                fmt::group_digits(ses.uec_per_hour.round() as i64),
                egui::Color32::WHITE,
            );
        });
        if let Some(st) = data::actor_state(s) {
            if st.crime_stat > 0 {
                widgets::badge(ui, &format!("CrimeStat {}", st.crime_stat), theme::BAD);
            }
        }
    });
}

fn contract_card(ui: &mut Ui, s: &TelemetryState) {
    widgets::card(ui, "Contrat suivi", |ui| {
        let Some(d) = data::contract_details(s) else {
            if data::contract(s).is_some() {
                widgets::placeholder(ui, "Détails du contrat en attente…");
            } else {
                widgets::placeholder(ui, "Aucun contrat suivi");
            }
            return;
        };
        ui.label(RichText::new(&d.title).strong().size(15.0));
        if !d.giver_name.is_empty() {
            ui.label(RichText::new(format!("Donneur : {}", d.giver_name)).color(theme::MUTED));
        }
        if let Some(o) = &d.current_objective {
            ui.label(format!("▸ {}", o.text));
        }
        if d.objectives_total > 0 {
            widgets::gauge(
                ui,
                "Objectifs",
                d.objectives_completed as f32,
                d.objectives_total as f32,
                &format!("{} / {}", d.objectives_completed, d.objectives_total),
                Tone::Fixed(theme::ACCENT),
            );
        }
        if let Some(end) = d.ends_at_unix_ms {
            let left = data::ms_until(end);
            if left > 0 {
                ui.label(format!("Temps restant : {}", fmt::fmt_secs(left as f64 / 1000.0)));
            } else {
                ui.label(RichText::new("Délai expiré").color(theme::BAD));
            }
        }
    });
}
