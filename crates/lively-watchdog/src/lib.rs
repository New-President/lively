//! Orphan cleanup using retained process handles, never a later lookup of a PID.
use std::{
    collections::HashMap,
    io::{self, BufRead, Write},
    os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle},
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};
use windows::{
    Win32::{
        Foundation::{FILETIME, HANDLE, WAIT_OBJECT_0},
        System::{Diagnostics::ToolHelp::*, Threading::*},
        UI::WindowsAndMessaging::*,
    },
    core::PWSTR,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Command {
    Add(u32),
    Remove(u32),
    Clear,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LaunchOptions {
    pub parent_pid: u32,
    pub refresh_desktop: bool,
}

/// Isolated runs disable only the desktop refresh; orphan cleanup still runs.
pub fn parse_launch_args<S: AsRef<str>>(args: &[S]) -> Option<LaunchOptions> {
    let refresh_desktop = match args {
        [_] => true,
        [_, flag] if flag.as_ref() == "--no-desktop" => false,
        _ => return None,
    };
    let parent_pid = args[0]
        .as_ref()
        .parse::<u32>()
        .ok()
        .filter(|pid| *pid > 0)?;
    Some(LaunchOptions {
        parent_pid,
        refresh_desktop,
    })
}

/// Invalid lines are ignored independently; one bad command cannot stop reading.
pub fn parse(line: &str) -> Option<Command> {
    let mut words = line.split_whitespace();
    let verb = words.next()?;
    let command = if verb.eq_ignore_ascii_case("CLR") {
        Command::Clear
    } else {
        let pid = words.next()?.parse::<u32>().ok().filter(|pid| *pid > 0)?;
        if verb.eq_ignore_ascii_case("ADD") {
            Command::Add(pid)
        } else if verb.eq_ignore_ascii_case("RMV") {
            Command::Remove(pid)
        } else {
            return None;
        }
    };
    words.next().is_none().then_some(command)
}

struct Process {
    handle: OwnedHandle,
}

impl Process {
    fn open(pid: u32, terminate: bool) -> windows::core::Result<Self> {
        let mut access = PROCESS_SYNCHRONIZE | PROCESS_QUERY_LIMITED_INFORMATION;
        if terminate {
            access |= PROCESS_TERMINATE;
        }
        // SAFETY: OpenProcess returns a new owned handle. OwnedHandle closes it once.
        let handle = unsafe { OpenProcess(access, false, pid)? };
        // SAFETY: The successful OpenProcess call transfers ownership to this wrapper.
        let handle = unsafe { OwnedHandle::from_raw_handle(handle.0) };
        Ok(Self { handle })
    }

    fn raw(&self) -> HANDLE {
        HANDLE(self.handle.as_raw_handle())
    }

    fn path(&self) -> windows::core::Result<PathBuf> {
        let mut buffer = vec![0u16; 32768];
        let mut len = buffer.len() as u32;
        // SAFETY: The handle is retained and buffer holds len writable UTF-16 units.
        unsafe {
            QueryFullProcessImageNameW(
                self.raw(),
                PROCESS_NAME_WIN32,
                PWSTR(buffer.as_mut_ptr()),
                &mut len,
            )?;
        }
        Ok(PathBuf::from(String::from_utf16_lossy(
            &buffer[..len as usize],
        )))
    }

    fn wait(&self) -> io::Result<()> {
        // SAFETY: The retained process handle has SYNCHRONIZE access.
        if unsafe { WaitForSingleObject(self.raw(), INFINITE) } == WAIT_OBJECT_0 {
            Ok(())
        } else {
            Err(io::Error::last_os_error())
        }
    }

    /// Wait until the process has ended or the deadline has passed.
    fn wait_until(&self, deadline: Instant) {
        let millis = deadline
            .saturating_duration_since(Instant::now())
            .as_millis()
            .min(u128::from(u32::MAX - 1)) as u32;
        // SAFETY: The retained process handle has SYNCHRONIZE access.
        unsafe { WaitForSingleObject(self.raw(), millis) };
    }

    fn terminate(&self) -> windows::core::Result<()> {
        // SAFETY: This handle refers to the original tracked process and has TERMINATE access.
        unsafe { TerminateProcess(self.raw(), 1) }
    }

    fn created(&self) -> windows::core::Result<u64> {
        let (mut created, mut exited, mut kernel, mut user) = (
            FILETIME::default(),
            FILETIME::default(),
            FILETIME::default(),
            FILETIME::default(),
        );
        // SAFETY: All four outputs are writable and the retained handle has query access.
        unsafe {
            GetProcessTimes(
                self.raw(),
                &mut created,
                &mut exited,
                &mut kernel,
                &mut user,
            )?;
        }
        Ok(filetime(created))
    }
}

fn filetime(value: FILETIME) -> u64 {
    (u64::from(value.dwHighDateTime) << 32) | u64::from(value.dwLowDateTime)
}

#[derive(Default)]
struct State {
    children: HashMap<u32, Process>,
    ended: bool,
}

/// Open the parent before starting any reader. Holding that handle also prevents
/// the parent's PID being recycled before the UI child snapshot is inspected.
pub struct Watchdog {
    parent: Process,
    parent_pid: u32,
    install: PathBuf,
    state: Arc<Mutex<State>>,
}

impl Watchdog {
    pub fn new(parent_pid: u32) -> windows::core::Result<Self> {
        let parent = Process::open(parent_pid, false)?;
        let install = parent.path()?.parent().unwrap_or(Path::new("")).to_owned();
        Ok(Self {
            parent,
            parent_pid,
            install,
            state: Arc::default(),
        })
    }

    pub fn apply(&self, command: Command) {
        let _ = self.apply_checked(command);
    }

    /// Apply a command and report whether the original process was actually opened.
    pub fn apply_checked(&self, command: Command) -> io::Result<()> {
        apply(&self.state, self.parent_pid, command)
    }

    /// The only background work is a blocked line reader; EOF exits that reader.
    /// No need to join it when the parent dies while stdin is still open.
    pub fn listen<R: BufRead + Send + 'static>(&self, reader: R) -> io::Result<()> {
        self.listen_inner(reader, None::<io::Sink>)
    }

    /// Opt-in receipt protocol: READY, then OK plus each applied command, or ERR.
    /// The writer is flushed after every line. Legacy stdin-only callers use `listen`.
    pub fn listen_with_ack<R, W>(&self, reader: R, writer: W) -> io::Result<()>
    where
        R: BufRead + Send + 'static,
        W: Write + Send + 'static,
    {
        self.listen_inner(reader, Some(writer))
    }

    fn listen_inner<R, W>(&self, reader: R, mut writer: Option<W>) -> io::Result<()>
    where
        R: BufRead + Send + 'static,
        W: Write + Send + 'static,
    {
        let state = self.state.clone();
        let parent_pid = self.parent_pid;
        std::thread::Builder::new()
            .name("watchdog-stdin".into())
            .spawn(move || {
                if let Some(output) = writer.as_mut()
                    && writeln!(output, "READY")
                        .and_then(|()| output.flush())
                        .is_err()
                {
                    return;
                }
                for line in reader.lines() {
                    let Ok(line) = line else { break };
                    let command = parse(&line);
                    let result = command.map_or_else(
                        || {
                            Err(io::Error::new(
                                io::ErrorKind::InvalidInput,
                                "invalid command",
                            ))
                        },
                        |command| apply(&state, parent_pid, command),
                    );
                    if let Some(output) = writer.as_mut() {
                        let response = match (command, result) {
                            (Some(Command::Add(pid)), Ok(())) => format!("OK ADD {pid}"),
                            (Some(Command::Remove(pid)), Ok(())) => format!("OK RMV {pid}"),
                            (Some(Command::Clear), Ok(())) => "OK CLR".to_owned(),
                            (_, Err(error)) => {
                                format!("ERR {}", error.to_string().replace(['\r', '\n'], " "))
                            }
                            (None, Ok(())) => unreachable!("invalid commands always fail"),
                        };
                        if writeln!(output, "{response}")
                            .and_then(|()| output.flush())
                            .is_err()
                        {
                            break;
                        }
                    }
                }
            })?;
        Ok(())
    }

    /// Production passes `refresh_desktop`; tests pass a harmless callback.
    pub fn wait_and_cleanup(self, refresh: impl FnOnce()) -> io::Result<usize> {
        self.parent.wait()?;
        let mut state = self.state.lock().unwrap_or_else(|e| e.into_inner());
        state.ended = true;
        // Terminate everything first so one slow process cannot delay the rest.
        let mut ended = Vec::new();
        for (_, process) in state.children.drain() {
            if process.terminate().is_ok() {
                ended.push(process);
            }
        }
        // Upstream killed all processes named Lively.UI.WinUI, including other
        // installations. Limit the fallback to this parent's UI children.
        match ui_children(self.parent_pid, &self.install) {
            Ok(children) => {
                for process in children {
                    if process.terminate().is_ok() {
                        ended.push(process);
                    }
                }
            }
            Err(error) => eprintln!("Watchdog could not enumerate UI children: {error}"),
        }
        drop(state);
        // TerminateProcess is asynchronous: wait on the retained handles, so the
        // refresh cannot repaint while a wallpaper window is still alive.
        let cleaned = ended.len();
        wait_all(&ended, Instant::now() + END_TIMEOUT);
        refresh();
        Ok(cleaned)
    }
}

/// One deadline shared by all processes, so the total wait stays bounded.
const END_TIMEOUT: Duration = Duration::from_secs(2);

fn wait_all(processes: &[Process], deadline: Instant) {
    for process in processes {
        process.wait_until(deadline);
    }
}

fn apply(state: &Mutex<State>, parent_pid: u32, command: Command) -> io::Result<()> {
    let mut state = state.lock().unwrap_or_else(|e| e.into_inner());
    if state.ended {
        return Err(io::Error::new(
            io::ErrorKind::BrokenPipe,
            "parent cleanup has started",
        ));
    }
    match command {
        Command::Add(pid) if pid != parent_pid && pid != std::process::id() => {
            // Entry keeps the original handle when duplicate ADDs arrive.
            if let std::collections::hash_map::Entry::Vacant(entry) = state.children.entry(pid) {
                let process = Process::open(pid, true)
                    .map_err(|error| io::Error::other(error.to_string()))?;
                entry.insert(process);
            }
        }
        Command::Remove(pid) => {
            state.children.remove(&pid);
        }
        Command::Clear => state.children.clear(),
        Command::Add(_) => {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "cannot track parent or watchdog",
            ));
        }
    }
    Ok(())
}

fn expected_ui(path: &Path, install: &Path) -> bool {
    [
        install.join("Lively.UI.exe"),
        install.join("Lively.UI.WinUI.exe"),
        install.join("plugins/UI/Lively.UI.WinUI.exe"),
        install.join("plugins/UI/Lively.UI.exe"),
    ]
    .iter()
    .any(|expected| {
        expected.components().count() == path.components().count()
            && expected
                .components()
                .zip(path.components())
                .all(|(a, b)| a.as_os_str().eq_ignore_ascii_case(b.as_os_str()))
    })
}

fn ui_children(parent_pid: u32, install: &Path) -> windows::core::Result<Vec<Process>> {
    // SAFETY: This reads the current system time and allocates no resources.
    let cutoff =
        filetime(unsafe { windows::Win32::System::SystemInformation::GetSystemTimeAsFileTime() });
    // SAFETY: A successful snapshot returns a new handle owned below.
    let snapshot = unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0)? };
    // SAFETY: snapshot is a valid owned kernel handle.
    let snapshot = unsafe { OwnedHandle::from_raw_handle(snapshot.0) };
    let mut entry = PROCESSENTRY32W {
        dwSize: size_of::<PROCESSENTRY32W>() as u32,
        ..Default::default()
    };
    let mut found = Vec::new();
    // SAFETY: entry has the required size and the snapshot stays open for enumeration.
    let mut result = unsafe { Process32FirstW(HANDLE(snapshot.as_raw_handle()), &mut entry) };
    while result.is_ok() {
        if entry.th32ParentProcessID == parent_pid
            && let Ok(process) = Process::open(entry.th32ProcessID, true)
            // If this snapshot PID was recycled before OpenProcess, its new
            // creation time is later than the snapshot cutoff; leave it alone.
            && process.created().is_ok_and(|created| created <= cutoff)
            && let Ok(path) = process.path()
            && expected_ui(&path, install)
        {
            found.push(process);
        }
        // SAFETY: Same valid snapshot and writable entry as Process32FirstW.
        result = unsafe { Process32NextW(HANDLE(snapshot.as_raw_handle()), &mut entry) };
    }
    Ok(found)
}

/// Restore the saved desktop image after orphan windows have been removed.
pub fn refresh_desktop() {
    // SAFETY: A null wallpaper string requests reloading the saved desktop image,
    // matching upstream. This is called only by the production executable.
    unsafe {
        let _ = SystemParametersInfoW(SPI_SETDESKWALLPAPER, 0, None, SPIF_UPDATEINIFILE);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn waiting_for_processes_that_stay_alive_shares_one_deadline() {
        use std::os::windows::process::CommandExt;
        use std::process::{Command, Stdio};
        let mut children: Vec<_> = (0..3)
            .map(|_| {
                Command::new("powershell.exe")
                    .args([
                        "-NoProfile",
                        "-NonInteractive",
                        "-Command",
                        "Start-Sleep -Seconds 60",
                    ])
                    .creation_flags(0x0800_0000)
                    .stdin(Stdio::null())
                    .stdout(Stdio::null())
                    .stderr(Stdio::null())
                    .spawn()
                    .unwrap()
            })
            .collect();
        let processes: Vec<_> = children
            .iter()
            .map(|child| Process::open(child.id(), false).unwrap())
            .collect();
        let started = Instant::now();
        wait_all(&processes, started + Duration::from_millis(300));
        let elapsed = started.elapsed();
        for child in &mut children {
            assert!(child.try_wait().unwrap().is_none());
            child.kill().unwrap();
            child.wait().unwrap();
        }
        // Three separate 300 ms waits would take 900 ms.
        assert!(elapsed >= Duration::from_millis(250), "{elapsed:?}");
        assert!(elapsed < Duration::from_millis(800), "{elapsed:?}");
    }
    #[test]
    fn launch_args_preserve_legacy_form_and_allow_no_desktop() {
        assert_eq!(
            parse_launch_args(&["123"]),
            Some(LaunchOptions {
                parent_pid: 123,
                refresh_desktop: true
            })
        );
        assert_eq!(
            parse_launch_args(&["123", "--no-desktop"]),
            Some(LaunchOptions {
                parent_pid: 123,
                refresh_desktop: false
            })
        );
        for args in [
            &[][..],
            &["0"],
            &["bad"],
            &["-1"],
            &["123", "--other"],
            &["--no-desktop", "123"],
            &["123", "--no-desktop", "extra"],
        ] {
            assert_eq!(parse_launch_args(args), None, "{args:?}");
        }
    }
    #[test]
    fn ui_filter_requires_this_installation_and_known_binary() {
        let root = Path::new(r"C:\lively-test");
        for path in [
            r"C:\lively-test\Lively.UI.exe",
            r"c:\LIVELY-test\Lively.UI.WinUI.exe",
            r"C:\lively-test\plugins\UI\Lively.UI.WinUI.exe",
        ] {
            assert!(expected_ui(Path::new(path), root), "{path}");
        }
        for path in [
            r"C:\installed-lively\Lively.UI.exe",
            r"C:\lively-test-other\Lively.UI.exe",
            r"C:\lively-test\other.exe",
            r"C:\lively-test\plugins\other\Lively.UI.exe",
        ] {
            assert!(!expected_ui(Path::new(path), root), "{path}");
        }
    }
}
