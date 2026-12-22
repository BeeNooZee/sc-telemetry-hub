//! Customizable hub: pages of modules (information or action keys) placed on a grid.

use serde::{Deserialize, Serialize};

use crate::i18n::tr;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HubModule {
    Speed,
    Altitude,
    Defense,
    Fuel,
    Systems,
    Quantum,
    Vitals,
    Location,
    Contract,
    Economy,
    Goal,
    Session,
    Alerts,
    Events,
    Performance,
    Clock,
    /// Checklist by name; the first one when it no longer exists.
    Checklist(String),
    /// Key that sends one game action per tap.
    Action(String),
}

/// Information modules offered by the editor (checklists and actions come from their own lists).
pub const INFO_MODULES: [HubModule; 16] = [
    HubModule::Speed,
    HubModule::Altitude,
    HubModule::Defense,
    HubModule::Fuel,
    HubModule::Systems,
    HubModule::Quantum,
    HubModule::Vitals,
    HubModule::Location,
    HubModule::Contract,
    HubModule::Economy,
    HubModule::Goal,
    HubModule::Session,
    HubModule::Alerts,
    HubModule::Events,
    HubModule::Performance,
    HubModule::Clock,
];

pub const MAX_W: u8 = 6;
pub const MAX_H: u8 = 6;

impl HubModule {
    pub fn title(&self) -> &'static str {
        match self {
            Self::Speed => tr("Vitesse"),
            Self::Altitude => "Altitude",
            Self::Defense => tr("Boucliers & coque"),
            Self::Fuel => tr("Carburant"),
            Self::Systems => tr("État du vaisseau"),
            Self::Quantum => tr("Voyage quantique"),
            Self::Vitals => tr("Signes vitaux"),
            Self::Location => tr("Position"),
            Self::Contract => tr("Contrat suivi"),
            Self::Economy => tr("Économie"),
            Self::Goal => tr("Objectif aUEC"),
            Self::Session => "Session",
            Self::Alerts => tr("Alertes"),
            Self::Events => tr("Événements"),
            Self::Performance => tr("Performances"),
            Self::Clock => tr("Horloge"),
            Self::Checklist(_) => "Checklist",
            Self::Action(_) => "Action",
        }
    }

    /// Size on the grid when added.
    pub fn default_size(&self) -> (u8, u8) {
        match self {
            Self::Action(_) => (1, 1),
            Self::Checklist(_) | Self::Events => (2, 3),
            _ => (2, 2),
        }
    }

    /// Smallest readable size.
    pub fn min_size(&self) -> (u8, u8) {
        match self {
            Self::Action(_) => (1, 1),
            Self::Clock => (2, 1),
            _ => (2, 2),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct HubItem {
    pub module: HubModule,
    pub w: u8,
    pub h: u8,
}

impl HubItem {
    pub fn new(module: HubModule) -> Self {
        let (w, h) = module.default_size();
        Self { module, w, h }
    }

    /// Changes the size by one step, within the limits of the module.
    pub fn resize(&mut self, dw: i8, dh: i8) {
        let (mw, mh) = self.module.min_size();
        self.w = self.w.saturating_add_signed(dw).clamp(mw, MAX_W);
        self.h = self.h.saturating_add_signed(dh).clamp(mh, MAX_H);
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct HubPage {
    pub name: String,
    #[serde(default)]
    pub items: Vec<HubItem>,
}

/// First hub of a new player: information and action keys side by side.
pub fn default_pages() -> Vec<HubPage> {
    use HubModule::*;
    let key = |id: &str| HubItem::new(Action(id.to_string()));
    vec![HubPage {
        name: "Hub".into(),
        items: vec![
            HubItem::new(Speed),
            HubItem::new(Defense),
            key("v_flightready"),
            key("v_lights"),
            HubItem::new(Fuel),
            key("v_toggle_landing_system"),
            key("v_master_mode_cycle"),
            HubItem::new(Quantum),
            HubItem::new(Location),
            HubItem::new(Vitals),
            HubItem::new(Contract),
            HubItem::new(Economy),
            HubItem::new(Checklist(String::new())),
            HubItem::new(Events),
            HubItem::new(Systems),
            HubItem::new(Session),
            HubItem::new(Alerts),
            HubItem::new(Goal),
            HubItem::new(Performance),
        ],
    }]
}

/// Makes the pages follow a checklist that changed its name.
pub fn rename_checklist(pages: &mut [HubPage], old: &str, new: &str) {
    for i in pages.iter_mut().flat_map(|p| &mut p.items) {
        if matches!(&i.module, HubModule::Checklist(n) if !n.is_empty() && n == old) {
            i.module = HubModule::Checklist(new.to_string());
        }
    }
}

/// Cell (column, row) of each item: the first free place that fits, top to bottom then left
/// to right, so the same page works on any screen width. Returns the places and the row count.
pub fn pack(sizes: &[(usize, usize)], cols: usize) -> (Vec<(usize, usize)>, usize) {
    let cols = cols.max(1);
    let mut grid: Vec<Vec<bool>> = Vec::new();
    let mut out = Vec::with_capacity(sizes.len());
    for &(w, h) in sizes {
        let (w, h) = (w.clamp(1, cols), h.max(1));
        let mut row = 0;
        let at = 'found: loop {
            for col in 0..=cols - w {
                let free = (row..row + h)
                    .all(|r| grid.get(r).is_none_or(|line| !line[col..col + w].iter().any(|used| *used)));
                if free {
                    break 'found (col, row);
                }
            }
            row += 1;
        };
        while grid.len() < at.1 + h {
            grid.push(vec![false; cols]);
        }
        for line in &mut grid[at.1..at.1 + h] {
            line[at.0..at.0 + w].fill(true);
        }
        out.push(at);
    }
    (out, grid.len())
}
