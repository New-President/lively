//! Reads and decodes files with FFmpeg, on the graphics card where that knows the format. The
//! library lies in a file of its own, `lively-ffmpeg.dll` (`scripts/ffmpeg/bridge.c`).

use super::colour::{BT601, BT709, BT2020};
use super::hdr::{Encoding, Hdr};
use super::media::{Format, Media, Picture, Pictures, Pixels, SECOND, Samples, Stream};
use std::ffi::{CString, c_char, c_void};
use std::path::PathBuf;
use std::sync::{Mutex, OnceLock};
use windows::Win32::Foundation::{
    E_FAIL, E_INVALIDARG, E_OUTOFMEMORY, ERROR_FILE_CORRUPT, ERROR_MOD_NOT_FOUND,
    ERROR_UNSUPPORTED_TYPE,
};
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::System::LibraryLoader::{
    GetProcAddress, LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR, LOAD_LIBRARY_SEARCH_SYSTEM32, LoadLibraryExW,
};
use windows::core::{Error, HSTRING, Interface, PCSTR, Result, s};

const VERSION: i32 = 5;
/// What bridge.c says when the graphics card has no room for one more picture, `AVERROR(ENOMEM)`.
const FULL: i32 = -12;
/// Pictures on the graphics card besides those the level of a file allows: only the one being
/// decoded. The player copies a picture before it asks for the next one.
const ROOM: i32 = 1;
/// For the processor. Enough for 4K; more only cost more memory.
const THREADS: i32 = 4;

/// `Info` of bridge.c.
#[repr(C)]
#[derive(Default)]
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
    subtitles: i32,
    duration: i64,
}

type Next = unsafe extern "C" fn(*mut c_void, *mut i64, *mut i64) -> i32;
type Copy = unsafe extern "C" fn(*mut c_void, *mut u8, i32) -> i32;
type Seek = unsafe extern "C" fn(*mut c_void, i64) -> i32;
type Close = unsafe extern "C" fn(*mut c_void);
type Texture = unsafe extern "C" fn(*mut c_void, *mut i32) -> *mut c_void;
type Open = unsafe extern "C" fn(
    *const c_char,
    i32,
    i32,
    *mut c_void,
    i32,
    *mut Info,
    *mut i32,
) -> *mut c_void;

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

struct Reader {
    bridge: &'static Bridge,
    handle: *mut c_void,
    info: Info,
}
// SAFETY: a reader has no ties to the thread that opened it.
unsafe impl Send for Reader {}

impl Drop for Reader {
    fn drop(&mut self) {
        // SAFETY: the handle came from `open` and is closed once.
        unsafe { (self.bridge.close)(self.handle) }
    }
}

impl Reader {
    fn open(path: &CString, sound: bool, device: Option<&ID3D11Device>) -> Result<Self> {
        Self::open_with(path, sound, device, ROOM)
    }

    /// `room`: as [`ROOM`], or 0 for as many pictures as any file can need.
    fn open_with(
        path: &CString,
        sound: bool,
        device: Option<&ID3D11Device>,
        room: i32,
    ) -> Result<Self> {
        let bridge = Bridge::get()?;
        let (mut info, mut error) = (Info::default(), 0);
        // With more than one thread FFmpeg takes more of the graphics card's memory.
        let threads = if sound || device.is_some() {
            1
        } else {
            THREADS
        };
        let device = device.map_or(std::ptr::null_mut(), |device| device.as_raw());
        // SAFETY: the path ends in a zero, the device is live or null, the outputs are writable.
        let handle = unsafe {
            let (path, sound) = (path.as_ptr(), sound.into());
            (bridge.open)(path, sound, threads, device, room, &mut info, &mut error)
        };
        if handle.is_null() {
            return Err(ERROR_UNSUPPORTED_TYPE.into());
        }
        Ok(Self {
            bridge,
            handle,
            info,
        })
    }

    /// Decode the next piece. Returns its time, its duration and the bytes it needs in memory.
    fn next(&mut self) -> Result<Option<(i64, i64, usize)>> {
        let (mut time, mut duration) = (0, 0);
        // SAFETY: a live reader and writable outputs.
        match unsafe { (self.bridge.next)(self.handle, &mut time, &mut duration) } {
            0 => Ok(None),
            size if size > 0 => Ok(Some((time, duration, size as usize))),
            FULL => Err(E_OUTOFMEMORY.into()),
            _ => Err(ERROR_FILE_CORRUPT.into()),
        }
    }

    /// Copy the piece to the start of `target` and return its bytes.
    fn copy(&mut self, target: &mut [u8]) -> Result<usize> {
        // SAFETY: a live reader and memory of the size given.
        let copied =
            unsafe { (self.bridge.copy)(self.handle, target.as_mut_ptr(), target.len() as i32) };
        usize::try_from(copied).map_err(|_| ERROR_FILE_CORRUPT.into())
    }

    fn texture(&mut self) -> Option<(ID3D11Texture2D, u32)> {
        let mut index = 0;
        // SAFETY: a live reader; the texture belongs to it, and the clone keeps a reference.
        unsafe {
            let texture = (self.bridge.texture)(self.handle, &mut index);
            let texture = ID3D11Texture2D::from_raw_borrowed(&texture)?;
            Some((texture.clone(), index as u32))
        }
    }

    fn seek(&mut self, time: i64) -> Result<()> {
        // SAFETY: a live reader.
        match unsafe { (self.bridge.seek)(self.handle, time) } {
            0 => Ok(()),
            _ => Err(E_FAIL.into()),
        }
    }
}

struct Frames {
    reader: Reader,
    memory: Vec<u8>,
    path: CString,
    device: Option<ID3D11Device>,
    /// The first picture has shown whether the card decodes the file.
    sure: bool,
    /// Where to start, if not at the start of the file, and the last picture given out since.
    from: Option<i64>,
    last: Option<i64>,
}

type Piece = Option<(i64, i64, usize)>;

impl Frames {
    /// Go on with more room. Few files keep more pictures than their level allows.
    fn enlarge(&mut self) -> Result<Piece> {
        self.reader = Reader::open_with(&self.path, false, self.device.as_ref(), 0)?;
        // Some formats find another place for another time, so it takes the same way again. That is
        // short: a file that needs more room does so in its first pictures.
        let far = |last: &i64| last - self.from.unwrap_or(0) > 10 * SECOND;
        if let Some(time) = self.last.filter(far).or(self.from) {
            self.reader.seek(time)?;
        }
        loop {
            let found = self.reader.next()?;
            let is_new = |(start, ..): (i64, _, _)| self.last.is_none_or(|last| start > last);
            if found.is_none_or(is_new) {
                return Ok(found);
            }
        }
    }
}

impl Pictures for Frames {
    fn next(&mut self) -> Result<Option<Picture>> {
        let mut found = match self.reader.next() {
            Err(error) if error.code() == E_OUTOFMEMORY => self.enlarge(),
            found => found,
        };
        let mut texture = None;
        if self.device.is_some() {
            if matches!(found, Ok(Some(_))) {
                texture = self.reader.texture();
            }
            if texture.is_none() && !self.sure {
                // The card does not decode it, so the processor does.
                self.device = None;
                self.reader = Reader::open(&self.path, false, None)?;
                if let Some(time) = self.from {
                    self.reader.seek(time)?;
                }
                found = self.reader.next();
            }
        }
        self.sure = true;
        let Some((start, duration, size)) = found? else {
            return Ok(None);
        };
        let pixels = if let Some((texture, index)) = texture {
            Pixels::Texture(texture, index, None)
        } else {
            self.memory.resize(size, 0);
            self.reader.copy(&mut self.memory)?;
            let info = &self.reader.info;
            Pixels::Memory {
                stride: info.width as usize * [1, 2, 4][info.format.clamp(0, 2) as usize],
                rows: info.height as usize,
            }
        };
        self.last = Some(start);
        Ok(Some(Picture {
            pixels,
            start,
            duration,
        }))
    }

    fn memory(&self) -> &[u8] {
        &self.memory
    }

    fn seek(&mut self, time: i64) -> Result<()> {
        (self.from, self.last) = (Some(time), None);
        self.reader.seek(time)
    }
}

impl Samples for Reader {
    fn format(&self) -> (u32, usize) {
        (self.info.sample_rate as u32, self.info.channels as usize)
    }

    fn read(&mut self, out: &mut Vec<f32>) -> Result<Option<i64>> {
        let Some((time, _, size)) = self.next()? else {
            return Ok(None);
        };
        let old = out.len();
        out.resize(old + size / 4, 0.0);
        // SAFETY: any bytes are valid numbers, and the length is that of the new part.
        let bytes = unsafe {
            std::slice::from_raw_parts_mut(out[old..].as_mut_ptr().cast::<u8>(), size / 4 * 4)
        };
        let copied = self.copy(bytes)?;
        out.truncate(old + copied / 4);
        Ok(Some(time))
    }

    fn seek(&mut self, time: i64) -> Result<()> {
        Reader::seek(self, time)
    }
}

/// The numbers are those of ITU-T H.273.
fn stream(info: &Info) -> Stream {
    let size = (info.width, info.height);
    let encoding = match info.transfer {
        16 => Some(Encoding::Pq),
        18 => Some(Encoding::Hlg),
        _ => None,
    };
    Stream {
        size,
        aspect: (info.aspect_across, info.aspect_down),
        format: match info.format {
            0 => Format::Nv12,
            1 => Format::P010,
            _ => Format::Bgra,
        },
        full_range: info.full_range != 0,
        // What the file names, else what mpv guesses from the size.
        luma: match info.matrix {
            1 => BT709,
            5 | 6 => BT601,
            9 | 10 => BT2020,
            _ if size.0 >= 1280 || size.1 > 576 => BT709,
            _ => BT601,
        },
        // The same guess for the primaries.
        wide: match info.primaries {
            0 | 2 => matches!(info.matrix, 9 | 10),
            primaries => primaries == 9,
        },
        hdr: encoding.map(|encoding| Hdr {
            encoding,
            peak: (info.peak > 0).then_some(f64::from(info.peak)),
        }),
        subtitles: info.subtitles != 0,
        duration: info.duration,
    }
}

/// A file FFmpeg reads and decodes.
pub struct Foreign {
    path: CString,
    device: Mutex<Option<ID3D11Device>>,
    kind: Stream,
    /// What was opened to look at the file. It becomes the first reader.
    first: Mutex<Option<Reader>>,
}

impl Foreign {
    pub fn open(path: &str, device: Option<&ID3D11Device>) -> Result<Self> {
        let path = CString::new(path).map_err(|_| E_INVALIDARG)?;
        let first = Reader::open(&path, false, device)?;
        Ok(Self {
            path,
            device: Mutex::new(device.cloned()),
            kind: stream(&first.info),
            first: Mutex::new(Some(first)),
        })
    }

    /// Whether the library was found.
    pub fn is_there() -> bool {
        Bridge::get().is_ok()
    }
}

impl Media for Foreign {
    fn kind(&self) -> &Stream {
        &self.kind
    }

    fn pictures(&self) -> Result<Box<dyn Pictures>> {
        let first = self.first.lock().unwrap().take();
        let device = self.device.lock().unwrap().clone();
        let reader = match first {
            Some(reader) => reader,
            None => Reader::open(&self.path, false, device.as_ref())?,
        };
        Ok(Box::new(Frames {
            reader,
            memory: Vec::new(),
            path: self.path.clone(),
            device,
            sure: false,
            from: None,
            last: None,
        }))
    }

    fn sound(&self) -> Result<Box<dyn Samples>> {
        Ok(Box::new(Reader::open(&self.path, true, None)?))
    }

    fn device(&self, device: Option<&ID3D11Device>) -> Result<()> {
        *self.device.lock().unwrap() = device.cloned();
        Ok(())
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
        assert_eq!(reader.format(), (44100, 2));
        let mut samples = Vec::new();
        while reader.read(&mut samples).unwrap().is_some() {}
        // The decoder can leave out a few frames at the start and at the change.
        let seen = samples.len() / (1152 * 2);
        assert!((100..=121).contains(&seen), "{seen} frames");
    }

    /// The graphics card keeps few pictures, and more if a file needs them.
    #[test]
    #[ignore = "needs LIVELY_FFMPEG and LIVELY_TEST_MEDIA, files separated by `;`"]
    fn given_files_give_every_picture_with_and_without_the_card() {
        let files = std::env::var_os("LIVELY_TEST_MEDIA").expect("LIVELY_TEST_MEDIA");
        let device = super::super::device(true).unwrap();
        for path in std::env::split_paths(&files) {
            let times = |device: Option<&ID3D11Device>, room: i32, from: Option<i64>| {
                let file = Foreign::open(path.to_str().unwrap(), device).unwrap();
                let first = Reader::open_with(&file.path, false, device, room).unwrap();
                *file.first.lock().unwrap() = Some(first);
                let mut pictures = file.pictures().unwrap();
                if let Some(time) = from {
                    pictures.seek(time).unwrap();
                }
                let (mut times, mut on_card) = (Vec::new(), 0);
                while let Some(picture) = pictures.next().unwrap() {
                    times.push(picture.start);
                    on_card += u32::from(matches!(picture.pixels, Pixels::Texture(..)));
                }
                (times, on_card)
            };
            for from in [None, Some(3 * 10_000_000)] {
                let (expected, _) = times(None, ROOM, from);
                let count = expected.len();
                assert!(count > 10, "{}", path.display());
                // With too little room it finds out on the way and goes on.
                for room in [ROOM, -1, 0] {
                    let (found, on_card) = times(Some(&device), room, from);
                    println!("{}, {room}: {on_card} of {count}", path.display());
                    assert_eq!(found, expected, "{}, {room}", path.display());
                }
            }
        }
    }
}
