//! `Services/RunnerService.cs`: the UI is an owned child with an explicit stdin bridge,
//! opened only on demand.
use crate::{child::Windowless, player_host::Job};
use lively_models::{DisplayMonitor, Rectangle};
use std::{
    io::Write,
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    time::{Duration, Instant},
};
use windows::Win32::{
    Foundation::{CloseHandle, HANDLE},
    System::Threading::*,
    UI::WindowsAndMessaging::*,
};
/// How long a UI asked to close may take before it is ended.
const CLOSE_LIMIT_MS: u32 = 3500;
const RESTART_LIMIT_MS: u32 = 500;
/// A UI younger than this may not have made its window yet.
const START_TIME: Duration = Duration::from_secs(1);

/// A remembered window that no display shows any more moves to the primary display.
pub fn on_screen(rectangle: Rectangle, displays: &[DisplayMonitor]) -> Rectangle {
    let overlaps = |area: Rectangle| {
        rectangle.x < area.x + area.width
            && area.x < rectangle.x + rectangle.width
            && rectangle.y < area.y + area.height
            && area.y < rectangle.y + rectangle.height
    };
    if displays.iter().any(|d| overlaps(d.working_area)) {
        return rectangle;
    }
    match displays.iter().find(|d| d.is_primary).or(displays.first()) {
        Some(primary) => Rectangle::new(
            primary.bounds.x + 50,
            primary.bounds.y + 50,
            rectangle.width,
            rectangle.height,
        ),
        None => rectangle,
    }
}

/// End the process if it is still there after `limit_ms`, without holding up the caller.
fn end_after(pid: u32, limit_ms: u32) -> anyhow::Result<std::thread::JoinHandle<()>> {
    // SAFETY: the caller still holds the child, so the pid cannot have been reused. The handle
    // is closed by the thread, which is its only user.
    let process = unsafe { OpenProcess(PROCESS_SYNCHRONIZE | PROCESS_TERMINATE, false, pid)? };
    let raw = process.0 as isize;
    Ok(std::thread::spawn(move || {
        let process = HANDLE(raw as *mut _);
        // SAFETY: the handle opened above, used and closed here only.
        unsafe {
            if WaitForSingleObject(process, limit_ms).0 != 0 {
                let _ = TerminateProcess(process, 1);
            }
            let _ = CloseHandle(process);
        }
    }))
}

fn download_line(percent: Option<u8>) -> String {
    match percent {
        Some(percent) => format!("LM DOWNLOAD {percent}"),
        None => "LM DOWNLOADEND".into(),
    }
}

/// Whether this process runs as administrator, which the UI may not survive.
pub fn elevated() -> bool {
    use windows::Win32::Security::{
        GetTokenInformation, TOKEN_ELEVATION, TOKEN_QUERY, TokenElevation,
    };
    let mut token = HANDLE::default();
    let mut elevation = TOKEN_ELEVATION::default();
    let mut length = 0;
    // SAFETY: the current process pseudo handle, a writable structure of the stated size,
    // and the token is closed below.
    unsafe {
        if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token).is_err() {
            return false;
        }
        let read = GetTokenInformation(
            token,
            TokenElevation,
            Some((&raw mut elevation).cast()),
            size_of::<TOKEN_ELEVATION>() as u32,
            &mut length,
        );
        let _ = CloseHandle(token);
        read.is_ok() && elevation.TokenIsElevated != 0
    }
}
/// PKG-07, `RunnerService`: the UI sits beside the core, except in an MSIX package, where the
/// core lives one folder below the package root and the UI is in the root.
pub fn ui_executable(core: &Path, packaged: bool) -> PathBuf {
    if packaged && let Some(root) = core.parent().and_then(Path::parent) {
        return root.join("Lively.UI.exe");
    }
    core.with_file_name("Lively.UI.exe")
}
pub struct Runner {
    child: Option<Child>,
    /// When `child` was started.
    started: Instant,
    /// `child` was asked to close, or ends for that reason.
    closing: bool,
    job: Option<Job>,
    pipe: String,
    /// Handed to the UI when the profile is not the identity's default one, which the UI
    /// finds on its own.
    data: Option<PathBuf>,
    rectangle: Option<Rectangle>,
    /// Kept by the host so a remembered position can be checked.
    pub displays: Vec<DisplayMonitor>,
    /// A private profile: a failure is only returned, no message box.
    pub quiet: bool,
    /// Per cent of the built-in wallpapers fetched, while that goes on.
    download: Option<u8>,
}
impl Runner {
    pub fn new(pipe: String, data: Option<PathBuf>) -> Self {
        Self {
            child: None,
            started: Instant::now(),
            closing: false,
            job: None,
            pipe,
            data,
            rectangle: None,
            displays: Vec::new(),
            quiet: false,
            download: None,
        }
    }
    /// Tell the UI, also one that is opened later.
    pub fn set_download(&mut self, percent: Option<u8>) {
        if self.download != percent {
            self.download = percent;
            let _ = self.send(&download_line(percent));
        }
    }
    pub fn pid(&self) -> Option<u32> {
        self.child.as_ref().map(Child::id)
    }
    pub fn alive(&mut self) -> anyhow::Result<bool> {
        self.reap()?;
        Ok(self.child.is_some())
    }
    fn reap(&mut self) -> anyhow::Result<()> {
        if let Some(child) = self.child.as_mut()
            && child.try_wait()?.is_some()
        {
            self.child = None;
            self.job = None;
        }
        Ok(())
    }
    /// The UI is a console-subsystem program with a window of its own, never a console.
    fn ui_command(&self, path: &Path, args: &[String]) -> Command {
        let mut command = Command::new(path);
        command.args(args).env("LIVELY_UI_TEST_PIPE", &self.pipe);
        match &self.data {
            Some(data) => command.env("LIVELY_DATA_DIR", data),
            // A stray value would make the default profile look isolated.
            None => command.env_remove("LIVELY_DATA_DIR"),
        };
        command.windowless();
        command
    }
    pub fn show(&mut self, args: &[String]) -> anyhow::Result<()> {
        if self.tell("WM SHOW")? {
            return Ok(());
        }
        let path = match std::env::var_os("LIVELY_UI") {
            Some(path) => PathBuf::from(path),
            None => ui_executable(
                &std::env::current_exe()?,
                lively_shell::native::system::packaged(),
            ),
        };
        let job = Job::new()?;
        let mut command = self.ui_command(&path, args);
        let spawned = command
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::inherit())
            .spawn();
        let mut child = match spawned {
            Ok(child) => child,
            Err(error) => {
                let error = anyhow::anyhow!("cannot start {}: {error}", path.display());
                tracing::error!(%error, "UI");
                if !self.quiet {
                    // Its own thread: a modal box must not take over the core's loop.
                    let text = format!("{error:#}");
                    std::thread::spawn(move || {
                        lively_shell::startup::startup_error(
                            &mut lively_shell::native::system::ErrorBox,
                            text.as_str(),
                        );
                    });
                }
                return Err(error);
            }
        };
        if let Err(error) = job.assign_std(&child) {
            let _ = child.kill();
            let _ = child.wait();
            return Err(error);
        }
        self.child = Some(child);
        self.started = Instant::now();
        self.closing = false;
        self.job = Some(job);
        if let Some(rectangle) = self.rectangle.map(|r| on_screen(r, &self.displays)) {
            self.send(&format!(
                "WM RECT {} {} {} {}",
                rectangle.x, rectangle.y, rectangle.width, rectangle.height
            ))?;
        }
        if self.download.is_some() {
            self.send(&download_line(self.download))?;
        }
        Ok(())
    }
    /// A tray request: tell the running UI, or start it with the matching arguments.
    pub fn request(&mut self, launch_args: &[&str], running_line: &str) -> anyhow::Result<()> {
        if self.tell(running_line)? {
            return Ok(());
        }
        let args: Vec<String> = launch_args.iter().map(|&a| a.to_owned()).collect();
        self.show(&args)
    }
    /// Whether the UI has a window on screen.
    pub fn visible(&self) -> bool {
        self.pid()
            .is_some_and(|pid| matches!(lively_common::platform::process_window(pid), Ok(Some(_))))
    }
    /// Give a running UI this line. False: none runs, so a new one can start. A window that was
    /// closed a moment ago leaves a process that finishes its work. It may still take the line,
    /// but no longer obeys it, so its end is waited for.
    fn tell(&mut self, line: &str) -> anyhow::Result<bool> {
        self.reap()?;
        let Some(pid) = self.pid() else {
            return Ok(false);
        };
        if !self.closing && self.send(line).is_ok() {
            let limit = Instant::now() + Duration::from_millis(CLOSE_LIMIT_MS.into());
            while self.alive()? {
                if self.visible() || self.started.elapsed() < START_TIME || Instant::now() > limit {
                    return Ok(true);
                }
                std::thread::sleep(Duration::from_millis(10));
            }
            return Ok(false);
        }
        let _ = end_after(pid, CLOSE_LIMIT_MS)?.join();
        self.stop();
        Ok(false)
    }
    pub fn send(&mut self, line: &str) -> anyhow::Result<()> {
        self.reap()?;
        if let Some(child) = self.child.as_mut() {
            let input = child
                .stdin
                .as_mut()
                .ok_or_else(|| anyhow::anyhow!("UI stdin unavailable"))?;
            writeln!(input, "{line}")?;
            input.flush()?;
        }
        Ok(())
    }
    pub fn save_rectangle(&mut self) -> anyhow::Result<()> {
        if let Some(pid) = self.pid()
            && let Some(window) = lively_common::platform::process_window(pid)?
        {
            self.rectangle = Some(lively_common::platform::window_rect(window)?);
        }
        Ok(())
    }
    /// Ask the window to close; a UI that has not left within the limit is ended.
    pub fn close(&mut self) -> anyhow::Result<()> {
        self.ask_to_close(CLOSE_LIMIT_MS).map(drop)
    }
    fn ask_to_close(
        &mut self,
        limit_ms: u32,
    ) -> anyhow::Result<Option<std::thread::JoinHandle<()>>> {
        self.reap()?;
        self.save_rectangle()?;
        let Some(pid) = self.pid() else {
            return Ok(None);
        };
        self.closing = true;
        if let Some(window) = lively_common::platform::process_window(pid)? {
            // SAFETY: this HWND belongs to the owned UI PID, discovered on the main thread.
            unsafe {
                PostMessageW(
                    Some(window),
                    WM_CLOSE,
                    Default::default(),
                    Default::default(),
                )?;
            }
        }
        end_after(pid, limit_ms).map(Some)
    }
    pub fn restart(&mut self, args: &[String]) -> anyhow::Result<()> {
        self.reap()?;
        if let Some(waiting) = self.ask_to_close(RESTART_LIMIT_MS)? {
            let _ = waiting.join();
        }
        self.stop();
        self.show(args)
    }
    fn stop(&mut self) {
        self.job.take();
        if let Some(mut child) = self.child.take() {
            let _ = child.kill();
            let _ = child.wait();
        }
    }
}
impl Drop for Runner {
    fn drop(&mut self) {
        // A UI with a window gets the chance to save before it is ended.
        if let Some(pid) = self.pid()
            && matches!(lively_common::platform::process_window(pid), Ok(Some(_)))
            && let Ok(Some(waiting)) = self.ask_to_close(CLOSE_LIMIT_MS)
        {
            let _ = waiting.join();
        }
        self.stop();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    // PKG-07: beside the core when unpackaged, in the package root when packaged.
    fn ui_path_follows_the_package_layout() {
        let core = Path::new(r"C:\app\core\Lively.exe");
        assert_eq!(
            ui_executable(core, false),
            Path::new(r"C:\app\core\Lively.UI.exe")
        );
        assert_eq!(
            ui_executable(core, true),
            Path::new(r"C:\app\Lively.UI.exe")
        );
        // Too shallow for a package root: fall back to the sibling.
        assert_eq!(
            ui_executable(Path::new("Lively.exe"), true),
            Path::new("Lively.UI.exe")
        );
    }

    #[test]
    // RUN-04: a remembered position outside every display moves to the primary one.
    fn lost_window_returns_to_the_primary_display() {
        let display = |x: i32, is_primary| DisplayMonitor {
            is_primary,
            bounds: Rectangle::new(x, 0, 1000, 800),
            working_area: Rectangle::new(x, 0, 1000, 760),
            ..Default::default()
        };
        let displays = [display(-1000, false), display(0, true)];
        let kept = Rectangle::new(-900, 100, 500, 400);
        assert_eq!(on_screen(kept, &displays), kept);
        let lost = Rectangle::new(2500, 100, 500, 400);
        assert_eq!(on_screen(lost, &displays), Rectangle::new(50, 50, 500, 400));
        assert_eq!(on_screen(lost, &[]), lost);
    }

    #[test]
    // A window opened right after the last one was closed: that process has closed its input and
    // is still saving. Its end is waited for, and nothing is reported as an error.
    fn a_ui_that_is_just_ending_makes_room_for_a_new_one() {
        let mut runner = Runner::new("pipe-name".into(), None);
        assert!(!runner.tell("WM SHOW").unwrap(), "none runs");
        let mut child = Command::new("cmd.exe")
            .args(["/d", "/c", "ping -n 2 127.0.0.1 >nul"])
            .stdin(Stdio::piped())
            .spawn()
            .unwrap();
        // The other end of the pipe closes before the process has gone.
        let (ours, theirs) = std::io::pipe().unwrap();
        drop(ours);
        child.stdin = Some(std::process::ChildStdin::from(
            std::os::windows::io::OwnedHandle::from(theirs),
        ));
        runner.child = Some(child);
        assert!(!runner.tell("WM SHOW").unwrap());
        assert!(runner.child.is_none());
    }

    #[test]
    // The UI starts without a console window and keeps its environment: the pipe, and the data
    // folder only when one was given.
    fn the_ui_starts_without_a_console_window_with_its_environment() {
        for data in [None, Some(PathBuf::from(r"C:\data"))] {
            let runner = Runner::new("pipe-name".into(), data.clone());
            let before = crate::child::tests::applied();
            let command = runner.ui_command(Path::new("ui.exe"), &["--page".into()]);
            assert_eq!(crate::child::tests::applied() - before, 1);
            let envs: std::collections::BTreeMap<_, _> = command
                .get_envs()
                .map(|(key, value)| (key.to_string_lossy().into_owned(), value))
                .collect();
            assert_eq!(
                envs["LIVELY_UI_TEST_PIPE"],
                Some(std::ffi::OsStr::new("pipe-name"))
            );
            assert_eq!(
                envs["LIVELY_DATA_DIR"],
                data.as_deref().map(std::ffi::OsStr::new)
            );
            assert_eq!(command.get_args().next().unwrap(), "--page");
        }
    }
}
