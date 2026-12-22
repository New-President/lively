//! `MiDaS.cs` on RTen, a model runtime in Rust that is part of the program.

use std::path::{Path, PathBuf};

use image::RgbImage;
use rten::{Dimension, Model};
use rten_tensor::NdTensor;
use rten_tensor::prelude::*;

use crate::{DepthEstimator, DepthMap, MlError, onnx, preprocess};

fn runtime_error(error: impl std::fmt::Display) -> MlError {
    MlError::Runtime(error.to_string())
}

/// A loaded MiDaS model.
pub struct MiDaS {
    model: Model,
    model_path: PathBuf,
    width: u32,
    height: u32,
}

impl MiDaS {
    pub fn load(model_path: &Path) -> Result<Self, MlError> {
        if !model_path.is_file() {
            return Err(MlError::NotFound(model_path.into()));
        }
        let mut file = std::fs::read(model_path)?;
        if let Some(upgraded) = onnx::upgrade_resize(&file) {
            file = upgraded;
        }
        let model = Model::load(file).map_err(runtime_error)?;
        let shape: Vec<i64> = model
            .input_shape(0)
            .ok_or_else(|| MlError::Model("it has no input with a known shape".into()))?
            .iter()
            .map(|dimension| match dimension {
                Dimension::Fixed(size) => i64::try_from(*size).unwrap_or(-1),
                Dimension::Symbolic(_) => -1,
            })
            .collect();
        let (width, height) = input_size(&shape)?;
        Ok(Self {
            model,
            model_path: model_path.into(),
            width,
            height,
        })
    }

    pub fn model_path(&self) -> &Path {
        &self.model_path
    }

    /// Width and height the model takes.
    pub fn input_size(&self) -> (u32, u32) {
        (self.width, self.height)
    }
}

/// Width and height from an NCHW shape.
///
/// Upstream reads dimension 2 as the width; it is the height, which only
/// shows with a model that is not square.
fn input_size(shape: &[i64]) -> Result<(u32, u32), MlError> {
    let size = |d: i64| u32::try_from(d).ok().filter(|&d| d > 0);
    match *shape {
        [_, 3 | -1, height, width] => size(width).zip(size(height)),
        _ => None,
    }
    .ok_or_else(|| {
        MlError::Model(format!(
            "input shape {shape:?} is not [N, 3, height, width] with a fixed size"
        ))
    })
}

/// Width and height from an output shape such as [1, H, W] or [1, 1, H, W].
fn output_size(shape: &[i64]) -> Result<(u32, u32), MlError> {
    let size = |d: i64| u32::try_from(d).ok().filter(|&d| d > 0);
    match shape {
        [leading @ .., height, width] if leading.iter().all(|&d| d == 1) => {
            size(*width).zip(size(*height))
        }
        _ => None,
    }
    .ok_or_else(|| MlError::Model(format!("output shape {shape:?} is not one depth map")))
}

fn estimate_with(
    image: &RgbImage,
    model_size: (u32, u32),
    run: impl FnOnce([usize; 4], Vec<f32>) -> Result<(Vec<i64>, Vec<f32>), MlError>,
) -> Result<DepthMap, MlError> {
    let (width, height) = model_size;
    let data = preprocess(image, width, height);
    let shape = [1usize, 3, height as usize, width as usize];
    let (out_shape, values) = run(shape, data)?;
    let (out_width, out_height) = output_size(&out_shape)?;
    DepthMap::from_raw(values, out_width, out_height, image.dimensions())
}

impl DepthEstimator for MiDaS {
    fn estimate(&mut self, image: &RgbImage) -> Result<DepthMap, MlError> {
        estimate_with(image, (self.width, self.height), |shape, data| {
            let input = NdTensor::from_data(shape, data);
            let output = self
                .model
                .run_one(input.view().into(), None)
                .map_err(runtime_error)?;
            let output: rten_tensor::Tensor<f32> = output.try_into().map_err(runtime_error)?;
            let out_shape = output.shape().iter().map(|&size| size as i64).collect();
            Ok((out_shape, output.into_data()))
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn height_comes_before_width() {
        assert_eq!(input_size(&[1, 3, 192, 320]).unwrap(), (320, 192));
        assert_eq!(input_size(&[-1, 3, 256, 256]).unwrap(), (256, 256));
        for bad in [&[1i64, 3, -1, -1][..], &[1, 1, 8, 8], &[3, 8, 8]] {
            assert!(input_size(bad).is_err(), "{bad:?}");
        }
    }

    #[test]
    fn output_is_one_map() {
        assert_eq!(output_size(&[1, 192, 320]).unwrap(), (320, 192));
        assert_eq!(output_size(&[1, 1, 4, 8]).unwrap(), (8, 4));
        assert_eq!(output_size(&[4, 8]).unwrap(), (8, 4));
        assert!(output_size(&[2, 4, 8]).is_err());
        assert!(output_size(&[8]).is_err());
    }

    #[test]
    // PARITY: ML-04 (resize ignoring aspect, RGB/255 NCHW tensor, min-max normalisation and greyscale conversion).
    fn inference_pipeline_matches_hand_calculated_upstream_values() {
        // 3x2 non-square image so width (3) != height (2) and every channel differs per pixel.
        // Pixels row by row:
        //   (0,0)=[0, 51, 255],   (1,0)=[51, 102, 153], (2,0)=[102, 255, 0],
        //   (0,1)=[255, 0, 153],  (1,1)=[204, 153, 51], (2,1)=[153, 204, 102]
        let small = RgbImage::from_raw(
            3,
            2,
            vec![
                0, 51, 255, 51, 102, 153, 102, 255, 0, // row 0
                255, 0, 153, 204, 153, 51, 153, 204, 102, // row 1
            ],
        )
        .unwrap();
        let model_size = input_size(&[1, 3, 2, 3]).unwrap();
        assert_eq!(model_size, (3, 2));

        // Hand-calculated NCHW [1, 3, 2, 3] planes from MiDaS.cs:48-59 (channel / 255f):
        let expected_nchw: [f32; 18] = [
            0.0, 0.2, 0.4, 1.0, 0.8, 0.6, // R plane
            0.2, 0.4, 1.0, 0.0, 0.6, 0.8, // G plane
            1.0, 0.6, 0.0, 0.6, 0.2, 0.4, // B plane
        ];

        let map = estimate_with(&small, model_size, |shape, data| {
            assert_eq!(shape, [1, 3, 2, 3]);
            assert_eq!(data.len(), 18);
            for (i, (&actual, &expected)) in data.iter().zip(&expected_nchw).enumerate() {
                assert!(
                    (actual - expected).abs() < 1e-6,
                    "tensor[{i}]: {actual} != {expected}"
                );
            }
            // Linear channel combination: 5*R - 10*G + 5*B -> [3, 0, -8, 8, -1, -3].
            // min = -8, max = 8, range = 16.
            let plane = 6;
            let raw: Vec<f32> = (0..plane)
                .map(|i| 5.0 * data[i] - 10.0 * data[plane + i] + 5.0 * data[2 * plane + i])
                .collect();
            Ok((vec![1, 2, 3], raw))
        })
        .unwrap();

        assert_eq!((map.width, map.height), (3, 2));
        assert_eq!((map.original_width, map.original_height), (3, 2));
        // Hand-calculated (d - (-8)) / 16 from MiDaS.cs:73-82:
        let expected_norm = [11.0 / 16.0, 8.0 / 16.0, 0.0, 1.0, 7.0 / 16.0, 5.0 / 16.0];
        for (i, (&actual, &expected)) in map.depth.iter().zip(&expected_norm).enumerate() {
            assert!(
                (actual - expected).abs() < 1e-6,
                "depth[{i}]: {actual} != {expected}"
            );
        }
        // Hand-calculated (byte)(n * 255) from ImageUtil.cs:20:
        assert_eq!(map.to_image().into_raw(), [175, 127, 0, 255, 111, 79]);

        // Aspect-ratio-ignoring resize: 12x3 (4:1) stretched to 2x4 (1:2) preserves uniform RGB.
        let wide = RgbImage::from_pixel(12, 3, image::Rgb([51, 153, 255]));
        let resized_map = estimate_with(&wide, (2, 4), |shape, data| {
            assert_eq!(shape, [1, 3, 4, 2]);
            assert_eq!(data.len(), 24);
            assert!(data[..8].iter().all(|&v| (v - 0.2).abs() < 1e-6));
            assert!(data[8..16].iter().all(|&v| (v - 0.6).abs() < 1e-6));
            assert!(data[16..24].iter().all(|&v| (v - 1.0).abs() < 1e-6));
            let raw: Vec<f32> = (0..8).map(|i| i as f32 * 2.0 - 4.0).collect();
            Ok((vec![1, 4, 2], raw))
        })
        .unwrap();
        assert_eq!((resized_map.width, resized_map.height), (2, 4));
        assert_eq!(
            (resized_map.original_width, resized_map.original_height),
            (12, 3)
        );
        for (i, &actual) in resized_map.depth.iter().enumerate() {
            let expected = i as f32 / 7.0;
            assert!((actual - expected).abs() < 1e-6, "resized[{i}]: {actual}");
        }
    }
}
