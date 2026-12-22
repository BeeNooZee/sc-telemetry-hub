//! "Personnage": biomonitor — identity plate, vitals, cardio trace, environment,
//! location trace and tracked contract.

use sc_core::i18n::tr;
use sc_core::trf;
use egui::epaint::{Mesh, Vertex, WHITE_UV};
use egui::{Align, Align2, Color32, Layout, Margin, Pos2, Rect, RichText, Sense, Shape, Stroke, Ui, Vec2};
use sc_core::TelemetryState;
use sc_proto::{ActorFrame, ActorVitals, Gauge};

use crate::theme::{self, alpha};
use crate::widgets::{self, Tone};
use crate::{data, fmt};

pub fn show(ui: &mut Ui, s: &TelemetryState) {
    let Some(actor) = data::actor(s) else {
        if widgets::is_wide(ui) {
            offline_wide(ui, s);
            return;
        }
        widgets::panel_tinted(ui, tr("Biomoniteur hors ligne"), "BIO-00", theme::muted(), |ui| {
            widgets::placeholder(ui, tr("Aucun personnage (menu, chargement ou pas encore de données)."));
            let r = ecg(ui, 0.0, theme::primary_dim(), 150.0);
            let p = ui.painter();
            p.text(
                r.center() - Vec2::new(0.0, 42.0),
                Align2::CENTER_CENTER,
                tr("EN ATTENTE DE SIGNAL VITAL"),
                theme::font_display(20.0),
                alpha(theme::primary(), 0.8),
            );
            p.text(
                r.center() - Vec2::new(0.0, 12.0),
                Align2::CENTER_CENTER,
                tr("Le biomoniteur s'activera dès que votre personnage sera chargé en jeu"),
                theme::font_body(14.0),
                theme::muted(),
            );
        });
        ui.add_space(12.0);
        charts(ui, s);
        return;
    };

    if widgets::is_wide(ui) {
        show_wide(ui, s, actor);
        return;
    }

    identity_plate(ui, actor);
    ui.add_space(12.0);

    let avail = ui.available_width();
    let eq3 = fits(avail, 3, 330.0);
    widgets::responsive_columns(ui, 3, 330.0, |ui, i| match i {
        0 => widgets::panel(ui, tr("Signes vitaux"), "BIO-01", |ui| {
            eq_body(ui, "ch_row_a", eq3, |ui| vitals_panel(ui, actor.vitals.as_ref(), 170.0))
        }),
        1 => widgets::panel_tinted(ui, "Cardio", "BIO-02", theme::bad(), |ui| {
            eq_body(ui, "ch_row_a", eq3, |ui| cardio_panel(ui, actor.vitals.as_ref(), s))
        }),
        _ => widgets::panel(ui, tr("Environnement"), "ENV-01", |ui| eq_body(ui, "ch_row_a", eq3, |ui| env_panel(ui, actor))),
    });

    let eq2 = fits(avail, 2, 400.0);
    widgets::responsive_columns(ui, 2, 400.0, |ui, i| match i {
        0 => widgets::panel(ui, tr("Localisation"), "NAV-01", |ui| eq_body(ui, "ch_row_b", eq2, |ui| location_panel(ui, s))),
        _ => widgets::panel_tinted(ui, tr("Contrat suivi"), "CTR-01", theme::accent(), |ui| {
            eq_body(ui, "ch_row_b", eq2, |ui| contract_panel(ui, s))
        }),
    });

    charts(ui, s);
}

// ============================================================ Xeneon Edge (wide) layout

/// Usable bottom of the page in the ultra-wide layout (no vertical scrolling past it).
fn page_bottom(ui: &Ui) -> f32 {
    let top = ui.cursor().top();
    top + widgets::page_height(ui).min(ui.clip_rect().bottom() - top) - 4.0
}

/// Ultra-wide layout (2560x720): identity + vitals + cardio + environment on a first row,
/// location + contract + history charts on a second row that fills the page.
fn show_wide(ui: &mut Ui, s: &TelemetryState, actor: &ActorFrame) {
    let bottom = page_bottom(ui);
    let top = ui.cursor().top();
    let row_a = Fill::Row("chw_a", top);
    wide_row(ui, &[0.9, 1.0, 1.15, 1.0], |ui, i| match i {
        0 => identity_wide(ui, actor, row_a),
        1 => widgets::panel(ui, tr("Signes vitaux"), "BIO-01", |ui| fill_body(ui, row_a, |ui| vitals_panel(ui, actor.vitals.as_ref(), 140.0))),
        2 => widgets::panel_tinted(ui, "Cardio", "BIO-02", theme::bad(), |ui| {
            fill_body(ui, row_a, |ui| cardio_panel(ui, actor.vitals.as_ref(), s))
        }),
        _ => widgets::panel(ui, tr("Environnement"), "ENV-01", |ui| fill_body(ui, row_a, |ui| env_panel(ui, actor))),
    });
    ui.add_space(12.0 - ui.spacing().item_spacing.y);
    let row_b = Fill::To(bottom);
    wide_row(ui, &[1.0, 1.1, 2.35], |ui, i| match i {
        0 => widgets::panel(ui, tr("Localisation"), "NAV-01", |ui| fill_body(ui, row_b, |ui| location_panel(ui, s))),
        1 => widgets::panel_tinted(ui, tr("Contrat suivi"), "CTR-01", theme::accent(), |ui| {
            fill_body(ui, row_b, |ui| contract_panel(ui, s))
        }),
        _ => charts_wide(ui, s, bottom, 4),
    });
}

/// Biomonitor offline: banner and flat trace on the left, history charts on the right.
fn offline_wide(ui: &mut Ui, s: &TelemetryState) {
    let bottom = page_bottom(ui);
    wide_row(ui, &[1.0, 1.6], |ui, i| match i {
        0 => {
            widgets::panel_tinted(ui, tr("Biomoniteur hors ligne"), "BIO-00", theme::muted(), |ui| {
                fill_body(ui, Fill::To(bottom), |ui| {
                    widgets::placeholder(ui, tr("Aucun personnage (menu, chargement ou pas encore de données)."));
                    let h = (bottom - ui.cursor().top() - 24.0).clamp(150.0, 420.0);
                    let r = ecg(ui, 0.0, theme::primary_dim(), h);
                    let p = ui.painter();
                    p.text(r.center() - Vec2::new(0.0, 42.0), Align2::CENTER_CENTER, tr("EN ATTENTE DE SIGNAL VITAL"), theme::font_display(20.0), alpha(theme::primary(), 0.8));
                    p.text(
                        r.center() - Vec2::new(0.0, 12.0),
                        Align2::CENTER_CENTER,
                        tr("Le biomoniteur s'activera dès que votre personnage sera chargé en jeu"),
                        theme::font_body(14.0),
                        theme::muted(),
                    );
                });
            });
        }
        _ => charts_wide(ui, s, bottom, 2),
    });
}

/// History charts in `per_row` columns, plot heights sized so the panel ends at `bottom`.
fn charts_wide(ui: &mut Ui, s: &TelemetryState, bottom: f32, per_row: usize) {
    let rows = 4usize.div_ceil(per_row) as f32;
    widgets::panel(ui, tr("Historique biométrique"), "BIO-LOG", |ui| {
        let top = ui.cursor().top();
        ui.set_min_height(bottom - 12.0 - top);
        // responsive_columns adds 12 px after every row (the last one included).
        let row_h = (bottom - 12.0 - top) / rows - 12.0;
        let min_col = ((ui.available_width() + 12.0) / per_row as f32 - 13.0).max(1.0);
        widgets::responsive_columns(ui, 4, min_col, |ui, i| {
            let until = top + (i / per_row) as f32 * (row_h + 12.0) + row_h;
            match i {
                0 => compact_plot(ui, "ch_health", tr("Santé"), &s.health, theme::good(), "", until),
                1 => compact_plot(ui, "ch_o2", tr("Oxygène"), &s.oxygen, theme::shield(), "", until),
                2 => compact_plot(ui, "ch_hr", tr("Rythme cardiaque"), &s.heart_rate, theme::bad(), "bpm", until),
                _ => compact_plot(ui, "ch_temp", tr("Température corporelle"), &s.body_temp, theme::accent(), "°C", until),
            }
        });
    });
}

/// Identity plate compacted into a column (emblem + name, badges, then status blocks).
fn identity_wide(ui: &mut Ui, actor: &ActorFrame, fill: Fill) {
    let st = actor.state.as_ref();
    let name = st.map(|s| s.player_name.as_str()).filter(|n| !n.is_empty()).unwrap_or("—");
    let health = actor.vitals.as_ref().and_then(|v| v.health.as_ref()).map(gauge_ratio);
    let (status, status_c) = match health {
        None => (tr("Inconnu"), theme::muted()),
        Some(h) if h <= 0.0 => (tr("Signes vitaux nuls"), theme::bad()),
        Some(h) if h < 0.25 => (tr("Critique"), theme::bad()),
        Some(h) if h < 0.6 => (tr("Blessé"), theme::warn()),
        Some(_) => (tr("Opérationnel"), theme::good()),
    };
    let accent = if status_c == theme::bad() { theme::bad() } else { theme::accent() };
    plate(ui, accent, |ui| {
        fill_body(ui, fill, |ui| {
            ui.horizontal(|ui| {
                emblem(ui, name, accent, 64.0);
                ui.add_space(10.0);
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 4.0;
                    ui.label(RichText::new(tr("IDENTIFICATION · CITOYEN UEE")).font(theme::font_bold(12.0)).color(theme::muted()).extra_letter_spacing(1.5));
                    ui.label(RichText::new(name.to_uppercase()).font(theme::font_display(24.0)).color(theme::text_bright()).extra_letter_spacing(2.0));
                });
            });
            ui.add_space(6.0);
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = Vec2::new(6.0, 6.0);
                match st {
                    None => widgets::badge(ui, tr("État en attente"), theme::muted()),
                    Some(st) => {
                        widgets::pill(ui, fmt::label_locomotion(st.locomotion), theme::primary());
                        let role = fmt::label_crew_role(st.crew_role);
                        if role != "—" {
                            widgets::badge(ui, &trf!("Rôle · {role}", "Role · {role}"), theme::shield());
                        }
                        if !st.seat_name.is_empty() {
                            widgets::badge(ui, &trf!("Siège · {}", "Seat · {}", st.seat_name), theme::primary());
                        }
                        if let Some(m) = st.operator_mode {
                            let c = if fmt::label_operator_mode(m) == "Combat" { theme::bad() } else { theme::violet() };
                            widgets::badge(ui, &format!("Mode · {}", fmt::label_operator_mode(m)), c);
                        }
                    }
                }
            });
            ui.add_space(8.0);
            hsep(ui);
            header_block(ui, tr("Statut"), |ui| {
                ui.horizontal(|ui| {
                    widgets::led_dot(ui, status_c, status_c != theme::good());
                    ui.label(RichText::new(status.to_uppercase()).font(theme::font_bold(18.0)).color(status_c).extra_letter_spacing(1.0));
                });
            });
            hsep(ui);
            header_block(ui, "CrimeStat", |ui| {
                let cs = st.map(|s| s.crime_stat).unwrap_or(0);
                ui.horizontal(|ui| {
                    crime_stars(ui, cs);
                    let c = if cs > 0 { theme::bad() } else { theme::good() };
                    ui.label(RichText::new(cs.to_string()).font(theme::font_mono(20.0)).color(c));
                });
            });
            hsep(ui);
            header_block(ui, tr("Solde"), |ui| {
                let v = st.map(|s| fmt::fmt_uec(s.uec_balance)).unwrap_or_else(|| "—".into());
                ui.label(RichText::new(v).font(theme::font_mono(24.0)).color(theme::accent()));
            });
        });
    });
}

fn hsep(ui: &mut Ui) {
    ui.add_space(2.0);
    let (line, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 1.0), Sense::hover());
    theme::horizontal_gradient(ui.painter(), line, theme::line_bright(), Color32::TRANSPARENT);
    ui.add_space(2.0);
}

/// How a wide-layout panel body is stretched.
#[derive(Clone, Copy)]
enum Fill {
    /// Match the tallest panel of the row `key` that starts at `top` (measured on the previous pass).
    Row(&'static str, f32),
    /// End the panel at this y coordinate.
    To(f32),
}

/// Panel / plate body stretched according to `fill` (both have a 12 px bottom margin).
fn fill_body(ui: &mut Ui, fill: Fill, body: impl FnOnce(&mut Ui)) {
    match fill {
        Fill::To(bottom) => {
            let h = bottom - 12.0 - ui.cursor().top();
            if h > 0.0 {
                ui.set_min_height(h);
            }
            body(ui);
        }
        Fill::Row(key, top) => {
            let id = egui::Id::unique(("chw_fill", key));
            let pass = ui.ctx().cumulative_pass_nr();
            let (p, cur, prev): (u64, f32, f32) = ui.data(|d| d.get_temp(id)).unwrap_or((pass, 0.0, 0.0));
            let (cur, prev) = if p != pass { (0.0, cur) } else { (cur, prev) };
            let h = top + prev - 12.0 - ui.cursor().top();
            if h > 0.0 {
                ui.set_min_height(h);
            }
            let natural = ui.scope(body).response.rect.bottom();
            let used = natural + 12.0 - top;
            ui.data_mut(|d| d.insert_temp(id, (pass, cur.max(used), prev)));
        }
    }
}

/// Side-by-side columns with relative widths.
fn wide_row(ui: &mut Ui, weights: &[f32], mut add: impl FnMut(&mut Ui, usize)) {
    let gap = 12.0;
    let avail = ui.available_width();
    let total: f32 = weights.iter().sum();
    let free = avail - gap * (weights.len() as f32 - 1.0);
    ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing.x = gap;
        for (i, w) in weights.iter().enumerate() {
            let cw = (free * w / total).floor();
            ui.allocate_ui_with_layout(Vec2::new(cw, 0.0), Layout::top_down(Align::Min), |ui| {
                ui.set_width(cw);
                add(ui, i);
            });
        }
    });
}

/// [`widgets::history_plot`] whose plot ends at the y coordinate `until` (wide layout).
fn compact_plot(ui: &mut Ui, id: &str, title: &str, h: &sc_core::History, color: Color32, unit: &'static str, until: f32) {
    ui.horizontal(|ui| {
        ui.label(RichText::new(title.to_uppercase()).font(theme::font_bold(12.5)).color(theme::muted()).extra_letter_spacing(0.8));
        if let Some(v) = h.last() {
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.label(RichText::new(format!("{v:.1} {unit}")).font(theme::font_mono(14.0)).color(color));
            });
        }
    });
    let points = h.as_vec();
    let height = (until - ui.cursor().top()).max(50.0);
    let bg = ui.painter().add(Shape::Noop);
    let resp = egui_plot::Plot::new(id)
        .height(height)
        .allow_zoom(false)
        .allow_drag(false)
        .allow_scroll(false)
        .allow_boxed_zoom(false)
        .allow_double_click_reset(false)
        .show_background(false)
        .show_x(false)
        .include_y(0.0)
        .set_margin_fraction(Vec2::new(0.0, 0.12))
        .x_axis_formatter(|m, _| fmt::fmt_secs(m.value))
        .y_axis_min_width(36.0)
        .cursor_color(alpha(theme::primary(), 0.5))
        .label_formatter(move |pos| {
            let p = match pos {
                egui_plot::HoverPosition::NearDataPoint { position, .. } => *position,
                egui_plot::HoverPosition::Elsewhere { position } => *position,
            };
            Some(format!("{:.1} {unit}\nt = {}", p.y, fmt::fmt_secs(p.x)))
        })
        .show(ui, |p| {
            if !points.is_empty() {
                p.line(egui_plot::Line::new(title.to_string(), egui_plot::PlotPoints::from(points)).color(color).width(1.8).fill(0.0).fill_alpha(0.12));
            }
        });
    let rect = resp.response.rect;
    ui.painter().set(
        bg,
        Shape::Vec(vec![
            Shape::rect_filled(rect, 0.0, theme::dark(2, 8, 14, 140)),
            Shape::rect_stroke(rect, 0.0, Stroke::new(1.0, alpha(theme::line(), 0.6)), egui::StrokeKind::Inside),
        ]),
    );
}

// ============================================================ identity

fn identity_plate(ui: &mut Ui, actor: &ActorFrame) {
    let st = actor.state.as_ref();
    let name = st.map(|s| s.player_name.as_str()).filter(|n| !n.is_empty()).unwrap_or("—");
    let health = actor.vitals.as_ref().and_then(|v| v.health.as_ref()).map(gauge_ratio);
    let (status, status_c) = match health {
        None => (tr("Inconnu"), theme::muted()),
        Some(h) if h <= 0.0 => (tr("Signes vitaux nuls"), theme::bad()),
        Some(h) if h < 0.25 => (tr("Critique"), theme::bad()),
        Some(h) if h < 0.6 => (tr("Blessé"), theme::warn()),
        Some(_) => (tr("Opérationnel"), theme::good()),
    };
    let accent = if status_c == theme::bad() { theme::bad() } else { theme::accent() };
    let wide = ui.available_width() >= 980.0;

    plate(ui, accent, |ui| {
        let left = |ui: &mut Ui| {
            ui.horizontal(|ui| {
                emblem(ui, name, accent, 64.0);
                ui.add_space(10.0);
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 4.0;
                    ui.label(
                        RichText::new(tr("IDENTIFICATION · CITOYEN UEE"))
                            .font(theme::font_bold(12.0))
                            .color(theme::muted())
                            .extra_letter_spacing(2.0),
                    );
                    ui.label(
                        RichText::new(name.to_uppercase())
                            .font(theme::font_display(26.0))
                            .color(theme::text_bright())
                            .extra_letter_spacing(2.0),
                    );
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing.x = 6.0;
                        match st {
                            None => widgets::badge(ui, tr("État en attente"), theme::muted()),
                            Some(st) => {
                                widgets::pill(ui, fmt::label_locomotion(st.locomotion), theme::primary());
                                let role = fmt::label_crew_role(st.crew_role);
                                if role != "—" {
                                    widgets::badge(ui, &trf!("Rôle · {role}", "Role · {role}"), theme::shield());
                                }
                                if !st.seat_name.is_empty() {
                                    widgets::badge(ui, &trf!("Siège · {}", "Seat · {}", st.seat_name), theme::primary());
                                }
                                if let Some(m) = st.operator_mode {
                                    let c = if fmt::label_operator_mode(m) == "Combat" { theme::bad() } else { theme::violet() };
                                    widgets::badge(ui, &format!("Mode · {}", fmt::label_operator_mode(m)), c);
                                }
                            }
                        }
                    });
                });
            });
        };
        let right = |ui: &mut Ui| {
            // Added right-to-left in wide mode, so the visual order is reversed.
            let blocks: [&dyn Fn(&mut Ui); 3] = [
                &|ui: &mut Ui| {
                    header_block(ui, tr("Solde"), |ui| {
                        let v = st.map(|s| fmt::fmt_uec(s.uec_balance)).unwrap_or_else(|| "—".into());
                        ui.label(RichText::new(v).font(theme::font_mono(24.0)).color(theme::accent()));
                    })
                },
                &|ui: &mut Ui| {
                    header_block(ui, "CrimeStat", |ui| {
                        let cs = st.map(|s| s.crime_stat).unwrap_or(0);
                        ui.horizontal(|ui| {
                            crime_stars(ui, cs);
                            let c = if cs > 0 { theme::bad() } else { theme::good() };
                            ui.label(RichText::new(cs.to_string()).font(theme::font_mono(20.0)).color(c));
                        });
                    })
                },
                &|ui: &mut Ui| {
                    header_block(ui, tr("Statut"), |ui| {
                        ui.horizontal(|ui| {
                            let rtl = ui.layout().prefer_right_to_left();
                            let text = RichText::new(status.to_uppercase())
                                .font(theme::font_bold(18.0))
                                .color(status_c)
                                .extra_letter_spacing(1.0);
                            if rtl {
                                ui.label(text);
                                widgets::led_dot(ui, status_c, status_c != theme::good());
                            } else {
                                widgets::led_dot(ui, status_c, status_c != theme::good());
                                ui.label(text);
                            }
                        });
                    })
                },
            ];
            if wide {
                for (i, b) in blocks.iter().enumerate() {
                    if i > 0 {
                        vsep(ui, 44.0);
                    }
                    b(ui);
                }
            } else {
                for (i, b) in blocks.iter().rev().enumerate() {
                    if i > 0 {
                        vsep(ui, 44.0);
                    }
                    b(ui);
                }
            }
        };
        if wide {
            ui.horizontal(|ui| {
                left(ui);
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = 16.0;
                    right(ui);
                });
            });
        } else {
            left(ui);
            ui.add_space(8.0);
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing.x = 16.0;
                right(ui);
            });
        }
    });
}

fn header_block(ui: &mut Ui, label: &str, body: impl FnOnce(&mut Ui)) {
    // Right-aligned when the parent lays out right-to-left (wide header), else left-aligned.
    let align = if ui.layout().prefer_right_to_left() { Align::Max } else { Align::Min };
    ui.with_layout(Layout::top_down(align), |ui| {
        ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Extend);
        ui.spacing_mut().item_spacing.y = 2.0;
        ui.label(
            RichText::new(label.to_uppercase())
                .font(theme::font_bold(12.0))
                .color(theme::muted())
                .extra_letter_spacing(1.5),
        );
        body(ui);
    });
}

fn vsep(ui: &mut Ui, h: f32) {
    let (r, _) = ui.allocate_exact_size(Vec2::new(1.0, h), Sense::hover());
    ui.painter().line_segment([r.center_top(), r.center_bottom()], Stroke::new(1.0, theme::line_bright()));
}

/// Hexagonal badge with the player's initial and a slowly rotating dashed ring.
fn emblem(ui: &mut Ui, name: &str, color: Color32, size: f32) {
    let (rect, _) = ui.allocate_exact_size(Vec2::splat(size), Sense::hover());
    let p = ui.painter();
    let c = rect.center();
    let t = ui.input(|i| i.time) as f32;
    ui.ctx().request_repaint_after(std::time::Duration::from_millis(50));
    let hex = |r: f32| -> Vec<Pos2> {
        (0..6)
            .map(|i| {
                let a = (60.0 * i as f32 - 90.0).to_radians();
                c + Vec2::new(a.cos(), a.sin()) * r
            })
            .collect()
    };
    let r = size * 0.42;
    p.add(Shape::convex_polygon(hex(r), alpha(color, 0.10), Stroke::new(1.5, color)));
    p.add(Shape::closed_line(hex(r - 5.0), Stroke::new(1.0, alpha(color, 0.35))));
    // Rotating ticks.
    for i in 0..24 {
        if i % 3 == 0 {
            continue;
        }
        let a = (i as f32 * 15.0 + t * 20.0).to_radians();
        let d = Vec2::new(a.cos(), a.sin());
        p.line_segment([c + d * (size * 0.49), c + d * (size * 0.46)], Stroke::new(1.2, alpha(theme::primary(), 0.6)));
    }
    let initial: String = name.chars().next().filter(|c| c.is_alphanumeric()).unwrap_or('?').to_uppercase().collect();
    p.text(c, Align2::CENTER_CENTER, initial, theme::font_display(size * 0.38), theme::text_bright());
}

/// Five CrimeStat stars, `n` of them lit red and pulsing.
fn crime_stars(ui: &mut Ui, n: u32) {
    let size = 18.0;
    let (rect, _) = ui.allocate_exact_size(Vec2::new(5.0 * (size + 4.0), size), Sense::hover());
    let p = ui.painter();
    let t = ui.input(|i| i.time);
    if n > 0 {
        ui.ctx().request_repaint_after(std::time::Duration::from_millis(50));
    }
    let glow = 0.55 + 0.45 * theme::pulse(t, 1.4);
    for i in 0..5u32 {
        let c = Pos2::new(rect.left() + size / 2.0 + i as f32 * (size + 4.0), rect.center().y);
        let ro = size * 0.5;
        let ri = ro * 0.45;
        let pt = |k: usize| -> Pos2 {
            let a = (-90.0 + 36.0 * k as f32).to_radians();
            let r = if k.is_multiple_of(2) { ro } else { ri };
            c + Vec2::new(a.cos(), a.sin()) * r
        };
        let outline: Vec<Pos2> = (0..10).map(pt).collect();
        if i < n {
            p.circle_filled(c, ro + 3.0, alpha(theme::bad(), 0.18 * glow));
            let fill = alpha(theme::bad(), glow);
            let inner: Vec<Pos2> = (0..5).map(|k| pt(2 * k + 1)).collect();
            p.add(Shape::convex_polygon(inner, fill, Stroke::NONE));
            for k in 0..5 {
                p.add(Shape::convex_polygon(vec![pt((2 * k + 9) % 10), pt(2 * k), pt(2 * k + 1)], fill, Stroke::NONE));
            }
            p.add(Shape::closed_line(outline, Stroke::new(1.0, theme::bad())));
        } else {
            p.add(Shape::closed_line(outline, Stroke::new(1.0, theme::line_bright())));
        }
    }
}

// ============================================================ vitals

fn vitals_panel(ui: &mut Ui, v: Option<&ActorVitals>, max_arc: f32) {
    let Some(v) = v else {
        widgets::placeholder(ui, tr("En attente de données…"));
        return;
    };
    let w = ui.available_width();
    let size = ((w - 16.0) / 2.0).min(max_arc);
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 16.0;
        ui.add_space(((w - 2.0 * size - 16.0) / 2.0).max(0.0));
        let h = v.health.as_ref().map(gauge_ratio).unwrap_or(0.0);
        arc_mono(ui, h, &pct_num(v.health.as_ref()), "%", tr("Santé"), theme::ratio_color(h), size);
        let o = v.oxygen.as_ref().map(gauge_ratio).unwrap_or(0.0);
        let oc = if o < 0.25 { theme::bad() } else if o < 0.5 { theme::warn() } else { theme::shield() };
        arc_mono(ui, o, &pct_num(v.oxygen.as_ref()), "%", tr("Oxygène"), oc, size);
    });
    ui.add_space(6.0);
    pct_gauge(ui, tr("Faim · satiété"), v.hunger.as_ref());
    pct_gauge(ui, tr("Soif · hydratation"), v.thirst.as_ref());
    temp_bar(ui, v.body_temperature.as_ref());
}

fn gauge_ratio(g: &Gauge) -> f32 {
    if g.max > 0.0 && g.current.is_finite() {
        (g.current / g.max).clamp(0.0, 1.0)
    } else {
        0.0
    }
}

fn pct_num(g: Option<&Gauge>) -> String {
    g.map(|g| format!("{:.0}", gauge_ratio(g) * 100.0)).unwrap_or_else(|| "—".into())
}

fn pct_gauge(ui: &mut Ui, label: &str, g: Option<&Gauge>) {
    match g {
        Some(g) => widgets::gauge(
            ui,
            label,
            g.current,
            g.max,
            &format!("{:.0} / {:.0}", g.current, g.max),
            Tone::HighGood,
        ),
        None => widgets::proto_gauge(ui, label, None, "", Tone::HighGood),
    }
}

/// Arc gauge with the value in monospace (Orbitron zeros look like "Ø").
fn arc_mono(ui: &mut Ui, ratio: f32, value: &str, unit: &str, caption: &str, color: Color32, size: f32) {
    let resp = widgets::arc_gauge(ui, ratio, "", caption, color, size);
    let c = Pos2::new(resp.rect.center().x, resp.rect.top() + size * 0.5);
    let p = ui.painter();
    p.text(c - Vec2::new(0.0, size * 0.03), Align2::CENTER_CENTER, value, theme::font_mono(size * 0.22), theme::text_bright());
    p.text(c + Vec2::new(0.0, size * 0.12), Align2::CENTER_CENTER, unit, theme::font_mono(size * 0.085), color);
}

/// Body temperature bar on a 30 °C → max scale with the nominal zone bracketed.
fn temp_bar(ui: &mut Ui, t: Option<&Gauge>) {
    let Some(t) = t else {
        widgets::proto_gauge(ui, tr("Température corporelle"), None, "", Tone::HighGood);
        return;
    };
    let lo = 30.0_f32;
    let hi = t.max.max(lo + 1.0);
    let (safe_lo, safe_hi) = (35.0_f32, 38.5_f32);
    let out = t.current > safe_hi || t.current < safe_lo;
    let color = if out { theme::bad() } else { theme::primary() };
    ui.horizontal(|ui| {
        ui.label(
            RichText::new(tr("TEMPÉRATURE CORPORELLE"))
                .font(theme::font_bold(12.5))
                .color(theme::muted())
                .extra_letter_spacing(0.8),
        );
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.label(RichText::new(format!("{:.1} °C", t.current)).font(theme::font_mono(14.0)).color(color));
        });
    });
    ui.add_space(5.0);
    let r = ((t.current - lo) / (hi - lo)).clamp(0.0, 1.0);
    let bar = widgets::seg_bar(ui, r, color, 9.0, 24).rect;
    let p = ui.painter();
    let x = |v: f32| bar.left() + bar.width() * ((v - lo) / (hi - lo)).clamp(0.0, 1.0);
    let (x0, x1) = (x(safe_lo), x(safe_hi));
    let z = alpha(theme::good(), 0.8);
    let y = bar.top() - 3.0;
    p.add(Shape::line(vec![Pos2::new(x0, y + 2.5), Pos2::new(x0, y), Pos2::new(x1, y), Pos2::new(x1, y + 2.5)], Stroke::new(1.0, z)));
    let yb = bar.bottom() + 3.0;
    p.add(Shape::line(vec![Pos2::new(x0, yb - 2.5), Pos2::new(x0, yb), Pos2::new(x1, yb), Pos2::new(x1, yb - 2.5)], Stroke::new(1.0, z)));
    // Current value needle.
    let xc = x(t.current);
    p.add(Shape::convex_polygon(
        vec![Pos2::new(xc - 4.0, bar.bottom() + 9.0), Pos2::new(xc + 4.0, bar.bottom() + 9.0), Pos2::new(xc, bar.bottom() + 4.0)],
        theme::text_bright(),
        Stroke::NONE,
    ));
    let (sr, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 16.0), Sense::hover());
    let f = theme::font_mono(11.0);
    let p = ui.painter();
    p.text(Pos2::new(sr.left(), sr.center().y + 2.0), Align2::LEFT_CENTER, format!("{lo:.0}°"), f.clone(), theme::muted());
    p.text(Pos2::new(sr.right(), sr.center().y + 2.0), Align2::RIGHT_CENTER, format!("max {hi:.0}°"), f.clone(), theme::muted());
    p.text(Pos2::new((x0 + x1) / 2.0, sr.center().y + 2.0), Align2::CENTER_CENTER, tr("ZONE NOMINALE"), f, z);
}

// ============================================================ cardio

fn cardio_panel(ui: &mut Ui, v: Option<&ActorVitals>, s: &TelemetryState) {
    let Some(v) = v else {
        widgets::placeholder(ui, tr("En attente de données…"));
        return;
    };
    let bpm = v.heart_rate;
    let c = if bpm <= 0.0 || !(40.0..=180.0).contains(&bpm) {
        theme::bad()
    } else if bpm > 120.0 || bpm < 50.0 {
        theme::warn()
    } else {
        theme::good()
    };
    ui.horizontal(|ui| {
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            ui.horizontal(|ui| {
                widgets::led_dot(ui, theme::bad(), bpm > 0.0);
                ui.label(
                    RichText::new(tr("RYTHME CARDIAQUE"))
                        .font(theme::font_bold(12.5))
                        .color(theme::muted())
                        .extra_letter_spacing(1.2),
                );
            });
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                ui.label(RichText::new(format!("{bpm:.0}")).font(theme::font_mono(44.0)).color(c));
                ui.label(RichText::new("BPM").font(theme::font_bold(16.0)).color(theme::muted()));
            });
        });
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            let (txt, col) = if bpm <= 0.0 {
                (tr("Asystolie"), theme::bad())
            } else if bpm > 140.0 {
                (tr("Tachycardie"), theme::warn())
            } else if bpm > 100.0 {
                (tr("Effort"), theme::accent())
            } else if bpm < 50.0 {
                (tr("Bradycardie"), theme::warn())
            } else {
                (tr("Repos"), theme::good())
            };
            widgets::badge(ui, txt, col);
        });
    });
    ui.add_space(4.0);
    ecg(ui, bpm, c, 100.0);
    ui.add_space(10.0);

    let (il, ic) = fmt::label_intoxication(v.intoxication_level);
    let pts: Vec<f64> = s.heart_rate.as_vec().iter().map(|p| p[1]).filter(|v| *v > 0.0).collect();
    let mn = pts.iter().copied().fold(f64::INFINITY, f64::min);
    let mx = pts.iter().copied().fold(0.0, f64::max);
    let bpm_txt = |v: f64| if v.is_finite() && v > 0.0 { format!("{v:.0}") } else { "—".into() };
    ui.columns(3, |cols| {
        tile(&mut cols[0], "BPM min", RichText::new(bpm_txt(mn)).font(theme::font_mono(18.0)).color(theme::shield()), theme::shield());
        tile(&mut cols[1], "BPM max", RichText::new(bpm_txt(mx)).font(theme::font_mono(18.0)).color(theme::bad()), theme::bad());
        tile(&mut cols[2], "Intoxication", RichText::new(il).font(theme::font_bold(15.0)).color(ic), ic);
    });
}

/// Classic PQRST waveform value at `tau` seconds after the beat start.
fn ecg_wave(tau: f32, period: f32) -> f32 {
    let g = |m: f32, s: f32| (-((tau - m) / s).powi(2) * 0.5).exp();
    let k = (period / 0.8).clamp(0.45, 1.0);
    0.12 * g(0.08 * k, 0.022 * k) - 0.12 * g(0.165 * k, 0.008) + 1.0 * g(0.19 * k, 0.011) - 0.28 * g(0.215 * k, 0.010)
        + 0.26 * g(0.40 * k, 0.045 * k)
}

/// Sweeping monitor trace (cursor runs left → right, erasing ahead of itself).
fn ecg(ui: &mut Ui, bpm: f32, color: Color32, height: f32) -> Rect {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), height), Sense::hover());
    let p = ui.painter_at(rect);
    let now = ui.input(|i| i.time) as f32;
    ui.ctx().request_repaint_after(std::time::Duration::from_millis(33));

    p.rect_filled(rect, 0.0, theme::dark(2, 8, 14, 150));
    // Monitor grid.
    let step = 12.0;
    let mut x = rect.left();
    let mut i = 0;
    while x <= rect.right() {
        let a = if i % 5 == 0 { 0.30 } else { 0.10 };
        p.line_segment([Pos2::new(x, rect.top()), Pos2::new(x, rect.bottom())], Stroke::new(1.0, alpha(theme::line(), a * 2.0)));
        x += step;
        i += 1;
    }
    let mut y = rect.top();
    i = 0;
    while y <= rect.bottom() {
        let a = if i % 5 == 0 { 0.30 } else { 0.10 };
        p.line_segment([Pos2::new(rect.left(), y), Pos2::new(rect.right(), y)], Stroke::new(1.0, alpha(theme::line(), a * 2.0)));
        y += step;
        i += 1;
    }
    p.rect_stroke(rect, 0.0, Stroke::new(1.0, alpha(theme::line(), 0.8)), egui::StrokeKind::Inside);

    let window = 3.0_f32;
    let cursor = (now % window) / window;
    let base_y = rect.center().y + height * 0.18;
    let amp = height * 0.62;
    let period = if bpm > 1.0 { 60.0 / bpm } else { f32::INFINITY };
    let n = (rect.width() / 1.5).max(2.0) as usize;
    let gap = 0.06;
    let mut seg: Vec<Pos2> = Vec::new();
    let mut seg_age = 0.0;
    let mut lines: Vec<(Vec<Pos2>, f32)> = Vec::new();
    for k in 0..=n {
        let fx = k as f32 / n as f32;
        // Age in fraction of the window since this column was drawn.
        let age = if fx <= cursor { cursor - fx } else { cursor - fx + 1.0 };
        if age > 1.0 - gap {
            if seg.len() > 1 {
                lines.push((seg.clone(), seg_age));
            }
            seg.clear();
            continue;
        }
        let t = now - age * window;
        let v = if period.is_finite() { ecg_wave(t.rem_euclid(period), period) } else { 0.0 };
        let pt = Pos2::new(rect.left() + fx * rect.width(), base_y - v * amp);
        // Split into chunks so older parts can fade.
        if seg.len() >= 12 {
            let last = *seg.last().unwrap_or(&pt);
            lines.push((std::mem::take(&mut seg), seg_age));
            seg.push(last);
        }
        if seg.is_empty() || seg.len() == 1 {
            seg_age = age;
        }
        seg.push(pt);
    }
    if seg.len() > 1 {
        lines.push((seg.clone(), seg_age));
    }
    for (pts, age) in lines {
        let a = 1.0 - 0.8 * age;
        p.add(Shape::line(pts.clone(), Stroke::new(5.0, alpha(color, 0.12 * a))));
        p.add(Shape::line(pts, Stroke::new(1.6, alpha(color, a))));
    }
    // Cursor dot.
    let tc = now;
    let v = if period.is_finite() { ecg_wave(tc.rem_euclid(period), period) } else { 0.0 };
    let head = Pos2::new(rect.left() + cursor * rect.width(), base_y - v * amp);
    p.circle_filled(head, 6.0, alpha(color, 0.25));
    p.circle_filled(head, 2.5, theme::text_bright());
    p.text(rect.left_top() + Vec2::new(6.0, 4.0), Align2::LEFT_TOP, tr("ECG · DÉRIVATION II"), theme::font_mono(10.5), alpha(theme::muted(), 0.9));
    rect
}

/// Small chamfered readout tile.
fn tile(ui: &mut Ui, label: &str, value: RichText, accent: Color32) {
    let bg = ui.painter().add(Shape::Noop);
    let inner = egui::Frame::new().inner_margin(Margin { left: 10, right: 8, top: 6, bottom: 7 }).show(ui, |ui| {
        ui.set_min_width(ui.available_width());
        ui.spacing_mut().item_spacing.y = 2.0;
        ui.label(
            RichText::new(label.to_uppercase())
                .font(theme::font_bold(11.5))
                .color(theme::muted())
                .extra_letter_spacing(1.0),
        );
        ui.label(value);
    });
    let r = inner.response.rect;
    let pts = widgets::chamfer(r, 7.0);
    ui.painter().set(
        bg,
        Shape::Vec(vec![
            Shape::convex_polygon(pts.clone(), alpha(accent, 0.05), Stroke::NONE),
            Shape::closed_line(pts, Stroke::new(1.0, theme::line())),
            Shape::line_segment(
                [r.left_top() + Vec2::new(0.0, 7.0), r.left_bottom()],
                Stroke::new(2.0, alpha(accent, 0.8)),
            ),
        ]),
    );
}

// ============================================================ environment

fn env_panel(ui: &mut Ui, actor: &ActorFrame) {
    let Some(e) = &actor.environment else {
        widgets::placeholder(ui, tr("En attente de données…"));
        return;
    };
    // External temperature.
    let t = e.external_temperature;
    let (tl, tc) = if t < -60.0 {
        (tr("Froid extrême"), theme::shield())
    } else if t < 0.0 {
        (tr("Froid"), theme::primary())
    } else if t > 60.0 {
        (tr("Chaleur extrême"), theme::bad())
    } else if t > 38.0 {
        (tr("Chaud"), theme::warn())
    } else {
        (tr("Tempéré"), theme::good())
    };
    env_row(ui, tr("Température extérieure"), &format!("{t:.1}"), "°C", tl, tc, ((t + 150.0) / 300.0).clamp(0.0, 1.0));
    ui.add_space(6.0);

    // Radiation on a log scale (0.01 → 3+).
    let r = e.ambient_radiation_rate.max(0.0);
    let (rl, rc) = if r < 0.1 {
        (tr("Faible"), theme::good())
    } else if r < 0.5 {
        (tr("Modérée"), theme::warn())
    } else if r < 1.0 {
        (tr("Élevée"), theme::accent())
    } else {
        (tr("Critique"), theme::bad())
    };
    let rr = if r > 0.0 { ((r.log10() + 2.0) / 2.5).clamp(0.0, 1.0) } else { 0.0 };
    env_row(ui, tr("Radiation ambiante"), &format!("{r:.3}"), "", rl, rc, rr);
    ui.add_space(8.0);

    // Atmosphere.
    ui.horizontal(|ui| {
        ui.label(
            RichText::new(tr("ATMOSPHÈRE"))
                .font(theme::font_bold(12.5))
                .color(theme::muted())
                .extra_letter_spacing(0.8),
        );
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if e.breathable_atmosphere {
                widgets::pill(ui, tr("Respirable"), theme::good());
            } else {
                let tm = ui.input(|i| i.time);
                ui.ctx().request_repaint_after(std::time::Duration::from_millis(50));
                widgets::pill(ui, tr("Non respirable"), alpha(theme::bad(), 0.6 + 0.4 * theme::pulse(tm, 1.2)));
            }
        });
    });
    if !e.breathable_atmosphere {
        ui.label(RichText::new(tr("Casque et réserve d'oxygène requis")).italics().color(theme::muted()));
    }
    let Some(v) = &actor.vitals else { return };
    ui.add_space(8.0);
    let (gl, gc) = if v.gravity < 0.05 {
        (tr("Apesanteur"), theme::violet())
    } else if v.gravity > 1.8 {
        (tr("Forte"), theme::warn())
    } else {
        (tr("Nominale"), theme::text_bright())
    };
    let (pl, pc) = if v.pressure < 0.3 {
        (tr("Vide"), theme::bad())
    } else if v.pressure < 0.7 {
        (tr("Basse"), theme::warn())
    } else {
        (tr("Nominale"), theme::text_bright())
    };
    ui.columns(2, |cols| {
        tile(
            &mut cols[0],
            &trf!("Gravité · {gl}", "Gravity · {gl}"),
            RichText::new(format!("{:.2} G", v.gravity)).font(theme::font_mono(18.0)).color(gc),
            gc,
        );
        tile(
            &mut cols[1],
            &trf!("Pression · {pl}", "Pressure · {pl}"),
            RichText::new(format!("{:.2} atm", v.pressure)).font(theme::font_mono(18.0)).color(pc),
            pc,
        );
    });
}

fn env_row(ui: &mut Ui, label: &str, value: &str, unit: &str, level: &str, color: Color32, ratio: f32) {
    ui.horizontal(|ui| {
        ui.label(
            RichText::new(label.to_uppercase())
                .font(theme::font_bold(12.5))
                .color(theme::muted())
                .extra_letter_spacing(0.8),
        );
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            widgets::badge(ui, level, color);
        });
    });
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 4.0;
        ui.label(RichText::new(value).font(theme::font_mono(26.0)).color(color));
        if !unit.is_empty() {
            ui.label(RichText::new(unit).font(theme::font_mono(13.0)).color(theme::muted()));
        }
    });
    widgets::seg_bar(ui, ratio, color, 6.0, 30);
}

// ============================================================ location

fn location_panel(ui: &mut Ui, s: &TelemetryState) {
    let Some(loc) = data::location(s) else {
        widgets::placeholder(ui, tr("Position inconnue"));
        return;
    };
    if loc.hierarchy.is_empty() {
        widgets::placeholder(ui, tr("Position inconnue"));
    }
    let n = loc.hierarchy.len();
    let row_h = 28.0;
    for (i, l) in loc.hierarchy.iter().enumerate() {
        let last = i + 1 == n;
        let (rect, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), row_h), Sense::hover());
        resp.on_hover_text(&l.id);
        let p = ui.painter();
        let indent = (i as f32 * 18.0).min(rect.width() * 0.3);
        let node = Pos2::new(rect.left() + 10.0 + indent, rect.center().y);
        // Connector from the previous node.
        if i > 0 {
            let prev = Pos2::new(node.x - 18.0, rect.top() - row_h / 2.0 + 6.0);
            p.add(Shape::line(
                vec![prev, Pos2::new(prev.x, node.y), Pos2::new(node.x - 6.0, node.y)],
                Stroke::new(1.2, alpha(theme::primary(), 0.5)),
            ));
        }
        let color = if last { theme::accent() } else { theme::primary() };
        let d = if last { 6.0 } else { 4.5 };
        let diamond = vec![node + Vec2::new(0.0, -d), node + Vec2::new(d, 0.0), node + Vec2::new(0.0, d), node + Vec2::new(-d, 0.0)];
        if last {
            p.circle_filled(node, 11.0, alpha(color, 0.15));
            p.add(Shape::convex_polygon(diamond, color, Stroke::NONE));
        } else {
            p.add(Shape::convex_polygon(diamond, theme::bg_deep(), Stroke::new(1.3, color)));
        }
        let font = if last { theme::font_bold(18.0) } else { theme::font_bold(15.0) };
        let tc = if last { theme::text_bright() } else { theme::text() };
        let g = p.layout_no_wrap(data::location_name(l).to_uppercase(), font, tc);
        let tw = g.size().x;
        p.galley(Pos2::new(node.x + 14.0, rect.center().y - g.size().y / 2.0), g, tc);
        if last {
            let x = node.x + 14.0 + tw + 10.0;
            if x + 110.0 < rect.right() {
                p.text(Pos2::new(x, rect.center().y), Align2::LEFT_CENTER, tr("« POSITION ACTUELLE"), theme::font_mono(11.0), alpha(theme::accent(), 0.8));
            }
        }
        if i == 0 {
            p.text(rect.right_center(), Align2::RIGHT_CENTER, tr("SYSTÈME"), theme::font_mono(10.5), theme::muted());
        }
    }
    ui.add_space(8.0);
    let (line, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 1.0), Sense::hover());
    theme::horizontal_gradient(ui.painter(), line, theme::line_bright(), Color32::TRANSPARENT);
    ui.add_space(6.0);
    ui.horizontal_wrapped(|ui| {
        ui.label(
            RichText::new(tr("JURIDICTION"))
                .font(theme::font_bold(12.5))
                .color(theme::muted())
                .extra_letter_spacing(1.0),
        );
        match &loc.jurisdiction {
            Some(j) => {
                ui.label(RichText::new(data::location_name(j)).font(theme::font_bold(15.0)).color(theme::text_bright()));
            }
            None => {
                ui.label(RichText::new(tr("Hors juridiction")).font(theme::font_bold(15.0)).color(theme::warn()));
            }
        }
    });
    if loc.armistice_zone {
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            widgets::led_dot(ui, theme::good(), true);
            let t = ui.input(|i| i.time);
            widgets::badge(ui, tr("Zone d'armistice · armes verrouillées"), alpha(theme::good(), 0.65 + 0.35 * theme::pulse(t, 0.8)));
        });
    }
}

// ============================================================ contract

fn contract_panel(ui: &mut Ui, s: &TelemetryState) {
    let Some(c) = data::contract(s) else {
        empty_contract(ui);
        return;
    };
    let Some(d) = data::contract_details(s) else {
        widgets::placeholder(ui, tr("Détails du contrat en attente…"));
        return;
    };
    ui.horizontal(|ui| {
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = 2.0;
            ui.set_max_width((ui.available_width() - 150.0).max(160.0));
            ui.label(RichText::new(&d.title).font(theme::font_bold(18.0)).color(theme::text_bright()));
            if !d.giver_name.is_empty() {
                ui.label(
                    RichText::new(format!("› {}", d.giver_name.to_uppercase()))
                        .font(theme::font_bold(13.0))
                        .color(theme::accent())
                        .extra_letter_spacing(1.0),
                );
            }
        });
        if let Some(end) = d.ends_at_unix_ms {
            ui.with_layout(Layout::right_to_left(Align::Min), |ui| {
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 0.0;
                    ui.label(
                        RichText::new(tr("TEMPS RESTANT"))
                            .font(theme::font_bold(11.5))
                            .color(theme::muted())
                            .extra_letter_spacing(1.2),
                    );
                    let left = data::ms_until(end);
                    let (txt, col) = if left > 0 {
                        (countdown(left / 1000), if left < 300_000 { theme::warn() } else { theme::good() })
                    } else {
                        (tr("EXPIRÉ").to_string(), theme::bad())
                    };
                    ui.label(RichText::new(txt).font(theme::font_mono(26.0)).color(col));
                    ui.label(RichText::new(fmt::fmt_unix_ms(end)).font(theme::font_mono(11.5)).color(theme::muted()));
                });
            });
        }
    });
    ui.add_space(8.0);

    // Current objective box.
    if let Some(o) = &d.current_objective {
        let bg = ui.painter().add(Shape::Noop);
        let r = egui::Frame::new()
            .inner_margin(Margin { left: 12, right: 10, top: 6, bottom: 7 })
            .show(ui, |ui| {
                ui.set_min_width(ui.available_width());
                ui.spacing_mut().item_spacing.y = 2.0;
                ui.label(
                    RichText::new(tr("OBJECTIF ACTUEL"))
                        .font(theme::font_bold(11.5))
                        .color(alpha(theme::accent(), 0.85))
                        .extra_letter_spacing(1.2),
                );
                ui.label(RichText::new(&o.text).font(theme::font_body(15.0)).color(theme::text_bright()));
            })
            .response
            .rect;
        ui.painter().set(
            bg,
            Shape::Vec(vec![
                grad_shape(r, alpha(theme::accent(), 0.12), Color32::TRANSPARENT),
                Shape::line_segment([r.left_top(), r.left_bottom()], Stroke::new(2.0, theme::accent())),
            ]),
        );
        ui.add_space(6.0);
    }

    if d.objectives_total > 0 {
        widgets::gauge(
            ui,
            tr("Progression"),
            d.objectives_completed as f32,
            d.objectives_total as f32,
            &format!("{} / {}", d.objectives_completed, d.objectives_total),
            Tone::Fixed(theme::accent()),
        );
    } else {
        widgets::gauge(ui, tr("Objectifs"), 0.0, 1.0, &format!("{} / {}", d.objectives_completed, d.objectives_total), Tone::Fixed(theme::muted()));
    }
    ui.add_space(2.0);
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = 10.0;
        let f = theme::font_mono(11.5);
        if !d.contract_id.is_empty() {
            ui.label(RichText::new(format!("ID {}", d.contract_id)).font(f.clone()).color(theme::muted()));
        }
        ui.label(RichText::new(trf!("RÉV. {}", "REV. {}", c.revision)).font(f).color(theme::muted()));
    });
}

fn empty_contract(ui: &mut Ui) {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 120.0), Sense::hover());
    let p = ui.painter();
    let r = rect.shrink2(Vec2::new(8.0, 10.0));
    // Dashed frame.
    let dash = |a: Pos2, b: Pos2| {
        let len = a.distance(b);
        let n = (len / 10.0) as usize;
        for i in 0..n {
            let t0 = i as f32 / n as f32;
            let t1 = t0 + 0.5 / n as f32;
            p.line_segment([a.lerp(b, t0), a.lerp(b, t1)], Stroke::new(1.0, alpha(theme::accent(), 0.35)));
        }
    };
    dash(r.left_top(), r.right_top());
    dash(r.right_top(), r.right_bottom());
    dash(r.right_bottom(), r.left_bottom());
    dash(r.left_bottom(), r.left_top());
    p.text(
        r.center() - Vec2::new(0.0, 14.0),
        Align2::CENTER_CENTER,
        tr("AUCUN CONTRAT SUIVI"),
        theme::font_display(15.0),
        alpha(theme::accent(), 0.75),
    );
    p.text(
        r.center() + Vec2::new(0.0, 14.0),
        Align2::CENTER_CENTER,
        tr("Suivez un contrat dans le mobiGlas pour l'afficher ici"),
        theme::font_body(14.0),
        theme::muted(),
    );
}

fn countdown(secs: i64) -> String {
    let h = secs / 3600;
    let m = (secs % 3600) / 60;
    let s = secs % 60;
    if h > 0 {
        format!("{h:02}:{m:02}:{s:02}")
    } else {
        format!("{m:02}:{s:02}")
    }
}

// ============================================================ charts

fn charts(ui: &mut Ui, s: &TelemetryState) {
    widgets::panel(ui, tr("Historique biométrique"), "BIO-LOG", |ui| {
        widgets::responsive_columns(ui, 4, 240.0, |ui, i| match i {
            0 => widgets::history_plot(ui, "ch_health", tr("Santé"), &s.health, theme::good(), ""),
            1 => widgets::history_plot(ui, "ch_o2", tr("Oxygène"), &s.oxygen, theme::shield(), ""),
            2 => widgets::history_plot(ui, "ch_hr", tr("Rythme cardiaque"), &s.heart_rate, theme::bad(), "bpm"),
            _ => widgets::history_plot(ui, "ch_temp", tr("Température corporelle"), &s.body_temp, theme::accent(), "°C"),
        });
    });
}

// ============================================================ layout helpers

/// True when `n` columns of at least `min_col` fit side by side.
fn fits(avail: f32, n: usize, min_col: f32) -> bool {
    let spacing = 12.0;
    ((avail + spacing) / (min_col + spacing)).floor() as usize >= n
}

/// Panel body that matches the tallest body sharing `key` (measured on the previous pass),
/// so panels on one row line up.
fn eq_body(ui: &mut Ui, key: &str, active: bool, body: impl FnOnce(&mut Ui)) {
    let id = egui::Id::unique(("eq_row", key));
    let pass = ui.ctx().cumulative_pass_nr();
    let (p, cur, prev): (u64, f32, f32) = ui.data(|d| d.get_temp(id)).unwrap_or((pass, 0.0, 0.0));
    let (cur, prev) = if p != pass { (0.0, cur) } else { (cur, prev) };
    let top = ui.cursor().top();
    if active {
        ui.set_min_height(prev);
    }
    body(ui);
    let used = ui.cursor().top() - top;
    ui.data_mut(|d| d.insert_temp(id, (pass, cur.max(used), prev)));
}

/// Plate used for the identity header.
fn plate(ui: &mut Ui, accent: Color32, body: impl FnOnce(&mut Ui)) {
    let bg = ui.painter().add(Shape::Noop);
    let inner = egui::Frame::new()
        .inner_margin(Margin { left: 18, right: 18, top: 12, bottom: 12 })
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            body(ui)
        });
    let rect = inner.response.rect;
    let mut shapes = widgets::paint_plate(rect, 14.0, theme::panel_hi(), theme::line_bright(), accent);
    let sheen = Rect::from_min_max(rect.left_top() + Vec2::new(1.0, 1.0), Pos2::new(rect.left() + rect.width() * 0.55, rect.bottom() - 1.0));
    shapes.insert(1, grad_shape(sheen, alpha(accent, 0.10), Color32::TRANSPARENT));
    // Thin scan lines for texture.
    let mut y = rect.top() + 4.0;
    while y < rect.bottom() - 2.0 {
        shapes.push(Shape::line_segment(
            [Pos2::new(rect.left() + 14.0, y), Pos2::new(rect.right() - 2.0, y)],
            Stroke::new(1.0, alpha(theme::primary(), 0.018)),
        ));
        y += 3.0;
    }
    ui.painter().set(bg, Shape::Vec(shapes));
}

/// Left → right gradient as a shape (so it can sit in a reserved background slot).
fn grad_shape(rect: Rect, left: Color32, right: Color32) -> Shape {
    let mut mesh = Mesh::default();
    mesh.vertices.push(Vertex { pos: rect.left_top(), uv: WHITE_UV, color: left });
    mesh.vertices.push(Vertex { pos: rect.right_top(), uv: WHITE_UV, color: right });
    mesh.vertices.push(Vertex { pos: rect.right_bottom(), uv: WHITE_UV, color: right });
    mesh.vertices.push(Vertex { pos: rect.left_bottom(), uv: WHITE_UV, color: left });
    mesh.indices.extend_from_slice(&[0, 1, 2, 0, 2, 3]);
    Shape::mesh(mesh)
}
