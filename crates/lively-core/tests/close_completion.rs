#![cfg(windows)]
use lively_ipc::{CommandsClient, WinDesktopCoreClient, desktop::*};
use lively_models::{DisplayMonitor, Rectangle};
use std::{
    process::{Child, Command},
    time::{Duration, Instant},
};
struct Core(Child);
impl Drop for Core {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}
#[test]
#[ignore = "requires cargo build -p lively-core --example fake_web"]
// RPC-13/RPC-15: category close awaits actual teardown, late reply, missing reply and explicit error.
fn close_is_completion_not_receipt() {
    // Test binaries do not sit next to `examples/` in every cargo layout; the core binary does.
    let fixture = std::path::Path::new(env!("CARGO_BIN_EXE_Lively"))
        .with_file_name("examples")
        .join("fake_web.exe");
    assert!(fixture.is_file(), "build the fake_web example first");
    for mode in ["late", "never", "error"] {
        let temp = tempfile::tempdir().unwrap();
        let settings = lively_models::SettingsModel {
            wallpaper_dir: Some(temp.path().join("Library").to_string_lossy().into_owned()),
            is_first_run: false,
            ..Default::default()
        };
        lively_common::JsonStorage::store(temp.path().join("Settings.json"), &settings).unwrap();
        let displays: Vec<_> = (1..=2)
            .map(|index| DisplayMonitor {
                device_id: Some(format!("virtual-{index}")),
                index,
                is_primary: index == 1,
                bounds: Rectangle::new((index - 1) * 320, 0, 320, 240),
                ..Default::default()
            })
            .collect();
        let display_file = temp.path().join("displays.json");
        lively_common::JsonStorage::store(&display_file, &displays).unwrap();
        let mut folders = Vec::new();
        for (name, kind) in [(mode, 1), ("keep", 2)] {
            let folder = temp.path().join(name);
            std::fs::create_dir(&folder).unwrap();
            std::fs::write(
                folder.join("LivelyInfo.json"),
                format!(r#"{{"Type":{kind},"FileName":"{name}.html"}}"#),
            )
            .unwrap();
            std::fs::write(folder.join(format!("{name}.html")), "<html></html>").unwrap();
            folders.push(folder);
        }
        let pipe = format!(r"\\.\pipe\LivelyRust.Close.{}.{}", std::process::id(), mode);
        let mut core = Core(
            Command::new(env!("CARGO_BIN_EXE_Lively"))
                .env("LIVELY_WEB_PLAYER", fixture.clone())
                .env(
                    "LIVELY_WATCHDOG",
                    std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                        .join("../../target-lively-cli/debug/lively-watchdog.exe"),
                )
                .args(["--no-desktop", "--ipc-pipe", &pipe, "--data-dir"])
                .arg(temp.path())
                .arg("--virtual-displays")
                .arg(display_file)
                .spawn()
                .unwrap(),
        );
        lively_ipc::runtime().unwrap().block_on(async {
            let channel = lively_ipc::connect(&pipe, Duration::from_secs(20))
                .await
                .unwrap();
            let mut desktop = WinDesktopCoreClient::new(channel.clone());
            for (index, folder) in folders.iter().enumerate() {
                #[allow(deprecated)]
                desktop
                    .set_wallpaper(SetWallpaperRequest {
                        lively_info_path: folder.to_string_lossy().into_owned(),
                        monitor_id: format!("virtual-{}", index + 1),
                        ..Default::default()
                    })
                    .await
                    .unwrap();
            }
            let start = Instant::now();
            #[allow(deprecated)]
            let result = tokio::time::timeout(
                Duration::from_secs(9),
                desktop.close_wallpaper_category(CloseWallpaperCategoryRequest {
                    category: 1,
                    terminate: false,
                }),
            )
            .await
            .unwrap();
            match mode {
                "late" => {
                    result.unwrap();
                    assert!(start.elapsed() >= Duration::from_millis(230));
                }
                "never" => {
                    assert!(result.unwrap_err().message().contains("acknowledge"));
                    assert!(start.elapsed() >= Duration::from_secs(4));
                }
                _ => assert!(
                    result
                        .unwrap_err()
                        .message()
                        .contains("fixture teardown failed")
                ),
            }
            // A failed/late close must not kill the second wallpaper's host.
            let mut stream = desktop.get_wallpapers(()).await.unwrap().into_inner();
            assert_eq!(stream.message().await.unwrap().unwrap().category, 2);
            assert!(stream.message().await.unwrap().is_none());
            CommandsClient::new(channel).shut_down(()).await.unwrap();
        });
        assert!(core.0.wait().unwrap().success());
    }
}
