//! Hand-offs to Windows that the user asked for: pages, folders and dialogs.
//! Never called from tests.
use crate::UiError;

/// Open a web page, a `ms-settings:` page or a folder.
pub fn open(target: &str) -> Result<(), UiError> {
    spawn("explorer.exe", &[target])
}

/// Explorer with `target` selected.
pub fn reveal(target: &std::path::Path) -> Result<(), UiError> {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        std::process::Command::new("explorer.exe")
            // Explorer reads its own command line, so the quotes go by hand.
            .raw_arg(format!("/select,\"{}\"", target.display()))
            .spawn()
            .map(drop)
            .map_err(|e| UiError(e.to_string()))
    }
    #[cfg(not(windows))]
    open(&target.to_string_lossy())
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
