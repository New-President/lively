#![cfg(windows)]
use lively_ipc::{
    AppUpdaterClient, CommandsClient, DisplayManagerClient, UserSettingsClient,
    WinDesktopCoreClient,
};
use std::{
    process::{Child, Command},
    time::Duration,
};
struct Core(Child);
impl Drop for Core {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}
#[test]
fn all_services_over_real_pipe_and_clean_shutdown() {
    let temp = tempfile::tempdir().unwrap();
    let mut seed = lively_models::SettingsModel {
        wallpaper_dir: Some(temp.path().join("Library").to_string_lossy().into_owned()),
        is_worker_w_parent: true,
        ..Default::default()
    };
    seed.extra
        .insert("FutureSetting".into(), serde_json::json!({"keep":true}));
    lively_common::JsonStorage::store(temp.path().join("Settings.json"), &seed).unwrap();
    let pipe = format!(r"\\.\pipe\LivelyRust.Core.Test.{}", std::process::id());
    let mut core = Core(
        Command::new(env!("CARGO_BIN_EXE_Lively"))
            .env(
                "LIVELY_WATCHDOG",
                std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                    .join("../../target-lively-cli/debug/lively-watchdog.exe"),
            )
            .args(["--no-desktop", "--ipc-pipe", &pipe, "--data-dir"])
            .arg(temp.path())
            .spawn()
            .unwrap(),
    );
    lively_ipc::runtime().unwrap().block_on(async {
        let channel = lively_ipc::connect(&pipe, Duration::from_secs(30))
            .await
            .unwrap();
        let stats = WinDesktopCoreClient::new(channel.clone())
            .get_core_stats(())
            .await
            .unwrap()
            .into_inner();
        assert!(stats.is_core_initialized);
        let settings = UserSettingsClient::new(channel.clone())
            .get_settings(())
            .await
            .unwrap()
            .into_inner();
        assert!(
            settings
                .wallpaper_dir
                .starts_with(temp.path().to_str().unwrap())
        );
        // START-01/START-02: second launch forwards through real pipe and exits.
        let forwarded = Command::new(env!("CARGO_BIN_EXE_Lively"))
            .args(["--no-desktop", "--ipc-pipe", &pipe, "--data-dir"])
            .arg(temp.path())
            .args(["app", "--volume", "10"])
            .status()
            .unwrap();
        assert!(forwarded.success());
        let settings = UserSettingsClient::new(channel.clone())
            .get_settings(())
            .await
            .unwrap()
            .into_inner();
        assert_eq!(settings.audio_volume_global, 10);
        UserSettingsClient::new(channel.clone())
            .set_settings(settings)
            .await
            .unwrap();
        // RPC-10: hand-edited fields absent from protobuf survive an actual UI-style save.
        let saved: serde_json::Value =
            lively_common::JsonStorage::load(temp.path().join("Settings.json")).unwrap();
        assert_eq!(saved["IsWorkerWParent"], true);
        assert_eq!(saved["FutureSetting"]["keep"], true);
        assert!(
            !DisplayManagerClient::new(channel.clone())
                .get_screens(())
                .await
                .unwrap()
                .into_inner()
                .screens
                .is_empty()
        );
        assert_eq!(
            AppUpdaterClient::new(channel.clone())
                .get_update_status(())
                .await
                .unwrap()
                .into_inner()
                .status,
            3
        );
        CommandsClient::new(channel).shut_down(()).await.unwrap();
    });
    let deadline = std::time::Instant::now() + Duration::from_secs(10);
    loop {
        if let Some(status) = core.0.try_wait().unwrap() {
            assert!(status.success());
            break;
        }
        assert!(
            std::time::Instant::now() < deadline,
            "core did not exit after shutdown"
        );
        std::thread::sleep(Duration::from_millis(10));
    }
}
