//! The parts of `MiDaS.cs` and `ImageUtil.cs` that need no runtime.

use std::borrow::Cow;

use image::imageops::{self, FilterType};
use image::{GrayImage, Rgb, RgbImage};

use crate::MlError;

/// A relative depth map, normalised to 0 (far) to 1 (near).
#[derive(Debug, Clone, PartialEq)]
pub struct DepthMap {
    /// Row by row, `width * height` values.
    pub depth: Vec<f32>,
    pub width: u32,
    pub height: u32,
    /// Size of the image the map was made from.
    pub original_width: u32,
    pub original_height: u32,
}

impl DepthMap {
    /// Builds a map from raw model output and normalises it.
    pub fn from_raw(
        mut depth: Vec<f32>,
        width: u32,
        height: u32,
        original: (u32, u32),
    ) -> Result<Self, MlError> {
        if width == 0 || height == 0 || depth.len() as u64 != u64::from(width) * u64::from(height) {
            return Err(MlError::Model(format!(
                "{} depth values do not fill {width}x{height}",
                depth.len()
            )));
        }
        normalise(&mut depth);
        Ok(Self {
            depth,
            width,
            height,
            original_width: original.0,
            original_height: original.1,
        })
    }

    /// The map as an 8-bit grey image, at model size.
    pub fn to_image(&self) -> GrayImage {
        GrayImage::from_fn(self.width, self.height, |x, y| {
            let index = y as usize * self.width as usize + x as usize;
            // Truncated, as upstream does; `as` saturates out-of-range values.
            image::Luma([(self.depth.get(index).copied().unwrap_or(0.0) * 255.0) as u8])
        })
    }
}

/// Something that estimates depth; [`crate::MiDaS`] in the application.
pub trait DepthEstimator {
    fn estimate(&mut self, image: &RgbImage) -> Result<DepthMap, MlError>;
}

/// Stretches to 0..=1.
///
/// A map with a single value becomes all zero; upstream divided by zero there.
/// Values that are not finite become zero.
fn normalise(data: &mut [f32]) {
    let (min, max) = data
        .iter()
        .filter(|d| d.is_finite())
        .fold((f32::INFINITY, f32::NEG_INFINITY), |(min, max), &d| {
            (min.min(d), max.max(d))
        });
    let range = max - min;
    for d in data {
        *d = if d.is_finite() && range > 0.0 {
            ((*d - min) / range).clamp(0.0, 1.0)
        } else {
            0.0
        };
    }
}

/// Resizes to exactly `width` x `height`, ignoring the aspect ratio.
///
/// Filters follow ImageMagick's default: Lanczos when shrinking, a cubic
/// (Catmull-Rom, the closest to its Mitchell) when enlarging.
pub(crate) fn resize_exact<P>(
    image: &image::ImageBuffer<P, Vec<u8>>,
    width: u32,
    height: u32,
) -> Cow<'_, image::ImageBuffer<P, Vec<u8>>>
where
    P: image::Pixel<Subpixel = u8> + 'static,
{
    if image.dimensions() == (width, height) {
        return Cow::Borrowed(image);
    }
    let enlarging =
        u64::from(width) * u64::from(height) > u64::from(image.width()) * u64::from(image.height());
    let filter = if enlarging {
        FilterType::CatmullRom
    } else {
        FilterType::Lanczos3
    };
    Cow::Owned(imageops::resize(image, width, height, filter))
}

fn mitchell(distance: f64) -> f64 {
    // Mitchell–Netravali with B = C = 1/3.
    let x = distance.abs();
    if x < 1.0 {
        ((21.0 * x - 36.0) * x * x + 16.0) / 18.0
    } else if x < 2.0 {
        (((-7.0 * x + 36.0) * x - 60.0) * x + 32.0) / 18.0
    } else {
        0.0
    }
}

fn lanczos(distance: f64) -> f64 {
    let sinc = |x: f64| {
        let x = x * std::f64::consts::PI;
        if x == 0.0 { 1.0 } else { x.sin() / x }
    };
    if distance.abs() < 3.0 {
        sinc(distance) * sinc(distance / 3.0)
    } else {
        0.0
    }
}

fn resample_axis(
    image: &RgbImage,
    size: u32,
    horizontal: bool,
    radius: f64,
    kernel: fn(f64) -> f64,
) -> RgbImage {
    let input_size = if horizontal {
        image.width()
    } else {
        image.height()
    };
    let ratio = f64::from(input_size) / f64::from(size);
    let scale = ratio.max(1.0);
    let support = radius * scale;
    let weights: Vec<_> = (0..size)
        .map(|position| {
            let center = (f64::from(position) + 0.5) * ratio - 0.5;
            let start = (center - support).ceil() as u32;
            let end = ((center + support).floor() as u32).min(input_size - 1);
            let mut weights: Vec<_> = (start..=end)
                .map(|sample| kernel((f64::from(sample) - center) / scale))
                .collect();
            let density: f64 = weights.iter().sum();
            for weight in &mut weights {
                *weight /= density;
            }
            (start, weights)
        })
        .collect();
    let (width, height) = if horizontal {
        (size, image.height())
    } else {
        (image.width(), size)
    };

    RgbImage::from_fn(width, height, |x, y| {
        let position = if horizontal { x } else { y };
        let (start, weights) = &weights[position as usize];
        let mut color = [0.0; 3];
        for (offset, &weight) in (0..).zip(weights) {
            let sample = start + offset;
            let pixel = if horizontal {
                image.get_pixel(sample, y)
            } else {
                image.get_pixel(x, sample)
            };
            for (channel, &value) in color.iter_mut().zip(&pixel.0) {
                *channel += weight * f64::from(value);
            }
        }
        // Magick.NET Q8 rounds and clips after each pass.
        Rgb(color.map(|value| value.round() as u8))
    })
}

fn resize_model_input(image: &RgbImage, width: u32, height: u32) -> Cow<'_, RgbImage> {
    if image.dimensions() == (width, height) || image.is_empty() || width == 0 || height == 0 {
        return resize_exact(image, width, height);
    }
    let x_factor = f64::from(width) / f64::from(image.width());
    let y_factor = f64::from(height) / f64::from(image.height());
    let (radius, kernel): (_, fn(f64) -> f64) = if x_factor * y_factor > 1.0 {
        (2.0, mitchell)
    } else {
        (3.0, lanczos)
    };
    let horizontal_first = x_factor > y_factor;
    let (first, second) = if horizontal_first {
        (width, height)
    } else {
        (height, width)
    };
    let intermediate = resample_axis(image, first, horizontal_first, radius, kernel);
    Cow::Owned(resample_axis(
        &intermediate,
        second,
        !horizontal_first,
        radius,
        kernel,
    ))
}

/// The model input: the image resized to `width` x `height`, as planes in
/// R, G, B order (NCHW), each value divided by 255.
pub fn preprocess(image: &RgbImage, width: u32, height: u32) -> Vec<f32> {
    let resized = resize_model_input(image, width, height);
    let plane = width as usize * height as usize;
    let mut tensor = vec![0.0; 3 * plane];
    for (i, pixel) in resized.pixels().enumerate() {
        for (channel, &value) in pixel.0.iter().enumerate() {
            tensor[channel * plane + i] = f32::from(value) / 255.0;
        }
    }
    tensor
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preprocessing_matches_hand_computed_values() {
        let image = RgbImage::from_raw(2, 1, vec![255, 0, 51, 0, 102, 255]).unwrap();
        assert_eq!(
            preprocess(&image, 2, 1),
            [1.0, 0.0, 0.0, 102.0 / 255.0, 51.0 / 255.0, 1.0]
        );

        let image = RgbImage::from_raw(
            2,
            2,
            vec![0, 51, 102, 153, 204, 255, 255, 204, 153, 102, 51, 0],
        )
        .unwrap();
        // MiDaS.cs visits each plane row by row and divides each channel by 255.
        let red = [0.0, 0.6, 1.0, 0.4];
        let green = [0.2, 0.8, 0.8, 0.2];
        let blue = [0.4, 1.0, 0.6, 0.0];
        assert_eq!(preprocess(&image, 2, 2), [red, green, blue].concat());
    }

    #[test]
    fn resize_keeps_width_and_height_apart() {
        // Left half red, right half blue, 40 wide and 10 high.
        let image = RgbImage::from_fn(40, 10, |x, _| {
            if x < 20 {
                Rgb([255, 0, 0])
            } else {
                Rgb([0, 0, 255])
            }
        });
        let (width, height) = (8usize, 4usize);
        let tensor = preprocess(&image, width as u32, height as u32);
        assert_eq!(tensor.len(), 3 * width * height);
        let at = |c: usize, y: usize, x: usize| tensor[c * width * height + y * width + x];
        for y in 0..height {
            // Far from the edge in the middle, so ringing has died out.
            assert!(at(0, y, 0) > 0.98 && at(2, y, 0) < 0.02);
            assert!(at(2, y, 7) > 0.98 && at(0, y, 7) < 0.02);
            assert!(at(2, y, 5) > 0.9 && at(0, y, 5) < 0.1);
            assert!(at(1, y, 0) == 0.0 && at(1, y, 7) == 0.0);
        }
    }

    #[test]
    fn resize_enlarges_a_non_square_image() {
        let image = RgbImage::from_pixel(3, 7, Rgb([10, 20, 30]));
        let tensor = preprocess(&image, 16, 12);
        assert_eq!(tensor.len(), 3 * 16 * 12);
        assert!(tensor[..16 * 12].iter().all(|&v| v == 10.0 / 255.0));
        assert!(tensor[2 * 16 * 12..].iter().all(|&v| v == 30.0 / 255.0));
    }

    #[test]
    fn normalisation_matches_hand_computed_values() {
        let map = DepthMap::from_raw(vec![-2.0, 0.0, 6.0, 2.0], 2, 2, (20, 10)).unwrap();
        // MiDaS.cs gives (value + 2) / 8 for this range of -2 to 6.
        assert_eq!(map.depth, [0.0, 0.25, 1.0, 0.5]);
        assert_eq!((map.original_width, map.original_height), (20, 10));
        assert_eq!(map.to_image().into_raw(), [0, 63, 255, 127]);
    }

    #[test]
    fn a_constant_map_is_zero_not_nan() {
        let map = DepthMap::from_raw(vec![7.5; 6], 3, 2, (3, 2)).unwrap();
        assert_eq!(map.depth, [0.0; 6]);
    }

    #[test]
    fn values_that_are_not_finite_do_not_spread() {
        let raw = vec![f32::NAN, 1.0, 3.0, f32::INFINITY];
        let map = DepthMap::from_raw(raw, 4, 1, (4, 1)).unwrap();
        assert_eq!(map.depth, [0.0, 0.0, 1.0, 0.0]);
    }

    #[test]
    fn a_size_mismatch_is_refused() {
        assert!(DepthMap::from_raw(vec![0.0; 5], 3, 2, (3, 2)).is_err());
        assert!(DepthMap::from_raw(Vec::new(), 0, 0, (1, 1)).is_err());
    }
}
