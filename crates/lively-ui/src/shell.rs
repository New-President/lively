//! Hand-offs to Windows that the user asked for: pages, folders and dialogs.
//! Never called from tests.
use crate::UiError;

/// What the control with `key` asks Windows to open, if anything: the Windows colour settings
/// (THEME-13), the folder of the chosen user theme (THEME-12), the library folder (SET-40) or the
/// address of a link row such as the translation help (L10N-09). Nothing for a theme or folder
/// that is not set, and for every other key.
pub fn open_target(key: &str, settings: &lively_models::SettingsModel) -> Option<String> {
    let folder = |path: &Option<String>| path.clone().filter(|path| !path.is_empty());
    match key {
        "theme:colors" => Some("ms-settings:colors".into()),
        "theme:show" => folder(&settings.application_theme_background_path),
        "WallpaperDir:open" => folder(&settings.wallpaper_dir),
        _ => key.strip_prefix("link:").map(str::to_owned),
    }
}

/// Whether the control with `key` opens a folder of this PC, as opposed to a web page or a
/// Windows settings page.
pub fn opens_folder(key: &str) -> bool {
    matches!(key, "theme:show" | "WallpaperDir:open")
}

/// PKG-04: the real path of a folder or file to show (`PackageUtil.ValidateAndResolvePath`):
/// the same path while the app is not packaged and the path exists, an error when it does not.
pub fn resolve_path(path: &std::path::Path) -> Result<std::path::PathBuf, UiError> {
    lively_common::platform::system::validate_and_resolve_path(path)
        .map_err(|e| UiError(format!("{}: {e}", path.display())))
}

/// Open a web page, a `ms-settings:` page or a folder.
pub fn open(target: &str) -> Result<(), UiError> {
    spawn("explorer.exe", &[target])
}

/// Open a folder that has to exist (`FileService.OpenFolderAsync`).
pub fn open_folder(folder: &std::path::Path) -> Result<(), UiError> {
    let folder = resolve_path(folder)?;
    open(&without_verbatim_prefix(&folder))
}

/// Explorer with `target` selected.
pub fn reveal(target: &std::path::Path) -> Result<(), UiError> {
    let target = resolve_path(target)?;
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        std::process::Command::new("explorer.exe")
            // Explorer reads its own command line, so the quotes go by hand.
            .raw_arg(format!("/select,\"{}\"", without_verbatim_prefix(&target)))
            .spawn()
            .map(drop)
            .map_err(|e| UiError(e.to_string()))
    }
    #[cfg(not(windows))]
    open(&target.to_string_lossy())
}

/// A resolved path of a packaged install starts with `\\?\`, which Explorer does not take.
fn without_verbatim_prefix(path: &std::path::Path) -> String {
    let text = path.to_string_lossy();
    text.strip_prefix(r"\\?\").unwrap_or(&text).to_owned()
}

/// Whether Windows shows animations in windows ("Animation effects" in its settings).
#[cfg(windows)]
pub fn animations_enabled() -> bool {
    use windows::Win32::UI::WindowsAndMessaging::{
        SPI_GETCLIENTAREAANIMATION, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS, SystemParametersInfoW,
    };
    let mut enabled = windows::core::BOOL(1);
    // SAFETY: the query writes one BOOL into `enabled`.
    let _ = unsafe {
        SystemParametersInfoW(
            SPI_GETCLIENTAREAANIMATION,
            0,
            Some((&raw mut enabled).cast()),
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
        )
    };
    enabled.as_bool()
}
#[cfg(not(windows))]
pub fn animations_enabled() -> bool {
    true
}

/// LIB-14: whether the UI process runs elevated as administrator (drag-and-drop unavailable).
pub fn is_elevated() -> bool {
    #[cfg(windows)]
    {
        use std::mem::size_of;
        use windows::Win32::{
            Foundation::{CloseHandle, HANDLE},
            Security::{GetTokenInformation, TOKEN_ELEVATION, TOKEN_QUERY, TokenElevation},
            System::Threading::{GetCurrentProcess, OpenProcessToken},
        };
        let mut token = HANDLE::default();
        let mut elevation = TOKEN_ELEVATION::default();
        let mut length = 0;
        // SAFETY: current process pseudo-handle and writable TOKEN_ELEVATION struct.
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
    #[cfg(not(windows))]
    {
        false
    }
}

/// A plain error box, for when there is no window yet.
pub fn message_box(title: &str, text: &str) {
    #[cfg(windows)]
    {
        use windows::Win32::UI::WindowsAndMessaging::{MB_ICONERROR, MB_OK, MessageBoxW};
        use windows::core::HSTRING;
        // SAFETY: both strings outlive the call and no owner window is given.
        unsafe {
            MessageBoxW(
                None,
                &HSTRING::from(text),
                &HSTRING::from(title),
                MB_OK | MB_ICONERROR,
            )
        };
    }
    #[cfg(not(windows))]
    eprintln!("{title}: {text}");
}

/// The Windows screen saver dialog.
pub fn screensaver_settings() -> Result<(), UiError> {
    spawn(
        "rundll32.exe",
        &["shell32.dll,Control_RunDLL", "desk.cpl,,1"],
    )
}

/// Upstream's suggested name for exported logs, in local time.
pub fn log_file_name() -> String {
    let [year, month, day, hour, minute, second] = local_time();
    format!("lively_log_{year:04}{month:02}{day:02}_{hour:02}{minute:02}{second:02}.zip")
}

#[cfg(windows)]
fn local_time() -> [u16; 6] {
    #[repr(C)]
    #[derive(Default)]
    struct SystemTime {
        year: u16,
        month: u16,
        day_of_week: u16,
        day: u16,
        hour: u16,
        minute: u16,
        second: u16,
        milliseconds: u16,
    }
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetLocalTime(time: *mut SystemTime);
    }
    let mut now = SystemTime::default();
    // SAFETY: `now` is a writable SYSTEMTIME.
    unsafe { GetLocalTime(&mut now) };
    [
        now.year, now.month, now.day, now.hour, now.minute, now.second,
    ]
}

#[cfg(not(windows))]
fn local_time() -> [u16; 6] {
    [0; 6]
}

fn spawn(program: &str, arguments: &[&str]) -> Result<(), UiError> {
    std::process::Command::new(program)
        .args(arguments)
        .spawn()
        .map(drop)
        .map_err(|e| UiError(e.to_string()))
}
