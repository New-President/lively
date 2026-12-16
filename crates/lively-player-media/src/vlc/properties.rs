//! `SetLivelyProperty` and `SetScale` of `Lively.Player.Vlc/Form1.cs`, as data.

use lively_models::WallpaperScaler;
use serde_json::Value;

/// What one property change asks of libVLC.
#[derive(Debug, Clone, PartialEq)]
pub enum Action {
    /// Adjust filter saturation, 0 to 3.
    Saturation(f32),
    /// Adjust filter brightness, 0 to 2.
    Brightness(f32),
    /// Adjust filter contrast, 0 to 2.
    Contrast(f32),
    /// Adjust filter hue, -180 to 180.
    Hue(f32),
    /// Playback rate.
    Speed(f32),
    /// Picture placement.
    Scaler(WallpaperScaler),
    /// Audio mute.
    Mute(bool),
    /// A property libVLC has no use for.
    Unknown(String),
}

/// Piecewise linear map that sends `source_pivot` to `target_pivot`.
fn map_with_pivot(value: f32, source: (f32, f32, f32), target: (f32, f32, f32)) -> f32 {
    let (source_min, source_pivot, source_max) = source;
    let (target_min, target_pivot, target_max) = target;
    let value = value.clamp(source_min, source_max);
    if value >= source_pivot {
        target_pivot
            + (value - source_pivot) / (source_max - source_pivot) * (target_max - target_pivot)
    } else {
        target_pivot
            + (value - source_pivot) / (source_min - source_pivot) * (target_min - target_pivot)
    }
}

/// `Convert.ToSingle`.
fn single(value: &Value) -> Option<f32> {
    match value {
        Value::Null => Some(0.0),
        Value::Bool(b) => Some(f32::from(u8::from(*b))),
        Value::Number(n) => n.as_f64().map(|n| n as f32),
        Value::String(s) => s.trim().parse().ok(),
        _ => None,
    }
}

/// Translate a property name and value.
pub fn action(key: &str, value: &Value) -> Result<Action, String> {
    let bad = || format!("bad value {value} for livelyproperty: {key}");
    let level = || single(value).ok_or_else(bad);
    let slider = (-100.0, 0.0, 100.0);
    Ok(match key.to_lowercase().as_str() {
        "saturation" => Action::Saturation(map_with_pivot(level()?, slider, (0.0, 1.0, 3.0))),
        "brightness" => Action::Brightness(map_with_pivot(level()?, slider, (0.0, 1.0, 2.0))),
        "contrast" => Action::Contrast(map_with_pivot(level()?, slider, (0.0, 1.0, 2.0))),
        "hue" => Action::Hue(map_with_pivot(level()?, slider, (-180.0, 0.0, 180.0))),
        "speed" => Action::Speed(level()?),
        "scaler" => Action::Scaler(WallpaperScaler(
            value
                .as_i64()
                .and_then(|n| i32::try_from(n).ok())
                .ok_or_else(bad)?,
        )),
        "mute" => Action::Mute(value.as_bool().ok_or_else(bad)?),
        _ => Action::Unknown(key.to_owned()),
    })
}

/// The three libVLC settings that make up a scaler.
#[derive(Debug, Clone, PartialEq)]
pub struct Scale {
    /// `libvlc_video_set_scale`; 0 fits the window.
    pub factor: f32,
    /// `libvlc_video_set_aspect_ratio`.
    pub aspect_ratio: Option<String>,
    /// `libvlc_video_set_crop_geometry`.
    pub crop: Option<String>,
}

/// Settings for a scaler in a window of the given size. `None` for a value
/// upstream ignores.
pub fn scale(scaler: WallpaperScaler, window: (i32, i32)) -> Option<Scale> {
    let ratio = (window.0 > 0 && window.1 > 0).then(|| format!("{}:{}", window.0, window.1));
    let (factor, aspect_ratio, crop) = match scaler {
        WallpaperScaler::none => (1.0, None, None),
        WallpaperScaler::fill => (0.0, ratio, None),
        WallpaperScaler::uniformFill => (0.0, None, ratio),
        WallpaperScaler::uniform | WallpaperScaler::auto => (0.0, None, None),
        _ => return None,
    };
    Some(Scale {
        factor,
        aspect_ratio,
        crop,
    })
}
