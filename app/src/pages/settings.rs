//! "Paramètres": connection settings, preferences and in-game setup help.

use sc_core::i18n::tr;
use sc_core::trf;
use egui::{Align2, Color32, Margin, Pos2, Rect, Response, RichText, Sense, Shape, Stroke, Ui, Vec2};
use sc_client::ConnectionStatus;
use sc_core::i18n::Lang;
use sc_core::{AlertKind, AlertRules, AlertSeverity, AppConfig, TelemetryState, ThemeId};

use super::dashboard::{wide_fit_height, wide_row, Slot};
use super::edge_hud::{text, wrapped};
use super::journal::{toggle_switch, touch_button};
use crate::app::ConnectionRequest;
use crate::theme::{self, alpha};
use crate::update::UpdateState;
use crate::{fmt, widgets};

#[derive(Default)]
pub struct SettingsUi {
    show_passphrase: bool,
    message: Option<(String, bool)>,
    /// The app plays a test sound.
    pub test_sound: bool,
    /// The app looks for a new version.
    pub check_update: bool,
    /// The app creates another pairing code.
    pub new_code: bool,
    /// The app opens the first launch assistant.
    pub open_setup: bool,
    pub report: ReportUi,
    tab: Tab,
}

#[derive(Default, Clone, Copy, PartialEq, Eq)]
enum Tab {
    #[default]
    General,
    Look,
    Alerts,
    Remote,
    Help,
    Report,
}

/// Problem report: made by the app, read here by the player.
#[derive(Default)]
pub struct ReportUi {
    /// What the player was doing, in their words.
    pub note: String,
    pub text: Option<String>,
    pub saved: Option<Result<std::path::PathBuf, String>>,
    /// An internal error was kept, during this launch or the one before.
    pub crash: bool,
    pub request: Option<ReportRequest>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReportRequest {
    Prepare,
    ForgetCrash,
}

impl SettingsUi {
    pub fn open_report(&mut self) {
        self.tab = Tab::Report;
    }

    /// Opens the n-th tab (screenshots).
    pub fn set_tab_for_display(&mut self, n: usize) {
        self.tab = [Tab::General, Tab::Look, Tab::Alerts, Tab::Help, Tab::Remote, Tab::Report][n.min(5)];
    }
}

const USER_CFG: &[(&str, &str)] = &[
    ("server.game.telemetry.enabled", "1"),
    ("server.game.telemetry.passphrase", "PASSPHRASE"),
    ("server.game.telemetry.stream.interval.ms", "50"),
    ("server.game.telemetry.debug.displayinfo", "1"),
    ("server.game.telemetry.trigger.actions.enabled", "1"),
];

/// Lines of user.cfg, with the placeholder of the passphrase in the current language.
fn user_cfg() -> impl Iterator<Item = (&'static str, &'static str)> {
    USER_CFG.iter().map(|&(k, v)| (k, if v == "PASSPHRASE" { tr("<votre phrase secrète>") } else { v }))
}

pub fn show(
    ui: &mut Ui,
    cfg: &mut AppConfig,
    state: &mut TelemetryState,
    status: &ConnectionStatus,
    update: &UpdateState,
    remote: &RemoteInfo,
    st: &mut SettingsUi,
) -> Option<ConnectionRequest> {
    let mut request = None;
    let wide = widgets::is_wide(ui);
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 8.0;
        let tabs =
            [(Tab::General, tr("Général")), (Tab::Look, tr("Apparence")), (Tab::Alerts, tr("Alertes")), (Tab::Remote, tr("Écrans")), (Tab::Help, tr("Aide")), (Tab::Report, tr("Signaler"))];
        for (tab, label) in tabs {
            let c = if st.tab == tab { theme::primary() } else { theme::muted() };
            if touch_button(ui, label, c, Vec2::new(130.0, 38.0)).clicked() {
                st.tab = tab;
            }
        }
    });
    ui.add_space(10.0);

    let h = if wide { wide_fit_height(ui) } else { 0.0 };
    match st.tab {
        Tab::General if wide => wide_row(ui, &[1.0, 1.1, 1.0], h, |ui, col, slot| match col {
            0 => connection_panel(ui, cfg, status, st, &mut request, slot),
            1 => preferences_panel(ui, cfg, state, slot),
            _ => update_panel(ui, cfg, update, st, slot),
        }),
        Tab::General => widgets::responsive_columns(ui, 2, 480.0, |ui, col| {
            if col == 0 {
                connection_panel(ui, cfg, status, st, &mut request, &mut Slot::loose(ui));
                ui.add_space(12.0);
                update_panel(ui, cfg, update, st, &mut Slot::loose(ui));
            } else {
                preferences_panel(ui, cfg, state, &mut Slot::loose(ui));
            }
        }),
        Tab::Look if wide => wide_row(ui, &[1.9, 1.0], h, |ui, col, slot| match col {
            0 => themes_panel(ui, cfg, slot),
            _ => display_panel(ui, cfg, slot),
        }),
        Tab::Look => {
            themes_panel(ui, cfg, &mut Slot::loose(ui));
            ui.add_space(12.0);
            display_panel(ui, cfg, &mut Slot::loose(ui));
        }
        Tab::Alerts if wide => wide_row(ui, &[1.0, 2.6], h, |ui, col, slot| match col {
            0 => alerts_panel(ui, cfg, &mut st.test_sound, slot),
            _ => rules_panel(ui, cfg, slot),
        }),
        Tab::Alerts => {
            alerts_panel(ui, cfg, &mut st.test_sound, &mut Slot::loose(ui));
            ui.add_space(12.0);
            rules_panel(ui, cfg, &mut Slot::loose(ui));
        }
        Tab::Remote if wide => wide_row(ui, &[1.15, 1.0, 0.9], h, |ui, col, slot| match col {
            0 => remote_panel(ui, cfg, remote, st, slot),
            1 => screens_panel(ui, cfg, remote, slot),
            _ => remote_help_panel(ui, slot),
        }),
        Tab::Remote => widgets::responsive_columns(ui, 2, 480.0, |ui, col| match col {
            0 => remote_panel(ui, cfg, remote, st, &mut Slot::loose(ui)),
            _ => {
                screens_panel(ui, cfg, remote, &mut Slot::loose(ui));
                ui.add_space(12.0);
                remote_help_panel(ui, &mut Slot::loose(ui));
            }
        }),
        Tab::Report if wide => wide_row(ui, &[1.0, 1.4], h, |ui, col, slot| match col {
            0 => report_panel(ui, &mut st.report, slot),
            _ => report_text_panel(ui, &st.report, slot),
        }),
        Tab::Report => widgets::responsive_columns(ui, 2, 480.0, |ui, col| match col {
            0 => report_panel(ui, &mut st.report, &mut Slot::loose(ui)),
            _ => report_text_panel(ui, &st.report, &mut Slot::loose(ui)),
        }),
        Tab::Help if wide => wide_row(ui, &[1.6, 1.0], h, |ui, col, slot| match col {
            0 => help_panel(ui, &mut st.open_setup, slot),
            _ => about_panel(ui, slot),
        }),
        Tab::Help => widgets::responsive_columns(ui, 2, 520.0, |ui, col| match col {
            0 => help_panel(ui, &mut st.open_setup, &mut Slot::loose(ui)),
            _ => about_panel(ui, &mut Slot::loose(ui)),
        }),
    }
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
    widgets::panel_tinted(ui, tr("Liaison télémétrie"), "CFG-01", theme::primary(), |ui| {
        status_block(ui, text, color, &hint, &cfg.endpoint);
        ui.add_space(10.0);

        field_label(ui, tr("Adresse (endpoint)"));
        hud_field(ui, |ui| {
            ui.add(
                egui::TextEdit::singleline(&mut cfg.endpoint)
                    .frame(egui::Frame::NONE)
                    .margin(Margin::symmetric(4, if touch { 9 } else { 3 }))
                    .font(theme::font_mono(14.5))
                    .text_color(theme::text_bright())
                    .hint_text(sc_proto::DEFAULT_ENDPOINT)
                    .desired_width(ui.available_width()),
            )
        });
        ui.add_space(8.0);

        field_label(ui, tr("Phrase secrète"));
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
                            .text_color(theme::accent())
                            .hint_text("Game Telemetry Passphrase")
                            .desired_width(ui.available_width()),
                    )
                });
            });
            let (lbl, c) = if st.show_passphrase { (tr("Masquer"), theme::accent()) } else { (tr("Afficher"), theme::muted()) };
            let btn = if touch {
                touch_button(ui, lbl, c, Vec2::new(ui.available_width(), 44.0))
            } else {
                widgets::hud_button(ui, lbl, c)
            };
            if btn.on_hover_text(tr("Afficher / masquer la phrase secrète")).clicked() {
                st.show_passphrase = !st.show_passphrase;
            }
        });
        ui.add_space(12.0);

        if touch {
            let third = Vec2::new((ui.available_width() - 20.0) / 3.0, 46.0);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 10.0;
                if touch_button(ui, tr("Connecter"), theme::good(), third).clicked() {
                    *request = Some(ConnectionRequest::Connect);
                }
                if touch_button(ui, tr("Déconnecter"), theme::bad(), third).clicked() {
                    *request = Some(ConnectionRequest::Disconnect);
                }
                if touch_button(ui, tr("Enregistrer"), theme::accent(), third).clicked() {
                    st.message = Some(save_message(cfg));
                }
            });
        } else {
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = Vec2::new(10.0, 8.0);
            if widgets::hud_button(ui, tr("Connecter"), theme::good()).clicked() {
                *request = Some(ConnectionRequest::Connect);
            }
            if widgets::hud_button(ui, tr("Déconnecter"), theme::bad()).clicked() {
                *request = Some(ConnectionRequest::Disconnect);
            }
            let (r, _) = ui.allocate_exact_size(Vec2::new(9.0, 28.0), Sense::hover());
            ui.painter().line_segment(
                [Pos2::new(r.center().x, r.top() + 4.0), Pos2::new(r.center().x, r.bottom() - 4.0)],
                Stroke::new(1.0, theme::line_bright()),
            );
            if widgets::hud_button(ui, tr("Enregistrer"), theme::accent()).clicked() {
                st.message = Some(save_message(cfg));
            }
        });
        }
        if let Some((m, ok)) = &st.message {
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                let c = if *ok { theme::good() } else { theme::bad() };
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
            (trf!("Paramètres enregistrés{where_}.", "Settings saved{where_}."), true)
        }
        Err(e) => (trf!("Échec de l'enregistrement : {e:#}", "Save failed: {e:#}"), false),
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
                ui.label(RichText::new(tr("STATUT DE LA LIAISON")).font(theme::font_bold(11.5)).color(theme::muted()).extra_letter_spacing(1.2));
                ui.label(RichText::new(text.to_uppercase()).font(theme::font_display(17.0)).color(color).extra_letter_spacing(1.0));
            });
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let ep = if endpoint.trim().is_empty() { sc_proto::DEFAULT_ENDPOINT } else { endpoint };
                ui.label(RichText::new(ep).font(theme::font_mono(13.0)).color(theme::primary()));
            });
        });
        if !hint.is_empty() {
            ui.add_space(2.0);
            ui.label(RichText::new(hint).font(theme::font_body(14.5)).color(theme::muted()));
        }
    });
    let rect = inner.response.rect;
    let pts = widgets::chamfer(rect, 8.0);
    ui.painter().set(
        bg,
        Shape::Vec(vec![
            Shape::convex_polygon(pts.clone(), theme::dark(2, 7, 13, 230), Stroke::NONE),
            Shape::closed_line(pts, Stroke::new(1.0, alpha(color, 0.45))),
            Shape::rect_filled(
                Rect::from_min_size(rect.left_top() + Vec2::new(0.0, 8.0), Vec2::new(3.0, rect.height() - 16.0)),
                0.0,
                color,
            ),
        ]),
    );
}

pub(crate) fn field_label(ui: &mut Ui, text: &str) {
    ui.label(
        RichText::new(text.to_uppercase())
            .font(theme::font_bold(12.5))
            .color(theme::muted())
            .extra_letter_spacing(1.2),
    );
}

/// Chamfered recessed frame around an input; border lights up when focused.
pub(crate) fn hud_field(ui: &mut Ui, add: impl FnOnce(&mut Ui) -> Response) -> Response {
    let bg = ui.painter().add(Shape::Noop);
    let inner = egui::Frame::new().inner_margin(Margin { left: 10, right: 10, top: 4, bottom: 4 }).show(ui, |ui| {
        ui.set_width(ui.available_width());
        add(ui)
    });
    let focused = inner.inner.has_focus();
    let rect = inner.response.rect;
    let pts = widgets::chamfer(rect, 8.0);
    let mut shapes = vec![
        Shape::convex_polygon(pts.clone(), theme::dark(3, 9, 16, 230), Stroke::NONE),
        Shape::closed_line(pts.clone(), Stroke::new(1.0, if focused { theme::primary() } else { theme::line_bright() })),
        Shape::line_segment([pts[5], pts[0]], Stroke::new(2.0, theme::primary())),
        Shape::line_segment([pts[2], pts[3]], Stroke::new(2.0, theme::primary())),
    ];
    if focused {
        shapes.insert(1, Shape::closed_line(pts, Stroke::new(5.0, alpha(theme::primary(), 0.12))));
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
    widgets::panel(ui, tr("Préférences"), "CFG-02", |ui| {
        pref_row(ui, touch, &mut cfg.auto_connect, tr("Connexion automatique"), tr("Se connecter automatiquement au démarrage."));
        pref_row(
            ui,
            touch,
            &mut cfg.session_log_enabled,
            tr("Journal de session"),
            tr("Écrire un journal de session (JSONL) des événements notables."),
        );
        pref_row(
            ui,
            touch,
            &mut cfg.always_on_top,
            tr("Toujours au premier plan"),
            tr("Garde la fenêtre au-dessus des autres (second écran, overlay)."),
        );
        let mut edge = cfg.display_mode == sc_core::DisplayMode::XeneonEdge;
        pref_row(
            ui,
            touch,
            &mut edge,
            tr("Mode écran Xeneon Edge"),
            tr("Disposition 2560x720 tactile (Corsair Xeneon Edge) : onglets en haut, HUD et deck d'actions. F9 = changer de mode, F11 = plein écran."),
        );
        cfg.display_mode = if edge { sc_core::DisplayMode::XeneonEdge } else { sc_core::DisplayMode::Standard };
        ui.add_space(8.0);

        ui.horizontal(|ui| {
            field_label(ui, tr("Historique des graphiques"));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.label(
                    RichText::new(fmt_history(cfg.history_seconds))
                        .font(theme::font_mono(17.0))
                        .color(theme::primary()),
                );
            });
        });
        if step_slider(ui, &mut cfg.history_seconds, 30, 3600, HISTORY_TICKS).changed() {
            state.history_seconds = cfg.history_seconds as f64;
        }
        ui.add_space(8.0);
        ui.label(
            RichText::new(tr("Ces réglages sont conservés automatiquement ; seule la liaison demande « Enregistrer »."))
                .font(theme::font_body(14.0))
                .color(theme::muted()),
        );
        slot.fill(ui);
    });
}

fn alerts_panel(ui: &mut Ui, cfg: &mut AppConfig, test_sound: &mut bool, slot: &mut Slot) {
    let touch = slot.fixed();
    widgets::panel(ui, tr("Alertes"), "CFG-03", |ui| {
        pref_row(
            ui,
            touch,
            &mut cfg.alerts_enabled,
            tr("Alertes en jeu"),
            tr("Missile, coque, oxygène, boucliers… affichés par-dessus toutes les pages."),
        );
        if cfg.alerts_enabled {
            pref_row(ui, touch, &mut cfg.alert_sound, tr("Son des alertes"), tr("Signal sonore à chaque nouvelle alerte."));
        }
        if cfg.alerts_enabled && crate::voice::AVAILABLE {
            pref_row(ui, touch, &mut cfg.alert_voice, tr("Alertes vocales"), tr("Dit le nom de l'alerte avec une voix de votre ordinateur."));
        }
        ui.add_space(2.0);
        if cfg.alerts_enabled && (cfg.alert_sound || cfg.alert_voice) {
            ui.horizontal(|ui| {
                field_label(ui, tr("Volume des alertes"));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if widgets::hud_button(ui, tr("Tester"), theme::primary()).clicked() {
                        *test_sound = true;
                    }
                    ui.label(
                        RichText::new(format!("{} %", cfg.alert_volume)).font(theme::font_mono(17.0)).color(theme::primary()),
                    );
                });
            });
            step_slider(ui, &mut cfg.alert_volume, 0, 100, &[]);
        }
        slot.fill(ui);
    });
}

/// One row per alert: on/off, and its threshold when it has one.
fn rules_panel(ui: &mut Ui, cfg: &mut AppConfig, slot: &mut Slot) {
    let wide = slot.fixed();
    widgets::panel(ui, tr("Alertes programmables"), "CFG-06", |ui| {
        let gap = 12.0;
        let cols = if wide { 3 } else if ui.available_width() > 760.0 { 2 } else { 1 };
        let w = (ui.available_width() - gap * (cols as f32 - 1.0)) / cols as f32;
        for row in AlertKind::ALL.chunks(cols) {
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = gap;
                for kind in row {
                    ui.allocate_ui_with_layout(Vec2::new(w, 0.0), egui::Layout::top_down(egui::Align::Min), |ui| {
                        ui.set_width(w);
                        ui.push_id(kind, |ui| rule_row(ui, &mut cfg.alert_rules, *kind));
                    });
                }
            });
        }
        ui.add_space(6.0);
        if !cfg.alert_rules.is_default() && widgets::hud_button(ui, tr("Rétablir les réglages d'origine"), theme::muted()).clicked() {
            cfg.alert_rules = Default::default();
        }
        slot.fill(ui);
    });
}

fn rule_row(ui: &mut Ui, rules: &mut AlertRules, kind: AlertKind) {
    let mut r = rules.get(kind);
    let before = r;
    let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 72.0), Sense::hover());
    let c = match (r.enabled, kind.severity()) {
        (false, _) => theme::off(),
        (true, AlertSeverity::Critical) => theme::bad(),
        (true, AlertSeverity::Caution) => theme::warn(),
    };
    let p = ui.painter();
    p.extend(widgets::paint_plate(rect, 9.0, theme::dark(5, 12, 22, 200), theme::line(), c));
    let steps = if kind.threshold().is_some() { 180.0 } else { 0.0 };
    let (x, w) = (rect.left() + 72.0, rect.width() - 84.0 - steps);
    let tc = if r.enabled { theme::text_bright() } else { theme::muted() };
    text(p, Pos2::new(x, rect.top() + 22.0), Align2::LEFT_CENTER, kind.title(), theme::font_bold(17.0), tc, w);
    wrapped(p, Pos2::new(x, rect.top() + 33.0), kind.describe(), theme::font_body(13.5), theme::muted(), w, 2);

    let left = Rect::from_min_size(rect.min + Vec2::new(16.0, 0.0), Vec2::new(52.0, rect.height()));
    let layout = egui::Layout::left_to_right(egui::Align::Center);
    ui.scope_builder(egui::UiBuilder::new().max_rect(left).layout(layout), |ui| toggle_switch(ui, &mut r.enabled, ""));
    if let Some(t) = kind.threshold() {
        let right = Rect::from_min_max(Pos2::new(rect.right() - steps, rect.top()), rect.max - Vec2::new(10.0, 0.0));
        let layout = egui::Layout::right_to_left(egui::Align::Center);
        ui.scope_builder(egui::UiBuilder::new().max_rect(right).layout(layout), |ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            let b = Vec2::new(42.0, 38.0);
            let color = if r.enabled { theme::primary() } else { theme::muted() };
            if touch_button(ui, "+", color, b).clicked() {
                r.threshold += t.step;
            }
            let v = if t.step.fract() == 0.0 { format!("{:.0}", r.threshold) } else { format!("{:.1}", r.threshold) };
            let (vr, _) = ui.allocate_exact_size(Vec2::new(68.0, 38.0), Sense::hover());
            let sign = if t.above { ">" } else { "<" };
            let label = format!("{sign} {v} {}", t.unit);
            text(ui.painter(), vr.center(), Align2::CENTER_CENTER, label.trim_end(), theme::font_mono(15.0), tc, 76.0);
            if touch_button(ui, "-", color, b).clicked() {
                r.threshold -= t.step;
            }
        });
        r.threshold = r.threshold.clamp(t.min, t.max);
    }
    if r != before {
        rules.set(kind, r);
    }
}

// ============================================================ look

const THEMES: [ThemeId; 7] = [
    ThemeId::Holo,
    ThemeId::Amber,
    ThemeId::Emerald,
    ThemeId::Platinum,
    ThemeId::Nebula,
    ThemeId::Abyss,
    ThemeId::Custom,
];

fn themes_panel(ui: &mut Ui, cfg: &mut AppConfig, slot: &mut Slot) {
    widgets::panel(ui, tr("Thèmes"), "CFG-04", |ui| {
        ui.label(RichText::new(tr("Même interface, autres couleurs. Le choix s'applique tout de suite.")).color(theme::muted()));
        ui.add_space(6.0);
        let gap = 10.0;
        let w = ui.available_width();
        let cols = if slot.fixed() { 7 } else { ((w + gap) / (190.0 + gap)).floor().clamp(1.0, 7.0) as usize };
        let cw = (w - gap * (cols as f32 - 1.0)) / cols as f32;
        ui.spacing_mut().item_spacing = Vec2::splat(gap);
        for row in THEMES.chunks(cols) {
            ui.horizontal(|ui| {
                for id in row {
                    let colors = if *id == ThemeId::Custom { (cfg.custom_primary, cfg.custom_accent) } else { theme::swatch(*id) };
                    if theme_card(ui, cw, *id, colors, cfg.theme == *id) {
                        cfg.theme = *id;
                    }
                }
            });
        }
        if cfg.theme == ThemeId::Custom {
            ui.horizontal(|ui| {
                for (label, c) in [(tr("Couleur principale"), &mut cfg.custom_primary), (tr("Couleur d'accent"), &mut cfg.custom_accent)] {
                    field_label(ui, label);
                    ui.spacing_mut().interact_size = Vec2::new(64.0, 34.0);
                    ui.color_edit_button_srgb(c);
                    ui.add_space(16.0);
                }
            });
        }
        slot.fill(ui);
    });
}

/// Miniature of the interface in the colors of a theme.
fn theme_card(ui: &mut Ui, w: f32, id: ThemeId, (main, accent): ([u8; 3], [u8; 3]), on: bool) -> bool {
    let (r, resp) = ui.allocate_exact_size(Vec2::new(w, 124.0), Sense::click());
    let rgb = |c: [u8; 3]| Color32::from_rgb(c[0], c[1], c[2]);
    let (m, a) = (rgb(main), rgb(accent));
    let p = ui.painter();
    let hot = on || resp.hovered();
    p.extend(widgets::paint_plate(r, 11.0, theme::dark(4, 9, 16, 245), if hot { m } else { alpha(m, 0.35) }, m));
    let inner = Rect::from_min_size(r.min + Vec2::new(16.0, 14.0), Vec2::new(w - 32.0, 50.0));
    let c = inner.left_center() + Vec2::new(24.0, 0.0);
    p.circle_stroke(c, 20.0, Stroke::new(4.0, alpha(m, 0.25)));
    let arc: Vec<Pos2> = (0..=20).map(|i| (135.0_f32 + i as f32 * 9.0).to_radians()).map(|t| c + Vec2::angled(t) * 20.0).collect();
    p.add(Shape::line(arc, Stroke::new(4.0, m)));
    p.circle_filled(c, 4.0, a);
    for (i, (len, col)) in [(1.0, m), (0.7, alpha(m, 0.6)), (0.45, a)].into_iter().enumerate() {
        let x = inner.left() + 58.0;
        let y = inner.top() + 10.0 + i as f32 * 15.0;
        p.rect_filled(Rect::from_min_size(Pos2::new(x, y), Vec2::new((inner.right() - x) * len, 6.0)), 0.0, col);
    }
    text(p, Pos2::new(r.left() + 16.0, r.bottom() - 40.0), Align2::LEFT_CENTER, theme::theme_name(id), theme::font_bold(16.0), theme::text_bright(), w - 28.0);
    let sub = if on { tr("ACTIF") } else { theme::theme_hint(id) };
    text(p, Pos2::new(r.left() + 16.0, r.bottom() - 19.0), Align2::LEFT_CENTER, sub, theme::font_body(13.5), if on { m } else { theme::muted() }, w - 28.0);
    if resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    resp.clicked()
}

fn display_panel(ui: &mut Ui, cfg: &mut AppConfig, slot: &mut Slot) {
    let touch = slot.fixed();
    widgets::panel(ui, tr("Langue et confort"), "CFG-05", |ui| {
        field_label(ui, "Langue · Language");
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            for (l, name) in [(Lang::Fr, "Français"), (Lang::En, "English")] {
                let c = if cfg.language == l { theme::primary() } else { theme::muted() };
                if touch_button(ui, name, c, Vec2::new(130.0, 40.0)).clicked() {
                    cfg.language = l;
                }
            }
        });
        ui.add_space(8.0);
        pref_row(ui, touch, &mut cfg.background_fx, tr("Fond animé"), tr("Étoiles et ligne de balayage derrière les panneaux."));
        pref_row(ui, touch, &mut cfg.high_contrast, tr("Contraste renforcé"), tr("Panneaux opaques et textes plus clairs."));
        slot.fill(ui);
    });
}

fn update_panel(ui: &mut Ui, cfg: &mut AppConfig, state: &UpdateState, st: &mut SettingsUi, slot: &mut Slot) {
    let touch = slot.fixed();
    widgets::panel(ui, tr("Mises à jour"), "CFG-07", |ui| {
        pref_row(
            ui,
            touch,
            &mut cfg.check_updates,
            tr("Vérifier au démarrage"),
            tr("Demande à GitHub le numéro de la dernière version. Aucune donnée de jeu ou personnelle n'est envoyée."),
        );
        ui.add_space(6.0);
        let current = env!("CARGO_PKG_VERSION");
        let (msg, c) = match state {
            UpdateState::NotChecked => (trf!("Version {current}", "Version {current}"), theme::text()),
            UpdateState::Checking => (tr("Recherche en cours…").to_string(), theme::primary()),
            UpdateState::UpToDate => (trf!("Version {current} : à jour", "Version {current}: up to date"), theme::good()),
            UpdateState::Available(v) => (trf!("Nouvelle version disponible : {v}", "New version available: {v}"), theme::accent()),
            UpdateState::Failed(_) => (tr("Vérification impossible pour le moment").to_string(), theme::warn()),
        };
        ui.label(RichText::new(msg).font(theme::font_bold(16.0)).color(c));
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            if widgets::hud_button(ui, tr("Vérifier maintenant"), theme::primary()).clicked() {
                st.check_update = true;
            }
            if matches!(state, UpdateState::Available(_)) && widgets::hud_button(ui, tr("Télécharger"), theme::accent()).clicked() {
                ui.ctx().open_url(egui::OpenUrl::new_tab(crate::update::RELEASES));
            }
        });
        slot.fill(ui);
    });
}

/// State of the local network screen.
#[derive(Debug, Clone, Default)]
pub struct RemoteInfo {
    pub running: bool,
    /// Addresses to open on another device, the most likely first.
    pub urls: Vec<String>,
    /// Ids of the connected screens.
    pub connected: Vec<String>,
    pub error: Option<String>,
}

fn remote_panel(ui: &mut Ui, cfg: &mut AppConfig, info: &RemoteInfo, st: &mut SettingsUi, slot: &mut Slot) {
    let touch = slot.fixed();
    widgets::panel(ui, tr("Écrans du réseau local"), "CFG-08", |ui| {
        pref_row(
            ui,
            touch,
            &mut cfg.remote_enabled,
            tr("Partager Mon hub sur le Wi-Fi"),
            tr("Téléphone, tablette ou autre PC : tout appareil avec un navigateur. Rien ne sort de votre réseau."),
        );
        if cfg.remote_enabled {
            pref_row(
                ui,
                touch,
                &mut cfg.remote_actions,
                tr("Autoriser les actions"),
                tr("Les écrans associés peuvent appuyer sur les touches de Mon hub. Un appui = une action."),
            );
        }
        ui.add_space(6.0);
        if let Some(e) = &info.error {
            ui.label(RichText::new(trf!("Impossible d'ouvrir le serveur : {e}", "Cannot open the server: {e}")).color(theme::bad()));
        }
        let Some(url) = info.urls.first().filter(|_| info.running) else {
            if info.running {
                ui.label(RichText::new(tr("Aucun réseau local détecté.")).color(theme::warn()));
            }
            slot.fill(ui);
            return;
        };
        ui.horizontal_top(|ui| {
            qr_code(ui, &format!("{url}/#{}", cfg.remote_code), 190.0);
            ui.add_space(10.0);
            ui.vertical(|ui| {
                ui.label(RichText::new(tr("Scannez ce code avec l'appareil, connecté au même Wi-Fi.")).color(theme::text()));
                field_label(ui, tr("Ou ouvrez cette adresse"));
                for (i, u) in info.urls.iter().take(3).enumerate() {
                    let c = if i == 0 { theme::primary() } else { theme::muted() };
                    ui.label(RichText::new(u).font(theme::font_mono(if i == 0 { 19.0 } else { 14.0 })).color(c));
                }
                field_label(ui, tr("Et entrez ce code"));
                let code = crate::remote::pretty_code(&cfg.remote_code);
                ui.label(RichText::new(code).font(theme::font_mono(22.0)).color(theme::accent()));
                let n = info.connected.len();
                let (msg, c) = if n == 0 { (tr("Aucun écran connecté").to_string(), theme::muted()) } else { (trf!("{n} écran(s) connecté(s)", "{n} screen(s) connected"), theme::good()) };
                ui.label(RichText::new(msg).font(theme::font_bold(15.0)).color(c));
                let hint = tr("Déconnecte tous les écrans : il faudra scanner le nouveau code.");
                if widgets::hud_button(ui, tr("Changer le code"), theme::warn()).on_hover_text(hint).clicked() {
                    st.new_code = true;
                }
            });
        });
        slot.fill(ui);
    });
}

/// Name and page of each screen.
fn screens_panel(ui: &mut Ui, cfg: &mut AppConfig, info: &RemoteInfo, slot: &mut Slot) {
    widgets::panel(ui, tr("Une page par écran"), "CFG-10", |ui| {
        let intro = tr("Un écran libre suit les pages automatiques. Un écran fixé garde toujours la même page. Le réglage existe aussi sur l'écran lui-même.");
        ui.label(RichText::new(intro).color(theme::muted()));
        ui.add_space(6.0);
        let pages = &cfg.hub_pages;
        let mut forget = None;
        let mut rows = |ui: &mut Ui| {
            for (i, s) in cfg.remote_screens.iter_mut().enumerate() {
                let on = info.connected.contains(&s.id);
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 8.0;
                    ui.set_min_height(38.0);
                    widgets::led_dot(ui, if on { theme::good() } else { theme::off() }, false);
                    ui.add(
                        egui::TextEdit::singleline(&mut s.name)
                            .id_salt(("screen", &s.id))
                            .char_limit(24)
                            .font(theme::font_bold(16.0))
                            .hint_text(tr("Nom de l'écran"))
                            .margin(Margin::symmetric(8, 8))
                            .desired_width(150.0),
                    );
                    let at = pages.iter().position(|p| s.page != 0 && p.id == s.page);
                    let label = match at {
                        Some(i) if pages[i].name.trim().is_empty() => "—",
                        Some(i) => &pages[i].name,
                        None => tr("Page libre"),
                    };
                    let c = if at.is_some() { theme::accent() } else { theme::primary() };
                    let hint = tr("Touchez pour passer à la page suivante.");
                    if touch_button(ui, label, c, Vec2::new(120.0, 38.0)).on_hover_text(hint).clicked() {
                        s.page = pages.get(at.map_or(0, |i| i + 1)).map_or(0, |p| p.id);
                    }
                    if !on && touch_button(ui, tr("Oublier"), theme::muted(), Vec2::new(0.0, 38.0)).clicked() {
                        forget = Some(i);
                    }
                });
                ui.add_space(4.0);
            }
        };
        if slot.fixed() {
            slot.fill_with(ui, 100.0, |ui, h| {
                egui::ScrollArea::vertical().id_salt("screens").max_height(h).min_scrolled_height(h).auto_shrink([false, false]).show(ui, rows);
            });
        } else {
            rows(ui);
        }
        if let Some(i) = forget {
            cfg.remote_screens.remove(i);
        }
        if cfg.remote_screens.is_empty() {
            widgets::placeholder(ui, tr("Les écrans apparaissent ici dès leur première connexion."));
        }
    });
}

fn qr_code(ui: &mut Ui, text: &str, size: f32) {
    let (r, _) = ui.allocate_exact_size(Vec2::splat(size), Sense::hover());
    let Ok(code) = qrcode::QrCode::new(text) else { return };
    let p = ui.painter();
    p.rect_filled(r, 0.0, Color32::WHITE);
    let n = code.width();
    // Four modules of margin on each side, as scanners expect.
    let m = size / (n as f32 + 8.0);
    for (i, c) in code.to_colors().into_iter().enumerate() {
        if c == qrcode::Color::Dark {
            let at = r.min + Vec2::new((i % n) as f32 + 4.0, (i / n) as f32 + 4.0) * m;
            p.rect_filled(Rect::from_min_size(at, Vec2::splat(m + 0.3)), 0.0, Color32::BLACK);
        }
    }
}

fn remote_help_panel(ui: &mut Ui, slot: &mut Slot) {
    widgets::panel(ui, tr("À savoir"), "CFG-09", |ui| {
        for t in [
            tr("Windows demande une autorisation la première fois : choisissez « Réseaux privés » seulement."),
            tr("L'app doit rester ouverte sur le PC. Elle peut être réduite."),
            tr("Chaque PC a son adresse et son code : deux joueurs sur le même Wi-Fi ne se mélangent pas."),
            tr("La liaison n'est pas chiffrée : à utiliser chez vous, pas sur un Wi-Fi public, et seulement avec vos propres appareils."),
            tr("Les actions dangereuses (autodestruction, éjection…) demandent un appui d'une seconde, ici comme sur les autres écrans."),
        ] {
            ui.horizontal_top(|ui| {
                ui.label(RichText::new("›").font(theme::font_bold(17.0)).color(theme::accent()));
                ui.add(egui::Label::new(RichText::new(t).color(theme::text())).wrap());
            });
            ui.add_space(4.0);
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
                        .color(if *value { theme::text_bright() } else { theme::text() })
                        .extra_letter_spacing(0.8),
                );
                ui.label(RichText::new(desc).font(theme::font_body(14.0)).color(theme::muted()));
            });
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.label(
                    RichText::new(if *value { tr("ACTIF") } else { tr("INACTIF") })
                        .font(theme::font_mono(12.5))
                        .color(if *value { theme::primary() } else { alpha(theme::muted(), 0.7) }),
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
            Shape::rect_filled(rect, 0.0, if *value { alpha(theme::primary(), 0.05) } else { Color32::TRANSPARENT }),
            Shape::line_segment([rect.left_bottom(), rect.right_bottom()], Stroke::new(1.0, alpha(theme::line(), 0.8))),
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
    let color = theme::primary();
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
        let c = if f > 0.0 { alpha(color, 0.35 + 0.65 * f) } else { theme::off() };
        p.add(Shape::convex_polygon(pts, c, Stroke::NONE));
    }
    // Knob.
    let kx = track.left() + ratio * track.width();
    let hovered = resp.hovered() || resp.dragged();
    let k = Rect::from_center_size(Pos2::new(kx, track.center().y), Vec2::new(10.0, track.height() + 6.0));
    p.rect_filled(k.expand(3.0), 0.0, alpha(color, if hovered { 0.3 } else { 0.15 }));
    p.add(Shape::convex_polygon(widgets::chamfer(k, 3.0), theme::text_bright(), Stroke::new(1.0, color)));
    // Ticks.
    for &(v, lbl) in ticks {
        let x = track.left() + (v - min) as f32 / (max - min) as f32 * track.width();
        p.line_segment([Pos2::new(x, track.bottom() + 1.0), Pos2::new(x, track.bottom() + 5.0)], Stroke::new(1.0, theme::line_bright()));
        let align = if v == min {
            Align2::LEFT_TOP
        } else if v == max {
            Align2::RIGHT_TOP
        } else {
            Align2::CENTER_TOP
        };
        p.text(Pos2::new(x, track.bottom() + 5.0), align, lbl, theme::font_mono(11.5), theme::muted());
    }
    if hovered {
        ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeHorizontal);
    }
    resp
}

// ============================================================ help & about

fn report_panel(ui: &mut Ui, st: &mut ReportUi, slot: &mut Slot) {
    widgets::panel(ui, tr("Signaler un problème"), "SYS-02", |ui| {
        let line = |ui: &mut Ui, t: &str, c| {
            ui.label(RichText::new(t).color(c));
        };
        if st.crash {
            line(ui, tr("L'app a rencontré une erreur interne. Un rapport aiderait à la corriger."), theme::warn());
            ui.add_space(4.0);
        }
        line(
            ui,
            tr("Prépare un fichier texte à donner à la personne qui vous aide. L'app n'envoie rien : relisez-le, puis transmettez-le vous-même."),
            theme::text(),
        );
        ui.add_space(4.0);
        line(
            ui,
            tr("Retirés du fichier : phrase secrète, code des écrans, nom du joueur, nom d'utilisateur de l'ordinateur et adresses réseau."),
            theme::muted(),
        );
        ui.add_space(8.0);
        field_label(ui, tr("Que faisiez-vous ? (facultatif)"));
        hud_field(ui, |ui| {
            ui.add(
                egui::TextEdit::multiline(&mut st.note)
                    .frame(egui::Frame::NONE)
                    .margin(Margin::symmetric(4, 4))
                    .desired_rows(3)
                    .char_limit(2000)
                    .font(theme::font_body(16.0))
                    .text_color(theme::text_bright())
                    .desired_width(ui.available_width()),
            )
        });
        ui.add_space(8.0);
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = Vec2::new(10.0, 8.0);
            if widgets::hud_button(ui, tr("Préparer le rapport"), theme::good()).clicked() {
                st.request = Some(ReportRequest::Prepare);
            }
            if st.crash && widgets::hud_button(ui, tr("Ignorer l'erreur"), theme::muted()).clicked() {
                st.request = Some(ReportRequest::ForgetCrash);
            }
        });
        match &st.saved {
            Some(Ok(path)) => {
                ui.add_space(6.0);
                field_label(ui, tr("Fichier enregistré"));
                ui.label(RichText::new(path.display().to_string()).font(theme::font_mono(13.5)).color(theme::good()));
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 10.0;
                    if widgets::hud_button(ui, tr("Ouvrir le dossier"), theme::primary()).clicked() {
                        crate::diag::show_in_folder(path);
                    }
                    if let (true, Some(t)) = (widgets::hud_button(ui, tr("Copier le texte"), theme::primary()).clicked(), &st.text) {
                        ui.ctx().copy_text(t.clone());
                    }
                });
            }
            Some(Err(e)) => line(ui, &trf!("Échec de l'enregistrement : {e}", "Save failed: {e}"), theme::bad()),
            None => {}
        }
        slot.fill(ui);
    });
}

fn report_text_panel(ui: &mut Ui, st: &ReportUi, slot: &mut Slot) {
    widgets::panel(ui, tr("Contenu du rapport"), "SYS-03", |ui| {
        let Some(text) = &st.text else {
            widgets::placeholder(ui, tr("Le contenu s'affichera ici avant l'envoi."));
            slot.fill(ui);
            return;
        };
        let body = |ui: &mut Ui, h: f32| {
            egui::ScrollArea::both().id_salt("report_text").max_height(h).min_scrolled_height(h).auto_shrink([false, false]).show(ui, |ui| {
                let label = RichText::new(text).font(theme::font_mono(13.0)).color(theme::text());
                ui.add(egui::Label::new(label).extend().selectable(true));
            });
        };
        if slot.fixed() {
            slot.fill_with(ui, 140.0, body);
        } else {
            body(ui, 480.0);
        }
    });
}

fn help_panel(ui: &mut Ui, open_setup: &mut bool, slot: &mut Slot) {
    widgets::panel_tinted(ui, tr("Activer la télémétrie dans le jeu"), "AIDE-01", theme::accent(), |ui| {
        if widgets::hud_button(ui, tr("Ouvrir l'assistant de connexion"), theme::good()).clicked() {
            *open_setup = true;
        }
        ui.add_space(6.0);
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

pub(crate) fn help_steps(ui: &mut Ui) {
    ui.horizontal_wrapped(|ui| {
        widgets::badge(ui, tr("Version requise"), theme::warn());
        ui.label(RichText::new(tr("Star Citizen 5.0.205 ou plus récente")).color(theme::warn()));
    });
    ui.add_space(6.0);
    widgets::section(ui, tr("Dans le jeu · Options > Comms, FOIP, VR & Head Tracking"));
    let steps: [(&str, &str, Option<&str>); 5] = [
        ("Local Services Access", "Local Only", None),
        ("Game Telemetry", tr("Oui"), None),
        ("Game Telemetry Actions", tr("Oui"), Some(tr("facultatif · page Actions"))),
        ("Game Telemetry Debug Info", tr("Oui"), Some(tr("facultatif · page Performances"))),
        ("Game Telemetry Passphrase", tr("copier"), Some(tr("puis la coller dans « Phrase secrète »"))),
    ];
    for (i, (k, v, note)) in steps.iter().enumerate() {
        step_row(ui, i + 1, k, v, *note, i + 1 == steps.len());
    }
}

fn help_cfg(ui: &mut Ui) {
    widgets::section(ui, tr("Ou via user.cfg"));
    terminal_block(ui);
    ui.add_space(6.0);
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = 4.0;
        ui.label(RichText::new(tr("Le serveur de télémétrie écoute uniquement en local sur")).color(theme::muted()));
        ui.label(RichText::new("127.0.0.1:2942").font(theme::font_mono(14.0)).color(theme::primary()));
        ui.label(
            RichText::new(
                tr("· si vous générez une nouvelle phrase secrète, mettez-la à jour ici puis cliquez sur « Connecter »."),
            )
            .color(theme::muted()),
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
            Stroke::new(1.0, alpha(theme::accent(), 0.4)),
        );
    }
    let pts = widgets::chamfer(sock, 8.0);
    p.add(Shape::convex_polygon(pts.clone(), alpha(theme::accent(), 0.10), Stroke::NONE));
    p.add(Shape::closed_line(pts, Stroke::new(1.2, theme::accent())));
    p.text(sock.center(), Align2::CENTER_CENTER, n.to_string(), theme::font_display(18.0), theme::accent());

    let x = sock.right() + 14.0;
    let y = rect.center().y;
    let k = p.text(
        Pos2::new(x, if note.is_some() { y - 8.0 } else { y }),
        Align2::LEFT_CENTER,
        key.to_uppercase(),
        theme::font_bold(15.0),
        theme::text_bright(),
    );
    let eq = p.text(Pos2::new(k.right() + 8.0, k.center().y), Align2::LEFT_CENTER, "=", theme::font_mono(14.0), theme::muted());
    // Value as a small filled tag.
    let g = p.layout_no_wrap(value.to_uppercase(), theme::font_bold(13.0), theme::bg_deep());
    let tag = Rect::from_min_size(Pos2::new(eq.right() + 8.0, k.center().y - 9.0), Vec2::new(g.size().x + 16.0, 18.0));
    p.add(Shape::convex_polygon(widgets::chamfer(tag, 5.0), theme::primary(), Stroke::NONE));
    p.galley(tag.center() - g.size() / 2.0, g, theme::bg_deep());
    if let Some(note) = note {
        p.text(Pos2::new(x, y + 10.0), Align2::LEFT_CENTER, note, theme::font_body(14.0), theme::muted());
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
            for c in [theme::bad(), theme::warn(), theme::good()] {
                let (r, _) = ui.allocate_exact_size(Vec2::new(10.0, 10.0), Sense::hover());
                ui.painter().circle_filled(r.center(), 3.5, alpha(c, 0.8));
            }
            ui.add_space(6.0);
            ui.label(RichText::new("StarCitizen/LIVE/user.cfg").font(theme::font_mono(12.5)).color(theme::muted()));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if widgets::hud_button(ui, tr("Copier"), theme::primary()).on_hover_text(tr("Copier dans le presse-papiers")).clicked() {
                    let text: String = user_cfg().map(|(k, v)| format!("{k} = {v}\n")).collect();
                    ui.ctx().copy_text(text);
                }
            });
        });
        ui.add_space(6.0);
        ui.spacing_mut().item_spacing.y = 3.0;
        for (i, (k, v)) in user_cfg().enumerate() {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 0.0;
                ui.add_sized(
                    [34.0, 18.0],
                    egui::Label::new(RichText::new(format!("{:>2}", i + 1)).font(theme::font_mono(13.0)).color(alpha(theme::muted(), 0.55))),
                );
                ui.add_space(10.0);
                ui.label(RichText::new(k).font(theme::font_mono(14.0)).color(theme::primary()));
                ui.label(RichText::new(" = ").font(theme::font_mono(14.0)).color(theme::muted()));
                let vc = if v.starts_with('<') { theme::accent() } else { theme::text_bright() };
                ui.label(RichText::new(v).font(theme::font_mono(14.0)).color(vc));
            });
        }
        // Blinking prompt line.
        ui.horizontal(|ui| {
            ui.add_space(44.0);
            ui.label(RichText::new(">").font(theme::font_mono(14.0)).color(theme::primary()));
            let t = ui.input(|i| i.time);
            ui.ctx().request_repaint_after(std::time::Duration::from_millis(100));
            let (r, _) = ui.allocate_exact_size(Vec2::new(9.0, 15.0), Sense::hover());
            if theme::pulse(t, 1.0) > 0.5 {
                ui.painter().rect_filled(r, 0.0, alpha(theme::primary(), 0.8));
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
            Shape::convex_polygon(pts.clone(), theme::dark(1, 4, 8, 245), Stroke::NONE),
            Shape::rect_filled(bar.shrink2(Vec2::new(10.0, 0.0)), 0.0, alpha(theme::primary(), 0.06)),
            Shape::rect_filled(gutter.shrink2(Vec2::new(0.0, 4.0)), 0.0, alpha(theme::primary(), 0.03)),
            Shape::line_segment([bar.left_bottom(), bar.right_bottom()], Stroke::new(1.0, theme::line())),
            Shape::closed_line(pts.clone(), Stroke::new(1.0, theme::line_bright())),
            Shape::line_segment([pts[5], pts[0]], Stroke::new(2.0, theme::primary())),
            Shape::line_segment([pts[2], pts[3]], Stroke::new(2.0, theme::primary())),
        ]),
    );
}

/// Denser two-column "À propos" body for the wide layout (same information).
fn about_compact(ui: &mut Ui) {
    ui.columns(2, |c| {
        let ui = &mut c[0];
        ui.horizontal(|ui| {
            ui.label(RichText::new("SC TELEMETRY HUB").font(theme::font_display(16.0)).color(theme::text_bright()).extra_letter_spacing(1.5));
            widgets::badge(ui, &format!("v{}", env!("CARGO_PKG_VERSION")), theme::primary());
        });
        ui.label(RichText::new(tr("Compagnon de bord pour Star Citizen alimenté par l'API officielle Game Telemetry.")).color(theme::muted()));
        ui.add_space(4.0);
        let path = AppConfig::path().map(|p| p.display().to_string()).unwrap_or_else(|| "—".into());
        ui.label(RichText::new(tr("FICHIER DE CONFIG")).font(theme::font_bold(12.0)).color(theme::muted()).extra_letter_spacing(1.0));
        ui.label(RichText::new(path).font(theme::font_mono(12.5)).color(theme::text()));
        ui.add_space(4.0);
        ui.label(
            RichText::new(tr("Application non officielle, non affiliée à Cloud Imperium Games. Star Citizen® est une marque de Cloud Imperium Rights LLC."))
                .font(theme::font_body(13.0))
                .color(alpha(theme::muted(), 0.8)),
        );
        widgets::kv_grid(&mut c[1], "about_grid_wide", |ui| {
            widgets::kv(ui, "Version", widgets::mono(env!("CARGO_PKG_VERSION")));
            widgets::kv(ui, "API", widgets::mono("sc.game.telemetry.v1 · gRPC"));
            widgets::kv(ui, tr("Endpoint par défaut"), widgets::mono(sc_proto::DEFAULT_ENDPOINT));
            widgets::kv(ui, "Interface", RichText::new("Rust · egui").color(theme::text()));
            widgets::kv(ui, tr("Polices"), RichText::new("Orbitron · Rajdhani · Share Tech Mono (SIL OFL)").color(theme::text()));
            widgets::kv(ui, tr("Liens"), RichText::new("robertsspaceindustries.com").font(theme::font_mono(13.5)).color(theme::primary()));
        });
    });
}

fn about_panel(ui: &mut Ui, slot: &mut Slot) {
    if widgets::is_wide(ui) {
        widgets::panel(ui, tr("À propos"), "SYS-INFO", |ui| {
            about_compact(ui);
            slot.fill(ui);
        });
        return;
    }
    widgets::panel(ui, tr("À propos"), "SYS-INFO", |ui| {
        ui.horizontal(|ui| {
            ui.label(RichText::new("SC TELEMETRY HUB").font(theme::font_display(16.0)).color(theme::text_bright()).extra_letter_spacing(1.5));
            widgets::badge(ui, &format!("v{}", env!("CARGO_PKG_VERSION")), theme::primary());
        });
        ui.label(RichText::new(tr("Compagnon de bord pour Star Citizen alimenté par l'API officielle Game Telemetry.")).color(theme::muted()));
        ui.add_space(6.0);
        widgets::kv_grid(ui, "about_grid", |ui| {
            widgets::kv(ui, "Version", widgets::mono(env!("CARGO_PKG_VERSION")));
            widgets::kv(ui, "API", widgets::mono("sc.game.telemetry.v1 · gRPC"));
            widgets::kv(ui, tr("Endpoint par défaut"), widgets::mono(sc_proto::DEFAULT_ENDPOINT));
            let path = AppConfig::path().map(|p| p.display().to_string()).unwrap_or_else(|| "—".into());
            widgets::kv(ui, tr("Fichier de config"), RichText::new(path).font(theme::font_mono(12.5)).color(theme::text()));
            widgets::kv(ui, "Interface", RichText::new("Rust · egui").color(theme::text()));
            widgets::kv(ui, tr("Polices"), RichText::new("Orbitron · Rajdhani · Share Tech Mono (SIL OFL)").color(theme::text()));
            widgets::kv(ui, tr("Liens"), RichText::new("robertsspaceindustries.com").font(theme::font_mono(13.5)).color(theme::primary()));
        });
        ui.add_space(6.0);
        ui.label(
            RichText::new(tr("Application non officielle, non affiliée à Cloud Imperium Games. Star Citizen® est une marque de Cloud Imperium Rights LLC."))
                .font(theme::font_body(13.5))
                .color(alpha(theme::muted(), 0.8)),
        );
        slot.fill(ui);
    });
}
