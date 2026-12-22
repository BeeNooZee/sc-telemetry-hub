//! First launch, from an empty configuration to telemetry, against the simulated game.
//! Unix only: elsewhere the settings folder cannot be redirected to a temporary one.
#![cfg(unix)]

use std::time::{Duration, Instant};

use egui_kittest::{kittest::Queryable, Harness};
use sc_core::AppConfig;
use sc_telemetry_hub::{app::App, pages::Page, theme};

type Hub = Harness<'static, App>;

fn wait(h: &mut Hub, what: &str, ok: impl Fn(&Hub) -> bool) {
    let end = Instant::now() + Duration::from_secs(20);
    while !ok(h) {
        assert!(Instant::now() < end, "never seen: {what}");
        std::thread::sleep(Duration::from_millis(30));
        h.step();
    }
}

fn wait_text(h: &mut Hub, text: &str) {
    wait(h, text, |h| h.query_by_label(text).is_some());
}

#[test]
fn the_assistant_leads_to_telemetry() {
    let home = std::env::temp_dir().join(format!("sc-hub-setup-{}", std::process::id()));
    std::fs::create_dir_all(&home).unwrap();
    std::env::set_var("HOME", &home);
    std::env::set_var("XDG_CONFIG_HOME", home.join("config"));
    std::env::set_var("XDG_DATA_HOME", home.join("data"));
    assert!(AppConfig::path().unwrap().starts_with(&home));

    let rt = tokio::runtime::Builder::new_multi_thread().worker_threads(2).enable_all().build().unwrap();
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    listener.set_nonblocking(true).unwrap();
    let endpoint = format!("http://{}", listener.local_addr().unwrap());
    AppConfig { endpoint, check_updates: false, ..Default::default() }.save().unwrap();
    let game = rt.handle().clone();
    game.spawn(async move {
        let l = tokio::net::TcpListener::from_std(listener).unwrap();
        let opts = sc_mock::ServeOptions { passphrase: "right-one".into(), ..Default::default() };
        sc_mock::serve_with_listener(opts, l, std::future::pending()).await.unwrap();
    });

    let app = App::with_context(egui::Context::default(), rt, false, true);
    let mut h = Harness::builder()
        .with_size([1440.0, 900.0])
        .with_context_setup(theme::apply)
        .build_ui_state(|ui, app: &mut App| app.draw(ui), app);
    h.step();

    // Typing changes nothing until the button is pressed.
    wait_text(&mut h, "Il manque la phrase secrète");
    h.state_mut().config.passphrase = "wrong-one".into();
    h.step();
    h.step();
    assert!(h.query_by_label("Il manque la phrase secrète").is_some());
    assert_eq!(AppConfig::load().passphrase, "");
    let press = |h: &mut Hub| {
        let at = h.state().connect_button_for_test().expect("button");
        h.event(egui::Event::PointerMoved(at));
        for pressed in [true, false] {
            h.event(egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() });
            h.step();
        }
    };
    press(&mut h);
    wait_text(&mut h, "Le jeu refuse la phrase secrète");
    h.state_mut().config.passphrase = " right-one ".into();
    h.step();
    press(&mut h);
    wait_text(&mut h, "Tout fonctionne");
    assert_eq!(AppConfig::load().passphrase, "right-one");

    // Leaving it is remembered.
    h.state_mut().set_page(Page::Dashboard);
    drop(h);
    std::fs::remove_dir_all(home).unwrap();
}
