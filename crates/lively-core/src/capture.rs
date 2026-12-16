//! Copy of a player window, for players that cannot write a screenshot themselves.
use lively_common::platform::thumbnail::Thumbnail;
use std::path::Path;
use windows::Win32::{Foundation::HWND, Graphics::Gdi::*, Storage::Xps::*};

struct WindowDc(HWND, HDC);
impl Drop for WindowDc {
    fn drop(&mut self) {
        // SAFETY: the DC was acquired from this window.
        unsafe {
            ReleaseDC(Some(self.0), self.1);
        }
    }
}
struct MemoryDc(HDC);
impl Drop for MemoryDc {
    fn drop(&mut self) {
        // SAFETY: this guard owns the memory DC.
        unsafe {
            let _ = DeleteDC(self.0);
        }
    }
}
struct Bitmap(HBITMAP);
impl Drop for Bitmap {
    fn drop(&mut self) {
        // SAFETY: the bitmap has been deselected before this guard is dropped.
        unsafe {
            let _ = DeleteObject(HGDIOBJ(self.0.0));
        }
    }
}

/// Save a window as JPEG. `full_content` includes swap-chain video, which a plain
/// `WM_PRINT` leaves black; GDI painted pictures need the plain form.
///
/// Sends a message to the window's thread, so call it off the core's own threads.
pub fn save_window(handle: i64, path: &Path, full_content: bool) -> anyhow::Result<()> {
    let window = HWND(handle as *mut _);
    let bounds = lively_common::platform::window_rect(window)?;
    let (width, height) = (bounds.width, bounds.height);
    anyhow::ensure!(
        (1..=16384).contains(&width) && (1..=16384).contains(&height),
        "player window has no usable size"
    );
    let mut pixels = vec![0u8; width as usize * height as usize * 4];
    // SAFETY: each GDI handle gets a guard as soon as it exists, the buffer matches the
    // requested 32-bit top-down DIB, and the bitmap is deselected before it is read.
    unsafe {
        let source = WindowDc(window, GetWindowDC(Some(window)));
        anyhow::ensure!(!source.1.is_invalid(), "window DC unavailable");
        let memory = MemoryDc(CreateCompatibleDC(Some(source.1)));
        anyhow::ensure!(!memory.0.is_invalid(), "memory DC unavailable");
        let bitmap = Bitmap(CreateCompatibleBitmap(source.1, width, height));
        anyhow::ensure!(!bitmap.0.is_invalid(), "capture bitmap unavailable");
        let previous = SelectObject(memory.0, HGDIOBJ(bitmap.0.0));
        // 2 is PW_RENDERFULLCONTENT.
        let printed = PrintWindow(
            window,
            memory.0,
            PRINT_WINDOW_FLAGS(if full_content { 2 } else { 0 }),
        );
        SelectObject(memory.0, previous);
        anyhow::ensure!(printed.as_bool(), "the player window could not be captured");
        let mut info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: width,
                biHeight: -height,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        anyhow::ensure!(
            GetDIBits(
                memory.0,
                bitmap.0,
                0,
                height as u32,
                Some(pixels.as_mut_ptr().cast()),
                &mut info,
                DIB_RGB_COLORS,
            ) == height,
            "captured pixels could not be read"
        );
    }
    Thumbnail {
        width: width as u32,
        height: height as u32,
        bgra: pixels,
    }
    .save_jpeg(path)?;
    Ok(())
}
