//! In a test program of its own: the policy cannot be taken back.
#![cfg(windows)]
use windows::Win32::System::Threading::*;

fn refused(process: windows::Win32::Foundation::HANDLE) -> bool {
    let mut policy = 0u32;
    // SAFETY: the policy is written into `policy`, which has the size of its set of bits.
    unsafe {
        GetProcessMitigationPolicy(
            process,
            ProcessExtensionPointDisablePolicy,
            (&raw mut policy).cast(),
            size_of_val(&policy),
        )
    }
    .unwrap();
    policy & 1 == 1
}

#[test]
fn foreign_dlls_stay_out_of_this_process_only() {
    use std::os::windows::io::AsRawHandle;
    // SAFETY: the handle of this process needs no closing.
    let own = unsafe { GetCurrentProcess() };
    assert!(!refused(own));
    lively_common::platform::system::refuse_foreign_dlls();
    assert!(refused(own));
    // A wallpaper program started from here keeps its overlays.
    let mut child = std::process::Command::new("cmd")
        .args(["/c", "set /p wait="])
        .stdin(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    let affected = refused(windows::Win32::Foundation::HANDLE(child.as_raw_handle()));
    drop(child.stdin.take());
    child.wait().unwrap();
    assert!(!affected);
}
