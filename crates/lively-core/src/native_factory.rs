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
fn executable(variable: &str, relative: &str) -> anyhow::Result<PathBuf> {
    let path = std::env::var_os(variable).map(PathBuf::from).unwrap_or(
        std::env::current_exe()?
            .parent()
            .ok_or_else(|| anyhow::anyhow!("installation directory missing"))?
            .join(relative),
    );
    anyhow::ensure!(path.is_file(), "PluginNotFound: {}", path.display());
    Ok(path)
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
            timeout,
            screenshot: Screenshot::Unsupported,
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
            let install = std::env::current_exe()?
                .parent()
                .ok_or_else(|| anyhow::anyhow!("installation directory missing"))?
                .to_path_buf();
            options.config_dir = lively_player_media::mpv::resolve_config_dir(
                &lively_player_media::mpv::config_dir_candidates(&install, paths),
            );
            options.extra_args =
                crate::wallpapers::split_arguments(info.arguments.as_deref().unwrap_or_default())?;
            return Ok(Launch::Mpv(options, settings.wallpaper_scaling));
        }
        Backend::Wmf => ProcessLaunch {
            executable: executable(
                "LIVELY_MEDIA_PLAYER",
                lively_player_media::launch::PLAYER_EXE,
            )?,
            args: lively_player_media::launch::wmf_player_args(file, 0, settings.wallpaper_scaling),
            protocol: true,
            timeout,
            screenshot: Screenshot::Window {
                full_content: info.kind != WallpaperType::picture,
            },
        },
        Backend::LibVlc => {
            let runtime = std::env::var_os("LIVELY_LIBVLC_DIR").map(PathBuf::from);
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
                timeout,
                screenshot: Screenshot::Player,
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
            timeout,
            screenshot: Screenshot::Unsupported,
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
        model
            .file_path
            .as_deref()
            .ok_or_else(|| anyhow::anyhow!("WallpaperFile: missing path"))?,
        settings.wallpaper_arrangement,
        settings.wallpaper_scaling,
    )?;
    Ok(())
}
