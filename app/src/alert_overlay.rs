//! Live alert plates drawn over every page, plus a red frame for critical ones.

use sc_core::i18n::tr;
use std::time::{Duration, Instant};

use egui::{Align2, Color32, Pos2, Rect, Sense, Shape, Stroke, Vec2};
use sc_core::{Alert, AlertKind, AlertMonitor, AlertSeverity};

use crate::theme::{self, alpha};
use crate::widgets;

/// Cautions hide by themselves; critical alerts stay until cleared or tapped.
const CAUTION_SHOWN: Duration = Duration::from_secs(8);
const MAX_SHOWN: usize = 4;
const PLATE: Vec2 = Vec2::new(400.0, 54.0);
const GAP: f32 = 8.0;

fn visible(a: &Alert, now: Instant) -> bool {
    !a.acknowledged
        && (a.kind.severity() == AlertSeverity::Critical || now.saturating_duration_since(a.since) < CAUTION_SHOWN)
}

/// Draws the alerts below `top`: side by side on the wide screen, stacked otherwise.
pub fn show(ctx: &egui::Context, monitor: &mut AlertMonitor, top: f32, wide: bool, now: Instant) {
    let shown: Vec<Alert> = monitor.active().iter().filter(|a| visible(a, now)).take(MAX_SHOWN).cloned().collect();
    if shown.is_empty() {
        return;
    }
    let time = ctx.input(|i| i.time);
    let screen = ctx.content_rect();
    let pulse = theme::pulse(time, 1.8);

    if shown.iter().any(|a| a.kind.severity() == AlertSeverity::Critical) {
        let p = ctx.layer_painter(egui::LayerId::new(egui::Order::Middle, egui::Id::unique("alert_frame")));
        let c = alpha(theme::bad(), 0.10 + 0.22 * pulse);
        let none = Color32::TRANSPARENT;
        let d = 46.0;
        theme::vertical_gradient(&p, Rect::from_min_size(screen.min, Vec2::new(screen.width(), d)), c, none);
        theme::vertical_gradient(
            &p,
            Rect::from_min_max(Pos2::new(screen.left(), screen.bottom() - d), screen.max),
            none,
            c,
        );
        theme::horizontal_gradient(&p, Rect::from_min_size(screen.min, Vec2::new(d, screen.height())), c, none);
        theme::horizontal_gradient(
            &p,
            Rect::from_min_max(Pos2::new(screen.right() - d, screen.top()), screen.max),
            none,
            c,
        );
    }

    let n = shown.len() as f32;
    let size = if wide { Vec2::new(n * (PLATE.x + GAP) - GAP, PLATE.y) } else { Vec2::new(PLATE.x, n * (PLATE.y + GAP) - GAP) };
    let origin = Pos2::new(screen.center().x - size.x / 2.0, top);
    let mut dismissed: Option<AlertKind> = None;
    egui::Area::new(egui::Id::unique("alert_overlay"))
        .order(egui::Order::Foreground)
        .fixed_pos(origin)
        .constrain(false)
        .show(ctx, |ui| {
            let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
            for (i, a) in shown.iter().enumerate() {
                let step = i as f32 * if wide { PLATE.x + GAP } else { PLATE.y + GAP };
                let min = rect.min + if wide { Vec2::new(step, 0.0) } else { Vec2::new(0.0, step) };
                let r = Rect::from_min_size(min, PLATE);
                let resp = ui.interact(r, ui.scope_id().with(a.kind), Sense::click());
                if resp.hovered() {
                    ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
                }
                if resp.clicked() {
                    dismissed = Some(a.kind);
                }
                plate(ui.painter(), r, a, pulse);
            }
        });
    if let Some(k) = dismissed {
        monitor.acknowledge(k);
    }
}

fn plate(p: &egui::Painter, r: Rect, a: &Alert, pulse: f32) {
    let critical = a.kind.severity() == AlertSeverity::Critical;
    let color = if critical { theme::bad() } else { theme::warn() };
    let glow = if critical { 0.35 + 0.5 * pulse } else { 0.35 };
    let pts = widgets::chamfer(r, 11.0);
    p.add(Shape::closed_line(widgets::chamfer(r.expand(3.0), 12.0), Stroke::new(5.0, alpha(color, glow * 0.35))));
    p.add(Shape::convex_polygon(pts.clone(), theme::dark(9, 12, 20, 255), Stroke::NONE));
    p.add(Shape::convex_polygon(pts.clone(), alpha(color, if critical { 0.14 + 0.16 * pulse } else { 0.12 }), Stroke::NONE));
    p.add(Shape::closed_line(pts, Stroke::new(1.6, color)));

    // Warning triangle.
    let c = Pos2::new(r.left() + 32.0, r.center().y + 1.0);
    let tri = vec![c + Vec2::new(0.0, -13.0), c + Vec2::new(14.0, 11.0), c + Vec2::new(-14.0, 11.0)];
    p.add(Shape::convex_polygon(tri.clone(), alpha(color, 0.2), Stroke::NONE));
    p.add(Shape::closed_line(tri, Stroke::new(2.0, color)));
    p.line_segment([c + Vec2::new(0.0, -5.0), c + Vec2::new(0.0, 3.0)], Stroke::new(2.4, color));
    p.circle_filled(c + Vec2::new(0.0, 7.0), 1.6, color);

    p.text(
        Pos2::new(r.left() + 58.0, r.center().y - 9.0),
        Align2::LEFT_CENTER,
        a.kind.title().to_uppercase(),
        theme::font_bold(18.0),
        theme::text_bright(),
    );
    p.text(
        Pos2::new(r.left() + 58.0, r.center().y + 12.0),
        Align2::LEFT_CENTER,
        if critical { tr("CRITIQUE · toucher pour masquer") } else { tr("ATTENTION · toucher pour masquer") },
        theme::font_body(13.0),
        alpha(color, 0.9),
    );
    p.text(Pos2::new(r.right() - 16.0, r.center().y), Align2::RIGHT_CENTER, &a.detail, theme::font_mono(20.0), color);
}
