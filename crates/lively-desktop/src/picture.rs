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
        let id = wide(device);
        let path = wide(path);
        let position = position(arrangement, scaler);
        // SAFETY: Explicit setter passes valid NUL-terminated strings. Null monitor means all monitors
        // for span mode or when the display uses a synthetic fallback device ID (e.g. RDP/Sandbox).
        unsafe {
            self.desktop.SetPosition(position)?;
            if use_all_monitors(device, arrangement) {
                self.desktop
                    .SetWallpaper(PCWSTR::null(), PCWSTR(path.as_ptr()))
            } else {
                self.desktop
                    .SetWallpaper(PCWSTR(id.as_ptr()), PCWSTR(path.as_ptr()))
                    .or_else(|_| {
                        self.desktop
                            .SetWallpaper(PCWSTR::null(), PCWSTR(path.as_ptr()))
                    })
            }
        }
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
}
