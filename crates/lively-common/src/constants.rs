//! Injectable paths corresponding to upstream Constants.
use std::path::{Path, PathBuf};
pub const APPLICATION_NAME: &str = "Lively Wallpaper";
pub const UNIQUE_APP_NAME: &str = "LIVELY:DESKTOPWALLPAPERSYSTEM";
pub const WALLPAPER_INSTALL_DIR: &str = "wallpapers";
pub const WALLPAPER_INSTALL_TEMP_DIR: &str = "SaveData/wptmp";
pub const WALLPAPER_SETTINGS_DIR: &str = "SaveData/wpdata";
/// Resolved paths; construction never creates directories.
#[derive(Debug, Clone)]
pub struct CommonPaths {
    pub app_data_dir: PathBuf,
    pub log_dir: PathBuf,
    pub log_dir_ui: PathBuf,
    pub temp_dir: PathBuf,
    pub temp_cef_dir: PathBuf,
    pub temp_webview2_dir: PathBuf,
    pub temp_video_dir: PathBuf,
    pub app_rules_path: PathBuf,
    pub wallpaper_layout_path: PathBuf,
    pub screensaver_layout_path: PathBuf,
    pub user_settings_path: PathBuf,
    pub music_app_exclusion_rules_path: PathBuf,
    pub weather_settings_path: PathBuf,
    pub theme_dir: PathBuf,
    pub theme_cache_dir: PathBuf,
    pub cef_root_cache_dir: PathBuf,
    pub tokens_path: PathBuf,
    pub screenshot_dir: PathBuf,
    pub ml_dir: PathBuf,
    pub midas_dir: PathBuf,
}
impl CommonPaths {
    /// Supply both roots explicitly so tests never touch the installed application.
    /// The cache folder is upstream's name, which fixtures pin; use [`Self::for_identity`] for
    /// a real profile.
    pub fn new(app_data: impl AsRef<Path>, temporary: impl AsRef<Path>) -> Self {
        Self::named(APPLICATION_NAME, app_data, temporary)
    }
    /// As [`Self::new`], with the temp cache folder named for the product identity.
    pub fn for_identity(
        identity: crate::identity::Identity,
        app_data: impl AsRef<Path>,
        temporary: impl AsRef<Path>,
    ) -> Self {
        Self::named(identity.application_name(), app_data, temporary)
    }
    fn named(cache_name: &str, app_data: impl AsRef<Path>, temporary: impl AsRef<Path>) -> Self {
        let a = app_data.as_ref();
        let t = temporary.as_ref().join(cache_name);
        Self {
            app_data_dir: a.into(),
            log_dir: a.join("logs"),
            log_dir_ui: a.join("UI"),
            temp_dir: a.join("temp"),
            temp_cef_dir: a.join("Cef"),
            temp_webview2_dir: a.join("WebView2"),
            temp_video_dir: a.join("Mpv"),
            app_rules_path: a.join("AppRules.json"),
            wallpaper_layout_path: a.join("WallpaperLayout.json"),
            screensaver_layout_path: a.join("ScreenSaverLayout.json"),
            user_settings_path: a.join("Settings.json"),
            music_app_exclusion_rules_path: a.join("MusicAppExclusionRules.json"),
            weather_settings_path: a.join("WeatherSettings.json"),
            theme_dir: a.join("Themes"),
            theme_cache_dir: t.join("themes"),
            cef_root_cache_dir: t.join("CEF"),
            tokens_path: a.join("Tokens.dat"),
            screenshot_dir: a.join("Screenshots"),
            ml_dir: a.join("ML"),
            midas_dir: a.join("ML/Midas"),
        }
    }
    /// The default profile of the running package's identity, without touching disk: the
    /// Rust product's own folders, or upstream's only for a marked replacement package.
    /// Neither `--data-dir` nor `LIVELY_DATA_DIR` is consulted; use
    /// [`crate::identity::Profile::resolve`] for the full precedence.
    pub fn for_current_user() -> std::io::Result<Self> {
        let identity = crate::identity::current_identity()?;
        let environment = crate::identity::Environment {
            data_dir: None,
            ..crate::identity::Environment::current()
        };
        Ok(crate::identity::Profile::resolve_with(None, identity, &environment)?.paths())
    }
}
/// The named-pipe name retained for Lively 1.9+ clients.
pub fn grpc_pipe_name(username: &str) -> String {
    format!("Grpc_{UNIQUE_APP_NAME}{username}")
}
/// Paths relative to the core installation.
pub mod player_paths {
    pub const MPV: &str = "plugins/mpv/mpv.exe";
    pub const CEF: &str = "plugins/cef/Lively.Player.CefSharp.exe";
    pub const WEBVIEW2: &str = "plugins/webview2/Lively.Player.WebView2.exe";
    pub const WMF: &str = "plugins/wmf/Lively.PlayerWmf.exe";
    pub const VLC: &str = "plugins/vlc/vlc.exe";
    pub const LIBVLC: &str = "plugins/libvlc/Lively.Player.Vlc.exe";
}
