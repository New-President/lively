//! A private profile must leave the user's session alone: no tray icon, no Run value and no
//! UI on first run, while logging into its own directory.
#![cfg(windows)]
mod support;

use lively_ipc::UserSettingsClient;
use support::harness::{Core, Data};

/// Read only: the value the core would write if it registered startup.
fn run_value() -> String {
    let output = std::process::Command::new("reg")
        .args([
            "query",
            r"HKCU\Software\Microsoft\Windows\CurrentVersion\Run",
            "/v",
            "LivelyRust",
        ])
        .output()
        .unwrap();
    String::from_utf8_lossy(&output.stdout).into_owned()
}

#[test]
#[ignore = "starts the core; build lively-watchdog first"]
// START-08/18/20, TRAY-03: nothing is registered or shown for --no-desktop.
fn private_profile_registers_and_shows_nothing() {
    let data = Data::new(1, |settings| {
        settings.startup = true;
        settings.sys_tray_icon = true;
        settings.is_first_run = true;
    });
    let before = run_value();
    lively_ipc::runtime().unwrap().block_on(async {
        let core = Core::start(&data, "Private", &[]).await;
        assert!(core.windows("LivelyRust.Shell.Window").is_empty());
        let mut settings = UserSettingsClient::new(core.channel());
        let mut wanted = settings.get_settings(()).await.unwrap().into_inner();
        for startup in [false, true] {
            wanted.startup = startup;
            settings.set_settings(wanted.clone()).await.unwrap();
        }
        assert_eq!(run_value(), before);
        core.shut_down().await;
    });
    let logs =
        lively_common::CommonPaths::new(data.temp.path(), data.temp.path().join("temp")).log_dir;
    let log = std::fs::read_dir(&logs)
        .unwrap()
        .filter_map(Result::ok)
        .find(|entry| entry.path().extension().is_some_and(|e| e == "txt"))
        .expect("no log file");
    assert!(!std::fs::read_to_string(log.path()).unwrap().is_empty());
    assert_eq!(run_value(), before);
}
