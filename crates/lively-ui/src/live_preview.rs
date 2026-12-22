//! A live DWM view of the core-owned window; never reparents or creates players.
use crate::UiError;
#[cfg(windows)]
mod native {
    use super::UiError;
    #[repr(C)]
    #[derive(Default)]
    struct Rect {
        left: i32,
        top: i32,
        right: i32,
        bottom: i32,
    }
    #[repr(C)]
    struct Properties {
        flags: u32,
        destination: Rect,
        source: Rect,
        opacity: u8,
        visible: i32,
        client_only: i32,
    }
    #[link(name = "dwmapi")]
    unsafe extern "system" {
        fn DwmRegisterThumbnail(destination: isize, source: isize, thumbnail: *mut isize) -> i32;
        fn DwmUpdateThumbnailProperties(thumbnail: isize, properties: *const Properties) -> i32;
        fn DwmUnregisterThumbnail(thumbnail: isize) -> i32;
    }
    pub struct LivePreview(isize);
    impl LivePreview {
        pub fn attach(destination: isize, source: i64) -> Result<Self, UiError> {
            let source = isize::try_from(source).map_err(|e| UiError(e.to_string()))?;
            if destination == 0 || source == 0 {
                return Err(UiError("Preview window is unavailable".into()));
            }
            let mut thumbnail = 0;
            // SAFETY: window handles originate from winit and the active core
            // preview session. DWM owns the referenced surfaces; no borrowed data.
            let result = unsafe { DwmRegisterThumbnail(destination, source, &mut thumbnail) };
            if result < 0 {
                return Err(UiError(format!(
                    "Live preview attachment failed (0x{result:08x})"
                )));
            }
            Ok(Self(thumbnail))
        }
        pub fn bounds(&self, left: i32, top: i32, width: i32, height: i32) -> Result<(), UiError> {
            let properties = Properties {
                flags: 1 | 4 | 8 | 16,
                destination: Rect {
                    left,
                    top,
                    right: left.saturating_add(width),
                    bottom: top.saturating_add(height),
                },
                source: Rect::default(),
                opacity: 255,
                visible: i32::from(width > 0 && height > 0),
                client_only: 1,
            };
            // SAFETY: thumbnail is registered for this object's lifetime and
            // properties follows DWM_THUMBNAIL_PROPERTIES' Windows ABI.
            let result = unsafe { DwmUpdateThumbnailProperties(self.0, &properties) };
            if result < 0 {
                return Err(UiError(format!(
                    "Live preview update failed (0x{result:08x})"
                )));
            }
            Ok(())
        }
    }
    impl Drop for LivePreview {
        fn drop(&mut self) {
            // SAFETY: this handle was returned by DWM and is released once.
            unsafe {
                DwmUnregisterThumbnail(self.0);
            }
        }
    }
}
#[cfg(windows)]
pub use native::LivePreview;

/// UI-67: compute the centred top-left position for the import preview window — centred over the
/// UI window when visible, else over the screen work area, clamped inside the work area.
pub fn center_rect(
    dialog_width: i32,
    dialog_height: i32,
    ui_rect: Option<lively_models::Rectangle>,
    work_area: lively_models::Rectangle,
) -> lively_models::Rectangle {
    let anchor = ui_rect.unwrap_or(work_area);
    let raw_x = anchor.x + (anchor.width - dialog_width) / 2;
    let raw_y = anchor.y + (anchor.height - dialog_height) / 2;
    let max_x = (work_area.x + work_area.width - dialog_width).max(work_area.x);
    let max_y = (work_area.y + work_area.height - dialog_height).max(work_area.y);
    lively_models::Rectangle::new(
        raw_x.clamp(work_area.x, max_x),
        raw_y.clamp(work_area.y, max_y),
        dialog_width,
        dialog_height,
    )
}

/// UI-67: read the work area of the monitor containing `hwnd` (or the primary monitor if `hwnd == 0`).
#[cfg(windows)]
pub fn work_area_for_window(hwnd: isize) -> Option<lively_models::Rectangle> {
    use windows::Win32::{
        Foundation::HWND,
        Graphics::Gdi::{
            GetMonitorInfoW, MONITOR_DEFAULTTOPRIMARY, MONITORINFO, MonitorFromWindow,
        },
    };
    // SAFETY: `MONITOR_DEFAULTTOPRIMARY` handles null or stale window handles safely.
    let monitor = unsafe { MonitorFromWindow(HWND(hwnd as *mut _), MONITOR_DEFAULTTOPRIMARY) };
    let mut info = MONITORINFO {
        cbSize: size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    // SAFETY: `info` is properly sized for `GetMonitorInfoW`.
    if unsafe { GetMonitorInfoW(monitor, &mut info) }.as_bool() {
        let rc = info.rcWork;
        Some(lively_models::Rectangle::new(
            rc.left,
            rc.top,
            rc.right - rc.left,
            rc.bottom - rc.top,
        ))
    } else {
        None
    }
}

/// UI-67: toggle `WS_EX_TOPMOST` on the import preview window.
#[cfg(windows)]
pub fn set_window_topmost(hwnd: isize, topmost: bool) -> Result<(), UiError> {
    use windows::Win32::{
        Foundation::HWND,
        UI::WindowsAndMessaging::{
            HWND_NOTOPMOST, HWND_TOPMOST, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SetWindowPos,
        },
    };
    if hwnd == 0 {
        return Ok(());
    }
    let insert_after = if topmost {
        HWND_TOPMOST
    } else {
        HWND_NOTOPMOST
    };
    // SAFETY: `hwnd` is the caller's live top-level window handle.
    unsafe {
        SetWindowPos(
            HWND(hwnd as *mut _),
            Some(insert_after),
            0,
            0,
            0,
            0,
            SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
        )
    }
    .map_err(|e| UiError(e.to_string()))
}

/// UI-67: return whether `hwnd` currently has `WS_EX_TOPMOST` set.
#[cfg(windows)]
pub fn is_window_topmost(hwnd: isize) -> bool {
    use windows::Win32::{
        Foundation::HWND,
        UI::WindowsAndMessaging::{GWL_EXSTYLE, GetWindowLongPtrW, WS_EX_TOPMOST},
    };
    if hwnd == 0 {
        return false;
    }
    // SAFETY: read-only style query on a live window handle.
    let ex_style = unsafe { GetWindowLongPtrW(HWND(hwnd as *mut _), GWL_EXSTYLE) } as u32;
    (ex_style & WS_EX_TOPMOST.0) != 0
}

/// Scoped COM apartment guard that balances `CoInitializeEx` with `CoUninitialize` only when
/// initialization succeeded (`S_OK` or `S_FALSE`). On `RPC_E_CHANGED_MODE` it reuses the existing
/// apartment without calling `CoUninitialize`.
#[cfg(windows)]
struct ComGuard {
    should_uninit: bool,
}

#[cfg(windows)]
impl ComGuard {
    fn enter() -> Self {
        use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx};
        // SAFETY: balanced with `CoUninitialize` in `Drop` iff `hr.is_ok()`.
        let hr = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
        Self {
            should_uninit: hr.is_ok(),
        }
    }
}

#[cfg(windows)]
impl Drop for ComGuard {
    fn drop(&mut self) {
        if self.should_uninit {
            // SAFETY: matches a successful `CoInitializeEx` on this thread.
            unsafe {
                windows::Win32::System::Com::CoUninitialize();
            }
        }
    }
}

/// UI-67: toggle indeterminate taskbar progress on `hwnd` during import preview capture.
#[cfg(windows)]
pub fn set_taskbar_progress_indeterminate(hwnd: isize, indeterminate: bool) -> Result<(), UiError> {
    use windows::Win32::{
        Foundation::HWND,
        System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance},
        UI::Shell::{ITaskbarList3, TBPF_INDETERMINATE, TBPF_NOPROGRESS, TaskbarList},
    };
    if hwnd == 0 {
        return Ok(());
    }
    let _com = ComGuard::enter();
    // SAFETY: COM apartment is initialized (or reused) for the scope of `_com`.
    unsafe {
        let taskbar: ITaskbarList3 = CoCreateInstance(&TaskbarList, None, CLSCTX_INPROC_SERVER)
            .map_err(|e| UiError(e.to_string()))?;
        taskbar.HrInit().map_err(|e| UiError(e.to_string()))?;
        let state = if indeterminate {
            TBPF_INDETERMINATE
        } else {
            TBPF_NOPROGRESS
        };
        taskbar
            .SetProgressState(HWND(hwnd as *mut _), state)
            .map_err(|e| UiError(e.to_string()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use lively_models::Rectangle;

    #[test]
    // UI-67: centre over the UI window when visible, else over the screen work area.
    fn center_rect_prefers_visible_ui_else_work_area() {
        let work = Rectangle::new(0, 0, 1920, 1040);
        let ui = Rectangle::new(100, 100, 800, 800);
        let over_ui = center_rect(600, 500, Some(ui), work);
        assert_eq!(over_ui, Rectangle::new(200, 250, 600, 500));

        let over_screen = center_rect(600, 500, None, work);
        assert_eq!(over_screen, Rectangle::new(660, 270, 600, 500));
    }

    #[cfg(windows)]
    #[test]
    // UI-67: toggle WS_EX_TOPMOST and indeterminate taskbar progress (with scoped COM guard)
    // on a real Win32 window and confirm both clear cleanly.
    fn topmost_and_taskbar_progress_toggle_and_clear() {
        use windows::Win32::UI::WindowsAndMessaging::{
            CreateWindowExW, DestroyWindow, WINDOW_EX_STYLE, WS_EX_TOOLWINDOW, WS_OVERLAPPEDWINDOW,
            WS_VISIBLE,
        };
        use windows::core::w;

        // SAFETY: creates and destroys a temporary off-screen tool window owned by this test thread.
        let hwnd = unsafe {
            CreateWindowExW(
                WINDOW_EX_STYLE(WS_EX_TOOLWINDOW.0),
                w!("STATIC"),
                w!("Lively UI-67 Test"),
                WS_OVERLAPPEDWINDOW | WS_VISIBLE,
                -32000,
                -32000,
                400,
                300,
                None,
                None,
                None,
                None,
            )
            .expect("create test window")
        };
        let raw = hwnd.0 as isize;
        assert!(!is_window_topmost(raw));
        set_window_topmost(raw, true).expect("enable topmost");
        assert!(is_window_topmost(raw));
        set_window_topmost(raw, false).expect("disable topmost");
        assert!(!is_window_topmost(raw));

        // Verify work area query works for the live window.
        let area = work_area_for_window(raw).expect("work area");
        assert!(area.width > 0 && area.height > 0);

        // Toggle indeterminate taskbar progress on/off twice to prove scoped COM guard balances.
        set_taskbar_progress_indeterminate(raw, true).expect("set indeterminate");
        set_taskbar_progress_indeterminate(raw, false).expect("clear progress");
        set_taskbar_progress_indeterminate(raw, true).expect("set indeterminate again");
        set_taskbar_progress_indeterminate(raw, false).expect("clear progress again");

        // SAFETY: destroys the temporary window created above.
        unsafe {
            let _ = DestroyWindow(hwnd);
        }
    }
}
