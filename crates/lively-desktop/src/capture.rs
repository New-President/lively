//! Read-only GDI screen/window capture to top-down BGRA pixels.
use lively_common::platform::thumbnail::Thumbnail;
use windows::Win32::{Foundation::HWND, Graphics::Gdi::*};
struct ScreenDc {
    hwnd: Option<HWND>,
    dc: HDC,
}
impl Drop for ScreenDc {
    fn drop(&mut self) {
        // SAFETY: dc was acquired with GetWindowDC for this same HWND.
        unsafe {
            ReleaseDC(self.hwnd, self.dc);
        }
    }
}
struct MemoryDc(HDC);
impl Drop for MemoryDc {
    fn drop(&mut self) {
        // SAFETY: This guard exclusively owns the compatible memory DC.
        unsafe {
            let _ = DeleteDC(self.0);
        }
    }
}
struct Bitmap(HBITMAP);
impl Drop for Bitmap {
    fn drop(&mut self) {
        // SAFETY: Bitmap is deselected before this exclusively owned handle is deleted.
        unsafe {
            let _ = DeleteObject(HGDIOBJ(self.0.0));
        }
    }
}
pub fn window(hwnd: HWND) -> Result<Thumbnail, Box<dyn std::error::Error>> {
    let r = lively_common::platform::window_rect(hwnd)?;
    Ok(capture(Some(hwnd), 0, 0, r.width, r.height)?)
}
pub fn screen(x: i32, y: i32, width: i32, height: i32) -> windows::core::Result<Thumbnail> {
    capture(None, x, y, width, height)
}
fn capture(
    hwnd: Option<HWND>,
    x: i32,
    y: i32,
    width: i32,
    height: i32,
) -> windows::core::Result<Thumbnail> {
    if width <= 0 || height <= 0 || width > 16384 || height > 16384 {
        return Err(windows::core::Error::from_hresult(windows::core::HRESULT(
            0x80070057u32 as i32,
        )));
    }
    // SAFETY: All GDI handles acquire guards immediately. Buffers match the validated DIB size;
    // the selected bitmap is restored before either bitmap/DC guard is dropped.
    unsafe {
        let source = ScreenDc {
            hwnd,
            dc: GetWindowDC(hwnd),
        };
        if source.dc.is_invalid() {
            return Err(windows::core::Error::from_thread());
        }
        let dc = MemoryDc(CreateCompatibleDC(Some(source.dc)));
        if dc.0.is_invalid() {
            return Err(windows::core::Error::from_thread());
        }
        let bitmap = Bitmap(CreateCompatibleBitmap(source.dc, width, height));
        if bitmap.0.is_invalid() {
            return Err(windows::core::Error::from_thread());
        }
        let old = SelectObject(dc.0, HGDIOBJ(bitmap.0.0));
        if old.is_invalid() {
            return Err(windows::core::Error::from_thread());
        }
        let result = BitBlt(
            dc.0,
            0,
            0,
            width,
            height,
            Some(source.dc),
            x,
            y,
            SRCCOPY | CAPTUREBLT,
        );
        SelectObject(dc.0, old);
        result?;
        let mut pixels = vec![0; width as usize * height as usize * 4];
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
        if GetDIBits(
            dc.0,
            bitmap.0,
            0,
            height as u32,
            Some(pixels.as_mut_ptr().cast()),
            &mut info,
            DIB_RGB_COLORS,
        ) != height
        {
            return Err(windows::core::Error::from_thread());
        }
        for pixel in pixels.as_chunks_mut::<4>().0 {
            pixel[3] = 255;
        }
        Ok(Thumbnail {
            width: width as u32,
            height: height as u32,
            bgra: pixels,
        })
    }
}
