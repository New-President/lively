#![cfg(windows)]
//! Native WMF process tests, with generated media and off-screen windows only.
mod common;

use common::*;
use lively_models::{
    ConsoleMessageType, IpcMessage, LivelyCloseCmd, LivelyResumeCmd, LivelySuspendCmd,
    LivelyVolumeCmd, WallpaperScaler,
};
use lively_player_media::launch;
use std::path::Path;
use std::time::{Duration, Instant};

fn start(path: &Path, scaler: WallpaperScaler) -> PlayerProcess {
    PlayerProcess::start(
        Path::new(env!("CARGO_BIN_EXE_Lively_Player_Media")),
        &launch::wmf_player_args(path.to_str().unwrap(), 0, scaler),
        None,
    )
}

fn close(player: &mut PlayerProcess, window: windows::Win32::Foundation::HWND) {
    player.send(&IpcMessage::LivelyCloseCmd(LivelyCloseCmd::default()));
    assert_eq!(player.exit_code(Duration::from_secs(10)), Some(0));
    assert!(!exists(window), "player left a window behind");
}

#[test]
fn video_first_frame_two_loops_pause_resume_volume_malformed_ipc_and_clean_shutdown() {
    dpi_aware();
    let folder = tempfile::tempdir().unwrap();
    let video = folder.path().join("wallpaper #100% 壁紙.mp4");
    write_video(&video, 320, 240, 30, 30, Pattern::Ring);
    let mut player = start(&video, WallpaperScaler::uniformFill);
    let window = player.window();
    place(window, -9999, 0, 640, 360);
    assert!(player.loaded(), "{:?}", player.seen);
    assert_ne!(foreground_pid(), player.pid(), "player stole focus");
    // WM_QUERYENDSESSION does not initiate a session change.
    // SAFETY: A synchronous scalar message to the child this test owns.
    assert_eq!(
        // SAFETY: A synchronous scalar message to this test's owned child.
        unsafe {
            windows::Win32::UI::WindowsAndMessaging::SendMessageW(
                window,
                windows::Win32::UI::WindowsAndMessaging::WM_QUERYENDSESSION,
                None,
                None,
            )
        }
        .0,
        1
    );
    player.send_line("malformed JSON");
    player.wait_for(|m| match m {
        IpcMessage::LivelyMessageConsole(m)
            if m.category == ConsoleMessageType::error
                && m.message
                    .as_deref()
                    .is_some_and(|s| s.starts_with("Ipc action error:")) =>
        {
            Some(())
        }
        _ => None,
    });
    let first_frame_deadline = Instant::now() + Duration::from_secs(5);
    while capture(window).pixel(320, 180)[0] <= 20 {
        assert!(
            Instant::now() < first_frame_deadline,
            "no native first frame"
        );
        std::thread::sleep(Duration::from_millis(10));
    }
    let deadline = Instant::now() + Duration::from_millis(3300);
    let mut levels = Vec::new();
    while Instant::now() < deadline {
        levels.push(capture(window).pixel(320, 180)[0]);
        std::thread::sleep(Duration::from_millis(70));
    }
    let wraps = levels
        .windows(2)
        .filter(|w| i16::from(w[0]) - i16::from(w[1]) > 90)
        .count();
    assert!(wraps >= 2, "video did not loop twice: {levels:?}");
    assert!(
        levels.first().copied().unwrap_or(0) > 20,
        "blank first frame: {levels:?}"
    );
    // Software WARP EVR on headless CI runners can emit a single 0-level sample at the
    // exact SetPosition(0) loop boundary; sustained blank frames are still a failure.
    assert!(
        !levels.windows(2).any(|w| w[0] <= 20 && w[1] <= 20),
        "sustained blank frame during playback: {levels:?}"
    );
    player.send(&IpcMessage::LivelySuspendCmd(LivelySuspendCmd::default()));
    player.send(&IpcMessage::LivelyVolumeCmd(LivelyVolumeCmd {
        volume: 35,
        ..Default::default()
    }));
    std::thread::sleep(Duration::from_millis(200));
    let paused = capture(window).pixel(320, 180);
    std::thread::sleep(Duration::from_millis(250));
    assert_eq!(
        capture(window).pixel(320, 180),
        paused,
        "frames advanced while paused"
    );
    player.send(&IpcMessage::LivelyResumeCmd(LivelyResumeCmd::default()));
    std::thread::sleep(Duration::from_millis(300));
    assert_ne!(
        capture(window).pixel(320, 180),
        paused,
        "resume did not advance frames"
    );
    close(&mut player, window);
}

#[test]
#[ignore = "measures time from outside; run it alone on a quiet PC"]
// PAUSE-15.
fn a_copy_goes_on_where_the_other_is() {
    dpi_aware();
    let folder = tempfile::tempdir().unwrap();
    let video = folder.path().join("video.mp4");
    write_video(&video, 320, 240, 30, 290, Pattern::Ring);
    let mut players = [(); 2].map(|()| start(&video, WallpaperScaler::fill));
    let windows = [0, 1].map(|i| players[i].window());
    for (player, window) in players.iter_mut().zip(windows) {
        place(window, -9999, 0, 640, 360);
        assert!(player.loaded(), "{:?}", player.seen);
    }
    let apart = one_follows(&mut players[1], windows, &[1300, 11_700]);
    // This player has no way to start two copies at the same moment.
    let change = |i: usize| (apart[i] - apart[0]).abs();
    assert!(change(1) < 4.0 && change(2) < 4.0, "{apart:?}");
    for (player, window) in players.iter_mut().zip(windows) {
        close(player, window);
    }
}

#[test]
// DISP-05 (automated part) and PLAY-13: the player process is per-monitor v2 DPI
// aware, and it neither ends by itself at logoff and shutdown nor holds them up.
fn player_is_per_monitor_dpi_aware_and_leaves_the_session_end_to_the_core() {
    use windows::Win32::UI::WindowsAndMessaging::{SendMessageW, WM_QUERYENDSESSION};
    let folder = tempfile::tempdir().unwrap();
    let picture = folder.path().join("image.bmp");
    write_bmp(&picture, 64, 64, [30, 90, 170]);
    let mut player = start(&picture, WallpaperScaler::uniform);
    let window = player.window();
    place(window, -9999, 0, 640, 360);
    assert!(player.loaded(), "{:?}", player.seen);
    assert!(
        is_per_monitor_v2(window),
        "the test process itself must not be the one that is aware"
    );
    // ENDSESSION_LOGOFF is 0x80000000 and a shutdown carries no flag.
    for flags in [0x8000_0000u32 as isize, 0] {
        // SAFETY: A synchronous scalar message to a window this test's child owns.
        let answer = unsafe {
            SendMessageW(
                window,
                WM_QUERYENDSESSION,
                None,
                Some(windows::Win32::Foundation::LPARAM(flags)),
            )
        };
        assert_eq!(answer.0, 1, "the player must not hold up the session end");
    }
    assert!(exists(window), "the player went away with the session");
    close(&mut player, window);
}

#[test]
fn pictures_render_all_scalers_and_stdin_eof_closes_the_process() {
    dpi_aware();
    let folder = tempfile::tempdir().unwrap();
    let picture = folder.path().join("image.bmp");
    let colour = [30, 90, 170];
    write_bmp(&picture, 320, 240, colour);
    for scaler in [
        WallpaperScaler::none,
        WallpaperScaler::fill,
        WallpaperScaler::uniform,
        WallpaperScaler::uniformFill,
    ] {
        let mut player = start(&picture, scaler);
        let window = player.window();
        place(window, -9999, 0, 640, 360);
        assert!(player.loaded(), "{:?}", player.seen);
        std::thread::sleep(Duration::from_millis(150));
        let image = capture_gdi(window);
        assert_eq!(image.pixel(320, 180), colour);
        assert_eq!(
            image.pixel(2, 2),
            if scaler == WallpaperScaler::none || scaler == WallpaperScaler::uniform {
                [43, 43, 43]
            } else {
                colour
            },
            "scaler {}",
            scaler.0
        );
        if scaler == WallpaperScaler::none {
            assert_eq!(image.pixel(170, 70), colour);
            assert_eq!(image.pixel(150, 70), [43, 43, 43]);
        }
        if scaler == WallpaperScaler::uniform {
            assert_eq!(image.pixel(90, 2), colour);
            assert_eq!(image.pixel(70, 2), [43, 43, 43]);
        }
        player.close_input();
        assert_eq!(player.exit_code(Duration::from_secs(10)), Some(0));
        assert!(!exists(window));
    }
}

#[test]
fn failed_decode_and_missing_file_send_distinct_errors_and_never_report_success() {
    let folder = tempfile::tempdir().unwrap();
    let good = folder.path().join("valid.mp4");
    let codec = folder.path().join("unknown-codec.mp4");
    write_video(&good, 320, 240, 30, 1, Pattern::Ring);
    break_codec(&good, &codec);
    for (path, missing_codec) in [(codec, true), (folder.path().join("missing.mp4"), false)] {
        let mut player = start(&path, WallpaperScaler::fill);
        let window = player.window();
        assert!(!player.loaded(), "{:?}", player.seen);
        let error = player
            .seen
            .iter()
            .find_map(|m| match m {
                IpcMessage::LivelyMessageConsole(m) if m.category == ConsoleMessageType::error => {
                    m.message.as_deref()
                }
                _ => None,
            })
            .expect("no error report");
        assert_eq!(
            error.starts_with(launch::CODEC_ERROR_PREFIX),
            missing_codec,
            "{error}"
        );
        assert!(
            !player
                .seen
                .iter()
                .any(|m| matches!(m, IpcMessage::LivelyMessageWallpaperLoaded(m) if m.success))
        );
        close(&mut player, window);
    }
}

#[test]
fn video_scalers_match_reference_background_ring_and_crop_pixels() {
    dpi_aware();
    let folder = tempfile::tempdir().unwrap();
    let video = folder.path().join("scaler-reference.mp4");
    write_video(&video, 320, 240, 30, 30, Pattern::Ring);
    let points = [
        (2, 2),
        (100, 180),
        (170, 180),
        (320, 2),
        (320, 40),
        (320, 180),
        (637, 357),
    ];
    // b = background, r = white source ring, g = changing grey centre. These
    // references describe WPF Stretch, independently of Rust's layout helper.
    for (scaler, expected) in [
        (WallpaperScaler::none, "bbrbbgb"),
        (WallpaperScaler::fill, "rggrggr"),
        (WallpaperScaler::uniform, "brgrggb"),
        (WallpaperScaler::uniformFill, "rgggggr"),
    ] {
        let mut player = start(&video, scaler);
        let window = player.window();
        place(window, -9999, 0, 640, 360);
        assert!(player.loaded(), "{:?}", player.seen);
        std::thread::sleep(Duration::from_millis(500));
        player.send(&IpcMessage::LivelySuspendCmd(LivelySuspendCmd::default()));
        std::thread::sleep(Duration::from_millis(100));
        let shot = capture(window);
        let gdi = capture_gdi(window);
        let pixels: Vec<_> = points.iter().map(|&(x, y)| shot.pixel(x, y)).collect();
        for (index, (pixel, expected)) in pixels.iter().zip(expected.bytes()).enumerate() {
            let matches = match expected {
                b'b' => {
                    // DWM's undocumented full-content mode omits off-screen
                    // GDI pixels. Verify the actual GDI painter separately.
                    gdi.pixel(points[index].0, points[index].1) == [43, 43, 43]
                }
                b'r' => pixel.iter().all(|v| *v >= 245),
                b'g' => pixel.iter().all(|v| *v > 20 && *v < 240),
                _ => unreachable!(),
            };
            assert!(
                matches,
                "scaler {}: expected {} at {:?}; all pixels {pixels:?}; IPC {:?}",
                scaler.0, expected as char, pixel, player.seen
            );
        }
        close(&mut player, window);
    }
}

#[test]
fn invalid_launch_and_missing_native_plugin_exit_without_creating_a_window() {
    let folder = tempfile::tempdir().unwrap();
    for (arguments, expected) in [
        (vec!["--player=invalid".to_owned()], 87),
        (
            vec![
                "--player=vlc".into(),
                "--wallpaper-path=unused.mp4".into(),
                "--libvlc-dir".into(),
                folder.path().to_string_lossy().into_owned(),
            ],
            126,
        ),
    ] {
        let mut player = PlayerProcess::start(
            Path::new(env!("CARGO_BIN_EXE_Lively_Player_Media")),
            &arguments,
            Some(folder.path()),
        );
        assert_eq!(player.exit_code(Duration::from_secs(10)), Some(expected));
        player.wait_for(|m| match m {
            IpcMessage::LivelyMessageConsole(m) if m.category == ConsoleMessageType::error => {
                Some(())
            }
            _ => None,
        });
        assert!(
            !player
                .seen
                .iter()
                .any(|m| matches!(m, IpcMessage::LivelyMessageHwnd(_)))
        );
    }
}

#[test]
fn unknown_message_type_is_ignored_and_later_messages_still_act() {
    let folder = tempfile::tempdir().unwrap();
    let picture = folder.path().join("image.bmp");
    write_bmp(&picture, 64, 48, [30, 90, 170]);
    let mut player = start(&picture, WallpaperScaler::fill);
    let window = player.window();
    assert!(player.loaded(), "{:?}", player.seen);
    player.send_line(r#"{"Type":99}"#);
    player.send_line(r#"{"Type":99,"Name":"future","Value":[1,2]}"#);
    close(&mut player, window);
    player.drain(Duration::from_millis(500));
    assert_eq!(player.errors(), Vec::<String>::new());
}

#[test]
fn handshake_sends_an_off_screen_window_then_loaded() {
    use windows::Win32::Foundation::RECT;
    use windows::Win32::UI::WindowsAndMessaging::GetWindowRect;
    dpi_aware();
    let folder = tempfile::tempdir().unwrap();
    let picture = folder.path().join("image.bmp");
    write_bmp(&picture, 64, 48, [30, 90, 170]);
    let mut player = start(&picture, WallpaperScaler::fill);
    let window = player.window();
    assert!(matches!(
        player.seen.as_slice(),
        [IpcMessage::LivelyMessageHwnd(_)]
    ));
    assert!(exists(window));
    let mut rect = RECT::default();
    // SAFETY: A writable output for the window of this test's child.
    unsafe { GetWindowRect(window, &mut rect) }.unwrap();
    assert_eq!(rect.left, -9999, "the player must start off screen");
    assert!(player.loaded(), "{:?}", player.seen);
    close(&mut player, window);
}

#[test]
fn png_picture_is_shown_with_transparency_over_the_background() {
    dpi_aware();
    let folder = tempfile::tempdir().unwrap();
    let picture = folder.path().join("half-transparent.png");
    // Left half opaque, right half fully transparent.
    write_png(&picture, 320, 180, [30, 90, 170]);
    let mut player = start(&picture, WallpaperScaler::fill);
    let window = player.window();
    place(window, -9999, 0, 640, 360);
    assert!(player.loaded(), "{:?}", player.seen);
    std::thread::sleep(Duration::from_millis(150));
    let image = capture_gdi(window);
    assert_eq!(image.pixel(100, 180), [30, 90, 170]);
    assert_eq!(image.pixel(540, 180), [43, 43, 43]);
    close(&mut player, window);
}
