//! SC Telemetry Hub — tableau de bord compagnon pour Star Citizen (API Telemetry 5.0).

// No console window next to the app on Windows.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use sc_telemetry_hub::{app, theme, window_mode};

use tracing_subscriber::EnvFilter;

fn main() -> anyhow::Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(
            EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| EnvFilter::new("info,sc_telemetry_hub=debug")),
        )
        .init();

    // `--demo`: run the built-in simulated game (sc-mock) instead of the real game stream.
    let demo = std::env::args().any(|a| a == "--demo");
    // `--edge`: Corsair Xeneon Edge layout (2560x720 touchscreen), saved config otherwise.
    let edge_flag = std::env::args().any(|a| a == "--edge");
    let edge = edge_flag || sc_core::AppConfig::load().display_mode == sc_core::DisplayMode::XeneonEdge;

    let mode = if edge { sc_core::DisplayMode::XeneonEdge } else { sc_core::DisplayMode::Standard };

    let runtime = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .thread_name("sc-telemetry-rt")
        .build()?;

    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("SC Telemetry Hub")
            .with_inner_size(window_mode::default_size(mode))
            .with_min_inner_size(window_mode::min_size(mode)),
        ..Default::default()
    };

    eframe::run_native(
        "SC Telemetry Hub",
        options,
        Box::new(move |cc| {
            theme::apply(&cc.egui_ctx);
            let mut app = app::App::new(cc, runtime, demo);
            if edge_flag {
                app.set_display_mode(sc_core::DisplayMode::XeneonEdge);
            }
            Ok(Box::new(app))
        }),
    )
    .map_err(|e| anyhow::anyhow!("eframe: {e}"))
}
