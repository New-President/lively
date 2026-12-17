//! All subprocesses belong to these tests; no installed Lively is enumerated
//! for termination, and every desktop refresh callback is inert.
use lively_watchdog::{Command, Watchdog, parse};
use std::{
    io::{self, BufReader, Cursor, Read},
    os::windows::process::CommandExt,
    process::{Child, Command as ProcessCommand, Stdio},
    sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    },
};

struct ChildGuard(Child);
impl Drop for ChildGuard {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}
fn sleeper() -> ChildGuard {
    ChildGuard(
        ProcessCommand::new("powershell.exe")
            .args([
                "-NoProfile",
                "-NonInteractive",
                "-WindowStyle",
                "Hidden",
                "-Command",
                "Start-Sleep -Seconds 600",
            ])
            .creation_flags(0x0800_0000)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .unwrap(),
    )
}

#[test]
fn command_protocol_handles_bad_lines_and_case() {
    for (line, expected) in [
        ("ADD 123", Command::Add(123)),
        (" add\t123 ", Command::Add(123)),
        ("rMv 123", Command::Remove(123)),
        ("cLr", Command::Clear),
    ] {
        assert_eq!(parse(line), Some(expected));
    }
    for line in [
        "",
        "ADD",
        "ADD 0",
        "ADD -1",
        "ADD 4294967296",
        "ADD bad",
        "ADD 1 2",
        "RMV",
        "CLR 1",
        "QUIT",
        "x 42",
    ] {
        assert_eq!(parse(line), None, "{line:?}");
    }
}

#[test]
fn acknowledgements_follow_applied_commands_and_report_failed_add() {
    struct Replies {
        sender: std::sync::mpsc::Sender<String>,
        pending: Vec<u8>,
    }
    impl io::Write for Replies {
        fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
            self.pending.extend_from_slice(bytes);
            Ok(bytes.len())
        }
        fn flush(&mut self) -> io::Result<()> {
            let text =
                String::from_utf8(std::mem::take(&mut self.pending)).map_err(io::Error::other)?;
            self.sender.send(text).map_err(io::Error::other)
        }
    }
    let child = sleeper();
    let watchdog = Watchdog::new(std::process::id()).unwrap();
    let (sender, replies) = std::sync::mpsc::channel();
    let input = format!(
        "ADD {}\nRMV {}\nADD {}\nCLR\ninvalid\n",
        child.0.id(),
        child.0.id(),
        u32::MAX
    );
    watchdog
        .listen_with_ack(
            Cursor::new(input.into_bytes()),
            Replies {
                sender,
                pending: Vec::new(),
            },
        )
        .unwrap();
    let next = || {
        replies
            .recv_timeout(std::time::Duration::from_secs(5))
            .unwrap()
    };
    assert_eq!(next(), "READY\n");
    assert_eq!(next(), format!("OK ADD {}\n", child.0.id()));
    assert_eq!(next(), format!("OK RMV {}\n", child.0.id()));
    let failure = next();
    assert!(failure.starts_with("ERR "), "{failure:?}");
    assert_eq!(failure.lines().count(), 1);
    assert_eq!(next(), "OK CLR\n");
    assert_eq!(next(), "ERR invalid command\n");
    assert!(
        watchdog
            .apply_checked(Command::Add(std::process::id()))
            .is_err()
    );
    assert!(watchdog.apply_checked(Command::Add(u32::MAX)).is_err());
    assert!(
        replies
            .recv_timeout(std::time::Duration::from_secs(5))
            .is_err()
    );
}

#[test]
fn parent_exit_kills_only_retained_children_and_refreshes_once() {
    let mut parent = sleeper();
    let mut wallpaper = sleeper();
    let mut unrelated = sleeper();
    let watchdog = Watchdog::new(parent.0.id()).unwrap();
    watchdog.apply(Command::Add(wallpaper.0.id()));
    watchdog.apply(Command::Add(wallpaper.0.id()));
    watchdog.apply(Command::Add(parent.0.id()));
    watchdog.apply(Command::Add(std::process::id()));
    parent.0.kill().unwrap();
    let refreshes = AtomicUsize::new(0);
    assert_eq!(
        watchdog
            .wait_and_cleanup(|| {
                refreshes.fetch_add(1, Ordering::Relaxed);
            })
            .unwrap(),
        1
    );
    assert!(!wallpaper.0.wait().unwrap().success());
    assert!(unrelated.0.try_wait().unwrap().is_none());
    assert_eq!(refreshes.load(Ordering::Relaxed), 1);
}

/// WDOG-06: the refresh is the last step. When it runs, every tracked process
/// is already gone, so the repaint cannot show a last frame of a wallpaper that
/// is still alive.
#[test]
fn the_desktop_refresh_runs_after_every_tracked_process_has_ended() {
    let mut parent = sleeper();
    let mut first = sleeper();
    let mut second = sleeper();
    let watchdog = Watchdog::new(parent.0.id()).unwrap();
    watchdog.apply(Command::Add(first.0.id()));
    watchdog.apply(Command::Add(second.0.id()));
    parent.0.kill().unwrap();
    let mut states = Vec::new();
    watchdog
        .wait_and_cleanup(|| {
            states.push((
                first.0.try_wait().unwrap().is_some(),
                second.0.try_wait().unwrap().is_some(),
            ));
        })
        .unwrap();
    assert_eq!(states, [(true, true)]);
}

#[test]
fn remove_and_clear_release_processes_without_killing_them() {
    for clear in [false, true] {
        let mut parent = sleeper();
        let mut wallpaper = sleeper();
        let watchdog = Watchdog::new(parent.0.id()).unwrap();
        watchdog.apply(Command::Add(wallpaper.0.id()));
        watchdog.apply(if clear {
            Command::Clear
        } else {
            Command::Remove(wallpaper.0.id())
        });
        parent.0.kill().unwrap();
        assert_eq!(watchdog.wait_and_cleanup(|| {}).unwrap(), 0);
        assert!(wallpaper.0.try_wait().unwrap().is_none());
    }
}

#[test]
fn waits_for_parent_handle_even_when_stdin_has_closed() {
    let mut parent = sleeper();
    let watchdog = Watchdog::new(parent.0.id()).unwrap();
    watchdog
        .listen(Cursor::new(b"bad\nADD invalid\nCLR\n"))
        .unwrap();
    let refreshes = Arc::new(AtomicUsize::new(0));
    let count = refreshes.clone();
    let worker = std::thread::spawn(move || {
        watchdog.wait_and_cleanup(|| {
            count.fetch_add(1, Ordering::Relaxed);
        })
    });
    // The OS handle wait, not EOF, determines lifetime.
    std::thread::sleep(std::time::Duration::from_millis(30));
    assert!(!worker.is_finished());
    assert_eq!(refreshes.load(Ordering::Relaxed), 0);
    parent.0.kill().unwrap();
    assert_eq!(worker.join().unwrap().unwrap(), 0);
    assert_eq!(refreshes.load(Ordering::Relaxed), 1);
}

#[test]
fn vanished_child_handle_does_not_get_reopened_during_cleanup() {
    let mut parent = sleeper();
    let mut wallpaper = sleeper();
    let mut other = sleeper();
    let watchdog = Watchdog::new(parent.0.id()).unwrap();
    watchdog.apply(Command::Add(wallpaper.0.id()));
    wallpaper.0.kill().unwrap();
    wallpaper.0.wait().unwrap();
    watchdog.apply(Command::Add(wallpaper.0.id()));
    parent.0.kill().unwrap();
    let _ = watchdog.wait_and_cleanup(|| {}).unwrap();
    assert!(other.0.try_wait().unwrap().is_none());
}

struct NotifyEof {
    data: Cursor<Vec<u8>>,
    done: Option<std::sync::mpsc::Sender<()>>,
    reads: Arc<AtomicUsize>,
}
impl Read for NotifyEof {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        self.reads.fetch_add(1, Ordering::Relaxed);
        let read = self.data.read(buffer)?;
        if read == 0
            && let Some(done) = self.done.take()
        {
            let _ = done.send(());
        }
        Ok(read)
    }
}

#[test]
fn stdin_applies_add_remove_clear_and_stops_reading_at_eof() {
    let mut parent = sleeper();
    let mut removed = sleeper();
    let mut cleared = sleeper();
    let mut tracked = sleeper();
    let watchdog = Watchdog::new(parent.0.id()).unwrap();
    let commands = format!(
        "ADD {}\ninvalid\nRMV {}\nADD {}\nCLR\nADD {}\n",
        removed.0.id(),
        removed.0.id(),
        cleared.0.id(),
        tracked.0.id()
    );
    let (done, completed) = std::sync::mpsc::channel();
    let reads = Arc::new(AtomicUsize::new(0));
    watchdog
        .listen(BufReader::new(NotifyEof {
            data: Cursor::new(commands.into_bytes()),
            done: Some(done),
            reads: reads.clone(),
        }))
        .unwrap();
    completed
        .recv_timeout(std::time::Duration::from_secs(5))
        .unwrap();
    let eof_reads = reads.load(Ordering::Relaxed);
    assert_eq!(eof_reads, 2);
    std::thread::sleep(std::time::Duration::from_millis(30));
    assert_eq!(reads.load(Ordering::Relaxed), eof_reads);
    parent.0.kill().unwrap();
    assert_eq!(watchdog.wait_and_cleanup(|| {}).unwrap(), 1);
    assert!(!tracked.0.wait().unwrap().success());
    assert!(removed.0.try_wait().unwrap().is_none());
    assert!(cleared.0.try_wait().unwrap().is_none());
}

/// The same test executable supplies disposable fake parent/UI processes. Its
/// normal test path below asserts actual cleanup. Child roles never reach the
/// watchdog or any desktop API. A bounded sleep also prevents stranded fixtures
/// if the harness aborts before it obtains their cleanup handles.
#[test]
fn automatic_ui_cleanup_is_scoped_to_original_parent_and_install() {
    use std::{
        fs,
        os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle},
        path::Path,
    };
    use windows::Win32::{
        Foundation::{HANDLE, WAIT_OBJECT_0, WAIT_TIMEOUT},
        System::Threading::*,
    };
    const TEST: &str = "automatic_ui_cleanup_is_scoped_to_original_parent_and_install";
    const ROLE: &str = "LIVELY_WATCHDOG_TEST_CHILD_ROLE";
    let launch = |exe: &Path, role: &str| {
        let mut command = ProcessCommand::new(exe);
        command
            .args(["--exact", TEST])
            .env(ROLE, role)
            .creation_flags(0x0800_0000)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        command
    };
    if let Ok(role) = std::env::var(ROLE) {
        let _children = if role == "parent" {
            let good = launch(
                Path::new(&std::env::var_os("LIVELY_TEST_UI").unwrap()),
                "leaf",
            )
            .spawn()
            .unwrap();
            let other = launch(
                Path::new(&std::env::var_os("LIVELY_TEST_OTHER_UI").unwrap()),
                "leaf",
            )
            .spawn()
            .unwrap();
            fs::write(
                std::env::var_os("LIVELY_TEST_READY").unwrap(),
                format!("{} {}", good.id(), other.id()),
            )
            .unwrap();
            Some((good, other))
        } else {
            None
        };
        std::thread::sleep(std::time::Duration::from_secs(30));
        return;
    }

    struct FixtureProcess(OwnedHandle);
    impl FixtureProcess {
        fn new(pid: u32) -> Self {
            // SAFETY: pid came from this test's still-live fixture parent, which
            // retains Child handles. This test owns the newly opened handle.
            let handle = unsafe {
                OpenProcess(PROCESS_SYNCHRONIZE | PROCESS_TERMINATE, false, pid).unwrap()
            };
            // SAFETY: OpenProcess succeeded, transferring its new owned handle.
            Self(unsafe { OwnedHandle::from_raw_handle(handle.0) })
        }
        fn raw(&self) -> HANDLE {
            HANDLE(self.0.as_raw_handle())
        }
    }
    impl Drop for FixtureProcess {
        fn drop(&mut self) {
            // SAFETY: These are retained handles of this test's own fixture children.
            unsafe {
                let _ = TerminateProcess(self.raw(), 1);
                WaitForSingleObject(self.raw(), 5000);
            }
        }
    }
    let temp = tempfile::tempdir().unwrap();
    let other_install = temp.path().join("unrelated-install");
    fs::create_dir(&other_install).unwrap();
    let own_exe = std::env::current_exe().unwrap();
    let parent_exe = temp.path().join("Lively.exe");
    let ui_exe = temp.path().join("Lively.UI.exe");
    let other_ui_exe = other_install.join("Lively.UI.exe");
    for destination in [&parent_exe, &ui_exe, &other_ui_exe] {
        fs::copy(&own_exe, destination).unwrap();
    }
    let ready = temp.path().join("ready.txt");
    let mut command = launch(&parent_exe, "parent");
    command
        .env("LIVELY_TEST_UI", &ui_exe)
        .env("LIVELY_TEST_OTHER_UI", &other_ui_exe)
        .env("LIVELY_TEST_READY", &ready);
    let mut parent = ChildGuard(command.spawn().unwrap());
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
    // Bounded test setup only; the actual watchdog has no timed wakeups.
    let pids: Vec<u32> = loop {
        if let Ok(text) = fs::read_to_string(&ready)
            && let Ok(pids) = text
                .split_whitespace()
                .map(str::parse::<u32>)
                .collect::<Result<Vec<_>, _>>()
            && pids.len() == 2
        {
            break pids;
        }
        assert!(
            std::time::Instant::now() < deadline,
            "fixture parent never became ready"
        );
        std::thread::sleep(std::time::Duration::from_millis(10));
    };
    let ui = FixtureProcess::new(pids[0]);
    let unrelated = FixtureProcess::new(pids[1]);
    let watchdog = Watchdog::new(parent.0.id()).unwrap();
    parent.0.kill().unwrap();
    assert_eq!(watchdog.wait_and_cleanup(|| {}).unwrap(), 1);
    // SAFETY: Both fixture process handles remain owned through the calls.
    unsafe {
        assert_eq!(WaitForSingleObject(ui.raw(), 5000), WAIT_OBJECT_0);
        assert_eq!(WaitForSingleObject(unrelated.raw(), 0), WAIT_TIMEOUT);
    }
}
