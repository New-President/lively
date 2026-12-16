//! End-to-end worker smoke against a separately built Rust core in a temp profile.
//! Usage: cargo run -p lively-ui --example ipc_smoke -- PATH_TO_RUST_CORE_EXE
use lively_ui::worker::{Command, Reply, Worker};
use std::{
    process::{Child, Command as Process},
    sync::mpsc,
    time::Duration,
};
struct OwnedCore(Child);
impl Drop for OwnedCore {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}
fn request(worker: &Worker, command: Command) -> Result<Reply, Box<dyn std::error::Error>> {
    let (sender, receiver) = mpsc::channel();
    worker
        .send(command, move |reply| {
            let _ = sender.send(reply);
        })
        .map_err(|e| e.0)?;
    receiver
        .recv_timeout(Duration::from_secs(10))?
        .map_err(|e| e.0.into())
}
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let executable = std::env::args_os()
        .nth(1)
        .ok_or("pass a separately built Rust core executable")?;
    let profile = tempfile::tempdir()?;
    let pipe = format!(
        r"\\.\pipe\Grpc_LIVELY-RS:test:ui-real-core:{}",
        std::process::id()
    );
    let mut command = Process::new(executable);
    command
        .arg("--no-desktop")
        .arg("--data-dir")
        .arg(profile.path())
        .arg("--ipc-pipe")
        .arg(&pipe);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x0800_0000);
    }
    let _core = OwnedCore(command.spawn()?);
    let worker = Worker::spawn(pipe.clone()).map_err(|e| e.0)?;
    let mut settings = match request(&worker, Command::Settings)? {
        Reply::Settings(settings) => settings,
        _ => return Err("unexpected settings response".into()),
    };
    settings.audio_volume_global = 42;
    let library = profile.path().join("Library");
    settings.wallpaper_dir = Some(library.to_string_lossy().into_owned());
    settings.screensaver_idle_delay = lively_models::ScreensaverIdleTime::min5;
    request(&worker, Command::SaveSettings(settings.clone()))?;
    let loaded = match request(&worker, Command::Settings)? {
        Reply::Settings(settings) => settings,
        _ => return Err("unexpected settings response".into()),
    };
    if loaded.audio_volume_global != 42
        || loaded.screensaver_idle_delay != lively_models::ScreensaverIdleTime::min5
    {
        return Err("settings did not roundtrip through real core".into());
    }
    let displays = match request(&worker, Command::Displays)? {
        Reply::Displays(displays) => {
            println!("{} displays reported", displays.screens.len());
            displays.screens
        }
        _ => return Err("unexpected displays response".into()),
    };
    let selected = displays
        .first()
        .cloned()
        .ok_or("no display available for property smoke")?;
    let wallpaper = library.join("wallpapers/ui-customise-smoke");
    std::fs::create_dir_all(&wallpaper)?;
    std::fs::write(
        wallpaper.join("index.html"),
        "<!doctype html><title>UI smoke</title>",
    )?;
    std::fs::write(
        wallpaper.join("LivelyInfo.json"),
        r#"{"Title":"UI smoke","Type":1,"FileName":"index.html"}"#,
    )?;
    let original = r#"{"toggle":{"type":"checkbox","value":false}}"#;
    std::fs::write(wallpaper.join("LivelyProperties.json"), original)?;
    let wallpaper_id = wallpaper.to_string_lossy().into_owned();
    match request(
        &worker,
        Command::OpenProperties {
            wallpaper: wallpaper_id.clone(),
            library_root: library.to_string_lossy().into_owned(),
            selected: selected.clone(),
            arrangement: lively_models::WallpaperArrangement::per,
        },
    )? {
        Reply::Customise(vm) if vm.display == selected.device_id => {}
        _ => return Err("property load selected the wrong display".into()),
    }
    request(
        &worker,
        Command::ChangeProperties {
            wallpaper: wallpaper_id.clone(),
            display: selected.device_id.clone(),
            name: "toggle".into(),
            value: serde_json::json!(true),
        },
    )?;
    let copy = library
        .join("SaveData/wpdata/ui-customise-smoke")
        .join(selected.index.to_string())
        .join("LivelyProperties.json");
    let changed: serde_json::Value = lively_common::JsonStorage::load(&copy)?;
    if changed["toggle"]["value"] != true
        || std::fs::read_to_string(wallpaper.join("LivelyProperties.json"))? != original
    {
        return Err("property copy did not persist independently of source".into());
    }
    match request(&worker, Command::ResetProperties)? {
        Reply::Customise(vm) if serde_json::to_value(&vm.controls)?["toggle"]["value"] == false => {
        }
        _ => return Err("reset did not refresh UI controls".into()),
    }
    let reset: serde_json::Value = lively_common::JsonStorage::load(&copy)?;
    if reset["toggle"]["value"] != false {
        return Err("reset did not persist defaults".into());
    }
    let rules = lively_ipc::settings::AppRulesSettings {
        app_rules: vec![lively_ipc::settings::AppRulesDataModel {
            app_name: "lively-ui-smoke.exe".into(),
            rule: 0,
        }],
    };
    request(&worker, Command::SaveRules(rules.clone()))?;
    match request(&worker, Command::Rules)? {
        Reply::Rules(loaded) if loaded == rules => {}
        _ => return Err("app rules did not roundtrip".into()),
    }
    let disk: lively_models::SettingsModel =
        lively_common::JsonStorage::load(profile.path().join("Settings.json"))?;
    if disk.audio_volume_global != 42 {
        return Err("settings did not persist to temp profile".into());
    }
    drop(worker);
    lively_ipc::runtime()?.block_on(async {
        let channel = lively_ipc::connect(pipe, Duration::from_secs(3)).await?;
        lively_ipc::CommandsClient::new(channel)
            .shut_down(())
            .await?;
        Ok::<_, Box<dyn std::error::Error>>(())
    })?;
    println!(
        "PASS: temp-profile Rust core settings, screensaver wire mapping, displays, worker property copy/edit/reset with source protection, app rules, persistence and shutdown; no desktop effects"
    );
    Ok(())
}
