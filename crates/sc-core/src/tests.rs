use std::path::PathBuf;
use std::time::{Duration, Instant};

use sc_proto::*;

use crate::fmt::*;
use crate::*;

const MS50: Duration = Duration::from_millis(50);

fn tmp_dir(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!(
        "sc-core-test-{}-{}-{}",
        name,
        std::process::id(),
        chrono::Local::now().timestamp_nanos_opt().unwrap_or(0)
    ));
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn base(seq: u64, state: GameState) -> TelemetryStreamResponse {
    TelemetryStreamResponse {
        header: Some(FrameHeader { sequence: seq, game_time_unix_ms: 0 }),
        game: Some(GameFrame { state: state as i32, ..Default::default() }),
        ..Default::default()
    }
}

fn in_game(seq: u64) -> TelemetryStreamResponse {
    base(seq, GameState::InGame)
}

fn actor_state(f: &mut TelemetryStreamResponse) -> &mut ActorState {
    let a = f.actor.get_or_insert_with(Default::default);
    a.state.get_or_insert_with(Default::default)
}

fn vitals(f: &mut TelemetryStreamResponse) -> &mut ActorVitals {
    let a = f.actor.get_or_insert_with(Default::default);
    a.vitals.get_or_insert_with(Default::default)
}

fn vehicle<'a>(f: &'a mut TelemetryStreamResponse, name: &str) -> &'a mut VehicleState {
    let v = f.vehicle.get_or_insert_with(Default::default);
    let s = v.state.get_or_insert_with(Default::default);
    s.name = name.to_string();
    s
}

fn instruments(v: &mut VehicleState) -> &mut VehicleFlightInstruments {
    let fl = v.flight.get_or_insert_with(Default::default);
    fl.instruments.get_or_insert_with(Default::default)
}

fn set_qt(v: &mut VehicleState, st: QuantumTravelState, dest: Option<&str>) {
    v.quantum_travel = Some(VehicleQuantumTravel {
        state: st as i32,
        destination: dest.map(|d| LocationName { id: d.into(), display_name: d.into() }),
        ..Default::default()
    });
}

fn add_event(f: &mut TelemetryStreamResponse, t: game_event::GameEventType) {
    f.events
        .get_or_insert_with(Default::default)
        .events
        .push(GameEvent { r#type: t as i32 });
}

fn messages(s: &TelemetryState) -> Vec<String> {
    s.events.iter().map(|e| e.message.clone()).collect()
}

fn has(s: &TelemetryState, m: &str) -> bool {
    s.events.iter().any(|e| e.message == m)
}

fn count(s: &TelemetryState, m: &str) -> usize {
    s.events.iter().filter(|e| e.message == m).count()
}

/// Feeds frames built by `f(i)` every 50 ms starting at `start`, from seq `from`.
fn feed(
    s: &mut TelemetryState,
    start: Instant,
    from: u64,
    n: u64,
    mut f: impl FnMut(u64) -> TelemetryStreamResponse,
) -> Instant {
    let mut now = start;
    for i in 0..n {
        now = start + MS50 * i as u32;
        s.ingest(f(from + i), now);
    }
    now
}

// ---------------------------------------------------------------- History

#[test]
fn history_push_and_prune() {
    let mut h = History::default();
    for i in 0..100 {
        h.push(i as f64, i as f64 * 2.0, 10.0);
    }
    assert_eq!(h.points.front().unwrap()[0], 89.0);
    assert_eq!(h.last(), Some(198.0));
    assert_eq!(h.len(), 11);
    assert_eq!(h.min_max(), Some((178.0, 198.0)));
    h.push(100.0, f64::NAN, 10.0);
    assert_eq!(h.len(), 11, "NaN ignored");
}

// ---------------------------------------------------------------- Frame rate

#[test]
fn frame_rate_and_drops() {
    let mut s = TelemetryState::new(60);
    let t0 = Instant::now();
    let end = feed(&mut s, t0, 1, 40, in_game);
    assert!((s.rate.hz - 20.0).abs() < 0.5, "hz = {}", s.rate.hz);
    assert_eq!(s.rate.total, 40);
    assert_eq!(s.rate.dropped, 0);
    // gap of 3 frames
    s.ingest(in_game(44), end + MS50);
    assert_eq!(s.rate.dropped, 3);
    // duplicate: ignored entirely
    s.ingest(in_game(44), end + MS50 * 2);
    assert_eq!(s.rate.total, 41);
    // stall + gap: not counted as drops
    s.ingest(in_game(500), end + Duration::from_secs(5));
    assert_eq!(s.rate.dropped, 3);
    // sequence reset (game restart)
    s.ingest(in_game(1), end + Duration::from_secs(5) + MS50);
    assert_eq!(s.rate.dropped, 3);
    assert!(messages(&s).iter().any(|m| m.contains("réinitialisé")));
    s.ingest(in_game(2), end + Duration::from_secs(5) + MS50 * 2);
    assert_eq!(s.rate.dropped, 3);
}

#[test]
fn stale_detection() {
    let mut s = TelemetryState::new(60);
    let t0 = Instant::now();
    assert!(s.is_stale(t0));
    s.ingest(in_game(1), t0);
    assert!(!s.is_stale(t0 + Duration::from_millis(1900)));
    assert!(s.is_stale(t0 + Duration::from_millis(2100)));
}

// ---------------------------------------------------------------- Game state / session

#[test]
fn session_starts_on_first_in_game_frame() {
    let mut s = TelemetryState::new(60);
    let t0 = Instant::now();
    s.ingest(base(1, GameState::FrontEnd), t0);
    s.ingest(base(2, GameState::Loading), t0 + MS50);
    assert!(s.session.started.is_none());
    s.ingest(base(3, GameState::InGame), t0 + MS50 * 2);
    assert_eq!(s.session.started, Some(t0 + MS50 * 2));
    assert!(s.session.started_at.is_some());
    s.ingest(base(4, GameState::InGame), t0 + MS50 * 3);
    assert_eq!(messages(&s), vec!["Menu principal", "Chargement", "En jeu"]);
}

#[test]
fn shard_change_event() {
    let mut s = TelemetryState::new(60);
    let t0 = Instant::now();
    let mk = |seq, name: &str| {
        let mut f = in_game(seq);
        f.game.as_mut().unwrap().debug = Some(GameDebugInfo {
            shard_name: Some(name.into()),
            ..Default::default()
        });
        f
    };
    s.ingest(mk(1, "EU-1"), t0);
    s.ingest(mk(2, "EU-1"), t0 + MS50);
    s.ingest(mk(3, "US-2"), t0 + MS50 * 2);
    assert_eq!(count(&s, "Shard : EU-1"), 1);
    assert!(has(&s, "Shard : US-2"));
}

// ---------------------------------------------------------------- Economy

#[test]
fn uec_tracking_and_rate() {
    let mut s = TelemetryState::new(600);
    let t0 = Instant::now();
    let mk = |seq, bal| {
        let mut f = in_game(seq);
        actor_state(&mut f).uec_balance = bal;
        f
    };
    // 0 before the server sends the balance is ignored as a start value
    s.ingest(mk(1, 0), t0);
    assert_eq!(s.session.uec_start, None);
    s.ingest(mk(2, 100_000), t0 + MS50);
    assert_eq!(s.session.uec_start, Some(100_000));
    assert!(s.events.iter().all(|e| e.kind != EventKind::Economy), "no spurious sync event");
    s.ingest(mk(3, 112_500), t0 + MS50 * 2);
    assert_eq!(s.session.uec_delta, 12_500);
    assert!(has(&s, "+12 500 aUEC (solde : 112 500 aUEC)"), "{:?}", messages(&s));
    assert_eq!(s.session.uec_per_hour, 0.0, "not meaningful before 1 min");
    // 30 min later
    s.ingest(mk(4, 112_500), t0 + Duration::from_secs(1800));
    assert!((s.session.uec_per_hour - 25_000.0).abs() < 5.0, "{}", s.session.uec_per_hour);
    s.ingest(mk(5, 110_000), t0 + Duration::from_secs(1801));
    assert!(has(&s, "-2 500 aUEC (solde : 110 000 aUEC)"));
    assert_eq!(s.session.uec_current, Some(110_000));
}

#[test]
fn crime_stat_changes() {
    let mut s = TelemetryState::new(60);
    let t0 = Instant::now();
    feed(&mut s, t0, 1, 6, |i| {
        let mut f = in_game(i);
        actor_state(&mut f).crime_stat = if i < 3 { 0 } else if i < 5 { 2 } else { 1 };
        f
    });
    assert!(has(&s, "CrimeStat : 0 › 2"));
    assert!(has(&s, "CrimeStat : 2 › 1"));
    assert_eq!(s.session.max_crime_stat, 2);
}

fn contract_frame(seq: u64, id: &str, done: u32, total: u32, obj: &str, details: bool) -> TelemetryStreamResponse {
    let mut f = in_game(seq);
    actor_state(&mut f).tracked_contract = Some(ActorContract {
        revision: done,
        details: details.then(|| ContractDetails {
            contract_id: id.into(),
            title: format!("Livraison {id}"),
            current_objective: Some(ContractObjective { text: obj.into() }),
            objectives_completed: done,
            objectives_total: total,
            ..Default::default()
        }),
    });
    f
}

#[test]
fn contract_completion_counted_once() {
    let mut s = TelemetryState::new(60);
    let t0 = Instant::now();
    s.ingest(contract_frame(1, "c1", 0, 2, "Prendre la boîte", true), t0);
    // details absent in later frames: keep the last ones
    s.ingest(contract_frame(2, "c1", 0, 2, "", false), t0 + MS50);
    assert_eq!(s.contract.as_ref().unwrap().contract_id, "c1");
    s.ingest(contract_frame(3, "c1", 1, 2, "Livrer la boîte", true), t0 + MS50 * 2);
    s.ingest(contract_frame(4, "c1", 2, 2, "Livrer la boîte", true), t0 + MS50 * 3);
    s.ingest(contract_frame(5, "c1", 2, 2, "Livrer la boîte", true), t0 + MS50 * 4);
    assert_eq!(s.session.contracts_completed, 1);
    assert!(has(&s, "Nouveau contrat suivi : Livraison c1"));
    assert!(has(&s, "Objectif : Prendre la boîte"));
    assert_eq!(count(&s, "Objectif : Livrer la boîte"), 1);
    assert_eq!(count(&s, "Contrat terminé : Livraison c1"), 1);
}

#[test]
fn contract_completed_by_payout_after_untrack() {
    let mut s = TelemetryState::new(60);
    let t0 = Instant::now();
    let mut f = contract_frame(1, "c2", 1, 3, "Tuer la cible", true);
    actor_state(&mut f).uec_balance = 5_000;
    s.ingest(f, t0);
    let mut f = in_game(2);
    actor_state(&mut f).uec_balance = 5_000;
    s.ingest(f, t0 + MS50);
    assert!(s.contract.is_none());
    let mut f = in_game(3);
    actor_state(&mut f).uec_balance = 25_000;
    s.ingest(f, t0 + Duration::from_secs(3));
    assert_eq!(s.session.contracts_completed, 1);
    assert!(has(&s, "Contrat terminé : Livraison c2"));
}

#[test]
fn untracked_contract_without_payout_not_counted() {
    let mut s = TelemetryState::new(60);
    let t0 = Instant::now();
    let mut f = contract_frame(1, "c3", 1, 3, "x", true);
    actor_state(&mut f).uec_balance = 5_000;
    s.ingest(f, t0);
    let mut f = in_game(2);
    actor_state(&mut f).uec_balance = 5_000;
    s.ingest(f, t0 + MS50);
    let mut f = in_game(3);
    actor_state(&mut f).uec_balance = 9_000;
    s.ingest(f, t0 + Duration::from_secs(60));
    assert_eq!(s.session.contracts_completed, 0);
}

// ---------------------------------------------------------------- Game events

#[test]
fn game_events_counted_and_logged() {
    let mut s = TelemetryState::new(60);
    let t0 = Instant::now();
    let mut f = in_game(1);
    add_event(&mut f, game_event::GameEventType::ActorDowned);
    add_event(&mut f, game_event::GameEventType::ActorDead);
    s.ingest(f, t0);
    let mut f = in_game(2);
    add_event(&mut f, game_event::GameEventType::ActorRespawn);
    add_event(&mut f, game_event::GameEventType::ActorSpawn);
    s.ingest(f, t0 + MS50);
    let mut f = in_game(3);
    add_event(&mut f, game_event::GameEventType::ActorEnterSeat);
    actor_state(&mut f).seat_name = "Siège pilote".into();
    s.ingest(f, t0 + MS50 * 2);
    let mut f = in_game(4);
    add_event(&mut f, game_event::GameEventType::ActorLeaveSeat);
    s.ingest(f, t0 + MS50 * 3);

    assert_eq!((s.session.deaths, s.session.downs, s.session.respawns), (1, 1, 1));
    for m in [
        "Personnage à terre",
        "Mort du personnage",
        "Réapparition",
        "Apparition du personnage",
        "Entrée dans le siège : Siège pilote",
        "Sortie du siège",
    ] {
        assert!(has(&s, m), "missing {m}: {:?}", messages(&s));
    }
    assert!(s.events.iter().filter(|e| e.kind == EventKind::Game).count() == 6);
}

// ---------------------------------------------------------------- Location

#[test]
fn location_jurisdiction_armistice() {
    let mut s = TelemetryState::new(60);
    let t0 = Instant::now();
    let mk = |seq, place: &str, jur: Option<&str>, az: bool| {
        let mut f = in_game(seq);
        actor_state(&mut f).location = Some(ActorLocation {
            hierarchy: vec![
                LocationName { id: "stanton".into(), display_name: "Stanton".into() },
                LocationName { id: place.into(), display_name: place.into() },
            ],
            jurisdiction: jur.map(|j| LocationName { id: j.into(), display_name: j.into() }),
            armistice_zone: az,
        });
        f
    };
    s.ingest(mk(1, "Area18", Some("ArcCorp"), true), t0);
    s.ingest(mk(2, "Area18", Some("ArcCorp"), true), t0 + MS50);
    s.ingest(mk(3, "Riker", Some("ArcCorp"), false), t0 + MS50 * 2);
    s.ingest(mk(4, "Espace", None, false), t0 + MS50 * 3);
    s.ingest(mk(5, "Area18", Some("ArcCorp"), true), t0 + MS50 * 4);
    assert_eq!(count(&s, "Arrivée : Area18"), 2);
    assert!(has(&s, "Arrivée : Riker"));
    assert_eq!(count(&s, "Entrée en zone d'armistice"), 2);
    assert_eq!(count(&s, "Sortie de la zone d'armistice"), 1);
    assert!(has(&s, "Hors de toute juridiction"));
    assert_eq!(count(&s, "Juridiction : ArcCorp"), 1);
    assert_eq!(s.session.locations_visited, vec!["Area18", "Riker", "Espace"]);
}

// ---------------------------------------------------------------- Vehicle

#[test]
fn vehicle_enter_exit_debounced() {
    let mut s = TelemetryState::new(60);
    let t0 = Instant::now();
    let mut now = feed(&mut s, t0, 1, 10, |i| {
        let mut f = in_game(i);
        vehicle(&mut f, "Aurora MR");
        f
    });
    // one frame missing the vehicle sub-frame: no exit yet
    now += MS50;
    s.ingest(in_game(11), now);
    now += MS50;
    let mut f = in_game(12);
    vehicle(&mut f, "Aurora MR");
    s.ingest(f, now);
    assert_eq!(count(&s, "Véhicule : Aurora MR"), 1);
    assert!(!messages(&s).iter().any(|m| m.starts_with("Sortie du véhicule")));
    // absent for > 1 s
    feed(&mut s, now + MS50, 13, 30, in_game);
    assert!(has(&s, "Sortie du véhicule : Aurora MR"));
    assert_eq!(s.session.vehicles_used, vec!["Aurora MR"]);
}

#[test]
fn quantum_travel_counting() {
    let mut s = TelemetryState::new(60);
    let t0 = Instant::now();
    let seq_states = [
        (QuantumTravelState::Idle, None),
        (QuantumTravelState::Aligning, Some("Hurston")),
        (QuantumTravelState::Traveling, None),
    ];
    let mut seq = 0u64;
    let mut now = t0;
    for (st, d) in seq_states {
        seq += 1;
        now += MS50;
        let mut f = in_game(seq);
        set_qt(vehicle(&mut f, "Cutlass"), st, d);
        s.ingest(f, now);
    }
    // 2 s of travel (40 frames)
    for _ in 0..40 {
        seq += 1;
        now += MS50;
        let mut f = in_game(seq);
        set_qt(vehicle(&mut f, "Cutlass"), QuantumTravelState::Traveling, None);
        s.ingest(f, now);
    }
    seq += 1;
    now += MS50;
    let mut f = in_game(seq);
    set_qt(vehicle(&mut f, "Cutlass"), QuantumTravelState::Cooldown, None);
    s.ingest(f, now);

    assert_eq!(s.session.quantum_jumps, 1);
    assert!(has(&s, "Saut quantique vers Hurston"), "{:?}", messages(&s));
    assert!(has(&s, "Fin du saut quantique : Hurston"));
    let tq = s.session.time_in_quantum.as_secs_f64();
    assert!((tq - 2.05).abs() < 0.11, "time_in_quantum {tq}");
}

#[test]
fn distance_speed_g_and_clamp() {
    let mut s = TelemetryState::new(60);
    let t0 = Instant::now();
    let mk = |seq, speed: f32, g: f32| {
        let mut f = in_game(seq);
        let ins = instruments(vehicle(&mut f, "Gladius"));
        ins.speed = speed;
        ins.g_meter = Some(Gauge { current: g, max: g });
        f
    };
    // 1 s at 100 m/s (first frame has dt = 0)
    let end = feed(&mut s, t0, 1, 21, |i| mk(i, 100.0, 1.5));
    assert!((s.session.distance_flown_m - 100.0).abs() < 1e-6, "{}", s.session.distance_flown_m);
    // 10 s stall: integrated with dt clamped to 0.5 s
    s.ingest(mk(22, 200.0, 6.0), end + Duration::from_secs(10));
    assert!((s.session.distance_flown_m - 200.0).abs() < 1e-6, "{}", s.session.distance_flown_m);
    assert_eq!(s.session.max_speed, 200.0);
    assert_eq!(s.session.max_g, 6.0);
    assert!(s.session.time_in_vehicle >= Duration::from_secs(1));
    assert_eq!(s.session.time_on_foot, Duration::ZERO);
}

#[test]
fn locomotion_times() {
    let mut s = TelemetryState::new(60);
    let t0 = Instant::now();
    feed(&mut s, t0, 1, 21, |i| {
        let mut f = in_game(i);
        actor_state(&mut f).locomotion = if i <= 11 {
            ActorLocomotionState::OnFoot as i32
        } else {
            ActorLocomotionState::Eva as i32
        };
        f
    });
    let foot = s.session.time_on_foot.as_secs_f64();
    let eva = s.session.time_eva.as_secs_f64();
    assert!((foot - 0.5).abs() < 0.01, "{foot}");
    assert!((eva - 0.5).abs() < 0.01, "{eva}");
}

#[test]
fn vehicle_derived_events() {
    let mut s = TelemetryState::new(60);
    let t0 = Instant::now();
    use VehicleComponentDeploymentState as D;
    let steps: Vec<(i32, i32, f32, f32)> = vec![
        // (master mode, gear, shields, hull)
        (VehicleMasterMode::Navigation as i32, D::Retracted as i32, 1.0, 1.0),
        (VehicleMasterMode::Scm as i32, D::Deploying as i32, 0.5, 0.9),
        (VehicleMasterMode::Scm as i32, D::Deployed as i32, 0.2, 0.45),
        (VehicleMasterMode::Scm as i32, D::Deployed as i32, 0.3, 0.52), // hysteresis: nothing
        (VehicleMasterMode::Scm as i32, D::Retracting as i32, 0.1, 0.2),
        (VehicleMasterMode::Navigation as i32, D::Retracted as i32, 0.5, 0.6),
        (VehicleMasterMode::Navigation as i32, D::Retracted as i32, 0.1, 0.4),
    ];
    for (i, (mm, gear, sh, hull)) in steps.into_iter().enumerate() {
        let mut f = in_game(i as u64 + 1);
        let v = vehicle(&mut f, "Avenger");
        v.master_mode = Some(VehicleMasterModeState { mode: mm, spooled: true });
        v.flight.get_or_insert_with(Default::default).state =
            Some(VehicleFlightState { gear: Some(gear), ..Default::default() });
        v.shields = Some(VehicleShields { level: sh, faces: vec![] });
        v.health = Some(hull);
        s.ingest(f, t0 + MS50 * i as u32);
    }
    assert_eq!(count(&s, "Mode maître : SCM"), 1);
    assert_eq!(count(&s, "Mode maître : NAV"), 1);
    assert_eq!(count(&s, "Train d'atterrissage sorti"), 1);
    assert_eq!(count(&s, "Train d'atterrissage rentré"), 1);
    assert_eq!(count(&s, "Boucliers faibles (20 %)"), 1);
    assert_eq!(count(&s, "Boucliers faibles (10 %)"), 1, "{:?}", messages(&s));
    assert_eq!(count(&s, "Boucliers rétablis"), 1);
    assert_eq!(count(&s, "Coque endommagée (45 %)"), 1);
    assert_eq!(count(&s, "Coque critique (20 %)"), 1);
    assert_eq!(count(&s, "Coque endommagée (40 %)"), 1, "re-armed after repair to 60 %");
}

// ---------------------------------------------------------------- Vitals

#[test]
fn vitals_hysteresis() {
    let mut s = TelemetryState::new(60);
    let t0 = Instant::now();
    let oxy = [1.0, 0.2, 0.15, 0.27, 0.2, 0.4, 0.1];
    for (i, o) in oxy.iter().enumerate() {
        let mut f = in_game(i as u64 + 1);
        let v = vitals(&mut f);
        v.oxygen = Some(Gauge { current: o * 100.0, max: 100.0 });
        v.health = Some(Gauge { current: 100.0, max: 100.0 });
        v.hunger = Some(Gauge { current: 10.0, max: 100.0 });
        v.body_temperature = Some(Gauge { current: 40.0, max: 45.0 });
        s.ingest(f, t0 + MS50 * i as u32);
    }
    assert_eq!(count(&s, "Oxygène faible (20 %)"), 1);
    assert_eq!(count(&s, "Oxygène faible (10 %)"), 1);
    assert_eq!(count(&s, "Faim (10 %)"), 1);
    assert_eq!(count(&s, "Hyperthermie (40,0 °C)"), 1);
    assert!(!messages(&s).iter().any(|m| m.starts_with("Santé")));
    assert!(s.events.iter().filter(|e| e.kind == EventKind::Vitals).count() == 4);
}

#[test]
fn environment_events() {
    let mut s = TelemetryState::new(60);
    let t0 = Instant::now();
    let envs = [(true, 0.0), (false, 0.0), (false, 2.0), (false, 0.8), (true, 0.1)];
    for (i, (b, r)) in envs.iter().enumerate() {
        let mut f = in_game(i as u64 + 1);
        f.actor.get_or_insert_with(Default::default).environment = Some(ActorEnvironment {
            breathable_atmosphere: *b,
            ambient_radiation_rate: *r,
            external_temperature: 20.0,
        });
        s.ingest(f, t0 + MS50 * i as u32);
    }
    assert_eq!(count(&s, "Atmosphère non respirable"), 1);
    assert_eq!(count(&s, "Atmosphère respirable"), 1);
    assert_eq!(count(&s, "Radiations élevées (2,00)"), 1);
}

// ---------------------------------------------------------------- Histories / events / export

#[test]
fn histories_sampled_at_10hz() {
    let mut s = TelemetryState::new(60);
    let t0 = Instant::now();
    feed(&mut s, t0, 1, 41, |i| {
        let mut f = in_game(i);
        let v = vehicle(&mut f, "Arrow");
        let ins = instruments(v);
        ins.speed = i as f32;
        ins.radar_altitude = 50.0;
        v.shields = Some(VehicleShields { level: 0.5, faces: vec![] });
        let vit = vitals(&mut f);
        vit.health = Some(Gauge { current: 50.0, max: 200.0 });
        vit.heart_rate = 80.0;
        actor_state(&mut f).uec_balance = 1000;
        f.game.as_mut().unwrap().debug = Some(GameDebugInfo {
            fps: 60.0,
            network: Some(NetworkStats { ping_ms: 30.0, ..Default::default() }),
            server: Some(ServerPerformance { fps: 25.0, ..Default::default() }),
            ..Default::default()
        });
        f
    });
    // 2 s at 20 Hz -> ~21 samples
    let n = s.speed.len();
    assert!((20..=22).contains(&n), "speed samples {n}");
    assert_eq!(s.altitude.last(), Some(50.0));
    assert_eq!(s.shields.last(), Some(50.0));
    assert_eq!(s.health.last(), Some(25.0));
    assert_eq!(s.heart_rate.last(), Some(80.0));
    assert_eq!(s.uec.last(), Some(1000.0));
    assert_eq!(s.fps.last(), Some(60.0));
    assert_eq!(s.ping.last(), Some(30.0));
    assert_eq!(s.server_fps.last(), Some(25.0));
    assert!(s.g_force.is_empty());
    assert!((s.chart_time(t0 + Duration::from_secs(2)) - 2.0).abs() < 1e-9);
}

#[test]
fn history_respects_max_age() {
    let mut s = TelemetryState::new(1);
    let t0 = Instant::now();
    feed(&mut s, t0, 1, 100, |i| {
        let mut f = in_game(i);
        instruments(vehicle(&mut f, "Arrow")).speed = 1.0;
        f
    });
    let pts = s.speed.as_vec();
    assert!(pts.last().unwrap()[0] - pts[0][0] <= 1.0 + 1e-9);
}

#[test]
fn events_capped_and_drained() {
    let mut s = TelemetryState::new(60);
    for i in 0..600 {
        s.push_event(EventKind::System, format!("e{i}"));
    }
    assert_eq!(s.events.len(), 500);
    assert_eq!(s.events.back().unwrap().message, "e599");
    assert_eq!(s.events.front().unwrap().message, "e100");
    let drained = s.drain_new_events();
    assert_eq!(drained.len(), 600);
    assert!(s.drain_new_events().is_empty());
    s.push_event(EventKind::Game, "x");
    assert_eq!(s.drain_new_events().len(), 1);
}

#[test]
fn events_frame_never_lost() {
    let mut s = TelemetryState::new(60);
    let t0 = Instant::now();
    let mut f = in_game(1);
    for _ in 0..5 {
        add_event(&mut f, game_event::GameEventType::ActorDowned);
    }
    s.ingest(f, t0);
    assert_eq!(s.session.downs, 5);
    assert_eq!(count(&s, "Personnage à terre"), 5);
}

#[test]
fn latest_frame_stored_as_is() {
    let mut s = TelemetryState::new(60);
    let t0 = Instant::now();
    let mut f = in_game(1);
    vehicle(&mut f, "Arrow");
    s.ingest(f, t0);
    assert!(s.latest.as_ref().unwrap().vehicle.is_some());
    s.ingest(in_game(2), t0 + MS50);
    assert!(s.latest.as_ref().unwrap().vehicle.is_none());
    assert_eq!(s.last_frame_at, Some(t0 + MS50));
}

#[test]
fn reset_and_export_session() {
    let mut s = TelemetryState::new(60);
    let t0 = Instant::now();
    let mut f = in_game(1);
    add_event(&mut f, game_event::GameEventType::ActorDead);
    actor_state(&mut f).uec_balance = 42;
    s.ingest(f, t0);

    let dir = tmp_dir("export");
    let path = dir.join("sub").join("session.json");
    s.export_session(&path).unwrap();
    let v: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
    assert_eq!(v["summary"]["deaths"], 1);
    assert_eq!(v["summary"]["uec_start"], 42);
    assert!(v["summary"]["duration_s"].as_f64().is_some());
    assert!(v["events"].as_array().unwrap().iter().any(|e| e["message"] == "Mort du personnage"));

    s.reset_session();
    assert_eq!(s.session.deaths, 0);
    assert!(s.events.is_empty());
    assert!(s.uec.is_empty());
    assert!(s.latest.is_some());
    assert!(s.session.started.is_some(), "still in game: session restarts");
    assert_eq!(s.session.uec_start, Some(42));
    std::fs::remove_dir_all(dir).ok();
}

#[test]
fn summary_serde_roundtrip() {
    let stats = SessionStats {
        deaths: 2,
        time_in_vehicle: Duration::from_secs(90),
        locations_visited: vec!["Lorville".into()],
        ..Default::default()
    };
    let sum = stats.summary(Instant::now());
    assert_eq!(sum.time_in_vehicle_s, 90.0);
    assert_eq!(sum.duration_s, 0.0);
    let back: SessionSummary = serde_json::from_str(&serde_json::to_string(&sum).unwrap()).unwrap();
    assert_eq!(back, sum);
}

// ---------------------------------------------------------------- Config / logger

#[test]
fn config_roundtrip_and_corrupt() {
    let dir = tmp_dir("config");
    let p = dir.join("nested").join("config.toml");
    assert_eq!(AppConfig::load_from(&p), AppConfig::default(), "missing -> default");
    let cfg = AppConfig {
        passphrase: "secret".into(),
        history_seconds: 120,
        always_on_top: true,
        ..Default::default()
    };
    cfg.save_to(&p).unwrap();
    assert_eq!(AppConfig::load_from(&p), cfg);
    // partial file: other fields default
    std::fs::write(&p, "history_seconds = 30\n").unwrap();
    let partial = AppConfig::load_from(&p);
    assert_eq!(partial.history_seconds, 30);
    assert_eq!(partial.endpoint, sc_proto::DEFAULT_ENDPOINT);
    std::fs::write(&p, "this is { not toml").unwrap();
    assert_eq!(AppConfig::load_from(&p), AppConfig::default());
    assert!(AppConfig::path().map(|p| p.ends_with("config.toml")).unwrap_or(true));
    std::fs::remove_dir_all(dir).ok();
}

#[test]
fn session_logger_appends_jsonl() {
    let dir = tmp_dir("logger");
    let logger = SessionLogger::with_dir(dir.join("sessions"));
    let mut s = TelemetryState::new(60);
    s.push_event(EventKind::System, "Connecté");
    s.push_event(EventKind::Economy, "+1 aUEC");
    let evs = s.drain_new_events();
    logger.append_all(&evs).unwrap();
    logger.append(&evs[0]).unwrap();
    let text = std::fs::read_to_string(logger.path_for(&evs[0])).unwrap();
    let lines: Vec<_> = text.lines().collect();
    assert_eq!(lines.len(), 3);
    let e: EventLogEntry = serde_json::from_str(lines[1]).unwrap();
    assert_eq!(e.message, "+1 aUEC");
    assert_eq!(e.kind, EventKind::Economy);
    std::fs::remove_dir_all(dir).ok();
}

// ---------------------------------------------------------------- fmt

#[test]
fn fmt_numbers() {
    assert_eq!(fmt_uec(1_234_567), "1 234 567 aUEC");
    assert_eq!(fmt_uec(0), "0 aUEC");
    assert_eq!(fmt_uec(999), "999 aUEC");
    assert_eq!(fmt_uec(-1_500), "-1 500 aUEC");
    assert_eq!(fmt_uec(i64::MIN), "-9 223 372 036 854 775 808 aUEC");
    assert_eq!(fmt_uec_delta(12_500), "+12 500 aUEC");
    assert_eq!(fmt_uec_delta(-300), "-300 aUEC");
    assert_eq!(fmt_speed(245.4), "245 m/s");
    assert_eq!(fmt_speed(1234.0), "1 234 m/s");
    assert_eq!(fmt_percent(0.257), "26 %");
}

#[test]
fn fmt_durations_and_distances() {
    assert_eq!(fmt_duration(Duration::from_secs(3900)), "1 h 05 min");
    assert_eq!(fmt_duration(Duration::from_secs(192)), "3 min 12 s");
    assert_eq!(fmt_duration(Duration::from_secs(42)), "42 s");
    assert_eq!(fmt_distance(850.2), "850 m");
    assert_eq!(fmt_distance(12_345.0), "12,3 km");
    assert_eq!(fmt_distance(456_000.0), "456 km");
    assert_eq!(fmt_distance(4_560_000.0), "4,56 Mm");
    assert_eq!(fmt_distance(1_200_000_000.0), "1,20 Gm");
}

#[test]
fn fmt_labels() {
    assert_eq!(label_game_state(GameState::InGame), "En jeu");
    assert_eq!(label_game_state(1), "Menu principal");
    assert_eq!(label_game_state(99), "Inconnu");
    assert_eq!(label_locomotion(ActorLocomotionState::Eva), "EVA");
    assert_eq!(label_crew_role(ActorCrewRole::Gunner), "Artilleur");
    assert_eq!(label_operator_mode(ActorOperatorMode::Mining), "Minage");
    assert_eq!(label_operator_mode(10), "Inconnu");
    assert_eq!(label_qt_state(QuantumTravelState::Traveling), "En saut");
    assert_eq!(label_master_mode(VehicleMasterMode::Scm), "SCM");
    assert_eq!(label_vehicle_type(VehicleType::Spaceship), "Vaisseau spatial");
    assert_eq!(label_deployment(VehicleComponentDeploymentState::Deployed), "Sorti");
    assert_eq!(
        label_annunciator(vehicle_annunciator::AnnunciatorState::MajorOn),
        "Alerte majeure"
    );
    assert_eq!(label_game_event(game_event::GameEventType::ActorDead), "Mort");
    assert_eq!(
        label_countermeasure(countermeasures::CountermeasureType::Decoy),
        "Leurres (flares)"
    );
}

// ---------------------------------------------------------------- alerts

fn kinds(st: &TelemetryState) -> Vec<AlertKind> {
    st.alerts.active().iter().map(|a| a.kind).collect()
}

fn ship(seq: u64, shield: f32, hull: f32) -> TelemetryStreamResponse {
    let mut f = in_game(seq);
    let v = vehicle(&mut f, "Gladius");
    v.shields = Some(VehicleShields { level: shield, ..Default::default() });
    v.health = Some(hull);
    f
}

#[test]
fn shield_alert_needs_charged_shields_and_has_hysteresis() {
    let mut st = TelemetryState::new(60);
    let t = Instant::now();
    let mut feed = |i: u32, level: f32| {
        st.ingest(ship(i.into(), level, 1.0), t + MS50 * i);
        (kinds(&st), st.alerts.drain_raised())
    };
    assert_eq!(feed(1, 0.0).0, []); // powering up
    assert_eq!(feed(2, 0.9).0, []);
    let (active, raised) = feed(3, 0.2);
    assert_eq!(active, [AlertKind::ShieldsLow]);
    assert_eq!(raised, [AlertKind::ShieldsLow]);
    let (active, raised) = feed(4, 0.3); // between both thresholds
    assert_eq!(active, [AlertKind::ShieldsLow]);
    assert_eq!(raised, []);
    assert_eq!(feed(5, 0.4).0, []);
    // Raised again right away: shown, but not announced twice.
    let (active, raised) = feed(6, 0.1);
    assert_eq!(active, [AlertKind::ShieldsLow]);
    assert_eq!(raised, []);
}

#[test]
fn alerts_survive_a_missing_frame_and_clear_after_leaving() {
    let mut st = TelemetryState::new(60);
    let t = Instant::now();
    st.ingest(ship(1, 1.0, 0.1), t);
    assert_eq!(kinds(&st), [AlertKind::HullCritical]);
    st.alerts.acknowledge(AlertKind::HullCritical);
    st.ingest(in_game(2), t + MS50);
    assert!(st.alerts.active()[0].acknowledged);
    st.ingest(in_game(3), t + Duration::from_millis(1200));
    assert_eq!(kinds(&st), []);
    st.ingest(ship(4, 1.0, 0.1), t + Duration::from_millis(1300));
    assert!(!st.alerts.active()[0].acknowledged);
}

#[test]
fn missile_alert_is_first_and_bridges_flashing() {
    use vehicle_annunciator::AnnunciatorState as Ann;
    let mut st = TelemetryState::new(60);
    let t = Instant::now();
    let frame = |seq, misl: Ann| {
        let mut f = ship(seq, 1.0, 0.1);
        vehicle(&mut f, "Gladius").annunciators =
            Some(VehicleAnnunciator { misl: misl as i32, ..Default::default() });
        f
    };
    st.ingest(frame(1, Ann::MajorFlashing), t);
    assert_eq!(kinds(&st), [AlertKind::Missile, AlertKind::HullCritical]);
    st.ingest(frame(2, Ann::Nominal), t + Duration::from_secs(1));
    assert_eq!(kinds(&st)[0], AlertKind::Missile);
    st.ingest(frame(3, Ann::Nominal), t + Duration::from_secs(3));
    assert_eq!(kinds(&st), [AlertKind::HullCritical]);
}

#[test]
fn vitals_alerts_stop_at_death() {
    let mut st = TelemetryState::new(60);
    let t = Instant::now();
    let frame = |seq, health| {
        let mut f = in_game(seq);
        let v = vitals(&mut f);
        v.health = Some(Gauge { current: health, max: 100.0 });
        v.oxygen = Some(Gauge { current: 5.0, max: 100.0 });
        f
    };
    st.ingest(frame(1, 20.0), t);
    assert_eq!(kinds(&st), [AlertKind::Oxygen, AlertKind::Health]);
    st.ingest(frame(2, 0.0), t + MS50);
    assert_eq!(kinds(&st), []);
}

#[test]
fn vehicles_without_a_hydrogen_tank_do_not_alert() {
    let mut st = TelemetryState::new(60);
    let t = Instant::now();
    let frame = |seq, h| {
        let mut f = in_game(seq);
        instruments(vehicle(&mut f, "Cyclone")).hydrogen_fuel = h;
        f
    };
    st.ingest(frame(1, 0.0), t);
    assert_eq!(kinds(&st), []);
    st.ingest(frame(2, 0.1), t + MS50);
    assert_eq!(kinds(&st), [AlertKind::HydrogenLow]);
    st.ingest(frame(3, 0.0), t + MS50 * 2);
    assert_eq!(kinds(&st), [AlertKind::HydrogenLow]);
}

#[test]
fn crime_stat_increase_is_shown_for_a_while() {
    let mut st = TelemetryState::new(60);
    let t = Instant::now();
    let frame = |seq, c| {
        let mut f = in_game(seq);
        actor_state(&mut f).crime_stat = c;
        f
    };
    st.ingest(frame(1, 2), t); // already wanted at login: nothing new
    assert_eq!(kinds(&st), []);
    st.ingest(frame(2, 3), t + MS50);
    assert_eq!(kinds(&st), [AlertKind::CrimeStat]);
    st.ingest(frame(3, 3), t + Duration::from_secs(5));
    assert_eq!(kinds(&st), [AlertKind::CrimeStat]);
    st.ingest(frame(4, 3), t + Duration::from_secs(9));
    assert_eq!(kinds(&st), []);
}

#[test]
fn quantum_distance_is_kept_for_the_whole_jump() {
    let mut st = TelemetryState::new(60);
    let t = Instant::now();
    let frame = |seq, state, d| {
        let mut f = in_game(seq);
        let v = vehicle(&mut f, "Gladius");
        set_qt(v, state, Some("Hurston"));
        v.quantum_travel.as_mut().unwrap().remaining_distance_m = d;
        f
    };
    st.ingest(frame(1, QuantumTravelState::Traveling, Some(1000.0)), t);
    st.ingest(frame(2, QuantumTravelState::Traveling, Some(400.0)), t + MS50);
    assert_eq!(st.qt_distance_m, Some(1000.0));
    st.ingest(frame(3, QuantumTravelState::Cooldown, None), t + MS50 * 2);
    assert_eq!(st.qt_distance_m, None);
}

// ---------------------------------------------------------------- session history

fn past(minutes_ago: i64, duration_s: f64, uec: i64) -> SessionSummary {
    SessionSummary {
        started_at: Some(chrono::Local::now() - chrono::Duration::minutes(minutes_ago)),
        duration_s,
        uec_delta: uec,
        ..Default::default()
    }
}

#[test]
fn archive_keeps_sessions_in_order_and_skips_short_or_broken_ones() {
    let a = SessionArchive::with_dir(tmp_dir("archive"));
    assert!(a.load().unwrap().is_empty());
    let (old, new) = (past(600, 3600.0, 5000), past(60, 1800.0, -200));
    assert!(a.append(&new).unwrap());
    assert!(a.append(&old).unwrap());
    assert!(!a.append(&past(5, 10.0, 0)).unwrap());
    let mut text = std::fs::read_to_string(a.path()).unwrap();
    text.push_str("{broken\n{\"unknown_field\":1,\"started_at\":null}\n");
    std::fs::write(a.path(), text).unwrap();
    let all = a.load().unwrap();
    assert_eq!(all.len(), 3); // the last line only lacks fields: still readable
    let dated: Vec<_> = all.iter().filter(|s| s.started_at.is_some()).cloned().collect();
    assert_eq!(dated, [old, new]);
    let t = HistoryTotals::of(&dated);
    assert_eq!((t.sessions, t.uec_delta, t.best_uec, t.longest_s), (2, 4800, 5000, 3600.0));
}

#[test]
fn archive_recovers_an_interrupted_session_once() {
    let a = SessionArchive::with_dir(tmp_dir("recover"));
    assert!(!a.recover().unwrap());
    let mut s = past(30, 600.0, 100);
    a.checkpoint(&s).unwrap();
    assert!(a.recover().unwrap());
    assert!(!a.recover().unwrap());
    // The same session, saved again later: only the longest version is kept.
    s.duration_s = 900.0;
    a.append(&s).unwrap();
    assert_eq!(a.load().unwrap(), [s]);
}

#[test]
fn config_from_an_older_version_gets_the_new_defaults() {
    let p = tmp_dir("cfg-old").join("config.toml");
    std::fs::write(&p, "passphrase = \"x\"\n").unwrap();
    let c = AppConfig::load_from(&p);
    assert!(c.alerts_enabled && c.alert_sound && c.favorite_actions.is_empty());
    assert_eq!((c.passphrase.as_str(), c.alert_volume), ("x", 50));
}
