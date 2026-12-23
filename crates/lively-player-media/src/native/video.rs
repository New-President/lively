//! Video through Windows' media engine. It decodes on the graphics card and gives the frames to
//! the desktop compositor through its own swap chain, so this process does nothing for a frame.

use super::colour::{BT601, BT709, BT2020, Luma};
use super::engine::{Origin, create};
use super::foreign::{Foreign, Graphics};
use super::hdr::Hdr;
use super::source::{Endless, Media, Native, PICTURE, SECOND, Timeline};
use super::surface::{Filter, Surface};
use crate::geometry::{self, Area};
use crate::picture::Bitmap;
use crate::window::Queue;
use lively_models::WallpaperScaler;
use std::sync::Arc;
use windows::Win32::Foundation::{E_POINTER, RECT};
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Graphics::Dxgi::Common::{DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_SAMPLE_DESC};
use windows::Win32::Media::MediaFoundation::*;
use windows::Win32::System::Com::StructuredStorage::PropVariantToUInt32;
use windows::core::Result;

/// The part of the window that the picture covers, and how the compositor gets it there.
pub struct Placed {
    pub area: Area,
    pub scale: (f32, f32),
    pub filter: Filter,
}

pub struct Video {
    engine: IMFMediaEngineEx,
    device: ID3D11Device,
    /// Absent for a stream address, which the engine opens itself.
    file: Option<(Arc<Timeline>, Endless)>,
    luma: Luma,
    hdr: Option<Hdr>,
    /// The file has a high dynamic range, also if `hdr` is not known.
    high_range: bool,
    _manager: IMFDXGIDeviceManager,
}

impl Drop for Video {
    fn drop(&mut self) {
        // SAFETY: stops the engine and its callbacks before the window goes.
        unsafe {
            let _ = self.engine.Shutdown();
        }
        if let Some((_, endless)) = &self.file {
            endless.shutdown();
        }
    }
}

/// The weights mpv uses: those the file names, else a guess from the size.
fn luma(kind: &IMFMediaType) -> Luma {
    // SAFETY: queries on a live media type.
    let (matrix, size) = unsafe {
        (
            kind.GetUINT32(&MF_MT_YUV_MATRIX).unwrap_or(0),
            kind.GetUINT64(&MF_MT_FRAME_SIZE).unwrap_or(0),
        )
    };
    let (width, height) = (size >> 32, size & 0xffff_ffff);
    // The numbers of `MFVideoTransferMatrix`.
    match matrix {
        1 => BT709,
        2 => BT601,
        4 | 5 => BT2020,
        _ if width >= 1280 || height > 576 => BT709,
        _ => BT601,
    }
}

/// Larger than Full HD. From there on the engine's own way to the graphics card's decoder needs two
/// to three times the processor time of FFmpeg's (measured with H.264 at 60 pictures a second).
/// Below, both need the same and the engine needs less memory.
fn is_large(kind: &IMFMediaType) -> bool {
    // SAFETY: a query on a live media type.
    let size = unsafe { kind.GetUINT64(&MF_MT_FRAME_SIZE) }.unwrap_or(0);
    (size >> 32) * (size & 0xffff_ffff) > 1920 * 1088
}

impl Video {
    /// `foreign` decodes with FFmpeg.
    pub fn new(
        device: &ID3D11Device,
        queue: Queue,
        path: &str,
        hardware_decoding: bool,
        foreign: bool,
    ) -> Result<Self> {
        // SAFETY: plain object creation; every interface is kept by the returned value.
        let manager = unsafe {
            let (mut token, mut manager) = (0, None);
            MFCreateDXGIDeviceManager(&mut token, &mut manager)?;
            let manager = manager.ok_or(E_POINTER)?;
            manager.ResetDevice(device, token)?;
            manager
        };
        let mut hdr = None;
        let mut high_range = false;
        let (file, luma) = if path.contains("://") {
            (None, BT709)
        } else {
            let graphics = || {
                hardware_decoding.then(|| Graphics {
                    device: device.clone(),
                    manager: manager.clone(),
                })
            };
            let media: Box<dyn Media> = if foreign {
                let media = Foreign::open(path, graphics())?;
                hdr = media.hdr();
                Box::new(media)
            } else {
                let media = Native::open(path, !hardware_decoding)?;
                // The engine does not map a high dynamic range well by itself.
                high_range = media.is_hdr();
                let better = high_range || hardware_decoding && is_large(&media.kinds()[PICTURE]);
                match better.then(|| Foreign::open(path, graphics())) {
                    Some(Ok(media)) => {
                        hdr = media.hdr();
                        Box::new(media)
                    }
                    _ => Box::new(media),
                }
            };
            let timeline = Timeline::new(media);
            let luma = luma(timeline.kind(PICTURE));
            let endless = Endless::new(timeline.clone(), PICTURE, 0)?;
            (Some((timeline, endless)), luma)
        };
        let origin = match &file {
            Some((_, endless)) => Origin::Endless(endless),
            None => Origin::Address(path),
        };
        let engine = create(&origin, queue, None, Some(&manager), hdr.is_some())?;
        Ok(Self {
            engine,
            device: device.clone(),
            file,
            luma,
            hdr,
            high_range: high_range || hdr.is_some(),
            _manager: manager,
        })
    }

    /// The file, if its sound has to be played separately.
    pub fn separate_sound(&self) -> Option<&Arc<Timeline>> {
        let (timeline, _) = self.file.as_ref()?;
        timeline.has_sound().then_some(timeline)
    }

    /// Where the picture is in the file.
    pub fn position(&self) -> Result<i64> {
        // SAFETY: a query on a live engine.
        let time = unsafe { self.engine.GetCurrentTime() };
        match &self.file {
            Some((_, endless)) => endless.local(time),
            None => Ok((time * SECOND as f64) as i64),
        }
    }

    /// Whether mpv would show the file better: it can use the range of an HDR screen, and it
    /// needs no other library to map the colours to a normal one.
    pub fn better_in_mpv(&self, hdr_screen: impl FnOnce() -> bool) -> bool {
        self.high_range && (self.hdr.is_none() || hdr_screen())
    }

    pub fn hdr(&self) -> Option<Hdr> {
        self.hdr
    }

    pub fn luma(&self) -> Luma {
        self.luma
    }

    /// Connect the engine's swap chain, which changes with the format of the video. Decoded
    /// samples have none before the picture has its place.
    pub fn show(&self, surface: &Surface) -> Result<()> {
        // SAFETY: the handle belongs to the engine and is live.
        let swap_chain = unsafe { self.engine.GetVideoSwapchainHandle()? };
        if swap_chain.is_invalid() {
            return Err(MF_E_NOT_INITIALIZED.into());
        }
        surface.show(swap_chain)
    }

    /// Size of the picture as it is meant to be seen; its pixels need not be square.
    fn size(&self) -> Result<(i32, i32)> {
        let (mut width, mut height, mut across, mut down) = (0, 0, 0, 0);
        // SAFETY: writable outputs.
        unsafe {
            self.engine
                .GetNativeVideoSize(Some(&mut width), Some(&mut height))?;
            self.engine
                .GetVideoAspectRatio(Some(&mut across), Some(&mut down))?;
        }
        if across > 0 && down > 0 {
            width = ((u64::from(height) * u64::from(across) + u64::from(down) / 2)
                / u64::from(down)) as u32;
        }
        Ok((width as i32, height as i32))
    }

    /// The engine always keeps the shape of the picture, so the compositor does the rest.
    pub fn place(&self, scaler: WallpaperScaler, size: (i32, i32)) -> Result<Option<Placed>> {
        let video = self.size()?;
        let Some(layout) = geometry::layout(scaler, video, size) else {
            return Ok(None);
        };
        let (source, target) = (layout.source, layout.target);
        let across = f64::from(target.width) / f64::from(source.width);
        let down = f64::from(target.height) / f64::from(source.height);
        // The engine enlarges linearly, so it draws the pixels as they are and the compositor
        // enlarges them. It reduces well.
        let enlarge = across.max(down) > 1.0;
        // Less than a pixel of difference comes from rounding, not from stretching.
        let drawn = if enlarge {
            (source.width, source.height)
        } else if (across / down - 1.0).abs() * f64::from(target.width.max(target.height)) < 2.0 {
            (target.width, target.height)
        } else {
            let scale = across.max(down);
            let length = |n: i32| (f64::from(n) * scale).round() as i32;
            (length(source.width), length(source.height))
        };
        // SAFETY: the rectangles live through the call.
        unsafe {
            self.engine.UpdateVideoStream(
                Some(&MFVideoNormalizedRect {
                    left: source.x as f32 / video.0 as f32,
                    top: source.y as f32 / video.1 as f32,
                    right: (source.x + source.width) as f32 / video.0 as f32,
                    bottom: (source.y + source.height) as f32 / video.1 as f32,
                }),
                Some(&RECT {
                    left: 0,
                    top: 0,
                    right: drawn.0,
                    bottom: drawn.1,
                }),
                Some(&MFARGB {
                    rgbAlpha: 255,
                    ..Default::default()
                }),
            )?;
        }
        let scale = (
            target.width as f32 / drawn.0 as f32,
            target.height as f32 / drawn.1 as f32,
        );
        let filter = if enlarge {
            Filter::Cubic
        } else {
            Filter::Linear
        };
        Ok(Some(Placed {
            area: target,
            scale,
            filter,
        }))
    }

    /// Volume from 0 to 100, for a stream address.
    pub fn volume(&self, volume: i32) -> Result<()> {
        // SAFETY: live engine and scalar values.
        unsafe {
            self.engine.SetMuted(volume <= 0)?;
            self.engine
                .SetVolume(f64::from(volume.clamp(0, 100)) / 100.0)
        }
    }

    pub fn speed(&self, speed: f64) -> Result<()> {
        // SAFETY: live engine and scalar values.
        unsafe {
            self.engine.SetDefaultPlaybackRate(speed)?;
            self.engine.SetPlaybackRate(speed)
        }
    }

    pub fn pause(&self, paused: bool) -> Result<()> {
        // SAFETY: live engine.
        unsafe {
            if paused {
                self.engine.Pause()
            } else {
                self.engine.Play()
            }
        }
    }

    /// Where a seek by a share of the length goes, from the start or from a position. A stream
    /// without an end has no such place.
    pub fn target(&self, share: f64, from: i64) -> Result<Option<i64>> {
        let length = match &self.file {
            Some((_, endless)) => endless.length()?,
            None => {
                // SAFETY: a query on a live engine.
                let length = unsafe { self.engine.GetDuration() };
                if !length.is_finite() {
                    return Ok(None);
                }
                (length * SECOND as f64) as i64
            }
        };
        let target = from + (share * length as f64).round() as i64;
        Ok(Some(target.clamp(0, (length - 1).max(0))))
    }

    /// Start a seek to a position. The engine ends it with an event, and must have ended the one
    /// before: it can lose a seek that starts earlier.
    pub fn seek(&self, target: i64) -> Result<()> {
        // SAFETY: live engine and scalar values.
        unsafe {
            let time = match &self.file {
                Some((_, endless)) => {
                    let length = endless.length()? as f64 / SECOND as f64;
                    endless.aim(target);
                    // The time line goes on; only the place in the file changes.
                    self.engine.GetCurrentTime().max(length) + 1.0
                }
                None => target as f64 / SECOND as f64,
            };
            self.engine.SetCurrentTime(time)
        }
    }

    /// Whether a picture has come since the last seek. While it is paused, the engine sometimes
    /// takes a picture that it decodes on the way to the target for the target and drops it.
    pub fn has_picture(&self) -> bool {
        // SAFETY: a query on a live engine. A stream address has its own ways to seek.
        self.file.is_none()
            || unsafe { self.engine.OnVideoStreamTick() }.is_ok_and(|time| time >= 0)
    }

    /// The picture that is on the screen, in the size of the video.
    pub fn picture(&self) -> Result<Bitmap> {
        let (width, height) = self.size()?;
        // SAFETY: both textures have the size that is copied, and the mapped rows are read
        // within the pitch the driver reports.
        unsafe {
            let mut shape = D3D11_TEXTURE2D_DESC {
                Width: width as u32,
                Height: height as u32,
                MipLevels: 1,
                ArraySize: 1,
                Format: DXGI_FORMAT_B8G8R8A8_UNORM,
                SampleDesc: DXGI_SAMPLE_DESC {
                    Count: 1,
                    Quality: 0,
                },
                Usage: D3D11_USAGE_DEFAULT,
                BindFlags: D3D11_BIND_RENDER_TARGET.0 as u32,
                ..Default::default()
            };
            let (mut target, mut readable) = (None, None);
            self.device
                .CreateTexture2D(&shape, None, Some(&mut target))?;
            shape.Usage = D3D11_USAGE_STAGING;
            shape.BindFlags = 0;
            shape.CPUAccessFlags = D3D11_CPU_ACCESS_READ.0 as u32;
            self.device
                .CreateTexture2D(&shape, None, Some(&mut readable))?;
            let (target, readable) = (target.ok_or(E_POINTER)?, readable.ok_or(E_POINTER)?);
            self.engine.TransferVideoFrame(
                &target,
                None,
                &RECT {
                    left: 0,
                    top: 0,
                    right: width,
                    bottom: height,
                },
                None,
            )?;
            read(&self.device, &target, &readable, (width, height))
        }
    }

    /// Frames shown and frames that came too late.
    pub fn counts(&self) -> (u32, u32) {
        let count = |which| {
            // SAFETY: queries on a live engine.
            unsafe {
                self.engine
                    .GetStatistics(which)
                    .and_then(|value| PropVariantToUInt32(&value))
                    .unwrap_or(0)
            }
        };
        (
            count(MF_MEDIA_ENGINE_STATISTIC_FRAMES_RENDERED),
            count(MF_MEDIA_ENGINE_STATISTIC_FRAMES_DROPPED),
        )
    }
}

/// Copy a texture to memory.
unsafe fn read(
    device: &ID3D11Device,
    texture: &ID3D11Texture2D,
    readable: &ID3D11Texture2D,
    (width, height): (i32, i32),
) -> Result<Bitmap> {
    let stride = width as usize * 4;
    let mut pixels = Vec::with_capacity(stride * height as usize);
    // SAFETY: the caller's textures have this size; rows are read while the texture is mapped.
    unsafe {
        let context = device.GetImmediateContext()?;
        context.CopyResource(readable, texture);
        let mut mapped = D3D11_MAPPED_SUBRESOURCE::default();
        context.Map(readable, 0, D3D11_MAP_READ, 0, Some(&mut mapped))?;
        for row in 0..height as usize {
            let row = mapped
                .pData
                .cast::<u8>()
                .add(row * mapped.RowPitch as usize);
            pixels.extend_from_slice(std::slice::from_raw_parts(row, stride));
        }
        context.Unmap(readable, 0);
    }
    Ok(Bitmap {
        width,
        height,
        pixels,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_more_than_full_hd_is_large() {
        for (width, height, large) in [
            (1280, 720, false),
            (1920, 1088, false),
            (1088, 1920, false),
            (2560, 1440, true),
            (3840, 2160, true),
        ] {
            // SAFETY: plain values set on a new object.
            let kind = unsafe {
                let kind = MFCreateMediaType().unwrap();
                kind.SetUINT64(&MF_MT_FRAME_SIZE, width << 32 | height)
                    .unwrap();
                kind
            };
            assert_eq!(is_large(&kind), large, "{width}x{height}");
        }
    }
}
