//! Bounded tile previews and backgrounds. Decode/resize run on the worker.
use crate::UiError;
use slint::{Rgb8Pixel, Rgba8Pixel, SharedPixelBuffer};
use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    time::SystemTime,
};

/// A small picture. Its copies, and the images the window shows, share the same pixels.
#[derive(Debug, Clone)]
pub struct Thumbnail {
    pub width: u32,
    pub height: u32,
    pixels: Pixels,
}

#[derive(Debug, Clone)]
enum Pixels {
    /// Without transparency nothing is blended when it is drawn, and it needs less memory.
    Opaque(SharedPixelBuffer<Rgb8Pixel>),
    Transparent(SharedPixelBuffer<Rgba8Pixel>),
}

impl Thumbnail {
    pub fn new(picture: image::DynamicImage) -> Self {
        let (width, height) = (picture.width(), picture.height());
        let opaque = !picture.color().has_alpha()
            || picture
                .as_rgba8()
                .is_some_and(|picture| picture.pixels().all(|pixel| pixel[3] == 255));
        let pixels = if opaque {
            let rgb = picture.into_rgb8();
            Pixels::Opaque(SharedPixelBuffer::clone_from_slice(&rgb, width, height))
        } else {
            let rgba = picture.into_rgba8();
            Pixels::Transparent(SharedPixelBuffer::clone_from_slice(&rgba, width, height))
        };
        Self {
            width,
            height,
            pixels,
        }
    }

    pub fn to_rgba(&self) -> image::RgbaImage {
        let bytes = match &self.pixels {
            Pixels::Opaque(pixels) => pixels
                .as_slice()
                .iter()
                .flat_map(|pixel| [pixel.r, pixel.g, pixel.b, 255])
                .collect(),
            Pixels::Transparent(pixels) => pixels.as_bytes().to_vec(),
        };
        image::RgbaImage::from_raw(self.width, self.height, bytes)
            .expect("the pixels fill the picture")
    }

    pub fn image(&self) -> slint::Image {
        match &self.pixels {
            Pixels::Opaque(pixels) => slint::Image::from_rgb8(pixels.clone()),
            Pixels::Transparent(pixels) => slint::Image::from_rgba8(pixels.clone()),
        }
    }

    fn bytes(&self) -> &[u8] {
        match &self.pixels {
            Pixels::Opaque(pixels) => pixels.as_bytes(),
            Pixels::Transparent(pixels) => pixels.as_bytes(),
        }
    }

    /// Whether both are copies of one picture, not only alike.
    pub fn is_same(&self, other: &Self) -> bool {
        std::ptr::eq(self.bytes(), other.bytes())
    }
}
struct Entry {
    modified: Option<SystemTime>,
    length: u64,
    accessed: u64,
    thumbnail: Thumbnail,
}
pub struct ThumbnailCache {
    entries: HashMap<PathBuf, Entry>,
    budget: usize,
    used: usize,
    clock: u64,
}
impl Default for ThumbnailCache {
    fn default() -> Self {
        Self::new(8 * 1024 * 1024)
    }
}
impl ThumbnailCache {
    pub fn new(budget: usize) -> Self {
        Self {
            entries: HashMap::new(),
            budget,
            used: 0,
            clock: 0,
        }
    }
    pub fn bytes_used(&self) -> usize {
        self.used
    }
    pub fn load(&mut self, path: &Path) -> Result<Thumbnail, UiError> {
        let metadata = std::fs::metadata(path).map_err(|e| UiError(e.to_string()))?;
        if !metadata.is_file() || metadata.len() > 16 * 1024 * 1024 {
            return Err(UiError(
                "Thumbnail must be a file smaller than 16 MiB".into(),
            ));
        }
        self.clock += 1;
        if let Some(entry) = self.entries.get_mut(path)
            && entry.modified == metadata.modified().ok()
            && entry.length == metadata.len()
        {
            entry.accessed = self.clock;
            return Ok(entry.thumbnail.clone());
        }
        if let Some(stale) = self.entries.remove(path) {
            self.used -= stale.thumbnail.bytes().len();
        }
        let thumbnail = decode(path, 320, 180)?;
        while self.used + thumbnail.bytes().len() > self.budget && !self.entries.is_empty() {
            let oldest = self
                .entries
                .iter()
                .min_by_key(|(_, entry)| entry.accessed)
                .map(|(path, _)| path.clone())
                .expect("cache is nonempty");
            self.used -= self
                .entries
                .remove(&oldest)
                .expect("selected cache entry exists")
                .thumbnail
                .bytes()
                .len();
        }
        if thumbnail.bytes().len() <= self.budget {
            self.used += thumbnail.bytes().len();
            self.entries.insert(
                path.to_path_buf(),
                Entry {
                    modified: metadata.modified().ok(),
                    length: metadata.len(),
                    accessed: self.clock,
                    thumbnail: thumbnail.clone(),
                },
            );
        }
        Ok(thumbnail)
    }
}

fn limits() -> image::Limits {
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(8192);
    limits.max_image_height = Some(8192);
    limits.max_alloc = Some(64 * 1024 * 1024);
    limits
}

#[derive(Default)]
pub(crate) struct BackdropCache {
    entry: Option<(PathBuf, Option<SystemTime>, u64, Thumbnail)>,
}

impl BackdropCache {
    pub(crate) fn load(&mut self, path: Option<PathBuf>) -> Result<Option<Thumbnail>, UiError> {
        let Some(path) = path else {
            self.entry = None;
            return Ok(None);
        };
        let metadata = path
            .metadata()
            .map_err(|error| UiError(error.to_string()))?;
        let modified = metadata.modified().ok();
        let length = metadata.len();
        if let Some((cached, time, size, picture)) = &self.entry
            && path == *cached
            && modified == *time
            && length == *size
        {
            return Ok(Some(picture.clone()));
        }
        let picture = backdrop(&path)?;
        self.entry = Some((path, modified, length, picture.clone()));
        Ok(Some(picture))
    }
}

/// The picture behind the window (THEME-15): blurred here, once, so that the page over it
/// needs no work per frame. A blurred picture needs few pixels, which keeps it small too.
pub fn backdrop(path: &Path) -> Result<Thumbnail, UiError> {
    let mut picture = decode(path, 640, 400)?.to_rgba();
    let (width, height) = (picture.width() as usize, picture.height() as usize);
    let pixels: &mut [u8] = &mut picture;
    let radius = (width.max(height) / 50).max(1);
    // Three box blurs look like a Gaussian one.
    for _ in 0..3 {
        box_blur(pixels, height, width, width, 1, radius);
        box_blur(pixels, width, 1, height, width, radius);
    }
    Ok(Thumbnail::new(picture.into()))
}

/// Average every pixel with `radius` neighbours on both sides, along `lines` lines of `length`
/// pixels. `next_line` and `step` are the distances between lines and between their pixels.
fn box_blur(
    pixels: &mut [u8],
    lines: usize,
    next_line: usize,
    length: usize,
    step: usize,
    radius: usize,
) {
    let pixels = pixels.as_chunks_mut::<4>().0;
    let count = (2 * radius + 1) as u32;
    let mut line = vec![[0u8; 4]; length];
    for first in (0..lines).map(|line| line * next_line) {
        for (index, pixel) in line.iter_mut().enumerate() {
            *pixel = pixels[first + index * step];
        }
        // The edge pixels continue outside the picture.
        let at = |index: isize| line[index.clamp(0, length as isize - 1) as usize];
        let reach = radius as isize;
        let mut sum = [0u32; 4];
        for index in -reach..=reach {
            for (sum, value) in sum.iter_mut().zip(at(index)) {
                *sum += u32::from(value);
            }
        }
        for index in 0..length {
            pixels[first + index * step] = sum.map(|sum| (sum / count) as u8);
            let index = index as isize;
            let (enters, leaves) = (at(index + reach + 1), at(index - reach));
            for ((sum, enters), leaves) in sum.iter_mut().zip(enters).zip(leaves) {
                *sum = *sum + u32::from(enters) - u32::from(leaves);
            }
        }
    }
}

/// Decode a still picture no larger than `width` x `height`, keeping its shape.
pub fn decode(path: &Path, width: u32, height: u32) -> Result<Thumbnail, UiError> {
    let (decoded, _) =
        lively_ml::read_picture(path, limits()).map_err(|error| UiError(error.to_string()))?;
    Ok(Thumbnail::new(decoded.thumbnail(
        decoded.width().min(width),
        decoded.height().min(height),
    )))
}

#[derive(Debug, Clone)]
pub struct Frame {
    pub image: Thumbnail,
    pub delay: std::time::Duration,
}

/// One animated preview may hold at most this many decoded bytes.
pub const ANIMATION_BUDGET: usize = 16 * 1024 * 1024;

/// The frames of a preview clip, shrunk to tile size. A long clip is cut at the
/// memory budget and loops from there.
pub fn animation(path: &Path) -> Result<Vec<Frame>, UiError> {
    use image::{AnimationDecoder, ImageDecoder};
    let error = |e: &dyn std::fmt::Display| UiError(e.to_string());
    let file = std::fs::File::open(path).map_err(|e| error(&e))?;
    let mut decoder = image::codecs::gif::GifDecoder::new(std::io::BufReader::new(file))
        .map_err(|e| error(&e))?;
    decoder.set_limits(limits()).map_err(|e| error(&e))?;
    let mut frames = Vec::new();
    let mut used = 0;
    for frame in decoder.into_frames() {
        let frame = frame.map_err(|e| error(&e))?;
        let (numerator, denominator) = frame.delay().numer_denom_ms();
        let milliseconds = u64::from(numerator / denominator.max(1));
        let full = image::DynamicImage::ImageRgba8(frame.into_buffer());
        let image = Thumbnail::new(full.thumbnail(full.width().min(240), full.height().min(135)));
        used += image.bytes().len();
        if used > ANIMATION_BUDGET {
            break;
        }
        frames.push(Frame {
            // Like browsers, treat a missing or tiny delay as 100 ms.
            delay: std::time::Duration::from_millis(if milliseconds < 20 {
                100
            } else {
                milliseconds
            }),
            image,
        });
    }
    Ok(frames)
}
