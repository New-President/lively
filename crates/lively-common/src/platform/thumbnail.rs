//! Shell thumbnails with owned GDI handles and BGRA pixels.
use crate::{Error, Result};
use std::path::Path;
use windows::{
    Win32::{
        Foundation::{GENERIC_READ, SIZE},
        Graphics::{Gdi::*, Imaging::*},
        System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance},
        UI::Shell::{IShellItemImageFactory, SHCreateItemFromParsingName, SIIGBF},
    },
    core::{PCWSTR, w},
};
struct OwnedBitmap(HBITMAP);
impl Drop for OwnedBitmap {
    fn drop(&mut self) {
        // SAFETY: GetImage creates an owned HBITMAP, which this guard exclusively owns.
        unsafe {
            let _ = DeleteObject(HGDIOBJ(self.0.0));
        }
    }
}
struct OwnedDc(HDC);
impl Drop for OwnedDc {
    fn drop(&mut self) {
        // SAFETY: CreateCompatibleDC creates a memory DC owned only by this guard.
        unsafe {
            let _ = DeleteDC(self.0);
        }
    }
}
/// Pixels are top-down BGRA, four bytes per pixel; no GDI resources escape.
#[derive(Debug)]
pub struct Thumbnail {
    pub width: u32,
    pub height: u32,
    pub bgra: Vec<u8>,
}
/// The NUL-terminated absolute form of `path` that the shell parses. The shell
/// refuses the `\\?\` form which `canonicalize` returns.
fn shell_path(path: &Path) -> Result<Vec<u16>> {
    let full = std::path::absolute(path)?;
    let full = full.to_string_lossy();
    let full = match full.strip_prefix(r"\\?\UNC\") {
        Some(share) => format!(r"\\{share}"),
        None => full.strip_prefix(r"\\?\").unwrap_or(&full).to_owned(),
    };
    Ok(full.encode_utf16().chain(Some(0)).collect())
}
/// A picture that fits into a square of `most` pixels. The shell gives the same, but needs more
/// than a tenth of a second to load what it is made of. Turned photos are left to it.
pub fn picture_thumbnail(path: &Path, most: u32) -> Result<Thumbnail> {
    let _com = super::ComScope::enter()?;
    let text = shell_path(path)?;
    // SAFETY: the path ends with a zero, and all outputs live through the calls.
    unsafe {
        let factory: IWICImagingFactory =
            CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)?;
        let decoder = factory.CreateDecoderFromFilename(
            PCWSTR(text.as_ptr()),
            None,
            GENERIC_READ,
            WICDecodeMetadataCacheOnDemand,
        )?;
        let frame = decoder.GetFrame(0)?;
        let turned = frame.GetMetadataQueryReader().is_ok_and(|reader| {
            let mut value = Default::default();
            let found = reader.GetMetadataByName(w!("System.Photo.Orientation"), &mut value);
            found.is_ok() && u32::try_from(&value) != Ok(1)
        });
        if turned {
            let most = most as i32;
            return get_thumbnail(path, most, most, SIIGBF(0));
        }
        let (mut width, mut height) = (0, 0);
        frame.GetSize(&mut width, &mut height)?;
        let scale = (f64::from(most) / f64::from(width.max(height))).min(1.0);
        let [width, height] =
            [width, height].map(|side| ((f64::from(side) * scale).round() as u32).max(1));
        let colours = factory.CreateFormatConverter()?;
        colours.Initialize(
            &frame,
            &GUID_WICPixelFormat32bppBGRA,
            WICBitmapDitherTypeNone,
            None,
            0.0,
            WICBitmapPaletteTypeCustom,
        )?;
        let scaler = factory.CreateBitmapScaler()?;
        scaler.Initialize(&colours, width, height, WICBitmapInterpolationModeFant)?;
        let mut bgra = vec![0; width as usize * height as usize * 4];
        scaler.CopyPixels(std::ptr::null(), width * 4, &mut bgra)?;
        Ok(Thumbnail {
            width,
            height,
            bgra,
        })
    }
}
/// Retrieve a thumbnail using Shell's installed codecs; flags are SIIGBF options.
pub fn get_thumbnail(path: &Path, width: i32, height: i32, flags: SIIGBF) -> Result<Thumbnail> {
    if width <= 0 || height <= 0 || width > 16384 || height > 16384 {
        return Err(Error::InvalidInput("invalid thumbnail dimensions".into()));
    }
    let _com = super::ComScope::enter()?;
    let text = shell_path(path)?;
    // SAFETY: The path is null-terminated; COM returns a reference-counted interface.
    let factory: IShellItemImageFactory =
        unsafe { SHCreateItemFromParsingName(PCWSTR(text.as_ptr()), None)? };
    // SAFETY: The requested SIZE is validated and returned HBITMAP immediately gains an owner.
    let bitmap = OwnedBitmap(unsafe {
        factory.GetImage(
            SIZE {
                cx: width,
                cy: height,
            },
            flags,
        )?
    });
    let mut info = BITMAP::default();
    // SAFETY: info points to a writable BITMAP of the passed size; bitmap remains owned.
    let n = unsafe {
        GetObjectW(
            HGDIOBJ(bitmap.0.0),
            std::mem::size_of::<BITMAP>() as i32,
            Some((&mut info as *mut BITMAP).cast()),
        )
    };
    if n == 0 {
        return Err(windows::core::Error::from_thread().into());
    }
    let width = info.bmWidth;
    let height = info.bmHeight.abs();
    if width <= 0 || height <= 0 || width > 16384 || height > 16384 {
        return Err(Error::InvalidInput(
            "shell returned invalid bitmap dimensions".into(),
        ));
    }
    let mut pixels = vec![0u8; width as usize * height as usize * 4];
    let mut dib = BITMAPINFO {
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
    // SAFETY: CreateCompatibleDC(None) creates a memory DC with no borrowed parent resource.
    let dc = OwnedDc(unsafe { CreateCompatibleDC(None) });
    if dc.0.is_invalid() {
        return Err(windows::core::Error::from_thread().into());
    }
    // SAFETY: pixels has width * height * 4 bytes matching the top-down 32-bit DIB header.
    let lines = unsafe {
        GetDIBits(
            dc.0,
            bitmap.0,
            0,
            height as u32,
            Some(pixels.as_mut_ptr().cast()),
            &mut dib,
            DIB_RGB_COLORS,
        )
    };
    if lines != height {
        return Err(windows::core::Error::from_thread().into());
    }
    if !pixels.as_chunks::<4>().0.iter().any(|p| p[3] != 0) {
        for pixel in pixels.as_chunks_mut::<4>().0 {
            pixel[3] = 255
        }
    }
    Ok(Thumbnail {
        width: width as u32,
        height: height as u32,
        bgra: pixels,
    })
}

impl Thumbnail {
    /// Save the RGB channels as an upstream-compatible JPEG at the default quality (75).
    pub fn save_jpeg(&self, path: &Path) -> Result<()> {
        let width = u16::try_from(self.width)
            .map_err(|_| Error::InvalidInput("JPEG width exceeds u16".into()))?;
        let height = u16::try_from(self.height)
            .map_err(|_| Error::InvalidInput("JPEG height exceeds u16".into()))?;
        let expected = usize::from(width)
            .checked_mul(usize::from(height))
            .and_then(|n| n.checked_mul(4))
            .ok_or_else(|| Error::InvalidInput("JPEG dimensions overflow".into()))?;
        if width == 0 || height == 0 || self.bgra.len() != expected {
            return Err(Error::InvalidInput("invalid BGRA image dimensions".into()));
        }
        let mut rgb = Vec::with_capacity(expected / 4 * 3);
        for pixel in self.bgra.as_chunks::<4>().0 {
            rgb.extend_from_slice(&[pixel[2], pixel[1], pixel[0]]);
        }
        let file = std::fs::File::create(path)?;
        jpeg_encoder::Encoder::new(file, 75)
            .encode(&rgb, width, height, jpeg_encoder::ColorType::Rgb)
            .map_err(|e| Error::WallpaperFile(format!("JPEG encoding failed: {e}")))?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A photo with soft shapes, turned as the number says.
    fn photo(path: &Path, (width, height): (u16, u16), orientation: u8) {
        let mut rgb = Vec::new();
        for y in 0..height {
            for x in 0..width {
                let wave = |length: f32, at: u16| ((f32::from(at) / length).sin() * 90.0) as i32;
                rgb.push((128 + wave(70.0, x)) as u8);
                rgb.push((128 + wave(50.0, y)) as u8);
                rgb.push((128 + wave(90.0, x + y)) as u8);
            }
        }
        let mut encoder = jpeg_encoder::Encoder::new_file(path, 95).unwrap();
        let mut exif = b"Exif\0\0II*\0\x08\0\0\0\x01\0\x12\x01\x03\0\x01\0\0\0".to_vec();
        exif.extend([orientation, 0, 0, 0, 0, 0, 0, 0]);
        encoder.add_app_segment(1, &exif).unwrap();
        encoder
            .encode(&rgb, width, height, jpeg_encoder::ColorType::Rgb)
            .unwrap();
    }

    #[test]
    fn a_picture_looks_as_the_shell_shows_it() {
        let folder = tempfile::tempdir().unwrap();
        for (size, orientation) in [
            ((1500, 900), 1),
            ((300, 700), 1),
            ((200, 100), 1),
            ((1200, 800), 6),
        ] {
            let path = folder.path().join(format!("{}-{orientation}.jpg", size.0));
            photo(&path, size, orientation);
            let own = picture_thumbnail(&path, 512).unwrap();
            let shell = get_thumbnail(&path, 512, 512, SIIGBF(0)).unwrap();
            if shell.width == shell.height {
                // A Windows without thumbnails shows the icon of the file type.
                continue;
            }
            assert_eq!((own.width, own.height), (shell.width, shell.height));
            let apart = own.bgra.iter().zip(&shell.bgra);
            let apart: u64 = apart.map(|(a, b)| u64::from(a.abs_diff(*b))).sum();
            let mean = apart as f64 / own.bgra.len() as f64;
            assert!(mean < 1.5, "{size:?}: {mean}");
        }
        assert!(picture_thumbnail(&folder.path().join("none.png"), 512).is_err());
    }
}
