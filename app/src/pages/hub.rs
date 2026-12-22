//! "Mon hub": pages composed by the player, mixing information modules and action keys.
//!
//! One tap on a key sends one game action. While editing, taps only select modules: nothing
//! is ever sent, and no module sends anything by itself.

use std::time::Instant;

use egui::{Align2, Color32, Painter, Pos2, Rect, RichText, Sense, Shape, Stroke, Ui, Vec2};
use sc_core::hub::{pack, HubContext, HubItem, HubModule, HubPage, INFO_MODULES};
use sc_core::i18n::tr;
use sc_core::{trf, AlertSeverity, TelemetryState};
use sc_proto::{QuantumTravelState, VehicleComponentDeploymentState, VehicleMasterMode};

use super::actions::{self, ActionsUi};
use super::checklists::ChecklistsUi;
use super::earnings::GoalView;
use super::edge_hud::{
    caps, countdown, distance_parts, labeled_bar, ratio_of, seg_bar, sparkline, speed_parts, tag, text, value_unit, wrapped,
};
use super::journal::{kind_color, search_field, touch_button};
use crate::theme::{self, alpha};
use crate::{data, fmt, widgets};

const GAP: f32 = 8.0;
/// Height of a grid row when the page scrolls.
const CELL_H: f32 = 104.0;
const MAX_PAGES: usize = 8;

#[derive(Default)]
pub struct HubUi {
    page: usize,
    edit: bool,
    selected: Option<usize>,
    search: String,
    confirm_delete: bool,
}

impl HubUi {
    /// The situation changed: opens the page made for it. A page being edited stays.
    pub fn follow(&mut self, context: HubContext, pages: &[HubPage]) {
        if let (false, Some(i)) = (self.edit, context.page(pages)) {
            self.page = i;
        }
    }

    /// Edit mode with a module selected (screenshots).
    pub fn edit_for_display(&mut self) {
        self.edit = true;
        self.selected = Some(1);
    }
}

/// What the modules read, and the two things a tap may change (actions, checklists).
pub struct HubData<'a> {
    pub state: &'a mut TelemetryState,
    pub checklists: &'a mut ChecklistsUi,
    pub actions: &'a mut ActionsUi,
    pub goal: GoalView,
    pub rt: &'a tokio::runtime::Runtime,
    pub client: sc_client::ClientConfig,
}

pub fn show(ui: &mut Ui, pages: &mut Vec<HubPage>, st: &mut HubUi, d: &mut HubData) {
    if pages.is_empty() {
        pages.push(HubPage { id: 0, name: "Hub".into(), when: None, items: Vec::new() });
    }
    st.page = st.page.min(pages.len() - 1);
    d.actions.autoload(ui.ctx(), d.rt, &d.client);

    top_bar(ui, pages, st);
    let page = &mut pages[st.page];
    if st.selected.is_some_and(|i| i >= page.items.len()) {
        st.selected = None;
    }
    if st.edit {
        ui.add_space(6.0);
        selection_bar(ui, page, st);
    }
    ui.add_space(8.0);

    let area = ui.available_rect_before_wrap();
    if st.edit {
        let side = 340.0_f32.min(area.width() * 0.4);
        let palette = Rect::from_min_max(Pos2::new(area.right() - side, area.top()), area.max);
        let rest = Rect::from_min_max(area.min, Pos2::new(palette.left() - 12.0, area.bottom()));
        ui.scope_builder(egui::UiBuilder::new().max_rect(rest), |ui| grid(ui, page, st, d));
        ui.scope_builder(egui::UiBuilder::new().max_rect(palette), |ui| palette_panel(ui, page, st, d));
        ui.allocate_rect(area, Sense::hover());
    } else {
        grid(ui, page, st, d);
    }
}

// ============================================================ bars

fn top_bar(ui: &mut Ui, pages: &mut Vec<HubPage>, st: &mut HubUi) {
    let h = Vec2::new(0.0, 38.0);
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 8.0;
        for (i, p) in pages.iter().enumerate() {
            let on = i == st.page;
            let name = if p.name.trim().is_empty() { "—" } else { p.name.as_str() };
            let c = if on { theme::primary() } else { theme::muted() };
            if touch_button(ui, name, c, h).clicked() && !on {
                st.page = i;
                st.selected = None;
                st.confirm_delete = false;
            }
        }
        if st.edit && pages.len() < MAX_PAGES && touch_button(ui, tr("+ Page"), theme::good(), h).clicked() {
            pages.push(HubPage { id: 0, name: format!("Hub {}", pages.len() + 1), when: None, items: Vec::new() });
            st.page = pages.len() - 1;
            st.selected = None;
            st.confirm_delete = false;
        }
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            let (label, c) = if st.edit { (tr("Terminer"), theme::good()) } else { (tr("Modifier"), theme::accent()) };
            if touch_button(ui, label, c, h).clicked() {
                st.edit = !st.edit;
                st.selected = None;
                st.confirm_delete = false;
            }
            if !st.edit {
                return;
            }
            if pages.len() > 1 {
                let label = if st.confirm_delete { tr("Confirmer la suppression") } else { tr("Supprimer la page") };
                if touch_button(ui, label, theme::bad(), h).clicked() {
                    if st.confirm_delete {
                        pages.remove(st.page);
                        st.page = st.page.min(pages.len() - 1);
                        st.selected = None;
                    }
                    st.confirm_delete = !st.confirm_delete;
                }
            }
            if let Some(p) = pages.get_mut(st.page) {
                let label = trf!("Auto : {}", "Auto: {}", p.when.map_or(tr("jamais"), |c| c.label()));
                let c = if p.when.is_some() { theme::primary() } else { theme::muted() };
                let hint = tr("Ouvre cette page toute seule dans la situation choisie. Seul l'affichage change.");
                if touch_button(ui, &label, c, h).on_hover_text(hint).clicked() {
                    let next = p.when.map_or(0, |c| HubContext::ALL.iter().position(|x| *x == c).map_or(0, |i| i + 1));
                    p.when = HubContext::ALL.get(next).copied();
                }
                ui.add(
                    egui::TextEdit::singleline(&mut p.name)
                        .char_limit(18)
                        .font(theme::font_bold(16.0))
                        .hint_text(tr("Nom de la page"))
                        .desired_width(150.0),
                );
            }
        });
    });
}

fn selection_bar(ui: &mut Ui, page: &mut HubPage, st: &mut HubUi) {
    let h = Vec2::new(44.0, 38.0);
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = Vec2::new(8.0, 6.0);
        let Some(i) = st.selected else {
            ui.add_sized(
                [ui.available_width(), h.y],
                egui::Label::new(
                    RichText::new(tr("Touchez un module pour le régler, glissez-le pour le déplacer. Aucune action n'est envoyée pendant la modification."))
                        .color(theme::muted()),
                ),
            );
            return;
        };
        let name = item_name(&page.items[i].module);
        ui.label(RichText::new(name.to_uppercase()).font(theme::font_bold(16.0)).color(theme::text_bright()));
        if touch_button(ui, "<", theme::primary(), h).clicked() && i > 0 {
            page.items.swap(i, i - 1);
            st.selected = Some(i - 1);
        }
        if touch_button(ui, ">", theme::primary(), h).clicked() && i + 1 < page.items.len() {
            page.items.swap(i, i + 1);
            st.selected = Some(i + 1);
        }
        for (label, dw, dh) in [
            (tr("Largeur -"), -1, 0),
            (tr("Largeur +"), 1, 0),
            (tr("Hauteur -"), 0, -1),
            (tr("Hauteur +"), 0, 1),
        ] {
            if touch_button(ui, label, theme::accent(), h).clicked() {
                if let Some(it) = st.selected.and_then(|i| page.items.get_mut(i)) {
                    it.resize(dw, dh);
                }
            }
        }
        if touch_button(ui, tr("Retirer"), theme::bad(), h).clicked() {
            page.items.remove(st.selected.unwrap_or(i));
            st.selected = None;
        }
    });
}

fn item_name(m: &HubModule) -> String {
    match m {
        HubModule::Action(id) => actions::action_label(id, ""),
        HubModule::Checklist(n) if !n.is_empty() => format!("Checklist · {n}"),
        m => m.title().to_string(),
    }
}

/// Everything that can be added: information, checklists, then the actions of the game.
fn palette_panel(ui: &mut Ui, page: &mut HubPage, st: &mut HubUi, d: &mut HubData) {
    let bg = ui.max_rect();
    ui.painter().extend(widgets::paint_plate(bg, 12.0, theme::panel(), theme::line(), theme::accent()));
    ui.scope_builder(egui::UiBuilder::new().max_rect(bg.shrink(12.0)), |ui| {
        let w = ui.available_width();
        search_field(ui, &mut st.search, tr("module ou action"), w);
        ui.add_space(6.0);
        let needle = st.search.trim().to_lowercase();
        let mut add: Option<HubModule> = None;
        egui::ScrollArea::vertical().id_salt("hub_palette").auto_shrink([false, false]).show(ui, |ui| {
            let mut group = |ui: &mut Ui, title: &str, list: Vec<(HubModule, String)>| {
                let list: Vec<_> = list
                    .into_iter()
                    .filter(|(m, n)| {
                        let id = if let HubModule::Action(id) = m { id.as_str() } else { "" };
                        needle.is_empty() || n.to_lowercase().contains(&needle) || id.to_lowercase().contains(&needle)
                    })
                    .collect();
                if list.is_empty() {
                    return;
                }
                widgets::section(ui, title);
                for (m, n) in list {
                    let used = page.items.iter().any(|i| i.module == m);
                    if palette_row(ui, &n, used) && !used {
                        add = Some(m);
                    }
                }
                ui.add_space(8.0);
            };
            group(ui, tr("Informations"), INFO_MODULES.iter().map(|m| (m.clone(), m.title().to_string())).collect());
            let lists = d.checklists.store.lists.iter();
            group(ui, "Checklists", lists.map(|l| (HubModule::Checklist(l.name.clone()), l.name.clone())).collect());
            for (cat, list) in actions::by_category(d.actions.list()) {
                let list = list.into_iter().map(|(id, label)| (HubModule::Action(id), label)).collect();
                group(ui, &format!("Actions · {cat}"), list);
            }
            if d.actions.list().is_empty() {
                widgets::section(ui, "Actions");
                let msg = if d.actions.loading() {
                    tr("Récupération de la liste des actions déclenchables…")
                } else {
                    tr("La liste des actions vient du jeu : lancez-le, connectez-vous, puis rechargez.")
                };
                ui.label(RichText::new(msg).color(theme::muted()));
                if !d.actions.loading() && touch_button(ui, tr("Charger les actions"), theme::primary(), Vec2::ZERO).clicked() {
                    d.actions.reload(ui.ctx(), d.rt, &d.client);
                }
            }
        });
        if let Some(m) = add {
            page.items.push(HubItem::new(m));
            st.selected = Some(page.items.len() - 1);
        }
    });
}

fn palette_row(ui: &mut Ui, name: &str, used: bool) -> bool {
    let (r, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width() - 8.0, 34.0), Sense::click());
    if !ui.is_rect_visible(r) {
        return false;
    }
    let hot = resp.hovered() && !used;
    let p = ui.painter();
    theme::horizontal_gradient(p, r, alpha(theme::primary(), if hot { 0.18 } else { 0.06 }), Color32::TRANSPARENT);
    let c = if used { theme::muted() } else { theme::text_bright() };
    text(p, Pos2::new(r.left() + 10.0, r.center().y), Align2::LEFT_CENTER, name, theme::font_bold(15.0), c, r.width() - 80.0);
    let (mark, mc) = if used { (tr("AJOUTÉ"), theme::muted()) } else { ("+", theme::good()) };
    let size = if used { 12.0 } else { 22.0 };
    text(p, Pos2::new(r.right() - 8.0, r.center().y), Align2::RIGHT_CENTER, mark, theme::font_bold(size), mc, 70.0);
    if hot {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    resp.clicked()
}

// ============================================================ grid

fn grid(ui: &mut Ui, page: &mut HubPage, st: &mut HubUi, d: &mut HubData) {
    let area = ui.available_rect_before_wrap();
    if page.items.is_empty() {
        let msg = if st.edit { tr("Page vide : ajoutez des modules depuis la liste.") } else { tr("Page vide : touchez Modifier pour ajouter des modules.") };
        widgets::placeholder(ui, msg);
        return;
    }
    let wide = widgets::is_wide(ui);
    let w = area.width() - 10.0;
    let min_w = if wide { 148.0 } else { 134.0 };
    let cols = (((w + GAP) / (min_w + GAP)).floor() as usize).max(2);
    let cw = (w + GAP) / cols as f32 - GAP;
    let sizes: Vec<_> = page.items.iter().map(|i| (i.w as usize, i.h as usize)).collect();
    let (cells, rows) = pack(&sizes, cols);
    // On the Xeneon Edge the rows share the screen height, so nothing is cut at the bottom.
    let fit = (area.height() + GAP) / ((area.height() + GAP) / (CELL_H + GAP)).round().max(1.0) - GAP;
    let ch = if wide { fit } else { CELL_H };
    let height = rows as f32 * (ch + GAP) - GAP;

    let mut fire = None;
    egui::ScrollArea::vertical().id_salt("hub_grid").auto_shrink([false, false]).max_width(area.width()).show(ui, |ui| {
        let (rect, _) = ui.allocate_exact_size(Vec2::new(w, height), Sense::hover());
        let place = |i: usize| {
            let ((c, r), (iw, ih)) = (cells[i], sizes[i]);
            let (iw, ih) = (iw.clamp(1, cols) as f32, ih.max(1) as f32);
            let min = rect.min + Vec2::new(c as f32 * (cw + GAP), r as f32 * (ch + GAP));
            Rect::from_min_size(min, Vec2::new(iw * (cw + GAP) - GAP, ih * (ch + GAP) - GAP))
        };
        let mut moved = None;
        for i in 0..page.items.len() {
            let r = place(i);
            if !ui.is_rect_visible(r) && !st.edit {
                continue;
            }
            match &page.items[i].module {
                HubModule::Action(id) => {
                    if let Some(f) = actions::hub_key(ui, r, id, !st.edit, d.actions) {
                        fire = Some(f);
                    }
                }
                HubModule::Checklist(name) => checklist_module(ui, r, name, !st.edit, d.checklists),
                m => info_module(&ui.painter_at(r), r, m, d),
            }
            if !st.edit {
                continue;
            }
            let resp = ui.interact(r, ui.scope_id().with(("hub_item", i)), Sense::click_and_drag());
            if resp.clicked() || resp.drag_started() {
                st.selected = Some(i);
            }
            let sel = st.selected == Some(i);
            let p = ui.painter();
            let c = if sel { theme::accent() } else { theme::line_bright() };
            p.rect_filled(r, 0.0, alpha(theme::bg_deep(), if sel { 0.15 } else { 0.4 }));
            p.rect_stroke(r, 0.0, Stroke::new(if sel { 2.5 } else { 1.0 }, c), egui::StrokeKind::Inside);
            if resp.hovered() {
                ui.ctx().set_cursor_icon(egui::CursorIcon::Grab);
            }
            if let Some(pos) = resp.interact_pointer_pos().filter(|_| resp.dragged() || resp.drag_stopped()) {
                let target = (0..page.items.len()).find(|j| *j != i && place(*j).contains(pos));
                if let Some(t) = target {
                    let tr = place(t);
                    p.rect_filled(tr, 0.0, alpha(theme::accent(), 0.25));
                    if resp.drag_stopped() {
                        moved = Some((i, t));
                    }
                }
                p.circle_filled(pos, 9.0, alpha(theme::accent(), 0.8));
            }
        }
        if let Some((from, to)) = moved {
            let it = page.items.remove(from);
            page.items.insert(to, it);
            st.selected = Some(to);
        }
    });
    if let Some(f) = fire {
        actions::send(ui.ctx(), d.actions, d.rt, &d.client, f);
    }
}

/// Module plate with a thin title strip. Returns the content rect.
fn plate(p: &Painter, r: Rect, title: &str, accent: Color32) -> Rect {
    p.extend(widgets::paint_plate(r, 11.0, theme::panel(), theme::line(), accent));
    let y = r.top() + 16.0;
    let c = Pos2::new(r.left() + 19.0, y);
    let d = |x: f32, y: f32| c + Vec2::new(x, y);
    p.add(Shape::convex_polygon(vec![d(0.0, -4.5), d(4.0, 0.0), d(0.0, 4.5), d(-4.0, 0.0)], accent, Stroke::NONE));
    caps(p, Pos2::new(r.left() + 29.0, y), Align2::LEFT_CENTER, title, 13.5, theme::text_bright());
    let line = Rect::from_min_size(Pos2::new(r.left() + 12.0, r.top() + 29.0), Vec2::new(r.width() - 24.0, 1.0));
    theme::horizontal_gradient(p, line, alpha(accent, 0.8), Color32::TRANSPARENT);
    Rect::from_min_max(Pos2::new(r.left() + 14.0, r.top() + 36.0), Pos2::new(r.right() - 14.0, r.bottom() - 10.0))
}

fn dim(p: &Painter, r: Rect, s: &str) {
    p.text(r.center(), Align2::CENTER_CENTER, s.to_uppercase(), theme::font_bold(15.0), alpha(theme::muted(), 0.8));
}

/// Caption on the left, value on the right.
fn row(p: &Painter, r: Rect, y: f32, cap: &str, val: &str, c: Color32) {
    let vr = text(p, Pos2::new(r.right(), y), Align2::RIGHT_CENTER, val, theme::font_mono(17.0), c, r.width() * 0.66);
    text(p, Pos2::new(r.left(), y), Align2::LEFT_CENTER, &cap.to_uppercase(), theme::font_bold(13.0), theme::muted(), vr.left() - r.left() - 6.0);
}

/// Rows spread over the height of `r`; the ones that do not fit are left out.
fn rows(p: &Painter, r: Rect, list: &[(&str, String, Color32)]) {
    let step = (r.height() / list.len().max(1) as f32).clamp(22.0, 34.0);
    for (i, (cap, val, c)) in list.iter().enumerate() {
        let y = r.top() + (i as f32 + 0.5) * step;
        if y + 9.0 > r.bottom() + 2.0 {
            break;
        }
        row(p, r, y, cap, val, *c);
    }
}

fn bars(p: &Painter, r: Rect, list: &[(&str, Option<f32>, Color32)]) {
    let step = (r.height() / list.len().max(1) as f32).clamp(46.0, 70.0);
    for (i, (cap, v, c)) in list.iter().enumerate() {
        let y = r.top() + i as f32 * step - 4.0;
        if y + 44.0 > r.bottom() + 6.0 {
            break;
        }
        match v {
            Some(v) => labeled_bar(p, r.left(), r.right(), y, cap, &format!("{:.0}", v * 100.0), "%", *v, *c),
            None => labeled_bar(p, r.left(), r.right(), y, cap, "—", "", 0.0, theme::muted()),
        };
    }
}

/// Chart in what is left under `y`, when it is worth it.
fn chart(p: &Painter, r: Rect, y: f32, h: &sc_core::History, c: Color32) {
    let s = Rect::from_min_max(Pos2::new(r.left(), y), r.max);
    if s.height() > 22.0 {
        sparkline(p, s, h, c);
    }
}

fn gain_color(n: i64) -> Color32 {
    match n {
        n if n < 0 => theme::bad(),
        0 => theme::text(),
        _ => theme::good(),
    }
}

fn info_module(p: &Painter, r: Rect, m: &HubModule, d: &HubData) {
    let s = &*d.state;
    let (v, inst) = (data::vehicle(s), data::instruments(s));
    let accent = crate::remote::view::module_color(m);
    let c = plate(p, r, m.title(), accent);
    let big = (c.height() * 0.3).clamp(30.0, 84.0);
    let needs_ship = matches!(
        m,
        HubModule::Speed | HubModule::Altitude | HubModule::Defense | HubModule::Fuel | HubModule::Systems | HubModule::Quantum
    );
    if needs_ship && v.is_none() {
        dim(p, c, tr("Pas de véhicule"));
        return;
    }
    match m {
        HubModule::Speed => {
            let Some(i) = inst else { return dim(p, c, tr("Indisponible")) };
            let (val, unit) = speed_parts(i.speed);
            let y = c.top() + big * 0.55;
            value_unit(p, Pos2::new(c.left(), y), Align2::LEFT_CENTER, &val, big, unit, theme::text_bright(), theme::muted());
            let g = i.g_meter.as_ref().map(|g| format!("{:.1} g", g.current)).unwrap_or_default();
            text(p, Pos2::new(c.right(), y - big * 0.2), Align2::RIGHT_CENTER, &g, theme::font_mono(17.0), theme::accent(), 80.0);
            let boost = i.boost.as_ref().map(|b| b.reserves).unwrap_or(0.0);
            let y = c.top() + big * 1.15;
            seg_bar(p, Rect::from_min_size(Pos2::new(c.left(), y), Vec2::new(c.width(), 8.0)), boost, theme::accent(), 24);
            caps(p, Pos2::new(c.left(), y + 18.0), Align2::LEFT_CENTER, "Boost", 12.0, theme::muted());
            chart(p, c, y + 30.0, &s.speed, theme::primary());
        }
        HubModule::Altitude => {
            let Some(i) = inst else { return dim(p, c, tr("Indisponible")) };
            let (val, unit) = distance_parts(f64::from(i.altitude.unwrap_or(i.radar_altitude)));
            value_unit(p, Pos2::new(c.left(), c.top() + big * 0.55), Align2::LEFT_CENTER, &val, big, unit, theme::text_bright(), theme::muted());
            let y = c.top() + big * 1.1;
            row(p, c, y + 10.0, tr("Altitude radar"), &fmt::fmt_distance(i.radar_altitude.into()), theme::text());
            row(p, c, y + 32.0, tr("Vitesse verticale"), &format!("{:+.0} m/s", i.vertical_speed_indicator), theme::text());
            chart(p, c, y + 48.0, &s.altitude, theme::primary());
        }
        HubModule::Defense => {
            let shields = v.and_then(|v| v.shields.as_ref()).map(|x| x.level);
            let hull = v.and_then(|v| v.health);
            let sc = shields.map_or(theme::muted(), |x| if x < 0.25 { theme::bad() } else { theme::shield() });
            let two = Rect::from_min_size(c.min, Vec2::new(c.width(), 104.0_f32.min(c.height())));
            bars(p, two, &[(tr("Boucliers"), shields, sc), (tr("Coque"), hull, hull.map_or(theme::muted(), theme::ratio_color))]);
            chart(p, c, two.bottom() + 6.0, &s.shields, theme::shield());
        }
        HubModule::Fuel => {
            let h = inst.map(|i| i.hydrogen_fuel);
            let q = inst.and_then(|i| i.quantum_fuel);
            let b = inst.and_then(|i| i.boost.as_ref()).map(|b| b.reserves);
            let col = |x: Option<f32>| x.map_or(theme::muted(), theme::ratio_color);
            bars(p, c, &[(tr("Hydrogène"), h, col(h)), (tr("Carburant QT"), q, col(q)), ("Boost", b, theme::accent())]);
        }
        HubModule::Systems => systems(p, c, s),
        HubModule::Quantum => quantum(p, c, s),
        HubModule::Vitals => {
            let vit = data::actor(s).and_then(|a| a.vitals.as_ref());
            let Some(vit) = vit else { return dim(p, c, tr("Aucun personnage")) };
            let (h, o) = (ratio_of(vit.health.as_ref()), ratio_of(vit.oxygen.as_ref()));
            let col = |x: Option<f32>| x.map_or(theme::muted(), theme::ratio_color);
            let top = Rect::from_min_size(c.min, Vec2::new(c.width(), 98.0));
            bars(p, top, &[(tr("Santé"), h, col(h)), (tr("Oxygène"), o, theme::shield())]);
            let pct = |g| ratio_of(g).map_or("—".into(), |x| format!("{:.0} %", x * 100.0));
            let low = Rect::from_min_max(Pos2::new(c.left(), top.bottom() + 2.0), c.max);
            rows(
                p,
                low,
                &[
                    (tr("Pouls"), format!("{:.0} bpm", vit.heart_rate), theme::good()),
                    (tr("Faim"), pct(vit.hunger.as_ref()), theme::text()),
                    (tr("Soif"), pct(vit.thirst.as_ref()), theme::text()),
                    (
                        tr("Température"),
                        vit.body_temperature.as_ref().map_or("—".into(), |t| format!("{:.1} °C", t.current)),
                        theme::text(),
                    ),
                ],
            );
        }
        HubModule::Location => {
            let Some(l) = data::location(s) else { return dim(p, c, tr("Position inconnue")) };
            let here = l.hierarchy.last().map(data::location_name).unwrap_or("—");
            let a = wrapped(p, c.min, here, theme::font_bold(24.0), theme::primary(), c.width(), 2);
            let b = wrapped(p, Pos2::new(c.left(), a.bottom() + 2.0), &data::breadcrumb(l), theme::font_mono(13.0), theme::muted(), c.width(), 2);
            let jur = l.jurisdiction.as_ref().map(data::location_name).unwrap_or(tr("Hors juridiction"));
            text(p, Pos2::new(c.left(), b.bottom() + 14.0), Align2::LEFT_CENTER, jur, theme::font_bold(16.0), theme::text(), c.width());
            let (label, col) = if l.armistice_zone { (tr("Zone armistice"), theme::good()) } else { (tr("Zone libre"), theme::muted()) };
            if b.bottom() + 58.0 < c.bottom() + 8.0 {
                tag(p, Pos2::new(c.left(), b.bottom() + 28.0), label, col, 13.0);
            }
        }
        HubModule::Contract => contract(p, c, s),
        HubModule::Economy => {
            let bal = data::actor_state(s).map_or("—".into(), |a| fmt::group_digits(a.uec_balance));
            let size = big.min(c.width() / (bal.chars().count().max(6) as f32 * 0.72));
            value_unit(p, Pos2::new(c.left(), c.top() + 22.0), Align2::LEFT_CENTER, &bal, size, "aUEC", theme::accent(), theme::muted());
            let delta = s.session.uec_delta;
            row(p, c, c.top() + 60.0, tr("Gain session"), &super::session::signed_short(delta), gain_color(delta));
            row(p, c, c.top() + 84.0, tr("aUEC / heure"), &fmt::group_digits(s.session.uec_per_hour as i64), theme::text());
            chart(p, c, c.top() + 102.0, &s.uec, theme::accent());
        }
        HubModule::Goal => d.goal.paint(p, c),
        HubModule::Session => {
            let x = &s.session;
            rows(
                p,
                c,
                &[
                    (tr("Durée"), countdown(x.started.map_or(0, |t| t.elapsed().as_secs() as i64)), theme::text_bright()),
                    ("Distance", fmt::fmt_distance(x.distance_flown_m), theme::text()),
                    (tr("Sauts QT"), x.quantum_jumps.to_string(), theme::violet()),
                    (tr("Contrats"), x.contracts_completed.to_string(), theme::accent()),
                    (tr("Morts"), x.deaths.to_string(), if x.deaths > 0 { theme::bad() } else { theme::text() }),
                    (tr("Facteur G"), format!("max {:.1} g", x.max_g), theme::text()),
                    (tr("Lieux visités"), x.locations_visited.len().to_string(), theme::text()),
                ],
            );
        }
        HubModule::Alerts => {
            let list = s.alerts.active();
            if list.is_empty() {
                let k = p.text(c.center(), Align2::CENTER_CENTER, tr("RAS"), theme::font_display(24.0), theme::good());
                caps(p, Pos2::new(c.center().x, k.bottom() + 12.0), Align2::CENTER_CENTER, tr("Aucune alerte en cours"), 12.0, theme::muted());
            }
            for (i, a) in list.iter().enumerate() {
                let ar = Rect::from_min_size(Pos2::new(c.left(), c.top() + i as f32 * 36.0), Vec2::new(c.width(), 32.0));
                if ar.bottom() > c.bottom() + 6.0 {
                    break;
                }
                let col = if a.kind.severity() == AlertSeverity::Critical { theme::bad() } else { theme::warn() };
                p.rect_filled(ar, 0.0, alpha(col, 0.14));
                p.rect_filled(Rect::from_min_size(ar.min, Vec2::new(3.0, ar.height())), 0.0, col);
                let dr = text(p, ar.right_center() - Vec2::new(8.0, 0.0), Align2::RIGHT_CENTER, &a.detail, theme::font_mono(15.0), col, 90.0);
                let w = dr.left() - ar.left() - 18.0;
                text(p, ar.left_center() + Vec2::new(12.0, 0.0), Align2::LEFT_CENTER, a.kind.title(), theme::font_bold(16.0), theme::text_bright(), w);
            }
        }
        HubModule::Events => {
            if s.events.is_empty() {
                return dim(p, c, tr("Aucun événement"));
            }
            let mut y = c.top();
            for e in s.events.iter().rev() {
                if y + 20.0 > c.bottom() + 4.0 {
                    break;
                }
                p.rect_filled(Rect::from_min_size(Pos2::new(c.left(), y + 3.0), Vec2::new(3.0, 14.0)), 0.0, kind_color(e.kind));
                let t = p.text(Pos2::new(c.left() + 10.0, y + 10.0), Align2::LEFT_CENTER, e.at.format("%H:%M").to_string(), theme::font_mono(13.0), theme::muted());
                let m = wrapped(p, Pos2::new(t.right() + 8.0, y), &e.message, theme::font_body(15.0), theme::text(), c.right() - t.right() - 8.0, 1);
                y = m.bottom() + 5.0;
            }
        }
        HubModule::Performance => {
            let Some(g) = data::debug(s) else { return dim(p, c, tr("PAS DE DONNÉES")) };
            let fps = if g.fps < 30.0 { theme::bad() } else if g.fps < 60.0 { theme::warn() } else { theme::good() };
            let mut list = vec![(tr("Images / s"), format!("{:.0}", g.fps), fps)];
            if let Some(n) = &g.network {
                list.push(("Ping", format!("{:.0} ms", n.ping_ms), theme::text_bright()));
            }
            if let Some(x) = &g.server {
                list.push((tr("Serveur"), format!("{:.0} fps", x.fps), theme::text_bright()));
            }
            let used = 30.0 * list.len() as f32;
            rows(p, Rect::from_min_size(c.min, Vec2::new(c.width(), used)), &list);
            chart(p, c, c.top() + used + 6.0, &s.fps, theme::good());
        }
        HubModule::Clock => {
            let now = chrono::Local::now().format("%H:%M").to_string();
            let size = (c.height() * 0.8).clamp(34.0, 90.0);
            let t = p.text(c.left_center(), Align2::LEFT_CENTER, now, theme::font_mono(size), theme::text_bright());
            let dur = countdown(s.session.started.map_or(0, |t| t.elapsed().as_secs() as i64));
            if t.right() + 90.0 < c.right() {
                caps(p, c.right_center() - Vec2::new(0.0, 12.0), Align2::RIGHT_CENTER, "Session", 12.0, theme::muted());
                p.text(c.right_center() + Vec2::new(0.0, 8.0), Align2::RIGHT_CENTER, dur, theme::font_mono(18.0), theme::primary());
            }
        }
        HubModule::Checklist(_) | HubModule::Action(_) => {}
    }
}

/// State of the main ship systems (label, color), then the master mode.
pub(crate) fn system_cells(v: &sc_proto::VehicleState) -> ([(&'static str, Color32); 8], &'static str, Color32) {
    let pw = v.power.as_ref();
    let fs = v.flight.as_ref().and_then(|f| f.state.as_ref());
    let on = |b: Option<bool>| b.map_or(theme::off(), |b| if b { theme::good() } else { theme::bad() });
    let soft = |b: Option<bool>| b.map_or(theme::off(), |b| if b { theme::primary() } else { theme::off() });
    let gear = fs.and_then(|f| f.gear).and_then(|g| VehicleComponentDeploymentState::try_from(g).ok());
    let gear_c = match gear {
        Some(VehicleComponentDeploymentState::Deployed) => theme::accent(),
        Some(VehicleComponentDeploymentState::Deploying | VehicleComponentDeploymentState::Retracting) => theme::warn(),
        _ => theme::off(),
    };
    let doors = v.doors.as_ref().map(|d| d.open_state == sc_proto::vehicle_door_state::DoorOpenState::Closed as i32);
    let (mode, mode_c) = match v.master_mode.as_ref().and_then(|m| VehicleMasterMode::try_from(m.mode).ok()) {
        Some(VehicleMasterMode::Scm) => (tr("Mode SCM actif"), theme::accent()),
        Some(VehicleMasterMode::Navigation) => (tr("Mode NAV actif"), theme::primary()),
        _ => (tr("Mode inconnu"), theme::off()),
    };
    let cells = [
        (tr("Alimentation"), on(pw.map(|x| x.powerplants))),
        (tr("Moteurs"), on(pw.map(|x| x.engines))),
        (tr("Boucliers"), on(pw.map(|x| x.shield_generators))),
        (tr("Armes"), on(pw.map(|x| x.weapons))),
        (tr("Portes fermées"), on(doors)),
        (tr("Train sorti"), gear_c),
        (tr("Feux"), soft(Some(v.lights_enabled))),
        (tr("Posé"), soft(fs.map(|f| f.is_landed))),
    ];
    (cells, mode, mode_c)
}

/// On/off grid of the main ship systems.
fn systems(p: &Painter, c: Rect, s: &TelemetryState) {
    let Some(v) = data::vehicle(s) else { return };
    let (cells, mode, mode_c) = system_cells(v);
    let step = ((c.height() - 26.0) / 4.0).clamp(24.0, 40.0);
    let w = c.width() / 2.0;
    for (i, (label, col)) in cells.iter().enumerate() {
        let at = Pos2::new(c.left() + (i % 2) as f32 * w, c.top() + ((i / 2) as f32 + 0.5) * step);
        p.circle_filled(at + Vec2::new(6.0, 0.0), 8.0, alpha(*col, 0.2));
        p.circle_filled(at + Vec2::new(6.0, 0.0), 4.5, *col);
        text(p, at + Vec2::new(20.0, 0.0), Align2::LEFT_CENTER, label, theme::font_bold(15.0), theme::text(), w - 24.0);
    }
    let y = c.top() + 4.0 * step + 12.0;
    text(p, Pos2::new(c.left(), y), Align2::LEFT_CENTER, &mode.to_uppercase(), theme::font_bold(15.0), mode_c, c.width());
}

fn quantum(p: &Painter, c: Rect, s: &TelemetryState) {
    let Some(q) = data::vehicle(s).and_then(|v| v.quantum_travel.as_ref()) else {
        return dim(p, c, tr("Pas de moteur quantique"));
    };
    let traveling = q.state == QuantumTravelState::Traveling as i32;
    caps(p, c.min + Vec2::new(0.0, 9.0), Align2::LEFT_CENTER, fmt::label_quantum(q.state), 16.0, fmt::quantum_color(q.state));
    let dest = q.destination.as_ref().map(data::location_name).unwrap_or(tr("Aucune destination"));
    text(p, c.min + Vec2::new(0.0, 38.0), Align2::LEFT_CENTER, dest, theme::font_bold(24.0), theme::text_bright(), c.width());
    let (ratio, col) = match (s.qt_distance_m, q.remaining_distance_m) {
        (Some(all), Some(left)) if traveling && all > 0.0 => ((1.0 - left / all) as f32, theme::violet()),
        _ => (q.spool_ratio, theme::primary()),
    };
    seg_bar(p, Rect::from_min_size(c.min + Vec2::new(0.0, 60.0), Vec2::new(c.width(), 12.0)), ratio, col, 28);
    let eta = q.eta_seconds.filter(|e| e.is_finite() && *e >= 0.0).map_or("—".into(), |e| countdown(e.round() as i64));
    let left = q.remaining_distance_m.map_or("—".into(), fmt::fmt_distance);
    let low = Rect::from_min_max(c.min + Vec2::new(0.0, 80.0), c.max);
    rows(
        p,
        low,
        &[
            (tr("Arrivée"), eta, theme::text_bright()),
            (tr("Distance restante"), left, theme::text()),
            ("Spool", fmt::fmt_pct(q.spool_ratio), theme::text()),
            (tr("Calibration"), fmt::fmt_pct(q.calibration_ratio), theme::text()),
        ],
    );
}

fn contract(p: &Painter, c: Rect, s: &TelemetryState) {
    let Some(k) = data::contract_details(s).filter(|_| data::contract(s).is_some()) else {
        return dim(p, c, tr("Aucun contrat suivi"));
    };
    let a = wrapped(p, c.min, &k.title, theme::font_bold(19.0), theme::text_bright(), c.width(), if c.height() > 200.0 { 2 } else { 1 });
    let obj = k.current_objective.as_ref().map(|o| o.text.as_str()).unwrap_or("—");
    let bottom = c.bottom() - 40.0;
    let lines = (((bottom - a.bottom() - 6.0) / 21.0).floor() as usize).clamp(1, 6);
    wrapped(p, Pos2::new(c.left(), a.bottom() + 4.0), obj, theme::font_body(16.0), theme::text(), c.width(), lines);
    let total = k.objectives_total.max(1);
    let y = c.bottom() - 26.0;
    text(p, Pos2::new(c.left(), y), Align2::LEFT_CENTER, &format!("{} / {total}", k.objectives_completed), theme::font_mono(17.0), theme::accent(), 80.0);
    if let Some(end) = k.ends_at_unix_ms {
        let secs = data::ms_until(end) / 1000;
        let col = if secs < 300 { theme::bad() } else if secs < 900 { theme::warn() } else { theme::text_bright() };
        text(p, Pos2::new(c.right(), y), Align2::RIGHT_CENTER, &countdown(secs), theme::font_mono(19.0), col, 120.0);
    }
    let bar = Rect::from_min_max(Pos2::new(c.left(), c.bottom() - 9.0), c.max);
    seg_bar(p, bar, k.objectives_completed as f32 / total as f32, theme::accent(), total.min(20) as usize);
}

/// Checklist with tickable rows and its start button.
fn checklist_module(ui: &Ui, r: Rect, name: &str, live: bool, cl: &mut ChecklistsUi) {
    let p = &ui.painter_at(r);
    let Some(k) = cl.store.lists.iter().position(|l| name.is_empty() || l.name == name) else {
        let c = plate(p, r, "Checklist", theme::good());
        return dim(p, c, tr("Aucune checklist"));
    };
    let l = &cl.store.lists[k];
    let c = plate(p, r, &l.name, theme::good());
    let btn = Rect::from_min_max(Pos2::new(c.left(), c.bottom() - 34.0), c.max);
    let row_h = 30.0;
    let fit = (((btn.top() - c.top() - 4.0) / row_h).floor() as usize).max(1);
    // Keep the next step in view.
    let first = l.next().unwrap_or(0).saturating_sub(1).min(l.steps.len().saturating_sub(fit));
    let next = l.next();
    let mut toggled = None;
    for (n, (i, s)) in l.steps.iter().enumerate().skip(first).take(fit).enumerate() {
        let rr = Rect::from_min_size(Pos2::new(c.left(), c.top() + n as f32 * row_h), Vec2::new(c.width(), row_h - 2.0));
        if live {
            let resp = ui.interact(rr, ui.scope_id().with(("hub_step", r.min.x as i32, r.min.y as i32, i)), Sense::click());
            if resp.hovered() {
                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
            }
            if resp.clicked() {
                toggled = Some(i);
            }
        }
        super::checklists::paint_step(p, rr, s, next == Some(i), 15.0);
    }
    if let Some(i) = toggled {
        cl.toggle(k, i);
    }
    let l = &cl.store.lists[k];
    let ratio = l.done() as f32 / l.steps.len().max(1) as f32;
    let (label, col) = super::checklists::start_label(l);
    let g = p.layout_no_wrap(label.to_uppercase(), theme::font_bold(14.0), col);
    let b = Rect::from_min_size(Pos2::new(btn.right() - g.size().x - 24.0, btn.top() + 4.0), Vec2::new(g.size().x + 24.0, 30.0));
    let mut start = false;
    let mut hot = false;
    if live {
        let resp = ui.interact(b, ui.scope_id().with(("hub_start", r.min.x as i32, r.min.y as i32)), Sense::click());
        start = resp.clicked();
        hot = resp.hovered();
    }
    let pts = widgets::chamfer(b, 6.0);
    p.add(Shape::convex_polygon(pts.clone(), alpha(col, if hot { 0.25 } else { 0.1 }), Stroke::NONE));
    p.add(Shape::closed_line(pts, Stroke::new(1.0, col)));
    p.galley(b.center() - g.size() / 2.0, g, col);
    let done = text(p, Pos2::new(btn.left(), b.center().y), Align2::LEFT_CENTER, &format!("{}/{}", l.done(), l.steps.len()), theme::font_mono(17.0), theme::text_bright(), 70.0);
    let bar = Rect::from_min_max(Pos2::new(done.right() + 8.0, b.center().y - 5.0), Pos2::new(b.left() - 10.0, b.center().y + 5.0));
    if bar.width() > 20.0 {
        seg_bar(p, bar, ratio, theme::good(), 12);
    }
    if start {
        cl.start(k);
    }
}

/// Text of the time left before a goal.
pub(crate) fn eta_text(eta_s: Option<f64>) -> String {
    match eta_s {
        None => "—".into(),
        Some(s) if s <= 0.0 => tr("Atteint").into(),
        Some(s) if s < 60.0 => tr("moins d'une minute").into(),
        Some(s) if s < 360_000.0 => {
            let m = (s / 60.0).round() as i64;
            if m < 60 { format!("{m} min") } else { format!("{} h {:02}", m / 60, m % 60) }
        }
        Some(s) => trf!("{} h de jeu", "{} h of play", fmt::group_digits((s / 3600.0) as i64)),
    }
}

/// Moment used by modules that need one; kept here so tests can build a view.
pub(crate) fn now() -> Instant {
    Instant::now()
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui_kittest::Harness;

    struct T {
        pages: Vec<HubPage>,
        ui: HubUi,
        state: TelemetryState,
        lists: ChecklistsUi,
        actions: ActionsUi,
        rt: tokio::runtime::Runtime,
    }

    fn harness(items: Vec<HubItem>) -> Harness<'static, T> {
        let mut actions = ActionsUi::default();
        actions.set_actions(sc_mock::actions::triggerable_actions());
        let t = T {
            pages: vec![HubPage { id: 0, name: "Hub".into(), when: None, items }],
            ui: HubUi::default(),
            state: TelemetryState::new(60),
            lists: ChecklistsUi::sample(),
            actions,
            rt: tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap(),
        };
        Harness::builder().with_size(Vec2::new(1100.0, 700.0)).with_context_setup(theme::apply).build_ui_state(
            |ui, t: &mut T| {
                let mut d = HubData {
                    state: &mut t.state,
                    checklists: &mut t.lists,
                    actions: &mut t.actions,
                    goal: GoalView::default(),
                    rt: &t.rt,
                    client: Default::default(),
                };
                show(ui, &mut t.pages, &mut t.ui, &mut d);
            },
            t,
        )
    }

    fn pointer(h: &mut Harness<'static, T>, pos: Pos2, pressed: bool) {
        h.event(egui::Event::PointerMoved(pos));
        h.event(egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() });
        h.step();
    }

    /// Middle of the first key, under the top bar (and the selection bar while editing).
    fn first(edit: bool) -> Pos2 {
        Pos2::new(70.0, if edit { 160.0 } else { 110.0 })
    }

    fn keys() -> Vec<HubItem> {
        ["v_lights", "v_flightready"].map(|a| HubItem::new(HubModule::Action(a.into()))).to_vec()
    }

    #[test]
    fn one_tap_sends_one_action_and_editing_sends_none() {
        let mut h = harness(keys());
        h.step();
        h.state_mut().ui.edit = true;
        h.step();
        pointer(&mut h, first(true), true);
        pointer(&mut h, first(true), false);
        assert_eq!(h.state().ui.selected, Some(0));
        assert_eq!(h.state().actions.sent(), 0);
        h.state_mut().ui.edit = false;
        h.step();
        pointer(&mut h, first(false), true);
        pointer(&mut h, first(false), false);
        assert_eq!(h.state().actions.sent(), 1);
        for _ in 0..5 {
            h.step();
        }
        assert_eq!(h.state().actions.sent(), 1);
    }

    #[test]
    fn a_dangerous_key_must_be_held() {
        let mut h = harness(vec![HubItem::new(HubModule::Action("v_self_destruct".into()))]);
        h.step();
        pointer(&mut h, first(false), true);
        pointer(&mut h, first(false), false);
        assert_eq!(h.state().actions.sent(), 0);
        pointer(&mut h, first(false), true);
        for _ in 0..200 {
            h.step();
        }
        assert_eq!(h.state().actions.sent(), 1);
    }

    #[test]
    fn dragging_a_module_reorders_the_page() {
        let mut h = harness(keys());
        h.state_mut().ui.edit = true;
        h.step();
        h.step();
        let from = first(true);
        pointer(&mut h, from, true);
        for dx in [20.0, 80.0, 150.0] {
            h.event(egui::Event::PointerMoved(from + Vec2::new(dx, 0.0)));
            h.step();
        }
        pointer(&mut h, from + Vec2::new(150.0, 0.0), false);
        assert_eq!(h.state().pages[0].items[1].module, HubModule::Action("v_lights".into()));
        assert_eq!(h.state().actions.sent(), 0);
    }
}
