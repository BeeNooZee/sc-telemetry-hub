//! SC Telemetry Hub — tableau de bord compagnon pour Star Citizen (API Telemetry 5.0).

mod app;
mod data;
mod fmt;
mod pages;
mod theme;
mod widgets;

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

    let runtime = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .thread_name("sc-telemetry-rt")
        .build()?;

    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("SC Telemetry Hub")
            .with_inner_size([1280.0, 800.0])
            .with_min_inner_size([900.0, 560.0]),
        ..Default::default()
    };

    eframe::run_native(
        "SC Telemetry Hub",
        options,
        Box::new(move |cc| {
            theme::apply(&cc.egui_ctx);
            Ok(Box::new(app::App::new(cc, runtime, demo)))
        }),
    )
    .map_err(|e| anyhow::anyhow!("eframe: {e}"))
}
