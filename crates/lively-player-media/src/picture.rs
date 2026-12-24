//! Still pictures through the Windows Imaging Component. The calling thread
//! must have COM initialised.

use crate::geometry::{Layout, layout};
use lively_models::WallpaperScaler;
use std::path::Path;
use windows::Win32::Foundation::{COLORREF, GENERIC_READ, GENERIC_WRITE, HWND, POINT, SIZE};
use windows::Win32::Graphics::Gdi::{
    BI_RGB, BITMAPINFO, BITMAPINFOHEADER, CreateCompatibleDC, CreateDIBSection, DIB_RGB_COLORS,
    DeleteDC, DeleteObject, HDC, SRCCOPY, SelectObject, StretchDIBits,
};
use windows::Win32::Graphics::Imaging::*;
use windows::Win32::System::Com::StructuredStorage::{PROPVARIANT, PropVariantToUInt32};
use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance};
use windows::Win32::UI::WindowsAndMessaging::{ULW_OPAQUE, UpdateLayeredWindow};
use windows::core::{HSTRING, Interface, w};

/// A top-down 32 bit BGRA image.
#[derive(Debug, Clone)]
pub struct Bitmap {
    /// Width in pixels.
    pub width: i32,
    /// Height in pixels.
    pub height: i32,
    /// `width * height * 4` bytes.
    pub pixels: Vec<u8>,
}

impl Bitmap {
    fn info(&self) -> BITMAPINFO {
        BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: self.width,
                biHeight: -self.height,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        }
    }

    /// Make the image all that a layered window of this thread shows.
    pub fn layer(&self, window: HWND) -> windows::core::Result<()> {
        // SAFETY: the bitmap has the size of `pixels` and is filled before Windows reads it.
        // Both objects are deleted here, which only needs them to be selected no more.
        unsafe {
            let context = CreateCompatibleDC(None);
            let mut bits = std::ptr::null_mut();
            let shown = CreateDIBSection(None, &self.info(), DIB_RGB_COLORS, &mut bits, None, 0)
                .and_then(|bitmap| {
                    let pixels = self.pixels.as_ptr();
                    std::ptr::copy_nonoverlapping(pixels, bits.cast(), self.pixels.len());
                    let old = SelectObject(context, bitmap.into());
                    let size = SIZE {
                        cx: self.width,
                        cy: self.height,
                    };
                    let from = Some(&POINT { x: 0, y: 0 } as *const _);
                    let shown = UpdateLayeredWindow(
                        window,
                        None,
                        None,
                        Some(&size),
                        Some(context),
                        from,
                        COLORREF(0),
                        None,
                        ULW_OPAQUE,
                    );
                    SelectObject(context, old);
                    let _ = DeleteObject(bitmap.into());
                    shown
                });
            let _ = DeleteDC(context);
            shown
        }
    }

    /// Copy the image to the top left of a device context.
    pub fn draw(&self, dc: HDC) {
        let info = self.info();
        // SAFETY: `pixels` holds exactly the `width * height` 32 bit image that
        // `info` describes, and both live through the call.
        unsafe {
            StretchDIBits(
                dc,
                0,
                0,
                self.width,
                self.height,
                0,
                0,
                self.width,
                self.height,
                Some(self.pixels.as_ptr().cast()),
                &info,
                DIB_RGB_COLORS,
                SRCCOPY,
            );
        }
    }
}

impl Bitmap {
    /// Write the image as a JPEG.
    pub fn save_jpeg(&self, destination: &Path) -> windows::core::Result<()> {
        let factory = factory()?;
        // SAFETY: the pixels have the size and stride given; the bitmap copies them.
        let bitmap = unsafe {
            factory.CreateBitmapFromMemory(
                self.width as u32,
                self.height as u32,
                &GUID_WICPixelFormat32bppBGR,
                self.width as u32 * 4,
                &self.pixels,
            )?
        };
        save_jpeg(&factory, &bitmap.cast()?, destination)
    }
}

/// Size of a picture in pixels.
pub fn size(path: &Path) -> windows::core::Result<(i32, i32)> {
    size_of_source(&first_frame(&factory()?, path)?)
}

pub(crate) fn factory() -> windows::core::Result<IWICImagingFactory> {
    // SAFETY: Standard COM activation of an in-process class.
    unsafe { CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER) }
}

fn exif_transform(frame: &IWICBitmapFrameDecode) -> Option<WICBitmapTransformOptions> {
    // SAFETY: the reader and output variant live through each query.
    let orientation = unsafe {
        let reader = frame.GetMetadataQueryReader().ok()?;
        [w!("/app1/ifd/{ushort=274}"), w!("/ifd/{ushort=274}")]
            .into_iter()
            .find_map(|query| {
                let mut value = PROPVARIANT::default();
                reader.GetMetadataByName(query, &mut value).ok()?;
                PropVariantToUInt32(&value).ok()
            })?
    };
    // WIC flips before it rotates. A vertical flip followed by 90 degrees transposes the axes.
    Some(match orientation {
        2 => WICBitmapTransformFlipHorizontal,
        3 => WICBitmapTransformRotate180,
        4 => WICBitmapTransformFlipVertical,
        5 => WICBitmapTransformOptions(
            WICBitmapTransformRotate90.0 | WICBitmapTransformFlipVertical.0,
        ),
        6 => WICBitmapTransformRotate90,
        7 => WICBitmapTransformOptions(
            WICBitmapTransformRotate90.0 | WICBitmapTransformFlipHorizontal.0,
        ),
        8 => WICBitmapTransformRotate270,
        _ => return None,
    })
}

/// First frame of a file as premultiplied BGRA, respecting its orientation.
fn first_frame(
    factory: &IWICImagingFactory,
    path: &Path,
) -> windows::core::Result<IWICBitmapSource> {
    // SAFETY: The path string lives through the call; the other arguments are
    // constants or interfaces from this factory.
    unsafe {
        let decoder = factory.CreateDecoderFromFilename(
            &HSTRING::from(path.as_os_str()),
            None,
            GENERIC_READ,
            WICDecodeMetadataCacheOnDemand,
        )?;
        let frame = decoder.GetFrame(0)?;
        let converter = factory.CreateFormatConverter()?;
        converter.Initialize(
            &frame,
            &GUID_WICPixelFormat32bppPBGRA,
            WICBitmapDitherTypeNone,
            None,
            0.0,
            WICBitmapPaletteTypeCustom,
        )?;
        let source: IWICBitmapSource = converter.cast()?;
        let Some(transform) = exif_transform(&frame) else {
            return Ok(source);
        };
        transformed(factory, &source, transform)
    }
}

fn transformed(
    factory: &IWICImagingFactory,
    source: &IWICBitmapSource,
    transform: WICBitmapTransformOptions,
) -> windows::core::Result<IWICBitmapSource> {
    // SAFETY: Valid interfaces from this factory.
    unsafe {
        // Buffer before rotating so WIC can read pixels in a different order without decoding
        // the same scanline again for every pixel.
        let cached = factory.CreateBitmapFromSource(source, WICBitmapCacheOnDemand)?;
        let rotated = factory.CreateBitmapFlipRotator()?;
        rotated.Initialize(&cached, transform)?;
        rotated.cast()
    }
}

/// The same picture after quarter turns clockwise.
fn turned(
    factory: &IWICImagingFactory,
    source: IWICBitmapSource,
    turns: usize,
) -> windows::core::Result<IWICBitmapSource> {
    let transform = match turns {
        1 => WICBitmapTransformRotate90,
        2 => WICBitmapTransformRotate180,
        3 => WICBitmapTransformRotate270,
        _ => return Ok(source),
    };
    transformed(factory, &source, transform)
}

fn size_of_source(source: &IWICBitmapSource) -> windows::core::Result<(i32, i32)> {
    let (mut width, mut height) = (0, 0);
    // SAFETY: Both outputs are writable.
    unsafe { source.GetSize(&mut width, &mut height)? };
    Ok((width as i32, height as i32))
}

fn resized(
    factory: &IWICImagingFactory,
    source: &IWICBitmapSource,
    size: (i32, i32),
    mode: WICBitmapInterpolationMode,
) -> windows::core::Result<IWICBitmapSource> {
    if size_of_source(source)? == size {
        return Ok(source.clone());
    }
    // SAFETY: Valid interfaces and positive dimensions.
    unsafe {
        let scaler = factory.CreateBitmapScaler()?;
        scaler.Initialize(source, size.0 as u32, size.1 as u32, mode)?;
        scaler.cast()
    }
}

/// Decode `path` and lay it out for a window of the given size. Uncovered and
/// transparent parts show `background` (`[red, green, blue]`).
pub fn render(
    path: &Path,
    scaler: WallpaperScaler,
    window: (i32, i32),
    background: [u8; 3],
) -> windows::core::Result<Bitmap> {
    let place = |size| layout(scaler, size, window);
    render_turned(path, 0, place, window, background)
}

/// Like [`render`], after quarter turns clockwise. `place` gets the size the picture has then.
pub(crate) fn render_turned(
    path: &Path,
    turns: usize,
    place: impl FnOnce((i32, i32)) -> Option<Layout>,
    window: (i32, i32),
    background: [u8; 3],
) -> windows::core::Result<Bitmap> {
    let factory = factory()?;
    let frame = turned(&factory, first_frame(&factory, path)?, turns)?;
    let size = size_of_source(&frame)?;
    let (width, height) = (window.0.max(1), window.1.max(1));
    let [red, green, blue] = background;
    let mut pixels = [blue, green, red, 255].repeat(width as usize * height as usize);
    if let Some(layout) = place(size) {
        let part = layout.source;
        let target = layout.target;
        let rect = WICRect {
            X: part.x,
            Y: part.y,
            Width: part.width,
            Height: part.height,
        };
        // SAFETY: The rectangle lies inside the frame (see `Layout`).
        let clipped: IWICBitmapSource = unsafe {
            let clipper = factory.CreateBitmapClipper()?;
            clipper.Initialize(&frame, &rect)?;
            clipper.cast()?
        };
        let scaled = resized(
            &factory,
            &clipped,
            (target.width, target.height),
            WICBitmapInterpolationModeFant,
        )?;
        let stride = target.width as usize * 4;
        let mut part_pixels = vec![0; stride * target.height as usize];
        // SAFETY: A null rectangle copies the whole image, which the buffer and
        // stride are sized for.
        unsafe { scaled.CopyPixels(std::ptr::null(), stride as u32, &mut part_pixels)? };
        for (row, line) in part_pixels.chunks_exact(stride).enumerate() {
            let y = target.y as usize + row;
            let start = (y * width as usize + target.x as usize) * 4;
            for (out, pixel) in pixels[start..start + stride]
                .as_chunks_mut::<4>()
                .0
                .iter_mut()
                .zip(line.as_chunks::<4>().0)
            {
                // Premultiplied source over the opaque background.
                let through = 255 - u32::from(pixel[3]);
                for channel in 0..3 {
                    let under = u32::from(out[channel]) * through / 255;
                    out[channel] = (u32::from(pixel[channel]) + under).min(255) as u8;
                }
            }
        }
    }
    Ok(Bitmap {
        width,
        height,
        pixels,
    })
}

/// Write the first frame of an image as a JPEG, enlarged with nearest-neighbour
/// filtering by a whole percentage when it is narrower than `minimum_width`
/// (upstream's GIF screenshot).
pub fn save_first_frame_jpeg(
    source: &Path,
    destination: &Path,
    minimum_width: i32,
) -> windows::core::Result<()> {
    let factory = factory()?;
    let mut frame = first_frame(&factory, source)?;
    let (width, height) = size_of_source(&frame)?;
    if width > 0 && width < minimum_width {
        // As upstream: the percentage is an integer division.
        let percent = i64::from(100 * minimum_width / width);
        let scale = |n: i32| ((i64::from(n) * percent + 50) / 100).max(1) as i32;
        frame = resized(
            &factory,
            &frame,
            (scale(width), scale(height)),
            WICBitmapInterpolationModeNearestNeighbor,
        )?;
    }
    save_jpeg(&factory, &frame, destination)
}

fn save_jpeg(
    factory: &IWICImagingFactory,
    frame: &IWICBitmapSource,
    destination: &Path,
) -> windows::core::Result<()> {
    let (width, height) = size_of_source(frame)?;
    // SAFETY: Every interface comes from this factory, the path outlives the
    // stream initialisation, and the encoder is committed before it is dropped.
    unsafe {
        let stream = factory.CreateStream()?;
        stream.InitializeFromFilename(&HSTRING::from(destination.as_os_str()), GENERIC_WRITE.0)?;
        let encoder = factory.CreateEncoder(&GUID_ContainerFormatJpeg, std::ptr::null())?;
        encoder.Initialize(&stream, WICBitmapEncoderNoCache)?;
        let mut target = None;
        encoder.CreateNewFrame(&mut target, std::ptr::null_mut())?;
        let target = target.ok_or_else(windows::core::Error::from_thread)?;
        target.Initialize(None)?;
        target.SetSize(width as u32, height as u32)?;
        let mut format = GUID_WICPixelFormat24bppBGR;
        target.SetPixelFormat(&mut format)?;
        target.WriteSource(frame, std::ptr::null())?;
        target.Commit()?;
        encoder.Commit()?;
    }
    Ok(())
}
