//! "Performances": diagnostics console for the game debug info (client, network, server).

use sc_core::i18n::tr;
use sc_core::trf;
use egui::epaint::{Mesh, Vertex, WHITE_UV};
use egui::{Align, Align2, Color32, Layout, Margin, Pos2, Rect, RichText, Sense, Shape, Stroke, Ui, Vec2};
use sc_core::TelemetryState;
use sc_proto::GameDebugInfo;

use super::dashboard::{history_plot_h, wide_fit_height, wide_row, Slot};
use crate::theme::{self, alpha};
use crate::widgets::{self, Tone};
use crate::{data, fmt};

const BUDGET_60: f32 = 1000.0 / 60.0;
const BUDGET_30: f32 = 1000.0 / 30.0;

pub fn show(ui: &mut Ui, s: &TelemetryState) {
    let Some(d) = data::debug(s) else {
        offline(ui);
        ui.add_space(12.0);
        charts(ui, s);
        return;
    };

    header_plate(ui, d);
    ui.add_space(12.0);

    if widgets::is_wide(ui) {
        show_wide(ui, s, d);
        return;
    }

    let avail = ui.available_width();
    let eq3 = fits(avail, 3, 330.0);
    widgets::responsive_columns(ui, 3, 330.0, |ui, i| match i {
        0 => widgets::panel(ui, "Client", "CLI-01", |ui| eq_body(ui, "pf_row_a", eq3, |ui| client_panel(ui, d))),
        1 => widgets::panel_tinted(ui, tr("Réseau"), "NET-01", theme::shield(), |ui| {
            eq_body(ui, "pf_row_a", eq3, |ui| network_panel(ui, d))
        }),
        _ => widgets::panel_tinted(ui, tr("Serveur"), "SRV-01", theme::violet(), |ui| {
            eq_body(ui, "pf_row_a", eq3, |ui| server_panel(ui, d))
        }),
    });

    let eq2 = fits(avail, 2, 400.0);
    widgets::responsive_columns(ui, 2, 400.0, |ui, i| match i {
        0 => widgets::panel(ui, tr("Budget d'image"), "CPU-02", |ui| eq_body(ui, "pf_row_b", eq2, |ui| frame_budget(ui, d))),
        _ => widgets::panel(ui, tr("Mémoire vidéo"), "VRM-01", |ui| eq_body(ui, "pf_row_b", eq2, |ui| vram_panel(ui, d))),
    });

    charts(ui, s);
}

/// Xeneon Edge (2560x720) layout: header plate + one row of full-height columns; each
/// subsystem column ends with its own history chart.
fn show_wide(ui: &mut Ui, s: &TelemetryState, d: &GameDebugInfo) {
    let h = wide_fit_height(ui);
    // Chart fills what is left of the column (its title row takes ~24 px + spacing).
    let chart = |ui: &mut Ui, slot: &Slot, id: &str, title: &str, hist: &sc_core::History, c: Color32, unit: &'static str| {
        ui.add_space(8.0);
        let ch = (slot.remaining(ui) - 24.0 - 3.0 * ui.spacing().item_spacing.y).max(90.0);
        history_plot_h(ui, id, title, hist, c, unit, ch);
    };
    wide_row(ui, &[1.0, 1.0, 1.0, 1.25], h, |ui, i, slot| match i {
        0 => widgets::panel(ui, "Client", "CLI-01", |ui| {
            client_panel(ui, d);
            chart(ui, slot, "p_fps", tr("Images / s (client)"), &s.fps, theme::good(), "fps");
            slot.fill(ui);
        }),
        1 => widgets::panel_tinted(ui, tr("Réseau"), "NET-01", theme::shield(), |ui| {
            network_panel(ui, d);
            chart(ui, slot, "p_ping", "Ping", &s.ping, theme::shield(), "ms");
            slot.fill(ui);
        }),
        2 => widgets::panel_tinted(ui, tr("Serveur"), "SRV-01", theme::violet(), |ui| {
            server_panel(ui, d);
            chart(ui, slot, "p_sfps", tr("Images / s (serveur)"), &s.server_fps, theme::violet(), "fps");
            slot.fill(ui);
        }),
        _ => {
            widgets::panel(ui, tr("Budget d'image"), "CPU-02", |ui| frame_budget(ui, d));
            ui.add_space(12.0);
            widgets::panel(ui, tr("Mémoire vidéo"), "VRM-01", |ui| {
                vram_panel(ui, d);
                slot.fill(ui);
            });
        }
    });
}

// ============================================================ empty state

fn offline(ui: &mut Ui) {
    widgets::panel_tinted(ui, tr("Informations de débogage"), "DBG-00", theme::warn(), |ui| {
        widgets::placeholder(ui, tr("Aucune information de débogage reçue du jeu."));
        ui.add_space(4.0);
        ui.label(
            RichText::new(tr("DIAGNOSTICS HORS LIGNE"))
                .font(theme::font_display(22.0))
                .color(alpha(theme::warn(), 0.9))
                .extra_letter_spacing(2.0),
        );
        ui.add_space(8.0);
        step(ui, "01", tr("Activer « Game Telemetry Debug Info » dans le jeu"));
        step(ui, "02", tr("ou ajouter  server.game.telemetry.debug.displayinfo = 1  dans user.cfg"));
        step(ui, "03", tr("Les mesures client, réseau et serveur apparaîtront ici automatiquement"));
        ui.add_space(4.0);
    });
}

fn step(ui: &mut Ui, n: &str, text: &str) {
    ui.horizontal(|ui| {
        ui.label(RichText::new(n).font(theme::font_mono(15.0)).color(theme::warn()));
        let (r, _) = ui.allocate_exact_size(Vec2::new(14.0, 14.0), Sense::hover());
        let c = r.center();
        ui.painter().add(Shape::convex_polygon(
            vec![c + Vec2::new(-3.0, -5.0), c + Vec2::new(3.0, 0.0), c + Vec2::new(-3.0, 5.0)],
            alpha(theme::warn(), 0.7),
            Stroke::NONE,
        ));
        ui.label(RichText::new(text).font(theme::font_body(15.0)).color(theme::text()));
    });
}

// ============================================================ header

fn fps_color(fps: f32) -> Color32 {
    if fps >= 50.0 {
        theme::good()
    } else if fps >= 25.0 {
        theme::warn()
    } else {
        theme::bad()
    }
}

fn ping_color(ping: f32) -> Color32 {
    if ping < 80.0 {
        theme::good()
    } else if ping < 180.0 {
        theme::warn()
    } else {
        theme::bad()
    }
}

fn sfps_color(fps: f32) -> Color32 {
    if fps >= 20.0 {
        theme::good()
    } else if fps >= 8.0 {
        theme::warn()
    } else {
        theme::bad()
    }
}

fn header_plate(ui: &mut Ui, d: &GameDebugInfo) {
    // Overall verdict: the worst of client fps, ping and server fps.
    let mut worst = 0;
    let mut grade = |c: Color32| {
        let g = if c == theme::bad() {
            2
        } else if c == theme::warn() {
            1
        } else {
            0
        };
        worst = worst.max(g);
    };
    grade(fps_color(d.fps));
    if let Some(n) = &d.network {
        grade(ping_color(n.ping_ms));
    }
    if let Some(sv) = &d.server {
        grade(sfps_color(sv.fps));
    }
    let (verdict, vc) = match worst {
        0 => (tr("Performances nominales"), theme::good()),
        1 => (tr("Performances moyennes"), theme::warn()),
        _ => (tr("Performances dégradées"), theme::bad()),
    };

    plate(ui, theme::primary(), |ui| {
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 18.0;
            block(ui, tr("Horloge universelle"), |ui| {
                ui.label(
                    RichText::new(fmt::fmt_universe_ms(d.universe_time_unix_ms))
                        .font(theme::font_mono(24.0))
                        .color(theme::primary()),
                );
            });
            vsep(ui, 44.0);
            block(ui, "Shard", |ui| {
                let name = d.shard_name.as_deref().or(d.shard_id.as_deref()).unwrap_or("—");
                ui.label(RichText::new(name).font(theme::font_mono(20.0)).color(theme::text_bright()));
                if let (Some(_), Some(id)) = (&d.shard_name, &d.shard_id) {
                    ui.label(RichText::new(id).font(theme::font_mono(11.5)).color(theme::muted()));
                }
            });
            vsep(ui, 44.0);
            block(ui, tr("Liaison"), |ui| {
                let (t, c) = if d.network.is_some() {
                    (tr("Serveur de jeu connecté"), theme::good())
                } else {
                    (tr("Hors ligne"), theme::muted())
                };
                ui.horizontal(|ui| {
                    widgets::led_dot(ui, c, d.network.is_some());
                    ui.label(RichText::new(t.to_uppercase()).font(theme::font_bold(15.0)).color(c));
                });
            });
            vsep(ui, 44.0);
            block(ui, tr("Diagnostic"), |ui| {
                widgets::pill(ui, verdict, vc);
            });
            vsep(ui, 44.0);
            block(ui, tr("Sous-systèmes"), |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 4.0;
                    let net = d.network.as_ref().map(|n| ping_color(n.ping_ms)).unwrap_or(theme::off());
                    let srv = d.server.as_ref().map(|sv| sfps_color(sv.fps)).unwrap_or(theme::off());
                    for (lbl, c) in [("CLI", fps_color(d.fps)), ("NET", net), ("SRV", srv)] {
                        widgets::led_dot(ui, c, c == theme::bad());
                        ui.label(RichText::new(lbl).font(theme::font_mono(14.0)).color(theme::text()));
                        ui.add_space(6.0);
                    }
                });
            });
        });
    });
}

fn block(ui: &mut Ui, label: &str, body: impl FnOnce(&mut Ui)) {
    ui.vertical(|ui| {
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

// ============================================================ client / network / server

/// Arc gauge + a column of readouts beside it (stacks under it when narrow).
fn arc_with_side(ui: &mut Ui, arc: impl FnOnce(&mut Ui, f32), side: impl FnOnce(&mut Ui)) {
    let w = ui.available_width();
    let size = (w * 0.45).clamp(120.0, 160.0);
    ui.horizontal_top(|ui| {
        arc(ui, size);
        ui.add_space(6.0);
        ui.vertical(|ui| {
            ui.add_space(10.0);
            side(ui);
        });
    });
}

fn client_panel(ui: &mut Ui, d: &GameDebugInfo) {
    let c = fps_color(d.fps);
    arc_with_side(
        ui,
        |ui, size| arc_mono(ui, d.fps / 120.0, &format!("{:.0}", d.fps), "FPS", tr("Images / s"), c, size),
        |ui| {
            readout(ui, tr("Temps d'image"), &format!("{:.1}", d.frame_time_ms), "ms", ms_color(d.frame_time_ms));
            ui.add_space(6.0);
            let (t, tc) = if d.fps >= 60.0 {
                (tr("Cible 60 FPS atteinte"), theme::good())
            } else if d.fps >= 30.0 {
                (tr("Sous 60 FPS"), theme::warn())
            } else {
                (tr("Sous 30 FPS"), theme::bad())
            };
            widgets::badge(ui, t, tc);
        },
    );
    ui.add_space(6.0);
    widgets::kv_grid(ui, "perf_client", |ui| {
        widgets::kv(ui, tr("Thread principal"), widgets::mono(format!("{:.1} ms", d.main_thread_ms)));
        widgets::kv(ui, tr("Thread de rendu"), widgets::mono(format!("{:.1} ms", d.render_thread_ms)));
        widgets::kv(
            ui,
            "GPU",
            widgets::mono(d.gpu_ms.map(|g| format!("{g:.1} ms")).unwrap_or_else(|| "—".into())),
        );
    });
}

fn network_panel(ui: &mut Ui, d: &GameDebugInfo) {
    let Some(n) = &d.network else {
        widgets::placeholder(ui, tr("Non connecté à un serveur de jeu"));
        return;
    };
    let c = ping_color(n.ping_ms);
    arc_with_side(
        ui,
        |ui, size| arc_mono(ui, n.ping_ms / 300.0, &format!("{:.0}", n.ping_ms), "ms", "Ping", c, size),
        |ui| {
            let lc = if n.packet_loss_percent > 1.0 {
                theme::bad()
            } else if n.packet_loss_percent > 0.1 {
                theme::warn()
            } else {
                theme::good()
            };
            readout(ui, tr("Perte de paquets"), &format!("{:.1}", n.packet_loss_percent), "%", lc);
            ui.add_space(2.0);
            widgets::seg_bar(ui, n.packet_loss_percent / 5.0, lc, 6.0, 16);
        },
    );
    ui.add_space(6.0);
    bandwidth_row(ui, false, tr("Débit entrant"), n.bits_per_second_in);
    ui.add_space(4.0);
    bandwidth_row(ui, true, tr("Débit sortant"), n.bits_per_second_out);
}

fn bandwidth_row(ui: &mut Ui, up: bool, label: &str, bps: u32) {
    let color = if up { theme::accent() } else { theme::shield() };
    ui.horizontal(|ui| {
        arrow(ui, up, color);
        ui.label(
            RichText::new(label.to_uppercase())
                .font(theme::font_bold(12.5))
                .color(theme::muted())
                .extra_letter_spacing(0.8),
        );
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.label(RichText::new(fmt::fmt_bits(bps)).font(theme::font_mono(17.0)).color(color));
        });
    });
    // Log scale: 1 kbit/s → 10 Mbit/s.
    let r = if bps > 0 { (((bps as f32).log10() - 3.0) / 4.0).clamp(0.0, 1.0) } else { 0.0 };
    widgets::seg_bar(ui, r, color, 5.0, 32);
}

/// Painted up/down arrow (no font glyph dependency).
fn arrow(ui: &mut Ui, up: bool, color: Color32) {
    let (r, _) = ui.allocate_exact_size(Vec2::new(14.0, 16.0), Sense::hover());
    let c = r.center();
    let s = if up { -1.0 } else { 1.0 };
    let tip = c + Vec2::new(0.0, 7.0 * s);
    let p = ui.painter();
    p.add(Shape::convex_polygon(
        vec![tip, c + Vec2::new(5.5, 1.0 * s), c + Vec2::new(-5.5, 1.0 * s)],
        color,
        Stroke::NONE,
    ));
    p.line_segment([c + Vec2::new(0.0, -7.0 * s), c + Vec2::new(0.0, 1.0 * s)], Stroke::new(2.5, color));
}

fn server_panel(ui: &mut Ui, d: &GameDebugInfo) {
    let Some(sv) = &d.server else {
        widgets::placeholder(ui, tr("Statistiques serveur pas encore reçues"));
        return;
    };
    let c = sfps_color(sv.fps);
    arc_with_side(
        ui,
        |ui, size| arc_mono(ui, sv.fps / 30.0, &format!("{:.1}", sv.fps), "FPS", tr("Serveur"), c, size),
        |ui| {
            let hc = match sv.hitch_count {
                0 => theme::good(),
                1..=5 => theme::warn(),
                _ => theme::bad(),
            };
            readout(ui, tr("À-coups (hitches)"), &sv.hitch_count.to_string(), "", hc);
            ui.add_space(6.0);
            widgets::badge(ui, if sv.hitch_count == 0 { "Stable" } else { tr("Instabilités") }, hc);
        },
    );
    ui.add_space(6.0);
    let scale = sv.max_frame_time_ms.max(100.0) * 1.1;
    ms_bar(ui, tr("Temps d'image min"), Some(sv.min_frame_time_ms), scale, theme::violet(), false);
    ms_bar(ui, tr("Temps d'image max"), Some(sv.max_frame_time_ms), scale, theme::violet(), false);
}

// ============================================================ frame budget / vram

fn ms_color(ms: f32) -> Color32 {
    if ms <= BUDGET_60 + 0.05 {
        theme::good()
    } else if ms <= BUDGET_30 + 0.05 {
        theme::warn()
    } else {
        theme::bad()
    }
}

fn frame_budget(ui: &mut Ui, d: &GameDebugInfo) {
    let vals = [d.frame_time_ms, d.main_thread_ms, d.render_thread_ms, d.gpu_ms.unwrap_or(0.0)];
    let scale = vals.iter().copied().fold(BUDGET_30 * 1.25, f32::max) * 1.08;
    // Bottleneck = slowest of main / render / GPU.
    let mut neck = (1, d.main_thread_ms);
    if d.render_thread_ms > neck.1 {
        neck = (2, d.render_thread_ms);
    }
    if let Some(g) = d.gpu_ms.filter(|g| *g > neck.1) {
        neck = (3, g);
    }

    scale_header(ui, scale);
    ms_bar(ui, tr("Temps d'image"), Some(d.frame_time_ms), scale, theme::primary(), false);
    ms_bar(ui, tr("Thread principal"), Some(d.main_thread_ms), scale, theme::primary(), neck.0 == 1);
    ms_bar(ui, tr("Thread de rendu"), Some(d.render_thread_ms), scale, theme::primary(), neck.0 == 2);
    ms_bar(ui, "GPU", d.gpu_ms, scale, theme::primary(), neck.0 == 3);
    ui.add_space(6.0);
    ui.horizontal_wrapped(|ui| {
        ui.label(
            RichText::new(tr("GOULOT D'ÉTRANGLEMENT"))
                .font(theme::font_bold(12.5))
                .color(theme::muted())
                .extra_letter_spacing(1.0),
        );
        let name = match neck.0 {
            1 => tr("CPU · thread principal"),
            2 => tr("CPU · thread de rendu"),
            _ => "GPU",
        };
        widgets::badge(ui, name, theme::accent());
    });
}

const BAR_LABEL_W: f32 = 132.0;
const BAR_VALUE_W: f32 = 74.0;

fn bar_geom(rect: Rect) -> Rect {
    Rect::from_min_max(
        Pos2::new(rect.left() + BAR_LABEL_W, rect.center().y - 5.0),
        Pos2::new(rect.right() - BAR_VALUE_W, rect.center().y + 5.0),
    )
}

/// Tick labels for the 60 / 30 FPS budgets, aligned with [`ms_bar`].
fn scale_header(ui: &mut Ui, scale: f32) {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 16.0), Sense::hover());
    let bar = bar_geom(rect);
    let p = ui.painter();
    let f = theme::font_mono(10.5);
    p.text(Pos2::new(bar.left(), rect.center().y), Align2::LEFT_CENTER, "0", f.clone(), theme::muted());
    for (ms, lbl, c) in [(BUDGET_60, "60 FPS", theme::good()), (BUDGET_30, "30 FPS", theme::warn())] {
        let x = bar.left() + bar.width() * (ms / scale);
        p.text(Pos2::new(x, rect.center().y), Align2::CENTER_CENTER, lbl, f.clone(), alpha(c, 0.85));
    }
    p.text(
        Pos2::new(bar.right(), rect.center().y),
        Align2::RIGHT_CENTER,
        format!("{scale:.0} ms"),
        f,
        theme::muted(),
    );
}

/// Horizontal comparative bar: LABEL [=====|====|   ] 12.3 ms
fn ms_bar(ui: &mut Ui, label: &str, ms: Option<f32>, scale: f32, base: Color32, highlight: bool) {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 26.0), Sense::hover());
    let bar = bar_geom(rect);
    let p = ui.painter();
    let lc = if highlight { theme::accent() } else { theme::muted() };
    let mut lx = rect.left();
    if highlight {
        let c = Pos2::new(rect.left() + 4.0, rect.center().y);
        p.add(Shape::convex_polygon(
            vec![c + Vec2::new(0.0, -4.0), c + Vec2::new(4.0, 0.0), c + Vec2::new(0.0, 4.0), c + Vec2::new(-4.0, 0.0)],
            theme::accent(),
            Stroke::NONE,
        ));
        lx += 12.0;
    }
    p.text(
        Pos2::new(lx, rect.center().y),
        Align2::LEFT_CENTER,
        label.to_uppercase(),
        theme::font_bold(12.5),
        lc,
    );
    // Track.
    p.add(Shape::convex_polygon(widgets::chamfer(bar, 3.0), theme::off(), Stroke::NONE));
    let (txt, color) = match ms {
        Some(v) if v.is_finite() => {
            let color = if base == theme::primary() { ms_color(v) } else { base };
            let r = (v / scale).clamp(0.0, 1.0);
            if r > 0.0 {
                let fill = Rect::from_min_max(bar.min, Pos2::new(bar.left() + bar.width() * r, bar.bottom()));
                p.rect_filled(fill.expand2(Vec2::new(0.0, 3.0)), 0.0, alpha(color, 0.08));
                p.add(grad_shape(fill, alpha(color, 0.25), color));
                p.line_segment([fill.right_top() - Vec2::new(0.0, 3.0), fill.right_bottom() + Vec2::new(0.0, 3.0)], Stroke::new(2.0, theme::text_bright()));
            }
            (format!("{v:.1} ms"), color)
        }
        _ => ("—".to_string(), theme::muted()),
    };
    // Budget markers.
    if base == theme::primary() {
        for (b, c) in [(BUDGET_60, theme::good()), (BUDGET_30, theme::warn())] {
            let x = bar.left() + bar.width() * (b / scale);
            p.line_segment([Pos2::new(x, bar.top() - 4.0), Pos2::new(x, bar.bottom() + 4.0)], Stroke::new(1.0, alpha(c, 0.7)));
        }
    }
    p.text(
        Pos2::new(rect.right(), rect.center().y),
        Align2::RIGHT_CENTER,
        txt,
        theme::font_mono(15.0),
        color,
    );
}

fn vram_panel(ui: &mut Ui, d: &GameDebugInfo) {
    let Some(v) = &d.vram else {
        widgets::placeholder(ui, tr("Mémoire vidéo non communiquée"));
        widgets::proto_gauge(ui, "VRAM", None, "", Tone::LowGood);
        return;
    };
    let r = if v.budget_mb > 0 { (v.used_mb as f32 / v.budget_mb as f32).clamp(0.0, 1.0) } else { 0.0 };
    let c = if r < 0.7 {
        theme::good()
    } else if r < 0.9 {
        theme::warn()
    } else {
        theme::bad()
    };
    ui.horizontal(|ui| {
        block(ui, tr("Utilisée"), |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                ui.label(RichText::new(fmt::group_digits(v.used_mb as i64)).font(theme::font_mono(34.0)).color(c));
                ui.label(RichText::new(tr("Mio")).font(theme::font_mono(14.0)).color(theme::muted()));
            });
        });
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.label(RichText::new(fmt::fmt_pct(r)).font(theme::font_mono(26.0)).color(c));
        });
    });
    ui.add_space(4.0);
    widgets::seg_bar(ui, r, c, 14.0, 40);
    ui.add_space(8.0);
    ui.columns(2, |cols| {
        tile(&mut cols[0], "Budget", &trf!("{} Mio", "{} MiB", fmt::group_digits(v.budget_mb as i64)), theme::primary());
        tile(
            &mut cols[1],
            tr("Disponible"),
            &trf!("{} Mio", "{} MiB", fmt::group_digits(v.budget_mb.saturating_sub(v.used_mb) as i64)),
            theme::good(),
        );
    });
}

// ============================================================ charts

fn charts(ui: &mut Ui, s: &TelemetryState) {
    widgets::panel(ui, tr("Historique"), "PRF-LOG", |ui| {
        widgets::responsive_columns(ui, 3, 280.0, |ui, i| match i {
            0 => widgets::history_plot(ui, "p_fps", tr("Images / s (client)"), &s.fps, theme::good(), "fps"),
            1 => widgets::history_plot(ui, "p_ping", "Ping", &s.ping, theme::shield(), "ms"),
            _ => widgets::history_plot(ui, "p_sfps", tr("Images / s (serveur)"), &s.server_fps, theme::violet(), "fps"),
        });
    });
}

// ============================================================ small widgets & helpers

/// Caption + big monospace value + unit.
fn readout(ui: &mut Ui, caption: &str, value: &str, unit: &str, color: Color32) {
    ui.vertical(|ui| {
        ui.spacing_mut().item_spacing.y = 0.0;
        ui.label(
            RichText::new(caption.to_uppercase())
                .font(theme::font_bold(12.0))
                .color(theme::muted())
                .extra_letter_spacing(1.0),
        );
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            ui.label(RichText::new(value).font(theme::font_mono(28.0)).color(color));
            if !unit.is_empty() {
                ui.label(RichText::new(unit).font(theme::font_mono(13.0)).color(theme::muted()));
            }
        });
    });
}

/// Arc gauge with the value in monospace (Orbitron zeros look like "Ø").
fn arc_mono(ui: &mut Ui, ratio: f32, value: &str, unit: &str, caption: &str, color: Color32, size: f32) {
    let resp = widgets::arc_gauge(ui, ratio, "", caption, color, size);
    let c = Pos2::new(resp.rect.center().x, resp.rect.top() + size * 0.5);
    let p = ui.painter();
    p.text(c - Vec2::new(0.0, size * 0.03), Align2::CENTER_CENTER, value, theme::font_mono(size * 0.22), theme::text_bright());
    p.text(c + Vec2::new(0.0, size * 0.12), Align2::CENTER_CENTER, unit, theme::font_mono(size * 0.085), color);
}

/// Small chamfered readout tile.
fn tile(ui: &mut Ui, label: &str, value: &str, accent: Color32) {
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
        ui.label(RichText::new(value).font(theme::font_mono(18.0)).color(theme::text_bright()));
    });
    let r = inner.response.rect;
    let pts = widgets::chamfer(r, 7.0);
    ui.painter().set(
        bg,
        Shape::Vec(vec![
            Shape::convex_polygon(pts.clone(), alpha(accent, 0.05), Stroke::NONE),
            Shape::closed_line(pts, Stroke::new(1.0, theme::line())),
            Shape::line_segment([r.left_top() + Vec2::new(0.0, 7.0), r.left_bottom()], Stroke::new(2.0, alpha(accent, 0.8))),
        ]),
    );
}

/// True when `n` columns of at least `min_col` fit side by side.
fn fits(avail: f32, n: usize, min_col: f32) -> bool {
    let spacing = 12.0;
    ((avail + spacing) / (min_col + spacing)).floor() as usize >= n
}

/// Panel body that matches the tallest body sharing `key` (measured on the previous pass).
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

/// Header plate.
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
    shapes.insert(1, grad_shape(sheen, alpha(accent, 0.08), Color32::TRANSPARENT));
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

/// Left → right gradient as a shape.
fn grad_shape(rect: Rect, left: Color32, right: Color32) -> Shape {
    let mut mesh = Mesh::default();
    mesh.vertices.push(Vertex { pos: rect.left_top(), uv: WHITE_UV, color: left });
    mesh.vertices.push(Vertex { pos: rect.right_top(), uv: WHITE_UV, color: right });
    mesh.vertices.push(Vertex { pos: rect.right_bottom(), uv: WHITE_UV, color: right });
    mesh.vertices.push(Vertex { pos: rect.left_bottom(), uv: WHITE_UV, color: left });
    mesh.indices.extend_from_slice(&[0, 1, 2, 0, 2, 3]);
    Shape::mesh(mesh)
}
