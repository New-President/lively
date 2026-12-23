//! The core's RPC services over a real pipe, with stand-in players and a stand-in UI.
#![cfg(windows)]
mod support;

use lively_ipc::{
    AppUpdaterClient, CommandsClient, DisplayManagerClient, UserSettingsClient,
    WinDesktopCoreClient,
    commands::RestartRequest,
    desktop::{
        CloseAllWallpapersRequest, CloseWallpaperLibraryRequest, CloseWallpaperMonitorRequest,
    },
    update::{GetLatestReleaseRequest, SwitchReleaseChannelRequest},
};
use prost::Message;
use std::{
    path::Path,
    time::{Duration, Instant},
};
use support::harness::{Core, Data, example};

const VIDEO: i32 = 7;
const PLAYER: &str = "fake_media.exe";
const UI: &str = "preview_ui.exe";

async fn until(what: &str, mut condition: impl FnMut() -> bool) {
    let deadline = Instant::now() + Duration::from_secs(20);
    while !condition() {
        assert!(Instant::now() < deadline, "{what}");
        tokio::time::sleep(Duration::from_millis(30)).await;
    }
}

/// One message of a stream, or a failure when none comes.
async fn next<T>(stream: &mut tonic::Streaming<T>, what: &str) -> T {
    tokio::time::timeout(Duration::from_secs(20), stream.message())
        .await
        .unwrap_or_else(|_| panic!("no event: {what}"))
        .unwrap()
        .unwrap_or_else(|| panic!("the stream ended: {what}"))
}

/// What the stand-in UI was asked, one line each.
fn ui_lines(record: &Path) -> Vec<String> {
    std::fs::read_to_string(record)
        .unwrap_or_default()
        .lines()
        .map(str::to_owned)
        .collect()
}

fn starts(record: &Path) -> Vec<String> {
    ui_lines(record)
        .into_iter()
        .filter(|line| line.starts_with("STARTED"))
        .collect()
}

const CHANGE_STREAMS: [&str; 4] = [
    "desktop.subscribe_wallpaper_changed",
    "desktop.subscribe_wallpaper_error",
    "display.subscribe_display_changed",
    "update.subscribe_update_checked",
];

struct ChangeStreams {
    wallpapers: tonic::Streaming<()>,
    errors: tonic::Streaming<lively_ipc::desktop::WallpaperErrorResponse>,
    displays: tonic::Streaming<()>,
    updates: tonic::Streaming<()>,
}

impl ChangeStreams {
    async fn subscribe(core: &Core) -> Self {
        let mut desktop = WinDesktopCoreClient::new(core.channel());
        let mut displays = DisplayManagerClient::new(core.channel());
        let mut updates = AppUpdaterClient::new(core.channel());
        Self {
            wallpapers: desktop
                .subscribe_wallpaper_changed(())
                .await
                .unwrap()
                .into_inner(),
            errors: desktop
                .subscribe_wallpaper_error(())
                .await
                .unwrap()
                .into_inner(),
            displays: displays
                .subscribe_display_changed(())
                .await
                .unwrap()
                .into_inner(),
            updates: updates
                .subscribe_update_checked(())
                .await
                .unwrap()
                .into_inner(),
        }
    }

    async fn quiet(&mut self) {
        // A bounded absence check, not a state poll: subscriptions send no initial or idle records.
        let record = tokio::time::timeout(Duration::from_millis(150), async {
            tokio::select! {
                item = self.wallpapers.message() => format!("wallpapers: {item:?}"),
                item = self.errors.message() => format!("errors: {item:?}"),
                item = self.displays.message() => format!("displays: {item:?}"),
                item = self.updates.message() => format!("updates: {item:?}"),
            }
        })
        .await;
        assert!(record.is_err(), "unsolicited record: {record:?}");
    }
}

/// Observe actual server-side sender removal, including when no state change wakes the core.
/// The test blocks on Windows file notifications for the private core's normal debug log.
async fn subscriptions_closed(data: &Data, expected: [usize; 4]) {
    let directory = data.temp.path().join("logs");
    tokio::task::spawn_blocking(move || {
        use windows::{
            Win32::{
                Foundation::{HANDLE, WAIT_OBJECT_0},
                Storage::FileSystem::{
                    FILE_NOTIFY_CHANGE_LAST_WRITE, FILE_NOTIFY_CHANGE_SIZE,
                    FindCloseChangeNotification, FindFirstChangeNotificationW,
                    FindNextChangeNotification,
                },
                System::Threading::WaitForSingleObject,
            },
            core::HSTRING,
        };

        struct Changes(HANDLE);
        impl Drop for Changes {
            fn drop(&mut self) {
                // SAFETY: this owns the notification handle, which is closed exactly once.
                unsafe { FindCloseChangeNotification(self.0).unwrap() };
            }
        }
        // SAFETY: watch only the existing temporary log directory; Windows copies its path.
        let changes = Changes(unsafe {
            FindFirstChangeNotificationW(
                &HSTRING::from(directory.as_os_str()),
                false,
                FILE_NOTIFY_CHANGE_LAST_WRITE | FILE_NOTIFY_CHANGE_SIZE,
            )
            .unwrap()
        });
        let deadline = Instant::now() + Duration::from_secs(20);
        loop {
            // Rearm before reading so a concurrent log entry cannot be missed.
            // SAFETY: this is the notification handle owned above.
            unsafe { FindNextChangeNotification(changes.0).unwrap() };
            let log = std::fs::read_dir(&directory)
                .unwrap()
                .map(|entry| std::fs::read_to_string(entry.unwrap().path()).unwrap())
                .collect::<String>();
            let closed = CHANGE_STREAMS.map(|method| {
                log.lines()
                    .filter(|line| {
                        line.contains("RPC subscriber disconnected") && line.contains(method)
                    })
                    .count()
            });
            if closed == expected {
                return;
            }
            assert!(
                closed.iter().zip(expected).all(|(got, want)| *got <= want),
                "unexpected subscriber removals: {closed:?}, wanted {expected:?}"
            );
            let remaining = deadline.saturating_duration_since(Instant::now());
            assert!(
                !remaining.is_zero(),
                "subscriber cleanup: {closed:?}, wanted {expected:?}"
            );
            // SAFETY: the owned change-notification handle stays live for this bounded wait.
            let signaled = unsafe { WaitForSingleObject(changes.0, remaining.as_millis() as u32) };
            assert_eq!(
                signaled, WAIT_OBJECT_0,
                "subscriber cleanup: {closed:?}, wanted {expected:?}"
            );
        }
    })
    .await
    .unwrap();
}

#[test]
#[ignore = "starts a private core and fixture players; build the examples and watchdog first"]
// RPC-21: real core events -> production subscriptions -> private pipe; cancellation frees
// each server-side subscription while idle, and later subscribers still receive changes.
fn change_streams_deliver_and_release_disconnected_subscribers() {
    let data = Data::new(2, |settings| {
        settings.video_player = lively_models::LivelyMediaPlayer::wmf;
    });
    let (folder, file) = data.wallpaper("stream-video", VIDEO, "stream.mp4");
    std::fs::write(file, "stand-in").unwrap();
    let (failing, file) = data.wallpaper("stream-failure", VIDEO, "load-fail.mp4");
    std::fs::write(file, "stand-in").unwrap();
    let fake = example("fake_media");
    lively_ipc::runtime().unwrap().block_on(async {
        let mut core = Core::start(&data, "ChangeStreams", &[("LIVELY_MEDIA_PLAYER", &fake)]).await;
        let mut streams = ChangeStreams::subscribe(&core).await;
        let mut survivor = ChangeStreams::subscribe(&core).await;
        let mut displays = DisplayManagerClient::new(core.channel());
        let mut updates = AppUpdaterClient::new(core.channel());
        streams.quiet().await;
        survivor.quiet().await;

        // Two changes per stream prove this is an ongoing stream, not a subscription greeting.
        for remaining_displays in [1, 2] {
            core.set(&folder, 1).await.unwrap();
            next(&mut streams.wallpapers, "wallpaper loaded").await;
            next(&mut survivor.wallpapers, "second wallpaper subscriber").await;
            assert_eq!(core.running().await, ["virtual-1"]);
            core.close(1).await.unwrap();
            next(&mut streams.wallpapers, "wallpaper closed").await;
            next(&mut survivor.wallpapers, "second close subscriber").await;
            assert!(core.running().await.is_empty());

            data.set_displays(remaining_displays);
            core.displays_changed();
            next(&mut streams.displays, "virtual display topology changed").await;
            next(&mut survivor.displays, "second display subscriber").await;
            assert_eq!(
                displays
                    .get_screens(())
                    .await
                    .unwrap()
                    .into_inner()
                    .screens
                    .len(),
                remaining_displays as usize
            );

            // Debug builds check no remote feed, but still publish completion through the real updater.
            updates.check_update(()).await.unwrap();
            next(&mut streams.updates, "update check completed").await;
            next(&mut survivor.updates, "second update subscriber").await;
            assert_eq!(
                updates
                    .get_update_status(())
                    .await
                    .unwrap()
                    .into_inner()
                    .status,
                3
            );

            let failure = core.set(&failing, 1).await.unwrap_err();
            let error = next(&mut streams.errors, "player load failed").await;
            let other = next(&mut survivor.errors, "second error subscriber").await;
            assert_eq!(error, other);
            assert_eq!(error.error, 7);
            assert_eq!(
                error.error_msg,
                tonic::Status::internal("PlayerLoadFailed: native player could not load wallpaper")
                    .to_string()
            );
            assert_eq!(
                failure,
                "PlayerLoadFailed: native player could not load wallpaper"
            );
            next(&mut streams.wallpapers, "failed wallpaper removed").await;
            next(
                &mut survivor.wallpapers,
                "second failed wallpaper removal subscriber",
            )
            .await;
            assert!(core.running().await.is_empty());
        }
        streams.quiet().await;
        survivor.quiet().await;

        // No RPC, state change or timer wakes the core after these drops. Cancellation alone
        // must release all four senders, while leaving the other subscriber connected.
        drop(streams);
        subscriptions_closed(&data, [1; 4]).await;
        survivor.quiet().await;
        let mut replacement = ChangeStreams::subscribe(&core).await;
        replacement.quiet().await;

        core.set(&folder, 1).await.unwrap();
        next(&mut survivor.wallpapers, "surviving wallpaper subscriber").await;
        next(
            &mut replacement.wallpapers,
            "replacement wallpaper subscriber",
        )
        .await;
        core.close(1).await.unwrap();
        next(&mut survivor.wallpapers, "surviving close subscriber").await;
        next(&mut replacement.wallpapers, "replacement close subscriber").await;
        data.set_displays(1);
        core.displays_changed();
        next(&mut survivor.displays, "surviving display subscriber").await;
        next(&mut replacement.displays, "replacement display subscriber").await;
        updates.check_update(()).await.unwrap();
        next(&mut survivor.updates, "surviving update subscriber").await;
        next(&mut replacement.updates, "replacement update subscriber").await;
        core.set(&failing, 1).await.unwrap_err();
        next(&mut survivor.errors, "surviving error subscriber").await;
        next(&mut replacement.errors, "replacement error subscriber").await;
        next(
            &mut survivor.wallpapers,
            "surviving failed wallpaper removal subscriber",
        )
        .await;
        next(
            &mut replacement.wallpapers,
            "replacement failed wallpaper removal subscriber",
        )
        .await;

        drop(survivor);
        drop(replacement);
        subscriptions_closed(&data, [3; 4]).await;
        core.shut_down().await;
    });
}

#[test]
#[ignore = "starts the private core; build lively-watchdog first"]
fn settings_and_rules_round_trip_upstream_wire_values() {
    use lively_ipc::settings::AppRulesSettings;

    // Wire tags and enum values from the upstream settings.proto. Requests must also
    // carry the live core's other required values, which are left intact by merge.
    let settings_bytes: &[u8] = &[
        0x38, 0x02, // app_focus_pause (7), kill (2)
        0x80, 0x01, 0x02, // wallpaper_arrangement (16), duplicate (2)
        0x90, 0x01, 0xfa, 0x01, // process_timer_interval (18), 250 ms
        0xb8, 0x03, 0x03, // process_monitor_alogorithm (55), grid (3)
    ];
    // APPR-03: Editor is `ignore`, Play is `pause`, Kill is `kill`.
    let rules_bytes =
        b"\x0a\x0a\x0a\x06Editor\x10\x01\x0a\x06\x0a\x04Play\x0a\x08\x0a\x04Kill\x10\x02";
    let data = Data::new(1, |_| {});
    lively_ipc::runtime().unwrap().block_on(async {
        let core = Core::start(&data, "SettingsGolden", &[]).await;
        let mut client = UserSettingsClient::new(core.channel());
        let mut wanted = client.get_settings(()).await.unwrap().into_inner();
        wanted.merge(settings_bytes).unwrap();
        client.set_settings(wanted).await.unwrap();
        let got = client.get_settings(()).await.unwrap().into_inner();
        assert_eq!(got.app_focus_pause, 2);
        assert_eq!(got.wallpaper_arrangement, 2);
        assert_eq!(got.process_timer_interval, 250);
        assert_eq!(got.process_monitor_alogorithm, 3);
        let saved: serde_json::Value =
            lively_common::JsonStorage::load(data.temp.path().join("Settings.json")).unwrap();
        assert_eq!(saved["AppFocusPause"], 2);
        assert_eq!(saved["WallpaperArrangement"], 2);
        assert_eq!(saved["ProcessTimerInterval"], 250);
        assert_eq!(saved["ProcessMonitorAlgorithm"], 3);

        client
            .set_app_rules_settings(AppRulesSettings::decode(rules_bytes.as_slice()).unwrap())
            .await
            .unwrap();
        let rules = client
            .get_app_rules_settings(())
            .await
            .unwrap()
            .into_inner();
        assert_eq!(rules.encode_to_vec(), rules_bytes);
        let saved: Vec<lively_models::ApplicationRulesModel> =
            lively_common::JsonStorage::load(data.temp.path().join("AppRules.json")).unwrap();
        assert_eq!(saved[0].app_name.as_deref(), Some("Editor"));
        assert_eq!(saved[0].rule, lively_models::AppRules::ignore);
        assert_eq!(saved[1].app_name.as_deref(), Some("Play"));
        assert_eq!(saved[1].rule, lively_models::AppRules::pause);
        assert_eq!(saved[2].app_name.as_deref(), Some("Kill"));
        assert_eq!(saved[2].rule, lively_models::AppRules::kill);
        core.shut_down().await;
    });
}

#[test]
#[ignore = "starts processes; build the examples and lively-watchdog first"]
// DISP-20: wallpapers close by display, by type, by library item and all at once. Each variant
// is the real RPC call, only what it names goes away, and every closed player is removed from
// the watchdog while surviving players remain tracked.
fn every_close_variant_closes_only_what_it_names() {
    use lively_ipc::desktop::CloseWallpaperCategoryRequest;
    use std::collections::BTreeSet;
    const WEB: i32 = 1;
    let data = Data::new(3, |settings| {
        settings.video_player = lively_models::LivelyMediaPlayer::wmf;
    });
    let (video_a, file) = data.wallpaper("video-a", VIDEO, "a.mp4");
    std::fs::write(file, "stand-in").unwrap();
    let (video_b, file) = data.wallpaper("video-b", VIDEO, "b.mp4");
    std::fs::write(file, "stand-in").unwrap();
    let (page, file) = data.wallpaper("page", WEB, "page.html");
    std::fs::write(file, "<html></html>").unwrap();
    let fake_media = example("fake_media");
    let fake_web = example("fake_web");
    let fake_watchdog = example("watchdog_fixture");
    let watchdog_record = data.temp.path().join("watchdog.log");
    let environment: [(&str, &Path); 4] = [
        ("LIVELY_MEDIA_PLAYER", &fake_media),
        ("LIVELY_WEB_PLAYER", &fake_web),
        ("LIVELY_WATCHDOG", &fake_watchdog),
        ("LIVELY_WATCHDOG_RECORD", &watchdog_record),
    ];
    let watchdog_lines = |record: &Path| -> Vec<String> {
        std::fs::read_to_string(record)
            .unwrap_or_default()
            .lines()
            .map(str::to_owned)
            .collect()
    };
    let pids_of = |core: &Core, exe: &str| -> BTreeSet<u32> {
        let mut set = BTreeSet::new();
        for process in core.players(exe) {
            set.insert(process.pid());
            process.release();
        }
        set
    };
    lively_ipc::runtime().unwrap().block_on(async {
        let mut core = Core::start(&data, "CloseVariants", &environment).await;
        let wait_watchdog = |expected: String| {
            let record = watchdog_record.clone();
            async move {
                until(&format!("watchdog {expected}"), || {
                    watchdog_lines(&record).iter().any(|line| line == &expected)
                })
                .await;
            }
        };
        async fn spawn_one(
            core: &mut Core,
            folder: &str,
            display: i32,
            exe: &str,
            before: &BTreeSet<u32>,
        ) -> u32 {
            core.set(folder, display).await.unwrap();
            let expected_count = before.len() + 1;
            let mut found = None;
            for process in core.wait_players(exe, expected_count).await {
                let pid = process.pid();
                process.release();
                if !before.contains(&pid) {
                    found = Some(pid);
                }
            }
            found.expect("new player PID")
        }

        // Fill all three displays and record each player's exact PID and ADD receipt.
        let pid_d1 = spawn_one(&mut core, &video_a, 1, "fake_media.exe", &BTreeSet::new()).await;
        let pid_d2 = spawn_one(
            &mut core,
            &video_b,
            2,
            "fake_media.exe",
            &BTreeSet::from([pid_d1]),
        )
        .await;
        let pid_web = spawn_one(&mut core, &page, 3, "fake_web.exe", &BTreeSet::new()).await;
        core.wait_running(3).await;
        assert_eq!(
            core.running().await,
            ["virtual-1", "virtual-2", "virtual-3"]
        );
        for pid in [pid_d1, pid_d2, pid_web] {
            wait_watchdog(format!("ADD {pid}")).await;
        }

        async fn wait_count(core: &Core, exe: &str, count: usize) {
            for process in core.wait_players(exe, count).await {
                process.release();
            }
        }

        // 1. By display: display 1's media player closes and is removed from the watchdog.
        core.close(1).await.unwrap();
        core.wait_running(2).await;
        assert_eq!(core.running().await, ["virtual-2", "virtual-3"]);
        wait_count(&core, "fake_media.exe", 1).await;
        wait_watchdog(format!("RMV {pid_d1}")).await;
        let lines = watchdog_lines(&watchdog_record);
        assert!(!lines.contains(&format!("RMV {pid_d2}")), "{lines:?}");
        assert!(!lines.contains(&format!("RMV {pid_web}")), "{lines:?}");

        // 2. By type: the web wallpaper closes and its host PID is removed from the watchdog.
        #[allow(deprecated)]
        core.desktop
            .close_wallpaper_category(CloseWallpaperCategoryRequest {
                category: WEB,
                terminate: false,
            })
            .await
            .unwrap();
        core.wait_running(1).await;
        assert_eq!(core.running().await, ["virtual-2"]);
        wait_count(&core, "fake_web.exe", 0).await;
        wait_count(&core, "fake_media.exe", 1).await;
        wait_watchdog(format!("RMV {pid_web}")).await;
        let lines = watchdog_lines(&watchdog_record);
        assert!(!lines.contains(&format!("RMV {pid_d2}")), "{lines:?}");

        // 3. By library item: display 2's video_b closes and is removed; display 1's video_a stays.
        let pid_d1_b = spawn_one(
            &mut core,
            &video_a,
            1,
            "fake_media.exe",
            &BTreeSet::from([pid_d2]),
        )
        .await;
        core.wait_running(2).await;
        wait_watchdog(format!("ADD {pid_d1_b}")).await;
        core.desktop
            .close_wallpaper_library(CloseWallpaperLibraryRequest {
                lively_info_path: video_b.clone(),
                ..Default::default()
            })
            .await
            .unwrap();
        core.wait_running(1).await;
        assert_eq!(core.running().await, ["virtual-1"]);
        wait_count(&core, "fake_media.exe", 1).await;
        wait_watchdog(format!("RMV {pid_d2}")).await;
        let lines = watchdog_lines(&watchdog_record);
        assert!(!lines.contains(&format!("RMV {pid_d1_b}")), "{lines:?}");

        // 4. All at once: re-populate displays 2 and 3, then close every wallpaper and check all RMVs.
        let pid_d2_b = spawn_one(
            &mut core,
            &video_b,
            2,
            "fake_media.exe",
            &BTreeSet::from([pid_d1_b]),
        )
        .await;
        let pid_web_b = spawn_one(&mut core, &page, 3, "fake_web.exe", &BTreeSet::new()).await;
        core.wait_running(3).await;
        assert_eq!(
            pids_of(&core, "fake_media.exe"),
            BTreeSet::from([pid_d1_b, pid_d2_b])
        );
        for pid in [pid_d2_b, pid_web_b] {
            wait_watchdog(format!("ADD {pid}")).await;
        }
        core.desktop
            .close_all_wallpapers(CloseAllWallpapersRequest::default())
            .await
            .unwrap();
        core.wait_running(0).await;
        wait_count(&core, "fake_media.exe", 0).await;
        wait_count(&core, "fake_web.exe", 0).await;
        for pid in [pid_d1_b, pid_d2_b, pid_web_b] {
            wait_watchdog(format!("RMV {pid}")).await;
        }
        core.shut_down().await;
    });
}

#[test]
#[ignore = "starts processes; build the examples and lively-watchdog first"]
// RPC-03, RPC-06, RPC-08 (app theme), RPC-09, RPC-11, RPC-13 (fields), RPC-16, RPC-18, RPC-20,
// RPC-21: every service answers over the pipe, and the streams deliver without polling.
fn services_over_the_pipe() {
    let data = Data::new(2, |settings| {
        settings.video_player = lively_models::LivelyMediaPlayer::wmf;
        settings.audio_volume_global = 40;
    });
    let (folder, file) = data.wallpaper("rich", VIDEO, "rich.mp4");
    std::fs::write(file, "stand-in").unwrap();
    std::fs::write(Path::new(&folder).join("thumb.jpg"), "t").unwrap();
    std::fs::write(Path::new(&folder).join("prev.gif"), "p").unwrap();
    std::fs::write(
        Path::new(&folder).join("LivelyInfo.json"),
        serde_json::json!({"Type":VIDEO,"FileName":"rich.mp4","Thumbnail":"thumb.jpg","Preview":"prev.gif"})
            .to_string(),
    )
    .unwrap();
    std::fs::write(
        Path::new(&folder).join("LivelyProperties.json"),
        r#"{"speed":{"type":"slider","value":1,"min":0,"max":10}}"#,
    )
    .unwrap();
    let record = data.temp.path().join("ui.txt");
    let ui = example("preview_ui");
    let fake = example("fake_media");
    let environment: [(&str, &Path); 3] = [
        ("LIVELY_UI", &ui),
        ("LIVELY_PREVIEW_RECORD", &record),
        ("LIVELY_MEDIA_PLAYER", &fake),
    ];
    lively_ipc::runtime().unwrap().block_on(async {
        let mut core = Core::start(&data, "Services", &environment).await;
        let mut commands = CommandsClient::new(core.channel());
        let mut settings = UserSettingsClient::new(core.channel());
        let mut screens = DisplayManagerClient::new(core.channel());
        let mut updates = AppUpdaterClient::new(core.channel());

        // RPC-11: where the program is, its version, and that the desktop layer is up.
        let stats = core.desktop.get_core_stats(()).await.unwrap().into_inner();
        assert_eq!(
            Path::new(&stats.base_directory),
            Path::new(env!("CARGO_BIN_EXE_Lively")).parent().unwrap()
        );
        assert_eq!(stats.assembly_version, lively_models::default_app_version());
        assert!(stats.is_core_initialized);

        // RPC-03: the UI commands. The first start, a second show goes to the same process,
        // a restart is a new process, restart with arguments passes them on, and close ends it.
        commands.show_ui(()).await.unwrap();
        until("the UI started", || starts(&record).len() == 1).await;
        commands.show_ui(()).await.unwrap();
        until("the UI was asked forward", || {
            ui_lines(&record).iter().any(|line| line == "WM SHOW")
        })
        .await;
        assert_eq!(starts(&record).len(), 1);
        commands.save_rect_ui(()).await.unwrap();
        commands.restart_ui(()).await.unwrap();
        until("the UI restarted", || starts(&record).len() == 2).await;
        commands
            .restart_ui_with_args(RestartRequest {
                start_args: "--menu library".into(),
            })
            .await
            .unwrap();
        until("the UI restarted with arguments", || {
            starts(&record)
                .iter()
                .any(|s| s.ends_with("--menu library"))
        })
        .await;
        let processes = core.wait_players(UI, 1).await;
        commands.close_ui(()).await.unwrap();
        for process in processes {
            assert!(process.exited(10_000), "the UI was not closed");
            process.release();
        }
        // An automation command is the command line a second launch forwards.
        commands
            .automation_command(lively_ipc::commands::AutomationCommandRequest {
                args: vec!["app".into(), "--volume".into(), "+5".into()],
            })
            .await
            .unwrap();
        assert_eq!(
            settings
                .get_settings(())
                .await
                .unwrap()
                .into_inner()
                .audio_volume_global,
            45
        );

        // RPC-06: the screens, their joint bounds, and the stream that follows a change.
        let mut changed = screens
            .subscribe_display_changed(())
            .await
            .unwrap()
            .into_inner();
        let all = screens.get_screens(()).await.unwrap().into_inner().screens;
        assert_eq!(all.len(), 2);
        let bounds = screens
            .get_virtual_screen_bounds(())
            .await
            .unwrap()
            .into_inner();
        let widest = all
            .iter()
            .map(|s| s.bounds.unwrap().x + s.bounds.unwrap().width);
        assert_eq!(bounds.width, widest.max().unwrap());

        // RPC-09 and RPC-08: a display that is not there becomes the primary one; a new
        // application theme restarts the UI.
        let mut wanted = settings.get_settings(()).await.unwrap().into_inner();
        wanted.selected_display = Some(lively_ipc::settings::GetScreensResponse {
            device_id: "gone".into(),
            ..Default::default()
        });
        wanted.application_theme = wanted.application_theme % 2 + 1;
        let taskbar_color = lively_models::TaskbarTheme::color.0;
        wanted.system_taskbar_theme = taskbar_color;
        commands.show_ui(()).await.unwrap();
        let before = starts(&record).len();
        settings.set_settings(wanted).await.unwrap();
        let after = settings.get_settings(()).await.unwrap().into_inner();
        let primary = all.iter().find(|s| s.is_primary).unwrap();
        assert_eq!(after.selected_display.unwrap().device_id, primary.device_id);
        let saved: serde_json::Value =
            lively_common::JsonStorage::load(data.temp.path().join("Settings.json")).unwrap();
        assert_eq!(after.system_taskbar_theme, taskbar_color);
        assert_eq!(saved["SystemTaskbarTheme"], taskbar_color);
        assert_eq!(
            saved["SelectedDisplay"]["DeviceId"],
            serde_json::json!(primary.device_id)
        );
        until("the UI restarted for the theme", || {
            starts(&record).len() > before
        })
        .await;

        // RPC-16 and RPC-13: a change is announced, and the wallpaper is described.
        let mut wallpaper_changes = core
            .desktop
            .subscribe_wallpaper_changed(())
            .await
            .unwrap()
            .into_inner();
        core.set(&folder, 1).await.unwrap();
        next(&mut wallpaper_changes, "wallpaper set").await;
        let mut listed = core.desktop.get_wallpapers(()).await.unwrap().into_inner();
        let item = next(&mut listed, "the running wallpaper").await;
        assert_eq!(Path::new(&item.lively_info_path), Path::new(&folder));
        assert_eq!(item.screen.as_ref().unwrap().device_id, primary.device_id);
        assert!(item.thumbnail_path.ends_with("thumb.jpg"), "{item:?}");
        assert!(item.preview_path.ends_with("prev.gif"), "{item:?}");
        assert!(
            Path::new(&item.property_copy_path).is_file()
                && item.property_copy_path.contains("SaveData"),
            "{item:?}"
        );
        assert_eq!(item.category, VIDEO);

        // RPC-18: a message for one display reaches that player, and an empty display id all.
        core.set(&folder, 2).await.unwrap();
        core.message(r#"{"Type":9,"Volume":12}"#).await;
        let log = Path::new(&folder).join("rich.mp4.log");
        until("the volume reached both players", || {
            std::fs::read_to_string(&log)
                .unwrap_or_default()
                .lines()
                .filter(|line| line.contains(r#""Volume":12"#))
                .count()
                >= 2
        })
        .await;

        // RPC-16: closing is announced as well.
        core.desktop
            .close_wallpaper_monitor(CloseWallpaperMonitorRequest {
                monitor_id: "virtual-2".into(),
                ..Default::default()
            })
            .await
            .unwrap();
        next(&mut wallpaper_changes, "wallpaper closed").await;
        core.desktop
            .close_wallpaper_library(CloseWallpaperLibraryRequest {
                lively_info_path: folder.clone(),
                ..Default::default()
            })
            .await
            .unwrap();
        core.wait_running(0).await;
        core.wait_players(PLAYER, 0).await;
        // RPC-15: and all of them at once.
        core.set(&folder, 1).await.unwrap();
        core.set(&folder, 2).await.unwrap();
        core.wait_running(2).await;
        core.desktop
            .close_all_wallpapers(CloseAllWallpapersRequest::default())
            .await
            .unwrap();
        core.wait_running(0).await;
        core.wait_players(PLAYER, 0).await;

        // RPC-16, UI-09: replacing a wallpaper is one change, told when the new one is up on
        // every display, also with a copy on each.
        let mut changes = core
            .desktop
            .subscribe_wallpaper_changed(())
            .await
            .unwrap()
            .into_inner();
        for (arrangement, shown) in [
            (lively_models::WallpaperArrangement::per, 1),
            (lively_models::WallpaperArrangement::duplicate, 2),
        ] {
            let mut wanted = settings.get_settings(()).await.unwrap().into_inner();
            wanted.wallpaper_arrangement = arrangement.0;
            settings.set_settings(wanted).await.unwrap();
            for step in ["first", "replaced"] {
                core.set(&folder, 1).await.unwrap();
                next(&mut changes, step).await;
                let mut listed = core.desktop.get_wallpapers(()).await.unwrap().into_inner();
                let mut count = 0;
                while listed.message().await.unwrap().is_some() {
                    count += 1;
                }
                assert_eq!(count, shown, "{step}");
                let more = tokio::time::timeout(Duration::from_millis(300), changes.message());
                assert!(more.await.is_err(), "{step}: told twice");
            }
            core.desktop
                .close_all_wallpapers(CloseAllWallpapersRequest::default())
                .await
                .unwrap();
            core.wait_running(0).await;
            next(&mut changes, "all closed").await;
        }
        let mut wanted = settings.get_settings(()).await.unwrap().into_inner();
        wanted.wallpaper_arrangement = lively_models::WallpaperArrangement::per.0;
        settings.set_settings(wanted).await.unwrap();
        core.wait_players(PLAYER, 0).await;
        // DISP-12 and RPC-06 again: with the second display selected, removing it reaches the
        // subscriber, GetScreens follows, and the selection falls back to the primary display.
        let mut wanted = settings.get_settings(()).await.unwrap().into_inner();
        let second = all.iter().find(|s| !s.is_primary).unwrap();
        wanted.selected_display = Some(lively_ipc::settings::GetScreensResponse {
            device_id: second.device_id.clone(),
            index: second.index,
            ..Default::default()
        });
        settings.set_settings(wanted).await.unwrap();
        assert_eq!(
            settings
                .get_settings(())
                .await
                .unwrap()
                .into_inner()
                .selected_display
                .unwrap()
                .device_id,
            second.device_id
        );
        data.set_displays(1);
        core.displays_changed();
        next(&mut changed, "display change").await;
        assert_eq!(
            settings
                .get_settings(())
                .await
                .unwrap()
                .into_inner()
                .selected_display
                .unwrap()
                .device_id,
            primary.device_id
        );
        let saved: serde_json::Value =
            lively_common::JsonStorage::load(data.temp.path().join("Settings.json")).unwrap();
        assert_eq!(
            saved["SelectedDisplay"]["DeviceId"],
            serde_json::json!(primary.device_id)
        );
        assert_eq!(
            screens
                .get_screens(())
                .await
                .unwrap()
                .into_inner()
                .screens
                .len(),
            1
        );

        // RPC-20: the update service of a fork with no release feed (as the tests run): the
        // status is "not checked", a request that needs the feed is refused with that reason,
        // and the subscribers are told after each check.
        let mut checked = updates
            .subscribe_update_checked(())
            .await
            .unwrap()
            .into_inner();
        assert_eq!(
            updates
                .get_update_status(())
                .await
                .unwrap()
                .into_inner()
                .status,
            3
        );
        // A build that never checks answers the check and leaves the status as it was.
        updates.check_update(()).await.unwrap();
        assert_eq!(
            updates
                .get_update_status(())
                .await
                .unwrap()
                .into_inner()
                .status,
            3
        );
        next(&mut checked, "update checked").await;
        let refused = updates
            .switch_release_channel(SwitchReleaseChannelRequest { channel: 1 })
            .await
            .unwrap_err();
        assert!(
            refused.message().contains("no update repository"),
            "{refused}"
        );
        next(&mut checked, "channel switched").await;
        // UPD-08: a switch to the channel already in use is ignored, so it needs no
        // repository and starts no download; an unknown channel is refused.
        updates
            .switch_release_channel(SwitchReleaseChannelRequest { channel: 0 })
            .await
            .unwrap();
        updates
            .switch_release_channel(SwitchReleaseChannelRequest { channel: 7 })
            .await
            .unwrap_err();
        let refused = updates
            .get_latest_release(GetLatestReleaseRequest { channel: 0 })
            .await
            .unwrap_err();
        assert!(
            refused.message().contains("no update repository"),
            "{refused}"
        );
        // Nothing was found, so starting an update does nothing.
        updates.start_update(()).await.unwrap();
        core.shut_down().await;
    });
}
