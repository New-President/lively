//! Files that Windows cannot open or decode, through FFmpeg. Its library is loaded when the
//! first such file comes, and lies in a file of its own, `lively-ffmpeg.dll`
//! (`scripts/ffmpeg/bridge.c`). The media engine gets decoded pictures and sound.

use super::hdr::{Encoding, Hdr};
use super::source::{Media, SOUND, Track};
use std::ffi::{CString, c_char, c_void};
use std::path::PathBuf;
use std::sync::OnceLock;
use windows::Win32::Foundation::{E_FAIL, E_INVALIDARG, E_POINTER, ERROR_MOD_NOT_FOUND};
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Media::MediaFoundation::*;
use windows::Win32::System::LibraryLoader::{
    GetProcAddress, LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR, LOAD_LIBRARY_SEARCH_SYSTEM32, LoadLibraryExW,
};
use windows::core::{Error, HSTRING, Interface, PCSTR, Result, s};

const VERSION: i32 = 3;
/// Enough for 4K; more threads only cost more memory.
const THREADS: i32 = 4;

/// `Info` of bridge.c.
#[repr(C)]
#[derive(Default, Clone, std::marker::Copy)]
struct Info {
    width: i32,
    height: i32,
    aspect_across: i32,
    aspect_down: i32,
    rate: i32,
    rate_base: i32,
    format: i32,
    full_range: i32,
    matrix: i32,
    primaries: i32,
    transfer: i32,
    sample_rate: i32,
    channels: i32,
    peak: i32,
    duration: i64,
}

type Next = unsafe extern "C" fn(*mut c_void, *mut i64, *mut i64) -> i32;
type Copy = unsafe extern "C" fn(*mut c_void, *mut u8, i32) -> i32;
type Seek = unsafe extern "C" fn(*mut c_void, i64) -> i32;
type Close = unsafe extern "C" fn(*mut c_void);
type Texture = unsafe extern "C" fn(*mut c_void, *mut i32) -> *mut c_void;
type Open =
    unsafe extern "C" fn(*const c_char, i32, i32, *mut c_void, *mut Info, *mut i32) -> *mut c_void;

/// The functions of the library, which stays loaded.
struct Bridge {
    open: Open,
    next: Next,
    copy: Copy,
    texture: Texture,
    seek: Seek,
    close: Close,
}

fn library() -> Option<PathBuf> {
    // For the tests; a finished program loads nothing but its own file.
    if cfg!(debug_assertions)
        && let Some(path) = std::env::var_os("LIVELY_FFMPEG")
    {
        return std::path::absolute(path).ok();
    }
    let program = std::env::current_exe().ok()?;
    Some(program.parent()?.join("lively-ffmpeg.dll"))
}

impl Bridge {
    fn load() -> Result<Self> {
        let path = library().ok_or(E_FAIL)?;
        if !path.is_file() {
            return Err(ERROR_MOD_NOT_FOUND.into());
        }
        // SAFETY: the library is the app's own, given by its full path. The types of its functions
        // are those of bridge.c, whose version is checked before any other call.
        unsafe {
            let module = LoadLibraryExW(
                &HSTRING::from(path.as_os_str()),
                None,
                LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR | LOAD_LIBRARY_SEARCH_SYSTEM32,
            )?;
            let find = |name: PCSTR| GetProcAddress(module, name).ok_or_else(Error::from_thread);
            type Any = unsafe extern "system" fn() -> isize;
            let version: unsafe extern "C" fn() -> i32 =
                std::mem::transmute::<Any, _>(find(s!("bridge_version"))?);
            if version() != VERSION {
                return Err(E_FAIL.into());
            }
            Ok(Self {
                open: std::mem::transmute::<Any, Open>(find(s!("bridge_open"))?),
                next: std::mem::transmute::<Any, Next>(find(s!("bridge_next"))?),
                copy: std::mem::transmute::<Any, Copy>(find(s!("bridge_copy"))?),
                texture: std::mem::transmute::<Any, Texture>(find(s!("bridge_texture"))?),
                seek: std::mem::transmute::<Any, Seek>(find(s!("bridge_seek"))?),
                close: std::mem::transmute::<Any, Close>(find(s!("bridge_close"))?),
            })
        }
    }

    fn get() -> Result<&'static Self> {
        static BRIDGE: OnceLock<Result<Bridge>> = OnceLock::new();
        BRIDGE
            .get_or_init(Self::load)
            .as_ref()
            .map_err(Error::clone)
    }
}

/// The graphics card's part of decoding.
#[derive(Clone)]
pub struct Graphics {
    pub device: ID3D11Device,
    pub manager: IMFDXGIDeviceManager,
}

/// Textures for the media engine. The decoder's own are few and it uses them again at once.
struct Textures {
    allocator: IMFVideoSampleAllocatorEx,
    context: ID3D11DeviceContext,
}

/// The engine holds a few pictures; more than this means that it does not give them back.
const TEXTURES: u32 = 20;

impl Textures {
    fn new(graphics: &Graphics, kind: &IMFMediaType) -> Result<Self> {
        // SAFETY: live objects; the allocator keeps what it needs of them.
        unsafe {
            let mut allocator = std::ptr::null_mut();
            MFCreateVideoSampleAllocatorEx(&IMFVideoSampleAllocatorEx::IID, &mut allocator)?;
            let allocator = IMFVideoSampleAllocatorEx::from_raw(allocator);
            allocator.SetDirectXManager(&graphics.manager)?;
            let mut attributes = None;
            MFCreateAttributes(&mut attributes, 1)?;
            let attributes = attributes.ok_or(E_POINTER)?;
            // The engine's video processor reads no texture without the second flag.
            let bind = (D3D11_BIND_SHADER_RESOURCE.0 | D3D11_BIND_RENDER_TARGET.0) as u32;
            attributes.SetUINT32(&MF_SA_D3D11_BINDFLAGS, bind)?;
            allocator.InitializeSampleAllocatorEx(2, TEXTURES, &attributes, kind)?;
            Ok(Self {
                allocator,
                context: graphics.device.GetImmediateContext()?,
            })
        }
    }

    /// Copy one picture of the decoder.
    fn copy(&self, from: &ID3D11Texture2D, index: u32, info: &Info) -> Result<IMFSample> {
        // SAFETY: live objects of one device; the box lies within both textures.
        unsafe {
            let sample = loop {
                match self.allocator.AllocateSample() {
                    // The engine gives one back within a frame.
                    Err(error) if error.code() == MF_E_SAMPLEALLOCATOR_EMPTY => {
                        std::thread::sleep(std::time::Duration::from_millis(2));
                    }
                    other => break other?,
                }
            };
            let buffer: IMFDXGIBuffer = sample.GetBufferByIndex(0)?.cast()?;
            let mut texture = std::ptr::null_mut();
            buffer.GetResource(&ID3D11Texture2D::IID, &mut texture)?;
            let texture = ID3D11Texture2D::from_raw(texture);
            let area = D3D11_BOX {
                left: 0,
                top: 0,
                front: 0,
                right: info.width as u32,
                bottom: info.height as u32,
                back: 1,
            };
            let place = buffer.GetSubresourceIndex()?;
            self.context
                .CopySubresourceRegion(&texture, place, 0, 0, 0, from, index, Some(&area));
            Ok(sample)
        }
    }
}

struct Reader {
    bridge: &'static Bridge,
    handle: *mut c_void,
    info: Info,
    graphics: Option<Graphics>,
    textures: Option<Textures>,
}

impl Drop for Reader {
    fn drop(&mut self) {
        // SAFETY: the handle came from `open` and is closed once.
        unsafe { (self.bridge.close)(self.handle) }
    }
}

impl Reader {
    fn open(path: &CString, sound: bool, graphics: Option<Graphics>) -> Result<Self> {
        let bridge = Bridge::get()?;
        let (mut info, mut error) = (Info::default(), 0);
        let device = graphics
            .as_ref()
            .map_or(std::ptr::null_mut(), |g| g.device.as_raw());
        // SAFETY: the path ends in a zero, the device is live or null, the outputs are writable.
        let handle = unsafe {
            let sound = sound.into();
            (bridge.open)(path.as_ptr(), sound, THREADS, device, &mut info, &mut error)
        };
        if handle.is_null() {
            return Err(MF_E_INVALIDMEDIATYPE.into());
        }
        Ok(Self {
            bridge,
            handle,
            info,
            graphics,
            textures: None,
        })
    }

    /// What was decoded on the graphics card.
    fn texture(&mut self) -> Result<Option<IMFSample>> {
        let mut index = 0;
        // SAFETY: a live reader; the texture belongs to it and stays until the next picture.
        let texture = unsafe { (self.bridge.texture)(self.handle, &mut index) };
        // SAFETY: as above.
        let texture = unsafe { ID3D11Texture2D::from_raw_borrowed(&texture) };
        let (Some(texture), Some(graphics)) = (texture, &self.graphics) else {
            return Ok(None);
        };
        if self.textures.is_none() {
            self.textures = Some(Textures::new(graphics, &picture_kind(&self.info)?)?);
        }
        let textures = self.textures.as_ref().ok_or(E_POINTER)?;
        textures.copy(texture, index as u32, &self.info).map(Some)
    }

    /// What was decoded on the processor.
    fn memory(&mut self, size: i32) -> Result<IMFSample> {
        // SAFETY: a live reader; the buffer has the size that is asked for and is only written
        // while it is locked.
        unsafe {
            let buffer = MFCreateMemoryBuffer(size as u32)?;
            let mut data = std::ptr::null_mut();
            buffer.Lock(&mut data, None, None)?;
            let copied = (self.bridge.copy)(self.handle, data, size);
            buffer.Unlock()?;
            if copied < 0 {
                return Err(MF_E_INVALID_FILE_FORMAT.into());
            }
            buffer.SetCurrentLength(copied as u32)?;
            let sample = MFCreateSample()?;
            sample.AddBuffer(&buffer)?;
            Ok(sample)
        }
    }
}

impl Track for Reader {
    fn read(&mut self) -> Result<Option<IMFSample>> {
        let (mut time, mut duration) = (0, 0);
        // SAFETY: a live reader and writable outputs.
        let size = unsafe { (self.bridge.next)(self.handle, &mut time, &mut duration) };
        if size < 0 {
            return Err(MF_E_INVALID_FILE_FORMAT.into());
        }
        if size == 0 {
            return Ok(None);
        }
        let sample = match self.texture()? {
            Some(sample) => sample,
            None => self.memory(size)?,
        };
        // SAFETY: plain values set on a sample that is used here only.
        unsafe {
            sample.SetSampleTime(time)?;
            sample.SetSampleDuration(duration)?;
            sample.SetUINT32(&MFSampleExtension_CleanPoint, 1)?;
            Ok(Some(sample))
        }
    }

    fn seek(&mut self, time: i64) -> Result<()> {
        // SAFETY: a live reader.
        match unsafe { (self.bridge.seek)(self.handle, time) } {
            0 => Ok(()),
            _ => Err(MF_E_INVALIDREQUEST.into()),
        }
    }
}

fn pair(high: i32, low: i32) -> u64 {
    (high as u32 as u64) << 32 | u64::from(low as u32)
}

/// The names Media Foundation has for the numbers of ITU-T H.273.
fn matrix(number: i32) -> Option<MFVideoTransferMatrix> {
    Some(match number {
        1 => MFVideoTransferMatrix_BT709,
        5 | 6 => MFVideoTransferMatrix_BT601,
        7 => MFVideoTransferMatrix_SMPTE240M,
        9 => MFVideoTransferMatrix_BT2020_10,
        _ => return None,
    })
}

fn primaries(number: i32) -> Option<MFVideoPrimaries> {
    Some(match number {
        1 => MFVideoPrimaries_BT709,
        4 => MFVideoPrimaries_BT470_2_SysM,
        5 => MFVideoPrimaries_BT470_2_SysBG,
        6 => MFVideoPrimaries_SMPTE170M,
        7 => MFVideoPrimaries_SMPTE240M,
        9 => MFVideoPrimaries_BT2020,
        _ => return None,
    })
}

fn transfer(number: i32) -> Option<MFVideoTransferFunction> {
    Some(match number {
        1 | 6 | 14 | 15 => MFVideoTransFunc_709,
        4 => MFVideoTransFunc_22,
        5 => MFVideoTransFunc_28,
        8 => MFVideoTransFunc_10,
        13 => MFVideoTransFunc_sRGB,
        _ => return None,
    })
}

impl Info {
    fn hdr(&self) -> Option<Hdr> {
        let encoding = match self.transfer {
            16 => Encoding::Pq,
            18 => Encoding::Hlg,
            _ => return None,
        };
        let peak = (self.peak > 0).then_some(f64::from(self.peak));
        Some(Hdr { encoding, peak })
    }
}

fn picture_kind(info: &Info) -> Result<IMFMediaType> {
    let (width, height) = (info.width, info.height);
    let (subtype, stride, size) = match info.format {
        0 => (MFVideoFormat_NV12, width, width * height / 2 * 3),
        1 => (MFVideoFormat_P010, width * 2, width * height * 3),
        _ => (MFVideoFormat_RGB32, width * 4, width * height * 4),
    };
    // SAFETY: plain values set on a new object.
    unsafe {
        let kind = MFCreateMediaType()?;
        kind.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)?;
        kind.SetGUID(&MF_MT_SUBTYPE, &subtype)?;
        kind.SetUINT64(&MF_MT_FRAME_SIZE, pair(width, height))?;
        if info.rate > 0 && info.rate_base > 0 {
            kind.SetUINT64(&MF_MT_FRAME_RATE, pair(info.rate, info.rate_base))?;
        }
        let aspect = pair(info.aspect_across, info.aspect_down);
        kind.SetUINT64(&MF_MT_PIXEL_ASPECT_RATIO, aspect)?;
        kind.SetUINT32(&MF_MT_INTERLACE_MODE, MFVideoInterlace_Progressive.0 as u32)?;
        kind.SetUINT32(&MF_MT_DEFAULT_STRIDE, stride as u32)?;
        kind.SetUINT32(&MF_MT_SAMPLE_SIZE, size as u32)?;
        kind.SetUINT32(&MF_MT_FIXED_SIZE_SAMPLES, 1)?;
        kind.SetUINT32(&MF_MT_ALL_SAMPLES_INDEPENDENT, 1)?;
        if info.format < 2 {
            let range = if info.full_range != 0 {
                MFNominalRange_0_255
            } else {
                MFNominalRange_16_235
            };
            kind.SetUINT32(&MF_MT_VIDEO_NOMINAL_RANGE, range.0 as u32)?;
            if let Some(matrix) = matrix(info.matrix) {
                kind.SetUINT32(&MF_MT_YUV_MATRIX, matrix.0 as u32)?;
            }
        }
        if info.hdr().is_some() {
            // The engine must not change these values, so they pass for those of a normal picture.
            kind.SetUINT32(&MF_MT_VIDEO_PRIMARIES, MFVideoPrimaries_BT709.0 as u32)?;
            kind.SetUINT32(&MF_MT_TRANSFER_FUNCTION, MFVideoTransFunc_709.0 as u32)?;
            return Ok(kind);
        }
        if let Some(primaries) = primaries(info.primaries) {
            kind.SetUINT32(&MF_MT_VIDEO_PRIMARIES, primaries.0 as u32)?;
        }
        if let Some(transfer) = transfer(info.transfer) {
            kind.SetUINT32(&MF_MT_TRANSFER_FUNCTION, transfer.0 as u32)?;
        }
        Ok(kind)
    }
}

fn sound_kind(info: &Info) -> Result<IMFMediaType> {
    let (rate, frame) = (info.sample_rate as u32, info.channels as u32 * 4);
    if rate == 0 || frame == 0 {
        return Err(E_INVALIDARG.into());
    }
    // SAFETY: plain values set on a new object.
    unsafe {
        let kind = MFCreateMediaType()?;
        kind.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Audio)?;
        kind.SetGUID(&MF_MT_SUBTYPE, &MFAudioFormat_Float)?;
        kind.SetUINT32(&MF_MT_AUDIO_NUM_CHANNELS, info.channels as u32)?;
        kind.SetUINT32(&MF_MT_AUDIO_SAMPLES_PER_SECOND, rate)?;
        kind.SetUINT32(&MF_MT_AUDIO_BITS_PER_SAMPLE, 32)?;
        kind.SetUINT32(&MF_MT_AUDIO_BLOCK_ALIGNMENT, frame)?;
        kind.SetUINT32(&MF_MT_AUDIO_AVG_BYTES_PER_SECOND, rate * frame)?;
        kind.SetUINT32(&MF_MT_ALL_SAMPLES_INDEPENDENT, 1)?;
        Ok(kind)
    }
}

/// A file FFmpeg reads and decodes.
pub struct Foreign {
    path: CString,
    graphics: Option<Graphics>,
    kinds: Vec<IMFMediaType>,
    duration: i64,
    hdr: Option<Hdr>,
}
// SAFETY: media types are free-threaded and are not changed after `open`.
unsafe impl Send for Foreign {}
// SAFETY: as above.
unsafe impl Sync for Foreign {}

impl Foreign {
    /// Decodes on the graphics card with `graphics`, if the card knows the format.
    pub fn open(path: &str, graphics: Option<Graphics>) -> Result<Self> {
        let path = CString::new(path).map_err(|_| E_INVALIDARG)?;
        let picture = Reader::open(&path, false, None)?;
        let mut kinds = vec![picture_kind(&picture.info)?];
        if let Ok(sound) = Reader::open(&path, true, None)
            && let Ok(kind) = sound_kind(&sound.info)
        {
            kinds.push(kind);
        }
        Ok(Self {
            path,
            graphics,
            kinds,
            duration: picture.info.duration,
            hdr: picture.info.hdr(),
        })
    }

    pub fn hdr(&self) -> Option<Hdr> {
        self.hdr
    }
}

impl Media for Foreign {
    fn kinds(&self) -> &[IMFMediaType] {
        &self.kinds
    }
    fn duration(&self) -> i64 {
        self.duration
    }
    fn open(&self, index: usize) -> Result<Box<dyn Track>> {
        if index >= self.kinds.len() {
            return Err(E_POINTER.into());
        }
        Ok(Box::new(Reader::open(
            &self.path,
            index == SOUND,
            self.graphics.clone(),
        )?))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Silent MP3 frames, each a header and zeros: 128 kbit/s, 44.1 kHz.
    fn frames(mono: bool, count: usize) -> Vec<u8> {
        let mut frame = [0; 417];
        frame[..4].copy_from_slice(&[0xFF, 0xFB, 0x90, if mono { 0xC0 } else { 0 }]);
        frame.repeat(count)
    }

    #[test]
    #[ignore = "requires LIVELY_FFMPEG"]
    fn sound_that_changes_its_channels_keeps_the_layout_it_began_with() {
        let file = tempfile::Builder::new().suffix(".mp3").tempfile().unwrap();
        let sound = [frames(false, 60), frames(true, 60)].concat();
        std::fs::write(file.path(), sound).unwrap();
        let path = CString::new(file.path().to_str().unwrap()).unwrap();
        let mut reader = Reader::open(&path, true, None).unwrap();
        assert_eq!((reader.info.channels, reader.info.sample_rate), (2, 44100));
        let mut bytes = 0;
        while let Some(sample) = reader.read().unwrap() {
            // SAFETY: a query on a live sample.
            bytes += unsafe { sample.GetTotalLength() }.unwrap();
        }
        // The decoder can leave out a few frames at the start and at the change.
        let seen = bytes / (1152 * 2 * 4);
        assert!((100..=121).contains(&seen), "{seen} frames");
    }
}
