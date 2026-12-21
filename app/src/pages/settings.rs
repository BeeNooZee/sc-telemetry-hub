//! "Paramètres": connection settings, preferences and in-game setup help.

use egui::{RichText, Ui};
use sc_client::ConnectionStatus;
use sc_core::{AppConfig, TelemetryState};

use crate::app::ConnectionRequest;
use crate::{fmt, theme, widgets};

#[derive(Default)]
pub struct SettingsUi {
    show_passphrase: bool,
    message: Option<(String, bool)>,
}

pub fn show(
    ui: &mut Ui,
    cfg: &mut AppConfig,
    state: &mut TelemetryState,
    status: &ConnectionStatus,
    st: &mut SettingsUi,
) -> Option<ConnectionRequest> {
    let mut request = None;

    widgets::card(ui, "Connexion", |ui| {
        ui.horizontal(|ui| {
            let (text, color, hint) = fmt::connection_status(status);
            widgets::pill(ui, text, color);
            if !hint.is_empty() {
                ui.label(RichText::new(hint).color(theme::MUTED));
            }
        });
        ui.add_space(6.0);
        egui::Grid::new("conn_grid").num_columns(2).spacing([12.0, 8.0]).show(ui, |ui| {
            ui.label("Adresse (endpoint)");
            ui.add(
                egui::TextEdit::singleline(&mut cfg.endpoint)
                    .desired_width(320.0)
                    .hint_text(sc_proto::DEFAULT_ENDPOINT),
            );
            ui.end_row();

            ui.label("Phrase secrète");
            ui.horizontal(|ui| {
                ui.add(
                    egui::TextEdit::singleline(&mut cfg.passphrase)
                        .password(!st.show_passphrase)
                        .desired_width(320.0)
                        .hint_text("Game Telemetry Passphrase"),
                );
                ui.checkbox(&mut st.show_passphrase, "Afficher");
            });
            ui.end_row();
        });
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            if ui.button(RichText::new("Connecter").color(theme::GOOD)).clicked() {
                request = Some(ConnectionRequest::Connect);
            }
            if ui.button("Déconnecter").clicked() {
                request = Some(ConnectionRequest::Disconnect);
            }
            ui.separator();
            if ui.button(RichText::new("Enregistrer").color(theme::ACCENT)).clicked() {
                st.message = Some(match cfg.save() {
                    Ok(()) => {
                        let where_ = AppConfig::path()
                            .map(|p| format!(" ({})", p.display()))
                            .unwrap_or_default();
                        (format!("Paramètres enregistrés{where_}."), true)
                    }
                    Err(e) => (format!("Échec de l'enregistrement : {e:#}"), false),
                });
            }
        });
        if let Some((m, ok)) = &st.message {
            ui.label(RichText::new(m).color(if *ok { theme::GOOD } else { theme::BAD }));
        }
    });
    ui.add_space(8.0);

    widgets::card(ui, "Préférences", |ui| {
        ui.checkbox(&mut cfg.auto_connect, "Se connecter automatiquement au démarrage");
        ui.horizontal(|ui| {
            ui.label("Historique des graphiques");
            if ui
                .add(egui::Slider::new(&mut cfg.history_seconds, 30..=3600).suffix(" s"))
                .changed()
            {
                state.history_seconds = cfg.history_seconds as f64;
            }
        });
        ui.checkbox(&mut cfg.session_log_enabled, "Écrire un journal de session (JSONL)");
        ui.checkbox(&mut cfg.always_on_top, "Toujours au premier plan");
        ui.label(
            RichText::new("Pensez à cliquer sur « Enregistrer » pour conserver vos réglages.")
                .color(theme::MUTED)
                .size(11.5),
        );
    });
    ui.add_space(8.0);

    widgets::card(ui, "Activer la télémétrie dans Star Citizen", |ui| {
        ui.label(RichText::new("Version du jeu requise : 5.0.205 ou plus récente.").color(theme::WARN));
        ui.add_space(4.0);
        ui.label(RichText::new("Dans le jeu").strong());
        ui.label("Options > Comms, FOIP, VR & Head Tracking :");
        for line in [
            "Local Services Access = Local Only",
            "Game Telemetry = Oui",
            "Game Telemetry Actions = Oui (facultatif, pour la page Actions)",
            "Game Telemetry Debug Info = Oui (facultatif, pour la page Performances)",
            "Copiez la « Game Telemetry Passphrase » et collez-la ci-dessus.",
        ] {
            ui.label(format!("  • {line}"));
        }
        ui.add_space(6.0);
        ui.label(RichText::new("Ou via user.cfg").strong());
        let mut cfg_text = String::from(
            "server.game.telemetry.enabled = 1\n\
             server.game.telemetry.passphrase = <votre phrase secrète>\n\
             server.game.telemetry.stream.interval.ms = 50\n\
             server.game.telemetry.debug.displayinfo = 1\n\
             server.game.telemetry.trigger.actions.enabled = 1",
        );
        ui.add(
            egui::TextEdit::multiline(&mut cfg_text)
                .code_editor()
                .desired_rows(5)
                .desired_width(f32::INFINITY),
        );
        ui.label(
            RichText::new(
                "Le serveur de télémétrie écoute uniquement en local sur 127.0.0.1:2942. \
                 Si vous générez une nouvelle phrase secrète, mettez-la à jour ici puis cliquez sur « Connecter ».",
            )
            .color(theme::MUTED),
        );
    });

    request
}
