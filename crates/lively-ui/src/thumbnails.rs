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
