#![cfg(windows)]
mod common;

use common::*;
use lively_models::{
    AppTheme, IpcMessage, LivelyCloseCmd, LivelyResumeCmd, LivelyScreenshotCmd, LivelySuspendCmd,
    LivelyVolumeCmd, WallpaperType,
};
use lively_player_media::{launch, mpv, vlc::ffi::LibVlc, window::HostWindow};
use serde_json::json;
use std::ffi::{CString, c_void};
use std::path::Path;
use std::time::Duration;
use windows::Win32::UI::WindowsAndMessaging::{
    DispatchMessageW, MSG, PM_REMOVE, PeekMessageW, TranslateMessage,
};

fn snapshot_pixel(path: &Path) -> [u8; 3] {
    use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx, CoUninitialize};
    // SAFETY: This test thread uses WIC only while its apartment is initialized.
    unsafe {
        CoInitializeEx(None, COINIT_MULTITHREADED).ok().unwrap();
    }
    let result = lively_player_media::picture::render(
        path,
        lively_models::WallpaperScaler::none,
        (320, 240),
        [0, 0, 0],
    );
    // SAFETY: All WIC interfaces returned from render have already been dropped.
    unsafe {
        CoUninitialize();
    }
    let image = result.unwrap();
    let pixel = &image.pixels[((120 * 320 + 160) * 4)..][..3];
    [pixel[2], pixel[1], pixel[0]]
}

#[test]
#[ignore = "Requires libVLC 3 runtime; set LIVELY_TEST_LIBVLC_DIR and run --ignored"]
fn libvlc_real_playback_loops_properties_snapshot_reload_pause_and_close() {
    dpi_aware();
    let native = std::env::var_os("LIVELY_TEST_LIBVLC_DIR").expect("LIVELY_TEST_LIBVLC_DIR");
    let folder = tempfile::tempdir().unwrap();
    let video = folder.path().join("wallpaper #100% 壁紙.mp4");
    write_video(&video, 320, 240, 30, 60, Pattern::Ring);
    let launch = launch::LibVlcLaunch {
        path: video.to_str().unwrap(),
        property_path: None,
        hardware_decoding: true,
        theme: AppTheme::Dark,
        width: 640,
        height: 360,
        libvlc_dir: Some(Path::new(&native)),
    };
    let mut arguments = launch::libvlc_player_args(&launch);
    arguments.push("--wallpaper-verbose-log".into());
    let mut player = PlayerProcess::start(
        Path::new(env!("CARGO_BIN_EXE_Lively_Player_Media")),
        &arguments,
        Some(folder.path()),
    );
    let window = player.window();
    assert!(player.loaded(), "{:?}", player.seen);
    place(window, -9999, 0, 640, 360);
    // Native snapshots also prove frames were decoded, rather than trusting a
    // successful asynchronous start call.
    let snapshot = folder.path().join("first.png");
    let first_frame_deadline = std::time::Instant::now() + Duration::from_secs(10);
    loop {
        player.send(&IpcMessage::LivelyScreenshotCmd(LivelyScreenshotCmd {
            file_path: Some(snapshot.to_string_lossy().into_owned()),
            ..Default::default()
        }));
        let success = player.wait_for(|m| {
            if let IpcMessage::LivelyMessageScreenshot(m) = m {
                Some(m.success)
            } else {
                None
            }
        });
        if success {
            break;
        }
        assert!(
            std::time::Instant::now() < first_frame_deadline,
            "{:?}",
            player.seen
        );
        std::thread::sleep(Duration::from_millis(100));
    }
    assert_eq!(
        &std::fs::read(&snapshot).unwrap()[..8],
        b"\x89PNG\r\n\x1a\n"
    );
    let pixel = snapshot_pixel(&snapshot);
    assert!(
        pixel[0] > 20 && pixel[0].abs_diff(pixel[1]) < 3 && pixel[0].abs_diff(pixel[2]) < 3,
        "snapshot is blank or green: {pixel:?}"
    );
    player.send(&IpcMessage::LivelySuspendCmd(LivelySuspendCmd::default()));
    player.send(&IpcMessage::LivelyVolumeCmd(LivelyVolumeCmd {
        volume: 35,
        ..Default::default()
    }));
    for (name, value) in [
        ("saturation", 20.0),
        ("brightness", 0.0),
        ("contrast", -10.0),
        ("hue", 50.0),
        ("speed", 1.0),
    ] {
        player.send(&IpcMessage::LivelySlider(lively_models::LivelySlider {
            name: Some(name.into()),
            value,
            step: 0.01,
            ..Default::default()
        }));
    }
    player.send(&IpcMessage::LivelyCheckbox(lively_models::LivelyCheckbox {
        name: Some("mute".into()),
        value: true,
        ..Default::default()
    }));
    player.send(&IpcMessage::LivelyDropdownScaler(
        lively_models::LivelyDropdownScaler {
            name: Some("scaler".into()),
            value: 3,
            ..Default::default()
        },
    ));
    player.send(&IpcMessage::LivelyReloadCmd(
        lively_models::LivelyReloadCmd::default(),
    ));
    player.send(&IpcMessage::LivelyResumeCmd(LivelyResumeCmd::default()));
    // Two native end notifications require actual replay/progress, rather than
    // merely capturing a stale final frame after sleeping for two periods.
    for _ in 0..2 {
        player.wait_for(|message| match message {
            IpcMessage::LivelyMessageConsole(m) if m.message.as_deref() == Some("Loop") => Some(()),
            _ => None,
        });
    }
    std::thread::sleep(Duration::from_millis(150));
    let looped = folder.path().join("looped.png");
    player.send(&IpcMessage::LivelyScreenshotCmd(LivelyScreenshotCmd {
        file_path: Some(looped.to_string_lossy().into_owned()),
        ..Default::default()
    }));
    assert!(
        player.wait_for(|m| if let IpcMessage::LivelyMessageScreenshot(m) = m {
            Some(m.success)
        } else {
            None
        })
    );
    assert!(looped.is_file());
    player.send(&IpcMessage::LivelyCloseCmd(LivelyCloseCmd::default()));
    assert_eq!(player.exit_code(Duration::from_secs(10)), Some(0));
    assert!(!exists(window));
}

#[test]
#[ignore = "Requires libVLC 3 runtime; set LIVELY_TEST_LIBVLC_DIR and run --ignored"]
// PAUSE-15.
fn libvlc_copy_goes_on_where_the_other_is() {
    dpi_aware();
    let native = std::env::var_os("LIVELY_TEST_LIBVLC_DIR").expect("LIVELY_TEST_LIBVLC_DIR");
    let folder = tempfile::tempdir().unwrap();
    let video = folder.path().join("video.mp4");
    // libVLC tells its place only now and then and needs a moment to go to another, so the
    // pictures are slow here: thirty of them are six seconds.
    write_video(&video, 320, 240, 5, 200, Pattern::Ring);
    let launch = launch::LibVlcLaunch {
        path: video.to_str().unwrap(),
        property_path: None,
        hardware_decoding: true,
        theme: AppTheme::Dark,
        width: 640,
        height: 360,
        libvlc_dir: Some(Path::new(&native)),
    };
    let mut players = [(); 2].map(|()| {
        PlayerProcess::start(
            Path::new(env!("CARGO_BIN_EXE_Lively_Player_Media")),
            &launch::libvlc_player_args(&launch),
            Some(folder.path()),
        )
    });
    let windows = [0, 1].map(|i| players[i].window());
    for (player, window) in players.iter_mut().zip(windows) {
        assert!(player.loaded(), "{:?}", player.seen);
        place(window, -9999, 0, 640, 360);
    }
    let apart = one_follows(&mut players[1], windows, &[1300, 11_700]);
    assert!(apart.iter().all(|frames| *frames < 6.0), "{apart:?}");
    for player in &mut players {
        player.send(&IpcMessage::LivelyCloseCmd(LivelyCloseCmd::default()));
        assert_eq!(player.exit_code(Duration::from_secs(15)), Some(0));
    }
}

#[test]
#[ignore = "Requires libVLC 3 runtime; set LIVELY_TEST_LIBVLC_DIR and run --ignored"]
fn libvlc_corrupt_file_reports_failed_load_and_exit_87() {
    let native = std::env::var_os("LIVELY_TEST_LIBVLC_DIR").expect("LIVELY_TEST_LIBVLC_DIR");
    let folder = tempfile::tempdir().unwrap();
    let corrupt = folder.path().join("corrupt.mp4");
    std::fs::write(&corrupt, b"This is not a video").unwrap();
    let launch = launch::LibVlcLaunch {
        path: corrupt.to_str().unwrap(),
        property_path: None,
        hardware_decoding: true,
        theme: AppTheme::Dark,
        width: 640,
        height: 360,
        libvlc_dir: Some(Path::new(&native)),
    };
    let mut player = PlayerProcess::start(
        Path::new(env!("CARGO_BIN_EXE_Lively_Player_Media")),
        &launch::libvlc_player_args(&launch),
        Some(folder.path()),
    );
    let window = player.window();
    assert!(!player.loaded(), "{:?}", player.seen);
    assert_eq!(player.exit_code(Duration::from_secs(15)), Some(87));
    assert!(!exists(window));
}

#[test]
#[ignore = "Requires mpv executable; set LIVELY_TEST_MPV_EXE and run --ignored"]
fn mpv_real_playback_pipe_pause_seek_volume_properties_screenshot_and_quit() {
    dpi_aware();
    let binary = std::env::var_os("LIVELY_TEST_MPV_EXE").expect("LIVELY_TEST_MPV_EXE");
    let folder = tempfile::tempdir().unwrap();
    // Keep native caches and any executable-relative writes in this test's
    // directory as well. The installed player is only read while copying.
    let isolated_binary = folder.path().join("mpv.exe");
    std::fs::copy(&binary, &isolated_binary).unwrap();
    if let Some(parent) = Path::new(&binary).parent() {
        for entry in std::fs::read_dir(parent).unwrap() {
            let entry = entry.unwrap();
            if entry
                .path()
                .extension()
                .is_some_and(|extension| extension.eq_ignore_ascii_case("dll"))
            {
                std::fs::copy(entry.path(), folder.path().join(entry.file_name())).unwrap();
            }
        }
    }
    let video = folder.path().join("wallpaper #100% 壁紙.mp4");
    write_video(&video, 320, 240, 30, 60, Pattern::Ring);
    let properties = folder.path().join("LivelyProperties.json");
    std::fs::write(&properties, serde_json::to_vec(&json!({"speed": {"type": "slider", "value": 1.25, "step": 0.01}, "mute": {"type": "checkbox", "value": true}})).unwrap()).unwrap();
    let mut options = mpv::MpvOptions::new(
        isolated_binary,
        video.to_string_lossy(),
        WallpaperType::video,
    );
    options.extra_args.push(format!(
        "--gpu-shader-cache-dir={}",
        folder.path().join("cache").display()
    ));
    // The encoder may emit only one keyframe in this two-second fixture.
    // Exact seeking keeps the percentage check independent of its GOP layout.
    options.extra_args.push("--hr-seek=yes".into());
    options.property_file = Some(properties);
    let player = mpv::MpvPlayer::start(options, |event| eprintln!("{event:?}")).unwrap();
    assert_ne!(player.hwnd(), 0);
    assert_eq!(player.property("speed").unwrap(), 1.25);
    assert_eq!(player.property("mute").unwrap(), true);
    player.pause().unwrap();
    assert_eq!(player.property("pause").unwrap(), true);
    let paused = player.property("time-pos").unwrap();
    std::thread::sleep(Duration::from_millis(200));
    assert_eq!(player.property("time-pos").unwrap(), paused);
    player.set_volume(35).unwrap();
    assert_eq!(player.property("volume").unwrap().as_f64(), Some(35.0));
    player.set_mute(true).unwrap();
    assert_eq!(player.property("aid").unwrap(), false);
    player
        .seek(50.0, mpv::PlaybackPosType::AbsolutePercent)
        .unwrap();
    player.play().unwrap();
    assert_eq!(player.property("pause").unwrap(), false);
    std::thread::sleep(Duration::from_millis(200));
    assert!(player.property("time-pos").unwrap().as_f64().unwrap() > 0.5);
    // PAUSE-15: it goes on where a copy is that was not paused, over the end of the file.
    player.pause().unwrap();
    let place = || player.property("time-pos").unwrap().as_f64().unwrap();
    let length = player.property("duration").unwrap().as_f64().unwrap();
    let before = place();
    player.resume(Duration::from_millis(5300)).unwrap();
    std::thread::sleep(Duration::from_millis(100));
    let ahead = (place() - before - 5.3 * 1.25).rem_euclid(length);
    println!("{ahead:.3} s after the place to go to");
    assert!(ahead < 0.6, "{ahead}");
    let snapshot = player.screenshot(&folder.path().join("capture")).unwrap();
    assert_eq!(&std::fs::read(snapshot).unwrap()[..2], b"\xff\xd8");
    assert_eq!(player.close(Duration::from_secs(5)), Some(0));
}

/// A deterministic sequence, so a failing delay can be run again.
struct Random(u64);

impl Random {
    fn below(&mut self, limit: u64) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0 % limit
    }
}

/// libVLC used to fault when it was stopped while the decoder of a looped
/// playback was still starting. Close at random moments around the loop point.
#[test]
#[ignore = "Requires libVLC 3 runtime; set LIVELY_TEST_LIBVLC_DIR and run --ignored"]
fn libvlc_close_around_the_loop_point_never_faults() {
    let native = std::env::var_os("LIVELY_TEST_LIBVLC_DIR").expect("LIVELY_TEST_LIBVLC_DIR");
    let number = |name: &str, default: u64| {
        std::env::var(name)
            .ok()
            .and_then(|v| v.parse().ok())
            .unwrap_or(default)
    };
    let iterations = number("LIVELY_TEST_CLOSE_ITERATIONS", 120);
    let mut random = Random(number("LIVELY_TEST_CLOSE_SEED", 0x9e37_79b9_7f4a_7c15));
    let hardware_decoding = number("LIVELY_TEST_CLOSE_HARDWARE", 1) != 0;
    let folder = tempfile::tempdir().unwrap();
    let video = folder.path().join("loop.mp4");
    write_video(&video, 320, 240, 30, 30, Pattern::Ring);
    let launch = launch::LibVlcLaunch {
        path: video.to_str().unwrap(),
        property_path: None,
        hardware_decoding,
        theme: AppTheme::Dark,
        width: 640,
        height: 360,
        libvlc_dir: Some(Path::new(&native)),
    };
    let mut arguments = launch::libvlc_player_args(&launch);
    arguments.push("--wallpaper-verbose-log".into());
    let mut failures = Vec::new();
    for iteration in 0..iterations {
        let mut player = PlayerProcess::start(
            Path::new(env!("CARGO_BIN_EXE_Lively_Player_Media")),
            &arguments,
            Some(folder.path()),
        );
        let window = player.window();
        assert!(player.loaded(), "{:?}", player.seen);
        player.wait_for(|message| match message {
            IpcMessage::LivelyMessageConsole(m) if m.message.as_deref() == Some("Loop") => Some(()),
            _ => None,
        });
        // Mostly while the replay is starting, the rest around the next end.
        let delay = if random.below(3) < 2 {
            random.below(350)
        } else {
            700 + random.below(600)
        };
        std::thread::sleep(Duration::from_millis(delay));
        player.send(&IpcMessage::LivelyCloseCmd(LivelyCloseCmd::default()));
        let code = player.exit_code(Duration::from_secs(10));
        if code != Some(0) || exists(window) {
            eprintln!("close {iteration} after {delay} ms: exit {code:?}");
            failures.push((iteration, delay, code));
        }
    }
    eprintln!("{} failures in {iterations} closes", failures.len());
    assert!(failures.is_empty(), "{failures:?}");
}

/// A libVLC player on an off-screen 640x360 window, decoding loaded.
struct Vlc {
    player: PlayerProcess,
    window: windows::Win32::Foundation::HWND,
}

impl Vlc {
    fn start(video: &Path, hardware_decoding: bool, properties: Option<&Path>) -> Self {
        Self::start_binary(
            Path::new(env!("CARGO_BIN_EXE_Lively_Player_Media")),
            video,
            hardware_decoding,
            properties,
        )
    }

    fn start_binary(
        binary: &Path,
        video: &Path,
        hardware_decoding: bool,
        properties: Option<&Path>,
    ) -> Self {
        dpi_aware();
        let native = std::env::var_os("LIVELY_TEST_LIBVLC_DIR").expect("LIVELY_TEST_LIBVLC_DIR");
        let launch = launch::LibVlcLaunch {
            path: video.to_str().unwrap(),
            property_path: properties,
            hardware_decoding,
            theme: AppTheme::Dark,
            width: 640,
            height: 360,
            libvlc_dir: Some(Path::new(&native)),
        };
        let mut arguments = launch::libvlc_player_args(&launch);
        arguments.push("--wallpaper-verbose-log".into());
        let mut player = PlayerProcess::start(binary, &arguments, video.parent());
        let window = player.window();
        assert!(player.loaded(), "{:?}", player.seen);
        place(window, -9999, 0, 640, 360);
        Self { player, window }
    }

    fn slider(&mut self, name: &str, value: f64) {
        self.player
            .send(&IpcMessage::LivelySlider(lively_models::LivelySlider {
                name: Some(name.into()),
                value,
                step: 0.01,
                ..Default::default()
            }));
    }

    fn scaler(&mut self, value: i32) {
        self.player.send(&IpcMessage::LivelyDropdownScaler(
            lively_models::LivelyDropdownScaler {
                name: Some("scaler".into()),
                value,
                ..Default::default()
            },
        ));
    }

    /// Wait until the pixel on screen at `(x, y)` satisfies `wanted`.
    fn shows(&self, what: &str, (x, y): (i32, i32), wanted: impl Fn([u8; 3]) -> bool) {
        let deadline = std::time::Instant::now() + Duration::from_secs(5);
        loop {
            let pixel = capture(self.window).pixel(x, y);
            if wanted(pixel) {
                return;
            }
            assert!(
                std::time::Instant::now() < deadline,
                "{what}: {pixel:?}; {:?}",
                self.player.seen
            );
            std::thread::sleep(Duration::from_millis(50));
        }
    }

    fn next_loop(&mut self) -> std::time::Instant {
        self.player.wait_for(|message| match message {
            IpcMessage::LivelyMessageConsole(m) if m.message.as_deref() == Some("Loop") => Some(()),
            _ => None,
        });
        std::time::Instant::now()
    }

    fn screenshot(&mut self, file: &Path) -> (Option<String>, bool) {
        self.player
            .send(&IpcMessage::LivelyScreenshotCmd(LivelyScreenshotCmd {
                file_path: Some(file.to_string_lossy().into_owned()),
                ..Default::default()
            }));
        self.player.wait_for(|m| match m {
            IpcMessage::LivelyMessageScreenshot(m) => Some((m.file_name.clone(), m.success)),
            _ => None,
        })
    }

    fn close(mut self) {
        self.player
            .send(&IpcMessage::LivelyCloseCmd(LivelyCloseCmd::default()));
        assert_eq!(self.player.exit_code(Duration::from_secs(10)), Some(0));
        assert!(!exists(self.window));
        self.player.drain(Duration::from_millis(300));
        assert_eq!(self.player.errors(), Vec::<String>::new());
    }
}

#[test]
#[ignore = "Requires libVLC 3 runtime and a Windows audio render endpoint"]
fn libvlc_volume_and_mute_reach_the_native_audio_session() {
    use windows::Win32::Media::Audio::{
        AudioSessionStateActive, IAudioSessionControl2, IAudioSessionManager2, IMMDeviceEnumerator,
        ISimpleAudioVolume, MMDeviceEnumerator, eConsole, eRender,
    };
    use windows::Win32::System::Com::{
        CLSCTX_ALL, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx, CoUninitialize,
    };
    use windows::core::Interface;

    let folder = tempfile::tempdir().unwrap();
    let video = folder.path().join("silent-audio.mp4");
    write_video_with_silent_audio(&video);
    let properties = folder.path().join("LivelyProperties.json");
    std::fs::write(&properties, br#"{"mute":{"type":"checkbox","value":true}}"#).unwrap();
    // Give the test child its own executable path and audio-session identity.
    let binary = folder.path().join("LivelyMediaAudioTest.exe");
    std::fs::copy(env!("CARGO_BIN_EXE_Lively_Player_Media"), &binary).unwrap();
    let mut vlc = Vlc::start_binary(&binary, &video, true, Some(&properties));
    let pid = vlc.player.pid();

    struct Apartment;
    impl Drop for Apartment {
        fn drop(&mut self) {
            // SAFETY: Balances this test thread's successful CoInitializeEx.
            unsafe { CoUninitialize() }
        }
    }
    // SAFETY: Initializes COM for the test thread. Interfaces below are dropped
    // before the apartment, and only the child session is read.
    let _apartment = unsafe {
        CoInitializeEx(None, COINIT_MULTITHREADED).ok().unwrap();
        Apartment
    };
    // SAFETY: Standard COM activation and read-only endpoint discovery on the
    // initialized thread.
    let manager: IAudioSessionManager2 = unsafe {
        let enumerator: IMMDeviceEnumerator =
            CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL).unwrap();
        let endpoint = enumerator
            .GetDefaultAudioEndpoint(eRender, eConsole)
            .unwrap();
        endpoint.Activate(CLSCTX_ALL, None).unwrap()
    };
    let wait_audio = |volume: f32, muted: bool| {
        let deadline = std::time::Instant::now() + Duration::from_secs(4);
        loop {
            // SAFETY: All interfaces are live on the initialized thread. Only
            // reads are performed, and only the owned child's state is sampled.
            let actual = unsafe {
                let sessions = manager.GetSessionEnumerator().unwrap();
                (0..sessions.GetCount().unwrap()).find_map(|index| {
                    let session = sessions.GetSession(index).unwrap();
                    let control: IAudioSessionControl2 = session.cast().unwrap();
                    if control.GetProcessId().unwrap() != pid
                        || session.GetState().unwrap() != AudioSessionStateActive
                    {
                        return None;
                    }
                    let audio: ISimpleAudioVolume = session.cast().unwrap();
                    Some((
                        audio.GetMasterVolume().unwrap(),
                        audio.GetMute().unwrap().as_bool(),
                    ))
                })
            };
            if actual.is_some_and(|(actual_volume, actual_muted)| {
                (actual_volume - volume).abs() < 0.01 && actual_muted == muted
            }) {
                eprintln!("libVLC child audio session: {actual:?}");
                return;
            }
            assert!(
                std::time::Instant::now() < deadline,
                "libVLC child audio session: expected ({volume}, {muted}), got {actual:?}"
            );
            std::thread::sleep(Duration::from_millis(25));
        }
    };
    let mute = |vlc: &mut Vlc, value| {
        vlc.player
            .send(&IpcMessage::LivelyCheckbox(lively_models::LivelyCheckbox {
                name: Some("mute".into()),
                value,
                ..Default::default()
            }));
    };

    wait_audio(0.0, true);
    vlc.player
        .send(&IpcMessage::LivelyVolumeCmd(LivelyVolumeCmd {
            volume: 50,
            ..Default::default()
        }));
    // libVLC 3's MMDevice output cubes its linear volume for Core Audio.
    let half_volume = 0.5_f32.powi(3);
    wait_audio(half_volume, true);
    mute(&mut vlc, false);
    wait_audio(half_volume, false);
    mute(&mut vlc, true);
    wait_audio(half_volume, true);
    vlc.next_loop();
    vlc.shows("dark frame after replay", (320, 180), |[r, g, b]| {
        (40..80).contains(&r) && r.abs_diff(g) < 5 && r.abs_diff(b) < 5
    });
    wait_audio(half_volume, true);
    mute(&mut vlc, false);
    wait_audio(half_volume, false);
    vlc.close();
}

fn reddish([r, g, b]: [u8; 3]) -> bool {
    r > 120 && r > g.saturating_add(40) && r > b.saturating_add(40)
}

#[test]
#[ignore = "Requires libVLC 3 runtime; set LIVELY_TEST_LIBVLC_DIR and run --ignored"]
fn libvlc_property_messages_change_what_is_shown() {
    let folder = tempfile::tempdir().unwrap();
    let video = folder.path().join("colour.mp4");
    write_video(&video, 320, 240, 30, 300, Pattern::Colour);
    let properties = folder.path().join("LivelyProperties.json");
    std::fs::write(
        &properties,
        serde_json::to_vec(&json!({
            "saturation": {"type": "slider", "value": -100},
        }))
        .unwrap(),
    )
    .unwrap();
    let long = folder.path().join("reference.mp4");
    write_video(&long, 320, 240, 30, 1800, Pattern::Colour);
    let native = Native::start(&long);
    let minimum = native.changed(4, 0.0);
    assert!(!reddish(minimum), "saturation kept the colour: {minimum:?}");
    let desaturated = |pixel| same_colour(pixel, minimum);
    let mut vlc = Vlc::start(&video, true, Some(&properties));
    let centre = (320, 180);
    vlc.shows("saved saturation applied at start", centre, desaturated);
    vlc.slider("saturation", 0.0);
    vlc.shows("saturation restored", centre, reddish);
    // The "restore defaults" button applies the saved file again.
    vlc.player
        .send(&IpcMessage::LivelyButton(lively_models::LivelyButton {
            is_default: true,
            ..Default::default()
        }));
    vlc.shows("restore button", centre, desaturated);
    vlc.slider("saturation", 0.0);
    vlc.shows("saturation restored again", centre, reddish);
    native.set(4, 1.0);
    for (name, slider, option, value, default) in [
        ("brightness", -100.0, 2, 0.0, 1.0),
        ("contrast", -100.0, 1, 0.0, 1.0),
        ("hue", 100.0, 3, 180.0, 0.0),
    ] {
        let expected = native.changed(option, value);
        vlc.slider(name, slider);
        vlc.shows(&format!("{name} (native {expected:?})"), centre, |pixel| {
            same_colour(pixel, expected)
        });
        native.set(option, default);
        vlc.slider(name, 0.0);
        vlc.shows(&format!("{name} restored"), centre, reddish);
    }
    drop(native);
    // An unknown type and a mute without an audio track change nothing.
    vlc.player.send_line(r#"{"Type":99}"#);
    vlc.player
        .send(&IpcMessage::LivelyCheckbox(lively_models::LivelyCheckbox {
            name: Some("mute".into()),
            value: true,
            ..Default::default()
        }));
    // A 4:3 video in a 16:9 window: `uniform` leaves bars at the sides,
    // `uniformFill` does not, `none` shows it at its own size.
    let side = (20, 180);
    vlc.shows("default scaler", side, |p| !reddish(p));
    vlc.scaler(3);
    vlc.shows("uniformFill", side, reddish);
    vlc.scaler(2);
    vlc.shows("uniform", side, |p| !reddish(p));
    vlc.scaler(1);
    vlc.shows("fill", side, reddish);
    vlc.scaler(0);
    vlc.shows("none, outside", (120, 180), |p| !reddish(p));
    vlc.shows("none, inside", (200, 180), reddish);
    // At four times the speed the ten second clip ends within a few seconds.
    vlc.player.send(&IpcMessage::LivelyReloadCmd(
        lively_models::LivelyReloadCmd::default(),
    ));
    vlc.slider("speed", 4.0);
    let start = std::time::Instant::now();
    let taken = vlc.next_loop() - start;
    assert!(taken < Duration::from_secs(6), "speed: {taken:?}");
    vlc.close();
}

#[test]
#[ignore = "Requires libVLC 3 runtime; set LIVELY_TEST_LIBVLC_DIR and run --ignored"]
fn libvlc_without_hardware_decoding_leaves_the_filters_off() {
    let folder = tempfile::tempdir().unwrap();
    let video = folder.path().join("colour.mp4");
    write_video(&video, 320, 240, 30, 300, Pattern::Colour);
    let mut vlc = Vlc::start(&video, false, None);
    let centre = (320, 180);
    vlc.shows("first frame", centre, reddish);
    vlc.slider("brightness", -100.0);
    vlc.slider("saturation", -100.0);
    std::thread::sleep(Duration::from_secs(1));
    let pixel = capture(vlc.window).pixel(320, 180);
    assert!(reddish(pixel), "a filter ran: {pixel:?}");
    assert!(vlc.player.seen.iter().any(|m| matches!(
        m,
        IpcMessage::LivelyMessageConsole(m)
            if m.message.as_deref().is_some_and(|s| s.contains("filters turned off"))
    )));
    vlc.close();
}

#[test]
#[ignore = "Requires libVLC 3 runtime; set LIVELY_TEST_LIBVLC_DIR and run --ignored"]
fn libvlc_reload_restarts_from_the_beginning() {
    let folder = tempfile::tempdir().unwrap();
    let video = folder.path().join("four-seconds.mp4");
    write_video(&video, 320, 240, 30, 120, Pattern::Ring);
    let mut vlc = Vlc::start(&video, true, None);
    let first = vlc.next_loop();
    // Without the reload the next end would be one second away.
    std::thread::sleep((first + Duration::from_secs(3)) - std::time::Instant::now());
    let sent = std::time::Instant::now();
    vlc.player.send(&IpcMessage::LivelyReloadCmd(
        lively_models::LivelyReloadCmd::default(),
    ));
    let taken = vlc.next_loop() - sent;
    assert!(taken > Duration::from_secs(3), "not restarted: {taken:?}");
    vlc.close();
}

#[test]
#[ignore = "Requires libVLC 3 runtime; set LIVELY_TEST_LIBVLC_DIR and run --ignored"]
fn libvlc_screenshot_answers_success_or_failure() {
    let folder = tempfile::tempdir().unwrap();
    let video = folder.path().join("ring.mp4");
    write_video(&video, 320, 240, 30, 300, Pattern::Ring);
    for hardware in [true, false] {
        let mut vlc = Vlc::start(&video, hardware, None);
        assert!(is_per_monitor_v2(vlc.window), "DISP-05: libVLC player");
        let good = folder.path().join(format!("shot-{hardware}.png"));
        let (name, success) = vlc.screenshot(&good);
        assert!(success, "{:?}", vlc.player.seen);
        assert_eq!(name.as_deref(), good.file_name().unwrap().to_str());
        assert_eq!(&std::fs::read(&good).unwrap()[..8], b"\x89PNG\r\n\x1a\n");
        // The core always asks for `.jpg` (VideoLibVlcPlayer.cs:283). Upstream
        // hands that name to libVLC unchanged and libVLC writes PNG data into
        // it (see `libvlc_direct_snapshot_to_a_jpg_name_shows_what_upstream_writes`),
        // so the file is kept as upstream makes it; it has to decode as the
        // frame, which is what every consumer of it (WIC, WPF) needs.
        let jpeg = folder.path().join(format!("shot-{hardware}.jpg"));
        let (name, success) = vlc.screenshot(&jpeg);
        assert!(success, "{:?}", vlc.player.seen);
        assert_eq!(name.as_deref(), jpeg.file_name().unwrap().to_str());
        let centre = snapshot_pixel(&jpeg);
        assert!(
            centre.iter().all(|c| (30..230).contains(c)) && centre[0].abs_diff(centre[2]) < 12,
            "the .jpg snapshot is not the grey centre of the ring clip: {centre:?}"
        );
        let bad = folder.path().join("no such folder").join("shot.png");
        let (name, success) = vlc.screenshot(&bad);
        assert!(!success && !bad.exists());
        assert_eq!(name.as_deref(), Some("shot.png"));
        let bad_jpeg = folder.path().join("no such folder").join("shot.jpg");
        let (_, success) = vlc.screenshot(&bad_jpeg);
        assert!(!success && !bad_jpeg.exists());
        // The failure is reported, so `close` would find it.
        vlc.player.seen.clear();
        vlc.close();
    }
}

/// What upstream's own call writes for a `.jpg` name: it hands the path to
/// `libvlc_video_take_snapshot` unchanged (Form1.cs:228), so this is the file
/// the original program produces. Printed so the evidence file can state it.
#[test]
#[ignore = "Requires libVLC 3 runtime; set LIVELY_TEST_LIBVLC_DIR and run --ignored"]
fn libvlc_direct_snapshot_to_a_jpg_name_shows_what_upstream_writes() {
    let folder = tempfile::tempdir().unwrap();
    let video = folder.path().join("ring.mp4");
    write_video(&video, 320, 240, 30, 300, Pattern::Ring);
    let (reference, _host) = native_reference(&video);
    std::thread::sleep(Duration::from_millis(1500));
    let target = folder.path().join("direct.jpg");
    let path = CString::new(target.to_str().unwrap()).unwrap();
    // SAFETY: The reference owns the live player; the path is null terminated.
    let result =
        unsafe { (reference.library.take_snapshot)(reference.player, 0, path.as_ptr(), 0, 0) };
    assert_eq!(result, 0);
    let start = std::time::Instant::now();
    while !target.exists() && start.elapsed() < Duration::from_secs(5) {
        std::thread::sleep(Duration::from_millis(50));
    }
    std::thread::sleep(Duration::from_millis(300));
    let head = std::fs::read(&target).unwrap();
    eprintln!("upstream call writes {:02X?} for a .jpg name", &head[..4]);
    assert!(head.starts_with(b"\x89PNG") || head.starts_with(b"\xFF\xD8"));
}

/// libVLC driven by the calls upstream makes, without any code of ours, so the
/// player can be compared with what the driver really shows.
struct Reference {
    library: LibVlc,
    instance: *mut c_void,
    media: *mut c_void,
    player: *mut c_void,
}
impl Drop for Reference {
    fn drop(&mut self) {
        // SAFETY: Each non-null reference is owned here. The window and
        // library outlive stop/release, including unwinding assertions.
        unsafe {
            if !self.player.is_null() {
                (self.library.player_stop)(self.player);
                (self.library.player_release)(self.player);
            }
            if !self.media.is_null() {
                (self.library.media_release)(self.media);
            }
            if !self.instance.is_null() {
                (self.library.release)(self.instance);
            }
        }
    }
}
fn settled_pixel(window: windows::Win32::Foundation::HWND, allow_dark: bool) -> [u8; 3] {
    let start = std::time::Instant::now();
    let mut previous = [0; 3];
    let mut stable = 0;
    loop {
        // SAFETY: Pump only this test thread's windows; MSG is writable.
        unsafe {
            let mut message = MSG::default();
            while PeekMessageW(&mut message, None, 0, 0, PM_REMOVE).as_bool() {
                let _ = TranslateMessage(&message);
                DispatchMessageW(&message);
            }
        }
        let pixel = capture(window).pixel(320, 180);
        stable = if pixel == previous { stable + 1 } else { 0 };
        if start.elapsed() > Duration::from_secs(1) && stable >= 5 && (allow_dark || pixel[0] > 40)
        {
            return pixel;
        }
        // The native reference can spend several seconds initializing D3D11
        // under load. Keep the adjustment deadline strict once a frame exists.
        let timeout = if allow_dark { 5 } else { 15 };
        assert!(
            start.elapsed() < Duration::from_secs(timeout),
            "no stable frame: {pixel:?}"
        );
        previous = pixel;
        std::thread::sleep(Duration::from_millis(50));
    }
}

fn native_reference(video: &Path) -> (Reference, HostWindow) {
    dpi_aware();
    let host = HostWindow::new("Native VLC reference", (640, 360), [30; 3]).unwrap();
    host.show();
    let native = std::env::var_os("LIVELY_TEST_LIBVLC_DIR").expect("LIVELY_TEST_LIBVLC_DIR");
    let mut reference = Reference {
        library: LibVlc::load(Path::new(&native)).unwrap(),
        instance: std::ptr::null_mut(),
        media: std::ptr::null_mut(),
        player: std::ptr::null_mut(),
    };
    let path = CString::new(video.to_str().unwrap()).unwrap();
    let arguments = [
        c"--no-audio".as_ptr(),
        c"--no-stats".as_ptr(),
        c"--no-osd".as_ptr(),
    ];
    // SAFETY: Calls use the libVLC 3 ABI. Strings stay live through each call;
    // native references are immediately stored in the guard before asserting.
    unsafe {
        reference.instance = (reference.library.new)(arguments.len() as i32, arguments.as_ptr());
        assert!(!reference.instance.is_null());
        reference.media = (reference.library.media_new_path)(reference.instance, path.as_ptr());
        assert!(!reference.media.is_null());
        (reference.library.media_add_option)(reference.media, c":avcodec-hw=any".as_ptr());
        reference.player = (reference.library.player_new)(reference.instance);
        assert!(!reference.player.is_null());
        (reference.library.player_set_hwnd)(reference.player, host.hwnd().0);
        (reference.library.set_adjust_int)(reference.player, 0, 1); // Enable
        (reference.library.player_set_media)(reference.player, reference.media);
        assert_eq!((reference.library.player_play)(reference.player), 0);
    }
    (reference, host)
}

/// Two captures of the same picture through the same driver.
fn same_colour(a: [u8; 3], b: [u8; 3]) -> bool {
    a.into_iter().zip(b).all(|(a, b)| a.abs_diff(b) <= 3)
}

/// libVLC driven directly, as upstream drives it. Its picture is what the player
/// must show for the same adjust calls: some drivers (libVLC 3.0.21 on D3D11
/// here) tint a picture without saturation and turn it black at zero contrast or
/// a reversed hue, where neutral grey or other colours would be expected.
struct Native {
    // Declared before the window so libVLC is released first.
    reference: Reference,
    host: HostWindow,
    default: [u8; 3],
}

impl Native {
    /// `video` has to be longer than the test: the reference does not loop.
    fn start(video: &Path) -> Self {
        let (reference, host) = native_reference(video);
        let default = settled_pixel(host.hwnd(), false);
        assert!(
            reddish(default),
            "reference did not decode colour: {default:?}"
        );
        Self {
            reference,
            host,
            default,
        }
    }

    /// Set one adjust option and report the picture, which has to differ from
    /// the default one.
    fn changed(&self, option: u32, value: f32) -> [u8; 3] {
        self.set(option, value);
        let pixel = settled_pixel(self.host.hwnd(), true);
        assert!(
            !same_colour(pixel, self.default),
            "native option {option} had no effect: {pixel:?}"
        );
        pixel
    }

    fn set(&self, option: u32, value: f32) {
        // SAFETY: The reference owns the live player; the option is one of its own.
        unsafe { (self.reference.library.set_adjust_float)(self.reference.player, option, value) };
    }
}

#[test]
#[ignore = "Requires libVLC 3 runtime; set LIVELY_TEST_LIBVLC_DIR and run --ignored"]
fn libvlc_property_output_matches_direct_native_calls() {
    let folder = tempfile::tempdir().unwrap();
    let video = folder.path().join("colour.mp4");
    write_video(&video, 320, 240, 30, 1800, Pattern::Colour);
    let properties = folder.path().join("LivelyProperties.json");
    std::fs::write(
        &properties,
        r#"{"saturation":{"type":"slider","value":-100}}"#,
    )
    .unwrap();
    let (reference, host) = native_reference(&video);
    let native_default = settled_pixel(host.hwnd(), false);
    assert!(
        reddish(native_default),
        "reference did not decode colour: {native_default:?}"
    );
    // SAFETY: The reference owns the live player; option 4 is Saturation.
    unsafe { (reference.library.set_adjust_float)(reference.player, 4, 0.0) };
    let native_minimum = settled_pixel(host.hwnd(), false);
    let spread =
        |p: [u8; 3]| u16::from(p.into_iter().max().unwrap() - p.into_iter().min().unwrap());
    assert!(
        spread(native_minimum) * 2 < spread(native_default),
        "native saturation had no effect"
    );

    let mut vlc = Vlc::start(&video, true, Some(&properties));
    let saved_minimum = settled_pixel(vlc.window, false);
    let matches = same_colour;
    assert!(
        matches(saved_minimum, native_minimum),
        "saved IPC {saved_minimum:?}, native {native_minimum:?}"
    );
    vlc.slider("saturation", 0.0);
    let ipc_default = settled_pixel(vlc.window, false);
    assert!(
        matches(ipc_default, native_default),
        "default IPC {ipc_default:?}, native {native_default:?}"
    );
    vlc.slider("saturation", -100.0);
    let ipc_minimum = settled_pixel(vlc.window, false);
    assert!(
        matches(ipc_minimum, native_minimum),
        "live IPC {ipc_minimum:?}, native {native_minimum:?}"
    );
    eprintln!(
        "direct native default={native_default:?}, minimum={native_minimum:?}; IPC saved minimum={saved_minimum:?}, restored default={ipc_default:?}"
    );
    // Restore saturation, then compare independent upstream endpoint values
    // for the other image sliders. No assumed driver colour response is used.
    // SAFETY: The reference owns the live player; 4 is Saturation.
    unsafe { (reference.library.set_adjust_float)(reference.player, 4, 1.0) };
    vlc.slider("saturation", 0.0);
    for (name, slider, option, value, default) in [
        ("brightness", -100.0, 2, 0.0, 1.0),
        ("contrast", -100.0, 1, 0.0, 1.0),
        ("hue", 100.0, 3, 180.0, 0.0),
        ("saturation", 100.0, 4, 3.0, 1.0),
    ] {
        // SAFETY: All options and values are libVLC 3's documented ranges;
        // the player remains live until the guard is dropped below.
        unsafe { (reference.library.set_adjust_float)(reference.player, option, value) };
        vlc.slider(name, slider);
        let expected = settled_pixel(host.hwnd(), true);
        let actual = settled_pixel(vlc.window, true);
        assert!(
            matches(actual, expected),
            "{name}: IPC {actual:?}, native {expected:?}"
        );
        assert!(
            !matches(expected, native_default),
            "native {name} had no visible effect"
        );
        eprintln!("{name}: direct native={expected:?}, IPC={actual:?}");
        // SAFETY: Same live player and option, restored to its native default.
        unsafe { (reference.library.set_adjust_float)(reference.player, option, default) };
        vlc.slider(name, 0.0);
        let restored_native = settled_pixel(host.hwnd(), false);
        let restored_ipc = settled_pixel(vlc.window, false);
        assert!(
            matches(restored_native, native_default),
            "native {name} did not reset: {restored_native:?}"
        );
        assert!(
            matches(restored_ipc, native_default),
            "IPC {name} did not reset: {restored_ipc:?}"
        );
    }
    vlc.close();
}
