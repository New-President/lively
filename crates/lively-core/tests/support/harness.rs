//! A private core: temporary data, virtual displays, its own pipe, never the desktop.
#![allow(dead_code)]
use lively_ipc::{CommandsClient, WinDesktopCoreClient, desktop::*};
use lively_models::{DisplayMonitor, Rectangle, SettingsModel};
use std::{
    path::{Path, PathBuf},
    process::{Child, Command},
    time::{Duration, Instant},
};
use tokio::sync::mpsc;
use tonic::transport::Channel;
use windows::{
    Win32::{Foundation::*, UI::WindowsAndMessaging::*},
    core::BOOL,
};

use super::{Pinned, descendants};

fn monitor(index: i32) -> DisplayMonitor {
    let bounds = Rectangle::new((index - 1) * 320, 0, 320, 240);
    DisplayMonitor {
        device_id: Some(format!("virtual-{index}")),
        index,
        is_primary: index == 1,
        bounds,
        working_area: bounds,
        ..Default::default()
    }
}

pub struct Data {
    pub temp: tempfile::TempDir,
    displays: PathBuf,
}

impl Data {
    pub fn new(displays: i32, adjust: impl FnOnce(&mut SettingsModel)) -> Self {
        let temp = tempfile::tempdir().unwrap();
        let mut settings = SettingsModel {
            wallpaper_dir: Some(temp.path().join("Library").to_string_lossy().into_owned()),
            is_first_run: false,
            // What the user is doing while the tests run must not pause the fixtures.
            app_focus_pause: lively_models::AppRules::ignore,
            app_fullscreen_pause: lively_models::AppRules::ignore,
            audio_only_on_desktop: false,
            ..Default::default()
        };
        adjust(&mut settings);
        lively_common::JsonStorage::store(temp.path().join("Settings.json"), &settings).unwrap();
        let monitors: Vec<_> = (1..=displays).map(monitor).collect();
        let file = temp.path().join("displays.json");
        lively_common::JsonStorage::store(&file, &monitors).unwrap();
        Self {
            temp,
            displays: file,
        }
    }

    /// Keep only the first `count` of the virtual displays, or bring back up to `count`.
    pub fn set_displays(&self, count: i32) {
        let monitors: Vec<_> = (1..=count).map(monitor).collect();
        lively_common::JsonStorage::store(&self.displays, &monitors).unwrap();
    }

    /// A library folder holding `file`, which the caller creates.
    pub fn wallpaper(&self, name: &str, kind: i32, file: &str) -> (String, PathBuf) {
        let folder = self.temp.path().join("Library/wallpapers").join(name);
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(
            folder.join("LivelyInfo.json"),
            serde_json::json!({"Type":kind,"FileName":file}).to_string(),
        )
        .unwrap();
        (folder.to_string_lossy().into_owned(), folder.join(file))
    }
}

/// An example binary of this crate. Test binaries are not next to `examples/` in every
/// cargo layout; the core binary is.
pub fn example(name: &str) -> PathBuf {
    let path = Path::new(env!("CARGO_BIN_EXE_Lively"))
        .with_file_name("examples")
        .join(format!("{name}.exe"));
    assert!(path.is_file(), "run cargo build -p lively-core --examples");
    path
}

/// Resolve the watchdog executable if available via `LIVELY_WATCHDOG` or beside `Lively.exe`.
pub fn find_watchdog() -> Option<PathBuf> {
    if let Some(path) = std::env::var_os("LIVELY_WATCHDOG").filter(|p| !p.is_empty()) {
        return Some(PathBuf::from(path));
    }
    let core = Path::new(env!("CARGO_BIN_EXE_Lively"));
    ["lively-watchdog.exe", "Lively.Watchdog.exe"]
        .into_iter()
        .map(|name| core.with_file_name(name))
        .find(|path| path.is_file())
}

/// Resolve the watchdog executable: `LIVELY_WATCHDOG` env var first, then `lively-watchdog.exe`
/// or `Lively.Watchdog.exe` next to the built core binary.
pub fn watchdog_executable() -> PathBuf {
    find_watchdog().unwrap_or_else(|| {
        panic!(
            "set LIVELY_WATCHDOG or build lively-watchdog next to {}",
            env!("CARGO_BIN_EXE_Lively")
        )
    })
}

/// Resolve the real web player executable: `LIVELY_WEB_PLAYER` env var first, then
/// `lively-player-web.exe` or `Lively.Player.Web.exe` next to the built core binary.
pub fn web_player_executable() -> PathBuf {
    player_executable(
        "LIVELY_WEB_PLAYER",
        ["lively-player-web.exe", "Lively.Player.Web.exe"],
    )
}

/// The real media player, found in the same way.
pub fn media_player_executable() -> PathBuf {
    player_executable(
        "LIVELY_MEDIA_PLAYER",
        ["Lively.Player.Media.exe", "Lively_Player_Media.exe"],
    )
}

fn player_executable(variable: &str, names: [&str; 2]) -> PathBuf {
    if let Some(path) = std::env::var_os(variable).filter(|p| !p.is_empty()) {
        return PathBuf::from(path);
    }
    let core = Path::new(env!("CARGO_BIN_EXE_Lively"));
    names
        .into_iter()
        .map(|name| core.with_file_name(name))
        .find(|path| path.is_file())
        .unwrap_or_else(|| {
            panic!(
                "set {variable} or build {names:?} next to {}",
                core.display()
            )
        })
}

pub struct Core {
    process: Child,
    pub desktop: WinDesktopCoreClient<Channel>,
    channel: Channel,
    errors: mpsc::UnboundedReceiver<String>,
}

impl Drop for Core {
    fn drop(&mut self) {
        let _ = self.process.kill();
        let _ = self.process.wait();
    }
}

impl Core {
    pub async fn start(data: &Data, label: &str, environment: &[(&str, &Path)]) -> Self {
        Self::start_with(data, label, environment, &[]).await
    }

    /// Like [`Self::start`], with a command line for the core's first launch.
    pub async fn start_with(
        data: &Data,
        label: &str,
        environment: &[(&str, &Path)],
        args: &[&str],
    ) -> Self {
        Self::start_configured(data, label, args, |command| {
            command.envs(environment.iter().copied());
        })
        .await
    }

    pub async fn start_configured(
        data: &Data,
        label: &str,
        args: &[&str],
        configure: impl FnOnce(&mut Command),
    ) -> Self {
        let pipe = format!(r"\\.\pipe\LivelyRust.{label}.{}", std::process::id());
        let executable = Path::new(env!("CARGO_BIN_EXE_Lively"));
        let mut command = Command::new(executable);
        if let Some(watchdog) = std::env::var_os("LIVELY_WATCHDOG")
            .filter(|p| !p.is_empty())
            .map(PathBuf::from)
            .or_else(|| {
                ["lively-watchdog.exe", "Lively.Watchdog.exe"]
                    .into_iter()
                    .map(|name| executable.with_file_name(name))
                    .find(|path| path.is_file())
            })
        {
            command.env("LIVELY_WATCHDOG", watchdog);
        }
        command
            .args(["--no-desktop", "--ipc-pipe", &pipe, "--data-dir"])
            .arg(data.temp.path())
            .arg("--virtual-displays")
            .arg(&data.displays)
            .args(args);
        configure(&mut command);
        let process = command.spawn().unwrap();
        let channel = lively_ipc::connect(&pipe, Duration::from_secs(30))
            .await
            .unwrap();
        let mut desktop = WinDesktopCoreClient::new(channel.clone());
        let mut stream = desktop
            .subscribe_wallpaper_error(())
            .await
            .unwrap()
            .into_inner();
        let (sender, errors) = mpsc::unbounded_channel();
        tokio::spawn(async move {
            while let Ok(Some(error)) = stream.message().await {
                if sender.send(error.error_msg).is_err() {
                    break;
                }
            }
        });
        Self {
            process,
            desktop,
            channel,
            errors,
        }
    }

    pub async fn set(&mut self, folder: &str, monitor: i32) -> Result<(), String> {
        #[allow(deprecated)]
        let request = SetWallpaperRequest {
            lively_info_path: folder.to_owned(),
            monitor_id: format!("virtual-{monitor}"),
            ..Default::default()
        };
        tokio::time::timeout(Duration::from_secs(60), self.desktop.set_wallpaper(request))
            .await
            .expect("set_wallpaper did not answer")
            .map(|_| ())
            .map_err(|status| status.message().to_owned())
    }

    pub async fn close(&mut self, monitor: i32) -> Result<(), String> {
        #[allow(deprecated)]
        let request = CloseWallpaperMonitorRequest {
            monitor_id: format!("virtual-{monitor}"),
            terminate: false,
        };
        tokio::time::timeout(
            Duration::from_secs(20),
            self.desktop.close_wallpaper_monitor(request),
        )
        .await
        .expect("close_wallpaper did not answer")
        .map(|_| ())
        .map_err(|status| status.message().to_owned())
    }

    pub async fn message(&mut self, json: &str) {
        self.desktop
            .send_message_wallpaper(WallpaperMessageRequest {
                monitor_id: String::new(),
                lively_info_path: String::new(),
                msg: json.to_owned(),
            })
            .await
            .unwrap();
    }

    pub async fn screenshot(&mut self, monitor: i32, path: &Path) -> Result<(), String> {
        let request = WallpaperScreenshotRequest {
            monitor_id: format!("virtual-{monitor}"),
            save_path: path.to_string_lossy().into_owned(),
        };
        tokio::time::timeout(
            Duration::from_secs(20),
            self.desktop.take_screenshot(request),
        )
        .await
        .expect("take_screenshot did not answer")
        .map(|_| ())
        .map_err(|status| status.message().to_owned())
    }

    /// A command line, as a second instance would forward it.
    pub async fn command(&mut self, args: &[&str]) -> Result<(), String> {
        let request = lively_ipc::commands::AutomationCommandRequest {
            args: args.iter().map(|&a| a.to_owned()).collect(),
        };
        let mut client = CommandsClient::new(self.channel.clone());
        tokio::time::timeout(Duration::from_secs(60), client.automation_command(request))
            .await
            .expect("the command did not answer")
            .map(|_| ())
            .map_err(|status| status.message().to_owned())
    }

    /// Displays that currently have a wallpaper.
    pub async fn running(&mut self) -> Vec<String> {
        let mut stream = self.desktop.get_wallpapers(()).await.unwrap().into_inner();
        let mut displays = Vec::new();
        while let Some(wallpaper) = stream.message().await.unwrap() {
            displays.push(wallpaper.screen.unwrap().device_id);
        }
        displays.sort();
        displays
    }

    pub async fn wait_running(&mut self, count: usize) {
        let deadline = Instant::now() + Duration::from_secs(30);
        loop {
            let running = self.running().await;
            if running.len() == count {
                return;
            }
            if Instant::now() >= deadline {
                let mut errors = Vec::new();
                while let Ok(error) = self.errors.try_recv() {
                    errors.push(error);
                }
                panic!("expected {count} wallpapers, found {running:?}; errors {errors:?}");
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    }

    /// The errors reported since the last call.
    pub fn take_errors(&mut self) -> Vec<String> {
        std::iter::from_fn(|| self.errors.try_recv().ok()).collect()
    }

    pub async fn expect_error(&mut self, part: &str) -> String {
        let mut seen = Vec::new();
        let found = tokio::time::timeout(Duration::from_secs(45), async {
            while let Some(error) = self.errors.recv().await {
                if error.contains(part) {
                    return Some(error);
                }
                seen.push(error);
            }
            None
        })
        .await;
        match found {
            Ok(Some(error)) => error,
            _ => panic!("no error containing {part:?}; saw {seen:?}"),
        }
    }

    /// Live player processes with this file name. The caller's handles end them on drop.
    pub fn players(&self, executable: &str) -> Vec<Pinned> {
        let mut found = Vec::new();
        for process in descendants(self.process.id()).unwrap() {
            let matches = process.path().is_ok_and(|path| {
                path.file_name()
                    .is_some_and(|name| name.eq_ignore_ascii_case(executable))
            });
            if matches {
                found.push(process);
            } else {
                process.release();
            }
        }
        found
    }

    pub async fn wait_players(&self, executable: &str, count: usize) -> Vec<Pinned> {
        let deadline = Instant::now() + Duration::from_secs(30);
        loop {
            let found = self.players(executable);
            if found.len() == count {
                return found;
            }
            let have = found.len();
            found.into_iter().for_each(Pinned::release);
            assert!(
                Instant::now() < deadline,
                "expected {count} {executable} processes, found {have}"
            );
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    }

    pub fn pid(&self) -> u32 {
        self.process.id()
    }

    /// The core's top-level windows of one class.
    pub fn windows(&self, class: &str) -> Vec<HWND> {
        struct Search {
            pid: u32,
            class: String,
            found: Vec<HWND>,
        }
        unsafe extern "system" fn visit(window: HWND, data: LPARAM) -> BOOL {
            // SAFETY: `data` is the `Search` that outlives this enumeration.
            unsafe {
                let search = &mut *(data.0 as *mut Search);
                let mut pid = 0;
                GetWindowThreadProcessId(window, Some(&mut pid));
                let mut name = [0u16; 256];
                let length = GetClassNameW(window, &mut name) as usize;
                if pid == search.pid && String::from_utf16_lossy(&name[..length]) == search.class {
                    search.found.push(window);
                }
            }
            true.into()
        }
        let mut search = Search {
            pid: self.pid(),
            class: class.to_owned(),
            found: Vec::new(),
        };
        // SAFETY: the callback only uses `search`, which lives across the synchronous call.
        unsafe {
            EnumWindows(Some(visit), LPARAM(&mut search as *mut Search as isize)).unwrap();
        }
        search.found
    }

    /// Tell this core, and no other program, that the displays changed.
    pub fn displays_changed(&self) {
        let windows = self.windows("LivelyRust.Core.MessageWindow");
        assert_eq!(windows.len(), 1);
        // SAFETY: a scalar broadcast message sent to the test's own core only.
        unsafe {
            SendNotifyMessageW(windows[0], WM_DISPLAYCHANGE, WPARAM(32), LPARAM(0)).unwrap();
        }
    }

    pub fn channel(&self) -> Channel {
        self.channel.clone()
    }

    /// The core is expected to leave on its own.
    pub async fn wait_exit(mut self) {
        let deadline = Instant::now() + Duration::from_secs(20);
        loop {
            if let Some(status) = self.process.try_wait().unwrap() {
                assert!(status.success(), "core exit status {status}");
                return;
            }
            assert!(Instant::now() < deadline, "the core did not leave");
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    }

    /// Orderly shutdown; nothing the core started may outlive it.
    pub async fn shut_down(mut self) {
        let children = descendants(self.process.id()).unwrap();
        CommandsClient::new(self.channel.clone())
            .shut_down(())
            .await
            .unwrap();
        let deadline = Instant::now() + Duration::from_secs(20);
        loop {
            if let Some(status) = self.process.try_wait().unwrap() {
                assert!(status.success(), "core exit status {status}");
                break;
            }
            assert!(Instant::now() < deadline, "core remained after shutdown");
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        for process in children {
            assert!(process.exited(15000), "a core descendant survived shutdown");
            process.release();
        }
    }
}

/// The window of this stand-in for the UI. Tests that run at the same time have one each.
pub fn ui_window(process: u32) -> Option<HWND> {
    let mut window = None;
    loop {
        let class = windows::core::w!("LivelyRust.Test.Ui");
        // SAFETY: looks windows up by their class name; nothing is changed.
        let next = unsafe { FindWindowExW(None, window, class, None) }.ok()?;
        if lively_common::platform::window_pid(next) == process {
            return Some(next);
        }
        window = Some(next);
    }
}
