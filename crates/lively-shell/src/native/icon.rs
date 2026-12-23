//! `Shell_NotifyIconW` and the two embedded tray icons.
use lively_common::JsonStorage;
use std::{io, mem::size_of, path::Path};

use windows::Win32::{
    Foundation::HWND,
    UI::{Shell::*, WindowsAndMessaging::*},
};

use super::io_error;
use crate::tray::{NotificationIcon, TOOLTIP};

const NORMAL: &[u8] = include_bytes!("../../assets/appicon.ico");
const GREY: &[u8] = include_bytes!("../../assets/appicon_grey.ico");

pub struct Icon(HICON);

impl Icon {
    pub fn handle(&self) -> HICON {
        self.0
    }

    /// Load the image of an `.ico` file that best fits `size` pixels.
    fn from_ico(file: &[u8], size: i32) -> io::Result<Self> {
        let image = best_image(file, size.max(1) as u32)
            .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "not an icon file"))?;
        // SAFETY: the slice is one complete icon image; the version is the
        // documented 0x00030000. The returned icon is owned by `Icon`.
        let icon = unsafe {
            CreateIconFromResourceEx(image, true, 0x0003_0000, size, size, LR_DEFAULTCOLOR)
        }
        .map_err(io_error)?;
        Ok(Self(icon))
    }
}

impl Drop for Icon {
    fn drop(&mut self) {
        // SAFETY: created by CreateIconFromResourceEx and owned only here.
        unsafe {
            let _ = DestroyIcon(self.0);
        }
    }
}

/// The smallest image at least `size` wide, else the largest one.
fn best_image(file: &[u8], size: u32) -> Option<&[u8]> {
    let u16_at = |at: usize| Some(u16::from_le_bytes(file.get(at..at + 2)?.try_into().ok()?));
    let u32_at = |at: usize| Some(u32::from_le_bytes(file.get(at..at + 4)?.try_into().ok()?));
    if u16_at(0)? != 0 || u16_at(2)? != 1 {
        return None;
    }
    let mut images = Vec::new();
    for index in 0..usize::from(u16_at(4)?) {
        let entry = 6 + index * 16;
        let width = match *file.get(entry)? {
            0 => 256,
            width => u32::from(width),
        };
        let depth = u16_at(entry + 6)?;
        let length = u32_at(entry + 8)? as usize;
        let offset = u32_at(entry + 12)? as usize;
        images.push((width, depth, file.get(offset..offset.checked_add(length)?)?));
    }
    // Ordered by how good the fit is; deeper colour wins a tie.
    images
        .into_iter()
        .min_by_key(|&(width, depth, _)| {
            let fit = if width >= size {
                (0, width - size)
            } else {
                (1, size - width)
            };
            (fit, u16::MAX - depth)
        })
        .map(|(_, _, image)| image)
}

fn copy_text(destination: &mut [u16], text: &str) {
    let mut length = 0;
    for character in text.chars() {
        let mut units = [0; 2];
        let units = character.encode_utf16(&mut units);
        if length + units.len() >= destination.len() {
            break;
        }
        destination[length..length + units.len()].copy_from_slice(units);
        length += units.len();
    }
    destination[length] = 0;
}

/// The notification-area icon. Callbacks arrive at `window` as
/// `callback_message` with the icon id in `wParam` and the mouse message in
/// `lParam`.
pub struct WinIcon {
    data: NOTIFYICONDATAW,
    normal: Icon,
    grey: Icon,
    added: bool,
}

impl WinIcon {
    pub const ID: u32 = 1;

    /// Loads the icons; nothing is shown until [`NotificationIcon::set`].
    pub fn new(window: HWND, callback_message: u32) -> io::Result<Self> {
        // SAFETY: a scalar system metric.
        let size = unsafe { GetSystemMetrics(SM_CXSMICON) };
        let mut data = NOTIFYICONDATAW {
            cbSize: size_of::<NOTIFYICONDATAW>() as u32,
            hWnd: window,
            uID: Self::ID,
            uCallbackMessage: callback_message,
            ..Default::default()
        };
        copy_text(&mut data.szTip, TOOLTIP);
        Ok(Self {
            data,
            normal: Icon::from_ico(NORMAL, size)?,
            grey: Icon::from_ico(GREY, size)?,
            added: false,
        })
    }

    /// Save the callback window before Explorer sees the icon, so a later run
    /// can remove it even if this process was terminated without running Drop.
    pub fn remember_owner(&self, path: &Path) {
        if let Err(error) = remember_owner(path, self.data.hWnd, |data| {
            // SAFETY: data identifies only the previous Lively tray icon.
            let _ = unsafe { Shell_NotifyIconW(NIM_DELETE, data) };
        }) {
            tracing::warn!(%error, "cannot save the tray icon owner");
        }
    }

    fn notify(&self, operation: NOTIFY_ICON_MESSAGE) -> io::Result<()> {
        // SAFETY: cbSize is set, strings are terminated and the icon handle is
        // alive for as long as this value.
        if unsafe { Shell_NotifyIconW(operation, &self.data) }.as_bool() {
            Ok(())
        } else {
            Err(io::Error::other(format!(
                "Shell_NotifyIcon({}) failed",
                operation.0
            )))
        }
    }
}

fn remember_owner(
    path: &Path,
    window: HWND,
    delete: impl FnOnce(&NOTIFYICONDATAW),
) -> lively_common::Result<()> {
    if let Ok(previous) = JsonStorage::load::<isize>(path) {
        let previous = HWND(previous as *mut _);
        // SAFETY: IsWindow checks the token without dereferencing it. Handles can
        // be reused, so leave it alone if it now refers to a live window.
        if !previous.is_invalid() && !unsafe { IsWindow(Some(previous)) }.as_bool() {
            delete(&NOTIFYICONDATAW {
                cbSize: size_of::<NOTIFYICONDATAW>() as u32,
                hWnd: previous,
                uID: WinIcon::ID,
                ..Default::default()
            });
        }
    }
    JsonStorage::store(path, &(window.0 as isize))
}

impl NotificationIcon for WinIcon {
    fn set(&mut self, visible: bool, paused: bool) -> io::Result<()> {
        self.data.uFlags = NIF_MESSAGE | NIF_ICON | NIF_TIP;
        self.data.hIcon = if paused { &self.grey } else { &self.normal }.handle();
        if !visible {
            if self.added {
                self.added = false;
                self.notify(NIM_DELETE)?;
            }
            return Ok(());
        }
        // Explorer may have forgotten the icon, or kept it across a
        // TaskbarCreated that was only a DPI change: try the other operation.
        let (first, second) = if self.added {
            (NIM_MODIFY, NIM_ADD)
        } else {
            (NIM_ADD, NIM_MODIFY)
        };
        let result = self.notify(first).or_else(|_| self.notify(second));
        self.added = result.is_ok();
        result
    }

    fn balloon(&mut self, title: &str, message: &str, milliseconds: u32) -> io::Result<()> {
        if !self.added {
            return Ok(());
        }
        self.data.uFlags = NIF_INFO;
        copy_text(&mut self.data.szInfoTitle, title);
        copy_text(&mut self.data.szInfo, message);
        self.data.Anonymous.uTimeout = milliseconds;
        self.data.dwInfoFlags = NIIF_NONE;
        let result = self.notify(NIM_MODIFY);
        self.data.uFlags = NIF_MESSAGE | NIF_ICON | NIF_TIP;
        if result.is_ok() {
            tracing::info!(title, message, milliseconds, "tray balloon shown");
        }
        result
    }
}

impl Drop for WinIcon {
    fn drop(&mut self) {
        if self.added {
            let _ = self.notify(NIM_DELETE);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn next_run_removes_only_the_saved_dead_tray_owner() {
        use windows::core::w;

        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("TrayWindow.json");
        // SAFETY: a message-only window owned by this test, with no tray registration.
        let previous = unsafe {
            CreateWindowExW(
                WINDOW_EX_STYLE::default(),
                w!("STATIC"),
                w!(""),
                WINDOW_STYLE::default(),
                0,
                0,
                0,
                0,
                Some(HWND_MESSAGE),
                None,
                None,
                None,
            )
        }
        .unwrap();
        let current = HWND(7usize as *mut _);
        remember_owner(&path, previous, |_| panic!("no previous icon")).unwrap();
        remember_owner(&path, previous, |_| panic!("owner is still live")).unwrap();
        // SAFETY: destroys only the message-only window this test created.
        unsafe { DestroyWindow(previous) }.unwrap();
        let mut called = false;
        remember_owner(&path, current, |data| {
            called = true;
            assert_eq!(data.hWnd, previous);
            assert_eq!(data.uID, WinIcon::ID);
            assert_eq!(data.cbSize as usize, size_of::<NOTIFYICONDATAW>());
        })
        .unwrap();
        assert!(called);
        assert_eq!(
            JsonStorage::load::<isize>(&path).unwrap(),
            current.0 as isize
        );
    }
    #[test]
    fn picks_the_closest_embedded_image() {
        for (file, size) in [(NORMAL, 16), (NORMAL, 20), (GREY, 32), (GREY, 512)] {
            let image = best_image(file, size).unwrap();
            // A DIB header (40) or a PNG signature.
            assert!(image.starts_with(&[40, 0, 0, 0]) || image.starts_with(b"\x89PNG"));
        }
        let width =
            |size| i32::from_le_bytes(best_image(NORMAL, size).unwrap()[4..8].try_into().unwrap());
        assert_eq!(width(16), 16);
        assert_eq!(width(20), 24);
        assert_eq!(width(33), 48);
        assert!(best_image(b"not an icon", 16).is_none());
    }

    #[test]
    fn embedded_icons_load() {
        for size in [16, 24, 32, 256] {
            Icon::from_ico(NORMAL, size).unwrap();
            Icon::from_ico(GREY, size).unwrap();
        }
    }

    #[test]
    fn tooltip_and_long_texts_are_terminated() {
        let mut buffer = [1u16; 8];
        copy_text(&mut buffer, "abcdefghij");
        assert_eq!(buffer, [97, 98, 99, 100, 101, 102, 103, 0]);
        let window = HWND::default();
        let icon = WinIcon::new(window, WM_APP).unwrap();
        let tip = String::from_utf16_lossy(&{ icon.data.szTip });
        assert_eq!(tip.trim_end_matches('\0'), "Lively Wallpaper");
    }
}
