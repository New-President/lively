#![cfg(windows)]
mod support;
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
#[ignore = "requires a built LIVELY_WEB_PLAYER executable and Windows WebView2 runtime"]
// RPC-12/13/15/18/19, HW-01, JS-02: real two-instance web lifecycle, ordinary windows only.
fn two_displays_receive_information_property_pause_and_screenshot() {
    let player =
        std::env::var_os("LIVELY_WEB_PLAYER").expect("set LIVELY_WEB_PLAYER to built web player");
    let player_path = std::fs::canonicalize(&player).expect("canonical web player path");
    let temp = tempfile::tempdir().unwrap();
    let settings = lively_models::SettingsModel {
        wallpaper_dir: Some(temp.path().join("Library").to_string_lossy().into_owned()),
        is_first_run: false,
        app_focus_pause: lively_models::AppRules::ignore,
        app_fullscreen_pause: lively_models::AppRules::ignore,
        audio_only_on_desktop: false,
        ..Default::default()
    };
    lively_common::JsonStorage::store(temp.path().join("Settings.json"), &settings).unwrap();
    let folder = temp.path().join("Library/wallpapers/test");
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(folder.join("LivelyInfo.json"),r#"{"Type":1,"FileName":"index.html","Arguments":"--system-information true --pause-event true"}"#).unwrap();
    std::fs::write(
        folder.join("LivelyProperties.json"),
        r#"{"text":{"type":"textbox","value":"","Future":"keep"}}"#,
    )
    .unwrap();
    std::fs::write(folder.join("index.html"),r#"<html><body style="margin:0;background:rgb(255,0,0)"><script>
let information=false,property=false;function paint(){document.body.style.background=information&&property?'rgb(0,255,0)':'rgb(255,0,0)';}
function livelySystemInformation(data){const x=JSON.parse(data);information=typeof x.CurrentCpu==='number';paint();}
function livelyPropertyListener(name,value){if(name==='text'&&value==='hello')property=true;paint();}
function livelyWallpaperPlaybackChanged(data){document.body.dataset.paused=JSON.parse(data).IsPaused;}
</script></body></html>"#).unwrap();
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
    let pipe = format!(r"\\.\pipe\LivelyRust.WebE2E.{}", std::process::id());
    let mut core = Core(
        Command::new(env!("CARGO_BIN_EXE_Lively"))
            .env("LIVELY_WATCHDOG", support::harness::watchdog_executable())
            .env("LIVELY_WEB_PLAYER", &player)
            .args(["--no-desktop", "--ipc-pipe", &pipe, "--data-dir"])
            .arg(temp.path())
            .arg("--virtual-displays")
            .arg(display_file)
            .spawn()
            .unwrap(),
    );
    let mut descendants = Vec::new();
    lively_ipc::runtime().unwrap().block_on(async {
        let channel = lively_ipc::connect(&pipe, Duration::from_secs(30))
            .await
            .unwrap();
        let mut desktop = WinDesktopCoreClient::new(channel.clone());
        let mut changed = desktop
            .subscribe_wallpaper_changed(())
            .await
            .unwrap()
            .into_inner();
        for index in 1..=2 {
            #[allow(deprecated)]
            desktop
                .set_wallpaper(SetWallpaperRequest {
                    lively_info_path: folder.to_string_lossy().into_owned(),
                    monitor_id: format!("virtual-{index}"),
                    ..Default::default()
                })
                .await
                .unwrap();
        }
        for _ in 0..2 {
            tokio::time::timeout(Duration::from_secs(45), changed.message())
                .await
                .unwrap()
                .unwrap()
                .expect("loaded event");
        }
        let mut running = desktop.get_wallpapers(()).await.unwrap().into_inner();
        let mut count = 0;
        while running.message().await.unwrap().is_some() {
            count += 1;
        }
        assert_eq!(count, 2);
        desktop
            .send_message_wallpaper(WallpaperMessageRequest {
                monitor_id: String::new(),
                lively_info_path: folder.to_string_lossy().into_owned(),
                msg: r#"{"Type":13,"Name":"text","Value":"hello"}"#.into(),
            })
            .await
            .unwrap();
        for index in 1..=2 {
            let deadline = Instant::now() + Duration::from_secs(45);
            let mut attempt = 0;
            loop {
                attempt += 1;
                let path = temp.path().join(format!("capture-{index}-{attempt}.png"));
                desktop
                    .take_screenshot(WallpaperScreenshotRequest {
                        monitor_id: format!("virtual-{index}"),
                        save_path: path.to_string_lossy().into_owned(),
                    })
                    .await
                    .unwrap();
                if let Ok(image) = image::open(&path) {
                    let pixel = image.to_rgb8().get_pixel(160, 120).0;
                    if pixel[1] > 220 && pixel[0] < 30 {
                        break;
                    }
                }
                assert!(
                    Instant::now() < deadline,
                    "virtual-{index} never received property and system information"
                );
                tokio::time::sleep(Duration::from_millis(100)).await;
            }
        }
        let children = support::descendants(core.0.id()).unwrap();
        let host = children
            .iter()
            .find(|process| {
                process.path().is_ok_and(|path| {
                    std::fs::canonicalize(path).is_ok_and(|path| path == player_path)
                })
            })
            .expect("shared web host missing");
        host.terminate().unwrap();
        for _ in 0..3 {
            tokio::time::timeout(Duration::from_secs(45), changed.message())
                .await
                .unwrap()
                .unwrap()
                .expect("restart/loaded event");
        }
        for process in children {
            process.release();
        }
        let deadline = Instant::now() + Duration::from_secs(30);
        let mut attempt = 0;
        loop {
            attempt += 1;
            let retry = temp.path().join(format!("restored-{attempt}.png"));
            if desktop
                .take_screenshot(WallpaperScreenshotRequest {
                    monitor_id: "virtual-2".into(),
                    save_path: retry.to_string_lossy().into_owned(),
                })
                .await
                .is_ok()
                && let Ok(image) = image::open(&retry)
            {
                let pixel = image.to_rgb8().get_pixel(160, 120).0;
                if pixel[1] > 220 && pixel[0] < 30 {
                    break;
                }
            }
            assert!(
                Instant::now() < deadline,
                "property or system information was lost on host restart"
            );
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
        desktop
            .send_message_wallpaper(WallpaperMessageRequest {
                monitor_id: String::new(),
                lively_info_path: String::new(),
                msg: r#"{"Type":7}"#.into(),
            })
            .await
            .unwrap();
        desktop
            .take_screenshot(WallpaperScreenshotRequest {
                monitor_id: "virtual-1".into(),
                save_path: temp
                    .path()
                    .join("paused.png")
                    .to_string_lossy()
                    .into_owned(),
            })
            .await
            .unwrap();
        assert!(temp.path().join("paused.png").is_file());
        descendants = support::descendants(core.0.id()).unwrap();
        assert!(
            descendants.len() >= 2,
            "web player and watchdog must be present before shutdown"
        );
        drop(changed);
        drop(running);
        drop(desktop);
        CommandsClient::new(channel).shut_down(()).await.unwrap();
    });
    let deadline = Instant::now() + Duration::from_secs(15);
    loop {
        if let Some(status) = core.0.try_wait().unwrap() {
            assert!(status.success());
            break;
        }
        assert!(Instant::now() < deadline, "core remained after shutdown");
        std::thread::sleep(Duration::from_millis(20));
    }
    for process in descendants {
        assert!(
            process.exited(15000),
            "core descendant survived orderly shutdown"
        );
    }
}
