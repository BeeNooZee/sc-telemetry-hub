//! "Armes": weapons, countermeasures, settings, turret and force feedback.

use egui::{RichText, Ui};
use sc_core::TelemetryState;
use sc_proto::FeedbackAxes;

use crate::{data, fmt, theme, widgets};

pub fn show(ui: &mut Ui, s: &TelemetryState) {
    ui.columns(2, |cols| {
        weapons_card(&mut cols[0], s);
        cols[0].add_space(8.0);
        countermeasures_card(&mut cols[0], s);

        settings_card(&mut cols[1], s);
        cols[1].add_space(8.0);
        turret_card(&mut cols[1], s);
        cols[1].add_space(8.0);
        force_feedback_card(&mut cols[1], s);
    });
}

fn weapons_card(ui: &mut Ui, s: &TelemetryState) {
    widgets::card(ui, "Armement", |ui| {
        let Some(w) = data::weapons(s) else {
            widgets::placeholder(ui, "Aucune commande d'armes disponible");
            return;
        };
        ui.horizontal(|ui| {
            ui.label(RichText::new("Préréglage :").color(theme::MUTED));
            let name = if w.preset_name.is_empty() { "—" } else { w.preset_name.as_str() };
            ui.label(RichText::new(name).strong().color(theme::ACCENT));
            ui.label(RichText::new(format!("(n° {})", w.preset_index + 1)).color(theme::MUTED));
        });
        if w.weapons.is_empty() {
            widgets::placeholder(ui, "Aucune arme");
            return;
        }
        egui::Grid::new("weapons_grid")
            .num_columns(4)
            .striped(true)
            .spacing([14.0, 4.0])
            .show(ui, |ui| {
                for h in ["Arme", "Alimentée", "Prête", "Dans le préréglage"] {
                    ui.label(RichText::new(h).color(theme::MUTED));
                }
                ui.end_row();
                for wp in &w.weapons {
                    ui.label(if wp.name.is_empty() { "—" } else { wp.name.as_str() });
                    cell(ui, wp.is_powered, theme::GOOD);
                    cell(ui, wp.ready_to_fire, theme::GOOD);
                    cell(ui, wp.contained_in_preset, theme::ACCENT);
                    ui.end_row();
                }
            });
    });
}

fn cell(ui: &mut Ui, b: bool, on: egui::Color32) {
    ui.label(RichText::new(fmt::yes_no(b)).color(if b { on } else { theme::MUTED }));
}

fn countermeasures_card(ui: &mut Ui, s: &TelemetryState) {
    widgets::card(ui, "Contre-mesures", |ui| {
        let Some(w) = data::weapons(s) else {
            widgets::placeholder(ui, "Indisponible");
            return;
        };
        if w.countermeasures.is_empty() {
            widgets::placeholder(ui, "Aucune contre-mesure");
            return;
        }
        widgets::kv_grid(ui, "cm_grid", |ui| {
            for cm in &w.countermeasures {
                let c = if cm.amount == 0 { theme::BAD } else { egui::Color32::WHITE };
                widgets::kv(
                    ui,
                    fmt::label_countermeasure(cm.r#type),
                    RichText::new(cm.amount.to_string()).color(c).strong(),
                );
            }
        });
    });
}

fn settings_card(ui: &mut Ui, s: &TelemetryState) {
    widgets::card(ui, "Réglages des armes", |ui| {
        let Some(st) = data::weapons(s).and_then(|w| w.settings.as_ref()) else {
            widgets::placeholder(ui, "Indisponible");
            return;
        };
        let items = [
            ("Convergence par défaut", st.fallback_convergence_distance),
            ("Interface agrandie", st.magnified_ui),
            ("Lignes de précision", st.precision_lines),
            ("Tir décalé", st.staggered_fire),
            ("Pips de compensation", st.use_lag_pips),
            ("Pip unique", st.use_single_pips),
            ("Pips estompés", st.use_fading_pips),
            ("Cardans verrouillés", st.gimbals_locked),
        ];
        egui::Grid::new("wset").num_columns(2).spacing([18.0, 4.0]).show(ui, |ui| {
            for (i, (n, on)) in items.iter().enumerate() {
                widgets::led(ui, n, *on);
                if i % 2 == 1 {
                    ui.end_row();
                }
            }
        });
    });
}

fn turret_card(ui: &mut Ui, s: &TelemetryState) {
    widgets::card(ui, "Tourelle", |ui| match data::turret(s) {
        None => widgets::placeholder(ui, "Pas aux commandes d'une tourelle"),
        Some(t) => widgets::led(ui, "Amplification de lumière", t.light_amplification),
    });
}

fn axes(ui: &mut Ui, title: &str, a: Option<&FeedbackAxes>, names: [&str; 3]) {
    ui.label(RichText::new(title).strong());
    let Some(a) = a else {
        ui.weak("—");
        return;
    };
    for (name, ax) in names.iter().zip([a.x.as_ref(), a.y.as_ref(), a.z.as_ref()]) {
        let (r, d) = ax.map(|x| (x.resistance, x.damping)).unwrap_or((0.0, 0.0));
        widgets::mini_bar(ui, &format!("{name} · résist."), r, theme::ACCENT);
        widgets::mini_bar(ui, &format!("{name} · amort."), d, theme::INFO);
    }
}

fn force_feedback_card(ui: &mut Ui, s: &TelemetryState) {
    widgets::card(ui, "Retour de force", |ui| {
        let Some(ff) = data::force_feedback(s) else {
            widgets::placeholder(ui, "Aucune donnée de retour de force");
            return;
        };
        widgets::mini_bar(ui, "Recul (tir)", ff.gunfire, theme::BAD);
        widgets::mini_bar(ui, "Vibreur de manche", ff.stick_shaker, theme::WARN);
        ui.add_space(4.0);
        axes(ui, "Rotation", ff.angular.as_ref(), ["Tangage", "Roulis", "Lacet"]);
        ui.add_space(4.0);
        axes(ui, "Translation", ff.linear.as_ref(), ["Latéral", "Longitudinal", "Vertical"]);
    });
}
