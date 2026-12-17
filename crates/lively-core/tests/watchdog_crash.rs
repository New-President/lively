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
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let fixture = std::env::var_os("LIVELY_WATCHDOG_FIXTURE")
        .map(std::path::PathBuf::from)
        .unwrap_or(root.join("target-lively-core/debug/examples/watchdog_fixture.exe"));
    let helper = std::env::var_os("LIVELY_WATCHDOG")
        .map(std::path::PathBuf::from)
        .unwrap_or(root.join("target-lively-cli/debug/lively-watchdog.exe"));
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
// WDOG-01, WDOG-02: core starts the watchdog lazily on the first wallpaper with its own PID,
// sends ADD when each wallpaper starts, and sends RMV when closed.
fn watchdog_starts_lazily_with_core_pid_and_tracks_player_lifecycle() {
    use support::harness::{Core, Data, example};

    let data = Data::new(1, |settings| {
        settings.video_player = lively_models::LivelyMediaPlayer::wmf;
    });
    let (folder, file) = data.wallpaper("clean", 7, "clean.mp4");
    std::fs::write(file, "stand-in").unwrap();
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
        let players = core.wait_players("fake_media.exe", 1).await;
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
