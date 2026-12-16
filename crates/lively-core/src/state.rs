use lively_common::{CommonPaths, JsonStorage};
use lively_models::{ApplicationRulesModel, SettingsModel, WallpaperLayoutModel};
use std::path::{Path, PathBuf};

pub const RUN_VALUE: &str = "LivelyRust";
pub const WINDOW_CLASS: &str = "LivelyRust.Core.MessageWindow";

/// The sole data-root resolver. Explicit argument takes precedence over the environment.
pub fn data_directory(explicit: Option<&Path>) -> anyhow::Result<PathBuf> {
    if let Some(path) = explicit {
        return Ok(path.to_path_buf());
    }
    if let Some(path) = std::env::var_os("LIVELY_DATA_DIR").filter(|s| !s.is_empty()) {
        return Ok(path.into());
    }
    Ok(CommonPaths::for_current_user()?.app_data_dir)
}

pub struct State {
    pub paths: CommonPaths,
    pub settings: SettingsModel,
    pub rules: Vec<ApplicationRulesModel>,
    pub layouts: Vec<WallpaperLayoutModel>,
    pub no_desktop: bool,
    /// `--no-desktop` or an explicit data directory: nothing outside it is registered, and
    /// there is no tray icon or taskbar theming.
    pub private_profile: bool,
    pub resources: crate::resources::Resources,
    pub updater: crate::updater::Updater,
    #[cfg(windows)]
    pub wallpapers: Option<crate::wallpapers::Wallpapers>,
    #[cfg(windows)]
    pub runner: Option<crate::runner::Runner>,
    pub manual_pause: bool,
    /// A screenshot a command line asked for, by wallpaper id and file name.
    pub pending_screenshot: Option<(String, String)>,
    #[cfg(windows)]
    pub screensaver: Option<crate::screensaver::Screensaver>,
    /// Started only to show the screensaver: no wallpapers, commands are ignored and the
    /// core leaves with the screensaver.
    pub exclusive_screensaver: bool,
}
fn load_or<T: serde::de::DeserializeOwned>(
    path: &Path,
    default: impl FnOnce() -> T,
) -> anyhow::Result<T> {
    if path.exists() {
        Ok(JsonStorage::load(path)?)
    } else {
        Ok(default())
    }
}
impl State {
    pub fn open(root: &Path, no_desktop: bool) -> anyhow::Result<Self> {
        let paths = CommonPaths::new(root, root.join("temp"));
        let mut settings = load_or(&paths.user_settings_path, SettingsModel::default)?;
        if !paths.user_settings_path.exists() {
            settings.wallpaper_dir = Some(root.join("Library").to_string_lossy().into_owned());
        }
        let rules = load_or(&paths.app_rules_path, Vec::new)?;
        let layouts = load_or(&paths.wallpaper_layout_path, Vec::new)?;
        for path in [
            &paths.app_data_dir,
            &paths.log_dir,
            &paths.temp_dir,
            &paths.temp_video_dir,
            &paths.temp_webview2_dir,
            &paths.theme_dir,
            &paths.screenshot_dir,
        ] {
            std::fs::create_dir_all(path)?;
        }
        let resources =
            crate::resources::Resources::active(settings.language.as_deref().unwrap_or("en-US"))?;
        crate::initializer::seed_player_defaults(
            &paths,
            settings.is_first_run || settings.is_updated,
        )?;
        let mut updater = crate::updater::Updater::new(crate::updater::Repositories::built_in());
        if settings.is_beta_opt_in {
            updater.switch(crate::updater::Channel::Beta);
        }
        Ok(Self {
            paths,
            settings,
            rules,
            layouts,
            no_desktop,
            private_profile: no_desktop,
            resources,
            updater,
            #[cfg(windows)]
            wallpapers: None,
            #[cfg(windows)]
            runner: None,
            manual_pause: false,
            pending_screenshot: None,
            #[cfg(windows)]
            screensaver: None,
            exclusive_screensaver: false,
        })
    }
    /// Run `action` on the screensaver, which also reads the rest of the state.
    #[cfg(windows)]
    pub fn with_screensaver(
        &mut self,
        action: impl FnOnce(&mut crate::screensaver::Screensaver, &Self) -> anyhow::Result<()>,
    ) -> anyhow::Result<()> {
        let Some(mut screensaver) = self.screensaver.take() else {
            anyhow::bail!("screensaver unavailable");
        };
        let result = action(&mut screensaver, self);
        self.screensaver = Some(screensaver);
        result
    }
    pub fn save_settings(&self) -> anyhow::Result<()> {
        Ok(JsonStorage::store(
            &self.paths.user_settings_path,
            &self.settings,
        )?)
    }
    /// Save what is running. Per-display entries of disconnected displays are kept.
    #[cfg(windows)]
    pub fn sync_layouts(&mut self) -> anyhow::Result<()> {
        if let Some(wallpapers) = self.wallpapers.as_ref() {
            let kept = if self.settings.wallpaper_arrangement
                == lively_models::WallpaperArrangement::per
            {
                self.layouts.as_slice()
            } else {
                &[]
            };
            self.layouts = crate::layouts::merge(kept, wallpapers.layouts(), &wallpapers.displays);
        }
        self.save_layouts()
    }
    pub fn save_layouts(&self) -> anyhow::Result<()> {
        Ok(JsonStorage::store(
            &self.paths.wallpaper_layout_path,
            &self.layouts,
        )?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    // RPC-10: hand-edited fields survive a settings roundtrip.
    fn settings_unknown_fields_and_isolation() {
        let tmp = tempfile::tempdir().unwrap();
        std::fs::write(
            tmp.path().join("Settings.json"),
            br#"{"AudioVolumeGlobal":42,"FutureSetting":{"enabled":true}}"#,
        )
        .unwrap();
        let state = State::open(tmp.path(), true).unwrap();
        assert_eq!(state.settings.audio_volume_global, 42);
        state.save_settings().unwrap();
        let reloaded = State::open(tmp.path(), true).unwrap();
        assert_eq!(reloaded.settings.extra["FutureSetting"]["enabled"], true);
        assert!(reloaded.no_desktop);
    }
    #[test]
    fn corrupt_settings_are_not_overwritten() {
        let tmp = tempfile::tempdir().unwrap();
        let file = tmp.path().join("Settings.json");
        std::fs::write(&file, "broken").unwrap();
        assert!(State::open(tmp.path(), true).is_err());
        assert_eq!(std::fs::read_to_string(file).unwrap(), "broken");
    }
    #[test]
    fn explicit_root_wins() {
        assert_eq!(
            data_directory(Some(Path::new("test-root"))).unwrap(),
            Path::new("test-root")
        );
    }
}
