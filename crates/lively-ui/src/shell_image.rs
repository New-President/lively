//! Icons and thumbnails from the Windows shell.
//!
//! `lively_common::platform::thumbnail::get_thumbnail` cannot be used: it passes
//! the `\\?\` form of the path to the shell, which refuses it.
use crate::{UiError, thumbnails::Thumbnail};
use std::path::Path;

/// The shell's image of `path` within `size` pixels: its thumbnail, or with
/// `icon_only` its icon.
#[cfg(windows)]
pub fn load(path: &Path, size: i32, icon_only: bool) -> Result<Thumbnail, UiError> {
    use std::os::windows::ffi::OsStrExt;
    use windows::Win32::{
        Foundation::SIZE,
        Graphics::Gdi::{
            BI_RGB, BITMAP, BITMAPINFO, BITMAPINFOHEADER, CreateCompatibleDC, DIB_RGB_COLORS,
            DeleteDC, DeleteObject, GetDIBits, GetObjectW, HBITMAP, HDC, HGDIOBJ,
        },
        System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx, CoUninitialize},
        UI::Shell::{IShellItemImageFactory, SHCreateItemFromParsingName, SIIGBF, SIIGBF_ICONONLY},
    };

    struct Com(bool);
    impl Drop for Com {
        fn drop(&mut self) {
            if self.0 {
                // SAFETY: balances the successful initialisation on this thread.
                unsafe { CoUninitialize() };
            }
        }
    }
    struct Bitmap(HBITMAP);
    impl Drop for Bitmap {
        fn drop(&mut self) {
            // SAFETY: the shell handed over this bitmap; it is deleted once.
            let _ = unsafe { DeleteObject(HGDIOBJ(self.0.0)) };
        }
    }
    struct Dc(HDC);
    impl Drop for Dc {
        fn drop(&mut self) {
            // SAFETY: a memory DC created below, deleted once.
            let _ = unsafe { DeleteDC(self.0) };
        }
    }

    let fail = |error: windows::core::Error| UiError(error.to_string());
    let size = size.clamp(1, 1024);
    let full = std::path::absolute(path).map_err(|e| UiError(e.to_string()))?;
    let text: Vec<u16> = full.as_os_str().encode_wide().chain(Some(0)).collect();
    // SAFETY: initialises only this thread; the guard is dropped on it. An
    // earlier initialisation in another mode leaves the guard inactive.
    let _com = Com(unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) }.is_ok());
    // SAFETY: `text` is a null-terminated path that outlives the call.
    let factory: IShellItemImageFactory = unsafe {
        SHCreateItemFromParsingName(windows::core::PCWSTR(text.as_ptr()), None).map_err(fail)?
    };
    let flags = if icon_only {
        SIIGBF_ICONONLY
    } else {
        SIIGBF(0)
    };
    // SAFETY: a valid size; the returned bitmap gains an owner immediately.
    let bitmap = Bitmap(unsafe {
        factory
            .GetImage(SIZE { cx: size, cy: size }, flags)
            .map_err(fail)?
    });
    let mut info = BITMAP::default();
    // SAFETY: `info` is writable and its size is passed.
    let read = unsafe {
        GetObjectW(
            HGDIOBJ(bitmap.0.0),
            size_of::<BITMAP>() as i32,
            Some((&raw mut info).cast()),
        )
    };
    let (width, height) = (info.bmWidth, info.bmHeight.abs());
    if read == 0 || width <= 0 || height <= 0 || width > 4096 || height > 4096 {
        return Err(UiError("The shell returned no image".into()));
    }
    let mut pixels = vec![0u8; width as usize * height as usize * 4];
    let mut format = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: width,
            // Top down.
            biHeight: -height,
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            ..Default::default()
        },
        ..Default::default()
    };
    // SAFETY: a memory DC without a parent.
    let dc = Dc(unsafe { CreateCompatibleDC(None) });
    // SAFETY: `pixels` holds width * height 32-bit pixels, as `format` says.
    let lines = unsafe {
        GetDIBits(
            dc.0,
            bitmap.0,
            0,
            height as u32,
            Some(pixels.as_mut_ptr().cast()),
            &mut format,
            DIB_RGB_COLORS,
        )
    };
    if lines != height {
        return Err(UiError("The shell image could not be read".into()));
    }
    Ok(Thumbnail {
        width: width as u32,
        height: height as u32,
        rgba: straight_rgba(&pixels).into(),
    })
}

#[cfg(not(windows))]
pub fn load(_: &Path, _: i32, _: bool) -> Result<Thumbnail, UiError> {
    Err(UiError("Shell images need Windows".into()))
}

/// Premultiplied BGRA to straight RGBA. A bitmap without any alpha is opaque.
fn straight_rgba(bgra: &[u8]) -> Vec<u8> {
    let pixels = bgra.as_chunks::<4>().0;
    let opaque = pixels.iter().all(|pixel| pixel[3] == 0);
    let mut rgba = Vec::with_capacity(bgra.len());
    for &[b, g, r, a] in pixels {
        let a = if opaque { 255 } else { a };
        let straight = |c: u8| match a {
            0 => 0,
            _ => (u32::from(c) * 255 / u32::from(a)).min(255) as u8,
        };
        rgba.extend([straight(r), straight(g), straight(b), a]);
    }
    rgba
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn colours_are_unpremultiplied() {
        assert_eq!(straight_rgba(&[10, 20, 30, 128]), [59, 39, 19, 128]);
        assert_eq!(straight_rgba(&[10, 20, 30, 0, 1, 2, 3, 255])[..4], [0; 4]);
        // A bitmap with no alpha channel at all.
        assert_eq!(straight_rgba(&[10, 20, 30, 0]), [30, 20, 10, 255]);
    }

    #[cfg(windows)]
    #[test]
    fn a_picture_file_has_a_thumbnail() {
        let data = tempfile::tempdir().unwrap();
        let picture = data.path().join("picture.png");
        image::RgbImage::from_pixel(64, 32, image::Rgb([200, 10, 10]))
            .save(&picture)
            .unwrap();
        let shown = load(&picture, 64, false).unwrap();
        assert!(shown.width >= shown.height && shown.width <= 64);
        assert!(shown.rgba.as_chunks::<4>().0.iter().any(|p| p[0] > 150));
    }
}
