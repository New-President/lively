//! Files that Windows cannot open or decode, through FFmpeg. Its library is loaded when the
//! first such file comes, and lies in a file of its own, `lively-ffmpeg.dll`
//! (`scripts/ffmpeg/bridge.c`). The media engine gets decoded pictures and sound.

use super::source::{Media, SOUND, Track};
use std::ffi::{CString, c_char, c_void};
use std::path::PathBuf;
use std::sync::OnceLock;
use windows::Win32::Foundation::{E_FAIL, E_INVALIDARG, E_POINTER, ERROR_MOD_NOT_FOUND};
use windows::Win32::Media::MediaFoundation::*;
use windows::Win32::System::LibraryLoader::{
    GetProcAddress, LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR, LOAD_LIBRARY_SEARCH_SYSTEM32, LoadLibraryExW,
};
use windows::core::{Error, HSTRING, PCSTR, Result, s};

const VERSION: i32 = 1;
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
    duration: i64,
}

type Next = unsafe extern "C" fn(*mut c_void, *mut i64, *mut i64) -> i32;
type Copy = unsafe extern "C" fn(*mut c_void, *mut u8, i32) -> i32;
type Seek = unsafe extern "C" fn(*mut c_void, i64) -> i32;
type Close = unsafe extern "C" fn(*mut c_void);
type Open = unsafe extern "C" fn(*const c_char, i32, i32, *mut Info, *mut i32) -> *mut c_void;

/// The functions of the library, which stays loaded.
struct Bridge {
    open: Open,
    next: Next,
    copy: Copy,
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

struct Reader {
    bridge: &'static Bridge,
    handle: *mut c_void,
    info: Info,
}

impl Drop for Reader {
    fn drop(&mut self) {
        // SAFETY: the handle came from `open` and is closed once.
        unsafe { (self.bridge.close)(self.handle) }
    }
}

impl Reader {
    fn open(path: &CString, sound: bool) -> Result<Self> {
        let bridge = Bridge::get()?;
        let (mut info, mut error) = (Info::default(), 0);
        // SAFETY: the path ends in a zero and the outputs are writable.
        let handle =
            unsafe { (bridge.open)(path.as_ptr(), sound.into(), THREADS, &mut info, &mut error) };
        if handle.is_null() {
            return Err(MF_E_INVALIDMEDIATYPE.into());
        }
        Ok(Self {
            bridge,
            handle,
            info,
        })
    }
}

impl Track for Reader {
    fn read(&mut self) -> Result<Option<IMFSample>> {
        let (mut time, mut duration) = (0, 0);
        // SAFETY: a live reader; the buffer has the size that is asked for and is only written
        // while it is locked.
        unsafe {
            let size = (self.bridge.next)(self.handle, &mut time, &mut duration);
            if size < 0 {
                return Err(MF_E_INVALID_FILE_FORMAT.into());
            }
            if size == 0 {
                return Ok(None);
            }
            let buffer = MFCreateMemoryBuffer(size as u32)?;
            let mut data = std::ptr::null_mut();
            buffer.Lock(&mut data, None, None)?;
            let copied = (self.bridge.copy)(self.handle, data, size);
            buffer.Unlock()?;
            if copied < 0 {
                return Err(MF_E_INVALID_FILE_FORMAT.into());
            }
            buffer.SetCurrentLength(size as u32)?;
            let sample = MFCreateSample()?;
            sample.AddBuffer(&buffer)?;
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
        16 => MFVideoTransFunc_2084,
        18 => MFVideoTransFunc_HLG,
        _ => return None,
    })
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
    kinds: Vec<IMFMediaType>,
    duration: i64,
}
// SAFETY: media types are free-threaded and are not changed after `open`.
unsafe impl Send for Foreign {}
// SAFETY: as above.
unsafe impl Sync for Foreign {}

impl Foreign {
    pub fn open(path: &str) -> Result<Self> {
        let path = CString::new(path).map_err(|_| E_INVALIDARG)?;
        let picture = Reader::open(&path, false)?;
        let mut kinds = vec![picture_kind(&picture.info)?];
        if let Ok(sound) = Reader::open(&path, true)
            && let Ok(kind) = sound_kind(&sound.info)
        {
            kinds.push(kind);
        }
        Ok(Self {
            path,
            kinds,
            duration: picture.info.duration,
        })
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
        Ok(Box::new(Reader::open(&self.path, index == SOUND)?))
    }
}
