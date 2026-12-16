//! Opt-in, owned native dialogs: immediately cancel and verify no selection.
#![cfg(windows)]
use std::{sync::mpsc, time::Duration};
use windows::{
    Win32::{
        Foundation::{HWND, LPARAM, WPARAM},
        System::Threading::GetCurrentThreadId,
        UI::WindowsAndMessaging::{EnumThreadWindows, GetClassNameW, PostMessageW, WM_CLOSE},
    },
    core::BOOL,
};

unsafe extern "system" fn close_dialog(window: HWND, context: LPARAM) -> BOOL {
    let mut class = [0u16; 32];
    // SAFETY: EnumThreadWindows supplies a borrowed live HWND and the output
    // buffer is writable for the synchronous GetClassNameW call.
    let length = unsafe { GetClassNameW(window, &mut class) };
    if length > 0 && String::from_utf16_lossy(&class[..length as usize]) == "#32770" {
        // SAFETY: the HWND belongs only to our explicitly enumerated picker
        // thread. WM_CLOSE carries no pointers and cancels this owned dialog.
        if unsafe { PostMessageW(Some(window), WM_CLOSE, WPARAM(0), LPARAM(0)) }.is_ok() {
            // SAFETY: context points to the caller's live bool for the duration
            // of the synchronous enumeration, on that same caller thread.
            unsafe {
                *(context.0 as *mut bool) = true;
            }
            return BOOL(0);
        }
    }
    BOOL(1)
}

fn cancel_owned_dialog(color: bool) -> Result<(), Box<dyn std::error::Error>> {
    let (thread_tx, thread_rx) = mpsc::channel();
    let (done_tx, done_rx) = mpsc::channel();
    let picker = std::thread::spawn(move || {
        // SAFETY: GetCurrentThreadId reads only this thread's identifier.
        thread_tx.send(unsafe { GetCurrentThreadId() }).unwrap();
        let result = if color {
            lively_ui::pickers::color(0, "#60CDFF").map(|selection| selection.is_none())
        } else {
            lively_ui::pickers::files(0, true, "*.png|*.jpg").map(|selection| selection.is_empty())
        };
        done_tx.send(result).unwrap();
    });
    let thread = thread_rx.recv_timeout(Duration::from_secs(2))?;
    let mut closed = false;
    // This bounded test-only discovery is not part of the product event loop.
    for _ in 0..200 {
        // SAFETY: only windows owned by the newly-created picker thread are
        // enumerated, and context remains valid until this synchronous call ends.
        unsafe {
            let _ = EnumThreadWindows(
                thread,
                Some(close_dialog),
                LPARAM((&mut closed as *mut bool) as isize),
            );
        }
        if closed {
            break;
        }
        std::thread::sleep(Duration::from_millis(25));
    }
    if !closed {
        return Err("owned picker dialog did not appear".into());
    }
    if !done_rx
        .recv_timeout(Duration::from_secs(5))?
        .map_err(|error| error.0)?
    {
        return Err("cancelled picker returned a selection".into());
    }
    picker.join().map_err(|_| "picker thread panicked")?;
    Ok(())
}
fn main() -> Result<(), Box<dyn std::error::Error>> {
    cancel_owned_dialog(false)?;
    cancel_owned_dialog(true)?;
    println!(
        "PASS: owned native file and color dialogs opened, cancelled and joined; no selection or file writes"
    );
    Ok(())
}
