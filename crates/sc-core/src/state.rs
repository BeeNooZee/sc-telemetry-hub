//! `TelemetryState` implementation: frame ingestion, frame rate, session stats, derived events.

use crate::i18n::tr;
use crate::trf;
use std::collections::{HashMap, HashSet, VecDeque};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

use sc_proto::{
    ContractDetails,
    game_event::GameEventType, ActorLocomotionState, GameState, Gauge, QuantumTravelState,
    TelemetryStreamResponse, VehicleComponentDeploymentState, VehicleState,
};

use crate::fmt::{fmt_decimal, fmt_uec, fmt_uec_delta, label_game_state, label_master_mode};
use crate::{EventKind, EventLogEntry, EventTag, History, SessionStats, TelemetryState};

/// Max entries kept in `TelemetryState::events`.
pub const MAX_EVENTS: usize = 500;
/// Max entries buffered for `drain_new_events` if the app never drains.
const MAX_PENDING: usize = 2_000;
/// No frame for longer than this -> stale.
const STALE_AFTER: Duration = Duration::from_secs(2);
/// Minimum interval between two history samples (~10 Hz).
const SAMPLE_INTERVAL_S: f64 = 0.099;
/// dt clamp for distance integration.
const MAX_DT_DISTANCE: f64 = 0.5;
/// dt clamp for time accumulation.
const MAX_DT_TIME: f64 = 2.0;
/// Vehicle must be absent this long before we log "left vehicle" (absorbs flicker).
const VEHICLE_EXIT_DEBOUNCE: Duration = Duration::from_secs(1);
/// A contract that stops being tracked counts as completed if UEC rises within this window.
const CONTRACT_PAYOUT_WINDOW: Duration = Duration::from_secs(15);
/// uec_per_hour is only computed after this much session time.
const MIN_RATE_DURATION: Duration = Duration::from_secs(60);
/// A death this soon after leaving a vehicle is attributed to it.
const DEATH_ABOARD: Duration = Duration::from_secs(5);

/// Threshold alarm with hysteresis.
#[derive(Debug, Default, Clone, Copy)]
pub(crate) struct Alarm {
    active: bool,
}

impl Alarm {
    /// Triggers when `v < on`, clears when `v > off`. Returns Some(true) on trigger.
    fn below(&mut self, v: f32, on: f32, off: f32) -> Option<bool> {
        if !self.active && v < on {
            self.active = true;
            Some(true)
        } else if self.active && v > off {
            self.active = false;
            Some(false)
        } else {
            None
        }
    }
    /// Triggers when `v > on`, clears when `v < off`.
    fn above(&mut self, v: f32, on: f32, off: f32) -> Option<bool> {
        self.below(-v, -on, -off)
    }
}

/// Internal transition-tracking state.
#[derive(Debug, Default)]
pub(crate) struct Tracker {
    t0: Option<Instant>,
    last_processed: Option<Instant>,
    last_sample_t: Option<f64>,
    last_seq: Option<u64>,
    arrivals: VecDeque<Instant>,

    game_state: Option<i32>,
    shard: Option<String>,

    location: Option<String>,
    jurisdiction: Option<Option<String>>,
    armistice: Option<bool>,

    in_vehicle: bool,
    vehicle_name: Option<String>,
    vehicle_absent_since: Option<Instant>,
    master_mode: Option<i32>,
    qt_state: Option<i32>,
    qt_destination: Option<String>,
    gear: Option<i32>,
    landed: Option<bool>,
    /// Last vehicle controlled and when, to attribute a death.
    last_vehicle: Option<(String, Instant)>,
    shields_low: Alarm,
    hull_band: u8,

    uec: Option<i64>,
    crime: Option<u32>,

    contract_key: Option<String>,
    objective: Option<String>,
    completed_contracts: HashSet<String>,
    /// When the tracked contract was last picked.
    contract_since: Option<Instant>,
    /// Seconds already spent on contracts that were tracked before another one.
    contract_time: HashMap<String, f64>,
    /// Index in `session.contracts` of a finished contract still waiting for its payout.
    unpaid: Option<(usize, Instant)>,
    /// Key, details, when it stopped being tracked.
    untracked_contract: Option<(String, ContractDetails, Instant)>,

    health_low: Alarm,
    oxygen_low: Alarm,
    hunger_low: Alarm,
    thirst_low: Alarm,
    temp_low: Alarm,
    temp_high: Alarm,
    overdose: Alarm,
    radiation: Alarm,
    breathable: Option<bool>,
}

impl Tracker {
    fn reset_vehicle(&mut self) {
        self.master_mode = None;
        self.qt_state = None;
        self.qt_destination = None;
        self.gear = None;
        self.landed = None;
        self.shields_low = Alarm::default();
        self.hull_band = 0;
    }
}

/// What was done with one vehicle.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct VehicleStats {
    pub name: String,
    pub manufacturer: String,
    /// Time at the controls, quantum travel included
    pub time_s: f64,
    pub quantum_s: f64,
    /// Quantum travel included
    pub distance_m: f64,
    /// Quantum travel excluded
    pub max_speed: f32,
    pub max_g: f32,
    pub quantum_jumps: u32,
    pub landings: u32,
    pub deaths: u32,
}

/// A contract finished during the session.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ContractRecord {
    pub at: Option<chrono::DateTime<chrono::Local>>,
    pub title: String,
    /// Balance increase seen right after the end; None if there was none.
    pub payout: Option<i64>,
    /// Time during which it was tracked
    pub duration_s: f64,
    /// Id of the contract in the game, the same each time it is done; empty in old records
    #[serde(skip_serializing_if = "String::is_empty")]
    pub contract_id: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub giver: String,
}

/// Serializable summary of [`SessionStats`] (durations in seconds).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SessionSummary {
    pub started_at: Option<chrono::DateTime<chrono::Local>>,
    pub duration_s: f64,
    pub uec_start: Option<i64>,
    pub uec_current: Option<i64>,
    pub uec_delta: i64,
    pub uec_per_hour: f64,
    pub deaths: u32,
    pub downs: u32,
    pub respawns: u32,
    pub quantum_jumps: u32,
    pub time_in_quantum_s: f64,
    pub time_in_vehicle_s: f64,
    pub time_on_foot_s: f64,
    pub time_eva_s: f64,
    pub distance_flown_m: f64,
    pub max_speed: f32,
    pub max_g: f32,
    pub contracts_completed: u32,
    pub max_crime_stat: u32,
    pub locations_visited: Vec<String>,
    pub vehicles_used: Vec<String>,
    pub vehicles: Vec<VehicleStats>,
    pub contracts: Vec<ContractRecord>,
}

#[derive(Serialize)]
struct SessionExport<'a> {
    exported_at: chrono::DateTime<chrono::Local>,
    summary: SessionSummary,
    events: Vec<&'a EventLogEntry>,
}

impl SessionStats {
    /// Stats of a vehicle, created on first use.
    fn vehicle_mut(&mut self, name: &str) -> &mut VehicleStats {
        let i = self.vehicles.iter().position(|v| v.name == name).unwrap_or_else(|| {
            self.vehicles.push(VehicleStats { name: name.to_string(), ..Default::default() });
            self.vehicles.len() - 1
        });
        &mut self.vehicles[i]
    }

    /// Session duration so far (zero if not started).
    pub fn duration(&self, now: Instant) -> Duration {
        self.started
            .map(|s| now.saturating_duration_since(s))
            .unwrap_or_default()
    }

    pub fn summary(&self, now: Instant) -> SessionSummary {
        SessionSummary {
            started_at: self.started_at,
            duration_s: self.duration(now).as_secs_f64(),
            uec_start: self.uec_start,
            uec_current: self.uec_current,
            uec_delta: self.uec_delta,
            uec_per_hour: self.uec_per_hour,
            deaths: self.deaths,
            downs: self.downs,
            respawns: self.respawns,
            quantum_jumps: self.quantum_jumps,
            time_in_quantum_s: self.time_in_quantum.as_secs_f64(),
            time_in_vehicle_s: self.time_in_vehicle.as_secs_f64(),
            time_on_foot_s: self.time_on_foot.as_secs_f64(),
            time_eva_s: self.time_eva.as_secs_f64(),
            distance_flown_m: self.distance_flown_m,
            max_speed: self.max_speed,
            max_g: self.max_g,
            contracts_completed: self.contracts_completed,
            max_crime_stat: self.max_crime_stat,
            locations_visited: self.locations_visited.clone(),
            vehicles_used: self.vehicles_used.clone(),
            vehicles: self.vehicles.clone(),
            contracts: self.contracts.clone(),
        }
    }
}

fn ratio(g: &Gauge) -> Option<f32> {
    (g.max > 0.0).then(|| g.current / g.max)
}

fn pct(r: f32) -> String {
    format!("{} %", (r * 100.0).round() as i64)
}

fn push_unique(v: &mut Vec<String>, s: &str) {
    if !s.is_empty() && !v.iter().any(|x| x == s) {
        v.push(s.to_string());
    }
}

fn vehicle_display_name(v: &VehicleState) -> String {
    if v.name.is_empty() {
        v.class_name.clone()
    } else {
        v.name.clone()
    }
}

impl TelemetryState {
    pub fn new(history_seconds: u32) -> Self {
        Self {
            history_seconds: f64::from(history_seconds.max(1)),
            ..Default::default()
        }
    }

    /// Add a system/info event (e.g. connection status changes from the app).
    pub fn push_event(&mut self, kind: EventKind, message: impl Into<String>) {
        self.push(kind, None, message);
    }

    fn push_tagged(&mut self, kind: EventKind, tag: EventTag, message: impl Into<String>) {
        self.push(kind, Some(tag), message);
    }

    fn push(&mut self, kind: EventKind, tag: Option<EventTag>, message: impl Into<String>) {
        let entry = EventLogEntry {
            at: chrono::Local::now(),
            kind,
            tag,
            message: message.into(),
        };
        tracing::debug!(?kind, "{}", entry.message);
        self.events.push_back(entry.clone());
        while self.events.len() > MAX_EVENTS {
            self.events.pop_front();
        }
        self.pending_events.push(entry);
        if self.pending_events.len() > MAX_PENDING {
            let excess = self.pending_events.len() - MAX_PENDING;
            self.pending_events.drain(..excess);
        }
    }

    /// Events added since the previous call (oldest first), for logging/notifications.
    pub fn drain_new_events(&mut self) -> Vec<EventLogEntry> {
        std::mem::take(&mut self.pending_events)
    }

    /// True if no frame for > 2 s.
    pub fn is_stale(&self, now: Instant) -> bool {
        match self.last_frame_at {
            Some(t) => now.saturating_duration_since(t) > STALE_AFTER,
            None => true,
        }
    }

    /// Seconds elapsed on the history time axis (0 before the first frame).
    pub fn chart_time(&self, now: Instant) -> f64 {
        self.tracker
            .t0
            .map(|t0| now.saturating_duration_since(t0).as_secs_f64())
            .unwrap_or(0.0)
    }

    /// Reset session stats (keeps latest frame).
    pub fn reset_session(&mut self) {
        let now = Instant::now();
        let prev = std::mem::take(&mut self.session);
        self.events.clear();
        self.pending_events.clear();
        for h in self.histories_mut() {
            h.clear();
        }
        let tr = &mut self.tracker;
        tr.t0 = None;
        tr.last_sample_t = None;
        tr.completed_contracts.clear();
        tr.contract_time.clear();
        tr.contract_since = tr.contract_since.map(|_| now);
        tr.untracked_contract = None;
        tr.unpaid = None;
        tr.last_vehicle = None;
        // Restart the session immediately if we are in game.
        if tr.game_state == Some(GameState::InGame as i32) {
            self.session.started = Some(now);
            self.session.started_at = Some(chrono::Local::now());
            self.session.uec_start = prev.uec_current.filter(|&u| u != 0);
            self.session.uec_current = prev.uec_current;
        }
        if let Some(loc) = tr.location.clone() {
            self.session.locations_visited.push(loc);
        }
        if tr.in_vehicle {
            if let Some(v) = tr.vehicle_name.clone() {
                self.session.vehicles_used.push(v);
            }
        }
        // Current contract (if already complete) must not be counted again.
        if let (Some(c), Some(key)) = (&self.contract, &self.tracker.contract_key) {
            if c.objectives_total > 0 && c.objectives_completed >= c.objectives_total {
                self.tracker.completed_contracts.insert(key.clone());
            }
        }
    }

    /// Export the session summary + event log as JSON to `path`.
    pub fn export_session(&self, path: &std::path::Path) -> anyhow::Result<()> {
        let export = SessionExport {
            exported_at: chrono::Local::now(),
            summary: self.session.summary(Instant::now()),
            events: self.events.iter().collect(),
        };
        if let Some(parent) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
            std::fs::create_dir_all(parent)?;
        }
        std::fs::write(path, serde_json::to_string_pretty(&export)?)?;
        Ok(())
    }

    fn histories_mut(&mut self) -> [&mut History; 13] {
        [
            &mut self.speed,
            &mut self.altitude,
            &mut self.g_force,
            &mut self.shields,
            &mut self.hull,
            &mut self.health,
            &mut self.oxygen,
            &mut self.heart_rate,
            &mut self.body_temp,
            &mut self.uec,
            &mut self.fps,
            &mut self.ping,
            &mut self.server_fps,
        ]
    }

    /// Feed one frame. Updates latest, histories, session stats and derived events.
    pub fn ingest(&mut self, frame: TelemetryStreamResponse, now: Instant) {
        let was_stale = self.is_stale(now);
        self.last_frame_at = Some(now);

        // --- sequence / dropped frames ---
        if let Some(h) = &frame.header {
            let seq = h.sequence;
            match self.tracker.last_seq {
                // Same frame sent again: nothing new.
                Some(p) if seq == p => return,
                Some(p) if seq > p => {
                    // Gaps across a stall/reconnect are not counted as drops.
                    if !was_stale {
                        self.rate.dropped += seq - p - 1;
                    }
                }
                Some(_) => {
                    self.push_event(
                        EventKind::System,
                        tr("Flux de télémétrie réinitialisé (redémarrage du jeu ?)"),
                    );
                }
                None => {}
            }
            self.tracker.last_seq = Some(seq);
        }

        // --- frame rate (1 s sliding window) ---
        self.rate.total += 1;
        let arr = &mut self.tracker.arrivals;
        arr.push_back(now);
        while arr
            .front()
            .is_some_and(|&t| now.saturating_duration_since(t) > Duration::from_secs(1))
        {
            arr.pop_front();
        }
        if arr.len() >= 2 {
            let span = now.saturating_duration_since(arr[0]).as_secs_f64();
            if span > 0.0 {
                self.rate.hz = (arr.len() - 1) as f64 / span;
            }
        } else {
            self.rate.hz = 0.0;
        }

        // --- time base ---
        let dt = self
            .tracker
            .last_processed
            .map(|t| now.saturating_duration_since(t).as_secs_f64())
            .unwrap_or(0.0);
        self.tracker.last_processed = Some(now);
        let t0 = *self.tracker.t0.get_or_insert(now);
        let t = now.saturating_duration_since(t0).as_secs_f64();

        let in_game = self.process_game(&frame, now);
        self.process_game_events(&frame, now);
        self.process_actor(&frame, now, in_game);
        self.process_vehicle(&frame, now);
        self.track_quantum_distance(&frame);
        self.alerts.update(&frame, now);
        if self.session.started.is_some() && in_game {
            self.accumulate(&frame, dt);
        }
        self.update_rates(now);
        self.sample_histories(&frame, t);

        self.latest = Some(frame);
    }

    fn process_game(&mut self, frame: &TelemetryStreamResponse, now: Instant) -> bool {
        let Some(g) = &frame.game else {
            return self.tracker.game_state == Some(GameState::InGame as i32);
        };
        if self.tracker.game_state != Some(g.state) {
            self.tracker.game_state = Some(g.state);
            self.push_event(EventKind::System, label_game_state(g.state));
        }
        let in_game = g.state == GameState::InGame as i32;
        if in_game && self.session.started.is_none() {
            self.session.started = Some(now);
            self.session.started_at = Some(chrono::Local::now());
        }
        if let Some(d) = &g.debug {
            let shard = d
                .shard_name
                .clone()
                .filter(|s| !s.is_empty())
                .or_else(|| d.shard_id.clone().filter(|s| !s.is_empty()));
            if let Some(s) = shard {
                if self.tracker.shard.as_deref() != Some(s.as_str()) {
                    self.push_event(EventKind::System, trf!("Shard : {s}", "Shard: {s}"));
                    self.tracker.shard = Some(s);
                }
            }
        }
        in_game
    }

    fn process_game_events(&mut self, frame: &TelemetryStreamResponse, now: Instant) {
        let Some(ev) = &frame.events else { return };
        let seat = frame
            .actor
            .as_ref()
            .and_then(|a| a.state.as_ref())
            .map(|s| s.seat_name.clone())
            .unwrap_or_default();
        for e in &ev.events {
            let mut tag = None;
            let msg = match GameEventType::try_from(e.r#type) {
                Ok(GameEventType::ActorSpawn) => tr("Apparition du personnage").to_string(),
                Ok(GameEventType::ActorDead) => {
                    self.session.deaths += 1;
                    tag = Some(EventTag::Death);
                    let ship = self.tracker.last_vehicle.as_ref();
                    if let Some((name, _)) = ship.filter(|(_, at)| now.saturating_duration_since(*at) <= DEATH_ABOARD) {
                        let name = name.clone();
                        self.session.vehicle_mut(&name).deaths += 1;
                    }
                    tr("Mort du personnage").to_string()
                }
                Ok(GameEventType::ActorDowned) => {
                    self.session.downs += 1;
                    tag = Some(EventTag::Downed);
                    tr("Personnage à terre").to_string()
                }
                Ok(GameEventType::ActorRespawn) => {
                    self.session.respawns += 1;
                    tag = Some(EventTag::Respawn);
                    tr("Réapparition").to_string()
                }
                Ok(GameEventType::ActorEnterSeat) => {
                    if seat.is_empty() {
                        tr("Entrée dans un siège").to_string()
                    } else {
                        trf!("Entrée dans le siège : {seat}", "Took the seat: {seat}")
                    }
                }
                Ok(GameEventType::ActorLeaveSeat) => tr("Sortie du siège").to_string(),
                _ => trf!("Événement de jeu inconnu ({})", "Unknown game event ({})", e.r#type),
            };
            self.push(EventKind::Game, tag, msg);
        }
    }

    fn process_actor(&mut self, frame: &TelemetryStreamResponse, now: Instant, in_game: bool) {
        let Some(actor) = &frame.actor else { return };

        if let Some(st) = &actor.state {
            // Location
            if let Some(loc) = &st.location {
                if let Some(last) = loc.hierarchy.last().filter(|l| !l.display_name.is_empty()) {
                    let name = last.display_name.clone();
                    if self.tracker.location.as_deref() != Some(name.as_str()) {
                        self.push_tagged(EventKind::Location, EventTag::Arrival, trf!("Arrivée : {name}", "Arrived: {name}"));
                        push_unique(&mut self.session.locations_visited, &name);
                        self.tracker.location = Some(name);
                    }
                }
                let jur = loc
                    .jurisdiction
                    .as_ref()
                    .map(|j| j.display_name.clone())
                    .filter(|s| !s.is_empty());
                if let Some(prev) = &self.tracker.jurisdiction {
                    if *prev != jur {
                        let msg = match &jur {
                            Some(j) => trf!("Juridiction : {j}", "Jurisdiction: {j}"),
                            None => tr("Hors de toute juridiction").to_string(),
                        };
                        self.push_event(EventKind::Location, msg);
                    }
                }
                self.tracker.jurisdiction = Some(jur);
                let az = loc.armistice_zone;
                if self.tracker.armistice != Some(az) {
                    if az {
                        self.push_event(EventKind::Location, tr("Entrée en zone d'armistice"));
                    } else if self.tracker.armistice.is_some() {
                        self.push_event(EventKind::Location, tr("Sortie de la zone d'armistice"));
                    }
                    self.tracker.armistice = Some(az);
                }
            }

            // Contract (before UEC so a payout right after untracking is attributed)
            match &st.tracked_contract {
                Some(tc) => {
                    if let Some(d) = &tc.details {
                        let key = if d.contract_id.is_empty() {
                            d.title.clone()
                        } else {
                            d.contract_id.clone()
                        };
                        let unfinished = d.objectives_completed < d.objectives_total;
                        if self.tracker.contract_key.as_deref() != Some(key.as_str()) {
                            self.pause_contract(now);
                            // The id is the same each time a contract is taken: this is another run.
                            if unfinished && self.tracker.completed_contracts.remove(&key) {
                                self.tracker.contract_time.remove(&key);
                            }
                            self.push_tagged(
                                EventKind::Economy, EventTag::ContractStart,
                                trf!("Nouveau contrat suivi : {}", "New tracked contract: {}", d.title),
                            );
                            self.tracker.contract_key = Some(key.clone());
                            self.tracker.contract_since = Some(now);
                            self.tracker.objective = None;
                        } else if unfinished && self.tracker.completed_contracts.remove(&key) {
                            self.reopen_contract(d, now);
                        }
                        let obj = d
                            .current_objective
                            .as_ref()
                            .map(|o| o.text.clone())
                            .filter(|s| !s.is_empty());
                        if obj.is_some() && obj != self.tracker.objective {
                            self.push_event(
                                EventKind::Economy,
                                trf!("Objectif : {}", "Objective: {}", obj.as_deref().unwrap_or_default()),
                            );
                        }
                        if obj.is_some() {
                            self.tracker.objective = obj;
                        }
                        if d.objectives_total > 0
                            && d.objectives_completed >= d.objectives_total
                            && self.tracker.completed_contracts.insert(key.clone())
                        {
                            self.session.contracts_completed += 1;
                            self.pause_contract(now);
                            self.record_contract(&key, d, None, now);
                            self.push_tagged(
                                EventKind::Economy, EventTag::ContractDone,
                                trf!("Contrat terminé : {}", "Contract completed: {}", d.title),
                            );
                        }
                        self.contract = Some(d.clone());
                    }
                }
                None => {
                    if let Some(c) = self.contract.take() {
                        self.pause_contract(now);
                        self.tracker.contract_since = None;
                        let key = self.tracker.contract_key.take().unwrap_or_default();
                        if !self.tracker.completed_contracts.contains(&key) {
                            self.tracker.untracked_contract = Some((key, c.clone(), now));
                        }
                        self.push_event(
                            EventKind::Economy,
                            trf!("Contrat plus suivi : {}", "Contract no longer tracked: {}", c.title),
                        );
                    }
                    self.tracker.contract_key = None;
                    self.tracker.objective = None;
                }
            }

            // UEC
            let bal = st.uec_balance;
            let had_start = self.session.uec_start.is_some();
            if !had_start && in_game && bal != 0 {
                self.session.uec_start = Some(bal);
            }
            if let Some(prev) = self.tracker.uec {
                if prev != bal && had_start {
                    self.push_tagged(
                        EventKind::Economy, EventTag::Money,
                        trf!("{} (solde : {})", "{} (balance: {})", fmt_uec_delta(bal - prev), fmt_uec(bal)),
                    );
                    if bal > prev {
                        // A finished contract first, else one that has just stopped being tracked.
                        let unpaid = self.tracker.unpaid.take();
                        if let Some((i, _)) =
                            unpaid.filter(|(_, at)| now.saturating_duration_since(*at) <= CONTRACT_PAYOUT_WINDOW)
                        {
                            if let Some(c) = self.session.contracts.get_mut(i) {
                                c.payout = Some(bal - prev);
                            }
                        } else if let Some((key, details, at)) = self.tracker.untracked_contract.take() {
                            if now.saturating_duration_since(at) <= CONTRACT_PAYOUT_WINDOW
                                && self.tracker.completed_contracts.insert(key.clone())
                            {
                                self.session.contracts_completed += 1;
                                self.record_contract(&key, &details, Some(bal - prev), now);
                                let title = &details.title;
                                self.push_tagged(
                                    EventKind::Economy, EventTag::ContractDone,
                                    trf!("Contrat terminé : {title}", "Contract completed: {title}"),
                                );
                            }
                        }
                    }
                }
            }
            if self
                .tracker
                .untracked_contract
                .as_ref()
                .is_some_and(|(_, _, at)| now.saturating_duration_since(*at) > CONTRACT_PAYOUT_WINDOW)
            {
                self.tracker.untracked_contract = None;
            }
            self.tracker.uec = Some(bal);
            self.session.uec_current = Some(bal);
            if let Some(start) = self.session.uec_start {
                self.session.uec_delta = bal - start;
            }

            // Crime stat
            let cs = st.crime_stat;
            if let Some(prev) = self.tracker.crime {
                if prev != cs {
                    self.push_tagged(
                        EventKind::Economy, EventTag::Crime,
                        trf!("CrimeStat : {prev} › {cs}", "CrimeStat: {prev} › {cs}"),
                    );
                }
            }
            self.tracker.crime = Some(cs);
            self.session.max_crime_stat = self.session.max_crime_stat.max(cs);
        }

        if let Some(v) = &actor.vitals {
            if let Some(r) = v.health.as_ref().and_then(ratio) {
                if self.tracker.health_low.below(r, 0.30, 0.35) == Some(true) {
                    self.push_event(EventKind::Vitals, trf!("Santé faible ({})", "Health low ({})", pct(r)));
                }
            }
            if let Some(r) = v.oxygen.as_ref().and_then(ratio) {
                if self.tracker.oxygen_low.below(r, 0.25, 0.30) == Some(true) {
                    self.push_event(EventKind::Vitals, trf!("Oxygène faible ({})", "Oxygen low ({})", pct(r)));
                }
            }
            if let Some(r) = v.hunger.as_ref().and_then(ratio) {
                if self.tracker.hunger_low.below(r, 0.20, 0.25) == Some(true) {
                    self.push_event(EventKind::Vitals, trf!("Faim ({})", "Hunger ({})", pct(r)));
                }
            }
            if let Some(r) = v.thirst.as_ref().and_then(ratio) {
                if self.tracker.thirst_low.below(r, 0.20, 0.25) == Some(true) {
                    self.push_event(EventKind::Vitals, trf!("Soif ({})", "Thirst ({})", pct(r)));
                }
            }
            if let Some(temp) = v.body_temperature.as_ref().map(|g| g.current).filter(|&c| c != 0.0) {
                if self.tracker.temp_low.below(temp, 35.0, 35.5) == Some(true) {
                    self.push_event(
                        EventKind::Vitals,
                        trf!("Hypothermie ({} °C)", "Hypothermia ({} °C)", fmt_decimal(temp.into(), 1)),
                    );
                }
                if self.tracker.temp_high.above(temp, 39.0, 38.5) == Some(true) {
                    self.push_event(
                        EventKind::Vitals,
                        trf!("Hyperthermie ({} °C)", "Hyperthermia ({} °C)", fmt_decimal(temp.into(), 1)),
                    );
                }
            }
            if self
                .tracker
                .overdose
                .above(v.intoxication_level as f32, 2.5, 2.5)
                == Some(true)
            {
                self.push_event(EventKind::Vitals, tr("Surdose"));
            }
        }

        if let Some(env) = &actor.environment {
            let rad = env.ambient_radiation_rate;
            if self.tracker.radiation.above(rad, 1.0, 0.5) == Some(true) {
                self.push_event(
                    EventKind::Vitals,
                    trf!("Radiations élevées ({})", "High radiation ({})", fmt_decimal(rad.into(), 2)),
                );
            }
            let b = env.breathable_atmosphere;
            if let Some(prev) = self.tracker.breathable {
                if prev != b {
                    let msg = if b {
                        tr("Atmosphère respirable")
                    } else {
                        tr("Atmosphère non respirable")
                    };
                    self.push_event(EventKind::Vitals, msg);
                }
            }
            self.tracker.breathable = Some(b);
        }
    }

    /// Counts the time spent so far on the tracked contract.
    fn pause_contract(&mut self, now: Instant) {
        let tr = &mut self.tracker;
        if let (Some(key), Some(since)) = (&tr.contract_key, tr.contract_since) {
            *tr.contract_time.entry(key.clone()).or_default() += now.saturating_duration_since(since).as_secs_f64();
            tr.contract_since = Some(now);
        }
    }

    /// A contract counted as finished has objectives left, without having been dropped: either a
    /// new step showed up late, or it was taken again at once.
    fn reopen_contract(&mut self, d: &ContractDetails, now: Instant) {
        let same = |c: &ContractRecord| c.payout.is_none() && c.contract_id == d.contract_id && c.title == d.title;
        self.tracker.contract_since = Some(now);
        if self.session.contracts.last().is_some_and(same) {
            if let Some(early) = self.session.contracts.pop() {
                let key = if d.contract_id.is_empty() { &d.title } else { &d.contract_id };
                let waited = self.tracker.unpaid.take().map_or(0.0, |(_, at)| now.saturating_duration_since(at).as_secs_f64());
                self.tracker.contract_time.insert(key.clone(), early.duration_s + waited);
                self.session.contracts_completed = self.session.contracts_completed.saturating_sub(1);
            }
        }
    }

    fn record_contract(&mut self, key: &str, d: &ContractDetails, payout: Option<i64>, now: Instant) {
        self.session.contracts.push(ContractRecord {
            at: Some(chrono::Local::now()),
            title: d.title.clone(),
            payout,
            duration_s: self.tracker.contract_time.remove(key).unwrap_or_default(),
            contract_id: d.contract_id.clone(),
            giver: d.giver_name.clone(),
        });
        if payout.is_none() {
            self.tracker.unpaid = Some((self.session.contracts.len() - 1, now));
        }
    }

    fn process_vehicle(&mut self, frame: &TelemetryStreamResponse, now: Instant) {
        let Some(v) = frame.vehicle.as_ref().and_then(|f| f.state.as_ref()) else {
            if self.tracker.in_vehicle {
                let since = *self.tracker.vehicle_absent_since.get_or_insert(now);
                if now.saturating_duration_since(since) >= VEHICLE_EXIT_DEBOUNCE {
                    let name = self.tracker.vehicle_name.take().unwrap_or_default();
                    self.tracker.in_vehicle = false;
                    self.tracker.vehicle_absent_since = None;
                    self.tracker.reset_vehicle();
                    self.push_tagged(EventKind::Vehicle, EventTag::VehicleExit, trf!("Sortie du véhicule : {name}", "Left the vehicle: {name}"));
                }
            }
            return;
        };
        self.tracker.vehicle_absent_since = None;

        let name = vehicle_display_name(v);
        if !self.tracker.in_vehicle || self.tracker.vehicle_name.as_deref() != Some(name.as_str()) {
            self.tracker.reset_vehicle();
            self.tracker.in_vehicle = true;
            self.push_tagged(EventKind::Vehicle, EventTag::VehicleEnter, trf!("Véhicule : {name}", "Vehicle: {name}"));
            push_unique(&mut self.session.vehicles_used, &name);
            self.tracker.vehicle_name = Some(name.clone());
        }
        self.tracker.last_vehicle = Some((name.clone(), now));

        // Take-off and landing
        if let Some(landed) = v.flight.as_ref().and_then(|f| f.state.as_ref()).map(|s| s.is_landed) {
            match self.tracker.landed.replace(landed) {
                Some(true) if !landed => self.push_tagged(EventKind::Vehicle, EventTag::TakeOff, tr("Décollage")),
                Some(false) if landed => {
                    self.session.vehicle_mut(&name).landings += 1;
                    self.push_tagged(EventKind::Vehicle, EventTag::Landing, tr("Atterrissage"));
                }
                _ => {}
            }
        }

        // Master mode
        if let Some(mm) = &v.master_mode {
            if let Some(prev) = self.tracker.master_mode {
                if prev != mm.mode {
                    self.push_event(
                        EventKind::Vehicle,
                        trf!("Mode maître : {}", "Master mode: {}", label_master_mode(mm.mode)),
                    );
                }
            }
            self.tracker.master_mode = Some(mm.mode);
        }

        // Quantum travel
        if let Some(qt) = &v.quantum_travel {
            if let Some(d) = qt.destination.as_ref().filter(|d| !d.display_name.is_empty()) {
                self.tracker.qt_destination = Some(d.display_name.clone());
            }
            let traveling = qt.state == QuantumTravelState::Traveling as i32;
            let was = self.tracker.qt_state == Some(QuantumTravelState::Traveling as i32);
            if traveling && !was {
                self.session.quantum_jumps += 1;
                self.session.vehicle_mut(&name).quantum_jumps += 1;
                let msg = match &self.tracker.qt_destination {
                    Some(d) => trf!("Saut quantique vers {d}", "Quantum jump to {d}"),
                    None => tr("Saut quantique").to_string(),
                };
                self.push_tagged(EventKind::Vehicle, EventTag::JumpStart, msg);
            } else if !traveling && was {
                let msg = match self.tracker.qt_destination.take() {
                    Some(d) => trf!("Fin du saut quantique : {d}", "Quantum jump ended: {d}"),
                    None => tr("Fin du saut quantique").to_string(),
                };
                self.push_tagged(EventKind::Vehicle, EventTag::JumpEnd, msg);
            }
            if qt.state == QuantumTravelState::Idle as i32 || qt.state == QuantumTravelState::Off as i32 {
                self.tracker.qt_destination = None;
            }
            self.tracker.qt_state = Some(qt.state);
        }

        // Landing gear
        if let Some(g) = v.flight.as_ref().and_then(|f| f.state.as_ref()).and_then(|s| s.gear) {
            if let Some(prev) = self.tracker.gear {
                if prev != g {
                    if g == VehicleComponentDeploymentState::Deployed as i32 {
                        self.push_event(EventKind::Vehicle, tr("Train d'atterrissage sorti"));
                    } else if g == VehicleComponentDeploymentState::Retracted as i32 {
                        self.push_event(EventKind::Vehicle, tr("Train d'atterrissage rentré"));
                    }
                }
            }
            self.tracker.gear = Some(g);
        }

        // Shields
        if let Some(s) = &v.shields {
            match self.tracker.shields_low.below(s.level, 0.25, 0.35) {
                Some(true) => self.push_tagged(
                    EventKind::Vehicle, EventTag::Damage,
                    trf!("Boucliers faibles ({})", "Shields low ({})", pct(s.level)),
                ),
                Some(false) => self.push_event(EventKind::Vehicle, tr("Boucliers rétablis")),
                None => {}
            }
        }

        // Hull
        if let Some(h) = v.health {
            let raw = if h < 0.25 {
                2
            } else if h < 0.5 {
                1
            } else {
                0
            };
            let cur = self.tracker.hull_band;
            if raw > cur {
                self.tracker.hull_band = raw;
                let msg = if raw == 2 {
                    trf!("Coque critique ({})", "Hull critical ({})", pct(h))
                } else {
                    trf!("Coque endommagée ({})", "Hull damaged ({})", pct(h))
                };
                self.push_tagged(EventKind::Vehicle, EventTag::Damage, msg);
            } else if raw < cur {
                let threshold = if cur == 2 { 0.25 } else { 0.5 };
                if h > threshold + 0.05 {
                    self.tracker.hull_band = raw;
                }
            }
        }
    }

    fn track_quantum_distance(&mut self, frame: &TelemetryStreamResponse) {
        let qt = frame
            .vehicle
            .as_ref()
            .and_then(|f| f.state.as_ref())
            .and_then(|v| v.quantum_travel.as_ref())
            .filter(|q| q.state == QuantumTravelState::Traveling as i32);
        match qt {
            Some(q) => {
                if let Some(d) = q.remaining_distance_m {
                    self.qt_distance_m = Some(self.qt_distance_m.map_or(d, |m| m.max(d)));
                }
            }
            None => self.qt_distance_m = None,
        }
    }

    fn accumulate(&mut self, frame: &TelemetryStreamResponse, dt: f64) {
        let dt_time = Duration::from_secs_f64(dt.clamp(0.0, MAX_DT_TIME));
        let s = &mut self.session;

        let locomotion = frame
            .actor
            .as_ref()
            .and_then(|a| a.state.as_ref())
            .map(|st| st.locomotion);
        let vehicle = frame.vehicle.as_ref().and_then(|v| v.state.as_ref());

        if vehicle.is_some() || locomotion == Some(ActorLocomotionState::Seated as i32) {
            s.time_in_vehicle += dt_time;
        } else if locomotion == Some(ActorLocomotionState::OnFoot as i32) {
            s.time_on_foot += dt_time;
        } else if locomotion == Some(ActorLocomotionState::Eva as i32) {
            s.time_eva += dt_time;
        }

        if let Some(v) = vehicle {
            let in_quantum =
                v.quantum_travel.as_ref().map(|q| q.state) == Some(QuantumTravelState::Traveling as i32);
            let dt_s = dt_time.as_secs_f64();
            let ship = s.vehicle_mut(&vehicle_display_name(v));
            ship.manufacturer.clone_from(&v.manufacturer);
            ship.time_s += dt_s;
            if in_quantum {
                ship.quantum_s += dt_s;
            }
            let ins = v.flight.as_ref().and_then(|f| f.instruments.as_ref());
            let speed = ins.map(|i| i.speed).filter(|x| x.is_finite() && *x >= 0.0);
            let g = ins.and_then(|i| i.g_meter.as_ref()).map(|g| g.current.abs()).filter(|g| g.is_finite());
            let moved = f64::from(speed.unwrap_or(0.0)) * dt.clamp(0.0, MAX_DT_DISTANCE);
            ship.distance_m += moved;
            if let Some(x) = speed.filter(|_| !in_quantum) {
                ship.max_speed = ship.max_speed.max(x);
            }
            ship.max_g = ship.max_g.max(g.unwrap_or(0.0));

            if in_quantum {
                s.time_in_quantum += dt_time;
            }
            s.distance_flown_m += moved;
            s.max_speed = s.max_speed.max(speed.unwrap_or(0.0));
            s.max_g = s.max_g.max(g.unwrap_or(0.0));
        }
    }

    fn update_rates(&mut self, now: Instant) {
        let s = &mut self.session;
        let elapsed = s.duration(now);
        s.uec_per_hour = if s.uec_start.is_some() && elapsed >= MIN_RATE_DURATION {
            s.uec_delta as f64 / (elapsed.as_secs_f64() / 3600.0)
        } else {
            0.0
        };
    }

    fn sample_histories(&mut self, frame: &TelemetryStreamResponse, t: f64) {
        if let Some(last) = self.tracker.last_sample_t {
            if t >= last && t - last < SAMPLE_INTERVAL_S {
                return;
            }
        }
        self.tracker.last_sample_t = Some(t);
        let max_age = self.history_seconds;

        if let Some(v) = frame.vehicle.as_ref().and_then(|v| v.state.as_ref()) {
            if let Some(ins) = v.flight.as_ref().and_then(|f| f.instruments.as_ref()) {
                // Quantum travel speeds (~1e7 m/s) would flatten the flight speed chart.
                let in_quantum = v
                    .quantum_travel
                    .as_ref()
                    .is_some_and(|q| q.state() == sc_proto::QuantumTravelState::Traveling);
                if !in_quantum {
                    self.speed.push(t, ins.speed.into(), max_age);
                }
                let alt = ins.altitude.unwrap_or(ins.radar_altitude);
                self.altitude.push(t, alt.into(), max_age);
                if let Some(g) = &ins.g_meter {
                    self.g_force.push(t, g.current.into(), max_age);
                }
            }
            if let Some(s) = &v.shields {
                self.shields.push(t, f64::from(s.level) * 100.0, max_age);
            }
            if let Some(h) = v.health {
                self.hull.push(t, f64::from(h) * 100.0, max_age);
            }
        }

        if let Some(actor) = &frame.actor {
            if let Some(vit) = &actor.vitals {
                if let Some(r) = vit.health.as_ref().and_then(ratio) {
                    self.health.push(t, f64::from(r) * 100.0, max_age);
                }
                if let Some(r) = vit.oxygen.as_ref().and_then(ratio) {
                    self.oxygen.push(t, f64::from(r) * 100.0, max_age);
                }
                self.heart_rate.push(t, vit.heart_rate.into(), max_age);
                if let Some(bt) = vit.body_temperature.as_ref().filter(|g| g.current != 0.0) {
                    self.body_temp.push(t, bt.current.into(), max_age);
                }
            }
            if let Some(st) = &actor.state {
                self.uec.push(t, st.uec_balance as f64, max_age);
            }
        }

        if let Some(d) = frame.game.as_ref().and_then(|g| g.debug.as_ref()) {
            self.fps.push(t, d.fps.into(), max_age);
            if let Some(n) = &d.network {
                self.ping.push(t, n.ping_ms.into(), max_age);
            }
            if let Some(s) = &d.server {
                self.server_fps.push(t, s.fps.into(), max_age);
            }
        }
    }
}
