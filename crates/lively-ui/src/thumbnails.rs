//! Bounded tile previews and backgrounds. Decode/resize run on the worker.
use crate::UiError;
use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    sync::Arc,
    time::SystemTime,
};

#[derive(Debug, Clone)]
pub struct Thumbnail {
    pub width: u32,
    pub height: u32,
    pub rgba: Arc<[u8]>,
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
            self.used -= stale.thumbnail.rgba.len();
        }
        let thumbnail = decode(path, 320, 180)?;
        while self.used + thumbnail.rgba.len() > self.budget && !self.entries.is_empty() {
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
                .rgba
                .len();
        }
        if thumbnail.rgba.len() <= self.budget {
            self.used += thumbnail.rgba.len();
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
    let mut picture = decode(path, 640, 400)?;
    let (width, height) = (picture.width as usize, picture.height as usize);
    let mut pixels = picture.rgba.to_vec();
    let radius = (width.max(height) / 50).max(1);
    // Three box blurs look like a Gaussian one.
    for _ in 0..3 {
        box_blur(&mut pixels, height, width, width, 1, radius);
        box_blur(&mut pixels, width, 1, height, width, radius);
    }
    picture.rgba = pixels.into();
    Ok(picture)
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
    let error = |e: &dyn std::fmt::Display| UiError(e.to_string());
    let mut reader = image::ImageReader::open(path)
        .map_err(|e| error(&e))?
        .with_guessed_format()
        .map_err(|e| error(&e))?;
    reader.limits(limits());
    let decoded = reader.decode().map_err(|e| error(&e))?;
    let rgba = decoded
        .thumbnail(decoded.width().min(width), decoded.height().min(height))
        .to_rgba8();
    Ok(Thumbnail {
        width: rgba.width(),
        height: rgba.height(),
        rgba: rgba.into_raw().into(),
    })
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
        let rgba = full
            .thumbnail(full.width().min(240), full.height().min(135))
            .to_rgba8();
        used += rgba.as_raw().len();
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
            image: Thumbnail {
                width: rgba.width(),
                height: rgba.height(),
                rgba: rgba.into_raw().into(),
            },
        });
    }
    Ok(frames)
}
