//! Children that need no console start without one. A console-subsystem child of this
//! windowless process would otherwise get a `conhost.exe` of its own.
use std::io;
use std::os::windows::{
    io::{IntoRawHandle, OwnedHandle},
    process::CommandExt,
};
use tokio::net::windows::named_pipe::NamedPipeServer;

pub(crate) const CREATE_NO_WINDOW: u32 = 0x0800_0000;

pub(crate) trait Windowless {
    /// Add `CREATE_NO_WINDOW`; pipes and the other flags stay as they are.
    fn windowless(&mut self) -> &mut Self;
}
impl Windowless for std::process::Command {
    fn windowless(&mut self) -> &mut Self {
        #[cfg(test)]
        tests::record();
        self.creation_flags(CREATE_NO_WINDOW)
    }
}
impl Windowless for tokio::process::Command {
    fn windowless(&mut self) -> &mut Self {
        #[cfg(test)]
        tests::record();
        self.creation_flags(CREATE_NO_WINDOW)
    }
}

/// This program's end of a child's standard input or output, without the thread that tokio keeps
/// for a `ChildStdin` or a `ChildStdout`.
pub(crate) type Pipe = NamedPipeServer;

/// `end` comes from `into_owned_handle`. The standard library makes the pipes of its children
/// ready for this: the parent's end does not wait. If that changes, this fails.
pub(crate) fn pipe(end: Option<io::Result<OwnedHandle>>) -> anyhow::Result<Pipe> {
    let end = end.ok_or_else(|| anyhow::anyhow!("a pipe to the child is missing"))??;
    // SAFETY: the handle has no other owner.
    Ok(unsafe { NamedPipeServer::from_raw_handle(end.into_raw_handle()) }?)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use std::cell::Cell;
    use windows::Win32::System::Console::{GetConsoleProcessList, GetConsoleWindow};
    use windows::Win32::UI::WindowsAndMessaging::IsWindowVisible;

    thread_local! {
        static APPLIED: Cell<u32> = const { Cell::new(0) };
    }
    pub(super) fn record() {
        APPLIED.with(|count| count.set(count.get() + 1));
    }
    /// How many commands this thread has made windowless; a test compares before and after the
    /// code that builds a real command.
    pub(crate) fn applied() -> u32 {
        APPLIED.with(Cell::get)
    }

    const PROBE: &str = "child::tests::console_probe_child";
    const PROBE_ENV: &str = "LIVELY_CONSOLE_PROBE";

    /// The child side of `windowless_children_get_no_console`: says whether its console is the
    /// parent's and whether it shows a window. It does nothing in an ordinary test run.
    #[test]
    fn console_probe_child() {
        let Some(parent) = std::env::var(PROBE_ENV)
            .ok()
            .and_then(|pid| pid.parse::<u32>().ok())
        else {
            return;
        };
        let mut list = [0u32; 64];
        // SAFETY: the buffer is writable for its stated length.
        let count = unsafe { GetConsoleProcessList(&mut list) } as usize;
        let shares = list[..count.min(list.len())].contains(&parent);
        // SAFETY: both calls are read-only queries.
        let window = unsafe {
            let window = GetConsoleWindow();
            !window.0.is_null() && IsWindowVisible(window).as_bool()
        };
        println!("PROBE shares={shares} window={window}");
    }

    fn probe(command: &mut std::process::Command) -> (bool, bool) {
        let output = command
            .args(["--exact", PROBE, "--nocapture", "--test-threads=1"])
            .env(PROBE_ENV, std::process::id().to_string())
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::null())
            .output()
            .unwrap();
        let text = String::from_utf8_lossy(&output.stdout);
        let line = text
            .lines()
            .find_map(|line| line.split_once("PROBE ").map(|(_, rest)| rest))
            .unwrap_or_else(|| panic!("no probe line in {text:?}"));
        (line.contains("shares=true"), line.contains("window=true"))
    }

    #[test]
    // A windowless child neither shares this process's console nor shows one; a plain child
    // inherits it, which is what the probe must see for the check to mean anything.
    fn windowless_children_get_no_console() {
        let exe = std::env::current_exe().unwrap();
        let mut plain = std::process::Command::new(&exe);
        let (inherits, _) = probe(&mut plain);
        let mut hidden = std::process::Command::new(&exe);
        assert_eq!(probe(hidden.windowless()), (false, false), "std command");
        let mut tokio_hidden = tokio::process::Command::new(&exe);
        tokio_hidden.windowless();
        assert_eq!(
            probe(tokio_hidden.as_std_mut()),
            (false, false),
            "tokio command"
        );
        // SAFETY: a read-only query of this process's console.
        let has_console = unsafe { !GetConsoleWindow().0.is_null() };
        if has_console {
            assert!(inherits, "the probe does not see an inherited console");
        }
    }
}
