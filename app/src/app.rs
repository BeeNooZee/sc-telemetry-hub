//! Main application: connection management, event draining and layout.

use std::sync::mpsc::Receiver;
use std::sync::Arc;
use std::time::{Duration, Instant};

use egui::{RichText, Ui};
use sc_client::{ClientConfig, ClientEvent, ConnectionStatus, TelemetryHandle};
use sc_core::{AppConfig, EventKind, TelemetryState};

use crate::pages::{self, Page};
use crate::{data, fmt, theme, widgets};

/// Max events drained per UI frame (keeps the UI responsive after a stall).
const MAX_EVENTS_PER_FRAME: usize = 2_000;

/// Requests the settings page can make to the app.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConnectionRequest {
    Connect,
    Disconnect,
}

const DEMO_PASSPHRASE: &str = "demo";

/// Starts the sc-mock gRPC server on a free local port, for the whole app lifetime.
/// Returns its endpoint, or None if the port could not be bound.
fn start_demo_server(rt: &tokio::runtime::Runtime) -> Option<String> {
    let listener = match std::net::TcpListener::bind("127.0.0.1:0") {
        Ok(l) => l,
        Err(e) => {
            tracing::error!("demo: cannot bind a local port: {e}");
            return None;
        }
    };
    let addr = listener.local_addr().ok()?;
    listener.set_nonblocking(true).ok()?;
    let opts = sc_mock::ServeOptions {
        addr,
        passphrase: DEMO_PASSPHRASE.to_string(),
        ..Default::default()
    };
    rt.spawn(async move {
        let listener = match tokio::net::TcpListener::from_std(listener) {
            Ok(l) => l,
            Err(e) => {
                tracing::error!("demo: {e}");
                return;
            }
        };
        if let Err(e) = sc_mock::serve_with_listener(opts, listener, std::future::pending()).await {
            tracing::error!("demo server stopped: {e:#}");
        }
    });
    tracing::info!("demo mode: simulated game telemetry on {addr}");
    Some(format!("http://{addr}"))
}

pub struct App {
    rt: tokio::runtime::Runtime,
    ctx: egui::Context,
    pub config: AppConfig,
    handle: Option<TelemetryHandle>,
    rx: Option<Receiver<ClientEvent>>,
    pub status: ConnectionStatus,
    pub state: TelemetryState,
    page: Page,
    /// `--demo`: an in-process sc-mock server stands in for the game.
    demo: bool,
    /// Endpoint of the in-process demo server (overrides the saved config, never persisted).
    demo_endpoint: Option<String>,
    /// JSONL session log (data_dir/sessions/<date>.jsonl); disabled in demo mode.
    logger: Option<sc_core::SessionLogger>,
    applied_on_top: Option<bool>,
    journal: pages::journal::JournalUi,
    actions: pages::actions::ActionsUi,
    session: pages::session::SessionUi,
    settings: pages::settings::SettingsUi,
}

impl App {
    pub fn new(cc: &eframe::CreationContext<'_>, rt: tokio::runtime::Runtime, demo: bool) -> Self {
        let config = AppConfig::load();
        let demo_endpoint = if demo { start_demo_server(&rt) } else { None };
        let state = TelemetryState::new(config.history_seconds);
        let mut app = Self {
            rt,
            ctx: cc.egui_ctx.clone(),
            config,
            handle: None,
            rx: None,
            status: ConnectionStatus::Disconnected,
            state,
            page: Page::Dashboard,
            demo,
            logger: if demo { None } else { sc_core::SessionLogger::new_default() },
            demo_endpoint,
            applied_on_top: None,
            journal: Default::default(),
            actions: Default::default(),
            session: Default::default(),
            settings: Default::default(),
        };
        if app.config.auto_connect || app.demo_endpoint.is_some() {
            app.connect();
        }
        app
    }

    pub fn client_config(&self) -> ClientConfig {
        if let Some(endpoint) = &self.demo_endpoint {
            return ClientConfig { endpoint: endpoint.clone(), passphrase: DEMO_PASSPHRASE.to_string() };
        }
        ClientConfig {
            endpoint: self.config.endpoint.trim().to_string(),
            passphrase: self.config.passphrase.trim().to_string(),
        }
    }

    fn connect(&mut self) {
        let cfg = self.client_config();
        if let Some(h) = &self.handle {
            h.update_config(cfg);
            return;
        }
        let ctx = self.ctx.clone();
        let on_event: Arc<dyn Fn() + Send + Sync> = Arc::new(move || ctx.request_repaint());
        let (handle, rx) = TelemetryHandle::spawn(self.rt.handle(), cfg, on_event);
        self.handle = Some(handle);
        self.rx = Some(rx);
        self.set_status(ConnectionStatus::Connecting);
    }

    fn disconnect(&mut self) {
        if let Some(h) = self.handle.take() {
            h.shutdown();
        }
        self.rx = None;
        self.set_status(ConnectionStatus::Disconnected);
    }

    fn set_status(&mut self, status: ConnectionStatus) {
        if status != self.status {
            let (text, _, hint) = fmt::connection_status(&status);
            let msg = if hint.is_empty() {
                format!("Connexion : {text}")
            } else {
                format!("Connexion : {text} — {hint}")
            };
            self.state.push_event(EventKind::System, msg);
            self.status = status;
        }
    }

    fn drain_events(&mut self) {
        let Some(rx) = &self.rx else { return };
        let mut statuses = Vec::new();
        let mut frames = Vec::new();
        for ev in rx.try_iter().take(MAX_EVENTS_PER_FRAME) {
            match ev {
                ClientEvent::Status(s) => statuses.push(s),
                ClientEvent::Frame(f) => frames.push(f),
            }
        }
        for s in statuses {
            self.set_status(s);
        }
        let now = Instant::now();
        for f in frames {
            self.state.ingest(*f, now);
        }
        // Always drain so the pending buffer stays small; persist only if enabled.
        let new_events = self.state.drain_new_events();
        if self.config.session_log_enabled && !new_events.is_empty() {
            if let Some(logger) = &self.logger {
                if let Err(e) = logger.append_all(&new_events) {
                    tracing::warn!("session log: {e:#}");
                }
            }
        }
    }

    fn apply_window_level(&mut self, ctx: &egui::Context) {
        if self.applied_on_top != Some(self.config.always_on_top) {
            let level = if self.config.always_on_top {
                egui::WindowLevel::AlwaysOnTop
            } else {
                egui::WindowLevel::Normal
            };
            ctx.send_viewport_cmd(egui::ViewportCommand::WindowLevel(level));
            self.applied_on_top = Some(self.config.always_on_top);
        }
    }

    fn top_bar(&self, ui: &mut Ui, now: Instant) {
        let s = &self.state;
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new("SC TELEMETRY HUB").color(theme::ACCENT).strong().size(15.0));
            if self.demo {
                widgets::badge(ui, "DÉMO", theme::INFO);
            }
            ui.separator();
            let (text, color, hint) = fmt::connection_status(&self.status);
            widgets::pill(ui, text, color).on_hover_text(&hint);
            if !hint.is_empty() {
                ui.add(egui::Label::new(RichText::new(&hint).color(theme::MUTED).size(11.5)).truncate())
                    .on_hover_text(&hint);
            }
            if self.status == ConnectionStatus::Connected && s.is_stale(now) {
                widgets::badge(ui, "Flux figé", theme::WARN);
            }
        });
        ui.horizontal_wrapped(|ui| {
            let sep = |ui: &mut Ui| {
                ui.label(RichText::new("│").color(theme::CARD_STROKE));
            };
            let field = |ui: &mut Ui, k: &str, v: String, c: egui::Color32| {
                ui.label(RichText::new(k).color(theme::MUTED).size(11.5));
                ui.label(RichText::new(v).color(c).strong());
            };
            let game = data::game(s);
            let state_txt = game
                .map(|g| {
                    let mut t = fmt::label_game_state(g.state).to_string();
                    if g.menu_open {
                        t.push_str(" (pause)");
                    }
                    t
                })
                .unwrap_or_else(|| "—".into());
            field(ui, "Jeu", state_txt, egui::Color32::WHITE);
            sep(ui);
            let astate = data::actor_state(s);
            let name = astate
                .map(|a| a.player_name.as_str())
                .filter(|n| !n.is_empty())
                .unwrap_or("—");
            field(ui, "Joueur", name.to_string(), theme::ACCENT);
            sep(ui);
            let shard = data::debug(s)
                .and_then(|d| d.shard_name.clone().or_else(|| d.shard_id.clone()))
                .unwrap_or_else(|| "—".into());
            field(ui, "Shard", shard, egui::Color32::WHITE);
            sep(ui);
            let hz_color = if s.rate.hz >= 15.0 {
                theme::GOOD
            } else if s.rate.hz > 0.0 {
                theme::WARN
            } else {
                theme::MUTED
            };
            field(ui, "Flux", format!("{:.1} Hz", s.rate.hz), hz_color);
            sep(ui);
            let uec = astate
                .map(|a| fmt::fmt_uec(a.uec_balance))
                .unwrap_or_else(|| "—".into());
            field(ui, "Solde", uec, theme::ACCENT);
            sep(ui);
            let (cs, cc) = match astate.map(|a| a.crime_stat) {
                Some(0) => ("0".to_string(), theme::GOOD),
                Some(n) => (n.to_string(), theme::BAD),
                None => ("—".to_string(), theme::MUTED),
            };
            field(ui, "CrimeStat", cs, cc);
        });
    }

    fn side_nav(&mut self, ui: &mut Ui) {
        ui.add_space(8.0);
        for p in Page::ALL {
            let selected = self.page == p;
            let text = RichText::new(p.label()).size(14.5);
            let text = if selected { text.color(theme::ACCENT).strong() } else { text };
            let resp = ui.add_sized(
                [ui.available_width(), 30.0],
                egui::SelectableLabel::new(selected, text),
            );
            if resp.clicked() {
                self.page = p;
            }
        }
        ui.with_layout(egui::Layout::bottom_up(egui::Align::LEFT), |ui| {
            ui.add_space(6.0);
            ui.label(
                RichText::new(format!("v{}", env!("CARGO_PKG_VERSION")))
                    .color(theme::MUTED)
                    .size(11.0),
            );
            ui.label(
                RichText::new(format!(
                    "Trames : {} · perdues : {}",
                    self.state.rate.total, self.state.rate.dropped
                ))
                .color(theme::MUTED)
                .size(11.0),
            );
        });
    }
}

impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.drain_events();
        self.apply_window_level(ctx);
        let now = Instant::now();

        egui::TopBottomPanel::top("top_bar")
            .frame(
                egui::Frame::none()
                    .fill(theme::CARD_BG)
                    .inner_margin(egui::Margin::symmetric(12.0, 8.0)),
            )
            .show(ctx, |ui| self.top_bar(ui, now));

        egui::SidePanel::left("nav")
            .resizable(false)
            .exact_width(180.0)
            .show(ctx, |ui| self.side_nav(ui));

        let mut request: Option<ConnectionRequest> = None;
        egui::CentralPanel::default().show(ctx, |ui| {
            let stale = self.state.latest.is_some() && self.state.is_stale(now);
            match self.page {
                Page::Journal => {
                    // The journal manages its own scroll area.
                    pages::header(ui, Page::Journal.label(), false);
                    pages::journal::show(ui, &self.state, &mut self.journal);
                }
                page => {
                    egui::ScrollArea::vertical()
                        .auto_shrink([false, false])
                        .show(ui, |ui| {
                            pages::header(ui, page.label(), stale && page != Page::Settings);
                            match page {
                                Page::Dashboard => pages::dashboard::show(ui, &self.state),
                                Page::Character => pages::character::show(ui, &self.state),
                                Page::Vehicle => pages::vehicle::show(ui, &self.state),
                                Page::Weapons => pages::weapons::show(ui, &self.state),
                                Page::Session => {
                                    pages::session::show(ui, &mut self.state, &mut self.session, now)
                                }
                                Page::Actions => {
                                    let cfg = self.client_config();
                                    pages::actions::show(ui, &mut self.actions, &self.rt, &cfg)
                                }
                                Page::Performance => pages::performance::show(ui, &self.state),
                                Page::Settings => {
                                    request = pages::settings::show(
                                        ui,
                                        &mut self.config,
                                        &mut self.state,
                                        &self.status,
                                        &mut self.settings,
                                    )
                                }
                                Page::Journal => {}
                            }
                        });
                }
            }
        });

        match request {
            Some(ConnectionRequest::Connect) => self.connect(),
            Some(ConnectionRequest::Disconnect) => self.disconnect(),
            None => {}
        }

        ctx.request_repaint_after(Duration::from_millis(100));
    }
}

impl Drop for App {
    fn drop(&mut self) {
        if let Some(h) = self.handle.take() {
            h.shutdown();
        }
    }
}
