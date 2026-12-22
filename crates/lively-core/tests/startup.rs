//! What a start prepares: the folders, the log and the library, in a private data folder.
#![cfg(windows)]
mod support;

use std::{path::Path, time::Duration};
use support::harness::{Core, Data};

/// The paths the core uses for a folder given with `--data-dir`.
fn paths(root: &Path) -> lively_common::CommonPaths {
    lively_common::identity::Profile::resolve(Some(root))
        .unwrap()
        .paths()
}

async fn wait_for_launch(media: &Path) {
    let args = media.with_extension("mp4.args");
    tokio::time::timeout(Duration::from_secs(15), async {
        while !args.is_file() {
            tokio::time::sleep(Duration::from_millis(30)).await;
        }
    })
    .await
    .unwrap_or_else(|_| panic!("the player did not open {}", media.display()));
}

#[test]
#[ignore = "starts the core; build the examples and lively-watchdog first"]
fn restores_a_full_upstream_layout_by_device_interface_id() {
    let data = Data::new(2, |settings| {
        settings.video_player = lively_models::LivelyMediaPlayer::wmf;
        settings.wallpaper_arrangement = lively_models::WallpaperArrangement::per;
    });
    let (folder, media) = data.wallpaper("upstream", 7, "upstream.mp4");
    std::fs::write(&media, "stand-in").unwrap();
    let device_id = r"\\?\DISPLAY#TEST0001#5&abc&0&UID256#{e6f07b5f-ee97-4a90-b076-33f57bf4eaa7}";
    let layout = serde_json::json!([{
        "LivelyScreen": {
            "DeviceId": device_id, "DeviceName": r"\\.\DISPLAY1", "DisplayName": "Test Monitor",
            "HMonitor": {"value": 131227}, "Index": 1, "IsPrimary": true,
            "Bounds": "-1920, 0, 1920, 1080", "WorkingArea": "-1920, 0, 1920, 1040"
        },
        "LivelyInfoPath": folder
    }]);
    lively_common::JsonStorage::store(&paths(data.temp.path()).wallpaper_layout_path, &layout)
        .unwrap();
    // The first live display matches the old position, name, handle and index.
    // Only the second live display has the saved monitor's interface id.
    let displays = serde_json::json!([
        {
            "DeviceId": "decoy", "DeviceName": r"\\.\DISPLAY1", "DisplayName": "Test Monitor",
            "HMonitor": {"value": 131227}, "Index": 1, "IsPrimary": true,
            "Bounds": "-1920, 0, 1920, 1080", "WorkingArea": "-1920, 0, 1920, 1040"
        },
        {
            "DeviceId": device_id, "DeviceName": r"\\.\DISPLAY2", "DisplayName": "Test Monitor",
            "HMonitor": {"value": 131228}, "Index": 2, "IsPrimary": false,
            "Bounds": "0, 0, 320, 240", "WorkingArea": "0, 0, 320, 224"
        }
    ]);
    lively_common::JsonStorage::store(data.temp.path().join("displays.json"), &displays).unwrap();
    let fake = support::harness::example("fake_media");
    lively_ipc::runtime().unwrap().block_on(async {
        let mut core =
            Core::start(&data, "UpstreamLayout", &[("LIVELY_MEDIA_PLAYER", &fake)]).await;
        core.wait_running(1).await;
        assert_eq!(core.running().await, [device_id]);
        wait_for_launch(&media).await;
        core.shut_down().await;
    });
}

#[test]
#[ignore = "starts processes; build the examples and lively-watchdog first"]
// DISP-17: a broken entry does not stop startup and a disconnected display can return.
fn restores_readable_layout_entries_and_waits_for_missing_display() {
    let data = Data::new(2, |settings| {
        settings.video_player = lively_models::LivelyMediaPlayer::wmf;
        settings.wallpaper_arrangement = lively_models::WallpaperArrangement::per;
    });
    let (good, good_media) = data.wallpaper("good", 7, "good.mp4");
    let (disconnected, missing_media) = data.wallpaper("disconnected", 7, "disconnected.mp4");
    for file in [&good_media, &missing_media] {
        std::fs::write(file, "stand-in").unwrap();
    }
    let broken = data.temp.path().join("wallpaper-entry");
    std::fs::write(&broken, "a file cannot contain a wallpaper directory").unwrap();
    let broken = broken.join("unreadable");
    let paths = paths(data.temp.path());
    // Try the broken folder first so an early return would also lose the good wallpaper.
    let layout = serde_json::json!([
        {"LivelyScreen":{"DeviceId":"virtual-2"}, "LivelyInfoPath":broken},
        {"LivelyScreen":{"DeviceId":"virtual-1"}, "LivelyInfoPath":good},
        {"LivelyScreen":{"DeviceId":"virtual-3"}, "LivelyInfoPath":disconnected}
    ]);
    lively_common::JsonStorage::store(&paths.wallpaper_layout_path, &layout).unwrap();
    let fake = support::harness::example("fake_media");
    lively_ipc::runtime().unwrap().block_on(async {
        let mut core = Core::start(&data, "RestoreMixed", &[("LIVELY_MEDIA_PLAYER", &fake)]).await;
        core.wait_running(1).await;
        assert_eq!(core.running().await, ["virtual-1"]);
        wait_for_launch(&good_media).await;
        assert!(!missing_media.with_extension("mp4.args").exists());

        data.set_displays(3);
        core.displays_changed();
        core.wait_running(2).await;
        assert_eq!(core.running().await, ["virtual-1", "virtual-3"]);
        wait_for_launch(&missing_media).await;
        core.shut_down().await;
    });
    let log = std::fs::read_dir(paths.log_dir)
        .unwrap()
        .map(|entry| std::fs::read_to_string(entry.unwrap().path()).unwrap())
        .collect::<Vec<_>>()
        .join("\n");
    assert!(
        log.lines()
            .any(|line| line.contains("restore failed:")
                && line.contains(&*broken.to_string_lossy())),
        "startup did not report the unreadable layout entry"
    );
}

#[test]
#[ignore = "starts the core; build lively-watchdog first"]
// START-08, START-09, START-26, START-27, START-28: a start empties the temporary folders,
// creates the missing ones and the library folders, and writes a dated log that begins with
// the system record.
fn start_prepares_folders_and_log() {
    let data = Data::new(1, |_| {});
    let paths = paths(data.temp.path());
    let seeded = [
        paths.temp_dir.join("old/leftover.txt"),
        paths.theme_cache_dir.join("cached.css"),
        paths.cef_root_cache_dir.join("Default/cache.bin"),
        paths.screenshot_dir.join("shot.jpg"),
    ];
    for file in &seeded {
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(file, "stale").unwrap();
    }
    let library = data.temp.path().join("Library");
    lively_ipc::runtime().unwrap().block_on(async {
        let core = Core::start(&data, "Folders", &[]).await;
        core.shut_down().await;
    });
    for file in &seeded {
        assert!(!file.exists(), "{} was kept", file.display());
        assert!(file.parent().unwrap().is_dir() || !file.parent().unwrap().exists());
    }
    for folder in [
        &paths.app_data_dir,
        &paths.log_dir,
        &paths.theme_dir,
        &paths.temp_dir,
        &paths.temp_cef_dir,
        &paths.temp_video_dir,
        &paths.theme_cache_dir,
        &paths.temp_webview2_dir,
        &paths.screenshot_dir,
        &paths.cef_root_cache_dir,
    ] {
        assert!(folder.is_dir(), "{} was not created", folder.display());
    }
    for part in ["wallpapers", "SaveData/wptmp", "SaveData/wpdata"] {
        assert!(library.join(part).is_dir(), "{part} was not created");
    }
    // The log is `yyyyMMdd_HHmmss.txt`, and its first record is the system record.
    let logs: Vec<_> = std::fs::read_dir(&paths.log_dir)
        .unwrap()
        .flatten()
        .map(|entry| entry.path())
        .collect();
    assert_eq!(logs.len(), 1, "{logs:?}");
    let name = logs[0].file_name().unwrap().to_string_lossy().into_owned();
    let stem = name.strip_suffix(".txt").expect("a .txt file");
    let (date, time) = stem.split_once('_').expect("date_time");
    assert!(
        date.len() == 8 && time.len() == 6 && stem.chars().all(|c| c.is_ascii_digit() || c == '_'),
        "{name}"
    );
    let log = std::fs::read_to_string(&logs[0]).unwrap();
    let head: String = log.lines().take(12).collect::<Vec<_>>().join("\n");
    for part in [
        "Lively v",
        "x64",
        "desktop-native",
        "OS: Microsoft Windows",
        "CPU:",
        "GPU:",
    ] {
        assert!(
            head.contains(part),
            "{part:?} is not in the first lines: {head}"
        );
    }
    // The culture sits on the version line, as `en-US`.
    let version_line = head.lines().find(|line| line.contains("Lively v")).unwrap();
    assert!(
        version_line.split_whitespace().any(|word| word.len() >= 4
            && word.contains('-')
            && word.chars().next().unwrap().is_ascii_lowercase()),
        "{version_line}"
    );
}

#[test]
#[ignore = "starts the core; build lively-watchdog first"]
// START-29: a library folder that cannot be made falls back to `Library` and is saved.
fn unusable_library_falls_back_and_is_saved() {
    let blocked = tempfile::NamedTempFile::new().unwrap();
    let wanted = blocked.path().join("below-a-file");
    let data = Data::new(1, |settings| {
        settings.wallpaper_dir = Some(wanted.to_string_lossy().into_owned());
    });
    lively_ipc::runtime().unwrap().block_on(async {
        let core = Core::start(&data, "Fallback", &[]).await;
        core.shut_down().await;
    });
    let saved: serde_json::Value =
        lively_common::JsonStorage::load(data.temp.path().join("Settings.json")).unwrap();
    let library = Path::new(saved["WallpaperDir"].as_str().unwrap());
    assert_eq!(library, data.temp.path().join("Library"));
    assert!(library.join("SaveData/wpdata").is_dir());
    assert!(!wanted.exists());
}

#[test]
#[ignore = "starts the core; build the examples and lively-watchdog first"]
// FIRST-27: a property copy an earlier version left under `SaveData\wpdata` is the one the
// player is told to read, and it is not overwritten; a display without one gets a fresh copy.
fn existing_property_copies_are_picked_up() {
    let data = Data::new(2, |_| {});
    let (folder, _) = data.wallpaper("seeded", 1, "index.html");
    let folder = Path::new(&folder);
    std::fs::write(folder.join("index.html"), "<html></html>").unwrap();
    std::fs::write(
        folder.join("LivelyProperties.json"),
        r#"{"speed":{"type":"slider","value":1}}"#,
    )
    .unwrap();
    let saved = data.temp.path().join("Library/SaveData/wpdata/seeded");
    std::fs::create_dir_all(saved.join("1")).unwrap();
    let old = saved.join("1/LivelyProperties.json");
    let custom = r#"{"speed":{"type":"slider","value":9},"Kept":{"type":"label"}}"#;
    std::fs::write(&old, custom).unwrap();
    let record = data.temp.path().join("create.log");
    let fake = support::harness::example("fake_web");
    lively_ipc::runtime().unwrap().block_on(async {
        let mut core = Core::start(
            &data,
            "Seeded",
            &[
                ("LIVELY_WEB_PLAYER", &fake),
                ("LIVELY_FAKE_WEB_RECORD", &record),
            ],
        )
        .await;
        core.set(&folder.to_string_lossy(), 1).await.unwrap();
        core.set(&folder.to_string_lossy(), 2).await.unwrap();
        core.wait_running(2).await;
        core.shut_down().await;
    });
    let created: Vec<serde_json::Value> = std::fs::read_to_string(&record)
        .unwrap()
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect();
    let property = |display: &str| {
        created
            .iter()
            .find(|c| {
                c.pointer("/create/wallpaper_display")
                    .is_some_and(|d| d.as_str().is_some_and(|d| d.ends_with(display)))
            })
            .and_then(|c| c.pointer("/create/wallpaper_property"))
            .and_then(|p| p.as_str())
            .map(std::path::PathBuf::from)
            .unwrap_or_else(|| panic!("no create message for display {display}: {created:?}"))
    };
    assert_eq!(property("1"), old);
    assert_eq!(std::fs::read_to_string(&old).unwrap(), custom);
    let fresh = property("2");
    assert_eq!(fresh, saved.join("2/LivelyProperties.json"));
    assert!(
        std::fs::read_to_string(fresh)
            .unwrap()
            .contains(r#""value":1"#)
    );
}

#[test]
#[ignore = "starts the core; build lively-watchdog first"]
// FIRST-01: on first run with an empty data directory and staged bundle, the splash window
// opens while bundled content is installed and closes once installation completes.
fn first_run_shows_and_closes_splash_while_installing_bundle() {
    use std::time::Instant;
    use windows::{
        Win32::{Foundation::*, UI::WindowsAndMessaging::*},
        core::BOOL,
    };

    fn splash_windows_for(pid: u32) -> Vec<HWND> {
        unsafe extern "system" fn collect(hwnd: HWND, lparam: LPARAM) -> BOOL {
            // SAFETY: pointer to `(u32, Vec<HWND>)` lives for the EnumWindows call.
            let state = unsafe { &mut *(lparam.0 as *mut (u32, Vec<HWND>)) };
            let mut owner = 0u32;
            // SAFETY: plain window metadata queries.
            unsafe {
                GetWindowThreadProcessId(hwnd, Some(&mut owner));
                if owner == state.0 && IsWindowVisible(hwnd).as_bool() {
                    let mut buf = [0u16; 256];
                    let len = GetWindowTextW(hwnd, &mut buf) as usize;
                    let text = String::from_utf16_lossy(&buf[..len]);
                    if text == "SplashWindow" {
                        state.1.push(hwnd);
                    }
                }
            }
            BOOL(1)
        }
        let mut state = (pid, Vec::new());
        // SAFETY: callback only accesses `state` during this synchronous enumeration.
        unsafe {
            let _ = EnumWindows(Some(collect), LPARAM(&mut state as *mut _ as isize));
        }
        state.1
    }

    let root = tempfile::tempdir().unwrap();
    let data_dir = root.path().join("empty-data");
    std::fs::create_dir_all(&data_dir).unwrap();

    // Stage a minimal valid wallpaper bundle under `<bundle_root>/bundle/wallpapers/1.zip`.
    let bundle_root = root.path().join("staged-app");
    let source = root.path().join("bundle-src");
    std::fs::create_dir_all(source.join("sample_wp")).unwrap();
    std::fs::write(
        source.join("sample_wp/LivelyInfo.json"),
        r#"{"Title":"Bundled Sample","Type":1,"FileName":"index.html"}"#,
    )
    .unwrap();
    std::fs::write(source.join("sample_wp/index.html"), "<html></html>").unwrap();
    let wp_bundle_dir = bundle_root.join("bundle/wallpapers");
    std::fs::create_dir_all(&wp_bundle_dir).unwrap();
    lively_common::archive::create_from_folders(&wp_bundle_dir.join("1.zip"), &[source]).unwrap();

    let displays_file = root.path().join("displays.json");
    lively_common::JsonStorage::store(
        &displays_file,
        &vec![lively_models::DisplayMonitor {
            device_id: Some("virtual-1".into()),
            index: 1,
            is_primary: true,
            bounds: lively_models::Rectangle::new(0, 0, 320, 240),
            ..Default::default()
        }],
    )
    .unwrap();

    let pipe = format!(r"\\.\pipe\LivelyRust.FirstRunSplash.{}", std::process::id());
    let executable = Path::new(env!("CARGO_BIN_EXE_Lively"));
    let mut cmd = std::process::Command::new(executable);
    if let Some(watchdog) = support::harness::find_watchdog() {
        cmd.env("LIVELY_WATCHDOG", watchdog);
    }
    cmd.env("LIVELY_TEST_BUNDLE_DIR", &bundle_root)
        .env("LIVELY_TEST_SPLASH", "600")
        .args(["--no-desktop", "--ipc-pipe", &pipe, "--data-dir"])
        .arg(&data_dir)
        .arg("--virtual-displays")
        .arg(&displays_file);

    let mut child = cmd.spawn().unwrap();
    let pid = child.id();

    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        // Observe the splash window while bundle extraction is active.
        let deadline = Instant::now() + Duration::from_secs(10);
        let mut seen_splash = None;
        while Instant::now() < deadline {
            if let Some(&hwnd) = splash_windows_for(pid).first() {
                seen_splash = Some(hwnd);
                break;
            }
            std::thread::sleep(Duration::from_millis(15));
        }
        let splash_hwnd =
            seen_splash.expect("splash window did not open while installing first-run bundle");
        // UI-62: as large as upstream's on this display, above other windows, no taskbar button.
        // SAFETY: read-only queries of a window that stays for at least the installation.
        unsafe {
            let style = GetWindowLongPtrW(splash_hwnd, GWL_EXSTYLE) as u32;
            let wanted = WS_EX_TOPMOST | WS_EX_LAYERED | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE;
            assert_eq!(style & wanted.0, wanted.0);
            let mut area = RECT::default();
            GetWindowRect(splash_hwnd, &mut area).unwrap();
            assert_eq!(area.right - area.left, area.bottom - area.top);
            assert!(area.right - area.left >= 300, "{area:?}");
        }

        // Once the core finishes first-run installation, its RPC pipe accepts calls and the
        // splash window fades out.
        lively_ipc::runtime().unwrap().block_on(async {
            let channel = lively_ipc::connect(&pipe, Duration::from_secs(20))
                .await
                .unwrap();
            let mut desktop = lively_ipc::WinDesktopCoreClient::new(channel.clone());
            // Round-trip an RPC call to guarantee the main loop has passed first_run_or_update.
            let stats = desktop.get_core_stats(()).await.unwrap().into_inner();
            assert!(stats.is_core_initialized);
            let deadline = Instant::now() + Duration::from_secs(5);
            // The handle itself: a window that is being destroyed is hidden first.
            // SAFETY: read-only handle validity check.
            while unsafe { IsWindow(Some(splash_hwnd)) }.as_bool() {
                assert!(
                    Instant::now() < deadline,
                    "splash HWND was not destroyed after installation completed"
                );
                tokio::time::sleep(Duration::from_millis(20)).await;
            }
            let mut commands = lively_ipc::CommandsClient::new(channel);
            let _ = commands.shut_down(()).await;
        });

        let saved: lively_models::SettingsModel =
            lively_common::JsonStorage::load(data_dir.join("Settings.json")).unwrap();
        assert_eq!(saved.wallpaper_bundle_version, 1);
        assert!(
            data_dir
                .join("Library/wallpapers")
                .read_dir()
                .unwrap()
                .next()
                .is_some(),
            "bundled wallpaper was not extracted"
        );
    }));

    if let Err(payload) = result {
        let _ = child.kill();
        let _ = child.wait();
        std::panic::resume_unwind(payload);
    }
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        if let Some(status) = child.try_wait().unwrap() {
            assert!(status.success(), "core shut down with {status}");
            break;
        }
        if Instant::now() >= deadline {
            let _ = child.kill();
            let _ = child.wait();
            panic!("core did not shut down after bundle installation");
        }
        std::thread::sleep(Duration::from_millis(15));
    }
}
