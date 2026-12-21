//! "Performances": game debug info (client, network, server).

use egui::{Color32, RichText, Ui};
use sc_core::TelemetryState;

use crate::widgets::{self, Tone};
use crate::{data, fmt, theme};

pub fn show(ui: &mut Ui, s: &TelemetryState) {
    let Some(d) = data::debug(s) else {
        widgets::card(ui, "Informations de débogage", |ui| {
            widgets::placeholder(
                ui,
                "Aucune information de débogage. Activez « Game Telemetry Debug Info » dans le jeu \
                 (ou server.game.telemetry.debug.displayinfo = 1 dans user.cfg).",
            );
        });
        ui.add_space(8.0);
        charts(ui, s);
        return;
    };

    ui.columns(3, |cols| {
        widgets::card(&mut cols[0], "Client", |ui| {
            let fps_c = if d.fps >= 50.0 {
                theme::GOOD
            } else if d.fps >= 25.0 {
                theme::WARN
            } else {
                theme::BAD
            };
            widgets::stat(ui, "Images / s", format!("{:.0}", d.fps), fps_c);
            widgets::kv_grid(ui, "perf_client", |ui| {
                widgets::kv(ui, "Temps d'image", format!("{:.1} ms", d.frame_time_ms));
                widgets::kv(ui, "Thread principal", format!("{:.1} ms", d.main_thread_ms));
                widgets::kv(ui, "Thread de rendu", format!("{:.1} ms", d.render_thread_ms));
                widgets::kv(
                    ui,
                    "GPU",
                    d.gpu_ms.map(|g| format!("{g:.1} ms")).unwrap_or_else(|| "—".into()),
                );
                widgets::kv(ui, "Heure de l'univers", fmt::fmt_universe_ms(d.universe_time_unix_ms));
            });
            match &d.vram {
                Some(v) => widgets::gauge(
                    ui,
                    "VRAM",
                    v.used_mb as f32,
                    v.budget_mb as f32,
                    &format!("{} / {} Mio", v.used_mb, v.budget_mb),
                    Tone::LowGood,
                ),
                None => widgets::proto_gauge(ui, "VRAM", None, "", Tone::LowGood),
            }
        });

        widgets::card(&mut cols[1], "Réseau", |ui| match &d.network {
            None => widgets::placeholder(ui, "Non connecté à un serveur de jeu"),
            Some(n) => {
                let c = if n.ping_ms < 80.0 {
                    theme::GOOD
                } else if n.ping_ms < 180.0 {
                    theme::WARN
                } else {
                    theme::BAD
                };
                widgets::stat(ui, "Ping", format!("{:.0} ms", n.ping_ms), c);
                widgets::kv_grid(ui, "perf_net", |ui| {
                    let lc = if n.packet_loss_percent > 1.0 { theme::BAD } else { Color32::WHITE };
                    widgets::kv(
                        ui,
                        "Perte de paquets",
                        RichText::new(format!("{:.1} %", n.packet_loss_percent)).color(lc),
                    );
                    widgets::kv(ui, "Débit entrant", fmt::fmt_bits(n.bits_per_second_in));
                    widgets::kv(ui, "Débit sortant", fmt::fmt_bits(n.bits_per_second_out));
                });
            }
        });

        widgets::card(&mut cols[2], "Serveur", |ui| {
            let shard = d.shard_name.as_deref().or(d.shard_id.as_deref()).unwrap_or("—");
            ui.label(RichText::new(format!("Shard : {shard}")).color(theme::MUTED));
            match &d.server {
                None => widgets::placeholder(ui, "Statistiques serveur pas encore reçues"),
                Some(sv) => {
                    let c = if sv.fps >= 20.0 {
                        theme::GOOD
                    } else if sv.fps >= 8.0 {
                        theme::WARN
                    } else {
                        theme::BAD
                    };
                    widgets::stat(ui, "Images / s serveur", format!("{:.1}", sv.fps), c);
                    widgets::kv_grid(ui, "perf_srv", |ui| {
                        widgets::kv(ui, "Temps d'image min", format!("{:.1} ms", sv.min_frame_time_ms));
                        widgets::kv(ui, "Temps d'image max", format!("{:.1} ms", sv.max_frame_time_ms));
                        widgets::kv(ui, "À-coups (hitches)", sv.hitch_count.to_string());
                    });
                }
            }
        });
    });
    ui.add_space(8.0);
    charts(ui, s);
}

fn charts(ui: &mut Ui, s: &TelemetryState) {
    widgets::card(ui, "Historique", |ui| {
        ui.columns(3, |c| {
            widgets::history_plot(&mut c[0], "p_fps", "Images / s (client)", &s.fps, theme::GOOD, "fps");
            widgets::history_plot(&mut c[1], "p_ping", "Ping", &s.ping, theme::ACCENT, "ms");
            widgets::history_plot(&mut c[2], "p_sfps", "Images / s (serveur)", &s.server_fps, theme::INFO, "fps");
        });
    });
}
