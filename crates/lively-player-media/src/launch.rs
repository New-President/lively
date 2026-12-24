//! What the core needs to start a player: command lines, exit codes and the
//! missing-codec contract. Arguments are returned unquoted, one per element,
//! for `std::process::Command::args`.

use lively_models::{AppTheme, TargetColorspaceHintMode, WallpaperScaler};
use std::path::Path;

/// File name of the player executable once packaged.
pub const PLAYER_EXE: &str = "Lively.Player.Media.exe";
/// Makes the app's own player refuse a video with subtitles, which it does not show. For when
/// there is an mpv to take over.
pub const SUBTITLES_BY_MPV: &str = "--subtitles-by-mpv";

/// The command line was not understood (Windows `ERROR_INVALID_PARAMETER`,
/// which upstream's core reports as a player error).
pub const EXIT_INVALID_ARGUMENTS: i32 = 87;
/// libVLC is not in the plugins directory (Windows `ERROR_MOD_NOT_FOUND`).
/// The core should report "plugin not found".
pub const EXIT_PLUGIN_NOT_FOUND: i32 = 126;
/// The player could not start.
pub const EXIT_FAILURE: i32 = 1;

/// Start of the console error message sent, before `msg_wploaded` with
/// `Success=false`, when Media Foundation has no codec for the file. The core
/// turns this into `WallpaperPluginMediaCodecException`.
pub const CODEC_ERROR_PREFIX: &str = "MediaCodecMissing: ";

fn strings<const N: usize>(items: [&str; N]) -> Vec<String> {
    items.into_iter().map(str::to_owned).collect()
}

/// Arguments for the Media Foundation player (`VideoWmfProcess.cs`). The core
/// starts it with volume 0.
pub fn wmf_player_args(path: &str, volume: i32, scaler: WallpaperScaler) -> Vec<String> {
    strings([
        "--player",
        "wmf",
        "--path",
        path,
        "--volume",
        &volume.to_string(),
        "--stretch",
        &scaler.0.to_string(),
    ])
}

/// Whether the native player can apply a LivelyProperties control that mpv applies.
pub fn native_supports_control(name: &str, control: &lively_models::ControlModel) -> bool {
    match control {
        lively_models::ControlModel::SliderModel(slider) => {
            crate::native::supports(name, slider.value)
        }
        lively_models::ControlModel::CheckboxModel(checkbox) => {
            crate::native::supports(name, f64::from(u8::from(checkbox.value)))
        }
        // The scaler is implemented. mpv does not act on other control types.
        _ => true,
    }
}

/// Arguments for the app's own player. It starts without sound, as mpv does, and applies the
/// saved properties itself.
pub fn native_player_args(
    path: &str,
    property_path: Option<&Path>,
    scaler: WallpaperScaler,
    hardware_decoding: bool,
    windowed: bool,
    colour_space: TargetColorspaceHintMode,
) -> Vec<String> {
    let mut args = strings([
        "--player",
        "native",
        "--path",
        path,
        "--volume",
        "0",
        "--stretch",
        &scaler.0.to_string(),
        "--hardware-decoding",
        if hardware_decoding { "true" } else { "false" },
        "--colour-space",
        &colour_space.0.to_string(),
    ]);
    if windowed {
        args.push("--windowed".into());
    }
    if let Some(property) = property_path {
        args.push("--property".into());
        args.push(property.to_string_lossy().into_owned());
    }
    args
}

/// Input to [`libvlc_player_args`].
#[derive(Debug, Clone, Copy)]
pub struct LibVlcLaunch<'a> {
    /// Media file.
    pub path: &'a str,
    /// Copy of `LivelyProperties.json`, if the wallpaper has one.
    pub property_path: Option<&'a Path>,
    /// The hardware decoding setting.
    pub hardware_decoding: bool,
    /// The application theme.
    pub theme: AppTheme,
    /// Display width in pixels.
    pub width: i32,
    /// Display height in pixels.
    pub height: i32,
    /// Directory holding `libvlc.dll`; `None` searches the working directory.
    pub libvlc_dir: Option<&'a Path>,
}

fn theme_name(theme: AppTheme) -> String {
    match theme {
        AppTheme::Auto => "Auto".into(),
        AppTheme::Light => "Light".into(),
        AppTheme::Dark => "Dark".into(),
        other => other.0.to_string(),
    }
}

/// Arguments for the libVLC player (`VideoLibVlcPlayer.cs`). Unlike upstream,
/// turning hardware decoding off is passed on.
pub fn libvlc_player_args(launch: &LibVlcLaunch<'_>) -> Vec<String> {
    let property = launch
        .property_path
        .map(|p| p.to_string_lossy().into_owned())
        .unwrap_or_default();
    let mut args = strings([
        "--player",
        "vlc",
        "--wallpaper-path",
        launch.path,
        "--wallpaper-property",
        &property,
        "--wallpaper-hardware-decoding",
        if launch.hardware_decoding {
            "true"
        } else {
            "false"
        },
        "--wallpaper-color-scheme",
        &theme_name(launch.theme),
        "--wallpaper-geometry",
        &format!("{}x{}", launch.width, launch.height),
        "--wallpaper-volume",
        "0",
    ]);
    if let Some(directory) = launch.libvlc_dir {
        args.push("--libvlc-dir".into());
        args.push(directory.to_string_lossy().into_owned());
    }
    args
}

/// Arguments for external `vlc.exe` (`VideoVlcPlayer.cs`).
pub fn vlc_exe_args(
    path: &str,
    scaler: WallpaperScaler,
    width: i32,
    height: i32,
    hardware_decoding: bool,
) -> Vec<String> {
    let scale = match scaler {
        WallpaperScaler::none => "--no-autoscale".to_owned(),
        WallpaperScaler::fill => format!("--aspect-ratio={width}:{height}"),
        WallpaperScaler::uniformFill => format!("--crop={width}:{height}"),
        _ => "--autoscale".to_owned(),
    };
    strings([
        "--loop",
        "--no-osd",
        &scale,
        "--qt-minimal-view",
        "--no-qt-system-tray",
        "--no-qt-video-autoresize",
        "--no-disable-screensaver",
        "--video-x=-9999",
        "--video-y=0",
        if hardware_decoding {
            "--avcodec-hw=any"
        } else {
            "--avcodec-hw=none"
        },
        path,
    ])
}
