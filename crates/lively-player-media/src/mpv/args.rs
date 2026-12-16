//! The mpv command line of `VideoMpvPlayer.cs`.

use super::MpvError;
use lively_common::CommonPaths;
use lively_models::{StreamQualitySuggestion, TargetColorspaceHintMode, WallpaperType};
use std::path::{Path, PathBuf};
use std::time::Duration;

/// How to start mpv for one wallpaper.
#[derive(Debug, Clone)]
pub struct MpvOptions {
    /// Full path of `mpv.exe`.
    pub executable: PathBuf,
    /// Media file or stream address.
    pub media: String,
    /// The wallpaper's type; decides GIF filtering, seeking and screenshots.
    pub wallpaper_type: WallpaperType,
    /// The hardware decoding setting.
    pub hardware_decoding: bool,
    /// Preview window: keeps the border.
    pub windowed: bool,
    /// The video colour space setting.
    pub color_space: TargetColorspaceHintMode,
    /// mpv's `portable_config` directory (see [`resolve_config_dir`]); `None`
    /// starts with `--no-config`.
    pub config_dir: Option<PathBuf>,
    /// yt-dlp format limit for stream wallpapers. Upstream now leaves this to
    /// `mpv.conf`, so the default `None` adds nothing.
    pub stream_quality: Option<StreamQualitySuggestion>,
    /// The wallpaper's copy of `LivelyProperties.json`, applied after start.
    pub property_file: Option<PathBuf>,
    /// How long to wait for the window (upstream: 20 seconds).
    pub window_timeout: Duration,
    /// Further options, placed before the media so they override.
    pub extra_args: Vec<String>,
}

impl MpvOptions {
    /// Upstream's defaults: hardware decoding, borderless, `target` colour
    /// space, no config, 20 seconds.
    pub fn new(
        executable: impl Into<PathBuf>,
        media: impl Into<String>,
        wallpaper_type: WallpaperType,
    ) -> Self {
        Self {
            executable: executable.into(),
            media: media.into(),
            wallpaper_type,
            hardware_decoding: true,
            windowed: false,
            color_space: TargetColorspaceHintMode::target,
            config_dir: None,
            stream_quality: None,
            property_file: None,
            window_timeout: Duration::from_secs(20),
            extra_args: Vec::new(),
        }
    }
}

/// The `portable_config` directories in upstream's order of priority: beside the
/// bundled mpv, then in the application data `Mpv` folder.
pub fn config_dir_candidates(install_dir: &Path, paths: &CommonPaths) -> [PathBuf; 2] {
    [
        install_dir
            .join("plugins")
            .join("mpv")
            .join("portable_config"),
        paths.temp_video_dir.join("portable_config"),
    ]
}

/// The first candidate that is a directory.
pub fn resolve_config_dir(candidates: &[PathBuf]) -> Option<PathBuf> {
    candidates.iter().find(|d| d.is_dir()).cloned()
}

/// `--ytdl-format` for a quality setting.
pub fn stream_quality_arg(quality: StreamQualitySuggestion) -> Option<&'static str> {
    Some(match quality {
        StreamQualitySuggestion::Lowest => "--ytdl-format=bestvideo[height<=144]+bestaudio/best",
        StreamQualitySuggestion::Low => "--ytdl-format=bestvideo[height<=240]+bestaudio/best",
        StreamQualitySuggestion::LowMedium => "--ytdl-format=bestvideo[height<=360]+bestaudio/best",
        StreamQualitySuggestion::Medium => "--ytdl-format=bestvideo[height<=480]+bestaudio/best",
        StreamQualitySuggestion::MediumHigh => {
            "--ytdl-format=bestvideo[height<=720]+bestaudio/best"
        }
        StreamQualitySuggestion::High => "--ytdl-format=bestvideo[height<=1080]+bestaudio/best",
        StreamQualitySuggestion::Highest => "--ytdl-format=bestvideo+bestaudio/best",
        _ => return None,
    })
}

fn color_space_name(mode: TargetColorspaceHintMode) -> Result<&'static str, MpvError> {
    match mode {
        TargetColorspaceHintMode::target => Ok("target"),
        TargetColorspaceHintMode::source => Ok("source"),
        TargetColorspaceHintMode::sourceDynamic => Ok("source-dynamic"),
        other => Err(MpvError::InvalidOption(format!(
            "unsupported color space target: {}",
            other.0
        ))),
    }
}

/// The argument list, without the executable. `pipe_name` is the bare name of
/// the IPC pipe.
pub fn build_args(options: &MpvOptions, pipe_name: &str) -> Result<Vec<String>, MpvError> {
    let color_space = color_space_name(options.color_space)?;
    let mut args: Vec<String> = [
        // Starts muted; the core raises the volume.
        "--volume=0",
        "--msg-level=all=info",
        "--loop-file",
        "--keep-open",
        "--media-controls=no",
        "--geometry=-9999:0",
        "--force-window=yes",
        "--no-window-dragging",
        "--cursor-autohide=no",
        "--window-minimized=yes",
        "--stop-screensaver=no",
        "--input-default-bindings=no",
        if options.windowed {
            "--border=yes"
        } else {
            "--no-border"
        },
        "--input-cursor=no",
        "--no-osc",
    ]
    .map(str::to_owned)
    .into();
    args.push(format!("--input-ipc-server={pipe_name}"));
    if options.wallpaper_type == WallpaperType::gif {
        args.push("--scale=nearest".into());
    }
    args.push(
        if options.hardware_decoding {
            "--hwdec=auto-safe"
        } else {
            "--hwdec=no"
        }
        .into(),
    );
    args.push(format!("--target-colorspace-hint-mode={color_space}"));
    args.push(match &options.config_dir {
        Some(directory) => format!("--config-dir={}", directory.display()),
        None => "--no-config".into(),
    });
    if options.wallpaper_type == WallpaperType::videostream
        && let Some(format) = options.stream_quality.and_then(stream_quality_arg)
    {
        args.push(format.into());
    }
    args.extend(options.extra_args.iter().cloned());
    args.push(options.media.clone());
    Ok(args)
}
