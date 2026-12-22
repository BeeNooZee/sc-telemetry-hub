//! Offline UI renderer: feeds the built-in simulator into the app and saves every page as PNG.
//!
//! cargo run -p sc-telemetry-hub --example screenshot -- <out_dir> [sim_seconds] [page]
//! `page` = optional page index (1-based, 0 = all) to render only that page.
//! Append `edge` to render the Corsair Xeneon Edge layout at 2560x720, `en` for English,
//! `theme=amber` for another theme, `tab=2` for a settings tab, `logbook` for a flight log,
//! `edit` for the edit mode of the hub and the checklists, `stats` for the statistics,
//! `compare` for the contract comparison,
//! `share` for the local network screen (tab=4), `report` for a problem report (tab=5),
//! `setup=game|service|pass|ok` for the connection assistant.

use std::time::{Duration, Instant};

use egui_kittest::Harness;
use sc_telemetry_hub::{app::App, pages::Page, theme};

fn main() {
    let mut args = std::env::args().skip(1);
    let out = std::path::PathBuf::from(args.next().unwrap_or_else(|| "screenshots".into()));
    let secs: f64 = args.next().and_then(|s| s.parse().ok()).unwrap_or(160.0);
    let only: Option<usize> = args.next().and_then(|s| s.parse().ok()).filter(|&p| p > 0);
    let rest: Vec<String> = args.collect();
    let has = |k: &str| rest.iter().any(|a| a == k);
    let value = |k: &str| rest.iter().find_map(|a| a.strip_prefix(k).map(str::to_owned));
    let edge = has("edge");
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
    if has("en") {
        app.config.language = sc_core::i18n::Lang::En;
    }
    if let Some(t) = value("theme=") {
        app.config.theme = serde_json::from_value(serde_json::Value::String(t)).expect("theme name");
    }
    app.config.uec_goal = 2_500_000;
    app.config.uec_goal_name = "Cutlass Black".into();
    app.show_for_display(value("tab=").and_then(|t| t.parse().ok()).unwrap_or(0), has("logbook"));
    if let Some(k) = value("setup=") {
        use sc_client::ConnectionStatus as S;
        let (status, game, port) = match k.as_str() {
            "game" => (S::Unavailable(String::new()), Some(false), false),
            "service" => (S::Unavailable(String::new()), Some(true), false),
            "pass" => (S::AuthFailed(String::new()), Some(true), true),
            _ => (S::Connected, Some(true), true),
        };
        app.set_status_for_display(status);
        app.setup_for_display(sc_telemetry_hub::setup::Probe { game, port });
    }
    if has("compare") {
        app.compare_for_display();
    }
    if has("stats") {
        app.stats_for_display();
    }
    if has("share") {
        app.config.remote_enabled = true;
        app.config.remote_code = "ABCDEFGHJKLM".into();
        let mut page = app.config.hub_pages[0].clone();
        (page.id, page.name) = (2, "Combat".into());
        app.config.hub_pages.push(page);
        app.config.remote_screens = [("a", "Tablette 1", 2), ("b", "Téléphone 1", 0), ("c", "Ordinateur 1", 1)]
            .map(|(id, name, page)| sc_core::hub::Screen { id: id.into(), name: name.into(), page })
            .to_vec();
    }
    if has("edit") {
        app.edit_for_display();
    }
    app.checklists_for_display().start(0);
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
        app.checklists_for_display().update(&frame);
        app.state.ingest(frame, base + Duration::from_secs_f64(t));
    }

    if has("report") {
        app.report_for_display();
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
