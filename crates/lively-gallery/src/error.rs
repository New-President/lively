use std::sync::Arc;

/// Everything a gallery call can fail with.
///
/// `Clone` so that one failed token refresh can be handed to every request
/// that was waiting for it.
#[derive(Debug, Clone, thiserror::Error)]
pub enum GalleryError {
    /// There are no stored tokens to authenticate with.
    #[error("Token not found. You have to log in")]
    NotLoggedIn,
    /// The server rejected the tokens even after a refresh.
    #[error("TOKENS_EXPIRED: you have to log in again")]
    TokensExpired,
    /// The server answered with its own error codes, see [`crate::api_errors`].
    #[error("{}", .0.join("\n"))]
    Api(Vec<String>),
    /// An unsuccessful HTTP status without error codes.
    #[error("the gallery answered with HTTP status {0}")]
    Status(u16),
    /// A successful answer that lacks the data it should carry.
    #[error("the gallery answer (HTTP {0}) has no data")]
    MissingData(u16),
    /// The answer is not the expected JSON.
    #[error("cannot read the gallery answer (HTTP {status}): {message}")]
    Decode { status: u16, message: String },
    #[error("request failed: {0}")]
    Http(#[source] Arc<reqwest::Error>),
    #[error("file or socket error: {0}")]
    Io(#[source] Arc<std::io::Error>),
    #[error("cancelled")]
    Cancelled,
    #[error("the request timed out")]
    Timeout,
    /// The browser came back without an authorisation code.
    #[error("sign-in failed: {0}")]
    LoginFailed(String),
    #[error("bad gallery configuration: {0}")]
    Config(String),
    /// The downloaded archive has no `LivelyInfo.json` at its root.
    #[error("not a Lively wallpaper package")]
    NotWallpaperPackage,
    /// A download of this wallpaper is already running.
    #[error("wallpaper {0} is already downloading")]
    AlreadyDownloading(String),
    /// The archive could not be unpacked or its info file could not be updated.
    #[error("cannot install the wallpaper: {0}")]
    Install(String),
    /// Encrypting or decrypting the token file failed.
    #[error("token file: {0}")]
    TokenStore(String),
}

impl GalleryError {
    /// Whether the server reported this error code.
    pub fn has_api_error(&self, code: &str) -> bool {
        matches!(self, Self::Api(errors) if errors.iter().any(|e| e == code))
    }

    /// Whether the user has to sign in again.
    pub fn is_unauthorized(&self) -> bool {
        matches!(self, Self::NotLoggedIn | Self::TokensExpired)
    }
}

impl From<reqwest::Error> for GalleryError {
    fn from(error: reqwest::Error) -> Self {
        if error.is_timeout() {
            Self::Timeout
        } else {
            // The URL can carry a sign-in code, so keep it out of logs.
            Self::Http(Arc::new(error.without_url()))
        }
    }
}

impl From<std::io::Error> for GalleryError {
    fn from(error: std::io::Error) -> Self {
        Self::Io(Arc::new(error))
    }
}
