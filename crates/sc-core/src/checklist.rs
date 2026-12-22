//! Checklists: steps ticked by hand, or by the telemetry when they carry a [`Condition`].
//! They only read the telemetry: nothing here ever sends a game action.

use std::path::{Path, PathBuf};

use sc_proto::vehicle_door_state::{DoorLockState, DoorOpenState};
use sc_proto::{
    ActorLocomotionState, Gauge, QuantumTravelState, TelemetryStreamResponse, VehicleComponentDeploymentState,
    VehicleMasterMode,
};
use serde::{Deserialize, Serialize};

use crate::i18n::{self, tr, Lang};

/// Something the telemetry can confirm.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Condition {
    InVehicle,
    OnFoot,
    InEva,
    PowerOn,
    EnginesOn,
    EnginesOff,
    ShieldsOn,
    ShieldsFull,
    WeaponsOn,
    WeaponsOff,
    LightsOn,
    LightsOff,
    DoorsClosed,
    DoorsOpen,
    DoorsLocked,
    GearDown,
    GearUp,
    Landed,
    Airborne,
    Stopped,
    ModeScm,
    ModeNav,
    QuantumAligning,
    QuantumTraveling,
    HydrogenOk,
    QuantumFuelOk,
    HullOk,
    HealthOk,
    OxygenOk,
    HungerOk,
    ThirstOk,
    BreathableAir,
    InArmistice,
    OutOfArmistice,
    ContractTracked,
    NoCrimeStat,
}

/// Groups of the step picker.
pub const CONDITION_GROUPS: [(&str, &[Condition]); 5] = [
    (
        "Vaisseau",
        &[
            Condition::InVehicle,
            Condition::PowerOn,
            Condition::EnginesOn,
            Condition::EnginesOff,
            Condition::DoorsClosed,
            Condition::DoorsOpen,
            Condition::DoorsLocked,
            Condition::LightsOn,
            Condition::LightsOff,
            Condition::HullOk,
        ],
    ),
    (
        "Vol",
        &[
            Condition::GearUp,
            Condition::GearDown,
            Condition::Airborne,
            Condition::Landed,
            Condition::Stopped,
            Condition::ModeScm,
            Condition::ModeNav,
            Condition::HydrogenOk,
        ],
    ),
    ("Quantique", &[Condition::QuantumFuelOk, Condition::QuantumAligning, Condition::QuantumTraveling]),
    ("Défense", &[Condition::ShieldsOn, Condition::ShieldsFull, Condition::WeaponsOn, Condition::WeaponsOff]),
    (
        "Personnage",
        &[
            Condition::OnFoot,
            Condition::InEva,
            Condition::HealthOk,
            Condition::OxygenOk,
            Condition::HungerOk,
            Condition::ThirstOk,
            Condition::BreathableAir,
            Condition::InArmistice,
            Condition::OutOfArmistice,
            Condition::ContractTracked,
            Condition::NoCrimeStat,
        ],
    ),
];

fn at_least(g: Option<&Gauge>, min: f32) -> Option<bool> {
    g.filter(|g| g.max > 0.0).map(|g| g.current / g.max >= min)
}

impl Condition {
    pub fn label(self) -> &'static str {
        match self {
            Self::InVehicle => tr("Aux commandes d'un véhicule"),
            Self::OnFoot => tr("À pied"),
            Self::InEva => tr("En EVA"),
            Self::PowerOn => tr("Vaisseau sous tension"),
            Self::EnginesOn => tr("Moteurs allumés"),
            Self::EnginesOff => tr("Moteurs coupés"),
            Self::ShieldsOn => tr("Boucliers alimentés"),
            Self::ShieldsFull => tr("Boucliers chargés (95 %)"),
            Self::WeaponsOn => tr("Armes alimentées"),
            Self::WeaponsOff => tr("Armes coupées"),
            Self::LightsOn => tr("Feux allumés"),
            Self::LightsOff => tr("Feux éteints"),
            Self::DoorsClosed => tr("Portes fermées"),
            Self::DoorsOpen => tr("Portes ouvertes"),
            Self::DoorsLocked => tr("Portes verrouillées"),
            Self::GearDown => tr("Train sorti"),
            Self::GearUp => tr("Train rentré"),
            Self::Landed => tr("Vaisseau posé"),
            Self::Airborne => tr("Décollage effectué"),
            Self::Stopped => tr("Vitesse nulle"),
            Self::ModeScm => tr("Mode SCM actif"),
            Self::ModeNav => tr("Mode NAV actif"),
            Self::QuantumAligning => tr("Alignement quantique"),
            Self::QuantumTraveling => tr("Saut quantique engagé"),
            Self::HydrogenOk => tr("Hydrogène au-dessus de 50 %"),
            Self::QuantumFuelOk => tr("Carburant quantique au-dessus de 50 %"),
            Self::HullOk => tr("Coque au-dessus de 90 %"),
            Self::HealthOk => tr("Santé au-dessus de 90 %"),
            Self::OxygenOk => tr("Oxygène au-dessus de 90 %"),
            Self::HungerOk => tr("Faim au-dessus de 50 %"),
            Self::ThirstOk => tr("Soif au-dessus de 50 %"),
            Self::BreathableAir => tr("Air respirable"),
            Self::InArmistice => tr("Dans une zone d'armistice"),
            Self::OutOfArmistice => tr("Hors zone d'armistice"),
            Self::ContractTracked => tr("Contrat suivi"),
            Self::NoCrimeStat => tr("CrimeStat à 0"),
        }
    }

    /// What the frame says: None when it does not carry the value.
    pub fn check(self, f: &TelemetryStreamResponse) -> Option<bool> {
        let v = f.vehicle.as_ref().and_then(|v| v.state.as_ref());
        let flight = v.and_then(|v| v.flight.as_ref());
        let fs = flight.and_then(|x| x.state.as_ref());
        let inst = flight.and_then(|x| x.instruments.as_ref());
        let power = v.and_then(|v| v.power.as_ref());
        let doors = v.and_then(|v| v.doors.as_ref());
        let mode = v.and_then(|v| v.master_mode.as_ref()).map(|m| m.mode);
        let qt = v.and_then(|v| v.quantum_travel.as_ref()).map(|q| q.state);
        let gear = fs.and_then(|s| s.gear);
        let actor = f.actor.as_ref();
        let a = actor.and_then(|a| a.state.as_ref());
        let vit = actor.and_then(|a| a.vitals.as_ref());
        let loco = |l: ActorLocomotionState| a.map(|a| a.locomotion == l as i32);
        match self {
            Self::InVehicle => a.map(|_| v.is_some()),
            Self::OnFoot => loco(ActorLocomotionState::OnFoot),
            Self::InEva => loco(ActorLocomotionState::Eva),
            Self::PowerOn => power.map(|p| p.powerplants),
            Self::EnginesOn => power.map(|p| p.engines),
            Self::EnginesOff => power.map(|p| !p.engines),
            Self::ShieldsOn => power.map(|p| p.shield_generators),
            Self::ShieldsFull => v.and_then(|v| v.shields.as_ref()).map(|s| s.level >= 0.95),
            Self::WeaponsOn => power.map(|p| p.weapons),
            Self::WeaponsOff => power.map(|p| !p.weapons),
            Self::LightsOn => v.map(|v| v.lights_enabled),
            Self::LightsOff => v.map(|v| !v.lights_enabled),
            Self::DoorsClosed => doors.map(|d| d.open_state == DoorOpenState::Closed as i32),
            Self::DoorsOpen => doors.map(|d| d.open_state == DoorOpenState::Opened as i32),
            Self::DoorsLocked => doors.map(|d| d.lock_state == DoorLockState::Locked as i32),
            Self::GearDown => gear.map(|g| g == VehicleComponentDeploymentState::Deployed as i32),
            Self::GearUp => gear.map(|g| g == VehicleComponentDeploymentState::Retracted as i32),
            Self::Landed => fs.map(|s| s.is_landed),
            Self::Airborne => fs.map(|s| !s.is_landed),
            Self::Stopped => inst.map(|i| i.speed.abs() < 1.0),
            Self::ModeScm => mode.map(|m| m == VehicleMasterMode::Scm as i32),
            Self::ModeNav => mode.map(|m| m == VehicleMasterMode::Navigation as i32),
            // A jump already running means the alignment was done.
            Self::QuantumAligning => qt
                .map(|q| q == QuantumTravelState::Aligning as i32 || q == QuantumTravelState::Traveling as i32),
            Self::QuantumTraveling => qt.map(|q| q == QuantumTravelState::Traveling as i32),
            Self::HydrogenOk => inst.map(|i| i.hydrogen_fuel >= 0.5),
            Self::QuantumFuelOk => inst.and_then(|i| i.quantum_fuel).map(|q| q >= 0.5),
            Self::HullOk => v.and_then(|v| v.health).map(|h| h >= 0.9),
            Self::HealthOk => at_least(vit.and_then(|v| v.health.as_ref()), 0.9),
            Self::OxygenOk => at_least(vit.and_then(|v| v.oxygen.as_ref()), 0.9),
            Self::HungerOk => at_least(vit.and_then(|v| v.hunger.as_ref()), 0.5),
            Self::ThirstOk => at_least(vit.and_then(|v| v.thirst.as_ref()), 0.5),
            Self::BreathableAir => actor.and_then(|a| a.environment.as_ref()).map(|e| e.breathable_atmosphere),
            Self::InArmistice => a.and_then(|a| a.location.as_ref()).map(|l| l.armistice_zone),
            Self::OutOfArmistice => a.and_then(|a| a.location.as_ref()).map(|l| !l.armistice_zone),
            Self::ContractTracked => a.map(|a| a.tracked_contract.is_some()),
            Self::NoCrimeStat => a.map(|a| a.crime_stat == 0),
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Step {
    /// Empty: the label of the condition, in the current language.
    pub text: String,
    /// Ticked by the telemetry when set.
    pub auto: Option<Condition>,
    pub done: bool,
    /// Unticked by hand while the condition is true: wait until it has been false.
    #[serde(skip)]
    held: bool,
}

impl Step {
    pub fn manual(text: impl Into<String>) -> Self {
        Self { text: text.into(), ..Default::default() }
    }

    pub fn auto(c: Condition) -> Self {
        Self { auto: Some(c), ..Default::default() }
    }

    pub fn label(&self) -> &str {
        match self.auto {
            Some(c) if self.text.is_empty() => c.label(),
            _ => &self.text,
        }
    }

    fn toggle(&mut self) {
        self.done = !self.done;
        self.held = !self.done;
    }
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Checklist {
    pub name: String,
    /// Steps confirmed by the telemetry wait for the steps before them.
    pub ordered: bool,
    /// Started by the player: the telemetry ticks steps until the list is complete.
    pub running: bool,
    pub steps: Vec<Step>,
}

impl Checklist {
    pub fn done(&self) -> usize {
        self.steps.iter().filter(|s| s.done).count()
    }

    pub fn complete(&self) -> bool {
        !self.steps.is_empty() && self.steps.iter().all(|s| s.done)
    }

    /// First step left to do.
    pub fn next(&self) -> Option<usize> {
        self.steps.iter().position(|s| !s.done)
    }

    pub fn reset(&mut self) {
        for s in &mut self.steps {
            s.done = false;
            s.held = false;
        }
        self.running = false;
    }

    /// Starts over: every step is unticked, then the telemetry ticks what it sees.
    pub fn start(&mut self) {
        self.reset();
        self.running = !self.steps.is_empty();
    }

    /// Ticks or unticks a step by hand.
    pub fn toggle(&mut self, i: usize) {
        if let Some(s) = self.steps.get_mut(i) {
            s.toggle();
        }
        self.running &= !self.complete();
    }

    /// Ticks what the frame confirms while running. A ticked step stays ticked.
    /// Returns true on a change.
    pub fn update(&mut self, f: &TelemetryStreamResponse) -> bool {
        if !self.running {
            return false;
        }
        let mut changed = false;
        let mut open = true;
        for s in &mut self.steps {
            if let (Some(c), false) = (s.auto, s.done) {
                match c.check(f) {
                    Some(true) if open && !s.held => {
                        s.done = true;
                        changed = true;
                    }
                    Some(false) => s.held = false,
                    _ => {}
                }
            }
            open &= s.done || !self.ordered;
        }
        self.running = !self.complete();
        changed
    }
}

/// Ready-made checklists, in the current language.
pub fn templates() -> Vec<Checklist> {
    use Condition::*;
    let m = |t: &'static str| Step::manual(tr(t));
    let list = |name: &'static str, steps: Vec<Step>| Checklist { name: tr(name).to_string(), ordered: true, running: false, steps };
    let a = Step::auto;
    vec![
        list(
            "Départ",
            vec![
                a(InVehicle),
                a(PowerOn),
                a(EnginesOn),
                a(DoorsClosed),
                a(HydrogenOk),
                a(QuantumFuelOk),
                m("Demander l'autorisation de décollage"),
                a(Airborne),
                a(GearUp),
            ],
        ),
        list(
            "Saut quantique",
            vec![
                a(QuantumFuelOk),
                a(OutOfArmistice),
                m("Choisir la destination sur la carte"),
                a(ModeNav),
                a(QuantumAligning),
                a(QuantumTraveling),
            ],
        ),
        list(
            "Atterrissage",
            vec![
                a(ModeScm),
                m("Demander l'autorisation d'atterrissage"),
                a(GearDown),
                a(Landed),
                a(EnginesOff),
                m("Ranger le vaisseau au terminal"),
            ],
        ),
        list(
            "Avant le combat",
            vec![a(ModeScm), a(WeaponsOn), a(ShieldsOn), a(ShieldsFull), a(HullOk), m("Contre-mesures rechargées")],
        ),
        list(
            "Sortie EVA",
            vec![m("Casque équipé"), a(OxygenOk), a(HealthOk), m("Kit médical et multi-outil"), a(Stopped), a(InEva)],
        ),
        list(
            "Livraison",
            vec![
                a(ContractTracked),
                m("Caisses chargées et fixées"),
                a(DoorsClosed),
                a(Airborne),
                a(Landed),
                a(DoorsOpen),
                m("Caisses déposées au terminal"),
            ],
        ),
        list(
            "Minage",
            vec![
                a(HydrogenOk),
                m("Consommables de minage équipés"),
                a(OutOfArmistice),
                m("Scanner la zone"),
                m("Soute pleine : retour à la raffinerie"),
            ],
        ),
        Checklist {
            ordered: false,
            ..list("Forme du pilote", vec![a(HealthOk), a(HungerOk), a(ThirstOk), a(NoCrimeStat), m("Eau et nourriture dans le sac")])
        },
    ]
}

/// Player's checklists, saved as JSON next to the configuration.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Checklists {
    pub lists: Vec<Checklist>,
}

impl Checklists {
    pub fn path() -> Option<PathBuf> {
        crate::project_dirs().map(|d| d.config_dir().join("checklists.json"))
    }

    /// What a new player starts with.
    pub fn starter() -> Self {
        Self { lists: templates().into_iter().take(3).collect() }
    }

    /// Puts the texts that come from the ready-made lists in the current language. Texts written
    /// by the player are left alone. Returns the renamed lists (old name, new name).
    pub fn retranslate(&mut self) -> Vec<(String, String)> {
        let now = i18n::lang();
        let texts = |l| {
            i18n::set_lang(l);
            let lists = templates();
            lists.into_iter().flat_map(|t| std::iter::once(t.name).chain(t.steps.into_iter().map(|s| s.text))).collect::<Vec<_>>()
        };
        let (fr, en) = (texts(Lang::Fr), texts(Lang::En));
        i18n::set_lang(now);
        let (from, to) = if now == Lang::En { (fr, en) } else { (en, fr) };
        let find = |t: &str| from.iter().position(|f| !f.is_empty() && f == t).map(|i| to[i].clone());
        let mut renamed = Vec::new();
        for l in &mut self.lists {
            if let Some(n) = find(&l.name).filter(|n| *n != l.name) {
                renamed.push((std::mem::replace(&mut l.name, n.clone()), n));
            }
            for s in &mut l.steps {
                if let Some(t) = find(&s.text) {
                    s.text = t;
                }
            }
        }
        renamed
    }

    /// Missing file: the starter set. An unreadable file is an error, so it is not overwritten.
    pub fn load_from(path: &Path) -> anyhow::Result<Self> {
        match std::fs::read_to_string(path) {
            Ok(t) => Ok(serde_json::from_str(&t)?),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Self::starter()),
            Err(e) => Err(e.into()),
        }
    }

    pub fn save_to(&self, path: &Path) -> anyhow::Result<()> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let tmp = path.with_extension("json.tmp");
        std::fs::write(&tmp, serde_json::to_string_pretty(self)?)?;
        std::fs::rename(&tmp, path)?;
        Ok(())
    }

    pub fn update(&mut self, f: &TelemetryStreamResponse) -> bool {
        self.lists.iter_mut().fold(false, |c, l| l.update(f) | c)
    }
}
