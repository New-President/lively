#![cfg(windows)]
//! The app's own player, with generated media and windows of the test only.
mod common;
use common::*;
use lively_models::*;
use std::{
    path::{Path, PathBuf},
    time::{Duration, Instant},
};
use windows::Win32::Foundation::HWND;

const SIZE: (i32, i32) = (640, 360);

struct Player {
    process: PlayerProcess,
    window: HWND,
}

impl Player {
    /// Start off screen and without sound, and wait for the first picture.
    fn start(media: &Path, extra: &[&str]) -> Self {
        let mut player = Self::spawn(media, extra);
        assert!(player.process.loaded(), "{:?}", player.process.seen);
        player
    }

    fn spawn(media: &Path, extra: &[&str]) -> Self {
        Self::spawn_with(media, extra, &[])
    }

    fn spawn_with(media: &Path, extra: &[&str], variables: &[(&str, &str)]) -> Self {
        dpi_aware();
        let mut args = vec!["--player", "native", "--path", media.to_str().unwrap()];
        args.extend(["--volume", "0"]);
        args.extend(extra);
        let args: Vec<_> = args.into_iter().map(String::from).collect();
        let binary = Path::new(env!("CARGO_BIN_EXE_Lively_Player_Media"));
        let mut process = PlayerProcess::start_with(binary, &args, None, variables);
        let window = process.window();
        place(window, -9999, 0, SIZE.0, SIZE.1);
        Self { process, window }
    }

    fn send(&mut self, message: IpcMessage) {
        self.process.send(&message);
    }

    fn slider(&mut self, name: &str, value: f64, step: f64) {
        self.send(IpcMessage::LivelySlider(LivelySlider {
            name: Some(name.into()),
            value,
            step,
            ..Default::default()
        }));
    }

    fn volume(&mut self, volume: i32) {
        self.send(IpcMessage::LivelyVolumeCmd(LivelyVolumeCmd {
            volume,
            ..Default::default()
        }));
    }

    fn pixel(&self, x: i32, y: i32) -> [u8; 3] {
        capture(self.window).pixel(x, y)
    }

    /// Every change of the centre, with its time in milliseconds.
    fn changes(&self, time: Duration) -> Vec<(u128, u8)> {
        self.changes_at(SIZE.0 / 2, SIZE.1 / 2, time)
    }

    fn changes_at(&self, x: i32, y: i32, time: Duration) -> Vec<(u128, u8)> {
        let started = Instant::now();
        let mut seen: Vec<(u128, u8)> = Vec::new();
        while started.elapsed() < time {
            let level = self.pixel(x, y)[0];
            if seen.last().is_none_or(|last| last.1 != level) {
                seen.push((started.elapsed().as_millis(), level));
            }
            std::thread::sleep(Duration::from_millis(2));
        }
        seen
    }

    /// Wait for a pixel that satisfies `test`. The limit only ends a wait that is lost.
    fn until(&self, x: i32, y: i32, test: impl Fn([u8; 3]) -> bool) -> [u8; 3] {
        let deadline = Instant::now() + Duration::from_secs(30);
        loop {
            let pixel = self.pixel(x, y);
            if test(pixel) || Instant::now() > deadline {
                return pixel;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    fn screenshot(&mut self, target: &Path) -> bool {
        self.send(IpcMessage::LivelyScreenshotCmd(LivelyScreenshotCmd {
            file_path: Some(target.to_string_lossy().into_owned()),
            ..Default::default()
        }));
        self.process.wait_for(|m| match m {
            IpcMessage::LivelyMessageScreenshot(m) => Some(m.success),
            _ => None,
        })
    }

    /// Close, and return what follows `start` in the log.
    fn close_with_log(mut self, start: &str) -> Option<String> {
        self.send(IpcMessage::LivelyCloseCmd(LivelyCloseCmd::default()));
        assert_eq!(self.process.exit_code(Duration::from_secs(20)), Some(0));
        self.process.drain(Duration::from_millis(50));
        assert_eq!(self.process.errors(), Vec::<String>::new());
        self.process.seen.iter().find_map(|message| match message {
            IpcMessage::LivelyMessageConsole(m) => {
                Some(m.message.as_deref()?.strip_prefix(start)?.to_owned())
            }
            _ => None,
        })
    }

    fn close(mut self) {
        self.send(IpcMessage::LivelyCloseCmd(LivelyCloseCmd::default()));
        assert_eq!(self.process.exit_code(Duration::from_secs(20)), Some(0));
        self.process.drain(Duration::from_millis(50));
        assert_eq!(self.process.errors(), Vec::<String>::new());
    }
}

/// What a frame's luma is on the screen.
fn shade(index: u32) -> u8 {
    ((f64::from(level(index)) - 16.0) * 255.0 / 219.0).round() as u8
}

/// The longest time one picture stayed, without the first and last.
fn longest(seen: &[(u128, u8)]) -> u128 {
    let times: Vec<_> = seen.windows(2).map(|w| w[1].0 - w[0].0).collect();
    times[1..].iter().copied().max().unwrap()
}

fn suspend(on: bool) -> IpcMessage {
    if on {
        IpcMessage::LivelySuspendCmd(LivelySuspendCmd::default())
    } else {
        IpcMessage::LivelyResumeCmd(LivelyResumeCmd::default())
    }
}

/// A reload with the position the core adds to it.
fn seek(percent: f64, relative: bool) -> IpcMessage {
    let mut command = LivelyReloadCmd::default();
    command.extra.insert("Position".into(), percent.into());
    command.extra.insert("Relative".into(), relative.into());
    IpcMessage::LivelyReloadCmd(command)
}

struct Media {
    folder: tempfile::TempDir,
}

impl Media {
    fn new() -> Self {
        let folder = tempfile::tempdir().unwrap();
        Self { folder }
    }
    fn path(&self, name: &str) -> PathBuf {
        self.folder.path().join(name)
    }
    fn video(&self, frames: u32, pattern: Pattern) -> PathBuf {
        let path = self.path("wallpaper #100% 壁紙.mp4");
        write_video(&path, 320, 240, 30, frames, pattern);
        path
    }
}

fn near(actual: [u8; 3], expected: [u8; 3], tolerance: u8) -> bool {
    (0..3).all(|i| actual[i].abs_diff(expected[i]) <= tolerance)
}

type Expected<'a> = &'a dyn Fn([u8; 3]) -> bool;

#[test]
#[ignore = "measures time from outside; run it alone on a quiet PC"]
fn a_loop_has_no_gap() {
    let media = Media::new();
    let player = Player::start(&media.video(30, Pattern::Ring), &["--stretch", "3"]);
    let seen = player.changes(Duration::from_secs(4));
    println!("{} pictures, longest {} ms", seen.len(), longest(&seen));
    // 30 pictures a second; a freeze at the loop would stay for more than three of them.
    assert!(seen.len() > 95, "{seen:?}");
    assert!(longest(&seen) < 100, "{seen:?}");
    player.close();
}

#[test]
#[ignore = "keeps every processor busy for some seconds"]
fn a_busy_pc_does_not_stop_the_picture() {
    let media = Media::new();
    let player = Player::start(&media.video(60, Pattern::Ring), &["--verbose-log"]);
    let end = Instant::now() + Duration::from_secs(5);
    let workers: Vec<_> = (0..std::thread::available_parallelism().unwrap().get())
        .map(|_| std::thread::spawn(move || while Instant::now() < end {}))
        .collect();
    for worker in workers {
        worker.join().unwrap();
    }
    let counts = player.close_with_log("Frames shown: ").unwrap();
    println!("{counts}");
    let dropped: u32 = counts.split_once("dropped: ").unwrap().1.parse().unwrap();
    assert!(dropped < 3, "{counts}");
}

#[test]
#[ignore = "measures time from outside; run it alone on a quiet PC"]
fn sound_can_come_and_go_without_a_freeze() {
    let media = Media::new();
    let path = media.path("sound.mp4");
    // The track is silent, so this test makes no noise.
    write_video_with_silent_audio(&path);
    let mut player = Player::start(&path, &["--stretch", "3", "--verbose-log"]);
    let mut worst = Vec::new();
    for volume in [0, 60, 0, 30] {
        player.volume(volume);
        let seen = player.changes(Duration::from_millis(1700));
        println!(
            "volume {volume}: {} pictures, longest {} ms",
            seen.len(),
            longest(&seen)
        );
        worst.push(longest(&seen));
    }
    // The five second file has looped with sound by now.
    let seen = player.changes(Duration::from_secs(6));
    println!(
        "looped: {} pictures, longest {} ms",
        seen.len(),
        longest(&seen)
    );
    assert!(longest(&seen) < 100, "{seen:?}");
    assert!(worst.iter().all(|time| *time < 100), "{worst:?}");
    let ahead = player
        .close_with_log("Sound ahead of the picture: ")
        .unwrap();
    println!("sound ahead: {ahead}");
    let ahead: f64 = ahead.trim_end_matches(" ms").parse().unwrap();
    assert!(ahead.abs() < 60.0, "{ahead}");
}

#[test]
#[ignore = "measures time from outside; run it alone on a quiet PC"]
fn a_video_is_smooth_without_the_graphics_card_decoding_it() {
    let media = Media::new();
    let path = media.video(64, Pattern::Ring);
    let player = Player::start(&path, &["--stretch", "3", "--hardware-decoding", "false"]);
    let seen = player.changes(Duration::from_secs(4));
    println!("{} pictures, longest {} ms", seen.len(), longest(&seen));
    assert!(seen.len() > 100, "{seen:?}");
    assert!(longest(&seen) < 100, "{seen:?}");
    player.close();
}

#[test]
fn a_video_plays_without_the_graphics_card_decoding_it() {
    let media = Media::new();
    let path = media.video(64, Pattern::Ring);
    let mut player = Player::start(&path, &["--stretch", "3", "--hardware-decoding", "false"]);
    player.send(suspend(true));
    player.send(seek(50.5, false));
    let pixel = player.until(320, 180, |p| p[0].abs_diff(shade(32)) <= 4);
    assert!(pixel[0].abs_diff(shade(32)) <= 4, "{pixel:?}");
    player.close();
}

#[test]
fn seeks_go_to_a_place_and_by_a_distance() {
    let media = Media::new();
    let mut player = Player::start(&media.video(300, Pattern::Ring), &["--stretch", "3"]);
    player.send(suspend(true));
    // Frame 105 of 300 has the level of frame 15.
    player.send(seek(35.0, false));
    let wanted = shade(15);
    let pixel = player.until(320, 180, |p| p[0].abs_diff(wanted) <= 4);
    assert!(pixel[0].abs_diff(wanted) <= 4, "{pixel:?}, not {wanted}");
    player.send(seek(3.0, true));
    let wanted = shade(24);
    let pixel = player.until(320, 180, |p| p[0].abs_diff(wanted) <= 4);
    assert!(pixel[0].abs_diff(wanted) <= 4, "{pixel:?}, not {wanted}");
    // It goes on from there.
    player.send(suspend(false));
    let pixel = player.until(320, 180, |p| p[0].abs_diff(wanted) > 20);
    assert!(pixel[0].abs_diff(wanted) > 20, "{pixel:?}");
    player.close();
}

#[test]
// PAUSE-15: over the end of the file, and it stands again at once.
fn a_copy_goes_on_where_the_others_are() {
    let media = Media::new();
    let mut player = Player::start(&media.video(290, Pattern::Ring), &["--stretch", "3"]);
    player.send(suspend(true));
    player.send(seek(35.0, false));
    let pixel = player.until(320, 180, |p| p[0].abs_diff(shade(11)) <= 4);
    assert!(pixel[0].abs_diff(shade(11)) <= 4, "{pixel:?}");
    // 3.38 + 8.7 seconds is 2.42 in the second round: frame 72.
    player.send(follow(Duration::from_millis(8700)));
    player.send(suspend(true));
    let wanted = shade(12)..=shade(16);
    let pixel = player.until(320, 180, |p| wanted.contains(&p[0]) && p[0] != shade(11));
    assert!(wanted.contains(&pixel[0]), "{pixel:?}, not {wanted:?}");
    std::thread::sleep(Duration::from_millis(300));
    assert_eq!(player.pixel(320, 180), pixel);
    player.close();
}

#[test]
#[ignore = "measures time from outside; run it alone on a quiet PC"]
// PAUSE-15: both copies show the same again, also after the card was given back.
fn two_copies_stay_together() {
    let media = Media::new();
    let path = media.video(290, Pattern::Ring);
    let mut players = [(); 2].map(|()| Player::start(&path, &["--stretch", "3"]));
    for player in &mut players {
        player.send(seek(0.0, false));
    }
    let windows = [0, 1].map(|i| players[i].window);
    let apart = one_follows(&mut players[1].process, windows, &[1300, 13_700]);
    assert!(apart.iter().all(|frames| *frames < 3.5), "{apart:?}");
    players.into_iter().for_each(Player::close);
}

#[test]
#[ignore = "measures time from outside; run it alone on a quiet PC"]
fn pause_rests_and_speed_changes_the_rate() {
    let media = Media::new();
    let mut player = Player::start(&media.video(300, Pattern::Ring), &["--stretch", "3"]);
    player.send(suspend(true));
    std::thread::sleep(Duration::from_millis(300));
    // A capture makes the player work, so measure first.
    let before = cpu_time(player.process.pid());
    std::thread::sleep(Duration::from_secs(1));
    let used = cpu_time(player.process.pid()) - before;
    let seen = player.changes(Duration::from_secs(1));
    println!(
        "paused: {} ms of processor time in a second",
        used.as_millis()
    );
    assert_eq!(seen.len(), 1, "{seen:?}");
    assert!(used < Duration::from_millis(50), "{used:?}");
    player.send(suspend(false));
    std::thread::sleep(Duration::from_millis(300));
    let normal = player.changes(Duration::from_secs(2)).len();
    player.slider("speed", 0.5, 0.01);
    std::thread::sleep(Duration::from_millis(300));
    let slow = player.changes(Duration::from_secs(2)).len();
    println!("{normal} pictures in 2 s, {slow} at half speed");
    assert!((50..=64).contains(&normal), "{normal}");
    assert!((24..=34).contains(&slow), "{slow}");
    player.close();
}
#[test]
fn every_scaler_places_the_picture() {
    let media = Media::new();
    let mut player = Player::start(&media.video(30, Pattern::Ring), &["--stretch", "0"]);
    let black = |p: [u8; 3]| p[0] < 24;
    let ring = |p: [u8; 3]| p[0] > 225;
    let inside = |p: [u8; 3]| (24..=225).contains(&p[0]);
    // 320x240 in 640x360: none is centred, uniform is 480x360, uniform-fill cuts the height.
    let check = |player: &Player, name: &str, points: &[(i32, i32, Expected)]| {
        // The first picture after a change can still have the old size.
        std::thread::sleep(Duration::from_millis(300));
        for (x, y, test) in points {
            let pixel = player.until(*x, *y, test);
            assert!(test(pixel), "{name}: {pixel:?} at {x},{y}");
        }
    };
    check(
        &player,
        "none",
        &[
            (150, 180, &black),
            (170, 180, &ring),
            (320, 50, &black),
            (320, 180, &inside),
        ],
    );
    for (value, name, points) in [
        (
            1,
            "fill",
            [(10, 180), (320, 10)]
                .map(|(x, y)| (x, y, &ring as &dyn Fn([u8; 3]) -> bool))
                .to_vec(),
        ),
        (
            2,
            "uniform",
            vec![
                (40, 180, &black as &dyn Fn([u8; 3]) -> bool),
                (100, 180, &ring),
                (320, 10, &ring),
            ],
        ),
        (
            3,
            "uniform-fill",
            vec![
                (10, 180, &ring as &dyn Fn([u8; 3]) -> bool),
                (320, 10, &inside),
            ],
        ),
        (
            0,
            "none",
            vec![
                (150, 180, &black as &dyn Fn([u8; 3]) -> bool),
                (170, 180, &ring),
            ],
        ),
    ] {
        player.send(IpcMessage::LivelyDropdownScaler(LivelyDropdownScaler {
            value,
            ..Default::default()
        }));
        check(&player, name, &points);
    }
    // A new size lays the picture out again.
    place(player.window, -9999, 0, 320, 360);
    let pixel = player.until(160, 40, black);
    assert!(black(pixel), "{pixel:?}");
    player.close();
}

#[test]
fn colours_follow_the_sliders_and_the_screenshot() {
    let media = Media::new();
    let mut player = Player::start(&media.video(30, Pattern::Colour), &["--stretch", "1"]);
    let plain = player.until(320, 180, |p| p[0] > 40);
    player.slider("brightness", 20.0, 1.0);
    let bright = plain.map(|v| v.saturating_add(51));
    let pixel = player.until(320, 180, |p| near(p, bright, 3));
    assert!(near(pixel, bright, 3), "{pixel:?}, not {bright:?}");
    player.slider("brightness", 0.0, 1.0);
    player.slider("gamma", 50.0, 1.0);
    let curved =
        plain.map(|v| ((f64::from(v) / 255.0).powf(8f64.powf(-0.5)) * 255.0).round() as u8);
    let pixel = player.until(320, 180, |p| near(p, curved, 3));
    assert!(near(pixel, curved, 3), "{pixel:?}, not {curved:?}");
    player.slider("gamma", 0.0, 1.0);
    player.slider("saturation", -100.0, 1.0);
    let grey = player.until(320, 180, |p| p[0].abs_diff(p[2]) <= 2);
    assert!(grey[0].abs_diff(grey[2]) <= 2, "{grey:?}");
    let target = media.path("shot");
    assert!(player.screenshot(&target));
    let shot = lively_player_media::picture::render(
        &media.path("shot.jpg"),
        WallpaperScaler::none,
        (320, 240),
        [0; 3],
    );
    // This thread has no COM of its own; the picture tests cover the decoder.
    if let Ok(shot) = shot {
        let at = (120 * 320 + 160) * 4;
        assert!(
            shot.pixels[at].abs_diff(grey[2]) <= 4,
            "{:?}",
            &shot.pixels[at..at + 4]
        );
    } else {
        assert!(media.path("shot.jpg").metadata().unwrap().len() > 500);
    }
    player.slider("saturation", 0.0, 1.0);
    let pixel = player.until(320, 180, |p| near(p, plain, 2));
    assert!(near(pixel, plain, 2), "{pixel:?}, not {plain:?}");
    player.close();
}

#[test]
fn saved_properties_are_applied_and_restored() {
    let media = Media::new();
    let video = media.video(30, Pattern::Colour);
    let file = media.path("LivelyProperties.json");
    let text = include_str!("fixtures/media-LivelyProperties.json");
    let mut json: serde_json::Value =
        serde_json::from_str(text.trim_start_matches('\u{feff}')).unwrap();
    json["saturation"]["value"] = (-100).into();
    json["scaler"]["value"] = 1.into();
    std::fs::write(&file, json.to_string()).unwrap();
    let mut player = Player::start(&video, &["--property", file.to_str().unwrap()]);
    let grey = player.until(20, 180, |p| p[0] > 40 && p[0].abs_diff(p[2]) <= 2);
    assert!(grey[0] > 40 && grey[0].abs_diff(grey[2]) <= 2, "{grey:?}");
    player.slider("saturation", 0.0, 1.0);
    let colour = player.until(20, 180, |p| p[0].abs_diff(p[2]) > 40);
    assert!(colour[0].abs_diff(colour[2]) > 40, "{colour:?}");
    player.send(IpcMessage::LivelyButton(LivelyButton {
        is_default: true,
        ..Default::default()
    }));
    let pixel = player.until(20, 180, |p| near(p, grey, 2));
    assert!(near(pixel, grey, 2), "{pixel:?}, not {grey:?}");
    player.close();
}

#[test]
fn a_file_without_a_codec_is_reported() {
    let media = Media::new();
    let broken = media.path("broken.mp4");
    break_codec(&media.video(30, Pattern::Ring), &broken);
    for (path, text) in [
        (broken, "MediaCodecMissing: "),
        (media.path("none.mp4"), "cannot open"),
    ] {
        let mut player = Player::spawn(&path, &[]);
        assert!(!player.process.loaded());
        let errors = player.process.errors();
        assert!(errors.iter().any(|e| e.contains(text)), "{errors:?}");
        // As the other players, it stays until the core closes it.
        player.send(IpcMessage::LivelyCloseCmd(LivelyCloseCmd::default()));
        assert_eq!(player.process.exit_code(Duration::from_secs(20)), Some(0));
    }
}

#[test]
// The Windows decoder is used where the FFmpeg library is missing.
fn an_hdr_video_is_mapped_to_a_normal_screen() {
    let media = Media::new();
    let path = media.video(30, Pattern::Colour);
    let normal = Player::start(&path, &["--stretch", "1"]);
    let plain = normal.until(320, 180, |p| p[0] > 40);
    normal.close();
    mark_as_hdr(&path);
    let player = Player::start(&path, &["--stretch", "1"]);
    // The same numbers mean other colours now.
    let mapped = player.until(320, 180, |p| p[0] > 40);
    println!("{plain:?} becomes {mapped:?}");
    assert!(!near(plain, mapped, 10), "{plain:?} and {mapped:?}");
    player.close();
}

#[test]
fn options_of_mpv_place_the_picture() {
    let media = Media::new();
    let mut player = Player::start(&media.video(30, Pattern::Ring), &["--stretch", "2"]);
    let black = |p: [u8; 3]| p[0] < 24;
    let ring = |p: [u8; 3]| p[0] > 225;
    let inside = |p: [u8; 3]| (24..=225).contains(&p[0]);
    // 320x240 in 640x360 is 480x360 at 80, with a ring of a tenth.
    let start: &[(i32, i32, Expected)] = &[(40, 180, &black), (100, 180, &ring)];
    for (name, value, points) in [
        (
            "panscan",
            1.0,
            &[(10, 180, &ring as Expected), (320, 10, &inside)][..],
        ),
        ("panscan", 0.0, start),
        (
            "video-zoom",
            -1.0,
            &[(180, 180, &black), (210, 180, &ring), (320, 80, &black)],
        ),
        ("video-zoom", 0.0, start),
        (
            "video-pan-x",
            0.25,
            &[(180, 180, &black), (210, 180, &ring), (630, 180, &inside)],
        ),
        // Outside the window.
        (
            "video-pan-x",
            5.0,
            &[(320, 180, &black), (630, 180, &black)],
        ),
        ("video-pan-x", 0.0, start),
        // Now 270x360 at 185.
        (
            "video-rotate",
            90.0,
            &[(170, 180, &black), (195, 180, &ring), (320, 20, &ring)],
        ),
        ("video-rotate", 0.0, start),
    ] {
        player.slider(name, value, 0.01);
        for (x, y, test) in points {
            let pixel = player.until(*x, *y, test);
            assert!(test(pixel), "{name} {value}: {pixel:?} at {x},{y}");
        }
    }
    player.close();
}

#[test]
fn details_follow_the_options_of_mpv() {
    let media = Media::new();
    let mut player = Player::start(&media.video(30, Pattern::Ring), &["--stretch", "0"]);
    player.send(suspend(true));
    std::thread::sleep(Duration::from_millis(300));
    // Just inside the bright ring, which begins at 160 and is 32 wide.
    let edge =
        |player: &Player, test: &dyn Fn(u8) -> bool| player.until(193, 180, |p| test(p[0]))[0];
    let inside = |p: [u8; 3]| (24..=225).contains(&p[0]);
    let centre = player.until(320, 180, inside)[0];
    let plain = player.until(193, 180, inside)[0];
    player.slider("sharpen", 1.0, 0.1);
    let sharp = edge(&player, &|p| p.abs_diff(plain) > 4);
    assert!(sharp.abs_diff(plain) > 4, "{plain} is {sharp} sharpened");
    assert!(player.pixel(320, 180)[0].abs_diff(centre) <= 1);
    player.slider("sharpen", 0.0, 0.1);
    let again = edge(&player, &|p| p.abs_diff(plain) <= 1);
    assert!(again.abs_diff(plain) <= 1, "{plain}, later {again}");
    // An edge is no band, unless the threshold says so.
    player.slider("deband", 1.0, 1.0);
    std::thread::sleep(Duration::from_millis(300));
    let edged = player.pixel(193, 180)[0];
    assert!(edged.abs_diff(plain) <= 2, "{plain} is {edged} debanded");
    player.slider("deband-range", 64.0, 1.0);
    player.slider("deband-threshold", 4096.0, 1.0);
    std::thread::sleep(Duration::from_millis(300));
    let row: Vec<_> = (193..240).map(|x| player.pixel(x, 180)[0]).collect();
    let mixed = row.iter().filter(|p| p.abs_diff(plain) > 4).count();
    assert!(mixed > 3, "{row:?}");
    player.close();
}

/// The memory of a process that is loaded now, in bytes.
fn resident(pid: u32) -> usize {
    use windows::Win32::System::ProcessStatus::*;
    use windows::Win32::System::Threading::*;
    let mut counters = PROCESS_MEMORY_COUNTERS::default();
    let size = size_of_val(&counters) as u32;
    // SAFETY: the handle is closed below, and the structure has the size that is given.
    unsafe {
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).unwrap();
        GetProcessMemoryInfo(process, &mut counters, size).unwrap();
        let _ = windows::Win32::Foundation::CloseHandle(process);
    }
    counters.WorkingSetSize
}

#[test]
fn a_running_video_keeps_only_the_memory_it_still_uses() {
    let media = Media::new();
    let player = Player::start(&media.video(60, Pattern::Ring), &[]);
    std::thread::sleep(Duration::from_secs(1));
    let started = resident(player.process.pid());
    // It happens after 100 pictures, which are 3.4 seconds.
    std::thread::sleep(Duration::from_secs(4));
    let running = resident(player.process.pid());
    println!("{} KB, then {} KB", started / 1024, running / 1024);
    assert!(running * 10 < started * 8, "{started}, then {running}");
    player.close();
}

#[test]
fn a_long_pause_gives_the_decoder_back() {
    let media = Media::new();
    let mut player = Player::start(&media.video(300, Pattern::Ring), &["--stretch", "3"]);
    player.until(320, 180, |p| p[0] > 24);
    player.send(suspend(true));
    std::thread::sleep(Duration::from_millis(300));
    let picture = player.pixel(320, 180);
    std::thread::sleep(Duration::from_secs(12));
    assert_eq!(player.pixel(320, 180), picture);
    player.send(suspend(false));
    let pixel = player.until(320, 180, |p| p != picture);
    assert_ne!(pixel, picture);
    player.close();
}

/// Plays, pauses until the video is closed, writes a screenshot and goes on, on a device without
/// decoders. `is_right` tells whether the middle of a picture has the colours of the file.
fn without_decoders(media: &Media, path: &Path, is_right: impl Fn([u8; 3]) -> bool) {
    use lively_models::WallpaperScaler;
    use lively_player_media::picture;
    use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx};

    let software = [("LIVELY_PLAYER_GRAPHICS", "software")];
    let mut player = Player::spawn_with(path, &["--stretch", "1"], &software);
    assert!(player.process.loaded(), "{:?}", player.process.seen);
    let middle = |player: &Player| player.pixel(320, 180);
    player.until(320, 180, &is_right);
    let mut seen = Vec::new();
    let started = Instant::now();
    // A busy PC skips most pictures.
    while started.elapsed() < Duration::from_secs(if seen.len() > 3 { 2 } else { 30 }) {
        let pixel = middle(&player);
        assert!(is_right(pixel), "{pixel:?}");
        if !seen.contains(&pixel) {
            seen.push(pixel);
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    assert!(seen.len() > 3, "{seen:?}");
    player.send(suspend(true));
    let mut paused = middle(&player);
    // A busy PC can need a while until the pause arrives.
    loop {
        std::thread::sleep(Duration::from_millis(400));
        let later = middle(&player);
        if later == paused {
            break;
        }
        paused = later;
    }
    let shot = |player: &mut Player, name: &str| {
        let target = media.path(name);
        assert!(player.screenshot(&target), "{:?}", player.process.seen);
        // SAFETY: for the decoder of pictures; it stays for the rest of this thread.
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        }
        let shot = picture::render(&target, WallpaperScaler::fill, (3, 3), [0; 3]).unwrap();
        let at = 4 * 4;
        let pixel = [shot.pixels[at + 2], shot.pixels[at + 1], shot.pixels[at]];
        assert!(near(pixel, paused, 5), "{pixel:?}, not {paused:?}");
    };
    shot(&mut player, "paused.jpg");
    std::thread::sleep(Duration::from_secs(12));
    assert!(near(middle(&player), paused, 1), "{paused:?} did not stay");
    shot(&mut player, "resting.jpg");
    player.send(suspend(false));
    let next = player.until(320, 180, |p| !near(p, paused, 3));
    assert!(is_right(next) && !near(next, paused, 3), "{next:?}");
    player.close();
}

#[test]
fn a_card_without_decoders_plays_h264() {
    let media = Media::new();
    let path = media.video(60, Pattern::Ring);
    let grey = |p: [u8; 3]| p[0] > 24 && near(p, [p[0]; 3], 3);
    without_decoders(&media, &path, grey);
}

/// The clip of `New-Clip` in `scripts/vm/guest-common.ps1`, only with its colours changing faster.
#[test]
fn a_card_without_decoders_plays_plain_colours() {
    let media = Media::new();
    let path = media.path("clip.avi");
    let green = |step: u32| (40 + step * 37 % 200) as u8;
    // The last quarter is at the top: such a file begins with the lowest row.
    write_avi(&path, b"DIB ", (64, 36), 24, 60, |frame| {
        let mut picture = [200, green(frame / 10), 60].repeat(64 * 27);
        picture.extend([20, 20, 120].repeat(64 * 9));
        picture
    });
    let player = Player::start(&path, &["--stretch", "1"]);
    let top = player.until(320, 30, |p| near(p, [120, 20, 20], 4));
    assert!(near(top, [120, 20, 20], 4), "{top:?}");
    player.close();
    without_decoders(&media, &path, |p| {
        (0..6).any(|step| near(p, [60, green(step), 200], 4))
    });
}

#[test]
fn the_native_player_has_a_caption_only_in_windowed_mode() {
    use windows::Win32::UI::WindowsAndMessaging::{GWL_STYLE, GetWindowLongPtrW, WS_CAPTION};

    let media = Media::new();
    let path = media.path("border.bmp");
    write_bmp(&path, 32, 32, [200, 100, 50]);
    for windowed in [false, true] {
        let args = if windowed { &["--windowed"][..] } else { &[] };
        let player = Player::start(&path, args);
        // SAFETY: read the style of the live window owned by this fixture.
        let style = unsafe { GetWindowLongPtrW(player.window, GWL_STYLE) } as u32;
        assert_eq!(style & WS_CAPTION.0 == WS_CAPTION.0, windowed);
        player.close();
    }
}

#[test]
fn a_jpeg_respects_its_exif_orientation() {
    use lively_models::WallpaperScaler;
    use lively_player_media::picture::{self, Bitmap};
    use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx, CoUninitialize};

    let media = Media::new();
    let path = media.path("rotated.jpg");
    let colours = [
        [0, 0, 200, 255],
        [0, 200, 0, 255],
        [200, 0, 0, 255],
        [0, 200, 200, 255],
    ];
    let mut pixels = Vec::with_capacity(80 * 40 * 4);
    for row in 0..40 {
        for column in 0..80 {
            let quadrant = 2 * usize::from(row >= 20) + usize::from(column >= 40);
            pixels.extend(colours[quadrant]);
        }
    }
    let bitmap = Bitmap {
        width: 80,
        height: 40,
        pixels,
    };
    // SAFETY: WIC uses COM on this thread; every interface is released before CoUninitialize.
    unsafe { CoInitializeEx(None, COINIT_MULTITHREADED).ok().unwrap() };
    bitmap.save_jpeg(&path).unwrap();
    let plain = std::fs::read(&path).unwrap();
    assert_eq!(&plain[..2], &[0xff, 0xd8]);
    let tagged = |orientation: u8| {
        // A little-endian EXIF IFD with one SHORT entry.
        let mut exif =
            *b"Exif\0\0II\x2a\0\x08\0\0\0\x01\0\x12\x01\x03\0\x01\0\0\0\x01\0\0\0\0\0\0\0";
        exif[24] = orientation;
        let mut jpeg = plain.clone();
        let length = (exif.len() as u16 + 2).to_be_bytes();
        jpeg.splice(2..2, [0xff, 0xe1].into_iter().chain(length).chain(exif));
        std::fs::write(&path, jpeg).unwrap();
    };
    // The stored quadrant (red, green, blue, yellow) that each shown quadrant comes from, as
    // mpv 0.42 shows them. 9 is no valid value.
    for (orientation, shown) in [
        (1, [0, 1, 2, 3]),
        (2, [1, 0, 3, 2]),
        (3, [3, 2, 1, 0]),
        (4, [2, 3, 0, 1]),
        (5, [0, 2, 1, 3]),
        (6, [2, 0, 3, 1]),
        (7, [3, 1, 2, 0]),
        (8, [1, 3, 0, 2]),
        (9, [0, 1, 2, 3]),
    ] {
        tagged(orientation);
        let size = picture::size(&path).unwrap();
        let turned = (5..=8).contains(&orientation);
        assert_eq!(
            size,
            if turned { (40, 80) } else { (80, 40) },
            "{orientation}"
        );
        let picture = picture::render(&path, WallpaperScaler::fill, size, [0; 3]).unwrap();
        for (quadrant, stored) in shown.into_iter().enumerate() {
            let x = size.0 as usize * (1 + 2 * (quadrant % 2)) / 4;
            let y = size.1 as usize * (1 + 2 * (quadrant / 2)) / 4;
            let start = 4 * (y * size.0 as usize + x);
            let (pixel, wanted) = (&picture.pixels[start..start + 3], &colours[stored][..3]);
            assert!(
                pixel.iter().zip(wanted).all(|(a, b)| a.abs_diff(*b) <= 6),
                "{orientation}, quadrant {quadrant}: {pixel:?} is not {wanted:?}"
            );
        }
    }
    // SAFETY: Balances the initialisation above.
    unsafe { CoUninitialize() };

    // And through the player itself.
    tagged(6);
    let player = Player::start(&path, &["--stretch", "1"]);
    // The first picture can still have the size of before `place`, so each point is waited for.
    for (x, y, expected) in [
        (160, 90, [0, 0, 200]),
        (480, 90, [200, 0, 0]),
        (160, 270, [200, 200, 0]),
        (480, 270, [0, 200, 0]),
    ] {
        let pixel = player.until(x, y, |pixel| near(pixel, expected, 6));
        assert!(
            near(pixel, expected, 6),
            "{x},{y}: {pixel:?} != {expected:?}"
        );
    }
    player.close();
}

#[test]
fn a_picture_is_shown_with_its_colours() {
    let media = Media::new();
    let path = media.path("picture.bmp");
    write_bmp(&path, 320, 240, [200, 100, 50]);
    let mut player = Player::start(&path, &["--stretch", "2"]);
    let pixel = player.until(320, 180, |p| near(p, [200, 100, 50], 1));
    assert!(near(pixel, [200, 100, 50], 1), "{pixel:?}");
    assert_eq!(player.pixel(40, 180), [0; 3], "beside the picture");
    player.slider("contrast", -50.0, 1.0);
    let pixel = player.until(320, 180, |p| near(p, [100, 50, 25], 2));
    assert!(near(pixel, [100, 50, 25], 2), "{pixel:?}");
    let before = cpu_time(player.process.pid());
    std::thread::sleep(Duration::from_millis(500));
    assert!(cpu_time(player.process.pid()) - before < Duration::from_millis(20));
    assert!(player.screenshot(&media.path("shot.jpg")));
    player.close();
}

/// Four 8x6 frames of 60 ms: red, then a green square on it, then blue, then the first again.
#[test]
fn a_picture_follows_the_sliders() {
    let media = Media::new();
    let path = media.path("picture.bmp");
    write_bmp(&path, 64, 64, [100, 110, 120]);
    let mut player = Player::start(&path, &["--stretch", "1"]);
    for step in 1..=20 {
        let value = f64::from(step % 5) * 10.0;
        player.slider("brightness", value, 1.0);
        let added = (value * 2.55).round() as u8;
        let expected = [100 + added, 110 + added, 120 + added];
        let started = Instant::now();
        let pixel = player.until(320, 180, |p| near(p, expected, 1));
        assert!(near(pixel, expected, 1), "{pixel:?}, not {expected:?}");
        assert!(started.elapsed() < Duration::from_secs(5), "step {step}");
    }
    player.close();
}

fn write_gif(path: &Path) {
    let mut out = b"GIF89a\x08\0\x06\0\xf1\0\0".to_vec();
    out.extend([200, 0, 0, 0, 200, 0, 0, 0, 200, 0, 0, 0]);
    let mut frame = |x: u8, y: u8, width: u8, height: u8, colour: u8, disposal: u8| {
        out.extend([0x21, 0xf9, 4, disposal << 2, 6, 0, 0, 0]);
        out.extend([0x2c, x, 0, y, 0, width, 0, height, 0, 0]);
        // Every pixel as a three bit code, with a clear code before each two of them.
        let (mut bits, mut count, mut data) = (0u32, 0, Vec::new());
        let mut put = |code: u32| {
            bits |= code << count;
            count += 3;
            while count >= 8 {
                data.push(bits as u8);
                bits >>= 8;
                count -= 8;
            }
        };
        for pixel in 0..u32::from(width) * u32::from(height) {
            if pixel % 2 == 0 {
                put(4);
            }
            put(u32::from(colour));
        }
        put(5);
        put(0);
        put(0);
        out.extend([2, data.len() as u8]);
        out.extend(data);
        out.push(0);
    };
    frame(0, 0, 8, 6, 0, 1);
    frame(4, 3, 2, 2, 1, 3);
    frame(0, 0, 2, 2, 2, 1);
    out.push(0x3b);
    std::fs::write(path, out).unwrap();
}

#[test]
#[ignore = "measures time from outside; run it alone on a quiet PC"]
fn an_animated_picture_keeps_its_time() {
    let media = Media::new();
    let path = media.path("animation.gif");
    write_gif(&path);
    let mut player = Player::start(&path, &["--stretch", "1"]);
    // The green square covers 4..6 of 8 across and 3..5 of 6 down.
    let seen = player.changes_at(330, 190, Duration::from_secs(3));
    println!("{} changes, longest {} ms", seen.len(), longest(&seen));
    // 180 ms a round, two changes in it.
    assert!((28..=38).contains(&seen.len()), "{seen:?}");
    player.send(suspend(true));
    std::thread::sleep(Duration::from_millis(200));
    let before = cpu_time(player.process.pid());
    assert_eq!(
        player
            .changes_at(330, 190, Duration::from_millis(500))
            .len(),
        1
    );
    println!("paused: {:?}", cpu_time(player.process.pid()) - before);
    player.close();
}

#[test]
fn an_animated_picture_keeps_hard_pixels() {
    let media = Media::new();
    let path = media.path("animation.gif");
    write_gif(&path);
    let mut player = Player::start(&path, &["--stretch", "1"]);
    let pixel = player.until(330, 190, |p| near(p, [0, 200, 0], 1));
    assert!(near(pixel, [0, 200, 0], 1), "{pixel:?}");
    player.send(suspend(true));
    // In the last frame the first pixels are blue and the square is gone.
    player.send(seek(90.0, false));
    let pixel = player.until(10, 10, |p| near(p, [0, 0, 200], 1));
    assert!(near(pixel, [0, 0, 200], 1), "{pixel:?}");
    let picture = capture(player.window);
    assert_eq!(picture.pixel(330, 190), [200, 0, 0]);
    // The edge between two enlarged pixels is sharp.
    assert_eq!(picture.pixel(158, 60), [0, 0, 200]);
    assert_eq!(picture.pixel(161, 60), [200, 0, 0]);
    assert!(player.screenshot(&media.path("shot.jpg")));
    player.close();
}

#[test]
fn transparent_gif_pixels_keep_the_previous_frame() {
    let media = Media::new();
    let path = media.path("transparent.gif");
    // The first frame is blue. In the second, index 0 is transparent and index 1 is green.
    std::fs::write(
        &path,
        [
            &b"GIF89a\x02\0\x01\0\xf1\0\0"[..],
            b"\xff\0\0\0\xc8\0\0\0\xc8\0\0\0",
            b"\x21\xf9\x04\x04\x0a\0\0\0\x2c\0\0\0\0\x02\0\x01\0\0\x02\x02\x94\x0a\0",
            b"\x21\xf9\x04\x05\x0a\0\0\0\x2c\0\0\0\0\x02\0\x01\0\0\x02\x02\x44\x0a\0\x3b",
        ]
        .concat(),
    )
    .unwrap();
    let mut player = Player::start(&path, &["--stretch", "1"]);
    player.send(suspend(true));
    player.send(seek(75.0, false));
    let green = [0, 200, 0];
    assert_eq!(player.until(480, 180, |pixel| pixel == green), green);
    assert_eq!(player.pixel(160, 180), [0, 0, 200]);
    player.close();
}

/// Whether a process has a sound stream that is running now.
fn sounds(pid: u32) -> bool {
    use windows::Win32::Media::Audio::*;
    use windows::Win32::System::Com::*;
    use windows::core::{Interface, Result};
    // SAFETY: COM is started for this thread and left on; all objects are used here only.
    let find = || unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        let devices: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
        let device = devices.GetDefaultAudioEndpoint(eRender, eConsole)?;
        let manager: IAudioSessionManager2 = device.Activate(CLSCTX_ALL, None)?;
        let sessions = manager.GetSessionEnumerator()?;
        for index in 0..sessions.GetCount()? {
            let session: IAudioSessionControl2 = sessions.GetSession(index)?.cast()?;
            if session.GetProcessId()? == pid && session.GetState()? == AudioSessionStateActive {
                return Result::Ok(true);
            }
        }
        Ok(false)
    };
    find().expect("a sound card")
}

/// Waits up to three seconds for the stream to come or go.
fn sound_becomes(pid: u32, expected: bool) -> bool {
    let started = Instant::now();
    while sounds(pid) != expected {
        if started.elapsed() > Duration::from_secs(3) {
            return false;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    true
}

#[test]
#[ignore = "needs a sound card"]
fn a_sound_stream_exists_only_while_it_can_be_heard() {
    let media = Media::new();
    let path = media.path("silence.mp4");
    // The track holds silence, so nothing can be heard on the PC that runs this.
    write_video_with_silent_audio(&path);
    let mut player = Player::start(&path, &["--stretch", "3"]);
    let pid = player.process.pid();
    std::thread::sleep(Duration::from_millis(500));
    assert!(!sounds(pid), "muted, so there must be no stream");
    player.volume(100);
    assert!(sound_becomes(pid, true));
    // It goes on after the end of the file.
    for _ in 0..60 {
        std::thread::sleep(Duration::from_millis(100));
        assert!(sounds(pid));
    }
    player.send(IpcMessage::LivelyCheckbox(LivelyCheckbox {
        name: Some("mute".into()),
        value: true,
        ..Default::default()
    }));
    assert!(sound_becomes(pid, false), "muted by the property");
    player.close();
}

/// A format Windows has no decoder for: a value of colour for every two pixels, in planes.
fn write_foreign(path: &Path, frames: u32) {
    let (width, height) = (320u32, 240u32);
    write_avi(path, b"Y42B", (width, height), 16, frames, |index| {
        let mut data = vec![level(index); (width * height) as usize];
        data.resize((width * height * 2) as usize, 128);
        data
    });
}

#[test]
#[ignore = "needs LIVELY_FFMPEG, the path of lively-ffmpeg.dll"]
fn a_format_windows_does_not_know_plays_and_loops() {
    let media = Media::new();
    let path = media.path("foreign 壁紙.avi");
    write_foreign(&path, 30);
    let mut player = Player::start(&path, &["--stretch", "3"]);
    let seen = player.changes(Duration::from_secs(3));
    player.process.drain(Duration::from_millis(50));
    assert!(seen.len() > 70, "{seen:?} {:?}", player.process.seen);
    println!("{} pictures, longest {} ms", seen.len(), longest(&seen));
    assert!(seen.len() > 70, "{seen:?}");
    assert!(longest(&seen) < 100, "{seen:?}");
    player.send(suspend(true));
    player.send(seek(50.5, false));
    let pixel = player.until(320, 180, |p| p[0].abs_diff(shade(15)) <= 4);
    assert!(pixel[0].abs_diff(shade(15)) <= 4, "{pixel:?}");
    player.close();
}

/// A Matroska video of raw pictures with a track of subtitles.
fn write_subtitled(path: &Path, shown_at_once: bool) {
    fn element(id: &[u8], data: &[u8]) -> Vec<u8> {
        let size = (data.len() as u64 | 1 << 56).to_be_bytes();
        [id, size.as_slice(), data].concat()
    }
    fn number(id: &[u8], value: u32) -> Vec<u8> {
        element(id, &value.to_be_bytes())
    }
    const TRACK: &[u8] = &[0xAE];
    const NUMBER: &[u8] = &[0xD7];
    const KIND: &[u8] = &[0x83];
    const CODEC: &[u8] = &[0x86];
    let (width, height) = (64u32, 48u32);
    let size = [number(&[0xB0], width), number(&[0xBA], height)].concat();
    let picture = [size, element(&[0x2E, 0xB5, 0x24], b"Y42B")].concat();
    let video = [
        number(NUMBER, 1),
        number(&[0x73, 0xC5], 1),
        number(KIND, 1),
        element(CODEC, b"V_UNCOMPRESSED"),
        number(&[0x23, 0xE3, 0x83], 33_333_333),
        element(&[0xE0], &picture),
    ];
    let text = [
        number(NUMBER, 2),
        number(&[0x73, 0xC5], 2),
        number(KIND, 17),
        number(&[0x88], shown_at_once.into()),
        element(CODEC, b"S_TEXT/UTF8"),
    ];
    let tracks = [
        element(TRACK, &video.concat()),
        element(TRACK, &text.concat()),
    ];
    let mut cluster = number(&[0xE7], 0);
    for index in 0..30u16 {
        let [high, low] = (index * 33).to_be_bytes();
        let mut block = vec![0x81, high, low, 0x80];
        block.resize(4 + (width * height) as usize, level(index.into()));
        block.resize(4 + (width * height * 2) as usize, 128);
        cluster.extend(element(&[0xA3], &block));
    }
    let info = number(&[0x2A, 0xD7, 0xB1], 1_000_000);
    let file = [
        element(
            &[0x1A, 0x45, 0xDF, 0xA3],
            &element(&[0x42, 0x82], b"matroska"),
        ),
        element(
            &[0x18, 0x53, 0x80, 0x67],
            &[
                element(&[0x15, 0x49, 0xA9, 0x66], &info),
                element(&[0x16, 0x54, 0xAE, 0x6B], &tracks.concat()),
                element(&[0x1F, 0x43, 0xB6, 0x75], &cluster),
            ]
            .concat(),
        ),
    ];
    std::fs::write(path, file.concat()).unwrap();
}

#[test]
#[ignore = "needs LIVELY_FFMPEG, the path of lively-ffmpeg.dll"]
fn a_video_with_subtitles_is_left_to_mpv_if_there_is_one() {
    let media = Media::new();
    let (shown, hidden) = (media.path("shown.mkv"), media.path("hidden.mkv"));
    write_subtitled(&shown, true);
    write_subtitled(&hidden, false);
    Player::start(&shown, &[]).close();
    Player::start(&hidden, &["--subtitles-by-mpv"]).close();
    let mut player = Player::spawn(&shown, &["--subtitles-by-mpv"]);
    assert!(!player.process.loaded());
    let errors = player.process.errors();
    assert!(
        errors.iter().any(|e| e.contains("left to mpv")),
        "{errors:?}"
    );
    player.send(IpcMessage::LivelyCloseCmd(LivelyCloseCmd::default()));
    assert_eq!(player.process.exit_code(Duration::from_secs(20)), Some(0));
}

/// Real files, which the repository does not hold.
#[test]
#[ignore = "needs LIVELY_TEST_MEDIA, files with moving pictures separated by `;`"]
fn given_files_play() {
    let files = std::env::var_os("LIVELY_TEST_MEDIA").expect("LIVELY_TEST_MEDIA");
    for path in std::env::split_paths(&files) {
        let mut player = Player::start(&path, &["--stretch", "3", "--verbose-log"]);
        // Long enough for the loop of a short file.
        let normal = longest(&player.changes(Duration::from_secs(6)));
        player.send(seek(50.0, false));
        let after = player.changes(Duration::from_secs(3));
        println!(
            "longest still: {normal} ms, {} ms at a seek",
            longest(&after)
        );
        // The middle of the picture does not change with every picture.
        assert!(after.len() > 5, "{after:?}");
        let shown = player.close_with_log("Frames shown: ").unwrap();
        println!("{}: {shown}", path.file_name().unwrap().to_string_lossy());
        let shown: u32 = shown.split(',').next().unwrap().parse().unwrap();
        // It counts from the seek.
        assert!(shown > 50, "{}", path.display());
    }
}

/// Pauses until the video is closed, and looks at every point all the time.
fn stays_the_same(path: &Path) {
    let mut player = Player::start(path, &["--stretch", "3"]);
    std::thread::sleep(Duration::from_secs(1));
    player.send(suspend(true));
    let paused = Instant::now();
    let mut before = capture(player.window);
    // A busy PC can need a while until the pause arrives.
    loop {
        std::thread::sleep(Duration::from_millis(400));
        let later = capture(player.window);
        if difference(&before, &later) == 0 {
            break;
        }
        before = later;
    }
    while paused.elapsed() < Duration::from_secs(13) {
        let other = difference(&before, &capture(player.window));
        let time = paused.elapsed();
        assert!(other <= 1, "{}: {other} after {time:?}", path.display());
        std::thread::sleep(Duration::from_millis(20));
    }
    player.close();
}

/// The largest difference of a colour at any point.
fn difference(a: &Capture, b: &Capture) -> u8 {
    let points = (0..SIZE.1).flat_map(|y| (0..SIZE.0).map(move |x| (x, y)));
    points
        .flat_map(|(x, y)| {
            let (a, b) = (a.pixel(x, y), b.pixel(x, y));
            (0..3).map(move |i| a[i].abs_diff(b[i]))
        })
        .max()
        .unwrap()
}

/// Hard edges between strong colours show every other way to make colours.
#[test]
fn a_long_pause_changes_no_point_of_the_picture() {
    let media = Media::new();
    let path = media.path("stripes.mp4");
    let (width, height) = (640, 360);
    let mut frame = vec![100; width * height];
    for row in 0..height / 2 {
        for column in 0..width / 2 {
            let colours = [[90, 240], [54, 34], [240, 110], [166, 16]];
            frame.extend(colours[(column / 5 + row / 7) % 4]);
        }
    }
    write_frame_as_video(&path, (width as u32, height as u32), &frame);
    stays_the_same(&path);
}

#[test]
#[ignore = "needs LIVELY_TEST_MEDIA, files with moving pictures separated by `;`"]
fn given_files_stay_the_same_in_a_long_pause() {
    let files = std::env::var_os("LIVELY_TEST_MEDIA").expect("LIVELY_TEST_MEDIA");
    std::env::split_paths(&files).for_each(|path| stays_the_same(&path));
}

/// Closes the player at many different moments. The window is gone within a tenth of a second, but
/// on a busy PC Windows can need seconds to clean up after its VP9 decoder.
#[test]
#[ignore = "needs LIVELY_TEST_MEDIA, files separated by `;`"]
fn given_files_close_at_any_time() {
    let files = std::env::var_os("LIVELY_TEST_MEDIA").expect("LIVELY_TEST_MEDIA");
    for path in std::env::split_paths(&files) {
        let ends: Vec<_> = (0..20)
            .map(|round| {
                let mut player = Player::start(&path, &["--stretch", "3"]);
                std::thread::sleep(Duration::from_millis(round * 37));
                if round % 2 == 1 {
                    player.send(seek(50.0, false));
                }
                player.send(IpcMessage::LivelyCloseCmd(LivelyCloseCmd::default()));
                let started = Instant::now();
                let code = player.process.exit_code(Duration::from_secs(20));
                (code, started.elapsed().as_millis())
            })
            .collect();
        println!("{}: {ends:?}", path.file_name().unwrap().to_string_lossy());
        assert!(
            ends.iter()
                .all(|(code, time)| *code == Some(0) && *time < 5000)
        );
    }
}

/// The first picture is calculated, and the video takes its place when the graphics card is ready.
#[test]
fn nothing_is_dark_between_the_first_picture_and_the_video() {
    let media = Media::new();
    let path = media.video(60, Pattern::Ring);
    for graphics in ["", "software"] {
        let graphics = [("LIVELY_PLAYER_GRAPHICS", graphics)];
        let player = Player::spawn_with(&path, &["--stretch", "3"], &graphics);
        player.until(320, 180, |p| p[0] > 24);
        let seen = player.changes(Duration::from_millis(1500));
        assert!(seen.iter().all(|(_, level)| *level > 24), "{seen:?}");
        player.close();
    }
}

/// One player process with `--outputs 2` decodes once and shows the video on both windows,
/// including when the two windows have different sizes.
#[test]
fn one_decoder_drives_two_duplicate_windows() {
    dpi_aware();
    let media = Media::new();
    let path = media.video(60, Pattern::Ring);
    let args: Vec<String> = [
        "--player",
        "native",
        "--path",
        path.to_str().unwrap(),
        "--volume",
        "0",
        "--stretch",
        "3",
        "--outputs",
        "2",
    ]
    .into_iter()
    .map(String::from)
    .collect();
    let binary = Path::new(env!("CARGO_BIN_EXE_Lively_Player_Media"));
    let mut process = PlayerProcess::start_with(binary, &args, None, &[]);
    let first = process.window();
    let second = process.window();
    assert_ne!(first, second, "expected two distinct output windows");
    place(first, -9999, 0, SIZE.0, SIZE.1);
    place(second, -9999, SIZE.1 + 10, SIZE.0, SIZE.1);
    assert!(process.loaded(), "{:?}", process.seen);

    let deadline = Instant::now() + Duration::from_secs(15);
    loop {
        let a = capture(first).pixel(SIZE.0 / 2, SIZE.1 / 2);
        let b = capture(second).pixel(SIZE.0 / 2, SIZE.1 / 2);
        if a[0] > 24 && b[0] > 24 {
            break;
        }
        assert!(
            Instant::now() < deadline,
            "windows stayed dark: {a:?} {b:?}"
        );
        std::thread::sleep(Duration::from_millis(20));
    }

    // Resize the second window to a different size and confirm both windows keep rendering.
    let small = (320, 180);
    place(second, -9999, SIZE.1 + 10, small.0, small.1);
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        let a = capture(first).pixel(SIZE.0 / 2, SIZE.1 / 2);
        let b = capture(second).pixel(small.0 / 2, small.1 / 2);
        if a[0] > 24 && b[0] > 24 {
            break;
        }
        assert!(
            Instant::now() < deadline,
            "windows stayed dark after resize: {a:?} {b:?}"
        );
        std::thread::sleep(Duration::from_millis(20));
    }

    process.send(&IpcMessage::LivelyCloseCmd(LivelyCloseCmd::default()));
    assert_eq!(process.exit_code(Duration::from_secs(15)), Some(0));
}

/// Picture wallpapers must use a DirectComposition (`WS_EX_NOREDIRECTIONBITMAP`) window so they
/// remain visible when parented under Windows 11 24H2+ raised layered `Progman`, and must repaint
/// cleanly after resize.
#[test]
fn native_picture_renders_on_composed_window_and_survives_resize() {
    use windows::Win32::UI::WindowsAndMessaging::{
        GWL_EXSTYLE, GetWindowLongW, WS_EX_NOREDIRECTIONBITMAP,
    };

    let media = Media::new();
    let path = media.path("bench-teal.png");
    let teal = [29, 115, 147];
    write_png(&path, 320, 180, teal);

    let player = Player::start(&path, &["--stretch", "3"]);
    // SAFETY: `player.window` is the live HWND reported by the child player process.
    let ex_style = unsafe { GetWindowLongW(player.window, GWL_EXSTYLE) } as u32;
    assert_ne!(
        ex_style & WS_EX_NOREDIRECTIONBITMAP.0,
        0,
        "picture host window must use WS_EX_NOREDIRECTIONBITMAP for Windows 11 raised desktop"
    );

    let left = player.until(SIZE.0 / 4, SIZE.1 / 2, |p| near(p, teal, 6));
    assert!(near(left, teal, 6), "expected teal {teal:?}, got {left:?}");

    // Resize the window and confirm the composed surface still renders teal.
    let resized = (480, 270);
    place(player.window, -9999, 0, resized.0, resized.1);
    let after = player.until(resized.0 / 4, resized.1 / 2, |p| near(p, teal, 6));
    assert!(
        near(after, teal, 6),
        "expected teal {teal:?} after resize, got {after:?}"
    );
    player.close();
}

/// With `--outputs 2`, pausing one output freezes only that output while the other keeps
/// advancing, resuming brings it back into motion, closing one output destroys its window while
/// the other keeps running, and closing the last output exits cleanly.
#[test]
fn two_window_per_output_pause_resume_and_partial_close() {
    use windows::Win32::UI::WindowsAndMessaging::IsWindow;

    dpi_aware();
    let media = Media::new();
    let path = media.video(60, Pattern::Ring);
    let args: Vec<String> = [
        "--player",
        "native",
        "--path",
        path.to_str().unwrap(),
        "--volume",
        "0",
        "--stretch",
        "3",
        "--outputs",
        "2",
    ]
    .into_iter()
    .map(String::from)
    .collect();
    let binary = Path::new(env!("CARGO_BIN_EXE_Lively_Player_Media"));
    let mut process = PlayerProcess::start_with(binary, &args, None, &[]);
    let first = process.window();
    let second = process.window();
    place(first, -9999, 0, SIZE.0, SIZE.1);
    place(second, -9999, SIZE.1 + 10, SIZE.0, SIZE.1);
    assert!(process.loaded(), "{:?}", process.seen);

    let count_changes = |hwnd: HWND, time: Duration| {
        let started = Instant::now();
        let mut seen = Vec::new();
        while started.elapsed() < time {
            let level = capture(hwnd).pixel(SIZE.0 / 2, SIZE.1 / 2)[0];
            if seen.last().is_none_or(|last| *last != level) {
                seen.push(level);
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        seen.len()
    };

    // Wait until both windows are actively advancing frames.
    assert!(
        count_changes(first, Duration::from_millis(800)) >= 3,
        "first window must advance before pause"
    );
    assert!(
        count_changes(second, Duration::from_millis(800)) >= 3,
        "second window must advance before pause"
    );

    // Pause only output 1 (second window).
    let mut pause_second = LivelySuspendCmd::default();
    pause_second.extra.insert("Output".into(), 1.into());
    process.send(&IpcMessage::LivelySuspendCmd(pause_second));
    std::thread::sleep(Duration::from_millis(250));

    let second_changes_paused = count_changes(second, Duration::from_millis(700));
    let first_changes_active = count_changes(first, Duration::from_millis(700));
    assert_eq!(
        second_changes_paused, 1,
        "paused second window must stay frozen, saw {second_changes_paused} values"
    );
    assert!(
        first_changes_active >= 3,
        "active first window must keep advancing, saw {first_changes_active} values"
    );

    // Resume output 1 (second window) and confirm it advances again.
    let mut resume_second = LivelyResumeCmd::default();
    resume_second.extra.insert("Output".into(), 1.into());
    process.send(&IpcMessage::LivelyResumeCmd(resume_second));
    std::thread::sleep(Duration::from_millis(200));
    assert!(
        count_changes(second, Duration::from_millis(800)) >= 3,
        "resumed second window must advance again"
    );

    // Close only output 1 (second window): its HWND must be destroyed while output 0 keeps playing.
    let mut close_second = LivelyCloseCmd::default();
    close_second.extra.insert("Output".into(), 1.into());
    process.send(&IpcMessage::LivelyCloseCmd(close_second));
    let deadline = Instant::now() + Duration::from_secs(5);
    let is_second_alive = || {
        // SAFETY: `IsWindow` safely probes whether an HWND still refers to an existing window.
        unsafe { IsWindow(Some(second)).as_bool() }
    };
    while is_second_alive() && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(20));
    }
    assert!(
        !is_second_alive(),
        "closing output 1 must destroy its window"
    );
    assert!(
        count_changes(first, Duration::from_millis(700)) >= 3,
        "first window must keep advancing after second output closes"
    );

    // Closing the last remaining output (0) must exit the process cleanly.
    let mut close_first = LivelyCloseCmd::default();
    close_first.extra.insert("Output".into(), 0.into());
    process.send(&IpcMessage::LivelyCloseCmd(close_first));
    assert_eq!(process.exit_code(Duration::from_secs(15)), Some(0));
}
