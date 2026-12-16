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
    pub fn new(app_data: impl AsRef<Path>, temporary: impl AsRef<Path>) -> Self {
        let a = app_data.as_ref();
        let t = temporary.as_ref().join(APPLICATION_NAME);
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
    /// Derive paths from the current user's LOCALAPPDATA, without touching disk.
    pub fn for_current_user() -> std::io::Result<Self> {
        let local = std::env::var_os("LOCALAPPDATA").ok_or_else(|| {
            std::io::Error::new(std::io::ErrorKind::NotFound, "LOCALAPPDATA missing")
        })?;
        Ok(Self::new(
            PathBuf::from(local).join(APPLICATION_NAME),
            std::env::temp_dir(),
        ))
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
