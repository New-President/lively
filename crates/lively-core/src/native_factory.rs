//! Builds library-owned launch options, scoped to this installation/profile.
use crate::{
    native_players::{Launch, ProcessLaunch, Screenshot},
    plugins::Backend,
};
use lively_models::*;
use std::{
    path::{Path, PathBuf},
    time::Duration,
};
fn app_dir() -> anyhow::Result<PathBuf> {
    Ok(std::env::current_exe()?
        .parent()
        .ok_or_else(|| anyhow::anyhow!("installation directory missing"))?
        .to_path_buf())
}
fn executable(variable: &str, relative: &str) -> anyhow::Result<PathBuf> {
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
            mixer_volume: true,
            window_kind: info.kind,
            timeout,
            screenshot: Screenshot::Unsupported,
            windowless: false,
        },
        Backend::Mpv => {
            let mut options = lively_player_media::mpv::MpvOptions::new(
                executable("LIVELY_MPV", "plugins/mpv/mpv.exe")?,
                file,
                info.kind,
            );
            options.hardware_decoding = settings.video_player_hw_accel;
            options.windowed = no_desktop;
            options.color_space = settings.video_target_color_space_mode;
            options.property_file = property.map(Path::to_path_buf);
            options.window_timeout = timeout;
            let install = app_dir()?;
            options.config_dir = lively_player_media::mpv::resolve_config_dir(
                &lively_player_media::mpv::config_dir_candidates(&install, paths),
            );
            options.extra_args =
                crate::wallpapers::split_arguments(info.arguments.as_deref().unwrap_or_default())?;
            return Ok(Launch::Mpv(options, settings.wallpaper_scaling));
        }
        Backend::Native => ProcessLaunch {
            executable: executable(
                "LIVELY_MEDIA_PLAYER",
                lively_player_media::launch::PLAYER_EXE,
            )?,
            args: lively_player_media::launch::native_player_args(
                file,
                property,
                settings.wallpaper_scaling,
                settings.video_player_hw_accel,
            ),
            protocol: true,
            seek: info.kind != WallpaperType::picture,
            mixer_volume: false,
            window_kind: info.kind,
            timeout,
            screenshot: Screenshot::Player,
            windowless: true,
        },
        Backend::Wmf => ProcessLaunch {
            executable: executable(
                "LIVELY_MEDIA_PLAYER",
                lively_player_media::launch::PLAYER_EXE,
            )?,
            args: lively_player_media::launch::wmf_player_args(file, 0, settings.wallpaper_scaling),
            protocol: true,
            seek: false,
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
