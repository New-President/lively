//! Real players in a private --no-desktop core: ordinary windows only.
//! LIVELY_MPV names an mpv.exe (it is copied, never run in place), LIVELY_LIBVLC_DIR a libVLC 3
//! runtime. LIVELY_MEDIA_PLAYER defaults to the workspace build of the media player.
#![cfg(windows)]
mod support;

use lively_models::{LivelyMediaPlayer, LivelyPicturePlayer};
use std::{
    path::{Path, PathBuf},
    time::{Duration, Instant},
};
use support::{
    Pinned,
    harness::{Core, Data},
};

const VIDEO: i32 = 7;
const PICTURE: i32 = 11;

fn media_player() -> PathBuf {
    std::env::var_os("LIVELY_MEDIA_PLAYER")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            let player =
                Path::new(env!("CARGO_BIN_EXE_Lively")).with_file_name("Lively_Player_Media.exe");
            if player.is_file() {
                return player;
            }
            Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../target-lively-player-media/debug/Lively_Player_Media.exe")
        })
}

fn file_name(path: &Path) -> String {
    path.file_name().unwrap().to_string_lossy().into_owned()
}

/// A copy of mpv, so that nothing is ever written next to the installed one.
fn private_mpv(temp: &Path) -> PathBuf {
    let source = PathBuf::from(std::env::var_os("LIVELY_MPV").expect("set LIVELY_MPV to mpv.exe"));
    let folder = temp.join("mpv");
    std::fs::create_dir_all(&folder).unwrap();
    for entry in std::fs::read_dir(source.parent().unwrap()).unwrap() {
        let path = entry.unwrap().path();
        let library = path
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("dll"));
        if library || path == source {
            std::fs::copy(&path, folder.join(path.file_name().unwrap())).unwrap();
        }
    }
    folder.join(source.file_name().unwrap())
}

/// Four seconds of solid green H.264, written by mpv's encoder.
fn green_video(mpv: &Path, destination: &Path) {
    let status = std::process::Command::new(mpv)
        .args([
            "--no-config",
            "--really-quiet",
            "av://lavfi:color=c=0x00FF00:s=320x240:r=30:d=4",
            "--ovc=libx264",
            "--vf=format=yuv420p",
        ])
        .arg(format!("--o={}", destination.display()))
        .status()
        .unwrap();
    assert!(
        status.success() && destination.is_file(),
        "mpv encode: {status}"
    );
}

/// Take screenshots until the middle of the picture is green.
async fn expect_green(core: &mut Core, data: &Data, label: &str) {
    let deadline = Instant::now() + Duration::from_secs(20);
    let mut attempt = 0;
    loop {
        attempt += 1;
        let path = data.temp.path().join(format!("{label}-{attempt}.jpg"));
        let result = core.screenshot(1, &path).await;
        let pixel = result.as_ref().ok().and_then(|()| {
            // libVLC writes PNG data whatever the extension, so go by the content.
            let image = image::ImageReader::open(&path)
                .ok()?
                .with_guessed_format()
                .ok()?
                .decode()
                .ok()?
                .to_rgb8();
            Some(image.get_pixel(image.width() / 2, image.height() / 2).0)
        });
        if pixel.is_some_and(|p| p[1] > 180 && p[0] < 80 && p[2] < 80) {
            return;
        }
        assert!(
            Instant::now() < deadline,
            "{label}: no green frame, last {pixel:?} {result:?}"
        );
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
}

/// Load, capture, pause, resume, change volume, and close one real player.
async fn lifecycle(core: &mut Core, data: &Data, folder: &str, executable: &str, label: &str) {
    core.set(folder, 1).await.unwrap();
    core.wait_running(1).await;
    let players = core.wait_players(executable, 1).await;
    expect_green(core, data, label).await;
    core.message(r#"{"Type":7}"#).await;
    core.message(r#"{"Type":9,"Volume":10}"#).await;
    core.message(r#"{"Type":8}"#).await;
    expect_green(core, data, &format!("{label}-resumed")).await;
    core.close(1).await.unwrap();
    for process in players {
        assert!(process.exited(0), "{label}: close replied too early");
        process.release();
    }
    core.wait_running(0).await;
}

#[test]
#[ignore = "requires the built media player; creates ordinary windows"]
// RPC-12/13/19: Media Foundation picture and video, captured from the player window.
fn media_foundation_picture_and_video() {
    let data = Data::new(1, |s| {
        s.video_player = LivelyMediaPlayer::wmf;
        s.picture_player = LivelyPicturePlayer::wmf;
    });
    let player = media_player();
    let mpv = private_mpv(data.temp.path());
    let (picture, file) = data.wallpaper("picture", PICTURE, "green.png");
    image::RgbImage::from_pixel(320, 240, image::Rgb([0, 255, 0]))
        .save(file)
        .unwrap();
    let (video, file) = data.wallpaper("video", VIDEO, "green.mp4");
    green_video(&mpv, &file);
    lively_ipc::runtime().unwrap().block_on(async {
        let mut core = Core::start_configured(&data, "NativeWmf", &[], |command| {
            // mpv encodes the fixture, but detecting it would select the mpv picture player.
            command
                .env("LIVELY_MEDIA_PLAYER", &player)
                .env_remove("LIVELY_MPV");
        })
        .await;
        let name = file_name(&player);
        lifecycle(&mut core, &data, &picture, &name, "picture").await;
        lifecycle(&mut core, &data, &video, &name, "video").await;
        core.shut_down().await;
    });
}

#[test]
#[ignore = "requires LIVELY_MPV; creates ordinary windows"]
// RPC-12/13/19: mpv picture and video, then recovery from a killed player.
fn mpv_picture_video_and_crash_recovery() {
    let data = Data::new(1, |s| {
        s.video_player = LivelyMediaPlayer::mpv;
        s.picture_player = LivelyPicturePlayer::mpv;
    });
    let mpv = private_mpv(data.temp.path());
    let (picture, file) = data.wallpaper("picture", PICTURE, "green.png");
    image::RgbImage::from_pixel(320, 240, image::Rgb([0, 255, 0]))
        .save(file)
        .unwrap();
    let (video, file) = data.wallpaper("video", VIDEO, "green.mp4");
    green_video(&mpv, &file);
    lively_ipc::runtime().unwrap().block_on(async {
        let mut core = Core::start(&data, "NativeMpv", &[("LIVELY_MPV", &mpv)]).await;
        lifecycle(&mut core, &data, &picture, "mpv.exe", "picture").await;
        lifecycle(&mut core, &data, &video, "mpv.exe", "video").await;

        core.set(&video, 1).await.unwrap();
        let mut players = core.wait_players("mpv.exe", 1).await;
        let crashed = players.remove(0);
        crashed.terminate().unwrap();
        assert!(crashed.exited(5000));
        crashed.release();
        core.expect_error("mpv exited").await;
        core.wait_players("mpv.exe", 1)
            .await
            .into_iter()
            .for_each(Pinned::release);
        expect_green(&mut core, &data, "recovered").await;
        core.close(1).await.unwrap();
        core.wait_players("mpv.exe", 0).await;
        core.shut_down().await;
    });
}

#[test]
#[ignore = "requires LIVELY_LIBVLC_DIR and the built media player; creates ordinary windows"]
// RPC-12/13/19: libVLC playback. libVLC 3.0.21 can crash when it is closed right after a loop
// restart; then the close must report it, and either way the process must be gone.
fn libvlc_video() {
    let runtime = PathBuf::from(
        std::env::var_os("LIVELY_LIBVLC_DIR").expect("set LIVELY_LIBVLC_DIR to libVLC 3"),
    );
    let data = Data::new(1, |s| s.video_player = LivelyMediaPlayer::libvlcExt);
    let player = media_player();
    let mpv = private_mpv(data.temp.path());
    let (video, file) = data.wallpaper("video", VIDEO, "green.mp4");
    green_video(&mpv, &file);
    lively_ipc::runtime().unwrap().block_on(async {
        let mut core = Core::start(
            &data,
            "NativeVlc",
            &[
                ("LIVELY_MEDIA_PLAYER", &player),
                ("LIVELY_LIBVLC_DIR", &runtime),
            ],
        )
        .await;
        core.set(&video, 1).await.unwrap();
        let players = core.wait_players(&file_name(&player), 1).await;
        expect_green(&mut core, &data, "libvlc").await;
        // Past the first loop restart, where the known fault can occur.
        tokio::time::sleep(Duration::from_secs(5)).await;
        if let Err(fault) = core.close(1).await {
            assert!(fault.contains("crashed while closing"), "{fault}");
            eprintln!("libVLC crashed during close, and it was reported: {fault}");
        }
        for process in players {
            assert!(
                process.exited(0),
                "close replied before the player was gone"
            );
            process.release();
        }
        core.wait_running(0).await;
        core.shut_down().await;
    });
}
