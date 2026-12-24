//! `DepthEstimateWallpaperViewModel.Run`: a wallpaper folder from a picture.
//!
//! The folder is the model package's template plus `media/image.jpg`,
//! `media/depth.jpg`, `thumbnail.jpg` and an updated `LivelyInfo.json`.

use std::fs::{self, File};
use std::io::{BufWriter, Write};
use std::path::Path;
use std::time::Duration;

use image::codecs::jpeg::JpegEncoder;
use image::imageops::{self, FilterType};
use image::metadata::Orientation;
use image::{DynamicImage, ImageDecoder, ImageReader, ImageResult, Limits, RgbImage};
use serde_json::Value;

use crate::depth::resize_exact;
use crate::{DepthEstimator, MlError};

/// Longer sides are scaled down to this.
const MAX_SIDE: u32 = 3840;
const THUMBNAIL: (u32, u32) = (480, 270);
/// ImageMagick's default quality for new JPEG files.
const JPEG_QUALITY: u8 = 92;

#[derive(Debug, Clone, Copy)]
pub struct DepthWallpaper<'a> {
    /// The picture to turn into a wallpaper.
    pub image: &'a Path,
    /// [`crate::ModelStore::template_dir`].
    pub template_dir: &'a Path,
    /// The new wallpaper folder; it must not exist yet.
    pub destination: &'a Path,
    /// Localised description for `LivelyInfo.json`.
    pub description: &'a str,
    /// Application version for `LivelyInfo.json`.
    pub app_version: &'a str,
}

/// Creates the wallpaper folder. On failure the folder is removed again.
///
/// Takes seconds; call it off the UI thread.
pub fn create_depth_wallpaper(
    estimator: &mut dyn DepthEstimator,
    request: DepthWallpaper<'_>,
) -> Result<(), MlError> {
    if !request.image.is_file() {
        return Err(MlError::NotFound(request.image.into()));
    }
    if !request.template_dir.is_dir() {
        return Err(MlError::Template(format!(
            "no folder at {}",
            request.template_dir.display()
        )));
    }
    if request.destination.exists() {
        return Err(MlError::Template(format!(
            "destination {} already exists",
            request.destination.display()
        )));
    }

    let image = load(request.image)?;
    let depth = estimator.estimate(&image)?.to_image();
    let image = limit_size(image);
    let depth = resize_exact(&depth, image.width(), image.height());

    if let Some(parent) = request.destination.parent() {
        fs::create_dir_all(parent)?;
    }
    // Claim the folder before writing so a competing caller's folder is never cleaned up.
    fs::create_dir(request.destination)?;
    let result = write(&request, &image, &depth);
    if result.is_err()
        && let Err(error) = fs::remove_dir_all(request.destination)
        && error.kind() != std::io::ErrorKind::NotFound
    {
        // FileUtil.TryDeleteDirectoryAsync retries once after one second.
        std::thread::sleep(Duration::from_secs(1));
        if let Err(error) = fs::remove_dir_all(request.destination)
            && error.kind() != std::io::ErrorKind::NotFound
        {
            tracing::warn!("cannot remove unfinished wallpaper: {error}");
        }
    }
    result
}

/// Decodes and turns the picture upright.
///
/// Upstream dropped the EXIF data without applying its orientation, so
/// rotated photos ended up sideways.
fn load(path: &Path) -> Result<RgbImage, MlError> {
    let (mut image, orientation) = read_picture(path, Limits::no_limits())?;
    image.apply_orientation(orientation);
    Ok(image.into_rgb8())
}

/// Decodes a picture and tells how it has to be turned. The previews of the interface are read
/// here too: every crate that names a file type for the decoders gets its own copy of them.
pub fn read_picture(path: &Path, mut limits: Limits) -> ImageResult<(DynamicImage, Orientation)> {
    let mut reader = ImageReader::open(path)?.with_guessed_format()?;
    reader.limits(limits.clone());
    let mut decoder = reader.into_decoder()?;
    limits.reserve(decoder.total_bytes())?;
    decoder.set_limits(limits)?;
    let orientation = decoder.orientation()?;
    Ok((DynamicImage::from_decoder(decoder)?, orientation))
}

fn limit_size(image: RgbImage) -> RgbImage {
    let (width, height) = image.dimensions();
    let longest = width.max(height);
    if longest <= MAX_SIDE {
        return image;
    }
    let scale = |side: u32| {
        let scaled =
            (u64::from(side) * u64::from(MAX_SIDE) + u64::from(longest) / 2) / u64::from(longest);
        (scaled as u32).max(1)
    };
    resize_exact(&image, scale(width), scale(height)).into_owned()
}

fn write(
    request: &DepthWallpaper<'_>,
    image: &RgbImage,
    depth: &image::GrayImage,
) -> Result<(), MlError> {
    let dir = request.destination;
    copy_dir(request.template_dir, dir)?;
    let media = dir.join("media");
    fs::create_dir_all(&media)?;
    save_jpeg(&media.join("image.jpg"), image)?;
    save_jpeg(&media.join("depth.jpg"), depth)?;

    // Fill the thumbnail frame, then cut the overhang evenly.
    let fill = f64::max(
        f64::from(THUMBNAIL.0) / f64::from(image.width()),
        f64::from(THUMBNAIL.1) / f64::from(image.height()),
    );
    let side = |side: u32| ((f64::from(side) * fill).round() as u32).max(1);
    let (width, height) = (side(image.width()), side(image.height()));
    let filled = imageops::resize(image, width, height, FilterType::Lanczos3);
    let (left, top) = ((width - THUMBNAIL.0) / 2, (height - THUMBNAIL.1) / 2);
    let thumbnail = imageops::crop_imm(&filled, left, top, THUMBNAIL.0, THUMBNAIL.1).to_image();
    save_jpeg(&dir.join("thumbnail.jpg"), &thumbnail)?;

    let title = request
        .image
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default();
    update_info(
        &dir.join("LivelyInfo.json"),
        [
            ("Title", title),
            ("Desc", request.description.into()),
            ("AppVersion", request.app_version.into()),
        ],
    )
}

fn save_jpeg<P>(path: &Path, image: &image::ImageBuffer<P, Vec<u8>>) -> Result<(), MlError>
where
    P: image::Pixel<Subpixel = u8> + image::PixelWithColorType,
{
    let mut file = BufWriter::new(File::create(path)?);
    JpegEncoder::new_with_quality(&mut file, JPEG_QUALITY).encode_image(&ImageView(image))?;
    file.flush()?;
    Ok(())
}

/// Lets the encoder read an image of any 8-bit pixel type.
struct ImageView<'a, P: image::Pixel<Subpixel = u8>>(&'a image::ImageBuffer<P, Vec<u8>>);

impl<P: image::Pixel<Subpixel = u8>> image::GenericImageView for ImageView<'_, P> {
    type Pixel = P;

    fn dimensions(&self) -> (u32, u32) {
        self.0.dimensions()
    }

    fn get_pixel(&self, x: u32, y: u32) -> P {
        *self.0.get_pixel(x, y)
    }
}

/// `FileUtil.DirectoryCopy` with subfolders.
fn copy_dir(from: &Path, to: &Path) -> std::io::Result<()> {
    fs::create_dir_all(to)?;
    for entry in fs::read_dir(from)? {
        let entry = entry?;
        let target = to.join(entry.file_name());
        if entry.file_type()?.is_dir() {
            copy_dir(&entry.path(), &target)?;
        } else {
            fs::copy(entry.path(), target)?;
        }
    }
    Ok(())
}

/// Sets fields of `LivelyInfo.json`, keeping everything else.
fn update_info(path: &Path, fields: [(&str, String); 3]) -> Result<(), MlError> {
    let bytes = fs::read(path)
        .map_err(|e| MlError::Template(format!("cannot read LivelyInfo.json: {e}")))?;
    let bytes = bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(&bytes);
    let bad = |e: &dyn std::fmt::Display| MlError::Template(format!("bad LivelyInfo.json: {e}"));
    let mut info: serde_json::Map<String, Value> =
        serde_json::from_slice(bytes).map_err(|e| bad(&e))?;
    for (name, value) in fields {
        // Upstream matches names without regard to case.
        let key = info
            .keys()
            .find(|k| k.eq_ignore_ascii_case(name))
            .map_or_else(|| name.to_owned(), Clone::clone);
        info.insert(key, value.into());
    }
    let text = serde_json::to_string_pretty(&info).map_err(|e| bad(&e))?;
    fs::write(path, text)?;
    Ok(())
}
