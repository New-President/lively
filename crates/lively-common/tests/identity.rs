//! Identity and data-folder resolution, against fixtures only: nothing here reads or writes the
//! installed Lively, the registry or the real profile.
use lively_common::identity::{
    DataSource, Environment, Identity, MARKER_FILE, Profile, identity_beside,
};
use std::ffi::OsString;
use std::path::{Path, PathBuf};

fn environment(data_dir: Option<&str>) -> Environment {
    Environment {
        local_app_data: Some(OsString::from(r"C:\fixture\Local")),
        temp: PathBuf::from(r"C:\fixture\Temp"),
        data_dir: data_dir.map(OsString::from),
    }
}

#[test]
fn rust_identity_never_uses_the_upstream_names() {
    let rust = Identity::Rust;
    assert_eq!(rust.application_name(), "Lively Wallpaper Rust");
    assert_eq!(rust.data_folder(), "Lively Wallpaper Rust");
    assert_eq!(rust.run_value(), "LivelyRust");
    let upstream = Identity::Upstream;
    assert_eq!(upstream.application_name(), "Lively Wallpaper");
    assert_eq!(upstream.run_value(), "Lively");
    assert_eq!(Identity::default(), Identity::Rust);
}

#[test]
fn default_profile_is_isolated_from_upstream_data_and_temp_cache() {
    let profile = Profile::resolve_with(None, Identity::Rust, &environment(None)).unwrap();
    assert_eq!(profile.source, DataSource::Default);
    assert_eq!(
        profile.data_dir,
        Path::new(r"C:\fixture\Local\Lively Wallpaper Rust")
    );
    let paths = profile.paths();
    assert_eq!(paths.app_data_dir, profile.data_dir);
    assert_eq!(
        paths.user_settings_path,
        profile.data_dir.join("Settings.json")
    );
    assert_eq!(
        paths.theme_cache_dir,
        Path::new(r"C:\fixture\Temp\Lively Wallpaper Rust\themes")
    );
    assert_eq!(
        paths.cef_root_cache_dir,
        Path::new(r"C:\fixture\Temp\Lively Wallpaper Rust\CEF")
    );
    for path in [
        &paths.app_data_dir,
        &paths.theme_cache_dir,
        &paths.cef_root_cache_dir,
    ] {
        assert!(
            !path.starts_with(r"C:\fixture\Local\Lively Wallpaper")
                || path.starts_with(r"C:\fixture\Local\Lively Wallpaper Rust"),
            "{path:?} is inside upstream's folder"
        );
    }
}

#[test]
fn replacement_identity_uses_upstream_folders_and_run_value() {
    let profile = Profile::resolve_with(None, Identity::Upstream, &environment(None)).unwrap();
    assert_eq!(
        profile.data_dir,
        Path::new(r"C:\fixture\Local\Lively Wallpaper")
    );
    assert_eq!(
        profile.paths().theme_cache_dir,
        Path::new(r"C:\fixture\Temp\Lively Wallpaper\themes")
    );
}

#[test]
fn explicit_beats_environment_beats_default() {
    let env = environment(Some(r"D:\from-env"));
    let explicit =
        Profile::resolve_with(Some(Path::new(r"D:\explicit")), Identity::Rust, &env).unwrap();
    assert_eq!(explicit.source, DataSource::Explicit);
    assert_eq!(explicit.data_dir, Path::new(r"D:\explicit"));
    let from_env = Profile::resolve_with(None, Identity::Rust, &env).unwrap();
    assert_eq!(from_env.source, DataSource::Environment);
    assert_eq!(from_env.data_dir, Path::new(r"D:\from-env"));
    let empty = Profile::resolve_with(None, Identity::Rust, &environment(Some(""))).unwrap();
    assert_eq!(empty.source, DataSource::Default);
}

#[test]
fn an_isolated_profile_keeps_its_cache_inside_itself() {
    for identity in [Identity::Rust, Identity::Upstream] {
        let profile =
            Profile::resolve_with(Some(Path::new(r"D:\iso")), identity, &environment(None))
                .unwrap();
        let paths = profile.paths();
        assert!(paths.theme_cache_dir.starts_with(r"D:\iso"));
        assert!(paths.cef_root_cache_dir.starts_with(r"D:\iso"));
    }
}

#[test]
fn explicit_profile_needs_no_local_app_data() {
    let mut env = environment(None);
    env.local_app_data = None;
    assert!(Profile::resolve_with(Some(Path::new(r"D:\x")), Identity::Rust, &env).is_ok());
    let error = Profile::resolve_with(None, Identity::Rust, &env).unwrap_err();
    assert_eq!(error.kind(), std::io::ErrorKind::NotFound);
}

#[test]
fn new_keeps_the_upstream_cache_layout_for_fixtures() {
    let paths = lively_common::CommonPaths::new("data", "temp");
    assert_eq!(
        paths.theme_cache_dir,
        Path::new("temp").join("Lively Wallpaper/themes")
    );
}

#[test]
fn only_an_exact_marker_selects_the_upstream_identity() {
    let dir = tempfile::tempdir().unwrap();
    assert_eq!(identity_beside(dir.path()).unwrap(), Identity::Rust);
    let marker = dir.path().join(MARKER_FILE);
    std::fs::write(&marker, "upstream\r\n").unwrap();
    assert_eq!(identity_beside(dir.path()).unwrap(), Identity::Upstream);
    for bad in ["", "Upstream-ish", "rust", "upstream upstream"] {
        std::fs::write(&marker, bad).unwrap();
        let error = identity_beside(dir.path()).unwrap_err();
        assert_eq!(error.kind(), std::io::ErrorKind::InvalidData, "{bad:?}");
    }
}

#[test]
fn a_test_binary_without_a_marker_is_the_rust_identity() {
    // The test executable's folder never holds the marker.
    assert_eq!(
        lively_common::identity::current_identity().unwrap(),
        Identity::Rust
    );
    let paths = lively_common::CommonPaths::for_current_user().unwrap();
    assert!(paths.app_data_dir.ends_with("Lively Wallpaper Rust"));
    assert!(
        paths
            .theme_cache_dir
            .ends_with("Lively Wallpaper Rust/themes")
    );
}

#[test]
fn identity_folders_match_the_models_defaults() {
    assert_eq!(
        Identity::Rust.data_folder(),
        lively_models::RUST_DATA_FOLDER
    );
    assert_eq!(
        Identity::Upstream.data_folder(),
        lively_models::UPSTREAM_DATA_FOLDER
    );
}

// PARITY: FIRST-23 (production Profile::paths -> CommonPaths::for_identity matches every Constants.CommonPaths and Constants.MachineLearning path).
#[test]
fn upstream_identity_paths_match_all_constants() {
    let profile = Profile::resolve_with(None, Identity::Upstream, &environment(None)).unwrap();
    let paths = profile.paths();
    let app_data = Path::new(r"C:\fixture\Local\Lively Wallpaper");
    assert_eq!(paths.app_data_dir, app_data);
    for (actual, relative) in [
        (&paths.log_dir, "logs"),
        (&paths.log_dir_ui, "UI"),
        (&paths.temp_dir, "temp"),
        (&paths.temp_cef_dir, "Cef"),
        (&paths.temp_webview2_dir, "WebView2"),
        (&paths.temp_video_dir, "Mpv"),
        (&paths.app_rules_path, "AppRules.json"),
        (&paths.wallpaper_layout_path, "WallpaperLayout.json"),
        (&paths.screensaver_layout_path, "ScreenSaverLayout.json"),
        (&paths.user_settings_path, "Settings.json"),
        (
            &paths.music_app_exclusion_rules_path,
            "MusicAppExclusionRules.json",
        ),
        (&paths.weather_settings_path, "WeatherSettings.json"),
        (&paths.theme_dir, "Themes"),
        (&paths.tokens_path, "Tokens.dat"),
        (&paths.screenshot_dir, "Screenshots"),
        (&paths.ml_dir, "ML"),
        (&paths.midas_dir, r"ML\Midas"),
    ] {
        assert_eq!(actual, &app_data.join(relative), "{relative}");
    }
    assert_eq!(
        paths.theme_cache_dir,
        Path::new(r"C:\fixture\Temp\Lively Wallpaper\themes")
    );
    assert_eq!(
        paths.cef_root_cache_dir,
        Path::new(r"C:\fixture\Temp\Lively Wallpaper\CEF")
    );
}
