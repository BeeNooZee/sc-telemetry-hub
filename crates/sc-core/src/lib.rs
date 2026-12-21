//! Aggregates raw telemetry frames into UI-ready state + session analytics.
//!
//! CONTRACT (used by `app` — do not change public fields/signatures without updating the app):
//! [`TelemetryState`], [`SessionStats`], [`History`], [`EventLogEntry`], [`EventKind`],
//! [`AppConfig`], [`FrameRate`].

use std::collections::VecDeque;
use std::time::{Duration, Instant};

use sc_proto::TelemetryStreamResponse;
use serde::{Deserialize, Serialize};

/// Persisted user configuration (TOML in the OS config dir, e.g.
/// %APPDATA%\sc-telemetry-hub\config.toml).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct AppConfig {
    pub endpoint: String,
    pub passphrase: String,
    /// Connect automatically at startup
    pub auto_connect: bool,
    /// Seconds of history kept for charts
    pub history_seconds: u32,
    /// Write a JSONL session log of notable events
    pub session_log_enabled: bool,
    /// UI: always on top window (for a second screen / overlay)
    pub always_on_top: bool,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            endpoint: sc_proto::DEFAULT_ENDPOINT.to_string(),
            passphrase: String::new(),
            auto_connect: true,
            history_seconds: 300,
            session_log_enabled: true,
            always_on_top: false,
        }
    }
}

impl AppConfig {
    pub fn path() -> Option<std::path::PathBuf> { todo!("agent: core") }
    /// Missing/corrupt file -> Default.
    pub fn load() -> Self { todo!("agent: core") }
    pub fn save(&self) -> anyhow::Result<()> { todo!("agent: core") }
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

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EventLogEntry {
    pub at: chrono::DateTime<chrono::Local>,
    pub kind: EventKind,
    pub message: String,
}

/// Ring buffer of (seconds since session start, value).
#[derive(Debug, Clone, Default)]
pub struct History {
    pub points: VecDeque<[f64; 2]>,
}

impl History {
    pub fn push(&mut self, t: f64, v: f64, max_age_s: f64) { let _ = (t, v, max_age_s); todo!("agent: core") }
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
}

#[derive(Debug, Default)]
pub struct TelemetryState {
    /// Latest full frame (sub-frames are kept from the last frame that contained them,
    /// see `last_vehicle_at` etc. to know staleness)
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
}

impl TelemetryState {
    pub fn new(history_seconds: u32) -> Self { let _ = history_seconds; todo!("agent: core") }
    /// Feed one frame. Updates latest, histories, session stats and derived events.
    pub fn ingest(&mut self, frame: TelemetryStreamResponse, now: Instant) { let _ = (frame, now); todo!("agent: core") }
    /// Add a system/info event (e.g. connection status changes from the app).
    pub fn push_event(&mut self, kind: EventKind, message: impl Into<String>) { let _ = (kind, message); todo!("agent: core") }
    /// True if no frame for > 2 s.
    pub fn is_stale(&self, now: Instant) -> bool { let _ = now; todo!("agent: core") }
    /// Reset session stats (keeps latest frame).
    pub fn reset_session(&mut self) { todo!("agent: core") }
    /// Export the session summary + event log as JSON to `path`.
    pub fn export_session(&self, path: &std::path::Path) -> anyhow::Result<()> { let _ = path; todo!("agent: core") }
}
