//! "Journal": filterable event log.

use egui::{Color32, RichText, Ui};
use sc_core::{EventKind, EventLogEntry, TelemetryState};

use crate::theme;

const KINDS: [EventKind; 6] = [
    EventKind::Game,
    EventKind::Location,
    EventKind::Vehicle,
    EventKind::Economy,
    EventKind::Vitals,
    EventKind::System,
];

pub struct JournalUi {
    enabled: [bool; 6],
    search: String,
    auto_scroll: bool,
}

impl Default for JournalUi {
    fn default() -> Self {
        Self { enabled: [true; 6], search: String::new(), auto_scroll: true }
    }
}

pub fn kind_label(k: EventKind) -> &'static str {
    match k {
        EventKind::Game => "Jeu",
        EventKind::Location => "Lieu",
        EventKind::Vehicle => "Véhicule",
        EventKind::Economy => "Économie",
        EventKind::Vitals => "Santé",
        EventKind::System => "Système",
    }
}

pub fn kind_color(k: EventKind) -> Color32 {
    match k {
        EventKind::Game => theme::BAD,
        EventKind::Location => theme::INFO,
        EventKind::Vehicle => theme::SHIELD,
        EventKind::Economy => theme::ACCENT,
        EventKind::Vitals => theme::GOOD,
        EventKind::System => theme::MUTED,
    }
}

fn kind_index(k: EventKind) -> usize {
    KINDS.iter().position(|x| *x == k).unwrap_or(0)
}

pub fn show(ui: &mut Ui, s: &TelemetryState, st: &mut JournalUi) {
    ui.horizontal_wrapped(|ui| {
        for (i, k) in KINDS.iter().enumerate() {
            ui.checkbox(&mut st.enabled[i], RichText::new(kind_label(*k)).color(kind_color(*k)));
        }
        ui.separator();
        ui.label("Rechercher :");
        ui.add(egui::TextEdit::singleline(&mut st.search).desired_width(200.0).hint_text("texte…"));
        if ui.small_button("✕").on_hover_text("Effacer la recherche").clicked() {
            st.search.clear();
        }
        ui.separator();
        ui.checkbox(&mut st.auto_scroll, "Défilement auto");
    });
    ui.separator();

    let needle = st.search.trim().to_lowercase();
    let rows: Vec<&EventLogEntry> = s
        .events
        .iter()
        .filter(|e| st.enabled[kind_index(e.kind)])
        .filter(|e| needle.is_empty() || e.message.to_lowercase().contains(&needle))
        .collect();

    ui.label(
        RichText::new(format!("{} événement(s) affiché(s) sur {}", rows.len(), s.events.len()))
            .color(theme::MUTED)
            .size(11.5),
    );

    if rows.is_empty() {
        ui.label(RichText::new("Aucun événement.").italics().color(theme::MUTED));
        return;
    }

    let row_h = ui.text_style_height(&egui::TextStyle::Body) + 6.0;
    egui::ScrollArea::vertical()
        .auto_shrink([false, false])
        .stick_to_bottom(st.auto_scroll)
        .show_rows(ui, row_h, rows.len(), |ui, range| {
            for e in &rows[range] {
                ui.horizontal(|ui| {
                    ui.set_height(row_h);
                    ui.label(
                        RichText::new(e.at.format("%H:%M:%S").to_string())
                            .monospace()
                            .color(theme::MUTED),
                    );
                    ui.add_sized(
                        [80.0, row_h],
                        egui::Label::new(RichText::new(kind_label(e.kind)).color(kind_color(e.kind)).strong()),
                    );
                    ui.label(&e.message);
                });
            }
        });
}
