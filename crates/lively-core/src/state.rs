use lively_common::{
    CommonPaths, JsonStorage,
    identity::{DataSource, Environment, Identity, Profile},
};
use lively_models::{ApplicationRulesModel, SettingsModel, WallpaperLayoutModel};
use std::path::Path;

pub struct State {
    /// Where the data lives and which product this is. The only source of the Run value.
    pub profile: Profile,
    pub paths: CommonPaths,
    pub settings: SettingsModel,
    pub rules: Vec<ApplicationRulesModel>,
    pub layouts: Vec<WallpaperLayoutModel>,
    pub no_desktop: bool,
    /// `--no-desktop`, or any data folder other than the identity's default: nothing outside
    /// it is registered, and there is no tray icon or taskbar theming.
    pub private_profile: bool,
    pub resources: crate::resources::Resources,
    pub updater: crate::updater::Updater,
    #[cfg(windows)]
    pub wallpapers: Option<crate::wallpapers::Wallpapers>,
    #[cfg(windows)]
    pub runner: Option<crate::runner::Runner>,
    /// The diagnostic window, if it has been opened.
    #[cfg(windows)]
    pub diagnostic: crate::diagnostic::Diagnostic,
    pub manual_pause: bool,
    /// LIB-29: true while an import/edit preview session is running.
    pub busy: bool,
    /// A screenshot a command line asked for, by wallpaper id and file name.
    pub pending_screenshot: Option<(String, String)>,
    #[cfg(windows)]
    pub screensaver: Option<crate::screensaver::Screensaver>,
    /// Started only to show the screensaver: no wallpapers, commands are ignored and the
    /// core leaves with the screensaver.
    pub exclusive_screensaver: bool,
    /// Whether the desktop layer initialized (`WinDesktopCore.DesktopWorkerW != IntPtr.Zero`).
    pub core_initialized: bool,
}
/// `LoadOrInitialize`: a missing file is created; invalid JSON is backed up beside it before
/// being replaced by defaults. Temporary file-access errors or failed backups are returned
/// instead of overwriting existing data.
fn load_or_create<T: serde::Serialize + serde::de::DeserializeOwned>(
    path: &Path,
    default: impl FnOnce() -> T,
) -> anyhow::Result<T> {
    match std::fs::read(path) {
        Ok(bytes) => match lively_models::from_slice(&bytes) {
            Ok(value) => return Ok(value),
            Err(error) => {
                tracing::error!(%error, "invalid JSON in {}, backing up and using defaults", path.display());
                let backup = path.with_extension("json.corrupt");
                std::fs::copy(path, &backup).map_err(|copy_err| {
                    anyhow::anyhow!(
                        "refusing to reset {}: cannot back up to {}: {copy_err}",
                        path.display(),
                        backup.display()
                    )
                })?;
            }
        },
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
        Err(error) => {
            return Err(anyhow::anyhow!("cannot read {}: {error}", path.display()));
        }
    }
    let value = default();
    JsonStorage::store(path, &value)?;
    Ok(value)
}
impl State {
    /// A state in an explicit folder of the Rust identity, which is how tests isolate.
    pub fn open(root: &Path, no_desktop: bool) -> anyhow::Result<Self> {
        let profile = Profile::resolve_with(Some(root), Identity::Rust, &Environment::current())?;
        Self::open_profile(profile, no_desktop)
    }
    /// The Run value of this profile's identity.
    pub fn run_value(&self) -> &'static str {
        self.profile.identity.run_value()
    }
    pub fn open_profile(profile: Profile, no_desktop: bool) -> anyhow::Result<Self> {
        let paths = profile.paths();
        let root = profile.data_dir.as_path();
        let mut settings = load_or_create(&paths.user_settings_path, || SettingsModel {
            wallpaper_dir: Some(root.join("Library").to_string_lossy().into_owned()),
            ..Default::default()
        })?;
        let rules = load_or_create(&paths.app_rules_path, Vec::new)?;
        let layouts = load_or_create(&paths.wallpaper_layout_path, Vec::new)?;
        #[cfg(windows)]
        crate::initializer::fall_back(&mut settings, crate::initializer::Installed::detect());
        let current = lively_models::default_app_version();
        if !settings
            .app_version
            .as_deref()
            .is_some_and(|version| version.eq_ignore_ascii_case(&current))
        {
            settings.app_previous_version = settings.app_version.replace(current);
            settings.is_updated = true;
            // Cleared by the UI once it has told the user.
            settings.is_updated_notify = true;
            JsonStorage::store(&paths.user_settings_path, &settings)?;
        } else if settings.is_updated {
            settings.is_updated = false;
            JsonStorage::store(&paths.user_settings_path, &settings)?;
        }
        if !lively_common::localization::LANGUAGES
            .iter()
            .any(|(_, code)| settings.language.as_deref() == Some(*code))
        {
            settings.language = Some(String::new());
        }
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
        let resources = crate::resources::Resources::active(crate::resources::requested_language(
            settings.language.as_deref(),
        ))?;
        crate::initializer::seed_player_defaults(
            &paths,
            settings.is_first_run || settings.is_updated,
        )?;
        let mut updater = crate::updater::Updater::new(crate::updater::Repositories::built_in());
        #[cfg(windows)]
        let packaged = lively_shell::native::system::packaged();
        #[cfg(not(windows))]
        let packaged = false;
        updater.enabled = !cfg!(debug_assertions) && !packaged;
        if settings.is_beta_opt_in {
            updater.switch(crate::updater::Channel::Beta);
        }
        Ok(Self {
            private_profile: no_desktop || profile.source != DataSource::Default,
            profile,
            paths,
            settings,
            rules,
            layouts,
            no_desktop,
            resources,
            updater,
            #[cfg(windows)]
            wallpapers: None,
            #[cfg(windows)]
            runner: None,
            #[cfg(windows)]
            diagnostic: Default::default(),
            manual_pause: false,
            busy: false,
            pending_screenshot: None,
            #[cfg(windows)]
            screensaver: None,
            exclusive_screensaver: false,
            core_initialized: true,
        })
    }
    #[cfg(windows)]
    pub fn show_diagnostic(&mut self) -> anyhow::Result<()> {
        let context = crate::diagnostic::Context {
            paths: self.paths.clone(),
            displays: self
                .wallpapers
                .as_ref()
                .map(|w| w.displays.clone())
                .unwrap_or_default(),
            tile: self.settings.process_monitor_grid_tile_size,
            interval_ms: self.settings.process_timer_interval.max(1) as u32,
            texts: [
                "ExportLogs.Description",
                "Debug.Description",
                "ReportBug.Header",
            ]
            .map(|key| self.resources.get(key).to_owned()),
        };
        self.diagnostic.show(context)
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
    // FIRST-14, FIRST-15: missing files are created; unreadable ones are replaced and kept.
    fn missing_and_corrupt_data_files() {
        let tmp = tempfile::tempdir().unwrap();
        let names = ["Settings.json", "AppRules.json", "WallpaperLayout.json"];
        State::open(tmp.path(), true).unwrap();
        for name in names {
            assert!(tmp.path().join(name).is_file(), "{name} was not created");
        }
        for broken in ["{", "null"] {
            for name in names {
                std::fs::write(tmp.path().join(name), broken).unwrap();
            }
            let state = State::open(tmp.path(), true).unwrap();
            assert!(state.settings.wallpaper_dir.is_some() && state.rules.is_empty());
            for name in names {
                let file = tmp.path().join(name);
                let kept = std::fs::read_to_string(file.with_extension("json.corrupt")).unwrap();
                assert_eq!(kept, broken);
                JsonStorage::load::<serde_json::Value>(file).unwrap();
            }
        }
    }
    #[test]
    // FIRST-05, FIRST-06, FIRST-21: an update is flagged for exactly one launch, and an
    // unknown language becomes the system's.
    fn version_change_and_language() {
        let tmp = tempfile::tempdir().unwrap();
        std::fs::write(
            tmp.path().join("Settings.json"),
            br#"{"AppVersion":"2.2.1.0","Language":"xx-XX"}"#,
        )
        .unwrap();
        let first = State::open(tmp.path(), true).unwrap().settings;
        assert_eq!(first.app_previous_version.as_deref(), Some("2.2.1.0"));
        assert_eq!(
            first.app_version,
            Some(lively_models::default_app_version())
        );
        assert!(first.is_updated && first.is_updated_notify);
        assert_eq!(first.language.as_deref(), Some(""));
        let second = State::open(tmp.path(), true).unwrap().settings;
        assert!(!second.is_updated && second.is_updated_notify);
        assert_eq!(second.app_previous_version.as_deref(), Some("2.2.1.0"));
    }
    #[test]
    // IDENT-01: a folder given by the caller is a private profile of the Rust identity, with
    // its Run value and with the cache inside the folder.
    fn explicit_profile_is_private_and_rust() {
        let tmp = tempfile::tempdir().unwrap();
        let state = State::open(tmp.path(), false).unwrap();
        assert!(state.private_profile && !state.no_desktop);
        assert_eq!(state.profile.source, DataSource::Explicit);
        assert_eq!(state.run_value(), "LivelyRust");
        assert!(state.paths.theme_cache_dir.starts_with(tmp.path()));
    }
    #[test]
    // IDENT-02: only the default folder is a real profile; a replacement package registers
    // upstream's Run value.
    fn default_profile_is_not_private_and_identity_names_the_run_value() {
        let tmp = tempfile::tempdir().unwrap();
        let environment = Environment {
            local_app_data: Some(tmp.path().into()),
            temp: tmp.path().join("t"),
            data_dir: None,
        };
        let profile = Profile::resolve_with(None, Identity::Rust, &environment).unwrap();
        assert_eq!(profile.data_dir, tmp.path().join("Lively Wallpaper Rust"));
        let state = State::open_profile(profile, false).unwrap();
        assert!(!state.private_profile);
        assert!(
            state
                .paths
                .theme_cache_dir
                .starts_with(tmp.path().join("t"))
        );
        let upstream = Profile::resolve_with(None, Identity::Upstream, &environment).unwrap();
        assert_eq!(upstream.data_dir, tmp.path().join("Lively Wallpaper"));
        assert_eq!(upstream.identity.run_value(), "Lively");
    }

    #[cfg(windows)]
    #[test]
    fn io_error_does_not_overwrite_settings() {
        use std::os::windows::fs::OpenOptionsExt;
        let tmp = tempfile::tempdir().unwrap();
        let settings_path = tmp.path().join("Settings.json");
        std::fs::write(&settings_path, br#"{"AudioVolumeGlobal":42}"#).unwrap();
        // Hold a handle without read sharing (allowing delete/rename, like an external writer
        // or scanner) so reading fails with a sharing violation while rename would still succeed.
        const FILE_SHARE_DELETE: u32 = 4;
        let lock = std::fs::OpenOptions::new()
            .read(true)
            .write(true)
            .share_mode(FILE_SHARE_DELETE)
            .open(&settings_path)
            .unwrap();
        let result = State::open(tmp.path(), true);
        drop(lock);
        assert!(
            result.is_err(),
            "transient I/O error must not reset settings"
        );
        assert!(
            !settings_path.with_extension("json.corrupt").exists(),
            "I/O error must not create a .corrupt backup"
        );
        let reloaded = State::open(tmp.path(), true).unwrap();
        assert_eq!(reloaded.settings.audio_volume_global, 42);
    }

    #[test]
    fn corrupt_settings_not_overwritten_when_backup_fails() {
        let tmp = tempfile::tempdir().unwrap();
        let settings_path = tmp.path().join("Settings.json");
        std::fs::write(&settings_path, b"{").unwrap();
        // Blocking the backup destination with a directory forces std::fs::copy to fail.
        std::fs::create_dir(settings_path.with_extension("json.corrupt")).unwrap();
        let result = State::open(tmp.path(), true);
        assert!(
            result.is_err(),
            "must refuse to overwrite corrupt settings when backup fails"
        );
        assert_eq!(std::fs::read_to_string(&settings_path).unwrap(), "{");
    }
}
