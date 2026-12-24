//! Depth estimation for depth wallpapers.
//!
//! Port of `Lively.ML` and the model handling of
//! `DepthEstimateWallpaperViewModel.cs`.

mod depth;
mod midas;
mod model_store;
mod onnx;
mod wallpaper;

use std::path::PathBuf;

pub use depth::{DepthEstimator, DepthMap, preprocess};
pub use midas::MiDaS;
pub use model_store::{MODEL_ASSET, ModelStore, RELEASES_URL, model_asset_url};
pub use wallpaper::{DepthWallpaper, create_depth_wallpaper, read_picture};

#[derive(Debug, thiserror::Error)]
pub enum MlError {
    #[error("depth model: {0}")]
    Runtime(String),
    #[error("unsupported model: {0}")]
    Model(String),
    #[error("file not found: {0}")]
    NotFound(PathBuf),
    #[error("model package: {0}")]
    Package(String),
    #[error("wallpaper template: {0}")]
    Template(String),
    #[error("image: {0}")]
    Image(#[from] image::ImageError),
    #[error("file error: {0}")]
    Io(#[from] std::io::Error),
}
