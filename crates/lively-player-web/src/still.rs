//! The last frame of a paused page. WebView2 only suspends a hidden page, and a hidden page
//! shows nothing, so the wallpaper window shows this picture until the page resumes.
use anyhow::{Result, ensure};
use image::{ExtendedColorType, ImageDecoder, ImageEncoder, codecs::png};
use windows::Win32::{
    Foundation::{HWND, RECT},
    Graphics::Gdi::*,
    Storage::Xps::{PRINT_WINDOW_FLAGS, PrintWindow},
    UI::WindowsAndMessaging::{GetClientRect, PW_RENDERFULLCONTENT},
};

/// Kept as a PNG: a repaint is rare and the raw pixels of a 4K screen take 32 MB.
pub struct Still(Vec<u8>);

/// A top-down 32-bit bitmap selected into its own device context.
struct Canvas {
    dc: HDC,
    bitmap: HBITMAP,
    old: HGDIOBJ,
    pixels: *mut u8,
    width: i32,
    height: i32,
}
impl Canvas {
    fn new(width: i32, height: i32) -> Result<Self> {
        ensure!(width > 0 && height > 0, "window has no area");
        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: width,
                biHeight: -height,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut pixels = std::ptr::null_mut();
        // SAFETY: info and pixels outlive the calls; every handle is owned by the result.
        unsafe {
            let bitmap = CreateDIBSection(None, &info, DIB_RGB_COLORS, &mut pixels, None, 0)?;
            let dc = CreateCompatibleDC(None);
            let old = SelectObject(dc, bitmap.into());
            Ok(Self {
                dc,
                bitmap,
                old,
                pixels: pixels.cast(),
                width,
                height,
            })
        }
    }
    fn pixels(&mut self) -> &mut [u8] {
        let len = self.width as usize * self.height as usize * 4;
        // SAFETY: the section holds width * height 32-bit pixels until the canvas drops, and
        // GdiFlush finishes any drawing into it first.
        unsafe {
            let _ = GdiFlush();
            std::slice::from_raw_parts_mut(self.pixels, len)
        }
    }
}
impl Drop for Canvas {
    fn drop(&mut self) {
        // SAFETY: owned handles, released once and in reverse order.
        unsafe {
            SelectObject(self.dc, self.old);
            let _ = DeleteDC(self.dc);
            let _ = DeleteObject(self.bitmap.into());
        }
    }
}

fn client_size(window: HWND) -> Result<(i32, i32)> {
    let mut rect = RECT::default();
    // SAFETY: rect is writable; the window belongs to the calling thread.
    unsafe { GetClientRect(window, &mut rect)? };
    Ok((rect.right, rect.bottom))
}

impl Still {
    /// Copy what the desktop compositor shows for `window`, its page included.
    pub fn capture(window: HWND) -> Result<Self> {
        let (width, height) = client_size(window)?;
        let mut canvas = Canvas::new(width, height)?;
        // SAFETY: draws the live window into the canvas's own device context.
        let drawn =
            unsafe { PrintWindow(window, canvas.dc, PRINT_WINDOW_FLAGS(PW_RENDERFULLCONTENT)) };
        ensure!(drawn.as_bool(), "PrintWindow failed");
        // The red and blue bytes stay swapped in the file; only `paint` reads it.
        let pixels = canvas.pixels();
        let count = pixels.len() / 4;
        for i in 0..count {
            pixels.copy_within(i * 4..i * 4 + 3, i * 3);
        }
        let mut data = Vec::new();
        png::PngEncoder::new_with_quality(
            &mut data,
            png::CompressionType::Fast,
            png::FilterType::Adaptive,
        )
        .write_image(
            &pixels[..count * 3],
            width as u32,
            height as u32,
            ExtendedColorType::Rgb8,
        )?;
        data.shrink_to_fit();
        Ok(Self(data))
    }
    /// Fill the window's client area with the picture.
    pub fn paint(&self, window: HWND, dc: HDC) -> Result<()> {
        let decoder = png::PngDecoder::new(std::io::Cursor::new(&self.0))?;
        let (width, height) = decoder.dimensions();
        let mut canvas = Canvas::new(width as i32, height as i32)?;
        let count = width as usize * height as usize;
        let pixels = canvas.pixels();
        decoder.read_image(&mut pixels[..count * 3])?;
        for i in (0..count).rev() {
            pixels.copy_within(i * 3..i * 3 + 3, i * 4);
            pixels[i * 4 + 3] = 255;
        }
        let (to_width, to_height) = client_size(window)?;
        // SAFETY: both device contexts are live for the call.
        unsafe {
            if (to_width, to_height) != (canvas.width, canvas.height) {
                SetStretchBltMode(dc, HALFTONE);
                let _ = SetBrushOrgEx(dc, 0, 0, None);
            }
            StretchBlt(
                dc,
                0,
                0,
                to_width,
                to_height,
                Some(canvas.dc),
                0,
                0,
                canvas.width,
                canvas.height,
                SRCCOPY,
            )
            .ok()?;
        }
        Ok(())
    }
}
