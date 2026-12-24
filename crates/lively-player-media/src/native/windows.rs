//! Reads and decodes files with Windows' own codecs, for a build without FFmpeg's library.

use super::colour::{BT601, BT709, BT2020};
use super::hdr::{Encoding, Hdr};
use super::media::{Format, Media, Picture, Pictures, Pixels, Samples, Stream};
use std::sync::{Mutex, OnceLock};
use windows::Win32::Foundation::E_POINTER;
use windows::Win32::Graphics::Direct3D11::{ID3D11Device, ID3D11Texture2D};
use windows::Win32::Media::MediaFoundation::*;
use windows::Win32::System::Com::StructuredStorage::{
    PROPVARIANT, PropVariantToInt64, PropVariantToUInt32,
};
use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx};
use windows::core::{GUID, HSTRING, Interface, Result};

/// A file that Media Foundation can take apart and decode.
pub struct Native {
    path: HSTRING,
    kind: Stream,
    /// The graphics card may decode the pictures.
    hardware: bool,
    manager: Mutex<Option<IMFDXGIDeviceManager>>,
}
// SAFETY: the manager is made for use from any thread.
unsafe impl Send for Native {}
// SAFETY: as above.
unsafe impl Sync for Native {}

fn start() -> Result<()> {
    static STARTED: OnceLock<Result<()>> = OnceLock::new();
    // SAFETY: both stay for as long as the process lives. The thread can have COM already.
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        STARTED
            .get_or_init(|| MFStartup((MF_SDK_VERSION << 16) | MF_API_VERSION, MFSTARTUP_LITE))
            .clone()
    }
}

fn numbers(value: Result<u64>) -> (i32, i32) {
    let value = value.unwrap_or(0);
    ((value >> 32) as i32, value as i32)
}

/// What the file says, without the duration.
#[allow(non_upper_case_globals)]
fn stream(kind: &IMFMediaType, format: Format) -> Stream {
    // SAFETY: queries on a live media type.
    let number = |key: &GUID| unsafe { kind.GetUINT32(key) }.unwrap_or(0) as i32;
    // SAFETY: as above.
    let pair = |key: &GUID| numbers(unsafe { kind.GetUINT64(key) });
    let size = pair(&MF_MT_FRAME_SIZE);
    let encoding = match MFVideoTransferFunction(number(&MF_MT_TRANSFER_FUNCTION)) {
        MFVideoTransFunc_2084 => Some(Encoding::Pq),
        MFVideoTransFunc_HLG => Some(Encoding::Hlg),
        _ => None,
    };
    let peak = number(&MF_MT_MAX_LUMINANCE_LEVEL);
    // What the file names, else what mpv guesses from the size.
    let luma = match MFVideoTransferMatrix(number(&MF_MT_YUV_MATRIX)) {
        MFVideoTransferMatrix_BT709 => BT709,
        MFVideoTransferMatrix_BT601 => BT601,
        MFVideoTransferMatrix_BT2020_10 | MFVideoTransferMatrix_BT2020_12 => BT2020,
        _ if size.0 >= 1280 || size.1 > 576 => BT709,
        _ => BT601,
    };
    Stream {
        size: (size.0 & !1, size.1 & !1),
        aspect: pair(&MF_MT_PIXEL_ASPECT_RATIO),
        format,
        full_range: number(&MF_MT_VIDEO_NOMINAL_RANGE) == MFNominalRange_0_255.0,
        luma,
        // The same guess for the primaries.
        wide: match number(&MF_MT_VIDEO_PRIMARIES) {
            0 => luma == BT2020,
            primaries => primaries == MFVideoPrimaries_BT2020.0,
        },
        hdr: encoding.map(|encoding| Hdr {
            encoding,
            peak: (peak > 0).then_some(f64::from(peak)),
        }),
        duration: 0,
    }
}

impl Native {
    pub fn open(path: &str, device: &ID3D11Device, hardware: bool) -> Result<Self> {
        start()?;
        let manager = hardware.then(|| share(device)).transpose()?;
        let path = HSTRING::from(path);
        let track = Track::new(&path, true, manager.as_ref())?;
        // SAFETY: queries on a live reader.
        let (kind, duration) = unsafe {
            let kind = track.reader.GetNativeMediaType(track.number, 0)?;
            let duration = track
                .reader
                .GetPresentationAttribute(MF_SOURCE_READER_MEDIASOURCE.0 as u32, &MF_PD_DURATION)
                .and_then(|value| PropVariantToInt64(&value));
            (stream(&kind, track.format), duration.unwrap_or(0))
        };
        Ok(Self {
            path,
            kind: Stream { duration, ..kind },
            hardware,
            manager: Mutex::new(manager),
        })
    }
}

/// Lets decoders use the graphics card.
fn share(device: &ID3D11Device) -> Result<IMFDXGIDeviceManager> {
    let (mut token, mut manager) = (0, None);
    // SAFETY: writable outputs and a live device.
    unsafe {
        MFCreateDXGIDeviceManager(&mut token, &mut manager)?;
        let manager = manager.ok_or(E_POINTER)?;
        manager.ResetDevice(device, token)?;
        Ok(manager)
    }
}

impl Media for Native {
    fn kind(&self) -> &Stream {
        &self.kind
    }
    fn pictures(&self) -> Result<Box<dyn Pictures>> {
        start()?;
        let manager = self.manager.lock().unwrap().clone();
        Ok(Box::new(Track::new(&self.path, true, manager.as_ref())?))
    }
    fn sound(&self) -> Result<Box<dyn Samples>> {
        start()?;
        Ok(Box::new(Track::new(&self.path, false, None)?))
    }
    fn device(&self, device: Option<&ID3D11Device>) -> Result<()> {
        let device = device.filter(|_| self.hardware);
        *self.manager.lock().unwrap() = device.map(share).transpose()?;
        Ok(())
    }
}

/// One decoded stream of a file.
struct Track {
    path: HSTRING,
    reader: IMFSourceReader,
    manager: Option<IMFDXGIDeviceManager>,
    number: u32,
    picture: bool,
    format: Format,
    rate: (u32, usize),
    /// A WebM file without an index cannot, and its source never returns from a try.
    can_seek: bool,
    memory: Vec<u8>,
}
// SAFETY: the reader is made for use from any thread.
unsafe impl Send for Track {}

fn reader(path: &HSTRING, manager: Option<&IMFDXGIDeviceManager>) -> Result<IMFSourceReader> {
    // SAFETY: plain object creation. A byte stream keeps '#' and '%' in file names as they are.
    unsafe {
        let stream = MFCreateFile(
            MF_ACCESSMODE_READ,
            MF_OPENMODE_FAIL_IF_NOT_EXIST,
            MF_FILEFLAGS_NONE,
            path,
        )?;
        // The name tells the format where the content does not.
        if let Ok(attributes) = stream.cast::<IMFAttributes>() {
            attributes.SetString(&MF_BYTESTREAM_ORIGIN_NAME, path)?;
        }
        let mut attributes = None;
        MFCreateAttributes(&mut attributes, 1)?;
        let attributes = attributes.ok_or(E_POINTER)?;
        if let Some(manager) = manager {
            attributes.SetUnknown(&MF_SOURCE_READER_D3D_MANAGER, manager)?;
        }
        MFCreateSourceReaderFromByteStream(&stream, &attributes)
    }
}

impl Track {
    fn new(path: &HSTRING, picture: bool, manager: Option<&IMFDXGIDeviceManager>) -> Result<Self> {
        let reader = reader(path, manager)?;
        let wanted = if picture {
            MFMediaType_Video
        } else {
            MFMediaType_Audio
        };
        // SAFETY: calls on a live reader and new media types; an unknown number ends the walk.
        unsafe {
            // The first stream, as mpv picks without a better hint.
            let mut number = 0;
            while reader
                .GetNativeMediaType(number, 0)?
                .GetGUID(&MF_MT_MAJOR_TYPE)?
                != wanted
            {
                number += 1;
            }
            reader.SetStreamSelection(MF_SOURCE_READER_ALL_STREAMS.0 as u32, false)?;
            reader.SetStreamSelection(number, true)?;
            let decode = |subtype: &GUID| -> Result<()> {
                let kind = MFCreateMediaType()?;
                kind.SetGUID(&MF_MT_MAJOR_TYPE, &wanted)?;
                kind.SetGUID(&MF_MT_SUBTYPE, subtype)?;
                reader.SetCurrentMediaType(number, None, &kind)
            };
            let mut format = Format::Nv12;
            let mut rate = (0, 0);
            if picture {
                // A decoder offers the first only for more than 8 bits.
                if decode(&MFVideoFormat_P010).is_ok() {
                    format = Format::P010;
                } else {
                    decode(&MFVideoFormat_NV12)?;
                }
            } else {
                decode(&MFAudioFormat_Float)?;
                let kind = reader.GetCurrentMediaType(number)?;
                rate = (
                    kind.GetUINT32(&MF_MT_AUDIO_SAMPLES_PER_SECOND)?,
                    kind.GetUINT32(&MF_MT_AUDIO_NUM_CHANNELS)? as usize,
                );
            }
            let can_seek = reader
                .GetPresentationAttribute(
                    MF_SOURCE_READER_MEDIASOURCE.0 as u32,
                    &MF_SOURCE_READER_MEDIASOURCE_CHARACTERISTICS,
                )
                .and_then(|value| PropVariantToUInt32(&value))
                .is_ok_and(|a| a & MFMEDIASOURCE_CAN_SEEK.0 as u32 != 0);
            Ok(Self {
                path: path.clone(),
                reader,
                manager: manager.cloned(),
                number,
                picture,
                format,
                rate,
                can_seek,
                memory: Vec::new(),
            })
        }
    }

    fn sample(&mut self) -> Result<Option<IMFSample>> {
        loop {
            let (mut flags, mut sample) = (0, None);
            // SAFETY: writable outputs that live through the call.
            unsafe {
                self.reader.ReadSample(
                    self.number,
                    0,
                    None,
                    Some(&mut flags),
                    None,
                    Some(&mut sample),
                )?;
            }
            if sample.is_some() || flags & MF_SOURCE_READERF_ENDOFSTREAM.0 as u32 != 0 {
                return Ok(sample);
            }
        }
    }

    fn go(&mut self, time: i64) -> Result<()> {
        if self.can_seek {
            // SAFETY: the position is a valid 64 bit value in the default time format.
            return unsafe {
                self.reader
                    .SetCurrentPosition(&GUID::zeroed(), &PROPVARIANT::from(time))
            };
        }
        // Whoever asked leaves out what comes before.
        *self = Self::new(&self.path, self.picture, self.manager.as_ref())?;
        Ok(())
    }

    /// Copy a sample's bytes to the end of `out`.
    fn bytes(sample: &IMFSample, out: &mut Vec<u8>) -> Result<()> {
        // SAFETY: the bytes are read while the buffer is locked.
        unsafe {
            let buffer = sample.ConvertToContiguousBuffer()?;
            let (mut data, mut length) = (std::ptr::null_mut(), 0);
            buffer.Lock(&mut data, None, Some(&mut length))?;
            out.extend_from_slice(std::slice::from_raw_parts(data, length as usize));
            buffer.Unlock()
        }
    }
}

impl Pictures for Track {
    fn next(&mut self) -> Result<Option<Picture>> {
        let Some(sample) = self.sample()? else {
            return Ok(None);
        };
        // SAFETY: queries on live objects; the texture comes with a reference of its own.
        unsafe {
            let start = sample.GetSampleTime()?;
            let duration = sample.GetSampleDuration().unwrap_or(0);
            let buffer = sample.GetBufferByIndex(0)?;
            let pixels = if let Ok(buffer) = buffer.cast::<IMFDXGIBuffer>() {
                let mut texture = std::ptr::null_mut();
                buffer.GetResource(&ID3D11Texture2D::IID, &mut texture)?;
                let texture = ID3D11Texture2D::from_raw(texture);
                Pixels::Texture(texture, buffer.GetSubresourceIndex()?, Some(sample.cast()?))
            } else {
                self.memory.clear();
                Self::bytes(&sample, &mut self.memory)?;
                // Only the decoded pictures tell the real size of their memory.
                let kind = self.reader.GetCurrentMediaType(self.number)?;
                let (width, _) = numbers(kind.GetUINT64(&MF_MT_FRAME_SIZE));
                let bytes = if self.format == Format::P010 { 2 } else { 1 };
                let stride = kind
                    .GetUINT32(&MF_MT_DEFAULT_STRIDE)
                    .unwrap_or((width * bytes) as u32) as usize;
                Pixels::Memory {
                    stride,
                    rows: self.memory.len() * 2 / 3 / stride.max(1),
                }
            };
            Ok(Some(Picture {
                pixels,
                start,
                duration,
            }))
        }
    }

    fn memory(&self) -> &[u8] {
        &self.memory
    }

    fn seek(&mut self, time: i64) -> Result<()> {
        self.go(time)
    }
}

impl Samples for Track {
    fn format(&self) -> (u32, usize) {
        self.rate
    }

    fn read(&mut self, out: &mut Vec<f32>) -> Result<Option<i64>> {
        let Some(sample) = self.sample()? else {
            return Ok(None);
        };
        self.memory.clear();
        Self::bytes(&sample, &mut self.memory)?;
        let numbers = self.memory.as_chunks::<4>().0;
        out.extend(numbers.iter().map(|v| f32::from_le_bytes(*v)));
        // SAFETY: a query on a live sample.
        Ok(Some(unsafe { sample.GetSampleTime()? }))
    }

    fn seek(&mut self, time: i64) -> Result<()> {
        self.go(time)
    }
}
