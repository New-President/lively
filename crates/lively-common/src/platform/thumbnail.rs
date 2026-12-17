//! Shell thumbnails with owned GDI handles and BGRA pixels.
use crate::{Error, Result};
use std::{io::Write, path::Path};
use windows::{
    Win32::{
        Foundation::SIZE,
        Graphics::Gdi::*,
        UI::Shell::{IShellItemImageFactory, SHCreateItemFromParsingName, SIIGBF},
    },
    core::PCWSTR,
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
impl Thumbnail {
    /// Save without an additional image codec dependency.
    pub fn save_bmp(&self, path: &Path) -> Result<()> {
        let bytes = u32::try_from(self.bgra.len())
            .map_err(|_| Error::InvalidInput("bitmap too large".into()))?;
        let mut output = std::fs::File::create(path)?;
        output.write_all(b"BM")?;
        output.write_all(
            &(54u32
                .checked_add(bytes)
                .ok_or_else(|| Error::InvalidInput("bitmap too large".into()))?)
            .to_le_bytes(),
        )?;
        output.write_all(&[0; 4])?;
        output.write_all(&54u32.to_le_bytes())?;
        output.write_all(&40u32.to_le_bytes())?;
        output.write_all(&(self.width as i32).to_le_bytes())?;
        output.write_all(&(-(self.height as i32)).to_le_bytes())?;
        output.write_all(&1u16.to_le_bytes())?;
        output.write_all(&32u16.to_le_bytes())?;
        output.write_all(&[0; 4])?;
        output.write_all(&bytes.to_le_bytes())?;
        output.write_all(&[0; 16])?;
        output.write_all(&self.bgra)?;
        Ok(())
    }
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
