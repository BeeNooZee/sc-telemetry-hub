//! French formatting and enum labels (private to the app; may later be replaced by `sc_core::fmt`).

use sc_core::i18n::tr;
use sc_core::trf;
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
        tr("Oui")
    } else {
        tr("Non")
    }
}

pub fn on_off(b: bool) -> &'static str {
    if b {
        tr("Activé")
    } else {
        tr("Désactivé")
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
        Ok(GameState::FrontEnd) => tr("Menu principal"),
        Ok(GameState::Loading) => tr("Chargement"),
        Ok(GameState::InGame) => tr("En jeu"),
        _ => tr("Inconnu"),
    }
}

pub fn label_locomotion(v: i32) -> &'static str {
    match ActorLocomotionState::try_from(v) {
        Ok(ActorLocomotionState::OnFoot) => tr("À pied"),
        Ok(ActorLocomotionState::Eva) => "EVA",
        Ok(ActorLocomotionState::Seated) => tr("Assis"),
        _ => "—",
    }
}

pub fn label_crew_role(v: i32) -> &'static str {
    match ActorCrewRole::try_from(v) {
        Ok(ActorCrewRole::Pilot) => tr("Pilote"),
        Ok(ActorCrewRole::Gunner) => tr("Artilleur"),
        Ok(ActorCrewRole::Crew) => tr("Équipage"),
        _ => "—",
    }
}

pub fn label_operator_mode(v: i32) -> &'static str {
    match ActorOperatorMode::try_from(v) {
        Ok(ActorOperatorMode::Inactive) => tr("Inactif"),
        Ok(ActorOperatorMode::Flight) => "Navigation",
        Ok(ActorOperatorMode::Combat) => "Combat",
        Ok(ActorOperatorMode::Turret) => tr("Tourelle"),
        Ok(ActorOperatorMode::Missile) => "Missiles",
        Ok(ActorOperatorMode::Scanning) => "Scan",
        Ok(ActorOperatorMode::Mining) => tr("Minage"),
        Ok(ActorOperatorMode::QuantumNavigation) => tr("Navigation quantique"),
        Ok(ActorOperatorMode::Refuel) => tr("Ravitaillement"),
        Ok(ActorOperatorMode::Salvage) => tr("Récupération"),
        _ => "—",
    }
}

pub fn label_vehicle_type(v: i32) -> &'static str {
    match VehicleType::try_from(v) {
        Ok(VehicleType::Spaceship) => tr("Vaisseau spatial"),
        Ok(VehicleType::Ground) => tr("Véhicule terrestre"),
        Ok(VehicleType::Gravlev) => "Gravlev",
        Ok(VehicleType::Boat) => tr("Bateau"),
        _ => "—",
    }
}

pub fn label_master_mode(v: i32) -> &'static str {
    match VehicleMasterMode::try_from(v) {
        Ok(VehicleMasterMode::Navigation) => "NAV",
        Ok(VehicleMasterMode::Scm) => "SCM",
        Ok(VehicleMasterMode::Stealth) => tr("Furtif"),
        _ => "—",
    }
}

pub fn label_deployment(v: i32) -> &'static str {
    match VehicleComponentDeploymentState::try_from(v) {
        Ok(VehicleComponentDeploymentState::Retracted) => tr("Rentré"),
        Ok(VehicleComponentDeploymentState::Deploying) => tr("Déploiement…"),
        Ok(VehicleComponentDeploymentState::Deployed) => tr("Déployé"),
        Ok(VehicleComponentDeploymentState::Retracting) => tr("Rentrée…"),
        _ => "—",
    }
}

pub fn label_door_open(v: i32) -> &'static str {
    match DoorOpenState::try_from(v) {
        Ok(DoorOpenState::Opened) => tr("Ouvertes"),
        Ok(DoorOpenState::Closed) => tr("Fermées"),
        _ => "—",
    }
}

pub fn label_door_lock(v: i32) -> &'static str {
    match DoorLockState::try_from(v) {
        Ok(DoorLockState::Unlocked) => tr("Déverrouillées"),
        Ok(DoorLockState::Locked) => tr("Verrouillées"),
        _ => "—",
    }
}

pub fn label_quantum(v: i32) -> &'static str {
    match QuantumTravelState::try_from(v) {
        Ok(QuantumTravelState::Off) => tr("Éteint"),
        Ok(QuantumTravelState::Idle) => tr("Prêt"),
        Ok(QuantumTravelState::Aligning) => tr("Alignement"),
        Ok(QuantumTravelState::Traveling) => tr("En saut quantique"),
        Ok(QuantumTravelState::Cooldown) => tr("Refroidissement"),
        _ => "—",
    }
}

pub fn quantum_color(v: i32) -> Color32 {
    match QuantumTravelState::try_from(v) {
        Ok(QuantumTravelState::Idle) => theme::good(),
        Ok(QuantumTravelState::Aligning) => theme::warn(),
        Ok(QuantumTravelState::Traveling) => theme::primary(),
        Ok(QuantumTravelState::Cooldown) => theme::accent(),
        _ => theme::muted(),
    }
}

pub fn label_countermeasure(v: i32) -> &'static str {
    match CountermeasureType::try_from(v) {
        Ok(CountermeasureType::Decoy) => tr("Leurres (flares)"),
        Ok(CountermeasureType::Noise) => tr("Paillettes (chaff)"),
        _ => tr("Inconnu"),
    }
}

pub fn label_intoxication(v: i32) -> (&'static str, Color32) {
    match v {
        0 => (tr("Sobre"), theme::good()),
        1 => (tr("Légèrement intoxiqué"), theme::warn()),
        2 => (tr("Intoxiqué"), theme::accent()),
        3 => ("Overdose", theme::bad()),
        _ => (tr("Inconnu"), theme::muted()),
    }
}

/// (short label, color, flashing)
pub fn annunciator(v: i32) -> (Color32, bool, &'static str) {
    match AnnunciatorState::try_from(v) {
        Ok(AnnunciatorState::Nominal) => (theme::good(), false, "Nominal"),
        Ok(AnnunciatorState::Off) => (theme::off(), false, tr("Éteint")),
        Ok(AnnunciatorState::MinorFlashing) => (theme::warn(), true, tr("Mineur (clignotant)")),
        Ok(AnnunciatorState::MinorOn) => (theme::warn(), false, tr("Mineur")),
        Ok(AnnunciatorState::MajorFlashing) => (theme::bad(), true, tr("Majeur (clignotant)")),
        Ok(AnnunciatorState::MajorOn) => (theme::bad(), false, tr("Majeur")),
        _ => (theme::off(), false, tr("Inconnu")),
    }
}

pub fn trigger_status(v: i32) -> (&'static str, Color32) {
    match TriggerGameActionStatus::try_from(v) {
        Ok(TriggerGameActionStatus::Ok) => (tr("Déclenchée"), theme::good()),
        Ok(TriggerGameActionStatus::UnknownAction) => (tr("Action inconnue"), theme::bad()),
        Ok(TriggerGameActionStatus::MapInactive) => {
            (tr("Contexte inactif (pas disponible ici)"), theme::warn())
        }
        Ok(TriggerGameActionStatus::RateLimited) => {
            (tr("Trop rapide (ou maintien en cours)"), theme::warn())
        }
        Ok(TriggerGameActionStatus::Failed) => (tr("Échec"), theme::bad()),
        Ok(TriggerGameActionStatus::HoldNotAllowed) => {
            (tr("Maintien non autorisé pour cette action"), theme::bad())
        }
        Ok(TriggerGameActionStatus::Filtered) => (tr("Bloquée par le jeu (menu, cinématique…)"), theme::warn()),
        _ => (tr("Statut inconnu"), theme::muted()),
    }
}

/// (pill text, color, hint)
pub fn connection_status(s: &ConnectionStatus) -> (&'static str, Color32, String) {
    match s {
        ConnectionStatus::Disconnected => (
            tr("Déconnecté"),
            theme::muted(),
            tr("Cliquez sur « Connecter » dans Paramètres.").into(),
        ),
        ConnectionStatus::Connecting => (tr("Connexion…"), theme::warn(), tr("Connexion au jeu…").into()),
        ConnectionStatus::Connected => (tr("Connecté"), theme::good(), String::new()),
        ConnectionStatus::AuthFailed(m) => (
            tr("Phrase secrète refusée"),
            theme::bad(),
            trf!("Vérifiez la Game Telemetry Passphrase dans Paramètres. ({m})", "Check the Game Telemetry Passphrase in Settings. ({m})"),
        ),
        ConnectionStatus::RateLimited(m) => (
            tr("Limité"),
            theme::warn(),
            trf!("Trop de tentatives, nouvel essai sous peu. ({m})", "Too many attempts, retrying shortly. ({m})"),
        ),
        ConnectionStatus::Unavailable(m) => (
            tr("Jeu indisponible"),
            theme::accent(),
            trf!("Jeu non lancé, télémétrie désactivée ou phrase secrète non générée. ({m})", "Game not running, telemetry disabled or passphrase not generated. ({m})"),
        ),
        ConnectionStatus::Error(m) => (tr("Erreur"), theme::bad(), m.clone()),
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
