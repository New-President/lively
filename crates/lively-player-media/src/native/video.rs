//! Video through Windows' media engine. It decodes on the graphics card and gives the frames to
//! the desktop compositor through its own swap chain, so this process does nothing for a frame.

use super::colour::{BT601, BT709, BT2020, Luma};
use super::source::{Endless, Extension, Media, Native, SECOND};
use super::surface::Surface;
use crate::geometry::{self, Area};
use crate::picture::Bitmap;
use crate::window::{Event, Queue};
use lively_models::WallpaperScaler;
use std::sync::{Arc, Mutex};
use windows::Win32::Foundation::{E_POINTER, RECT};
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Graphics::Dxgi::Common::{DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_SAMPLE_DESC};
use windows::Win32::Media::MediaFoundation::*;
use windows::Win32::System::Com::StructuredStorage::PropVariantToUInt32;
use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance};
use windows::core::{BSTR, Interface, Result};
use windows_core::ComObject;

#[windows_core::implement(IMFMediaEngineNotify)]
struct Notify(Queue);

impl IMFMediaEngineNotify_Impl for Notify_Impl {
    fn EventNotify(&self, event: u32, first: usize, second: u32) -> Result<()> {
        // The engine also reports its progress several times a second. Nobody needs that.
        if matches!(
            MF_MEDIA_ENGINE_EVENT(event as i32),
            MF_MEDIA_ENGINE_EVENT_FIRSTFRAMEREADY
                | MF_MEDIA_ENGINE_EVENT_FORMATCHANGE
                | MF_MEDIA_ENGINE_EVENT_ERROR
        ) {
            self.0.push(Event::Engine {
                event: event as i32,
                error: second as i32,
                kind: first as i32,
            });
        }
        Ok(())
    }
}

pub struct Video {
    engine: IMFMediaEngineEx,
    device: ID3D11Device,
    /// Absent for a stream address, which the engine opens itself.
    endless: Option<Endless>,
    luma: Luma,
    sound: bool,
    _manager: IMFDXGIDeviceManager,
}

impl Drop for Video {
    fn drop(&mut self) {
        // SAFETY: stops the engine and its callbacks before the window goes.
        unsafe {
            let _ = self.engine.Shutdown();
        }
        if let Some(endless) = &self.endless {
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

impl Video {
    pub fn new(
        device: &ID3D11Device,
        queue: Queue,
        path: &str,
        hardware_decoding: bool,
        sound: bool,
    ) -> Result<Self> {
        let address = path.contains("://");
        let (endless, luma) = if address {
            (None, BT709)
        } else {
            let media = Native::open(path)?;
            let luma = luma(&media.kinds()[0]);
            (Some(Endless::new(Arc::new(media), sound)?), luma)
        };
        // SAFETY: plain object creation; every interface is kept by the returned value.
        unsafe {
            let (mut token, mut manager) = (0, None);
            MFCreateDXGIDeviceManager(&mut token, &mut manager)?;
            let manager = manager.ok_or(E_POINTER)?;
            manager.ResetDevice(device, token)?;

            let mut attributes = None;
            MFCreateAttributes(&mut attributes, 4)?;
            let attributes = attributes.ok_or(E_POINTER)?;
            let notify: IMFMediaEngineNotify = Notify(queue).into();
            attributes.SetUnknown(&MF_MEDIA_ENGINE_CALLBACK, &notify)?;
            attributes.SetUINT32(
                &MF_MEDIA_ENGINE_VIDEO_OUTPUT_FORMAT,
                DXGI_FORMAT_B8G8R8A8_UNORM.0 as u32,
            )?;
            if let Some(endless) = &endless {
                let extension =
                    ComObject::new(Extension(Mutex::new(Some(endless.source().clone()))));
                attributes.SetUnknown(
                    &MF_MEDIA_ENGINE_EXTENSION,
                    &extension.to_interface::<IMFMediaEngineExtension>(),
                )?;
            }
            // Without the device the engine decodes on the processor.
            if hardware_decoding {
                attributes.SetUnknown(&MF_MEDIA_ENGINE_DXGI_MANAGER, &manager)?;
            }
            let factory: IMFMediaEngineClassFactory =
                CoCreateInstance(&CLSID_MFMediaEngineClassFactory, None, CLSCTX_INPROC_SERVER)?;
            let engine: IMFMediaEngineEx = factory.CreateInstance(0, &attributes)?.cast()?;
            engine.EnableWindowlessSwapchainMode(true)?;
            engine.EnableTimeUpdateTimer(false)?;
            engine.SetLoop(true)?;
            engine.SetSource(&BSTR::from(if address { path } else { "lively://file" }))?;
            Ok(Self {
                engine,
                device: device.clone(),
                endless,
                luma,
                sound,
                _manager: manager,
            })
        }
    }

    pub fn luma(&self) -> Luma {
        self.luma
    }

    /// Connect the engine's swap chain, which changes with the format of the video.
    pub fn show(&self, surface: &Surface) -> Result<()> {
        // SAFETY: the handle belongs to the engine and is live.
        surface.show(unsafe { self.engine.GetVideoSwapchainHandle()? })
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

    /// Returns the part of the window that the picture covers, and how far the compositor has to
    /// stretch what the engine draws: the engine itself always keeps the shape of the picture.
    pub fn place(
        &self,
        scaler: WallpaperScaler,
        size: (i32, i32),
    ) -> Result<Option<(Area, (f32, f32))>> {
        let video = self.size()?;
        let Some(layout) = geometry::layout(scaler, video, size) else {
            return Ok(None);
        };
        let (source, target) = (layout.source, layout.target);
        let across = f64::from(target.width) / f64::from(source.width);
        let down = f64::from(target.height) / f64::from(source.height);
        // Less than a pixel of difference comes from rounding, not from stretching.
        let drawn =
            if (across / down - 1.0).abs() * f64::from(target.width.max(target.height)) < 2.0 {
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
        Ok(Some((target, scale)))
    }

    /// Volume from 0 to 100. A sound stream nobody hears is not decoded.
    pub fn volume(&mut self, volume: i32) -> Result<()> {
        let sound = volume > 0;
        // SAFETY: live engine and scalar values.
        unsafe {
            if sound != self.sound {
                self.sound = sound;
                if self.engine.GetNumberOfStreams().unwrap_or(0) > 1 {
                    self.engine.SetStreamSelection(1, sound)?;
                    self.engine.ApplyStreamSelections()?;
                }
            }
            self.engine.SetMuted(!sound)?;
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

    /// Seek to a share of the length, from the start or from here.
    pub fn seek(&self, share: f64, relative: bool) -> Result<()> {
        // SAFETY: live engine and scalar values.
        unsafe {
            let now = self.engine.GetCurrentTime();
            let Some(endless) = &self.endless else {
                let length = self.engine.GetDuration();
                if !length.is_finite() {
                    return Ok(());
                }
                let from = if relative { now } else { 0.0 };
                return self
                    .engine
                    .SetCurrentTime((from + share * length).clamp(0.0, length));
            };
            let length = endless.length();
            let from = if relative {
                endless.local((now * SECOND as f64) as i64)
            } else {
                0
            };
            let target = (from + (share * length as f64) as i64).clamp(0, (length - 1).max(0));
            endless.aim(target);
            // The time line goes on; only the place in the file changes.
            self.engine
                .SetCurrentTime(now.max(length as f64 / SECOND as f64) + 1.0)
        }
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
