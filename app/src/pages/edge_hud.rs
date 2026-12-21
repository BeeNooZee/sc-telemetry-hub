//! Xeneon Edge HUD: everything important on one 2560x720 screen, no scrolling.

use egui::Ui;
use sc_core::TelemetryState;

use crate::widgets;

pub fn show(ui: &mut Ui, s: &TelemetryState) {
    let _ = s;
    widgets::placeholder(ui, "HUD Xeneon Edge : en construction");
}
