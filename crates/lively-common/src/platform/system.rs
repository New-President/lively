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
/// Pure battery-state decision from Windows `SYSTEM_POWER_STATUS` (`PowerUtil.cs:25-27`).
/// Returns `true` only when `ACLineStatus` is `Offline` (`0`), matching upstream
/// `PowerUtil.GetACPowerStatus() == ACLineStatus.Offline`. `Online` (`1`), `Unknown` (`255`),
/// and API failures (`None`) all count as AC power (`false`).
pub fn is_on_battery_status(status: Option<SYSTEM_POWER_STATUS>) -> bool {
    status.is_some_and(|s| s.ACLineStatus == 0)
}
/// Whether this machine is currently running on battery power (`PowerUtil.GetACPowerStatus`).
pub fn is_on_battery() -> bool {
    is_on_battery_status(power_status().ok())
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
    windows_theme_with(|| {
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
        (status, value)
    })
}
fn windows_theme_with(read: impl FnOnce() -> (WIN32_ERROR, u32)) -> AppTheme {
    let (status, value) = read();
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
    package_name_with(|size, buffer| {
        let ptr = buffer.map(|buf| PWSTR(buf.as_mut_ptr()));
        // SAFETY: `ptr` is either None for a size query or points to `*size` writable UTF-16 units.
        unsafe {
            if family {
                GetCurrentPackageFamilyName(size, ptr)
            } else {
                GetCurrentPackageFullName(size, ptr)
            }
        }
    })
}
fn package_name_with(
    mut call: impl FnMut(&mut u32, Option<&mut [u16]>) -> WIN32_ERROR,
) -> Result<Option<String>> {
    let mut size = 0;
    let status = call(&mut size, None);
    if status == APPMODEL_ERROR_NO_PACKAGE {
        return Ok(None);
    }
    if status != ERROR_INSUFFICIENT_BUFFER {
        status.ok()?;
    }
    let mut buffer = vec![0u16; size as usize];
    call(&mut size, Some(&mut buffer)).ok()?;
    Ok(Some(String::from_utf16_lossy(
        &buffer[..size.saturating_sub(1) as usize],
    )))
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
    validate_and_resolve_path_with(path, package_full_name()?.is_some())
}
fn validate_and_resolve_path_with(path: &Path, packaged: bool) -> Result<PathBuf> {
    if packaged {
        let resolved = path.canonicalize()?;
        // Upstream strips Windows' `\\?\` prefix (`PackageUtil.cs:111-113`).
        Ok(resolved
            .to_str()
            .and_then(|s| s.strip_prefix(r"\\?\"))
            .filter(|s| !s.starts_with(r"UNC\"))
            .map(PathBuf::from)
            .unwrap_or(resolved))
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    // PARITY: THEME-04 (missing AppsUseLightTheme -> Light, >0 -> Light, 0 -> Dark, read error -> Dark).
    fn windows_theme_maps_registry_status_and_value() {
        assert_eq!(
            windows_theme_with(|| (ERROR_FILE_NOT_FOUND, 0)),
            AppTheme::Light
        );
        assert_eq!(windows_theme_with(|| (ERROR_SUCCESS, 1)), AppTheme::Light);
        assert_eq!(windows_theme_with(|| (ERROR_SUCCESS, 2)), AppTheme::Light);
        assert_eq!(windows_theme_with(|| (ERROR_SUCCESS, 0)), AppTheme::Dark);
        assert_eq!(
            windows_theme_with(|| (ERROR_ACCESS_DENIED, 1)),
            AppTheme::Dark
        );
        assert_eq!(
            windows_theme_with(|| (ERROR_UNSUPPORTED_TYPE, 1)),
            AppTheme::Dark
        );
    }

    #[test]
    // PARITY: PKG-01 (APPMODEL_ERROR_NO_PACKAGE -> unpackaged; ERROR_INSUFFICIENT_BUFFER + ERROR_SUCCESS -> packaged; other error -> Err).
    fn package_identity_follows_win32_result_codes() {
        let unpackaged = package_name_with(|_, _| APPMODEL_ERROR_NO_PACKAGE).unwrap();
        assert_eq!(unpackaged, None);

        let expected = "12030rocksdanister.LivelyWallpaper_2.2.1.0_x64__97hta09mmv6hy";
        let utf16: Vec<u16> = expected.encode_utf16().chain(Some(0)).collect();
        let mut calls = 0u32;
        let packaged = package_name_with(|size, buffer| {
            calls += 1;
            match buffer {
                None => {
                    *size = utf16.len() as u32;
                    ERROR_INSUFFICIENT_BUFFER
                }
                Some(buf) => {
                    assert_eq!(buf.len(), utf16.len());
                    buf.copy_from_slice(&utf16);
                    *size = utf16.len() as u32;
                    ERROR_SUCCESS
                }
            }
        })
        .unwrap();
        assert_eq!(calls, 2);
        assert_eq!(packaged.as_deref(), Some(expected));

        let err = package_name_with(|_, _| ERROR_ACCESS_DENIED).unwrap_err();
        assert!(matches!(err, Error::Windows(_)));
    }

    #[test]
    // PARITY: PAUSE-07 (battery state from SYSTEM_POWER_STATUS matching PowerUtil.cs:25-27).
    fn battery_state_handles_online_offline_unknown_desktop_and_failure() {
        let sps = |ac: u8, battery: u8| {
            Some(SYSTEM_POWER_STATUS {
                ACLineStatus: ac,
                BatteryFlag: battery,
                ..Default::default()
            })
        };
        // Running on battery (Offline = 0): upstream ignores BatteryFlag (including NoSystemBattery = 128).
        for flag in [0u8, 1, 2, 4, 128, 255] {
            assert!(is_on_battery_status(sps(0, flag)), "ac=0 flag={flag}");
        }
        // Plugged in / charging (Online = 1).
        for flag in [0u8, 1, 8, 128, 255] {
            assert!(!is_on_battery_status(sps(1, flag)), "ac=1 flag={flag}");
        }
        // Unknown AC line status (255), including unknown battery or no battery.
        for flag in [0u8, 1, 128, 255] {
            assert!(!is_on_battery_status(sps(255, flag)), "ac=255 flag={flag}");
        }
        // GetSystemPowerStatus failure defaults to Online (not on battery), matching PowerUtil.cs:27.
        assert!(!is_on_battery_status(None));
        // Live read succeeds without panicking.
        let _ = is_on_battery();
    }

    #[test]
    // PARITY: PKG-04 (packaged branch resolves reparse/virtualized paths to a fake package root without `\\?\`).
    fn validate_and_resolve_path_handles_packaged_junction_and_missing() {
        let tmp = tempfile::tempdir().unwrap();
        let pkg_dir = tmp
            .path()
            .join("Packages")
            .join("12030fixture.LivelyWallpaper_97hta09mmv6hy")
            .join("LocalCache")
            .join("Local")
            .join("Lively Wallpaper");
        let real_screenshots = pkg_dir.join("Screenshots");
        std::fs::create_dir_all(&real_screenshots).unwrap();
        let real_file = real_screenshots.join("shot.jpg");
        std::fs::write(&real_file, b"img").unwrap();

        // Directory junction simulates MSIX LocalCache virtualization without elevation.
        let virtual_root = tmp.path().join("virtual");
        std::fs::create_dir_all(&virtual_root).unwrap();
        let virtual_dir = virtual_root.join("Lively Wallpaper");
        let status = std::process::Command::new("cmd")
            .args(["/C", "mklink", "/J"])
            .arg(&virtual_dir)
            .arg(&pkg_dir)
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status()
            .unwrap();
        assert!(status.success(), "mklink /J failed");

        let virtual_file = virtual_dir.join("Screenshots").join("shot.jpg");
        // Unpackaged: returns the input path spelling as-is.
        assert_eq!(
            validate_and_resolve_path_with(&virtual_file, false).unwrap(),
            virtual_file
        );

        // Packaged: resolves through the junction to the real package root, stripping `\\?\`.
        let resolved_file = validate_and_resolve_path_with(&virtual_file, true).unwrap();
        let resolved_dir = validate_and_resolve_path_with(&virtual_dir, true).unwrap();
        let expected_file = real_file.canonicalize().unwrap();
        let expected_file = PathBuf::from(
            expected_file
                .to_str()
                .unwrap()
                .strip_prefix(r"\\?\")
                .unwrap(),
        );
        let expected_dir = pkg_dir.canonicalize().unwrap();
        let expected_dir = PathBuf::from(
            expected_dir
                .to_str()
                .unwrap()
                .strip_prefix(r"\\?\")
                .unwrap(),
        );
        assert_eq!(resolved_file, expected_file);
        assert_eq!(resolved_dir, expected_dir);
        assert!(
            !resolved_file.to_string_lossy().starts_with(r"\\?\"),
            "verbatim prefix must be stripped: {resolved_file:?}"
        );

        // Missing file fails with NotFound in both packaged and unpackaged modes.
        let missing = virtual_dir.join("Screenshots").join("absent.jpg");
        for packaged in [false, true] {
            let err = validate_and_resolve_path_with(&missing, packaged).unwrap_err();
            assert!(
                matches!(err, Error::Io(ref io) if io.kind() == std::io::ErrorKind::NotFound),
                "packaged={packaged}: {err:?}"
            );
        }
    }
}
