//! Window side of the display mode switch: each mode gets its own size, and goes back to
//! where it was (screen, size, fullscreen) when it is selected again.

use std::time::{Duration, Instant};

use egui::{Pos2, Vec2, ViewportCommand};
use sc_core::DisplayMode;

/// Time for the system to leave fullscreen (animated on macOS) before moving the window.
const LEAVE_FULLSCREEN: Duration = Duration::from_millis(900);

#[derive(Debug, Clone, Copy, PartialEq)]
struct Placement {
    pos: Option<Pos2>,
    size: Vec2,
    fullscreen: bool,
}

#[derive(Default)]
pub struct WindowMode {
    /// Mode the window is laid out for; None until the first frame.
    current: Option<DisplayMode>,
    standard: Option<Placement>,
    edge: Option<Placement>,
    pending: Option<(Instant, DisplayMode, Placement)>,
}

pub fn default_size(mode: DisplayMode) -> Vec2 {
    match mode {
        DisplayMode::Standard => Vec2::new(1280.0, 800.0),
        DisplayMode::XeneonEdge => Vec2::new(2560.0, 720.0),
    }
}

pub fn min_size(mode: DisplayMode) -> Vec2 {
    match mode {
        DisplayMode::Standard => Vec2::new(900.0, 560.0),
        DisplayMode::XeneonEdge => Vec2::new(1280.0, 400.0),
    }
}

/// Default size, scaled down to the screen. The 32:9 shape of the Edge layout is kept.
fn fitted_size(mode: DisplayMode, monitor: Option<Vec2>) -> Vec2 {
    let size = default_size(mode);
    let Some(m) = monitor.filter(|m| m.x > 1.0 && m.y > 1.0) else { return size };
    match mode {
        DisplayMode::Standard => size.min(m),
        DisplayMode::XeneonEdge => (size * (m.x / size.x).min(1.0)).max(min_size(mode)),
    }
}

impl WindowMode {
    /// Call every frame. Returns true when the mode has just changed.
    pub fn update(&mut self, ctx: &egui::Context, mode: DisplayMode, now: Instant) -> bool {
        if let Some((at, mode, p)) = self.pending {
            if now >= at {
                self.pending = None;
                apply(ctx, mode, p);
            }
        }
        let Some(old) = self.current.replace(mode) else { return false };
        if old == mode {
            return false;
        }

        let (outer, inner, fullscreen, monitor) = ctx.input(|i| {
            let v = i.viewport();
            (v.outer_rect, v.inner_rect, v.fullscreen.unwrap_or(false), v.monitor_size)
        });
        // Switched again before the previous change was applied: the window is not in place yet.
        if self.pending.take().is_none() {
            let size = if fullscreen { fitted_size(old, monitor) } else { inner.map_or(default_size(old), |r| r.size()) };
            *self.slot(old) = Some(Placement { pos: outer.map(|r| r.min), size, fullscreen });
        }
        let target = self.slot(mode).unwrap_or_else(|| {
            let size = fitted_size(mode, monitor);
            // Growing on the main screen: slide left rather than spill over its right edge.
            let pos = outer.map(|r| r.min).zip(monitor).and_then(|(p, m)| {
                let on_main = p.x >= 0.0 && p.x < m.x && p.y >= 0.0 && p.y < m.y;
                on_main.then(|| Pos2::new(p.x.min((m.x - size.x).max(0.0)), p.y))
            });
            Placement { pos, size, fullscreen: false }
        });
        if fullscreen {
            ctx.send_viewport_cmd(ViewportCommand::Fullscreen(false));
            self.pending = Some((now + LEAVE_FULLSCREEN, mode, target));
        } else {
            apply(ctx, mode, target);
        }
        true
    }

    fn slot(&mut self, mode: DisplayMode) -> &mut Option<Placement> {
        match mode {
            DisplayMode::Standard => &mut self.standard,
            DisplayMode::XeneonEdge => &mut self.edge,
        }
    }
}

fn apply(ctx: &egui::Context, mode: DisplayMode, p: Placement) {
    ctx.send_viewport_cmd(ViewportCommand::MinInnerSize(min_size(mode)));
    if let Some(pos) = p.pos {
        ctx.send_viewport_cmd(ViewportCommand::OuterPosition(pos));
    }
    ctx.send_viewport_cmd(ViewportCommand::InnerSize(p.size));
    if p.fullscreen {
        ctx.send_viewport_cmd(ViewportCommand::Fullscreen(true));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sizes_fit_the_screen() {
        use DisplayMode::*;
        assert_eq!(fitted_size(XeneonEdge, Some(Vec2::new(2560.0, 720.0))), Vec2::new(2560.0, 720.0));
        assert_eq!(fitted_size(XeneonEdge, Some(Vec2::new(1920.0, 1080.0))), Vec2::new(1920.0, 540.0));
        assert_eq!(fitted_size(Standard, Some(Vec2::new(2560.0, 720.0))), Vec2::new(1280.0, 720.0));
        assert_eq!(fitted_size(Standard, None), Vec2::new(1280.0, 800.0));
    }

    fn frame(ctx: &egui::Context, viewport: egui::ViewportInfo, f: impl FnMut(&mut egui::Ui)) -> Vec<ViewportCommand> {
        let mut input = egui::RawInput::default();
        input.viewports.insert(egui::ViewportId::ROOT, viewport);
        let mut out = ctx.run_ui(input, f);
        out.textures_delta.clear();
        // egui sends commands of its own: keep the ones about the window placement.
        let mut c = out.viewport_output[&egui::ViewportId::ROOT].commands.clone();
        c.retain(|c| {
            use ViewportCommand::*;
            matches!(c, Fullscreen(_) | MinInnerSize(_) | InnerSize(_) | OuterPosition(_))
        });
        c
    }

    #[test]
    fn each_mode_returns_to_its_place() {
        use DisplayMode::*;
        let ctx = egui::Context::default();
        let mut w = WindowMode::default();
        let t = Instant::now();
        let at = |x: f32, size: Vec2, full| egui::ViewportInfo {
            outer_rect: Some(egui::Rect::from_min_size(Pos2::new(x, 50.0), size)),
            inner_rect: Some(egui::Rect::from_min_size(Pos2::new(x, 50.0), size)),
            fullscreen: Some(full),
            monitor_size: Some(Vec2::new(2560.0, 1440.0)),
            ..Default::default()
        };
        let pc = Vec2::new(1400.0, 900.0);
        assert!(frame(&ctx, at(100.0, pc, false), |ui| assert!(!w.update(ui.ctx(), Standard, t))).is_empty());
        let c = frame(&ctx, at(100.0, pc, false), |ui| assert!(w.update(ui.ctx(), XeneonEdge, t)));
        assert!(c.contains(&ViewportCommand::InnerSize(Vec2::new(2560.0, 720.0))));
        assert!(c.contains(&ViewportCommand::OuterPosition(Pos2::new(0.0, 50.0))));

        // Moved to the Edge screen, fullscreen, then back to the computer screen.
        let edge = at(2560.0, Vec2::new(2560.0, 720.0), true);
        let c = frame(&ctx, edge.clone(), |ui| assert!(w.update(ui.ctx(), Standard, t)));
        assert_eq!(c, [ViewportCommand::Fullscreen(false)]);
        let later = t + LEAVE_FULLSCREEN;
        let c = frame(&ctx, at(2560.0, pc, false), |ui| assert!(!w.update(ui.ctx(), Standard, later)));
        assert!(c.contains(&ViewportCommand::OuterPosition(Pos2::new(100.0, 50.0))));
        assert!(c.contains(&ViewportCommand::InnerSize(pc)));

        // And to the Edge screen again.
        let c = frame(&ctx, at(100.0, pc, false), |ui| assert!(w.update(ui.ctx(), XeneonEdge, later)));
        assert!(c.contains(&ViewportCommand::OuterPosition(Pos2::new(2560.0, 50.0))));
        assert!(c.contains(&ViewportCommand::Fullscreen(true)));
    }
}
