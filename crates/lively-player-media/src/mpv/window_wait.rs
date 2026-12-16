//! Waiting for a new process's window with a WinEvent hook instead of polling.

use lively_common::platform::native_window::process_window;
use std::cell::Cell;
use std::os::windows::io::{AsRawHandle, BorrowedHandle};
use std::time::{Duration, Instant};
use windows::Win32::Foundation::{HANDLE, HWND, WAIT_OBJECT_0, WAIT_TIMEOUT};
use windows::Win32::UI::Accessibility::{HWINEVENTHOOK, SetWinEventHook, UnhookWinEvent};
use windows::Win32::UI::WindowsAndMessaging::{
    DispatchMessageW, EVENT_OBJECT_SHOW, GA_ROOT, GetAncestor, IsWindowVisible, MSG,
    MsgWaitForMultipleObjects, OBJID_WINDOW, PM_REMOVE, PeekMessageW, QS_ALLINPUT,
    WINEVENT_OUTOFCONTEXT,
};

thread_local! {
    static SHOWN: Cell<isize> = const { Cell::new(0) };
}

unsafe extern "system" fn shown(
    _hook: HWINEVENTHOOK,
    _event: u32,
    hwnd: HWND,
    object: i32,
    child: i32,
    _thread: u32,
    _time: u32,
) {
    if object != OBJID_WINDOW.0 || child != 0 {
        return;
    }
    // SAFETY: Read-only queries that validate the handle themselves.
    let top_level =
        unsafe { IsWindowVisible(hwnd).as_bool() && GetAncestor(hwnd, GA_ROOT) == hwnd };
    if top_level {
        SHOWN.set(hwnd.0 as isize);
    }
}

fn wait(pid: u32, process: HANDLE, timeout: Duration) -> Option<isize> {
    // SAFETY: An out-of-context hook on one process; its callback runs on this
    // thread while it pumps messages, and it is removed before returning.
    let hook = unsafe {
        SetWinEventHook(
            EVENT_OBJECT_SHOW,
            EVENT_OBJECT_SHOW,
            None,
            Some(shown),
            pid,
            0,
            WINEVENT_OUTOFCONTEXT,
        )
    };
    let deadline = Instant::now() + timeout;
    // One look after hooking covers a window shown before the hook existed.
    let mut found = process_window(pid).ok().flatten().map(|h| h.0 as isize);
    let mut message = MSG::default();
    while found.is_none() && !hook.is_invalid() {
        let left = deadline.saturating_duration_since(Instant::now());
        // SAFETY: `process` is a live process handle owned by the caller.
        let woken = unsafe {
            MsgWaitForMultipleObjects(
                Some(&[process]),
                false,
                left.as_millis().min(u128::from(u32::MAX - 1)) as u32,
                QS_ALLINPUT,
            )
        };
        if woken == WAIT_OBJECT_0 || woken == WAIT_TIMEOUT {
            break;
        }
        // SAFETY: `message` is writable; this thread owns its queue.
        while unsafe { PeekMessageW(&mut message, None, 0, 0, PM_REMOVE) }.as_bool() {
            // SAFETY: A message just retrieved.
            unsafe {
                DispatchMessageW(&message);
            }
        }
        let window = SHOWN.get();
        found = (window != 0).then_some(window);
    }
    if !hook.is_invalid() {
        // SAFETY: Removes the hook installed above, on the same thread.
        unsafe {
            let _ = UnhookWinEvent(hook);
        }
    }
    found
}

/// The first visible top-level window of the process, or `None` if it exits or
/// the time runs out. Runs on its own thread so the caller's messages are left
/// alone.
pub(super) fn wait_for_window(
    pid: u32,
    process: BorrowedHandle<'_>,
    timeout: Duration,
) -> Option<isize> {
    let process = process.as_raw_handle() as isize;
    std::thread::scope(|scope| {
        scope
            .spawn(move || wait(pid, HANDLE(process as _), timeout))
            .join()
            .ok()
            .flatten()
    })
}
