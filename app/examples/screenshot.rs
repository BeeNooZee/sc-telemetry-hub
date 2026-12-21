//! Offline UI renderer: feeds the built-in simulator into the app and saves every page as PNG.
//!
//! cargo run -p sc-telemetry-hub --example screenshot -- <out_dir> [sim_seconds] [page]
//! `page` = optional page index (1-based, 0 = all) to render only that page.
//! Append `edge` to render the Corsair Xeneon Edge layout at 2560x720.

use std::time::{Duration, Instant};

use egui_kittest::Harness;
use sc_telemetry_hub::{app::App, pages::Page, theme};

fn main() {
    let mut args = std::env::args().skip(1);
    let out = std::path::PathBuf::from(args.next().unwrap_or_else(|| "screenshots".into()));
    let secs: f64 = args.next().and_then(|s| s.parse().ok()).unwrap_or(160.0);
    let only: Option<usize> = args.next().and_then(|s| s.parse().ok()).filter(|&p| p > 0);
    let edge = args.any(|a| a == "edge");
    std::fs::create_dir_all(&out).expect("create out dir");

    let rt = tokio::runtime::Builder::new_multi_thread().worker_threads(1).enable_all().build().unwrap();
    let ctx = egui::Context::default();
    let mut app = App::with_context(ctx, rt, false, false);
    app.set_status_for_display(sc_client::ConnectionStatus::Connected);
    let actions = sc_mock::actions::triggerable_actions();
    let favorites: Vec<String> = actions.iter().step_by(7).map(|a| a.action_name.clone()).collect();
    app.set_actions_for_display(actions, &favorites.iter().map(String::as_str).collect::<Vec<_>>());
    if edge {
        app.set_display_mode(sc_core::DisplayMode::XeneonEdge);
    }
    let size = if edge { egui::vec2(2560.0, 720.0) } else { egui::vec2(1440.0, 900.0) };
    let pages: Vec<Page> = if edge { Page::EDGE.to_vec() } else { Page::ALL.to_vec() };
    let prefix = if edge { "edge-" } else { "" };

    // Feed simulated frames as if they had been streamed in real time, ending "now".
    let mut sim = sc_mock::Simulator::new(42);
    let step = 0.05;
    let n = (secs / step) as u64;
    let base = Instant::now() - Duration::from_secs_f64(secs);
    for i in 0..=n {
        let t = i as f64 * step;
        let frame = sim.frame(Duration::from_secs_f64(t));
        app.state.ingest(frame, base + Duration::from_secs_f64(t));
    }

    let mut harness = Harness::builder()
        .with_size(size)
        .with_pixels_per_point(1.0)
        .allow_missing_glyphs()
        .with_max_steps(1_000_000)
        .with_context_setup(theme::apply)
        .wgpu()
        .build_ui_state(|ui, app: &mut App| app.draw(ui), app);

    for (i, page) in pages.into_iter().enumerate() {
        if only.is_some_and(|o| o != i + 1) {
            continue;
        }
        harness.state_mut().set_page(page);
        for _ in 0..4 {
            harness.step();
        }
        let img = harness.render().expect("render");
        let path = out.join(format!("{prefix}{:02}-{:?}.png", i + 1, page).to_lowercase());
        img.save(&path).expect("save png");
        println!("{}", path.display());
    }
}
