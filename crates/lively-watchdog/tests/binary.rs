//! The real `lively-watchdog.exe`, started the way the core starts it. Every
//! run passes `--no-desktop`: the desktop refresh (WDOG-06) is the one step
//! that would touch the user's wallpaper, so it is covered by a callback test
//! and one manual step, never here.
use std::{
    io::{BufRead, BufReader, Write},
    os::windows::process::CommandExt,
    process::{Child, Command, Stdio},
    time::{Duration, Instant},
};

struct Guard(Child);
impl Drop for Guard {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn sleeper() -> Guard {
    Guard(
        Command::new("powershell.exe")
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

fn watchdog(parent: u32) -> Guard {
    Guard(
        Command::new(env!("CARGO_BIN_EXE_lively-watchdog"))
            .arg(parent.to_string())
            .arg("--no-desktop")
            .env("LIVELY_WATCHDOG_ACK", "1")
            .creation_flags(0x0800_0000)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .unwrap(),
    )
}

fn wait_for_exit(child: &mut Child, what: &str) -> std::process::ExitStatus {
    let deadline = Instant::now() + Duration::from_secs(20);
    loop {
        if let Some(status) = child.try_wait().unwrap() {
            return status;
        }
        assert!(Instant::now() < deadline, "{what} is still running");
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// WDOG-02 and WDOG-04 through the executable: a process added on standard
/// input ends with the parent, one that was removed does not, and the
/// watchdog itself ends afterwards.
#[test]
fn added_processes_end_with_the_parent_and_removed_ones_survive() {
    let mut parent = sleeper();
    let mut kept = sleeper();
    let mut removed = sleeper();
    let mut dog = watchdog(parent.0.id());
    let mut input = dog.0.stdin.take().unwrap();
    let mut output = BufReader::new(dog.0.stdout.take().unwrap());
    let mut line = String::new();
    let mut next = |expect: &str| {
        line.clear();
        output.read_line(&mut line).unwrap();
        assert_eq!(line.trim_end(), expect);
    };
    next("READY");
    for text in [
        format!("ADD {}", kept.0.id()),
        format!("add {}", removed.0.id()),
        format!("RMV {}", removed.0.id()),
    ] {
        writeln!(input, "{text}").unwrap();
        input.flush().unwrap();
        let verb = text.split(' ').next().unwrap().to_ascii_uppercase();
        let pid = text.split(' ').nth(1).unwrap();
        next(&format!("OK {verb} {pid}"));
    }
    parent.0.kill().unwrap();
    wait_for_exit(&mut kept.0, "the added process");
    wait_for_exit(&mut dog.0, "the watchdog");
    assert!(removed.0.try_wait().unwrap().is_none());
}

/// The parent id is the only argument the core passes; an id that is not a
/// running process makes the watchdog end at once instead of waiting forever.
#[test]
fn an_unusable_parent_ends_the_watchdog_at_once() {
    let mut dog = Guard(
        Command::new(env!("CARGO_BIN_EXE_lively-watchdog"))
            .arg("4294967295")
            .arg("--no-desktop")
            .creation_flags(0x0800_0000)
            .stdin(Stdio::piped())
            .spawn()
            .unwrap(),
    );
    assert!(wait_for_exit(&mut dog.0, "the watchdog").success());
}
