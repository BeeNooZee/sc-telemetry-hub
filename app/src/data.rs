//! Convenience accessors over the latest telemetry frame (all optional, never panic).

use sc_core::i18n::tr;
use sc_core::TelemetryState;
use sc_proto::{
    ActorContract, ActorFrame, ActorLocation, ActorState, ContractDetails, ForceFeedbackFrame,
    GameDebugInfo, GameFrame, TurretFrame, VehicleFlight, VehicleFlightInstruments, VehicleState,
    WeaponsFrame,
};

pub fn game(s: &TelemetryState) -> Option<&GameFrame> {
    s.latest.as_ref()?.game.as_ref()
}

pub fn debug(s: &TelemetryState) -> Option<&GameDebugInfo> {
    game(s)?.debug.as_ref()
}

pub fn actor(s: &TelemetryState) -> Option<&ActorFrame> {
    s.latest.as_ref()?.actor.as_ref()
}

pub fn actor_state(s: &TelemetryState) -> Option<&ActorState> {
    actor(s)?.state.as_ref()
}

pub fn location(s: &TelemetryState) -> Option<&ActorLocation> {
    actor_state(s)?.location.as_ref()
}

pub fn contract(s: &TelemetryState) -> Option<&ActorContract> {
    actor_state(s)?.tracked_contract.as_ref()
}

pub fn contract_details(s: &TelemetryState) -> Option<&ContractDetails> {
    // The stream sends details once per revision; sc-core keeps the last known ones.
    contract(s)?.details.as_ref().or(s.contract.as_ref())
}

pub fn vehicle(s: &TelemetryState) -> Option<&VehicleState> {
    s.latest.as_ref()?.vehicle.as_ref()?.state.as_ref()
}

pub fn flight(s: &TelemetryState) -> Option<&VehicleFlight> {
    vehicle(s)?.flight.as_ref()
}

pub fn instruments(s: &TelemetryState) -> Option<&VehicleFlightInstruments> {
    flight(s)?.instruments.as_ref()
}

pub fn weapons(s: &TelemetryState) -> Option<&WeaponsFrame> {
    s.latest.as_ref()?.weapons.as_ref()
}

pub fn turret(s: &TelemetryState) -> Option<&TurretFrame> {
    s.latest.as_ref()?.turret.as_ref()
}

pub fn force_feedback(s: &TelemetryState) -> Option<&ForceFeedbackFrame> {
    s.latest.as_ref()?.force_feedback.as_ref()
}

/// "Stanton › Hurston › Lorville" style breadcrumb.
pub fn breadcrumb(loc: &ActorLocation) -> String {
    let parts: Vec<&str> = loc
        .hierarchy
        .iter()
        .map(|l| {
            if l.display_name.is_empty() {
                l.id.as_str()
            } else {
                l.display_name.as_str()
            }
        })
        .collect();
    if parts.is_empty() {
        tr("Position inconnue").into()
    } else {
        parts.join(" › ")
    }
}

pub fn location_name(l: &sc_proto::LocationName) -> &str {
    if l.display_name.is_empty() {
        &l.id
    } else {
        &l.display_name
    }
}

/// Milliseconds until `ends_at_unix_ms`, using the wall clock.
pub fn ms_until(ends_at_unix_ms: i64) -> i64 {
    ends_at_unix_ms - chrono::Utc::now().timestamp_millis()
}
