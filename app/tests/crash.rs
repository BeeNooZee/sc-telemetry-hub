//! An internal error is kept and ends up in the report, without the user name.
//! Unix only: elsewhere the data folder cannot be redirected to a temporary one.
#![cfg(unix)]

use sc_core::AppConfig;
use sc_telemetry_hub::diag;

#[test]
fn an_internal_error_reaches_the_report() {
    let home = std::env::temp_dir().join(format!("sc-hub-crash-{}", std::process::id())).join("jeanne");
    std::fs::create_dir_all(&home).unwrap();
    std::env::set_var("HOME", &home);
    std::env::set_var("XDG_DATA_HOME", home.join("data"));
    diag::init_log();
    diag::keep_crashes();
    assert!(!diag::crash_kept());
    tracing::warn!("cannot read {}", home.join("x.toml").display());
    let r = std::thread::Builder::new().name("worker".into()).spawn(|| panic!("boom for jeanne")).unwrap().join();
    assert!(r.is_err() && diag::crash_kept());

    let cleaner = diag::Cleaner::new(&AppConfig::default(), None, Some(&home));
    let text = diag::build(&[("Version", "1".into())], &cleaner);
    for yes in ["Version : 1", "boom for <utilisateur>", "thread worker", "WARN", "~/x.toml"] {
        assert!(text.contains(yes), "{yes} not in {text}");
    }
    assert!(!text.contains("jeanne"));

    let path = diag::save(&text).unwrap();
    assert!(path.starts_with(&home) && std::fs::read_to_string(&path).unwrap().ends_with(&text));
    diag::forget_crash();
    assert!(!diag::crash_kept());
    std::fs::remove_dir_all(home.parent().unwrap()).unwrap();
}
