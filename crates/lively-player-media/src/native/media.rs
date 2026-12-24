//! What the player needs of a file, whoever reads and decodes it.

use super::colour::{BT709, Luma};
use super::hdr::Hdr;
use std::sync::atomic::{AtomicI64, Ordering};
use std::sync::{Arc, OnceLock};
use windows::Win32::Graphics::Direct3D11::{ID3D11Device, ID3D11Texture2D};
use windows::core::{IUnknown, Result};

/// Times are in 100 ns; this is a second.
pub const SECOND: i64 = 10_000_000;
/// Sound may last this much longer than the picture without making the round longer.
const SOUND_TAIL: i64 = SECOND / 4;

/// How a decoded picture lies in memory.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub enum Format {
    /// Brightness, then colour at half the size, with 8 bits.
    #[default]
    Nv12,
    /// The same with 10 bits in the upper part of 16.
    P010,
    /// Red, green and blue, with an opaque alpha.
    Bgra,
}

/// What the file says about itself.
#[derive(Debug, Clone, PartialEq)]
pub struct Stream {
    pub size: (i32, i32),
    /// Shape of a pixel.
    pub aspect: (i32, i32),
    pub format: Format,
    pub full_range: bool,
    pub luma: Luma,
    /// The colours are those of BT.2020.
    pub wide: bool,
    pub hdr: Option<Hdr>,
    /// It has subtitles that are meant to be shown at once. Only FFmpeg tells.
    pub subtitles: bool,
    /// Length of the longest stream, or 0 if unknown.
    pub duration: i64,
}

impl Default for Stream {
    fn default() -> Self {
        Self {
            size: (0, 0),
            aspect: (1, 1),
            format: Format::default(),
            full_range: false,
            luma: BT709,
            wide: false,
            hdr: None,
            subtitles: false,
            duration: 0,
        }
    }
}

impl Stream {
    /// The size the picture is meant to be seen in.
    pub fn shape(&self) -> (i32, i32) {
        let ((width, height), (across, down)) = (self.size, self.aspect);
        if across <= 0 || down <= 0 {
            return self.size;
        }
        let width = f64::from(width) * f64::from(across) / f64::from(down);
        (width.round() as i32, height)
    }
}

pub enum Pixels {
    /// On the graphics card, with the place in an array of textures. The decoder can use it again
    /// from the next picture on, unless something keeps it.
    Texture(
        ID3D11Texture2D,
        u32,
        #[expect(dead_code, reason = "keeps the texture from being used again")] Option<IUnknown>,
    ),
    /// In `Pictures::memory`, with this many bytes in a row and rows of brightness.
    Memory { stride: usize, rows: usize },
}

pub struct Picture {
    pub pixels: Pixels,
    pub start: i64,
    pub duration: i64,
}

/// The picture of a file, read from its start to its end.
pub trait Pictures: Send {
    fn next(&mut self) -> Result<Option<Picture>>;
    fn memory(&self) -> &[u8];
    /// Go to the last key frame at or before a time in the file.
    fn seek(&mut self, time: i64) -> Result<()>;
}

/// The sound of a file.
pub trait Samples {
    /// Samples in a second, and channels.
    fn format(&self) -> (u32, usize);
    /// Add some samples. Returns the time of the first, or nothing at the end.
    fn read(&mut self, out: &mut Vec<f32>) -> Result<Option<i64>>;
    fn seek(&mut self, time: i64) -> Result<()>;
}

/// A file whose picture and sound can be opened independently.
pub trait Media: Send + Sync {
    fn kind(&self) -> &Stream;
    fn pictures(&self) -> Result<Box<dyn Pictures>>;
    fn sound(&self) -> Result<Box<dyn Samples>>;
    /// The graphics card is another one now, or none until later.
    fn device(&self, device: Option<&ID3D11Device>) -> Result<()>;
}

/// The file and the length of a round, the same for its picture and its sound.
pub struct Timeline {
    media: Box<dyn Media>,
    /// Time of the first picture in the file, which becomes 0.
    origin: OnceLock<i64>,
    /// End of the last picture, from the origin.
    end: OnceLock<i64>,
    period: OnceLock<i64>,
    /// Furthest end of a picture so far.
    seen: AtomicI64,
}

impl Timeline {
    pub fn new(media: Box<dyn Media>) -> Arc<Self> {
        Arc::new(Self {
            media,
            origin: OnceLock::new(),
            end: OnceLock::new(),
            period: OnceLock::new(),
            seen: AtomicI64::new(0),
        })
    }

    pub fn kind(&self) -> &Stream {
        self.media.kind()
    }

    pub fn pictures(&self) -> Result<Box<dyn Pictures>> {
        self.media.pictures()
    }

    pub fn sound(&self) -> Result<Box<dyn Samples>> {
        self.media.sound()
    }

    pub fn device(&self, device: Option<&ID3D11Device>) -> Result<()> {
        self.media.device(device)
    }

    /// Length of the longest stream as the file gives it.
    pub fn duration(&self) -> i64 {
        self.kind().duration
    }

    /// The first picture has this time in the file.
    pub fn started(&self, origin: i64) {
        let _ = self.origin.set(origin);
    }

    /// The picture has been read up to here.
    pub fn reached(&self, end: i64) {
        self.seen.fetch_max(end, Ordering::AcqRel);
    }

    /// The picture has been read to its end.
    pub fn ended(&self) {
        let _ = self.end.set(self.seen.load(Ordering::Acquire));
    }

    pub fn origin(&self) -> i64 {
        self.origin.get().copied().unwrap_or(0)
    }

    /// End of the picture. Sound can need it before the picture has been read to its end.
    fn end(&self) -> Result<i64> {
        if let Some(end) = self.end.get() {
            return Ok(*end);
        }
        let mut pictures = self.media.pictures()?;
        pictures.seek((self.kind().duration - SECOND / 2).max(0))?;
        let mut end = 0;
        while let Some(picture) = pictures.next()? {
            end = end.max(picture.start + picture.duration - self.origin());
        }
        Ok(*self.end.get_or_init(|| end))
    }

    /// How long a round takes: as long as the picture, or the sound if that goes on well after it.
    pub fn period(&self) -> Result<i64> {
        if let Some(period) = self.period.get() {
            return Ok(*period);
        }
        let end = self.end()?;
        let longest = self.kind().duration;
        let sound = longest - end > SOUND_TAIL && self.media.sound().is_ok();
        // A file without lengths still has to move forward.
        let period = if sound { longest } else { end }.max(SECOND / 100);
        Ok(*self.period.get_or_init(|| period))
    }

    /// The place in the file for a time of the endless line. Until the first round is known, this
    /// is still the first.
    pub fn local(&self, time: i64) -> i64 {
        match self.period.get() {
            Some(period) => time.rem_euclid(*period),
            None => time.max(0),
        }
    }
}
