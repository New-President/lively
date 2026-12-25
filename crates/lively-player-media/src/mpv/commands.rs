//! mpv JSON IPC commands and the translation of Lively properties into them.

use lively_models::{ControlModel, IpcMessage, LivelyProperties, WallpaperScaler};
use serde_json::{Value, json};
use std::path::Path;

/// The arguments of one mpv command, for example
/// `["set_property", "pause", true]`.
pub type Command = Vec<Value>;

/// How to read a seek position.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlaybackPosType {
    /// Percent of the duration.
    AbsolutePercent,
    /// Percent of the duration, from the current position.
    RelativePercent,
}

/// One protocol line, newline included.
pub fn line(command: &[Value], request_id: Option<u64>) -> String {
    let mut message = json!({ "command": command });
    if let Some(id) = request_id {
        message["request_id"] = id.into();
    }
    format!("{message}\n")
}

/// `set_property`.
pub fn set_property(name: &str, value: impl Into<Value>) -> Command {
    vec!["set_property".into(), name.into(), value.into()]
}

/// Pause or resume.
pub fn pause(paused: bool) -> Command {
    set_property("pause", paused)
}

/// Volume, 0 to 100.
pub fn volume(volume: i32) -> Command {
    set_property("volume", volume)
}

/// Mute by deselecting the audio track, as the `mute` option itself may be used
/// by `LivelyProperties`.
pub fn mute(mute: bool) -> Command {
    set_property("aid", if mute { "no" } else { "1" })
}

/// Seek by percentage.
pub fn seek(position: f32, kind: PlaybackPosType) -> Command {
    let mode = match kind {
        PlaybackPosType::AbsolutePercent => "absolute-percent",
        PlaybackPosType::RelativePercent => "relative-percent",
    };
    // Json.NET writes a float as its shortest round-trip text (`12.3`); widening
    // it to a double first would put `12.300000190734863` on the wire.
    let number = position
        .to_string()
        .parse::<f64>()
        .unwrap_or(f64::from(position));
    vec!["seek".into(), json!(number), mode.into()]
}

/// Go to a time in seconds, not to the key frame near it.
pub fn seek_time(seconds: f64) -> Command {
    vec!["seek".into(), json!(seconds), "absolute+exact".into()]
}

/// `screenshot-to-file`; mpv replies once the file is written.
pub fn screenshot_to_file(path: &Path) -> Command {
    vec![
        "screenshot-to-file".into(),
        path.to_string_lossy().into_owned().into(),
    ]
}

/// The options that make up a scaler. Every mode except `uniformFill` clears
/// `panscan`; upstream only clears it for `uniform`.
pub fn scaler(scaler: WallpaperScaler) -> Vec<Command> {
    let options: &[(&str, &str)] = match scaler {
        WallpaperScaler::none => &[
            ("panscan", "0.0"),
            ("keepaspect", "yes"),
            ("video-unscaled", "yes"),
        ],
        WallpaperScaler::fill => &[
            ("panscan", "0.0"),
            ("video-unscaled", "no"),
            ("keepaspect", "no"),
        ],
        WallpaperScaler::uniform => &[
            ("panscan", "0.0"),
            ("video-unscaled", "no"),
            ("keepaspect", "yes"),
        ],
        WallpaperScaler::uniformFill => &[
            ("video-unscaled", "no"),
            ("keepaspect", "yes"),
            ("panscan", "1.0"),
        ],
        _ => &[],
    };
    options
        .iter()
        .map(|(name, value)| set_property(name, *value))
        .collect()
}

/// A slider value. mpv is strongly typed, so a whole step sends an integer,
/// rounded as `Convert.ToInt32` does. `None` if it does not fit.
pub fn slider_value(value: f64, step: f64) -> Option<Value> {
    if step % 1.0 != 0.0 {
        return Some(json!(value));
    }
    let rounded = value.round_ties_even();
    (rounded >= f64::from(i32::MIN) && rounded <= f64::from(i32::MAX))
        .then(|| json!(rounded as i32))
}

/// Commands that apply every saved value of a `LivelyProperties.json`, in file
/// order. `root` is the wallpaper's folder.
pub fn properties(
    controls: &LivelyProperties,
    _root: &Path,
) -> lively_common::Result<Vec<Command>> {
    let mut commands = Vec::new();
    for (name, control) in controls {
        match control {
            ControlModel::SliderModel(slider) => match slider_value(slider.value, slider.step) {
                Some(value) => commands.push(set_property(name, value)),
                None => tracing::error!("mpv: slider '{name}' overflows an integer"),
            },
            ControlModel::CheckboxModel(checkbox) => {
                commands.push(set_property(name, checkbox.value));
            }
            ControlModel::ScalerDropdownModel(dropdown) => {
                commands.extend(scaler(WallpaperScaler(dropdown.value)));
            }
            // Upstream does nothing for the remaining control types.
            _ => {}
        }
    }
    Ok(commands)
}

/// What a property message from the UI turns into.
#[derive(Debug, Clone, PartialEq)]
pub enum Translation {
    /// Send these.
    Commands(Vec<Command>),
    /// Apply the saved file again ("restore defaults").
    Restore,
}

/// `VideoMpvPlayer.SendMessage`. Other messages do nothing.
pub fn message(message: &IpcMessage) -> Translation {
    let name = |n: &Option<String>| n.clone().unwrap_or_default();
    Translation::Commands(match message {
        IpcMessage::LivelySlider(m) => match slider_value(m.value, m.step) {
            Some(value) => vec![set_property(&name(&m.name), value)],
            None => {
                tracing::error!("mpv: slider value overflows an integer");
                Vec::new()
            }
        },
        IpcMessage::LivelyCheckbox(m) => vec![set_property(&name(&m.name), m.value)],
        IpcMessage::LivelyDropdownScaler(m) => scaler(WallpaperScaler(m.value)),
        IpcMessage::LivelyButton(m) if m.is_default => return Translation::Restore,
        _ => Vec::new(),
    })
}
