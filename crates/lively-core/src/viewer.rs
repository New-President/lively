//! `Views/WallpaperPreview`: "Preview" from the library. An ordinary titled window holding its
//! own supervised player, which ends when the window closes. Nothing runs while none is open.
use crate::{state::State, wallpapers::Wallpapers};
use lively_desktop::contract::*;
use lively_models::*;
use serde_json::Value;
use std::{cell::RefCell, collections::HashMap, path::Path};
use windows::{
    Win32::{
        Foundation::*, Graphics::Gdi::*, System::LibraryLoader::GetModuleHandleW,
        UI::WindowsAndMessaging::*,
    },
    core::{HSTRING, PCWSTR},
};

pub const CLASS: &str = "LivelyRust.Core.WallpaperPreview";
/// Player ids start here, above the library preview's.
pub const FIRST_ID: u64 = 1 << 41;
const IDS_PER_WINDOW: u64 = 1 << 16;
/// Upstream's window size in device independent units.
const SIZE: (i32, i32) = (1281, 762);

struct ViewerMeta {
    title: String,
    please_wait: String,
    initialized: bool,
}

thread_local! {
    static VIEWERS: RefCell<HashMap<isize, ViewerMeta>> = RefCell::new(HashMap::new());
}

/// UI-64: upstream's resize title (`WallpaperPreview.xaml.cs:100`).
pub fn format_preview_title(width: i32, height: i32, title: &str) -> String {
    format!("{width}x{height} - {title}")
}

/// Puts the player window inside the preview window and keeps it filling it.
struct Inside(isize);

fn fill(parent: HWND, child: HWND) -> windows::core::Result<()> {
    let mut area = RECT::default();
    // SAFETY: writable rectangle; a stale handle only makes the calls fail.
    unsafe {
        GetClientRect(parent, &mut area)?;
        SetWindowPos(
            child,
            Some(HWND_TOP),
            0,
            0,
            area.right,
            area.bottom,
            SWP_NOACTIVATE | SWP_SHOWWINDOW,
        )
    }
}

impl DesktopLayer for Inside {
    fn attach(
        &mut self,
        surface: WallpaperSurface,
        _: WallpaperArrangement,
    ) -> Result<(), LayerError> {
        let parent = HWND(self.0 as *mut _);
        let gone = |_| LayerError::WindowGone;
        lively_common::platform::borderless_style(surface.window)
            .map_err(|_| LayerError::WindowGone)?;
        lively_common::platform::remove_from_taskbar(surface.window)
            .map_err(|_| LayerError::WindowGone)?;
        // SAFETY: restyles and reparents the window a supervised player reported.
        unsafe {
            let style = GetWindowLongPtrW(surface.window, GWL_STYLE);
            SetWindowLongPtrW(
                surface.window,
                GWL_STYLE,
                (style & !(WS_POPUP.0 as isize)) | WS_CHILD.0 as isize,
            );
            SetParent(surface.window, Some(parent)).map_err(gone)?;
        }
        fill(parent, surface.window).map_err(gone)
    }
    fn detach(&mut self, _: WallpaperId) {}
    fn relayout(&mut self, _: WallpaperArrangement) -> Result<(), LayerError> {
        Ok(())
    }
}

unsafe extern "system" fn procedure(
    window: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    // SAFETY: parameters are passed on unchanged; the child is queried from this window.
    unsafe {
        match message {
            // UI-63: cannot close until the wallpaper finishes loading (or fails).
            // Once loaded, the player is asked to leave first; the core destroys the window after.
            WM_CLOSE => {
                let ready = VIEWERS.with(|map| {
                    map.borrow()
                        .get(&(window.0 as isize))
                        .is_none_or(|meta| meta.initialized)
                });
                if !ready {
                    return LRESULT(0);
                }
                let _ = ShowWindow(window, SW_HIDE);
                let _ = PostThreadMessageW(
                    windows::Win32::System::Threading::GetCurrentThreadId(),
                    WM_APP,
                    WPARAM(0),
                    LPARAM(0),
                );
                LRESULT(0)
            }
            // UI-63: show "Please wait" while loading, before the player covers the client area.
            WM_PAINT => {
                let loading_text = VIEWERS.with(|map| {
                    map.borrow()
                        .get(&(window.0 as isize))
                        .filter(|meta| !meta.initialized)
                        .map(|meta| meta.please_wait.clone())
                });
                if let Some(text) = loading_text {
                    let mut ps = PAINTSTRUCT::default();
                    let hdc = BeginPaint(window, &mut ps);
                    let mut area = RECT::default();
                    if GetClientRect(window, &mut area).is_ok() {
                        FillRect(hdc, &area, HBRUSH(GetStockObject(BLACK_BRUSH).0));
                        SetBkMode(hdc, TRANSPARENT);
                        SetTextColor(hdc, COLORREF(0x00FF_FFFF));
                        let old_font = SelectObject(hdc, GetStockObject(DEFAULT_GUI_FONT));
                        let mut wide: Vec<u16> = text.encode_utf16().collect();
                        let _ = DrawTextW(
                            hdc,
                            &mut wide,
                            &mut area,
                            DT_CENTER | DT_VCENTER | DT_SINGLELINE,
                        );
                        SelectObject(hdc, old_font);
                    }
                    let _ = EndPaint(window, &ps);
                    return LRESULT(0);
                }
                DefWindowProcW(window, message, wparam, lparam)
            }
            // UI-64: resize the embedded player and show "WxH - title".
            WM_SIZE => {
                if let Ok(child) = GetWindow(window, GW_CHILD) {
                    let _ = fill(window, child);
                    let mut area = RECT::default();
                    if GetClientRect(window, &mut area).is_ok() {
                        let formatted = VIEWERS.with(|map| {
                            map.borrow().get(&(window.0 as isize)).map(|meta| {
                                format_preview_title(area.right, area.bottom, &meta.title)
                            })
                        });
                        if let Some(text) = formatted {
                            let _ = SetWindowTextW(window, &HSTRING::from(text));
                        }
                    }
                }
                LRESULT(0)
            }
            WM_DESTROY => {
                VIEWERS.with(|map| {
                    map.borrow_mut().remove(&(window.0 as isize));
                });
                DefWindowProcW(window, message, wparam, lparam)
            }
            _ => DefWindowProcW(window, message, wparam, lparam),
        }
    }
}

struct Window {
    handle: HWND,
    players: Wallpapers,
}

impl Window {
    fn sync_initialized(&self) {
        let done = self.players.running.is_empty()
            || self.players.running.values().any(|running| running.ready);
        if !done {
            return;
        }
        let changed = VIEWERS.with(|map| {
            if let Some(meta) = map.borrow_mut().get_mut(&(self.handle.0 as isize))
                && !meta.initialized
            {
                meta.initialized = true;
                return true;
            }
            false
        });
        if changed {
            // SAFETY: invalidates this thread's own live preview window so loading text clears.
            unsafe {
                let _ = InvalidateRect(Some(self.handle), None, true);
            }
        }
    }
}

impl Drop for Window {
    fn drop(&mut self) {
        let _ = self.players.close_all();
        VIEWERS.with(|map| {
            map.borrow_mut().remove(&(self.handle.0 as isize));
        });
        // SAFETY: created on this thread.
        unsafe {
            if IsWindow(Some(self.handle)).as_bool() {
                let _ = DestroyWindow(self.handle);
            }
        }
    }
}

pub struct Viewers {
    web: tokio::sync::mpsc::UnboundedSender<Value>,
    native: tokio::sync::mpsc::UnboundedSender<crate::native_players::Command>,
    windows: Vec<Window>,
    opened: u64,
}

/// Where a window of the wanted size goes: centred on `over`, kept inside the work area.
pub fn placement(over: Rectangle, work: Rectangle, size: (i32, i32)) -> Rectangle {
    let width = size.0.min(work.width);
    let height = size.1.min(work.height);
    let x = (over.x + (over.width - width) / 2).clamp(work.x, work.x + work.width - width);
    let y = (over.y + (over.height - height) / 2).clamp(work.y, work.y + work.height - height);
    Rectangle::new(x, y, width, height)
}

impl Viewers {
    pub fn new(
        web: tokio::sync::mpsc::UnboundedSender<Value>,
        native: tokio::sync::mpsc::UnboundedSender<crate::native_players::Command>,
    ) -> Self {
        Self {
            web,
            native,
            windows: Vec::new(),
            opened: 0,
        }
    }

    pub fn players(&self) -> impl Iterator<Item = &Wallpapers> {
        self.windows.iter().map(|window| &window.players)
    }

    /// Open a window for a library folder, centred on the UI when it is visible.
    pub fn open(&mut self, state: &State, folder: &Path) -> anyhow::Result<()> {
        let displays = &state
            .wallpapers
            .as_ref()
            .ok_or_else(|| anyhow::anyhow!("wallpaper engine stopped"))?
            .displays;
        let selected = state.settings.selected_display.as_ref();
        let display = displays
            .iter()
            .find(|d| selected.is_some_and(|s| s.device_id == d.device_id))
            .or_else(|| displays.iter().find(|d| d.is_primary))
            .or(displays.first())
            .cloned()
            .ok_or_else(|| anyhow::anyhow!("display not found"))?;
        let model = lively_common::factories::WallpaperLibraryFactory {
            paths: state.paths.clone(),
        }
        .create_from_directory(folder)?;
        let ui = state
            .runner
            .as_ref()
            .and_then(crate::runner::Runner::pid)
            .and_then(|pid| lively_common::platform::process_window(pid).ok().flatten())
            .and_then(|window| lively_common::platform::window_rect(window).ok());
        let work = display.working_area;
        let place = placement(ui.unwrap_or(work), work, SIZE);
        let title_text = model.title.clone().unwrap_or_default();
        let please_wait = state.resources.get("PleaseWait.Text").to_owned();
        let title = HSTRING::from(title_text.as_str());
        let class = HSTRING::from(CLASS);
        // SAFETY: static procedure and terminated strings that outlive the calls; a second
        // registration fails harmlessly.
        let handle = unsafe {
            let module = GetModuleHandleW(None)?;
            RegisterClassW(&WNDCLASSW {
                lpfnWndProc: Some(procedure),
                hInstance: module.into(),
                hbrBackground: HBRUSH(GetStockObject(BLACK_BRUSH).0),
                hCursor: LoadCursorW(None, IDC_ARROW)?,
                lpszClassName: PCWSTR(class.as_ptr()),
                ..Default::default()
            });
            CreateWindowExW(
                WINDOW_EX_STYLE::default(),
                &class,
                &title,
                WS_OVERLAPPEDWINDOW | WS_CLIPCHILDREN | WS_VISIBLE,
                place.x,
                place.y,
                place.width,
                place.height,
                None,
                None,
                Some(module.into()),
                None,
            )?
        };
        VIEWERS.with(|map| {
            map.borrow_mut().insert(
                handle.0 as isize,
                ViewerMeta {
                    title: title_text,
                    please_wait,
                    initialized: false,
                },
            );
        });
        let mut players = Wallpapers::new(
            Vec::new(),
            Box::new(Inside(handle.0 as isize)),
            self.web.clone(),
        );
        players.native_sender = Some(self.native.clone());
        let first = FIRST_ID + self.opened * IDS_PER_WINDOW;
        players.start_ids_at(first..first + IDS_PER_WINDOW);
        self.opened += 1;
        let mut window = Window { handle, players };
        let mut area = RECT::default();
        // SAFETY: writable rectangle of the window just created.
        unsafe { GetClientRect(handle, &mut area)? };
        let monitor = display.device_id.clone().unwrap_or_default();
        window.players.displays = vec![DisplayMonitor {
            bounds: Rectangle::new(0, 0, area.right.max(1), area.bottom.max(1)),
            ..display
        }];
        window.players.set(
            &state.paths,
            &state.settings,
            folder,
            &monitor,
            // Ordinary windows even for a picture: the system wallpaper is left alone.
            true,
        )?;
        window.sync_initialized();
        // SAFETY: the window just created.
        unsafe {
            let _ = SetForegroundWindow(handle);
        }
        self.windows.push(window);
        Ok(())
    }

    /// A player event; ids of other engines are ignored.
    pub fn event(&mut self, event: &Value) {
        for window in &mut self.windows {
            if let Err(error) = window
                .players
                .event(event.clone(), WallpaperArrangement::per)
            {
                tracing::warn!(%error, "wallpaper preview");
            }
            window.sync_initialized();
        }
    }

    /// Destroy windows the user closed once their players are gone.
    pub fn tick(&mut self) {
        self.windows.retain_mut(|window| {
            window.sync_initialized();
            // SAFETY: a query on this thread's window.
            if unsafe { IsWindowVisible(window.handle) }.as_bool() {
                return true;
            }
            if let Err(error) = window.players.close_all() {
                tracing::warn!(%error, "closing a wallpaper preview");
                return false;
            }
            // A player that failed to close is not waited for again.
            let failed = window
                .players
                .take_close_results()
                .iter()
                .any(|(_, result)| result.is_err());
            !failed && !window.players.idle()
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    // RPC-14: centred on the UI, never outside the work area.
    fn window_placement() {
        let work = Rectangle::new(0, 0, 1920, 1040);
        let ui = Rectangle::new(1500, 100, 400, 300);
        assert_eq!(
            placement(ui, work, (800, 600)),
            Rectangle::new(1120, 0, 800, 600)
        );
        assert_eq!(placement(work, work, (4000, 3000)), work);
    }
}
