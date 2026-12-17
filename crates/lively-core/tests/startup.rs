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
