//! Native wallpaper orchestration with owned stand-in players. Everything runs in a private
//! --no-desktop core; build the fixtures first: cargo build -p lively-core --examples
#![cfg(windows)]
mod support;

use lively_models::WallpaperArrangement;
use std::{
    path::Path,
    time::{Duration, Instant},
};
use support::{
    Pinned,
    harness::{Core, Data, example},
};

const APPLICATION: i32 = 0;
const VIDEO: i32 = 7;
/// The name the core sees for the stand-in media player.
const PLAYER: &str = "fake_media.exe";

fn video(data: &Data, mode: &str) -> String {
    let (folder, file) = data.wallpaper(mode, VIDEO, &format!("{mode}.mp4"));
    std::fs::write(file, "stand-in").unwrap();
    folder
}

fn media_settings(settings: &mut lively_models::SettingsModel) {
    settings.video_player = lively_models::LivelyMediaPlayer::wmf;
}

/// `pid -> commands received`, from the stand-in player's log.
fn commands(data: &Data, mode: &str) -> Vec<(String, serde_json::Value)> {
    let log = data
        .temp
        .path()
        .join("Library/wallpapers")
        .join(mode)
        .join(format!("{mode}.mp4.log"));
    std::fs::read_to_string(log)
        .unwrap_or_default()
        .lines()
        .filter_map(|line| {
            let (pid, json) = line.split_once(' ')?;
            Some((pid.to_owned(), serde_json::from_str(json).ok()?))
        })
        .collect()
}

fn log(data: &Data) -> String {
    format!("{:?}", commands(data, "clean"))
}

async fn until(what: &str, mut condition: impl FnMut() -> bool, state: impl Fn() -> String) {
    let deadline = Instant::now() + Duration::from_secs(15);
    while !condition() {
        assert!(Instant::now() < deadline, "{what}: {}", state());
        tokio::time::sleep(Duration::from_millis(30)).await;
    }
}

fn assert_exited(processes: Vec<Pinned>) {
    for process in processes {
        assert!(
            process.exited(0),
            "close replied before the player was gone"
        );
        process.release();
    }
}

#[test]
#[ignore = "starts processes; build the examples and lively-watchdog first"]
// DISP-08: each of three libVLC-style players gets volume and a restart to position zero.
fn duplicate_syncs_three_players() {
    let data = Data::new(3, |settings| {
        settings.video_player = lively_models::LivelyMediaPlayer::libvlcExt;
        settings.wallpaper_arrangement = WallpaperArrangement::duplicate;
        settings.audio_volume_global = 40;
    });
    let folder = video(&data, "clean");
    let fake = example("fake_media");
    lively_ipc::runtime().unwrap().block_on(async {
        // The stand-in handles the libVLC protocol without loading any library.
        let mut core = Core::start(
            &data,
            "DuplicateThree",
            &[
                ("LIVELY_MEDIA_PLAYER", &fake),
                ("LIVELY_LIBVLC_DIR", data.temp.path()),
            ],
        )
        .await;
        core.set(&folder, 1).await.unwrap();
        assert_eq!(
            core.running().await,
            ["virtual-1", "virtual-2", "virtual-3"]
        );
        let players = core.wait_players(PLAYER, 3).await;
        let pids: Vec<_> = players
            .iter()
            .map(|player| player.pid().to_string())
            .collect();
        let state = || {
            let received = commands(&data, "clean");
            let mut per_player: Vec<_> = pids
                .iter()
                .map(|pid| {
                    let volume = received.iter().rev().find_map(|(sender, command)| {
                        (sender == pid && command["Type"] == 9)
                            .then(|| command["Volume"].as_i64().unwrap())
                    });
                    let restarted = received
                        .iter()
                        .any(|(sender, command)| sender == pid && command["Type"] == 4);
                    (volume, restarted)
                })
                .collect();
            per_player.sort();
            per_player
        };
        until(
            "all three players get their initial volume and seek to zero",
            || state() == [(Some(0), true), (Some(0), true), (Some(40), true)],
            || log(&data),
        )
        .await;

        core.desktop
            .send_message_wallpaper(lively_ipc::desktop::WallpaperMessageRequest {
                monitor_id: "virtual-1".into(),
                msg: r#"{"Type":9,"Volume":60}"#.into(),
                ..Default::default()
            })
            .await
            .unwrap();
        until(
            "only the primary is audible and its volume changes",
            || state() == [(Some(0), true), (Some(0), true), (Some(60), true)],
            || log(&data),
        )
        .await;
        core.shut_down().await;
        assert_exited(players);
    });
}

#[test]
#[ignore = "starts processes; build the examples and lively-watchdog first"]
// RPC-12/13: an application wallpaper is restarted three times after crashes, then given up;
// closing replies only when the process is gone.
fn application_lifecycle_crash_recovery_and_restart_limit() {
    let data = Data::new(1, |_| {});
    let (folder, file) = data.wallpaper("app", APPLICATION, "app_fixture.exe");
    std::fs::copy(example("app_fixture"), file).unwrap();
    lively_ipc::runtime().unwrap().block_on(async {
        let mut core = Core::start(&data, "NativeApp", &[]).await;
        core.set(&folder, 1).await.unwrap();
        core.wait_running(1).await;
        for crash in 0..4 {
            let mut running = core.wait_players("app_fixture.exe", 1).await;
            let process = running.remove(0);
            // Loaded means the core has seen the window; give it that moment.
            tokio::time::sleep(Duration::from_millis(500)).await;
            process.terminate().unwrap();
            assert!(process.exited(5000));
            process.release();
            core.expect_error("native player exited").await;
            if crash < 3 {
                core.wait_running(1).await;
            }
        }
        core.expect_error("PlayerRestartLimit").await;
        // DESK-15: it stays the display's wallpaper, so the next unlock starts it again.
        core.wait_running(1).await;
        assert!(core.players("app_fixture.exe").is_empty());

        // A new request starts over.
        core.set(&folder, 1).await.unwrap();
        let processes = core.wait_players("app_fixture.exe", 1).await;
        core.close(1).await.unwrap();
        assert_exited(processes);
        core.wait_running(0).await;
        // Closing again, or a display without a wallpaper, is not an error.
        core.close(1).await.unwrap();
        core.shut_down().await;
    });
}

#[test]
#[ignore = "starts processes; build the examples and lively-watchdog first"]
// RPC-13: a media player that crashes or hangs while closing is reported and cleaned up.
fn close_reports_player_crash_and_hang() {
    let data = Data::new(3, media_settings);
    let folders: Vec<_> = ["clean", "crash-on-close", "hang-on-close"]
        .iter()
        .map(|mode| video(&data, mode))
        .collect();
    let fake = example("fake_media");
    lively_ipc::runtime().unwrap().block_on(async {
        let mut core = Core::start(&data, "NativeClose", &[("LIVELY_MEDIA_PLAYER", &fake)]).await;
        for (index, folder) in folders.iter().enumerate() {
            core.set(folder, index as i32 + 1).await.unwrap();
        }
        core.wait_running(3).await;
        let players = core.wait_players(PLAYER, 3).await;

        core.close(1).await.unwrap();
        let crash = core.close(2).await.unwrap_err();
        assert!(crash.contains("crashed while closing"), "{crash}");
        assert!(crash.contains("0xC0000005"), "{crash}");
        let started = Instant::now();
        let hang = core.close(3).await.unwrap_err();
        assert!(hang.contains("did not exit within five seconds"), "{hang}");
        assert!(started.elapsed() >= Duration::from_secs(5));
        // Each reply, good or bad, comes after the process is gone.
        assert_exited(players);
        core.wait_running(0).await;
        core.shut_down().await;
    });
}

#[test]
#[ignore = "starts processes; build the examples and lively-watchdog first"]
// RPC-12: crashes after loading end at the restart limit; a failed load is not retried.
fn crash_loop_and_load_failure_end() {
    let data = Data::new(1, media_settings);
    let looping = video(&data, "crash-loop");
    let failing = video(&data, "load-fail");
    let fake = example("fake_media");
    lively_ipc::runtime().unwrap().block_on(async {
        let mut core = Core::start(&data, "NativeLoop", &[("LIVELY_MEDIA_PLAYER", &fake)]).await;
        let started = Instant::now();
        let _ = core.set(&looping, 1).await;
        core.expect_error("PlayerRestartLimit").await;
        // Delays of 1, 2 and 4 seconds separate the three restarts.
        assert!(started.elapsed() >= Duration::from_secs(7));
        core.wait_running(1).await;
        assert!(core.players(PLAYER).is_empty());
        core.close(1).await.unwrap();
        core.wait_running(0).await;

        let failure = core.set(&failing, 1).await.unwrap_err();
        assert!(failure.contains("PlayerLoadFailed"), "{failure}");
        core.wait_running(0).await;
        core.wait_players(PLAYER, 0).await;
        core.shut_down().await;
    });
}

#[test]
#[ignore = "starts processes; build the examples and lively-watchdog first"]
// RPC-12/15: duplicate mode has one audible instance, broadcasts pause, and is restored from
// the saved layout with one player per display.
fn duplicate_mutes_secondaries_and_restores() {
    let data = Data::new(2, |settings| {
        media_settings(settings);
        settings.wallpaper_arrangement = WallpaperArrangement::duplicate;
        settings.audio_volume_global = 40;
    });
    let folder = video(&data, "clean");
    let fake = example("fake_media");
    let environment: [(&str, &Path); 1] = [("LIVELY_MEDIA_PLAYER", &fake)];
    let volumes = |data: &Data| {
        let mut latest = std::collections::BTreeMap::new();
        for (pid, command) in commands(data, "clean") {
            if command["Type"] == 9 {
                latest.insert(pid, command["Volume"].as_i64().unwrap());
            }
        }
        let mut latest: Vec<_> = latest.into_values().collect();
        latest.sort();
        latest
    };
    lively_ipc::runtime().unwrap().block_on(async {
        let mut core = Core::start(&data, "NativeDuplicate", &environment).await;
        core.set(&folder, 1).await.unwrap();
        core.wait_running(2).await;
        core.wait_players(PLAYER, 2)
            .await
            .into_iter()
            .for_each(Pinned::release);
        until(
            "initial volumes",
            || volumes(&data) == [0, 40],
            || log(&data),
        )
        .await;
        core.message(r#"{"Type":9,"Volume":60}"#).await;
        until(
            "changed volume",
            || volumes(&data) == [0, 60],
            || log(&data),
        )
        .await;
        core.message(r#"{"Type":7}"#).await;
        until(
            "pause reaches both players",
            || {
                commands(&data, "clean")
                    .iter()
                    .filter(|(_, c)| c["Type"] == 7)
                    .map(|(pid, _)| pid.clone())
                    .collect::<std::collections::BTreeSet<_>>()
                    .len()
                    == 2
            },
            || log(&data),
        )
        .await;
        core.shut_down().await;

        std::fs::remove_file(
            data.temp
                .path()
                .join("Library/wallpapers/clean/clean.mp4.log"),
        )
        .unwrap();
        let mut core = Core::start(&data, "NativeRestore", &environment).await;
        core.wait_running(2).await;
        until(
            "restored volumes",
            || volumes(&data) == [0, 40],
            || log(&data),
        )
        .await;
        // Restoring started each instance exactly once.
        core.wait_players(PLAYER, 2)
            .await
            .into_iter()
            .for_each(Pinned::release);
        assert_eq!(core.running().await, ["virtual-1", "virtual-2"]);
        core.shut_down().await;
    });
}

#[test]
#[ignore = "starts processes; build the examples and lively-watchdog first"]
// RPC-12: span runs one player across all displays; per-display keeps them independent.
fn span_uses_one_player_and_per_display_keeps_two() {
    let fake = example("fake_media");
    let environment: [(&str, &Path); 1] = [("LIVELY_MEDIA_PLAYER", &fake)];
    let span = Data::new(2, |settings| {
        media_settings(settings);
        settings.wallpaper_arrangement = WallpaperArrangement::span;
    });
    let folder = video(&span, "clean");
    let per = Data::new(2, media_settings);
    let first = video(&per, "clean");
    let second = video(&per, "other");
    lively_ipc::runtime().unwrap().block_on(async {
        let mut core = Core::start(&span, "NativeSpan", &environment).await;
        core.set(&folder, 1).await.unwrap();
        core.set(&folder, 2).await.unwrap();
        core.wait_running(1).await;
        core.wait_players(PLAYER, 1)
            .await
            .into_iter()
            .for_each(Pinned::release);
        core.shut_down().await;

        let mut core = Core::start(&per, "NativePer", &environment).await;
        core.set(&first, 1).await.unwrap();
        core.set(&second, 2).await.unwrap();
        core.wait_running(2).await;
        core.wait_players(PLAYER, 2)
            .await
            .into_iter()
            .for_each(Pinned::release);
        // Replacing one display's wallpaper leaves the other alone.
        core.set(&second, 1).await.unwrap();
        core.wait_running(2).await;
        core.wait_players(PLAYER, 2)
            .await
            .into_iter()
            .for_each(Pinned::release);
        core.close(1).await.unwrap();
        assert_eq!(core.running().await, ["virtual-2"]);
        core.shut_down().await;
    });
}

#[test]
#[ignore = "starts processes; build the examples and lively-watchdog first"]
// RPC-12: a disconnected display closes its wallpaper and keeps it for when it comes back.
fn display_disconnect_and_reconnect() {
    let fake = example("fake_media");
    let data = Data::new(2, media_settings);
    let first = video(&data, "clean");
    let second = video(&data, "other");
    lively_ipc::runtime().unwrap().block_on(async {
        let mut core =
            Core::start(&data, "NativeDisplays", &[("LIVELY_MEDIA_PLAYER", &fake)]).await;
        core.set(&first, 1).await.unwrap();
        core.set(&second, 2).await.unwrap();
        core.wait_running(2).await;
        data.set_displays(1);
        core.displays_changed();
        core.wait_running(1).await;
        core.wait_players(PLAYER, 1)
            .await
            .into_iter()
            .for_each(Pinned::release);
        data.set_displays(2);
        core.displays_changed();
        core.wait_running(2).await;
        core.wait_players(PLAYER, 2)
            .await
            .into_iter()
            .for_each(Pinned::release);
        assert_eq!(core.running().await, ["virtual-1", "virtual-2"]);
        core.shut_down().await;
    });
}

#[test]
#[ignore = "starts processes; build the examples and lively-watchdog first"]
// MPV-01..20, RPC-12/13/19: pure-Rust fake_mpv exercises core-to-mpv picture/video playback,
// JSON-IPC pause/volume/resume, screenshot capture, crash reporting, and automatic recovery
// without requiring an external mpv.exe binary.
fn mpv_ipc_screenshot_and_crash_recovery_without_external_mpv() {
    let fake_mpv = example("fake_mpv");
    let data = Data::new(1, |settings| {
        settings.video_player = lively_models::LivelyMediaPlayer::mpv;
        settings.picture_player = lively_models::LivelyPicturePlayer::mpv;
    });
    let (picture, pic_file) = data.wallpaper("mpv-pic", 11, "green.png");
    image::RgbImage::from_pixel(64, 48, image::Rgb([0, 255, 0]))
        .save(&pic_file)
        .unwrap();
    let (video, vid_file) = data.wallpaper("mpv-vid", VIDEO, "green.mp4");
    std::fs::write(&vid_file, "fixture video").unwrap();
    let mpv_log = format!("{}.mpv.log", vid_file.display());

    lively_ipc::runtime().unwrap().block_on(async {
        let mut core = Core::start(&data, "FakeMpv", &[("LIVELY_MPV", &fake_mpv)]).await;

        // 1. Picture lifecycle + screenshot via mpv JSON-IPC.
        core.set(&picture, 1).await.unwrap();
        core.wait_running(1).await;
        let pic_players = core.wait_players("fake_mpv.exe", 1).await;
        let pic_shot = data.temp.path().join("mpv-pic-shot.jpg");
        core.screenshot(1, &pic_shot).await.unwrap();
        let img = image::open(&pic_shot).unwrap().to_rgb8();
        let px = img.get_pixel(img.width() / 2, img.height() / 2).0;
        assert!(px[1] > 180 && px[0] < 80 && px[2] < 80, "pixel={px:?}");
        core.close(1).await.unwrap();
        for process in pic_players {
            assert!(process.exited(0), "picture close replied too early");
            process.release();
        }
        core.wait_running(0).await;

        // 2. Video lifecycle + pause/volume/resume + forced crash recovery.
        core.set(&video, 1).await.unwrap();
        core.wait_running(1).await;
        let mut vid_players = core.wait_players("fake_mpv.exe", 1).await;
        core.message(r#"{"Type":7}"#).await;
        core.message(r#"{"Type":9,"Volume":25}"#).await;
        core.message(r#"{"Type":8}"#).await;
        let vid_shot = data.temp.path().join("mpv-vid-shot.jpg");
        core.screenshot(1, &vid_shot).await.unwrap();
        assert!(vid_shot.is_file());

        let log_text = std::fs::read_to_string(&mpv_log).unwrap();
        assert!(
            log_text.contains(r#"["set_property","pause",true]"#),
            "{log_text}"
        );
        assert!(
            log_text.contains(r#"["set_property","volume",25]"#),
            "{log_text}"
        );
        assert!(
            log_text.contains(r#"["set_property","pause",false]"#),
            "{log_text}"
        );

        // Crash fake_mpv -> core reports "mpv exited" and restarts a fresh fake_mpv.
        let crashed = vid_players.remove(0);
        let crashed_pid = crashed.pid();
        crashed.terminate().unwrap();
        assert!(crashed.exited(5000));
        crashed.release();
        core.expect_error("mpv exited").await;
        let recovered = core.wait_players("fake_mpv.exe", 1).await;
        assert_ne!(recovered[0].pid(), crashed_pid);
        recovered.into_iter().for_each(Pinned::release);

        let recovered_shot = data.temp.path().join("mpv-recovered-shot.jpg");
        core.screenshot(1, &recovered_shot).await.unwrap();
        assert!(recovered_shot.is_file());

        core.close(1).await.unwrap();
        core.wait_players("fake_mpv.exe", 0).await;
        core.shut_down().await;
    });
}
