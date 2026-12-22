//! Runs the demo without a window and shares its hub on the local network.
//!
//! cargo run -p sc-telemetry-hub --example screens -- [seconds] [port]
//! The saved settings are not changed.

use std::time::{Duration, Instant};

use sc_core::hub::HubContext;
use sc_telemetry_hub::{app::App, theme};

fn main() {
    let mut args = std::env::args().skip(1);
    let secs = args.next().and_then(|s| s.parse().ok()).unwrap_or(600);
    let port = args.next().and_then(|s| s.parse().ok()).unwrap_or(2950);
    let rt = tokio::runtime::Builder::new_multi_thread().worker_threads(2).enable_all().build().unwrap();
    let mut app = App::with_context(egui::Context::default(), rt, true, true);
    app.config.remote_enabled = true;
    app.config.remote_actions = true;
    app.config.remote_port = port;
    app.config.remote_code = "ABCDEFGHJKLM".into();
    // Three pages, to try one page per screen.
    for (name, when) in [("Vol", Some(HubContext::Flight)), ("Combat", None)] {
        let mut page = app.config.hub_pages[0].clone();
        (page.id, page.name, page.when) = (0, name.into(), when);
        page.items.rotate_left(3);
        app.config.hub_pages.push(page);
    }
    let mut h = egui_kittest::Harness::builder()
        .with_size([1440.0, 900.0])
        .with_context_setup(theme::apply)
        .build_ui_state(|ui, app: &mut App| app.draw(ui), app);
    println!("http://127.0.0.1:{port}/#ABCDEFGHJKLM");
    let end = Instant::now() + Duration::from_secs(secs);
    while Instant::now() < end {
        h.step();
        std::thread::sleep(Duration::from_millis(50));
    }
}
