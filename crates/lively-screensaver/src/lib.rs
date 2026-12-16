//! Windows `.scr` entrypoint policy. Decisions can be tested without touching a
//! session, the registry, the real core, or the desktop.
use std::path::{Path, PathBuf};

pub const APP_ID: &str = "{E3E43E1B-DEC8-44BF-84A6-243DBA3F2CB1}";
pub const APP_USER_MODEL_ID: &str = "12030rocksdanister.LivelyWallpaper_97hta09mmv6hy!App";
pub const INSTALL_VALUE: &str = "Inno Setup: App Path";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    Show,
    Configure,
    Preview(i64),
    Ignore,
}

/// Windows supplies `/p hwnd` or `/p:hwnd`. Invalid previews do nothing, rather
/// than panicking like the upstream int.Parse. HWNDs retain their pointer width.
pub fn parse<S: AsRef<str>>(args: &[S]) -> Mode {
    let Some(first) = args.first() else {
        return Mode::Configure;
    };
    let first = first.as_ref().trim();
    let (option, inline) = first
        .split_once(':')
        .map_or((first, None), |(a, b)| (a, Some(b)));
    if option.eq_ignore_ascii_case("/s") {
        Mode::Show
    } else if option.eq_ignore_ascii_case("/c") {
        Mode::Configure
    } else if option.eq_ignore_ascii_case("/p") {
        inline
            .or_else(|| args.get(1).map(AsRef::as_ref))
            .and_then(|value| value.trim().parse::<i64>().ok())
            .filter(|hwnd| *hwnd > 0)
            .map_or(Mode::Ignore, Mode::Preview)
    } else {
        Mode::Ignore
    }
}

pub fn is_lock_process(name: &str) -> bool {
    name.trim_end_matches(".exe")
        .eq_ignore_ascii_case("LockApp")
        || name.eq_ignore_ascii_case("LockApp.exe")
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Invocation {
    Ignore,
    Forward(Vec<String>),
    Start {
        executable: PathBuf,
        args: Vec<String>,
    },
    ActivatePackaged(Vec<String>),
}

/// The existing core receives the same automation command as Livelycu. A new
/// desktop process is allowed only for full screen exclusive mode.
pub fn invocation(
    mode: Mode,
    locked: bool,
    running: bool,
    executable: Option<PathBuf>,
) -> Invocation {
    if locked || mode == Mode::Ignore || (!running && mode != Mode::Show) {
        return Invocation::Ignore;
    }
    let args = match mode {
        Mode::Show => vec![
            "screensaver".into(),
            if running { "--show" } else { "--showExclusive" }.into(),
            "true".into(),
        ],
        Mode::Configure => vec!["screensaver".into(), "--configure".into(), "true".into()],
        Mode::Preview(hwnd) => vec!["screensaver".into(), "--preview".into(), hwnd.to_string()],
        Mode::Ignore => return Invocation::Ignore,
    };
    match (running, executable) {
        (true, Some(_)) => Invocation::Forward(args),
        (false, Some(executable)) => Invocation::Start { executable, args },
        (true, None) => Invocation::ActivatePackaged(args),
        (false, None) => Invocation::Ignore,
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hive {
    CurrentUser,
    LocalMachine,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum View {
    X64,
    X86,
}

pub const INSTALL_LOOKUP_ORDER: [(Hive, View); 4] = [
    (Hive::CurrentUser, View::X64),
    (Hive::LocalMachine, View::X64),
    (Hive::CurrentUser, View::X86),
    (Hive::LocalMachine, View::X86),
];

pub fn install_key() -> String {
    format!(r"SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\{APP_ID}_is1")
}

pub fn find_install(mut read: impl FnMut(Hive, View) -> Option<PathBuf>) -> Option<PathBuf> {
    INSTALL_LOOKUP_ORDER
        .into_iter()
        .find_map(|(hive, view)| read(hive, view))
}

/// Read only; registry handles are managed by RegGetValueW itself.
pub fn installed_executable() -> Option<PathBuf> {
    use windows::{Win32::System::Registry::*, core::HSTRING};
    let key = HSTRING::from(install_key());
    let value = HSTRING::from(INSTALL_VALUE);
    find_install(|hive, view| {
        let hive = match hive {
            Hive::CurrentUser => HKEY_CURRENT_USER,
            Hive::LocalMachine => HKEY_LOCAL_MACHINE,
        };
        let flags = RRF_RT_REG_SZ
            | match view {
                View::X64 => RRF_SUBKEY_WOW6464KEY,
                View::X86 => RRF_SUBKEY_WOW6432KEY,
            };
        let mut buffer = vec![0u16; 32768];
        let mut size = (buffer.len() * 2) as u32;
        // SAFETY: The predefined hive is borrowed. Buffer has size bytes and
        // key/value are terminated UTF-16 strings alive for this read-only call.
        let status = unsafe {
            RegGetValueW(
                hive,
                &key,
                &value,
                flags,
                None,
                Some(buffer.as_mut_ptr().cast()),
                Some(&mut size),
            )
        };
        if status.is_err() {
            return None;
        }
        let end = buffer
            .iter()
            .position(|ch| *ch == 0)
            .unwrap_or(buffer.len());
        if end == 0 {
            return None;
        }
        Some(PathBuf::from(String::from_utf16_lossy(&buffer[..end])).join("Lively.exe"))
    })
}

pub fn foreground_locked() -> bool {
    use windows::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, GetWindowThreadProcessId};
    let mut pid = 0;
    // SAFETY: This only queries a borrowed foreground window and writes a u32 PID.
    unsafe {
        GetWindowThreadProcessId(GetForegroundWindow(), Some(&mut pid));
    }
    lively_common::platform::system::application_from_pid(pid)
        .is_ok_and(|app| app.app_name.as_deref().is_some_and(is_lock_process))
}

/// Prefer a colocated Rust deployment over the system's installed copy.
pub fn desktop_executable(stub: &Path) -> Option<PathBuf> {
    let sibling = stub.parent()?.join("Lively.exe");
    if sibling.is_file() {
        Some(sibling)
    } else {
        installed_executable()
    }
}

pub fn execute(invocation: Invocation, pipe: &str) -> Result<(), Box<dyn std::error::Error>> {
    match invocation {
        Invocation::Ignore => Ok(()),
        Invocation::Forward(args) => lively_cli::client::send(pipe, args),
        Invocation::Start { executable, args } => {
            use std::os::windows::process::CommandExt;
            std::process::Command::new(executable)
                .args(args)
                .creation_flags(0x0800_0000)
                .spawn()?;
            Ok(())
        }
        Invocation::ActivatePackaged(args) => activate_packaged(&args),
    }
}

fn activate_packaged(args: &[String]) -> Result<(), Box<dyn std::error::Error>> {
    use windows::{
        Win32::{System::Com::*, UI::Shell::*},
        core::HSTRING,
    };
    struct Com;
    impl Drop for Com {
        fn drop(&mut self) {
            // SAFETY: This guard exists only after successful initialization on this thread.
            unsafe {
                CoUninitialize();
            }
        }
    }
    // SAFETY: Only the current launcher thread is initialized, and the guard
    // balances initialization after the manager has been dropped.
    unsafe {
        CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok()?;
    }
    let _com = Com;
    // SAFETY: The in-process Windows activation manager supports this interface.
    let manager: IApplicationActivationManager =
        unsafe { CoCreateInstance(&ApplicationActivationManager, None, CLSCTX_INPROC_SERVER)? };
    // SAFETY: Fixed app ID and argument strings remain alive for the synchronous call.
    unsafe {
        manager.ActivateApplication(
            &HSTRING::from(APP_USER_MODEL_ID),
            &HSTRING::from(args.join(" ")),
            AO_NONE,
        )?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_windows_arguments() {
        for args in [&[][..], &["/c"], &["/C:123"], &[" /c ", "123"]] {
            assert_eq!(parse(args), Mode::Configure);
        }
        for args in [&["/s"][..], &["/S"], &[" /s "]] {
            assert_eq!(parse(args), Mode::Show);
        }
        for args in [&["/p", "123"][..], &["/P:123"], &[" /p: 123 "]] {
            assert_eq!(parse(args), Mode::Preview(123));
        }
        assert_eq!(parse(&["/p:4294967296"]), Mode::Preview(4_294_967_296));
        for args in [
            &["/x"][..],
            &["/p"],
            &["/p:bad"],
            &["/p:0"],
            &["/p:-1"],
            &["/preview"],
            &["/something"],
        ] {
            assert_eq!(parse(args), Mode::Ignore, "{args:?}");
        }
    }

    #[test]
    fn lock_guard_and_absent_core_never_invoke_configuration_or_preview() {
        let exe = Some(PathBuf::from(r"C:\isolated\Lively.exe"));
        for mode in [
            Mode::Show,
            Mode::Configure,
            Mode::Preview(123),
            Mode::Ignore,
        ] {
            assert_eq!(
                invocation(mode, true, true, exe.clone()),
                Invocation::Ignore
            );
            assert_eq!(
                invocation(mode, true, false, exe.clone()),
                Invocation::Ignore
            );
        }
        for mode in [Mode::Configure, Mode::Preview(123), Mode::Ignore] {
            assert_eq!(
                invocation(mode, false, false, exe.clone()),
                Invocation::Ignore
            );
        }
        assert!(is_lock_process("LockApp"));
        assert!(is_lock_process("LOCKAPP.EXE"));
        assert!(!is_lock_process("LockAppOther"));
    }

    #[test]
    fn commands_match_upstream_and_use_existing_cli_grammar() {
        let executable = PathBuf::from(r"C:\isolated\Lively.exe");
        for (mode, expected) in [
            (Mode::Show, vec!["screensaver", "--show", "true"]),
            (Mode::Configure, vec!["screensaver", "--configure", "true"]),
            (Mode::Preview(123), vec!["screensaver", "--preview", "123"]),
        ] {
            let args: Vec<String> = expected.into_iter().map(str::to_owned).collect();
            assert!(lively_cli::parse(&args).is_ok());
            assert_eq!(
                invocation(mode, false, true, Some(executable.clone())),
                Invocation::Forward(args.clone())
            );
            assert_eq!(
                invocation(mode, false, true, None),
                Invocation::ActivatePackaged(args)
            );
        }
        let args: Vec<String> = ["screensaver", "--showExclusive", "true"]
            .map(str::to_owned)
            .into();
        assert!(lively_cli::parse(&args).is_ok());
        assert_eq!(
            invocation(Mode::Show, false, false, Some(executable.clone())),
            Invocation::Start { executable, args }
        );
        assert_eq!(
            invocation(Mode::Show, false, false, None),
            Invocation::Ignore
        );
    }

    #[test]
    fn registry_lookup_is_read_only_and_preserves_precedence() {
        for found_index in 0..=4 {
            let mut calls = Vec::new();
            let path = PathBuf::from("isolated");
            let result = find_install(|hive, view| {
                let index = calls.len();
                calls.push((hive, view));
                (index == found_index).then(|| path.clone())
            });
            assert_eq!(calls, INSTALL_LOOKUP_ORDER[..(found_index + 1).min(4)]);
            assert_eq!(result, (found_index < 4).then_some(path));
        }
        assert!(install_key().ends_with("{E3E43E1B-DEC8-44BF-84A6-243DBA3F2CB1}_is1"));
        assert_eq!(INSTALL_VALUE, "Inno Setup: App Path");
    }
}
