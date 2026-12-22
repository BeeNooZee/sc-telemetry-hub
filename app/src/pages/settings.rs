//! "Paramètres": connection settings, preferences and in-game setup help.

use egui::{Align2, Color32, Margin, Pos2, Rect, Response, RichText, Sense, Shape, Stroke, Ui, Vec2};
use sc_client::ConnectionStatus;
use sc_core::{AppConfig, TelemetryState};

use super::dashboard::{wide_fit_height, wide_row, Slot};
use super::journal::{toggle_switch, touch_button};
use crate::app::ConnectionRequest;
use crate::theme::{self, alpha};
use crate::{fmt, widgets};

#[derive(Default)]
pub struct SettingsUi {
    show_passphrase: bool,
    message: Option<(String, bool)>,
    /// The app plays a test sound.
    pub test_sound: bool,
}

const USER_CFG: &[(&str, &str)] = &[
    ("server.game.telemetry.enabled", "1"),
    ("server.game.telemetry.passphrase", "<votre phrase secrète>"),
    ("server.game.telemetry.stream.interval.ms", "50"),
    ("server.game.telemetry.debug.displayinfo", "1"),
    ("server.game.telemetry.trigger.actions.enabled", "1"),
];

pub fn show(
    ui: &mut Ui,
    cfg: &mut AppConfig,
    state: &mut TelemetryState,
    status: &ConnectionStatus,
    st: &mut SettingsUi,
) -> Option<ConnectionRequest> {
    let mut request = None;

    if widgets::is_wide(ui) {
        // Xeneon Edge (2560x720): three full-height columns, touch-sized controls.
        let h = wide_fit_height(ui);
        wide_row(ui, &[1.0, 1.0, 1.9], h, |ui, col, slot| match col {
            0 => {
                connection_panel(ui, cfg, status, st, &mut request, &mut Slot::loose_touch(ui));
                ui.add_space(12.0);
                alerts_panel(ui, cfg, &mut st.test_sound, slot);
            }
            1 => preferences_panel(ui, cfg, state, slot),
            _ => {
                help_panel(ui, &mut Slot::loose(ui));
                ui.add_space(12.0);
                about_panel(ui, slot);
            }
        });
        return request;
    }

    widgets::responsive_columns(ui, 2, 520.0, |ui, col| {
        if col == 0 {
            connection_panel(ui, cfg, status, st, &mut request, &mut Slot::loose(ui));
            ui.add_space(12.0);
            preferences_panel(ui, cfg, state, &mut Slot::loose(ui));
            ui.add_space(12.0);
            alerts_panel(ui, cfg, &mut st.test_sound, &mut Slot::loose(ui));
        } else {
            help_panel(ui, &mut Slot::loose(ui));
            ui.add_space(12.0);
            about_panel(ui, &mut Slot::loose(ui));
        }
    });

    request
}

// ============================================================ connection

fn connection_panel(
    ui: &mut Ui,
    cfg: &mut AppConfig,
    status: &ConnectionStatus,
    st: &mut SettingsUi,
    request: &mut Option<ConnectionRequest>,
    slot: &mut Slot,
) {
    let touch = widgets::is_wide(ui);
    let (text, color, hint) = fmt::connection_status(status);
    widgets::panel_tinted(ui, "Liaison télémétrie", "CFG-01", theme::PRIMARY, |ui| {
        status_block(ui, text, color, &hint, &cfg.endpoint);
        ui.add_space(10.0);

        field_label(ui, "Adresse (endpoint)");
        hud_field(ui, |ui| {
            ui.add(
                egui::TextEdit::singleline(&mut cfg.endpoint)
                    .frame(egui::Frame::NONE)
                    .margin(Margin::symmetric(4, if touch { 9 } else { 3 }))
                    .font(theme::font_mono(14.5))
                    .text_color(theme::TEXT_BRIGHT)
                    .hint_text(sc_proto::DEFAULT_ENDPOINT)
                    .desired_width(ui.available_width()),
            )
        });
        ui.add_space(8.0);

        field_label(ui, "Phrase secrète");
        ui.horizontal(|ui| {
            let btn_w = 110.0;
            let w = ui.available_width() - btn_w - 8.0;
            ui.allocate_ui_with_layout(Vec2::new(w, 34.0), egui::Layout::top_down(egui::Align::Min), |ui| {
                hud_field(ui, |ui| {
                    ui.add(
                        egui::TextEdit::singleline(&mut cfg.passphrase)
                            .password(!st.show_passphrase)
                            .frame(egui::Frame::NONE)
                            .margin(Margin::symmetric(4, if touch { 9 } else { 3 }))
                            .font(theme::font_mono(14.5))
                            .text_color(theme::ACCENT)
                            .hint_text("Game Telemetry Passphrase")
                            .desired_width(ui.available_width()),
                    )
                });
            });
            let (lbl, c) = if st.show_passphrase { ("Masquer", theme::ACCENT) } else { ("Afficher", theme::MUTED) };
            let btn = if touch {
                touch_button(ui, lbl, c, Vec2::new(ui.available_width(), 44.0))
            } else {
                widgets::hud_button(ui, lbl, c)
            };
            if btn.on_hover_text("Afficher / masquer la phrase secrète").clicked() {
                st.show_passphrase = !st.show_passphrase;
            }
        });
        ui.add_space(12.0);

        if touch {
            let third = Vec2::new((ui.available_width() - 20.0) / 3.0, 46.0);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 10.0;
                if touch_button(ui, "Connecter", theme::GOOD, third).clicked() {
                    *request = Some(ConnectionRequest::Connect);
                }
                if touch_button(ui, "Déconnecter", theme::BAD, third).clicked() {
                    *request = Some(ConnectionRequest::Disconnect);
                }
                if touch_button(ui, "Enregistrer", theme::ACCENT, third).clicked() {
                    st.message = Some(save_message(cfg));
                }
            });
        } else {
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = Vec2::new(10.0, 8.0);
            if widgets::hud_button(ui, "Connecter", theme::GOOD).clicked() {
                *request = Some(ConnectionRequest::Connect);
            }
            if widgets::hud_button(ui, "Déconnecter", theme::BAD).clicked() {
                *request = Some(ConnectionRequest::Disconnect);
            }
            let (r, _) = ui.allocate_exact_size(Vec2::new(9.0, 28.0), Sense::hover());
            ui.painter().line_segment(
                [Pos2::new(r.center().x, r.top() + 4.0), Pos2::new(r.center().x, r.bottom() - 4.0)],
                Stroke::new(1.0, theme::LINE_BRIGHT),
            );
            if widgets::hud_button(ui, "Enregistrer", theme::ACCENT).clicked() {
                st.message = Some(save_message(cfg));
            }
        });
        }
        if let Some((m, ok)) = &st.message {
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                let c = if *ok { theme::GOOD } else { theme::BAD };
                widgets::led_dot(ui, c, false);
                ui.label(RichText::new(m).font(theme::font_body(14.5)).color(c));
            });
        }
        slot.fill(ui);
    });
}

/// Saves the config and returns the feedback line.
fn save_message(cfg: &AppConfig) -> (String, bool) {
    match cfg.save() {
        Ok(()) => {
            let where_ = AppConfig::path().map(|p| format!(" ({})", p.display())).unwrap_or_default();
            (format!("Paramètres enregistrés{where_}."), true)
        }
        Err(e) => (format!("Échec de l'enregistrement : {e:#}"), false),
    }
}

/// Recessed status readout: pulsing LED, big status word, hint and endpoint.
fn status_block(ui: &mut Ui, text: &str, color: Color32, hint: &str, endpoint: &str) {
    let bg = ui.painter().add(Shape::Noop);
    let inner = egui::Frame::new().inner_margin(Margin { left: 14, right: 12, top: 8, bottom: 8 }).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal(|ui| {
            let (r, _) = ui.allocate_exact_size(Vec2::splat(30.0), Sense::hover());
            let t = ui.input(|i| i.time);
            ui.ctx().request_repaint_after(std::time::Duration::from_millis(50));
            let a = 0.4 + 0.6 * theme::pulse(t, 0.9);
            let p = ui.painter();
            p.circle_stroke(r.center(), 13.0, Stroke::new(1.0, alpha(color, 0.35)));
            p.circle_filled(r.center(), 10.0, alpha(color, 0.15 * a));
            p.circle_filled(r.center(), 5.5, alpha(color, 0.5 + 0.5 * a));
            ui.add_space(4.0);
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 1.0;
                ui.label(RichText::new("STATUT DE LA LIAISON").font(theme::font_bold(11.5)).color(theme::MUTED).extra_letter_spacing(1.2));
                ui.label(RichText::new(text.to_uppercase()).font(theme::font_display(17.0)).color(color).extra_letter_spacing(1.0));
            });
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let ep = if endpoint.trim().is_empty() { sc_proto::DEFAULT_ENDPOINT } else { endpoint };
                ui.label(RichText::new(ep).font(theme::font_mono(13.0)).color(theme::PRIMARY));
            });
        });
        if !hint.is_empty() {
            ui.add_space(2.0);
            ui.label(RichText::new(hint).font(theme::font_body(14.5)).color(theme::MUTED));
        }
    });
    let rect = inner.response.rect;
    let pts = widgets::chamfer(rect, 8.0);
    ui.painter().set(
        bg,
        Shape::Vec(vec![
            Shape::convex_polygon(pts.clone(), Color32::from_rgba_premultiplied(2, 7, 13, 230), Stroke::NONE),
            Shape::closed_line(pts, Stroke::new(1.0, alpha(color, 0.45))),
            Shape::rect_filled(
                Rect::from_min_size(rect.left_top() + Vec2::new(0.0, 8.0), Vec2::new(3.0, rect.height() - 16.0)),
                0.0,
                color,
            ),
        ]),
    );
}

fn field_label(ui: &mut Ui, text: &str) {
    ui.label(
        RichText::new(text.to_uppercase())
            .font(theme::font_bold(12.5))
            .color(theme::MUTED)
            .extra_letter_spacing(1.2),
    );
}

/// Chamfered recessed frame around an input; border lights up when focused.
fn hud_field(ui: &mut Ui, add: impl FnOnce(&mut Ui) -> Response) -> Response {
    let bg = ui.painter().add(Shape::Noop);
    let inner = egui::Frame::new().inner_margin(Margin { left: 10, right: 10, top: 4, bottom: 4 }).show(ui, |ui| {
        ui.set_width(ui.available_width());
        add(ui)
    });
    let focused = inner.inner.has_focus();
    let rect = inner.response.rect;
    let pts = widgets::chamfer(rect, 8.0);
    let mut shapes = vec![
        Shape::convex_polygon(pts.clone(), Color32::from_rgba_premultiplied(3, 9, 16, 230), Stroke::NONE),
        Shape::closed_line(pts.clone(), Stroke::new(1.0, if focused { theme::PRIMARY } else { theme::LINE_BRIGHT })),
        Shape::line_segment([pts[5], pts[0]], Stroke::new(2.0, theme::PRIMARY)),
        Shape::line_segment([pts[2], pts[3]], Stroke::new(2.0, theme::PRIMARY)),
    ];
    if focused {
        shapes.insert(1, Shape::closed_line(pts, Stroke::new(5.0, alpha(theme::PRIMARY, 0.12))));
    }
    ui.painter().set(bg, Shape::Vec(shapes));
    inner.inner
}

// ============================================================ preferences

fn preferences_panel(
    ui: &mut Ui,
    cfg: &mut AppConfig,
    state: &mut TelemetryState,
    slot: &mut Slot,
) {
    let touch = slot.fixed();
    widgets::panel(ui, "Préférences", "CFG-02", |ui| {
        pref_row(ui, touch, &mut cfg.auto_connect, "Connexion automatique", "Se connecter automatiquement au démarrage.");
        pref_row(
            ui,
            touch,
            &mut cfg.session_log_enabled,
            "Journal de session",
            "Écrire un journal de session (JSONL) des événements notables.",
        );
        pref_row(
            ui,
            touch,
            &mut cfg.always_on_top,
            "Toujours au premier plan",
            "Garde la fenêtre au-dessus des autres (second écran, overlay).",
        );
        let mut edge = cfg.display_mode == sc_core::DisplayMode::XeneonEdge;
        pref_row(
            ui,
            touch,
            &mut edge,
            "Mode écran Xeneon Edge",
            "Disposition 2560x720 tactile (Corsair Xeneon Edge) : onglets en haut, HUD et deck d'actions. F9 = changer de mode, F11 = plein écran.",
        );
        cfg.display_mode = if edge { sc_core::DisplayMode::XeneonEdge } else { sc_core::DisplayMode::Standard };
        ui.add_space(8.0);

        ui.horizontal(|ui| {
            field_label(ui, "Historique des graphiques");
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.label(
                    RichText::new(fmt_history(cfg.history_seconds))
                        .font(theme::font_mono(17.0))
                        .color(theme::PRIMARY),
                );
            });
        });
        if step_slider(ui, &mut cfg.history_seconds, 30, 3600, HISTORY_TICKS).changed() {
            state.history_seconds = cfg.history_seconds as f64;
        }
        ui.add_space(8.0);
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            ui.label(RichText::new("Pensez à cliquer sur").font(theme::font_body(14.0)).color(theme::MUTED));
            ui.label(RichText::new("ENREGISTRER").font(theme::font_bold(13.0)).color(theme::ACCENT));
            ui.label(RichText::new("pour conserver vos réglages.").font(theme::font_body(14.0)).color(theme::MUTED));
        });
        slot.fill(ui);
    });
}

fn alerts_panel(ui: &mut Ui, cfg: &mut AppConfig, test_sound: &mut bool, slot: &mut Slot) {
    let touch = slot.fixed();
    widgets::panel(ui, "Alertes", "CFG-03", |ui| {
        pref_row(
            ui,
            touch,
            &mut cfg.alerts_enabled,
            "Alertes en jeu",
            "Missile, coque, oxygène, boucliers… affichés par-dessus toutes les pages.",
        );
        if cfg.alerts_enabled {
            pref_row(ui, touch, &mut cfg.alert_sound, "Son des alertes", "Signal sonore à chaque nouvelle alerte.");
        }
        ui.add_space(2.0);
        if cfg.alerts_enabled && cfg.alert_sound {
            ui.horizontal(|ui| {
                field_label(ui, "Volume des alertes");
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if widgets::hud_button(ui, "Tester", theme::PRIMARY).clicked() {
                        *test_sound = true;
                    }
                    ui.label(
                        RichText::new(format!("{} %", cfg.alert_volume)).font(theme::font_mono(17.0)).color(theme::PRIMARY),
                    );
                });
            });
            step_slider(ui, &mut cfg.alert_volume, 0, 100, &[]);
        }
        slot.fill(ui);
    });
}

/// Preference line with a switch; with `touch` the whole row toggles (large touch target).
fn pref_row(ui: &mut Ui, touch: bool, value: &mut bool, title: &str, desc: &str) {
    let bg = ui.painter().add(Shape::Noop);
    let inner = egui::Frame::new().inner_margin(Margin::symmetric(8, 6)).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal(|ui| {
            // Keep the text clear of the switch + state label on the right.
            let text_w = (ui.available_width() - 130.0).max(120.0);
            ui.allocate_ui_with_layout(Vec2::new(text_w, 0.0), egui::Layout::top_down(egui::Align::Min), |ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                ui.label(
                    RichText::new(title.to_uppercase())
                        .font(theme::font_bold(14.5))
                        .color(if *value { theme::TEXT_BRIGHT } else { theme::TEXT })
                        .extra_letter_spacing(0.8),
                );
                ui.label(RichText::new(desc).font(theme::font_body(14.0)).color(theme::MUTED));
            });
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.label(
                    RichText::new(if *value { "ACTIF" } else { "INACTIF" })
                        .font(theme::font_mono(12.5))
                        .color(if *value { theme::PRIMARY } else { alpha(theme::MUTED, 0.7) }),
                );
                toggle_switch(ui, value, "");
            });
        });
    });
    let rect = inner.response.rect;
    if touch {
        let resp = ui.interact(rect, ui.scope_id().with(("pref_row", title)), Sense::click());
        if resp.clicked() {
            *value = !*value;
        }
        if resp.hovered() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }
    }
    ui.painter().set(
        bg,
        Shape::Vec(vec![
            Shape::rect_filled(rect, 0.0, if *value { alpha(theme::PRIMARY, 0.05) } else { Color32::TRANSPARENT }),
            Shape::line_segment([rect.left_bottom(), rect.right_bottom()], Stroke::new(1.0, alpha(theme::LINE, 0.8))),
        ]),
    );
}

fn fmt_history(s: u32) -> String {
    match (s / 60, s % 60) {
        (0, sec) => format!("{sec} s"),
        (m, 0) => format!("{m} min"),
        (m, sec) => format!("{m} min {sec:02} s"),
    }
}

const HISTORY_TICKS: &[(u32, &str)] =
    &[(30, "30 s"), (900, "15 min"), (1800, "30 min"), (2700, "45 min"), (3600, "60 min")];

/// Segmented drag slider (steps of 10) with tick labels.
fn step_slider(ui: &mut Ui, value: &mut u32, min: u32, max: u32, ticks: &[(u32, &str)]) -> Response {
    let (rect, mut resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), if ticks.is_empty() { 22.0 } else { 36.0 }), Sense::click_and_drag());
    let track = Rect::from_min_max(rect.left_top() + Vec2::new(8.0, 4.0), Pos2::new(rect.right() - 8.0, rect.top() + 18.0));
    if let Some(pos) = resp.interact_pointer_pos() {
        let r = ((pos.x - track.left()) / track.width()).clamp(0.0, 1.0);
        let v = (min as f32 + r * (max - min) as f32) / 10.0;
        let v = ((v.round() as u32) * 10).clamp(min, max);
        if v != *value {
            *value = v;
            resp.mark_changed();
        }
    }
    let ratio = value.saturating_sub(min).min(max - min) as f32 / (max - min) as f32;
    let p = ui.painter();
    let color = theme::PRIMARY;
    let n = 40;
    let gap = 2.0;
    let w = (track.width() - gap * (n as f32 - 1.0)) / n as f32;
    let filled = ratio * n as f32;
    for i in 0..n {
        let x0 = track.left() + i as f32 * (w + gap);
        let seg = Rect::from_min_size(Pos2::new(x0, track.top() + 3.0), Vec2::new(w, track.height() - 6.0));
        let sk = 3.0;
        let pts = vec![
            seg.left_bottom(),
            seg.left_top() + Vec2::new(sk, 0.0),
            seg.right_top(),
            seg.right_bottom() - Vec2::new(sk, 0.0),
        ];
        let f = (filled - i as f32).clamp(0.0, 1.0);
        let c = if f > 0.0 { alpha(color, 0.35 + 0.65 * f) } else { theme::OFF };
        p.add(Shape::convex_polygon(pts, c, Stroke::NONE));
    }
    // Knob.
    let kx = track.left() + ratio * track.width();
    let hovered = resp.hovered() || resp.dragged();
    let k = Rect::from_center_size(Pos2::new(kx, track.center().y), Vec2::new(10.0, track.height() + 6.0));
    p.rect_filled(k.expand(3.0), 0.0, alpha(color, if hovered { 0.3 } else { 0.15 }));
    p.add(Shape::convex_polygon(widgets::chamfer(k, 3.0), theme::TEXT_BRIGHT, Stroke::new(1.0, color)));
    // Ticks.
    for &(v, lbl) in ticks {
        let x = track.left() + (v - min) as f32 / (max - min) as f32 * track.width();
        p.line_segment([Pos2::new(x, track.bottom() + 1.0), Pos2::new(x, track.bottom() + 5.0)], Stroke::new(1.0, theme::LINE_BRIGHT));
        let align = if v == min {
            Align2::LEFT_TOP
        } else if v == max {
            Align2::RIGHT_TOP
        } else {
            Align2::CENTER_TOP
        };
        p.text(Pos2::new(x, track.bottom() + 5.0), align, lbl, theme::font_mono(11.5), theme::MUTED);
    }
    if hovered {
        ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeHorizontal);
    }
    resp
}

// ============================================================ help & about

fn help_panel(ui: &mut Ui, slot: &mut Slot) {
    widgets::panel_tinted(ui, "Activer la télémétrie dans le jeu", "AIDE-01", theme::ACCENT, |ui| {
        if widgets::is_wide(ui) {
            // Wide layout: in-game steps and user.cfg side by side.
            ui.columns(2, |c| {
                help_steps(&mut c[0]);
                help_cfg(&mut c[1]);
            });
        } else {
            help_steps(ui);
            ui.add_space(8.0);
            help_cfg(ui);
        }
        slot.fill(ui);
    });
}

fn help_steps(ui: &mut Ui) {
    ui.horizontal_wrapped(|ui| {
        widgets::badge(ui, "Version requise", theme::WARN);
        ui.label(RichText::new("Star Citizen 5.0.205 ou plus récente").color(theme::WARN));
    });
    ui.add_space(6.0);
    widgets::section(ui, "Dans le jeu · Options > Comms, FOIP, VR & Head Tracking");
    let steps: [(&str, &str, Option<&str>); 5] = [
        ("Local Services Access", "Local Only", None),
        ("Game Telemetry", "Oui", None),
        ("Game Telemetry Actions", "Oui", Some("facultatif · page Actions")),
        ("Game Telemetry Debug Info", "Oui", Some("facultatif · page Performances")),
        ("Game Telemetry Passphrase", "copier", Some("puis la coller dans « Phrase secrète »")),
    ];
    for (i, (k, v, note)) in steps.iter().enumerate() {
        step_row(ui, i + 1, k, v, *note, i + 1 == steps.len());
    }
}

fn help_cfg(ui: &mut Ui) {
    widgets::section(ui, "Ou via user.cfg");
    terminal_block(ui);
    ui.add_space(6.0);
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = 4.0;
        ui.label(RichText::new("Le serveur de télémétrie écoute uniquement en local sur").color(theme::MUTED));
        ui.label(RichText::new("127.0.0.1:2942").font(theme::font_mono(14.0)).color(theme::PRIMARY));
        ui.label(
            RichText::new(
                "· si vous générez une nouvelle phrase secrète, mettez-la à jour ici puis cliquez sur « Connecter ».",
            )
            .color(theme::MUTED),
        );
    });
}

fn step_row(ui: &mut Ui, n: usize, key: &str, value: &str, note: Option<&str>, last: bool) {
    let h = 40.0;
    let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), h), Sense::hover());
    let p = ui.painter();
    // Big step number in a chamfered socket, linked by a rail.
    let sock = Rect::from_min_size(Pos2::new(rect.left(), rect.top() + 3.0), Vec2::new(34.0, 34.0));
    if !last {
        p.line_segment(
            [Pos2::new(sock.center().x, sock.bottom()), Pos2::new(sock.center().x, rect.bottom() + 3.0)],
            Stroke::new(1.0, alpha(theme::ACCENT, 0.4)),
        );
    }
    let pts = widgets::chamfer(sock, 8.0);
    p.add(Shape::convex_polygon(pts.clone(), alpha(theme::ACCENT, 0.10), Stroke::NONE));
    p.add(Shape::closed_line(pts, Stroke::new(1.2, theme::ACCENT)));
    p.text(sock.center(), Align2::CENTER_CENTER, n.to_string(), theme::font_display(18.0), theme::ACCENT);

    let x = sock.right() + 14.0;
    let y = rect.center().y;
    let k = p.text(
        Pos2::new(x, if note.is_some() { y - 8.0 } else { y }),
        Align2::LEFT_CENTER,
        key.to_uppercase(),
        theme::font_bold(15.0),
        theme::TEXT_BRIGHT,
    );
    let eq = p.text(Pos2::new(k.right() + 8.0, k.center().y), Align2::LEFT_CENTER, "=", theme::font_mono(14.0), theme::MUTED);
    // Value as a small filled tag.
    let g = p.layout_no_wrap(value.to_uppercase(), theme::font_bold(13.0), theme::BG_DEEP);
    let tag = Rect::from_min_size(Pos2::new(eq.right() + 8.0, k.center().y - 9.0), Vec2::new(g.size().x + 16.0, 18.0));
    p.add(Shape::convex_polygon(widgets::chamfer(tag, 5.0), theme::PRIMARY, Stroke::NONE));
    p.galley(tag.center() - g.size() / 2.0, g, theme::BG_DEEP);
    if let Some(note) = note {
        p.text(Pos2::new(x, y + 10.0), Align2::LEFT_CENTER, note, theme::font_body(14.0), theme::MUTED);
    }
}

fn terminal_block(ui: &mut Ui) {
    let bg = ui.painter().add(Shape::Noop);
    let inner = egui::Frame::new().inner_margin(Margin { left: 0, right: 10, top: 0, bottom: 10 }).show(ui, |ui| {
        ui.set_width(ui.available_width());
        // Title bar.
        ui.horizontal(|ui| {
            ui.set_height(28.0);
            ui.add_space(10.0);
            for c in [theme::BAD, theme::WARN, theme::GOOD] {
                let (r, _) = ui.allocate_exact_size(Vec2::new(10.0, 10.0), Sense::hover());
                ui.painter().circle_filled(r.center(), 3.5, alpha(c, 0.8));
            }
            ui.add_space(6.0);
            ui.label(RichText::new("StarCitizen/LIVE/user.cfg").font(theme::font_mono(12.5)).color(theme::MUTED));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if widgets::hud_button(ui, "Copier", theme::PRIMARY).on_hover_text("Copier dans le presse-papiers").clicked() {
                    let text: String = USER_CFG.iter().map(|(k, v)| format!("{k} = {v}\n")).collect();
                    ui.ctx().copy_text(text);
                }
            });
        });
        ui.add_space(6.0);
        ui.spacing_mut().item_spacing.y = 3.0;
        for (i, (k, v)) in USER_CFG.iter().enumerate() {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 0.0;
                ui.add_sized(
                    [34.0, 18.0],
                    egui::Label::new(RichText::new(format!("{:>2}", i + 1)).font(theme::font_mono(13.0)).color(alpha(theme::MUTED, 0.55))),
                );
                ui.add_space(10.0);
                ui.label(RichText::new(*k).font(theme::font_mono(14.0)).color(theme::PRIMARY));
                ui.label(RichText::new(" = ").font(theme::font_mono(14.0)).color(theme::MUTED));
                let vc = if v.starts_with('<') { theme::ACCENT } else { theme::TEXT_BRIGHT };
                ui.label(RichText::new(*v).font(theme::font_mono(14.0)).color(vc));
            });
        }
        // Blinking prompt line.
        ui.horizontal(|ui| {
            ui.add_space(44.0);
            ui.label(RichText::new(">").font(theme::font_mono(14.0)).color(theme::PRIMARY));
            let t = ui.input(|i| i.time);
            ui.ctx().request_repaint_after(std::time::Duration::from_millis(100));
            let (r, _) = ui.allocate_exact_size(Vec2::new(9.0, 15.0), Sense::hover());
            if theme::pulse(t, 1.0) > 0.5 {
                ui.painter().rect_filled(r, 0.0, alpha(theme::PRIMARY, 0.8));
            }
        });
    });
    let rect = inner.response.rect;
    let pts = widgets::chamfer(rect, 10.0);
    let bar = Rect::from_min_size(rect.left_top(), Vec2::new(rect.width(), 28.0));
    let gutter = Rect::from_min_max(Pos2::new(rect.left(), bar.bottom()), Pos2::new(rect.left() + 38.0, rect.bottom()));
    ui.painter().set(
        bg,
        Shape::Vec(vec![
            Shape::convex_polygon(pts.clone(), Color32::from_rgba_premultiplied(1, 4, 8, 245), Stroke::NONE),
            Shape::rect_filled(bar.shrink2(Vec2::new(10.0, 0.0)), 0.0, alpha(theme::PRIMARY, 0.06)),
            Shape::rect_filled(gutter.shrink2(Vec2::new(0.0, 4.0)), 0.0, alpha(theme::PRIMARY, 0.03)),
            Shape::line_segment([bar.left_bottom(), bar.right_bottom()], Stroke::new(1.0, theme::LINE)),
            Shape::closed_line(pts.clone(), Stroke::new(1.0, theme::LINE_BRIGHT)),
            Shape::line_segment([pts[5], pts[0]], Stroke::new(2.0, theme::PRIMARY)),
            Shape::line_segment([pts[2], pts[3]], Stroke::new(2.0, theme::PRIMARY)),
        ]),
    );
}

/// Denser two-column "À propos" body for the wide layout (same information).
fn about_compact(ui: &mut Ui) {
    ui.columns(2, |c| {
        let ui = &mut c[0];
        ui.horizontal(|ui| {
            ui.label(RichText::new("SC TELEMETRY HUB").font(theme::font_display(16.0)).color(theme::TEXT_BRIGHT).extra_letter_spacing(1.5));
            widgets::badge(ui, &format!("v{}", env!("CARGO_PKG_VERSION")), theme::PRIMARY);
        });
        ui.label(RichText::new("Compagnon de bord pour Star Citizen alimenté par l'API officielle Game Telemetry.").color(theme::MUTED));
        ui.add_space(4.0);
        let path = AppConfig::path().map(|p| p.display().to_string()).unwrap_or_else(|| "—".into());
        ui.label(RichText::new("FICHIER DE CONFIG").font(theme::font_bold(12.0)).color(theme::MUTED).extra_letter_spacing(1.0));
        ui.label(RichText::new(path).font(theme::font_mono(12.5)).color(theme::TEXT));
        ui.add_space(4.0);
        ui.label(
            RichText::new("Application non officielle, non affiliée à Cloud Imperium Games. Star Citizen® est une marque de Cloud Imperium Rights LLC.")
                .font(theme::font_body(13.0))
                .color(alpha(theme::MUTED, 0.8)),
        );
        widgets::kv_grid(&mut c[1], "about_grid_wide", |ui| {
            widgets::kv(ui, "Version", widgets::mono(env!("CARGO_PKG_VERSION")));
            widgets::kv(ui, "API", widgets::mono("sc.game.telemetry.v1 · gRPC"));
            widgets::kv(ui, "Endpoint par défaut", widgets::mono(sc_proto::DEFAULT_ENDPOINT));
            widgets::kv(ui, "Interface", RichText::new("Rust · egui").color(theme::TEXT));
            widgets::kv(ui, "Polices", RichText::new("Orbitron · Rajdhani · Share Tech Mono (SIL OFL)").color(theme::TEXT));
            widgets::kv(ui, "Liens", RichText::new("robertsspaceindustries.com").font(theme::font_mono(13.5)).color(theme::PRIMARY));
        });
    });
}

fn about_panel(ui: &mut Ui, slot: &mut Slot) {
    if widgets::is_wide(ui) {
        widgets::panel(ui, "À propos", "SYS-INFO", |ui| {
            about_compact(ui);
            slot.fill(ui);
        });
        return;
    }
    widgets::panel(ui, "À propos", "SYS-INFO", |ui| {
        ui.horizontal(|ui| {
            ui.label(RichText::new("SC TELEMETRY HUB").font(theme::font_display(16.0)).color(theme::TEXT_BRIGHT).extra_letter_spacing(1.5));
            widgets::badge(ui, &format!("v{}", env!("CARGO_PKG_VERSION")), theme::PRIMARY);
        });
        ui.label(RichText::new("Compagnon de bord pour Star Citizen alimenté par l'API officielle Game Telemetry.").color(theme::MUTED));
        ui.add_space(6.0);
        widgets::kv_grid(ui, "about_grid", |ui| {
            widgets::kv(ui, "Version", widgets::mono(env!("CARGO_PKG_VERSION")));
            widgets::kv(ui, "API", widgets::mono("sc.game.telemetry.v1 · gRPC"));
            widgets::kv(ui, "Endpoint par défaut", widgets::mono(sc_proto::DEFAULT_ENDPOINT));
            let path = AppConfig::path().map(|p| p.display().to_string()).unwrap_or_else(|| "—".into());
            widgets::kv(ui, "Fichier de config", RichText::new(path).font(theme::font_mono(12.5)).color(theme::TEXT));
            widgets::kv(ui, "Interface", RichText::new("Rust · egui").color(theme::TEXT));
            widgets::kv(ui, "Polices", RichText::new("Orbitron · Rajdhani · Share Tech Mono (SIL OFL)").color(theme::TEXT));
            widgets::kv(ui, "Liens", RichText::new("robertsspaceindustries.com").font(theme::font_mono(13.5)).color(theme::PRIMARY));
        });
        ui.add_space(6.0);
        ui.label(
            RichText::new("Application non officielle, non affiliée à Cloud Imperium Games. Star Citizen® est une marque de Cloud Imperium Rights LLC.")
                .font(theme::font_body(13.5))
                .color(alpha(theme::MUTED, 0.8)),
        );
        slot.fill(ui);
    });
}
