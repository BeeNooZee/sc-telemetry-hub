//! One module per page of the side navigation.

use sc_core::i18n::tr;

pub mod actions;
pub mod character;
pub mod checklists;
pub mod compare;
pub mod dashboard;
pub mod earnings;
pub mod edge_hud;
pub mod hangar;
pub mod history;
pub mod hub;
pub mod journal;
pub mod logbook;
pub mod performance;
pub mod session;
pub mod settings;
pub mod setup;
pub mod stats;
pub mod vehicle;
pub mod weapons;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Page {
    Dashboard,
    Character,
    Vehicle,
    Weapons,
    Session,
    History,
    Journal,
    Actions,
    Performance,
    Settings,
    /// Xeneon Edge: single-screen 2560x720 HUD.
    EdgeHud,
    /// Xeneon Edge: touch action deck.
    Deck,
    /// Page composed by the player.
    Hub,
    Checklists,
    Earnings,
    Hangar,
}

impl Page {
    pub const ALL: [Page; 14] = [
        Page::Dashboard,
        Page::Hub,
        Page::Character,
        Page::Vehicle,
        Page::Weapons,
        Page::Checklists,
        Page::Session,
        Page::Earnings,
        Page::History,
        Page::Hangar,
        Page::Journal,
        Page::Actions,
        Page::Performance,
        Page::Settings,
    ];

    /// Tabs of the Xeneon Edge layout.
    pub const EDGE: [Page; 15] = [
        Page::EdgeHud,
        Page::Hub,
        Page::Deck,
        Page::Checklists,
        Page::Vehicle,
        Page::Character,
        Page::Weapons,
        Page::Session,
        Page::Earnings,
        Page::History,
        Page::Hangar,
        Page::Journal,
        Page::Performance,
        Page::Dashboard,
        Page::Settings,
    ];

    /// Closest page of the other display mode's navigation.
    pub fn for_mode(self, mode: sc_core::DisplayMode) -> Page {
        match (mode, self) {
            (sc_core::DisplayMode::Standard, Page::EdgeHud) => Page::Dashboard,
            (sc_core::DisplayMode::Standard, Page::Deck) => Page::Actions,
            (sc_core::DisplayMode::XeneonEdge, Page::Dashboard) => Page::EdgeHud,
            (sc_core::DisplayMode::XeneonEdge, Page::Actions) => Page::Deck,
            (_, p) => p,
        }
    }

    /// Short tab label (Xeneon Edge tabs).
    pub fn short_label(self) -> &'static str {
        match self {
            Page::Dashboard => tr("Bord"),
            Page::Character => tr("Perso"),
            Page::Vehicle => tr("Vaisseau"),
            Page::Weapons => tr("Armes"),
            Page::Session => "Session",
            Page::History => tr("Histo"),
            Page::Journal => tr("Journal"),
            Page::Actions => "Actions",
            Page::Performance => "Perf",
            Page::Settings => tr("Réglages"),
            Page::EdgeHud => "HUD",
            Page::Deck => "Deck",
            Page::Hub => tr("Mon hub"),
            Page::Checklists => "Checks",
            Page::Earnings => tr("Gains"),
            Page::Hangar => "Hangar",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Page::Dashboard => tr("Tableau de bord"),
            Page::Character => tr("Personnage"),
            Page::Vehicle => tr("Vaisseau"),
            Page::Weapons => tr("Armes"),
            Page::Session => "Session",
            Page::History => tr("Historique"),
            Page::Journal => tr("Journal"),
            Page::Actions => "Actions",
            Page::Performance => tr("Performances"),
            Page::Settings => tr("Paramètres"),
            Page::EdgeHud => "HUD",
            Page::Deck => tr("Deck d'actions"),
            Page::Hub => tr("Mon hub"),
            Page::Checklists => "Checklists",
            Page::Earnings => tr("Gains"),
            Page::Hangar => "Hangar",
        }
    }
}

/// Page sub-header: staleness warning only (the title lives in the top bar).
pub fn header(ui: &mut egui::Ui, _title: &str, stale: bool) {
    if stale {
        ui.horizontal(|ui| {
            crate::widgets::badge(ui, tr("Données figées · aucune trame depuis plus de 2 s"), crate::theme::warn());
        });
        ui.add_space(8.0);
    }
}
