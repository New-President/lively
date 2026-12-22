//! What a user sees when a wallpaper cannot play, and what a player is given.
#![cfg(windows)]
mod support;

use std::{
    path::Path,
    time::{Duration, Instant},
};
use support::harness::{Core, Data, example};

const APPLICATION: i32 = 0;
const VIDEO: i32 = 7;
const PLAYER: &str = "fake_media.exe";

fn video(data: &Data, mode: &str) -> String {
    let (folder, file) = data.wallpaper(mode, VIDEO, &format!("{mode}.mp4"));
    std::fs::write(file, "stand-in").unwrap();
    folder
}

fn media(settings: &mut lively_models::SettingsModel) {
    settings.video_player = lively_models::LivelyMediaPlayer::wmf;
    settings.wallpaper_wait_time = 3000;
}

async fn until(what: &str, mut condition: impl FnMut() -> bool) {
    let deadline = Instant::now() + Duration::from_secs(30);
    while !condition() {
        assert!(Instant::now() < deadline, "{what}");
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
}

fn logs(data: &Data) -> String {
    std::fs::read_dir(data.temp.path().join("logs"))
        .into_iter()
        .flatten()
        .flatten()
        .map(|entry| std::fs::read_to_string(entry.path()).unwrap_or_default())
        .collect()
}

#[test]
#[ignore = "starts processes; build the examples and lively-watchdog first"]
// PLAY-01, PLAY-03, PLAY-05, PLAY-06, PLAY-07: each failure is reported and leaves no process.
fn failures_are_reported_and_cleaned_up() {
    let data = Data::new(1, media);
    let (missing, _) = data.wallpaper("missing", VIDEO, "not-there.mp4");
    let silent = video(&data, "silent");
    let exits = video(&data, "exit-at-once");
    let refused = video(&data, "exit-87");
    let chatty = video(&data, "chatty");
    let fake = example("fake_media");
    lively_ipc::runtime().unwrap().block_on(async {
        let mut core = Core::start(&data, "Failures", &[("LIVELY_MEDIA_PLAYER", &fake)]).await;

        let error = core.set(&missing, 1).await.unwrap_err();
        assert!(
            error.contains("file not found") && error.contains("not-there.mp4"),
            "{error}"
        );

        // PLAY-05: the wait time is the setting (3 s here, 20 s by default); the report names it.
        assert_eq!(
            lively_models::SettingsModel::default().wallpaper_wait_time,
            20000
        );
        let started = Instant::now();
        let error = core.set(&silent, 1).await.unwrap_err();
        assert!(error.contains("PlayerLoadTimeout"), "{error}");
        assert!(started.elapsed() >= Duration::from_secs(3));
        core.wait_players(PLAYER, 0).await;
        core.wait_running(0).await;

        // PLAY-03: a player that exits at once is a general error with its message.
        let error = core.set(&exits, 1).await.unwrap_err();
        assert!(error.contains("exit code 4"), "{error}");
        core.wait_running(0).await;
        core.wait_players(PLAYER, 0).await;

        // LVLC-06: exit code 87 before a window is "unknown options", and is not started again.
        let error = core.set(&refused, 1).await.unwrap_err();
        assert!(error.contains("Unknown options are passed"), "{error}");
        assert_eq!(lively_core::plugins::error_category(&error), 2);
        tokio::time::sleep(Duration::from_millis(2500)).await;
        core.wait_players(PLAYER, 0).await;
        core.wait_running(0).await;

        core.set(&chatty, 1).await.unwrap();
        core.wait_running(1).await;
        let players = core.wait_players(PLAYER, 1).await;
        until("the message is in the log", || {
            logs(&data).contains("chatty says hello")
        })
        .await;
        core.close(1).await.unwrap();
        for player in players {
            assert!(player.exited(10_000), "the player outlived its wallpaper");
            player.release();
        }
        core.shut_down().await;
    });
}

#[test]
#[ignore = "starts processes; build lively-watchdog first"]
// PLAY-02: a player that is not installed is "plugin not found".
fn missing_player() {
    let data = Data::new(1, media);
    let folder = video(&data, "clean");
    let nothing = data.temp.path().join("no-player.exe");
    lively_ipc::runtime().unwrap().block_on(async {
        let mut core = Core::start(&data, "NoPlayer", &[("LIVELY_MEDIA_PLAYER", &nothing)]).await;
        let error = core.set(&folder, 1).await.unwrap_err();
        assert!(error.contains("PluginNotFound"), "{error}");
        assert!(core.running().await.is_empty());
        core.shut_down().await;
    });
}

#[test]
#[ignore = "starts processes; build the examples and lively-watchdog first"]
// PLAY-09, PLAY-10: each display's property copy is made once and keeps the user's edits.
fn property_copies() {
    let data = Data::new(2, media);
    let folder = video(&data, "clean");
    std::fs::write(
        Path::new(&folder).join("LivelyProperties.json"),
        r#"{"speed":{"type":"slider","value":1,"min":0,"max":10}}"#,
    )
    .unwrap();
    let (plain, program) = data.wallpaper("plain", APPLICATION, "plain.exe");
    std::fs::copy(example("fake_media"), program).unwrap();
    // The program records its arguments next to the file it is told to play.
    let ran = Path::new(&plain).join("visible.mp4.args");
    std::fs::write(
        Path::new(&plain).join("LivelyInfo.json"),
        serde_json::json!({"Type":APPLICATION,"FileName":"plain.exe",
            "Arguments":format!(r#"--path "{}""#, Path::new(&plain).join("visible.mp4").display())})
        .to_string(),
    )
    .unwrap();
    let saved = data.temp.path().join("Library/SaveData/wpdata");
    let fake = example("fake_media");
    lively_ipc::runtime().unwrap().block_on(async {
        let mut core = Core::start(&data, "Copies", &[("LIVELY_MEDIA_PLAYER", &fake)]).await;
        core.set(&folder, 1).await.unwrap();
        core.set(&folder, 2).await.unwrap();
        let first = saved.join("clean/1/LivelyProperties.json");
        assert!(first.is_file() && saved.join("clean/2/LivelyProperties.json").is_file());
        std::fs::write(&first, r#"{"speed":{"type":"slider","value":7}}"#).unwrap();
        core.close(1).await.unwrap();
        core.set(&folder, 1).await.unwrap();
        assert!(
            std::fs::read_to_string(&first)
                .unwrap()
                .contains(r#""value":7"#)
        );
        // A program without properties gets none, unlike the media above. First prove that the
        // program really ran, or the missing copy would say nothing.
        core.set(&plain, 2).await.unwrap();
        until("the program ran", || ran.is_file()).await;
        core.wait_running(2).await;
        assert!(!saved.join("plain/2/LivelyProperties.json").exists());
        assert!(
            !saved.join("plain").exists(),
            "a copy was made for a program"
        );
        core.shut_down().await;
    });
}

#[test]
#[ignore = "starts processes; build the examples and lively-watchdog first"]
// PLAY-12: the metadata's arguments reach a program wallpaper.
fn program_arguments() {
    let data = Data::new(1, |_| {});
    let (folder, file) = data.wallpaper("program", APPLICATION, "program.exe");
    std::fs::copy(example("fake_media"), &file).unwrap();
    let media = Path::new(&folder).join("visible.mp4");
    let arguments = format!(r#"--path "{}" --marker "two words""#, media.display());
    std::fs::write(
        Path::new(&folder).join("LivelyInfo.json"),
        serde_json::json!({"Type":APPLICATION,"FileName":"program.exe","Arguments":arguments})
            .to_string(),
    )
    .unwrap();
    let recorded = Path::new(&folder).join("visible.mp4.args");
    lively_ipc::runtime().unwrap().block_on(async {
        let mut core = Core::start(&data, "Arguments", &[]).await;
        core.set(&folder, 1).await.unwrap();
        until("the program ran", || {
            std::fs::read_to_string(&recorded).is_ok_and(|args| args.contains("two words"))
        })
        .await;
        core.shut_down().await;
    });
}

#[test]
#[ignore = "starts processes; build the examples and lively-watchdog first"]
// PLAY-12: the metadata's arguments reach a web wallpaper's player (the frame cap and the
// browser flags), as they reach the web player upstream.
fn web_arguments() {
    const WEB: i32 = 1;
    let data = Data::new(1, |_| {});
    let (folder, file) = data.wallpaper("page", WEB, "index.html");
    std::fs::write(file, "<html></html>").unwrap();
    std::fs::write(
        Path::new(&folder).join("LivelyInfo.json"),
        serde_json::json!({"Type":WEB,"FileName":"index.html","Arguments":"--fps 24 --browser-flags --mute-audio"})
            .to_string(),
    )
    .unwrap();
    let record = data.temp.path().join("create.log");
    let fake = example("fake_web");
    lively_ipc::runtime().unwrap().block_on(async {
        let mut core = Core::start(
            &data,
            "WebArguments",
            &[
                ("LIVELY_WEB_PLAYER", &fake),
                ("LIVELY_FAKE_WEB_RECORD", &record),
            ],
        )
        .await;
        core.set(&folder, 1).await.unwrap();
        core.wait_running(1).await;
        core.shut_down().await;
    });
    let line = std::fs::read_to_string(&record).unwrap();
    let created: serde_json::Value = serde_json::from_str(line.lines().next().unwrap()).unwrap();
    assert_eq!(created["create"]["fps"], 24, "{created}");
    assert_eq!(
        created["create"]["browser_flags"], "--mute-audio",
        "{created}"
    );
}

#[test]
#[ignore = "starts processes; build the examples and lively-watchdog first"]
// PLAY-08: a player that ignores the screenshot command fails the request after five seconds.
// (A player of the Media Foundation kind is captured from its window, so libVLC's kind is used.)
fn native_screenshot_timeout() {
    let data = Data::new(1, |settings| {
        settings.video_player = lively_models::LivelyMediaPlayer::libvlcExt;
        settings.wallpaper_wait_time = 3000;
    });
    let folder = video(&data, "chatty");
    let fake = example("fake_media");
    lively_ipc::runtime().unwrap().block_on(async {
        let mut core = Core::start(
            &data,
            "Shot",
            &[
                ("LIVELY_MEDIA_PLAYER", &fake),
                ("LIVELY_LIBVLC_DIR", data.temp.path()),
            ],
        )
        .await;
        core.set(&folder, 1).await.unwrap();
        let asked = Instant::now();
        let error = core
            .screenshot(1, &data.temp.path().join("never.jpg"))
            .await
            .unwrap_err();
        assert!(error.contains("timed out"), "{error}");
        let waited = asked.elapsed();
        assert!(
            waited >= Duration::from_millis(4800) && waited < Duration::from_secs(9),
            "failed after {waited:?}"
        );
        core.shut_down().await;
    });
}

#[test]
#[ignore = "starts processes; build the examples and lively-watchdog first"]
// PLAY-14: unhandled panics from both media and shared web players reach the core log before exit.
fn player_panics_reach_the_core_log() {
    let media_data = Data::new(1, media);
    let media_folder = video(&media_data, "panic");
    let fake_media = example("fake_media");
    lively_ipc::runtime().unwrap().block_on(async {
        let mut core = Core::start(
            &media_data,
            "PanicMedia",
            &[("LIVELY_MEDIA_PLAYER", &fake_media)],
        )
        .await;
        let _ = core.set(&media_folder, 1).await;
        until("media player panic is in the core log", || {
            logs(&media_data).contains("forced media player panic")
        })
        .await;
        core.shut_down().await;
    });

    let web_data = Data::new(1, |_| {});
    let (web_folder, index) = web_data.wallpaper("panic-web", 1, "index.html");
    std::fs::write(index, "<html></html>").unwrap();
    let fake_web = example("fake_web");
    lively_ipc::runtime().unwrap().block_on(async {
        let mut core = Core::start_configured(&web_data, "PanicWeb", &[], |command| {
            command
                .env("LIVELY_WEB_PLAYER", &fake_web)
                .env("LIVELY_FAKE_WEB_PANIC", "1");
        })
        .await;
        let _ = core.set(&web_folder, 1).await;
        until("shared web host panic is in the core log", || {
            logs(&web_data).contains("forced shared web host panic")
        })
        .await;
        core.shut_down().await;
    });
}

#[test]
#[ignore = "starts processes; build the examples and lively-watchdog first"]
// IPC-04, IPC-06, AUD-01: fake player msg_hwnd is attached to the display bounds, msg_wploaded
// gates readiness (Success: true vs false), and the default AudioVolumeGlobal (75) is sent.
fn ipc_handshake_attaches_hwnd_honors_wploaded_and_applies_default_volume() {
    use windows::Win32::{
        Foundation::{HWND, RECT},
        UI::WindowsAndMessaging::{GetWindowRect, IsWindowVisible},
    };

    assert_eq!(
        lively_models::SettingsModel::default().audio_volume_global,
        75
    );
    let data = Data::new(1, |settings| {
        settings.video_player = lively_models::LivelyMediaPlayer::wmf;
    });
    let good = video(&data, "clean");
    let bad = video(&data, "load-fail");
    let fake = example("fake_media");
    let log_path = Path::new(&good).join("clean.mp4.log");

    lively_ipc::runtime().unwrap().block_on(async {
        let mut core = Core::start(&data, "IpcHandshake", &[("LIVELY_MEDIA_PLAYER", &fake)]).await;

        // IPC-06 failure path: msg_wploaded Success=false reports failure and leaves nothing running.
        let err = core.set(&bad, 1).await.unwrap_err();
        assert!(err.contains("PlayerLoadFailed"), "{err}");
        core.wait_running(0).await;

        // IPC-04 + IPC-06 + AUD-01: msg_hwnd attaches/places the player's window, msg_wploaded
        // marks it ready, and default volume 75 reaches the player.
        core.set(&good, 1).await.unwrap();
        core.wait_running(1).await;
        let players = core.wait_players(PLAYER, 1).await;
        let pid = players[0].pid();
        for player in players {
            player.release();
        }
        until("default global volume 75 reaches the player", || {
            std::fs::read_to_string(&log_path)
                .unwrap_or_default()
                .lines()
                .any(|line| {
                    line.split_once(' ').is_some_and(|(_, json)| {
                        serde_json::from_str::<serde_json::Value>(json)
                            .is_ok_and(|v| v["Type"] == 9 && v["Volume"] == 75)
                    })
                })
        })
        .await;

        // fake_media starts as a hidden 64x64 window; core attaches it to virtual-1 (0,0,320,240).
        let hwnd = lively_common::platform::process_window(pid)
            .unwrap()
            .expect("attached player window missing");
        let mut rect = RECT::default();
        // SAFETY: `hwnd` belongs to our test child process; both calls are read-only window queries.
        let visible = unsafe {
            GetWindowRect(HWND(hwnd.0), &mut rect).unwrap();
            IsWindowVisible(HWND(hwnd.0)).as_bool()
        };
        assert!(visible, "attached player window was not shown");
        assert_eq!(
            (
                rect.left,
                rect.top,
                rect.right - rect.left,
                rect.bottom - rect.top
            ),
            (0, 0, 320, 240),
            "player window was not attached to display bounds"
        );

        core.shut_down().await;
    });
}

#[test]
#[ignore = "starts processes; build the examples and lively-watchdog first"]
fn simultaneous_sets_wait_for_the_first_load_before_replacing_it() {
    use lively_ipc::desktop::SetWallpaperRequest;

    let data = Data::new(1, |settings| {
        media(settings);
        settings.wallpaper_wait_time = 10_000;
    });
    let first = video(&data, "held-load");
    let second = video(&data, "clean");
    let args = Path::new(&first).join("held-load.mp4.args");
    let release = Path::new(&first).join("held-load.mp4.release");
    let fake = example("fake_media");
    lively_ipc::runtime().unwrap().block_on(async {
        let mut core = Core::start(&data, "SetQueue", &[("LIVELY_MEDIA_PLAYER", &fake)]).await;
        let mut client = core.desktop.clone();
        let first_load = tokio::spawn(async move {
            client
                .set_wallpaper(SetWallpaperRequest {
                    lively_info_path: first,
                    monitor_id: "virtual-1".into(),
                    ..Default::default()
                })
                .await
        });
        until("first player reached its load gate", || args.is_file()).await;
        let mut client = core.desktop.clone();
        let mut second_load = tokio::spawn(async move {
            client
                .set_wallpaper(SetWallpaperRequest {
                    lively_info_path: second,
                    monitor_id: "virtual-1".into(),
                    ..Default::default()
                })
                .await
        });
        let pending = tokio::time::timeout(Duration::from_millis(500), &mut second_load).await;
        std::fs::write(release, "").unwrap();
        assert!(
            pending.is_err(),
            "second set completed while first was loading"
        );
        tokio::time::timeout(Duration::from_secs(12), first_load)
            .await
            .unwrap()
            .unwrap()
            .unwrap();
        tokio::time::timeout(Duration::from_secs(12), second_load)
            .await
            .unwrap()
            .unwrap()
            .unwrap();
        assert_eq!(core.running().await, ["virtual-1"]);
        let players = core.wait_players(PLAYER, 1).await;
        assert_eq!(players.len(), 1);
        players.into_iter().for_each(support::Pinned::release);
        core.shut_down().await;
    });
}
