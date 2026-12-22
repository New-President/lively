//! `Lively.scr` is copied alone into the Windows folder. It uses nothing but Windows calls and
//! has its own entry point, so neither the C runtime nor Rust's ends up in a release build.
#![windows_subsystem = "windows"]
#![no_main]
// Rust cannot build a program without its standard library when panics unwind, as in `cargo test`.
#![cfg_attr(panic = "abort", no_std)]

/// The entry point rustc names for a windowed program.
#[allow(non_snake_case)]
#[unsafe(no_mangle)]
extern "C" fn mainCRTStartup() -> ! {
    lively_screensaver::run();
    // SAFETY: ends this process; nothing else is running in it.
    unsafe { windows_sys::Win32::System::Threading::ExitProcess(0) }
}

#[cfg(panic = "abort")]
mod runtime {
    use core::ffi::c_void;

    #[panic_handler]
    fn panic(_: &core::panic::PanicInfo) -> ! {
        // SAFETY: ends this process; nothing else is running in it.
        unsafe { windows_sys::Win32::System::Threading::ExitProcess(1) }
    }

    // Compiled code calls these by name. Taken from Windows, they do not bring in the static C
    // runtime, whose start-up tables alone are several times the size of the stub.
    #[link(name = "ntdll", kind = "raw-dylib")]
    #[allow(dead_code)]
    unsafe extern "C" {
        fn memcpy(to: *mut c_void, from: *const c_void, size: usize) -> *mut c_void;
        fn memset(to: *mut c_void, value: i32, size: usize) -> *mut c_void;
        fn memcmp(left: *const c_void, right: *const c_void, size: usize) -> i32;
        fn wcslen(text: *const u16) -> usize;
        fn __chkstk();
    }

    /// Named by the unwind tables of the prebuilt `core`. Nothing unwinds here.
    #[unsafe(no_mangle)]
    extern "C" fn __CxxFrameHandler3() {}
}
