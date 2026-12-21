//! "Session": session statistics, UEC chart, export / reset.

use std::path::PathBuf;
use std::time::Instant;

use egui::{Color32, RichText, Ui};
use sc_core::TelemetryState;

use crate::{fmt, theme, widgets};

#[derive(Default)]
pub struct SessionUi {
    export_path: String,
    message: Option<(String, bool)>,
    confirm_reset: bool,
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
    let ses = s.session.clone();
    let elapsed = ses.started.map(|t| now.saturating_duration_since(t));

    widgets::card(ui, "Résumé", |ui| {
        ui.horizontal_wrapped(|ui| {
            widgets::stat(
                ui,
                "Durée",
                elapsed.map(fmt::fmt_duration).unwrap_or_else(|| "—".into()),
                Color32::WHITE,
            );
            ui.add_space(18.0);
            let c = if ses.uec_delta >= 0 { theme::GOOD } else { theme::BAD };
            widgets::stat(ui, "Gain", fmt::fmt_uec_signed(ses.uec_delta), c);
            ui.add_space(18.0);
            widgets::stat(
                ui,
                "aUEC / h",
                fmt::group_digits(ses.uec_per_hour.round() as i64),
                theme::ACCENT,
            );
            ui.add_space(18.0);
            widgets::stat(ui, "Distance parcourue", fmt::fmt_distance(ses.distance_flown_m), Color32::WHITE);
        });
    });
    ui.add_space(8.0);

    ui.columns(2, |cols| {
        widgets::card(&mut cols[0], "Statistiques", |ui| {
            widgets::kv_grid(ui, "session_stats", |ui| {
                let opt = |v: Option<i64>| v.map(fmt::fmt_uec).unwrap_or_else(|| "—".into());
                widgets::kv(ui, "Solde initial", opt(ses.uec_start));
                widgets::kv(ui, "Solde actuel", opt(ses.uec_current));
                widgets::kv(ui, "Morts", ses.deaths.to_string());
                widgets::kv(ui, "À terre", ses.downs.to_string());
                widgets::kv(ui, "Réapparitions", ses.respawns.to_string());
                widgets::kv(ui, "Sauts quantiques", ses.quantum_jumps.to_string());
                widgets::kv(ui, "Temps en quantique", fmt::fmt_duration(ses.time_in_quantum));
                widgets::kv(ui, "Temps en véhicule", fmt::fmt_duration(ses.time_in_vehicle));
                widgets::kv(ui, "Temps à pied", fmt::fmt_duration(ses.time_on_foot));
                widgets::kv(ui, "Temps en EVA", fmt::fmt_duration(ses.time_eva));
                widgets::kv(ui, "Vitesse max", fmt::fmt_speed(ses.max_speed));
                widgets::kv(ui, "G max", format!("{:.1} G", ses.max_g));
                widgets::kv(ui, "Contrats terminés", ses.contracts_completed.to_string());
                widgets::kv(ui, "CrimeStat max", ses.max_crime_stat.to_string());
            });
        });

        widgets::card(&mut cols[1], "Lieux visités", |ui| {
            if ses.locations_visited.is_empty() {
                widgets::placeholder(ui, "Aucun lieu pour l'instant");
            }
            for (i, l) in ses.locations_visited.iter().enumerate() {
                ui.label(format!("{}. {l}", i + 1));
            }
        });
        cols[1].add_space(8.0);
        widgets::card(&mut cols[1], "Véhicules utilisés", |ui| {
            if ses.vehicles_used.is_empty() {
                widgets::placeholder(ui, "Aucun véhicule pour l'instant");
            }
            for v in &ses.vehicles_used {
                ui.label(format!("• {v}"));
            }
        });
    });
    ui.add_space(8.0);

    widgets::card(ui, "Solde dans le temps", |ui| {
        widgets::history_plot(ui, "s_uec", "aUEC", &s.uec, theme::ACCENT, "aUEC");
    });
    ui.add_space(8.0);

    widgets::card(ui, "Actions", |ui| {
        ui.horizontal(|ui| {
            if st.confirm_reset {
                ui.label(RichText::new("Réinitialiser toutes les statistiques ?").color(theme::WARN));
                if ui.button("Confirmer").clicked() {
                    s.reset_session();
                    st.confirm_reset = false;
                    st.message = Some(("Session réinitialisée.".into(), true));
                }
                if ui.button("Annuler").clicked() {
                    st.confirm_reset = false;
                }
            } else if ui.button("Réinitialiser la session").clicked() {
                st.confirm_reset = true;
            }
        });
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            ui.label("Fichier :");
            ui.add(egui::TextEdit::singleline(&mut st.export_path).desired_width(420.0));
            if ui.button("Nouveau nom").on_hover_text("Générer un nom horodaté").clicked() {
                st.export_path = default_export_path();
            }
            if ui.button("Exporter (JSON)").clicked() {
                let path = PathBuf::from(st.export_path.trim());
                st.message = Some(match s.export_session(&path) {
                    Ok(()) => (format!("Session exportée vers {}", path.display()), true),
                    Err(e) => (format!("Échec de l'export : {e:#}"), false),
                });
            }
        });
        if let Some((m, ok)) = &st.message {
            ui.label(RichText::new(m).color(if *ok { theme::GOOD } else { theme::BAD }));
        }
    });
}
