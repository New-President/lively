//! `Services/UserSettingsService.cs` at load and `AppInitializer.cs`: player fallbacks,
//! version bookkeeping, bundled content and migrations. Everything stays in the profile.
use crate::state::State;
use lively_common::{CommonPaths, JsonStorage, constants};
use lively_models::*;
use std::path::{Path, PathBuf};

/// Which player programs this installation has.
#[derive(Clone, Copy, Debug, Default)]
pub struct Installed {
    pub mpv: bool,
    /// The native media player, which plays both WMF and LibVLC wallpapers.
    pub media: bool,
    /// The LibVLC library, which the media player needs for LibVLC wallpapers.
    pub libvlc: bool,
    pub vlc: bool,
}

impl Installed {
    /// Look where the player factory looks.
    pub fn detect() -> Self {
        let directory = std::env::current_exe()
            .ok()
            .and_then(|path| path.parent().map(Path::to_path_buf))
            .unwrap_or_default();
        let found = |variable: &str, relative: &str| {
            std::env::var_os(variable)
                .map_or_else(|| directory.join(relative), PathBuf::from)
                .is_file()
        };
        Self {
            mpv: found("LIVELY_MPV", "plugins/mpv/mpv.exe"),
            media: found(
                "LIVELY_MEDIA_PLAYER",
                lively_player_media::launch::PLAYER_EXE,
            ),
            libvlc: crate::native_factory::libvlc_dir().is_some(),
            vlc: found("LIVELY_VLC", constants::player_paths::VLC),
        }
    }
}

/// A saved player that is deprecated or missing becomes the default one.
pub fn fall_back(settings: &mut SettingsModel, installed: Installed) {
    let video = match settings.video_player {
        LivelyMediaPlayer::wmf => installed.media,
        LivelyMediaPlayer::libvlcExt => installed.media && installed.libvlc,
        LivelyMediaPlayer::mpv => installed.mpv,
        LivelyMediaPlayer::vlc => installed.vlc,
        _ => false,
    };
    if !video {
        settings.video_player = LivelyMediaPlayer::mpv;
    }
    let gif = match settings.gif_player {
        LivelyGifPlayer::mpv => installed.mpv,
        LivelyGifPlayer::libvlcExt => installed.media && installed.libvlc,
        _ => false,
    };
    if !gif {
        settings.gif_player = LivelyGifPlayer::mpv;
    }
    // Upstream turns every picture player but mpv into mpv. Without mpv that would trade a
    // player that works for one that is not there, so the saved one stays.
    let works = match settings.picture_player {
        LivelyPicturePlayer::wmf => installed.media,
        LivelyPicturePlayer::winApi => true,
        _ => false,
    };
    if installed.mpv || !works {
        settings.picture_player = LivelyPicturePlayer::mpv;
    }
    // `GetAvailableWebPlayerOrDefault`: CefSharp is not shipped, so a saved `cef` is
    // the default browser again (FIRST-19). The one web host is the WebView2 one.
    if settings.web_browser != LivelyWebBrowser::webview2 {
        settings.web_browser = LivelyWebBrowser::webview2;
    }
}

pub(crate) fn version(text: &str) -> Option<[u32; 4]> {
    let mut parts = [0; 4];
    let mut given = text.trim().split('.');
    for part in &mut parts {
        if let Some(number) = given.next() {
            *part = number.parse().ok()?;
        }
    }
    given.next().is_none().then_some(parts)
}

/// `MigrateFromOlderVersions`.
pub fn migrate(state: &mut State) -> anyhow::Result<()> {
    if !state.settings.is_updated {
        return Ok(());
    }
    let Some(from) = state
        .settings
        .app_previous_version
        .as_deref()
        .and_then(version)
    else {
        return Ok(());
    };
    if from < [2, 1, 0, 0] {
        forget_media_properties(state);
    }
    if from < [2, 2, 0, 0] {
        let settings = &mut state.settings;
        settings.language = Some(String::new());
        settings.web_browser = LivelyWebBrowser::webview2;
        settings.cef_disk_cache = false;
        settings.web_debug_port = Some(String::new());
        settings.process_monitor_algorithm = ProcessMonitorAlgorithm::grid;
        settings.app_focus_pause = AppRules::ignore;
        settings.app_fullscreen_pause = AppRules::pause;
        settings.display_pause_settings = DisplayPause::perdisplay;
        state.rules.clear();
        state.save_settings()?;
        JsonStorage::store(&state.paths.app_rules_path, &state.rules)?;
        state.resources = crate::resources::Resources::active("")?;
    }
    if from < [2, 2, 1, 5] {
        state.settings.screensaver_idle_delay = ScreensaverIdleTime::none;
        state.save_settings()?;
    }
    Ok(())
}

/// The mpv property file changed in 2.1: saved copies of media wallpapers are dropped.
fn forget_media_properties(state: &State) {
    let Some(library) = state.settings.wallpaper_dir.as_deref().map(Path::new) else {
        return;
    };
    let factory = lively_common::factories::WallpaperLibraryFactory {
        paths: state.paths.clone(),
    };
    for part in [
        constants::WALLPAPER_INSTALL_DIR,
        constants::WALLPAPER_INSTALL_TEMP_DIR,
    ] {
        let Ok(entries) = std::fs::read_dir(library.join(part)) else {
            continue;
        };
        for folder in entries.flatten().map(|entry| entry.path()) {
            let media = factory.create_from_directory(&folder).is_ok_and(|model| {
                model.lively_info.is_some_and(|info| {
                    matches!(
                        info.kind,
                        WallpaperType::video
                            | WallpaperType::videostream
                            | WallpaperType::gif
                            | WallpaperType::picture
                    )
                })
            });
            if let Some(name) = folder.file_name().filter(|_| media) {
                let data = library.join(constants::WALLPAPER_SETTINGS_DIR).join(name);
                if data.is_dir()
                    && let Err(error) = std::fs::remove_dir_all(&data)
                {
                    tracing::warn!(%error, "cannot remove {}", data.display());
                }
            }
        }
    }
}

/// Extract numbered wallpaper and theme bundles shipped beside the program.
pub fn install_bundles(state: &mut State, application: &Path) -> anyhow::Result<()> {
    let Some(library) = state.settings.wallpaper_dir.as_deref().map(PathBuf::from) else {
        return Ok(());
    };
    let extract = |current: i32, kind: &str, destination: &Path| {
        let source = application.join("bundle").join(kind);
        if !source.is_dir() {
            return current;
        }
        lively_common::archive::extract_asset_bundle(current, &source, destination).unwrap_or_else(
            |error| {
                tracing::error!(%error, "cannot install the {kind} bundle");
                current
            },
        )
    };
    let wallpapers = extract(
        state.settings.wallpaper_bundle_version,
        "wallpapers",
        &library.join(constants::WALLPAPER_INSTALL_DIR),
    );
    let themes = extract(
        state.settings.theme_bundle_version,
        "themes",
        &state.paths.theme_dir,
    );
    if wallpapers != state.settings.wallpaper_bundle_version
        || themes != state.settings.theme_bundle_version
    {
        state.settings.wallpaper_bundle_version = wallpapers;
        state.settings.theme_bundle_version = themes;
        state.save_settings()?;
    }
    Ok(())
}

/// `HandleFirstRunOrUpdate`, after the directories exist and before wallpapers are restored.
pub fn first_run_or_update(state: &mut State, application: &Path) -> anyhow::Result<()> {
    let plan = first_run_plan(&state.settings, state.private_profile, false);
    if !plan.install_bundles {
        return Ok(());
    }
    #[cfg(windows)]
    let show_splash =
        plan.splash || (state.private_profile && std::env::var_os("LIVELY_TEST_SPLASH").is_some());
    #[cfg(windows)]
    let _splash = show_splash.then(Splash::show);
    install_bundles(state, application)?;
    #[cfg(windows)]
    if state.private_profile
        && let Some(delay_ms) = std::env::var_os("LIVELY_TEST_SPLASH")
            .and_then(|v| v.to_str().and_then(|s| s.parse::<u64>().ok()))
            .filter(|&ms| ms > 0)
    {
        std::thread::sleep(std::time::Duration::from_millis(delay_ms.min(5000)));
    }
    migrate(state)
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) struct FirstRunPlan {
    pub install_bundles: bool,
    pub splash: bool,
    pub show_ui: bool,
}

/// Private profiles still install their own bundles, and open only an explicitly supplied UI.
pub(crate) fn first_run_plan(
    settings: &SettingsModel,
    private: bool,
    explicit_ui: bool,
) -> FirstRunPlan {
    let install_bundles = settings.is_first_run || settings.is_updated;
    FirstRunPlan {
        install_bundles,
        splash: install_bundles && !private,
        show_ui: settings.is_first_run && (!private || explicit_ui),
    }
}

/// The window shown while bundled content is installed. It only paints once: the thread
/// is busy extracting until it goes.
#[cfg(windows)]
struct Splash(Option<windows::Win32::Foundation::HWND>);

#[cfg(windows)]
impl Splash {
    fn show() -> Self {
        use windows::{
            Win32::{Graphics::Gdi::UpdateWindow, UI::WindowsAndMessaging::*},
            core::w,
        };
        const SIZE: (i32, i32) = (360, 100);
        const SS_CENTER: u32 = 1;
        // SAFETY: a system control class with static strings, painted before it is left.
        let window = unsafe {
            CreateWindowExW(
                WS_EX_TOOLWINDOW,
                w!("STATIC"),
                w!("\r\nLively Wallpaper\r\n\r\nInstalling wallpapers..."),
                WS_POPUP | WS_VISIBLE | WS_BORDER | WINDOW_STYLE(SS_CENTER),
                (GetSystemMetrics(SM_CXSCREEN) - SIZE.0) / 2,
                (GetSystemMetrics(SM_CYSCREEN) - SIZE.1) / 2,
                SIZE.0,
                SIZE.1,
                None,
                None,
                None,
                None,
            )
        };
        let window = window
            .inspect_err(|error| tracing::warn!(%error, "splash window"))
            .ok();
        if let Some(window) = window {
            // SAFETY: the window just created on this thread.
            unsafe {
                let _ = UpdateWindow(window);
            }
        }
        Self(window)
    }
}

#[cfg(windows)]
impl Drop for Splash {
    fn drop(&mut self) {
        if let Some(window) = self.0 {
            // SAFETY: created on this thread and destroyed once.
            unsafe {
                let _ = windows::Win32::UI::WindowsAndMessaging::DestroyWindow(window);
            }
        }
    }
}

pub fn seed_player_defaults(paths: &CommonPaths, overwrite: bool) -> anyhow::Result<()> {
    let assets: [(&str, &[u8]); 2] = [
        (
            "LivelyProperties.json",
            include_bytes!("../../../src/Lively/Lively/Assets/Plugins/Mpv/LivelyProperties.json"),
        ),
        (
            "LivelyProperties.loc.json",
            include_bytes!(
                "../../../src/Lively/Lively/Assets/Plugins/Mpv/LivelyProperties.loc.json"
            ),
        ),
    ];
    for (name, bytes) in assets {
        let path = paths.temp_video_dir.join(name);
        if overwrite || !path.exists() {
            let data: serde_json::Value = lively_models::from_slice(bytes)?;
            JsonStorage::store(path, &data)?;
        }
    }
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    // SET-08: this plan is consumed by both bundle initialization and host UI startup.
    fn first_run_plan_follows_first_run_update_and_profile_isolation() {
        assert!(SettingsModel::default().is_first_run);
        for first in [false, true] {
            for updated in [false, true] {
                for private in [false, true] {
                    for explicit_ui in [false, true] {
                        let settings = SettingsModel {
                            is_first_run: first,
                            is_updated: updated,
                            ..Default::default()
                        };
                        assert_eq!(
                            first_run_plan(&settings, private, explicit_ui),
                            FirstRunPlan {
                                install_bundles: first || updated,
                                splash: (first || updated) && !private,
                                show_ui: first && (!private || explicit_ui),
                            }
                        );
                    }
                }
            }
        }
    }
    #[test]
    // FIRST-04: seed mpv defaults/localization inside profile, preserve existing defaults until update.
    fn default_properties_seed_profile_and_preserve_existing_until_update() {
        let root = tempfile::tempdir().unwrap();
        let paths = CommonPaths::new(root.path(), root.path());
        seed_player_defaults(&paths, false).unwrap();
        let path = paths.temp_video_dir.join("LivelyProperties.json");
        let mut value: serde_json::Value = JsonStorage::load(&path).unwrap();
        assert_eq!(value["saturation"]["tick"], 200);
        assert!(
            paths
                .temp_video_dir
                .join("LivelyProperties.loc.json")
                .is_file()
        );
        value["FutureControl"] = serde_json::json!({"type":"slider","value":33});
        JsonStorage::store(&path, &value).unwrap();
        seed_player_defaults(&paths, false).unwrap();
        let kept: serde_json::Value = JsonStorage::load(&path).unwrap();
        assert_eq!(kept["FutureControl"]["value"], 33);
        seed_player_defaults(&paths, true).unwrap();
        let updated: serde_json::Value = JsonStorage::load(path).unwrap();
        assert!(updated.get("FutureControl").is_none());
    }

    fn profile(root: &Path) -> State {
        State::open(root, true).unwrap()
    }

    #[test]
    // FIRST-16..19: deprecated or missing players fall back to the defaults.
    fn player_fallbacks() {
        use LivelyMediaPlayer as V;
        let all = Installed {
            mpv: true,
            media: true,
            libvlc: true,
            vlc: true,
        };
        let none = Installed::default();
        let apply = |video, gif, picture, web, installed| {
            let mut settings = SettingsModel {
                video_player: video,
                gif_player: gif,
                picture_player: picture,
                web_browser: web,
                ..Default::default()
            };
            fall_back(&mut settings, installed);
            (
                settings.video_player,
                settings.gif_player,
                settings.picture_player,
                settings.web_browser,
            )
        };
        for (video, kept) in [
            (V::wmf, true),
            (V::libvlcExt, true),
            (V::mpv, true),
            (V::vlc, true),
            (V::libvlc, false),
            (V::libmpv, false),
            (V::libmpvExt, false),
        ] {
            let got = apply(
                video,
                LivelyGifPlayer::mpv,
                LivelyPicturePlayer::mpv,
                LivelyWebBrowser::webview2,
                all,
            );
            assert_eq!(got.0, if kept { video } else { V::mpv }, "{video:?}");
            assert_eq!(
                apply(
                    video,
                    LivelyGifPlayer::mpv,
                    LivelyPicturePlayer::mpv,
                    LivelyWebBrowser::webview2,
                    none
                )
                .0,
                V::mpv
            );
        }
        for (gif, expected) in [
            (LivelyGifPlayer::libvlcExt, LivelyGifPlayer::libvlcExt),
            (LivelyGifPlayer::win10Img, LivelyGifPlayer::mpv),
            (LivelyGifPlayer::libmpvExt, LivelyGifPlayer::mpv),
        ] {
            assert_eq!(
                apply(
                    V::mpv,
                    gif,
                    LivelyPicturePlayer::mpv,
                    LivelyWebBrowser::cef,
                    all
                )
                .1,
                expected
            );
        }
        for picture in [
            LivelyPicturePlayer::picture,
            LivelyPicturePlayer::winApi,
            LivelyPicturePlayer::wmf,
        ] {
            let got = apply(
                V::mpv,
                LivelyGifPlayer::mpv,
                picture,
                LivelyWebBrowser::cef,
                all,
            );
            assert_eq!(got.2, LivelyPicturePlayer::mpv);
            // FIRST-19: CefSharp is not shipped, so a saved `cef` is `webview2` again.
            assert_eq!(got.3, LivelyWebBrowser::webview2);
        }
        for (saved, expected) in [
            (LivelyWebBrowser::cef, LivelyWebBrowser::webview2),
            (LivelyWebBrowser::webview2, LivelyWebBrowser::webview2),
        ] {
            for installed in [all, none] {
                let got = apply(
                    V::mpv,
                    LivelyGifPlayer::mpv,
                    LivelyPicturePlayer::mpv,
                    saved,
                    installed,
                );
                assert_eq!(got.3, expected, "{saved:?}");
            }
        }
        // A gif player whose binary or library is missing is replaced.
        let gif_media_only = Installed {
            media: true,
            ..Default::default()
        };
        for (installed, gif, expected) in [
            (none, LivelyGifPlayer::libvlcExt, LivelyGifPlayer::mpv),
            (none, LivelyGifPlayer::mpv, LivelyGifPlayer::mpv),
            (
                gif_media_only,
                LivelyGifPlayer::libvlcExt,
                LivelyGifPlayer::mpv,
            ),
            (
                Installed {
                    libvlc: true,
                    ..gif_media_only
                },
                LivelyGifPlayer::libvlcExt,
                LivelyGifPlayer::libvlcExt,
            ),
        ] {
            let got = apply(
                V::mpv,
                gif,
                LivelyPicturePlayer::mpv,
                LivelyWebBrowser::webview2,
                installed,
            );
            assert_eq!(got.1, expected, "{gif:?}");
        }
        // Upstream turns any other picture player into mpv. Here that holds while mpv exists;
        // without it the working player stays instead of trading it for one that is not there.
        let wmf = |installed| {
            apply(
                V::mpv,
                LivelyGifPlayer::mpv,
                LivelyPicturePlayer::wmf,
                LivelyWebBrowser::webview2,
                installed,
            )
            .2
        };
        assert_eq!(wmf(all), LivelyPicturePlayer::mpv);
        assert_eq!(wmf(gif_media_only), LivelyPicturePlayer::wmf);
        assert_eq!(wmf(none), LivelyPicturePlayer::mpv);
    }

    #[test]
    // FIRST-02, FIRST-03: bundles newer than the saved version are installed, in order.
    fn bundles_are_installed_once() {
        let root = tempfile::tempdir().unwrap();
        let application = root.path().join("app");
        let bundle = |kind: &str, number: i32, name: &str| {
            let folder = root.path().join(format!("source-{kind}-{number}"));
            std::fs::create_dir_all(folder.join(name)).unwrap();
            std::fs::write(folder.join(name).join("file"), number.to_string()).unwrap();
            let target = application.join("bundle").join(kind);
            std::fs::create_dir_all(&target).unwrap();
            lively_common::archive::create_from_folders(
                &target.join(format!("{number}.zip")),
                &[folder],
            )
            .unwrap();
        };
        bundle("wallpapers", 2, "second");
        bundle("wallpapers", 10, "tenth");
        bundle("themes", 1, "theme");
        let mut state = profile(&root.path().join("data"));
        state.settings.is_first_run = true;
        first_run_or_update(&mut state, &application).unwrap();
        assert_eq!(state.settings.wallpaper_bundle_version, 10);
        assert_eq!(state.settings.theme_bundle_version, 1);
        let library = PathBuf::from(state.settings.wallpaper_dir.clone().unwrap());
        let installed = |name: &str| {
            walk(&library.join(constants::WALLPAPER_INSTALL_DIR)).any(|p| {
                p.parent()
                    .and_then(Path::file_name)
                    .is_some_and(|parent| parent == name)
            })
        };
        assert!(installed("second") && installed("tenth"));
        assert!(walk(&state.paths.theme_dir).next().is_some());
        std::fs::remove_dir_all(&library).unwrap();
        first_run_or_update(&mut state, &application).unwrap();
        assert!(!library.exists(), "an installed bundle was extracted again");
        let saved: SettingsModel = JsonStorage::load(&state.paths.user_settings_path).unwrap();
        assert_eq!(saved.wallpaper_bundle_version, 10);
    }

    fn walk(folder: &Path) -> Box<dyn Iterator<Item = PathBuf>> {
        let Ok(entries) = std::fs::read_dir(folder) else {
            return Box::new(std::iter::empty());
        };
        Box::new(entries.flatten().flat_map(|entry| {
            let path = entry.path();
            if path.is_dir() {
                walk(&path)
            } else {
                Box::new(std::iter::once(path))
            }
        }))
    }

    #[test]
    // FIRST-07..13: each migration applies below its version and not at it.
    fn migrations_by_previous_version() {
        let root = tempfile::tempdir().unwrap();
        let mut state = profile(root.path());
        let library = PathBuf::from(state.settings.wallpaper_dir.clone().unwrap());
        for (name, kind, file) in [("video", 7, "a.mp4"), ("web", 1, "index.html")] {
            let folder = library.join(constants::WALLPAPER_INSTALL_DIR).join(name);
            std::fs::create_dir_all(&folder).unwrap();
            std::fs::write(folder.join(file), "x").unwrap();
            std::fs::write(
                folder.join("LivelyInfo.json"),
                serde_json::json!({"Type":kind,"FileName":file}).to_string(),
            )
            .unwrap();
            std::fs::create_dir_all(library.join(constants::WALLPAPER_SETTINGS_DIR).join(name))
                .unwrap();
        }
        let changed = |state: &mut State, previous: &str| {
            state.settings.is_updated = true;
            state.settings.app_previous_version = Some(previous.into());
            state.settings.language = Some("de-DE".into());
            state.settings.web_browser = LivelyWebBrowser::cef;
            state.settings.cef_disk_cache = true;
            state.settings.web_debug_port = Some("9222".into());
            state.settings.process_monitor_algorithm = ProcessMonitorAlgorithm::foreground;
            state.settings.app_focus_pause = AppRules::pause;
            state.settings.app_fullscreen_pause = AppRules::ignore;
            state.settings.display_pause_settings = DisplayPause::all;
            state.settings.screensaver_idle_delay = ScreensaverIdleTime::min5;
            state.rules = vec![Default::default()];
            migrate(state).unwrap();
        };
        let data = |name: &str| {
            library
                .join(constants::WALLPAPER_SETTINGS_DIR)
                .join(name)
                .exists()
        };
        changed(&mut state, "2.2.1.5");
        assert_eq!(
            state.settings.screensaver_idle_delay,
            ScreensaverIdleTime::min5
        );
        assert_eq!(state.settings.language.as_deref(), Some("de-DE"));

        changed(&mut state, "2.2.0.0");
        assert_eq!(
            state.settings.screensaver_idle_delay,
            ScreensaverIdleTime::none
        );
        assert_eq!(state.rules.len(), 1);
        assert!(state.settings.cef_disk_cache);
        assert_eq!(state.settings.web_browser, LivelyWebBrowser::cef);

        changed(&mut state, "2.1.0.0");
        let settings = &state.settings;
        assert_eq!(settings.language.as_deref(), Some(""));
        assert_eq!(settings.web_browser, LivelyWebBrowser::webview2);
        assert!(!settings.cef_disk_cache);
        assert_eq!(settings.web_debug_port.as_deref(), Some(""));
        assert_eq!(
            settings.process_monitor_algorithm,
            ProcessMonitorAlgorithm::grid
        );
        assert_eq!(settings.app_focus_pause, AppRules::ignore);
        assert_eq!(settings.app_fullscreen_pause, AppRules::pause);
        assert_eq!(settings.display_pause_settings, DisplayPause::perdisplay);
        assert!(state.rules.is_empty());
        let rules: Vec<ApplicationRulesModel> =
            JsonStorage::load(&state.paths.app_rules_path).unwrap();
        assert!(rules.is_empty());
        assert!(data("video") && data("web"));

        changed(&mut state, "2.0.9.0");
        assert!(!data("video"), "media properties survived the 2.1 upgrade");
        assert!(data("web"));
    }
}
