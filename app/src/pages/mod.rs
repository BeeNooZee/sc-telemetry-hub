//! One module per page of the side navigation.

pub mod actions;
pub mod character;
pub mod dashboard;
pub mod edge_hud;
pub mod history;
pub mod journal;
pub mod performance;
pub mod session;
pub mod settings;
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
}

impl Page {
    pub const ALL: [Page; 10] = [
        Page::Dashboard,
        Page::Character,
        Page::Vehicle,
        Page::Weapons,
        Page::Session,
        Page::History,
        Page::Journal,
        Page::Actions,
        Page::Performance,
        Page::Settings,
    ];

    /// Tabs of the Xeneon Edge layout.
    pub const EDGE: [Page; 11] = [
        Page::EdgeHud,
        Page::Vehicle,
        Page::Character,
        Page::Weapons,
        Page::Deck,
        Page::Journal,
        Page::Session,
        Page::History,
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
            Page::Dashboard => "Bord",
            Page::Character => "Perso",
            Page::Vehicle => "Vaisseau",
            Page::Weapons => "Armes",
            Page::Session => "Session",
            Page::History => "Histo",
            Page::Journal => "Journal",
            Page::Actions => "Actions",
            Page::Performance => "Perf",
            Page::Settings => "Réglages",
            Page::EdgeHud => "HUD",
            Page::Deck => "Deck",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Page::Dashboard => "Tableau de bord",
            Page::Character => "Personnage",
            Page::Vehicle => "Vaisseau",
            Page::Weapons => "Armes",
            Page::Session => "Session",
            Page::History => "Historique",
            Page::Journal => "Journal",
            Page::Actions => "Actions",
            Page::Performance => "Performances",
            Page::Settings => "Paramètres",
            Page::EdgeHud => "HUD",
            Page::Deck => "Deck d'actions",
        }
    }
}

/// Page sub-header: staleness warning only (the title lives in the top bar).
pub fn header(ui: &mut egui::Ui, _title: &str, stale: bool) {
    if stale {
        ui.horizontal(|ui| {
            crate::widgets::badge(ui, "Données figées · aucune trame depuis plus de 2 s", crate::theme::WARN);
        });
        ui.add_space(8.0);
    }
}
