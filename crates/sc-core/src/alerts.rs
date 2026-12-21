//! Live alerts: conditions that deserve the player's attention right now, with hysteresis
//! so a value hovering around a threshold does not flap.

use std::time::{Duration, Instant};

use sc_proto::vehicle_annunciator::AnnunciatorState;
use sc_proto::{Gauge, TelemetryStreamResponse};

use crate::fmt::fmt_decimal;

/// A condition whose data disappears (partial frame, vehicle left) is kept this long.
const MISSING_GRACE: Duration = Duration::from_secs(1);
/// The missile light flashes: keep the alert this long after the last lit frame.
const MISSILE_HOLD: Duration = Duration::from_secs(2);
/// How long a CrimeStat increase stays shown.
const CRIME_HOLD: Duration = Duration::from_secs(8);
/// The same alert is not announced (sound) again within this delay.
const ANNOUNCE_COOLDOWN: Duration = Duration::from_secs(10);

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum AlertSeverity {
    Caution,
    Critical,
}

/// Declared by priority: the first ones are listed first.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum AlertKind {
    Missile,
    HullCritical,
    Oxygen,
    Health,
    ShieldsLow,
    Temperature,
    Radiation,
    HydrogenLow,
    QuantumFuelLow,
    CrimeStat,
}

impl AlertKind {
    pub fn severity(self) -> AlertSeverity {
        match self {
            Self::Missile | Self::HullCritical | Self::Oxygen | Self::Health => AlertSeverity::Critical,
            _ => AlertSeverity::Caution,
        }
    }

    pub fn title(self) -> &'static str {
        match self {
            Self::Missile => "Missile en approche",
            Self::HullCritical => "Coque critique",
            Self::Oxygen => "Oxygène faible",
            Self::Health => "Santé critique",
            Self::ShieldsLow => "Boucliers faibles",
            Self::Temperature => "Température corporelle",
            Self::Radiation => "Radiations élevées",
            Self::HydrogenLow => "Hydrogène bas",
            Self::QuantumFuelLow => "Carburant quantique bas",
            Self::CrimeStat => "CrimeStat en hausse",
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Alert {
    pub kind: AlertKind,
    /// Current value, ready to display (may be empty).
    pub detail: String,
    pub since: Instant,
    /// Hidden by the player; comes back only after the condition has cleared.
    pub acknowledged: bool,
    last_true: Instant,
}

/// What a frame says about one condition.
enum Reading {
    /// The value is not in this frame.
    Missing,
    /// Inside the alert threshold.
    On(String),
    /// Between the two thresholds: keeps the current state.
    Hold(String),
    Off,
}

#[derive(Debug, Default)]
pub struct AlertMonitor {
    active: Vec<Alert>,
    /// Kinds raised since the last `drain_raised` call.
    raised: Vec<AlertKind>,
    announced: Vec<(AlertKind, Instant)>,
    vehicle: Option<String>,
    vehicle_seen: Option<Instant>,
    /// Shields charge from 0 at power up: alert only once they have been up.
    shields_armed: bool,
    /// Vehicles without a tank report 0: alert only once fuel has been seen.
    hydrogen_seen: bool,
    crime: Option<u32>,
}

fn percent(r: f32) -> String {
    format!("{} %", (r * 100.0).round() as i64)
}

fn ratio(g: Option<&Gauge>) -> Option<f32> {
    g.filter(|g| g.max > 0.0).map(|g| g.current / g.max)
}

/// Alert when `v < on`, cleared when `v > off`.
fn low(v: Option<f32>, on: f32, off: f32) -> Reading {
    match v {
        None => Reading::Missing,
        Some(v) if v < on => Reading::On(percent(v)),
        Some(v) if v > off => Reading::Off,
        Some(v) => Reading::Hold(percent(v)),
    }
}

impl AlertMonitor {
    /// Active alerts, most important first.
    pub fn active(&self) -> &[Alert] {
        &self.active
    }

    /// Alerts raised since the previous call (for sounds).
    pub fn drain_raised(&mut self) -> Vec<AlertKind> {
        std::mem::take(&mut self.raised)
    }

    pub fn acknowledge(&mut self, kind: AlertKind) {
        if let Some(a) = self.active.iter_mut().find(|a| a.kind == kind) {
            a.acknowledged = true;
        }
    }

    fn apply(&mut self, kind: AlertKind, reading: Reading, clear_after: Duration, now: Instant) {
        let pos = self.active.iter().position(|a| a.kind == kind);
        match (reading, pos) {
            (Reading::On(detail) | Reading::Hold(detail), Some(i)) => {
                self.active[i].detail = detail;
                self.active[i].last_true = now;
            }
            (Reading::On(detail), None) => {
                self.active.push(Alert { kind, detail, since: now, acknowledged: false, last_true: now });
                self.active.sort_by_key(|a| a.kind);
                let recent = self
                    .announced
                    .iter()
                    .any(|(k, at)| *k == kind && now.saturating_duration_since(*at) < ANNOUNCE_COOLDOWN);
                if !recent {
                    self.announced.retain(|(k, _)| *k != kind);
                    self.announced.push((kind, now));
                    self.raised.push(kind);
                }
            }
            (r @ (Reading::Off | Reading::Missing), Some(i)) => {
                let keep = if matches!(r, Reading::Missing) { clear_after.max(MISSING_GRACE) } else { clear_after };
                if now.saturating_duration_since(self.active[i].last_true) >= keep {
                    self.active.remove(i);
                }
            }
            _ => {}
        }
    }

    pub(crate) fn update(&mut self, frame: &TelemetryStreamResponse, now: Instant) {
        use AlertKind::*;
        let zero = Duration::ZERO;

        // ---- vehicle
        let v = frame.vehicle.as_ref().and_then(|f| f.state.as_ref());
        if let Some(v) = v {
            let id = if v.name.is_empty() { &v.class_name } else { &v.name };
            let absent = self
                .vehicle_seen
                .is_none_or(|t| now.saturating_duration_since(t) >= MISSING_GRACE);
            if absent || self.vehicle.as_ref() != Some(id) {
                self.vehicle = Some(id.clone());
                self.shields_armed = false;
                self.hydrogen_seen = false;
            }
            self.vehicle_seen = Some(now);
        }
        let ann = v.and_then(|v| v.annunciators.as_ref());
        let missile = match ann.map(|a| a.misl()) {
            None => Reading::Missing,
            Some(
                AnnunciatorState::MinorFlashing
                | AnnunciatorState::MinorOn
                | AnnunciatorState::MajorFlashing
                | AnnunciatorState::MajorOn,
            ) => Reading::On(String::new()),
            Some(_) => Reading::Off,
        };
        self.apply(Missile, missile, MISSILE_HOLD, now);
        self.apply(HullCritical, low(v.and_then(|v| v.health), 0.25, 0.30), zero, now);

        let shields_off = ann.is_some_and(|a| a.shld() == AnnunciatorState::Off);
        let level = v.and_then(|v| v.shields.as_ref()).map(|s| s.level);
        if shields_off {
            self.shields_armed = false;
        } else if level.is_some_and(|l| l > 0.5) {
            self.shields_armed = true;
        }
        let shields = match level {
            Some(_) if !self.shields_armed => Reading::Off,
            l => low(l, 0.25, 0.35),
        };
        self.apply(ShieldsLow, shields, zero, now);

        let inst = v.and_then(|v| v.flight.as_ref()).and_then(|f| f.instruments.as_ref());
        let hydrogen = inst.map(|i| i.hydrogen_fuel);
        self.hydrogen_seen |= hydrogen.is_some_and(|h| h > 0.0);
        let hydrogen = match hydrogen {
            Some(_) if !self.hydrogen_seen => Reading::Off,
            h => low(h, 0.15, 0.20),
        };
        self.apply(HydrogenLow, hydrogen, zero, now);
        self.apply(QuantumFuelLow, low(inst.and_then(|i| i.quantum_fuel), 0.15, 0.20), zero, now);

        // ---- character
        let actor = frame.actor.as_ref();
        let vitals = actor.and_then(|a| a.vitals.as_ref());
        let health = ratio(vitals.and_then(|v| v.health.as_ref()));
        let dead = health.is_some_and(|h| h <= 0.0);
        let temp = vitals.and_then(|v| v.body_temperature.as_ref()).map(|g| g.current).filter(|t| *t != 0.0);
        let temperature = match temp {
            None => Reading::Missing,
            Some(t) => {
                let txt = format!("{} °C", fmt_decimal(t.into(), 1));
                if !(35.0..=39.0).contains(&t) {
                    Reading::On(txt)
                } else if (35.5..=38.5).contains(&t) {
                    Reading::Off
                } else {
                    Reading::Hold(txt)
                }
            }
        };
        let radiation = match actor.and_then(|a| a.environment.as_ref()).map(|e| e.ambient_radiation_rate) {
            None => Reading::Missing,
            Some(r) if r > 1.0 => Reading::On(fmt_decimal(r.into(), 2)),
            Some(r) if r < 0.5 => Reading::Off,
            Some(r) => Reading::Hold(fmt_decimal(r.into(), 2)),
        };
        let oxygen = low(ratio(vitals.and_then(|v| v.oxygen.as_ref())), 0.25, 0.30);
        // Nothing to warn about once dead.
        let alive = |r: Reading| if dead { Reading::Off } else { r };
        self.apply(Health, alive(low(health, 0.30, 0.35)), zero, now);
        self.apply(Oxygen, alive(oxygen), zero, now);
        self.apply(Temperature, alive(temperature), zero, now);
        self.apply(Radiation, alive(radiation), zero, now);

        // ---- CrimeStat: shown for a while after each increase
        let crime = actor.and_then(|a| a.state.as_ref()).map(|s| s.crime_stat);
        let up = matches!((self.crime, crime), (Some(p), Some(c)) if c > p);
        let reading = if up { Reading::On(crime.unwrap_or_default().to_string()) } else { Reading::Off };
        self.apply(CrimeStat, reading, CRIME_HOLD, now);
        self.crime = crime.or(self.crime);
    }
}
