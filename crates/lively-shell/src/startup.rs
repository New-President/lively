//! Startup, session and periodic policies. System effects are injected and every
//! path is explicit. Upstream: `App.xaml.cs`, `AppInitializer.cs`,
//! `Helpers/WindowsStartup.cs`, `GithubUpdaterService.cs`.
use std::{
    fmt::{Debug, Display},
    io,
    path::{Path, PathBuf},
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use lively_common::{CommonPaths, constants};
use lively_models::AppTheme;

/// Upstream's Run value: the core assembly name. An installed upstream Lively
/// uses the same value, so test builds should pass another name.
pub const RUN_VALUE_NAME: &str = "Lively";

/// `screensaver --showExclusive true` on the first launch: only the screensaver
/// runs, and the process exits with it. Never in a packaged build.
pub fn exclusive_screensaver_mode(show_exclusive: Option<bool>, packaged: bool) -> bool {
    show_exclusive == Some(true) && !packaged
}

/// The `HKCU\...\Run` key. `native::system::RunKey` is the real one.
pub trait StartupRegistration {
    /// `None` removes the value; removing a missing value succeeds.
    fn set_run_value(&mut self, name: &str, value: Option<&str>) -> io::Result<()>;
}

/// Unpackaged "start with Windows": the quoted executable, or nothing.
pub fn register_startup(
    system: &mut impl StartupRegistration,
    name: &str,
    enabled: bool,
    executable: &Path,
) -> io::Result<()> {
    if !enabled {
        return system.set_run_value(name, None);
    }
    let path = executable
        .to_str()
        .filter(|path| !path.contains(['"', '\0']))
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "invalid executable path"))?;
    system.set_run_value(name, Some(&format!("\"{path}\"")))
}

/// `Windows.ApplicationModel.StartupTaskState`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PackagedState {
    Disabled,
    DisabledByUser,
    DisabledByPolicy,
    Enabled,
    EnabledByPolicy,
}

/// The `AppStartup` task of an MSIX package.
/// `native::system::WinStartupTask` is the real one.
pub trait PackagedStartup {
    fn state(&mut self) -> io::Result<PackagedState>;
    fn request_enable(&mut self) -> io::Result<PackagedState>;
    fn disable(&mut self) -> io::Result<()>;
}

/// Packaged "start with Windows". A user or policy block is left alone.
pub fn register_packaged_startup(
    system: &mut impl PackagedStartup,
    enabled: bool,
) -> io::Result<PackagedState> {
    use PackagedState::*;
    let state = system.state()?;
    match state {
        DisabledByUser | DisabledByPolicy => Ok(state),
        Enabled if !enabled => {
            system.disable()?;
            Ok(Disabled)
        }
        Disabled | EnabledByPolicy if enabled => system.request_enable(),
        _ => Ok(state),
    }
}

/// `native::system::ErrorBox` is the real one.
pub trait MessageBox {
    fn error(&mut self, title: &str, message: &str);
}

/// An exception during startup: log it and show it. The caller then exits.
pub fn startup_error(system: &mut impl MessageBox, error: &(impl Display + Debug + ?Sized)) {
    tracing::error!(error = ?error, "startup failed");
    system.error(&error.to_string(), &format!("{error:?}"));
}

/// A second instance could not reach the running core.
pub fn forwarding_error(system: &mut impl MessageBox, error: &(impl Display + ?Sized)) {
    tracing::error!(%error, "failed to forward to the running core");
    system.error(
        "Lively Wallpaper",
        &format!("Failed to communicate with Core:\n{error}"),
    );
}

pub const WM_QUERYENDSESSION: u32 = 0x0011;
pub const WM_ENDSESSION: u32 = 0x0016;
/// `lParam` bit of a Restart Manager close request.
pub const ENDSESSION_CLOSEAPP: isize = 0x1;
/// `RESTART_NO_CRASH | RESTART_NO_HANG | RESTART_NO_REBOOT`.
pub const RESTART_FLAGS: u32 = 1 | 2 | 8;

pub trait SessionSystem {
    /// Let the replacement process become the single instance.
    fn release_instance(&mut self);
    fn register_restart(&mut self, flags: u32) -> io::Result<()>;
    /// Orderly quit. The process may be killed as soon as this returns.
    fn quit(&mut self);
}

/// Returns the window-procedure result for the messages it handles. A logoff or
/// shutdown is never vetoed; it quits at `WM_ENDSESSION`.
pub fn session_message(
    system: &mut impl SessionSystem,
    message: u32,
    wparam: usize,
    lparam: isize,
) -> Option<isize> {
    match message {
        WM_QUERYENDSESSION => {
            if lparam & ENDSESSION_CLOSEAPP != 0 {
                system.release_instance();
                if let Err(error) = system.register_restart(RESTART_FLAGS) {
                    tracing::warn!(%error, "failed to register for restart");
                }
            }
            Some(1)
        }
        // A zero wParam means the session end was called off.
        WM_ENDSESSION => {
            if wparam != 0 {
                system.quit();
            }
            Some(0)
        }
        _ => None,
    }
}

#[derive(Debug)]
pub struct Prepared {
    /// The wallpaper directory to use.
    pub library: PathBuf,
    /// Non-fatal problems, for the log.
    pub warnings: Vec<String>,
}

/// `AppInitializer`: empty the temporary directories, create the data
/// directories, then the wallpaper directory with `Library` as fallback.
/// `save_fallback` must store the new `WallpaperDir` in the settings.
pub fn prepare_directories(
    paths: &CommonPaths,
    wallpaper_dir: &Path,
    save_fallback: impl FnOnce(&Path) -> io::Result<()>,
) -> io::Result<Prepared> {
    let mut warnings = Vec::new();
    for directory in [
        &paths.temp_dir,
        &paths.theme_cache_dir,
        &paths.cef_root_cache_dir,
        &paths.screenshot_dir,
    ] {
        if let Err(error) = empty_directory(directory) {
            warnings.push(format!("cannot empty {}: {error}", directory.display()));
        }
    }
    for directory in [
        &paths.app_data_dir,
        &paths.log_dir,
        &paths.theme_dir,
        &paths.temp_dir,
        &paths.temp_cef_dir,
        &paths.temp_video_dir,
        &paths.theme_cache_dir,
        &paths.temp_webview2_dir,
        &paths.screenshot_dir,
        &paths.cef_root_cache_dir,
    ] {
        std::fs::create_dir_all(directory)?;
    }
    let library = match create_library(wallpaper_dir) {
        Ok(()) => wallpaper_dir.to_path_buf(),
        Err(error) => {
            warnings.push(format!(
                "Wallpaper directory setup failed: {error}, falling back to default."
            ));
            let fallback = paths.app_data_dir.join("Library");
            create_library(&fallback)?;
            save_fallback(&fallback)?;
            fallback
        }
    };
    Ok(Prepared { library, warnings })
}

/// Delete the contents, keeping the directory. A junction inside is removed
/// without touching what it points to. Carries on past files that are in use.
fn empty_directory(directory: &Path) -> io::Result<()> {
    let entries = match std::fs::read_dir(directory) {
        Ok(entries) => entries,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(()),
        Err(error) => return Err(error),
    };
    let mut result = Ok(());
    for entry in entries {
        let removed = entry.and_then(|entry| {
            let kind = entry.file_type()?;
            if kind.is_dir() {
                std::fs::remove_dir_all(entry.path())
            } else if kind.is_symlink() {
                // Directory links and junctions need remove_dir, file links remove_file.
                std::fs::remove_dir(entry.path()).or_else(|_| std::fs::remove_file(entry.path()))
            } else {
                std::fs::remove_file(entry.path())
            }
        });
        result = result.and(removed);
    }
    result
}

fn create_library(root: &Path) -> io::Result<()> {
    if root.as_os_str().is_empty() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "the wallpaper directory is not set",
        ));
    }
    for part in [
        constants::WALLPAPER_INSTALL_DIR,
        constants::WALLPAPER_INSTALL_TEMP_DIR,
        constants::WALLPAPER_SETTINGS_DIR,
    ] {
        std::fs::create_dir_all(root.join(part))?;
    }
    Ok(())
}

const FIRST_CHECK: Duration = Duration::from_secs(30);
const RETRY_AFTER_ERROR: Duration = Duration::from_secs(30 * 60);
const REPEAT: Duration = Duration::from_secs(12 * 60 * 60);

/// Time since 1970, the clock [`UpdateSchedule`] is fed with. A wall clock, so
/// that time spent asleep counts.
pub fn wall_clock() -> Duration {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
}

/// When to check for updates: 30 s after start, then every 12 h, or 30 min
/// after a failed check. Packaged and debug builds never check.
#[derive(Debug)]
pub struct UpdateSchedule {
    enabled: bool,
    deadline: Option<Duration>,
}

impl UpdateSchedule {
    pub fn new(now: Duration, packaged: bool, debug: bool) -> Self {
        let enabled = !packaged && !debug;
        Self {
            enabled,
            deadline: enabled.then(|| now + FIRST_CHECK),
        }
    }

    /// How long to wait before calling [`Self::take_due`] again. `None` while a
    /// check is running or when checks are off.
    pub fn delay(&self, now: Duration) -> Option<Duration> {
        // The clamp covers a clock that was set back.
        self.deadline
            .map(|deadline| deadline.saturating_sub(now).min(REPEAT))
    }

    /// True once per deadline; then nothing until [`Self::completed`].
    pub fn take_due(&mut self, now: Duration) -> bool {
        let due = self.delay(now).is_some_and(|delay| delay.is_zero());
        if due {
            self.deadline = None;
        }
        due
    }

    /// Report every finished check, including ones the user started.
    pub fn completed(&mut self, now: Duration, failed: bool) {
        if self.enabled {
            let wait = if failed { RETRY_AFTER_ERROR } else { REPEAT };
            self.deadline = Some(now + wait);
        }
    }
}

/// The light or dark theme in effect, following Windows while set to Auto.
#[derive(Debug)]
pub struct ThemeState {
    setting: AppTheme,
    effective: AppTheme,
}

impl ThemeState {
    pub fn new(setting: AppTheme, windows: AppTheme) -> Self {
        Self {
            setting,
            effective: resolve(setting, windows),
        }
    }

    /// Always `Light` or `Dark`.
    pub fn effective(&self) -> AppTheme {
        self.effective
    }

    /// The `ApplicationTheme` setting changed. Returns a new effective theme.
    pub fn set_setting(&mut self, setting: AppTheme, windows: AppTheme) -> Option<AppTheme> {
        self.setting = setting;
        self.apply(windows)
    }

    /// Windows announced a settings change. Returns a new effective theme.
    pub fn windows_changed(&mut self, windows: AppTheme) -> Option<AppTheme> {
        self.apply(windows)
    }

    fn apply(&mut self, windows: AppTheme) -> Option<AppTheme> {
        let next = resolve(self.setting, windows);
        (next != self.effective).then(|| {
            self.effective = next;
            next
        })
    }
}

fn resolve(setting: AppTheme, windows: AppTheme) -> AppTheme {
    let theme = if setting == AppTheme::Auto {
        windows
    } else {
        setting
    };
    if theme == AppTheme::Light {
        AppTheme::Light
    } else {
        AppTheme::Dark
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Default)]
    struct Run(Vec<(String, Option<String>)>);

    impl StartupRegistration for Run {
        fn set_run_value(&mut self, name: &str, value: Option<&str>) -> io::Result<()> {
            self.0.push((name.into(), value.map(str::to_owned)));
            Ok(())
        }
    }

    #[test]
    fn exclusive_screensaver_mode_is_never_used_when_packaged() {
        assert!(exclusive_screensaver_mode(Some(true), false));
        assert!(!exclusive_screensaver_mode(Some(true), true));
        assert!(!exclusive_screensaver_mode(Some(false), false));
        assert!(!exclusive_screensaver_mode(None, false));
    }

    #[test]
    fn run_value_is_named_lively_and_quoted() {
        let mut run = Run::default();
        let exe = Path::new(r"C:\Program Files\Lively\Lively.exe");
        register_startup(&mut run, RUN_VALUE_NAME, true, exe).unwrap();
        register_startup(&mut run, RUN_VALUE_NAME, false, exe).unwrap();
        assert!(register_startup(&mut run, RUN_VALUE_NAME, true, Path::new("a\"b")).is_err());
        assert_eq!(
            run.0,
            [
                (
                    "Lively".into(),
                    Some(r#""C:\Program Files\Lively\Lively.exe""#.into())
                ),
                ("Lively".into(), None)
            ]
        );
    }

    struct Task(PackagedState, Vec<&'static str>);

    impl PackagedStartup for Task {
        fn state(&mut self) -> io::Result<PackagedState> {
            Ok(self.0)
        }
        fn request_enable(&mut self) -> io::Result<PackagedState> {
            self.1.push("enable");
            Ok(PackagedState::Enabled)
        }
        fn disable(&mut self) -> io::Result<()> {
            self.1.push("disable");
            Ok(())
        }
    }

    #[test]
    fn packaged_task_respects_user_and_policy_blocks() {
        use PackagedState::*;
        for (state, enabled, calls) in [
            (Disabled, true, &["enable"][..]),
            (Disabled, false, &[]),
            (DisabledByUser, true, &[]),
            (DisabledByPolicy, true, &[]),
            (Enabled, true, &[]),
            (Enabled, false, &["disable"]),
            (EnabledByPolicy, true, &["enable"]),
            (EnabledByPolicy, false, &[]),
        ] {
            let mut task = Task(state, Vec::new());
            register_packaged_startup(&mut task, enabled).unwrap();
            assert_eq!(task.1, calls, "{state:?} {enabled}");
        }
    }

    #[derive(Default)]
    struct Boxes(Vec<(String, String)>);

    impl MessageBox for Boxes {
        fn error(&mut self, title: &str, message: &str) {
            self.0.push((title.into(), message.into()));
        }
    }

    #[test]
    fn error_boxes_carry_the_error() {
        let mut boxes = Boxes::default();
        forwarding_error(&mut boxes, "no pipe");
        startup_error(&mut boxes, &io::Error::other("disk is read-only"));
        assert_eq!(boxes.0[0].0, "Lively Wallpaper");
        assert_eq!(boxes.0[0].1, "Failed to communicate with Core:\nno pipe");
        assert_eq!(boxes.0[1].0, "disk is read-only");
        assert!(boxes.0[1].1.contains("disk is read-only"));
    }

    #[derive(Default)]
    struct Session(Vec<String>);

    impl SessionSystem for Session {
        fn release_instance(&mut self) {
            self.0.push("release".into());
        }
        fn register_restart(&mut self, flags: u32) -> io::Result<()> {
            self.0.push(format!("restart {flags}"));
            Ok(())
        }
        fn quit(&mut self) {
            self.0.push("quit".into());
        }
    }

    #[test]
    fn restart_manager_close_releases_and_registers() {
        let mut session = Session::default();
        let result = session_message(&mut session, WM_QUERYENDSESSION, 0, ENDSESSION_CLOSEAPP);
        assert_eq!(result, Some(1));
        assert_eq!(session.0, ["release", "restart 11"]);
    }

    #[test]
    fn logoff_is_allowed_and_quits_at_end_session() {
        let logoff = 0x8000_0000u32 as isize;
        let mut session = Session::default();
        assert_eq!(
            session_message(&mut session, WM_QUERYENDSESSION, 0, logoff),
            Some(1)
        );
        session_message(&mut session, WM_ENDSESSION, 0, logoff);
        assert!(session.0.is_empty());
        assert_eq!(
            session_message(&mut session, WM_ENDSESSION, 1, logoff),
            Some(0)
        );
        assert_eq!(session.0, ["quit"]);
        assert_eq!(session_message(&mut session, 0x400, 1, 1), None);
    }

    fn profile(root: &Path) -> CommonPaths {
        CommonPaths::new(root.join("profile"), root.join("os-temp"))
    }

    #[test]
    fn temporary_directories_are_emptied_and_missing_ones_created() {
        let root = tempfile::tempdir().unwrap();
        let paths = profile(root.path());
        let emptied = [
            &paths.temp_dir,
            &paths.theme_cache_dir,
            &paths.cef_root_cache_dir,
            &paths.screenshot_dir,
        ];
        for directory in emptied {
            std::fs::create_dir_all(directory.join("child")).unwrap();
            std::fs::write(directory.join("child/file"), "x").unwrap();
            std::fs::write(directory.join("file"), "x").unwrap();
        }
        let library = root.path().join("library");
        let prepared = prepare_directories(&paths, &library, |_| panic!("no fallback")).unwrap();
        assert_eq!(prepared.library, library);
        assert!(prepared.warnings.is_empty(), "{:?}", prepared.warnings);
        for directory in emptied {
            assert_eq!(std::fs::read_dir(directory).unwrap().count(), 0);
        }
        for directory in [
            &paths.app_data_dir,
            &paths.log_dir,
            &paths.theme_dir,
            &paths.temp_dir,
            &paths.temp_cef_dir,
            &paths.temp_video_dir,
            &paths.theme_cache_dir,
            &paths.temp_webview2_dir,
            &paths.screenshot_dir,
            &paths.cef_root_cache_dir,
        ] {
            assert!(directory.is_dir(), "{}", directory.display());
        }
        for part in ["wallpapers", "SaveData/wptmp", "SaveData/wpdata"] {
            assert!(library.join(part).is_dir(), "{part}");
        }
    }

    #[test]
    fn emptying_removes_a_junction_but_not_its_target() {
        let root = tempfile::tempdir().unwrap();
        let outside = root.path().join("outside");
        let temp = root.path().join("temp");
        std::fs::create_dir_all(&outside).unwrap();
        std::fs::create_dir_all(&temp).unwrap();
        std::fs::write(outside.join("keep"), "x").unwrap();
        let status = std::process::Command::new("cmd")
            .args(["/C", "mklink", "/J"])
            .arg(temp.join("link"))
            .arg(&outside)
            .stdout(std::process::Stdio::null())
            .status()
            .unwrap();
        assert!(status.success());
        empty_directory(&temp).unwrap();
        assert_eq!(std::fs::read_dir(&temp).unwrap().count(), 0);
        assert!(outside.join("keep").is_file());
    }

    #[test]
    fn unusable_wallpaper_directory_falls_back_and_is_saved() {
        let root = tempfile::tempdir().unwrap();
        let paths = profile(root.path());
        let file = root.path().join("file");
        std::fs::write(&file, "not a directory").unwrap();
        for configured in [file.as_path(), Path::new(""), Path::new(r"?:\nowhere")] {
            let mut saved = None;
            let prepared = prepare_directories(&paths, configured, |path| {
                saved = Some(path.to_path_buf());
                Ok(())
            })
            .unwrap();
            assert_eq!(prepared.library, paths.app_data_dir.join("Library"));
            assert_eq!(saved.as_ref(), Some(&prepared.library));
            assert_eq!(prepared.warnings.len(), 1);
            assert!(prepared.library.join("SaveData/wpdata").is_dir());
        }
    }

    #[test]
    fn updates_are_checked_at_30_seconds_then_periodically() {
        let start = Duration::from_secs(1_000_000);
        let at = |seconds| start + Duration::from_secs(seconds);
        let mut schedule = UpdateSchedule::new(start, false, false);
        assert_eq!(schedule.delay(start), Some(Duration::from_secs(30)));
        assert!(!schedule.take_due(at(29)));
        assert!(schedule.take_due(at(30)));
        assert!(!schedule.take_due(at(99)));
        assert_eq!(schedule.delay(at(99)), None);
        schedule.completed(at(40), true);
        assert_eq!(schedule.delay(at(40)), Some(RETRY_AFTER_ERROR));
        assert!(schedule.take_due(at(40 + 1800)));
        schedule.completed(at(2000), false);
        assert_eq!(schedule.delay(at(2000)), Some(REPEAT));
        // Asleep past the deadline: due immediately on resume.
        assert!(schedule.take_due(at(100_000)));
    }

    #[test]
    fn packaged_and_debug_builds_never_check() {
        for (packaged, debug) in [(true, false), (false, true)] {
            let mut schedule = UpdateSchedule::new(Duration::ZERO, packaged, debug);
            schedule.completed(Duration::from_secs(1), true);
            assert_eq!(schedule.delay(Duration::from_secs(99_999)), None);
            assert!(!schedule.take_due(Duration::from_secs(99_999)));
        }
    }

    #[test]
    fn theme_follows_windows_only_while_auto() {
        let mut theme = ThemeState::new(AppTheme::Auto, AppTheme::Light);
        assert_eq!(theme.effective(), AppTheme::Light);
        assert_eq!(theme.windows_changed(AppTheme::Light), None);
        assert_eq!(theme.windows_changed(AppTheme::Dark), Some(AppTheme::Dark));
        assert_eq!(
            theme.set_setting(AppTheme::Light, AppTheme::Dark),
            Some(AppTheme::Light)
        );
        assert_eq!(theme.windows_changed(AppTheme::Dark), None);
        assert_eq!(
            theme.set_setting(AppTheme::Auto, AppTheme::Dark),
            Some(AppTheme::Dark)
        );
    }
}
