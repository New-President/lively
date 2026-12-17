//! Windows `.scr` entrypoint policy. Decisions can be tested without touching a
//! session, the registry, the real core, or the desktop.
use lively_common::identity::{Identity, identity_beside};
use std::{
    io,
    path::{Path, PathBuf},
};

pub const APP_ID: &str = "{E3E43E1B-DEC8-44BF-84A6-243DBA3F2CB1}";
const RUST_APP_ID: &str = "{A68C1F48-B5AB-4A8E-82B9-4BF076D186F9}";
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

fn find_install(
    identity: Identity,
    mut read: impl FnMut(Hive, View, &str, &str) -> Option<PathBuf>,
    is_file: impl Fn(&Path) -> bool,
) -> Option<PathBuf> {
    // Inno expands the doubled opening brace in AppId and keeps both closing
    // braces. Also accept the upstream GUID's conventional one-brace key.
    let ids = [
        (RUST_APP_ID, "}"),
        (RUST_APP_ID, ""),
        (APP_ID, "}"),
        (APP_ID, ""),
    ];
    let start = if identity == Identity::Upstream { 2 } else { 0 };
    ids[start..].iter().find_map(|(id, suffix)| {
        let key = format!(r"SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\{id}{suffix}_is1");
        INSTALL_LOOKUP_ORDER.into_iter().find_map(|(hive, view)| {
            let directory = read(hive, view, &key, INSTALL_VALUE)?;
            let executable = directory.join("Lively.exe");
            (directory.is_absolute() && is_file(&executable)).then_some(executable)
        })
    })
}

/// One `REG_SZ` value, read only. `RegGetValueW` opens and closes the key itself.
fn read_registry_path(hive: Hive, view: View, key: &str, value: &str) -> Option<PathBuf> {
    use std::ffi::OsString;
    use std::os::windows::ffi::OsStringExt;
    use windows::{Win32::System::Registry::*, core::HSTRING};
    let mut buffer = vec![0u16; 32768];
    let key = HSTRING::from(key);
    let value = HSTRING::from(value);
    let hive = match hive {
        Hive::CurrentUser => HKEY_CURRENT_USER,
        Hive::LocalMachine => HKEY_LOCAL_MACHINE,
    };
    let flags = RRF_RT_REG_SZ
        | match view {
            View::X64 => RRF_SUBKEY_WOW6464KEY,
            View::X86 => RRF_SUBKEY_WOW6432KEY,
        };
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
    Some(PathBuf::from(OsString::from_wide(&buffer[..end])))
}

fn installed_executable(identity: Identity) -> Option<PathBuf> {
    find_install(identity, read_registry_path, Path::is_file)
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

/// Prefer the package this stub came from. A standalone copy without a marker
/// checks the side-by-side installer first, then the upstream installer.
pub fn desktop_executable(stub: &Path) -> io::Result<Option<PathBuf>> {
    resolve_executable(stub, installed_executable)
}

fn resolve_executable(
    stub: &Path,
    lookup: impl FnOnce(Identity) -> Option<PathBuf>,
) -> io::Result<Option<PathBuf>> {
    let Some(directory) = stub.parent() else {
        return Ok(None);
    };
    let identity = identity_beside(directory)?;
    let sibling = directory.join("Lively.exe");
    if sibling.is_file() {
        Ok(Some(sibling))
    } else {
        Ok(lookup(identity))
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
        let keys = [
            r"SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\{A68C1F48-B5AB-4A8E-82B9-4BF076D186F9}}_is1",
            r"SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\{A68C1F48-B5AB-4A8E-82B9-4BF076D186F9}_is1",
            r"SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\{E3E43E1B-DEC8-44BF-84A6-243DBA3F2CB1}}_is1",
            r"SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\{E3E43E1B-DEC8-44BF-84A6-243DBA3F2CB1}_is1",
        ];
        let order: Vec<_> = keys
            .into_iter()
            .flat_map(|key| {
                [
                    (Hive::CurrentUser, View::X64, key),
                    (Hive::LocalMachine, View::X64, key),
                    (Hive::CurrentUser, View::X86, key),
                    (Hive::LocalMachine, View::X86, key),
                ]
            })
            .collect();
        for found_index in 0..=order.len() {
            let mut calls = Vec::new();
            let directory = PathBuf::from(r"C:\isolated");
            let executable = directory.join("Lively.exe");
            let result = find_install(
                Identity::Rust,
                |hive, view, key, value| {
                    assert_eq!(value, "Inno Setup: App Path");
                    calls.push((hive, view, key.to_owned()));
                    (order.get(found_index) == Some(&(hive, view, key))).then(|| directory.clone())
                },
                |path| path == executable,
            );
            let calls: Vec<_> = calls.iter().map(|(h, v, k)| (*h, *v, k.as_str())).collect();
            assert_eq!(calls, order[..(found_index + 1).min(order.len())]);
            assert_eq!(result, (found_index < order.len()).then_some(executable));
        }
        let result = find_install(
            Identity::Upstream,
            |hive, view, key, _| {
                assert_eq!((hive, view, key), order[8]);
                Some(PathBuf::from(r"C:\release"))
            },
            |path| path == Path::new(r"C:\release\Lively.exe"),
        );
        assert_eq!(result.as_deref(), Some(Path::new(r"C:\release\Lively.exe")));
    }

    /// The real reader, on a private key under HKCU (never the real uninstall
    /// key). Only `Software\Classes\CLSID` is redirected between the 64-bit and
    /// 32-bit view of HKCU, so the key lives there; only the value named
    /// `Inno Setup: App Path` is read.
    #[test]
    fn real_registry_reader_separates_the_two_views() {
        use windows::{Win32::System::Registry::*, core::HSTRING};
        let name = format!(
            "{{4C1E5A52-0000-4000-8000-{:012X}}}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
                & 0xFFFF_FFFF_FFFF
        );
        let key = format!(r"Software\Classes\CLSID\{name}");
        struct Cleanup(Vec<REG_SAM_FLAGS>, HSTRING);
        impl Drop for Cleanup {
            fn drop(&mut self) {
                for view in &self.0 {
                    let mut handle = HKEY::default();
                    // SAFETY: opens the private test key's parent for deletion of the key only.
                    unsafe {
                        if RegOpenKeyExW(
                            HKEY_CURRENT_USER,
                            windows::core::w!(r"Software\Classes\CLSID"),
                            None,
                            KEY_ALL_ACCESS | *view,
                            &mut handle,
                        )
                        .is_ok()
                        {
                            let _ = RegDeleteTreeW(handle, &self.1);
                            let _ = RegCloseKey(handle);
                        }
                    }
                }
            }
        }
        let name_h = HSTRING::from(name.as_str());
        let _cleanup = Cleanup(vec![KEY_WOW64_64KEY, KEY_WOW64_32KEY], name_h);
        let write = |view: REG_SAM_FLAGS, value: &str, data: &str| {
            let key = HSTRING::from(key.as_str());
            let value = HSTRING::from(value);
            let data: Vec<u16> = data.encode_utf16().chain([0]).collect();
            let mut handle = HKEY::default();
            // SAFETY: a private key under HKCU, a terminated UTF-16 value, and the
            // handle is closed right after.
            unsafe {
                RegCreateKeyExW(
                    HKEY_CURRENT_USER,
                    &key,
                    None,
                    None,
                    REG_OPTION_NON_VOLATILE,
                    KEY_SET_VALUE | view,
                    None,
                    &mut handle,
                    None,
                )
                .ok()
                .unwrap();
                RegSetValueExW(
                    handle,
                    &value,
                    None,
                    REG_SZ,
                    Some(std::slice::from_raw_parts(
                        data.as_ptr().cast::<u8>(),
                        data.len() * 2,
                    )),
                )
                .ok()
                .unwrap();
                let _ = RegCloseKey(handle);
            }
        };
        let read = |hive, view| read_registry_path(hive, view, &key, INSTALL_VALUE);
        assert_eq!(read(Hive::CurrentUser, View::X64), None);
        assert_eq!(read(Hive::CurrentUser, View::X86), None);
        write(KEY_WOW64_64KEY, "Other value", r"C:\wrong");
        assert_eq!(
            read(Hive::CurrentUser, View::X64),
            None,
            "other values are ignored"
        );
        write(KEY_WOW64_64KEY, INSTALL_VALUE, r"C:\sixty four");
        assert_eq!(
            read(Hive::CurrentUser, View::X64),
            Some(PathBuf::from(r"C:\sixty four"))
        );
        assert_eq!(read(Hive::CurrentUser, View::X86), None);
        assert_eq!(read(Hive::LocalMachine, View::X64), None);
        write(KEY_WOW64_32KEY, INSTALL_VALUE, r"C:\thirty two");
        assert_eq!(
            read(Hive::CurrentUser, View::X86),
            Some(PathBuf::from(r"C:\thirty two"))
        );
        assert_eq!(
            read(Hive::CurrentUser, View::X64),
            Some(PathBuf::from(r"C:\sixty four"))
        );
    }

    #[test]
    fn lookup_skips_relative_and_stale_registry_paths() {
        let mut calls = 0;
        let result = find_install(
            Identity::Rust,
            |_, _, _, _| {
                calls += 1;
                Some(PathBuf::from(match calls {
                    1 => "relative",
                    2 => r"C:\stale",
                    _ => r"C:\valid",
                }))
            },
            |path| path != Path::new(r"C:\stale\Lively.exe"),
        );
        assert_eq!(calls, 3);
        assert_eq!(result.as_deref(), Some(Path::new(r"C:\valid\Lively.exe")));
    }

    #[test]
    fn local_package_precedes_lookup_and_marker_controls_fallback() {
        let directory = std::env::temp_dir().join(format!(
            "lively-screensaver-package-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir(&directory).unwrap();
        struct Fixture(PathBuf);
        impl Drop for Fixture {
            fn drop(&mut self) {
                let _ = std::fs::remove_file(self.0.join("Lively.exe"));
                let _ = std::fs::remove_file(self.0.join("Lively.identity"));
                let _ = std::fs::remove_dir(&self.0);
            }
        }
        let fixture = Fixture(directory);
        let stub = fixture.0.join("Lively.scr");
        let sibling = fixture.0.join("Lively.exe");
        let marker = fixture.0.join("Lively.identity");
        let registry = PathBuf::from(r"C:\installed\Lively.exe");
        assert_eq!(
            resolve_executable(&stub, |identity| {
                assert_eq!(identity, Identity::Rust);
                Some(registry.clone())
            })
            .unwrap(),
            Some(registry.clone())
        );
        std::fs::write(&marker, b"upstream\r\n").unwrap();
        assert_eq!(
            resolve_executable(&stub, |identity| {
                assert_eq!(identity, Identity::Upstream);
                Some(registry.clone())
            })
            .unwrap(),
            Some(registry)
        );
        std::fs::write(&sibling, b"never launched").unwrap();
        assert_eq!(
            resolve_executable(&stub, |_| panic!("lookup bypassed sibling")).unwrap(),
            Some(sibling)
        );
        std::fs::write(&marker, b"unexpected").unwrap();
        assert_eq!(
            resolve_executable(&stub, |_| panic!("invalid marker allowed lookup"))
                .unwrap_err()
                .kind(),
            io::ErrorKind::InvalidData
        );
    }
}
