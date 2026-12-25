//! `MpvPlayer` against a fake mpv: this test program started a second time. It
//! opens a window and the IPC pipe, records every command and answers it, so
//! the whole controller runs without mpv. No test harness, because the fake has
//! to take mpv's command line.
#![cfg(windows)]

use lively_models::{
    IpcMessage, LivelyButton, LivelyCheckbox, LivelyDropdownScaler, LivelySlider, WallpaperScaler,
    WallpaperType,
};
use lively_player_media::mpv::{MpvError, MpvOptions, MpvPlayer, PlaybackPosType, scaler};
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

mod fake {
    use lively_player_media::window::HostWindow;
    use serde_json::{Value, json};
    use std::io::{BufRead, BufReader, Write};
    use std::os::windows::io::FromRawHandle;
    use std::time::Duration;
    use windows::Win32::Foundation::{ERROR_PIPE_CONNECTED, HANDLE};
    use windows::Win32::Storage::FileSystem::PIPE_ACCESS_DUPLEX;
    use windows::Win32::System::Pipes::{
        ConnectNamedPipe, CreateNamedPipeW, PIPE_READMODE_BYTE, PIPE_REJECT_REMOTE_CLIENTS,
        PIPE_TYPE_BYTE, PIPE_WAIT,
    };
    use windows::core::HSTRING;

    pub fn run(arguments: &[String]) -> i32 {
        let value = |prefix: &str| arguments.iter().find_map(|a| a.strip_prefix(prefix));
        let flag = |name: &str| arguments.iter().any(|a| a == name);
        if let Some(code) = value("--fake-exit=") {
            return code.parse().unwrap();
        }
        let pipe_name = value("--input-ipc-server=").unwrap().to_owned();
        let mut log = std::fs::File::create(value("--fake-log=").unwrap()).unwrap();
        writeln!(log, "{}", json!({ "pipe": pipe_name })).unwrap();
        let silent_screenshot = flag("--fake-silent-screenshot");
        // SAFETY: A local-only pipe whose handle the File below owns.
        let pipe = unsafe {
            CreateNamedPipeW(
                &HSTRING::from(format!(r"\\.\pipe\{pipe_name}")),
                PIPE_ACCESS_DUPLEX,
                PIPE_TYPE_BYTE | PIPE_READMODE_BYTE | PIPE_WAIT | PIPE_REJECT_REMOTE_CLIENTS,
                1,
                4096,
                4096,
                0,
                None,
            )
        };
        assert!(!pipe.is_invalid());
        let raw = pipe.0 as isize;
        // SAFETY: Takes ownership of the valid handle, exactly once.
        let mut file = unsafe { std::fs::File::from_raw_handle(pipe.0) };
        std::thread::spawn(move || {
            // SAFETY: A live server pipe; no overlapped operation is used.
            if let Err(error) = unsafe { ConnectNamedPipe(HANDLE(raw as _), None) } {
                assert_eq!(error.code(), ERROR_PIPE_CONNECTED.to_hresult());
            }
            let mut reader = BufReader::new(file.try_clone().unwrap());
            loop {
                let mut line = String::new();
                if !matches!(reader.read_line(&mut line), Ok(n) if n > 0) {
                    std::process::exit(9);
                }
                let request: Value = serde_json::from_str(&line).unwrap();
                let command = &request["command"];
                writeln!(log, "{command}").unwrap();
                let name = command[0].as_str().unwrap();
                if name == "quit" {
                    std::process::exit(0);
                }
                if name == "screenshot-to-file" {
                    if silent_screenshot {
                        continue;
                    }
                    std::fs::write(command[1].as_str().unwrap(), b"fake picture").unwrap();
                }
                if let Some(id) = request.get("request_id") {
                    let reply = json!({"request_id": id, "error": "success", "data": 1});
                    writeln!(file, "{reply}").unwrap();
                }
            }
        });
        // Kept alive so the window exists until the process ends.
        let window = (!flag("--fake-no-window")).then(|| {
            let window = HostWindow::new("fake mpv", (320, 240), [0, 0, 0]).unwrap();
            window.show();
            window
        });
        match window {
            Some(window) => window.run(|_| true),
            None => std::thread::sleep(Duration::from_secs(60)),
        }
        0
    }
}

struct Fake {
    folder: tempfile::TempDir,
}

impl Fake {
    fn new() -> Self {
        Self {
            folder: tempfile::tempdir().unwrap(),
        }
    }

    fn log_path(&self) -> PathBuf {
        self.folder.path().join("commands.log")
    }

    fn options(&self, kind: WallpaperType, extra: &[&str]) -> MpvOptions {
        let media = self.folder.path().join("media");
        std::fs::write(&media, b"not read by the fake").unwrap();
        let mut options = MpvOptions::new(
            std::env::current_exe().unwrap(),
            media.to_string_lossy(),
            kind,
        );
        options
            .extra_args
            .push(format!("--fake-log={}", self.log_path().display()));
        options
            .extra_args
            .extend(extra.iter().map(|a| (*a).to_owned()));
        options
    }

    fn start(&self, options: MpvOptions) -> MpvPlayer {
        MpvPlayer::start(options, |_| {}).unwrap()
    }

    /// The commands received, without the first line naming the pipe.
    fn commands(&self) -> Vec<Value> {
        std::fs::read_to_string(self.log_path())
            .unwrap()
            .lines()
            .skip(1)
            .map(|line| serde_json::from_str(line).unwrap())
            .collect()
    }

    fn pipe(&self) -> String {
        let text = std::fs::read_to_string(self.log_path()).unwrap();
        let first: Value = serde_json::from_str(text.lines().next().unwrap()).unwrap();
        first["pipe"].as_str().unwrap().to_owned()
    }

    /// Commands that arrived since `seen`, once mpv has taken all of them.
    fn since(&self, player: &MpvPlayer, seen: &mut usize) -> Vec<Value> {
        player.property("pid").unwrap();
        let all = self.commands();
        let new = all[*seen..all.len() - 1].to_vec();
        *seen = all.len();
        new
    }
}

fn set(name: &str, value: impl Into<Value>) -> Value {
    json!(["set_property", name, value.into()])
}

fn scaler_commands(value: WallpaperScaler) -> Vec<Value> {
    scaler(value).into_iter().map(Value::from).collect()
}

fn commands_reach_mpv_and_close_quits() {
    let fake = Fake::new();
    let properties = fake.folder.path().join("LivelyProperties.json");
    std::fs::write(
        &properties,
        serde_json::to_vec(&json!({
            "brightness": {"type": "slider", "value": 2.5, "step": 1},
            "speed": {"type": "slider", "value": 1.25, "step": 0.01},
            "mute": {"type": "checkbox", "value": true},
        }))
        .unwrap(),
    )
    .unwrap();
    let mut options = fake.options(WallpaperType::video, &[]);
    options.property_file = Some(properties);
    let player = fake.start(options);
    assert_ne!(player.hwnd(), 0);
    let saved = vec![set("brightness", 2), set("speed", 1.25), set("mute", true)];
    let mut seen = 0;
    let started = fake.since(&player, &mut seen);
    let mut expected = vec![json!(["disable_event", "all"])];
    expected.extend(saved.clone());
    expected.push(json!(["get_property", "pid"]));
    assert_eq!(started, expected);

    player.pause().unwrap();
    player.play().unwrap();
    player.set_volume(35).unwrap();
    player.set_mute(true).unwrap();
    player.set_mute(false).unwrap();
    player.seek(50.0, PlaybackPosType::AbsolutePercent).unwrap();
    player.seek(-5.0, PlaybackPosType::RelativePercent).unwrap();
    assert_eq!(
        fake.since(&player, &mut seen),
        [
            set("pause", true),
            set("pause", false),
            set("volume", 35),
            set("aid", "no"),
            set("aid", "1"),
            json!(["seek", 50.0, "absolute-percent"]),
            json!(["seek", -5.0, "relative-percent"]),
        ]
    );

    let slider = |value: f64, step: f64| {
        IpcMessage::LivelySlider(LivelySlider {
            name: Some("contrast".into()),
            value,
            step,
            ..Default::default()
        })
    };
    player.send_message(&slider(10.0, 1.0)).unwrap();
    player.send_message(&slider(10.5, 0.1)).unwrap();
    player
        .send_message(&IpcMessage::LivelyCheckbox(LivelyCheckbox {
            name: Some("deband".into()),
            value: true,
            ..Default::default()
        }))
        .unwrap();
    for value in [3, 2] {
        player
            .send_message(&IpcMessage::LivelyDropdownScaler(LivelyDropdownScaler {
                name: Some("scaler".into()),
                value,
                ..Default::default()
            }))
            .unwrap();
    }
    let mut expected = vec![
        set("contrast", 10),
        set("contrast", 10.5),
        set("deband", true),
    ];
    expected.extend(scaler_commands(WallpaperScaler::uniformFill));
    expected.extend(scaler_commands(WallpaperScaler::uniform));
    assert_eq!(fake.since(&player, &mut seen), expected);
    assert!(expected.contains(&set("panscan", "0.0")));

    // Restore defaults sends the saved values again.
    player
        .send_message(&IpcMessage::LivelyButton(LivelyButton {
            is_default: true,
            ..Default::default()
        }))
        .unwrap();
    assert_eq!(fake.since(&player, &mut seen), saved);

    let window = windows::Win32::Foundation::HWND(player.hwnd() as _);
    assert_eq!(player.close(Duration::from_secs(5)), Some(0));
    assert_eq!(fake.commands().last().unwrap(), &json!(["quit"]));
    // SAFETY: IsWindow accepts any value.
    assert!(!unsafe { windows::Win32::UI::WindowsAndMessaging::IsWindow(Some(window)) }.as_bool());
}

/// The fake says 1 for the place, the length and the speed. 2.5 seconds later it is 0.5.
fn a_copy_that_was_paused_alone_catches_up() {
    let fake = Fake::new();
    let player = fake.start(fake.options(WallpaperType::video, &[]));
    let mut seen = 0;
    fake.since(&player, &mut seen);
    player.resume(Duration::from_millis(2500)).unwrap();
    player.resume(Duration::ZERO).unwrap();
    assert_eq!(
        fake.since(&player, &mut seen),
        [
            json!(["get_property", "time-pos"]),
            json!(["get_property", "duration"]),
            json!(["get_property", "speed"]),
            json!(["seek", 0.5, "absolute+exact"]),
            set("pause", false),
            set("pause", false),
        ]
    );
    assert_eq!(player.close(Duration::from_secs(5)), Some(0));
}

fn every_player_has_its_own_pipe() {
    let (first, second) = (Fake::new(), Fake::new());
    let a = first.start(first.options(WallpaperType::video, &[]));
    let b = second.start(second.options(WallpaperType::video, &[]));
    assert_ne!(first.pipe(), second.pipe());
    assert!(first.pipe().starts_with("mpvsocket"));
    drop(a);
    drop(b);
}

fn a_picture_is_not_seeked() {
    let fake = Fake::new();
    let player = fake.start(fake.options(WallpaperType::picture, &[]));
    let mut seen = 0;
    fake.since(&player, &mut seen);
    player.seek(50.0, PlaybackPosType::AbsolutePercent).unwrap();
    assert_eq!(fake.since(&player, &mut seen), Vec::<Value>::new());
    assert_eq!(player.close(Duration::from_secs(5)), Some(0));
}

fn screenshot_answers_or_times_out() {
    let fake = Fake::new();
    let player = fake.start(fake.options(WallpaperType::video, &[]));
    let written = player
        .screenshot(&fake.folder.path().join("capture"))
        .unwrap();
    assert_eq!(written, fake.folder.path().join("capture.jpg"));
    assert!(written.is_file());
    assert!(
        fake.commands()
            .contains(&json!(["screenshot-to-file", written.to_str().unwrap()]))
    );

    let silent = Fake::new();
    let player = silent.start(silent.options(WallpaperType::video, &["--fake-silent-screenshot"]));
    let start = Instant::now();
    assert!(matches!(
        player.screenshot(&silent.folder.path().join("capture.jpg")),
        Err(MpvError::Timeout)
    ));
    let taken = start.elapsed();
    assert!(
        taken >= Duration::from_secs(5) && taken < Duration::from_secs(8),
        "{taken:?}"
    );
    // The player still works.
    player.pause().unwrap();
    assert_eq!(player.close(Duration::from_secs(5)), Some(0));
}

fn a_gif_screenshot_comes_from_the_file() {
    let fake = Fake::new();
    let options = fake.options(WallpaperType::gif, &[]);
    // A 2x1 red GIF.
    std::fs::write(
        Path::new(&options.media),
        b"GIF89a\x02\0\x01\0\x80\0\0\xff\0\0\0\0\xff\x2c\0\0\0\0\x02\0\x01\0\0\x02\x02\x04\x0a\0\x3b",
    )
    .unwrap();
    let player = fake.start(options);
    let written = player
        .screenshot(&fake.folder.path().join("gif.jpg"))
        .unwrap();
    assert_eq!(&std::fs::read(written).unwrap()[..2], b"\xff\xd8");
    assert!(!fake.commands().iter().any(|c| c[0] == "screenshot-to-file"));
    assert_eq!(player.close(Duration::from_secs(5)), Some(0));
}

fn start_failures_are_told_apart() {
    for (code, plugin) in [(1, true), (2, false), (3, false)] {
        let fake = Fake::new();
        let exit = format!("--fake-exit={code}");
        let result = MpvPlayer::start(fake.options(WallpaperType::video, &[&exit]), |_| {});
        match result {
            Err(MpvError::Plugin) => assert!(plugin, "exit {code}"),
            Err(MpvError::File) => assert!(!plugin, "exit {code}"),
            other => panic!("exit {code}: {:?}", other.err()),
        }
    }
    let fake = Fake::new();
    let mut options = fake.options(WallpaperType::video, &[]);
    options.executable = fake.folder.path().join("no-mpv.exe");
    assert!(matches!(
        MpvPlayer::start(options, |_| {}),
        Err(MpvError::PluginNotFound(_))
    ));
    let mut options = fake.options(WallpaperType::video, &["--fake-no-window"]);
    options.window_timeout = Duration::from_millis(500);
    let player = MpvPlayer::spawn(options, |_| {}).unwrap();
    assert!(matches!(player.wait_ready(), Err(MpvError::NoWindow)));
    assert!(player.wait_exit(Duration::from_secs(5)).is_some());
}

fn main() {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    if arguments
        .iter()
        .any(|a| a.starts_with("--input-ipc-server="))
    {
        std::process::exit(fake::run(&arguments));
    }
    // Nothing here is ignored or listed.
    if arguments.iter().any(|a| a == "--ignored" || a == "--list") {
        return;
    }
    let mut filter = None;
    let mut rest = arguments.iter();
    while let Some(argument) = rest.next() {
        if argument == "--test-threads" {
            rest.next();
        } else if !argument.starts_with('-') {
            filter = Some(argument.as_str());
        }
    }
    let tests: [(&str, fn()); 7] = [
        (
            "a_copy_that_was_paused_alone_catches_up",
            a_copy_that_was_paused_alone_catches_up,
        ),
        (
            "commands_reach_mpv_and_close_quits",
            commands_reach_mpv_and_close_quits,
        ),
        (
            "every_player_has_its_own_pipe",
            every_player_has_its_own_pipe,
        ),
        ("a_picture_is_not_seeked", a_picture_is_not_seeked),
        (
            "screenshot_answers_or_times_out",
            screenshot_answers_or_times_out,
        ),
        (
            "a_gif_screenshot_comes_from_the_file",
            a_gif_screenshot_comes_from_the_file,
        ),
        (
            "start_failures_are_told_apart",
            start_failures_are_told_apart,
        ),
    ];
    let mut passed = 0;
    for (name, test) in tests {
        if filter.is_none_or(|f| name.contains(f)) {
            test();
            println!("test {name} ... ok");
            passed += 1;
        }
    }
    println!("test result: ok. {passed} passed (fake mpv)");
}
