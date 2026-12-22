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
    let mut bits = std::ptr::null_mut();
    // SAFETY: the section holds width * height zeroed pixels until it is deleted below, after
    // the only use of the slice; every GDI object made here is freed here.
    unsafe {
        let bitmap = CreateDIBSection(None, &info, DIB_RGB_COLORS, &mut bits, None, 0)?;
        paint(std::slice::from_raw_parts_mut(
            bits.cast(),
            width as usize * height as usize,
        ));
        let context = CreateCompatibleDC(None);
        let previous = SelectObject(context, bitmap.into());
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
        let _ = DeleteObject(bitmap.into());
        shown
    }
}
