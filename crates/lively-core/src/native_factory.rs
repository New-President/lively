//! Builds library-owned launch options, scoped to this installation/profile.
use crate::{
    native_players::{Launch, NativePolicy, ProcessLaunch, Screenshot},
    plugins::Backend,
};
use lively_models::*;
use lively_player_media::mpv::{MpvOptions, config_dir_candidates, resolve_config_dir};
use std::{
    path::{Path, PathBuf},
    time::Duration,
};
pub(crate) fn app_dir() -> anyhow::Result<PathBuf> {
    Ok(std::env::current_exe()?
        .parent()
        .ok_or_else(|| anyhow::anyhow!("installation directory missing"))?
        .to_path_buf())
}
pub(crate) fn executable(variable: &str, relative: &str) -> anyhow::Result<PathBuf> {
    let path = match std::env::var_os(variable) {
        Some(path) => PathBuf::from(path),
        None => app_dir()?.join(relative),
    };
    anyhow::ensure!(path.is_file(), "PluginNotFound: {}", path.display());
    Ok(path)
}
/// Where the media player finds libVLC: `LIVELY_LIBVLC_DIR`, else a VLC placed in the
/// application folder (as upstream, none ships with the app), else nothing (the player searches its own `libvlc/win-x64`).
pub(crate) fn libvlc_dir() -> Option<PathBuf> {
    libvlc_dir_in(std::env::var_os("LIVELY_LIBVLC_DIR"), app_dir().ok())
}
fn libvlc_dir_in(
    configured: Option<std::ffi::OsString>,
    app_dir: Option<PathBuf>,
) -> Option<PathBuf> {
    configured.map(PathBuf::from).or_else(|| {
        let shipped = app_dir?.join("plugins/vlc");
        shipped.join("libvlc.dll").is_file().then_some(shipped)
    })
}
fn mpv_options(
    executable: PathBuf,
    file: &str,
    info: &LivelyInfoModel,
    settings: &SettingsModel,
    property: Option<&Path>,
    config_dir: Option<PathBuf>,
    windowed: bool,
) -> anyhow::Result<MpvOptions> {
    let mut options = MpvOptions::new(executable, file, info.kind);
    options.hardware_decoding = settings.video_player_hw_accel;
    options.windowed = windowed;
    options.color_space = settings.video_target_color_space_mode;
    options.property_file = property.map(Path::to_path_buf);
    options.window_timeout = Duration::from_millis(settings.wallpaper_wait_time.max(1) as u64);
    options.config_dir = config_dir;
    options.extra_args =
        crate::wallpapers::split_arguments(info.arguments.as_deref().unwrap_or_default())?;
    Ok(options)
}

/// Whether a subtitle file that mpv shows by itself lies beside the video: `name.srt` or, with a
/// language, `name.en.srt`.
fn has_subtitle_file(video: &Path) -> bool {
    const KINDS: [&str; 17] = [
        "ass", "idx", "lrc", "mks", "pgs", "rt", "sbv", "scc", "smi", "srt", "ssa", "sub", "sup",
        "utf", "utf-8", "utf8", "vtt",
    ];
    let (Some(folder), Some(name)) = (video.parent(), video.file_stem()) else {
        return false;
    };
    let name = name.to_string_lossy().to_lowercase();
    std::fs::read_dir(folder).is_ok_and(|files| {
        files.flatten().any(|file| {
            let file = file.file_name().to_string_lossy().to_lowercase();
            let Some((other, kind)) = file.rsplit_once('.') else {
                return false;
            };
            KINDS.contains(&kind)
                && other.strip_prefix(&name).is_some_and(|rest| {
                    rest.is_empty()
                        || rest.strip_prefix('.').is_some_and(|language| {
                            (2..=3).contains(&language.split('-').next().unwrap_or_default().len())
                                && !language.contains(['.', ' '])
                        })
                })
        })
    })
}

/// What this wallpaper asks for that only mpv can do.
fn only_in_mpv(
    file: &Path,
    config_present: bool,
    property: Option<&Path>,
    arguments: &str,
) -> Vec<String> {
    let mut skipped = Vec::new();
    if has_subtitle_file(file) {
        skipped.push("subtitles".into());
    }
    if config_present {
        skipped.push("portable_config".into());
    }
    if !arguments.trim().is_empty() {
        skipped.push("LivelyInfo.Arguments".into());
    }
    if let Some(property) = property.filter(|path| path.is_file()) {
        match lively_common::JsonStorage::load::<LivelyProperties>(property) {
            Ok(controls) => skipped.extend(
                controls
                    .iter()
                    .filter(|(name, control)| {
                        !lively_player_media::launch::native_supports_control(name, control)
                    })
                    .map(|(name, _)| format!("property {name}")),
            ),
            Err(_) => skipped.push("LivelyProperties.json".into()),
        }
    }
    skipped
}

pub fn launch(
    backend: Backend,
    model: &LibraryModel,
    settings: &SettingsModel,
    paths: &lively_common::CommonPaths,
    property: Option<&Path>,
    bounds: Rectangle,
    no_desktop: bool,
) -> anyhow::Result<Launch> {
    let file = model
        .file_path
        .as_deref()
        .ok_or_else(|| anyhow::anyhow!("WallpaperFile: file path missing"))?;
    let info = model
        .lively_info
        .as_ref()
        .ok_or_else(|| anyhow::anyhow!("WallpaperFile: metadata missing"))?;
    let timeout = Duration::from_millis(settings.wallpaper_wait_time.max(1) as u64);
    let process = match backend {
        Backend::Application => ProcessLaunch {
            executable: PathBuf::from(file),
            args: crate::wallpapers::split_arguments(
                info.arguments.as_deref().unwrap_or_default(),
            )?,
            protocol: false,
            seek: false,
            native: None,
            mixer_volume: true,
            window_kind: info.kind,
            timeout,
            screenshot: Screenshot::Unsupported,
            windowless: false,
        },
        Backend::Mpv | Backend::Native => {
            let config_dir = resolve_config_dir(&config_dir_candidates(&app_dir()?, paths));
            let mpv = crate::mpv_download::locate(&paths.app_data_dir);
            let mpv_options = |exe| {
                mpv_options(
                    exe,
                    file,
                    info,
                    settings,
                    property,
                    config_dir.clone(),
                    no_desktop,
                )
            };
            if backend == Backend::Mpv {
                return Ok(Launch::Mpv(mpv_options(mpv?)?, settings.wallpaper_scaling));
            }
            let skipped = only_in_mpv(
                Path::new(file),
                config_dir.is_some(),
                property.or_else(|| model.lively_property_path.as_deref().map(Path::new)),
                info.arguments.as_deref().unwrap_or_default(),
            );
            let native = executable(
                "LIVELY_MEDIA_PLAYER",
                lively_player_media::launch::PLAYER_EXE,
            );
            // An mpv that has to be fetched first is waited for while this player shows the file.
            if let Ok(mpv) = &mpv
                && (native.is_err() || (!skipped.is_empty() && mpv.is_file()))
            {
                return Ok(Launch::Mpv(
                    mpv_options(mpv.clone())?,
                    settings.wallpaper_scaling,
                ));
            }
            let fallback = mpv.ok().map(mpv_options).transpose()?.map(Box::new);
            let mut args = lively_player_media::launch::native_player_args(
                file,
                property,
                settings.wallpaper_scaling,
                settings.video_player_hw_accel,
                no_desktop,
                settings.video_target_color_space_mode,
            );
            if fallback.is_some() {
                args.push(lively_player_media::launch::SUBTITLES_BY_MPV.into());
            }
            ProcessLaunch {
                executable: native?,
                args,
                protocol: true,
                seek: info.kind != WallpaperType::picture,
                native: Some(NativePolicy {
                    fallback,
                    scaler: settings.wallpaper_scaling,
                    skipped,
                    shared_outputs: 1,
                }),
                mixer_volume: false,
                window_kind: info.kind,
                timeout,
                screenshot: Screenshot::Player,
                windowless: true,
            }
        }
        Backend::Wmf => ProcessLaunch {
            executable: executable(
                "LIVELY_MEDIA_PLAYER",
                lively_player_media::launch::PLAYER_EXE,
            )?,
            args: lively_player_media::launch::wmf_player_args(file, 0, settings.wallpaper_scaling),
            protocol: true,
            seek: false,
            native: None,
            mixer_volume: false,
            window_kind: info.kind,
            timeout,
            screenshot: Screenshot::Window {
                full_content: info.kind != WallpaperType::picture,
            },
            windowless: true,
        },
        Backend::LibVlc => {
            let runtime = libvlc_dir();
            ProcessLaunch {
                executable: executable(
                    "LIVELY_MEDIA_PLAYER",
                    lively_player_media::launch::PLAYER_EXE,
                )?,
                args: lively_player_media::launch::libvlc_player_args(
                    &lively_player_media::launch::LibVlcLaunch {
                        path: file,
                        property_path: property,
                        hardware_decoding: settings.video_player_hw_accel,
                        theme: settings.application_theme,
                        width: bounds.width,
                        height: bounds.height,
                        libvlc_dir: runtime.as_deref(),
                    },
                ),
                protocol: true,
                seek: false,
                native: None,
                mixer_volume: false,
                window_kind: info.kind,
                timeout,
                screenshot: Screenshot::Player,
                windowless: true,
            }
        }
        Backend::Vlc => ProcessLaunch {
            executable: executable("LIVELY_VLC", "plugins/vlc/vlc.exe")?,
            args: lively_player_media::launch::vlc_exe_args(
                file,
                settings.wallpaper_scaling,
                bounds.width,
                bounds.height,
                settings.video_player_hw_accel,
            ),
            protocol: false,
            seek: false,
            native: None,
            mixer_volume: false,
            window_kind: info.kind,
            timeout,
            screenshot: Screenshot::Unsupported,
            windowless: true,
        },
        _ => anyhow::bail!("PluginNotFound: backend is not a native media process"),
    };
    Ok(Launch::Process(process))
}

/// This branch is reachable only in a normal desktop start; tests route WinAPI pictures to WMF windows.
pub fn set_picture(
    display: &DisplayMonitor,
    model: &LibraryModel,
    settings: &SettingsModel,
) -> anyhow::Result<()> {
    let path = model
        .file_path
        .as_deref()
        .ok_or_else(|| anyhow::anyhow!("WallpaperFile: missing path"))?;
    set_picture_file(display, path, settings)
}

pub(crate) fn set_picture_file(
    display: &DisplayMonitor,
    path: &str,
    settings: &SettingsModel,
) -> anyhow::Result<()> {
    struct Apartment;
    impl Drop for Apartment {
        fn drop(&mut self) {
            // SAFETY: this guard balances the successful CoInitializeEx on this main thread.
            unsafe {
                windows::Win32::System::Com::CoUninitialize();
            }
        }
    }
    // SAFETY: main-thread scoped STA; adapter is dropped before the balancing apartment guard.
    unsafe {
        windows::Win32::System::Com::CoInitializeEx(
            None,
            windows::Win32::System::Com::COINIT_APARTMENTTHREADED,
        )
        .ok()?;
    }
    let _apartment = Apartment;
    lively_desktop::picture::PictureWallpaper::new()?.set(
        display.device_id.as_deref().unwrap_or_default(),
        path,
        settings.wallpaper_arrangement,
        settings.wallpaper_scaling,
    )?;
    Ok(())
}
#[cfg(test)]
pub(crate) struct TestEnvGuard {
    _lock: std::sync::MutexGuard<'static, ()>,
    saved: Vec<(&'static str, Option<std::ffi::OsString>)>,
}

#[cfg(test)]
impl TestEnvGuard {
    pub(crate) fn set(vars: &[(&'static str, &Path)]) -> Self {
        static LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());
        let lock = LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let mut saved = Vec::with_capacity(vars.len());
        for &(key, value) in vars {
            saved.push((key, std::env::var_os(key)));
            // SAFETY: serialized by `LOCK` across all unit tests that set player env vars.
            unsafe {
                std::env::set_var(key, value);
            }
        }
        Self { _lock: lock, saved }
    }
}

#[cfg(test)]
impl Drop for TestEnvGuard {
    fn drop(&mut self) {
        for (key, previous) in self.saved.drain(..).rev() {
            // SAFETY: still holding `_lock`; restores previous environment state.
            unsafe {
                match previous {
                    Some(value) => std::env::set_var(key, value),
                    None => std::env::remove_var(key),
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn model(file: &str) -> LibraryModel {
        LibraryModel {
            file_path: Some(file.into()),
            lively_info: Some(LivelyInfoModel {
                kind: WallpaperType::video,
                ..Default::default()
            }),
            ..Default::default()
        }
    }

    fn process(backend: Backend, settings: &SettingsModel, file: &str) -> ProcessLaunch {
        let paths = lively_common::CommonPaths::new(Path::new("."), Path::new("."));
        let bounds = Rectangle::new(0, 0, 1920, 1080);
        match launch(backend, &model(file), settings, &paths, None, bounds, true).unwrap() {
            Launch::Process(process) => process,
            Launch::Mpv(..) => panic!("not a process"),
        }
    }

    #[test]
    fn what_needs_mpv_is_named() {
        let root = tempfile::tempdir().unwrap();
        let known = root.path().join("known.json");
        let custom = root.path().join("custom.json");
        std::fs::write(
            &known,
            r#"{"gamma":{"type":"slider","value":10},"mute":{"type":"checkbox","value":true}}"#,
        )
        .unwrap();
        std::fs::write(
            &custom,
            r#"{"deband":{"type":"checkbox","value":true},"dither":{"type":"slider","value":1}}"#,
        )
        .unwrap();
        let (known, custom) = (Some(known.as_path()), Some(custom.as_path()));
        let video = root.path().join("Sea.mp4");
        assert!(only_in_mpv(&video, false, known, " ").is_empty());
        for (name, shown) in [
            ("sea.txt", false),
            ("seaside.srt", false),
            ("sea.behind the scenes.srt", false),
            ("sea.srt", true),
            ("Sea.en.ass", true),
            ("sea.pt-br.vtt", true),
        ] {
            let file = root.path().join(name);
            std::fs::write(&file, "x").unwrap();
            assert_eq!(has_subtitle_file(&video), shown, "{name}");
            std::fs::remove_file(file).unwrap();
        }
        std::fs::write(root.path().join("sea.srt"), "x").unwrap();
        assert_eq!(only_in_mpv(&video, false, known, " "), ["subtitles"]);
        let video = root.path().join("other.mp4");
        assert_eq!(
            only_in_mpv(&video, true, custom, "--loop=inf"),
            ["portable_config", "LivelyInfo.Arguments", "property dither",]
        );
    }

    #[test]
    // Lively's own player starts first. mpv is used at once if it is there and needed, else it is
    // the fallback; if it can only be fetched, the own player starts in any case.
    fn mpv_is_used_when_needed_and_named_when_it_has_to_be_fetched() {
        let root = tempfile::tempdir().unwrap();
        let player = root.path().join("player.exe");
        let mpv = root.path().join("mpv.exe");
        let list = root.path().join("download.json");
        for file in [&player, &mpv] {
            std::fs::write(file, "x").unwrap();
        }
        std::fs::write(
            &list,
            json!({"url": "https://localhost/mpv.zip", "size": 1, "sha256": "ab".repeat(32)})
                .to_string(),
        )
        .unwrap();
        let paths = lively_common::CommonPaths::new(root.path(), root.path());
        let start = |arguments: &str| {
            let mut model = model("a.mp4");
            model.lively_info.as_mut().unwrap().arguments = Some(arguments.into());
            launch(
                Backend::Native,
                &model,
                &SettingsModel::default(),
                &paths,
                None,
                Rectangle::new(0, 0, 320, 240),
                true,
            )
            .unwrap()
        };
        let policy = |launch| match launch {
            Launch::Process(process) => {
                let native = process.native.unwrap();
                let by_mpv = lively_player_media::launch::SUBTITLES_BY_MPV;
                let leaves = process.args.iter().any(|arg| arg == by_mpv);
                assert_eq!(leaves, native.fallback.is_some());
                (native.fallback.map(|mpv| mpv.executable), native.skipped)
            }
            Launch::Mpv(..) => panic!("mpv was started first"),
        };
        {
            let _env = TestEnvGuard::set(&[("LIVELY_MEDIA_PLAYER", &player), ("LIVELY_MPV", &mpv)]);
            assert_eq!(policy(start("")), (Some(mpv.clone()), vec![]));
            assert!(matches!(start("--loop=inf"), Launch::Mpv(..)));
        }
        let skipped = vec!["LivelyInfo.Arguments".to_owned()];
        {
            let _env = TestEnvGuard::set(&[
                ("LIVELY_MEDIA_PLAYER", &player),
                ("LIVELY_MPV_DOWNLOAD", &list),
            ]);
            let later = root.path().join("plugins/mpv-abababab/mpv.exe");
            assert_eq!(
                policy(start("--loop=inf")),
                (Some(later.clone()), skipped.clone())
            );
            std::fs::create_dir_all(later.parent().unwrap()).unwrap();
            std::fs::write(&later, "x").unwrap();
            assert!(matches!(start("--loop=inf"), Launch::Mpv(..)));
        }
        let _env = TestEnvGuard::set(&[
            ("LIVELY_MEDIA_PLAYER", &player),
            ("LIVELY_MPV_DOWNLOAD", &root.path().join("absent.json")),
        ]);
        assert_eq!(policy(start("--loop=inf")), (None, skipped));
    }

    #[test]
    // SET-24, SET-32, SET-51: the wait time, hardware decoding and scaling reach the players.
    fn settings_reach_the_player_launches() {
        let folder = tempfile::tempdir().unwrap();
        let program = folder.path().join("program.exe");
        std::fs::write(&program, "x").unwrap();
        let _env = TestEnvGuard::set(&[
            ("LIVELY_MEDIA_PLAYER", &program),
            ("LIVELY_VLC", &program),
            ("LIVELY_MPV", &program),
        ]);
        let with = |change: &dyn Fn(&mut SettingsModel)| {
            let mut settings = SettingsModel::default();
            change(&mut settings);
            settings
        };
        let hardware = |on| with(&|s| s.video_player_hw_accel = on);
        let scaling = |value| with(&|s| s.wallpaper_scaling = value);
        for backend in [Backend::LibVlc, Backend::Vlc] {
            assert_ne!(
                process(backend, &hardware(true), "a.mp4").args,
                process(backend, &hardware(false), "a.mp4").args,
                "{backend:?} ignores hardware decoding"
            );
        }
        for backend in [Backend::Wmf, Backend::Vlc] {
            assert_ne!(
                process(backend, &scaling(WallpaperScaler::fill), "a.mp4").args,
                process(backend, &scaling(WallpaperScaler::uniform), "a.mp4").args,
                "{backend:?} ignores the scaler"
            );
        }
        let settings = with(&|s| {
            s.wallpaper_wait_time = 1234;
            s.video_player_hw_accel = false;
            s.wallpaper_scaling = WallpaperScaler::uniform;
        });
        assert_eq!(
            process(Backend::Wmf, &settings, "a.mp4").timeout,
            Duration::from_millis(1234)
        );
        let paths = lively_common::CommonPaths::new(Path::new("."), Path::new("."));
        let Launch::Mpv(options, scaler) = launch(
            Backend::Mpv,
            &model("a.mp4"),
            &settings,
            &paths,
            None,
            Rectangle::new(0, 0, 1, 1),
            true,
        )
        .unwrap() else {
            panic!("mpv is not a process launch");
        };
        let vlc = process(Backend::Vlc, &settings, "a.mp4");
        assert!(!vlc.protocol);
        assert!(!vlc.mixer_volume);
        assert_eq!(vlc.screenshot, Screenshot::Unsupported);
        let app = process(Backend::Application, &settings, &program.to_string_lossy());
        assert!(!app.protocol);
        assert!(app.mixer_volume);
        assert_eq!(app.screenshot, Screenshot::Unsupported);
        assert!(!options.hardware_decoding);
        assert_eq!(scaler, WallpaperScaler::uniform);
    }

    #[test]
    // The media player gets libVLC from the variable, else from the installed VLC folder, else
    // from nothing (it then searches its own `libvlc/win-x64`).
    fn libvlc_directory_is_the_variable_then_the_shipped_vlc_then_nothing() {
        let app = tempfile::tempdir().unwrap();
        let shipped = app.path().join("plugins/vlc");
        let app_dir = Some(app.path().to_path_buf());
        assert_eq!(libvlc_dir_in(None, app_dir.clone()), None, "no folder");
        std::fs::create_dir_all(&shipped).unwrap();
        assert_eq!(libvlc_dir_in(None, app_dir.clone()), None, "no library");
        std::fs::write(shipped.join("libvlc.dll"), "x").unwrap();
        assert_eq!(libvlc_dir_in(None, app_dir.clone()), Some(shipped.clone()));
        let own = std::ffi::OsString::from("D:\\own\\libvlc");
        assert_eq!(
            libvlc_dir_in(Some(own.clone()), app_dir),
            Some(PathBuf::from(own)),
            "the variable wins over the shipped folder"
        );
        assert_eq!(libvlc_dir_in(None, None), None, "no application folder");
    }

    #[test]
    // The launch passes the variable's folder to the media player, and no folder otherwise.
    fn libvlc_launch_carries_the_directory_only_when_there_is_one() {
        let folder = tempfile::tempdir().unwrap();
        let program = folder.path().join("program.exe");
        std::fs::write(&program, "x").unwrap();
        let library = folder.path().join("vlc-runtime");
        let _env = TestEnvGuard::set(&[
            ("LIVELY_MEDIA_PLAYER", &program),
            ("LIVELY_LIBVLC_DIR", &library),
        ]);
        let args = process(Backend::LibVlc, &SettingsModel::default(), "a.mp4").args;
        let at = args.iter().position(|a| a == "--libvlc-dir").unwrap();
        assert_eq!(args[at + 1], library.to_string_lossy());
    }

    #[test]
    // SET-81: inspect generated mpv arguments after the core's production factory.
    fn color_space_setting_reaches_generated_mpv_arguments() {
        let root = tempfile::tempdir().unwrap();
        let program = root.path().join("mpv.exe");
        std::fs::write(&program, "stand-in").unwrap();
        let _env = TestEnvGuard::set(&[("LIVELY_MPV", &program)]);
        let paths = lively_common::CommonPaths::new(root.path(), root.path());
        assert_eq!(
            SettingsModel::default().video_target_color_space_mode,
            TargetColorspaceHintMode::target
        );
        for (mode, expected) in [
            (TargetColorspaceHintMode::target, "target"),
            (TargetColorspaceHintMode::source, "source"),
            (TargetColorspaceHintMode::sourceDynamic, "source-dynamic"),
        ] {
            let settings = SettingsModel {
                video_target_color_space_mode: mode,
                ..Default::default()
            };
            let Launch::Mpv(options, _) = launch(
                Backend::Mpv,
                &model("video.mp4"),
                &settings,
                &paths,
                None,
                Rectangle::new(0, 0, 320, 240),
                true,
            )
            .unwrap() else {
                panic!("expected mpv launch")
            };
            let args =
                lively_player_media::mpv::build_args(&options, "private-color-test").unwrap();
            let hints: Vec<_> = args
                .iter()
                .filter(|arg| arg.starts_with("--target-colorspace-hint-mode="))
                .collect();
            assert_eq!(
                hints,
                [&format!("--target-colorspace-hint-mode={expected}")]
            );
        }
    }
}
