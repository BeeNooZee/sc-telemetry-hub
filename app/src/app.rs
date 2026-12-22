//! Main application: connection management, event draining and layout.

use sc_core::i18n::tr;
use sc_core::trf;
use std::sync::mpsc::Receiver;
use std::sync::Arc;
use std::time::{Duration, Instant};

use egui::{Align2, Color32, Pos2, Rect, RichText, Sense, Stroke, Ui, Vec2};
use sc_client::{ClientConfig, ClientEvent, ConnectionStatus, TelemetryHandle};
use sc_core::{AppConfig, DisplayMode, EventKind, TelemetryState};

use crate::pages::{self, Page};
use crate::pages::history::LogbookRequest;
use crate::pages::logbook::Logbook;
use crate::{alert_overlay, audio, data, diag, fmt, remote, setup, theme, update, voice, widgets, window_mode};

/// Max events drained per UI frame (keeps the UI responsive after a stall).
const MAX_EVENTS_PER_FRAME: usize = 2_000;

/// The running session is saved this often, in case the app does not exit cleanly.
const CHECKPOINT_EVERY: Duration = Duration::from_secs(60);
/// Telemetry coming back after a longer silence starts a new session.
const NEW_SESSION_GAP: Duration = Duration::from_secs(30 * 60);

/// Requests the settings page can make to the app.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConnectionRequest {
    Connect,
    Disconnect,
}

const DEMO_PASSPHRASE: &str = "demo";

/// Height of the Xeneon Edge top strip (touch targets ~50 px).
const EDGE_BAR_HEIGHT: f32 = 64.0;
/// Width of one Xeneon Edge tab.
const EDGE_TAB_WIDTH: f32 = 106.0;
/// Changed settings are written once they have been stable for this long.
const SAVE_AFTER: Duration = Duration::from_millis(800);
/// Screens remembered; the oldest one that is not connected leaves first.
const MAX_SCREENS: usize = 12;
/// Pace of the local network screens.
const SCREEN_EVERY: Duration = Duration::from_millis(200);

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
    /// Past sessions; None in demo mode and for the offline renderer.
    archive: Option<sc_core::SessionArchive>,
    last_checkpoint: Instant,
    audio: audio::AlertAudio,
    /// Offline renderer: frames are fed directly, nothing is read or written on disk.
    offline: bool,
    applied_on_top: Option<bool>,
    window_mode: window_mode::WindowMode,
    journal: pages::journal::JournalUi,
    actions: pages::actions::ActionsUi,
    session: pages::session::SessionUi,
    history: pages::history::HistoryUi,
    settings: pages::settings::SettingsUi,
    hub: pages::hub::HubUi,
    checklists: pages::checklists::ChecklistsUi,
    earnings: pages::earnings::EarningsUi,
    updates: update::Updates,
    setup: pages::setup::SetupUi,
    prober: setup::Prober,
    /// Address and passphrase last tried, not the ones being typed.
    applied: ClientConfig,
    voice: voice::Voice,
    context: sc_core::hub::ContextTracker,
    remote: remote::Remote,
    /// Port the server was last started for; None when off.
    remote_port: Option<u16>,
    remote_urls: Vec<String>,
    remote_sent: Instant,
    /// Settings as last written, and when they started to differ.
    saved: AppConfig,
    changed_at: Option<Instant>,
    checklists_saved: Instant,
}

impl App {
    pub fn new(cc: &eframe::CreationContext<'_>, rt: tokio::runtime::Runtime, demo: bool) -> Self {
        Self::with_context(cc.egui_ctx.clone(), rt, demo, true)
    }

    /// Builds the app on any egui context. With `connect = false` nothing is started
    /// (used by the offline screenshot renderer, which feeds `state` directly).
    pub fn with_context(ctx: egui::Context, rt: tokio::runtime::Runtime, demo: bool, connect: bool) -> Self {
        let config = if connect { AppConfig::load() } else { AppConfig::default() };
        let demo = demo && connect;
        sc_core::i18n::set_lang(config.language);
        let demo_endpoint = if demo { start_demo_server(&rt) } else { None };
        let state = TelemetryState::new(config.history_seconds);
        let wake = ctx.clone();
        let mut app = Self {
            rt,
            ctx,
            handle: None,
            rx: None,
            status: ConnectionStatus::Disconnected,
            state,
            page: Page::Dashboard,
            demo,
            logger: if demo { None } else { sc_core::SessionLogger::new_default() },
            demo_endpoint,
            archive: if demo || !connect { None } else { sc_core::SessionArchive::new_default() },
            last_checkpoint: Instant::now(),
            audio: Default::default(),
            offline: !connect,
            applied_on_top: None,
            window_mode: Default::default(),
            journal: Default::default(),
            actions: Default::default(),
            session: Default::default(),
            history: pages::history::HistoryUi::default(),
            settings: Default::default(),
            hub: Default::default(),
            checklists: pages::checklists::ChecklistsUi::load(
                sc_core::checklist::Checklists::path().filter(|_| connect && !demo),
            ),
            earnings: Default::default(),
            updates: Default::default(),
            setup: Default::default(),
            prober: Default::default(),
            applied: ClientConfig::default(),
            voice: Default::default(),
            context: Default::default(),
            remote: remote::Remote::new(Arc::new(move || wake.request_repaint())),
            remote_port: None,
            remote_urls: Vec::new(),
            remote_sent: Instant::now(),
            saved: config.clone(),
            changed_at: None,
            checklists_saved: Instant::now(),
            config,
        };
        if connect && !demo && app.config.check_updates {
            app.updates.check(&app.ctx);
        }
        app.applied = app.client_config();
        if connect {
            app.setup.open = !demo && !app.config.setup_done && app.config.passphrase.is_empty();
            app.settings.report.crash = diag::crash_kept();
        }
        app.actions.favorites = app.config.favorite_actions.clone();
        match &app.archive {
            Some(a) => {
                if let Err(e) = a.recover() {
                    tracing::warn!("session recovery: {e:#}");
                }
                app.reload_history();
            }
            None => app.history = pages::history::HistoryUi::sample(),
        }
        if connect && (app.config.auto_connect || app.demo_endpoint.is_some()) {
            app.connect();
        }
        app
    }

    fn reload_history(&mut self) {
        let Some(a) = &self.archive else { return };
        match a.load() {
            Ok(s) => self.history.set(s),
            Err(e) => self.history.set_error(format!("{e:#}")),
        }
    }

    /// Summary of the running session, up to its last frame.
    fn session_summary(&self) -> sc_core::SessionSummary {
        self.state.session.summary(self.state.last_frame_at.unwrap_or_else(Instant::now))
    }

    /// Adds the running session to the history.
    fn archive_session(&mut self) {
        let Some(a) = &self.archive else { return };
        match a.append(&self.session_summary()) {
            Ok(true) => self.reload_history(),
            Ok(false) => {}
            Err(e) => {
                tracing::warn!("session history: {e:#}");
                self.history.set_error(format!("{e:#}"));
            }
        }
    }

    fn restart_session(&mut self) {
        self.archive_session();
        self.state.reset_session();
    }

    fn checkpoint_session(&mut self, now: Instant) {
        if now.saturating_duration_since(self.last_checkpoint) < CHECKPOINT_EVERY {
            return;
        }
        self.last_checkpoint = now;
        if let Some(a) = &self.archive {
            if let Err(e) = a.checkpoint(&self.session_summary()) {
                tracing::warn!("session checkpoint: {e:#}");
            }
        }
    }

    /// Saves the pinned actions.
    fn save_favorites(&mut self) {
        if self.demo || self.offline {
            return;
        }
        self.config.favorite_actions = self.actions.favorites.clone();
        let favorites = self.config.favorite_actions.clone();
        self.save_only(|c| c.favorite_actions = favorites);
    }

    /// Saves one setting at once, without the unsaved edits of the settings page.
    fn save_only(&self, set: impl FnOnce(&mut AppConfig)) {
        if self.demo || self.offline {
            return;
        }
        let mut saved = AppConfig::load();
        set(&mut saved);
        if let Err(e) = saved.save() {
            tracing::warn!("config: {e:#}");
        }
    }

    /// Follows the settings: language, colors, alert rules.
    fn apply_settings(&mut self, ctx: &egui::Context) {
        let mut renamed = Vec::new();
        if sc_core::i18n::lang() != self.config.language {
            sc_core::i18n::set_lang(self.config.language);
            renamed = self.checklists.retranslate();
        }
        renamed.extend(self.checklists.settle_rename(ctx.egui_wants_keyboard_input()));
        for (old, new) in renamed {
            sc_core::hub::rename_checklist(&mut self.config.hub_pages, &old, &new);
        }
        theme::select(ctx, &self.config);
        if self.state.alerts.rules != self.config.alert_rules {
            self.state.alerts.rules = self.config.alert_rules.clone();
        }
    }

    /// Writes changed settings after a short pause, and checklists right after a change.
    /// The connection settings are only written by their own button.
    fn auto_save(&mut self, now: Instant, force: bool) {
        if self.config != self.saved {
            let since = *self.changed_at.get_or_insert(now);
            if force || now.saturating_duration_since(since) >= SAVE_AFTER {
                let cfg = self.config.clone();
                self.save_only(|c| {
                    let kept = std::mem::replace(c, cfg);
                    c.endpoint = kept.endpoint;
                    c.passphrase = kept.passphrase;
                    c.display_mode = kept.display_mode;
                });
                self.saved = self.config.clone();
                self.changed_at = None;
            }
        }
        if force || now.saturating_duration_since(self.checklists_saved) >= SAVE_AFTER {
            self.checklists_saved = now;
            self.checklists.save();
        }
    }

    fn open_logbook(&mut self, req: LogbookRequest) {
        let (summary, sample) = match req {
            LogbookRequest::Running => (self.session_summary(), false),
            LogbookRequest::Past(i) => match self.history.sessions().get(i) {
                Some(s) => (s.clone(), self.history.is_sample()),
                None => return,
            },
        };
        let Some(from) = summary.started_at else { return };
        if sample {
            let entries = Logbook::sample(&summary);
            self.history.logbook = Some(Logbook::new(summary, entries));
            return;
        }
        // The first events are written just before the session starts.
        let from = from - chrono::Duration::seconds(2);
        let to = from + chrono::Duration::milliseconds((summary.duration_s * 1000.0) as i64 + 4_000);
        let logged = match (&self.logger, req) {
            (Some(l), _) => l.read(from, to),
            (None, _) => Ok(Vec::new()),
        };
        let mut book = match logged {
            Ok(e) => Logbook::new(summary, e),
            Err(e) => {
                let mut b = Logbook::new(summary, Vec::new());
                b.error = Some(format!("{e:#}"));
                b
            }
        };
        if req == LogbookRequest::Running && book.entries.is_empty() {
            // Demo mode, or the session log is off: what is still in memory.
            let recent = self.state.events.iter().filter(|e| e.at >= from).cloned().collect();
            book = Logbook::new(book.summary, recent);
        }
        self.history.logbook = Some(book);
    }

    fn sound_alerts(&mut self) {
        let raised = self.state.alerts.drain_raised();
        if let Some(kind) = raised.into_iter().min().filter(|_| self.config.alerts_enabled) {
            self.announce(kind);
        }
    }

    fn announce(&mut self, kind: sc_core::AlertKind) {
        if self.config.alert_sound {
            self.audio.play(kind, self.config.alert_volume);
        }
        if self.config.alert_voice {
            self.voice.say(&self.ctx, kind.title(), self.config.alert_sound);
        }
    }

    /// Everything that must go on while the window is hidden: telemetry, alerts, screens.
    fn tick(&mut self, ctx: &egui::Context, now: Instant) {
        self.apply_settings(ctx);
        sc_core::hub::number_pages(&mut self.config.hub_pages);
        self.drain_events();
        self.voice.tick(now, self.config.alert_volume, self.config.language);
        let seen = self.state.latest.as_ref().and_then(sc_core::hub::HubContext::of);
        if let Some(c) = self.context.update(seen, now) {
            self.hub.follow(c, &self.config.hub_pages);
        }
        self.serve_screens(ctx, now);
    }

    fn serve_screens(&mut self, ctx: &egui::Context, now: Instant) {
        if self.offline {
            return;
        }
        let wanted = self.config.remote_enabled.then_some(self.config.remote_port);
        if wanted.is_some() && !remote::valid_code(&self.config.remote_code) {
            self.renew_code();
        }
        if wanted != self.remote_port {
            self.remote_port = wanted;
            match wanted {
                Some(port) => {
                    self.remote.start(self.rt.handle(), port, &self.config.remote_code);
                    let port = self.remote.port().unwrap_or(port);
                    self.remote_urls = remote::addresses().iter().map(|a| format!("http://{a}:{port}")).collect();
                }
                None => self.remote.stop(),
            }
        }
        if !self.remote.running() {
            return;
        }
        self.remote.set_code(&self.config.remote_code);
        self.note_screens();
        let cfg = self.client_config();
        for c in self.remote.commands() {
            match c {
                remote::Command::Toggle { list, step } => self.checklists.toggle(list, step),
                remote::Command::Start { list } => self.checklists.start(list),
                remote::Command::Page { screen, page } => {
                    if let Some(s) = self.config.remote_screens.iter_mut().find(|s| s.id == screen) {
                        s.page = page;
                    }
                }
                remote::Command::Action { id, held } => {
                    if self.screen_may_send(&id, held) {
                        pages::actions::send(ctx, &mut self.actions, &self.rt, &cfg, (id, None));
                    }
                }
            }
        }
        if !self.remote.watched() {
            // The next screen must not start with an old view.
            self.remote.publish(String::new());
            return;
        }
        self.actions.autoload(ctx, &self.rt, &cfg);
        if now.saturating_duration_since(self.remote_sent) >= SCREEN_EVERY {
            self.remote_sent = now;
            let goal = pages::earnings::GoalView::new(&self.config, &self.state, self.history.sessions());
            let (text, color, _) = fmt::connection_status(&self.status);
            let stale = self.status == ConnectionStatus::Connected && self.state.is_stale(now);
            let view = remote::view::build(&remote::view::Input {
                state: &self.state,
                pages: &self.config.hub_pages,
                screens: &self.config.remote_screens,
                lists: &self.checklists.store,
                actions: &self.actions,
                goal: &goal,
                context: self.context.current(),
                status: (text, if stale { theme::warn() } else { color }),
                allow_actions: self.config.remote_actions,
                show_alerts: self.config.alerts_enabled && !stale,
            });
            self.remote.publish(view.to_string());
        }
        ctx.request_repaint_after(SCREEN_EVERY);
    }

    /// Remembers the screens that connect, and frees those whose page is gone.
    fn note_screens(&mut self) {
        let seen = self.remote.screens();
        let (screens, pages) = (&mut self.config.remote_screens, &self.config.hub_pages);
        for s in &seen {
            let Some(id) = s.screen.as_ref().filter(|id| !screens.iter().any(|k| k.id == **id)) else { continue };
            if screens.len() >= MAX_SCREENS {
                let away = |k: &sc_core::hub::Screen| !seen.iter().any(|s| s.screen.as_ref() == Some(&k.id));
                let Some(i) = screens.iter().position(away) else { break };
                screens.remove(i);
            }
            let kind = match s.device {
                remote::Device::Phone => tr("Téléphone"),
                remote::Device::Tablet => tr("Tablette"),
                remote::Device::Computer => tr("Ordinateur"),
            };
            let mut n = 1;
            while screens.iter().any(|k| k.name == format!("{kind} {n}")) {
                n += 1;
            }
            screens.push(sc_core::hub::Screen { id: id.clone(), name: format!("{kind} {n}"), page: 0 });
        }
        for s in screens.iter_mut().filter(|s| s.page != 0) {
            if !pages.iter().any(|p| p.id == s.page) {
                s.page = 0;
            }
        }
    }

    /// A screen only reaches the keys the player placed on the hub, one at a time.
    fn screen_may_send(&self, id: &str, held: bool) -> bool {
        let key = sc_core::hub::HubModule::Action(id.to_string());
        let k = self.actions.key_view(id);
        self.config.remote_actions
            && self.config.hub_pages.iter().flat_map(|p| &p.items).any(|i| i.module == key)
            && k.known
            && !k.busy
            && (held || !k.danger)
    }

    fn renew_code(&mut self) {
        match remote::new_code() {
            Ok(c) => self.config.remote_code = c,
            Err(e) => {
                tracing::warn!("pairing code: {e:#}");
                self.config.remote_enabled = false;
            }
        }
    }

    fn remote_info(&self) -> pages::settings::RemoteInfo {
        if self.offline && self.config.remote_enabled {
            // Screenshots: nothing is started.
            let urls = vec!["http://192.168.1.20:2950".to_string()];
            return pages::settings::RemoteInfo { running: true, urls, connected: vec!["a".into(), "b".into()], error: None };
        }
        pages::settings::RemoteInfo {
            running: self.remote.running(),
            urls: self.remote_urls.clone(),
            connected: self.remote.screens().into_iter().filter_map(|s| s.screen).collect(),
            error: self.remote.error.clone(),
        }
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

    /// Telemetry arrives now.
    fn receiving(&self, now: Instant) -> bool {
        self.state.latest.is_some() && !self.state.is_stale(now)
    }

    fn blocker(&self, now: Instant) -> Option<setup::Blocker> {
        setup::blocker(&self.applied, &self.status, self.receiving(now), self.prober.last)
    }

    fn close_setup(&mut self) {
        if std::mem::take(&mut self.setup.open) {
            self.config.setup_done = true;
        }
    }

    fn show_setup(&mut self, ui: &mut Ui, now: Instant) {
        if !self.offline {
            self.prober.tick(&self.ctx, &self.applied.endpoint, now);
        }
        let info = pages::setup::Info {
            blocker: self.blocker(now),
            probe: self.prober.last,
            status: &self.status,
            hz: self.state.rate.hz,
            debug: self.receiving(now) && data::debug(&self.state).is_some(),
        };
        match pages::setup::show(ui, &mut self.config, &mut self.setup, &info) {
            Some(pages::setup::Request::Connect) => {
                let (endpoint, passphrase) = (self.config.endpoint.trim().to_string(), self.config.passphrase.trim().to_string());
                self.save_only(|c| (c.endpoint, c.passphrase) = (endpoint, passphrase));
                self.connect();
            }
            Some(pages::setup::Request::Close) => self.close_setup(),
            Some(pages::setup::Request::Report) => self.open_report(),
            None => {}
        }
    }

    fn open_report(&mut self) {
        self.close_setup();
        self.settings.open_report();
        self.page = Page::Settings;
    }

    /// Text of the problem report. Each line is chosen here: nothing else of the settings goes in.
    fn report(&self, now: Instant) -> String {
        let c = &self.config;
        let yes = |b: bool| if b { "oui" } else { "non" }.to_string();
        let client = &self.applied;
        let probe = self.prober.last.unwrap_or_else(|| setup::look(&client.endpoint));
        let latest = self.state.latest.as_ref().filter(|_| self.receiving(now));
        let parts: Vec<&str> = latest
            .map(|f| {
                [("personnage", f.actor.is_some()), ("véhicule", f.vehicle.is_some()), ("armes", f.weapons.is_some()), ("jeu", f.game.is_some())]
            })
            .into_iter()
            .flatten()
            .filter_map(|(n, there)| there.then_some(n))
            .collect();
        let own = client.endpoint.trim_end_matches('/') == sc_proto::DEFAULT_ENDPOINT;
        let modules: usize = c.hub_pages.iter().map(|p| p.items.len()).sum();
        let note = self.settings.report.note.trim();
        let facts = [
            ("Date", chrono::Local::now().format("%Y-%m-%d %H:%M:%S %:z").to_string()),
            ("Version", env!("CARGO_PKG_VERSION").to_string()),
            ("Système", format!("{} {}", std::env::consts::OS, std::env::consts::ARCH)),
            ("Description", if note.is_empty() { "(aucune)".into() } else { note.to_string() }),
            ("Démo", yes(self.demo)),
            ("Affichage", format!("{:?}, thème {:?}, langue {:?}", c.display_mode, c.theme, c.language)),
            ("État de la liaison", format!("{:?}", self.status)),
            ("Ce qui bloque", format!("{:?}", setup::blocker(client, &self.status, latest.is_some(), Some(probe)))),
            ("Jeu lancé", probe.game.map_or("inconnu".into(), yes)),
            ("Télémétrie joignable", yes(probe.port)),
            ("Adresse d'origine", yes(own)),
            ("Phrase secrète renseignée", yes(!c.passphrase.trim().is_empty())),
            ("Trames", format!("{:.1} Hz, {} reçues, {} perdues", self.state.rate.hz, self.state.rate.total, self.state.rate.dropped)),
            ("Données présentes", if parts.is_empty() { "aucune".into() } else { parts.join(", ") }),
            ("Infos de performance", yes(latest.is_some() && data::debug(&self.state).is_some())),
            ("Actions connues", self.actions.known_count().to_string()),
            ("Hub", format!("{} pages, {modules} modules", c.hub_pages.len())),
            ("Alertes", format!("actives {}, son {}, voix {}", yes(c.alerts_enabled), yes(c.alert_sound), yes(c.alert_voice))),
            (
                "Écrans du réseau",
                format!(
                    "activés {}, actions {}, serveur {}, connectés {}, erreur {:?}",
                    yes(c.remote_enabled),
                    yes(c.remote_actions),
                    yes(self.remote.running()),
                    self.remote.screens().len(),
                    self.remote.error
                ),
            ),
        ];
        let player = data::actor_state(&self.state).map(|a| a.player_name.as_str());
        let dirs = directories::UserDirs::new();
        diag::build(&facts, &diag::Cleaner::new(c, player, dirs.as_ref().map(|d| d.home_dir())))
    }

    fn handle_report(&mut self, now: Instant) {
        use pages::settings::ReportRequest;
        match self.settings.report.request.take() {
            Some(ReportRequest::Prepare) => {
                let text = self.report(now);
                let saved = diag::save(&text).map_err(|e| format!("{e:#}"));
                if saved.is_ok() {
                    // Now part of the file.
                    diag::forget_crash();
                    self.settings.report.crash = false;
                }
                self.settings.report.text = Some(text);
                self.settings.report.saved = Some(saved);
            }
            Some(ReportRequest::ForgetCrash) => {
                diag::forget_crash();
                self.settings.report.crash = false;
            }
            None => {}
        }
    }

    fn connect(&mut self) {
        let cfg = self.client_config();
        self.applied = cfg.clone();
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
            tracing::info!("connection: {status:?}");
            let (text, _, hint) = fmt::connection_status(&status);
            let msg = if hint.is_empty() {
                trf!("Connexion : {text}", "Connection: {text}")
            } else {
                trf!("Connexion : {text} — {hint}", "Connection: {text} — {hint}")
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
        let silence = self.state.last_frame_at.map(|t| now.saturating_duration_since(t));
        if !frames.is_empty() && silence.is_some_and(|d| d > NEW_SESSION_GAP) {
            self.restart_session();
        }
        for f in frames {
            self.checklists.update(&f);
            self.state.ingest(*f, now);
        }
        self.sound_alerts();
        self.checkpoint_session(now);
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

    pub fn page(&self) -> Page {
        self.page
    }

    pub fn set_page(&mut self, page: Page) {
        self.page = page;
    }

    /// Forces the displayed connection status (screenshots).
    pub fn set_status_for_display(&mut self, status: ConnectionStatus) {
        self.status = status;
    }

    /// Opens a settings tab or the running logbook (screenshots).
    pub fn show_for_display(&mut self, settings_tab: usize, logbook: bool) {
        self.settings.set_tab_for_display(settings_tab);
        if logbook {
            self.open_logbook(LogbookRequest::Past(self.history.sessions().len().saturating_sub(1)));
        }
    }

    /// Turns on the edit mode of the hub and the checklists (screenshots).
    pub fn edit_for_display(&mut self) {
        self.config.hub_pages[0].when = Some(sc_core::hub::HubContext::Flight);
        self.hub.edit_for_display();
        self.checklists.edit_for_display();
    }

    /// Contract comparison (screenshots).
    pub fn compare_for_display(&mut self) {
        self.earnings.show_compare = true;
    }

    /// Statistics tab of the history (screenshots).
    pub fn stats_for_display(&mut self) {
        self.history.show_stats = true;
    }

    /// Opens the connection assistant as if `probe` had been seen (screenshots).
    pub fn setup_for_display(&mut self, probe: setup::Probe) {
        self.setup.open = true;
        self.prober.last = Some(probe);
    }

    /// Where the assistant drew its main button (tests).
    pub fn connect_button_for_test(&self) -> Option<Pos2> {
        self.setup.button
    }

    /// Shows a report without writing a file (screenshots).
    pub fn report_for_display(&mut self) {
        self.settings.report.crash = true;
        self.settings.report.text = Some(self.report(Instant::now()));
        self.settings.report.saved = Some(Ok("~/Downloads/sc-hub-rapport-2026-12-22-14h05m00.txt".into()));
    }

    pub fn checklists_for_display(&mut self) -> &mut pages::checklists::ChecklistsUi {
        &mut self.checklists
    }

    /// Fills the action pages without a server (screenshots).
    pub fn set_actions_for_display(&mut self, actions: Vec<sc_proto::TriggerableAction>, favorites: &[&str]) {
        self.actions.set_actions(actions);
        self.actions.favorites = favorites.iter().map(|f| f.to_string()).collect();
    }

    fn top_bar(&mut self, ui: &mut Ui, now: Instant) {
        let mut open_setup = false;
        let s = &self.state;
        let rect = ui.max_rect();
        // Strip background + bottom glow line.
        let p = ui.painter();
        theme::vertical_gradient(p, rect, theme::alpha(theme::bg_top(), 0.95), theme::alpha(theme::bg_deep(), 0.75));
        let bl = Rect::from_min_max(Pos2::new(rect.left(), rect.bottom() - 1.0), rect.right_bottom());
        theme::horizontal_gradient(p, bl, theme::alpha(theme::primary(), 0.7), theme::alpha(theme::primary(), 0.05));

        ui.horizontal_centered(|ui| {
            ui.spacing_mut().item_spacing.x = 10.0;
            // Page title + location breadcrumb.
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                ui.label(
                    RichText::new(if self.setup.open { tr("Assistant de connexion") } else { self.page.label() }.to_uppercase())
                        .font(theme::font_display(20.0))
                        .color(theme::text_bright())
                        .extra_letter_spacing(2.0),
                );
                let loc = data::location(s)
                    .map(data::breadcrumb)
                    .filter(|b| !b.is_empty())
                    .unwrap_or_else(|| tr("Position inconnue").into());
                ui.label(RichText::new(format!("◇ {loc}")).font(theme::font_mono(12.5)).color(theme::muted()));
            });

            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                let (text, color, hint) = fmt::connection_status(&self.status);
                let connected = self.status == ConnectionStatus::Connected;
                let stale = connected && s.is_stale(now);
                open_setup |= status_pill(ui, text, if stale { theme::warn() } else { color }, &hint, !connected);
                widgets::led_dot(ui, if stale { theme::warn() } else { color }, connected);
                if self.demo {
                    widgets::badge(ui, tr("Démo"), theme::violet());
                }
                chip_sep(ui);

                let astate = data::actor_state(s);
                let (cs, cc) = match astate.map(|a| a.crime_stat) {
                    Some(0) => ("0".to_string(), theme::good()),
                    Some(n) => (n.to_string(), theme::bad()),
                    None => ("—".to_string(), theme::muted()),
                };
                chip(ui, "CrimeStat", &cs, cc);
                let uec = astate.map(|a| fmt::fmt_uec(a.uec_balance)).unwrap_or_else(|| "—".into());
                chip(ui, tr("Solde"), &uec, theme::accent());
                let hz_color = if s.rate.hz >= 15.0 {
                    theme::good()
                } else if s.rate.hz > 0.0 {
                    theme::warn()
                } else {
                    theme::muted()
                };
                chip(ui, tr("Flux"), &format!("{:.0} Hz", s.rate.hz), hz_color);
                let shard = data::debug(s)
                    .and_then(|d| d.shard_name.clone().or_else(|| d.shard_id.clone()))
                    .unwrap_or_else(|| "—".into());
                chip(ui, "Shard", &shard, theme::text());
                let name = astate
                    .map(|a| a.player_name.as_str())
                    .filter(|n| !n.is_empty())
                    .unwrap_or("—");
                chip(ui, tr("Pilote"), name, theme::primary());
            });
        });
        self.setup.open |= open_setup;
    }

    fn side_nav(&mut self, ui: &mut Ui) {
        let rect = ui.max_rect();
        let p = ui.painter();
        theme::horizontal_gradient(p, rect, theme::alpha(theme::bg_deep(), 0.92), theme::alpha(theme::bg_top(), 0.80));
        p.line_segment([rect.right_top(), rect.right_bottom()], Stroke::new(1.0, theme::line()));

        // Logo.
        ui.add_space(14.0);
        ui.horizontal(|ui| {
            ui.add_space(14.0);
            let (r, _) = ui.allocate_exact_size(Vec2::splat(34.0), Sense::hover());
            paint_emblem(ui, r);
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = -2.0;
                ui.label(RichText::new("SC").font(theme::font_display(18.0)).color(theme::primary()).extra_letter_spacing(3.0));
                ui.label(RichText::new("TELEMETRY HUB").font(theme::font_bold(12.0)).color(theme::muted()).extra_letter_spacing(2.0));
            });
        });
        ui.add_space(18.0);

        let time = ui.input(|i| i.time);
        // Rows get thinner on a short window so every page stays reachable.
        ui.spacing_mut().item_spacing.y = 2.0;
        let row_h = ((ui.available_height() - 84.0) / Page::ALL.len() as f32 - 2.0).clamp(24.0, 40.0);
        for (i, page) in Page::ALL.into_iter().enumerate() {
            let selected = self.page == page && !self.setup.open;
            let (r, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), row_h), Sense::click());
            let hovered = resp.hovered();
            let p = ui.painter();
            if selected {
                theme::horizontal_gradient(p, r, theme::alpha(theme::primary(), 0.20), Color32::TRANSPARENT);
                let bar = Rect::from_min_size(r.left_top(), Vec2::new(3.0, r.height()));
                p.rect_filled(bar.expand2(Vec2::new(2.0, 0.0)), 0.0, theme::alpha(theme::primary(), 0.25));
                p.rect_filled(bar, 0.0, theme::primary());
                // Moving tick on the right.
                let y = r.top() + 6.0 + (r.height() - 12.0) * theme::pulse(time, 0.25);
                p.line_segment([Pos2::new(r.right() - 10.0, y), Pos2::new(r.right() - 4.0, y)], Stroke::new(1.5, theme::primary()));
            } else if hovered {
                theme::horizontal_gradient(p, r, theme::alpha(theme::primary(), 0.08), Color32::TRANSPARENT);
            }
            let color = if selected {
                theme::text_bright()
            } else if hovered {
                theme::text()
            } else {
                theme::muted()
            };
            p.text(
                Pos2::new(r.left() + 18.0, r.center().y),
                Align2::LEFT_CENTER,
                format!("{:02}", i + 1),
                theme::font_mono(12.0),
                if selected { theme::primary() } else { theme::alpha(theme::muted(), 0.6) },
            );
            p.text(
                Pos2::new(r.left() + 46.0, r.center().y),
                Align2::LEFT_CENTER,
                page.label().to_uppercase(),
                theme::font_bold(15.0),
                color,
            );
            if resp.clicked() {
                self.page = page;
                self.close_setup();
            }
            if hovered {
                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
            }
        }

        ui.with_layout(egui::Layout::bottom_up(egui::Align::Min), |ui| {
            let roomy = ui.available_height() > 190.0;
            ui.add_space(12.0);
            ui.horizontal(|ui| {
                ui.add_space(16.0);
                if widgets::hud_button(ui, tr("Mode Xeneon Edge"), theme::accent())
                    .on_hover_text(tr("Passer à l'affichage 2560x720 tactile (F9)"))
                    .clicked()
                {
                    self.toggle_display_mode();
                }
            });
            if let Some(v) = self.updates.available() {
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    ui.add_space(16.0);
                    update_button(ui, v);
                });
            }
            if self.settings.report.crash {
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    ui.add_space(16.0);
                    if report_button(ui) {
                        self.open_report();
                    }
                });
            }
            if !roomy {
                return;
            }
            ui.add_space(6.0);
            let small = |ui: &mut Ui, t: String| {
                ui.horizontal(|ui| {
                    ui.add_space(16.0);
                    ui.label(RichText::new(t).font(theme::font_mono(11.5)).color(theme::alpha(theme::muted(), 0.8)));
                });
            };
            small(ui, format!("BUILD v{}  ·  API TELEMETRY v1", env!("CARGO_PKG_VERSION")));
            small(ui, trf!("TRAMES {}  ·  PERDUES {}", "FRAMES {}  ·  LOST {}", self.state.rate.total, self.state.rate.dropped));
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                ui.add_space(16.0);
                let w = ui.available_width() - 16.0;
                ui.allocate_ui(Vec2::new(w, 10.0), |ui| {
                    let r = (self.state.rate.hz / 20.0).clamp(0.0, 1.0) as f32;
                    widgets::seg_bar(ui, r, theme::primary(), 6.0, 20);
                });
            });
            small(ui, tr("LIAISON TÉLÉMÉTRIE").into());
        });
    }

    /// True when the Xeneon Edge layout is active (config or `--edge`).
    pub fn is_edge(&self) -> bool {
        self.config.display_mode == DisplayMode::XeneonEdge
    }

    /// Switches layout preset (used by `--edge` and the settings page).
    pub fn set_display_mode(&mut self, mode: DisplayMode) {
        self.config.display_mode = mode;
    }

    /// Switches between the computer layout and the Xeneon Edge layout, on the matching page.
    fn toggle_display_mode(&mut self) {
        self.set_display_mode(if self.is_edge() { DisplayMode::Standard } else { DisplayMode::XeneonEdge });
    }

    /// Follows a mode change, wherever it comes from (button, F9, settings page).
    fn apply_display_mode(&mut self, ctx: &egui::Context, now: Instant) {
        let mode = self.config.display_mode;
        if self.window_mode.update(ctx, mode, now) {
            self.page = self.page.for_mode(mode);
            self.save_only(|c| c.display_mode = mode);
        }
    }

    /// F9: display mode. F11: fullscreen toggle (move the window to the Xeneon Edge first).
    fn handle_shortcuts(&mut self, ctx: &egui::Context) {
        if ctx.input(|i| i.key_pressed(egui::Key::F11)) {
            self.toggle_fullscreen(ctx);
        }
        if ctx.input(|i| i.key_pressed(egui::Key::F9)) {
            self.toggle_display_mode();
        }
    }

    fn toggle_fullscreen(&mut self, ctx: &egui::Context) {
        let full = ctx.input(|i| i.viewport().fullscreen.unwrap_or(false));
        ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(!full));
    }

    /// Xeneon Edge top strip: compact logo, big touch tabs, key readouts, status, fullscreen.
    fn edge_bar(&mut self, ui: &mut Ui, now: Instant) {
        let rect = ui.max_rect().expand2(Vec2::new(12.0, 6.0));
        let p = ui.painter();
        theme::vertical_gradient(p, rect, theme::alpha(theme::bg_top(), 0.95), theme::alpha(theme::bg_deep(), 0.80));
        let bl = Rect::from_min_max(Pos2::new(rect.left(), rect.bottom() - 1.0), rect.right_bottom());
        theme::horizontal_gradient(p, bl, theme::alpha(theme::primary(), 0.7), theme::alpha(theme::primary(), 0.05));

        let ctx = ui.ctx().clone();
        let mut toggle_full = false;
        let mut toggle_mode = false;
        let mut open_setup = false;
        let mut open_report = false;
        ui.horizontal_centered(|ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            let (r, _) = ui.allocate_exact_size(Vec2::splat(40.0), Sense::hover());
            paint_emblem(ui, r);
            ui.add_space(6.0);

            // Touch tabs.
            let time = ui.input(|i| i.time);
            for page in Page::EDGE {
                let selected = self.page == page && !self.setup.open;
                let (r, resp) = ui.allocate_exact_size(Vec2::new(EDGE_TAB_WIDTH, EDGE_BAR_HEIGHT - 14.0), Sense::click());
                let p = ui.painter();
                let pts = widgets::chamfer(r, 9.0);
                let (fill, border, text) = if selected {
                    (theme::alpha(theme::primary(), 0.22), theme::primary(), theme::text_bright())
                } else if resp.hovered() || resp.is_pointer_button_down_on() {
                    (theme::alpha(theme::primary(), 0.10), theme::line_bright(), theme::text())
                } else {
                    (theme::alpha(theme::panel(), 0.7), theme::line(), theme::muted())
                };
                p.add(egui::Shape::convex_polygon(pts.clone(), fill, Stroke::NONE));
                p.add(egui::Shape::closed_line(pts, Stroke::new(if selected { 1.5 } else { 1.0 }, border)));
                if selected {
                    let y = r.bottom() - 3.0;
                    let w = r.width() * (0.35 + 0.15 * theme::pulse(time, 0.5));
                    p.line_segment(
                        [Pos2::new(r.center().x - w / 2.0, y), Pos2::new(r.center().x + w / 2.0, y)],
                        Stroke::new(2.0, theme::primary()),
                    );
                }
                p.text(
                    r.center(),
                    Align2::CENTER_CENTER,
                    page.short_label().to_uppercase(),
                    theme::font_bold(17.0),
                    text,
                );
                if resp.clicked() {
                    self.page = page;
                    self.close_setup();
                }
            }

            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                // Fullscreen toggle (touch-size).
                let full = ctx.input(|i| i.viewport().fullscreen.unwrap_or(false));
                if widgets::hud_button(ui, if full { tr("Fenêtre") } else { tr("Plein écran") }, theme::primary())
                    .on_hover_text("F11")
                    .clicked()
                {
                    toggle_full = true;
                }
                if widgets::hud_button(ui, tr("Mode PC"), theme::accent())
                    .on_hover_text(tr("Passer à l'affichage pour écran d'ordinateur (F9)"))
                    .clicked()
                {
                    toggle_mode = true;
                }
                if let Some(v) = self.updates.available() {
                    update_button(ui, v);
                }
                open_report = self.settings.report.crash && report_button(ui);
                let (text, color, hint) = fmt::connection_status(&self.status);
                let connected = self.status == ConnectionStatus::Connected;
                let stale = connected && self.state.is_stale(now);
                open_setup |= status_pill(ui, text, if stale { theme::warn() } else { color }, &hint, !connected);
                widgets::led_dot(ui, if stale { theme::warn() } else { color }, connected);
                if self.demo {
                    widgets::badge(ui, tr("Démo"), theme::violet());
                }
                chip_sep(ui);
                let s = &self.state;
                let astate = data::actor_state(s);
                let (cs, cc) = match astate.map(|a| a.crime_stat) {
                    Some(0) => ("0".to_string(), theme::good()),
                    Some(n) => (n.to_string(), theme::bad()),
                    None => ("—".to_string(), theme::muted()),
                };
                chip(ui, "CrimeStat", &cs, cc);
                let uec = astate.map(|a| fmt::fmt_uec(a.uec_balance)).unwrap_or_else(|| "—".into());
                chip(ui, tr("Solde"), &uec, theme::accent());
                let loc = data::location(s)
                    .and_then(|l| l.hierarchy.last())
                    .map(|l| data::location_name(l).to_string())
                    .unwrap_or_else(|| "—".into());
                chip(ui, tr("Position"), &loc, theme::text());
                let name = astate
                    .map(|a| a.player_name.as_str())
                    .filter(|n| !n.is_empty())
                    .unwrap_or("—");
                chip(ui, tr("Pilote"), name, theme::primary());
            });
        });
        self.setup.open |= open_setup;
        if open_report {
            self.open_report();
        }
        if toggle_full {
            self.toggle_fullscreen(&ctx);
        }
        if toggle_mode {
            self.toggle_display_mode();
        }
    }

    /// Draws the whole UI into `ui` (used by eframe and by the offline renderer).
    pub fn draw(&mut self, ui: &mut Ui) {
        let ctx = ui.ctx().clone();
        self.tick(&ctx, Instant::now());
        self.updates.poll();
        self.apply_window_level(&ctx);
        theme::paint_background(&ctx);
        let now = Instant::now();

        self.handle_shortcuts(&ctx);
        self.apply_display_mode(&ctx, now);
        let edge = self.is_edge();
        if edge && !Page::EDGE.contains(&self.page) {
            self.page = Page::EdgeHud;
        } else if !edge && !Page::ALL.contains(&self.page) {
            self.page = Page::Dashboard;
        }

        if edge {
            egui::Panel::top("edge_bar")
                .exact_size(EDGE_BAR_HEIGHT)
                .frame(egui::Frame::new().inner_margin(egui::Margin::symmetric(12, 6)))
                .show(ui, |ui| self.edge_bar(ui, now));
        } else {
            egui::Panel::top("top_bar")
                .exact_size(64.0)
                .frame(egui::Frame::new().inner_margin(egui::Margin::symmetric(20, 8)))
                .show(ui, |ui| self.top_bar(ui, now));

            egui::Panel::left("nav")
                .resizable(false)
                .exact_size(220.0)
                .frame(egui::Frame::new())
                .show(ui, |ui| self.side_nav(ui));
        }

        let margin = if edge {
            egui::Margin { left: 12, right: 8, top: 8, bottom: 6 }
        } else {
            egui::Margin { left: 18, right: 10, top: 14, bottom: 8 }
        };
        let mut request: Option<ConnectionRequest> = None;
        egui::CentralPanel::default()
            .frame(egui::Frame::new().inner_margin(margin))
            .show(ui, |ui| {
                if self.setup.open {
                    egui::ScrollArea::vertical().id_salt("setup").auto_shrink([false, false]).show(ui, |ui| {
                        ui.set_max_width(ui.available_width() - 10.0);
                        pages::header(ui, tr("Assistant de connexion"), false);
                        self.show_setup(ui, now);
                    });
                    return;
                }
                let stale = self.state.latest.is_some() && self.state.is_stale(now);
                match self.page {
                    // Pages that manage their own layout (no outer scroll).
                    Page::Journal => {
                        pages::header(ui, Page::Journal.label(), false);
                        pages::journal::show(ui, &self.state, &mut self.journal);
                    }
                    Page::EdgeHud => {
                        pages::header(ui, Page::EdgeHud.label(), stale);
                        pages::edge_hud::show(ui, &self.state);
                    }
                    Page::Hub => {
                        pages::header(ui, Page::Hub.label(), stale);
                        let mut hub_pages = std::mem::take(&mut self.config.hub_pages);
                        let goal = pages::earnings::GoalView::new(&self.config, &self.state, self.history.sessions());
                        let client = self.client_config();
                        let mut d = pages::hub::HubData {
                            state: &mut self.state,
                            checklists: &mut self.checklists,
                            actions: &mut self.actions,
                            goal,
                            rt: &self.rt,
                            client,
                        };
                        pages::hub::show(ui, &mut hub_pages, &mut self.hub, &mut d);
                        self.config.hub_pages = hub_pages;
                    }
                    Page::Deck => {
                        let cfg = self.client_config();
                        pages::actions::show_deck(ui, &mut self.actions, &self.rt, &cfg);
                    }
                    page => {
                        egui::ScrollArea::vertical()
                            .auto_shrink([false, false])
                            .show(ui, |ui| {
                                ui.set_max_width(ui.available_width() - 10.0);
                                pages::header(ui, page.label(), stale && page != Page::Settings);
                                match page {
                                    Page::Dashboard => pages::dashboard::show(ui, &self.state),
                                    Page::Character => pages::character::show(ui, &self.state),
                                    Page::Vehicle => pages::vehicle::show(ui, &self.state),
                                    Page::Weapons => pages::weapons::show(ui, &self.state),
                                    Page::Session => {
                                        pages::session::show(ui, &mut self.state, &mut self.session, now)
                                    }
                                    Page::History => pages::history::show(ui, &mut self.history),
                                    Page::Actions => {
                                        let cfg = self.client_config();
                                        pages::actions::show(ui, &mut self.actions, &self.rt, &cfg)
                                    }
                                    Page::Checklists => pages::checklists::show(ui, &mut self.checklists),
                                    Page::Earnings => pages::earnings::show(
                                        ui,
                                        &mut self.config,
                                        &self.state,
                                        self.history.sessions(),
                                        &mut self.earnings,
                                    ),
                                    Page::Hangar => {
                                        let running = self.session_summary();
                                        let sample = self.history.is_sample();
                                        pages::hangar::show(ui, &self.state, &running, self.history.sessions(), sample)
                                    }
                                    Page::Performance => pages::performance::show(ui, &self.state),
                                    Page::Settings => {
                                        let remote = self.remote_info();
                                        request = pages::settings::show(
                                            ui,
                                            &mut self.config,
                                            &mut self.state,
                                            &self.status,
                                            &self.updates.state,
                                            &remote,
                                            &mut self.settings,
                                        )
                                    }
                                    Page::Journal | Page::EdgeHud | Page::Deck | Page::Hub => {}
                                }
                                ui.add_space(16.0);
                            });
                    }
                }
            });

        if std::mem::take(&mut self.session.reset_requested) {
            self.restart_session();
        }
        if std::mem::take(&mut self.actions.favorites_dirty) {
            self.save_favorites();
        }
        if let Some(req) = self.history.logbook_request.take() {
            self.open_logbook(req);
        }
        if std::mem::take(&mut self.settings.check_update) {
            self.updates.check(&ctx);
        }
        self.setup.open |= std::mem::take(&mut self.settings.open_setup);
        self.handle_report(now);
        if std::mem::take(&mut self.settings.new_code) {
            self.renew_code();
        }
        self.auto_save(now, false);
        if std::mem::take(&mut self.settings.test_sound) {
            self.announce(sc_core::AlertKind::HullCritical);
        }
        let live = self.offline || (self.status == ConnectionStatus::Connected && !self.state.is_stale(now));
        if self.config.alerts_enabled && live {
            alert_overlay::show(&ctx, &mut self.state.alerts, 74.0, edge, now);
        }

        match request {
            Some(ConnectionRequest::Connect) => self.connect(),
            Some(ConnectionRequest::Disconnect) => self.disconnect(),
            None => {}
        }

        // Smooth HUD animations (~20 fps) without burning CPU.
        ctx.request_repaint_after(Duration::from_millis(50));
    }
}

/// Connection status; opens the assistant while something is wrong.
fn status_pill(ui: &mut Ui, text: &str, color: Color32, hint: &str, problem: bool) -> bool {
    let r = widgets::pill(ui, text, color).on_hover_text(hint);
    problem && r.interact(Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand).clicked()
}

/// Notice of an internal error.
fn report_button(ui: &mut Ui) -> bool {
    let hint = tr("L'app a rencontré une erreur interne. Un rapport aiderait à la corriger.");
    widgets::hud_button(ui, tr("Signaler"), theme::warn()).on_hover_text(hint).clicked()
}

/// Notice of a new version: opens the download page.
fn update_button(ui: &mut Ui, version: &str) {
    let label = trf!("Mise à jour {version}", "Update {version}");
    if widgets::hud_button(ui, &label, theme::good()).on_hover_text(tr("Ouvrir la page de téléchargement")).clicked() {
        ui.ctx().open_url(egui::OpenUrl::new_tab(update::RELEASES));
    }
}

/// Small "LABEL / value" chip for the top bar (laid out right-to-left), painted manually
/// so it never wraps.
fn chip(ui: &mut Ui, label: &str, value: &str, color: Color32) {
    let lg = ui.painter().layout_no_wrap(label.to_uppercase(), theme::font_bold(11.0), theme::muted());
    let vg = ui.painter().layout_no_wrap(value.to_owned(), theme::font_mono(15.0), color);
    let w = lg.size().x.max(vg.size().x);
    let h = lg.size().y + vg.size().y;
    let (r, _) = ui.allocate_exact_size(Vec2::new(w, h), Sense::hover());
    let p = ui.painter();
    p.galley(Pos2::new(r.right() - lg.size().x, r.top()), lg, theme::muted());
    p.galley(Pos2::new(r.right() - vg.size().x, r.top() + h - vg.size().y), vg, color);
    chip_sep(ui);
}

fn chip_sep(ui: &mut Ui) {
    let (r, _) = ui.allocate_exact_size(Vec2::new(1.0, 30.0), Sense::hover());
    ui.painter().line_segment([r.center_top(), r.center_bottom()], Stroke::new(1.0, theme::line()));
}

/// Hexagonal emblem with a rotating inner arc.
fn paint_emblem(ui: &Ui, r: Rect) {
    let p = ui.painter();
    let c = r.center();
    let rad = r.width() * 0.48;
    let hex: Vec<Pos2> = (0..6)
        .map(|i| {
            let a = (60.0 * i as f32 - 90.0).to_radians();
            c + Vec2::new(a.cos(), a.sin()) * rad
        })
        .collect();
    p.add(egui::Shape::convex_polygon(hex.clone(), theme::alpha(theme::primary(), 0.10), Stroke::new(1.5, theme::primary())));
    let t = ui.input(|i| i.time) as f32;
    let arc: Vec<Pos2> = (0..=20)
        .map(|i| {
            let a = t * 1.2 + (i as f32 / 20.0) * 4.0;
            c + Vec2::new(a.cos(), a.sin()) * rad * 0.55
        })
        .collect();
    p.add(egui::Shape::line(arc, Stroke::new(2.0, theme::accent())));
    p.circle_filled(c, 2.5, theme::text_bright());
}

impl eframe::App for App {
    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.tick(ctx, Instant::now());
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        self.draw(ui);
    }

    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        theme::bg_deep().to_normalized_gamma_f32()
    }
}

impl Drop for App {
    fn drop(&mut self) {
        self.auto_save(Instant::now(), true);
        self.archive_session();
        if let Some(h) = self.handle.take() {
            h.shutdown();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_report_holds_no_secret() {
        let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
        let mut app = App::with_context(egui::Context::default(), rt, false, false);
        app.prober.last = Some(Default::default());
        app.config.passphrase = "Hush-Hush-42".into();
        app.config.remote_code = "ABCDEFGHJKLM".into();
        app.config.uec_goal_name = "my own plan".into();
        app.settings.report.note = "typed Hush-Hush-42 as MockPilot".into();
        let mut sim = sc_mock::Simulator::new(1);
        for i in 0..1200 {
            app.state.ingest(sim.frame(Duration::from_millis(50 * i)), Instant::now());
        }
        let name = data::actor_state(&app.state).unwrap().player_name.clone();
        let text = app.report(Instant::now());
        assert!(!name.is_empty() && text.contains("Phrase secrète renseignée : oui"), "{text}");
        for no in ["Hush", "ABCDEFGHJKLM", "my own plan", name.as_str(), "Stanton"] {
            assert!(!text.contains(no), "{no} in {text}");
        }
    }

    #[test]
    fn a_screen_only_reaches_the_allowed_keys_of_the_hub() {
        let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
        let mut app = App::with_context(egui::Context::default(), rt, false, false);
        app.actions.set_actions(sc_mock::actions::triggerable_actions());
        assert!(!app.screen_may_send("v_lights", false), "actions are off by default");
        app.config.remote_actions = true;
        assert!(app.screen_may_send("v_lights", false));
        assert!(!app.screen_may_send("v_eject", true), "not on the hub");
        let eject = sc_core::hub::HubModule::Action("v_eject".into());
        app.config.hub_pages[0].items.push(sc_core::hub::HubItem::new(eject));
        assert!(!app.screen_may_send("v_eject", false), "must be held");
        assert!(app.screen_may_send("v_eject", true));
    }

    #[test]
    fn f9_switches_mode_and_keeps_the_matching_page() {
        let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
        let app = App::with_context(egui::Context::default(), rt, false, false);
        let mut h = egui_kittest::Harness::builder()
            .with_size(Vec2::new(1280.0, 800.0))
            .with_context_setup(theme::apply)
            .build_ui_state(|ui, app: &mut App| app.draw(ui), app);
        h.state_mut().set_page(Page::Actions);
        h.step();
        for (edge, page) in [(true, Page::Deck), (false, Page::Actions)] {
            h.key_press(egui::Key::F9);
            h.step();
            h.step();
            assert_eq!(h.state().is_edge(), edge);
            assert_eq!(h.state().page(), page);
        }
        // Pages that exist in both modes stay open.
        h.state_mut().set_page(Page::History);
        h.key_press(egui::Key::F9);
        h.step();
        h.step();
        assert_eq!(h.state().page(), Page::History);
    }
}
