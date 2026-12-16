//! The parsed option sets, and what `Commandline/CommandHandler.cs` does with
//! each value. The core applies these; nothing here has side effects.
//!
//! Rules that apply to every command (`CommandHandler.ParseArgs`):
//! * Everything is ignored while the core runs in exclusive screensaver mode.
//! * A command line that does not parse is logged and otherwise ignored.
//! * Changes are temporary: only `--layout` saves the settings.
//! * `--monitor N` is `DisplayMonitor.Index`, which counts from 1. An index that
//!   names no display is, except where noted, "do nothing".

use crate::grammar::is_number_space;

/// A command line that parsed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Command {
    App(AppOptions),
    SetWallpaper(SetWallpaperOptions),
    CustomiseWallpaper(CustomiseWallpaperOptions),
    CloseWallpaper(CloseWallpaperOptions),
    ScreenSaver(ScreenSaverOptions),
    SeekWallpaper(SeekWallpaperOptions),
    Screenshot(ScreenshotOptions),
}

/// `app`, the default verb. Several options may be given at once; upstream
/// applies them in the order of the fields below.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AppOptions {
    /// Open (`true`) or close (`false`) the UI window.
    pub show_app: Option<bool>,
    /// Show or hide the desktop icons.
    pub show_icons: Option<bool>,
    /// Raw text; see [`AppOptions::volume_change`].
    pub volume: Option<String>,
    /// `true`: the "automatic" playback policy. `false`: "always paused".
    pub play: Option<bool>,
    /// Add or remove the start-with-Windows entry.
    pub startup: Option<bool>,
    /// Quit. See [`AppOptions::quit_requested`].
    pub shutdown: Option<bool>,
    /// Accepted and ignored: upstream has only a `//TODO`.
    pub restart: Option<bool>,
    /// Raw text; see [`AppOptions::arrangement`].
    pub layout: Option<String>,
}

/// How `--volume` changes `AudioVolumeGlobal`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VolumeChange {
    /// `--volume 50`: 0 to 100.
    Set(i32),
    /// `--volume +10` / `-10`: -100 to 100, added to the current volume.
    Add(i32),
}

impl VolumeChange {
    /// The new volume, within 0..=100.
    pub fn apply(self, current: i32) -> i32 {
        match self {
            Self::Set(value) => value,
            Self::Add(step) => current.saturating_add(step).clamp(0, 100),
        }
    }
}

/// `--layout`, the wallpaper arrangement.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Arrangement {
    Per,
    Span,
    Duplicate,
}

impl AppOptions {
    /// `None` if `--volume` is absent or not a number. A leading `+` or `-`
    /// means a change, anything else a new value; fractions are cut off.
    pub fn volume_change(&self) -> Option<VolumeChange> {
        let text = self.volume.as_deref()?;
        // `(int)float` saturates and turns NaN into 0 (.NET 9), as `as` does.
        let value = parse_dotnet_float(text)? as i32;
        Some(if text.starts_with(['+', '-']) {
            VolumeChange::Add(value.clamp(-100, 100))
        } else {
            VolumeChange::Set(value.clamp(0, 100))
        })
    }

    /// `--shutdown true`. Upstream quits for any value, `false` included; this
    /// is treated as a bug.
    pub fn quit_requested(&self) -> bool {
        self.shutdown == Some(true)
    }

    /// Upstream closes all wallpapers, sets the arrangement and saves the
    /// settings. Any non-empty word other than `span` or `duplicate` (case
    /// matters) means `per`.
    pub fn arrangement(&self) -> Option<Arrangement> {
        match self.layout.as_deref()? {
            "" => None,
            "span" => Some(Arrangement::Span),
            "duplicate" => Some(Arrangement::Duplicate),
            _ => Some(Arrangement::Per),
        }
    }
}

/// `setwp`: apply a wallpaper.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SetWallpaperOptions {
    pub file: String,
    pub monitor: Option<i32>,
}

/// What `--file` names.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WallpaperTarget<'a> {
    /// `reload` (any case): restart the wallpaper on `--monitor`, or all of
    /// them if it is absent or names no display.
    Reload,
    /// `random` (any case): pick from the `wallpapers` and `SaveData/wptmp`
    /// library folders, avoiding the current one. In `per` layout without a
    /// usable `--monitor`, each display gets its own. In `span` or `duplicate`
    /// layout `--monitor` is ignored.
    Random,
    /// A folder or a file, relative to the core's working directory. A folder is
    /// applied only if it lies inside the wallpaper directory. A file is looked
    /// up in the library (ignoring case) and imported if new. Without
    /// `--monitor` the primary display is used.
    Path(&'a str),
}

impl SetWallpaperOptions {
    pub fn target(&self) -> WallpaperTarget<'_> {
        if self.file.eq_ignore_ascii_case("reload") {
            WallpaperTarget::Reload
        } else if self.file.eq_ignore_ascii_case("random") {
            WallpaperTarget::Random
        } else {
            WallpaperTarget::Path(&self.file)
        }
    }
}

/// `closewp`: close wallpapers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CloseWallpaperOptions {
    /// -1 closes all. So does any value in `span` or `duplicate` layout.
    pub monitor: i32,
}

/// `seekwp`: move the playback position of the wallpaper on `--monitor`
/// (default: the primary display). In `span` or `duplicate` layout every
/// instance of that wallpaper seeks.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SeekWallpaperOptions {
    /// Raw text; see [`SeekWallpaperOptions::seek`].
    pub value: String,
    pub monitor: Option<i32>,
}

/// A position in percent.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Seek {
    /// 0 to 100.
    Absolute(f32),
    /// -100 to 100, from the current position.
    Relative(f32),
}

impl SeekWallpaperOptions {
    /// `None` if `--value` is not a number.
    pub fn seek(&self) -> Option<Seek> {
        let value = parse_dotnet_float(&self.value)?;
        let relative = self.value.starts_with(['+', '-']);
        let (min, max) = if relative {
            (-100.0, 100.0)
        } else {
            (0.0, 100.0)
        };
        // `CompareTo` orders NaN below everything, so it clamps to the minimum.
        let value = if value.is_nan() {
            min
        } else {
            value.clamp(min, max)
        };
        Some(if relative {
            Seek::Relative(value)
        } else {
            Seek::Absolute(value)
        })
    }
}

/// `setprop`: change one property of the wallpaper running on `--monitor`
/// (default: the primary display). Nothing happens if none runs there.
///
/// The control's `type` in the per-display copy of `LivelyProperties.json`
/// decides what the value means:
///
/// | type | value |
/// |---|---|
/// | `button` | ignored; the button is pressed |
/// | `checkbox` | checked only for exactly `true` |
/// | `slider` | a number, or `++x` / `--x` (see [`relative_step`]), clamped to `min`..`max` |
/// | `dropdown` | an index, or `++x` / `--x`, clamped to the items |
/// | `folderDropdown` | a file name inside the control's `folder` |
/// | `textbox`, `color` | the text |
///
/// The type is compared ignoring case, the property name exactly. The name
/// `lively_default_settings_reload` (any case) restores the wallpaper's original
/// property file even if the file has no such control. The new value is written
/// to the property copy and sent to the player (to every instance of the
/// wallpaper in `span` or `duplicate` layout).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CustomiseWallpaperOptions {
    /// Raw `name=value` text; see [`CustomiseWallpaperOptions::assignment`].
    pub property: String,
    pub monitor: Option<i32>,
}

impl CustomiseWallpaperOptions {
    /// Name and value; `None` without a `=`, which upstream logs and ignores.
    /// Upstream drops everything after a second `=`; that is treated as a bug,
    /// so the value keeps it.
    pub fn assignment(&self) -> Option<(&str, &str)> {
        self.property.split_once('=')
    }
}

/// The step of a `++x` or `--x` slider or dropdown value (`+x` or `-x`).
/// `None` if the value is not relative or not a number. Dropdown indexes take
/// only whole steps.
pub fn relative_step(value: &str) -> Option<f64> {
    if value.starts_with("++") || value.starts_with("--") {
        value[1..].trim_matches(is_number_space).parse().ok()
    } else {
        None
    }
}

/// `screensaver`. Upstream handles `show`/`showExclusive`, then `configure`,
/// then `preview`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ScreenSaverOptions {
    /// Window handle of the preview area in the Windows screensaver dialog,
    /// sign-extended to a pointer. The core shows nothing while the screensaver
    /// runs, with more than one display, or if the window class is not
    /// `SSDemoParent`.
    pub preview: Option<i32>,
    /// `true` opens the UI.
    pub configure: Option<bool>,
    pub show: Option<bool>,
    /// At the first launch, `true` starts the core in exclusive screensaver
    /// mode (unless packaged): no wallpapers, and it exits when the
    /// screensaver stops.
    pub show_exclusive: Option<bool>,
    /// Overrides the `ScreensaverFadeIn` setting for this start.
    pub fade_in: Option<bool>,
}

impl ScreenSaverOptions {
    /// `Some(true)` starts the screensaver, `Some(false)` stops it.
    pub fn show_request(&self) -> Option<bool> {
        (self.show.is_some() || self.show_exclusive.is_some())
            .then(|| self.show == Some(true) || self.show_exclusive == Some(true))
    }
}

/// `screenshot`: save the image of the wallpaper on `--monitor` (default: the
/// primary display) as JPEG.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScreenshotOptions {
    pub file: String,
    pub monitor: Option<i32>,
}

impl ScreenshotOptions {
    /// `.jpg` is appended unless the path already ends in exactly that.
    pub fn output_path(&self) -> String {
        if self.file.ends_with(".jpg") {
            self.file.clone()
        } else {
            format!("{}.jpg", self.file)
        }
    }
}

/// `float.TryParse` in the invariant culture: white space, a sign, digits with
/// group separators, a decimal point, an exponent, or `Infinity` / `NaN`.
/// Upstream uses the current culture; the Rust core does not follow it.
pub fn parse_dotnet_float(text: &str) -> Option<f32> {
    let text = text.trim_matches(is_number_space);
    let unsigned = text.strip_prefix(['+', '-']).unwrap_or(text);
    if unsigned.eq_ignore_ascii_case("infinity") || unsigned.eq_ignore_ascii_case("nan") {
        return text.parse().ok();
    }
    let (mantissa, exponent) = match unsigned.find(['e', 'E']) {
        Some(index) => (&unsigned[..index], Some(&unsigned[index + 1..])),
        None => (unsigned, None),
    };
    let (integer, fraction) = mantissa.split_once('.').unwrap_or((mantissa, ""));
    let digits = |part: &str| part.bytes().all(|b| b.is_ascii_digit());
    // Group separators are accepted anywhere after the first integer digit.
    let integer_ok =
        !integer.starts_with(',') && integer.bytes().all(|b| b.is_ascii_digit() || b == b',');
    let exponent_ok = exponent.is_none_or(|part| {
        let part = part.strip_prefix(['+', '-']).unwrap_or(part);
        !part.is_empty() && digits(part)
    });
    if !integer_ok || !digits(fraction) || !exponent_ok || integer.len() + fraction.len() == 0 {
        return None;
    }
    text.replace(',', "").parse().ok()
}
