//! DPI, power, package and process adapters.
use crate::{Error, Result};
use lively_models::{AppTheme, ApplicationModel};
use std::{
    path::{Path, PathBuf},
    sync::atomic::{AtomicBool, Ordering},
    time::{Duration, Instant},
};
use windows::{
    Win32::{
        Foundation::*,
        Graphics::Gdi::HMONITOR,
        Storage::Packaging::Appx::*,
        System::{Power::*, Registry::*, Threading::*},
        UI::HiDpi::*,
    },
    core::{PWSTR, w},
};
/// Query power without replacing API failures with fabricated AC/battery values.
pub fn power_status() -> Result<SYSTEM_POWER_STATUS> {
    let mut status = SYSTEM_POWER_STATUS::default();
    // SAFETY: status is writable and correctly sized.
    unsafe {
        GetSystemPowerStatus(&mut status)?;
    }
    Ok(status)
}
/// Read the DPI awareness of the calling thread.
pub fn thread_dpi_awareness() -> DPI_AWARENESS {
    // SAFETY: Both APIs inspect only the calling thread.
    unsafe { GetAwarenessFromDpiAwarenessContext(GetThreadDpiAwarenessContext()) }
}
/// Read window scaling only in a per-monitor-aware thread.
pub fn window_scale(hwnd: HWND) -> Option<f64> {
    if thread_dpi_awareness() != DPI_AWARENESS_PER_MONITOR_AWARE {
        return None;
    }
    // SAFETY: GetDpiForWindow accepts an arbitrary borrowed HWND and returns zero on failure.
    let dpi = unsafe { GetDpiForWindow(hwnd) };
    (dpi != 0).then(|| f64::from(dpi) / 96.)
}
/// Read effective monitor scaling only in a per-monitor-aware thread.
pub fn display_scale(monitor: HMONITOR) -> Result<Option<f64>> {
    if thread_dpi_awareness() != DPI_AWARENESS_PER_MONITOR_AWARE {
        return Ok(None);
    }
    let (mut x, mut y) = (0, 0);
    // SAFETY: Both output pointers are writable; monitor is borrowed, never freed here.
    unsafe {
        GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut x, &mut y)?;
    }
    Ok(Some(f64::from(x) / 96.))
}
/// Read AppsUseLightTheme without modifying the registry.
pub fn windows_theme() -> AppTheme {
    let mut value = 0u32;
    let mut size = 4;
    // SAFETY: RegGetValueW copies a DWORD into value; HKEY_CURRENT_USER is predefined.
    let status = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            w!("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize"),
            w!("AppsUseLightTheme"),
            RRF_RT_REG_DWORD,
            None,
            Some((&mut value as *mut u32).cast()),
            Some(&mut size),
        )
    };
    let value = if status == ERROR_FILE_NOT_FOUND {
        Ok(None)
    } else if status.ok().is_ok() {
        Ok(Some(value))
    } else {
        Err(())
    };
    crate::theme::from_registry(value)
}
/// Return package identity, distinguishing unpackaged from unexpected API failures.
pub fn package_full_name() -> Result<Option<String>> {
    package_name(false)
}
/// Read the package family identity, or None for unpackaged processes.
pub fn package_family_name() -> Result<Option<String>> {
    package_name(true)
}
fn package_name(family: bool) -> Result<Option<String>> {
    let mut size = 0;
    // SAFETY: The initial call requests the buffer size, the second has that many UTF-16 units.
    unsafe {
        let call = |size: &mut u32, buffer: Option<PWSTR>| {
            if family {
                GetCurrentPackageFamilyName(size, buffer)
            } else {
                GetCurrentPackageFullName(size, buffer)
            }
        };
        let status = call(&mut size, None);
        if status == APPMODEL_ERROR_NO_PACKAGE {
            return Ok(None);
        }
        if status != ERROR_INSUFFICIENT_BUFFER {
            status.ok()?;
        }
        let mut buffer = vec![0u16; size as usize];
        call(&mut size, Some(PWSTR(buffer.as_mut_ptr()))).ok()?;
        Ok(Some(String::from_utf16_lossy(
            &buffer[..size.saturating_sub(1) as usize],
        )))
    }
}
/// Resolve the packaged LocalCache path below the supplied local-data root.
pub fn packaged_local_app_data(local: &Path) -> Result<PathBuf> {
    let name = package_family_name()?.ok_or_else(|| Error::InvalidInput("not packaged".into()))?;
    Ok(local
        .join("Packages")
        .join(name)
        .join("LocalCache/Local/Lively Wallpaper"))
}
/// Resolve filesystem virtualization; canonicalize handles Windows reparse points correctly.
pub fn validate_and_resolve_path(path: &Path) -> Result<PathBuf> {
    if package_full_name()?.is_some() {
        Ok(path.canonicalize()?)
    } else if path.exists() {
        Ok(path.into())
    } else {
        Err(std::io::Error::new(std::io::ErrorKind::NotFound, "path not found").into())
    }
}
struct OwnedProcess(HANDLE);
impl Drop for OwnedProcess {
    fn drop(&mut self) {
        // SAFETY: OpenProcess returned this owned, valid handle; no other owner closes it.
        unsafe {
            let _ = CloseHandle(self.0);
        }
    }
}
/// Query an executable path with limited process access and build its model.
pub fn application_from_pid(pid: u32) -> Result<ApplicationModel> {
    // SAFETY: Query-only access; OwnedProcess closes the resulting handle.
    let process =
        OwnedProcess(unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid)? });
    let mut path = vec![0u16; 32768];
    let mut size = path.len() as u32;
    // SAFETY: The output buffer holds size UTF-16 units; process stays alive during the call.
    unsafe {
        QueryFullProcessImageNameW(
            process.0,
            PROCESS_NAME_WIN32,
            PWSTR(path.as_mut_ptr()),
            &mut size,
        )?;
    }
    let path = PathBuf::from(String::from_utf16_lossy(&path[..size as usize]));
    Ok(crate::factories::ApplicationsFactory::create_app(&path))
}
/// Wait with an actual deadline and cancellation; never blocks indefinitely in WaitForInputIdle.
pub fn wait_for_process_window(
    pid: u32,
    timeout: Duration,
    cancel: &AtomicBool,
) -> Result<Option<HWND>> {
    let deadline = Instant::now() + timeout;
    loop {
        if cancel.load(Ordering::Relaxed) {
            return Err(Error::Cancelled);
        }
        let found = super::native_window::process_window(pid)?;
        if found.is_some() {
            return Ok(found);
        }
        if Instant::now() >= deadline {
            return Ok(None);
        }
        std::thread::sleep(Duration::from_millis(10));
    }
}

/// Open an explicit filesystem location in Explorer, selecting it when it is a file.
pub fn open_folder(path: &Path) -> Result<()> {
    if !path.exists() {
        return Err(std::io::Error::new(std::io::ErrorKind::NotFound, "path not found").into());
    }
    let mut command = std::process::Command::new("explorer.exe");
    if path.is_file() {
        command.arg(format!("/select,{}", path.to_string_lossy()));
    } else {
        command.arg(path);
    }
    command.spawn()?;
    Ok(())
}

/// SHA-256 using the Windows CNG provider, streamed in bounded chunks.
pub fn checksum_sha256(path: &Path) -> Result<String> {
    use std::io::Read;
    use windows::{Win32::Security::Cryptography::*, core::PCWSTR};
    struct Algorithm(BCRYPT_ALG_HANDLE);
    impl Drop for Algorithm {
        fn drop(&mut self) {
            // SAFETY: This guard exclusively owns the handle returned by BCryptOpenAlgorithmProvider.
            unsafe {
                let _ = BCryptCloseAlgorithmProvider(self.0, 0);
            }
        }
    }
    struct Hash(BCRYPT_HASH_HANDLE);
    impl Drop for Hash {
        fn drop(&mut self) {
            // SAFETY: This hash is destroyed before its provider; BCrypt allocated its object buffer.
            unsafe {
                let _ = BCryptDestroyHash(self.0);
            }
        }
    }
    let mut handle = BCRYPT_ALG_HANDLE::default();
    // SAFETY: handle is writable; the algorithm name is a static null-terminated string.
    unsafe {
        BCryptOpenAlgorithmProvider(
            &mut handle,
            BCRYPT_SHA256_ALGORITHM,
            PCWSTR::null(),
            BCRYPT_OPEN_ALGORITHM_PROVIDER_FLAGS(0),
        )
        .ok()?;
    }
    let provider = Algorithm(handle);
    let mut handle = BCRYPT_HASH_HANDLE::default();
    // SAFETY: provider remains alive until after the hash guard, and CNG allocates its own object buffer.
    unsafe {
        BCryptCreateHash(provider.0, &mut handle, None, None, 0).ok()?;
    }
    let hash = Hash(handle);
    let mut file = std::fs::File::open(path)?;
    let mut buffer = [0u8; 16384];
    loop {
        let n = file.read(&mut buffer)?;
        if n == 0 {
            break;
        }
        // SAFETY: hash is live and the input slice remains valid for the synchronous call.
        unsafe {
            BCryptHashData(hash.0, &buffer[..n], 0).ok()?;
        }
    }
    let mut digest = [0u8; 32];
    // SAFETY: SHA-256 produces exactly 32 bytes; digest is writable and appropriately sized.
    unsafe {
        BCryptFinishHash(hash.0, &mut digest, 0).ok()?;
    }
    Ok(digest.iter().map(|b| format!("{b:02x}")).collect())
}

/// Single non-blocking poll for a process-owned program or game window (`ProcessExtensions.cs`).
/// Godot lookup matches class `"Engine"` owned by `pid` (fixing upstream's global search).
/// Legacy Unity configuration dialogs containing a `"Play!"` button are clicked once (posted, so a
/// hung dialog cannot block the caller) and skipped so the subsequent game window is returned.
pub fn probe_process_or_game_window(
    pid: u32,
    kind: lively_models::WallpaperType,
    dismissed_dialog: &mut Option<HWND>,
) -> Result<Option<HWND>> {
    use windows::{
        Win32::UI::WindowsAndMessaging::*,
        core::{BOOL, w},
    };

    unsafe extern "system" fn collect_for_pid(hwnd: HWND, param: LPARAM) -> BOOL {
        // SAFETY: `EnumWindows` is synchronous and `param` points to our local `(u32, Vec<HWND>)`.
        let context = unsafe { &mut *(param.0 as *mut (u32, Vec<HWND>)) };
        if super::native_window::window_pid(hwnd) == context.0 {
            context.1.push(hwnd);
        }
        BOOL(1)
    }

    let mut context = (pid, Vec::<HWND>::new());
    // SAFETY: `context` stays alive for the synchronous `EnumWindows` call.
    unsafe {
        EnumWindows(
            Some(collect_for_pid),
            LPARAM(&mut context as *mut _ as isize),
        )?;
    }

    for hwnd in context.1 {
        if Some(hwnd) == *dismissed_dialog {
            continue;
        }
        if kind == lively_models::WallpaperType::godot {
            if super::native_window::has_class(hwnd, "Engine") {
                return Ok(Some(hwnd));
            }
            continue;
        }
        // SAFETY: read-only visibility query on a borrowed HWND.
        if !unsafe { IsWindowVisible(hwnd).as_bool() } {
            continue;
        }
        // SAFETY: constant class/title strings and borrowed HWND.
        let play = unsafe { FindWindowExW(Some(hwnd), None, w!("Button"), w!("Play!")) }.ok();
        if let Some(button) = play {
            // The click is posted, never sent: the caller polls on a single-threaded runtime and a
            // game that hangs in its click handler must not block it. The dialog is remembered so
            // it is neither clicked again nor returned as the game window while it closes.
            // SAFETY: BM_CLICK carries no pointers; it targets only the process-owned dialog.
            if unsafe { PostMessageW(Some(button), BM_CLICK, WPARAM(0), LPARAM(0)) }.is_ok() {
                *dismissed_dialog = Some(hwnd);
            }
            return Ok(None);
        }
        return Ok(Some(hwnd));
    }
    Ok(None)
}

/// Wait for a process-owned game window, handling Godot and legacy Unity's Play dialog.
/// Godot lookup verifies the PID, fixing upstream's global Engine-class search.
pub fn wait_for_process_or_game_window(
    pid: u32,
    kind: lively_models::WallpaperType,
    timeout: Duration,
    cancel: &AtomicBool,
) -> Result<Option<HWND>> {
    let deadline = Instant::now() + timeout;
    let mut dismissed_dialog = None;
    loop {
        if cancel.load(Ordering::Relaxed) {
            return Err(Error::Cancelled);
        }
        if let Some(hwnd) = probe_process_or_game_window(pid, kind, &mut dismissed_dialog)? {
            return Ok(Some(hwnd));
        }
        if Instant::now() >= deadline {
            return Ok(None);
        }
        std::thread::sleep(Duration::from_millis(10));
    }
}
