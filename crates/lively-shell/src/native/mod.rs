//! Win32 implementations. Everything here belongs to the core's main thread and
//! starts no threads.
pub mod icon;
pub mod menu;
pub mod shell;
pub mod system;
pub mod taskbar;

fn io_error(error: windows::core::Error) -> std::io::Error {
    std::io::Error::other(error)
}

/// A null-terminated UTF-16 copy.
fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(Some(0)).collect()
}
