//! Icons and thumbnails from the Windows shell, as the window draws them.
use crate::{UiError, thumbnails::Thumbnail};
use std::path::Path;

/// The shell's image of `path` within `size` pixels: its thumbnail, or with
/// `icon_only` its icon.
#[cfg(windows)]
pub fn load(path: &Path, size: i32, icon_only: bool) -> Result<Thumbnail, UiError> {
    use lively_common::platform::thumbnail::get_thumbnail;
    use windows::Win32::{
        System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx, CoUninitialize},
        UI::Shell::{SIIGBF, SIIGBF_ICONONLY},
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

    // Thumbnail handlers are made for a single-threaded apartment; without this,
    // `get_thumbnail` would enter the other kind.
    // SAFETY: initialises only this thread; the guard is dropped on it. An
    // earlier initialisation in another mode leaves the guard inactive.
    let _com = Com(unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) }.is_ok());
    let size = size.clamp(1, 1024);
    let flags = if icon_only {
        SIIGBF_ICONONLY
    } else {
        SIIGBF(0)
    };
    let image = get_thumbnail(path, size, size, flags).map_err(|e| UiError(e.to_string()))?;
    image::RgbaImage::from_raw(image.width, image.height, straight_rgba(&image.bgra))
        .map(|picture| Thumbnail::new(picture.into()))
        .ok_or_else(|| UiError("The shell image has the wrong size".into()))
}

#[cfg(not(windows))]
pub fn load(_: &Path, _: i32, _: bool) -> Result<Thumbnail, UiError> {
    Err(UiError("Shell images need Windows".into()))
}

/// Premultiplied BGRA to straight RGBA.
fn straight_rgba(bgra: &[u8]) -> Vec<u8> {
    let pixels = bgra.as_chunks::<4>().0;
    let mut rgba = Vec::with_capacity(bgra.len());
    for &[b, g, r, a] in pixels {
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
        assert!(shown.to_rgba().pixels().any(|p| p[0] > 150));
    }
}
