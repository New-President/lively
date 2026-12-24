//! Starting, starting again and ending the core, and the UI process it runs.
#![cfg(windows)]
mod support;

use std::{
    path::{Path, PathBuf},
    process::Command,
    time::{Duration, Instant},
};
use support::{
    Pinned,
    harness::{Core, Data, example, ui_window},
};
use windows::Win32::{Foundation::*, UI::WindowsAndMessaging::*};

const WEB: i32 = 1;
const VIDEO: i32 = 7;
const PLAYER: &str = "fake_media.exe";
const WEB_PLAYER: &str = "fake_web.exe";
const UI: &str = "preview_ui.exe";

async fn until(what: &str, mut condition: impl FnMut() -> bool) {
    let deadline = Instant::now() + Duration::from_secs(20);
    while !condition() {
        assert!(Instant::now() < deadline, "{what}");
        tokio::time::sleep(Duration::from_millis(30)).await;
    }
}

struct Ui {
    exe: PathBuf,
    record: PathBuf,
}

impl Ui {
    fn new(data: &Data) -> Self {
        Self {
            exe: example("preview_ui"),
            record: data.temp.path().join("ui.txt"),
        }
    }
    fn environment(&self) -> [(&str, &Path); 2] {
        [
            ("LIVELY_UI", &self.exe),
            ("LIVELY_PREVIEW_RECORD", &self.record),
        ]
    }
    fn lines(&self) -> Vec<String> {
        std::fs::read_to_string(&self.record)
            .unwrap_or_default()
            .lines()
            .map(str::to_owned)
            .collect()
    }
    fn starts(&self) -> usize {
        self.lines()
            .iter()
            .filter(|line| line.starts_with("STARTED"))
            .count()
    }
}

/// What double clicking the program again does.
fn launch_again(data: &Data, label: &str, ui: &Ui) -> std::process::ExitStatus {
    let pipe = format!(r"\\.\pipe\LivelyRust.{label}.{}", std::process::id());
    let mut command = Command::new(env!("CARGO_BIN_EXE_Lively"));
    command
        .args(["--no-desktop", "--ipc-pipe", &pipe, "--data-dir"])
        .arg(data.temp.path());
    for (name, value) in ui.environment() {
        command.env(name, value);
    }
    command.status().unwrap()
}

#[test]
#[ignore = "requires the fake_media example; creates an ordinary window in a private core"]
fn native_player_receives_absolute_and_relative_seek_through_the_core() {
    let data = Data::new(1, |_| {});
    let (folder, file) = data.wallpaper("video", VIDEO, "native.mp4");
    std::fs::write(&file, "stand-in").unwrap();
    let fake = example("fake_media");
    let args_path = file.with_extension("mp4.args");
    let log = file.with_extension("mp4.log");

    lively_ipc::runtime().unwrap().block_on(async {
        let mut core =
            Core::start_with(&data, "NativeSeek", &[("LIVELY_MEDIA_PLAYER", &fake)], &[]).await;
        core.set(&folder, 1).await.unwrap();
        core.command(&["seekwp", "--value", "65", "--monitor", "1"])
            .await
            .unwrap();
        core.command(&["seekwp", "--value=-20", "--monitor", "1"])
            .await
            .unwrap();
        core.close(1).await.unwrap();
        core.shut_down().await;
    });

    let args = std::fs::read_to_string(args_path).unwrap();
    assert!(args.starts_with("--player\nnative\n"), "{args}");
    let log = std::fs::read_to_string(log).unwrap();
    let seeks: Vec<_> = log
        .lines()
        .map(|line| {
            serde_json::from_str::<serde_json::Value>(line.split_once(' ').unwrap().1).unwrap()
        })
        .filter(|command| command["Type"] == 4)
        .collect();
    assert_eq!(
        seeks,
        [
            serde_json::json!({"Type":4,"Position":65.0,"Relative":false}),
            serde_json::json!({"Type":4,"Position":-20.0,"Relative":true}),
        ]
    );
}

#[test]
#[ignore = "requires the fake_media and fake_mpv examples in a private core"]
fn settings_and_files_that_need_mpv_get_it() {
    let data = Data::new(1, |_| {});
    let (unreadable, unreadable_file) = data.wallpaper("unreadable", VIDEO, "load-fail.mp4");
    let (custom, custom_file) = data.wallpaper("custom", VIDEO, "custom.mp4");
    let (configured, configured_file) = data.wallpaper("configured", VIDEO, "configured.mp4");
    for file in [&unreadable_file, &custom_file, &configured_file] {
        std::fs::write(file, "stand-in").unwrap();
    }
    std::fs::write(
        custom_file.with_file_name("LivelyProperties.json"),
        r#"{"dither":{"type":"slider","value":1}}"#,
    )
    .unwrap();
    let native = example("fake_media");
    let mpv = example("fake_mpv");

    lively_ipc::runtime().unwrap().block_on(async {
        let mut core = Core::start_with(
            &data,
            "NativeMpvFallback",
            &[("LIVELY_MEDIA_PLAYER", &native), ("LIVELY_MPV", &mpv)],
            &[],
        )
        .await;
        let cases = [
            (&unreadable, &unreadable_file, true),
            (&custom, &custom_file, false),
            (&configured, &configured_file, false),
        ];
        for (folder, file, native_attempt) in cases {
            if file == &configured_file {
                std::fs::create_dir_all(data.temp.path().join("Mpv/portable_config")).unwrap();
            }
            core.set(folder, 1).await.unwrap();
            assert!(core.players("fake_media.exe").is_empty());
            let fallback = core.players("fake_mpv.exe");
            assert_eq!(fallback.len(), 1);
            assert_eq!(file.with_extension("mp4.args").exists(), native_attempt);
            core.close(1).await.unwrap();
            for process in fallback {
                assert!(process.exited(0));
                process.release();
            }
        }
        core.shut_down().await;
    });
}

/// An archive and the SHA-256 value it is offered with.
struct Offer {
    bytes: Vec<u8>,
    sha256: String,
}

impl Offer {
    fn new(folder: &Path) -> Self {
        use sha2::Digest;
        let zip = folder.with_extension("zip");
        lively_common::archive::create_from_folders(&zip, &[folder.to_owned()]).unwrap();
        let bytes = std::fs::read(zip).unwrap();
        let sha256 = format!("{:x}", sha2::Sha256::digest(&bytes));
        Self { bytes, sha256 }
    }

    /// Something else than what the list promises.
    fn wrong(&self) -> Self {
        Self {
            bytes: self.bytes.clone(),
            sha256: "0".repeat(64),
        }
    }
}

/// Offers these files as mpv's release and Microsoft's runtime: one answer each, or none.
fn offer_mpv(folder: &Path, mpv: &Offer, runtime: &Offer, answer: bool) -> PathBuf {
    use std::io::{Read, Write};
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let source = |name: &str, offer: &Offer| {
        let url = format!("http://{}/{name}", listener.local_addr().unwrap());
        serde_json::json!({"url": url, "size": offer.bytes.len(), "sha256": offer.sha256})
    };
    let mut sources = source("mpv.zip", mpv);
    sources["runtime"] = source("runtime.vsix", runtime);
    sources["runtime"]["files"] = serde_json::json!(["x64/runtime.dll"]);
    let list = folder.join("download.json");
    std::fs::write(&list, sources.to_string()).unwrap();
    if answer {
        let answers = [mpv.bytes.clone(), runtime.bytes.clone()];
        std::thread::spawn(move || {
            for zip in answers {
                let (mut socket, _) = listener.accept().unwrap();
                let mut request = Vec::new();
                while !request.ends_with(b"\r\n\r\n") {
                    let mut byte = [0];
                    socket.read_exact(&mut byte).unwrap();
                    request.push(byte[0]);
                }
                write!(
                    socket,
                    "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    zip.len()
                )
                .unwrap();
                // Late enough that the wallpaper is seen without mpv first.
                std::thread::sleep(Duration::from_secs(3));
                let _ = socket.write_all(&zip);
            }
        });
    }
    list
}

#[test]
#[ignore = "requires the fake_media and fake_mpv examples in a private core"]
// mpv is not in the package: Lively's player shows the wallpaper until mpv has been fetched, once.
fn a_wallpaper_that_needs_mpv_plays_until_mpv_has_been_fetched() {
    let data = Data::new(1, |_| {});
    let (custom, file) = data.wallpaper("custom", VIDEO, "custom.mp4");
    let (subtitled, subtitled_file) = data.wallpaper("subtitled", VIDEO, "subtitles.mp4");
    for file in [&file, &subtitled_file] {
        std::fs::write(file, "stand-in").unwrap();
    }
    std::fs::write(
        file.with_file_name("LivelyProperties.json"),
        r#"{"dither":{"type":"slider","value":1}}"#,
    )
    .unwrap();
    let release = data.temp.path().join("release");
    std::fs::create_dir(&release).unwrap();
    std::fs::copy(example("fake_mpv"), release.join("mpv.exe")).unwrap();
    // Only some files of Microsoft's archive are wanted.
    let redistributable = data.temp.path().join("redistributable");
    std::fs::create_dir_all(redistributable.join("x64")).unwrap();
    for file in ["x64/runtime.dll", "x64/other.dll", "manifest.json"] {
        std::fs::write(redistributable.join(file), "runtime").unwrap();
    }
    let offer = data.temp.path().join("offer");
    std::fs::create_dir(&offer).unwrap();
    let (mpv, runtime) = (Offer::new(&release), Offer::new(&redistributable));
    let native = example("fake_media");
    let plugins = data.temp.path().join("plugins");

    let start = |list: PathBuf| {
        let (data, native) = (&data, &native);
        async move {
            Core::start_with(
                data,
                "MpvDownload",
                &[
                    ("LIVELY_MEDIA_PLAYER", native),
                    ("LIVELY_MPV_DOWNLOAD", &list),
                ],
                &[],
            )
            .await
        }
    };
    lively_ipc::runtime().unwrap().block_on(async {
        // Something else than what the list promises is never used.
        for (mpv, runtime) in [(&mpv.wrong(), &runtime), (&mpv, &runtime.wrong())] {
            let mut core = start(offer_mpv(&offer, mpv, runtime, true)).await;
            core.set(&custom, 1).await.unwrap();
            tokio::time::sleep(Duration::from_secs(8)).await;
            assert!(core.players("mpv.exe").is_empty());
            core.wait_players(PLAYER, 1)
                .await
                .into_iter()
                .for_each(Pinned::release);
            assert_eq!(std::fs::read_dir(&plugins).unwrap().count(), 0);
            core.close(1).await.unwrap();
            core.shut_down().await;
        }
        let home = plugins.join(format!("mpv-{}", &mpv.sha256[..8]));
        // The player itself finds the subtitles of the first.
        for wallpaper in [&subtitled, &custom] {
            let _ = std::fs::remove_dir_all(&home);
            let mut core = start(offer_mpv(&offer, &mpv, &runtime, true)).await;
            core.set(wallpaper, 1).await.unwrap();
            core.wait_players(PLAYER, 1)
                .await
                .into_iter()
                .for_each(Pinned::release);
            let players = core.wait_players("mpv.exe", 1).await;
            assert!(home.join("runtime.dll").is_file());
            assert!(!home.join("other.dll").exists());
            assert_eq!(std::fs::read_dir(&plugins).unwrap().count(), 1);
            core.wait_players(PLAYER, 0).await;
            core.close(1).await.unwrap();
            for process in players {
                assert!(process.exited(0));
                process.release();
            }
            core.shut_down().await;
        }

        // From now on mpv is there at once, and nobody answers a second request.
        let mut core = start(offer_mpv(&offer, &mpv, &runtime, false)).await;
        core.set(&custom, 1).await.unwrap();
        assert!(core.players(PLAYER).is_empty());
        core.wait_players("mpv.exe", 1)
            .await
            .into_iter()
            .for_each(Pinned::release);
        core.close(1).await.unwrap();
        core.shut_down().await;
    });
}

#[test]
#[ignore = "requires the fake_media example in a private core"]
fn native_startup_reports_initialization_and_file_errors_without_mpv() {
    let data = Data::new(1, |_| {});
    let (initialization, initialization_file) = data.wallpaper("init-error", VIDEO, "exit-87.mp4");
    let (unreadable, unreadable_file) = data.wallpaper("file-error", VIDEO, "load-fail.mp4");
    for file in [initialization_file, unreadable_file] {
        std::fs::write(file, "stand-in").unwrap();
    }
    let native = example("fake_media");
    let missing = data.temp.path().join("absent-mpv.exe");

    lively_ipc::runtime().unwrap().block_on(async {
        let mut core = Core::start_with(
            &data,
            "NativeStartupErrors",
            &[("LIVELY_MEDIA_PLAYER", &native), ("LIVELY_MPV", &missing)],
            &[],
        )
        .await;
        for (wallpaper, expected) in [
            (initialization, "WallpaperPluginFail"),
            (unreadable, "WallpaperFile"),
        ] {
            let error = core.set(&wallpaper, 1).await.unwrap_err();
            assert!(error.contains(expected), "{error}");
        }
        core.shut_down().await;
    });
}

#[test]
#[ignore = "starts processes; build the examples and lively-watchdog first"]
// START-01, START-03, RUN-01, RUN-02, RUN-05, CLI-08, CLI-14, CLI-41: a second launch shows
// the one UI of the running core; closing it does not wait for a UI that ignores it.
fn second_launch_and_ui() {
    let data = Data::new(1, |_| {});
    let ui = Ui::new(&data);
    lively_ipc::runtime().unwrap().block_on(async {
        let mut core = Core::start(&data, "Launch", &ui.environment()).await;
        assert_eq!(ui.starts(), 0);
        assert!(launch_again(&data, "Launch", &ui).success());
        until("the UI started", || ui.starts() == 1).await;
        assert!(launch_again(&data, "Launch", &ui).success());
        until("the UI was asked forward", || {
            ui.lines().iter().any(|line| line == "WM SHOW")
        })
        .await;
        core.command(&["app", "--showApp", "true"]).await.unwrap();
        assert_eq!(ui.starts(), 1);
        core.wait_players(UI, 1)
            .await
            .into_iter()
            .for_each(Pinned::release);

        let processes = core.wait_players(UI, 1).await;
        let asked = Instant::now();
        core.command(&["app", "--showApp", "false"]).await.unwrap();
        for process in processes {
            assert!(process.exited(10_000), "the UI was not ended");
            process.release();
        }
        // RUN-05: a UI that ignores the close request is ended after 3.5 s, not before or long after.
        let waited = asked.elapsed();
        assert!(
            waited >= Duration::from_millis(3300) && waited < Duration::from_secs(6),
            "the UI was ended after {waited:?}"
        );
        core.command(&["screensaver", "--configure", "true"])
            .await
            .unwrap();
        until("the UI started again", || ui.starts() == 2).await;

        // The reply may be lost to the exit it asks for.
        let _ = core.command(&["app", "--shutdown", "true"]).await;
        core.wait_exit().await;
    });
}

#[test]
#[ignore = "starts processes; build the examples and lively-watchdog first"]
// START-05, START-12, START-17: the saved wallpaper comes back, also after the core was killed,
// and the end of the Windows session ends the core and its players.
fn restore_after_a_kill_and_session_end() {
    let data = Data::new(1, |settings| {
        settings.video_player = lively_models::LivelyMediaPlayer::wmf;
    });
    let (folder, file) = data.wallpaper("kept", VIDEO, "kept.mp4");
    std::fs::write(file, "stand-in").unwrap();
    let fake = example("fake_media");
    let environment: [(&str, &Path); 1] = [("LIVELY_MEDIA_PLAYER", &fake)];
    lively_ipc::runtime().unwrap().block_on(async {
        let mut core = Core::start(&data, "Restore", &environment).await;
        core.set(&folder, 1).await.unwrap();
        core.wait_running(1).await;
        // Dropping the harness kills the core outright.
        drop(core);
        let mut core = Core::start(&data, "Restore", &environment).await;
        core.wait_running(1).await;
        let players = core.wait_players(PLAYER, 1).await;

        // START-01: a second core finds the first, hands its arguments over and leaves. It
        // makes nothing of its own: its (empty) data folder stays empty, and the first core
        // keeps its one wallpaper, its one player and its one hidden window.
        let other = tempfile::tempdir().unwrap();
        let pipe = format!(r"\\.\pipe\LivelyRust.Restore.{}", std::process::id());
        let second = Command::new(env!("CARGO_BIN_EXE_Lively"))
            .args(["--no-desktop", "--ipc-pipe", &pipe, "--data-dir"])
            .arg(other.path())
            .args(["app", "--volume", "20"])
            .status()
            .unwrap();
        assert!(second.success());
        assert_eq!(std::fs::read_dir(other.path()).unwrap().count(), 0);
        assert_eq!(core.running().await.len(), 1);
        let again = core.players(PLAYER);
        assert_eq!(again.len(), 1);
        again.into_iter().for_each(Pinned::release);

        let windows = core.windows("LivelyRust.Core.MessageWindow");
        assert_eq!(windows.len(), 1);
        // SAFETY: a scalar message to the hidden window of the test's own core.
        unsafe {
            SendNotifyMessageW(windows[0], WM_ENDSESSION, WPARAM(1), LPARAM(0)).unwrap();
        }
        core.wait_exit().await;
        for player in players {
            assert!(player.exited(10_000), "a player survived the session end");
            player.release();
        }
    });
}

#[test]
#[ignore = "starts processes; build the examples and lively-watchdog first"]
// START-14, PLAY-13: Windows may kill the core once it has answered the end of the session, so
// the players are gone by then. A player that Windows ended first is not a crash.
fn session_end_closes_the_players_before_it_is_answered() {
    let data = Data::new(2, |settings| {
        settings.video_player = lively_models::LivelyMediaPlayer::wmf;
    });
    let (folder, file) = data.wallpaper("video", VIDEO, "hang-on-close.mp4");
    std::fs::write(file, "stand-in").unwrap();
    let (web, file) = data.wallpaper("web", WEB, "index.html");
    std::fs::write(file, "<html></html>").unwrap();
    let (fake, fake_web) = (example("fake_media"), example("fake_web"));
    let environment: [(&str, &Path); 2] = [
        ("LIVELY_MEDIA_PLAYER", &fake),
        ("LIVELY_WEB_PLAYER", &fake_web),
    ];
    lively_ipc::runtime().unwrap().block_on(async {
        let mut core = Core::start(&data, "SessionEnd", &environment).await;
        core.set(&folder, 1).await.unwrap();
        core.set(&web, 2).await.unwrap();
        core.wait_running(2).await;
        let window = core.windows("LivelyRust.Core.MessageWindow")[0];
        let send = |message, wparam| {
            // SAFETY: a scalar message to the hidden window of the test's own core.
            unsafe {
                let mut answer = 0;
                let sent = SendMessageTimeoutW(
                    window,
                    message,
                    WPARAM(wparam),
                    LPARAM(0),
                    SMTO_NORMAL,
                    10_000,
                    Some(&mut answer),
                );
                assert_ne!(sent.0, 0, "the core did not answer");
                answer
            }
        };

        assert_eq!(send(WM_QUERYENDSESSION, 0), 1);
        for name in [PLAYER, WEB_PLAYER] {
            let player = core.wait_players(name, 1).await.remove(0);
            player.terminate().unwrap();
            assert!(player.exited(5000));
            player.release();
        }
        // A crash would be reported at once, and followed by a restart after a second.
        tokio::time::sleep(Duration::from_millis(1800)).await;
        assert!(core.players(PLAYER).is_empty() && core.players(WEB_PLAYER).is_empty());
        assert_eq!(core.take_errors(), Vec::<String>::new());

        // The user stays after all.
        send(WM_ENDSESSION, 0);
        let mut players = core.wait_players(PLAYER, 1).await;
        players.extend(core.wait_players(WEB_PLAYER, 1).await);
        assert_eq!(core.running().await.len(), 2);

        assert_eq!(send(WM_QUERYENDSESSION, 0), 1);
        send(WM_ENDSESSION, 1);
        for player in players {
            assert!(player.exited(0), "answered before a player was gone");
            player.release();
        }
        core.wait_exit().await;
    });
    // The wallpapers come back at the next logon.
    let layout = std::fs::read_to_string(data.temp.path().join("WallpaperLayout.json")).unwrap();
    assert!(
        layout.contains("web") && layout.contains("video"),
        "{layout}"
    );
}

#[test]
#[ignore = "starts processes; build the examples and lively-watchdog first"]
// START-18: the first run opens the UI without being asked.
fn first_run_shows_the_ui() {
    let data = Data::new(1, |settings| settings.is_first_run = true);
    let ui = Ui::new(&data);
    lively_ipc::runtime().unwrap().block_on(async {
        let core = Core::start(&data, "FirstRun", &ui.environment()).await;
        until("the UI started", || ui.starts() == 1).await;
        core.shut_down().await;
    });
}

#[test]
#[ignore = "starts processes; build the examples and lively-watchdog first"]
// RUN-03: the UI window comes back where the user left it, within one run of the core.
fn ui_window_position_is_remembered() {
    let data = Data::new(1, |_| {});
    // One display with a working area, so that the remembered place is on it.
    let area = lively_models::Rectangle::new(0, 0, 1920, 1080);
    let display = lively_models::DisplayMonitor {
        device_id: Some("virtual-1".into()),
        index: 1,
        is_primary: true,
        bounds: area,
        working_area: area,
        ..Default::default()
    };
    lively_common::JsonStorage::store(data.temp.path().join("displays.json"), &vec![display])
        .unwrap();
    let ui = Ui::new(&data);
    let mut environment = ui.environment().to_vec();
    let window_marker = Path::new("1");
    environment.push(("LIVELY_UI_WINDOW", window_marker));
    lively_ipc::runtime().unwrap().block_on(async {
        let mut core = Core::start(&data, "Remember", &environment).await;
        core.command(&["app", "--showApp", "true"]).await.unwrap();
        let process = core.wait_players(UI, 1).await.remove(0);
        let find = || ui_window(process.pid());
        until("the UI window", || find().is_some()).await;
        let window = find().unwrap();
        // The user moves and resizes it.
        // SAFETY: a scalar-only call on the test's own stand-in window.
        unsafe {
            SetWindowPos(
                window,
                None,
                300,
                200,
                500,
                400,
                SWP_NOZORDER | SWP_NOACTIVATE,
            )
            .unwrap();
        }
        core.command(&["app", "--showApp", "false"]).await.unwrap();
        until("the UI is gone", || find().is_none()).await;
        core.wait_players(UI, 0).await;
        core.command(&["app", "--showApp", "true"]).await.unwrap();
        until("the UI started again", || ui.starts() == 2).await;
        until("the remembered place was passed on", || {
            ui.lines()
                .iter()
                .any(|line| line == "WM RECT 300 200 500 400")
        })
        .await;
        core.shut_down().await;
    });
}

#[test]
#[ignore = "starts processes; build the examples and lively-watchdog first"]
// RUN-01: a UI whose window was just closed still runs and reads for a moment. A request to open it
// must not end there.
fn ui_opens_again_right_after_it_was_closed() {
    let data = Data::new(1, |_| {});
    let ui = Ui::new(&data);
    let mut environment = ui.environment().to_vec();
    environment.push(("LIVELY_UI_WINDOW", Path::new("1")));
    environment.push(("LIVELY_UI_LINGERS", Path::new("700")));
    lively_ipc::runtime().unwrap().block_on(async {
        let mut core = Core::start(&data, "Reopen", &environment).await;
        core.command(&["app", "--showApp", "true"]).await.unwrap();
        let process = core.wait_players(UI, 1).await.remove(0);
        until("the UI window", || ui_window(process.pid()).is_some()).await;
        // Closed by the core.
        core.command(&["app", "--showApp", "false"]).await.unwrap();
        core.command(&["app", "--showApp", "true"]).await.unwrap();
        until("a second UI", || ui.starts() == 2).await;
        let process = core.wait_players(UI, 1).await.remove(0);
        until("its window", || ui_window(process.pid()).is_some()).await;
        // Closed by the user, some time after the start.
        tokio::time::sleep(Duration::from_millis(1100)).await;
        let window = ui_window(process.pid()).unwrap();
        // SAFETY: posts a message to the test's own stand-in window.
        unsafe { PostMessageW(Some(window), WM_CLOSE, WPARAM(0), LPARAM(0)) }.unwrap();
        until("its end", || ui_window(process.pid()).is_none()).await;
        core.command(&["app", "--showApp", "true"]).await.unwrap();
        until("a third UI", || ui.starts() == 3).await;
        // A UI that runs is not started again.
        let process = core.wait_players(UI, 1).await.remove(0);
        until("the last window", || ui_window(process.pid()).is_some()).await;
        core.command(&["app", "--showApp", "true"]).await.unwrap();
        assert_eq!(ui.starts(), 3);
        core.shut_down().await;
    });
}

#[test]
#[ignore = "starts processes; build the examples and lively-watchdog first"]
fn shutdown_closes_both_players_ui_and_private_rpc_pipe() {
    let data = Data::new(2, |settings| {
        settings.video_player = lively_models::LivelyMediaPlayer::wmf;
    });
    let ui = Ui::new(&data);
    let fake = example("fake_media");
    let mut environment = ui.environment().to_vec();
    environment.push(("LIVELY_MEDIA_PLAYER", fake.as_path()));
    let (folder, file) = data.wallpaper("shutdown", VIDEO, "clean.mp4");
    std::fs::write(file, "stand-in").unwrap();

    lively_ipc::runtime().unwrap().block_on(async {
        let mut core = Core::start(&data, "Shutdown", &environment).await;
        core.command(&["app", "--showApp", "true"]).await.unwrap();
        core.set(&folder, 1).await.unwrap();
        core.set(&folder, 2).await.unwrap();
        core.wait_players(PLAYER, 2)
            .await
            .into_iter()
            .for_each(Pinned::release);
        core.wait_players(UI, 1)
            .await
            .into_iter()
            .for_each(Pinned::release);
        core.shut_down().await;
        let pipe = format!(r"\\.\pipe\LivelyRust.Shutdown.{}", std::process::id());
        assert!(
            lively_ipc::connect(&pipe, Duration::from_millis(200))
                .await
                .is_err()
        );
    });
}

#[test]
#[ignore = "starts processes; build the examples and lively-watchdog first"]
// UI-19: closing the UI exits only the UI process; running wallpaper players stay alive in core.
fn closing_ui_leaves_running_wallpapers_alive() {
    let data = Data::new(2, |settings| {
        settings.video_player = lively_models::LivelyMediaPlayer::wmf;
    });
    let ui = Ui::new(&data);
    let fake = example("fake_media");
    let window_marker = Path::new("1");
    let mut environment = ui.environment().to_vec();
    environment.push(("LIVELY_MEDIA_PLAYER", fake.as_path()));
    environment.push(("LIVELY_UI_WINDOW", window_marker));
    let (folder, file) = data.wallpaper("stay-alive", VIDEO, "clean.mp4");
    std::fs::write(file, "stand-in").unwrap();

    lively_ipc::runtime().unwrap().block_on(async {
        let mut core = Core::start(&data, "UiCloseKeepsPlayers", &environment).await;
        core.set(&folder, 1).await.unwrap();
        core.set(&folder, 2).await.unwrap();
        core.wait_running(2).await;
        let player_pids: std::collections::BTreeSet<u32> = core
            .wait_players(PLAYER, 2)
            .await
            .into_iter()
            .map(|p| {
                let id = p.pid();
                p.release();
                id
            })
            .collect();

        core.command(&["app", "--showApp", "true"]).await.unwrap();
        let ui_procs = core.wait_players(UI, 1).await;
        let ui_pid = ui_procs[0].pid();
        let find_ui_window = || ui_window(ui_pid);
        until("the UI window opened", || find_ui_window().is_some()).await;

        // Close the UI window directly (as clicking X does).
        let ui_hwnd = find_ui_window().unwrap();
        // SAFETY: posts WM_CLOSE to this test's own stand-in UI window only.
        unsafe {
            PostMessageW(Some(ui_hwnd), WM_CLOSE, WPARAM(0), LPARAM(0)).unwrap();
        }
        for proc in ui_procs {
            assert!(
                proc.exited(10_000),
                "UI process did not exit on window close"
            );
            proc.release();
        }
        assert!(find_ui_window().is_none());

        // Wallpapers and their exact player processes must remain alive.
        assert_eq!(core.running().await, ["virtual-1", "virtual-2"]);
        let after_pids: std::collections::BTreeSet<u32> = core
            .wait_players(PLAYER, 2)
            .await
            .into_iter()
            .map(|p| {
                let id = p.pid();
                p.release();
                id
            })
            .collect();
        assert_eq!(after_pids, player_pids);
        core.shut_down().await;
    });
}
