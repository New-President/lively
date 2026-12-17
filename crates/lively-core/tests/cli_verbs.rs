//! Command-line verbs against a private core with the stand-in media player.
#![cfg(windows)]
mod support;

use serde_json::{Value, json};
use std::{
    path::Path,
    time::{Duration, Instant},
};
use support::{
    Pinned,
    harness::{Core, Data, example},
};

const VIDEO: i32 = 7;
const PLAYER: &str = "fake_media.exe";

/// Commands received by every stand-in player whose media is named `<name>.mp4`.
fn commands(folder: &Path, name: &str) -> Vec<Value> {
    std::fs::read_to_string(folder.join(format!("{name}.mp4.log")))
        .unwrap_or_default()
        .lines()
        .filter_map(|line| serde_json::from_str(line.split_once(' ')?.1).ok())
        .collect()
}

async fn until(what: &str, mut condition: impl FnMut() -> bool) {
    let deadline = Instant::now() + Duration::from_secs(15);
    while !condition() {
        assert!(Instant::now() < deadline, "{what}");
        tokio::time::sleep(Duration::from_millis(30)).await;
    }
}

/// The library folder each display shows.
async fn shown(core: &mut Core) -> Vec<String> {
    let mut stream = core.desktop.get_wallpapers(()).await.unwrap().into_inner();
    let mut shown = Vec::new();
    while let Some(wallpaper) = stream.message().await.unwrap() {
        let folder = Path::new(&wallpaper.lively_info_path);
        shown.push((
            wallpaper.screen.unwrap().device_id,
            folder.file_name().unwrap().to_string_lossy().into_owned(),
        ));
    }
    shown.sort();
    shown.into_iter().map(|(_, folder)| folder).collect()
}

#[test]
#[ignore = "starts processes; build the examples and lively-watchdog first"]
// CLI: setwp, closewp, setprop, screenshot, app volume/play/layout/shutdown.
fn command_line_verbs() {
    let data = Data::new(2, |settings| {
        settings.video_player = lively_models::LivelyMediaPlayer::wmf;
        settings.picture_player = lively_models::LivelyPicturePlayer::wmf;
        settings.audio_volume_global = 40;
    });
    let (first, file) = data.wallpaper("first", VIDEO, "first.mp4");
    std::fs::write(file, "stand-in").unwrap();
    std::fs::write(
        Path::new(&first).join("LivelyProperties.json"),
        json!({
            "speed": {"type": "slider", "value": 1, "min": 0, "max": 10},
            "pick": {"type": "folderDropdown", "folder": "images", "value": "a.jpg"}
        })
        .to_string(),
    )
    .unwrap();
    let (second, file) = data.wallpaper("second", VIDEO, "second.mp4");
    std::fs::write(file, "stand-in").unwrap();
    // A loose media file, outside the library. Importing needs a real picture for its
    // thumbnail.
    let loose = data.temp.path().join("loose.png");
    image::RgbImage::from_pixel(64, 64, image::Rgb([0, 255, 0]))
        .save(&loose)
        .unwrap();
    let property = data
        .temp
        .path()
        .join("Library/SaveData/wpdata/first/1/LivelyProperties.json");
    let fake = example("fake_media");
    lively_ipc::runtime().unwrap().block_on(async {
        let mut core = Core::start(&data, "Cli", &[("LIVELY_MEDIA_PLAYER", &fake)]).await;
        core.command(&["setwp", "--file", &first]).await.unwrap();
        core.command(&["setwp", "--file", &second, "--monitor", "2"])
            .await
            .unwrap();
        assert_eq!(shown(&mut core).await, ["first", "second"]);
        // A display that does not exist: nothing happens.
        core.command(&["setwp", "--file", &second, "--monitor", "7"])
            .await
            .unwrap();
        assert_eq!(shown(&mut core).await, ["first", "second"]);

        core.command(&["setprop", "--property", "speed=++3"])
            .await
            .unwrap();
        core.command(&["setprop", "--property", "pick=b.jpg"])
            .await
            .unwrap();
        core.command(&["setprop", "--property", "missing=1"])
            .await
            .unwrap();
        until("property messages", || {
            let received = commands(Path::new(&first), "first");
            received
                .iter()
                .any(|c| c["Type"] == 12 && c["Value"] == 4.0)
                && received
                    .iter()
                    .any(|c| c["Type"] == 15 && c["Value"] == r"images\b.jpg")
        })
        .await;
        let stored: Value = lively_common::JsonStorage::load(&property).unwrap();
        assert_eq!(stored["speed"]["value"], 4.0);
        assert_eq!(stored["pick"]["value"], "b.jpg");
        core.command(&["setprop", "--property", "lively_default_settings_reload=1"])
            .await
            .unwrap();
        let stored: Value = lively_common::JsonStorage::load(&property).unwrap();
        assert_eq!(stored["speed"]["value"], 1);

        core.command(&["--volume", "+15"]).await.unwrap();
        core.command(&["--play", "false"]).await.unwrap();
        until("volume and pause", || {
            let received = commands(Path::new(&first), "first");
            received.iter().any(|c| c["Type"] == 9 && c["Volume"] == 55)
                && received.iter().any(|c| c["Type"] == 7)
        })
        .await;

        // The reply comes after the capture is on disk.
        let shot = data.temp.path().join("shot");
        core.command(&["screenshot", "--file", &shot.to_string_lossy()])
            .await
            .unwrap();
        assert!(data.temp.path().join("shot.jpg").is_file());

        core.command(&["closewp", "--monitor", "2"]).await.unwrap();
        assert_eq!(shown(&mut core).await, ["first"]);
        core.wait_players(PLAYER, 1)
            .await
            .into_iter()
            .for_each(Pinned::release);

        // Random avoids what the display shows now.
        core.command(&["setwp", "--file", "random", "--monitor", "1"])
            .await
            .unwrap();
        assert_eq!(shown(&mut core).await, ["second"]);
        let old = core.wait_players(PLAYER, 1).await.remove(0);
        core.command(&["setwp", "--file", "reload"]).await.unwrap();
        let old_gone = old.exited(0);
        assert_eq!(shown(&mut core).await, ["second"]);
        let new = core.wait_players(PLAYER, 1).await.remove(0);
        assert_ne!(old.pid(), new.pid(), "reload kept the old player");
        assert!(old_gone, "reload replied before the old player exited");
        old.release();
        new.release();

        core.command(&["setwp", "--file", &loose.to_string_lossy()])
            .await
            .unwrap();
        let imported = shown(&mut core).await;
        assert_eq!(imported.len(), 1);
        assert!(
            data.temp
                .path()
                .join("Library/SaveData/wptmp")
                .join(&imported[0])
                .join("loose.png")
                .is_file(),
            "{imported:?}"
        );

        let settings = data.temp.path().join("Settings.json");
        let saved: lively_models::SettingsModel =
            lively_common::JsonStorage::load(&settings).unwrap();
        // Command-line changes are temporary.
        assert_eq!(saved.audio_volume_global, 40);
        core.command(&["--layout", "span"]).await.unwrap();
        core.wait_running(0).await;
        core.wait_players(PLAYER, 0).await;
        let saved: lively_models::SettingsModel =
            lively_common::JsonStorage::load(&settings).unwrap();
        assert_eq!(
            saved.wallpaper_arrangement,
            lively_models::WallpaperArrangement::span
        );
        // --layout saves the settings, with whatever changed before it.
        assert_eq!(saved.audio_volume_global, 55);
        core.shut_down().await;
    });
}

#[test]
#[ignore = "starts processes; build the examples and lively-watchdog first"]
// CLI-18: a replacement loading quickly must not hide a failure to close its predecessor.
fn reload_waits_for_old_player_close() {
    let data = Data::new(1, |settings| {
        settings.video_player = lively_models::LivelyMediaPlayer::wmf;
    });
    let (folder, media) = data.wallpaper("hang", VIDEO, "hang-on-close.mp4");
    std::fs::write(media, "stand-in").unwrap();
    let fake = example("fake_media");
    lively_ipc::runtime().unwrap().block_on(async {
        let mut core =
            Core::start(&data, "CliReloadClose", &[("LIVELY_MEDIA_PLAYER", &fake)]).await;
        core.set(&folder, 1).await.unwrap();
        let old = core.wait_players(PLAYER, 1).await.remove(0);
        let result = core.command(&["setwp", "--file", "reload"]).await;
        assert!(
            result
                .as_ref()
                .is_err_and(|error| error.contains("did not exit within five seconds")),
            "reload did not report the old player's close failure: {result:?}"
        );
        assert!(
            old.exited(0),
            "reload replied before the old player was terminated"
        );
        old.release();
        core.shut_down().await;
    });
}
