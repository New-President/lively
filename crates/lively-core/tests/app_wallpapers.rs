//! Program wallpaper lifecycle tests (APP-01..05, APP-07, TYPE-13).
#![cfg(windows)]
mod support;

use std::{
    path::Path,
    time::{Duration, Instant},
};
use support::harness::{Core, Data, example};
use windows::Win32::{Foundation::HWND, UI::WindowsAndMessaging::*};

const APP: i32 = 0;
const UNITY: i32 = 5;
const GODOT: i32 = 6;

fn install_fixture(data: &Data, name: &str, kind: i32, arguments: &str) -> String {
    let (folder, exe) = data.wallpaper(name, kind, "app_fixture.exe");
    std::fs::copy(example("app_fixture"), &exe).unwrap();
    std::fs::write(
        Path::new(&folder).join("LivelyInfo.json"),
        serde_json::json!({
            "Type": kind,
            "FileName": "app_fixture.exe",
            "Arguments": arguments,
        })
        .to_string(),
    )
    .unwrap();
    folder
}

#[test]
#[ignore = "starts processes; build the examples and lively-watchdog first"]
// APP-01, APP-02, APP-05, APP-07, TYPE-13: cwd & arguments, delayed window within
// WallpaperWaitTime, borderless/no-menu/tool-window styles, pause leaves process running, close kills.
fn program_wallpaper_cwd_args_delay_styles_pause_and_close() {
    let data = Data::new(1, |settings| {
        settings.wallpaper_wait_time = 5000;
    });
    let record = data.temp.path().join("record.json");
    let heartbeat = data.temp.path().join("heartbeat.txt");
    let args = format!(
        r#"--record "{}" --heartbeat "{}" --delay-ms 350 --with-menu --tag "hello world""#,
        record.display(),
        heartbeat.display()
    );
    let folder = install_fixture(&data, "prog", APP, &args);

    lively_ipc::runtime().unwrap().block_on(async {
        let mut core = Core::start(&data, "AppLifecycle", &[]).await;
        core.set(&folder, 1).await.unwrap();
        core.wait_running(1).await;
        let players = core.wait_players("app_fixture.exe", 1).await;
        let pid = players[0].pid();

        // APP-01: cwd is the program's own folder and arguments preserve quotes.
        let recorded: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(&record).unwrap()).unwrap();
        assert_eq!(
            Path::new(recorded["cwd"].as_str().unwrap())
                .canonicalize()
                .unwrap(),
            Path::new(&folder).canonicalize().unwrap()
        );
        let argv: Vec<&str> = recorded["args"]
            .as_array()
            .unwrap()
            .iter()
            .map(|v| v.as_str().unwrap())
            .collect();
        assert!(
            argv.contains(&"--tag") && argv.contains(&"hello world"),
            "{argv:?}"
        );

        // APP-05: window is borderless, has no menu items, and is hidden from taskbar/Alt+Tab.
        let hwnd = lively_common::platform::process_window(pid)
            .unwrap()
            .expect("program window missing");
        // SAFETY: read-only queries on our owned test child process window.
        let (style, ex_style, menu_items) = unsafe {
            let hwnd = HWND(hwnd.0);
            let style = GetWindowLongPtrW(hwnd, GWL_STYLE) as u32;
            let ex_style = GetWindowLongPtrW(hwnd, GWL_EXSTYLE) as u32;
            let menu = GetMenu(hwnd);
            let items = if menu.is_invalid() {
                0
            } else {
                GetMenuItemCount(Some(menu))
            };
            (style, ex_style, items)
        };
        assert_eq!(
            style & (WS_CAPTION.0 | WS_THICKFRAME.0 | WS_SYSMENU.0),
            0,
            "window still has caption/border styles: 0x{style:08x}"
        );
        assert_ne!(
            ex_style & WS_EX_TOOLWINDOW.0,
            0,
            "WS_EX_TOOLWINDOW missing: 0x{ex_style:08x}"
        );
        assert_ne!(
            ex_style & WS_EX_NOACTIVATE.0,
            0,
            "WS_EX_NOACTIVATE missing: 0x{ex_style:08x}"
        );
        assert_eq!(menu_items, 0, "window menu was not removed");

        // APP-07: pausing does not suspend the program (its heartbeat keeps advancing).
        core.message(r#"{"Type":7}"#).await;
        tokio::time::sleep(Duration::from_millis(150)).await;
        let before: u64 = std::fs::read_to_string(&heartbeat)
            .unwrap()
            .trim()
            .parse()
            .unwrap();
        let deadline = Instant::now() + Duration::from_secs(3);
        loop {
            let after: u64 = std::fs::read_to_string(&heartbeat)
                .unwrap()
                .trim()
                .parse()
                .unwrap();
            if after > before + 2 {
                break;
            }
            assert!(
                Instant::now() < deadline,
                "program stopped advancing while paused ({before} -> {after})"
            );
            tokio::time::sleep(Duration::from_millis(50)).await;
        }

        // APP-07: closing kills the program cleanly.
        core.close(1).await.unwrap();
        for process in players {
            assert!(process.exited(0), "close returned before program exited");
            process.release();
        }
        core.wait_running(0).await;
        core.shut_down().await;
    });
}

#[test]
#[ignore = "starts processes; build the examples and lively-watchdog first"]
// APP-03, APP-04, TYPE-13: Godot uses its `Engine` window and Unity clicks `"Play!"` to attach
// the follow-up game window.
fn godot_engine_and_unity_play_dialog_wallpapers() {
    let data = Data::new(1, |settings| {
        settings.wallpaper_wait_time = 5000;
    });
    let godot = install_fixture(&data, "godot", GODOT, "--godot");
    let unity = install_fixture(&data, "unity", UNITY, "--unity-dialog --with-menu");

    lively_ipc::runtime().unwrap().block_on(async {
        let mut core = Core::start(&data, "GameApps", &[]).await;

        // APP-03: Godot attaches the `Engine` window, leaving the decoy untouched.
        core.set(&godot, 1).await.unwrap();
        core.wait_running(1).await;
        let players = core.wait_players("app_fixture.exe", 1).await;
        let pid = players[0].pid();
        let mut dismissed = None;
        let engine = lively_common::platform::system::probe_process_or_game_window(
            pid,
            lively_models::WallpaperType::godot,
            &mut dismissed,
        )
        .unwrap()
        .expect("Godot Engine window missing");
        assert!(lively_common::platform::has_class(engine, "Engine"));
        // SAFETY: read-only style check on our owned fixture window.
        let ex_style = unsafe { GetWindowLongPtrW(HWND(engine.0), GWL_EXSTYLE) as u32 };
        assert_ne!(ex_style & WS_EX_TOOLWINDOW.0, 0);
        core.close(1).await.unwrap();
        for process in players {
            assert!(process.exited(0));
            process.release();
        }

        // APP-04: Unity clicks "Play!" on the configuration dialog and attaches the game window.
        core.set(&unity, 1).await.unwrap();
        core.wait_running(1).await;
        let players = core.wait_players("app_fixture.exe", 1).await;
        let pid = players[0].pid();
        let game = lively_common::platform::process_window(pid)
            .unwrap()
            .expect("Unity game window missing");
        assert!(lively_common::platform::has_class(
            game,
            "LivelyRust.Test.Application"
        ));
        core.close(1).await.unwrap();
        for process in players {
            assert!(process.exited(0));
            process.release();
        }

        core.shut_down().await;
    });
}

#[test]
#[ignore = "starts processes and needs an audio output; build the examples and lively-watchdog first"]
// APP-06: the volume reaches a program that opens its audio session after its window, and
// again when it opens another one.
fn program_volume_reaches_a_late_audio_session() {
    let data = Data::new(1, |settings| {
        settings.wallpaper_wait_time = 5000;
    });
    let folder = install_fixture(&data, "late", APP, "--audio-after-ms 1000");
    lively_ipc::runtime().unwrap().block_on(async {
        let mut core = Core::start(&data, "AppVolume", &[]).await;
        core.set(&folder, 1).await.unwrap();
        core.wait_running(1).await;
        let players = core.wait_players("app_fixture.exe", 1).await;
        let pid = players[0].pid();
        let volume = || lively_common::platform::volume::application_volume(pid).unwrap();
        assert_eq!(volume(), None, "the program was faster than the test");
        core.command(&["app", "--volume", "37"]).await.unwrap();

        let deadline = Instant::now() + Duration::from_secs(10);
        while volume().is_none_or(|volume| (volume - 37.0).abs() > 0.5) {
            assert!(Instant::now() < deadline, "volume {:?}", volume());
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        // Windows remembers the volume per program: leave none behind.
        lively_common::platform::volume::set_application_volume(pid, 100.0).unwrap();
        core.close(1).await.unwrap();
        players.into_iter().for_each(|player| player.release());
        core.shut_down().await;
    });
}
