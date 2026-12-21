//! French formatting and enum labels (private to the app; may later be replaced by `sc_core::fmt`).

use std::time::Duration;

use egui::Color32;
use sc_client::ConnectionStatus;
use sc_proto::{
    countermeasures::CountermeasureType,
    vehicle_annunciator::AnnunciatorState, vehicle_door_state::DoorLockState,
    vehicle_door_state::DoorOpenState, ActorCrewRole, ActorLocomotionState, ActorOperatorMode,
    GameState, QuantumTravelState, TriggerGameActionStatus, VehicleComponentDeploymentState,
    VehicleMasterMode, VehicleType,
};

use crate::theme;

/// Groups digits by three with spaces (French style).
pub fn group_digits(n: i64) -> String {
    let s = n.unsigned_abs().to_string();
    let mut out = String::with_capacity(s.len() + s.len() / 3 + 1);
    for (i, c) in s.chars().enumerate() {
        if i > 0 && (s.len() - i).is_multiple_of(3) {
            out.push(' ');
        }
        out.push(c);
    }
    if n < 0 {
        format!("-{out}")
    } else {
        out
    }
}

pub fn fmt_uec(n: i64) -> String {
    format!("{} aUEC", group_digits(n))
}

pub fn fmt_uec_signed(n: i64) -> String {
    if n > 0 {
        format!("+{}", fmt_uec(n))
    } else {
        fmt_uec(n)
    }
}

pub fn fmt_duration(d: Duration) -> String {
    let s = d.as_secs();
    let (h, m, s) = (s / 3600, (s / 60) % 60, s % 60);
    if h > 0 {
        format!("{h} h {m:02} min {s:02} s")
    } else if m > 0 {
        format!("{m} min {s:02} s")
    } else {
        format!("{s} s")
    }
}

pub fn fmt_secs(secs: f64) -> String {
    if !secs.is_finite() || secs < 0.0 {
        return "—".into();
    }
    fmt_duration(Duration::from_secs_f64(secs))
}

pub fn fmt_distance(m: f64) -> String {
    let a = m.abs();
    if !a.is_finite() {
        "—".into()
    } else if a < 1_000.0 {
        format!("{m:.0} m")
    } else if a < 1_000_000.0 {
        format!("{:.2} km", m / 1e3)
    } else if a < 1e9 {
        format!("{:.2} Mm", m / 1e6)
    } else {
        format!("{:.2} Gm", m / 1e9)
    }
}

pub fn fmt_speed(ms: f32) -> String {
    format!("{ms:.0} m/s")
}

pub fn fmt_pct(ratio: f32) -> String {
    format!("{:.0} %", ratio * 100.0)
}

pub fn fmt_bits(bps: u32) -> String {
    let b = bps as f64;
    if b < 1e3 {
        format!("{b:.0} bit/s")
    } else if b < 1e6 {
        format!("{:.1} kbit/s", b / 1e3)
    } else {
        format!("{:.2} Mbit/s", b / 1e6)
    }
}

pub fn yes_no(b: bool) -> &'static str {
    if b {
        "Oui"
    } else {
        "Non"
    }
}

pub fn on_off(b: bool) -> &'static str {
    if b {
        "Activé"
    } else {
        "Désactivé"
    }
}

/// Local date/time from a Unix ms timestamp.
pub fn fmt_unix_ms(ms: i64) -> String {
    chrono::DateTime::from_timestamp_millis(ms)
        .map(|d| {
            d.with_timezone(&chrono::Local)
                .format("%d/%m/%Y %H:%M:%S")
                .to_string()
        })
        .unwrap_or_else(|| "—".into())
}

/// Universe clock (UTC, shown as-is).
pub fn fmt_universe_ms(ms: i64) -> String {
    chrono::DateTime::from_timestamp_millis(ms)
        .map(|d| d.format("%d/%m/%Y %H:%M:%S").to_string())
        .unwrap_or_else(|| "—".into())
}

// ---- Enum labels (take raw i32 so unknown values never panic) ----

pub fn label_game_state(v: i32) -> &'static str {
    match GameState::try_from(v) {
        Ok(GameState::FrontEnd) => "Menu principal",
        Ok(GameState::Loading) => "Chargement",
        Ok(GameState::InGame) => "En jeu",
        _ => "Inconnu",
    }
}

pub fn label_locomotion(v: i32) -> &'static str {
    match ActorLocomotionState::try_from(v) {
        Ok(ActorLocomotionState::OnFoot) => "À pied",
        Ok(ActorLocomotionState::Eva) => "EVA",
        Ok(ActorLocomotionState::Seated) => "Assis",
        _ => "—",
    }
}

pub fn label_crew_role(v: i32) -> &'static str {
    match ActorCrewRole::try_from(v) {
        Ok(ActorCrewRole::Pilot) => "Pilote",
        Ok(ActorCrewRole::Gunner) => "Artilleur",
        Ok(ActorCrewRole::Crew) => "Équipage",
        _ => "—",
    }
}

pub fn label_operator_mode(v: i32) -> &'static str {
    match ActorOperatorMode::try_from(v) {
        Ok(ActorOperatorMode::Inactive) => "Inactif",
        Ok(ActorOperatorMode::Flight) => "Navigation",
        Ok(ActorOperatorMode::Combat) => "Combat",
        Ok(ActorOperatorMode::Turret) => "Tourelle",
        Ok(ActorOperatorMode::Missile) => "Missiles",
        Ok(ActorOperatorMode::Scanning) => "Scan",
        Ok(ActorOperatorMode::Mining) => "Minage",
        Ok(ActorOperatorMode::QuantumNavigation) => "Navigation quantique",
        Ok(ActorOperatorMode::Refuel) => "Ravitaillement",
        Ok(ActorOperatorMode::Salvage) => "Récupération",
        _ => "—",
    }
}

pub fn label_vehicle_type(v: i32) -> &'static str {
    match VehicleType::try_from(v) {
        Ok(VehicleType::Spaceship) => "Vaisseau spatial",
        Ok(VehicleType::Ground) => "Véhicule terrestre",
        Ok(VehicleType::Gravlev) => "Gravlev",
        Ok(VehicleType::Boat) => "Bateau",
        _ => "—",
    }
}

pub fn label_master_mode(v: i32) -> &'static str {
    match VehicleMasterMode::try_from(v) {
        Ok(VehicleMasterMode::Navigation) => "NAV",
        Ok(VehicleMasterMode::Scm) => "SCM",
        Ok(VehicleMasterMode::Stealth) => "Furtif",
        _ => "—",
    }
}

pub fn label_deployment(v: i32) -> &'static str {
    match VehicleComponentDeploymentState::try_from(v) {
        Ok(VehicleComponentDeploymentState::Retracted) => "Rentré",
        Ok(VehicleComponentDeploymentState::Deploying) => "Déploiement…",
        Ok(VehicleComponentDeploymentState::Deployed) => "Déployé",
        Ok(VehicleComponentDeploymentState::Retracting) => "Rentrée…",
        _ => "—",
    }
}

pub fn label_door_open(v: i32) -> &'static str {
    match DoorOpenState::try_from(v) {
        Ok(DoorOpenState::Opened) => "Ouvertes",
        Ok(DoorOpenState::Closed) => "Fermées",
        _ => "—",
    }
}

pub fn label_door_lock(v: i32) -> &'static str {
    match DoorLockState::try_from(v) {
        Ok(DoorLockState::Unlocked) => "Déverrouillées",
        Ok(DoorLockState::Locked) => "Verrouillées",
        _ => "—",
    }
}

pub fn label_quantum(v: i32) -> &'static str {
    match QuantumTravelState::try_from(v) {
        Ok(QuantumTravelState::Off) => "Éteint",
        Ok(QuantumTravelState::Idle) => "Prêt",
        Ok(QuantumTravelState::Aligning) => "Alignement",
        Ok(QuantumTravelState::Traveling) => "En saut quantique",
        Ok(QuantumTravelState::Cooldown) => "Refroidissement",
        _ => "—",
    }
}

pub fn quantum_color(v: i32) -> Color32 {
    match QuantumTravelState::try_from(v) {
        Ok(QuantumTravelState::Idle) => theme::GOOD,
        Ok(QuantumTravelState::Aligning) => theme::WARN,
        Ok(QuantumTravelState::Traveling) => theme::INFO,
        Ok(QuantumTravelState::Cooldown) => theme::ACCENT,
        _ => theme::MUTED,
    }
}

pub fn label_countermeasure(v: i32) -> &'static str {
    match CountermeasureType::try_from(v) {
        Ok(CountermeasureType::Decoy) => "Leurres (flares)",
        Ok(CountermeasureType::Noise) => "Paillettes (chaff)",
        _ => "Inconnu",
    }
}

pub fn label_intoxication(v: i32) -> (&'static str, Color32) {
    match v {
        0 => ("Sobre", theme::GOOD),
        1 => ("Légèrement intoxiqué", theme::WARN),
        2 => ("Intoxiqué", theme::ACCENT),
        3 => ("Overdose", theme::BAD),
        _ => ("Inconnu", theme::MUTED),
    }
}

/// (short label, color, flashing)
pub fn annunciator(v: i32) -> (Color32, bool, &'static str) {
    match AnnunciatorState::try_from(v) {
        Ok(AnnunciatorState::Nominal) => (theme::GOOD, false, "Nominal"),
        Ok(AnnunciatorState::Off) => (theme::OFF, false, "Éteint"),
        Ok(AnnunciatorState::MinorFlashing) => (theme::WARN, true, "Mineur (clignotant)"),
        Ok(AnnunciatorState::MinorOn) => (theme::WARN, false, "Mineur"),
        Ok(AnnunciatorState::MajorFlashing) => (theme::BAD, true, "Majeur (clignotant)"),
        Ok(AnnunciatorState::MajorOn) => (theme::BAD, false, "Majeur"),
        _ => (theme::OFF, false, "Inconnu"),
    }
}

pub fn trigger_status(v: i32) -> (&'static str, Color32) {
    match TriggerGameActionStatus::try_from(v) {
        Ok(TriggerGameActionStatus::Ok) => ("Déclenchée", theme::GOOD),
        Ok(TriggerGameActionStatus::UnknownAction) => ("Action inconnue", theme::BAD),
        Ok(TriggerGameActionStatus::MapInactive) => {
            ("Contexte inactif (pas disponible ici)", theme::WARN)
        }
        Ok(TriggerGameActionStatus::RateLimited) => {
            ("Trop rapide (ou maintien en cours)", theme::WARN)
        }
        Ok(TriggerGameActionStatus::Failed) => ("Échec", theme::BAD),
        Ok(TriggerGameActionStatus::HoldNotAllowed) => {
            ("Maintien non autorisé pour cette action", theme::BAD)
        }
        Ok(TriggerGameActionStatus::Filtered) => ("Bloquée par le jeu (menu, cinématique…)", theme::WARN),
        _ => ("Statut inconnu", theme::MUTED),
    }
}

/// (pill text, color, hint)
pub fn connection_status(s: &ConnectionStatus) -> (&'static str, Color32, String) {
    match s {
        ConnectionStatus::Disconnected => (
            "Déconnecté",
            theme::MUTED,
            "Cliquez sur « Connecter » dans Paramètres.".into(),
        ),
        ConnectionStatus::Connecting => ("Connexion…", theme::WARN, "Connexion au jeu…".into()),
        ConnectionStatus::Connected => ("Connecté", theme::GOOD, String::new()),
        ConnectionStatus::AuthFailed(m) => (
            "Phrase secrète refusée",
            theme::BAD,
            format!("Vérifiez la Game Telemetry Passphrase dans Paramètres. ({m})"),
        ),
        ConnectionStatus::RateLimited(m) => (
            "Limité",
            theme::WARN,
            format!("Trop de tentatives, nouvel essai sous peu. ({m})"),
        ),
        ConnectionStatus::Unavailable(m) => (
            "Jeu indisponible",
            theme::ACCENT,
            format!("Jeu non lancé, télémétrie désactivée ou phrase secrète non générée. ({m})"),
        ),
        ConnectionStatus::Error(m) => ("Erreur", theme::BAD, m.clone()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn digits() {
        assert_eq!(group_digits(0), "0");
        assert_eq!(group_digits(1234567), "1 234 567");
        assert_eq!(group_digits(-1000), "-1 000");
        assert_eq!(group_digits(999), "999");
    }

    #[test]
    fn distance() {
        assert_eq!(fmt_distance(500.0), "500 m");
        assert_eq!(fmt_distance(1500.0), "1.50 km");
        assert_eq!(fmt_distance(2.5e9), "2.50 Gm");
    }
}
