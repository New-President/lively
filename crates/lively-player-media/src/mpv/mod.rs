//! Controller for `mpv.exe`, the port of `VideoMpvPlayer.cs` for `lively-core`.
//!
//! The API is synchronous and `MpvPlayer` can be shared between threads.
//!
//! ```no_run
//! use lively_player_media::mpv::{MpvOptions, MpvPlayer};
//! use lively_models::WallpaperType;
//! let options = MpvOptions::new(r"C:\app\plugins\mpv\mpv.exe", r"C:\v.mp4", WallpaperType::video);
//! let player = MpvPlayer::start(options, |_event| {})?;
//! let hwnd = player.hwnd(); // attach to the desktop
//! player.set_volume(50)?;
//! player.pause()?;
//! player.close(std::time::Duration::from_secs(4));
//! # Ok::<(), lively_player_media::mpv::MpvError>(())
//! ```

mod args;
mod commands;
mod pipe;
mod window_wait;

pub use args::{
    MpvOptions, build_args, config_dir_candidates, resolve_config_dir, stream_quality_arg,
};
pub use commands::{
    Command, PlaybackPosType, Translation, line, message as translate_message, mute, pause,
    properties as property_commands, scaler, screenshot_to_file, seek, set_property, slider_value,
    volume,
};
pub use pipe::IpcClient;

use lively_models::{IpcMessage, LivelyProperties, WallpaperScaler, WallpaperType};
use serde_json::Value;
use std::io::{self, BufRead, BufReader};
use std::os::windows::io::{AsHandle, AsRawHandle, OwnedHandle};
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::atomic::{AtomicIsize, Ordering};
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant};
use windows::Win32::Foundation::{HANDLE, HWND, WAIT_OBJECT_0};
use windows::Win32::System::Threading::{
    GetExitCodeProcess, INFINITE, TerminateProcess, WaitForSingleObject,
};

/// Upstream's screenshot time limit.
const SCREENSHOT_TIMEOUT: Duration = Duration::from_secs(5);
const REPLY_TIMEOUT: Duration = Duration::from_secs(5);

/// Why mpv could not be started or controlled.
#[derive(Debug, thiserror::Error)]
pub enum MpvError {
    /// There is no executable at the path ("plugin not found").
    #[error("mpv not found: {0}")]
    PluginNotFound(PathBuf),
    /// Exit code 1.
    #[error("Error initializing mpv. This is also returned if unknown options are passed to mpv.")]
    Plugin,
    /// Exit codes 2 and 3.
    #[error("The file passed to mpv couldn't be played.")]
    File,
    /// mpv is gone, with its exit code if known.
    #[error("mpv exited (code {0:?})")]
    Exited(Option<i32>),
    /// No window appeared in time.
    #[error("mpv showed no window")]
    NoWindow,
    /// No reply in time.
    #[error("mpv did not answer in time")]
    Timeout,
    /// mpv refused a command.
    #[error("mpv command failed: {0}")]
    Command(String),
    /// A command was given before [`MpvPlayer::wait_ready`] succeeded.
    #[error("mpv is not ready")]
    NotReady,
    /// A setting that mpv has no value for.
    #[error("{0}")]
    InvalidOption(String),
    /// Process or pipe input/output.
    #[error("mpv I/O: {0}")]
    Io(#[from] io::Error),
    /// The properties file or the GIF frame could not be handled.
    #[error("mpv: {0}")]
    Data(String),
}

impl MpvError {
    /// Upstream's reading of mpv's exit code during start.
    pub fn from_exit_code(code: Option<i32>) -> Self {
        match code {
            Some(1) => Self::Plugin,
            Some(2 | 3) => Self::File,
            other => Self::Exited(other),
        }
    }
}

/// Something mpv did on its own. Called from the controller's threads.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MpvEvent {
    /// A line of mpv's output, for the log.
    Output(String),
    /// The process ended.
    Exited(Option<i32>),
}

struct Process(OwnedHandle);

impl Process {
    fn handle(&self) -> HANDLE {
        HANDLE(self.0.as_raw_handle())
    }

    fn wait_ms(&self, milliseconds: u32) -> bool {
        // SAFETY: A live process handle owned by this value.
        unsafe { WaitForSingleObject(self.handle(), milliseconds) == WAIT_OBJECT_0 }
    }

    fn exit_code(&self) -> Option<i32> {
        if !self.wait_ms(0) {
            return None;
        }
        let mut code = 0;
        // SAFETY: Writable output for an owned handle.
        unsafe { GetExitCodeProcess(self.handle(), &mut code) }.ok()?;
        Some(code as i32)
    }

    fn kill(&self) {
        // SAFETY: Ends the process this value started; fails if already gone.
        unsafe {
            let _ = TerminateProcess(self.handle(), 1);
        }
    }
}

/// One running mpv. Dropping it ends the process.
pub struct MpvPlayer {
    process: Arc<Process>,
    pid: u32,
    pipe_name: String,
    ipc: OnceLock<IpcClient>,
    hwnd: AtomicIsize,
    options: MpvOptions,
}

/// A pipe name no other player uses.
fn pipe_name() -> Result<String, MpvError> {
    // SAFETY: CoCreateGuid needs no initialized apartment or borrowed pointers.
    let id = unsafe { windows::Win32::System::Com::CoCreateGuid() }.map_err(io::Error::from)?;
    Ok(format!("mpvsocket{id:?}"))
}

impl MpvPlayer {
    /// [`spawn`](Self::spawn) then [`wait_ready`](Self::wait_ready).
    pub fn start(
        options: MpvOptions,
        on_event: impl Fn(MpvEvent) + Send + Sync + 'static,
    ) -> Result<Self, MpvError> {
        let player = Self::spawn(options, on_event)?;
        player.wait_ready()?;
        Ok(player)
    }

    /// Start the process and return at once. To cancel a start, call
    /// [`terminate`](Self::terminate) from another thread.
    pub fn spawn(
        options: MpvOptions,
        on_event: impl Fn(MpvEvent) + Send + Sync + 'static,
    ) -> Result<Self, MpvError> {
        let pipe_name = pipe_name()?;
        let arguments = build_args(&options, &pipe_name)?;
        if !options.executable.is_file() {
            return Err(MpvError::PluginNotFound(options.executable.clone()));
        }
        let mut command = std::process::Command::new(&options.executable);
        command
            .args(&arguments)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null());
        if let Some(directory) = options.executable.parent() {
            command.current_dir(directory);
        }
        let mut child = command.spawn()?;
        let process = Arc::new(Process(child.as_handle().try_clone_to_owned()?));
        let on_event = Arc::new(on_event);
        if let Some(output) = child.stdout.take() {
            let on_event = Arc::clone(&on_event);
            std::thread::spawn(move || {
                let mut output = BufReader::new(output);
                let mut line = Vec::new();
                while matches!(output.read_until(b'\n', &mut line), Ok(n) if n > 0) {
                    let text = String::from_utf8_lossy(&line);
                    let text = text.trim_end();
                    if !text.is_empty() {
                        on_event(MpvEvent::Output(text.to_owned()));
                    }
                    line.clear();
                }
            });
        }
        let pid = child.id();
        {
            let process = Arc::clone(&process);
            std::thread::spawn(move || {
                process.wait_ms(INFINITE);
                on_event(MpvEvent::Exited(process.exit_code()));
            });
        }
        Ok(Self {
            process,
            pid,
            pipe_name,
            ipc: OnceLock::new(),
            hwnd: AtomicIsize::new(0),
            options,
        })
    }

    /// Wait for the window, make it borderless and hidden from the taskbar,
    /// connect the pipe and apply the saved properties. On failure the process
    /// is ended.
    pub fn wait_ready(&self) -> Result<(), MpvError> {
        let result = self.prepare();
        if result.is_err() {
            if let Some(code) = self.process.exit_code() {
                return Err(MpvError::from_exit_code(Some(code)));
            }
            self.terminate();
        }
        result
    }

    fn prepare(&self) -> Result<(), MpvError> {
        let deadline = Instant::now() + self.options.window_timeout;
        let window = window_wait::wait_for_window(
            self.pid,
            self.process.0.as_handle(),
            self.options.window_timeout,
        )
        .ok_or(MpvError::NoWindow)?;
        self.hwnd.store(window, Ordering::Release);
        let hwnd = HWND(window as _);
        use lively_common::platform::native_window::{borderless_style, remove_from_taskbar};
        // A window that resists restyling is still usable.
        if !self.options.windowed
            && let Err(error) = borderless_style(hwnd)
        {
            tracing::warn!("mpv: could not remove window border: {error}");
        }
        if let Err(error) = remove_from_taskbar(hwnd) {
            tracing::warn!("mpv: could not remove window from taskbar: {error}");
        }

        // mpv makes the pipe during start-up; if the window beat it, wait on the
        // process a moment and try again.
        let ipc = loop {
            match IpcClient::connect(&self.pipe_name) {
                Ok(ipc) => break ipc,
                Err(error) => {
                    if self.process.wait_ms(5) || Instant::now() >= deadline {
                        return Err(error.into());
                    }
                }
            }
        };
        // No events are read, so none need to be produced.
        ipc.send(&["disable_event".into(), "all".into()])?;
        let ipc = self.ipc.get_or_init(|| ipc);
        if let Err(error) = self.apply_property_file() {
            tracing::error!("mpv: {error}");
        }
        // A reply shows that mpv has taken everything before it.
        ipc.request(&["get_property".into(), "pid".into()], REPLY_TIMEOUT)?;
        Ok(())
    }

    fn ipc(&self) -> Result<&IpcClient, MpvError> {
        match self.process.exit_code() {
            Some(code) => Err(MpvError::Exited(Some(code))),
            None => self.ipc.get().ok_or(MpvError::NotReady),
        }
    }

    fn send(&self, command: Command) -> Result<(), MpvError> {
        self.ipc()?.send(&command)
    }

    /// Apply the saved values of the properties file again.
    pub fn apply_property_file(&self) -> Result<(), MpvError> {
        let Some(path) = self.options.property_file.as_deref() else {
            return Ok(());
        };
        if !path.is_file() {
            return Ok(());
        }
        let data = |e: lively_common::Error| MpvError::Data(format!("{}: {e}", path.display()));
        let controls: LivelyProperties = lively_common::JsonStorage::load(path).map_err(data)?;
        let root = Path::new(&self.options.media)
            .parent()
            .unwrap_or(Path::new(""));
        let commands = property_commands(&controls, root).map_err(data)?;
        self.ipc()?.send_all(&commands)
    }

    /// Stop playback and decoding until [`play`](Self::play).
    pub fn pause(&self) -> Result<(), MpvError> {
        self.send(commands::pause(true))
    }

    /// Resume.
    pub fn play(&self) -> Result<(), MpvError> {
        self.send(commands::pause(false))
    }

    /// Resume where another copy is that went on for `behind` meanwhile.
    pub fn resume(&self, behind: Duration) -> Result<(), MpvError> {
        if !behind.is_zero() && self.options.wallpaper_type != WallpaperType::picture {
            let number = |name| self.property(name).ok()?.as_f64();
            let target = number("time-pos")
                .zip(number("duration"))
                .zip(number("speed"))
                .and_then(|((position, length), speed)| {
                    crate::ipc::later(position, behind.as_secs_f64(), speed, length)
                });
            // A stream has no place to go to.
            if let Some(target) = target {
                self.send(commands::seek_time(target))?;
            }
        }
        self.play()
    }

    /// Volume, 0 to 100.
    pub fn set_volume(&self, volume: i32) -> Result<(), MpvError> {
        self.send(commands::volume(volume))
    }

    /// Mute without touching the volume.
    pub fn set_mute(&self, mute: bool) -> Result<(), MpvError> {
        self.send(commands::mute(mute))
    }

    /// Seek by percentage. Pictures ignore it.
    pub fn seek(&self, position: f32, kind: PlaybackPosType) -> Result<(), MpvError> {
        if self.options.wallpaper_type == WallpaperType::picture {
            return Ok(());
        }
        self.send(commands::seek(position, kind))
    }

    /// Change how the picture fits the window.
    pub fn set_scaler(&self, scaler: WallpaperScaler) -> Result<(), MpvError> {
        self.ipc()?.send_all(&commands::scaler(scaler))
    }

    /// Apply a property change from the UI.
    pub fn send_message(&self, message: &IpcMessage) -> Result<(), MpvError> {
        match commands::message(message) {
            Translation::Commands(commands) => self.ipc()?.send_all(&commands),
            Translation::Restore => self.apply_property_file(),
        }
    }

    /// Read an mpv property.
    pub fn property(&self, name: &str) -> Result<Value, MpvError> {
        self.ipc()?
            .request(&["get_property".into(), name.into()], REPLY_TIMEOUT)
    }

    /// Save the current picture as a JPEG; `.jpg` is added to a path without it.
    /// For a GIF wallpaper this is the file's first frame, enlarged to at least
    /// 1920 pixels wide. Returns the path written.
    pub fn screenshot(&self, path: &Path) -> Result<PathBuf, MpvError> {
        let mut path = std::path::absolute(path)?;
        if !path
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("jpg"))
        {
            path.as_mut_os_string().push(".jpg");
        }
        if self.options.wallpaper_type == WallpaperType::gif {
            gif_screenshot(Path::new(&self.options.media), &path)?;
        } else {
            self.ipc()?
                .request(&commands::screenshot_to_file(&path), SCREENSHOT_TIMEOUT)?;
        }
        Ok(path)
    }

    /// Ask mpv to quit, and end it if it has not after `timeout`. Returns the
    /// exit code.
    pub fn close(&self, timeout: Duration) -> Option<i32> {
        let asked = self.send(vec!["quit".into()]).is_ok();
        if !asked || self.wait_exit(timeout).is_none() {
            self.terminate();
        }
        self.wait_exit(Duration::from_secs(5))
    }

    /// End the process now.
    pub fn terminate(&self) {
        if self.process.exit_code().is_none() {
            self.process.kill();
        }
    }

    /// Wait for the process to end and return its exit code; `None` on timeout.
    pub fn wait_exit(&self, timeout: Duration) -> Option<i32> {
        let milliseconds = timeout.as_millis().min(u128::from(INFINITE - 1)) as u32;
        self.process.wait_ms(milliseconds);
        self.process.exit_code()
    }

    /// The exit code, once the process has ended.
    pub fn exit_code(&self) -> Option<i32> {
        self.process.exit_code()
    }

    /// Process id.
    pub fn pid(&self) -> u32 {
        self.pid
    }

    /// The window to place on the desktop, as an `HWND` value; 0 until ready.
    pub fn hwnd(&self) -> isize {
        self.hwnd.load(Ordering::Acquire)
    }
}

impl Drop for MpvPlayer {
    fn drop(&mut self) {
        self.terminate();
        self.process.wait_ms(5000);
    }
}

/// Upstream reads a GIF's first frame from the file instead of asking mpv.
fn gif_screenshot(source: &Path, destination: &Path) -> Result<(), MpvError> {
    use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx};
    let source = source.to_owned();
    let destination = destination.to_owned();
    // Its own thread, so the caller's COM apartment is left alone.
    std::thread::spawn(move || {
        // SAFETY: Initialises COM for this short-lived thread.
        unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.ok()?;
        let result = crate::picture::save_first_frame_jpeg(&source, &destination, 1920);
        // SAFETY: Balances the successful initialisation; WIC objects are gone.
        unsafe { windows::Win32::System::Com::CoUninitialize() };
        result
    })
    .join()
    .map_err(|_| MpvError::Data("screenshot thread failed".into()))?
    .map_err(|e| MpvError::Data(format!("screenshot: {e}")))
}
