use std::time::Duration;

use serde::{Deserialize, Serialize};

/// Where the gallery lives and how to sign in to it.
///
/// The OAuth client ids inside the two sign-in links are public identifiers,
/// not secrets; there is no client secret on this side.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct GalleryConfig {
    /// API root. A missing trailing slash is added.
    pub base_url: String,
    /// Page opened in the browser for "sign in with Google".
    pub google_auth_url: String,
    /// Page opened in the browser for "sign in with GitHub".
    pub github_auth_url: String,
    /// Loopback port the sign-in links redirect back to.
    pub callback_port: u16,
    /// Whether the UI offers sign-in at all. Off in upstream release builds.
    pub login_enabled: bool,
    /// Limit for one request; for downloads, for the response headers only.
    pub request_timeout_secs: u64,
}

impl GalleryConfig {
    /// The values in `Lively.UI.WinUI/App.xaml.cs`.
    ///
    /// Upstream uses plain HTTP, so its tokens travel unencrypted; here it is HTTPS.
    pub fn upstream() -> Self {
        Self {
            base_url: "https://api.livelywallpaper.net/api/".into(),
            google_auth_url: "https://accounts.google.com/o/oauth2/auth/oauthchooseaccount?client_id=923081992071-qg27j4uhasb3r4lasb9cb19nbhvgbb34.apps.googleusercontent.com&redirect_uri=http://127.0.0.1:43821/signin-oidc&scope=email%20openid%20profile&response_type=code&state=asdafwswdwefwsdg&flowName=GeneralOAuthFlow".into(),
            github_auth_url: "https://github.com/login/oauth/authorize?client_id=bbfd46fbb54895ecee74&redirect_uri=http://127.0.0.1:43821/signin-oidc-github&scope=user:email".into(),
            callback_port: 43821,
            login_enabled: cfg!(debug_assertions),
            request_timeout_secs: 100,
        }
    }

    pub(crate) fn request_timeout(&self) -> Duration {
        Duration::from_secs(self.request_timeout_secs)
    }
}

impl Default for GalleryConfig {
    fn default() -> Self {
        Self::upstream()
    }
}
