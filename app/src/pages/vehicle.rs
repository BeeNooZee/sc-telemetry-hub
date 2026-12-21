//! "Vaisseau": identity, flight instruments, systems, shields, quantum travel, IFCS.

use egui::{Align2, Color32, FontId, RichText, Rounding, Sense, Stroke, Ui, Vec2};
use sc_core::TelemetryState;
use sc_proto::{Availability, VehicleState};

use crate::widgets::{self, Tone};
use crate::{data, fmt, theme};

pub fn show(ui: &mut Ui, s: &TelemetryState) {
    let Some(v) = data::vehicle(s) else {
        widgets::placeholder(ui, "Pas dans un véhicule.");
        charts(ui, s);
        return;
    };

    ui.columns(2, |cols| {
        identity_card(&mut cols[0], v);
        cols[0].add_space(8.0);
        instruments_card(&mut cols[0], s);
        cols[0].add_space(8.0);
        flight_state_card(&mut cols[0], v);
        cols[0].add_space(8.0);
        power_card(&mut cols[0], v);

        annunciator_card(&mut cols[1], v);
        cols[1].add_space(8.0);
        shields_card(&mut cols[1], v);
        cols[1].add_space(8.0);
        quantum_card(&mut cols[1], v);
        cols[1].add_space(8.0);
        ifcs_card(&mut cols[1], v);
    });
    ui.add_space(8.0);
    charts(ui, s);
}

fn identity_card(ui: &mut Ui, v: &VehicleState) {
    widgets::card(ui, "Identité", |ui| {
        ui.label(RichText::new(&v.name).size(18.0).strong());
        widgets::kv_grid(ui, "veh_id", |ui| {
            if !v.manufacturer.is_empty() {
                widgets::kv(ui, "Constructeur", v.manufacturer.as_str());
            }
            widgets::kv(ui, "Classe", v.class_name.as_str());
            widgets::kv(ui, "Type", fmt::label_vehicle_type(v.r#type));
            match &v.master_mode {
                Some(m) => {
                    let txt = if m.spooled {
                        fmt::label_master_mode(m.mode).to_string()
                    } else {
                        format!("{} (bascule en cours…)", fmt::label_master_mode(m.mode))
                    };
                    widgets::kv(ui, "Mode maître", RichText::new(txt).color(theme::ACCENT).strong());
                }
                None => widgets::kv(ui, "Mode maître", "—"),
            }
            widgets::kv(ui, "Feux extérieurs", fmt::on_off(v.lights_enabled));
            match &v.doors {
                Some(d) => widgets::kv(
                    ui,
                    "Portes",
                    format!("{} · {}", fmt::label_door_open(d.open_state), fmt::label_door_lock(d.lock_state)),
                ),
                None => widgets::kv(ui, "Portes", "—"),
            }
        });
        match v.health {
            Some(h) => widgets::ratio_gauge(ui, "Coque", h, Tone::HighGood),
            None => widgets::placeholder(ui, "Santé de la coque indisponible"),
        }
    });
}

fn instruments_card(ui: &mut Ui, s: &TelemetryState) {
    widgets::card(ui, "Instruments de vol", |ui| {
        let Some(i) = data::instruments(s) else {
            widgets::placeholder(ui, "Instruments indisponibles");
            return;
        };
        ui.horizontal(|ui| {
            widgets::compass(ui, i.heading, 150.0);
            ui.vertical(|ui| {
                widgets::stat(ui, "Vitesse", fmt::fmt_speed(i.speed), Color32::WHITE);
                let alt = i.altitude.map(|a| fmt::fmt_distance(a as f64)).unwrap_or_else(|| "—".into());
                widgets::stat(ui, "Altitude (niveau de la mer)", alt, Color32::WHITE);
                widgets::stat(ui, "Altitude radar", fmt::fmt_distance(i.radar_altitude as f64), Color32::WHITE);
                let vsi_c = if i.vertical_speed_indicator < -20.0 { theme::WARN } else { Color32::WHITE };
                widgets::stat(ui, "Vitesse verticale", format!("{:+.1} m/s", i.vertical_speed_indicator), vsi_c);
            });
        });
        ui.add_space(4.0);
        match &i.g_meter {
            Some(g) => {
                let c = if g.current.abs() > 6.0 {
                    theme::BAD
                } else if g.current.abs() > 3.0 {
                    theme::WARN
                } else {
                    theme::GOOD
                };
                widgets::gauge(
                    ui,
                    "G-mètre",
                    g.current.abs(),
                    10.0,
                    &format!("{:.1} G (pic {:.1} G)", g.current, g.max),
                    Tone::Fixed(c),
                );
            }
            None => widgets::proto_gauge(ui, "G-mètre", None, "", Tone::HighGood),
        }
        if let Some(b) = &i.boost {
            let c = if b.critical { theme::BAD } else if b.engaged { theme::ACCENT } else { theme::INFO };
            let txt = format!(
                "{}{}{}",
                fmt::fmt_pct(b.reserves),
                if b.engaged { format!(" · poussée {}", fmt::fmt_pct(b.output)) } else { String::new() },
                if b.critical { " · CRITIQUE" } else { "" }
            );
            widgets::gauge(ui, "Réserve boost", b.reserves, 1.0, &txt, Tone::Fixed(c));
        }
        widgets::ratio_gauge(ui, "Hydrogène", i.hydrogen_fuel, Tone::HighGood);
        match i.quantum_fuel {
            Some(q) => widgets::ratio_gauge(ui, "Carburant QT", q, Tone::HighGood),
            None => widgets::proto_gauge(ui, "Carburant QT", None, "", Tone::HighGood),
        }
        widgets::kv_grid(ui, "instr_grid", |ui| {
            widgets::kv(ui, "Densité atmosphérique", format!("{:.3} kg/m³", i.atmospheric_density));
            widgets::kv(ui, "Cap", format!("{:.0}°", i.heading));
        });
    });
}

fn flight_state_card(ui: &mut Ui, v: &VehicleState) {
    widgets::card(ui, "État de vol", |ui| {
        let Some(st) = v.flight.as_ref().and_then(|f| f.state.as_ref()) else {
            widgets::placeholder(ui, "Indisponible");
            return;
        };
        widgets::kv_grid(ui, "fstate", |ui| {
            let (t, c) = if st.is_landed { ("Posé", theme::GOOD) } else { ("En vol", theme::INFO) };
            widgets::kv(ui, "Situation", RichText::new(t).color(c));
            widgets::kv(ui, "Train d'atterrissage", st.gear.map(fmt::label_deployment).unwrap_or("—"));
            widgets::kv(ui, "VTOL", st.vtol.map(fmt::label_deployment).unwrap_or("—"));
            widgets::kv(ui, "Transformation", st.transformation.map(fmt::label_deployment).unwrap_or("—"));
        });
    });
}

fn power_card(ui: &mut Ui, v: &VehicleState) {
    widgets::card(ui, "Alimentation", |ui| {
        let Some(p) = &v.power else {
            widgets::placeholder(ui, "Indisponible");
            return;
        };
        let items = [
            ("Réacteurs", p.powerplants),
            ("Moteurs", p.engines),
            ("Armes", p.weapons),
            ("Refroidisseurs", p.coolers),
            ("Support de vie", p.life_support),
            ("Gravité", p.gravity_generators),
            ("Capteurs", p.sensors),
            ("Générateurs boucliers", p.shield_generators),
            ("Émetteurs boucliers", p.shield_emitters),
        ];
        egui::Grid::new("power_grid").num_columns(3).spacing([18.0, 6.0]).show(ui, |ui| {
            for (i, (lbl, on)) in items.iter().enumerate() {
                widgets::led(ui, lbl, *on);
                if i % 3 == 2 {
                    ui.end_row();
                }
            }
        });
    });
}

fn annunciator_card(ui: &mut Ui, v: &VehicleState) {
    widgets::card(ui, "Panneau d'alarmes", |ui| {
        let Some(a) = &v.annunciators else {
            widgets::placeholder(ui, "Indisponible");
            return;
        };
        let lights = [
            ("PWR", a.pwr, "Alimentation"),
            ("WPN", a.wpn, "Armes"),
            ("THR", a.thr, "Propulseurs"),
            ("SHLD", a.shld, "Boucliers"),
            ("COOL", a.cool, "Refroidissement"),
            ("QDRV", a.qdrv, "Moteur quantique"),
            ("RADR", a.radr, "Radar"),
            ("PROX", a.prox, "Proximité"),
            ("HIT", a.hit, "Impact"),
            ("MISL", a.misl, "Missile"),
        ];
        let blink_on = (ui.input(|i| i.time) * 2.0).fract() < 0.5;
        let w = ((ui.available_width() - 4.0 * 6.0) / 5.0).max(50.0);
        for row in lights.chunks(5) {
            ui.horizontal(|ui| {
                for (code, st, name) in row {
                    let (color, flashing, desc) = fmt::annunciator(*st);
                    let lit = !flashing || blink_on;
                    let fill = if lit { color } else { theme::OFF };
                    let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, 30.0), Sense::hover());
                    ui.painter().rect(rect, Rounding::same(4.0), fill, Stroke::new(1.0_f32, theme::CARD_STROKE));
                    let text_c = if fill == theme::OFF { theme::MUTED } else { Color32::BLACK };
                    ui.painter().text(rect.center(), Align2::CENTER_CENTER, *code, FontId::monospace(14.0), text_c);
                    resp.on_hover_text(format!("{name} : {desc}"));
                }
            });
        }
    });
}

fn shields_card(ui: &mut Ui, v: &VehicleState) {
    widgets::card(ui, "Boucliers", |ui| {
        let Some(sh) = &v.shields else {
            widgets::placeholder(ui, "Ce véhicule n'a pas de boucliers");
            return;
        };
        ui.horizontal(|ui| {
            widgets::shield_faces(ui, &sh.faces, 150.0);
            ui.vertical(|ui| {
                widgets::stat(ui, "Niveau global", fmt::fmt_pct(sh.level), theme::SHIELD);
                let names: &[&str] = match sh.faces.len() {
                    1 => &["Bulle"],
                    2 => &["Avant", "Arrière"],
                    _ => &["Avant", "Arrière", "Gauche", "Droite"],
                };
                for (n, f) in names.iter().zip(&sh.faces) {
                    ui.label(format!("{n} : {}", fmt::fmt_pct(*f)));
                }
            });
        });
        widgets::ratio_gauge(ui, "Boucliers", sh.level, Tone::Fixed(theme::SHIELD));
    });
}

fn quantum_card(ui: &mut Ui, v: &VehicleState) {
    widgets::card(ui, "Voyage quantique", |ui| {
        let Some(q) = &v.quantum_travel else {
            widgets::placeholder(ui, "Pas de moteur quantique");
            return;
        };
        ui.horizontal(|ui| {
            widgets::pill(ui, fmt::label_quantum(q.state), fmt::quantum_color(q.state));
            if let Some(d) = &q.destination {
                ui.label(RichText::new("→").color(theme::MUTED));
                ui.label(RichText::new(data::location_name(d)).strong());
            }
        });
        widgets::ratio_gauge(ui, "Mise en route", q.spool_ratio, Tone::Fixed(theme::INFO));
        widgets::ratio_gauge(ui, "Calibration", q.calibration_ratio, Tone::Fixed(theme::ACCENT));
        widgets::kv_grid(ui, "qt_grid", |ui| {
            widgets::kv(
                ui,
                "Arrivée estimée",
                q.eta_seconds.map(|e| fmt::fmt_secs(e as f64)).unwrap_or_else(|| "—".into()),
            );
            widgets::kv(
                ui,
                "Distance restante",
                q.remaining_distance_m.map(fmt::fmt_distance).unwrap_or_else(|| "—".into()),
            );
        });
    });
}

fn ifcs_card(ui: &mut Ui, v: &VehicleState) {
    widgets::card(ui, "Réglages IFCS", |ui| {
        let Some(fs) = v.flight.as_ref().and_then(|f| f.settings.as_ref()) else {
            widgets::placeholder(ui, "Indisponible");
            return;
        };
        let avail: [(&str, Option<&Availability>); 12] = [
            ("IFCS (cœur)", fs.ifcs_core.as_ref()),
            ("Mode couplé", fs.ifcs_coupled.as_ref()),
            ("ESP", fs.ifcs_esp.as_ref()),
            ("Compensation gravité", fs.ifcs_gravity_compensation.as_ref()),
            ("G-Safe", fs.ifcs_g_safe.as_ref()),
            ("Régulateur (cruise)", fs.ifcs_cruise_mode.as_ref()),
            ("Limiteur de vitesse", fs.ifcs_speed_limiter.as_ref()),
            ("Assistance proximité", fs.ifcs_proximity_assist.as_ref()),
            ("Assistance proximité (atterrissage)", fs.ifcs_proximity_assist_landing.as_ref()),
            ("Assistance stabilité", fs.ifcs_stability.as_ref()),
            ("Compensation du vent", fs.ifcs_wind_compensation.as_ref()),
            ("Comportement commandé", fs.ifcs_command_behaviour.as_ref()),
        ];
        egui::Grid::new("ifcs_grid").num_columns(3).striped(true).spacing([16.0, 4.0]).show(ui, |ui| {
            ui.label(RichText::new("Système").color(theme::MUTED));
            ui.label(RichText::new("Disponible").color(theme::MUTED));
            ui.label(RichText::new("Actif").color(theme::MUTED));
            ui.end_row();
            for (name, a) in &avail {
                ui.label(*name);
                match a {
                    Some(a) => {
                        bool_cell(ui, a.enabled);
                        bool_cell(ui, a.active);
                    }
                    None => {
                        ui.weak("—");
                        ui.weak("—");
                    }
                }
                ui.end_row();
            }
        });
        ui.add_space(6.0);
        let flags = [
            ("Frein spatial active le boost", fs.ifcs_spacebreak_enables_boost),
            ("G-Safe désactivé par le boost", fs.ifcs_g_safe_disabled_by_boost),
            ("HUD avancé (SCM)", fs.advanced_hud_enabled_scm),
            ("HUD avancé (NAV)", fs.advanced_hud_enabled_nav),
            ("Étiquettes HUD avancées", fs.advanced_hud_labels),
            ("Prédiction de trajectoire", fs.course_prediction),
            ("Amplification de lumière", fs.flight_light_amplification),
        ];
        egui::Grid::new("ifcs_flags").num_columns(2).spacing([18.0, 4.0]).show(ui, |ui| {
            for (i, (n, on)) in flags.iter().enumerate() {
                widgets::led(ui, n, *on);
                if i % 2 == 1 {
                    ui.end_row();
                }
            }
        });
    });
}

fn bool_cell(ui: &mut Ui, b: bool) {
    let (t, c) = if b { ("Oui", theme::GOOD) } else { ("Non", theme::MUTED) };
    ui.label(RichText::new(t).color(c));
}

fn charts(ui: &mut Ui, s: &TelemetryState) {
    widgets::card(ui, "Historique", |ui| {
        ui.columns(2, |c| {
            widgets::history_plot(&mut c[0], "v_speed", "Vitesse", &s.speed, Color32::WHITE, "m/s");
            widgets::history_plot(&mut c[0], "v_g", "Facteur de charge", &s.g_force, theme::WARN, "G");
            widgets::history_plot(&mut c[0], "v_hull", "Coque", &s.hull, theme::GOOD, "");
            widgets::history_plot(&mut c[1], "v_alt", "Altitude", &s.altitude, theme::INFO, "m");
            widgets::history_plot(&mut c[1], "v_shields", "Boucliers", &s.shields, theme::SHIELD, "");
        });
    });
}
