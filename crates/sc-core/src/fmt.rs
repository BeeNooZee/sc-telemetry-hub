//! Formatting helpers (French) for the UI: numbers, durations, distances and labels for
//! every proto enum. Label functions accept either the raw `i32` from a proto struct or
//! the generated enum (`impl Into<i32>`). Unknown / unspecified values give "Inconnu".

use crate::i18n::tr;
use std::time::Duration;

use sc_proto::{
    countermeasures::CountermeasureType, game_event::GameEventType,
    vehicle_annunciator::AnnunciatorState, ActorCrewRole, ActorLocomotionState,
    ActorOperatorMode, GameState, QuantumTravelState, VehicleComponentDeploymentState,
    VehicleMasterMode, VehicleType,
};


/// Integer with space thousands separators: `1234567` -> `"1 234 567"`, `-1500` -> `"-1 500"`.
pub fn fmt_thousands(v: i64) -> String {
    let digits = v.unsigned_abs().to_string();
    let mut out = String::with_capacity(digits.len() + digits.len() / 3 + 1);
    if v < 0 {
        out.push('-');
    }
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(' ');
        }
        out.push(c);
    }
    out
}

/// `1234567` -> `"1 234 567 aUEC"`.
pub fn fmt_uec(v: i64) -> String {
    format!("{} aUEC", fmt_thousands(v))
}

/// Signed variant for deltas: `12500` -> `"+12 500 aUEC"`, `-300` -> `"-300 aUEC"`.
pub fn fmt_uec_delta(v: i64) -> String {
    if v > 0 {
        format!("+{}", fmt_uec(v))
    } else {
        fmt_uec(v)
    }
}

/// `"1 h 05 min"`, `"3 min 12 s"`, `"42 s"`.
pub fn fmt_duration(d: Duration) -> String {
    let s = d.as_secs();
    let (h, m, sec) = (s / 3600, (s % 3600) / 60, s % 60);
    if h > 0 {
        format!("{h} h {m:02} min")
    } else if m > 0 {
        format!("{m} min {sec:02} s")
    } else {
        format!("{sec} s")
    }
}

/// Decimal number with French comma: `fmt_decimal(12.34, 1)` -> `"12,3"`.
pub fn fmt_decimal(v: f64, decimals: usize) -> String {
    let s = format!("{v:.decimals$}");
    if crate::i18n::is_en() { s } else { s.replace('.', ",") }
}

/// Distance in meters: `"850 m"`, `"12,3 km"`, `"4,56 Mm"`, `"1,20 Gm"`.
pub fn fmt_distance(m: f64) -> String {
    if !m.is_finite() {
        return "—".into();
    }
    let a = m.abs();
    if a < 1_000.0 {
        format!("{} m", m.round() as i64)
    } else if a < 1_000_000.0 {
        format!("{} km", fmt_decimal(m / 1_000.0, if a < 100_000.0 { 1 } else { 0 }))
    } else if a < 1_000_000_000.0 {
        format!("{} Mm", fmt_decimal(m / 1_000_000.0, 2))
    } else {
        format!("{} Gm", fmt_decimal(m / 1_000_000_000.0, 2))
    }
}

/// `245.4` -> `"245 m/s"`, `1234.0` -> `"1 234 m/s"`.
pub fn fmt_speed(mps: f32) -> String {
    if !mps.is_finite() {
        return "—".into();
    }
    format!("{} m/s", fmt_thousands(mps.round() as i64))
}

/// Ratio 0..1 as percentage: `0.257` -> `"26 %"`.
pub fn fmt_percent(ratio: f32) -> String {
    if !ratio.is_finite() {
        return "—".into();
    }
    format!("{} %", (ratio * 100.0).round() as i64)
}

pub fn label_game_state(v: impl Into<i32>) -> &'static str {
    match GameState::try_from(v.into()) {
        Ok(GameState::FrontEnd) => tr("Menu principal"),
        Ok(GameState::Loading) => tr("Chargement"),
        Ok(GameState::InGame) => tr("En jeu"),
        _ => tr("Inconnu"),
    }
}

pub fn label_locomotion(v: impl Into<i32>) -> &'static str {
    match ActorLocomotionState::try_from(v.into()) {
        Ok(ActorLocomotionState::OnFoot) => tr("À pied"),
        Ok(ActorLocomotionState::Eva) => "EVA",
        Ok(ActorLocomotionState::Seated) => tr("Assis"),
        _ => tr("Inconnu"),
    }
}

pub fn label_crew_role(v: impl Into<i32>) -> &'static str {
    match ActorCrewRole::try_from(v.into()) {
        Ok(ActorCrewRole::Pilot) => tr("Pilote"),
        Ok(ActorCrewRole::Gunner) => tr("Artilleur"),
        Ok(ActorCrewRole::Crew) => tr("Équipage"),
        _ => tr("Inconnu"),
    }
}

pub fn label_operator_mode(v: impl Into<i32>) -> &'static str {
    match ActorOperatorMode::try_from(v.into()) {
        Ok(ActorOperatorMode::Inactive) => tr("Inactif"),
        Ok(ActorOperatorMode::Flight) => tr("Vol"),
        Ok(ActorOperatorMode::Combat) => "Combat",
        Ok(ActorOperatorMode::Turret) => tr("Tourelle"),
        Ok(ActorOperatorMode::Missile) => "Missiles",
        Ok(ActorOperatorMode::Scanning) => "Scan",
        Ok(ActorOperatorMode::Mining) => tr("Minage"),
        Ok(ActorOperatorMode::QuantumNavigation) => tr("Navigation quantique"),
        Ok(ActorOperatorMode::Refuel) => tr("Ravitaillement"),
        Ok(ActorOperatorMode::Salvage) => tr("Récupération"),
        _ => tr("Inconnu"),
    }
}

pub fn label_qt_state(v: impl Into<i32>) -> &'static str {
    match QuantumTravelState::try_from(v.into()) {
        Ok(QuantumTravelState::Off) => tr("Éteint"),
        Ok(QuantumTravelState::Idle) => tr("Prêt"),
        Ok(QuantumTravelState::Aligning) => tr("Alignement"),
        Ok(QuantumTravelState::Traveling) => tr("En saut"),
        Ok(QuantumTravelState::Cooldown) => tr("Refroidissement"),
        _ => tr("Inconnu"),
    }
}

pub fn label_master_mode(v: impl Into<i32>) -> &'static str {
    match VehicleMasterMode::try_from(v.into()) {
        Ok(VehicleMasterMode::Navigation) => "NAV",
        Ok(VehicleMasterMode::Scm) => "SCM",
        Ok(VehicleMasterMode::Stealth) => tr("Furtif"),
        _ => tr("Inconnu"),
    }
}

pub fn label_vehicle_type(v: impl Into<i32>) -> &'static str {
    match VehicleType::try_from(v.into()) {
        Ok(VehicleType::Spaceship) => tr("Vaisseau spatial"),
        Ok(VehicleType::Ground) => tr("Véhicule terrestre"),
        Ok(VehicleType::Gravlev) => "Gravlev",
        Ok(VehicleType::Boat) => tr("Bateau"),
        _ => tr("Inconnu"),
    }
}

pub fn label_deployment(v: impl Into<i32>) -> &'static str {
    match VehicleComponentDeploymentState::try_from(v.into()) {
        Ok(VehicleComponentDeploymentState::Retracted) => tr("Rentré"),
        Ok(VehicleComponentDeploymentState::Deploying) => tr("Sortie en cours"),
        Ok(VehicleComponentDeploymentState::Deployed) => tr("Sorti"),
        Ok(VehicleComponentDeploymentState::Retracting) => tr("Rentrée en cours"),
        _ => tr("Inconnu"),
    }
}

pub fn label_annunciator(v: impl Into<i32>) -> &'static str {
    match AnnunciatorState::try_from(v.into()) {
        Ok(AnnunciatorState::Nominal) => "Nominal",
        Ok(AnnunciatorState::Off) => tr("Éteint"),
        Ok(AnnunciatorState::MinorFlashing) => tr("Alerte mineure (clignotant)"),
        Ok(AnnunciatorState::MinorOn) => tr("Alerte mineure"),
        Ok(AnnunciatorState::MajorFlashing) => tr("Alerte majeure (clignotant)"),
        Ok(AnnunciatorState::MajorOn) => tr("Alerte majeure"),
        _ => tr("Inconnu"),
    }
}

pub fn label_game_event(v: impl Into<i32>) -> &'static str {
    match GameEventType::try_from(v.into()) {
        Ok(GameEventType::ActorSpawn) => tr("Apparition"),
        Ok(GameEventType::ActorDead) => tr("Mort"),
        Ok(GameEventType::ActorEnterSeat) => tr("Entrée dans un siège"),
        Ok(GameEventType::ActorLeaveSeat) => tr("Sortie du siège"),
        Ok(GameEventType::ActorRespawn) => tr("Réapparition"),
        Ok(GameEventType::ActorDowned) => tr("À terre"),
        _ => tr("Inconnu"),
    }
}

pub fn label_countermeasure(v: impl Into<i32>) -> &'static str {
    match CountermeasureType::try_from(v.into()) {
        Ok(CountermeasureType::Decoy) => tr("Leurres (flares)"),
        Ok(CountermeasureType::Noise) => tr("Paillettes (chaff)"),
        _ => tr("Inconnu"),
    }
}
