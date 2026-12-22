//! The Windows calls. Every failure means "nothing to start": a screensaver has nobody to tell.
use crate::{
    APP_USER_MODEL_ID, Hive, INSTALL_VALUE, Marker, Mode, Text, View, find_app, is_lock_process,
    parse, words,
};
use core::{ffi::c_void, ptr};
use windows_sys::{
    Win32::{
        Foundation::{
            CloseHandle, ERROR_FILE_NOT_FOUND, ERROR_SUCCESS, GENERIC_READ, GetLastError, HANDLE,
            INVALID_HANDLE_VALUE, LocalFree,
        },
        Security::{
            Authorization::ConvertSidToStringSidW, GetTokenInformation, TOKEN_QUERY, TOKEN_USER,
            TokenUser,
        },
        Storage::FileSystem::{
            CreateFileW, FILE_ATTRIBUTE_DIRECTORY, FILE_SHARE_READ, GetFileAttributesW,
            INVALID_FILE_ATTRIBUTES, OPEN_EXISTING, ReadFile,
        },
        System::{
            Com::{
                CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx,
            },
            Environment::GetCommandLineW,
            LibraryLoader::GetModuleFileNameW,
            Pipes::WaitNamedPipeW,
            Registry::{
                HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, RRF_RT_REG_SZ, RRF_SUBKEY_WOW6432KEY,
                RRF_SUBKEY_WOW6464KEY, RegGetValueW,
            },
            RemoteDesktop::ProcessIdToSessionId,
            Threading::{
                CREATE_NO_WINDOW, CreateProcessW, GetCurrentProcess, GetCurrentProcessId,
                OpenProcess, OpenProcessToken, PROCESS_INFORMATION,
                PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW, STARTUPINFOW,
            },
        },
        UI::WindowsAndMessaging::{GetForegroundWindow, GetWindowThreadProcessId},
    },
    core::GUID,
};

pub fn run() {
    let mode = parse(arguments());
    if mode == Mode::Ignore || foreground_is_locked() {
        return;
    }
    let running = core_is_running();
    let Some(words) = words(mode, running) else {
        return;
    };
    let Some(directory) = own_path().and_then(|path| path.parent()) else {
        return;
    };
    let marker = marker_in(&directory);
    match find_app(&directory, marker, installed_path, is_file) {
        Some(app) => start(&app, &words),
        // The Store package cannot be started in full-screen mode from here: Windows does not
        // run a screensaver on the session's desktop.
        None if running && marker != Marker::Invalid => activate_package(&words),
        None => {}
    }
}

/// The command line after the program name.
fn arguments() -> &'static [u16] {
    // SAFETY: the process's own command line is zero-terminated and never freed or changed.
    let line = unsafe {
        let start = GetCommandLineW();
        core::slice::from_raw_parts(start, length(start))
    };
    let quote = u16::from(b'"');
    let end = match line.split_first() {
        Some((first, rest)) if *first == quote => rest
            .iter()
            .position(|unit| *unit == quote)
            .map(|end| end + 2),
        _ => line.iter().position(|unit| *unit == u16::from(b' ')),
    };
    end.and_then(|end| line.get(end..)).unwrap_or_default()
}

/// # Safety
/// `text` must point to zero-terminated UTF-16.
unsafe fn length(text: *const u16) -> usize {
    let mut length = 0;
    // SAFETY: the caller promises a zero, and nothing after it is read.
    while unsafe { *text.add(length) } != 0 {
        length += 1;
    }
    length
}

fn own_path() -> Option<Text> {
    // SAFETY: the buffer has the given capacity.
    Text::filled(|buffer, capacity| unsafe {
        Some(GetModuleFileNameW(ptr::null_mut(), buffer, capacity) as usize)
    })
}

/// The lock screen shows its own window, on which other programs cannot draw.
fn foreground_is_locked() -> bool {
    let mut id = 0;
    // SAFETY: queries a borrowed window and writes one number.
    unsafe { GetWindowThreadProcessId(GetForegroundWindow(), &mut id) };
    // SAFETY: the process handle is closed below.
    let process = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, id) };
    if process.is_null() {
        return false;
    }
    let path = Text::filled(|buffer, mut capacity| {
        // SAFETY: the buffer has the given capacity; the length is written back.
        let read = unsafe { QueryFullProcessImageNameW(process, 0, buffer, &mut capacity) };
        (read != 0).then_some(capacity as usize)
    });
    // SAFETY: opened above and not used again.
    unsafe { CloseHandle(process) };
    path.is_some_and(|path| is_lock_process(path.units()))
}

/// The core owns a pipe named after its user and session, see `lively_ipc::default_pipe_name`.
fn core_is_running() -> bool {
    let Some(name) = pipe_name() else {
        return false;
    };
    /// Answer at once, whether or not the pipe is busy.
    const NO_WAIT: u32 = 1;
    // SAFETY: the name is zero-terminated.
    unsafe { WaitNamedPipeW(name.as_ptr(), NO_WAIT) != 0 || GetLastError() != ERROR_FILE_NOT_FOUND }
}

fn pipe_name() -> Option<Text> {
    let mut name = Text::default();
    name.push(r"\\.\pipe\Grpc_LIVELY-RS:");
    let mut session = 0;
    // SAFETY: every handle and allocation is released once; the token buffer is aligned for the
    // structure Windows writes at its start and outlives the identifier inside it.
    unsafe {
        let mut token: HANDLE = ptr::null_mut();
        if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) == 0 {
            return None;
        }
        // A `TOKEN_USER` and the longest identifier (68 bytes).
        let mut buffer = [0_u64; 16];
        let mut size = size_of_val(&buffer) as u32;
        let read = GetTokenInformation(
            token,
            TokenUser,
            buffer.as_mut_ptr().cast(),
            size,
            &mut size,
        );
        CloseHandle(token);
        let mut user = ptr::null_mut();
        if read == 0
            || ConvertSidToStringSidW((*buffer.as_ptr().cast::<TOKEN_USER>()).User.Sid, &mut user)
                == 0
        {
            return None;
        }
        name.push_units(core::slice::from_raw_parts(user, length(user)));
        LocalFree(user.cast());
        if ProcessIdToSessionId(GetCurrentProcessId(), &mut session) == 0 {
            return None;
        }
    }
    name.push(":");
    name.push_number(session.into());
    Some(name)
}

/// The same rule as `lively_common::identity::identity_beside`.
fn marker_in(directory: &Text) -> Marker {
    let path = directory.join("Lively.identity");
    let mut content = [0_u8; 64];
    let mut size = 0;
    // SAFETY: the path is zero-terminated, the buffer has the given size and the handle is
    // closed once.
    let read = unsafe {
        let file = CreateFileW(
            path.as_ptr(),
            GENERIC_READ,
            FILE_SHARE_READ,
            ptr::null(),
            OPEN_EXISTING,
            0,
            ptr::null_mut(),
        );
        if file == INVALID_HANDLE_VALUE {
            return if GetLastError() == ERROR_FILE_NOT_FOUND {
                Marker::Missing
            } else {
                Marker::Invalid
            };
        }
        let read = ReadFile(
            file,
            content.as_mut_ptr(),
            content.len() as u32,
            &mut size,
            ptr::null_mut(),
        );
        CloseHandle(file);
        read
    };
    let content = content.get(..size as usize).unwrap_or_default();
    if read != 0 && content.trim_ascii() == b"upstream" {
        Marker::Upstream
    } else {
        Marker::Invalid
    }
}

fn is_file(path: &Text) -> bool {
    // SAFETY: the path is zero-terminated.
    let attributes = unsafe { GetFileAttributesW(path.as_ptr()) };
    attributes != INVALID_FILE_ATTRIBUTES && attributes & FILE_ATTRIBUTE_DIRECTORY == 0
}

/// The directory Setup recorded under this uninstall key.
fn installed_path(hive: Hive, view: View, key: &Text) -> Option<Text> {
    let hive = match hive {
        Hive::CurrentUser => HKEY_CURRENT_USER,
        Hive::LocalMachine => HKEY_LOCAL_MACHINE,
    };
    let view = match view {
        View::X64 => RRF_SUBKEY_WOW6464KEY,
        View::X86 => RRF_SUBKEY_WOW6432KEY,
    };
    let mut value = Text::default();
    value.push(INSTALL_VALUE);
    Text::filled(|buffer, capacity| {
        let mut bytes = capacity * 2;
        // SAFETY: a fixed hive, zero-terminated names, and a buffer of `bytes` bytes. Windows
        // opens and closes the key itself and always ends the text with a zero.
        unsafe {
            let status = RegGetValueW(
                hive,
                key.as_ptr(),
                value.as_ptr(),
                RRF_RT_REG_SZ | view,
                ptr::null_mut(),
                buffer.cast(),
                &mut bytes,
            );
            (status == ERROR_SUCCESS).then(|| length(buffer))
        }
    })
}

fn start(app: &Text, words: &Text) {
    let mut line = Text::default();
    line.push("\"");
    line.push_units(app.units());
    line.push("\" ");
    line.push_units(words.units());
    if line.units().is_empty() {
        return;
    }
    // SAFETY: zeroed structures are valid for both types; the names are zero-terminated, the
    // command line is this function's own copy, and both returned handles are closed.
    unsafe {
        let mut startup: STARTUPINFOW = core::mem::zeroed();
        startup.cb = size_of::<STARTUPINFOW>() as u32;
        let mut process: PROCESS_INFORMATION = core::mem::zeroed();
        if CreateProcessW(
            app.as_ptr(),
            line.as_mut_ptr(),
            ptr::null(),
            ptr::null(),
            0,
            CREATE_NO_WINDOW,
            ptr::null(),
            ptr::null(),
            &startup,
            &mut process,
        ) != 0
        {
            CloseHandle(process.hThread);
            CloseHandle(process.hProcess);
        }
    }
}

/// `IApplicationActivationManager` up to the one method used.
#[repr(C)]
struct ActivationManager {
    query_interface: usize,
    add_reference: usize,
    release: unsafe extern "system" fn(*mut c_void) -> u32,
    activate_application: unsafe extern "system" fn(
        this: *mut c_void,
        app: *const u16,
        arguments: *const u16,
        options: i32,
        process: *mut u32,
    ) -> i32,
}

fn activate_package(words: &Text) {
    const CLASS: GUID = GUID::from_u128(0x45BA127D_10A8_46EA_8AB7_56EA9078943C);
    const INTERFACE: GUID = GUID::from_u128(0x2E941141_7F97_4756_BA1D_9DECDE894A3D);
    let mut app = Text::default();
    app.push(APP_USER_MODEL_ID);
    // SAFETY: a returned manager points to a table starting with the methods above and is
    // released once. The process ends right after, so COM is not shut down separately.
    unsafe {
        if CoInitializeEx(ptr::null(), COINIT_APARTMENTTHREADED as u32) < 0 {
            return;
        }
        let mut manager: *mut c_void = ptr::null_mut();
        if CoCreateInstance(
            &CLASS,
            ptr::null_mut(),
            CLSCTX_INPROC_SERVER,
            &INTERFACE,
            &mut manager,
        ) < 0
        {
            return;
        }
        let methods = *manager.cast::<*const ActivationManager>();
        let mut process = 0;
        ((*methods).activate_application)(manager, app.as_ptr(), words.as_ptr(), 0, &mut process);
        ((*methods).release)(manager);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use lively_common::identity::{Identity, identity_beside};
    use std::os::windows::ffi::OsStrExt;

    fn text(path: &std::path::Path) -> Text {
        let mut text = Text::default();
        text.push_units(&path.as_os_str().encode_wide().collect::<Vec<_>>());
        text
    }

    #[test]
    fn the_pipe_is_the_one_the_core_owns() {
        assert_eq!(
            pipe_name().unwrap().to_string(),
            lively_ipc::default_pipe_name().unwrap()
        );
    }

    #[test]
    fn the_marker_is_read_like_the_app_reads_it() {
        let folder = std::env::temp_dir().join(format!("lively-scr-marker-{}", std::process::id()));
        std::fs::create_dir(&folder).unwrap();
        let compare = || {
            let expected = match identity_beside(&folder) {
                Ok(Identity::Rust) => Marker::Missing,
                Ok(Identity::Upstream) => Marker::Upstream,
                Err(_) => Marker::Invalid,
            };
            assert_eq!(marker_in(&text(&folder)), expected);
            expected
        };
        let mut seen = vec![compare()];
        for content in ["upstream", " upstream\r\n", "", "Upstream", "upstream2"] {
            std::fs::write(folder.join("Lively.identity"), content).unwrap();
            seen.push(compare());
        }
        std::fs::remove_dir_all(&folder).unwrap();
        use Marker::{Invalid, Missing, Upstream};
        assert_eq!(
            seen,
            [Missing, Upstream, Upstream, Invalid, Invalid, Invalid]
        );
    }

    #[test]
    fn own_path_and_files() {
        let own = own_path().unwrap();
        assert_eq!(
            own.to_string(),
            std::env::current_exe().unwrap().to_str().unwrap()
        );
        assert!(is_file(&own));
        assert!(!is_file(&own.parent().unwrap()));
        assert!(!is_file(&own.join("missing")));
    }

    #[test]
    fn a_missing_uninstall_key_has_no_path() {
        let mut key = Text::default();
        key.push(r"SOFTWARE\Lively-No-Such-Key");
        assert!(installed_path(Hive::CurrentUser, View::X64, &key).is_none());
    }
}
