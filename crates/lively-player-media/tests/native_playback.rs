#![cfg(windows)]
//! The app's own player, with generated media and windows of the test only.
mod common;
use common::*;
use lively_player_media::mpv;
use std::{
    path::Path,
    time::{Duration, Instant},
};
use windows::Win32::Foundation::HWND;

fn levels(window: HWND) -> Vec<(u128, u8)> {
    let started = Instant::now();
    let mut seen: Vec<(u128, u8)> = Vec::new();
    while started.elapsed() < Duration::from_secs(5) {
        let level = capture(window).pixel(320, 180)[0];
        if seen.last().is_none_or(|last| last.1 != level) {
            seen.push((started.elapsed().as_millis(), level));
        }
        std::thread::sleep(Duration::from_millis(4));
    }
    seen
}

fn gaps(name: &str, seen: &[(u128, u8)]) {
    let mut long: Vec<_> = seen
        .windows(2)
        .map(|w| (w[1].0 - w[0].0, w[0].1, w[1].1))
        .collect();
    long.sort();
    long.reverse();
    long.truncate(8);
    println!(
        "{name}: {} changes, longest (ms, from, to): {long:?}",
        seen.len()
    );
}

#[test]
fn probe() {
    dpi_aware();
    let folder = tempfile::tempdir().unwrap();
    let video = folder.path().join("wallpaper #100% 壁紙.mp4");
    write_video(&video, 320, 240, 30, 30, Pattern::Ring);
    for player in ["native", "wmf"] {
        let args = [
            "--player",
            player,
            "--path",
            video.to_str().unwrap(),
            "--stretch",
            "3",
            "--volume",
            "0",
        ]
        .map(String::from);
        let started = Instant::now();
        let mut process = PlayerProcess::start(
            Path::new(env!("CARGO_BIN_EXE_Lively_Player_Media")),
            &args,
            None,
        );
        let window = process.window();
        place(window, -9999, 0, 640, 360);
        assert!(process.loaded(), "{:?}", process.seen);
        println!("{player} loaded after {} ms", started.elapsed().as_millis());
        gaps(player, &levels(window));
    }
    let Some(binary) = std::env::var_os("LIVELY_TEST_MPV_EXE") else {
        return;
    };
    let started = Instant::now();
    let options = mpv::MpvOptions::new(
        std::path::PathBuf::from(binary),
        video.to_string_lossy(),
        lively_models::WallpaperType::video,
    );
    let player = mpv::MpvPlayer::start(options, |_| {}).unwrap();
    println!("mpv loaded after {} ms", started.elapsed().as_millis());
    let window = HWND(player.hwnd() as *mut _);
    place(window, -9999, 0, 640, 360);
    // SAFETY: the test's own window.
    unsafe {
        use windows::Win32::UI::WindowsAndMessaging::*;
        let _ = ShowWindow(window, SW_SHOWNOACTIVATE);
    }
    gaps("mpv", &levels(window));
    player.close(Duration::from_secs(5));
}
