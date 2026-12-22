//! Live alerts: conditions that deserve the player's attention right now, with hysteresis
//! so a value hovering around a threshold does not flap.

use crate::i18n::tr;
use std::collections::BTreeMap;
use std::time::{Duration, Instant};

use sc_proto::vehicle_annunciator::AnnunciatorState;
use sc_proto::{Gauge, TelemetryStreamResponse, VehicleComponentDeploymentState};
use serde::{Deserialize, Serialize};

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
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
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
    LowAltitude,
    GForce,
    Hunger,
    Thirst,
    ContractTime,
}

/// Adjustable threshold of an alert, in the unit shown to the player.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ThresholdSpec {
    pub min: f32,
    pub max: f32,
    pub step: f32,
    pub unit: &'static str,
    /// Raised above the threshold instead of below.
    pub above: bool,
}

/// Player's choice for one alert.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct AlertRule {
    pub enabled: bool,
    /// Ignored by the alerts without a threshold.
    pub threshold: f32,
}

/// Alerts changed by the player; the others keep their default rule.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct AlertRules(BTreeMap<AlertKind, AlertRule>);

impl AlertRules {
    pub fn get(&self, kind: AlertKind) -> AlertRule {
        let mut r = self.0.get(&kind).copied().unwrap_or(kind.default_rule());
        match kind.threshold() {
            Some(t) if r.threshold.is_finite() => r.threshold = r.threshold.clamp(t.min, t.max),
            _ => r.threshold = kind.default_rule().threshold,
        }
        r
    }

    pub fn set(&mut self, kind: AlertKind, rule: AlertRule) {
        if rule == kind.default_rule() {
            self.0.remove(&kind);
        } else {
            self.0.insert(kind, rule);
        }
    }

    pub fn is_default(&self) -> bool {
        self.0.is_empty()
    }
}

impl AlertKind {
    pub const ALL: [Self; 15] = [
        Self::Missile,
        Self::HullCritical,
        Self::Oxygen,
        Self::Health,
        Self::ShieldsLow,
        Self::Temperature,
        Self::Radiation,
        Self::HydrogenLow,
        Self::QuantumFuelLow,
        Self::CrimeStat,
        Self::LowAltitude,
        Self::GForce,
        Self::Hunger,
        Self::Thirst,
        Self::ContractTime,
    ];

    pub fn default_rule(self) -> AlertRule {
        let (enabled, threshold) = match self {
            Self::Missile | Self::CrimeStat => (true, 0.0),
            Self::HullCritical | Self::Oxygen | Self::ShieldsLow => (true, 25.0),
            Self::Health => (true, 30.0),
            Self::Temperature => (true, 2.0),
            Self::Radiation => (true, 1.0),
            Self::HydrogenLow | Self::QuantumFuelLow => (true, 15.0),
            Self::LowAltitude => (false, 100.0),
            Self::GForce => (false, 8.0),
            Self::Hunger | Self::Thirst => (false, 20.0),
            Self::ContractTime => (false, 10.0),
        };
        AlertRule { enabled, threshold }
    }

    pub fn threshold(self) -> Option<ThresholdSpec> {
        let t = |min, max, step, unit, above| Some(ThresholdSpec { min, max, step, unit, above });
        match self {
            Self::Missile | Self::CrimeStat => None,
            Self::HullCritical
            | Self::Oxygen
            | Self::Health
            | Self::ShieldsLow
            | Self::HydrogenLow
            | Self::QuantumFuelLow
            | Self::Hunger
            | Self::Thirst => t(5.0, 95.0, 5.0, "%", false),
            Self::Temperature => t(0.5, 5.0, 0.5, "°C", true),
            Self::Radiation => t(0.5, 10.0, 0.5, "", true),
            Self::LowAltitude => t(20.0, 1000.0, 20.0, "m", false),
            Self::GForce => t(2.0, 20.0, 0.5, "g", true),
            Self::ContractTime => t(1.0, 60.0, 1.0, "min", false),
        }
    }

    /// One line on what raises the alert.
    pub fn describe(self) -> &'static str {
        match self {
            Self::Missile => tr("Le voyant missile du vaisseau s'allume"),
            Self::HullCritical => tr("Intégrité de la coque sous le seuil"),
            Self::Oxygen => tr("Réserve d'oxygène sous le seuil"),
            Self::Health => tr("Santé du personnage sous le seuil"),
            Self::ShieldsLow => tr("Niveau global des boucliers sous le seuil"),
            Self::Temperature => tr("Écart avec 37 °C au-dessus du seuil"),
            Self::Radiation => tr("Radiation ambiante au-dessus du seuil"),
            Self::HydrogenLow => tr("Réservoir d'hydrogène sous le seuil"),
            Self::QuantumFuelLow => tr("Réservoir quantique sous le seuil"),
            Self::CrimeStat => tr("Le CrimeStat augmente"),
            Self::LowAltitude => tr("En vol, sol plus proche que le seuil, train rentré"),
            Self::GForce => tr("Accélération subie au-dessus du seuil"),
            Self::Hunger => tr("Satiété sous le seuil"),
            Self::Thirst => tr("Hydratation sous le seuil"),
            Self::ContractTime => tr("Temps restant du contrat suivi sous le seuil"),
        }
    }

    pub fn severity(self) -> AlertSeverity {
        match self {
            Self::Missile | Self::HullCritical | Self::Oxygen | Self::Health => AlertSeverity::Critical,
            _ => AlertSeverity::Caution,
        }
    }

    pub fn title(self) -> &'static str {
        match self {
            Self::Missile => tr("Missile en approche"),
            Self::HullCritical => tr("Coque critique"),
            Self::Oxygen => tr("Oxygène faible"),
            Self::Health => tr("Santé critique"),
            Self::ShieldsLow => tr("Boucliers faibles"),
            Self::Temperature => tr("Température corporelle"),
            Self::Radiation => tr("Radiations élevées"),
            Self::HydrogenLow => tr("Hydrogène bas"),
            Self::QuantumFuelLow => tr("Carburant quantique bas"),
            Self::CrimeStat => tr("CrimeStat en hausse"),
            Self::LowAltitude => tr("Altitude basse"),
            Self::GForce => tr("Accélération forte"),
            Self::Hunger => tr("Faim"),
            Self::Thirst => tr("Soif"),
            Self::ContractTime => tr("Contrat bientôt expiré"),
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
    pub rules: AlertRules,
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
    /// End of the tracked contract: only sent when its details change.
    contract_ends_ms: Option<i64>,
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

/// Alert when `v > on`, cleared when `v < off`.
fn high(v: Option<f32>, on: f32, off: f32, text: impl Fn(f32) -> String) -> Reading {
    match v {
        None => Reading::Missing,
        Some(v) if v > on => Reading::On(text(v)),
        Some(v) if v < off => Reading::Off,
        Some(v) => Reading::Hold(text(v)),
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
        if !self.rules.get(kind).enabled {
            self.active.retain(|a| a.kind != kind);
            return;
        }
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
        let rules = self.rules.clone();
        let limit = |k: AlertKind| rules.get(k).threshold;
        // Percentage threshold with the margin that clears it.
        let low_pct = |k: AlertKind, v: Option<f32>, margin: f32| {
            let on = limit(k) / 100.0;
            // Always reachable, even with a very high threshold.
            low(v, on, (on + margin).min(0.99))
        };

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
        self.apply(HullCritical, low_pct(HullCritical, v.and_then(|v| v.health), 0.05), zero, now);

        let shields_off = ann.is_some_and(|a| a.shld() == AnnunciatorState::Off);
        let level = v.and_then(|v| v.shields.as_ref()).map(|s| s.level);
        if shields_off {
            self.shields_armed = false;
        } else if level.is_some_and(|l| l > 0.5) {
            self.shields_armed = true;
        }
        let shields = match level {
            Some(_) if !self.shields_armed => Reading::Off,
            l => low_pct(ShieldsLow, l, 0.10),
        };
        self.apply(ShieldsLow, shields, zero, now);

        let inst = v.and_then(|v| v.flight.as_ref()).and_then(|f| f.instruments.as_ref());
        let hydrogen = inst.map(|i| i.hydrogen_fuel);
        self.hydrogen_seen |= hydrogen.is_some_and(|h| h > 0.0);
        let hydrogen = match hydrogen {
            Some(_) if !self.hydrogen_seen => Reading::Off,
            h => low_pct(HydrogenLow, h, 0.05),
        };
        self.apply(HydrogenLow, hydrogen, zero, now);
        self.apply(QuantumFuelLow, low_pct(QuantumFuelLow, inst.and_then(|i| i.quantum_fuel), 0.05), zero, now);

        let on = limit(GForce);
        let g = inst.and_then(|i| i.g_meter.as_ref()).map(|g| g.current.abs());
        self.apply(GForce, high(g, on, on * 0.8, |g| format!("{} g", fmt_decimal(g.into(), 1))), zero, now);

        // Close to the ground with the gear up: not while landing or parked.
        let on = limit(LowAltitude);
        let fs = v.and_then(|v| v.flight.as_ref()).and_then(|f| f.state.as_ref());
        let flying = fs.is_some_and(|s| !s.is_landed && s.gear() == VehicleComponentDeploymentState::Retracted);
        let altitude = match inst.map(|i| i.radar_altitude) {
            None => Reading::Missing,
            // 0 when there is no ground below.
            Some(a) if !flying || a <= 0.0 => Reading::Off,
            Some(a) if a < on => Reading::On(format!("{} m", a.round())),
            Some(a) if a > on * 1.2 => Reading::Off,
            Some(a) => Reading::Hold(format!("{} m", a.round())),
        };
        self.apply(LowAltitude, altitude, zero, now);

        // ---- character
        let actor = frame.actor.as_ref();
        let vitals = actor.and_then(|a| a.vitals.as_ref());
        let health = ratio(vitals.and_then(|v| v.health.as_ref()));
        let dead = health.is_some_and(|h| h <= 0.0);
        let temp = vitals.and_then(|v| v.body_temperature.as_ref()).map(|g| g.current).filter(|t| *t != 0.0);
        let on = limit(Temperature);
        let temperature = high(temp.map(|t| (t - 37.0).abs()), on, on * 0.75, |_| {
            format!("{} °C", fmt_decimal(temp.unwrap_or_default().into(), 1))
        });
        let on = limit(Radiation);
        let rad = actor.and_then(|a| a.environment.as_ref()).map(|e| e.ambient_radiation_rate);
        let radiation = high(rad, on, on * 0.5, |r| fmt_decimal(r.into(), 2));
        let oxygen = low_pct(Oxygen, ratio(vitals.and_then(|v| v.oxygen.as_ref())), 0.05);
        let hunger = low_pct(Hunger, ratio(vitals.and_then(|v| v.hunger.as_ref())), 0.05);
        let thirst = low_pct(Thirst, ratio(vitals.and_then(|v| v.thirst.as_ref())), 0.05);
        // Nothing to warn about once dead.
        let alive = |r: Reading| if dead { Reading::Off } else { r };
        self.apply(Health, alive(low_pct(Health, health, 0.05)), zero, now);
        self.apply(Oxygen, alive(oxygen), zero, now);
        self.apply(Temperature, alive(temperature), zero, now);
        self.apply(Radiation, alive(radiation), zero, now);
        self.apply(Hunger, alive(hunger), zero, now);
        self.apply(Thirst, alive(thirst), zero, now);

        // ---- CrimeStat: shown for a while after each increase
        let crime = actor.and_then(|a| a.state.as_ref()).map(|s| s.crime_stat);
        let up = matches!((self.crime, crime), (Some(p), Some(c)) if c > p);
        let reading = if up { Reading::On(crime.unwrap_or_default().to_string()) } else { Reading::Off };
        self.apply(CrimeStat, reading, CRIME_HOLD, now);
        self.crime = crime.or(self.crime);

        // ---- tracked contract
        match actor.and_then(|a| a.state.as_ref()).map(|s| s.tracked_contract.as_ref()) {
            Some(Some(c)) => {
                if let Some(d) = &c.details {
                    self.contract_ends_ms = d.ends_at_unix_ms;
                }
            }
            Some(None) => self.contract_ends_ms = None,
            None => {}
        }
        let left_s = self.contract_ends_ms.map(|e| (e - chrono::Utc::now().timestamp_millis()) / 1000);
        let contract = match left_s {
            Some(l) if l > 0 && l as f32 <= limit(ContractTime) * 60.0 => {
                Reading::On(format!("{} min {:02} s", l / 60, l % 60))
            }
            _ => Reading::Off,
        };
        self.apply(ContractTime, contract, zero, now);
    }
}
