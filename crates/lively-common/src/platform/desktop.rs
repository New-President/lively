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
    // SAFETY: GetDesktopWindow returns the system desktop handle.
    let desktop = unsafe { GetDesktopWindow() };
    desktop_shell_view_in(desktop, manager)
}
fn desktop_shell_view_in(parent: HWND, manager: HWND) -> Result<(HWND, HWND)> {
    // SAFETY: These queries inspect the caller-provided window tree; returned HWNDs stay borrowed.
    unsafe {
        if let Ok(view) = FindWindowExW(Some(manager), None, w!("SHELLDLL_DefView"), PCWSTR::null())
        {
            return Ok((manager, view));
        }
        let mut last = None;
        while let Ok(worker) = FindWindowExW(Some(parent), last, w!("WorkerW"), PCWSTR::null()) {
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
/// Find the classic wallpaper WorkerW sibling immediately following the window hosting `SHELLDLL_DefView`.
pub fn classic_worker_w(host: HWND) -> Result<HWND> {
    // SAFETY: GetDesktopWindow returns the system desktop handle.
    let desktop = unsafe { GetDesktopWindow() };
    classic_worker_w_in(desktop, host)
}
fn classic_worker_w_in(parent: HWND, host: HWND) -> Result<HWND> {
    // SAFETY: Read-only sibling lookup in the caller-provided window tree.
    unsafe { FindWindowExW(Some(parent), Some(host), w!("WorkerW"), PCWSTR::null()) }
        .map_err(|_| Error::WorkerW("WorkerW after SHELLDLL_DefView host not found".into()))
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

#[cfg(test)]
mod tests {
    use super::*;
    use windows::Win32::Foundation::{HINSTANCE, LRESULT};

    struct OwnedWindow(HWND);
    impl Drop for OwnedWindow {
        fn drop(&mut self) {
            // SAFETY: Destroys only a hidden window created by this test on this thread.
            unsafe {
                let _ = DestroyWindow(self.0);
            }
        }
    }

    unsafe extern "system" fn plain_proc(
        hwnd: HWND,
        message: u32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> LRESULT {
        // SAFETY: Forwards unhandled messages for this test's hidden windows.
        unsafe { DefWindowProcW(hwnd, message, wparam, lparam) }
    }

    fn register(class_name: PCWSTR) {
        let wc = WNDCLASSW {
            lpfnWndProc: Some(plain_proc),
            hInstance: HINSTANCE::default(),
            lpszClassName: class_name,
            ..Default::default()
        };
        // SAFETY: Registers a process-local window class; duplicate registration is harmless.
        unsafe {
            let _ = RegisterClassW(&wc);
        }
    }

    fn make(class_name: PCWSTR, style: WINDOW_STYLE, parent: Option<HWND>) -> OwnedWindow {
        // SAFETY: Creates a hidden test window owned by this thread.
        let hwnd = unsafe {
            CreateWindowExW(
                WINDOW_EX_STYLE::default(),
                class_name,
                PCWSTR::null(),
                style,
                0,
                0,
                10,
                10,
                parent,
                None,
                Some(HINSTANCE::default()),
                None,
            )
            .unwrap()
        };
        OwnedWindow(hwnd)
    }

    #[test]
    // PARITY: DESK-02 (classic desktop finds the host holding SHELLDLL_DefView and the WorkerW following it, using only hidden test windows).
    fn classic_worker_follows_window_hosting_shelldll_defview() {
        register(w!("LivelyCommon.Test.Container"));
        register(w!("LivelyCommon.Test.Progman"));
        register(w!("LivelyCommon.Test.Other"));
        register(w!("WorkerW"));
        register(w!("SHELLDLL_DefView"));

        // Hidden container isolates all child windows from Explorer's top-level desktop tree.
        let container = make(w!("LivelyCommon.Test.Container"), WS_POPUP, None);
        let progman = make(w!("LivelyCommon.Test.Progman"), WS_CHILD, Some(container.0));

        // Without SHELLDLL_DefView anywhere, discovery fails with WorkerW error.
        assert!(matches!(
            desktop_shell_view_in(container.0, progman.0),
            Err(Error::WorkerW(_))
        ));

        // Classic split: WorkerW(above) -> WorkerW(host + SHELLDLL_DefView) -> Other -> WorkerW(target).
        let worker_above = make(w!("WorkerW"), WS_CHILD, Some(container.0));
        let host_worker = make(w!("WorkerW"), WS_CHILD, Some(container.0));
        let def_view = make(w!("SHELLDLL_DefView"), WS_CHILD, Some(host_worker.0));
        let other = make(w!("LivelyCommon.Test.Other"), WS_CHILD, Some(container.0));
        let target_worker = make(w!("WorkerW"), WS_CHILD, Some(container.0));

        // SAFETY: Sets deterministic Z-order among our own hidden child windows.
        unsafe {
            for (window, behind) in [
                (worker_above.0, None),
                (host_worker.0, Some(worker_above.0)),
                (other.0, Some(host_worker.0)),
                (target_worker.0, Some(other.0)),
                (progman.0, Some(target_worker.0)),
            ] {
                SetWindowPos(
                    window,
                    behind,
                    0,
                    0,
                    0,
                    0,
                    SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
                )
                .unwrap();
            }
        }

        let (found_host, found_view) = desktop_shell_view_in(container.0, progman.0).unwrap();
        assert_eq!(found_host, host_worker.0);
        assert_eq!(found_view, def_view.0);
        assert_eq!(
            classic_worker_w_in(container.0, found_host).unwrap(),
            target_worker.0
        );

        // Removing the trailing WorkerW causes classic_worker_w_in to report an error rather than returning worker_above.
        drop(target_worker);
        assert!(matches!(
            classic_worker_w_in(container.0, found_host),
            Err(Error::WorkerW(_))
        ));

        // When SHELLDLL_DefView sits directly under Progman, Progman is returned as the host.
        drop(def_view);
        let progman_view = make(w!("SHELLDLL_DefView"), WS_CHILD, Some(progman.0));
        let after_progman = make(w!("WorkerW"), WS_CHILD, Some(container.0));
        // SAFETY: Places after_progman directly behind progman inside our hidden container.
        unsafe {
            SetWindowPos(
                after_progman.0,
                Some(progman.0),
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
            )
            .unwrap();
        }
        let (found_host, found_view) = desktop_shell_view_in(container.0, progman.0).unwrap();
        assert_eq!(found_host, progman.0);
        assert_eq!(found_view, progman_view.0);
        assert_eq!(
            classic_worker_w_in(container.0, found_host).unwrap(),
            after_progman.0
        );
    }
}
