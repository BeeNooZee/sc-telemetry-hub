//! "Armes": fire-control MFD — active preset, weapon hardpoints, countermeasure magazines,
//! weapon settings, turret and force feedback.

use sc_core::i18n::tr;
use sc_core::trf;
use egui::{Align2, Color32, Margin, Painter, Pos2, Rect, RichText, Sense, Shape, Stroke, Ui, Vec2};
use sc_core::TelemetryState;
use sc_proto::countermeasures::CountermeasureType;
use sc_proto::{FeedbackAxes, WeaponState, WeaponsFrame};

use crate::theme::{self, alpha};
use crate::{data, fmt, widgets};

const GAP: f32 = 12.0;

pub fn show(ui: &mut Ui, s: &TelemetryState) {
    let w = data::weapons(s);
    if widgets::is_wide(ui) {
        show_wide(ui, s, w);
        return;
    }
    header_plate(ui, w);
    ui.add_space(GAP);

    split(ui, 0.6, 860.0, |ui| weapons_card(ui, w, None), |ui| countermeasures_card(ui, w, None));
    ui.add_space(GAP);

    widgets::responsive_columns(ui, 2, 360.0, |ui, i| match i {
        0 => settings_card(ui, w, None),
        _ => turret_card(ui, s, None),
    });

    force_feedback_card(ui, s, None);
}

// ============================================================ Xeneon Edge (wide) layout

/// Ultra-wide layout (2560x720): one row of four columns that fills the page height.
fn show_wide(ui: &mut Ui, s: &TelemetryState, w: Option<&WeaponsFrame>) {
    let top = ui.cursor().top();
    let bottom = Some(top + widgets::page_height(ui).min(ui.clip_rect().bottom() - top) - 2.0);
    wide_row(ui, &[1.05, 1.2, 0.95, 1.0], |ui, col| match col {
        0 => {
            header_plate_wide(ui, w);
            ui.add_space(GAP);
            settings_card(ui, w, bottom);
        }
        1 => weapons_card(ui, w, bottom),
        2 => {
            countermeasures_card(ui, w, None);
            ui.add_space(GAP);
            turret_card(ui, s, bottom);
        }
        _ => force_feedback_card(ui, s, bottom),
    });
}

/// Side-by-side columns with relative widths.
fn wide_row(ui: &mut Ui, weights: &[f32], mut add: impl FnMut(&mut Ui, usize)) {
    let avail = ui.available_width();
    let total: f32 = weights.iter().sum();
    let free = avail - GAP * (weights.len() as f32 - 1.0);
    ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing.x = GAP;
        for (i, wt) in weights.iter().enumerate() {
            let cw = (free * wt / total).floor();
            ui.allocate_ui_with_layout(Vec2::new(cw, 0.0), egui::Layout::top_down(egui::Align::Min), |ui| {
                ui.set_width(cw);
                add(ui, i);
            });
        }
    });
}

/// Inside a panel body: grow the body so the panel ends at `bottom` (panel bottom margin = 12).
fn fill_to(ui: &mut Ui, bottom: Option<f32>) {
    if let Some(b) = bottom {
        let h = b - 12.0 - ui.cursor().top();
        if h > 0.0 {
            ui.set_min_height(h);
        }
    }
}

/// Header plate compacted into a column: preset block + name, then a 2x2 grid of chips.
fn header_plate_wide(ui: &mut Ui, w: Option<&WeaponsFrame>) {
    let Some(w) = w else {
        plate(ui, theme::muted(), |ui| {
            ui.horizontal(|ui| {
                reticle_icon(ui, 64.0, theme::muted(), true);
                ui.add_space(8.0);
                ui.vertical(|ui| {
                    ui.add_space(6.0);
                    ui.label(caps(tr("Contrôle de tir · hors ligne"), 12.0, theme::muted()));
                    ui.label(RichText::new(tr("ARMES INACTIVES")).font(theme::font_display(20.0)).color(theme::text_bright()).extra_letter_spacing(2.0));
                });
            });
            ui.add_space(4.0);
            ui.label(RichText::new(tr("Aucune commande d'armes disponible : prenez un poste pilote ou une tourelle.")).color(theme::muted()));
        });
        return;
    };
    plate(ui, theme::accent(), |ui| {
        let aw = ui.available_width();
        ui.horizontal(|ui| {
            let (r, _) = ui.allocate_exact_size(Vec2::new(74.0, 68.0), Sense::hover());
            let p = ui.painter();
            let pts = widgets::chamfer(r, 10.0);
            p.add(Shape::convex_polygon(pts.clone(), alpha(theme::accent(), 0.12), Stroke::NONE));
            p.add(Shape::closed_line(pts, Stroke::new(1.5, theme::accent())));
            p.text(r.center_top() + Vec2::new(0.0, 7.0), Align2::CENTER_TOP, "PRESET", theme::font_bold(10.5), alpha(theme::accent(), 0.8));
            p.text(r.center() + Vec2::new(0.0, 7.0), Align2::CENTER_CENTER, format!("{:02}", w.preset_index + 1), theme::font_mono(32.0), theme::accent());
            ui.add_space(4.0);
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 2.0;
                ui.label(RichText::new(tr("CONTRÔLE DE TIR")).font(theme::font_mono(12.0)).color(alpha(theme::accent(), 0.8)));
                let name = if w.preset_name.is_empty() { "—" } else { w.preset_name.as_str() };
                let upper = name.to_uppercase();
                let room = ui.available_width();
                let mut size = 24.0;
                while size > 15.0 {
                    let gw = ui.painter().layout_no_wrap(upper.clone(), theme::font_display(size), theme::text_bright()).size().x
                        + upper.chars().count() as f32 * 2.0;
                    if gw <= room {
                        break;
                    }
                    size -= 1.0;
                }
                ui.label(RichText::new(upper).font(theme::font_display(size)).color(theme::text_bright()).extra_letter_spacing(2.0));
                ui.label(RichText::new(trf!("Préréglage n° {}", "Preset no. {}", w.preset_index + 1)).font(theme::font_mono(13.0)).color(theme::muted()));
            });
        });
        ui.add_space(8.0);
        let gap = 8.0;
        let half = ((aw - gap) / 2.0).floor();
        let n = w.weapons.len();
        let powered = w.weapons.iter().filter(|x| x.is_powered).count();
        let ready = w.weapons.iter().filter(|x| x.ready_to_fire).count();
        let inp = w.weapons.iter().filter(|x| x.contained_in_preset).count();
        let frac = |k: usize| format!("{k}/{n}");
        let tone = |k: usize| if n == 0 { theme::muted() } else if k == n { theme::good() } else if k == 0 { theme::bad() } else { theme::warn() };
        ui.spacing_mut().item_spacing = Vec2::new(gap, gap);
        ui.horizontal(|ui| {
            chip_w(ui, half, tr("Alimentées"), &frac(powered), tone(powered));
            chip_w(ui, half, tr("Prêtes au tir"), &frac(ready), tone(ready));
        });
        ui.horizontal(|ui| {
            chip_w(ui, half, tr("Dans le préréglage"), &frac(inp), theme::accent());
            match &w.settings {
                Some(st) => {
                    let (txt, c) = if st.gimbals_locked { (tr("VERROUILLÉS"), theme::warn()) } else { (tr("LIBRES"), theme::primary()) };
                    let (r, _) = ui.allocate_exact_size(Vec2::new(half, 60.0), Sense::hover());
                    let p = ui.painter();
                    recess(p, r, alpha(c, 0.5));
                    p.text(r.left_top() + Vec2::new(11.0, 8.0), Align2::LEFT_TOP, tr("CARDANS"), theme::font_bold(11.0), theme::muted());
                    p.text(r.left_bottom() + Vec2::new(11.0, -9.0), Align2::LEFT_BOTTOM, txt, theme::font_bold(17.0), c);
                }
                None => chip_w(ui, half, tr("Cardans"), "—", theme::muted()),
            }
        });
    });
}

/// [`chip`] with a fixed width.
fn chip_w(ui: &mut Ui, w: f32, caption: &str, value: &str, color: Color32) {
    let (r, _) = ui.allocate_exact_size(Vec2::new(w, 60.0), Sense::hover());
    let p = ui.painter();
    recess(p, r, alpha(color, 0.45));
    p.text(r.left_top() + Vec2::new(11.0, 8.0), Align2::LEFT_TOP, caption.to_uppercase(), theme::font_bold(11.0), theme::muted());
    p.text(r.left_bottom() + Vec2::new(11.0, -8.0), Align2::LEFT_BOTTOM, value, theme::font_mono(24.0), color);
}

// ============================================================ helpers

fn split(ui: &mut Ui, ratio: f32, min_total: f32, left: impl FnOnce(&mut Ui), right: impl FnOnce(&mut Ui)) {
    let avail = ui.available_width();
    if avail < min_total {
        left(ui);
        ui.add_space(GAP);
        right(ui);
        return;
    }
    let lw = ((avail - GAP) * ratio).floor();
    let rw = avail - GAP - lw;
    ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing.x = GAP;
        ui.allocate_ui_with_layout(Vec2::new(lw, 0.0), egui::Layout::top_down(egui::Align::Min), |ui| {
            ui.set_width(lw);
            left(ui);
        });
        ui.allocate_ui_with_layout(Vec2::new(rw, 0.0), egui::Layout::top_down(egui::Align::Min), |ui| {
            ui.set_width(rw);
            right(ui);
        });
    });
}

fn plate<R>(ui: &mut Ui, accent: Color32, body: impl FnOnce(&mut Ui) -> R) -> R {
    let bg = ui.painter().add(Shape::Noop);
    let inner = egui::Frame::new()
        .inner_margin(Margin { left: 18, right: 18, top: 12, bottom: 12 })
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            body(ui)
        });
    let rect = inner.response.rect;
    let mut shapes = widgets::paint_plate(rect, 16.0, theme::panel_hi(), theme::line_bright(), accent);
    let sheen = Rect::from_min_max(rect.left_top() + Vec2::new(16.0, 1.0), Pos2::new(rect.left() + rect.width() * 0.45, rect.bottom() - 1.0));
    let mut mesh = egui::epaint::Mesh::default();
    let l = alpha(accent, 0.10);
    for (pos, c) in [
        (sheen.left_top(), l),
        (sheen.right_top(), Color32::TRANSPARENT),
        (sheen.right_bottom(), Color32::TRANSPARENT),
        (sheen.left_bottom(), l),
    ] {
        mesh.vertices.push(egui::epaint::Vertex { pos, uv: egui::epaint::WHITE_UV, color: c });
    }
    mesh.indices.extend_from_slice(&[0, 1, 2, 0, 2, 3]);
    shapes.push(Shape::mesh(mesh));
    ui.painter().set(bg, Shape::Vec(shapes));
    inner.inner
}

fn recess(p: &Painter, rect: Rect, border: Color32) {
    let pts = widgets::chamfer(rect, 6.0);
    p.add(Shape::convex_polygon(pts.clone(), theme::dark(2, 6, 12, 215), Stroke::NONE));
    let shade = Rect::from_min_max(rect.left_top() + Vec2::new(6.0, 1.0), Pos2::new(rect.right() - 1.0, rect.top() + 7.0));
    theme::vertical_gradient(p, shade, theme::dark(0, 0, 0, 110), Color32::TRANSPARENT);
    p.add(Shape::closed_line(pts, Stroke::new(1.0, border)));
}

fn caps(text: &str, size: f32, color: Color32) -> RichText {
    RichText::new(text.to_uppercase()).font(theme::font_bold(size)).color(color).extra_letter_spacing(1.0)
}

fn led(p: &Painter, c: Pos2, on: bool, color: Color32, glow: f32) {
    if on {
        p.circle_filled(c, 7.5, alpha(color, 0.18 * glow));
        p.circle_filled(c, 4.0, alpha(color, glow.max(0.35)));
    } else {
        p.circle_filled(c, 4.0, theme::off());
        p.circle_stroke(c, 4.0, Stroke::new(1.0, alpha(theme::line_bright(), 0.6)));
    }
}

fn animate(ui: &Ui) {
    ui.ctx().request_repaint_after(std::time::Duration::from_millis(50));
}

/// Summary chip: caption + big mono value, recessed.
fn chip(ui: &mut Ui, caption: &str, value: &str, color: Color32) {
    let cg = ui.painter().layout_no_wrap(caption.to_uppercase(), theme::font_bold(11.0), theme::muted());
    let w = (cg.size().x + 24.0).max(96.0);
    let (r, _) = ui.allocate_exact_size(Vec2::new(w, 60.0), Sense::hover());
    let p = ui.painter();
    recess(p, r, alpha(color, 0.45));
    p.galley(r.left_top() + Vec2::new(11.0, 8.0), cg, theme::muted());
    p.text(r.left_bottom() + Vec2::new(11.0, -8.0), Align2::LEFT_BOTTOM, value, theme::font_mono(24.0), color);
}

// ============================================================ header

fn header_plate(ui: &mut Ui, w: Option<&WeaponsFrame>) {
    let Some(w) = w else {
        plate(ui, theme::muted(), |ui| {
            ui.horizontal(|ui| {
                reticle_icon(ui, 64.0, theme::muted(), true);
                ui.add_space(8.0);
                ui.vertical(|ui| {
                    ui.add_space(6.0);
                    ui.label(caps(tr("Contrôle de tir · hors ligne"), 12.0, theme::muted()));
                    ui.label(RichText::new(tr("SYSTÈMES D'ARMES INACTIFS")).font(theme::font_display(22.0)).color(theme::text_bright()).extra_letter_spacing(2.0));
                    ui.label(RichText::new(tr("Aucune commande d'armes disponible : prenez un poste pilote ou une tourelle.")).color(theme::muted()));
                });
            });
        });
        return;
    };
    let name = if w.preset_name.is_empty() { "—" } else { w.preset_name.as_str() };
    let name_w = ui.painter().layout_no_wrap(name.to_uppercase(), theme::font_display(26.0), theme::text_bright()).size().x;
    let name_w = (name_w + name.chars().count() as f32 * 2.0).max(280.0) + 90.0;
    plate(ui, theme::accent(), |ui| {
        if ui.available_width() >= name_w + 560.0 {
            ui.horizontal(|ui| {
                preset_title(ui, w);
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| preset_chips(ui, w));
            });
        } else {
            ui.horizontal(|ui| preset_title(ui, w));
            ui.add_space(6.0);
            let aw = ui.available_width();
            ui.allocate_ui_with_layout(Vec2::new(aw, 60.0), egui::Layout::right_to_left(egui::Align::Center), |ui| preset_chips(ui, w));
        }
    });
}

fn preset_title(ui: &mut Ui, w: &WeaponsFrame) {
    // Preset index block.
    let (r, _) = ui.allocate_exact_size(Vec2::new(74.0, 68.0), Sense::hover());
    let p = ui.painter();
    let pts = widgets::chamfer(r, 10.0);
    p.add(Shape::convex_polygon(pts.clone(), alpha(theme::accent(), 0.12), Stroke::NONE));
    p.add(Shape::closed_line(pts, Stroke::new(1.5, theme::accent())));
    p.text(r.center_top() + Vec2::new(0.0, 7.0), Align2::CENTER_TOP, "PRESET", theme::font_bold(10.5), alpha(theme::accent(), 0.8));
    p.text(r.center() + Vec2::new(0.0, 7.0), Align2::CENTER_CENTER, format!("{:02}", w.preset_index + 1), theme::font_mono(32.0), theme::accent());
    ui.add_space(6.0);
    ui.vertical(|ui| {
        ui.spacing_mut().item_spacing.y = 2.0;
        ui.label(RichText::new(tr("CONTRÔLE DE TIR · PRÉRÉGLAGE ACTIF")).font(theme::font_mono(12.0)).color(alpha(theme::accent(), 0.8)));
        let name = if w.preset_name.is_empty() { "—" } else { w.preset_name.as_str() };
        ui.label(RichText::new(name.to_uppercase()).font(theme::font_display(26.0)).color(theme::text_bright()).extra_letter_spacing(2.0));
        ui.label(RichText::new(trf!("Préréglage n° {}", "Preset no. {}", w.preset_index + 1)).font(theme::font_mono(13.0)).color(theme::muted()));
    });
}

fn preset_chips(ui: &mut Ui, w: &WeaponsFrame) {
    ui.spacing_mut().item_spacing.x = 10.0;
    let n = w.weapons.len();
    let powered = w.weapons.iter().filter(|x| x.is_powered).count();
    let ready = w.weapons.iter().filter(|x| x.ready_to_fire).count();
    let inp = w.weapons.iter().filter(|x| x.contained_in_preset).count();
    let frac = |k: usize| format!("{k}/{n}");
    let tone = |k: usize| if n == 0 { theme::muted() } else if k == n { theme::good() } else if k == 0 { theme::bad() } else { theme::warn() };
    if let Some(st) = &w.settings {
        let (txt, c) = if st.gimbals_locked { (tr("VERROUILLÉS"), theme::warn()) } else { (tr("LIBRES"), theme::primary()) };
        let cg = ui.painter().layout_no_wrap(txt.into(), theme::font_bold(17.0), c);
        let (r, _) = ui.allocate_exact_size(Vec2::new(cg.size().x.max(70.0) + 24.0, 60.0), Sense::hover());
        let p = ui.painter();
        recess(p, r, alpha(c, 0.5));
        p.text(r.left_top() + Vec2::new(11.0, 8.0), Align2::LEFT_TOP, tr("CARDANS"), theme::font_bold(11.0), theme::muted());
        p.galley(Pos2::new(r.left() + 11.0, r.bottom() - 9.0 - cg.size().y), cg, c);
    }
    chip(ui, tr("Dans le préréglage"), &frac(inp), theme::accent());
    chip(ui, tr("Prêtes au tir"), &frac(ready), tone(ready));
    chip(ui, tr("Alimentées"), &frac(powered), tone(powered));
}

/// Painted targeting reticle.
fn reticle_icon(ui: &mut Ui, size: f32, color: Color32, sweep: bool) {
    let (r, _) = ui.allocate_exact_size(Vec2::splat(size), Sense::hover());
    let p = ui.painter();
    let c = r.center();
    let rad = size * 0.42;
    p.circle_stroke(c, rad, Stroke::new(1.2, alpha(color, 0.8)));
    p.circle_stroke(c, rad * 0.55, Stroke::new(1.0, alpha(color, 0.45)));
    for d in [Vec2::X, -Vec2::X, Vec2::Y, -Vec2::Y] {
        p.line_segment([c + d * rad * 0.7, c + d * (rad + 5.0)], Stroke::new(1.5, color));
    }
    p.circle_filled(c, 2.0, color);
    if sweep {
        let t = ui.input(|i| i.time);
        animate(ui);
        let a = (t * 1.4) as f32;
        p.line_segment([c, c + Vec2::new(a.cos(), a.sin()) * rad], Stroke::new(1.5, alpha(theme::primary(), 0.6)));
    }
}

// ============================================================ weapons list

fn weapons_card(ui: &mut Ui, w: Option<&WeaponsFrame>, bottom: Option<f32>) {
    widgets::panel_tinted(ui, tr("Armement"), "WPN-01", theme::accent(), |ui| {
        fill_to(ui, bottom);
        let Some(w) = w else {
            widgets::placeholder(ui, tr("Aucune commande d'armes disponible"));
            return;
        };
        if w.weapons.is_empty() {
            widgets::placeholder(ui, tr("Aucune arme"));
            return;
        }
        // Column legend.
        let (r, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 16.0), Sense::hover());
        let p = ui.painter();
        p.text(r.left_center() + Vec2::new(4.0, 0.0), Align2::LEFT_CENTER, tr("POINT D'EMPORT"), theme::font_bold(11.0), theme::muted());
        let cols = status_columns(r);
        p.text(Pos2::new(cols[0], r.center().y), Align2::CENTER_CENTER, tr("ALIMENTÉE"), theme::font_bold(11.0), theme::muted());
        p.text(Pos2::new(cols[1], r.center().y), Align2::CENTER_CENTER, tr("PRÊTE"), theme::font_bold(11.0), theme::muted());
        p.text(Pos2::new(cols[2], r.center().y), Align2::CENTER_CENTER, tr("PRÉRÉGLAGE"), theme::font_bold(11.0), theme::muted());
        ui.add_space(2.0);
        let t = ui.input(|i| i.time);
        for (i, wp) in w.weapons.iter().enumerate() {
            weapon_row(ui, i, wp, t);
        }
    });
}

/// X centers of the three status columns of a weapon row.
fn status_columns(r: Rect) -> [f32; 3] {
    let right = r.right() - 14.0;
    [right - 190.0, right - 118.0, right - 40.0]
}

fn weapon_row(ui: &mut Ui, i: usize, wp: &WeaponState, t: f64) {
    let (r, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 52.0), Sense::hover());
    let p = ui.painter();
    let inp = wp.contained_in_preset;
    let (state_txt, state_c) = if wp.ready_to_fire {
        (tr("PRÊTE AU TIR"), theme::good())
    } else if wp.is_powered {
        (tr("EN CHARGE"), theme::warn())
    } else {
        (tr("HORS TENSION"), theme::bad())
    };
    let charging = wp.is_powered && !wp.ready_to_fire;
    if charging {
        animate(ui);
    }
    let pts = widgets::chamfer(r, 9.0);
    let fill = if inp { alpha(theme::accent(), 0.09) } else { theme::dark(2, 6, 12, 200) };
    p.add(Shape::convex_polygon(pts.clone(), fill, Stroke::NONE));
    if inp {
        theme::horizontal_gradient(p, Rect::from_min_max(r.left_top() + Vec2::new(9.0, 1.0), Pos2::new(r.left() + r.width() * 0.5, r.bottom() - 1.0)), alpha(theme::accent(), 0.10), Color32::TRANSPARENT);
    }
    p.add(Shape::closed_line(pts, Stroke::new(1.0, if inp { alpha(theme::accent(), 0.8) } else { theme::line() })));
    // Accent strip.
    p.rect_filled(Rect::from_min_size(r.left_top() + Vec2::new(0.0, 12.0), Vec2::new(3.0, r.height() - 18.0)), 0.0, if inp { theme::accent() } else { alpha(state_c, 0.5) });
    // Slot number.
    p.text(r.left_center() + Vec2::new(14.0, 0.0), Align2::LEFT_CENTER, format!("{:02}", i + 1), theme::font_mono(18.0), if inp { theme::accent() } else { theme::muted() });
    // Name + state.
    let name = if wp.name.is_empty() { "—" } else { wp.name.as_str() };
    let cols = status_columns(r);
    let name_max = cols[0] - 40.0 - (r.left() + 50.0);
    let ng = p.layout(name.to_owned(), theme::font_bold(16.0), if wp.is_powered { theme::text_bright() } else { theme::muted() }, name_max.max(60.0));
    let ny = r.top() + 8.0;
    let nh = ng.size().y.min(22.0);
    p.galley(Pos2::new(r.left() + 50.0, ny), ng, theme::text_bright());
    let k = if charging { 0.4 + 0.6 * theme::pulse(t, 1.5) } else { 1.0 };
    p.text(Pos2::new(r.left() + 50.0, ny + nh + 2.0), Align2::LEFT_TOP, state_txt, theme::font_bold(11.5), alpha(state_c, k));
    // Status LEDs.
    let cy = r.center().y;
    led(p, Pos2::new(cols[0], cy), wp.is_powered, theme::good(), 1.0);
    led(p, Pos2::new(cols[1], cy), wp.ready_to_fire || charging, if wp.ready_to_fire { theme::good() } else { theme::warn() }, k);
    // Preset tag.
    let tag = Rect::from_center_size(Pos2::new(cols[2], cy), Vec2::new(58.0, 22.0));
    if inp {
        p.add(Shape::convex_polygon(widgets::chamfer(tag, 5.0), theme::accent(), Stroke::NONE));
        p.text(tag.center(), Align2::CENTER_CENTER, tr("ARMÉE"), theme::font_bold(12.0), theme::bg_deep());
    } else {
        p.add(Shape::closed_line(widgets::chamfer(tag, 5.0), Stroke::new(1.0, theme::line())));
        p.text(tag.center(), Align2::CENTER_CENTER, "—", theme::font_mono(12.0), theme::muted());
    }
    resp.on_hover_text(trf!(
        "{name}\nAlimentée : {}\nPrête : {}\nDans le préréglage : {}", "{name}\nPowered: {}\nReady: {}\nIn the preset: {}",
        fmt::yes_no(wp.is_powered),
        fmt::yes_no(wp.ready_to_fire),
        fmt::yes_no(inp)
    ));
    ui.add_space(6.0 - ui.spacing().item_spacing.y);
}

// ============================================================ countermeasures

fn countermeasures_card(ui: &mut Ui, w: Option<&WeaponsFrame>, bottom: Option<f32>) {
    widgets::panel_tinted(ui, tr("Contre-mesures"), "CMS-02", theme::warn(), |ui| {
        fill_to(ui, bottom);
        let Some(w) = w else {
            widgets::placeholder(ui, tr("Indisponible"));
            return;
        };
        if w.countermeasures.is_empty() {
            widgets::placeholder(ui, tr("Aucune contre-mesure"));
            return;
        }
        for (k, cm) in w.countermeasures.iter().enumerate() {
            if k > 0 {
                ui.add_space(8.0);
            }
            let color = match CountermeasureType::try_from(cm.r#type) {
                Ok(CountermeasureType::Decoy) => theme::accent(),
                Ok(CountermeasureType::Noise) => theme::shield(),
                _ => theme::primary(),
            };
            // Largest amount seen = magazine capacity.
            let id = egui::Id::unique(("wpn_cm_cap", cm.r#type));
            let seen = ui.data_mut(|d| {
                let m = d.get_temp_mut_or_default::<u32>(id);
                *m = (*m).max(cm.amount);
                *m
            });
            let cap = seen.max(cm.amount).max(1);
            magazine(ui, fmt::label_countermeasure(cm.r#type), cm.amount, cap, color);
        }
    });
}

fn magazine(ui: &mut Ui, label: &str, amount: u32, cap: u32, color: Color32) {
    let ratio = amount as f32 / cap as f32;
    let c = if amount == 0 {
        theme::bad()
    } else if ratio < 0.25 {
        theme::warn()
    } else {
        color
    };
    let avail = ui.available_width();
    let per_row = ((avail - 24.0) / 40.0).clamp(8.0, 12.0) as usize;
    let rows = (cap as usize).div_ceil(per_row);
    let pip_h = 18.0;
    let h = 58.0 + rows as f32 * (pip_h + 4.0) + 6.0;
    let (r, _) = ui.allocate_exact_size(Vec2::new(avail, h), Sense::hover());
    let p = ui.painter();
    recess(p, r, alpha(c, 0.4));
    p.text(r.left_top() + Vec2::new(12.0, 9.0), Align2::LEFT_TOP, label.to_uppercase(), theme::font_bold(13.0), theme::text());
    let status = if amount == 0 {
        tr("VIDE")
    } else if ratio < 0.25 {
        tr("NIVEAU BAS")
    } else {
        tr("PRÊT")
    };
    p.text(r.left_top() + Vec2::new(12.0, 27.0), Align2::LEFT_TOP, status, theme::font_bold(11.0), alpha(c, 0.85));
    // Big counter.
    let cg = p.layout_no_wrap(format!("/{cap}"), theme::font_mono(14.0), theme::muted());
    let cw = cg.size().x;
    p.galley(Pos2::new(r.right() - 12.0 - cw, r.top() + 30.0), cg, theme::muted());
    p.text(Pos2::new(r.right() - 16.0 - cw, r.top() + 46.0), Align2::RIGHT_BOTTOM, format!("{amount:02}"), theme::font_mono(38.0), c);
    // Pips (ammo-style).
    let x0 = r.left() + 12.0;
    let usable = r.width() - 24.0;
    let gap = 4.0;
    let pw = (usable - gap * (per_row as f32 - 1.0)) / per_row as f32;
    for i in 0..cap as usize {
        let row = i / per_row;
        let col = i % per_row;
        let pr = Rect::from_min_size(
            Pos2::new(x0 + col as f32 * (pw + gap), r.top() + 56.0 + row as f32 * (pip_h + 4.0)),
            Vec2::new(pw, pip_h),
        );
        let skew = 4.0_f32.min(pw * 0.3);
        let pts = vec![pr.left_bottom(), pr.left_top() + Vec2::new(skew, 0.0), pr.right_top(), pr.right_bottom() - Vec2::new(skew, 0.0)];
        if (i as u32) < amount {
            p.add(Shape::convex_polygon(pts.clone(), c, Stroke::NONE));
            p.add(Shape::closed_line(pts, Stroke::new(2.0, alpha(c, 0.15))));
        } else {
            p.add(Shape::convex_polygon(pts.clone(), theme::off(), Stroke::NONE));
            p.add(Shape::closed_line(pts, Stroke::new(1.0, alpha(theme::line(), 0.8))));
        }
    }
}

// ============================================================ settings & turret

fn settings_card(ui: &mut Ui, w: Option<&WeaponsFrame>, bottom: Option<f32>) {
    widgets::panel(ui, tr("Réglages des armes"), "CFG-03", |ui| {
        fill_to(ui, bottom);
        let Some(st) = w.and_then(|w| w.settings.as_ref()) else {
            widgets::placeholder(ui, tr("Indisponible"));
            return;
        };
        let items = [
            (tr("Convergence par défaut"), st.fallback_convergence_distance),
            (tr("Interface agrandie"), st.magnified_ui),
            (tr("Lignes de précision"), st.precision_lines),
            (tr("Tir décalé"), st.staggered_fire),
            (tr("Pips de compensation"), st.use_lag_pips),
            (tr("Pip unique"), st.use_single_pips),
            (tr("Pips estompés"), st.use_fading_pips),
            (tr("Cardans verrouillés"), st.gimbals_locked),
        ];
        let avail = ui.available_width();
        // Two tiles per row need ~260 px each (long French labels).
        let per_row = if avail > 380.0 && (bottom.is_none() || avail > 530.0) { 2 } else { 1 };
        let gap = 6.0;
        let tw = (avail - gap * (per_row as f32 - 1.0)) / per_row as f32;
        for row in items.chunks(per_row) {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = gap;
                for (n, on) in row {
                    toggle_tile(ui, tw, n, *on);
                }
            });
            ui.add_space(gap - ui.spacing().item_spacing.y);
        }
    });
}

fn toggle_tile(ui: &mut Ui, w: f32, name: &str, on: bool) {
    let (r, _) = ui.allocate_exact_size(Vec2::new(w, 34.0), Sense::hover());
    let p = ui.painter();
    recess(p, r, if on { alpha(theme::good(), 0.4) } else { alpha(theme::line(), 0.8) });
    let sw = Rect::from_center_size(Pos2::new(r.left() + 24.0, r.center().y), Vec2::new(26.0, 12.0));
    p.rect_filled(sw, 6.0, if on { alpha(theme::good(), 0.25) } else { theme::off() });
    p.rect_stroke(sw, 6.0, Stroke::new(1.0, if on { theme::good() } else { theme::line() }), egui::StrokeKind::Inside);
    let kx = if on { sw.right() - 6.0 } else { sw.left() + 6.0 };
    p.circle_filled(Pos2::new(kx, sw.center().y), 4.0, if on { theme::good() } else { theme::muted() });
    p.text(r.left_center() + Vec2::new(46.0, 0.0), Align2::LEFT_CENTER, name, theme::font_body(14.5), if on { theme::text_bright() } else { theme::muted() });
    p.text(r.right_center() - Vec2::new(10.0, 0.0), Align2::RIGHT_CENTER, if on { "ON" } else { "OFF" }, theme::font_mono(11.5), if on { theme::good() } else { alpha(theme::muted(), 0.7) });
}

fn turret_card(ui: &mut Ui, s: &TelemetryState, bottom: Option<f32>) {
    let t = data::turret(s);
    let accent = if t.is_some() { theme::primary() } else { theme::muted() };
    widgets::panel_tinted(ui, tr("Tourelle"), "TUR-04", accent, |ui| {
        fill_to(ui, bottom);
        ui.horizontal(|ui| {
            let size = 120.0;
            turret_scope(ui, size, t.is_some());
            ui.add_space(8.0);
            ui.vertical(|ui| {
                ui.add_space(8.0);
                match t {
                    None => {
                        ui.label(caps(tr("Poste de tir"), 11.5, theme::muted()));
                        ui.label(RichText::new(tr("INACTIF")).font(theme::font_display(20.0)).color(theme::muted()).extra_letter_spacing(2.0));
                        widgets::placeholder(ui, tr("Pas aux commandes d'une tourelle"));
                    }
                    Some(t) => {
                        ui.label(caps(tr("Poste de tir"), 11.5, theme::muted()));
                        ui.label(RichText::new(tr("TOURELLE ACTIVE")).font(theme::font_display(20.0)).color(theme::primary()).extra_letter_spacing(2.0));
                        ui.add_space(6.0);
                        let w = ui.available_width().min(300.0);
                        toggle_tile(ui, w, tr("Amplification de lumière"), t.light_amplification);
                    }
                }
            });
        });
    });
}

fn turret_scope(ui: &mut Ui, size: f32, active: bool) {
    let (r, _) = ui.allocate_exact_size(Vec2::splat(size), Sense::hover());
    let p = ui.painter_at(r.expand(2.0));
    let c = r.center();
    let rad = size * 0.46;
    let col = if active { theme::primary() } else { theme::muted() };
    let t = ui.input(|i| i.time);
    p.circle_filled(c, rad, theme::dark(2, 7, 14, 210));
    p.circle_stroke(c, rad, Stroke::new(1.5, alpha(col, 0.8)));
    p.circle_stroke(c, rad * 0.66, Stroke::new(1.0, alpha(col, 0.35)));
    p.circle_stroke(c, rad * 0.33, Stroke::new(1.0, alpha(col, 0.25)));
    for i in 0..36 {
        let a = (i as f32 * 10.0).to_radians();
        let d = Vec2::new(a.cos(), a.sin());
        let len = if i % 9 == 0 { 8.0 } else { 3.0 };
        p.line_segment([c + d * rad, c + d * (rad - len)], Stroke::new(1.0, alpha(col, 0.7)));
    }
    p.line_segment([c - Vec2::new(rad, 0.0), c - Vec2::new(8.0, 0.0)], Stroke::new(1.0, alpha(col, 0.6)));
    p.line_segment([c + Vec2::new(8.0, 0.0), c + Vec2::new(rad, 0.0)], Stroke::new(1.0, alpha(col, 0.6)));
    p.line_segment([c - Vec2::new(0.0, rad), c - Vec2::new(0.0, 8.0)], Stroke::new(1.0, alpha(col, 0.6)));
    p.line_segment([c + Vec2::new(0.0, 8.0), c + Vec2::new(0.0, rad)], Stroke::new(1.0, alpha(col, 0.6)));
    if active {
        animate(ui);
        // Rotating sweep.
        let a = (t * 1.2) as f32;
        for k in 0..12 {
            let aa = a - k as f32 * 0.05;
            p.line_segment([c, c + Vec2::new(aa.cos(), aa.sin()) * rad], Stroke::new(2.0, alpha(theme::primary(), 0.5 * (1.0 - k as f32 / 12.0))));
        }
        p.circle_stroke(c, 6.0 + 2.0 * theme::pulse(t, 1.0), Stroke::new(1.5, theme::accent()));
    }
    p.circle_filled(c, 2.0, col);
}

// ============================================================ force feedback

fn force_feedback_card(ui: &mut Ui, s: &TelemetryState, bottom: Option<f32>) {
    widgets::panel_tinted(ui, tr("Retour de force"), "HFB-05", theme::violet(), |ui| {
        fill_to(ui, bottom);
        let Some(ff) = data::force_feedback(s) else {
            widgets::placeholder(ui, tr("Aucune donnée de retour de force"));
            return;
        };
        // Wide layout: the three blocks are stacked in a narrow column, so make them shorter.
        let (vu_h, scope_max) = if bottom.is_some() { (128.0, 120.0) } else { (176.0, 150.0) };
        widgets::responsive_columns(ui, 3, 300.0, |ui, i| match i {
            0 => {
                section_label(ui, tr("Vibrations"));
                ui.horizontal(|ui| {
                    let w = (ui.available_width() - 12.0) / 2.0;
                    ui.spacing_mut().item_spacing.x = 12.0;
                    vu_meter(ui, w, vu_h, tr("Recul (tir)"), ff.gunfire, theme::bad());
                    vu_meter(ui, w, vu_h, tr("Vibreur de manche"), ff.stick_shaker, theme::warn());
                });
            }
            1 => axes_block(ui, "Rotation", ff.angular.as_ref(), [tr("Tangage"), tr("Roulis"), tr("Lacet")], scope_max),
            _ => axes_block(ui, "Translation", ff.linear.as_ref(), [tr("Latéral"), "Longitudinal", "Vertical"], scope_max),
        });
        legend(ui);
    });
}

fn section_label(ui: &mut Ui, text: &str) {
    let (r, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 18.0), Sense::hover());
    let p = ui.painter();
    let g = p.layout_no_wrap(text.to_uppercase(), theme::font_bold(12.5), theme::muted());
    let gw = g.size().x;
    p.galley(Pos2::new(r.left(), r.center().y - g.size().y / 2.0), g, theme::muted());
    p.line_segment([Pos2::new(r.left() + gw + 8.0, r.center().y), Pos2::new(r.right(), r.center().y)], Stroke::new(1.0, theme::line()));
}

fn legend(ui: &mut Ui) {
    ui.horizontal(|ui| {
        for (txt, c) in [(tr("Résistance"), theme::accent()), (tr("Amortissement"), theme::primary())] {
            let (r, _) = ui.allocate_exact_size(Vec2::new(10.0, 10.0), Sense::hover());
            ui.painter().rect_filled(r, 0.0, c);
            ui.label(caps(txt, 11.5, theme::muted()));
            ui.add_space(10.0);
        }
    });
}

/// Vertical segmented level meter with a big value.
fn vu_meter(ui: &mut Ui, w: f32, h: f32, label: &str, v: f32, color: Color32) {
    let v = if v.is_finite() { v.clamp(0.0, 1.0) } else { 0.0 };
    let (r, _) = ui.allocate_exact_size(Vec2::new(w, h), Sense::hover());
    let p = ui.painter();
    recess(p, r, alpha(if v > 0.01 { color } else { theme::line() }, if v > 0.01 { 0.6 } else { 0.8 }));
    p.text(r.center_top() + Vec2::new(0.0, 8.0), Align2::CENTER_TOP, label.to_uppercase(), theme::font_bold(11.0), theme::muted());
    let bar = Rect::from_min_max(Pos2::new(r.center().x - 16.0, r.top() + 28.0), Pos2::new(r.center().x + 16.0, r.bottom() - 34.0));
    let n = 14;
    let gap = 2.0;
    let sh = (bar.height() - gap * (n as f32 - 1.0)) / n as f32;
    for i in 0..n {
        let f = (i as f32 + 1.0) / n as f32;
        let y1 = bar.bottom() - i as f32 * (sh + gap);
        let seg = Rect::from_min_max(Pos2::new(bar.left(), y1 - sh), Pos2::new(bar.right(), y1));
        let lit = v >= f - 0.5 / n as f32 && v > 0.0;
        let c = if f > 0.85 { theme::bad() } else { color };
        p.rect_filled(seg, 0.0, if lit { c } else { theme::off() });
        if lit {
            p.rect_filled(seg.expand2(Vec2::new(4.0, 0.0)), 0.0, alpha(c, 0.12));
        }
    }
    p.text(r.center_bottom() - Vec2::new(0.0, 8.0), Align2::CENTER_BOTTOM, format!("{v:.2}"), theme::font_mono(20.0), if v > 0.01 { color } else { theme::muted() });
}

/// Crosshair envelope (X/Y resistance & damping) plus per-axis bars.
fn axes_block(ui: &mut Ui, title: &str, a: Option<&FeedbackAxes>, names: [&str; 3], scope_max: f32) {
    section_label(ui, title);
    let Some(a) = a else {
        widgets::placeholder(ui, "—");
        return;
    };
    let vals: Vec<(f32, f32)> = [a.x.as_ref(), a.y.as_ref(), a.z.as_ref()]
        .iter()
        .map(|ax| ax.map(|x| (x.resistance.clamp(0.0, 1.0), x.damping.clamp(0.0, 1.0))).unwrap_or((0.0, 0.0)))
        .collect();
    ui.horizontal_top(|ui| {
        let size = (ui.available_width() * 0.42).clamp(110.0, scope_max);
        crosshair(ui, size, vals[0], vals[1], names);
        ui.add_space(4.0);
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = 2.0;
            for (n, (res, damp)) in names.iter().zip(&vals) {
                axis_bars(ui, n, *res, *damp);
            }
        });
    });
}

fn crosshair(ui: &mut Ui, size: f32, x: (f32, f32), y: (f32, f32), names: [&str; 3]) {
    let (r, _) = ui.allocate_exact_size(Vec2::splat(size), Sense::hover());
    let p = ui.painter_at(r.expand(2.0));
    let c = r.center();
    let half = size / 2.0 - 10.0;
    recess(&p, r, theme::line());
    // Grid.
    for k in 1..4 {
        let d = half * k as f32 / 4.0;
        p.rect_stroke(Rect::from_center_size(c, Vec2::splat(d * 2.0)), 0.0, Stroke::new(1.0, alpha(theme::line(), 0.5)), egui::StrokeKind::Middle);
    }
    p.line_segment([c - Vec2::new(half, 0.0), c + Vec2::new(half, 0.0)], Stroke::new(1.0, theme::line_bright()));
    p.line_segment([c - Vec2::new(0.0, half), c + Vec2::new(0.0, half)], Stroke::new(1.0, theme::line_bright()));
    // Resistance envelope.
    let res = Rect::from_center_size(c, Vec2::new(2.0 * half * x.0, 2.0 * half * y.0).max(Vec2::splat(2.0)));
    p.rect_filled(res, 0.0, alpha(theme::accent(), 0.18));
    p.rect_stroke(res, 0.0, Stroke::new(1.5, theme::accent()), egui::StrokeKind::Middle);
    // Damping envelope (corner brackets).
    let dmp = Rect::from_center_size(c, Vec2::new(2.0 * half * x.1, 2.0 * half * y.1).max(Vec2::splat(4.0)));
    let b = 6.0_f32.min(dmp.width() / 2.0).min(dmp.height() / 2.0);
    let s = Stroke::new(1.5, theme::primary());
    for (corner, dx, dy) in [
        (dmp.left_top(), 1.0, 1.0),
        (dmp.right_top(), -1.0, 1.0),
        (dmp.left_bottom(), 1.0, -1.0),
        (dmp.right_bottom(), -1.0, -1.0),
    ] {
        p.add(Shape::line(vec![corner + Vec2::new(b * dx, 0.0), corner, corner + Vec2::new(0.0, b * dy)], s));
    }
    p.circle_filled(c, 2.5, theme::text_bright());
    // Axis labels.
    let short = |n: &str| n.chars().take(3).collect::<String>().to_uppercase();
    p.text(Pos2::new(r.right() - 4.0, c.y - 3.0), Align2::RIGHT_BOTTOM, short(names[0]), theme::font_bold(10.0), theme::muted());
    p.text(Pos2::new(c.x + 4.0, r.top() + 3.0), Align2::LEFT_TOP, short(names[1]), theme::font_bold(10.0), theme::muted());
}

fn axis_bars(ui: &mut Ui, name: &str, res: f32, damp: f32) {
    let (r, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 40.0), Sense::hover());
    let p = ui.painter();
    p.text(r.left_top() + Vec2::new(0.0, 1.0), Align2::LEFT_TOP, name.to_uppercase(), theme::font_bold(12.0), theme::text());
    p.text(r.right_top() + Vec2::new(0.0, 1.0), Align2::RIGHT_TOP, format!("{res:.2} · {damp:.2}"), theme::font_mono(12.0), theme::muted());
    for (k, (v, c)) in [(res, theme::accent()), (damp, theme::primary())].into_iter().enumerate() {
        let y = r.top() + 20.0 + k as f32 * 9.0;
        let track = Rect::from_min_max(Pos2::new(r.left(), y), Pos2::new(r.right(), y + 5.0));
        p.rect_filled(track, 0.0, theme::off());
        if v > 0.0 {
            let fill = Rect::from_min_max(track.left_top(), Pos2::new(track.left() + track.width() * v, track.bottom()));
            p.rect_filled(fill.expand2(Vec2::new(0.0, 2.0)), 0.0, alpha(c, 0.12));
            p.rect_filled(fill, 0.0, c);
        }
    }
}
