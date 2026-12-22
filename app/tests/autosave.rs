//! Settings and checklists are saved on their own, except the unsaved connection fields.
//! Unix only: elsewhere the settings folder cannot be redirected to a temporary one.
#![cfg(unix)]

use std::time::Duration;

use egui_kittest::Harness;
use sc_core::{checklist::Checklists, AppConfig, ThemeId};
use sc_telemetry_hub::{app::App, theme};

#[test]
fn settings_and_checklists_save_themselves() {
    let home = std::env::temp_dir().join(format!("sc-hub-autosave-{}", std::process::id()));
    std::fs::create_dir_all(&home).unwrap();
    std::env::set_var("HOME", &home);
    std::env::set_var("XDG_CONFIG_HOME", home.join("config"));
    std::env::set_var("XDG_DATA_HOME", home.join("data"));
    let path = AppConfig::path().unwrap();
    assert!(path.starts_with(&home));
    let first = AppConfig { passphrase: "secret".into(), auto_connect: false, check_updates: false, ..Default::default() };
    first.save().unwrap();

    let rt = tokio::runtime::Builder::new_multi_thread().worker_threads(1).enable_all().build().unwrap();
    let app = App::with_context(egui::Context::default(), rt, false, true);
    let mut h = Harness::builder()
        .with_size([1440.0, 900.0])
        .with_context_setup(theme::apply)
        .build_ui_state(|ui, app: &mut App| app.draw(ui), app);
    h.step();
    h.state_mut().config.theme = ThemeId::Amber;
    h.state_mut().config.uec_goal = 42;
    h.state_mut().config.passphrase = "being typed".into();
    h.state_mut().checklists_for_display().start(0);
    h.step();
    std::thread::sleep(Duration::from_millis(1000));
    h.step();
    let saved = AppConfig::load();
    assert_eq!((saved.theme, saved.uec_goal, saved.passphrase.as_str()), (ThemeId::Amber, 42, "secret"));
    let lists = Checklists::load_from(&Checklists::path().unwrap()).unwrap();
    assert!(lists.lists[0].running);

    // A change made just before closing is kept too.
    h.state_mut().config.uec_goal = 43;
    drop(h);
    assert_eq!(AppConfig::load().uec_goal, 43);
    std::fs::remove_dir_all(home).unwrap();
}
