#![cfg(windows)]
mod support;
use std::{
    io::{BufRead, BufReader},
    process::{Child, Command, Stdio},
    time::{Duration, Instant},
};
use windows::Win32::{Foundation::*, System::Threading::*};
struct Parent(Child);
impl Drop for Parent {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}
struct Pinned(HANDLE);
impl Pinned {
    fn open(pid: u32) -> Self {
        // SAFETY: PID came directly from the owned fixture; retain a handle so cleanup cannot target a reused PID.
        Self(
            unsafe {
                OpenProcess(
                    PROCESS_SYNCHRONIZE | PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_TERMINATE,
                    false,
                    pid,
                )
            }
            .unwrap(),
        )
    }
    fn exited(&self, milliseconds: u32) -> bool {
        // SAFETY: this wrapper owns a valid process handle until Drop.
        unsafe { WaitForSingleObject(self.0, milliseconds) == WAIT_OBJECT_0 }
    }
}
impl Drop for Pinned {
    fn drop(&mut self) {
        // SAFETY: this handle pins only a test-owned process; guards remove leftovers even after failed assertions.
        unsafe {
            let _ = TerminateProcess(self.0, 200);
            let _ = WaitForSingleObject(self.0, 5000);
            let _ = CloseHandle(self.0);
        }
    }
}
#[test]
#[ignore = "requires cargo build -p lively-core --example watchdog_fixture and built LIVELY_WATCHDOG helper"]
// WDOG-04: real helper survives abrupt parent death and kills an explicitly tracked non-job parked child.
fn helper_survives_parent_job_lifetime_and_cleans_tracked_fixture() {
    let fixture = std::env::var_os("LIVELY_WATCHDOG_FIXTURE")
        .filter(|p| !p.is_empty())
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| support::harness::example("watchdog_fixture"));
    let helper = support::harness::watchdog_executable();
    let mut parent = Parent(
        Command::new(fixture)
            .env("LIVELY_WATCHDOG", helper)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap(),
    );
    let mut ready = String::new();
    BufReader::new(parent.0.stdout.take().unwrap())
        .read_line(&mut ready)
        .unwrap();
    let ids: Vec<u32> = ready
        .split_whitespace()
        .map(|p| p.parse().unwrap())
        .collect();
    assert_eq!(ids.len(), 2);
    let child = Pinned::open(ids[0]);
    let watchdog = Pinned::open(ids[1]);
    assert!(!child.exited(0));
    assert!(!watchdog.exited(0));
    parent.0.kill().unwrap();
    parent.0.wait().unwrap();
    assert!(
        child.exited(10000),
        "watchdog did not terminate tracked fixture after parent crash"
    );
    assert!(
        watchdog.exited(10000),
        "watchdog did not exit after finishing parent-crash cleanup"
    );
}

#[test]
#[ignore = "starts processes; build the examples first"]
// WDOG-01, WDOG-02: core starts the watchdog lazily, with its own PID, on the first wallpaper
// that is a program of others, sends ADD when each such wallpaper starts, and sends RMV when
// closed. Lively's own players clean up themselves and need none.
fn watchdog_starts_lazily_with_core_pid_and_tracks_player_lifecycle() {
    use support::harness::{Core, Data, example};

    let data = Data::new(1, |settings| {
        settings.video_player = lively_models::LivelyMediaPlayer::wmf;
    });
    let (folder, file) = data.wallpaper("clean", 7, "clean.mp4");
    std::fs::write(file, "stand-in").unwrap();
    let (program, executable) = data.wallpaper("program", 0, "app_fixture.exe");
    std::fs::copy(example("app_fixture"), executable).unwrap();
    let record = data.temp.path().join("watchdog.log");
    let fake_watchdog = example("watchdog_fixture");
    let fake_media = example("fake_media");

    let read_lines = || -> Vec<String> {
        std::fs::read_to_string(&record)
            .unwrap_or_default()
            .lines()
            .map(str::to_owned)
            .collect()
    };

    lively_ipc::runtime().unwrap().block_on(async {
        let mut core = Core::start_configured(&data, "WatchdogPipe", &[], |command| {
            command
                .env("LIVELY_WATCHDOG", &fake_watchdog)
                .env("LIVELY_WATCHDOG_RECORD", &record)
                .env("LIVELY_MEDIA_PLAYER", &fake_media);
        })
        .await;
        let core_pid = core.pid();

        // WDOG-01: no watchdog starts before the first wallpaper is set.
        tokio::time::sleep(Duration::from_millis(250)).await;
        assert!(
            !record.exists(),
            "watchdog started before any wallpaper was set: {:?}",
            read_lines()
        );
        core.set(&folder, 1).await.unwrap();
        core.wait_running(1).await;
        for player in core.wait_players("fake_media.exe", 1).await {
            player.release();
        }
        assert!(
            !record.exists(),
            "watchdog started for our own player: {:?}",
            read_lines()
        );

        core.set(&program, 1).await.unwrap();
        core.wait_running(1).await;
        let players = core.wait_players("app_fixture.exe", 1).await;
        let player_pid = players[0].pid();
        for player in players {
            player.release();
        }

        let deadline = Instant::now() + Duration::from_secs(10);
        let expected_add = format!("ADD {player_pid}");
        while !read_lines().iter().any(|l| l == &expected_add) {
            assert!(
                Instant::now() < deadline,
                "missing {expected_add} in {:?}",
                read_lines()
            );
            tokio::time::sleep(Duration::from_millis(30)).await;
        }
        let lines = read_lines();
        let starts: Vec<_> = lines.iter().filter(|l| l.starts_with("START ")).collect();
        assert_eq!(
            starts.len(),
            1,
            "expected exactly one watchdog start: {lines:?}"
        );
        assert!(
            starts[0].starts_with(&format!("START {core_pid}")),
            "watchdog did not receive core PID {core_pid}: {starts:?}"
        );

        core.close(1).await.unwrap();
        let deadline = Instant::now() + Duration::from_secs(10);
        let expected_rmv = format!("RMV {player_pid}");
        while !read_lines().iter().any(|l| l == &expected_rmv) {
            assert!(
                Instant::now() < deadline,
                "missing {expected_rmv} in {:?}",
                read_lines()
            );
            tokio::time::sleep(Duration::from_millis(30)).await;
        }

        core.shut_down().await;
        let final_lines = read_lines();
        assert_eq!(
            final_lines
                .iter()
                .filter(|l| l.starts_with("START "))
                .count(),
            1,
            "unexpected extra watchdog start: {final_lines:?}"
        );
    });
}

#[test]
#[ignore = "starts processes; build the examples and both players first"]
// WDOG-04 for Lively's own players: nothing is left of them, their browsers included, after the
// core died.
fn our_own_players_end_after_the_core_died() {
    use support::harness::{Core, Data, media_player_executable, web_player_executable};

    let (media, web) = (media_player_executable(), web_player_executable());
    let data = Data::new(2, |settings| {
        settings.picture_player = lively_models::LivelyPicturePlayer::mpv;
    });
    let (picture, file) = data.wallpaper("picture", 11, "picture.bmp");
    // One blue pixel.
    let mut bitmap =
        b"BM\x3a\0\0\0\0\0\0\0\x36\0\0\0\x28\0\0\0\x01\0\0\0\x01\0\0\0\x01\0\x18\0".to_vec();
    bitmap.resize(54, 0);
    bitmap.extend([255, 0, 0, 0]);
    std::fs::write(file, bitmap).unwrap();
    let (page, file) = data.wallpaper("page", 1, "index.html");
    std::fs::write(file, "<html></html>").unwrap();
    lively_ipc::runtime().unwrap().block_on(async {
        let environment = [
            ("LIVELY_MEDIA_PLAYER", media.as_path()),
            ("LIVELY_WEB_PLAYER", web.as_path()),
        ];
        let mut core = Core::start(&data, "OwnPlayers", &environment).await;
        core.set(&picture, 1).await.unwrap();
        core.set(&page, 2).await.unwrap();
        core.wait_running(2).await;
        let name = |path: &std::path::Path| path.file_name().unwrap().to_str().unwrap().to_owned();
        let mut players = core.wait_players(&name(&media), 1).await;
        players.extend(core.wait_players(&name(&web), 1).await);
        let browsers = core.players("msedgewebview2.exe");
        assert!(!browsers.is_empty(), "the page has no browser");
        drop(core); // ends the core at once, as a crash does
        // Closed soon after loading, WebView2 can take six seconds to end. The web player does not
        // wait that long, so only the other one always ends in order.
        assert!(players[0].exited(10_000), "the media player is left");
        assert_eq!(players[0].exit_code(), 0, "the media player was ended");
        for process in players.into_iter().chain(browsers) {
            assert!(process.exited(10_000), "process {} is left", process.pid());
            process.release();
        }
    });
}
