//! Windows drawn with transparency in every pixel, as WPF's `AllowsTransparency`.
use windows::{
    Win32::{
        Foundation::{COLORREF, HWND, POINT, SIZE},
        Graphics::Gdi::*,
        UI::WindowsAndMessaging::{ULW_ALPHA, UpdateLayeredWindow},
    },
    core::Result,
};

/// A premultiplied pixel for `draw`.
pub fn pixel(alpha: u8, [red, green, blue]: [u8; 3]) -> u32 {
    let part = |value: u8| (u32::from(value) * u32::from(alpha) + 127) / 255;
    u32::from(alpha) << 24 | part(red) << 16 | part(green) << 8 | part(blue)
}

/// Give a layered window of this thread its picture. `paint` gets the rows from the top, all
/// pixels transparent.
pub fn draw(
    window: HWND,
    (width, height): (i32, i32),
    opacity: u8,
    paint: impl FnOnce(&mut [u32]),
) -> Result<()> {
    let count = usize::try_from(width)
        .ok()
        .zip(usize::try_from(height).ok())
        .and_then(|(width, height)| width.checked_mul(height))
        .filter(|&count| count > 0 && count <= isize::MAX as usize / size_of::<u32>())
        .ok_or(windows::Win32::Foundation::E_INVALIDARG)?;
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
    struct Bitmap(HBITMAP);
    impl Drop for Bitmap {
        fn drop(&mut self) {
            // SAFETY: our bitmap is no longer selected into a DC.
            let _ = unsafe { DeleteObject(self.0.into()) };
        }
    }

    let mut bits = std::ptr::null_mut();
    // SAFETY: the DIB section holds width * height pixels until the bitmap is deleted.
    unsafe {
        let bitmap = Bitmap(CreateDIBSection(
            None,
            &info,
            DIB_RGB_COLORS,
            &mut bits,
            None,
            0,
        )?);
        let pixels = bits.cast::<u32>();
        pixels.write_bytes(0, count);
        paint(std::slice::from_raw_parts_mut(pixels, count));

        let context = CreateCompatibleDC(None);
        if context.is_invalid() {
            return Err(windows::core::Error::from_thread());
        }
        let previous = SelectObject(context, bitmap.0.into());
        if previous.is_invalid() {
            let error = windows::core::Error::from_thread();
            let _ = DeleteDC(context);
            return Err(error);
        }
        let shown = UpdateLayeredWindow(
            window,
            None,
            None,
            Some(&SIZE {
                cx: width,
                cy: height,
            }),
            Some(context),
            Some(&POINT::default()),
            COLORREF(0),
            Some(&BLENDFUNCTION {
                BlendOp: AC_SRC_OVER as u8,
                SourceConstantAlpha: opacity,
                AlphaFormat: AC_SRC_ALPHA as u8,
                ..Default::default()
            }),
            ULW_ALPHA,
        );
        SelectObject(context, previous);
        let _ = DeleteDC(context);
        shown
    }
}
