//! Drawing of the tray menu as a native popup menu, in the app's light or dark
//! theme. The content comes from [`crate::tray::Menu`].
use std::{io, mem::size_of};

use lively_models::AppTheme;
use windows::{
    Win32::{
        Foundation::*, Graphics::Gdi::*, System::LibraryLoader::*, UI::WindowsAndMessaging::*,
    },
    core::{PCSTR, PCWSTR, PWSTR, w},
};

use super::{io_error, wide};
use crate::tray::{Action, Menu, popup_alignment};

fn icon_png(action: Action) -> Option<&'static [u8]> {
    match action {
        Action::Open => Some(include_bytes!(
            "../../assets/icons8-application-window-96.png"
        )),
        Action::ReportBug => Some(include_bytes!("../../assets/icons8-website-bug-96.png")),
        Action::Exit => Some(include_bytes!("../../assets/icons8-close-96.png")),
        _ => None,
    }
}

struct Bitmap(HBITMAP);

impl Drop for Bitmap {
    fn drop(&mut self) {
        // SAFETY: owned bitmap; the menu using it is destroyed first.
        unsafe {
            let _ = DeleteObject(self.0.into());
        }
    }
}

/// A 32-bit premultiplied bitmap, which menus draw with transparency.
fn bitmap(png: &[u8], size: u32) -> io::Result<Bitmap> {
    let image = image::load_from_memory(png)
        .map_err(io::Error::other)?
        .into_rgba8();
    let image = image::imageops::resize(&image, size, size, image::imageops::FilterType::Triangle);
    let header = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: size as i32,
            biHeight: -(size as i32),
            biPlanes: 1,
            biBitCount: 32,
            ..Default::default()
        },
        ..Default::default()
    };
    let mut bits = std::ptr::null_mut();
    // SAFETY: the header describes a top-down 32-bit bitmap; bits receives its
    // memory, which lives as long as the bitmap.
    let handle = unsafe { CreateDIBSection(None, &header, DIB_RGB_COLORS, &mut bits, None, 0) }
        .map_err(io_error)?;
    let bitmap = Bitmap(handle);
    // SAFETY: the section holds exactly size * size BGRA pixels.
    let pixels =
        unsafe { std::slice::from_raw_parts_mut(bits.cast::<u8>(), (size * size * 4) as usize) };
    for (target, source) in pixels.as_chunks_mut::<4>().0.iter_mut().zip(image.pixels()) {
        let [r, g, b, a] = source.0;
        let blend = |value: u8| ((u16::from(value) * u16::from(a) + 127) / 255) as u8;
        *target = [blend(b), blend(g), blend(r), a];
    }
    Ok(bitmap)
}

/// A built menu. Command ids are [`Action`] values.
pub struct Popup {
    // Declared first: the menu is destroyed before the bitmaps it shows.
    menu: OwnedMenu,
    _bitmaps: Vec<Bitmap>,
}

struct OwnedMenu(HMENU);

impl Drop for OwnedMenu {
    fn drop(&mut self) {
        // SAFETY: owned popup menu that is no longer tracked.
        unsafe {
            let _ = DestroyMenu(self.0);
        }
    }
}

impl Popup {
    /// Build from the model, resolving texts now so a language change applies at
    /// the next opening.
    pub fn build(model: &Menu, text: &dyn Fn(&str) -> String) -> io::Result<Self> {
        // SAFETY: creates a menu owned by `OwnedMenu`.
        let menu = OwnedMenu(unsafe { CreatePopupMenu() }.map_err(io_error)?);
        let mut bitmaps = Vec::new();
        // SAFETY: a scalar system metric.
        let size = unsafe { GetSystemMetrics(SM_CXSMICON) }.max(16) as u32;
        for item in model.items() {
            let Some(action) = item.action else {
                // SAFETY: a separator takes no text.
                unsafe { AppendMenuW(menu.0, MF_SEPARATOR, 0, None) }.map_err(io_error)?;
                continue;
            };
            let label = wide(&item.label(text));
            let flags = MF_STRING
                | if item.enabled { MF_ENABLED } else { MF_GRAYED }
                | if item.checked {
                    MF_CHECKED
                } else {
                    MF_UNCHECKED
                };
            // SAFETY: the terminated label is copied by the call.
            unsafe {
                AppendMenuW(menu.0, flags, action as usize, PCWSTR(label.as_ptr()))
                    .map_err(io_error)?;
            }
            if let Some(png) = icon_png(action) {
                match bitmap(png, size) {
                    Ok(icon) => {
                        let info = MENUITEMINFOW {
                            cbSize: size_of::<MENUITEMINFOW>() as u32,
                            fMask: MIIM_BITMAP,
                            hbmpItem: icon.0,
                            dwTypeData: PWSTR::null(),
                            ..Default::default()
                        };
                        // SAFETY: the bitmap outlives the menu (see `Popup`).
                        unsafe { SetMenuItemInfoW(menu.0, action as u32, false, &info) }
                            .map_err(io_error)?;
                        bitmaps.push(icon);
                    }
                    Err(error) => tracing::warn!(%error, "cannot draw a menu icon"),
                }
            }
        }
        Ok(Self {
            menu,
            _bitmaps: bitmaps,
        })
    }

    pub fn handle(&self) -> HMENU {
        self.menu.0
    }

    /// Track the menu at the cursor until it closes. Runs a modal loop: window
    /// messages keep being dispatched, thread messages are not.
    pub fn show(&self, window: HWND) -> io::Result<Option<Action>> {
        let mut point = POINT::default();
        let mut info = MONITORINFO {
            cbSize: size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        // SAFETY: writable outputs; the window belongs to this thread.
        unsafe {
            GetCursorPos(&mut point).map_err(io_error)?;
            let monitor = MonitorFromPoint(point, MONITOR_DEFAULTTONEAREST);
            if !GetMonitorInfoW(monitor, &mut info).as_bool() {
                return Err(io::Error::other("cannot read the cursor's monitor"));
            }
            let bounds = info.rcMonitor;
            let (right, bottom) = popup_alignment(
                (point.x, point.y),
                (
                    bounds.left,
                    bounds.top,
                    bounds.right - bounds.left,
                    bounds.bottom - bounds.top,
                ),
                GetSystemMetrics(SM_CMONITORS) > 1,
            );
            let flags = TPM_RETURNCMD
                | TPM_NONOTIFY
                | TPM_RIGHTBUTTON
                | if right { TPM_RIGHTALIGN } else { TPM_LEFTALIGN }
                | if bottom {
                    TPM_BOTTOMALIGN
                } else {
                    TPM_TOPALIGN
                };
            // Needed so that the menu closes when the user clicks elsewhere.
            let _ = SetForegroundWindow(window);
            let command =
                TrackPopupMenu(self.menu.0, flags, point.x, point.y, Some(0), window, None);
            let _ = PostMessageW(Some(window), WM_NULL, WPARAM(0), LPARAM(0));
            Ok(u16::try_from(command.0).ok().and_then(Action::from_id))
        }
    }
}

/// `PreferredAppMode` of `uxtheme.dll`.
const FORCE_DARK: i32 = 2;
const FORCE_LIGHT: i32 = 3;

/// Light or dark native menus for this process, through the unnamed `uxtheme`
/// exports that Explorer itself uses (Windows 10 1903 and later). Older
/// builds keep light menus.
pub struct MenuTheme {
    library: Option<HMODULE>,
    set_mode: Option<unsafe extern "system" fn(i32) -> i32>,
    flush: Option<unsafe extern "system" fn()>,
}

impl MenuTheme {
    pub fn load(build: u32) -> Self {
        let mut theme = Self {
            library: None,
            set_mode: None,
            flush: None,
        };
        if build < 18362 {
            return theme;
        }
        // SAFETY: loads a system DLL from System32 only. The ordinals have had
        // these signatures since build 18362.
        unsafe {
            let Ok(library) = LoadLibraryExW(w!("uxtheme.dll"), None, LOAD_LIBRARY_SEARCH_SYSTEM32)
            else {
                return theme;
            };
            theme.library = Some(library);
            let export = |ordinal: usize| GetProcAddress(library, PCSTR(ordinal as *const u8));
            theme.set_mode = export(135).map(|f| {
                std::mem::transmute::<
                    unsafe extern "system" fn() -> isize,
                    unsafe extern "system" fn(i32) -> i32,
                >(f)
            });
            theme.flush = export(136).map(|f| {
                std::mem::transmute::<
                    unsafe extern "system" fn() -> isize,
                    unsafe extern "system" fn(),
                >(f)
            });
        }
        theme
    }

    pub fn available(&self) -> bool {
        self.set_mode.is_some() && self.flush.is_some()
    }

    /// `theme` is the effective theme, `Light` or `Dark`.
    pub fn apply(&self, theme: AppTheme) {
        let mode = if theme == AppTheme::Light {
            FORCE_LIGHT
        } else {
            FORCE_DARK
        };
        if let (Some(set_mode), Some(flush)) = (self.set_mode, self.flush) {
            // SAFETY: both exports were resolved from the loaded library.
            unsafe {
                set_mode(mode);
                flush();
            }
        }
    }
}

impl Drop for MenuTheme {
    fn drop(&mut self) {
        if let Some(library) = self.library.take() {
            // SAFETY: balances the one LoadLibraryExW; the pointers die with self.
            unsafe {
                let _ = FreeLibrary(library);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use lively_models::AppUpdateStatus;

    use super::*;

    struct Row {
        id: u32,
        text: String,
        separator: bool,
        grayed: bool,
        checked: bool,
        has_bitmap: bool,
    }

    fn rows(popup: &Popup) -> Vec<Row> {
        // SAFETY: reads back a live menu into correctly sized buffers.
        unsafe {
            (0..GetMenuItemCount(Some(popup.handle())))
                .map(|index| {
                    let mut text = [0u16; 128];
                    let mut info = MENUITEMINFOW {
                        cbSize: size_of::<MENUITEMINFOW>() as u32,
                        fMask: MIIM_ID | MIIM_STATE | MIIM_FTYPE | MIIM_STRING | MIIM_BITMAP,
                        dwTypeData: PWSTR(text.as_mut_ptr()),
                        cch: text.len() as u32,
                        ..Default::default()
                    };
                    GetMenuItemInfoW(popup.handle(), index as u32, true, &mut info).unwrap();
                    Row {
                        id: info.wID,
                        text: String::from_utf16_lossy(&text[..info.cch as usize]),
                        separator: info.fType.contains(MFT_SEPARATOR),
                        grayed: info.fState.0 & MFS_GRAYED.0 != 0,
                        checked: info.fState.contains(MFS_CHECKED),
                        has_bitmap: !info.hbmpItem.is_invalid(),
                    }
                })
                .collect()
        }
    }

    #[test]
    fn popup_mirrors_the_model() {
        let mut model = Menu::new(false);
        model.paused = true;
        model.update = AppUpdateStatus::invalid;
        let popup = Popup::build(&model, &|key| format!("t:{key}")).unwrap();
        let rows = rows(&popup);
        assert_eq!(rows.len(), model.items().len());
        for (row, item) in rows.iter().zip(model.items()) {
            match item.action {
                None => assert!(row.separator),
                Some(action) => {
                    assert_eq!(row.id, action as u32);
                    assert_eq!(row.text, item.label(|key| format!("t:{key}")));
                    assert_eq!(row.grayed, !item.enabled, "{action:?}");
                    assert_eq!(row.checked, item.checked, "{action:?}");
                    assert_eq!(row.has_bitmap, icon_png(action).is_some(), "{action:?}");
                }
            }
        }
    }

    #[test]
    fn texts_follow_the_resolver_at_each_build() {
        let model = Menu::new(true);
        let german = Popup::build(&model, &|_| "Beenden".into()).unwrap();
        assert_eq!(rows(&german).last().unwrap().text, "Beenden");
    }

    #[test]
    fn menu_theme_loads_on_current_windows() {
        let theme = MenuTheme::load(crate::native::system::windows_version().2);
        // Only this test process's menus are affected.
        theme.apply(AppTheme::Dark);
        theme.apply(AppTheme::Light);
        assert_eq!(
            theme.available(),
            crate::native::system::windows_version().2 >= 18362
        );
        assert!(!MenuTheme::load(17763).available());
    }
}
