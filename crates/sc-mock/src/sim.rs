//! Scripted, looping Star Citizen session that produces realistic `TelemetryStreamResponse` frames.
//!
//! The [`Simulator`] is a state machine driven by elapsed time. One loop lasts [`LOOP_SECS`]
//! seconds and walks through a full play session (see [`timeline`]): main menu, loading,
//! spawn in a Lorville hangar, boarding a Drake Cutlass Black, take-off through Hurston's
//! atmosphere, quantum travel to Aberdeen, a bounty fight (shields, hull, countermeasures,
//! annunciators, contract progress, payout, CrimeStat), a turret session, an EVA that ends in
//! death, a respawn at the hospital and finally a quit to the main menu. Every field of the API
//! is exercised at least once per loop, with smooth random noise so charts look alive.
//!
//! The simulator has no network dependency: an app can embed it for a "demo mode":
//!
//! ```
//! use std::time::Duration;
//! let mut sim = sc_mock::sim::Simulator::new(42);
//! let frame = sim.frame(Duration::from_millis(50));
//! assert!(frame.game.is_some());
//! ```

use std::time::{Duration, SystemTime, UNIX_EPOCH};

use rand::{rngs::StdRng, Rng, SeedableRng};
use sc_proto::countermeasures::CountermeasureType;
use sc_proto::game_event::GameEventType;
use sc_proto::vehicle_annunciator::AnnunciatorState as Ann;
use sc_proto::vehicle_door_state::{DoorLockState, DoorOpenState};
use sc_proto::{
    ActorContract, ActorCrewRole, ActorEnvironment, ActorFrame, ActorLocation,
    ActorLocomotionState, ActorOperatorMode, ActorState, ActorVitals, Availability, AxisFeedback,
    ContractDetails, ContractObjective, Countermeasures, EventsFrame, FeedbackAxes,
    ForceFeedbackFrame, FrameHeader, GameDebugInfo, GameEvent, GameFrame, GameState, Gauge,
    LocationName, NetworkStats, QuantumTravelState, ServerPerformance, TelemetryStreamResponse,
    TriggerGameActionStatus, TurretFrame, VehicleAnnunciator, VehicleComponentDeploymentState as Dep,
    VehicleDoorState, VehicleFlight, VehicleFlightInstruments, VehicleFlightSettings,
    VehicleFlightState, VehicleFrame, VehicleMasterMode, VehicleMasterModeState, VehiclePowerState,
    VehicleQuantumTravel, VehicleShields, VehicleState, VehicleThrusterBoost, VehicleType,
    VideoMemory, WeaponState, WeaponsFrame, WeaponsSettings,
};

/// Length of one scripted loop, in seconds.
pub const LOOP_SECS: f64 = 300.0;

/// Key moments of the scripted loop, in seconds since the start of the loop.
pub mod timeline {
    /// FRONT_END -> LOADING.
    pub const LOADING: f64 = 6.0;
    /// LOADING -> IN_GAME, `ACTOR_SPAWN` in a Lorville hangar (armistice zone).
    pub const SPAWN: f64 = 16.0;
    /// Bounty contract accepted and tracked.
    pub const CONTRACT_ACCEPT: f64 = 30.0;
    /// `ACTOR_ENTER_SEAT` in the pilot seat of the Cutlass; ship powers up.
    pub const ENTER_PILOT: f64 = 40.0;
    /// Lift-off.
    pub const TAKEOFF: f64 = 50.0;
    /// Leaves the Lorville armistice zone.
    pub const LEAVE_ARMISTICE: f64 = 58.0;
    /// Switches to NAV master mode.
    pub const NAV_MODE: f64 = 78.0;
    /// Quantum drive starts spooling/calibrating towards Aberdeen.
    pub const QT_ALIGN: f64 = 96.0;
    /// Quantum travel starts.
    pub const QT_TRAVEL: f64 = 104.0;
    /// Arrival at Aberdeen, drive cools down.
    pub const QT_ARRIVE: f64 = 134.0;
    /// Quantum drive back to IDLE.
    pub const QT_COOLDOWN_END: f64 = 146.0;
    /// Switches back to SCM master mode.
    pub const SCM_MODE: f64 = 140.0;
    /// Combat starts (operator mode COMBAT).
    pub const COMBAT_START: f64 = 143.0;
    /// First hostile destroyed.
    pub const KILL_1: f64 = 165.0;
    /// CrimeStat 1 (stray shots on a lawful ship).
    pub const CRIME: f64 = 172.0;
    /// Second hostile destroyed, contract objectives complete.
    pub const KILL_2: f64 = 180.0;
    /// Contract reward paid.
    pub const PAYOUT: f64 = 184.0;
    /// End of combat.
    pub const COMBAT_END: f64 = 186.0;
    /// Contract no longer tracked.
    pub const CONTRACT_UNTRACK: f64 = 190.0;
    /// `ACTOR_LEAVE_SEAT` (pilot).
    pub const LEAVE_PILOT: f64 = 195.0;
    /// `ACTOR_ENTER_SEAT` in the co-pilot seat (remote turret, crew role GUNNER).
    pub const ENTER_TURRET: f64 = 197.0;
    /// `ACTOR_LEAVE_SEAT` (turret).
    pub const LEAVE_TURRET: f64 = 206.0;
    /// EVA starts.
    pub const EVA_START: f64 = 208.0;
    /// Suit breach: oxygen and health start dropping.
    pub const SUIT_BREACH: f64 = 228.0;
    /// `ACTOR_DOWNED`.
    pub const DOWNED: f64 = 232.0;
    /// `ACTOR_DEAD`.
    pub const DEAD: f64 = 238.0;
    /// `ACTOR_RESPAWN` at the Lorville hospital.
    pub const RESPAWN: f64 = 250.0;
    /// Quit to the main menu (FRONT_END until the loop restarts).
    pub const QUIT: f64 = 285.0;
}
use timeline as tl;

const EVENTS: &[(f64, GameEventType)] = &[
    (tl::SPAWN, GameEventType::ActorSpawn),
    (tl::ENTER_PILOT, GameEventType::ActorEnterSeat),
    (tl::LEAVE_PILOT, GameEventType::ActorLeaveSeat),
    (tl::ENTER_TURRET, GameEventType::ActorEnterSeat),
    (tl::LEAVE_TURRET, GameEventType::ActorLeaveSeat),
    (tl::DOWNED, GameEventType::ActorDowned),
    (tl::DEAD, GameEventType::ActorDead),
    (tl::RESPAWN, GameEventType::ActorRespawn),
];

/// Time windows (start, end, per-face shield damage per second [front, back, left, right]).
const HIT_WINDOWS: &[(f64, f64, [f32; 4])] = &[
    (148.0, 151.0, [0.22, 0.0, 0.06, 0.0]),
    (154.0, 157.0, [0.16, 0.0, 0.16, 0.0]),
    (164.0, 168.0, [0.05, 0.26, 0.0, 0.06]),
    (174.0, 178.0, [0.22, 0.0, 0.0, 0.22]),
    (179.0, 181.0, [0.16, 0.16, 0.16, 0.16]),
];
const FIRING_WINDOWS: &[(f64, f64)] =
    &[(147.0, 150.0), (152.0, 155.0), (158.0, 163.0), (166.0, 172.0), (176.0, 180.0)];
const BOOST_WINDOWS: &[(f64, f64)] = &[(60.0, 70.0), (152.0, 156.0), (166.0, 172.0)];
const DECOY_TIMES: &[f64] = &[150.0, 151.5, 159.0, 160.0, 161.0, 170.0];
const NOISE_TIMES: &[f64] = &[158.5, 162.0];
const MISSILE_WARNING: (f64, f64) = (158.0, 163.0);
const MENU_WINDOWS: &[(f64, f64)] = &[(28.0, 32.0), (268.0, 272.0)];

const BASE_UEC: i64 = 245_380;
const CONTRACT_REWARD: i64 = 18_750;
const QT_DISTANCE_M: f64 = 1.1e9;
const HANGAR_ALT: f32 = 1_210.0;
const GEAR_ANIM_SECS: f64 = 3.0;
const MASTER_MODE_SPOOL_SECS: f64 = 3.0;
const RATE_SPEED_OF_LIGHT: f32 = 299_792_458.0;

/// Which part of the loop the simulator starts in. All scenarios loop the full tour afterwards.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Scenario {
    /// Start at the main menu (t = 0).
    #[default]
    Tour,
    /// Start right before boarding the ship.
    Flight,
    /// Start right before quantum travel.
    Quantum,
    /// Start right before combat.
    Combat,
    /// Start right before the EVA.
    Eva,
}

impl Scenario {
    /// All scenario names accepted by [`Scenario::parse`].
    pub const NAMES: &'static [&'static str] = &["tour", "flight", "quantum", "combat", "eva"];

    /// Parses a scenario name (case-insensitive).
    pub fn parse(name: &str) -> Option<Self> {
        match name.to_ascii_lowercase().as_str() {
            "tour" => Some(Self::Tour),
            "flight" => Some(Self::Flight),
            "quantum" | "qt" => Some(Self::Quantum),
            "combat" => Some(Self::Combat),
            "eva" => Some(Self::Eva),
            _ => None,
        }
    }

    /// Offset into the loop at which this scenario starts, in seconds.
    pub fn start_offset(self) -> f64 {
        match self {
            Self::Tour => 0.0,
            Self::Flight => tl::ENTER_PILOT - 4.0,
            Self::Quantum => tl::QT_ALIGN - 6.0,
            Self::Combat => tl::SCM_MODE - 2.0,
            Self::Eva => tl::LEAVE_TURRET - 4.0,
        }
    }
}

/// Outcome of [`Simulator::apply_action`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ActionOutcome {
    /// Status to report to the client.
    pub status: TriggerGameActionStatus,
    /// Human readable message.
    pub message: String,
}

impl ActionOutcome {
    fn new(status: TriggerGameActionStatus, message: impl Into<String>) -> Self {
        Self { status, message: message.into() }
    }
}

// ---------------------------------------------------------------------------------------------
// helpers

fn ramp(t: f64, a: f64, b: f64) -> f32 {
    (((t - a) / (b - a)).clamp(0.0, 1.0)) as f32
}

fn sstep(t: f64, a: f64, b: f64) -> f32 {
    let x = ramp(t, a, b);
    x * x * (3.0 - 2.0 * x)
}

fn within(t: f64, a: f64, b: f64) -> bool {
    t >= a && t < b
}

fn in_any(t: f64, windows: &[(f64, f64)]) -> bool {
    windows.iter().any(|&(a, b)| within(t, a, b))
}

fn count_before(t: f64, times: &[f64]) -> u32 {
    times.iter().filter(|&&x| t >= x).count() as u32
}

fn loc(id: &str, name: &str) -> LocationName {
    LocationName { id: id.into(), display_name: name.into() }
}

fn avail(enabled: bool, active: bool) -> Option<Availability> {
    Some(Availability { enabled, active })
}

fn gauge(current: f32, max: f32) -> Option<Gauge> {
    Some(Gauge { current: current.clamp(0.0, max), max })
}

/// Ornstein-Uhlenbeck noise: smooth, mean-reverting random walk with unit-ish amplitude.
#[derive(Debug, Clone, Copy)]
struct Ou {
    v: f32,
    tau: f32,
}

impl Ou {
    fn new(tau: f32) -> Self {
        Self { v: 0.0, tau }
    }
    fn step(&mut self, rng: &mut StdRng, dt: f32) {
        let a = (-dt / self.tau).exp();
        let g: f32 = (0..3).map(|_| rng.gen_range(-1.0f32..1.0)).sum();
        self.v = self.v * a + (1.0 - a * a).sqrt() * g;
    }
}

#[derive(Debug, Clone)]
struct Noise {
    slow: Ou,
    fast: Ou,
    fps: Ou,
    ping: Ou,
    heart: Ou,
    speed: Ou,
    heading: Ou,
    g: Ou,
    temp: Ou,
    server: Ou,
    net: Ou,
    stick: Ou,
}

impl Noise {
    fn new() -> Self {
        Self {
            slow: Ou::new(8.0),
            fast: Ou::new(0.4),
            fps: Ou::new(2.0),
            ping: Ou::new(4.0),
            heart: Ou::new(3.0),
            speed: Ou::new(1.5),
            heading: Ou::new(6.0),
            g: Ou::new(0.6),
            temp: Ou::new(10.0),
            server: Ou::new(5.0),
            net: Ou::new(1.0),
            stick: Ou::new(0.25),
        }
    }
    fn step(&mut self, rng: &mut StdRng, dt: f32) {
        for o in [
            &mut self.slow,
            &mut self.fast,
            &mut self.fps,
            &mut self.ping,
            &mut self.heart,
            &mut self.speed,
            &mut self.heading,
            &mut self.g,
            &mut self.temp,
            &mut self.server,
            &mut self.net,
            &mut self.stick,
        ] {
            o.step(rng, dt);
        }
    }
}

/// A user-triggered deploy/retract animation (gear, VTOL). Times are loop-relative seconds.
#[derive(Debug, Clone, Copy)]
struct Anim {
    deploy: bool,
    start: f64,
}

impl Anim {
    fn state(self, lt: f64) -> Dep {
        let done = lt - self.start >= GEAR_ANIM_SECS;
        match (self.deploy, done) {
            (true, false) => Dep::Deploying,
            (true, true) => Dep::Deployed,
            (false, false) => Dep::Retracting,
            (false, true) => Dep::Retracted,
        }
    }
}

/// User overrides applied through `TriggerGameAction`. Cleared when the player leaves the
/// vehicle or the loop restarts.
#[derive(Debug, Clone, Default)]
struct Overrides {
    lights: Option<bool>,
    gear: Option<Anim>,
    vtol: Option<Anim>,
    doors_open: Option<bool>,
    doors_locked: Option<bool>,
    master_mode: Option<(VehicleMasterMode, f64)>,
    qdrive_on: Option<bool>,
    flightready_at: Option<f64>,
    power_all: Option<bool>,
    shields_power: Option<bool>,
    weapons_power: Option<bool>,
    engines_power: Option<bool>,
    esp: Option<bool>,
    gsafe: Option<bool>,
    cruise: Option<bool>,
    gimbals_locked: Option<bool>,
    light_amp: Option<bool>,
    preset: Option<u32>,
    decoys_used: u32,
    noise_used: u32,
    ping_until: f64,
}

/// Snapshot of the last frame, used to decide how actions apply.
#[derive(Debug, Clone, Copy, Default)]
struct Ctx {
    lt: f64,
    in_game: bool,
    menu_open: bool,
    dead: bool,
    pilot: bool,
    turret: bool,
    landed: bool,
    gear: Option<Dep>,
    vtol: Option<Dep>,
    lights: bool,
    doors_open: bool,
    doors_locked: bool,
    master_mode: VehicleMasterMode,
    qt_state: QuantumTravelState,
    shields_power: bool,
    weapons_power: bool,
    engines_power: bool,
    all_power: bool,
    esp: bool,
    gsafe: bool,
    cruise: bool,
    gimbals_locked: bool,
    light_amp: bool,
    preset: u32,
    preset_count: u32,
}

/// Coarse situation of the player at a loop-relative time.
#[derive(Debug, Clone, Copy)]
struct Scene {
    lt: f64,
    state: GameState,
    actor: bool,
    pilot: bool,
    turret: bool,
    eva: bool,
    dead: bool,
    downed: bool,
    menu_open: bool,
}

impl Scene {
    fn at(lt: f64) -> Self {
        let state = if lt < tl::LOADING || lt >= tl::QUIT {
            GameState::FrontEnd
        } else if lt < tl::SPAWN {
            GameState::Loading
        } else {
            GameState::InGame
        };
        let actor = state == GameState::InGame;
        Self {
            lt,
            state,
            actor,
            pilot: within(lt, tl::ENTER_PILOT, tl::LEAVE_PILOT),
            turret: within(lt, tl::ENTER_TURRET, tl::LEAVE_TURRET),
            eva: within(lt, tl::EVA_START, tl::DEAD),
            dead: within(lt, tl::DEAD, tl::RESPAWN),
            downed: within(lt, tl::DOWNED, tl::DEAD),
            menu_open: actor && in_any(lt, MENU_WINDOWS),
        }
    }
    fn vehicle(&self) -> bool {
        self.pilot || self.turret
    }
    fn armistice(&self) -> bool {
        within(self.lt, tl::SPAWN, tl::LEAVE_ARMISTICE) || within(self.lt, tl::RESPAWN, tl::QUIT)
    }
}

// ---------------------------------------------------------------------------------------------

/// Deterministic (given a seed) generator of telemetry frames for a scripted, looping session.
///
/// Call [`Simulator::frame`] at the stream rate (typically every 50 ms) with a monotonically
/// increasing elapsed time. Events (`EventsFrame`) are emitted exactly once, on the first frame
/// at or after their scripted time; calling `frame` with a large jump emits every event crossed.
#[derive(Debug, Clone)]
pub struct Simulator {
    rng: StdRng,
    start_unix_ms: i64,
    offset: f64,
    include_debug: bool,
    sequence: u64,
    last_abs: Option<f64>,
    noise: Noise,
    debug_cache: Option<(i64, GameDebugInfo)>,
    hitch_count: u32,
    epoch: (u64, bool),
    loop_idx: u64,
    ov: Overrides,
    shields: [f32; 4],
    last_hit: f64,
    boost_reserves: f32,
    boost_locked: bool,
    g_peak: f32,
    ctx: Ctx,
}

impl Simulator {
    /// Creates a simulator for the full "tour" scenario, with debug info enabled.
    ///
    /// The same seed always produces the same noise. The frame header's game time starts at the
    /// current wall-clock time.
    pub fn new(seed: u64) -> Self {
        let start_unix_ms = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_millis() as i64)
            .unwrap_or(0);
        Self {
            rng: StdRng::seed_from_u64(seed),
            start_unix_ms,
            offset: 0.0,
            include_debug: true,
            sequence: 0,
            last_abs: None,
            noise: Noise::new(),
            debug_cache: None,
            hitch_count: 0,
            epoch: (u64::MAX, false),
            loop_idx: u64::MAX,
            ov: Overrides::default(),
            shields: [0.0; 4],
            last_hit: f64::NEG_INFINITY,
            boost_reserves: 1.0,
            boost_locked: false,
            g_peak: 1.0,
            ctx: Ctx::default(),
        }
    }

    /// Starts the loop at the given scenario's offset instead of the main menu.
    pub fn with_scenario(mut self, scenario: Scenario) -> Self {
        self.offset = scenario.start_offset();
        self
    }

    /// Whether `GameFrame.debug` is filled (default `true`).
    pub fn with_debug_info(mut self, enabled: bool) -> Self {
        self.include_debug = enabled;
        self
    }

    /// Overrides the wall-clock time (UTC ms since epoch) that corresponds to `elapsed == 0`.
    pub fn with_start_unix_ms(mut self, start_unix_ms: i64) -> Self {
        self.start_unix_ms = start_unix_ms;
        self
    }

    /// Sequence number of the last frame built (0 before the first frame).
    pub fn sequence(&self) -> u64 {
        self.sequence
    }

    /// Builds the frame for `elapsed` time since the simulator started.
    ///
    /// The header sequence increases by one on every call. `elapsed` should not go backwards.
    /// The tracked contract's `details` are included in every frame (the network server strips
    /// them per client once a revision was delivered, like the real game).
    pub fn frame(&mut self, elapsed: Duration) -> TelemetryStreamResponse {
        let abs = elapsed.as_secs_f64() + self.offset;
        let dt = match self.last_abs {
            Some(prev) => (abs - prev).clamp(0.0, 1.0) as f32,
            None => 0.05,
        };
        let loop_idx = (abs / LOOP_SECS).floor() as u64;
        let lt = abs - loop_idx as f64 * LOOP_SECS;
        self.noise.step(&mut self.rng, dt);
        let events = self.collect_events(abs);
        self.last_abs = Some(abs);
        self.sequence += 1;
        let game_time = self.start_unix_ms + elapsed.as_millis() as i64;

        let s = Scene::at(lt);
        let epoch = (loop_idx, s.vehicle());
        if epoch != self.epoch {
            self.epoch = epoch;
            self.ov = Overrides::default();
        }
        if loop_idx != self.loop_idx {
            self.loop_idx = loop_idx;
            self.shields = [0.0; 4];
            self.last_hit = f64::NEG_INFINITY;
            self.boost_reserves = 1.0;
            self.boost_locked = false;
            self.g_peak = 1.0;
        }

        let mut ctx = Ctx {
            lt,
            in_game: s.state == GameState::InGame,
            menu_open: s.menu_open,
            dead: s.dead || s.downed,
            pilot: s.pilot,
            turret: s.turret,
            ..Ctx::default()
        };

        let actor = s.actor.then(|| self.actor_frame(&s, loop_idx, elapsed));
        let (vehicle, weapons, force_feedback, turret) = if s.vehicle() {
            let v = self.vehicle_frame(&s, dt, &mut ctx);
            let w = self.weapons_frame(&s, &mut ctx);
            let ff = self.force_feedback(&s, &v);
            let tu = s.turret.then_some(TurretFrame { light_amplification: ctx.light_amp });
            (Some(v), w, Some(ff), tu)
        } else {
            (None, None, None, None)
        };
        self.ctx = ctx;

        let game = Some(self.game_frame(&s, abs, game_time));
        TelemetryStreamResponse {
            header: Some(FrameHeader { sequence: self.sequence, game_time_unix_ms: game_time }),
            vehicle,
            weapons,
            events: (!events.is_empty()).then(|| EventsFrame {
                events: events.into_iter().map(|t| GameEvent { r#type: t as i32 }).collect(),
            }),
            actor,
            force_feedback,
            turret,
            game,
        }
    }

    fn collect_events(&self, abs: f64) -> Vec<GameEventType> {
        let Some(prev) = self.last_abs else { return Vec::new() };
        let occurrences = |x: f64, e: f64| -> i64 {
            if x < e {
                0
            } else {
                ((x - e) / LOOP_SECS).floor() as i64 + 1
            }
        };
        let mut out: Vec<(f64, GameEventType)> = Vec::new();
        for &(e, ty) in EVENTS {
            let n = occurrences(abs, e) - occurrences(prev, e);
            for k in 0..n.max(0) {
                // absolute time of this occurrence, for ordering
                let when = e + (occurrences(prev, e) + k) as f64 * LOOP_SECS;
                out.push((when, ty));
            }
        }
        out.sort_by(|a, b| a.0.total_cmp(&b.0));
        out.into_iter().map(|(_, t)| t).collect()
    }

    // -----------------------------------------------------------------------------------------
    // actor

    fn actor_frame(&mut self, s: &Scene, loop_idx: u64, _elapsed: Duration) -> ActorFrame {
        let lt = s.lt;
        let n = &self.noise;
        let after_respawn = lt >= tl::RESPAWN;

        // vitals
        let health = if s.dead {
            0.0
        } else if after_respawn {
            100.0
        } else {
            100.0 - 14.0 * ramp(lt, 175.0, 177.0) - 86.0 * ramp(lt, tl::SUIT_BREACH, tl::DEAD)
        };
        let oxygen = if s.dead {
            0.0
        } else if within(lt, tl::SUIT_BREACH, tl::DEAD) {
            98.0 - 60.0 * ramp(lt, tl::SUIT_BREACH, tl::DEAD)
        } else {
            97.8 + 0.6 * n.slow.v
        };
        let (hunger, thirst) = if after_respawn {
            (72.0 - 4.0 * ramp(lt, tl::RESPAWN, tl::QUIT), 66.0 - 5.0 * ramp(lt, tl::RESPAWN, tl::QUIT))
        } else {
            (80.0 - 16.0 * ramp(lt, tl::SPAWN, tl::DEAD), 74.0 - 22.0 * ramp(lt, tl::SPAWN, tl::DEAD))
        };
        let in_combat = within(lt, tl::COMBAT_START, tl::COMBAT_END);
        let body_temp = if s.dead {
            31.0
        } else {
            36.8 + 0.6 * sstep(lt, tl::COMBAT_START, 160.0) * (1.0 - sstep(lt, tl::COMBAT_END, 200.0))
                - 1.3 * ramp(lt, 215.0, tl::DEAD)
                + 0.08 * n.temp.v
        };
        let heart_base = if s.dead {
            0.0
        } else if s.downed {
            48.0 - 10.0 * ramp(lt, tl::DOWNED, tl::DEAD)
        } else if within(lt, tl::SUIT_BREACH, tl::DOWNED) {
            150.0
        } else if s.eva {
            96.0
        } else if in_combat {
            85.0 + 50.0 * sstep(lt, tl::COMBAT_START, 158.0)
        } else if within(lt, tl::TAKEOFF, tl::QT_TRAVEL) {
            88.0
        } else if s.vehicle() {
            76.0
        } else if after_respawn {
            72.0 + 20.0 * (1.0 - ramp(lt, tl::RESPAWN, tl::RESPAWN + 20.0))
        } else {
            72.0
        };
        let heart_rate = if heart_base > 0.0 { heart_base + 3.0 * n.heart.v } else { 0.0 };
        let (gravity, pressure) = if s.dead || s.eva {
            (0.0, 0.0)
        } else if s.vehicle() || within(lt, tl::LEAVE_PILOT, tl::EVA_START) {
            (1.0, 1.0)
        } else {
            (0.98, 1.0)
        };
        let intoxication_level = if within(lt, tl::RESPAWN, tl::RESPAWN + 12.0) { 1 } else { 0 };

        let vitals = ActorVitals {
            health: gauge(health, 100.0),
            oxygen: gauge(oxygen, 100.0),
            hunger: gauge(hunger, 100.0),
            thirst: gauge(thirst, 100.0),
            body_temperature: gauge(body_temp, 40.0),
            heart_rate: heart_rate.max(0.0),
            gravity,
            pressure,
            intoxication_level,
        };

        // environment
        let environment = if s.dead {
            ActorEnvironment { external_temperature: 0.0, ambient_radiation_rate: 0.0, breathable_atmosphere: false }
        } else if s.eva {
            ActorEnvironment {
                external_temperature: -95.0 - 25.0 * ramp(lt, tl::EVA_START, tl::DEAD) + 2.0 * n.temp.v,
                ambient_radiation_rate: 0.35 + 0.8 * ramp(lt, tl::SUIT_BREACH - 6.0, tl::DEAD) + 0.03 * n.fast.v.abs(),
                breathable_atmosphere: false,
            }
        } else if s.vehicle() || within(lt, tl::LEAVE_PILOT, tl::EVA_START) {
            let life_support = lt >= tl::ENTER_PILOT + 2.5;
            ActorEnvironment {
                external_temperature: if life_support { 21.0 } else { 24.0 } + 0.3 * n.temp.v,
                ambient_radiation_rate: 0.01 + 0.003 * n.fast.v.abs(),
                breathable_atmosphere: true,
            }
        } else if after_respawn {
            ActorEnvironment {
                external_temperature: 22.0 + 0.3 * n.temp.v,
                ambient_radiation_rate: 0.01 + 0.002 * n.fast.v.abs(),
                breathable_atmosphere: true,
            }
        } else {
            ActorEnvironment {
                external_temperature: 26.5 + 0.8 * n.temp.v,
                ambient_radiation_rate: 0.02 + 0.004 * n.fast.v.abs(),
                breathable_atmosphere: true,
            }
        };

        // state
        let locomotion = if s.dead {
            ActorLocomotionState::Unspecified
        } else if s.eva {
            ActorLocomotionState::Eva
        } else if s.vehicle() {
            ActorLocomotionState::Seated
        } else {
            ActorLocomotionState::OnFoot
        };
        let (crew_role, seat_name, operator_mode) = if s.pilot {
            let mode = if lt < tl::ENTER_PILOT + 4.0 {
                ActorOperatorMode::Inactive
            } else if within(lt, tl::QT_ALIGN - 2.0, tl::QT_TRAVEL) {
                ActorOperatorMode::QuantumNavigation
            } else if within(lt, tl::COMBAT_START, tl::COMBAT_END) {
                ActorOperatorMode::Combat
            } else if within(lt, tl::COMBAT_END + 1.0, tl::LEAVE_PILOT - 2.0) {
                ActorOperatorMode::Scanning
            } else {
                ActorOperatorMode::Flight
            };
            (ActorCrewRole::Pilot, "Pilot Seat", Some(mode as i32))
        } else if s.turret {
            (ActorCrewRole::Gunner, "Co-Pilot Seat", Some(ActorOperatorMode::Turret as i32))
        } else {
            (ActorCrewRole::Unspecified, "", None)
        };
        let uec_balance = BASE_UEC
            + loop_idx as i64 * CONTRACT_REWARD
            + if lt >= tl::PAYOUT { CONTRACT_REWARD } else { 0 }
            - if lt >= 262.0 { 148 } else { 0 };

        let hurston_law = Some(loc("Jurisdiction_HurstonDynamics", "Hurston Dynamics"));
        let stanton = loc("Stanton", "Stanton");
        let hurston = loc("Stanton1", "Hurston");
        let location = if s.dead {
            None
        } else if lt < tl::LEAVE_ARMISTICE {
            Some(ActorLocation {
                hierarchy: vec![
                    stanton,
                    hurston,
                    loc("Stanton1_Lorville", "Lorville"),
                    loc("Stanton1_Lorville_Teasa", "Teasa Spaceport"),
                ],
                jurisdiction: hurston_law,
                armistice_zone: true,
            })
        } else if lt < 75.0 {
            Some(ActorLocation {
                hierarchy: vec![stanton, hurston, loc("Stanton1_Lorville", "Lorville")],
                jurisdiction: hurston_law,
                armistice_zone: false,
            })
        } else if lt < tl::QT_TRAVEL {
            Some(ActorLocation { hierarchy: vec![stanton, hurston], jurisdiction: hurston_law, armistice_zone: false })
        } else if lt < tl::QT_ARRIVE {
            Some(ActorLocation {
                hierarchy: vec![stanton],
                jurisdiction: Some(loc("Jurisdiction_UEE", "United Empire of Earth")),
                armistice_zone: false,
            })
        } else if lt < tl::RESPAWN {
            Some(ActorLocation {
                hierarchy: vec![stanton, hurston, loc("Stanton1b", "Aberdeen")],
                jurisdiction: hurston_law,
                armistice_zone: false,
            })
        } else {
            Some(ActorLocation {
                hierarchy: vec![
                    stanton,
                    hurston,
                    loc("Stanton1_Lorville", "Lorville"),
                    loc("Stanton1_Lorville_Hospital", "Maria Pure of Heart Hospital"),
                ],
                jurisdiction: hurston_law,
                armistice_zone: true,
            })
        };

        let tracked_contract = within(lt, tl::CONTRACT_ACCEPT, tl::CONTRACT_UNTRACK).then(|| {
            let (step, objective, completed, total) = if lt < tl::QT_ARRIVE {
                (0, Some("Travel to Aberdeen"), 0, 1)
            } else if lt < tl::KILL_1 {
                (1, Some("Eliminate hostile ships (0/2)"), 1, 2)
            } else if lt < tl::KILL_2 {
                (2, Some("Eliminate hostile ships (1/2)"), 1, 2)
            } else {
                (3, None, 2, 2)
            };
            let accept_elapsed_s = loop_idx as f64 * LOOP_SECS + tl::CONTRACT_ACCEPT - self.offset;
            let ends_at = self.start_unix_ms + (accept_elapsed_s * 1000.0) as i64 + 3_600_000;
            ActorContract {
                revision: (loop_idx as u32).wrapping_mul(8).wrapping_add(step + 1),
                details: Some(ContractDetails {
                    contract_id: "BHG_Bounty_Hurston_Aberdeen_MRT".into(),
                    title: "MRT Bounty: Vaughn's Crew near Aberdeen".into(),
                    giver_name: "Bounty Hunters Guild".into(),
                    current_objective: objective.map(|t| ContractObjective { text: t.into() }),
                    objectives_completed: completed,
                    objectives_total: total,
                    ends_at_unix_ms: Some(ends_at),
                }),
            }
        });

        let crime_stat = if lt >= tl::CRIME { 1 } else { 0 };
        let player_name = if lt >= tl::SPAWN + 2.0 { "MockPilot" } else { "" };

        ActorFrame {
            vitals: Some(vitals),
            state: Some(ActorState {
                locomotion: locomotion as i32,
                crew_role: crew_role as i32,
                seat_name: seat_name.into(),
                uec_balance,
                operator_mode,
                location,
                tracked_contract,
                crime_stat,
                player_name: player_name.into(),
            }),
            environment: Some(environment),
        }
    }

    // -----------------------------------------------------------------------------------------
    // vehicle

    fn power_on(&self, lt: f64, scripted: f64) -> bool {
        if let Some(all) = self.ov.power_all {
            return all;
        }
        lt >= scripted || self.ov.flightready_at.is_some_and(|f| lt >= f)
    }

    fn vehicle_frame(&mut self, s: &Scene, dt: f32, ctx: &mut Ctx) -> VehicleFrame {
        let lt = s.lt;
        let ep = tl::ENTER_PILOT;

        // power
        let mut power = VehiclePowerState {
            powerplants: self.power_on(lt, ep + 1.0),
            coolers: self.power_on(lt, ep + 2.0),
            life_support: self.power_on(lt, ep + 2.5),
            gravity_generators: self.power_on(lt, ep + 3.0),
            engines: self.power_on(lt, ep + 4.0),
            sensors: self.power_on(lt, ep + 5.0),
            shield_generators: self.power_on(lt, ep + 6.0),
            shield_emitters: self.power_on(lt, ep + 6.5),
            weapons: self.power_on(lt, ep + 7.0),
        };
        if let Some(on) = self.ov.shields_power {
            power.shield_generators = on && power.powerplants;
            power.shield_emitters = on && power.powerplants;
        }
        if let Some(on) = self.ov.weapons_power {
            power.weapons = on && power.powerplants;
        }
        if let Some(on) = self.ov.engines_power {
            power.engines = on && power.powerplants;
        }
        ctx.shields_power = power.shield_generators;
        ctx.weapons_power = power.weapons;
        ctx.engines_power = power.engines;
        ctx.all_power = power.powerplants && power.engines && power.shield_generators && power.weapons;

        // flight state
        let landed = lt < tl::TAKEOFF;
        let gear = self.ov.gear.map(|a| a.state(lt)).unwrap_or(if lt < 54.0 {
            Dep::Deployed
        } else if lt < 57.0 {
            Dep::Retracting
        } else {
            Dep::Retracted
        });
        let vtol = self.ov.vtol.map(|a| a.state(lt)).unwrap_or(if lt < 48.0 {
            Dep::Retracted
        } else if lt < 50.0 {
            Dep::Deploying
        } else if lt < 58.0 {
            Dep::Deployed
        } else if lt < 61.0 {
            Dep::Retracting
        } else {
            Dep::Retracted
        });
        ctx.landed = landed;
        ctx.gear = Some(gear);
        ctx.vtol = Some(vtol);

        // master mode
        let (mode, spooled) = if let Some((m, at)) = self.ov.master_mode {
            (m, lt - at >= MASTER_MODE_SPOOL_SECS)
        } else if lt < tl::NAV_MODE {
            (VehicleMasterMode::Scm, lt >= ep + 6.0)
        } else if lt < tl::SCM_MODE {
            (VehicleMasterMode::Navigation, lt >= tl::NAV_MODE + MASTER_MODE_SPOOL_SECS)
        } else {
            (VehicleMasterMode::Scm, lt >= tl::SCM_MODE + MASTER_MODE_SPOOL_SECS)
        };
        let mode = if power.powerplants { mode } else { VehicleMasterMode::Scm };
        ctx.master_mode = mode;

        // quantum travel
        let qt_powered = power.powerplants && lt >= ep + 5.0 && self.ov.qdrive_on != Some(false);
        let qt_state = if !qt_powered {
            QuantumTravelState::Off
        } else if within(lt, tl::QT_ALIGN, tl::QT_TRAVEL) {
            QuantumTravelState::Aligning
        } else if within(lt, tl::QT_TRAVEL, tl::QT_ARRIVE) {
            QuantumTravelState::Traveling
        } else if within(lt, tl::QT_ARRIVE, tl::QT_COOLDOWN_END) {
            QuantumTravelState::Cooldown
        } else {
            QuantumTravelState::Idle
        };
        ctx.qt_state = qt_state;
        let qt_x = ramp(lt, tl::QT_TRAVEL, tl::QT_ARRIVE) as f64;
        let qt_progress = (1.0 - (std::f64::consts::PI * qt_x).cos()) / 2.0;
        let aberdeen = loc("Stanton1b", "Aberdeen");
        let quantum_travel = VehicleQuantumTravel {
            state: qt_state as i32,
            spool_ratio: match qt_state {
                QuantumTravelState::Aligning => ramp(lt, tl::QT_ALIGN, tl::QT_ALIGN + 4.0),
                QuantumTravelState::Traveling => 1.0,
                QuantumTravelState::Cooldown => 1.0 - ramp(lt, tl::QT_ARRIVE, tl::QT_COOLDOWN_END),
                _ => 0.0,
            },
            calibration_ratio: match qt_state {
                QuantumTravelState::Aligning => sstep(lt, tl::QT_ALIGN + 2.0, tl::QT_TRAVEL - 0.5),
                QuantumTravelState::Traveling => 1.0,
                _ => 0.0,
            },
            destination: matches!(qt_state, QuantumTravelState::Aligning | QuantumTravelState::Traveling)
                .then_some(aberdeen),
            eta_seconds: (qt_state == QuantumTravelState::Traveling).then_some((tl::QT_ARRIVE - lt) as f32),
            remaining_distance_m: (qt_state == QuantumTravelState::Traveling)
                .then_some(QT_DISTANCE_M * (1.0 - qt_progress)),
        };

        // instruments
        let n = self.noise.clone();
        let in_combat = within(lt, tl::COMBAT_START, tl::COMBAT_END);
        let traveling = qt_state == QuantumTravelState::Traveling;
        let speed = if landed {
            0.0
        } else if lt < tl::QT_TRAVEL {
            ascent_speed(lt) + (1.0 + ascent_speed(lt) / 200.0).min(6.0) * n.speed.v
        } else if lt < tl::QT_ARRIVE {
            let peak = (QT_DISTANCE_M * std::f64::consts::PI / (2.0 * (tl::QT_ARRIVE - tl::QT_TRAVEL))) as f32;
            300.0 + peak * (std::f32::consts::PI * qt_x as f32).sin()
        } else if lt < tl::COMBAT_START {
            300.0 - 120.0 * ramp(lt, tl::QT_ARRIVE, tl::COMBAT_START) + 3.0 * n.speed.v
        } else if in_combat {
            175.0 + 55.0 * ((lt * 0.45).sin() as f32) + 20.0 * n.speed.v
        } else if lt < tl::LEAVE_PILOT {
            30.0 * (1.0 - ramp(lt, tl::COMBAT_END, tl::COMBAT_END + 6.0)) + 0.3 * n.speed.v.abs()
        } else {
            1.5 + 0.3 * n.speed.v.abs()
        }
        .max(0.0);
        let speed = speed.min(0.2 * RATE_SPEED_OF_LIGHT * 1.5);

        let alt_fn = |t: f64| -> Option<f32> {
            if t < tl::QT_TRAVEL {
                Some(ascent_altitude(t))
            } else if t < tl::QT_ARRIVE {
                None
            } else {
                Some(32_000.0 - 12_000.0 * ramp(t, tl::QT_ARRIVE, tl::COMBAT_END))
            }
        };
        let altitude = alt_fn(lt).map(|a| if landed { a } else { a + 4.0 * n.slow.v });
        let vertical_speed = match (alt_fn(lt - 0.25), alt_fn(lt + 0.25)) {
            (Some(a), Some(b)) if !landed => (b - a) / 0.5 + 0.4 * n.fast.v,
            _ => 0.0,
        };
        let near_hurston = lt < tl::QT_TRAVEL;
        let radar_altitude = match altitude {
            Some(_) if landed => 1.8,
            Some(a) if near_hurston => (a - HANGAR_ALT - 30.0 * n.slow.v.abs()).max(2.0),
            Some(a) => (a - 600.0 - 150.0 * n.slow.v).max(0.0),
            None => 0.0,
        };
        let atmospheric_density = match altitude {
            Some(a) if near_hurston => 1.12 * (-(a - HANGAR_ALT) / 8_500.0).exp(),
            Some(a) => 0.35 * (-a / 7_000.0).exp(),
            None => 0.0,
        };
        let heading = {
            let base = if lt < 60.0 {
                274.0
            } else if lt < 95.0 {
                274.0 + 36.0 * sstep(lt, 60.0, 80.0)
            } else if in_combat {
                120.0 + 140.0 * ((lt * 0.21).sin() as f32) + 30.0 * ((lt * 0.73).cos() as f32)
            } else {
                118.0
            };
            (base + 4.0 * n.heading.v).rem_euclid(360.0)
        };
        let hydrogen_fuel = (1.0
            - 0.08 * ramp(lt, tl::TAKEOFF, 95.0)
            - 0.03 * ramp(lt, tl::QT_ARRIVE, tl::COMBAT_START)
            - 0.15 * ramp(lt, tl::COMBAT_START, tl::COMBAT_END))
        .clamp(0.0, 1.0);
        let quantum_fuel = 1.0 - 0.02 * ramp(lt, tl::QT_ALIGN, tl::QT_TRAVEL) - 0.21 * ramp(lt, tl::QT_TRAVEL, tl::QT_ARRIVE);

        // boost
        let want_boost = s.pilot && in_any(lt, BOOST_WINDOWS);
        if self.boost_locked && self.boost_reserves > 0.4 {
            self.boost_locked = false;
        }
        let engaged = want_boost && !self.boost_locked;
        if engaged {
            self.boost_reserves = (self.boost_reserves - 0.13 * dt).max(0.0);
        } else {
            self.boost_reserves = (self.boost_reserves + 0.05 * dt).min(1.0);
        }
        let critical = self.boost_reserves < 0.15;
        if critical {
            self.boost_locked = true;
        }
        let boost = VehicleThrusterBoost {
            engaged,
            output: if engaged { (0.92 + 0.06 * n.fast.v).clamp(0.0, 1.0) } else { 0.0 },
            reserves: self.boost_reserves,
            critical,
        };

        // g meter
        let g_now = if landed || !power.engines {
            1.0
        } else if traveling {
            0.0
        } else if in_combat {
            (2.6 + 1.8 * ((lt * 0.9).sin() as f32).abs() + 0.5 * n.g.v).max(0.2)
        } else if within(lt, tl::TAKEOFF, 95.0) {
            1.4 + if engaged { 1.1 } else { 0.0 } + 0.15 * n.g.v
        } else {
            (0.3 + 0.1 * n.g.v).abs()
        };
        self.g_peak = self.g_peak.max(g_now);

        // shields (stateful)
        let mut hitting = false;
        if s.pilot || s.turret {
            let mut dmg = [0.0f32; 4];
            for &(a, b, d) in HIT_WINDOWS {
                if within(lt, a, b) {
                    hitting = true;
                    dmg = d;
                }
            }
            if hitting {
                self.last_hit = lt;
            }
            let regen = if lt - self.last_hit > 3.0 { 0.07 } else { 0.0 };
            for (face, d) in self.shields.iter_mut().zip(dmg) {
                if !power.shield_generators || !power.shield_emitters {
                    *face = (*face - 0.5 * dt).max(0.0);
                } else {
                    *face = (*face + regen * dt - d * dt * (1.0 + 0.3 * n.fast.v)).clamp(0.0, 1.0);
                }
            }
        }
        let faces = self.shields.to_vec();
        let level = faces.iter().sum::<f32>() / faces.len() as f32;
        let min_face = faces.iter().cloned().fold(1.0f32, f32::min);

        let health = (1.0 - 0.12 * ramp(lt, 164.0, 168.0) - 0.18 * ramp(lt, 174.0, 178.0) - 0.08 * ramp(lt, 179.0, 181.0)).clamp(0.0, 1.0);

        // annunciators
        let nominal_or_off = |on: bool| if on { Ann::Nominal } else { Ann::Off };
        let shld = if !power.shield_generators {
            Ann::Off
        } else if min_face < 0.25 && lt >= tl::COMBAT_START {
            Ann::MajorFlashing
        } else if min_face < 0.5 && lt >= tl::COMBAT_START {
            Ann::MinorFlashing
        } else {
            Ann::Nominal
        };
        let annunciators = VehicleAnnunciator {
            pwr: if !power.powerplants {
                Ann::Off
            } else if within(lt, 175.0, 182.0) {
                Ann::MinorOn
            } else {
                Ann::Nominal
            } as i32,
            wpn: if !power.weapons {
                Ann::Off
            } else if within(lt, 176.0, 180.0) {
                Ann::MinorFlashing
            } else if within(lt, 180.0, tl::LEAVE_TURRET) {
                Ann::MinorOn
            } else {
                Ann::Nominal
            } as i32,
            thr: if !power.engines {
                Ann::Off
            } else if health < 0.7 {
                Ann::MinorOn
            } else {
                Ann::Nominal
            } as i32,
            shld: shld as i32,
            cool: if !power.coolers {
                Ann::Off
            } else if within(lt, 160.0, 170.0) {
                Ann::MinorFlashing
            } else if within(lt, 170.0, 176.0) {
                Ann::MinorOn
            } else {
                Ann::Nominal
            } as i32,
            qdrv: match qt_state {
                QuantumTravelState::Off => Ann::Off,
                QuantumTravelState::Cooldown => Ann::MinorOn,
                _ => Ann::Nominal,
            } as i32,
            radr: if power.sensors && lt < self.ov.ping_until {
                Ann::MinorFlashing
            } else {
                nominal_or_off(power.sensors)
            } as i32,
            prox: if !power.sensors {
                Ann::Off
            } else if within(lt, tl::TAKEOFF, 56.0) {
                Ann::MinorOn
            } else {
                Ann::Nominal
            } as i32,
            hit: if !power.sensors {
                Ann::Off
            } else if hitting {
                Ann::MajorFlashing
            } else {
                Ann::Nominal
            } as i32,
            misl: if !power.sensors {
                Ann::Off
            } else if within(lt, MISSILE_WARNING.0, MISSILE_WARNING.1) {
                Ann::MajorFlashing
            } else {
                Ann::Nominal
            } as i32,
        };

        // doors / lights
        let doors_open = self.ov.doors_open.unwrap_or(lt < ep + 4.0 || lt >= tl::LEAVE_TURRET - 0.5);
        let doors_locked =
            self.ov.doors_locked.unwrap_or(within(lt, ep + 8.0, tl::LEAVE_TURRET - 2.0)) && !doors_open;
        let lights_enabled = self.ov.lights.unwrap_or(
            (within(lt, ep + 4.0, 92.0) || within(lt, tl::COMBAT_END, tl::LEAVE_TURRET)) && power.powerplants,
        );
        ctx.doors_open = doors_open;
        ctx.doors_locked = doors_locked;
        ctx.lights = lights_enabled;

        // settings
        let esp = self.ov.esp.unwrap_or(true);
        let gsafe = self.ov.gsafe.unwrap_or(true);
        let cruise = self.ov.cruise.unwrap_or(within(lt, 82.0, 94.0));
        let light_amp = self.ov.light_amp.unwrap_or(within(lt, 120.0, tl::QT_ARRIVE) || lt >= 200.0);
        ctx.esp = esp;
        ctx.gsafe = gsafe;
        ctx.cruise = cruise;
        ctx.light_amp = light_amp;
        let core = power.engines;
        let gear_down = matches!(gear, Dep::Deployed | Dep::Deploying);
        let settings = VehicleFlightSettings {
            ifcs_coupled: avail(true, core),
            ifcs_esp: avail(true, core && esp),
            ifcs_gravity_compensation: avail(true, core),
            ifcs_g_safe: avail(true, core && gsafe),
            ifcs_cruise_mode: avail(mode == VehicleMasterMode::Navigation, core && cruise),
            ifcs_spacebreak_enables_boost: true,
            ifcs_speed_limiter: avail(true, core && lt < 60.0),
            ifcs_proximity_assist: avail(true, core),
            ifcs_proximity_assist_landing: avail(true, core && gear_down),
            ifcs_stability: avail(true, core),
            ifcs_core: avail(power.powerplants, core),
            advanced_hud_enabled_scm: true,
            advanced_hud_enabled_nav: false,
            advanced_hud_labels: true,
            course_prediction: false,
            ifcs_wind_compensation: avail(true, core && atmospheric_density > 0.1),
            ifcs_g_safe_disabled_by_boost: true,
            ifcs_command_behaviour: avail(true, core && atmospheric_density > 0.3),
            flight_light_amplification: light_amp,
        };

        VehicleFrame {
            state: Some(VehicleState {
                name: "Drake Cutlass Black".into(),
                class_name: "DRAK_Cutlass_Black".into(),
                manufacturer: "Drake Interplanetary".into(),
                r#type: VehicleType::Spaceship as i32,
                lights_enabled,
                doors: Some(VehicleDoorState {
                    open_state: if doors_open { DoorOpenState::Opened } else { DoorOpenState::Closed } as i32,
                    lock_state: if doors_locked { DoorLockState::Locked } else { DoorLockState::Unlocked } as i32,
                }),
                annunciators: Some(annunciators),
                flight: Some(VehicleFlight {
                    state: Some(VehicleFlightState {
                        is_landed: landed,
                        gear: Some(gear as i32),
                        vtol: Some(vtol as i32),
                        transformation: None,
                    }),
                    settings: Some(settings),
                    instruments: Some(VehicleFlightInstruments {
                        speed,
                        hydrogen_fuel,
                        quantum_fuel: Some(quantum_fuel),
                        g_meter: Some(Gauge { current: g_now, max: self.g_peak }),
                        boost: Some(boost),
                        altitude,
                        radar_altitude,
                        vertical_speed_indicator: vertical_speed,
                        atmospheric_density,
                        heading,
                    }),
                }),
                power: Some(power),
                shields: power.shield_generators.then_some(VehicleShields { level, faces }),
                health: Some(health),
                master_mode: power.powerplants.then_some(VehicleMasterModeState { mode: mode as i32, spooled }),
                quantum_travel: Some(quantum_travel),
            }),
        }
    }

    fn weapons_frame(&mut self, s: &Scene, ctx: &mut Ctx) -> Option<WeaponsFrame> {
        let lt = s.lt;
        if s.pilot && !ctx.weapons_power && lt < tl::ENTER_PILOT + 7.0 {
            return None;
        }
        let ready_base = ctx.weapons_power
            && !s.armistice()
            && ctx.master_mode == VehicleMasterMode::Scm
            && ctx.qt_state != QuantumTravelState::Traveling;
        let badger_destroyed = lt >= 178.0;
        let (names, presets): (Vec<&str>, Vec<(&str, Vec<bool>)>) = if s.pilot {
            (
                vec![
                    "CF-337 Panther Repeater",
                    "CF-337 Panther Repeater",
                    "CF-227 Badger Repeater",
                    "CF-227 Badger Repeater",
                ],
                vec![
                    ("All Weapons", vec![true, true, true, true]),
                    ("Group 1 - Panthers", vec![true, true, false, false]),
                    ("Group 2 - Badgers", vec![false, false, true, true]),
                ],
            )
        } else {
            (
                vec!["CF-227 Badger Repeater (Turret)", "CF-227 Badger Repeater (Turret)"],
                vec![("Turret", vec![true, true])],
            )
        };
        let scripted_preset = if s.pilot && within(lt, 150.0, 170.0) { 1 } else { 0 };
        let preset_index = self.ov.preset.unwrap_or(scripted_preset) % presets.len() as u32;
        ctx.preset = preset_index;
        ctx.preset_count = presets.len() as u32;
        let (preset_name, members) = &presets[preset_index as usize];
        let weapons = names
            .iter()
            .enumerate()
            .map(|(i, name)| {
                let destroyed = s.pilot && i == 3 && badger_destroyed;
                let powered = ctx.weapons_power && !destroyed;
                WeaponState {
                    name: (*name).into(),
                    is_powered: powered,
                    ready_to_fire: powered && ready_base,
                    contained_in_preset: members[i],
                }
            })
            .collect();
        let gimbals_locked = self.ov.gimbals_locked.unwrap_or(within(lt, 160.0, 175.0));
        ctx.gimbals_locked = gimbals_locked;
        let decoys = 24u32.saturating_sub(2 * count_before(lt, DECOY_TIMES) + self.ov.decoys_used);
        let noise = 16u32.saturating_sub(2 * count_before(lt, NOISE_TIMES) + self.ov.noise_used);
        Some(WeaponsFrame {
            settings: Some(WeaponsSettings {
                fallback_convergence_distance: true,
                magnified_ui: s.turret,
                precision_lines: true,
                staggered_fire: within(lt, 170.0, tl::COMBAT_END),
                use_lag_pips: true,
                use_single_pips: false,
                use_fading_pips: true,
                gimbals_locked,
            }),
            preset_index,
            preset_name: (*preset_name).into(),
            weapons,
            countermeasures: vec![
                Countermeasures { r#type: CountermeasureType::Decoy as i32, amount: decoys },
                Countermeasures { r#type: CountermeasureType::Noise as i32, amount: noise },
            ],
        })
    }

    fn force_feedback(&self, s: &Scene, v: &VehicleFrame) -> ForceFeedbackFrame {
        let lt = s.lt;
        let n = &self.noise;
        let inst = v
            .state
            .as_ref()
            .and_then(|st| st.flight.as_ref())
            .and_then(|f| f.instruments.as_ref());
        let speed = inst.map(|i| i.speed).unwrap_or(0.0).min(1_200.0);
        let density = inst.map(|i| i.atmospheric_density).unwrap_or(0.0);
        let g = inst.and_then(|i| i.g_meter).map(|g| g.current).unwrap_or(1.0);
        let base = (speed / 1_200.0) * (0.3 + 0.7 * density.min(1.0)) + 0.1;
        let axis = |k: f32, jitter: f32| AxisFeedback {
            resistance: (base * k + 0.05 * jitter).clamp(0.0, 1.0),
            damping: (0.2 + 0.5 * base * k + 0.03 * jitter).clamp(0.0, 1.0),
        };
        let firing = in_any(lt, FIRING_WINDOWS) || within(lt, 201.0, 203.0);
        let gunfire = if firing { (0.55 + 0.25 * n.stick.v.abs()).clamp(0.0, 1.0) } else { 0.0 };
        let stick_shaker = if within(lt, 62.0, 66.0) {
            0.35 + 0.15 * n.stick.v.abs()
        } else if g > 4.0 {
            ((g - 4.0) * 0.4).min(1.0)
        } else {
            0.0
        };
        ForceFeedbackFrame {
            angular: Some(FeedbackAxes {
                x: Some(axis(1.0, n.stick.v)),
                y: Some(axis(0.8, n.fast.v)),
                z: Some(axis(0.6, n.g.v)),
            }),
            linear: Some(FeedbackAxes {
                x: Some(axis(0.5, n.fast.v)),
                y: Some(axis(0.9, n.speed.v)),
                z: Some(axis(0.7, n.stick.v)),
            }),
            gunfire,
            stick_shaker: stick_shaker.clamp(0.0, 1.0),
        }
    }

    // -----------------------------------------------------------------------------------------
    // game / debug

    fn game_frame(&mut self, s: &Scene, abs: f64, game_time: i64) -> GameFrame {
        let debug = if self.include_debug { Some(self.debug_info(s, abs, game_time)) } else { None };
        GameFrame {
            state: s.state as i32,
            menu_open: s.menu_open,
            game_mode: if s.state == GameState::FrontEnd { String::new() } else { "SC_Default".into() },
            debug,
        }
    }

    /// Debug statistics, refreshed about once per second like the real game.
    fn debug_info(&mut self, s: &Scene, abs: f64, game_time: i64) -> GameDebugInfo {
        let second = abs.floor() as i64;
        if let Some((sec, info)) = &self.debug_cache {
            if *sec == second {
                let mut info = info.clone();
                info.universe_time_unix_ms = universe_time(game_time);
                return info;
            }
        }
        let lt = s.lt;
        let n = self.noise.clone();
        let in_combat = within(lt, tl::COMBAT_START, tl::COMBAT_END);
        let fps_base = match s.state {
            GameState::FrontEnd => 118.0,
            GameState::Loading => 24.0,
            _ if in_combat => 44.0,
            _ if s.vehicle() && within(lt, tl::TAKEOFF, 95.0) => 49.0,
            _ if lt < tl::ENTER_PILOT || lt >= tl::RESPAWN => 39.0,
            _ => 62.0,
        };
        let fps = (fps_base + 5.0 * n.fps.v + self.rng.gen_range(-1.5f32..1.5)).max(5.0);
        let frame_time_ms = 1000.0 / fps;
        let connected = s.state != GameState::FrontEnd;
        if connected && self.rng.gen_bool(0.08) {
            self.hitch_count += 1;
        }
        let spike = connected && self.rng.gen_bool(0.05);
        let info = GameDebugInfo {
            fps,
            frame_time_ms,
            main_thread_ms: frame_time_ms * (0.86 + 0.04 * n.fast.v),
            render_thread_ms: frame_time_ms * (0.68 + 0.05 * n.fast.v),
            gpu_ms: Some(frame_time_ms * (0.58 + 0.06 * n.fps.v.abs())),
            vram: Some(VideoMemory {
                used_mb: (if connected { 9_600.0 } else { 4_200.0 } + 350.0 * n.slow.v) as u32,
                budget_mb: 12_026,
            }),
            network: connected.then(|| NetworkStats {
                ping_ms: (55.0 + 18.0 * n.ping.v + if spike { 60.0 } else { 0.0 }).clamp(25.0, 400.0),
                packet_loss_percent: if spike { self.rng.gen_range(0.3f32..2.5) } else { 0.0 },
                bits_per_second_in: (380_000.0 + 140_000.0 * n.net.v).max(20_000.0) as u32,
                bits_per_second_out: (62_000.0 + 18_000.0 * n.net.v).max(5_000.0) as u32,
            }),
            server: (connected && lt >= tl::LOADING + 4.0).then(|| {
                let sfps = (24.0 + 5.0 * n.server.v).clamp(4.0, 30.0);
                ServerPerformance {
                    fps: sfps,
                    min_frame_time_ms: 1000.0 / 30.0 * (0.9 + 0.05 * n.fast.v.abs()),
                    max_frame_time_ms: 1000.0 / sfps * (1.6 + 0.5 * n.server.v.abs()),
                    hitch_count: self.hitch_count,
                }
            }),
            universe_time_unix_ms: universe_time(game_time),
            shard_id: connected.then(|| "pub_euw1b_9876543_110".to_string()),
            shard_name: connected.then(|| "EUW1B-110".to_string()),
        };
        self.debug_cache = Some((second, info.clone()));
        info
    }

    // -----------------------------------------------------------------------------------------
    // actions

    /// Applies a triggered action to the simulation, using the state of the last built frame.
    ///
    /// Only checks the game context (seat, menu, death...): the catalog lookup, `hold_ms`
    /// validation and rate limiting are done by the caller (see `server`).
    pub fn apply_action(&mut self, action: &str, hold_ms: Option<u32>) -> ActionOutcome {
        use TriggerGameActionStatus as S;
        let c = self.ctx;
        let lt = c.lt;
        if !c.in_game || c.menu_open || c.dead {
            return ActionOutcome::new(S::Filtered, "the game is blocking actions right now");
        }
        let personal = crate::actions::find(action).is_some_and(|d| d.category.starts_with("player"));
        if personal {
            return ActionOutcome::new(S::Ok, "accepted");
        }
        if !(c.pilot || c.turret) {
            return ActionOutcome::new(S::MapInactive, "vehicle action map is not active (not seated)");
        }
        let pilot_only = !matches!(action, "v_invoke_ping" | "v_light_amplification_toggle");
        if pilot_only && !c.pilot {
            return ActionOutcome::new(S::MapInactive, "action map not active in this seat");
        }
        let ok = |m: &str| ActionOutcome::new(S::Ok, m);
        let ov = &mut self.ov;
        match action {
            "v_lights" => {
                ov.lights = Some(!c.lights);
                ok(if c.lights { "lights off" } else { "lights on" })
            }
            "v_lights_on" | "v_lights_off" => {
                ov.lights = Some(action == "v_lights_on");
                ok("lights set")
            }
            "v_toggle_landing_system" | "v_deploy_landing_system" | "v_retract_landing_system" => {
                let down = matches!(c.gear, Some(Dep::Deployed | Dep::Deploying));
                let deploy = match action {
                    "v_deploy_landing_system" => true,
                    "v_retract_landing_system" => false,
                    _ => !down,
                };
                if !deploy && c.landed {
                    return ActionOutcome::new(S::Failed, "cannot retract landing gear while landed");
                }
                if deploy != down {
                    ov.gear = Some(Anim { deploy, start: lt });
                }
                ok(if deploy { "deploying landing gear" } else { "retracting landing gear" })
            }
            "v_vtol_toggle" => {
                let down = matches!(c.vtol, Some(Dep::Deployed | Dep::Deploying));
                ov.vtol = Some(Anim { deploy: !down, start: lt });
                ok(if down { "retracting VTOL" } else { "deploying VTOL" })
            }
            "v_open_all_doors" => {
                ov.doors_open = Some(true);
                ov.doors_locked = Some(false);
                ok("doors opened")
            }
            "v_close_all_doors" => {
                ov.doors_open = Some(false);
                ok("doors closed")
            }
            "v_lock_all_doors" => {
                ov.doors_open = Some(false);
                ov.doors_locked = Some(true);
                ok("doors closed and locked")
            }
            "v_unlock_all_doors" => {
                ov.doors_locked = Some(false);
                ok("doors unlocked")
            }
            "v_master_mode_cycle" | "v_master_mode_set_scm" | "v_master_mode_set_nav" => {
                let target = match action {
                    "v_master_mode_set_scm" => VehicleMasterMode::Scm,
                    "v_master_mode_set_nav" => VehicleMasterMode::Navigation,
                    _ if c.master_mode == VehicleMasterMode::Scm => VehicleMasterMode::Navigation,
                    _ => VehicleMasterMode::Scm,
                };
                if c.qt_state == QuantumTravelState::Traveling {
                    return ActionOutcome::new(S::Filtered, "cannot change master mode during quantum travel");
                }
                if target != c.master_mode {
                    ov.master_mode = Some((target, lt));
                }
                ok(if target == VehicleMasterMode::Scm { "master mode SCM" } else { "master mode NAV" })
            }
            "v_set_quantum_mode" => match c.qt_state {
                QuantumTravelState::Off => {
                    ov.qdrive_on = Some(true);
                    ok("quantum drive on")
                }
                QuantumTravelState::Idle => {
                    ov.qdrive_on = Some(false);
                    ok("quantum drive off")
                }
                _ => ActionOutcome::new(S::Filtered, "quantum drive busy"),
            },
            "v_flightready" => {
                ov.power_all = None;
                ov.flightready_at = Some(lt);
                ok("flight ready")
            }
            "v_power_toggle" => {
                ov.power_all = Some(!c.all_power);
                ok(if c.all_power { "power off" } else { "power on" })
            }
            "v_power_toggle_shields" => {
                ov.shields_power = Some(!c.shields_power);
                ok(if c.shields_power { "shields off" } else { "shields on" })
            }
            "v_power_toggle_weapons" => {
                ov.weapons_power = Some(!c.weapons_power);
                ok(if c.weapons_power { "weapons off" } else { "weapons on" })
            }
            "v_power_toggle_thrusters" => {
                ov.engines_power = Some(!c.engines_power);
                ok(if c.engines_power { "engines off" } else { "engines on" })
            }
            "v_ifcs_toggle_esp" => {
                ov.esp = Some(!c.esp);
                ok("ESP toggled")
            }
            "v_ifcs_toggle_gforce_safety" => {
                ov.gsafe = Some(!c.gsafe);
                ok("G-Safe toggled")
            }
            "v_ifcs_speed_limiter_toggle" => {
                ov.cruise = Some(!c.cruise);
                ok("cruise control toggled")
            }
            "v_ifcs_reset_gmeter_max" => {
                self.g_peak = 1.0;
                ok("g-meter peak reset")
            }
            "v_weapon_gimbals_state_toggle" => {
                ov.gimbals_locked = Some(!c.gimbals_locked);
                ok("gimbal lock toggled")
            }
            "v_light_amplification_toggle" => {
                ov.light_amp = Some(!c.light_amp);
                ok("light amplification toggled")
            }
            "v_invoke_ping" => {
                ov.ping_until = lt + 1.0 + hold_ms.unwrap_or(0) as f64 / 1000.0;
                ok("radar ping")
            }
            // Known to the game, without an effect on the simulated telemetry.
            a if crate::actions::find(a).is_some() => ok("accepted"),
            _ => ActionOutcome::new(S::UnknownAction, format!("unknown action {action}")),
        }
    }
}

/// Ground speed during take-off and climb out of Hurston (no noise), m/s.
fn ascent_speed(t: f64) -> f32 {
    if t < tl::TAKEOFF {
        0.0
    } else if t < 58.0 {
        40.0 * sstep(t, tl::TAKEOFF, 58.0)
    } else if t < 95.0 {
        40.0 + 1_110.0 * sstep(t, 58.0, 82.0)
    } else {
        1_150.0 - 850.0 * sstep(t, 95.0, tl::QT_ALIGN + 4.0)
    }
}

/// Altitude above sea level during the climb: VTOL hover out of the hangar, then the
/// integral of the climb component of [`ascent_speed`].
fn ascent_altitude(t: f64) -> f32 {
    let hover = 60.0 * sstep(t, tl::TAKEOFF, 56.0);
    if t <= 56.0 {
        return HANGAR_ALT + hover;
    }
    // Fixed integration grid so that successive calls are consistent (smooth vertical speed).
    let climb = |x: f64| ascent_speed(x) as f64 * (0.85 - 0.4 * sstep(x, 93.0, 97.0) as f64);
    const H: f64 = 0.25;
    let mut integral = 0.0;
    let mut a = 56.0;
    while a < t {
        let b = (a + H).min(t);
        integral += (climb(a) + climb(b)) * 0.5 * (b - a);
        a = b;
    }
    HANGAR_ALT + hover + integral as f32
}

/// SC universe clock: real time shifted 930 years into the future.
fn universe_time(game_time: i64) -> i64 {
    const SHIFT_MS: i64 = (930.0 * 365.2425 * 86_400_000.0) as i64;
    game_time + SHIFT_MS
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    const DT: f64 = 0.05;

    fn run_loop(sim: &mut Simulator) -> Vec<TelemetryStreamResponse> {
        let steps = (LOOP_SECS / DT) as usize + 2;
        (0..steps).map(|i| sim.frame(Duration::from_secs_f64(i as f64 * DT))).collect()
    }

    #[test]
    fn frames_are_well_formed_and_sequence_monotonic() {
        let mut sim = Simulator::new(1);
        let frames = run_loop(&mut sim);
        let mut last_seq = 0;
        let mut last_time = i64::MIN;
        for f in &frames {
            let h = f.header.expect("header");
            assert_eq!(h.sequence, last_seq + 1);
            assert!(h.game_time_unix_ms >= last_time);
            last_seq = h.sequence;
            last_time = h.game_time_unix_ms;
            let g = f.game.as_ref().expect("game frame always present");
            assert!(g.debug.is_some());
            if let Some(v) = &f.vehicle {
                let st = v.state.as_ref().unwrap();
                assert!(!st.name.is_empty());
                let inst = st.flight.as_ref().unwrap().instruments.as_ref().unwrap();
                assert!(inst.speed.is_finite() && inst.speed >= 0.0);
                assert!((0.0..=1.0).contains(&inst.hydrogen_fuel));
                assert!((0.0..=360.0).contains(&inst.heading));
                if let Some(sh) = &st.shields {
                    assert_eq!(sh.faces.len(), 4);
                    assert!(sh.faces.iter().all(|x| (0.0..=1.0).contains(x)));
                }
                assert!(f.actor.is_some(), "vehicle implies actor");
            }
            if let Some(a) = &f.actor {
                let v = a.vitals.as_ref().unwrap();
                let h = v.health.unwrap();
                assert!(h.current >= 0.0 && h.current <= h.max);
                assert_eq!(g.state, GameState::InGame as i32);
            }
        }
    }

    #[test]
    fn all_subframes_and_events_appear_in_a_loop() {
        let mut sim = Simulator::new(7);
        let frames = run_loop(&mut sim);
        let mut events = HashSet::new();
        let mut states = HashSet::new();
        let mut loco = HashSet::new();
        let mut qt = HashSet::new();
        let mut gear = HashSet::new();
        let (mut veh, mut wpn, mut ff, mut tur, mut contract, mut crime, mut menu, mut armistice_off) =
            (false, false, false, false, false, false, false, false);
        let mut uec = HashSet::new();
        let mut modes = HashSet::new();
        let mut ann_flashing = false;
        for f in &frames {
            states.insert(f.game.as_ref().unwrap().state);
            menu |= f.game.as_ref().unwrap().menu_open;
            if let Some(e) = &f.events {
                assert!(!e.events.is_empty());
                events.extend(e.events.iter().map(|e| e.r#type));
            }
            if let Some(v) = &f.vehicle {
                veh = true;
                let st = v.state.as_ref().unwrap();
                qt.insert(st.quantum_travel.as_ref().unwrap().state);
                gear.insert(st.flight.as_ref().unwrap().state.unwrap().gear.unwrap());
                if let Some(m) = st.master_mode {
                    modes.insert(m.mode);
                }
                ann_flashing |= st.annunciators.unwrap().shld == Ann::MajorFlashing as i32;
            }
            wpn |= f.weapons.is_some();
            ff |= f.force_feedback.is_some();
            tur |= f.turret.is_some();
            if let Some(a) = &f.actor {
                let st = a.state.as_ref().unwrap();
                loco.insert(st.locomotion);
                contract |= st.tracked_contract.is_some();
                crime |= st.crime_stat > 0;
                uec.insert(st.uec_balance);
                armistice_off |= st.location.as_ref().is_some_and(|l| !l.armistice_zone);
            }
        }
        for t in [
            GameEventType::ActorSpawn,
            GameEventType::ActorDead,
            GameEventType::ActorEnterSeat,
            GameEventType::ActorLeaveSeat,
            GameEventType::ActorRespawn,
            GameEventType::ActorDowned,
        ] {
            assert!(events.contains(&(t as i32)), "missing event {t:?}");
        }
        assert_eq!(states.len(), 3);
        assert!(veh && wpn && ff && tur && contract && crime && menu && armistice_off && ann_flashing);
        assert!(uec.len() >= 2);
        assert_eq!(loco.len(), 4, "on foot, EVA, seated, unspecified (dead)");
        assert_eq!(qt.len(), 5);
        assert!(gear.contains(&(Dep::Retracting as i32)) && gear.contains(&(Dep::Retracted as i32)));
        assert_eq!(modes.len(), 2);
    }

    #[test]
    fn events_emitted_once_per_occurrence() {
        let mut sim = Simulator::new(3);
        let frames = run_loop(&mut sim);
        let spawns = frames
            .iter()
            .filter_map(|f| f.events.as_ref())
            .flat_map(|e| e.events.iter())
            .filter(|e| e.r#type == GameEventType::ActorSpawn as i32)
            .count();
        assert_eq!(spawns, 1);
        let seats = frames
            .iter()
            .filter_map(|f| f.events.as_ref())
            .flat_map(|e| e.events.iter())
            .filter(|e| e.r#type == GameEventType::ActorEnterSeat as i32)
            .count();
        assert_eq!(seats, 2);
    }

    #[test]
    fn deterministic_for_same_seed() {
        let mut a = Simulator::new(9).with_start_unix_ms(0);
        let mut b = Simulator::new(9).with_start_unix_ms(0);
        for i in 0..200 {
            let t = Duration::from_millis(i * 50 + 60_000);
            assert_eq!(a.frame(t), b.frame(t));
        }
    }

    #[test]
    fn actions_apply_to_simulation() {
        let mut sim = Simulator::new(5);
        // on foot: vehicle map inactive
        sim.frame(Duration::from_secs(20));
        assert_eq!(sim.apply_action("v_lights", None).status, TriggerGameActionStatus::MapInactive);
        // in flight after gear retracted
        let t = Duration::from_secs(70);
        let f = sim.frame(t);
        let lights_before = f.vehicle.unwrap().state.unwrap().lights_enabled;
        assert_eq!(sim.apply_action("v_lights", None).status, TriggerGameActionStatus::Ok);
        assert_eq!(sim.apply_action("v_deploy_landing_system", None).status, TriggerGameActionStatus::Ok);
        let f = sim.frame(t + Duration::from_millis(50));
        let st = f.vehicle.unwrap().state.unwrap();
        assert_ne!(st.lights_enabled, lights_before);
        assert_eq!(st.flight.unwrap().state.unwrap().gear, Some(Dep::Deploying as i32));
        let f = sim.frame(t + Duration::from_secs(4));
        assert_eq!(
            f.vehicle.unwrap().state.unwrap().flight.unwrap().state.unwrap().gear,
            Some(Dep::Deployed as i32)
        );
        assert_eq!(sim.apply_action("nope", None).status, TriggerGameActionStatus::UnknownAction);
    }

    #[test]
    fn scenarios_parse_and_offset() {
        for n in Scenario::NAMES {
            assert!(Scenario::parse(n).is_some());
        }
        let mut sim = Simulator::new(1).with_scenario(Scenario::Combat);
        let f = sim.frame(Duration::ZERO);
        assert!(f.vehicle.is_some());
    }

    #[test]
    fn debug_can_be_disabled() {
        let mut sim = Simulator::new(1).with_debug_info(false);
        assert!(sim.frame(Duration::ZERO).game.unwrap().debug.is_none());
    }
}
