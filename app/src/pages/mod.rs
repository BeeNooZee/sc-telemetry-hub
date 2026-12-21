//! One module per page of the side navigation.

pub mod actions;
pub mod character;
pub mod dashboard;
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
    Journal,
    Actions,
    Performance,
    Settings,
}

impl Page {
    pub const ALL: [Page; 9] = [
        Page::Dashboard,
        Page::Character,
        Page::Vehicle,
        Page::Weapons,
        Page::Session,
        Page::Journal,
        Page::Actions,
        Page::Performance,
        Page::Settings,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Page::Dashboard => "Tableau de bord",
            Page::Character => "Personnage",
            Page::Vehicle => "Vaisseau",
            Page::Weapons => "Armes",
            Page::Session => "Session",
            Page::Journal => "Journal",
            Page::Actions => "Actions",
            Page::Performance => "Performances",
            Page::Settings => "Paramètres",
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
