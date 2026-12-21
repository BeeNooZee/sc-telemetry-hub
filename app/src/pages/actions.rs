//! "Actions": list and trigger game actions through the Telemetry API.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::time::Instant;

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
    /// Deck: last short status per action and when it arrived (key flash).
    flash: HashMap<String, (Instant, &'static str, Color32)>,
    /// Deck: actions were requested automatically once.
    deck_autoloaded: bool,
    /// Pinned action ids, in the order they were added.
    pub favorites: Vec<String>,
    /// `favorites` changed: the app saves them.
    pub favorites_dirty: bool,
    /// Deck: tapping a key pins it instead of sending the action.
    edit_favorites: bool,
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
            flash: HashMap::new(),
            deck_autoloaded: false,
            favorites: Vec::new(),
            favorites_dirty: false,
            edit_favorites: false,
            tx,
            rx,
        }
    }
}

/// Group title of the pinned actions.
const FAVORITES: &str = "Favoris";

impl ActionsUi {
    pub fn set_actions(&mut self, mut list: Vec<TriggerableAction>) {
        list.sort_by(|a, b| (&a.category, &a.action_name).cmp(&(&b.category, &b.action_name)));
        self.actions = list;
        self.loading = false;
        self.error = None;
    }

    fn is_favorite(&self, name: &str) -> bool {
        self.favorites.iter().any(|f| f == name)
    }

    fn toggle_favorite(&mut self, name: &str) {
        if self.is_favorite(name) {
            self.favorites.retain(|f| f != name);
        } else {
            self.favorites.push(name.to_string());
        }
        self.favorites_dirty = true;
    }

    /// Splits `list` into the pinned actions (in pin order) and the others.
    fn split_favorites(&self, list: Vec<TriggerableAction>) -> (Vec<TriggerableAction>, Vec<TriggerableAction>) {
        let rank = |a: &TriggerableAction| self.favorites.iter().position(|f| *f == a.action_name);
        let (mut fav, rest): (Vec<_>, Vec<_>) = list.into_iter().partition(|a| rank(a).is_some());
        fav.sort_by_key(|a| rank(a));
        (fav, rest)
    }

    fn poll(&mut self) {
        while let Ok(msg) = self.rx.try_recv() {
            match msg {
                Msg::Listed(Ok(list)) => self.set_actions(list),
                Msg::Listed(Err(e)) => {
                    self.loading = false;
                    self.error = Some(e);
                }
                Msg::Triggered { name, result } => {
                    self.pending.remove(&name);
                    let (short, short_c) = match &result {
                        Ok((status, _)) => short_status(*status),
                        Err(_) => ("ERREUR", theme::BAD),
                    };
                    self.flash.insert(name.clone(), (Instant::now(), short, short_c));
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
    let (fav, rest) = st.split_favorites(st.actions.clone());
    let matches = |a: &TriggerableAction| {
        needle.is_empty()
            || a.action_name.to_lowercase().contains(&needle)
            || a.category.to_lowercase().contains(&needle)
    };
    for a in rest {
        if matches(&a) {
            let cat = if a.category.is_empty() { "Sans catégorie".to_string() } else { a.category.clone() };
            groups.entry(cat).or_default().push(a);
        }
    }
    let fav: Vec<_> = fav.into_iter().filter(matches).collect();
    let mut groups: Vec<(String, Vec<TriggerableAction>)> = groups.into_iter().collect();
    if !fav.is_empty() {
        groups.insert(0, (FAVORITES.to_string(), fav));
    }
    let shown: usize = groups.iter().map(|(_, l)| l.len()).sum();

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
                st.collapsed = groups.iter().map(|(c, _)| c.clone()).collect();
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
                let fav = st.is_favorite(&a.action_name);
                let (r, resp) = ui.allocate_exact_size(Vec2::splat(20.0), Sense::click());
                paint_star(ui.painter(), r.center(), 7.5, fav, if resp.hovered() { theme::TEXT_BRIGHT } else { theme::WARN });
                if resp.on_hover_text(if fav { "Retirer des favoris" } else { "Ajouter aux favoris" }).clicked() {
                    st.toggle_favorite(&a.action_name);
                }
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


// ============================================================ Xeneon Edge deck

/// Hold durations offered on holdable keys (0 = simple pulse). Tapping the chip cycles them.
const HOLD_STEPS: [u32; 5] = [0, 500, 1000, 2000, 5000];
/// Strong colored flash after a result.
const FLASH_SECS: f32 = 1.2;
/// How long the short status text stays on a key.
const STATUS_SECS: f32 = 6.0;
const DECK_GAP: f32 = 12.0;
const GROUP_GAP: f32 = 24.0;
const BAND_GAP: f32 = 16.0;
const HEAD_H: f32 = 34.0;
const TOP_BAR_H: f32 = 46.0;

/// Short key text for a trigger status.
fn short_status(status: i32) -> (&'static str, Color32) {
    use sc_proto::TriggerGameActionStatus as S;
    match S::try_from(status) {
        Ok(S::Ok) => ("OK", theme::GOOD),
        Ok(S::UnknownAction) => ("INCONNUE", theme::BAD),
        Ok(S::MapInactive) => ("INACTIF ICI", theme::WARN),
        Ok(S::RateLimited) => ("TROP RAPIDE", theme::WARN),
        Ok(S::Failed) => ("ÉCHEC", theme::BAD),
        Ok(S::HoldNotAllowed) => ("MAINTIEN REFUSÉ", theme::BAD),
        Ok(S::Filtered) => ("BLOQUÉE", theme::WARN),
        _ => ("STATUT ?", theme::MUTED),
    }
}

#[derive(Clone, Copy)]
enum Icon {
    Gear,
    Lights,
    NightVision,
    Quantum,
    Ping,
    DoorOpen,
    DoorClose,
    Lock,
    Unlock,
    Power,
    Shields,
    Weapons,
    Target,
    Engines,
    Vtol,
    Mode,
    Ready,
    Decoy,
    Noise,
    Cruise,
    GForce,
    Generic,
}

/// Icon + short French label for an action id (heuristic, so unknown ids still look right).
fn key_meta(id: &str, category: &str) -> (Icon, String) {
    use Icon::*;
    let n = id.to_lowercase();
    let has = |s: &str| n.contains(s);
    let (icon, label) = if has("flightready") || has("flight_ready") {
        (Ready, "PRÊT AU VOL")
    } else if has("landing") || has("gear") {
        (Gear, "TRAIN")
    } else if has("vtol") {
        (Vtol, "VTOL")
    } else if has("light_amp") || has("night") {
        (NightVision, "VISION NOCT.")
    } else if has("light") {
        (Lights, "FEUX")
    } else if has("quantum") {
        (Quantum, "QUANTUM")
    } else if has("ping") || has("radar") || has("scan") {
        (Ping, "PING")
    } else if has("door") {
        if has("unlock") {
            (Unlock, "DÉVERROUILLER")
        } else if has("lock") {
            (Lock, "VERROUILLER")
        } else if has("close") {
            (DoorClose, "FERMER PORTES")
        } else {
            (DoorOpen, "OUVRIR PORTES")
        }
    } else if has("shield") {
        (Shields, "BOUCLIERS")
    } else if has("master_mode") {
        if has("scm") {
            (Mode, "MODE SCM")
        } else if has("nav") {
            (Mode, "MODE NAV")
        } else {
            (Mode, "MODE")
        }
    } else if has("decoy") || has("flare") {
        (Decoy, "LEURRES")
    } else if has("noise") || has("chaff") {
        (Noise, "BROUILLEUR")
    } else if has("power") && has("weapon") {
        (Weapons, "ALIM. ARMES")
    } else if has("power") && has("engine") {
        (Engines, "MOTEURS")
    } else if has("power") {
        (Power, "ALIMENTATION")
    } else if has("gimbal") {
        (Target, "GIMBAL")
    } else if has("weapon") && (has("preset") || has("cycle")) {
        (Weapons, "PRESET ARMES")
    } else if has("weapon") {
        (Weapons, "ARMES")
    } else if has("cruise") {
        (Cruise, "CROISIÈRE")
    } else if has("gmeter") {
        (GForce, "RAZ G-MAX")
    } else if has("gsafe") {
        (GForce, "G-SAFE")
    } else if has("_esp") {
        (Target, "ESP")
    } else {
        let c = category.to_lowercase();
        let icon = if c.contains("power") {
            Power
        } else if c.contains("weapon") {
            Weapons
        } else if c.contains("radar") {
            Ping
        } else if c.contains("quantum") {
            Quantum
        } else if c.contains("door") {
            DoorOpen
        } else if c.contains("countermeasure") {
            Decoy
        } else if c.contains("flight") {
            Vtol
        } else {
            Generic
        };
        return (icon, humanize(id));
    };
    (icon, label.to_string())
}

/// "v_toggle_something" -> "TOGGLE SOMETHING".
fn humanize(id: &str) -> String {
    let core = id.strip_prefix("v_").unwrap_or(id);
    core.replace('_', " ").trim().to_uppercase()
}

/// "Vehicle - Doors" -> "PORTES".
fn cat_label(cat: &str) -> String {
    let tail = cat.rsplit(" - ").next().unwrap_or(cat).trim();
    let fr = match tail.to_lowercase().as_str() {
        "" => "DIVERS",
        "power" => "ÉNERGIE",
        "flight" => "VOL",
        "master modes" => "MODES MAÎTRES",
        "quantum" => "QUANTIQUE",
        "general" => "GÉNÉRAL",
        "doors" => "PORTES",
        "radar" => "RADAR",
        "weapons" => "ARMES",
        "countermeasures" => "CONTRE-MESURES",
        _ => return tail.to_uppercase(),
    };
    fr.to_string()
}

/// Display order of the known categories (flight essentials first); unknown ones go last.
fn cat_rank(cat: &str) -> usize {
    const ORDER: [&str; 9] =
        ["power", "flight", "quantum", "master modes", "general", "doors", "radar", "weapons", "countermeasures"];
    let tail = cat.rsplit(" - ").next().unwrap_or(cat).trim().to_lowercase();
    ORDER.iter().position(|o| *o == tail).unwrap_or(ORDER.len())
}

fn cat_color(idx: usize) -> Color32 {
    [theme::PRIMARY, theme::ACCENT, theme::SHIELD][idx % 3]
}

/// Lays out text no wider than `max_w`: shrinks the font, then truncates with an ellipsis.
fn fit_galley(
    p: &egui::Painter,
    text: &str,
    font: fn(f32) -> egui::FontId,
    max_size: f32,
    min_size: f32,
    max_w: f32,
    color: Color32,
) -> std::sync::Arc<egui::Galley> {
    let mut size = max_size;
    loop {
        let g = p.layout_no_wrap(text.to_string(), font(size), color);
        if g.size().x <= max_w {
            return g;
        }
        if size <= min_size {
            let mut s: String = text.to_string();
            while s.chars().count() > 1 {
                s.pop();
                let g = p.layout_no_wrap(format!("{}…", s.trim_end()), font(size), color);
                if g.size().x <= max_w {
                    return g;
                }
            }
            return g;
        }
        size -= 1.0;
    }
}

fn paint_centered(p: &egui::Painter, g: std::sync::Arc<egui::Galley>, center: Pos2, color: Color32) {
    p.galley(center - g.size() / 2.0, g, color);
}

/// Points of an arc (degrees, screen space: 0 = right, 90 = down).
fn arc_pts(c: Pos2, r: f32, a0: f32, a1: f32) -> Vec<Pos2> {
    let n = (((a1 - a0).abs() / 8.0).ceil() as usize).max(2);
    (0..=n)
        .map(|k| {
            let a = (a0 + (a1 - a0) * k as f32 / n as f32).to_radians();
            c + Vec2::new(a.cos(), a.sin()) * r
        })
        .collect()
}

/// Sub-polyline of a closed polygon, from `start` (0..1 of the perimeter) over `len`.
fn perimeter_run(pts: &[Pos2], start: f32, len: f32) -> Vec<Pos2> {
    let n = pts.len();
    let seg: Vec<f32> = (0..n).map(|i| pts[i].distance(pts[(i + 1) % n])).collect();
    let total: f32 = seg.iter().sum();
    let point_at = |d: f32| -> Pos2 {
        let mut d = d.rem_euclid(total);
        for i in 0..n {
            if d <= seg[i] {
                return pts[i] + (pts[(i + 1) % n] - pts[i]) * (d / seg[i].max(0.001));
            }
            d -= seg[i];
        }
        pts[0]
    };
    let steps = 24;
    (0..=steps).map(|k| point_at((start + len * k as f32 / steps as f32) * total)).collect()
}

/// Vector icon centered on `c`, drawn in a `s`x`s` box.
fn paint_icon(p: &egui::Painter, icon: Icon, c: Pos2, s: f32, col: Color32) {
    let q = |x: f32, y: f32| c + Vec2::new(x * s, y * s);
    let w = (s * 0.06).max(2.0);
    let st = Stroke::new(w, col);
    let thin = Stroke::new((w * 0.6).max(1.2), col);
    let fill = alpha(col, 0.16);
    let line = |a: Pos2, b: Pos2| p.line_segment([a, b], st);
    let arrow_head = |tip: Pos2, dir: Vec2| {
        let d = dir.normalized() * s * 0.12;
        let n = Vec2::new(-d.y, d.x);
        p.add(Shape::line(vec![tip - d + n, tip, tip - d - n], st));
    };
    match icon {
        Icon::Gear => {
            line(q(0.0, -0.42), q(0.0, 0.08));
            line(q(0.0, -0.12), q(-0.26, -0.42));
            p.circle(q(0.0, 0.2), 0.2 * s, fill, st);
            p.circle_filled(q(0.0, 0.2), 0.06 * s, col);
            line(q(-0.42, 0.44), q(0.42, 0.44));
            arrow_head(q(0.3, 0.0), Vec2::new(0.0, 1.0));
            p.line_segment([q(0.3, -0.3), q(0.3, 0.0)], st);
        }
        Icon::Lights => {
            let mut d = arc_pts(q(-0.08, 0.0), 0.24 * s, 90.0, 270.0);
            d.push(d[0]);
            p.add(Shape::convex_polygon(d.clone(), fill, Stroke::NONE));
            p.add(Shape::line(d, st));
            for (k, y) in [-0.2_f32, 0.0, 0.2].iter().enumerate() {
                let len = if k == 1 { 0.42 } else { 0.36 };
                line(q(0.04, *y), q(0.04 + len, *y + 0.08));
            }
        }
        Icon::NightVision => {
            for x in [-0.2_f32, 0.2] {
                p.circle(q(x, 0.05), 0.16 * s, fill, st);
                p.circle_filled(q(x, 0.05), 0.05 * s, col);
            }
            line(q(-0.04, 0.0), q(0.04, 0.0));
            p.add(Shape::line(vec![q(-0.36, -0.06), q(-0.3, -0.3), q(0.3, -0.3), q(0.36, -0.06)], thin));
        }
        Icon::Quantum => {
            p.circle_stroke(c, 0.3 * s, st);
            p.circle_stroke(c, 0.42 * s, thin);
            p.circle_filled(c, 0.1 * s, col);
            for k in 0..4 {
                let a = (45.0 + 90.0 * k as f32).to_radians();
                let d = Vec2::new(a.cos(), a.sin());
                p.line_segment([c + d * 0.14 * s, c + d * 0.27 * s], thin);
            }
            for y in [-0.12_f32, 0.0, 0.12] {
                p.line_segment([q(-0.5, y), q(-0.33, y)], thin);
            }
        }
        Icon::Ping => {
            let o = q(0.0, 0.3);
            p.circle_filled(o, 0.07 * s, col);
            for (k, r) in [0.2_f32, 0.38, 0.56].iter().enumerate() {
                let stroke = Stroke::new(w, alpha(col, 1.0 - k as f32 * 0.25));
                p.add(Shape::line(arc_pts(o, r * s, -140.0, -40.0), stroke));
            }
        }
        Icon::DoorOpen | Icon::DoorClose => {
            let frame = Rect::from_min_max(q(-0.26, -0.4), q(0.26, 0.42));
            p.rect_stroke(frame, 0.0, st, egui::StrokeKind::Middle);
            if matches!(icon, Icon::DoorOpen) {
                let panel = vec![q(-0.26, -0.4), q(0.06, -0.3), q(0.06, 0.32), q(-0.26, 0.42)];
                p.add(Shape::convex_polygon(panel.clone(), fill, Stroke::NONE));
                p.add(Shape::closed_line(panel, st));
                p.circle_filled(q(0.0, 0.02), 0.035 * s, col);
            } else {
                p.rect_filled(frame.shrink(w), 0.0, fill);
                line(q(0.0, -0.4), q(0.0, 0.42));
                for sx in [-1.0_f32, 1.0] {
                    p.add(Shape::line(
                        vec![q(sx * 0.18, -0.08), q(sx * 0.08, 0.0), q(sx * 0.18, 0.08)],
                        thin,
                    ));
                }
            }
        }
        Icon::Lock | Icon::Unlock => {
            let body = Rect::from_min_max(q(-0.26, -0.04), q(0.26, 0.38));
            p.rect(body, 2.0, fill, st, egui::StrokeKind::Middle);
            let lift = if matches!(icon, Icon::Unlock) { -0.12 } else { 0.0 };
            let mut sh = vec![q(-0.15, -0.04 + if lift < 0.0 { lift } else { 0.0 })];
            sh.extend(arc_pts(q(0.0, -0.18 + lift), 0.15 * s, 180.0, 360.0));
            sh.push(q(0.15, -0.04 + lift));
            if lift < 0.0 {
                // Open shackle: only the left leg reaches the body.
                sh[0] = q(-0.15, -0.04);
            }
            p.add(Shape::line(sh, st));
            p.circle_filled(q(0.0, 0.12), 0.045 * s, col);
            line(q(0.0, 0.14), q(0.0, 0.25));
        }
        Icon::Power => {
            p.add(Shape::line(arc_pts(c, 0.32 * s, -55.0, 235.0), st));
            line(q(0.0, -0.44), q(0.0, -0.06));
        }
        Icon::Shields => {
            let shield = |k: f32| {
                vec![q(0.0, -0.42 * k), q(0.34 * k, -0.3 * k), q(0.3 * k, 0.1 * k), q(0.0, 0.42 * k), q(-0.3 * k, 0.1 * k), q(-0.34 * k, -0.3 * k)]
            };
            p.add(Shape::convex_polygon(shield(1.0), fill, Stroke::NONE));
            p.add(Shape::closed_line(shield(1.0), st));
            p.add(Shape::closed_line(shield(0.62), thin));
        }
        Icon::Weapons => {
            p.circle_stroke(c, 0.26 * s, st);
            for (dx, dy) in [(1.0_f32, 0.0_f32), (-1.0, 0.0), (0.0, 1.0), (0.0, -1.0)] {
                line(q(dx * 0.14, dy * 0.14), q(dx * 0.44, dy * 0.44));
            }
            p.circle_filled(c, 0.04 * s, col);
        }
        Icon::Target => {
            for k in 0..12 {
                let a0 = k as f32 * 30.0;
                p.add(Shape::line(arc_pts(c, 0.36 * s, a0, a0 + 18.0), thin));
            }
            let d = vec![q(0.0, -0.2), q(0.2, 0.0), q(0.0, 0.2), q(-0.2, 0.0)];
            p.add(Shape::convex_polygon(d.clone(), fill, Stroke::NONE));
            p.add(Shape::closed_line(d, st));
            p.circle_filled(c, 0.04 * s, col);
        }
        Icon::Engines => {
            let noz = vec![q(-0.18, -0.4), q(0.18, -0.4), q(0.3, 0.04), q(-0.3, 0.04)];
            p.add(Shape::convex_polygon(noz.clone(), fill, Stroke::NONE));
            p.add(Shape::closed_line(noz, st));
            line(q(-0.12, 0.14), q(-0.16, 0.34));
            line(q(0.0, 0.14), q(0.0, 0.46));
            line(q(0.12, 0.14), q(0.16, 0.34));
        }
        Icon::Vtol => {
            line(q(-0.42, 0.0), q(0.42, 0.0));
            for x in [-0.32_f32, 0.32] {
                p.circle(q(x, 0.0), 0.08 * s, fill, st);
            }
            line(q(0.0, -0.08), q(0.0, -0.42));
            arrow_head(q(0.0, -0.44), Vec2::new(0.0, -1.0));
            line(q(0.0, 0.08), q(0.0, 0.42));
            arrow_head(q(0.0, 0.44), Vec2::new(0.0, 1.0));
        }
        Icon::Mode => {
            let r = 0.32 * s;
            p.add(Shape::line(arc_pts(c, r, 200.0, 340.0), st));
            p.add(Shape::line(arc_pts(c, r, 20.0, 160.0), st));
            let tip = |deg: f32, dir: f32| {
                let a = deg.to_radians();
                let pos = c + Vec2::new(a.cos(), a.sin()) * r;
                arrow_head(pos, Vec2::new(-a.sin(), a.cos()) * dir);
            };
            tip(340.0, 1.0);
            tip(160.0, 1.0);
            let d = vec![q(0.0, -0.12), q(0.12, 0.0), q(0.0, 0.12), q(-0.12, 0.0)];
            p.add(Shape::convex_polygon(d, col, Stroke::NONE));
        }
        Icon::Ready => {
            p.circle(c, 0.36 * s, fill, st);
            p.add(Shape::line(vec![q(-0.17, 0.0), q(-0.04, 0.14), q(0.19, -0.14)], Stroke::new(w * 1.3, col)));
        }
        Icon::Decoy => {
            let o = q(0.0, 0.38);
            for (x, y) in [(-0.32_f32, -0.22_f32), (0.0, -0.4), (0.32, -0.22)] {
                let end = q(x, y);
                let mid = q(x * 0.4, 0.05);
                p.add(Shape::line(vec![o, mid, end], thin));
                p.circle_filled(end, 0.07 * s, col);
                p.circle_filled(end, 0.12 * s, alpha(col, 0.25));
            }
        }
        Icon::Noise => {
            let amps = [0.08_f32, 0.22, 0.12, 0.34, 0.18, 0.3, 0.1, 0.2, 0.06];
            let pts: Vec<Pos2> = amps
                .iter()
                .enumerate()
                .map(|(k, a)| q(-0.4 + k as f32 * 0.1, if k % 2 == 0 { -a } else { *a }))
                .collect();
            p.add(Shape::line(pts, st));
            line(q(-0.46, 0.0), q(-0.4, 0.0));
            line(q(0.4, 0.0), q(0.46, 0.0));
        }
        Icon::Cruise => {
            p.add(Shape::line(arc_pts(q(0.0, 0.08), 0.38 * s, 150.0, 390.0), st));
            for k in 0..7 {
                let a = (150.0 + k as f32 * 40.0).to_radians();
                let d = Vec2::new(a.cos(), a.sin());
                p.line_segment([q(0.0, 0.08) + d * 0.28 * s, q(0.0, 0.08) + d * 0.34 * s], thin);
            }
            let a = (-50.0_f32).to_radians();
            line(q(0.0, 0.08), q(0.0, 0.08) + Vec2::new(a.cos(), a.sin()) * 0.3 * s);
            p.circle_filled(q(0.0, 0.08), 0.06 * s, col);
        }
        Icon::GForce => {
            p.add(Shape::line(arc_pts(c, 0.38 * s, 120.0, 420.0), thin));
            p.text(c, Align2::CENTER_CENTER, "G", theme::font_display(s * 0.42), col);
        }
        Icon::Generic => {
            let hex: Vec<Pos2> = (0..6)
                .map(|k| {
                    let a = (k as f32 * 60.0 + 30.0).to_radians();
                    c + Vec2::new(a.cos(), a.sin()) * 0.34 * s
                })
                .collect();
            p.add(Shape::convex_polygon(hex.clone(), fill, Stroke::NONE));
            p.add(Shape::closed_line(hex, st));
            p.circle_filled(c, 0.08 * s, col);
        }
    }
}

/// Five-pointed star, filled or outlined.
fn paint_star(p: &egui::Painter, c: Pos2, r: f32, filled: bool, color: Color32) {
    let pts: Vec<Pos2> = (0..10)
        .map(|k| {
            let a = (k as f32 * 36.0 - 90.0).to_radians();
            c + Vec2::new(a.cos(), a.sin()) * if k % 2 == 0 { r } else { r * 0.45 }
        })
        .collect();
    if filled {
        // The star is not convex: fill it as a fan around its center.
        let mut m = egui::Mesh::default();
        m.colored_vertex(c, color);
        for q in &pts {
            m.colored_vertex(*q, color);
        }
        for k in 0..10 {
            m.add_triangle(0, 1 + k, 1 + (k + 1) % 10);
        }
        p.add(Shape::mesh(m));
    }
    p.add(Shape::closed_line(pts, Stroke::new(1.3, color)));
}

/// Grid plan: block origin (relative), columns, rows; plus total height.
struct DeckPlan {
    blocks: Vec<(Vec2, usize, usize)>,
    key: Vec2,
    height: f32,
}

fn plan_deck(counts: &[usize], width: f32, key: Vec2, rows: usize) -> DeckPlan {
    let max_cols = (((width + DECK_GAP) / (key.x + DECK_GAP)).floor() as usize).max(1);
    let band_h = HEAD_H + rows as f32 * (key.y + DECK_GAP) - DECK_GAP;
    let (mut x, mut y) = (0.0_f32, 0.0_f32);
    let mut blocks = Vec::with_capacity(counts.len());
    for &n in counts {
        let cols = n.div_ceil(rows).clamp(1, max_cols);
        let r = n.div_ceil(cols).max(1);
        let bw = cols as f32 * (key.x + DECK_GAP) - DECK_GAP;
        if x > 0.0 && x + bw > width + 0.5 {
            x = 0.0;
            y += band_h + BAND_GAP;
        }
        blocks.push((Vec2::new(x, y), cols, r));
        x += bw + GROUP_GAP;
    }
    DeckPlan { blocks, key, height: y + band_h }
}

/// Picks the biggest key size that fits the area without scrolling (or the smallest one, scrolled).
fn choose_plan(counts: &[usize], area: Vec2, wide: bool) -> DeckPlan {
    let (max_s, min_s) = if wide { (184.0, 120.0) } else { (170.0, 120.0) };
    let rows_for = |s: f32| (((area.y - HEAD_H + DECK_GAP) / (s + DECK_GAP)).floor() as usize).max(1);
    let mut s = max_s;
    while s >= min_s {
        for rows in (1..=rows_for(s)).rev() {
            let plan = plan_deck(counts, area.x, Vec2::splat(s), rows);
            if plan.height <= area.y {
                // Widen keys a little to use leftover width (keeps the grid of each band).
                let mut k = 1.35_f32;
                let mut band: BTreeMap<i32, (usize, usize)> = BTreeMap::new();
                for (o, cols, _) in &plan.blocks {
                    let e = band.entry(o.y as i32).or_default();
                    e.0 += cols;
                    e.1 += 1;
                }
                for (cols, groups) in band.values() {
                    let fixed = (*cols - *groups) as f32 * DECK_GAP + (*groups as f32 - 1.0) * GROUP_GAP;
                    k = k.min((area.x - fixed - 1.0) / (*cols as f32 * s));
                }
                let k = k.max(1.0);
                let widened = plan_deck(counts, area.x, Vec2::new(s * k, s), rows);
                return if widened.blocks.iter().zip(&plan.blocks).all(|(a, b)| a.0.y == b.0.y) { widened } else { plan };
            }
        }
        s -= 4.0;
    }
    let s = if wide { min_s } else { 150.0 };
    plan_deck(counts, area.x, Vec2::splat(s), rows_for(s).min(if wide { 99 } else { 2 }))
}

/// Xeneon Edge touch deck: big Stream-Deck-like buttons for game actions.
pub fn show_deck(ui: &mut Ui, st: &mut ActionsUi, rt: &tokio::runtime::Runtime, cfg: &ClientConfig) {
    st.poll();
    if !st.deck_autoloaded && st.actions.is_empty() && !st.loading && st.error.is_none() {
        st.deck_autoloaded = true;
        load(ui, st, rt, cfg);
    }

    let mut do_load = deck_top_bar(ui, st);
    if st.actions.is_empty() {
        st.edit_favorites = false;
    }
    ui.add_space(8.0);

    if st.actions.is_empty() {
        do_load |= deck_empty(ui, st);
    } else if let Some((name, hold)) = deck_grid(ui, st) {
        trigger(ui, st, rt, cfg, &name, hold);
    }
    if do_load && !st.loading {
        load(ui, st, rt, cfg);
    }
}

/// Title, counters, requirement hint and the (re)load button. Returns true to (re)load.
fn deck_top_bar(ui: &mut Ui, st: &mut ActionsUi) -> bool {
    let mut do_load = false;
    let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), TOP_BAR_H), Sense::hover());
    let mut bar = ui.new_child(egui::UiBuilder::new().max_rect(rect).layout(egui::Layout::left_to_right(egui::Align::Center)));
    let ui = &mut bar;
    ui.spacing_mut().item_spacing.x = 14.0;
    {
        let p = ui.painter();
        theme::horizontal_gradient(p, rect, alpha(theme::PRIMARY, 0.10), Color32::TRANSPARENT);
        p.line_segment([rect.left_bottom(), rect.right_bottom()], Stroke::new(1.0, alpha(theme::LINE_BRIGHT, 0.6)));
        p.rect_filled(Rect::from_min_size(rect.left_top(), Vec2::new(4.0, rect.height())), 0.0, theme::PRIMARY);
    }
    ui.add_space(10.0);
    ui.label(
        RichText::new("DECK DE COMMANDES")
            .font(theme::font_display(17.0))
            .color(theme::TEXT_BRIGHT)
            .extra_letter_spacing(1.5),
    );
    ui.label(RichText::new("ACT-DECK").font(theme::font_mono(13.0)).color(alpha(theme::PRIMARY, 0.7)));
    if !st.actions.is_empty() {
        let cats: HashSet<&str> = st.actions.iter().map(|a| a.category.as_str()).collect();
        let holds = st.actions.iter().filter(|a| a.holdable).count();
        ui.add_space(10.0);
        for (n, cap, c) in [
            (st.actions.len(), "ACTIONS", theme::PRIMARY),
            (cats.len(), "CATÉGORIES", theme::ACCENT),
            (holds, "MAINTIEN", theme::VIOLET),
        ] {
            ui.label(RichText::new(n.to_string()).font(theme::font_mono(20.0)).color(c));
            ui.label(RichText::new(cap).font(theme::font_bold(13.0)).color(theme::MUTED).extra_letter_spacing(1.0));
            ui.add_space(6.0);
        }
        // Last result.
        if let Some((name, (at, txt, c))) = st.flash.iter().max_by_key(|(_, (at, _, _))| *at) {
            let age = at.elapsed().as_secs_f32();
            if age < 30.0 {
                let a = if age < FLASH_SECS { 1.0 } else { 0.75 };
                ui.add_space(10.0);
                ui.label(RichText::new("DERNIÈRE").font(theme::font_bold(13.0)).color(theme::MUTED).extra_letter_spacing(1.0));
                let cat = st.actions.iter().find(|x| &x.action_name == name).map(|x| x.category.as_str()).unwrap_or("");
                ui.label(RichText::new(key_meta(name, cat).1).font(theme::font_bold(16.0)).color(alpha(theme::TEXT_BRIGHT, a)));
                ui.label(RichText::new(*txt).font(theme::font_bold(16.0)).color(alpha(*c, a)));
            }
        }
    }
    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
        ui.spacing_mut().item_spacing.x = 10.0;
        let label = if st.actions.is_empty() { "Charger" } else { "Recharger" };
        if big_button(ui, label, theme::PRIMARY, !st.loading).clicked() {
            do_load = true;
        }
        if !st.actions.is_empty() {
            let (label, c) = if st.edit_favorites { ("Terminer", theme::GOOD) } else { ("Favoris", theme::WARN) };
            if big_button(ui, label, c, true).clicked() {
                st.edit_favorites = !st.edit_favorites;
            }
        }
        ui.add_space(8.0);
        if st.edit_favorites {
            ui.label(
                RichText::new("TOUCHEZ LES ACTIONS À ÉPINGLER · AUCUNE N'EST ENVOYÉE")
                    .font(theme::font_bold(15.0))
                    .color(theme::WARN),
            );
            return;
        }
        widgets::pill(ui, "Game Telemetry Actions = Oui", theme::ACCENT);
        ui.label(RichText::new("REQUIS").font(theme::font_bold(13.0)).color(theme::MUTED).extra_letter_spacing(1.0));
        if st.loading && !st.actions.is_empty() {
            ui.add_space(8.0);
            ui.label(RichText::new("SYNCHRO…").font(theme::font_bold(13.0)).color(theme::WARN));
            scan_loader(ui, 120.0, theme::WARN);
        } else if let (Some(e), false) = (&st.error, st.actions.is_empty()) {
            ui.add_space(8.0);
            ui.add(egui::Label::new(RichText::new(format!("Échec du rechargement : {e}")).color(theme::BAD)).truncate());
        }
    });
    do_load
}

/// The key grid. Returns the action to trigger, if a key was tapped.
fn deck_grid(ui: &mut Ui, st: &mut ActionsUi) -> Option<(String, Option<u32>)> {
    // While pinning, keys stay in place instead of jumping to the favorites group.
    let (fav, rest) =
        if st.edit_favorites { (Vec::new(), st.actions.clone()) } else { st.split_favorites(st.actions.clone()) };
    let mut groups: BTreeMap<String, Vec<TriggerableAction>> = BTreeMap::new();
    for a in rest {
        groups.entry(a.category.clone()).or_default().push(a);
    }
    let mut groups: Vec<(String, Vec<TriggerableAction>)> = groups.into_iter().collect();
    groups.sort_by_key(|(cat, _)| cat_rank(cat));
    let has_fav = !fav.is_empty();
    if has_fav {
        groups.insert(0, (FAVORITES.to_string(), fav));
    }
    let counts: Vec<usize> = groups.iter().map(|(_, l)| l.len()).collect();
    let area = Vec2::new(ui.available_width() - 4.0, ui.available_height() - 2.0);
    let plan = choose_plan(&counts, area, widgets::is_wide(ui));

    let mut fire = None;
    let mut draw = |ui: &mut Ui, st: &mut ActionsUi| {
        let (rect, _) = ui.allocate_exact_size(Vec2::new(area.x, plan.height), Sense::hover());
        let key = plan.key;
        for (gi, ((cat, list), (origin, cols, rows))) in groups.iter().zip(&plan.blocks).enumerate() {
            let color = match gi {
                0 if has_fav => theme::WARN,
                _ => cat_color(gi - usize::from(has_fav)),
            };
            let o = rect.left_top() + *origin;
            let bw = *cols as f32 * (key.x + DECK_GAP) - DECK_GAP;
            deck_group_header(ui, Rect::from_min_size(o, Vec2::new(bw, HEAD_H - 8.0)), cat, list.len(), color);
            for (i, a) in list.iter().enumerate() {
                // Column-major fill: groups read top to bottom, then left to right.
                let (c, r) = (i / rows, i % rows);
                let min = o + Vec2::new(c as f32 * (key.x + DECK_GAP), HEAD_H + r as f32 * (key.y + DECK_GAP));
                if let Some(f) = deck_key(ui, Rect::from_min_size(min, key), a, color, st) {
                    fire = Some(f);
                }
            }
        }
    };
    if plan.height <= area.y {
        draw(ui, st);
    } else {
        egui::ScrollArea::vertical()
            .id_salt("deck_scroll")
            .auto_shrink([false, false])
            .show(ui, |ui| draw(ui, st));
    }
    fire
}

fn deck_group_header(ui: &Ui, rect: Rect, cat: &str, n: usize, color: Color32) {
    let p = ui.painter();
    theme::horizontal_gradient(p, rect, alpha(color, 0.22), alpha(color, 0.02));
    p.rect_filled(Rect::from_min_size(rect.left_top(), Vec2::new(4.0, rect.height())), 0.0, color);
    p.line_segment([rect.left_bottom(), rect.right_bottom()], Stroke::new(1.0, alpha(color, 0.5)));
    let cnt = p.text(
        Pos2::new(rect.right() - 8.0, rect.center().y),
        Align2::RIGHT_CENTER,
        n.to_string(),
        theme::font_mono(15.0),
        alpha(color, 0.85),
    );
    let label = cat_label(cat);
    let max_w = cnt.left() - rect.left() - 24.0;
    // Orbitron draws "0" like a slashed O: digits get the bold face instead.
    let g = if label.chars().any(|c| c.is_ascii_digit()) {
        fit_galley(p, &label, theme::font_bold, 16.0, 12.0, max_w, theme::TEXT_BRIGHT)
    } else {
        fit_galley(p, &label, theme::font_display, 13.0, 10.0, max_w, theme::TEXT_BRIGHT)
    };
    p.galley(Pos2::new(rect.left() + 12.0, rect.center().y - g.size().y / 2.0), g, theme::TEXT_BRIGHT);
}

/// One touch key. Returns `Some((name, hold))` when tapped.
fn deck_key(ui: &Ui, rect: Rect, a: &TriggerableAction, color: Color32, st: &mut ActionsUi) -> Option<(String, Option<u32>)> {
    let name = a.action_name.as_str();
    let id = egui::Id::unique(("deck_key", name));
    let resp = ui.interact(rect, id, Sense::click());
    let chip = a.holdable.then(|| {
        let w = (rect.width() * 0.42).clamp(64.0, 96.0);
        Rect::from_min_size(Pos2::new(rect.right() - w - 6.0, rect.top() + 6.0), Vec2::new(w, 48.0))
    });
    let chip_resp = chip.map(|r| ui.interact(r, id.with("hold"), Sense::click()));

    let t = ui.input(|i| i.time);
    let busy = st.pending.contains(name);
    let flash = st
        .flash
        .get(name)
        .map(|(at, txt, c)| (at.elapsed().as_secs_f32(), *txt, *c))
        .filter(|(e, _, _)| *e < STATUS_SECS);
    if busy || flash.is_some() {
        ui.ctx().request_repaint_after(std::time::Duration::from_millis(30));
    }
    let chip_down = chip_resp.as_ref().is_some_and(|r| r.is_pointer_button_down_on());
    let pressed = resp.is_pointer_button_down_on() && !chip_down;
    let hovered = resp.hovered() || chip_resp.as_ref().is_some_and(|r| r.hovered());

    // ---- interaction
    let mut fire = None;
    let in_chip = |pos: Option<Pos2>| chip.zip(pos).is_some_and(|(r, p)| r.contains(p));
    let mut cycle = chip_resp.as_ref().is_some_and(|r| r.clicked());
    if st.edit_favorites {
        if resp.clicked() || cycle {
            st.toggle_favorite(name);
        }
        cycle = false;
    } else if resp.clicked() {
        if in_chip(resp.interact_pointer_pos()) {
            cycle = true;
        } else if !busy {
            let hold = if a.holdable { st.hold_ms.get(name).copied().filter(|v| *v > 0) } else { None };
            fire = Some((name.to_string(), hold));
        }
    }
    if cycle {
        let cur = st.hold_ms.get(name).copied().unwrap_or(0);
        let next = HOLD_STEPS.iter().copied().find(|v| *v > cur).unwrap_or(0);
        st.hold_ms.insert(name.to_string(), next);
    }
    if hovered {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }

    // ---- paint
    let p = ui.painter();
    let cut = (rect.height() * 0.11).clamp(12.0, 22.0);
    let pts = widgets::chamfer(rect, cut);
    let fresh = flash.map(|(e, _, c)| (c, (1.0 - e / FLASH_SECS).max(0.0)));
    let state_col = if busy {
        theme::WARN
    } else if let Some((_, _, c)) = flash {
        c
    } else {
        color
    };
    let pulse = theme::pulse(t, 1.6);

    // Outer glow (pressed, sending, fresh result).
    let glow = if pressed {
        0.55
    } else if busy {
        0.18 + 0.2 * pulse
    } else {
        fresh.map(|(_, f)| 0.5 * f).unwrap_or(0.0)
    };
    if glow > 0.0 {
        let g = widgets::chamfer(rect.expand(4.0), cut + 2.0);
        p.add(Shape::closed_line(g.clone(), Stroke::new(8.0, alpha(state_col, glow * 0.35))));
        p.add(Shape::closed_line(g, Stroke::new(2.0, alpha(state_col, glow))));
    }
    // Body.
    let body = Color32::from_rgba_premultiplied(5, 12, 22, 235);
    p.add(Shape::convex_polygon(pts.clone(), body, Stroke::NONE));
    let tint = if pressed {
        0.34
    } else if busy {
        0.10 + 0.06 * pulse
    } else if let Some((_, f)) = fresh.filter(|(_, f)| *f > 0.0) {
        0.08 + 0.38 * f
    } else if hovered {
        0.12
    } else {
        0.06
    };
    p.add(Shape::convex_polygon(pts.clone(), alpha(state_col, tint), Stroke::NONE));
    // Top sheen.
    let sheen = Rect::from_min_max(rect.left_top() + Vec2::new(cut, 1.0), Pos2::new(rect.right() - 1.0, rect.top() + rect.height() * 0.35));
    theme::vertical_gradient(p, sheen, alpha(Color32::WHITE, 0.035), Color32::TRANSPARENT);
    let border = if pressed || hovered || busy || fresh.is_some_and(|(_, f)| f > 0.0) { 0.95 } else { 0.45 };
    p.add(Shape::closed_line(pts.clone(), Stroke::new(1.3, alpha(state_col, border))));
    p.add(Shape::line_segment([pts[5], pts[0]], Stroke::new(3.0, state_col)));
    p.add(Shape::line_segment([pts[2], pts[3]], Stroke::new(3.0, state_col)));
    let l = 14.0;
    let s = Stroke::new(1.6, alpha(state_col, 0.8));
    let lb = rect.left_bottom();
    p.add(Shape::line(vec![lb + Vec2::new(0.0, -l), lb, lb + Vec2::new(l, 0.0)], s));
    if chip.is_none() {
        let rt = rect.right_top();
        p.add(Shape::line(vec![rt + Vec2::new(-l, 0.0), rt, rt + Vec2::new(0.0, l)], s));
    }
    // Sending: a comet running around the key.
    if busy {
        let run = perimeter_run(&pts, (t * 0.9).fract() as f32, 0.22);
        p.add(Shape::line(run, Stroke::new(3.0, theme::WARN)));
    }

    // Status LED (top-left, inside the cut).
    let led_c = rect.left_top() + Vec2::new(cut + 10.0, 14.0);
    let led_col = if busy { alpha(theme::WARN, 0.4 + 0.6 * pulse) } else { flash.map(|(_, _, c)| c).unwrap_or(theme::OFF) };
    p.circle_filled(led_c, 7.0, alpha(led_col, 0.2));
    p.circle_filled(led_c, 4.0, led_col);

    let fav = st.is_favorite(name);
    if fav || st.edit_favorites {
        paint_star(p, led_c + Vec2::new(20.0, 0.0), 8.0, fav, theme::WARN);
    }

    // Icon + label + footer.
    let (icon, label) = key_meta(name, &a.category);
    let h = rect.height();
    let icon_col = if pressed { theme::TEXT_BRIGHT } else if let Some((c, f)) = fresh.filter(|(_, f)| *f > 0.0) { color.lerp_to_gamma(c, f) } else { color };
    // Holdable keys: icon shifted left so the hold chip keeps its corner.
    let icon_x = chip.map(|c| (rect.left() + c.left()) / 2.0 + 4.0).unwrap_or(rect.center().x);
    let icon_c = Pos2::new(icon_x, rect.top() + h * 0.38);
    let icon_s = h * 0.36;
    p.circle_filled(icon_c, icon_s * 0.62, alpha(icon_col, 0.05));
    paint_icon(p, icon, icon_c, icon_s, icon_col);
    let max_w = rect.width() - 20.0;
    let g = fit_galley(p, &label, theme::font_bold, (h * 0.12).clamp(15.0, 22.0), 12.0, max_w, theme::TEXT_BRIGHT);
    paint_centered(p, g, Pos2::new(rect.center().x, rect.top() + h * 0.70), theme::TEXT_BRIGHT);

    let foot_y = rect.bottom() - h * 0.12;
    if busy {
        let dots = ".".repeat(((t * 3.0) as usize) % 4);
        p.text(
            Pos2::new(rect.center().x - 26.0, foot_y),
            Align2::LEFT_CENTER,
            format!("ENVOI{dots}"),
            theme::font_bold(15.0),
            theme::WARN,
        );
    } else if let Some((e, txt, c)) = flash {
        let fade = if e > STATUS_SECS - 1.0 { STATUS_SECS - e } else { 1.0 };
        let band = Rect::from_center_size(Pos2::new(rect.center().x, foot_y), Vec2::new(rect.width() - 2.0 * cut, 22.0));
        p.rect_filled(band, 0.0, alpha(c, 0.16 * fade));
        let g = fit_galley(p, txt, theme::font_bold, 15.0, 11.0, band.width() - 8.0, c);
        paint_centered(p, g, band.center(), alpha(c, fade));
    } else {
        let g = fit_galley(p, name, theme::font_mono, 11.5, 9.0, max_w - 12.0, theme::MUTED);
        paint_centered(p, g, Pos2::new(rect.center().x, foot_y), alpha(theme::MUTED, 0.85));
    }

    // Hold chip (top-right): "MAINTIEN" + duration, tap to cycle.
    if let (Some(cr), Some(cresp)) = (chip, &chip_resp) {
        let v = st.hold_ms.get(name).copied().unwrap_or(0);
        let on = v > 0;
        let cpts = widgets::chamfer(cr, 8.0);
        let fill = if chip_down {
            alpha(theme::VIOLET, 0.45)
        } else if on {
            alpha(theme::VIOLET, 0.26)
        } else if cresp.hovered() {
            alpha(theme::VIOLET, 0.16)
        } else {
            alpha(theme::VIOLET, 0.08)
        };
        p.add(Shape::convex_polygon(cpts.clone(), fill, Stroke::NONE));
        p.add(Shape::closed_line(cpts, Stroke::new(1.2, alpha(theme::VIOLET, if on { 1.0 } else { 0.7 }))));
        p.text(
            Pos2::new(cr.center().x, cr.top() + 11.0),
            Align2::CENTER_CENTER,
            "MAINTIEN",
            theme::font_bold(11.5),
            alpha(theme::VIOLET, 0.9),
        );
        let txt = match v {
            0 => "IMPULSION".to_string(),
            v if v % 1000 == 0 => format!("{} s", v / 1000),
            v => format!("{:.1} s", v as f32 / 1000.0),
        };
        p.text(
            Pos2::new(cr.center().x, cr.top() + 28.0),
            Align2::CENTER_CENTER,
            txt,
            theme::font_mono(if on { 17.0 } else { 13.0 }),
            if on { theme::TEXT_BRIGHT } else { theme::VIOLET },
        );
        // Step segments: which of the durations is selected.
        let n = HOLD_STEPS.len() - 1;
        let sw = (cr.width() - 20.0 - (n as f32 - 1.0) * 3.0) / n as f32;
        for k in 0..n {
            let sel = HOLD_STEPS[k + 1] <= v && v > 0;
            let r = Rect::from_min_size(Pos2::new(cr.left() + 10.0 + k as f32 * (sw + 3.0), cr.bottom() - 7.0), Vec2::new(sw, 3.0));
            p.rect_filled(r, 0.0, alpha(theme::VIOLET, if sel { 1.0 } else { 0.25 }));
        }
    }
    fire
}

/// Empty / loading / error state sized for the wide screen. Returns true when "load" is tapped.
fn deck_empty(ui: &mut Ui, st: &ActionsUi) -> bool {
    let avail = ui.available_size();
    let wide = avail.x >= 1900.0;
    let h = if wide { avail.y - 4.0 } else { avail.y.max(860.0) };
    let mut clicked = false;
    let mut body = |ui: &mut Ui| {
        let (rect, _) = ui.allocate_exact_size(Vec2::new(avail.x - 4.0, h), Sense::hover());
        let t = ui.input(|i| i.time);
        ui.ctx().request_repaint_after(std::time::Duration::from_millis(40));
        let p = ui.painter_at(rect);

        // Ghost deck in the background, with a slow scan.
        let gk = 150.0;
        let cols = ((rect.width() + DECK_GAP) / (gk + DECK_GAP)).floor() as usize;
        let rows = ((rect.height() + DECK_GAP) / (gk + DECK_GAP)).floor().max(1.0) as usize;
        let ox = rect.left() + (rect.width() - (cols as f32 * (gk + DECK_GAP) - DECK_GAP)) / 2.0;
        let oy = rect.top() + (rect.height() - (rows as f32 * (gk + DECK_GAP) - DECK_GAP)) / 2.0;
        let scan = ((t * 0.25).fract() as f32) * (cols as f32 + 6.0) - 3.0;
        for c in 0..cols {
            for r in 0..rows {
                let kr = Rect::from_min_size(Pos2::new(ox + c as f32 * (gk + DECK_GAP), oy + r as f32 * (gk + DECK_GAP)), Vec2::splat(gk));
                let d = (c as f32 - scan).abs();
                let a = 0.07 + 0.12 * (1.0 - d / 3.0).max(0.0);
                p.add(Shape::closed_line(widgets::chamfer(kr, 14.0), Stroke::new(1.0, alpha(theme::LINE_BRIGHT, a))));
            }
        }

        // Zones.
        let (key_r, info_r, req_r) = if wide {
            let total = 460.0 + 60.0 + 760.0 + 60.0 + 640.0;
            let x0 = rect.center().x - total / 2.0;
            let kh = (rect.height() - 120.0).clamp(260.0, 380.0);
            let cy = rect.center().y;
            (
                Rect::from_center_size(Pos2::new(x0 + 230.0, cy), Vec2::new(460.0, kh)),
                Rect::from_min_size(Pos2::new(x0 + 520.0, cy - kh / 2.0), Vec2::new(760.0, kh)),
                Rect::from_min_size(Pos2::new(x0 + 1340.0, cy - kh / 2.0), Vec2::new(640.0, kh)),
            )
        } else {
            let w = (rect.width() - 40.0).min(760.0);
            let x = rect.center().x - w / 2.0;
            (
                Rect::from_min_size(Pos2::new(rect.center().x - 230.0, rect.top() + 20.0), Vec2::new(460.0, 300.0)),
                Rect::from_min_size(Pos2::new(x, rect.top() + 340.0), Vec2::new(w, 220.0)),
                Rect::from_min_size(Pos2::new(x, rect.top() + 580.0), Vec2::new(w, 270.0)),
            )
        };

        // Backplates for readability.
        for r in [info_r, req_r] {
            p.extend(widgets::paint_plate(r, 14.0, Color32::from_rgba_premultiplied(4, 10, 19, 225), theme::LINE, theme::PRIMARY_DIM));
        }

        // ---- big key
        let enabled = !st.loading;
        let resp = ui.interact(key_r, egui::Id::unique("deck_load_key"), if enabled { Sense::click() } else { Sense::hover() });
        if resp.clicked() {
            clicked = true;
        }
        let pressed = enabled && resp.is_pointer_button_down_on();
        let hovered = enabled && resp.hovered();
        if hovered {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        let col = if st.loading {
            theme::WARN
        } else if st.error.is_some() {
            theme::BAD
        } else {
            theme::PRIMARY
        };
        let pts = widgets::chamfer(key_r, 30.0);
        let pulse = theme::pulse(t, 0.6);
        let g = widgets::chamfer(key_r.expand(6.0), 33.0);
        p.add(Shape::closed_line(g.clone(), Stroke::new(12.0, alpha(col, if pressed { 0.3 } else { 0.06 + 0.08 * pulse }))));
        p.add(Shape::closed_line(g, Stroke::new(1.5, alpha(col, 0.35 + 0.3 * pulse))));
        p.add(Shape::convex_polygon(pts.clone(), Color32::from_rgba_premultiplied(5, 12, 22, 240), Stroke::NONE));
        p.add(Shape::convex_polygon(pts.clone(), alpha(col, if pressed { 0.36 } else if hovered { 0.16 } else { 0.08 }), Stroke::NONE));
        p.add(Shape::closed_line(pts.clone(), Stroke::new(2.0, col)));
        p.add(Shape::line_segment([pts[5], pts[0]], Stroke::new(5.0, col)));
        p.add(Shape::line_segment([pts[2], pts[3]], Stroke::new(5.0, col)));
        if st.loading {
            p.add(Shape::line(perimeter_run(&pts, (t * 0.6).fract() as f32, 0.25), Stroke::new(4.0, col)));
        }
        let ic = Pos2::new(key_r.center().x, key_r.top() + key_r.height() * 0.40);
        let is = key_r.height() * 0.42;
        if st.loading {
            spinner_ring(ui, Rect::from_center_size(ic, Vec2::splat(is)), t, col);
        } else {
            // Bolt in a hexagon socket.
            let hex: Vec<Pos2> = (0..6)
                .map(|k| {
                    let a = (k as f32 * 60.0 + 30.0).to_radians();
                    ic + Vec2::new(a.cos(), a.sin()) * is * 0.5
                })
                .collect();
            p.add(Shape::convex_polygon(hex.clone(), alpha(col, 0.08), Stroke::new(2.0, alpha(col, 0.8))));
            let k = is / 48.0;
            let bolt: Vec<Pos2> = [(4.0, -24.0), (-12.0, 4.0), (0.0, 4.0), (-4.0, 24.0), (12.0, -4.0), (0.0, -4.0)]
                .iter()
                .map(|(x, y)| ic + Vec2::new(x * k, y * k))
                .collect();
            p.add(Shape::closed_line(bolt.clone(), Stroke::new(8.0, alpha(theme::ACCENT, 0.15 + 0.15 * pulse))));
            p.add(Shape::closed_line(bolt, Stroke::new(2.5, theme::ACCENT)));
        }
        let (l1, l2) = if st.loading {
            ("CHARGEMENT…", "interrogation du jeu")
        } else if st.error.is_some() {
            ("RÉESSAYER", "toucher pour relancer")
        } else {
            ("CHARGER LES ACTIONS", "toucher pour interroger le jeu")
        };
        p.text(
            Pos2::new(key_r.center().x, key_r.top() + key_r.height() * 0.76),
            Align2::CENTER_CENTER,
            l1,
            theme::font_display(24.0),
            if hovered { theme::TEXT_BRIGHT } else { col },
        );
        p.text(
            Pos2::new(key_r.center().x, key_r.top() + key_r.height() * 0.76 + 32.0),
            Align2::CENTER_CENTER,
            l2.to_uppercase(),
            theme::font_bold(15.0),
            theme::MUTED,
        );

        // ---- info zone
        let x = info_r.left() + 32.0;
        let wrap = info_r.width() - 64.0;
        let mut y = info_r.top() + 36.0;
        let (title, tcol) = if st.loading {
            (format!("TRANSMISSION EN COURS{}", ".".repeat(((t * 3.0) as usize) % 4)), theme::WARN)
        } else if st.error.is_some() {
            ("LIAISON IMPOSSIBLE".to_string(), theme::BAD)
        } else {
            ("AUCUNE ACTION CHARGÉE".to_string(), theme::TEXT_BRIGHT)
        };
        p.text(Pos2::new(x, y), Align2::LEFT_CENTER, "ÉTAT DU DECK", theme::font_bold(14.0), alpha(theme::PRIMARY, 0.8));
        y += 36.0;
        p.text(Pos2::new(x, y), Align2::LEFT_CENTER, title, theme::font_display(24.0), tcol);
        y += 40.0;
        let msg = if st.loading {
            "Récupération de la liste des actions déclenchables auprès du jeu. Les touches apparaîtront ici, \
             groupées par catégorie."
        } else if st.error.is_some() {
            "Le jeu n'a pas répondu à la demande. Vérifiez qu'il est lancé, que la liaison télémétrie est \
             active et que les actions de jeu sont autorisées."
        } else {
            "Touchez « Charger les actions » pour interroger le jeu : chaque action déclenchable devient une \
             grande touche, prête à être utilisée en vol."
        };
        let g = p.layout(msg.to_string(), theme::font_body(19.0), theme::TEXT, wrap);
        let gh = g.size().y;
        p.galley(Pos2::new(x, y - 10.0), g, theme::TEXT);
        y += gh + 8.0;
        if let Some(e) = &st.error {
            let g = p.layout(e.clone(), theme::font_mono(15.0), theme::BAD, wrap - 24.0);
            let r = Rect::from_min_size(Pos2::new(x, y), Vec2::new(wrap, g.size().y + 16.0));
            p.rect_filled(r, 0.0, alpha(theme::BAD, 0.08));
            p.rect_filled(Rect::from_min_size(r.left_top(), Vec2::new(3.0, r.height())), 0.0, theme::BAD);
            p.galley(Pos2::new(x + 14.0, y + 8.0), g, theme::BAD);
        } else if st.loading {
            let w = wrap.min(520.0);
            let n = (w / 12.0) as usize;
            let head = (t * 22.0) % (n as f64 + 8.0);
            for i in 0..n {
                let d = head - i as f64;
                let a = if (0.0..8.0).contains(&d) { 1.0 - d as f32 / 8.0 } else { 0.0 };
                let bx = x + i as f32 * 12.0;
                let pts = vec![Pos2::new(bx, y + 14.0), Pos2::new(bx + 4.0, y), Pos2::new(bx + 10.0, y), Pos2::new(bx + 6.0, y + 14.0)];
                p.add(Shape::convex_polygon(pts, theme::OFF.lerp_to_gamma(theme::WARN, a), Stroke::NONE));
            }
        }

        // ---- requirements zone
        let x = req_r.left() + 32.0;
        let w = req_r.width() - 64.0;
        let mut y = req_r.top() + 36.0;
        p.text(Pos2::new(x, y), Align2::LEFT_CENTER, "PRÉREQUIS", theme::font_bold(14.0), alpha(theme::ACCENT, 0.9));
        y += 30.0;
        let steps: [(&str, &str); 3] = [
            ("JEU LANCÉ ET CONNECTÉ", "Star Citizen en cours, personnage en jeu"),
            ("LIAISON TÉLÉMÉTRIE ACTIVE", "Connexion établie dans l'onglet Réglages"),
            ("GAME TELEMETRY ACTIONS = OUI", "Options > Comms, FOIP, VR & Head Tracking"),
        ];
        let sh = ((req_r.bottom() - 56.0 - y) / 3.0 - 10.0).clamp(46.0, 70.0);
        for (k, (a, b)) in steps.iter().enumerate() {
            let r = Rect::from_min_size(Pos2::new(x, y), Vec2::new(w, sh));
            let c = if k == 2 { theme::ACCENT } else { theme::PRIMARY };
            p.extend(widgets::paint_plate(r, 10.0, alpha(c, 0.06), alpha(c, 0.4), c));
            p.text(Pos2::new(r.left() + 26.0, r.center().y), Align2::CENTER_CENTER, format!("{}", k + 1), theme::font_mono(24.0), c);
            p.text(Pos2::new(r.left() + 54.0, r.center().y - 10.0), Align2::LEFT_CENTER, *a, theme::font_bold(18.0), theme::TEXT_BRIGHT);
            p.text(Pos2::new(r.left() + 54.0, r.center().y + 12.0), Align2::LEFT_CENTER, *b, theme::font_body(15.0), theme::MUTED);
            y += sh + 10.0;
        }
        p.text(
            Pos2::new(x, req_r.bottom() - 30.0),
            Align2::LEFT_CENTER,
            "Les actions de combat sont exclues par le jeu.",
            theme::font_body(15.5),
            alpha(theme::BAD, 0.85),
        );
    };
    if h <= avail.y {
        body(ui);
    } else {
        egui::ScrollArea::vertical().id_salt("deck_empty_scroll").auto_shrink([false, false]).show(ui, body);
    }
    clicked
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui_kittest::Harness;

    type State = (ActionsUi, Vec<String>);

    fn deck() -> Harness<'static, State> {
        let mut st = ActionsUi::default();
        st.set_actions(sc_mock::actions::triggerable_actions());
        Harness::builder()
            .with_size(Vec2::new(2560.0, 600.0))
            .with_context_setup(theme::apply)
            .build_ui_state(
                |ui, (st, fired): &mut State| {
                    if let Some((name, _)) = deck_grid(ui, st) {
                        fired.push(name);
                    }
                },
                (st, Vec::new()),
            )
    }

    /// Taps the first key of the grid.
    fn tap(h: &mut Harness<'static, State>) {
        let pos = Pos2::new(90.0, HEAD_H + 90.0);
        for pressed in [true, false] {
            h.event(egui::Event::PointerMoved(pos));
            h.event(egui::Event::PointerButton {
                pos,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: Default::default(),
            });
            h.step();
        }
    }

    #[test]
    fn pinning_never_sends_an_action() {
        let mut h = deck();
        h.step();
        h.state_mut().0.edit_favorites = true;
        h.step();
        tap(&mut h);
        assert!(h.state().1.is_empty());
        assert_eq!(h.state().0.favorites.len(), 1);
        assert!(h.state().0.favorites_dirty);
        tap(&mut h);
        assert!(h.state().1.is_empty());
        assert!(h.state().0.favorites.is_empty());
        // Back to normal: the same tap sends the action.
        h.state_mut().0.edit_favorites = false;
        h.step();
        tap(&mut h);
        assert_eq!(h.state().1.len(), 1);
    }

    #[test]
    fn favorites_come_first_in_pin_order_and_only_once() {
        let mut st = ActionsUi::default();
        let list = sc_mock::actions::triggerable_actions();
        let (a, b) = (list[5].action_name.clone(), list[2].action_name.clone());
        st.toggle_favorite(&a);
        st.toggle_favorite("no_longer_in_the_game");
        st.toggle_favorite(&b);
        let n = list.len();
        let (fav, rest) = st.split_favorites(list);
        assert_eq!(fav.iter().map(|x| x.action_name.as_str()).collect::<Vec<_>>(), [a.as_str(), b.as_str()]);
        assert_eq!(rest.len(), n - 2);
    }
}
