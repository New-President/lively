//! `MiDaS.cs` on ONNX Runtime, loaded when first needed.

use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};

use image::RgbImage;
use ort::environment::Environment;
use ort::session::Session;
use ort::value::{Tensor, ValueType};

use crate::{DepthEstimator, DepthMap, MlError, preprocess};

/// Set once the library is loaded; ONNX Runtime allows one per process.
static ENVIRONMENT: Mutex<Option<Environment>> = Mutex::new(None);

fn runtime_error(error: impl std::fmt::Display) -> MlError {
    MlError::Runtime(error.to_string())
}

/// `ORT_DYLIB_PATH` if set, else `onnxruntime.dll` beside the executable.
///
/// The bare name is never searched for: Windows would find its own, older
/// copy in System32.
pub fn default_runtime_path() -> Result<PathBuf, MlError> {
    if let Some(path) = std::env::var_os("ORT_DYLIB_PATH").filter(|p| !p.is_empty()) {
        return Ok(path.into());
    }
    let mut path = std::env::current_exe()?;
    path.set_file_name("onnxruntime.dll");
    Ok(path)
}

/// Loads ONNX Runtime (1.17 or later) from an absolute path.
///
/// Later calls keep the library that is already loaded.
pub fn load_runtime(library: &Path) -> Result<(), MlError> {
    let mut environment = ENVIRONMENT.lock().unwrap_or_else(PoisonError::into_inner);
    if environment.is_some() {
        return Ok(());
    }
    // `ort` panics on a bad library in some paths, so check first.
    if !library.is_absolute() || !library.is_file() {
        return Err(MlError::RuntimeNotFound(library.into()));
    }
    let built = ort::init_from(library)
        .map_err(runtime_error)?
        .with_telemetry(false)
        .build()
        .map_err(runtime_error)?;
    *environment = Some(built);
    Ok(())
}

/// A loaded MiDaS model.
pub struct MiDaS {
    session: Session,
    model_path: PathBuf,
    input_name: String,
    width: u32,
    height: u32,
}

impl MiDaS {
    /// Loads a model; [`load_runtime`] must have succeeded before.
    pub fn load(model_path: &Path) -> Result<Self, MlError> {
        if !model_path.is_file() {
            return Err(MlError::NotFound(model_path.into()));
        }
        let environment = ENVIRONMENT
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
            .ok_or(MlError::RuntimeNotLoaded)?;
        let session = Session::builder(&environment)
            .map_err(runtime_error)?
            .commit_from_file(model_path)
            .map_err(runtime_error)?;

        let input = session
            .inputs()
            .first()
            .ok_or_else(|| MlError::Model("it has no input".into()))?;
        let ValueType::Tensor { shape, .. } = input.dtype() else {
            return Err(MlError::Model("the input is not a tensor".into()));
        };
        let (width, height) = input_size(shape)?;
        let input_name = input.name().to_string();
        Ok(Self {
            session,
            model_path: model_path.into(),
            input_name,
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

impl DepthEstimator for MiDaS {
    fn estimate(&mut self, image: &RgbImage) -> Result<DepthMap, MlError> {
        let data = preprocess(image, self.width, self.height);
        let shape = [1usize, 3, self.height as usize, self.width as usize];
        let tensor = Tensor::from_array((shape, data)).map_err(runtime_error)?;
        let outputs = self
            .session
            .run(ort::inputs![self.input_name.as_str() => tensor])
            .map_err(runtime_error)?;
        if outputs.len() == 0 {
            return Err(MlError::Model("it has no output".into()));
        }
        let (shape, values) = outputs[0]
            .try_extract_tensor::<f32>()
            .map_err(runtime_error)?;
        let (width, height) = output_size(shape)?;
        DepthMap::from_raw(values.to_vec(), width, height, image.dimensions())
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
    fn a_relative_or_missing_runtime_is_an_error_not_a_panic() {
        for path in ["onnxruntime.dll", r"C:\no\such\onnxruntime.dll"] {
            assert!(matches!(
                load_runtime(Path::new(path)),
                Err(MlError::RuntimeNotFound(_))
            ));
        }
    }
}
