//! "Journal": filterable mission log with a terminal feel.
//!
//! Also hosts a few small HUD form controls (search field, toggle switch, scanning loader)
//! shared with the Actions and Settings pages.

use sc_core::i18n::tr;
use egui::text::{LayoutJob, TextFormat};
use egui::{Align2, Color32, Margin, Pos2, Rect, Response, RichText, Sense, Shape, Stroke, Ui, Vec2};
use sc_core::{EventKind, EventLogEntry, TelemetryState};

use crate::theme::{self, alpha};
use crate::widgets;

const KINDS: [EventKind; 6] = [
    EventKind::Game,
    EventKind::Location,
    EventKind::Vehicle,
    EventKind::Economy,
    EventKind::Vitals,
    EventKind::System,
];

pub struct JournalUi {
    enabled: [bool; 6],
    search: String,
    auto_scroll: bool,
}

impl Default for JournalUi {
    fn default() -> Self {
        Self { enabled: [true; 6], search: String::new(), auto_scroll: true }
    }
}

pub fn kind_label(k: EventKind) -> &'static str {
    match k {
        EventKind::Game => tr("Jeu"),
        EventKind::Location => tr("Lieu"),
        EventKind::Vehicle => tr("Véhicule"),
        EventKind::Economy => tr("Économie"),
        EventKind::Vitals => tr("Santé"),
        EventKind::System => tr("Système"),
    }
}

pub fn kind_color(k: EventKind) -> Color32 {
    match k {
        EventKind::Game => theme::bad(),
        EventKind::Location => theme::primary(),
        EventKind::Vehicle => theme::shield(),
        EventKind::Economy => theme::accent(),
        EventKind::Vitals => theme::good(),
        EventKind::System => theme::muted(),
    }
}

fn kind_index(k: EventKind) -> usize {
    KINDS.iter().position(|x| *x == k).unwrap_or(0)
}

// ============================================================ page

pub fn show(ui: &mut Ui, s: &TelemetryState, st: &mut JournalUi) {
    let mut counts = [0usize; 6];
    for e in &s.events {
        counts[kind_index(e.kind)] += 1;
    }

    let needle = st.search.trim().to_lowercase();
    let rows: Vec<(usize, &EventLogEntry)> = s
        .events
        .iter()
        .enumerate()
        .filter(|(_, e)| st.enabled[kind_index(e.kind)])
        .filter(|(_, e)| needle.is_empty() || e.message.to_lowercase().contains(&needle))
        .collect();

    if widgets::is_wide(ui) {
        show_wide(ui, s, st, &counts, &rows, &needle);
        return;
    }

    // ---- control deck
    widgets::panel(ui, tr("Journal de mission"), "LOG-06", |ui| {
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = Vec2::new(8.0, 8.0);
            let all_on = st.enabled.iter().all(|b| *b);
            if filter_chip(ui, tr("Tous"), s.events.len(), theme::text_bright(), all_on).clicked() {
                st.enabled = [!all_on; 6];
            }
            let (r, _) = ui.allocate_exact_size(Vec2::new(9.0, 26.0), Sense::hover());
            ui.painter().line_segment(
                [Pos2::new(r.center().x, r.top() + 4.0), Pos2::new(r.center().x, r.bottom() - 4.0)],
                Stroke::new(1.0, theme::line_bright()),
            );
            for (i, k) in KINDS.iter().enumerate() {
                if filter_chip(ui, kind_label(*k), counts[i], kind_color(*k), st.enabled[i]).clicked() {
                    st.enabled[i] = !st.enabled[i];
                }
            }
        });
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            let w = (ui.available_width() - 330.0).clamp(220.0, 460.0);
            search_field(ui, &mut st.search, tr("message, lieu, véhicule…"), w);
            ui.add_space(10.0);
            toggle_switch(ui, &mut st.auto_scroll, tr("Défilement auto"));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.label(
                    RichText::new(format!("{:>3} / {}", rows.len(), s.events.len()))
                        .font(theme::font_mono(15.0))
                        .color(if rows.len() == s.events.len() { theme::primary() } else { theme::accent() }),
                );
                ui.label(
                    RichText::new(tr("AFFICHÉS"))
                        .font(theme::font_bold(12.0))
                        .color(theme::muted())
                        .extra_letter_spacing(1.2),
                );
            });
        });
    });
    ui.add_space(10.0);

    // ---- log
    log_panel(ui, s, st, &rows, &needle, 26.0);
}

/// Xeneon Edge (2560x720) layout: touch filter column on the left, log filling the rest.
fn show_wide(ui: &mut Ui, s: &TelemetryState, st: &mut JournalUi, counts: &[usize; 6], rows: &[(usize, &EventLogEntry)], needle: &str) {
    let h = ui.available_height();
    let side_w = 400.0;
    ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing.x = 12.0;
        ui.allocate_ui_with_layout(Vec2::new(side_w, h), egui::Layout::top_down(egui::Align::Min), |ui| {
            ui.set_width(side_w);
            let top = ui.cursor().top();
            widgets::panel(ui, tr("Journal de mission"), "LOG-06", |ui| {
                search_field(ui, &mut st.search, tr("message, lieu, véhicule…"), ui.available_width());
                ui.add_space(10.0);
                let w = ui.available_width();
                let cw = (w - 8.0) / 2.0;
                let all_on = st.enabled.iter().all(|b| *b);
                let chip = Vec2::new(w, 44.0);
                if touch_chip(ui, tr("Tous"), s.events.len(), theme::text_bright(), all_on, chip).clicked() {
                    st.enabled = [!all_on; 6];
                }
                ui.add_space(2.0);
                for pair in KINDS.chunks(2) {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 8.0;
                        for k in pair {
                            let i = kind_index(*k);
                            if touch_chip(ui, kind_label(*k), counts[i], kind_color(*k), st.enabled[i], Vec2::new(cw, 44.0)).clicked() {
                                st.enabled[i] = !st.enabled[i];
                            }
                        }
                    });
                }
                ui.add_space(8.0);
                widgets::section(ui, tr("Affichage"));
                // Whole row is a touch target for the auto-scroll switch.
                let (row, row_resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 44.0), Sense::click());
                if row_resp.hovered() {
                    ui.painter().rect_filled(row, 0.0, alpha(theme::primary(), 0.05));
                }
                let mut child = ui.new_child(egui::UiBuilder::new().max_rect(row.shrink2(Vec2::new(4.0, 0.0))).layout(
                    egui::Layout::left_to_right(egui::Align::Center),
                ));
                toggle_switch(&mut child, &mut st.auto_scroll, tr("Défilement auto"));
                child.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.label(
                        RichText::new(format!("{:>3} / {}", rows.len(), s.events.len()))
                            .font(theme::font_mono(16.0))
                            .color(if rows.len() == s.events.len() { theme::primary() } else { theme::accent() }),
                    );
                    ui.label(
                        RichText::new(tr("AFFICHÉS"))
                            .font(theme::font_bold(12.0))
                            .color(theme::muted())
                            .extra_letter_spacing(1.2),
                    );
                });
                if row_resp.clicked() {
                    st.auto_scroll = !st.auto_scroll;
                }
                ui.add_space(6.0);
                widgets::section(ui, tr("Répartition par canal"));
                ui.add_space(2.0);
                distribution_bar(ui, counts);
                if let Some(e) = s.events.back() {
                    ui.add_space(8.0);
                    widgets::section(ui, tr("Dernier événement"));
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(e.at.format("%H:%M:%S").to_string()).font(theme::font_mono(15.0)).color(theme::text_bright()));
                        ui.label(
                            RichText::new(kind_label(e.kind).to_uppercase())
                                .font(theme::font_bold(13.0))
                                .color(kind_color(e.kind)),
                        );
                    });
                    ui.label(RichText::new(e.message.replace('→', "›")).font(theme::font_body(15.0)).color(theme::text()));
                }
                // Stretch to the full column height.
                let extra = h - (ui.min_rect().bottom() - top) - 12.0 - ui.spacing().item_spacing.y;
                if extra > 0.0 {
                    ui.set_min_height(extra);
                }
            });
        });
        ui.allocate_ui_with_layout(Vec2::new(ui.available_width(), h), egui::Layout::top_down(egui::Align::Min), |ui| {
            log_panel(ui, s, st, rows, needle, 32.0);
        });
    });
}

fn log_panel(ui: &mut Ui, s: &TelemetryState, st: &JournalUi, rows: &[(usize, &EventLogEntry)], needle: &str, row_h: f32) {
    let title = if rows.is_empty() { tr("Flux d'événements") } else { tr("Flux d'événements · en direct") };
    widgets::panel(ui, title, "STREAM", |ui| {
        if rows.is_empty() {
            let (headline, sub) = if s.events.is_empty() {
                (tr("En attente de télémétrie"), tr("Les événements du jeu apparaîtront ici dès réception des premières trames."))
            } else {
                (tr("Aucun résultat"), tr("Aucun événement ne correspond aux filtres ou à la recherche actuels."))
            };
            empty_state(ui, headline, sub, ui.available_height().max(180.0) - 6.0);
            return;
        }

        column_header(ui);
        let newest = rows.len() - 1;
        ui.spacing_mut().item_spacing.y = 0.0;
        egui::ScrollArea::vertical()
            .id_salt("journal_log")
            .auto_shrink([false, false])
            .max_height(ui.available_height().max(120.0))
            .stick_to_bottom(st.auto_scroll)
            .show_rows(ui, row_h, rows.len(), |ui, range| {
                for i in range {
                    let (seq, e) = rows[i];
                    log_row(ui, row_h, i, seq, e, i == newest, needle);
                }
            });
    });
}

// ============================================================ log pieces

const COL_SEQ: f32 = 14.0;
const COL_TIME: f32 = 68.0;
const COL_TAG: f32 = 142.0;
const COL_MSG: f32 = 252.0;
const TAG_W: f32 = 96.0;

fn column_header(ui: &mut Ui) {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 20.0), Sense::hover());
    let p = ui.painter();
    p.rect_filled(rect, 0.0, alpha(theme::primary(), 0.05));
    p.line_segment([rect.left_bottom(), rect.right_bottom()], Stroke::new(1.0, theme::line()));
    let font = theme::font_bold(11.5);
    let y = rect.center().y;
    for (x, t) in [(COL_SEQ, "#"), (COL_TIME, tr("HEURE")), (COL_TAG, tr("CANAL")), (COL_MSG, "MESSAGE")] {
        p.text(Pos2::new(rect.left() + x, y), Align2::LEFT_CENTER, t, font.clone(), theme::muted());
    }
    p.text(Pos2::new(rect.right() - 10.0, y), Align2::RIGHT_CENTER, "T-LOCAL", font, alpha(theme::muted(), 0.6));
}

fn log_row(ui: &mut Ui, h: f32, i: usize, seq: usize, e: &EventLogEntry, newest: bool, needle: &str) {
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), h), Sense::hover());
    let p = ui.painter_at(rect);
    let color = kind_color(e.kind);
    let time = ui.input(|i| i.time);

    // Background: alternating tint, hover, newest glow.
    if newest {
        let a = 0.10 + 0.06 * theme::pulse(time, 0.8);
        theme::horizontal_gradient(&p, rect, alpha(theme::primary(), a), alpha(theme::primary(), 0.02));
        p.line_segment([rect.left_top(), rect.right_top()], Stroke::new(1.0, alpha(theme::primary(), 0.35)));
        p.line_segment([rect.left_bottom(), rect.right_bottom()], Stroke::new(1.0, alpha(theme::primary(), 0.35)));
        ui.ctx().request_repaint_after(std::time::Duration::from_millis(60));
    } else if i % 2 == 1 {
        p.rect_filled(rect, 0.0, Color32::from_rgba_unmultiplied(70, 140, 190, 14));
    }
    if resp.hovered() {
        p.rect_filled(rect, 0.0, alpha(color, 0.07));
    }

    // Left kind bar.
    p.rect_filled(Rect::from_min_size(rect.left_top() + Vec2::new(0.0, 3.0), Vec2::new(3.0, h - 6.0)), 0.0, color);

    let y = rect.center().y;
    let mono = theme::font_mono(13.5);
    p.text(
        Pos2::new(rect.left() + COL_SEQ, y),
        Align2::LEFT_CENTER,
        format!("{:04}", seq + 1),
        theme::font_mono(12.0),
        alpha(theme::muted(), 0.7),
    );
    p.text(
        Pos2::new(rect.left() + COL_TIME, y),
        Align2::LEFT_CENTER,
        e.at.format("%H:%M:%S").to_string(),
        mono,
        if newest { theme::text_bright() } else { theme::muted() },
    );

    // Kind tag: chamfered outline with the label.
    let tag = Rect::from_min_size(Pos2::new(rect.left() + COL_TAG, y - 9.0), Vec2::new(TAG_W, 18.0));
    let pts = widgets::chamfer(tag, 5.0);
    p.add(Shape::convex_polygon(pts.clone(), alpha(color, 0.12), Stroke::NONE));
    p.add(Shape::closed_line(pts, Stroke::new(1.0, alpha(color, 0.7))));
    p.text(
        tag.center(),
        Align2::CENTER_CENTER,
        kind_label(e.kind).to_uppercase(),
        theme::font_bold(12.0),
        color,
    );

    // Message with search highlight.
    let msg_x = rect.left() + COL_MSG;
    let base_color = if newest { theme::text_bright() } else { theme::text() };
    let job = highlight_job(&e.message, needle, base_color);
    let galley = ui.fonts_mut(|f| f.layout_job(job));
    let msg_w = galley.size().x;
    p.galley(Pos2::new(msg_x, y - galley.size().y / 2.0), galley, base_color);

    if newest {
        // Blinking terminal cursor and a "NOUVEAU" marker.
        if theme::pulse(time, 1.0) > 0.5 {
            p.rect_filled(
                Rect::from_min_size(Pos2::new(msg_x + msg_w + 6.0, y - 7.0), Vec2::new(8.0, 14.0)),
                0.0,
                alpha(theme::primary(), 0.85),
            );
        }
        p.text(
            Pos2::new(rect.right() - 10.0, y),
            Align2::RIGHT_CENTER,
            tr("› DERNIER"),
            theme::font_bold(12.0),
            theme::primary(),
        );
    }
}

fn highlight_job(msg: &str, needle: &str, color: Color32) -> LayoutJob {
    let font = theme::font_body(15.5);
    let plain = TextFormat { font_id: font.clone(), color, ..Default::default() };
    let mut job = LayoutJob::default();
    let lower = msg.to_lowercase();
    // Only highlight when lowercasing kept byte offsets aligned.
    if needle.is_empty() || lower.len() != msg.len() {
        job.append(msg, 0.0, plain);
        return job;
    }
    let hl = TextFormat {
        font_id: font,
        color: theme::bg_deep(),
        background: theme::accent(),
        ..Default::default()
    };
    let mut pos = 0;
    while let Some(off) = lower[pos..].find(needle) {
        let start = pos + off;
        let end = start + needle.len();
        if !msg.is_char_boundary(start) || !msg.is_char_boundary(end) {
            break;
        }
        job.append(&msg[pos..start], 0.0, plain.clone());
        job.append(&msg[start..end], 0.0, hl.clone());
        pos = end;
    }
    job.append(&msg[pos..], 0.0, plain);
    job
}

fn empty_state(ui: &mut Ui, headline: &str, sub: &str, height: f32) {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), height.max(160.0)), Sense::hover());
    let p = ui.painter_at(rect);
    let time = ui.input(|i| i.time);
    ui.ctx().request_repaint_after(std::time::Duration::from_millis(50));
    let c = rect.center() - Vec2::new(0.0, 30.0);

    // Radar rings + sweep.
    for (k, r) in [26.0f32, 44.0, 62.0].iter().enumerate() {
        p.circle_stroke(c, *r, Stroke::new(1.0, alpha(theme::primary(), 0.25 - k as f32 * 0.06)));
    }
    p.line_segment([c - Vec2::new(70.0, 0.0), c + Vec2::new(70.0, 0.0)], Stroke::new(1.0, alpha(theme::primary(), 0.12)));
    p.line_segment([c - Vec2::new(0.0, 70.0), c + Vec2::new(0.0, 70.0)], Stroke::new(1.0, alpha(theme::primary(), 0.12)));
    let a = (time * 1.4) as f32;
    for k in 0..14 {
        let ak = a - k as f32 * 0.06;
        let dir = Vec2::new(ak.cos(), ak.sin());
        p.line_segment([c, c + dir * 62.0], Stroke::new(2.0, alpha(theme::primary(), 0.5 * (1.0 - k as f32 / 14.0))));
    }
    p.circle_filled(c, 3.0, theme::primary());

    p.text(
        c + Vec2::new(0.0, 96.0),
        Align2::CENTER_CENTER,
        headline.to_uppercase(),
        theme::font_display(18.0),
        theme::text_bright(),
    );
    p.text(c + Vec2::new(0.0, 124.0), Align2::CENTER_CENTER, sub, theme::font_body(15.0), theme::muted());
    let dots = ((time * 2.0) as usize) % 4;
    p.text(
        c + Vec2::new(0.0, 148.0),
        Align2::CENTER_CENTER,
        format!("SCAN{}", ".".repeat(dots)),
        theme::font_mono(13.0),
        alpha(theme::primary(), 0.7),
    );
}

// ============================================================ shared HUD controls

/// Toggle chip (filter): colored LED square, uppercase label, mono count.
fn filter_chip(ui: &mut Ui, label: &str, count: usize, color: Color32, on: bool) -> Response {
    let font = theme::font_bold(13.5);
    let txt = ui.painter().layout_no_wrap(label.to_uppercase(), font, color);
    let cnt = ui.painter().layout_no_wrap(count.to_string(), theme::font_mono(13.0), color);
    let w = 12.0 + 8.0 + 8.0 + txt.size().x + 10.0 + cnt.size().x + 12.0;
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, 28.0), Sense::click());
    let p = ui.painter();
    let hovered = resp.hovered();
    let pts = widgets::chamfer(rect, 7.0);
    let (fill, border, fg) = if on {
        (alpha(color, if hovered { 0.24 } else { 0.14 }), color, theme::text_bright())
    } else {
        (
            if hovered { alpha(color, 0.08) } else { theme::dark(4, 10, 18, 160) },
            if hovered { alpha(color, 0.6) } else { theme::line() },
            theme::muted(),
        )
    };
    if on {
        p.add(Shape::closed_line(widgets::chamfer(rect.expand(2.0), 8.0), Stroke::new(3.0, alpha(color, 0.10))));
    }
    p.add(Shape::convex_polygon(pts.clone(), fill, Stroke::NONE));
    p.add(Shape::closed_line(pts, Stroke::new(1.0, border)));
    // LED square.
    let led = Rect::from_center_size(Pos2::new(rect.left() + 16.0, rect.center().y), Vec2::splat(8.0));
    if on {
        p.rect_filled(led.expand(2.5), 0.0, alpha(color, 0.25));
        p.rect_filled(led, 0.0, color);
    } else {
        p.rect_stroke(led, 0.0, Stroke::new(1.0, alpha(color, 0.5)), egui::StrokeKind::Inside);
    }
    let tx = led.right() + 8.0;
    p.galley_with_override_text_color(Pos2::new(tx, rect.center().y - txt.size().y / 2.0), txt.clone(), fg);
    // Count separator + count.
    let sx = tx + txt.size().x + 6.0;
    p.line_segment(
        [Pos2::new(sx, rect.top() + 7.0), Pos2::new(sx, rect.bottom() - 7.0)],
        Stroke::new(1.0, alpha(border, 0.6)),
    );
    p.galley_with_override_text_color(
        Pos2::new(sx + 5.0, rect.center().y - cnt.size().y / 2.0),
        cnt,
        if on { color } else { alpha(theme::muted(), 0.7) },
    );
    if hovered {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    resp
}

/// Proportional bar of the event counts per channel.
fn distribution_bar(ui: &mut Ui, counts: &[usize; 6]) {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 14.0), Sense::hover());
    let p = ui.painter();
    p.rect_filled(rect, 0.0, theme::off());
    let total: usize = counts.iter().sum();
    if total == 0 {
        return;
    }
    let mut x = rect.left();
    for (i, k) in KINDS.iter().enumerate() {
        let w = rect.width() * counts[i] as f32 / total as f32;
        if w > 0.0 {
            let seg = Rect::from_min_max(Pos2::new(x, rect.top()), Pos2::new(x + w, rect.bottom()));
            p.rect_filled(seg.shrink2(Vec2::new(1.0, 0.0)), 0.0, alpha(kind_color(*k), 0.85));
        }
        x += w;
    }
}

/// Touch-sized filter chip of a fixed `size` (wide layout): LED, label, count at the right.
fn touch_chip(ui: &mut Ui, label: &str, count: usize, color: Color32, on: bool, size: Vec2) -> Response {
    let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
    let p = ui.painter();
    let hovered = resp.hovered();
    let pts = widgets::chamfer(rect, 8.0);
    let (fill, border, fg) = if on {
        (alpha(color, if hovered { 0.24 } else { 0.14 }), color, theme::text_bright())
    } else {
        (
            if hovered { alpha(color, 0.08) } else { theme::dark(4, 10, 18, 160) },
            if hovered { alpha(color, 0.6) } else { theme::line() },
            theme::muted(),
        )
    };
    p.add(Shape::convex_polygon(pts.clone(), fill, Stroke::NONE));
    p.add(Shape::closed_line(pts, Stroke::new(if on { 1.3 } else { 1.0 }, border)));
    let led = Rect::from_center_size(Pos2::new(rect.left() + 20.0, rect.center().y), Vec2::splat(10.0));
    if on {
        p.rect_filled(led.expand(3.0), 0.0, alpha(color, 0.25));
        p.rect_filled(led, 0.0, color);
    } else {
        p.rect_stroke(led, 0.0, Stroke::new(1.0, alpha(color, 0.5)), egui::StrokeKind::Inside);
    }
    p.text(
        Pos2::new(led.right() + 12.0, rect.center().y),
        Align2::LEFT_CENTER,
        label.to_uppercase(),
        theme::font_bold(15.5),
        fg,
    );
    p.text(
        Pos2::new(rect.right() - 14.0, rect.center().y),
        Align2::RIGHT_CENTER,
        count.to_string(),
        theme::font_mono(15.0),
        if on { color } else { alpha(theme::muted(), 0.7) },
    );
    if hovered {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    resp
}

/// Chamfered search field: magnifier, "RECHERCHE" caption, frameless mono input, clear cross.
pub(crate) fn search_field(ui: &mut Ui, text: &mut String, hint: &str, width: f32) -> Response {
    let bg = ui.painter().add(Shape::Noop);
    let inner = egui::Frame::new()
        .inner_margin(Margin { left: 10, right: 8, top: 3, bottom: 3 })
        .show(ui, |ui| {
            ui.set_width(width - 18.0);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                let (r, _) = ui.allocate_exact_size(Vec2::new(16.0, 22.0), Sense::hover());
                let c = r.center() - Vec2::new(1.5, 1.5);
                ui.painter().circle_stroke(c, 5.0, Stroke::new(1.5, theme::primary()));
                ui.painter().line_segment([c + Vec2::splat(3.6), c + Vec2::splat(7.5)], Stroke::new(2.0, theme::primary()));
                ui.label(
                    RichText::new(tr("RECHERCHE"))
                        .font(theme::font_bold(12.0))
                        .color(theme::primary())
                        .extra_letter_spacing(1.2),
                );
                let (r, _) = ui.allocate_exact_size(Vec2::new(1.0, 18.0), Sense::hover());
                ui.painter().rect_filled(r, 0.0, theme::line_bright());
                let resp = ui.add(
                    egui::TextEdit::singleline(text)
                        .frame(egui::Frame::NONE)
                        .margin(Margin::symmetric(4, 2))
                        .font(theme::font_mono(14.0))
                        .text_color(theme::text_bright())
                        .hint_text(RichText::new(hint).color(alpha(theme::muted(), 0.7)))
                        .desired_width(ui.available_width() - 24.0),
                );
                if !text.is_empty() {
                    let (r, cr) = ui.allocate_exact_size(Vec2::splat(18.0), Sense::click());
                    let col = if cr.hovered() { theme::bad() } else { theme::muted() };
                    let c = r.center();
                    let d = 4.5;
                    ui.painter().line_segment([c - Vec2::splat(d), c + Vec2::splat(d)], Stroke::new(1.6, col));
                    ui.painter().line_segment([c + Vec2::new(-d, d), c + Vec2::new(d, -d)], Stroke::new(1.6, col));
                    if cr.on_hover_text(tr("Effacer la recherche")).clicked() {
                        text.clear();
                    }
                }
                resp
            })
            .inner
        });
    let focused = inner.inner.has_focus();
    let rect = inner.response.rect;
    let pts = widgets::chamfer(rect, 8.0);
    let border = if focused { theme::primary() } else { theme::line_bright() };
    let mut shapes = vec![
        Shape::convex_polygon(pts.clone(), theme::dark(3, 9, 16, 220), Stroke::NONE),
        Shape::closed_line(pts.clone(), Stroke::new(1.0, border)),
        Shape::line_segment([pts[5], pts[0]], Stroke::new(2.0, theme::primary())),
        Shape::line_segment([pts[2], pts[3]], Stroke::new(2.0, theme::primary())),
    ];
    if focused {
        shapes.insert(1, Shape::closed_line(pts, Stroke::new(5.0, alpha(theme::primary(), 0.12))));
    }
    ui.painter().set(bg, Shape::Vec(shapes));
    inner.inner
}

/// Sliding HUD switch with a label; returns the response of the whole control.
pub(crate) fn toggle_switch(ui: &mut Ui, on: &mut bool, label: &str) -> Response {
    let font = theme::font_bold(14.0);
    let galley = ui.painter().layout_no_wrap(label.to_uppercase(), font, theme::text());
    let track = Vec2::new(40.0, 20.0);
    let size = Vec2::new(track.x + 10.0 + galley.size().x, track.y.max(galley.size().y) + 4.0);
    let (rect, mut resp) = ui.allocate_exact_size(size, Sense::click());
    if resp.clicked() {
        *on = !*on;
        resp.mark_changed();
    }
    let t = ui.ctx().animate_bool_with_time(resp.id, *on, 0.12);
    let color = theme::primary();
    let p = ui.painter();
    let tr = Rect::from_min_size(Pos2::new(rect.left(), rect.center().y - track.y / 2.0), track);
    let pts = widgets::chamfer(tr, 6.0);
    let fill = theme::dark(3, 9, 16, 220).lerp_to_gamma(alpha(color, 0.25), t);
    p.add(Shape::convex_polygon(pts.clone(), fill, Stroke::NONE));
    let border = if resp.hovered() { color } else { theme::line_bright().lerp_to_gamma(color, t) };
    p.add(Shape::closed_line(pts, Stroke::new(1.0, border)));
    // Knob.
    let kw = 16.0;
    let kx = tr.left() + 3.0 + (tr.width() - kw - 6.0) * t;
    let knob = Rect::from_min_size(Pos2::new(kx, tr.top() + 3.0), Vec2::new(kw, tr.height() - 6.0));
    let kc = theme::muted().lerp_to_gamma(color, t);
    if t > 0.01 {
        p.rect_filled(knob.expand(3.0), 0.0, alpha(color, 0.18 * t));
    }
    p.add(Shape::convex_polygon(widgets::chamfer(knob, 4.0), kc, Stroke::NONE));
    // Grip lines on the knob.
    for dx in [-3.0, 0.0, 3.0] {
        let x = knob.center().x + dx;
        p.line_segment(
            [Pos2::new(x, knob.top() + 4.0), Pos2::new(x, knob.bottom() - 4.0)],
            Stroke::new(1.0, alpha(theme::bg_deep(), 0.7)),
        );
    }
    let text_color = if *on { theme::text_bright() } else { theme::muted() };
    p.galley_with_override_text_color(
        Pos2::new(tr.right() + 10.0, rect.center().y - galley.size().y / 2.0),
        galley,
        text_color,
    );
    if resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    resp
}

/// Touch-sized chamfered button (Xeneon Edge layout): like `widgets::hud_button` but at least
/// `min` large, with a larger label.
pub(crate) fn touch_button(ui: &mut Ui, text: &str, color: Color32, min: Vec2) -> Response {
    let galley = ui.painter().layout_no_wrap(text.to_uppercase(), theme::font_bold(16.0), color);
    let size = (galley.size() + Vec2::new(32.0, 16.0)).max(min);
    let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
    let hovered = resp.hovered();
    let fill = if resp.is_pointer_button_down_on() {
        alpha(color, 0.35)
    } else if hovered {
        alpha(color, 0.18)
    } else {
        alpha(color, 0.08)
    };
    let p = ui.painter();
    let pts = widgets::chamfer(rect, 9.0);
    p.add(Shape::convex_polygon(pts.clone(), fill, Stroke::NONE));
    p.add(Shape::closed_line(pts, Stroke::new(if hovered { 1.6 } else { 1.1 }, color)));
    p.rect_filled(
        Rect::from_min_size(Pos2::new(rect.left() + 12.0, rect.bottom() - 4.0), Vec2::new(24.0, 2.0)),
        0.0,
        alpha(color, 0.8),
    );
    let text_color = if hovered { theme::text_bright() } else { color };
    p.galley_with_override_text_color(rect.center() - galley.size() / 2.0, galley, text_color);
    if hovered {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    resp
}

/// Animated "loading" segments: a chevron train sweeping across `width`.
pub(crate) fn scan_loader(ui: &mut Ui, width: f32, color: Color32) {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, 14.0), Sense::hover());
    let time = ui.input(|i| i.time);
    ui.ctx().request_repaint_after(std::time::Duration::from_millis(30));
    let p = ui.painter_at(rect);
    let n = ((rect.width() + 4.0) / 12.0).floor().max(1.0) as usize;
    let head = (time * 22.0) % (n as f64 + 8.0);
    for i in 0..n {
        let x = rect.left() + i as f32 * 12.0;
        let d = head - i as f64;
        let a = if (0.0..8.0).contains(&d) { 1.0 - d as f32 / 8.0 } else { 0.0 };
        let pts = vec![
            Pos2::new(x, rect.bottom()),
            Pos2::new(x + 4.0, rect.top()),
            Pos2::new(x + 10.0, rect.top()),
            Pos2::new(x + 6.0, rect.bottom()),
        ];
        p.add(Shape::convex_polygon(pts, theme::off().lerp_to_gamma(color, a), Stroke::NONE));
    }
}
