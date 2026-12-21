//! "Actions": list and trigger game actions through the Telemetry API.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::mpsc::{channel, Receiver, Sender};

use egui::{Align2, Color32, Margin, Pos2, Rect, Response, RichText, Sense, Shape, Stroke, Ui, Vec2};
use sc_client::ClientConfig;
use sc_proto::TriggerableAction;

use super::journal::{scan_loader, search_field};
use crate::theme::{self, alpha};
use crate::{fmt, widgets};

enum Msg {
    Listed(Result<Vec<TriggerableAction>, String>),
    Triggered { name: String, result: Result<(i32, String), String> },
}

pub struct ActionsUi {
    actions: Vec<TriggerableAction>,
    loading: bool,
    error: Option<String>,
    search: String,
    hold_ms: HashMap<String, u32>,
    pending: HashSet<String>,
    results: HashMap<String, (String, Color32)>,
    collapsed: HashSet<String>,
    tx: Sender<Msg>,
    rx: Receiver<Msg>,
}

impl Default for ActionsUi {
    fn default() -> Self {
        let (tx, rx) = channel();
        Self {
            actions: Vec::new(),
            loading: false,
            error: None,
            search: String::new(),
            hold_ms: HashMap::new(),
            pending: HashSet::new(),
            results: HashMap::new(),
            collapsed: HashSet::new(),
            tx,
            rx,
        }
    }
}

impl ActionsUi {
    fn poll(&mut self) {
        for msg in self.rx.try_iter() {
            match msg {
                Msg::Listed(Ok(mut list)) => {
                    list.sort_by(|a, b| (&a.category, &a.action_name).cmp(&(&b.category, &b.action_name)));
                    self.actions = list;
                    self.loading = false;
                    self.error = None;
                }
                Msg::Listed(Err(e)) => {
                    self.loading = false;
                    self.error = Some(e);
                }
                Msg::Triggered { name, result } => {
                    self.pending.remove(&name);
                    let entry = match result {
                        Ok((status, message)) => {
                            let (lbl, c) = fmt::trigger_status(status);
                            let txt = if message.is_empty() { lbl.to_string() } else { format!("{lbl} — {message}") };
                            (txt, c)
                        }
                        Err(e) => (format!("Erreur : {e}"), theme::BAD),
                    };
                    self.results.insert(name, entry);
                }
            }
        }
    }
}

fn load(ui: &Ui, st: &mut ActionsUi, rt: &tokio::runtime::Runtime, cfg: &ClientConfig) {
    st.loading = true;
    st.error = None;
    let tx = st.tx.clone();
    let cfg = cfg.clone();
    let ctx = ui.ctx().clone();
    rt.spawn(async move {
        let r = sc_client::list_actions(&cfg).await.map_err(|e| e.to_string());
        let _ = tx.send(Msg::Listed(r));
        ctx.request_repaint();
    });
}

fn trigger(ui: &Ui, st: &mut ActionsUi, rt: &tokio::runtime::Runtime, cfg: &ClientConfig, name: &str, hold: Option<u32>) {
    st.pending.insert(name.to_string());
    st.results.remove(name);
    let tx = st.tx.clone();
    let cfg = cfg.clone();
    let ctx = ui.ctx().clone();
    let name = name.to_string();
    rt.spawn(async move {
        let result = sc_client::trigger_action(&cfg, &name, hold)
            .await
            .map(|r| (r.status, r.message))
            .map_err(|e| e.to_string());
        let _ = tx.send(Msg::Triggered { name, result });
        ctx.request_repaint();
    });
}

// ============================================================ page

pub fn show(ui: &mut Ui, st: &mut ActionsUi, rt: &tokio::runtime::Runtime, cfg: &ClientConfig) {
    st.poll();

    requirements_panel(ui);
    ui.add_space(12.0);

    // ---- command bar
    let mut do_load = false;
    widgets::panel(ui, "Commandes", "ACT-CMD", |ui| {
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = Vec2::new(12.0, 8.0);
            let label = if st.actions.is_empty() { "Charger les actions" } else { "Recharger les actions" };
            if big_button(ui, label, theme::PRIMARY, !st.loading).clicked() {
                do_load = true;
            }
            let w = (ui.available_width() - 260.0).clamp(240.0, 420.0);
            search_field(ui, &mut st.search, "nom ou catégorie", w);
            if !st.actions.is_empty() {
                let cats: HashSet<&str> = st.actions.iter().map(|a| a.category.as_str()).collect();
                ui.add_space(6.0);
                mini_stat(ui, "Actions", st.actions.len(), theme::PRIMARY);
                mini_stat(ui, "Catégories", cats.len(), theme::ACCENT);
                mini_stat(ui, "Maintien", st.actions.iter().filter(|a| a.holdable).count(), theme::VIOLET);
            }
        });
    });
    if do_load {
        load(ui, st, rt, cfg);
    }
    ui.add_space(12.0);

    // ---- states
    if st.loading {
        loading_panel(ui);
        ui.add_space(12.0);
    }
    if let Some(e) = st.error.clone() {
        let mut retry = false;
        widgets::panel_tinted(ui, "Liaison impossible", "ERR-ACT", theme::BAD, |ui| {
            ui.horizontal(|ui| {
                alert_glyph(ui, theme::BAD, 34.0);
                ui.vertical(|ui| {
                    ui.label(
                        RichText::new("IMPOSSIBLE DE CHARGER LES ACTIONS")
                            .font(theme::font_bold(15.0))
                            .color(theme::BAD)
                            .extra_letter_spacing(1.0),
                    );
                    ui.label(RichText::new(e).font(theme::font_mono(13.5)).color(theme::TEXT));
                    ui.label(
                        RichText::new("Vérifiez que le jeu est lancé, que la connexion est active et que « Game Telemetry Actions » est activé.")
                            .color(theme::MUTED),
                    );
                    ui.add_space(4.0);
                    if widgets::hud_button(ui, "Réessayer", theme::BAD).clicked() {
                        retry = true;
                    }
                });
            });
        });
        if retry && !st.loading {
            load(ui, st, rt, cfg);
        }
        ui.add_space(12.0);
    }
    if st.actions.is_empty() {
        if !st.loading && st.error.is_none() {
            empty_panel(ui);
        }
        return;
    }

    action_list(ui, st, rt, cfg);
}

// ============================================================ list

fn action_list(ui: &mut Ui, st: &mut ActionsUi, rt: &tokio::runtime::Runtime, cfg: &ClientConfig) {
    let needle = st.search.trim().to_lowercase();
    let mut groups: BTreeMap<String, Vec<TriggerableAction>> = BTreeMap::new();
    for a in &st.actions {
        if needle.is_empty()
            || a.action_name.to_lowercase().contains(&needle)
            || a.category.to_lowercase().contains(&needle)
        {
            let cat = if a.category.is_empty() { "Sans catégorie".to_string() } else { a.category.clone() };
            groups.entry(cat).or_default().push(a.clone());
        }
    }
    let shown: usize = groups.values().map(Vec::len).sum();

    ui.horizontal(|ui| {
        ui.label(
            RichText::new("AFFICHÉES")
                .font(theme::font_bold(12.0))
                .color(theme::MUTED)
                .extra_letter_spacing(1.2),
        );
        ui.label(
            RichText::new(format!("{shown} / {}", st.actions.len()))
                .font(theme::font_mono(14.5))
                .color(if shown == st.actions.len() { theme::PRIMARY } else { theme::ACCENT }),
        );
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if widgets::hud_button(ui, "Tout replier", theme::MUTED).clicked() {
                st.collapsed = groups.keys().cloned().collect();
            }
            if widgets::hud_button(ui, "Tout déplier", theme::PRIMARY).clicked() {
                st.collapsed.clear();
            }
        });
    });
    ui.add_space(8.0);

    if groups.is_empty() {
        widgets::panel(ui, "Aucun résultat", "ACT-404", |ui| {
            widgets::placeholder(ui, "Aucune action ne correspond à la recherche.");
        });
        return;
    }

    for (gi, (cat, list)) in groups.iter().enumerate() {
        // While searching, every matching group is shown open.
        let open = !needle.is_empty() || !st.collapsed.contains(cat);
        if category_bar(ui, cat, gi, list, st, open).clicked() && needle.is_empty() {
            if open {
                st.collapsed.insert(cat.clone());
            } else {
                st.collapsed.remove(cat);
            }
        }
        if open {
            ui.add_space(6.0);
            let mut fire: Option<(String, Option<u32>)> = None;
            tile_grid(ui, list.len(), 280.0, |ui, i| {
                if let Some(f) = action_tile(ui, &list[i], st) {
                    fire = Some(f);
                }
            });
            if let Some((name, hold)) = fire {
                trigger(ui, st, rt, cfg, &name, hold);
            }
        } else {
            ui.add_space(8.0);
        }
    }
}

/// Clickable category header: chevron, name, code, count and a status summary.
fn category_bar(ui: &mut Ui, cat: &str, idx: usize, list: &[TriggerableAction], st: &ActionsUi, open: bool) -> Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 34.0), Sense::click());
    let p = ui.painter();
    let hovered = resp.hovered();
    let color = theme::ACCENT;
    let pts = widgets::chamfer(rect, 10.0);
    theme::horizontal_gradient(p, rect.shrink(1.0), alpha(color, if hovered { 0.20 } else { 0.12 }), alpha(theme::PANEL, 0.6));
    p.add(Shape::closed_line(pts.clone(), Stroke::new(1.0, if hovered { color } else { alpha(color, 0.45) })));
    p.add(Shape::line_segment([pts[5], pts[0]], Stroke::new(2.0, color)));
    p.add(Shape::line_segment([pts[2], pts[3]], Stroke::new(2.0, color)));

    // Chevron.
    let c = Pos2::new(rect.left() + 22.0, rect.center().y);
    let chev = if open {
        vec![c + Vec2::new(-5.0, -3.0), c + Vec2::new(0.0, 3.0), c + Vec2::new(5.0, -3.0)]
    } else {
        vec![c + Vec2::new(-3.0, -5.0), c + Vec2::new(3.0, 0.0), c + Vec2::new(-3.0, 5.0)]
    };
    p.add(Shape::line(chev, Stroke::new(2.0, color)));

    let name = p.text(
        Pos2::new(rect.left() + 40.0, rect.center().y),
        Align2::LEFT_CENTER,
        cat.to_uppercase(),
        theme::font_display(13.0),
        theme::TEXT_BRIGHT,
    );
    p.text(
        Pos2::new(name.right() + 14.0, rect.center().y),
        Align2::LEFT_CENTER,
        format!("CAT-{:02}", idx + 1),
        theme::font_mono(12.0),
        alpha(color, 0.7),
    );

    // Right side: results summary + count.
    let ok = list.iter().filter(|a| st.results.get(&a.action_name).is_some_and(|(_, c)| *c == theme::GOOD)).count();
    let cnt = p.text(
        Pos2::new(rect.right() - 16.0, rect.center().y),
        Align2::RIGHT_CENTER,
        format!("{}", list.len()),
        theme::font_mono(16.0),
        color,
    );
    let lbl = p.text(
        Pos2::new(cnt.left() - 8.0, rect.center().y),
        Align2::RIGHT_CENTER,
        "ACTIONS",
        theme::font_bold(12.0),
        theme::MUTED,
    );
    if ok > 0 {
        p.text(
            Pos2::new(lbl.left() - 18.0, rect.center().y),
            Align2::RIGHT_CENTER,
            format!("{ok} OK"),
            theme::font_mono(13.0),
            theme::GOOD,
        );
    }
    if hovered {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    resp
}

/// Grid with a fixed column count derived from the width only (not from the item count),
/// so tiles keep the same size in every category.
fn tile_grid(ui: &mut Ui, n: usize, min_col: f32, mut add: impl FnMut(&mut Ui, usize)) {
    let spacing = 12.0;
    let avail = ui.available_width();
    let per_row = (((avail + spacing) / (min_col + spacing)).floor() as usize).max(1);
    let col_w = (avail - spacing * (per_row as f32 - 1.0)) / per_row as f32;
    for row in (0..n).collect::<Vec<_>>().chunks(per_row) {
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = spacing;
            for &i in row {
                ui.allocate_ui_with_layout(Vec2::new(col_w, 0.0), egui::Layout::top_down(egui::Align::Min), |ui| {
                    ui.set_width(col_w);
                    ui.set_max_width(col_w);
                    add(ui, i);
                });
            }
        });
        ui.add_space(spacing - 4.0);
    }
}

/// One action tile. Returns `Some((name, hold))` when the trigger button was clicked.
fn action_tile(ui: &mut Ui, a: &TriggerableAction, st: &mut ActionsUi) -> Option<(String, Option<u32>)> {
    let busy = st.pending.contains(&a.action_name);
    let result = st.results.get(&a.action_name).cloned();
    let status_color = if busy {
        theme::WARN
    } else {
        result.as_ref().map(|(_, c)| *c).unwrap_or(theme::LINE_BRIGHT)
    };
    let mut fire = None;

    let bg = ui.painter().add(Shape::Noop);
    let inner = egui::Frame::new()
        .inner_margin(Margin { left: 12, right: 12, top: 9, bottom: 9 })
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing.y = 6.0;
            // Name row.
            ui.horizontal(|ui| {
                widgets::led_dot(ui, if result.is_some() || busy { status_color } else { theme::OFF }, busy);
                ui.add(
                    egui::Label::new(
                        RichText::new(&a.action_name).font(theme::font_mono(14.5)).color(theme::TEXT_BRIGHT),
                    )
                    .truncate(),
                );
            });
            // Mode row: badge + hold value, then the hold slider (or a hint for pulses).
            let hold = a.holdable.then(|| st.hold_ms.entry(a.action_name.clone()).or_insert(0));
            ui.horizontal(|ui| {
                match &hold {
                    Some(v) => {
                        widgets::badge(ui, "Maintien", theme::VIOLET);
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            let txt = if **v == 0 { "impulsion".to_string() } else { format!("{:.2} s", **v as f32 / 1000.0) };
                            ui.label(RichText::new(txt).font(theme::font_mono(14.0)).color(theme::VIOLET));
                            ui.label(RichText::new("DURÉE").font(theme::font_bold(11.5)).color(theme::MUTED));
                        });
                    }
                    None => widgets::badge(ui, "Impulsion", theme::MUTED),
                }
            });
            ui.horizontal(|ui| {
                ui.set_min_height(20.0);
                match hold {
                    Some(v) => {
                        ui.spacing_mut().slider_width = ui.available_width();
                        ui.add(egui::Slider::new(v, 0..=10_000).step_by(50.0).trailing_fill(true).show_value(false))
                            .on_hover_text("Durée de maintien (0 = simple appui)");
                    }
                    None => {
                        ui.label(
                            RichText::new("Déclenchement instantané · pas de maintien")
                                .font(theme::font_body(14.0))
                                .color(alpha(theme::MUTED, 0.8)),
                        );
                    }
                }
            });
            // Trigger row.
            ui.horizontal(|ui| {
                if busy {
                    scan_loader(ui, 120.0, theme::WARN);
                    ui.label(
                        RichText::new("ENVOI…").font(theme::font_bold(13.0)).color(theme::WARN).extra_letter_spacing(1.0),
                    );
                } else if widgets::hud_button(ui, "Déclencher", theme::PRIMARY).clicked() {
                    let hold = if a.holdable {
                        st.hold_ms.get(&a.action_name).copied().filter(|v| *v > 0)
                    } else {
                        None
                    };
                    fire = Some((a.action_name.clone(), hold));
                }
                if let Some((t, c)) = &result {
                    ui.add(egui::Label::new(RichText::new(t).font(theme::font_body(14.0)).color(*c)).truncate())
                        .on_hover_text(t);
                }
            });
        });
    let rect = inner.response.rect;
    let fill = Color32::from_rgba_premultiplied(6, 14, 25, 215);
    let accent = if result.is_some() || busy { status_color } else { theme::PRIMARY_DIM };
    let mut shapes = widgets::paint_plate(rect, 9.0, fill, theme::LINE, accent);
    if let Some((_, c)) = &result {
        // Status wash on the left edge.
        let wash = Rect::from_min_size(rect.left_top() + Vec2::new(0.0, 9.0), Vec2::new(3.0, rect.height() - 18.0));
        shapes.push(Shape::rect_filled(wash, 0.0, *c));
    }
    ui.painter().set(bg, Shape::Vec(shapes));
    ui.add_space(4.0);
    fire
}

// ============================================================ panels & states

fn requirements_panel(ui: &mut Ui) {
    widgets::panel_tinted(ui, "Prérequis · actions de jeu", "ACT-REQ", theme::ACCENT, |ui| {
        ui.horizontal(|ui| {
            alert_glyph(ui, theme::ACCENT, 40.0);
            ui.add_space(4.0);
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 4.0;
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    ui.label(RichText::new("Nécessite").color(theme::TEXT));
                    widgets::pill(ui, "Game Telemetry Actions = Oui", theme::ACCENT);
                    ui.label(RichText::new("dans le jeu (Options > Comms, FOIP, VR & Head Tracking) ou").color(theme::TEXT));
                    ui.label(
                        RichText::new("server.game.telemetry.trigger.actions.enabled = 1")
                            .font(theme::font_mono(13.5))
                            .color(theme::PRIMARY)
                            .background_color(Color32::from_rgba_premultiplied(2, 8, 14, 200)),
                    );
                });
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    widgets::badge(ui, "Combat exclu", theme::BAD);
                    ui.label(
                        RichText::new(
                            "Les actions de combat sont exclues par le jeu. Une action ne fonctionne que si elle est \
                             disponible dans le contexte actuel (siège, véhicule…).",
                        )
                        .color(theme::MUTED),
                    );
                });
            });
        });
    });
}

fn loading_panel(ui: &mut Ui) {
    widgets::panel(ui, "Interrogation du jeu", "ACT-SYNC", |ui| {
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            let t = ui.input(|i| i.time);
            let (r, _) = ui.allocate_exact_size(Vec2::splat(36.0), Sense::hover());
            spinner_ring(ui, r, t, theme::PRIMARY);
            ui.add_space(6.0);
            ui.vertical(|ui| {
                let dots = ".".repeat(((t * 3.0) as usize) % 4);
                ui.label(
                    RichText::new(format!("TRANSMISSION EN COURS{dots}"))
                        .font(theme::font_display(14.0))
                        .color(theme::TEXT_BRIGHT)
                        .extra_letter_spacing(1.0),
                );
                ui.label(RichText::new("Récupération de la liste des actions déclenchables…").color(theme::MUTED));
                scan_loader(ui, ui.available_width().min(520.0), theme::PRIMARY);
            });
        });
        ui.add_space(4.0);
    });
}

fn empty_panel(ui: &mut Ui) {
    widgets::panel(ui, "Console d'actions", "ACT-IDLE", |ui| {
        let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 300.0), Sense::hover());
        let p = ui.painter_at(rect);
        let t = ui.input(|i| i.time);
        ui.ctx().request_repaint_after(std::time::Duration::from_millis(50));
        let c = Pos2::new(rect.center().x, rect.top() + 100.0);

        // Hexagonal "socket" with rotating dashed ring.
        let hex = |r: f32| -> Vec<Pos2> {
            (0..6)
                .map(|k| {
                    let a = (k as f32 * 60.0 + 30.0).to_radians();
                    c + Vec2::new(a.cos(), a.sin()) * r
                })
                .collect()
        };
        p.add(Shape::convex_polygon(hex(44.0), alpha(theme::PRIMARY, 0.06), Stroke::new(1.5, alpha(theme::PRIMARY, 0.7))));
        p.add(Shape::closed_line(hex(56.0), Stroke::new(1.0, alpha(theme::PRIMARY, 0.25))));
        let rot = (t * 0.6) as f32;
        for k in 0..24 {
            let a0 = rot + k as f32 * std::f32::consts::TAU / 24.0;
            let a1 = a0 + 0.13;
            let r = 72.0;
            p.line_segment(
                [c + Vec2::new(a0.cos(), a0.sin()) * r, c + Vec2::new(a1.cos(), a1.sin()) * r],
                Stroke::new(2.0, alpha(theme::PRIMARY, if k % 6 == 0 { 0.8 } else { 0.25 })),
            );
        }
        // Lightning-ish "trigger" glyph.
        let bolt = vec![
            c + Vec2::new(4.0, -24.0),
            c + Vec2::new(-12.0, 4.0),
            c + Vec2::new(0.0, 4.0),
            c + Vec2::new(-4.0, 24.0),
            c + Vec2::new(12.0, -4.0),
            c + Vec2::new(0.0, -4.0),
        ];
        let glow = 0.6 + 0.4 * theme::pulse(t, 0.7);
        p.add(Shape::closed_line(bolt.clone(), Stroke::new(6.0, alpha(theme::ACCENT, 0.15 * glow))));
        p.add(Shape::closed_line(bolt, Stroke::new(2.0, alpha(theme::ACCENT, glow))));

        p.text(
            Pos2::new(c.x, rect.top() + 200.0),
            Align2::CENTER_CENTER,
            "AUCUNE ACTION CHARGÉE",
            theme::font_display(18.0),
            theme::TEXT_BRIGHT,
        );
        p.text(
            Pos2::new(c.x, rect.top() + 228.0),
            Align2::CENTER_CENTER,
            "Lancez le jeu, connectez-vous puis cliquez sur « Charger les actions ».",
            theme::font_body(15.5),
            theme::MUTED,
        );
        let steps = ["JEU LANCÉ", "LIAISON ACTIVE", "ACTIONS = OUI"];
        let total_w = 3.0 * 150.0;
        for (k, s) in steps.iter().enumerate() {
            let x = c.x - total_w / 2.0 + k as f32 * 150.0 + 75.0;
            let y = rect.top() + 268.0;
            let r = Rect::from_center_size(Pos2::new(x, y), Vec2::new(138.0, 24.0));
            let pts = widgets::chamfer(r, 6.0);
            p.add(Shape::convex_polygon(pts.clone(), alpha(theme::PRIMARY, 0.06), Stroke::NONE));
            p.add(Shape::closed_line(pts, Stroke::new(1.0, theme::LINE_BRIGHT)));
            p.text(
                Pos2::new(r.left() + 12.0, y),
                Align2::LEFT_CENTER,
                format!("{}", k + 1),
                theme::font_mono(13.0),
                theme::ACCENT,
            );
            p.text(Pos2::new(r.left() + 26.0, y), Align2::LEFT_CENTER, *s, theme::font_bold(12.5), theme::TEXT);
        }
    });
}

// ============================================================ small private widgets

/// Large chamfered command button with a glow and a chevron mark.
fn big_button(ui: &mut Ui, text: &str, color: Color32, enabled: bool) -> Response {
    let font = theme::font_display(13.5);
    let galley = ui.painter().layout_no_wrap(text.to_uppercase(), font, color);
    let size = Vec2::new(galley.size().x + 64.0, 40.0);
    let sense = if enabled { Sense::click() } else { Sense::hover() };
    let (rect, resp) = ui.allocate_exact_size(size, sense);
    let p = ui.painter();
    let hovered = enabled && resp.hovered();
    let pressed = enabled && resp.is_pointer_button_down_on();
    let col = if enabled { color } else { theme::MUTED };
    let t = ui.input(|i| i.time);
    let pts = widgets::chamfer(rect, 11.0);
    let glow = if enabled { 0.10 + 0.08 * theme::pulse(t, 0.5) } else { 0.0 };
    if enabled {
        ui.ctx().request_repaint_after(std::time::Duration::from_millis(80));
    }
    p.add(Shape::closed_line(widgets::chamfer(rect.expand(3.0), 13.0), Stroke::new(4.0, alpha(col, glow))));
    let fill = if pressed {
        alpha(col, 0.40)
    } else if hovered {
        alpha(col, 0.24)
    } else {
        alpha(col, 0.12)
    };
    p.add(Shape::convex_polygon(pts.clone(), fill, Stroke::NONE));
    p.add(Shape::closed_line(pts.clone(), Stroke::new(if hovered { 2.0 } else { 1.4 }, col)));
    p.add(Shape::line_segment([pts[5], pts[0]], Stroke::new(3.0, col)));
    p.add(Shape::line_segment([pts[2], pts[3]], Stroke::new(3.0, col)));
    // Double chevron.
    let cx = rect.left() + 22.0;
    let cy = rect.center().y;
    for dx in [0.0, 7.0] {
        p.add(Shape::line(
            vec![Pos2::new(cx + dx - 3.0, cy - 6.0), Pos2::new(cx + dx + 3.0, cy), Pos2::new(cx + dx - 3.0, cy + 6.0)],
            Stroke::new(2.0, col),
        ));
    }
    let text_color = if hovered { theme::TEXT_BRIGHT } else { col };
    p.galley_with_override_text_color(
        Pos2::new(rect.left() + 42.0, cy - galley.size().y / 2.0),
        galley,
        text_color,
    );
    if hovered {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    resp
}

/// Caption + mono number, compact.
fn mini_stat(ui: &mut Ui, caption: &str, n: usize, color: Color32) {
    ui.vertical(|ui| {
        ui.spacing_mut().item_spacing.y = 0.0;
        ui.label(
            RichText::new(caption.to_uppercase())
                .font(theme::font_bold(11.5))
                .color(theme::MUTED)
                .extra_letter_spacing(1.0),
        );
        ui.label(RichText::new(n.to_string()).font(theme::font_mono(18.0)).color(color));
    });
}

/// Warning triangle with an exclamation mark.
fn alert_glyph(ui: &mut Ui, color: Color32, size: f32) {
    let (rect, _) = ui.allocate_exact_size(Vec2::splat(size), Sense::hover());
    let p = ui.painter();
    let c = rect.center();
    let h = size * 0.45;
    let tri = vec![c + Vec2::new(0.0, -h), c + Vec2::new(h * 1.1, h * 0.8), c + Vec2::new(-h * 1.1, h * 0.8)];
    p.add(Shape::convex_polygon(tri.clone(), alpha(color, 0.12), Stroke::NONE));
    p.add(Shape::closed_line(tri.clone(), Stroke::new(5.0, alpha(color, 0.12))));
    p.add(Shape::closed_line(tri, Stroke::new(1.8, color)));
    p.line_segment([c + Vec2::new(0.0, -h * 0.35), c + Vec2::new(0.0, h * 0.30)], Stroke::new(2.4, color));
    p.circle_filled(c + Vec2::new(0.0, h * 0.56), 1.6, color);
}

/// Rotating segmented ring (loading spinner).
fn spinner_ring(ui: &Ui, rect: Rect, t: f64, color: Color32) {
    ui.ctx().request_repaint_after(std::time::Duration::from_millis(30));
    let p = ui.painter();
    let c = rect.center();
    let r = rect.width() * 0.42;
    let n = 12;
    let head = ((t * 10.0) as usize) % n;
    for k in 0..n {
        let a0 = k as f32 * std::f32::consts::TAU / n as f32;
        let a1 = a0 + std::f32::consts::TAU / n as f32 * 0.6;
        let age = (head + n - k) % n;
        let a = (1.0 - age as f32 / n as f32).powf(2.0);
        p.line_segment(
            [c + Vec2::new(a0.cos(), a0.sin()) * r, c + Vec2::new(a1.cos(), a1.sin()) * r],
            Stroke::new(3.0, theme::OFF.lerp_to_gamma(color, a)),
        );
    }
    p.circle_stroke(c, r * 0.55, Stroke::new(1.0, alpha(color, 0.3)));
}

/// Xeneon Edge touch deck: big Stream-Deck-like buttons for game actions.
pub fn show_deck(ui: &mut Ui, st: &mut ActionsUi, rt: &tokio::runtime::Runtime, cfg: &ClientConfig) {
    show(ui, st, rt, cfg);
}
