//! First launch assistant: what works, what blocks, and what to do about it.

use egui::{Align2, Margin, Pos2, RichText, Sense, Stroke, Ui, Vec2};
use sc_client::ConnectionStatus;
use sc_core::i18n::{tr, Lang};
use sc_core::AppConfig;

use super::dashboard::{wide_fit_height, wide_row, Slot};
use super::journal::touch_button;
use super::settings::{field_label, help_steps, hud_field};
use crate::setup::{Blocker, Probe};
use crate::theme::{self, alpha};
use crate::widgets;

#[derive(Default)]
pub struct SetupUi {
    pub open: bool,
    show_passphrase: bool,
    /// Center of the button that saves the passphrase (tests).
    pub button: Option<Pos2>,
}

pub struct Info<'a> {
    pub blocker: Option<Blocker>,
    pub probe: Option<Probe>,
    pub status: &'a ConnectionStatus,
    /// Frames per second received.
    pub hz: f64,
    /// The optional performance data arrives.
    pub debug: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Request {
    /// Save the address and the passphrase, then connect.
    Connect,
    Close,
    Report,
}

#[derive(Clone, Copy, PartialEq)]
enum Mark {
    Ok,
    Blocked,
    /// Depends on a step above.
    Later,
    Unknown,
}

pub fn show(ui: &mut Ui, cfg: &mut AppConfig, st: &mut SetupUi, info: &Info) -> Option<Request> {
    let mut req = None;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 8.0;
        for (lang, label) in [(Lang::Fr, "Français"), (Lang::En, "English")] {
            let c = if cfg.language == lang { theme::primary() } else { theme::muted() };
            if touch_button(ui, label, c, Vec2::new(120.0, 38.0)).clicked() {
                cfg.language = lang;
            }
        }
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let (label, c) = if info.blocker.is_none() { (tr("Terminer"), theme::good()) } else { (tr("Plus tard"), theme::muted()) };
            if touch_button(ui, label, c, Vec2::new(130.0, 38.0)).clicked() {
                req = Some(Request::Close);
            }
            if info.blocker.is_some() && touch_button(ui, tr("Signaler un problème"), theme::accent(), Vec2::new(0.0, 38.0)).clicked() {
                req = Some(Request::Report);
            }
        });
    });
    ui.add_space(10.0);
    if widgets::is_wide(ui) {
        let h = wide_fit_height(ui);
        wide_row(ui, &[1.0, 1.4], h, |ui, i, slot| match i {
            0 => checks_panel(ui, info, slot),
            _ => fix_panel(ui, cfg, st, info, &mut req, slot),
        });
    } else {
        widgets::responsive_columns(ui, 2, 480.0, |ui, i| match i {
            0 => checks_panel(ui, info, &mut Slot::loose(ui)),
            _ => fix_panel(ui, cfg, st, info, &mut req, &mut Slot::loose(ui)),
        });
    }
    req
}

fn checks_panel(ui: &mut Ui, info: &Info, slot: &mut Slot) {
    use Blocker as B;
    let b = info.blocker.as_ref();
    let done = b.is_none();
    let port = done || info.probe.is_some_and(|p| p.port);
    let refused = matches!(b, Some(B::PassphraseMissing | B::PassphraseRefused | B::TooManyTries));
    let accepted = done || *info.status == ConnectionStatus::Connected;
    let waiting = b == Some(&B::Waiting) && info.probe.is_none();
    let game = match info.probe.and_then(|p| p.game) {
        _ if done => Mark::Ok,
        Some(true) => Mark::Ok,
        Some(false) if port => Mark::Unknown,
        Some(false) => Mark::Blocked,
        None => Mark::Unknown,
    };
    let service = if port {
        Mark::Ok
    } else if waiting || game == Mark::Blocked {
        Mark::Later
    } else {
        Mark::Blocked
    };
    let pass = if accepted {
        Mark::Ok
    } else if refused {
        Mark::Blocked
    } else {
        Mark::Later
    };
    let data = if done {
        Mark::Ok
    } else if matches!(b, Some(B::Other(_) | B::NotConnected)) {
        Mark::Blocked
    } else {
        Mark::Later
    };
    widgets::panel(ui, tr("Vérifications"), "SET-01", |ui| {
        row(ui, game, tr("Star Citizen est lancé"), if game == Mark::Unknown { tr("Non vérifiable ici") } else { "" });
        row(ui, service, tr("La télémétrie du jeu répond"), "127.0.0.1:2942");
        row(ui, pass, tr("La phrase secrète est acceptée"), "");
        let hz = format!("{:.0} Hz", info.hz);
        row(ui, data, tr("Les données arrivent"), if done { &hz } else { "" });
        ui.add_space(6.0);
        widgets::section(ui, tr("Facultatif"));
        let (mark, note) = if info.debug { (Mark::Ok, "") } else { (Mark::Later, "Game Telemetry Debug Info") };
        row(ui, mark, tr("Images par seconde et réseau"), note);
        ui.label(
            RichText::new(tr("Pour les touches d'action, activez aussi « Game Telemetry Actions » dans le jeu."))
                .font(theme::font_body(14.0))
                .color(theme::muted()),
        );
        slot.fill(ui);
    });
}

fn row(ui: &mut Ui, mark: Mark, label: &str, note: &str) {
    let (r, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 42.0), Sense::hover());
    let p = ui.painter();
    let c = match mark {
        Mark::Ok => theme::good(),
        Mark::Blocked => theme::bad(),
        Mark::Later | Mark::Unknown => theme::muted(),
    };
    let at = Pos2::new(r.left() + 15.0, r.center().y);
    p.circle_stroke(at, 11.0, Stroke::new(1.3, alpha(c, 0.7)));
    let line = |a: [f32; 2], b: [f32; 2]| {
        p.line_segment([at + Vec2::from(a), at + Vec2::from(b)], Stroke::new(2.2, c));
    };
    match mark {
        Mark::Ok => {
            line([-5.0, 0.0], [-1.5, 4.0]);
            line([-1.5, 4.0], [5.5, -4.0]);
        }
        Mark::Blocked => {
            line([-4.0, -4.0], [4.0, 4.0]);
            line([-4.0, 4.0], [4.0, -4.0]);
        }
        Mark::Later => line([-4.0, 0.0], [4.0, 0.0]),
        Mark::Unknown => {
            p.text(at, Align2::CENTER_CENTER, "?", theme::font_bold(15.0), c);
        }
    }
    let ink = if matches!(mark, Mark::Later | Mark::Unknown) { theme::text() } else { theme::text_bright() };
    let (dy, x) = (if note.is_empty() { 0.0 } else { -8.0 }, r.left() + 38.0);
    p.text(Pos2::new(x, r.center().y + dy), Align2::LEFT_CENTER, label, theme::font_bold(17.0), ink);
    if !note.is_empty() {
        p.text(Pos2::new(x, r.center().y + 11.0), Align2::LEFT_CENTER, note, theme::font_mono(13.0), theme::muted());
    }
}

/// Title and instructions for a blocker.
fn advice(b: Option<&Blocker>) -> (&'static str, String) {
    use Blocker as B;
    let own = |t: &'static str| t.to_string();
    match b {
        None => (tr("Tout fonctionne"), own(tr("Les données du jeu arrivent. Vous pouvez fermer cet assistant."))),
        Some(B::Waiting) => (tr("Vérification en cours…"), own(tr("Patientez quelques secondes."))),
        Some(B::Address) => (tr("L'adresse n'est pas celle du jeu"), own(tr("Remettez l'adresse d'origine avec le bouton ci-dessous."))),
        Some(B::GameClosed) => (tr("Star Citizen n'est pas lancé"), own(tr("Lancez le jeu et attendez le menu principal. Cet écran se met à jour tout seul."))),
        Some(B::ServiceClosed) => (
            tr("La télémétrie est désactivée dans le jeu"),
            own(tr("Le jeu est lancé mais sa télémétrie ne répond pas. Vérifiez ces options, puis relancez le jeu si rien ne change :")),
        ),
        Some(B::NothingAnswers) => (
            tr("Le jeu ne répond pas"),
            own(tr("Star Citizen doit être lancé sur ce même ordinateur, avec ces options activées :")),
        ),
        Some(B::PassphraseMissing) => (
            tr("Il manque la phrase secrète"),
            own(tr("Dans le jeu : Options > Comms, FOIP, VR & Head Tracking > Game Telemetry Passphrase. Copiez-la, puis collez-la ici.")),
        ),
        Some(B::PassphraseRefused) => (
            tr("Le jeu refuse la phrase secrète"),
            own(tr("Elle change à chaque fois que vous en générez une nouvelle. Recopiez celle affichée dans le jeu, sans espace.")),
        ),
        Some(B::TooManyTries) => (tr("Trop d'essais"), own(tr("Le jeu bloque les essais un instant. Vérifiez la phrase secrète, l'app réessaie seule."))),
        Some(B::NotConnected) => (tr("La liaison est arrêtée"), own(tr("Tout est prêt, il reste à se connecter."))),
        Some(B::Other(e)) => (
            tr("Le jeu répond, mais les données n'arrivent pas"),
            format!("{}\n{e}", tr("Attendez la fin du chargement. Si cela dure, relancez le jeu, puis utilisez « Signaler un problème ».")),
        ),
    }
}

fn fix_panel(ui: &mut Ui, cfg: &mut AppConfig, st: &mut SetupUi, info: &Info, req: &mut Option<Request>, slot: &mut Slot) {
    use Blocker as B;
    let b = info.blocker.as_ref();
    let tint = match b {
        None => theme::good(),
        Some(B::Waiting) => theme::primary(),
        Some(_) => theme::accent(),
    };
    let (title, text) = advice(b);
    widgets::panel_tinted(ui, tr("À faire"), "SET-02", tint, |ui| {
        ui.label(RichText::new(title).font(theme::font_bold(24.0)).color(tint));
        ui.label(RichText::new(text).font(theme::font_body(17.0)).color(theme::text()));
        ui.add_space(8.0);
        match b {
            Some(B::Address) => {
                if widgets::hud_button(ui, tr("Remettre l'adresse du jeu"), theme::good()).clicked() {
                    cfg.endpoint = sc_proto::DEFAULT_ENDPOINT.to_string();
                    *req = Some(Request::Connect);
                }
            }
            Some(B::ServiceClosed | B::NothingAnswers) => help_steps(ui),
            Some(B::PassphraseMissing | B::PassphraseRefused | B::TooManyTries) => {
                field_label(ui, tr("Phrase secrète"));
                let resp = hud_field(ui, |ui| {
                    ui.add(
                        egui::TextEdit::singleline(&mut cfg.passphrase)
                            .password(!st.show_passphrase)
                            .frame(egui::Frame::NONE)
                            .margin(Margin::symmetric(4, 7))
                            .font(theme::font_mono(16.0))
                            .text_color(theme::accent())
                            .hint_text("Game Telemetry Passphrase")
                            .desired_width(ui.available_width()),
                    )
                });
                let enter = resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 10.0;
                    let ready = !cfg.passphrase.trim().is_empty();
                    let c = if ready { theme::good() } else { theme::muted() };
                    let save = widgets::hud_button(ui, tr("Enregistrer et connecter"), c);
                    st.button = Some(save.rect.center());
                    if (save.clicked() || enter) && ready {
                        *req = Some(Request::Connect);
                    }
                    let label = if st.show_passphrase { tr("Masquer") } else { tr("Afficher") };
                    if widgets::hud_button(ui, label, theme::muted()).clicked() {
                        st.show_passphrase = !st.show_passphrase;
                    }
                });
            }
            Some(B::NotConnected) if widgets::hud_button(ui, tr("Connecter"), theme::good()).clicked() => {
                *req = Some(Request::Connect);
            }
            _ => {}
        }
        slot.fill(ui);
    });
}
