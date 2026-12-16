//! Desktop shell discovery and explicitly requested icon visibility changes.
use crate::{Error, Result};
use windows::{
    Win32::{
        Foundation::{HWND, LPARAM, WPARAM},
        UI::{
            Shell::{SHELLSTATEA, SHGetSetSettings, SSF_HIDEICONS},
            WindowsAndMessaging::*,
        },
    },
    core::{PCWSTR, w},
};
/// Find Explorer's borrowed Program Manager window.
pub fn progman() -> Result<HWND> {
    // SAFETY: Static UTF-16 class name; returned handle is borrowed from Explorer.
    Ok(unsafe { FindWindowW(w!("Progman"), PCWSTR::null())? })
}
/// Find the desktop icon host and its parent WorkerW or Progman window.
pub fn desktop_shell_view() -> Result<(HWND, HWND)> {
    let manager = progman()?;
    // SAFETY: These queries inspect Explorer's window tree; returned HWNDs stay borrowed.
    unsafe {
        if let Ok(view) = FindWindowExW(Some(manager), None, w!("SHELLDLL_DefView"), PCWSTR::null())
        {
            return Ok((manager, view));
        }
        let mut last = None;
        while let Ok(worker) = FindWindowExW(
            Some(GetDesktopWindow()),
            last,
            w!("WorkerW"),
            PCWSTR::null(),
        ) {
            if let Ok(view) =
                FindWindowExW(Some(worker), None, w!("SHELLDLL_DefView"), PCWSTR::null())
            {
                return Ok((worker, view));
            }
            last = Some(worker);
        }
    }
    Err(Error::WorkerW("SHELLDLL_DefView not found".into()))
}
/// Find the original WorkerW that hosts desktop icons.
pub fn desktop_worker_w() -> Result<HWND> {
    Ok(desktop_shell_view()?.0)
}
/// Read the shell's desktop-icon visibility flag.
pub fn desktop_icon_visibility() -> bool {
    let mut state = SHELLSTATEA::default();
    // SAFETY: Reads shell state into a fully initialized, correctly sized structure.
    unsafe {
        SHGetSetSettings(Some(&mut state), SSF_HIDEICONS, false);
    }
    // fHideIcons is bit 12 of the first SHELLSTATE bitfield.
    state._bitfield1 & (1 << 12) == 0
}
/// Explicit setter; never called by tests against the user's running desktop.
pub fn set_desktop_icon_visibility(visible: bool) -> Result<()> {
    if desktop_icon_visibility() != visible {
        let view = desktop_shell_view()?.1;
        // SAFETY: The Explorer command carries only the documented integer toggle identifier.
        unsafe {
            let _ = SendMessageW(view, WM_COMMAND, Some(WPARAM(0x7402)), Some(LPARAM(0)));
        }
    }
    Ok(())
}
