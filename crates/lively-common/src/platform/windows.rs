//! Borrowed HWND operations and reusable enumeration buffers.
use crate::{
    Result,
    window::{CoverageGrid, WindowSnapshot},
};
use lively_models::Rectangle;
use windows::{
    Win32::{Foundation::*, Graphics::Dwm::*, UI::WindowsAndMessaging::*},
    core::{BOOL, PCWSTR},
};
/// Get a borrowed window's rectangle.
pub fn window_rect(hwnd: HWND) -> Result<Rectangle> {
    let mut r = RECT::default();
    // SAFETY: r is a valid output RECT; the API validates the borrowed HWND.
    unsafe {
        GetWindowRect(hwnd, &mut r)?;
    }
    Ok(Rectangle::new(
        r.left,
        r.top,
        r.right.saturating_sub(r.left),
        r.bottom.saturating_sub(r.top),
    ))
}
/// Read a window class into a bounded stack buffer.
pub fn class_name(hwnd: HWND) -> String {
    let mut name = [0u16; 256];
    // SAFETY: GetClassNameW is passed a bounded, writable slice.
    let n = unsafe { GetClassNameW(hwnd, &mut name) };
    String::from_utf16_lossy(&name[..n.max(0) as usize])
}
/// Compare a borrowed window's class name, ignoring ASCII case.
pub fn has_class(hwnd: HWND, class: &str) -> bool {
    class_name(hwnd).eq_ignore_ascii_case(class)
}
/// Read the extended window-style bits.
pub fn extended_style(hwnd: HWND) -> isize {
    // SAFETY: Read-only inspection of a borrowed HWND.
    unsafe { GetWindowLongPtrW(hwnd, GWL_EXSTYLE) }
}
/// Query DWM cloaking, returning API failures explicitly.
pub fn is_cloaked(hwnd: HWND) -> Result<bool> {
    let mut cloaked = 0u32;
    // SAFETY: The attribute expects a DWORD output and size matches the pointed-to value.
    unsafe {
        DwmGetWindowAttribute(hwnd, DWMWA_CLOAKED, (&mut cloaked as *mut u32).cast(), 4)?;
    }
    Ok(cloaked != 0)
}
/// Apply upstream visibility, cloaking and tool-window filters.
pub fn is_visible_top_level_window(hwnd: HWND) -> bool {
    use crate::window::{WindowAttributes, is_visible_window};
    let ex = extended_style(hwnd) as u32;
    // SAFETY: These read-only queries validate the borrowed HWND and retain no pointer.
    let attributes = unsafe {
        WindowAttributes {
            visible: IsWindowVisible(hwnd).as_bool(),
            minimized: IsIconic(hwnd).as_bool(),
            titled: GetWindowTextLengthW(hwnd) != 0,
            top_level: GetAncestor(hwnd, GA_ROOT) == hwnd,
            layered: ex & WS_EX_LAYERED.0 != 0,
            transparent: ex & WS_EX_TRANSPARENT.0 != 0,
            tool_window: ex & WS_EX_TOOLWINDOW.0 != 0,
            no_activate: ex & WS_EX_NOACTIVATE.0 != 0,
            app_window: ex & WS_EX_APPWINDOW.0 != 0,
            cloaked: false,
            has_rectangle: true,
        }
    };
    // Keep DWM/geometry queries behind the cheap style/visibility checks.
    if !is_visible_window(attributes) {
        return false;
    }
    is_visible_window(WindowAttributes {
        cloaked: is_cloaked(hwnd).unwrap_or(true),
        has_rectangle: window_rect(hwnd).is_ok(),
        ..attributes
    })
}
unsafe extern "system" fn collect(hwnd: HWND, param: LPARAM) -> BOOL {
    // SAFETY: EnumWindows is synchronous; param points exclusively to the caller's Vec<HWND>.
    let out = unsafe { &mut *(param.0 as *mut Vec<HWND>) };
    if is_visible_top_level_window(hwnd) {
        out.push(hwnd)
    }
    BOOL(1)
}
/// Reuse this vector's allocation across playback passes.
pub fn visible_top_level_windows(out: &mut Vec<HWND>) -> Result<()> {
    out.clear();
    // SAFETY: out lives for the entire synchronous enumeration; callback does not retain it.
    unsafe {
        EnumWindows(Some(collect), LPARAM(out as *mut _ as isize))?;
    }
    Ok(())
}
/// Reuse both HWND and snapshot buffers; no allocations after sufficient capacity is reached.
pub fn snapshot_windows(handles: &[HWND], out: &mut Vec<WindowSnapshot>) {
    out.clear();
    for &hwnd in handles {
        if let Ok(bounds) = window_rect(hwnd) {
            // SAFETY: IsZoomed inspects a borrowed HWND and does not retain it.
            let maximized = unsafe { IsZoomed(hwnd).as_bool() };
            out.push(WindowSnapshot { bounds, maximized })
        }
    }
}
/// Check individual borrowed windows against the requested display bounds.
pub fn is_display_covered_by_any_window(
    handles: &[HWND],
    screen: Rectangle,
    threshold: f64,
) -> bool {
    handles.iter().any(|&h| {
        // SAFETY: IsZoomed is read-only and validates a borrowed HWND.
        (unsafe { IsZoomed(h).as_bool() })
            || window_rect(h)
                .is_ok_and(|r| crate::window::is_window_covering_target(r, screen, threshold))
    })
}
/// Complete playback coverage workspace, reusable for any number of displays.
#[derive(Default)]
pub struct WindowCoverage {
    pub handles: Vec<HWND>,
    pub snapshots: Vec<WindowSnapshot>,
    pub grid: CoverageGrid,
}
impl WindowCoverage {
    /// Refresh reusable window-handle and geometry buffers once per playback pass.
    pub fn refresh(&mut self) -> Result<()> {
        visible_top_level_windows(&mut self.handles)?;
        snapshot_windows(&self.handles, &mut self.snapshots);
        Ok(())
    }
    /// Evaluate one display using the already collected snapshots.
    pub fn covered(&mut self, screen: Rectangle, tile_size: i32, threshold: f64) -> bool {
        self.grid
            .is_display_covered_by_window_grid(&self.snapshots, screen, tile_size, threshold)
    }
}
unsafe extern "system" fn process_callback(hwnd: HWND, param: LPARAM) -> BOOL {
    // SAFETY: process_window passes a live exclusive (pid, result) pair to synchronous EnumWindows.
    let context = unsafe { &mut *(param.0 as *mut (u32, Option<HWND>)) };
    let mut pid = 0;
    // SAFETY: pid is a valid writable output; hwnd comes directly from EnumWindows.
    unsafe {
        GetWindowThreadProcessId(hwnd, Some(&mut pid));
        if pid == context.0 && IsWindowVisible(hwnd).as_bool() && context.1.is_none() {
            context.1 = Some(hwnd)
        }
    }
    BOOL(1)
}
/// Find a visible top-level window owned by the requested process.
pub fn process_window(pid: u32) -> Result<Option<HWND>> {
    let mut context = (pid, None);
    // SAFETY: context lives for the synchronous callback sequence; callback retains no pointer.
    unsafe {
        EnumWindows(
            Some(process_callback),
            LPARAM(&mut context as *mut _ as isize),
        )?;
    }
    Ok(context.1)
}
/// Read the owning process ID of a borrowed window.
pub fn window_pid(hwnd: HWND) -> u32 {
    let mut pid = 0;
    // SAFETY: pid is a valid output pointer and HWND is borrowed.
    unsafe {
        GetWindowThreadProcessId(hwnd, Some(&mut pid));
    }
    pid
}
/// Read the current swapped-button system preference.
pub fn mouse_buttons_swapped() -> bool {
    // SAFETY: GetSystemMetrics is a read-only query.
    unsafe { GetSystemMetrics(SM_SWAPBUTTON) != 0 }
}
/// Post a mouse message using correctly packed signed coordinates.
pub fn forward_mouse(hwnd: HWND, x: i32, y: i32, message: u32, buttons: usize) -> Result<()> {
    // SAFETY: Mouse messages carry only integer coordinates; no cross-process pointer is sent.
    unsafe {
        PostMessageW(
            Some(hwnd),
            message,
            WPARAM(buttons),
            LPARAM(crate::window::mouse_lparam(x, y)),
        )?;
    }
    Ok(())
}
/// Post a keyboard message using scalar virtual-key and scan-code data.
pub fn forward_keyboard(
    hwnd: HWND,
    message: u32,
    key: usize,
    scan_code: u8,
    extended: bool,
    pressed: bool,
) -> Result<()> {
    // SAFETY: Keyboard message parameters are scalar values, not borrowed memory.
    unsafe {
        PostMessageW(
            Some(hwnd),
            message,
            WPARAM(key),
            LPARAM(crate::window::keyboard_lparam(scan_code, extended, pressed)),
        )?;
    }
    Ok(())
}
/// Tell a web page's input window that it has the keyboard, without taking the real focus.
pub fn forward_focus(hwnd: HWND) -> Result<()> {
    // SAFETY: the message carries no memory; a stale handle only fails.
    unsafe { PostMessageW(Some(hwnd), WM_SETFOCUS, WPARAM(0), LPARAM(0))? };
    Ok(())
}
/// SetParent can succeed with a null previous parent: use GetLastError to distinguish it.
pub fn set_parent(child: HWND, parent: Option<HWND>) -> Result<()> {
    // SAFETY: Both handles are borrowed; ownership and destruction remain with their processes.
    unsafe {
        SetLastError(ERROR_SUCCESS);
        match SetParent(child, parent) {
            Ok(_) => Ok(()),
            Err(e) if GetLastError() == ERROR_SUCCESS => {
                let _ = e;
                Ok(())
            }
            Err(e) => Err(e.into()),
        }
    }
}
/// Add scalar style bits, distinguishing a zero previous value from failure.
pub fn add_style(hwnd: HWND, index: WINDOW_LONG_PTR_INDEX, bits: isize) -> Result<()> {
    // SAFETY: Only scalar window style bits are modified. LastError disambiguates a zero old style.
    unsafe {
        let old = GetWindowLongPtrW(hwnd, index);
        SetLastError(ERROR_SUCCESS);
        let previous = SetWindowLongPtrW(hwnd, index, old | bits);
        if previous == 0 && GetLastError() != ERROR_SUCCESS {
            return Err(windows::core::Error::from_thread().into());
        }
    }
    Ok(())
}
/// Apply tool-window/no-activate styles and refresh visibility.
pub fn remove_from_taskbar(hwnd: HWND) -> Result<()> {
    // SAFETY: The caller explicitly requests visibility/style changes to this borrowed HWND.
    unsafe {
        let _ = ShowWindow(hwnd, SW_HIDE);
    }
    let result = add_style(
        hwnd,
        GWL_EXSTYLE,
        (WS_EX_NOACTIVATE.0 | WS_EX_TOOLWINDOW.0) as isize,
    );
    // SAFETY: Restores visibility after the requested style change, even on failure.
    unsafe {
        let _ = ShowWindow(hwnd, SW_SHOW);
    }
    result
}
/// Apply a layered-window alpha value to an explicitly selected window.
pub fn set_transparency(hwnd: HWND, alpha: u8) -> Result<()> {
    add_style(hwnd, GWL_EXSTYLE, WS_EX_LAYERED.0 as isize)?;
    // SAFETY: Setting alpha uses scalar parameters; no pointer escapes.
    unsafe {
        SetLayeredWindowAttributes(hwnd, COLORREF(0), alpha, LWA_ALPHA)?;
    }
    Ok(())
}
/// Apply borderless styles and remove menu entries, matching the upstream helper.
pub fn borderless_style(hwnd: HWND) -> Result<()> {
    // SAFETY: Only window style bits and the borrowed window's menu are changed; no handles are freed.
    unsafe {
        let standard = GetWindowLongPtrW(hwnd, GWL_STYLE)
            & !((WS_CAPTION.0
                | WS_THICKFRAME.0
                | WS_SYSMENU.0
                | WS_MAXIMIZEBOX.0
                | WS_MINIMIZEBOX.0) as isize);
        let extended = GetWindowLongPtrW(hwnd, GWL_EXSTYLE)
            & !((WS_EX_DLGMODALFRAME.0
                | WS_EX_COMPOSITED.0
                | WS_EX_WINDOWEDGE.0
                | WS_EX_CLIENTEDGE.0
                | WS_EX_LAYERED.0
                | WS_EX_STATICEDGE.0
                | WS_EX_TOOLWINDOW.0
                | WS_EX_APPWINDOW.0) as isize);
        for (index, style) in [(GWL_STYLE, standard), (GWL_EXSTYLE, extended)] {
            SetLastError(ERROR_SUCCESS);
            if SetWindowLongPtrW(hwnd, index, style) == 0 && GetLastError() != ERROR_SUCCESS {
                return Err(windows::core::Error::from_thread().into());
            }
        }
        let menu = GetMenu(hwnd);
        if !menu.is_invalid() {
            for _ in 0..GetMenuItemCount(Some(menu)) {
                RemoveMenu(menu, 0, MF_BYPOSITION | MF_REMOVE)?;
            }
            DrawMenuBar(hwnd)?;
        }
    }
    Ok(())
}
/// Open an explicitly requested URL via ShellExecute. No shell command interpolation.
pub fn open_browser(url: &url::Url) -> Result<()> {
    let text: Vec<u16> = url.as_str().encode_utf16().chain(Some(0)).collect();
    // SAFETY: text is null-terminated and lives through ShellExecuteW; all other pointers are null.
    let instance = unsafe {
        windows::Win32::UI::Shell::ShellExecuteW(
            None,
            windows::core::w!("open"),
            PCWSTR(text.as_ptr()),
            None,
            None,
            SW_SHOWNORMAL,
        )
    };
    if instance.0 as isize <= 32 {
        return Err(crate::Error::InvalidInput(format!(
            "ShellExecute failed: {}",
            instance.0 as isize
        )));
    }
    Ok(())
}

/// Whether the borrowed window is a Windows UWP application frame.
pub fn is_uwp_app(hwnd: HWND) -> bool {
    has_class(hwnd, "ApplicationFrameWindow")
}
/// Match upstream's layered-or-transparent extended-style exclusion.
pub fn is_transparent_window(hwnd: HWND) -> bool {
    extended_style(hwnd) as u32 & (WS_EX_LAYERED.0 | WS_EX_TRANSPARENT.0) != 0
}
/// Whether the borrowed window has WS_EX_TOOLWINDOW.
pub fn is_tool_window(hwnd: HWND) -> bool {
    extended_style(hwnd) as u32 & WS_EX_TOOLWINDOW.0 != 0
}
/// Whether the borrowed window has WS_EX_APPWINDOW.
pub fn is_app_window(hwnd: HWND) -> bool {
    extended_style(hwnd) as u32 & WS_EX_APPWINDOW.0 != 0
}
/// Whether the borrowed window has WS_EX_NOACTIVATE.
pub fn is_no_activate_window(hwnd: HWND) -> bool {
    extended_style(hwnd) as u32 & WS_EX_NOACTIVATE.0 != 0
}
/// Match the current window's class against the static desktop exclusions.
pub fn is_excluded_desktop_window_class(hwnd: HWND) -> bool {
    crate::window::is_excluded_desktop_class(&class_name(hwnd))
}
/// Inspect a single window using the same maximized shortcut as the upstream helper.
pub fn is_display_covered_by_window(hwnd: HWND, screen: Rectangle, threshold: f64) -> bool {
    // SAFETY: IsZoomed only queries the borrowed window.
    (unsafe { IsZoomed(hwnd).as_bool() })
        || window_rect(hwnd)
            .is_ok_and(|r| crate::window::is_window_covering_target(r, screen, threshold))
}
unsafe extern "system" fn last_child_callback(hwnd: HWND, param: LPARAM) -> BOOL {
    // SAFETY: last_child_window passes a live exclusive Option<HWND> to synchronous enumeration.
    unsafe {
        *(param.0 as *mut Option<HWND>) = Some(hwnd);
    }
    BOOL(1)
}
/// Return the last descendant in EnumChildWindows order; the handle remains borrowed.
pub fn last_child_window(parent: HWND) -> Option<HWND> {
    let mut last = None;
    // SAFETY: last remains alive for the synchronous callback and is not retained by Win32.
    unsafe {
        let _ = EnumChildWindows(
            Some(parent),
            Some(last_child_callback),
            LPARAM(&mut last as *mut _ as isize),
        );
    }
    last
}
