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

/// Four seconds of solid green H.264 encoded via Windows Media Foundation (`media_convert`),
/// requiring no external `mpv.exe` binary.
fn green_video_wmf(destination: &Path) {
    let solid_vp8l = |width: u32, height: u32, rgba: [u8; 4]| -> Vec<u8> {
        let mut bits = Vec::<u8>::new();
        let mut acc = 0u64;
        let mut nbits = 0u32;
        let mut push = |val: u32, count: u32| {
            acc |= u64::from(val) << nbits;
            nbits += count;
            while nbits >= 8 {
                bits.push((acc & 0xff) as u8);
                acc >>= 8;
                nbits -= 8;
            }
        };
        push(0, 1);
        push(0, 1);
        push(0, 1);
        for ch in [rgba[1], rgba[0], rgba[2], rgba[3]] {
            push(1, 1);
            push(0, 1);
            push(1, 1);
            push(u32::from(ch), 8);
        }
        push(1, 1);
        push(0, 1);
        push(0, 1);
        push(0, 1);
        if nbits > 0 {
            bits.push((acc & 0xff) as u8);
        }
        let mut out = Vec::with_capacity(5 + bits.len());
        out.push(0x2f);
        let header = (width - 1) | ((height - 1) << 14) | (1u32 << 28);
        out.extend_from_slice(&header.to_le_bytes());
        out.extend_from_slice(&bits);
        out
    };
    let push_chunk = |buf: &mut Vec<u8>, fourcc: &[u8; 4], payload: &[u8]| {
        buf.extend_from_slice(fourcc);
        buf.extend_from_slice(&(payload.len() as u32).to_le_bytes());
        buf.extend_from_slice(payload);
        if payload.len() & 1 != 0 {
            buf.push(0);
        }
    };
    let (w, h) = (320u32, 240u32);
    let mut body = Vec::new();
    let (wm1, hm1) = (w - 1, h - 1);
    push_chunk(
        &mut body,
        b"VP8X",
        &[
            0x12,
            0,
            0,
            0,
            wm1 as u8,
            (wm1 >> 8) as u8,
            (wm1 >> 16) as u8,
            hm1 as u8,
            (hm1 >> 8) as u8,
            (hm1 >> 16) as u8,
        ],
    );
    push_chunk(&mut body, b"ANIM", &[0, 0, 0, 255, 0, 0]);
    let vp8l = solid_vp8l(w, h, [0, 255, 0, 255]);
    for _ in 0..8 {
        let mut anmf = Vec::new();
        anmf.extend_from_slice(&[0, 0, 0, 0, 0, 0]);
        anmf.extend_from_slice(&[wm1 as u8, (wm1 >> 8) as u8, (wm1 >> 16) as u8]);
        anmf.extend_from_slice(&[hm1 as u8, (hm1 >> 8) as u8, (hm1 >> 16) as u8]);
        let dur_ms = 500u32;
        anmf.extend_from_slice(&[dur_ms as u8, (dur_ms >> 8) as u8, (dur_ms >> 16) as u8]);
        anmf.push(0x00);
        push_chunk(&mut anmf, b"VP8L", &vp8l);
        push_chunk(&mut body, b"ANMF", &anmf);
    }
    let mut webp = Vec::with_capacity(12 + body.len());
    webp.extend_from_slice(b"RIFF");
    webp.extend_from_slice(&((4 + body.len()) as u32).to_le_bytes());
    webp.extend_from_slice(b"WEBP");
    webp.extend_from_slice(&body);

    let temp_webp = destination.with_extension("webp");
    std::fs::write(&temp_webp, webp).unwrap();
    let cancel = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    lively_common::media_convert::convert_animated_webp_to_mp4(&temp_webp, destination, &cancel)
        .unwrap();
    let _ = std::fs::remove_file(&temp_webp);
    assert!(destination.is_file());
}

#[test]
#[ignore = "requires the built media player; creates ordinary windows"]
// RPC-12/13/19, WMF-04: Media Foundation picture and video, captured from the player window.
fn media_foundation_picture_and_video() {
    let data = Data::new(1, |s| {
        s.video_player = LivelyMediaPlayer::wmf;
        s.picture_player = LivelyPicturePlayer::wmf;
    });
    let player = media_player();
    let (picture, file) = data.wallpaper("picture", PICTURE, "green.png");
    image::RgbImage::from_pixel(320, 240, image::Rgb([0, 255, 0]))
        .save(file)
        .unwrap();
    let (video, file) = data.wallpaper("video", VIDEO, "green.mp4");
    green_video_wmf(&file);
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
#[ignore = "requires the built media player; creates an ordinary window in a private core"]
fn native_player_plays_and_closes_a_video_without_mpv() {
    let data = Data::new(1, |_| {});
    let player = media_player();
    let (video, file) = data.wallpaper("video", VIDEO, "green.mp4");
    green_video_wmf(&file);
    lively_ipc::runtime().unwrap().block_on(async {
        let mut core = Core::start_with(
            &data,
            "NativeVideo",
            &[
                ("LIVELY_MEDIA_PLAYER", &player),
                ("LIVELY_MPV", &data.temp.path().join("absent-mpv.exe")),
            ],
            &["--player", "native"],
        )
        .await;
        core.set(&video, 1).await.unwrap();
        let screenshot = data.temp.path().join("native.jpg");
        core.screenshot(1, &screenshot).await.unwrap();
        let image = image::open(screenshot).unwrap().to_rgb8();
        let [r, g, b] = image.get_pixel(image.width() / 2, image.height() / 2).0;
        assert!(g > 180 && r < 80 && b < 80, "{r}, {g}, {b}");

        let players = core.players(&file_name(&player));
        assert_eq!(players.len(), 1);
        core.close(1).await.unwrap();
        for process in players {
            assert!(process.exited(0), "close replied before the player exited");
            process.release();
        }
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
    green_video_wmf(&file);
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
    let (video, file) = data.wallpaper("video", VIDEO, "green.mp4");
    green_video_wmf(&file);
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
