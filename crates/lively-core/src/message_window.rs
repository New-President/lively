//! Invisible top-level window for display/session broadcasts; no timer is installed.
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use windows::{
    Win32::{Foundation::*, UI::WindowsAndMessaging::*},
    core::w,
};
/// A broadcast reaches the window procedure without `GetMessageW` returning, so it is posted
/// again for the loop: `wParam` is the message, `lParam` its `wParam`.
pub const FORWARDED: u32 = WM_APP + 4;
/// Set once the shell quits at the end of the session.
pub static SHELL_OWNS_SESSION: AtomicBool = AtomicBool::new(false);
static TASKBAR_CREATED: AtomicU32 = AtomicU32::new(0);
pub struct MessageWindow(HWND);
impl MessageWindow {
    pub fn handle(&self) -> HWND {
        self.0
    }
    pub fn create(watch_taskbar: bool) -> windows::core::Result<Self> {
        if watch_taskbar {
            // SAFETY: registers a pointer-free broadcast name with static terminated storage.
            let message = unsafe { RegisterWindowMessageW(w!("TaskbarCreated")) };
            TASKBAR_CREATED.store(message, Ordering::Relaxed);
        }
        let class = WNDCLASSW {
            lpfnWndProc: Some(procedure),
            lpszClassName: w!("LivelyRust.Core.MessageWindow"),
            ..Default::default()
        };
        // SAFETY: procedure has static lifetime; class name is a terminated static string.
        unsafe {
            // A second window of the process (tests make several) finds the class there.
            if RegisterClassW(&class) == 0 && GetLastError() != ERROR_CLASS_ALREADY_EXISTS {
                return Err(windows::core::Error::from_thread());
            }
            match CreateWindowExW(
                WINDOW_EX_STYLE::default(),
                class.lpszClassName,
                w!("Lively Rust"),
                WINDOW_STYLE::default(),
                0,
                0,
                0,
                0,
                None,
                None,
                None,
                None,
            ) {
                Ok(window) => Ok(Self(window)),
                Err(error) => {
                    let _ = UnregisterClassW(class.lpszClassName, None);
                    Err(error)
                }
            }
        }
    }
}
impl Drop for MessageWindow {
    fn drop(&mut self) {
        // SAFETY: this non-Send guard is dropped on the thread that created its window/class.
        unsafe {
            let _ = DestroyWindow(self.0);
            let _ = UnregisterClassW(w!("LivelyRust.Core.MessageWindow"), None);
        }
    }
}
unsafe extern "system" fn procedure(
    window: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    // SAFETY: only scalar messages are posted to the current thread. Other messages retain original parameters.
    unsafe {
        match message {
            WM_CLOSE => {
                PostQuitMessage(0);
                LRESULT(0)
            }
            WM_QUERYENDSESSION => {
                crate::session_end::asked();
                LRESULT(1)
            }
            WM_ENDSESSION if wparam.0 == 0 => {
                crate::session_end::called_off();
                LRESULT(0)
            }
            WM_ENDSESSION => {
                crate::session_end::end();
                if !SHELL_OWNS_SESSION.load(Ordering::Relaxed) {
                    PostQuitMessage(0);
                }
                LRESULT(0)
            }
            _ => {
                let taskbar = TASKBAR_CREATED.load(Ordering::Relaxed);
                if matches!(
                    message,
                    WM_DISPLAYCHANGE
                        | WM_SETTINGCHANGE
                        | WM_DPICHANGED
                        | WM_WTSSESSION_CHANGE
                        | WM_POWERBROADCAST
                ) || (taskbar != 0 && message == taskbar)
                {
                    let _ = PostMessageW(
                        Some(window),
                        FORWARDED,
                        WPARAM(message as usize),
                        LPARAM(wparam.0 as isize),
                    );
                }
                DefWindowProcW(window, message, wparam, lparam)
            }
        }
    }
}
