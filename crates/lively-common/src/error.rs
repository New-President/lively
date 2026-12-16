//! Errors shared by the utility layer.
/// Utility result that preserves the underlying cause.
pub type Result<T> = std::result::Result<T, Error>;
#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error(transparent)]
    Io(#[from] std::io::Error),
    #[error(transparent)]
    Json(#[from] serde_json::Error),
    #[error(transparent)]
    Zip(#[from] zip::result::ZipError),
    #[error("invalid input: {0}")]
    InvalidInput(String),
    #[error("operation cancelled")]
    Cancelled,
    #[error("HTTP error: {0}")]
    Http(String),
    #[error("screen not found: {0}")]
    ScreenNotFound(String),
    #[error("invalid wallpaper file: {0}")]
    WallpaperFile(String),
    #[error("wallpaper not allowed: {0}")]
    WallpaperNotAllowed(String),
    #[error("wallpaper not found: {0}")]
    WallpaperNotFound(String),
    #[error("wallpaper plugin failure: {0}")]
    WallpaperPlugin(String),
    #[error("media codec missing: {0}")]
    WallpaperPluginMediaCodec(String),
    #[error("wallpaper plugin missing: {0}")]
    WallpaperPluginNotFound(String),
    #[error("WebView2 missing: {0}")]
    WallpaperWebView2NotFound(String),
    #[error("WorkerW unavailable: {0}")]
    WorkerW(String),
    #[cfg(windows)]
    #[error(transparent)]
    Windows(#[from] windows::core::Error),
}
