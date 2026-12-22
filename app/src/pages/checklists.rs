//! "Checklists": procedures ticked by hand or by the telemetry, ready-made or written by the
//! player. Ticking a step never sends anything to the game.

use std::path::PathBuf;

use egui::{Align2, Color32, Painter, Pos2, Rect, RichText, Sense, Shape, Stroke, Ui, Vec2};
use sc_core::checklist::{templates, Checklist, Checklists, Step, CONDITION_GROUPS};
use sc_core::i18n::{tr, tr_dyn};
use sc_core::trf;
use sc_proto::TelemetryStreamResponse;

use super::dashboard::{wide_fit_height, wide_row, Slot};
use super::edge_hud::{seg_bar, text};
use super::journal::{toggle_switch, touch_button};
use crate::theme::{self, alpha};
use crate::widgets;

#[derive(Default)]
pub struct ChecklistsUi {
    pub store: Checklists,
    /// Where it is saved; None keeps it in memory (demo, or a file that cannot be read).
    path: Option<PathBuf>,
    dirty: bool,
    error: Option<String>,
    selected: usize,
    edit: bool,
    new_step: String,
    confirm_delete: bool,
    /// List being renamed and its name before.
    renaming: Option<(usize, String)>,
}

impl ChecklistsUi {
    pub fn load(path: Option<PathBuf>) -> Self {
        match path.as_deref().map(Checklists::load_from) {
            Some(Ok(store)) => Self { store, path, ..Default::default() },
            Some(Err(e)) => {
                tracing::warn!("checklists: {e:#}");
                // The file is left as it is.
                Self { error: Some(format!("{e:#}")), ..Self::sample() }
            }
            None => Self::sample(),
        }
    }

    /// Ready-made lists, kept in memory.
    pub fn sample() -> Self {
        Self { store: Checklists::starter(), ..Default::default() }
    }

    pub fn update(&mut self, f: &TelemetryStreamResponse) {
        self.dirty |= self.store.update(f);
    }

    pub fn toggle(&mut self, list: usize, step: usize) {
        if let Some(l) = self.store.lists.get_mut(list) {
            l.toggle(step);
            self.dirty = true;
        }
    }

    pub fn start(&mut self, list: usize) {
        if let Some(l) = self.store.lists.get_mut(list) {
            l.start();
            self.dirty = true;
        }
    }

    /// Ends a rename once the player stops typing: names stay distinct and never empty, since
    /// the hub finds a list by its name. Returns (old name, new name).
    pub fn settle_rename(&mut self, typing: bool) -> Option<(String, String)> {
        if typing {
            return None;
        }
        let (i, old) = self.renaming.take()?;
        let name = self.store.lists.get(i)?.name.trim().to_string();
        let taken = self.store.lists.iter().enumerate().any(|(j, l)| j != i && l.name == name);
        let new = if name.is_empty() || taken { old.clone() } else { name };
        self.store.lists[i].name = new.clone();
        self.dirty = true;
        (new != old).then_some((old, new))
    }

    /// The language changed: ready-made lists follow. Returns the renamed ones.
    pub fn retranslate(&mut self) -> Vec<(String, String)> {
        let before = self.store.clone();
        let renamed = self.store.retranslate();
        self.dirty |= self.store != before;
        renamed
    }

    pub fn edit_for_display(&mut self) {
        self.edit = true;
    }

    /// Writes the changes, if any.
    pub fn save(&mut self) {
        if !std::mem::take(&mut self.dirty) {
            return;
        }
        if let Some(p) = &self.path {
            self.error = self.store.save_to(p).err().map(|e| format!("{e:#}"));
        }
    }

    fn add(&mut self, mut l: Checklist, edit: bool) {
        // Hub modules find a list by its name: keep names distinct.
        let base = l.name.clone();
        let mut n = 2;
        while self.store.lists.iter().any(|x| x.name == l.name) {
            l.name = format!("{base} {n}");
            n += 1;
        }
        self.store.lists.push(l);
        self.selected = self.store.lists.len() - 1;
        self.edit = edit;
        self.confirm_delete = false;
        self.dirty = true;
    }
}

pub(crate) fn start_label(l: &Checklist) -> (&'static str, Color32) {
    if l.running || l.done() > 0 {
        (tr("Recommencer"), theme::accent())
    } else {
        (tr("Démarrer"), theme::good())
    }
}

/// One step: box, text, and a mark for the steps the telemetry can tick.
pub(crate) fn paint_step(p: &Painter, r: Rect, s: &Step, next: bool, size: f32) {
    if next {
        theme::horizontal_gradient(p, r, alpha(theme::accent(), 0.16), Color32::TRANSPARENT);
    }
    let c = if s.done { theme::good() } else if next { theme::accent() } else { theme::line_bright() };
    let b = Rect::from_center_size(Pos2::new(r.left() + 14.0, r.center().y), Vec2::splat(size + 3.0));
    p.add(Shape::convex_polygon(widgets::chamfer(b, 4.0), alpha(c, if s.done { 0.25 } else { 0.05 }), Stroke::NONE));
    p.add(Shape::closed_line(widgets::chamfer(b, 4.0), Stroke::new(1.4, c)));
    if s.done {
        let k = b.width() / 18.0;
        let m = b.center();
        let v = vec![m + Vec2::new(-5.0, 0.0) * k, m + Vec2::new(-1.5, 4.0) * k, m + Vec2::new(5.5, -4.5) * k];
        p.add(Shape::line(v, Stroke::new(2.4, c)));
    }
    let mut right = r.right() - 6.0;
    if s.auto.is_some() {
        right = p.text(Pos2::new(right, r.center().y), Align2::RIGHT_CENTER, "AUTO", theme::font_bold(11.0), alpha(theme::primary(), 0.8)).left() - 8.0;
    }
    let tc = if s.done { theme::muted() } else { theme::text_bright() };
    let x = b.right() + 10.0;
    text(p, Pos2::new(x, r.center().y), Align2::LEFT_CENTER, s.label(), theme::font_bold(size + 1.0), tc, right - x);
}

pub fn show(ui: &mut Ui, st: &mut ChecklistsUi) {
    st.selected = st.selected.min(st.store.lists.len().saturating_sub(1));
    if let Some(e) = &st.error {
        ui.label(RichText::new(trf!("Checklists non enregistrées : {e}", "Checklists not saved: {e}")).color(theme::bad()));
        ui.add_space(6.0);
    }
    if widgets::is_wide(ui) {
        let h = wide_fit_height(ui);
        wide_row(ui, &[0.8, 1.2, 1.4], h, |ui, i, slot| match i {
            0 => lists_panel(ui, st, Some(slot)),
            1 => steps_panel(ui, st, Some(slot)),
            _ if st.edit => picker_panel(ui, st, Some(slot)),
            _ => templates_panel(ui, st, Some(slot)),
        });
        return;
    }
    widgets::responsive_columns(ui, 2, 420.0, |ui, col| {
        if col == 0 {
            lists_panel(ui, st, None);
            ui.add_space(12.0);
            templates_panel(ui, st, None);
        } else {
            steps_panel(ui, st, None);
            if st.edit {
                ui.add_space(12.0);
                picker_panel(ui, st, None);
            }
        }
    });
}

/// Runs `add` in a scroll area filling the slot (wide layout), or directly on a page that scrolls.
fn filled(ui: &mut Ui, id: &str, slot: Option<&mut Slot>, add: impl FnOnce(&mut Ui)) {
    match slot {
        Some(s) => s.fill_with(ui, 120.0, |ui, h| {
            egui::ScrollArea::vertical().id_salt(id).max_height(h).min_scrolled_height(h).auto_shrink([false, false]).show(ui, add);
        }),
        None => add(ui),
    }
}

fn lists_panel(ui: &mut Ui, st: &mut ChecklistsUi, slot: Option<&mut Slot>) {
    widgets::panel(ui, tr("Mes checklists"), "CHK-01", |ui| {
        if touch_button(ui, tr("+ Nouvelle checklist"), theme::good(), Vec2::new(ui.available_width(), 40.0)).clicked() {
            st.add(Checklist { name: tr("Ma checklist").into(), ..Default::default() }, true);
        }
        ui.add_space(8.0);
        filled(ui, "chk_lists", slot, |ui| {
            ui.spacing_mut().item_spacing.y = 6.0;
            let mut pick = None;
            for (i, l) in st.store.lists.iter().enumerate() {
                let (r, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width() - 8.0, 56.0), Sense::click());
                let on = i == st.selected;
                let p = ui.painter();
                let c = if l.complete() { theme::good() } else if l.running { theme::accent() } else { theme::primary() };
                let fill = if on { alpha(theme::primary(), 0.16) } else if resp.hovered() { alpha(theme::primary(), 0.09) } else { theme::dark(5, 12, 22, 200) };
                p.extend(widgets::paint_plate(r, 9.0, fill, if on { theme::primary() } else { theme::line() }, c));
                let count = format!("{}/{}", l.done(), l.steps.len());
                let cr = p.text(Pos2::new(r.right() - 14.0, r.top() + 20.0), Align2::RIGHT_CENTER, count, theme::font_mono(17.0), c);
                text(p, Pos2::new(r.left() + 16.0, r.top() + 20.0), Align2::LEFT_CENTER, &l.name, theme::font_bold(18.0), theme::text_bright(), cr.left() - r.left() - 26.0);
                let bar = Rect::from_min_max(Pos2::new(r.left() + 16.0, r.bottom() - 17.0), Pos2::new(r.right() - 14.0, r.bottom() - 9.0));
                seg_bar(p, bar, l.done() as f32 / l.steps.len().max(1) as f32, c, 24);
                if resp.hovered() {
                    ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                }
                if resp.clicked() {
                    pick = Some(i);
                }
            }
            if let Some(i) = pick {
                st.edit &= i == st.selected;
                st.confirm_delete = false;
                st.selected = i;
            }
            if st.store.lists.is_empty() {
                widgets::placeholder(ui, tr("Aucune checklist. Créez la vôtre ou ajoutez un modèle."));
            }
        });
    });
}

fn templates_panel(ui: &mut Ui, st: &mut ChecklistsUi, slot: Option<&mut Slot>) {
    widgets::panel(ui, tr("Checklists du jeu"), "CHK-03", |ui| {
        ui.label(
            RichText::new(tr("Modèles liés au jeu : les étapes AUTO se cochent toutes seules quand la télémétrie les confirme. Une fois ajoutés, tout est modifiable."))
                .color(theme::muted()),
        );
        ui.add_space(6.0);
        filled(ui, "chk_templates", slot, |ui| {
            let mut add = None;
            for t in templates() {
                let autos = t.steps.iter().filter(|s| s.auto.is_some()).count();
                let (r, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width() - 8.0, 48.0), Sense::click());
                let p = ui.painter();
                let hot = resp.hovered();
                theme::horizontal_gradient(p, r, alpha(theme::accent(), if hot { 0.2 } else { 0.08 }), Color32::TRANSPARENT);
                p.rect_filled(Rect::from_min_size(r.min, Vec2::new(3.0, r.height())), 0.0, theme::accent());
                let plus = p.text(Pos2::new(r.right() - 12.0, r.center().y), Align2::RIGHT_CENTER, tr("AJOUTER"), theme::font_bold(14.0), theme::good());
                let w = plus.left() - r.left() - 30.0;
                text(p, Pos2::new(r.left() + 16.0, r.top() + 16.0), Align2::LEFT_CENTER, &t.name, theme::font_bold(17.0), theme::text_bright(), w);
                let info = trf!("{} étapes · {autos} automatiques", "{} steps · {autos} automatic", t.steps.len());
                text(p, Pos2::new(r.left() + 16.0, r.bottom() - 13.0), Align2::LEFT_CENTER, &info, theme::font_body(14.0), theme::muted(), w);
                if hot {
                    ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                }
                if resp.clicked() {
                    add = Some(t);
                }
            }
            if let Some(t) = add {
                st.add(t, false);
            }
        });
    });
}

fn steps_panel(ui: &mut Ui, st: &mut ChecklistsUi, slot: Option<&mut Slot>) {
    let i = st.selected;
    let Some(l) = st.store.lists.get(i) else {
        return widgets::panel(ui, tr("Étapes"), "CHK-02", |ui| {
            widgets::placeholder(ui, tr("Choisissez une checklist."));
            if let Some(s) = slot {
                s.fill(ui);
            }
        });
    };
    let title = if l.name.is_empty() { "—".to_string() } else { l.name.clone() };
    widgets::panel(ui, &title, "CHK-02", |ui| {
        let h = Vec2::new(0.0, 40.0);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            let (label, c) = start_label(&st.store.lists[i]);
            if touch_button(ui, label, c, h).clicked() {
                st.start(i);
            }
            let (label, c) = if st.edit { (tr("Terminer"), theme::good()) } else { (tr("Modifier"), theme::primary()) };
            if touch_button(ui, label, c, h).clicked() {
                st.edit = !st.edit;
                st.confirm_delete = false;
            }
            if st.edit {
                let label = if st.confirm_delete { tr("Confirmer la suppression") } else { tr("Supprimer") };
                if touch_button(ui, label, theme::bad(), h).clicked() {
                    if st.confirm_delete {
                        st.store.lists.remove(i);
                        st.renaming = None;
                        st.dirty = true;
                        st.edit = false;
                    }
                    st.confirm_delete = !st.confirm_delete;
                }
            }
        });
        if st.store.lists.len() <= i {
            return;
        }
        let l = &st.store.lists[i];
        let (msg, c) = if l.complete() {
            (tr("Checklist terminée"), theme::good())
        } else if l.running {
            (tr("En cours : les étapes AUTO se cochent toutes seules."), theme::accent())
        } else {
            (tr("Démarrez-la pour que les étapes AUTO se cochent toutes seules."), theme::muted())
        };
        ui.label(RichText::new(msg).color(c));
        ui.add_space(4.0);
        filled(ui, "chk_steps", slot, |ui| if st.edit { edit_steps(ui, st, i) } else { run_steps(ui, st, i) });
    });
}

fn run_steps(ui: &mut Ui, st: &mut ChecklistsUi, i: usize) {
    ui.spacing_mut().item_spacing.y = 4.0;
    let l = &st.store.lists[i];
    let next = l.next();
    let mut toggled = None;
    for (k, s) in l.steps.iter().enumerate() {
        let (r, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width() - 8.0, 40.0), Sense::click());
        if resp.hovered() {
            ui.painter().rect_filled(r, 0.0, alpha(theme::primary(), 0.07));
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        paint_step(ui.painter(), r, s, next == Some(k), 18.0);
        if resp.clicked() {
            toggled = Some(k);
        }
    }
    if l.steps.is_empty() {
        widgets::placeholder(ui, tr("Aucune étape : touchez Modifier pour en ajouter."));
    }
    if let Some(k) = toggled {
        st.toggle(i, k);
    }
}

fn field<'a>(t: &'a mut String, hint: &str, w: f32) -> egui::TextEdit<'a> {
    egui::TextEdit::singleline(t)
        .font(theme::font_bold(16.0))
        .hint_text(hint.to_string())
        .margin(egui::Margin::symmetric(8, 7))
        .desired_width(w)
        .char_limit(80)
}

fn edit_steps(ui: &mut Ui, st: &mut ChecklistsUi, i: usize) {
    let before = st.store.lists[i].clone();
    let l = &mut st.store.lists[i];
    ui.add(field(&mut l.name, tr("Nom de la checklist"), ui.available_width() - 24.0));
    ui.add_space(4.0);
    toggle_switch(ui, &mut l.ordered, tr("Étapes AUTO dans l'ordre"));
    ui.add_space(6.0);
    let n = l.steps.len();
    let mut op = None;
    for (k, s) in l.steps.iter_mut().enumerate() {
        ui.push_id(k, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                let b = Vec2::new(66.0, 34.0);
                // Steps of the game keep their translated label until they are renamed.
                let hint = s.auto.map_or(tr("Texte de l'étape"), |c| c.label());
                let w = (ui.available_width() - 3.0 * (b.x + 6.0) - 80.0).max(80.0);
                ui.add(field(&mut s.text, hint, w));
                if s.auto.is_some() {
                    widgets::badge(ui, "AUTO", theme::primary());
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.add_space(8.0);
                    if touch_button(ui, "X", theme::bad(), b).clicked() {
                        op = Some((k, None));
                    }
                    if touch_button(ui, tr("Bas"), theme::primary(), b).clicked() && k + 1 < n {
                        op = Some((k, Some(k + 1)));
                    }
                    if touch_button(ui, tr("Haut"), theme::primary(), b).clicked() && k > 0 {
                        op = Some((k, Some(k - 1)));
                    }
                });
            });
        });
    }
    match op {
        Some((k, None)) => {
            l.steps.remove(k);
        }
        Some((a, Some(b))) => l.steps.swap(a, b),
        None => {}
    }
    ui.add_space(6.0);
    ui.horizontal(|ui| {
        let w = (ui.available_width() - 130.0).max(80.0);
        let resp = ui.add(field(&mut st.new_step, tr("Nouvelle étape à cocher à la main"), w));
        let enter = resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
        let add = touch_button(ui, tr("Ajouter"), theme::good(), Vec2::new(0.0, 34.0)).clicked() || enter;
        if add && !st.new_step.trim().is_empty() {
            l.steps.push(Step::manual(st.new_step.trim()));
            st.new_step.clear();
            if enter {
                resp.request_focus();
            }
        }
    });
    if l.name != before.name && st.renaming.is_none() {
        st.renaming = Some((i, before.name.clone()));
    }
    st.dirty |= *l != before;
}

/// Steps the telemetry can confirm, by theme.
fn picker_panel(ui: &mut Ui, st: &mut ChecklistsUi, slot: Option<&mut Slot>) {
    widgets::panel(ui, tr("Étapes automatiques"), "CHK-04", |ui| {
        ui.label(RichText::new(tr("Touchez une étape du jeu pour l'ajouter à la checklist : la télémétrie la cochera.")).color(theme::muted()));
        ui.add_space(4.0);
        filled(ui, "chk_picker", slot, |ui| {
            for (group, list) in CONDITION_GROUPS {
                widgets::section(ui, &tr_dyn(group));
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = Vec2::new(6.0, 6.0);
                    for c in list {
                        if touch_button(ui, c.label(), theme::primary(), Vec2::new(0.0, 36.0)).clicked() {
                            if let Some(l) = st.store.lists.get_mut(st.selected) {
                                l.steps.push(Step::auto(*c));
                                st.dirty = true;
                            }
                        }
                    }
                });
                ui.add_space(8.0);
            }
        });
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn renaming_keeps_names_distinct_and_never_empty() {
        let mut c = ChecklistsUi::sample();
        let (first, second) = (c.store.lists[0].name.clone(), c.store.lists[1].name.clone());
        let mut rename = |to: &str| {
            c.renaming = Some((0, c.store.lists[0].name.clone()));
            c.store.lists[0].name = to.into();
            assert_eq!(c.settle_rename(true), None);
            (c.settle_rename(false), c.store.lists[0].name.clone())
        };
        assert_eq!(rename(""), (None, first.clone()));
        assert_eq!(rename(&second), (None, first.clone()));
        assert_eq!(rename(" Raid "), (Some((first, "Raid".into())), "Raid".into()));
    }
}
