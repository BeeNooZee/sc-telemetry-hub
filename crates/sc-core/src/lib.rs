//! Aggregates raw telemetry frames into UI-ready state + session analytics.
//!
//! CONTRACT (used by `app` — do not change public fields/signatures without updating the app):
//! [`TelemetryState`], [`SessionStats`], [`History`], [`EventLogEntry`], [`EventKind`],
//! [`AppConfig`], [`FrameRate`].

use std::collections::VecDeque;
use std::time::{Duration, Instant};

use sc_proto::TelemetryStreamResponse;
use serde::{Deserialize, Serialize};

mod alerts;
mod archive;
pub mod checklist;
pub mod contracts;
pub mod hub;
pub mod fmt;
pub mod i18n;
mod logger;
mod state;
#[cfg(test)]
mod tests;

pub use alerts::{Alert, AlertKind, AlertMonitor, AlertRule, AlertRules, AlertSeverity, ThresholdSpec};
pub use archive::{goal_eta_s, vehicle_totals, weekly, HistoryTotals, SessionArchive, VehicleTotals, WeekTotals};
pub use logger::SessionLogger;
pub use state::{ContractRecord, SessionSummary, VehicleStats};

/// Persisted user configuration (TOML in the OS config dir, e.g.
/// %APPDATA%\sc-telemetry-hub\config.toml).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct AppConfig {
    pub endpoint: String,
    pub passphrase: String,
    /// Connect automatically at startup
    pub auto_connect: bool,
    /// The first launch assistant was closed once
    pub setup_done: bool,
    /// Seconds of history kept for charts
    pub history_seconds: u32,
    /// Write a JSONL session log of notable events
    pub session_log_enabled: bool,
    /// UI: always on top window (for a second screen / overlay)
    pub always_on_top: bool,
    /// UI layout: standard window or the Corsair Xeneon Edge (2560x720 touch) layout
    pub display_mode: DisplayMode,
    /// Show live alerts over every page
    pub alerts_enabled: bool,
    /// Play a sound when an alert is raised
    pub alert_sound: bool,
    /// Alert volume, 0-100
    pub alert_volume: u32,
    /// Say the name of each new alert out loud
    pub alert_voice: bool,
    pub language: i18n::Lang,
    pub theme: ThemeId,
    /// Main and highlight colors of the custom theme (RGB)
    pub custom_primary: [u8; 3],
    pub custom_accent: [u8; 3],
    /// Animated starfield and scan line behind the panels
    pub background_fx: bool,
    /// Opaque panels and brighter secondary texts
    pub high_contrast: bool,
    /// Action ids pinned at the top of the action pages, in the order they were added
    pub favorite_actions: Vec<String>,
    /// Balance the player saves up to (0 = no goal), and what for
    pub uec_goal: i64,
    pub uec_goal_name: String,
    /// Look for a newer release on GitHub at startup
    pub check_updates: bool,
    /// Alerts changed by the player
    pub alert_rules: AlertRules,
    /// Pages of the customizable hub
    pub hub_pages: Vec<hub::HubPage>,
    /// Local network screen: off until the player turns it on
    pub remote_enabled: bool,
    /// Let the paired screens send the actions placed on the hub
    pub remote_actions: bool,
    pub remote_port: u16,
    /// Secret that pairs a screen (created at first use)
    pub remote_code: String,
    /// Screens seen so far, each with its own page
    pub remote_screens: Vec<hub::Screen>,
}

/// Color theme. The layout and the shapes are the same for all of them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ThemeId {
    /// Cyan and amber: the original look.
    #[default]
    Holo,
    Amber,
    Emerald,
    Platinum,
    Nebula,
    Abyss,
    /// Colors picked by the player.
    Custom,
}

/// UI layout preset.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DisplayMode {
    /// Desktop window with a side navigation.
    #[default]
    Standard,
    /// Corsair Xeneon Edge: 14.5" 2560x720 (32:9) touchscreen, horizontal touch tabs.
    XeneonEdge,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            endpoint: sc_proto::DEFAULT_ENDPOINT.to_string(),
            passphrase: String::new(),
            auto_connect: true,
            setup_done: false,
            history_seconds: 300,
            session_log_enabled: true,
            always_on_top: false,
            display_mode: DisplayMode::Standard,
            alerts_enabled: true,
            alert_sound: true,
            alert_volume: 50,
            alert_voice: false,
            language: i18n::Lang::Fr,
            theme: ThemeId::Holo,
            custom_primary: [62, 230, 255],
            custom_accent: [255, 178, 62],
            background_fx: true,
            high_contrast: false,
            favorite_actions: Vec::new(),
            uec_goal: 0,
            uec_goal_name: String::new(),
            check_updates: true,
            alert_rules: AlertRules::default(),
            hub_pages: hub::default_pages(),
            remote_enabled: false,
            remote_actions: false,
            remote_port: 2950,
            remote_code: String::new(),
            remote_screens: Vec::new(),
        }
    }
}

impl AppConfig {
    pub fn path() -> Option<std::path::PathBuf> {
        project_dirs().map(|d| d.config_dir().join("config.toml"))
    }
    /// Missing/corrupt file -> Default.
    pub fn load() -> Self {
        match Self::path() {
            Some(p) => Self::load_from(&p),
            None => {
                tracing::warn!("no config directory available, using default config");
                Self::default()
            }
        }
    }
    pub fn save(&self) -> anyhow::Result<()> {
        let p = Self::path().ok_or_else(|| anyhow::anyhow!("no config directory available"))?;
        self.save_to(&p)
    }
    /// Load from an explicit path. Missing/corrupt file -> Default (corrupt logs a warning).
    pub fn load_from(path: &std::path::Path) -> Self {
        match std::fs::read_to_string(path) {
            Ok(text) => match toml::from_str::<AppConfig>(&text) {
                Ok(cfg) => cfg,
                Err(e) => {
                    // The full error quotes the file, which holds the passphrase.
                    tracing::warn!("corrupt config {}: {}; using defaults", path.display(), e.message());
                    Self::default()
                }
            },
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Self::default(),
            Err(e) => {
                tracing::warn!("cannot read config {}: {e}; using defaults", path.display());
                Self::default()
            }
        }
    }
    /// Save to an explicit path, creating parent directories.
    pub fn save_to(&self, path: &std::path::Path) -> anyhow::Result<()> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        std::fs::write(path, toml::to_string_pretty(self)?)?;
        Ok(())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum EventKind {
    /// Raw GameEvent from the stream (spawn, death, seat, respawn, downed)
    Game,
    /// Derived: location change, jurisdiction, armistice zone in/out
    Location,
    /// Derived: QT start/arrive, master mode change, gear, shields down, hull damage...
    Vehicle,
    /// Derived: UEC balance change, crime stat change, contract updates
    Economy,
    /// Derived: low oxygen/health/temperature, hunger/thirst thresholds
    Vitals,
    /// Connection / game state (menu, loading, in game, shard change)
    System,
}

/// Milestones of the flight log.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EventTag {
    Arrival,
    VehicleEnter,
    VehicleExit,
    TakeOff,
    Landing,
    JumpStart,
    JumpEnd,
    /// Shields or hull going down
    Damage,
    Downed,
    Death,
    Respawn,
    ContractStart,
    ContractDone,
    Money,
    Crime,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EventLogEntry {
    pub at: chrono::DateTime<chrono::Local>,
    pub kind: EventKind,
    /// Milestones shown in the flight log.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tag: Option<EventTag>,
    pub message: String,
}

/// Ring buffer of (seconds since session start, value).
#[derive(Debug, Clone, Default)]
pub struct History {
    pub points: VecDeque<[f64; 2]>,
}

impl History {
    pub fn push(&mut self, t: f64, v: f64, max_age_s: f64) {
        if !v.is_finite() || !t.is_finite() {
            return;
        }
        self.points.push_back([t, v]);
        let cutoff = t - max_age_s;
        while self.points.front().is_some_and(|p| p[0] < cutoff) {
            self.points.pop_front();
        }
    }
    pub fn clear(&mut self) {
        self.points.clear();
    }
    pub fn len(&self) -> usize {
        self.points.len()
    }
    pub fn is_empty(&self) -> bool {
        self.points.is_empty()
    }
    /// (min, max) of the values, None if empty.
    pub fn min_max(&self) -> Option<(f64, f64)> {
        self.points.iter().fold(None, |acc, p| match acc {
            None => Some((p[1], p[1])),
            Some((lo, hi)) => Some((lo.min(p[1]), hi.max(p[1]))),
        })
    }
    pub fn as_vec(&self) -> Vec<[f64; 2]> { self.points.iter().copied().collect() }
    pub fn last(&self) -> Option<f64> { self.points.back().map(|p| p[1]) }
}

#[derive(Debug, Clone, Default)]
pub struct FrameRate {
    /// Measured frames per second of the telemetry stream
    pub hz: f64,
    /// Frames lost (gaps in header.sequence)
    pub dropped: u64,
    pub total: u64,
}

#[derive(Debug, Clone, Default)]
pub struct SessionStats {
    pub started: Option<Instant>,
    pub uec_start: Option<i64>,
    pub uec_current: Option<i64>,
    /// uec_current - uec_start
    pub uec_delta: i64,
    /// Average earnings per hour over the session
    pub uec_per_hour: f64,
    pub deaths: u32,
    pub downs: u32,
    pub respawns: u32,
    pub quantum_jumps: u32,
    pub time_in_quantum: Duration,
    pub time_in_vehicle: Duration,
    pub time_on_foot: Duration,
    pub time_eva: Duration,
    /// Approx distance flown, integrated from vehicle speed (meters)
    pub distance_flown_m: f64,
    pub max_speed: f32,
    pub max_g: f32,
    pub contracts_completed: u32,
    pub max_crime_stat: u32,
    /// Distinct location display names visited, in order
    pub locations_visited: Vec<String>,
    pub vehicles_used: Vec<String>,
    /// Per-vehicle detail, in order of first use
    pub vehicles: Vec<VehicleStats>,
    /// Contracts finished, oldest first
    pub contracts: Vec<ContractRecord>,
    /// Wall-clock time the session started (same moment as `started`)
    pub started_at: Option<chrono::DateTime<chrono::Local>>,
}

#[derive(Debug, Default)]
pub struct TelemetryState {
    /// Latest frame, stored as received. Sub-frames are partial: an absent `vehicle`
    /// means "not controlling a vehicle", absent `actor` means "no local player", etc.
    pub latest: Option<TelemetryStreamResponse>,
    pub last_frame_at: Option<Instant>,
    pub rate: FrameRate,
    pub session: SessionStats,
    pub events: VecDeque<EventLogEntry>,
    // Charts
    pub speed: History,
    pub altitude: History,
    pub g_force: History,
    pub shields: History,
    pub hull: History,
    pub health: History,
    pub oxygen: History,
    pub heart_rate: History,
    pub body_temp: History,
    pub uec: History,
    pub fps: History,
    pub ping: History,
    pub server_fps: History,
    pub history_seconds: f64,
    /// Last known details of the tracked contract. The stream only sends details once per
    /// revision, so this keeps them; cleared when the player stops tracking a contract.
    pub contract: Option<sc_proto::ContractDetails>,
    /// Distance of the current quantum jump: the longest remaining distance seen since it started.
    pub qt_distance_m: Option<f64>,
    /// Conditions that need the player's attention right now.
    pub alerts: AlertMonitor,
    /// Events added since the last `drain_new_events` call (bounded).
    pending_events: Vec<EventLogEntry>,
    tracker: state::Tracker,
}

pub(crate) fn project_dirs() -> Option<directories::ProjectDirs> {
    directories::ProjectDirs::from("", "", "sc-telemetry-hub")
}
