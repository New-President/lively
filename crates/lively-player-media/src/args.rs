//! Command line of the player process: `--player wmf|vlc` followed by the
//! options of upstream's `StartArgs` classes
//! (`Lively.Player.Wmf/StartArgs.cs`, `Lively.Player.Vlc/StartArgs.cs`).

use lively_models::{AppTheme, TargetColorspaceHintMode};
use std::path::PathBuf;

/// Which player to run, with its options.
#[derive(Debug, Clone, PartialEq)]
pub enum Player {
    /// The app's own player.
    Native(NativeArgs),
    /// Media Foundation player.
    Wmf(WmfArgs),
    /// libVLC player.
    Vlc(VlcArgs),
}

/// Options of the Media Foundation player.
#[derive(Debug, Clone, PartialEq)]
pub struct WmfArgs {
    /// `--path`: file or stream address.
    pub path: String,
    /// `--stretch`: a `WallpaperScaler` number. Upstream's default is 0 (none).
    pub stretch: i32,
    /// `--volume`: 0 to 100.
    pub volume: i32,
    /// `--property`: accepted for compatibility; upstream never reads it.
    pub property: Option<PathBuf>,
    /// `--verbose-log`.
    pub verbose_log: bool,
}

/// Options of the app's own player.
#[derive(Debug, Clone, PartialEq)]
pub struct NativeArgs {
    /// `--path`: file or stream address.
    pub path: String,
    /// `--stretch`: a `WallpaperScaler` number.
    pub stretch: i32,
    /// `--volume`: 0 to 100.
    pub volume: i32,
    /// `--hardware-decoding [true|false]`, on when absent.
    pub hardware_decoding: bool,
    /// `--colour-space`: a `TargetColorspaceHintMode` number, for a screen in HDR mode.
    pub colour_space: TargetColorspaceHintMode,
    /// `--subtitles-by-mpv`: refuse a video with subtitles, which this player does not show.
    pub subtitles_by_mpv: bool,
    /// Whether to use a bordered preview window.
    pub windowed: bool,
    /// `--outputs`: how many duplicate windows share one decoder (default 1).
    pub outputs: usize,
    /// `--property`: the wallpaper's `LivelyProperties.json` copy.
    pub property: Option<PathBuf>,
    /// `--verbose-log`: also report how playback went when the player closes.
    pub verbose_log: bool,
}

/// Options of the libVLC player.
#[derive(Debug, Clone, PartialEq)]
pub struct VlcArgs {
    /// `--wallpaper-path`.
    pub path: String,
    /// `--wallpaper-volume`: 0 to 100.
    pub volume: i32,
    /// `--wallpaper-hardware-decoding [true|false]`, on when absent.
    pub hardware_decoding: bool,
    /// `--wallpaper-property`: the wallpaper's `LivelyProperties.json` copy.
    pub property: Option<PathBuf>,
    /// `--wallpaper-geometry WxH`: initial window size.
    pub geometry: Option<(i32, i32)>,
    /// `--wallpaper-color-scheme`: background colour before the first frame.
    pub theme: AppTheme,
    /// `--wallpaper-verbose-log`.
    pub verbose_log: bool,
    /// `--libvlc-dir`: directory holding `libvlc.dll` (new in the rewrite).
    pub libvlc_dir: Option<PathBuf>,
}

/// A command line that cannot be used.
#[derive(Debug, Clone, PartialEq, thiserror::Error)]
pub enum ArgError {
    /// `--player` is missing or names no player.
    #[error("--player must be 'native', 'wmf' or 'vlc'")]
    Player,
    /// An option that the player does not have.
    #[error("unknown option '{0}'")]
    Unknown(String),
    /// An option without its value.
    #[error("option '{0}' needs a value")]
    MissingValue(String),
    /// A value of the wrong form.
    #[error("bad value '{value}' for '{option}'")]
    BadValue {
        /// The option.
        option: String,
        /// What was given.
        value: String,
    },
    /// A required option that is absent.
    #[error("required option '{0}' is missing")]
    Required(&'static str),
}

struct Options {
    items: std::iter::Peekable<std::vec::IntoIter<String>>,
}

impl Options {
    /// The next option as (name, attached value from `--name=value`).
    fn next_option(&mut self) -> Result<Option<(String, Option<String>)>, ArgError> {
        let Some(item) = self.items.next() else {
            return Ok(None);
        };
        let Some(name) = item.strip_prefix("--") else {
            return Err(ArgError::Unknown(item));
        };
        Ok(Some(match name.split_once('=') {
            Some((name, value)) => (name.to_owned(), Some(value.to_owned())),
            None => (name.to_owned(), None),
        }))
    }

    fn value(&mut self, name: &str, attached: Option<String>) -> Result<String, ArgError> {
        attached
            .or_else(|| self.items.next())
            .ok_or_else(|| ArgError::MissingValue(format!("--{name}")))
    }

    /// A boolean option: bare, or followed by `true` or `false`.
    fn flag(&mut self, name: &str, attached: Option<String>) -> Result<bool, ArgError> {
        let value = attached.or_else(|| {
            self.items
                .next_if(|v| v.eq_ignore_ascii_case("true") || v.eq_ignore_ascii_case("false"))
        });
        match value {
            None => Ok(true),
            Some(v) if v.eq_ignore_ascii_case("true") => Ok(true),
            Some(v) if v.eq_ignore_ascii_case("false") => Ok(false),
            Some(value) => Err(ArgError::BadValue {
                option: format!("--{name}"),
                value,
            }),
        }
    }
}

fn number(name: &str, value: String) -> Result<i32, ArgError> {
    value.trim().parse().map_err(|_| ArgError::BadValue {
        option: format!("--{name}"),
        value,
    })
}

fn theme(value: String) -> Result<AppTheme, ArgError> {
    serde_json::from_value(serde_json::Value::String(value.clone())).map_err(|_| {
        ArgError::BadValue {
            option: "--wallpaper-color-scheme".into(),
            value,
        }
    })
}

/// `WxH`; upstream ignores a size it cannot read.
fn geometry(value: &str) -> Option<(i32, i32)> {
    let mut parts = value.split('x');
    let width = parts.next()?.trim().parse().ok()?;
    let height = parts.next()?.trim().parse().ok()?;
    (width > 0 && height > 0).then_some((width, height))
}

fn non_empty(value: String) -> Option<PathBuf> {
    (!value.is_empty()).then(|| value.into())
}

/// Parse the arguments after the program name.
pub fn parse<I: IntoIterator<Item = String>>(arguments: I) -> Result<Player, ArgError> {
    let mut rest: Vec<String> = arguments.into_iter().collect();
    let at = rest
        .iter()
        .position(|a| a == "--player" || a.starts_with("--player="))
        .ok_or(ArgError::Player)?;
    let player = match rest.remove(at).split_once('=') {
        Some((_, value)) => value.to_owned(),
        None if at < rest.len() => rest.remove(at),
        None => return Err(ArgError::Player),
    };
    let options = Options {
        items: rest.into_iter().peekable(),
    };
    match player.as_str() {
        "native" => parse_native(options).map(Player::Native),
        "wmf" => parse_wmf(options).map(Player::Wmf),
        "vlc" => parse_vlc(options).map(Player::Vlc),
        _ => Err(ArgError::Player),
    }
}

fn parse_native(mut options: Options) -> Result<NativeArgs, ArgError> {
    let mut path = None;
    let mut result = NativeArgs {
        path: String::new(),
        stretch: 0,
        volume: 100,
        hardware_decoding: true,
        colour_space: TargetColorspaceHintMode::target,
        subtitles_by_mpv: false,
        windowed: false,
        outputs: 1,
        property: None,
        verbose_log: false,
    };
    while let Some((name, attached)) = options.next_option()? {
        match name.as_str() {
            "path" => path = Some(options.value(&name, attached)?),
            "stretch" => result.stretch = number(&name, options.value(&name, attached)?)?,
            "volume" => result.volume = number(&name, options.value(&name, attached)?)?,
            "hardware-decoding" => result.hardware_decoding = options.flag(&name, attached)?,
            "windowed" => result.windowed = options.flag(&name, attached)?,
            "outputs" => {
                let raw = options.value(&name, attached)?;
                let count = number(&name, raw.clone())?;
                if count < 1 {
                    return Err(ArgError::BadValue {
                        option: format!("--{name}"),
                        value: raw,
                    });
                }
                result.outputs = count as usize;
            }
            "colour-space" => {
                let mode = number(&name, options.value(&name, attached)?)?;
                result.colour_space = TargetColorspaceHintMode(mode);
            }
            "subtitles-by-mpv" => result.subtitles_by_mpv = options.flag(&name, attached)?,
            "property" => result.property = non_empty(options.value(&name, attached)?),
            "verbose-log" => result.verbose_log = options.flag(&name, attached)?,
            _ => return Err(ArgError::Unknown(format!("--{name}"))),
        }
    }
    result.path = path
        .filter(|p| !p.is_empty())
        .ok_or(ArgError::Required("--path"))?;
    Ok(result)
}

fn parse_wmf(mut options: Options) -> Result<WmfArgs, ArgError> {
    let mut path = None;
    let mut result = WmfArgs {
        path: String::new(),
        stretch: 0,
        volume: 100,
        property: None,
        verbose_log: false,
    };
    while let Some((name, attached)) = options.next_option()? {
        match name.as_str() {
            "path" => path = Some(options.value(&name, attached)?),
            "stretch" => result.stretch = number(&name, options.value(&name, attached)?)?,
            "volume" => result.volume = number(&name, options.value(&name, attached)?)?,
            "property" => result.property = non_empty(options.value(&name, attached)?),
            "verbose-log" => result.verbose_log = options.flag(&name, attached)?,
            _ => return Err(ArgError::Unknown(format!("--{name}"))),
        }
    }
    result.path = path
        .filter(|p| !p.is_empty())
        .ok_or(ArgError::Required("--path"))?;
    Ok(result)
}

fn parse_vlc(mut options: Options) -> Result<VlcArgs, ArgError> {
    let mut path = None;
    let mut result = VlcArgs {
        path: String::new(),
        volume: 100,
        hardware_decoding: true,
        property: None,
        geometry: None,
        theme: AppTheme::Auto,
        verbose_log: false,
        libvlc_dir: None,
    };
    while let Some((name, attached)) = options.next_option()? {
        match name.as_str() {
            "wallpaper-path" => path = Some(options.value(&name, attached)?),
            "wallpaper-volume" => {
                result.volume = number(&name, options.value(&name, attached)?)?;
            }
            "wallpaper-hardware-decoding" => {
                result.hardware_decoding = options.flag(&name, attached)?;
            }
            "wallpaper-property" => {
                result.property = non_empty(options.value(&name, attached)?);
            }
            "wallpaper-geometry" => {
                result.geometry = geometry(&options.value(&name, attached)?);
            }
            "wallpaper-color-scheme" => result.theme = theme(options.value(&name, attached)?)?,
            "wallpaper-verbose-log" => result.verbose_log = options.flag(&name, attached)?,
            "libvlc-dir" => result.libvlc_dir = non_empty(options.value(&name, attached)?),
            _ => return Err(ArgError::Unknown(format!("--{name}"))),
        }
    }
    result.path = path
        .filter(|p| !p.is_empty())
        .ok_or(ArgError::Required("--wallpaper-path"))?;
    Ok(result)
}
