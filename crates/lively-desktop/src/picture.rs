//! IDesktopWallpaper adapter. Caller initializes COM on its core thread.
use lively_models::{WallpaperArrangement, WallpaperScaler};
use windows::{
    Win32::{System::Com::*, UI::Shell::*},
    core::{PCWSTR, PWSTR},
};
pub struct PictureWallpaper {
    desktop: IDesktopWallpaper,
}
impl PictureWallpaper {
    /// Reads only; creating this adapter does not change the desktop picture.
    pub fn new() -> windows::core::Result<Self> {
        // SAFETY: Caller owns the thread's COM apartment; the interface is reference counted.
        Ok(Self {
            // SAFETY: Caller owns this thread's COM apartment; the interface is reference counted.
            desktop: unsafe { CoCreateInstance(&DesktopWallpaper, None, CLSCTX_ALL)? },
        })
    }
    pub fn current(&self, device: &str) -> windows::core::Result<String> {
        let id = wide(device);
        // SAFETY: id is NUL terminated and lives through the synchronous call.
        let text = unsafe { self.desktop.GetWallpaper(PCWSTR(id.as_ptr()))? };
        let owned = ComString(text);
        // SAFETY: GetWallpaper returns an allocated NUL-terminated string, held by owned.
        unsafe { Ok(owned.0.to_string()?) }
    }
    /// Explicit mutation, never called by automated tests.
    pub fn set(
        &self,
        device: &str,
        path: &str,
        arrangement: WallpaperArrangement,
        scaler: WallpaperScaler,
    ) -> windows::core::Result<()> {
        set_with_backend(&self.desktop, device, path, arrangement, scaler)
    }
}
trait WallpaperBackend {
    fn set_position(&self, position: DESKTOP_WALLPAPER_POSITION) -> windows::core::Result<()>;
    fn set_wallpaper(&self, device: Option<&[u16]>, path: &[u16]) -> windows::core::Result<()>;
}
impl WallpaperBackend for IDesktopWallpaper {
    fn set_position(&self, position: DESKTOP_WALLPAPER_POSITION) -> windows::core::Result<()> {
        // SAFETY: Explicit setter passes a valid enum value on the caller's COM apartment.
        unsafe { self.SetPosition(position) }
    }
    fn set_wallpaper(&self, device: Option<&[u16]>, path: &[u16]) -> windows::core::Result<()> {
        let monitor = device.map_or(PCWSTR::null(), |id| PCWSTR(id.as_ptr()));
        // SAFETY: Both pointers are either null (all monitors) or NUL-terminated UTF-16 slices.
        unsafe { self.SetWallpaper(monitor, PCWSTR(path.as_ptr())) }
    }
}
fn set_with_backend(
    backend: &impl WallpaperBackend,
    device: &str,
    path: &str,
    arrangement: WallpaperArrangement,
    scaler: WallpaperScaler,
) -> windows::core::Result<()> {
    let path = wide(path);
    let position = position(arrangement, scaler);
    backend.set_position(position)?;
    if use_all_monitors(device, arrangement) {
        backend.set_wallpaper(None, &path)
    } else {
        let id = wide(device);
        backend.set_wallpaper(Some(&id), &path)
    }
}
fn use_all_monitors(device: &str, arrangement: WallpaperArrangement) -> bool {
    arrangement == WallpaperArrangement::span
        || device.trim().is_empty()
        || device.starts_with("\\\\?\\DISPLAY#REMOTEDISPLAY#")
        || device.starts_with("\\\\?\\DISPLAY#LOCALDISPLAY#")
}
/// The Windows wallpaper position for the video scaler and arrangement
/// (`WinDesktopCore.SetDesktopPictureOrLockscreen`, `PictureWinAPI` constructor).
/// Upstream's uniform-to-fill is "not exactly the same": Windows centres it.
pub fn position(
    arrangement: WallpaperArrangement,
    scaler: WallpaperScaler,
) -> DESKTOP_WALLPAPER_POSITION {
    if arrangement == WallpaperArrangement::span {
        DWPOS_SPAN
    } else if scaler == WallpaperScaler::none {
        DWPOS_CENTER
    } else if scaler == WallpaperScaler::fill {
        DWPOS_STRETCH
    } else if scaler == WallpaperScaler::uniform {
        DWPOS_FIT
    } else {
        DWPOS_FILL
    }
}
fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(Some(0)).collect()
}
struct ComString(PWSTR);
impl Drop for ComString {
    fn drop(&mut self) {
        // SAFETY: IDesktopWallpaper allocated this string using the COM task allocator.
        unsafe {
            CoTaskMemFree(Some(self.0.0.cast()));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;
    use std::collections::BTreeMap;
    use windows::Win32::Foundation::E_FAIL;

    struct FakeDesktop {
        wallpapers: RefCell<BTreeMap<String, String>>,
        reject_device: Option<String>,
        calls: RefCell<Vec<(Option<String>, String)>>,
    }

    impl FakeDesktop {
        fn new(initial: &[(&str, &str)], reject_device: Option<&str>) -> Self {
            Self {
                wallpapers: RefCell::new(
                    initial
                        .iter()
                        .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
                        .collect(),
                ),
                reject_device: reject_device.map(str::to_owned),
                calls: RefCell::new(Vec::new()),
            }
        }
    }

    impl WallpaperBackend for FakeDesktop {
        fn set_position(&self, _position: DESKTOP_WALLPAPER_POSITION) -> windows::core::Result<()> {
            Ok(())
        }
        fn set_wallpaper(&self, device: Option<&[u16]>, path: &[u16]) -> windows::core::Result<()> {
            let decode = |s: &[u16]| {
                let end = s.iter().position(|&c| c == 0).unwrap_or(s.len());
                String::from_utf16_lossy(&s[..end])
            };
            let device = device.map(decode);
            let path = decode(path);
            self.calls.borrow_mut().push((device.clone(), path.clone()));
            if let Some(id) = device {
                if self.reject_device.as_deref() == Some(id.as_str()) {
                    return Err(windows::core::Error::from_hresult(E_FAIL));
                }
                self.wallpapers.borrow_mut().insert(id, path);
            } else {
                for value in self.wallpapers.borrow_mut().values_mut() {
                    *value = path.clone();
                }
            }
            Ok(())
        }
    }

    #[test]
    fn synthetic_or_empty_device_ids_fall_back_to_all_monitors() {
        assert!(use_all_monitors("", WallpaperArrangement::per));
        assert!(use_all_monitors(
            "\\\\?\\DISPLAY#REMOTEDISPLAY#abcdef0123456789",
            WallpaperArrangement::per
        ));
        assert!(use_all_monitors(
            "\\\\?\\DISPLAY#LOCALDISPLAY#abcdef0123456789",
            WallpaperArrangement::per
        ));
        assert!(use_all_monitors(
            "\\\\?\\DISPLAY#GSM5B09#5&1234&0&UID12345#{e6f07b5f-ee97-4a90-b076-33f57bf4eaa7}",
            WallpaperArrangement::span
        ));
        assert!(!use_all_monitors(
            "\\\\?\\DISPLAY#GSM5B09#5&1234&0&UID12345#{e6f07b5f-ee97-4a90-b076-33f57bf4eaa7}",
            WallpaperArrangement::per
        ));
    }

    #[test]
    // DESK-24: a rejected per-monitor SetWallpaper must NOT retry with NULL across every monitor;
    // the other display must keep its existing wallpaper unchanged.
    fn per_monitor_failure_leaves_other_display_unchanged() {
        let disp_a =
            "\\\\?\\DISPLAY#GSM5B09#5&1234&0&UID100#{e6f07b5f-ee97-4a90-b076-33f57bf4eaa7}";
        let disp_b =
            "\\\\?\\DISPLAY#GSM5B09#5&1234&0&UID200#{e6f07b5f-ee97-4a90-b076-33f57bf4eaa7}";
        let backend = FakeDesktop::new(
            &[(disp_a, "C:\\old_a.jpg"), (disp_b, "C:\\old_b.jpg")],
            Some(disp_a),
        );

        let err = set_with_backend(
            &backend,
            disp_a,
            "C:\\new_a.jpg",
            WallpaperArrangement::per,
            WallpaperScaler::uniformFill,
        );
        assert!(err.is_err(), "expected per-monitor failure to propagate");
        assert_eq!(
            backend.calls.borrow().as_slice(),
            &[(Some(disp_a.to_owned()), "C:\\new_a.jpg".to_owned())],
            "must not retry with NULL (all monitors) after per-monitor rejection"
        );
        assert_eq!(
            backend.wallpapers.borrow().get(disp_b).map(String::as_str),
            Some("C:\\old_b.jpg"),
            "other display must remain unchanged"
        );

        // Synthetic single-display ID still routes to all monitors (None).
        set_with_backend(
            &backend,
            "\\\\?\\DISPLAY#REMOTEDISPLAY#0001",
            "C:\\sandbox.jpg",
            WallpaperArrangement::per,
            WallpaperScaler::uniformFill,
        )
        .unwrap();
        assert_eq!(
            backend.calls.borrow().last(),
            Some(&(None, "C:\\sandbox.jpg".to_owned()))
        );
    }
}
