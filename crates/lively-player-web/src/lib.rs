//! Win32 WebView2 player; see README.md for the line protocol.
use clap::Parser;
use lively_models::IpcMessage;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

#[derive(Parser, Debug, Clone, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct StartArgs {
    #[arg(long)]
    pub multi: bool,
    /// Browser diagnostics file for this host process, supplied by the launcher.
    #[arg(long)]
    #[serde(skip)]
    pub browser_log: Option<std::path::PathBuf>,
    #[arg(long)]
    pub wallpaper_url: Option<String>,
    #[arg(long, default_value="local", value_parser=["local","online"])]
    pub wallpaper_type: String,
    #[arg(long)]
    pub wallpaper_property: Option<String>,
    #[arg(long)]
    pub wallpaper_display: Option<String>,
    #[arg(long, default_value = "1920x1080")]
    pub wallpaper_geometry: String,
    #[arg(long)]
    pub wallpaper_scale: Option<f64>,
    #[arg(long, num_args=0..=1, default_missing_value="true")]
    pub wallpaper_audio: bool,
    #[arg(long)]
    pub wallpaper_audio_id: Option<String>,
    #[arg(long)]
    pub wallpaper_debug: Option<String>,
    #[arg(long)]
    pub wallpaper_user_data: Option<String>,
    #[arg(long, default_value_t = 100)]
    pub wallpaper_volume: i32,
    #[arg(long, num_args=0..=1, default_missing_value="true")]
    pub wallpaper_system_information: bool,
    #[arg(long, num_args=0..=1, default_missing_value="true")]
    pub wallpaper_system_nowplaying: bool,
    #[arg(long, num_args=0..=1, default_missing_value="true")]
    pub wallpaper_pause_event: bool,
    #[arg(long, num_args=0..=1, default_missing_value="true")]
    pub wallpaper_pause_media: bool,
    #[arg(long, num_args=0..=1, default_missing_value="true")]
    pub wallpaper_verbose_log: bool,
    #[arg(long, default_value = "Auto")]
    pub wallpaper_color_scheme: String,
    #[arg(long)]
    pub fps: Option<u32>,
    #[arg(long)]
    pub measure_frames: bool,
    #[arg(long, default_value = "")]
    pub browser_flags: String,
    #[arg(long)]
    pub show: bool,
    #[arg(long, default_value_t = 0)]
    pub window_x: i32,
    /// `WebBrowser=cef`: links asking for a new window load in the wallpaper itself,
    /// as under upstream's CefSharp player, instead of opening the default browser.
    #[arg(long, num_args=0..=1, default_missing_value="true")]
    // Left out when off, so that a player built before this option accepts the request.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub wallpaper_popups_in_view: bool,
    /// The user data folder is thrown away when the program ends.
    #[arg(long, num_args=0..=1, default_missing_value="true")]
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub wallpaper_temporary_profile: bool,
}
impl Default for StartArgs {
    fn default() -> Self {
        Self::parse_from(["player"])
    }
}
impl StartArgs {
    pub fn size(&self) -> anyhow::Result<(i32, i32)> {
        let (w, h) = self
            .wallpaper_geometry
            .split_once('x')
            .ok_or_else(|| anyhow::anyhow!("geometry must be WxH"))?;
        let (w, h) = (w.parse::<i32>()?, h.parse::<i32>()?);
        anyhow::ensure!(w > 0 && h > 0, "geometry must be positive");
        Ok((w, h))
    }
    /// Upstream turns debugging on only for a debug port that is a number.
    pub fn debugging(&self) -> bool {
        self.wallpaper_debug
            .as_deref()
            .is_some_and(|port| port.trim().parse::<i32>().is_ok())
    }
    /// The wallpaper's own browser switches and those its kind allows, for [`browser_arguments`].
    pub fn flags(&self) -> String {
        if self.wallpaper_type == "local" && self.wallpaper_temporary_profile {
            format!("{LOCAL_PAGES} {}", self.browser_flags)
        } else {
            self.browser_flags.clone()
        }
    }
    /// Whether pausing also pauses `<video>` and `<audio>`: on request, and always for YouTube.
    pub fn pauses_media(&self) -> bool {
        self.wallpaper_pause_media
            || (self.wallpaper_type == "online"
                && self
                    .wallpaper_url
                    .as_deref()
                    .and_then(lively_common::links::youtube_id)
                    .is_some())
    }
    pub fn validate(&self) -> anyhow::Result<()> {
        self.size()?;
        anyhow::ensure!(
            self.wallpaper_url.as_ref().is_some_and(|s| !s.is_empty()),
            "wallpaper-url required"
        );
        anyhow::ensure!(
            self.wallpaper_scale.is_none_or(|s| s.is_finite() && s > 0.),
            "invalid scale"
        );
        anyhow::ensure!(
            self.fps.is_none_or(|f| f > 0 && f <= 240),
            "fps must be 1..240"
        );
        Ok(())
    }
}
#[derive(Debug)]
pub struct Envelope {
    pub id: String,
    pub request: Request,
}
impl<'de> Deserialize<'de> for Envelope {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let mut v = Value::deserialize(d)?;
        let map = v
            .as_object_mut()
            .ok_or_else(|| serde::de::Error::custom("expected object"))?;
        let id = map
            .remove("id")
            .and_then(|v| v.as_str().map(str::to_owned))
            .ok_or_else(|| serde::de::Error::custom("id must be a string"))?;
        let valid = if map.contains_key("devtools") {
            map.len() == 2 && map.contains_key("params")
        } else if map.contains_key("mirror") {
            map.keys().all(|k| {
                matches!(
                    k.as_str(),
                    "mirror" | "display" | "x" | "y" | "width" | "height" | "show"
                )
            })
        } else {
            map.len() == 1
        };
        if !valid {
            return Err(serde::de::Error::custom("exactly one operation required"));
        }
        let request = serde_json::from_value(v).map_err(serde::de::Error::custom)?;
        Ok(Self { id, request })
    }
}
#[derive(Debug, Deserialize)]
#[serde(untagged)]
pub enum Request {
    Devtools {
        devtools: String,
        params: Value,
    },
    Mirror {
        mirror: String,
        #[serde(default)]
        display: Option<String>,
        #[serde(default)]
        x: Option<i32>,
        #[serde(default)]
        y: Option<i32>,
        #[serde(default)]
        width: Option<i32>,
        #[serde(default)]
        height: Option<i32>,
        #[serde(default)]
        show: Option<bool>,
    },
    Visible {
        visible: bool,
    },
    /// Read-only diagnostics about one page: browser settings and lifecycle.
    State {
        state: bool,
    },
    Create {
        create: StartArgs,
    },
    Message {
        msg: IpcMessage,
    },
    Audio {
        audio: Vec<f64>,
    },
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct MonitorInfo {
    pub hmonitor: isize,
    pub device_name: String,
    pub left: i32,
    pub top: i32,
    pub width: i32,
    pub height: i32,
    pub dpi: (u32, u32),
    pub is_primary: bool,
}
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MirrorSpec {
    pub display: Option<String>,
    pub x: Option<i32>,
    pub y: Option<i32>,
    pub width: Option<i32>,
    pub height: Option<i32>,
    pub show: Option<bool>,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MirrorPlacement {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
    pub dpi: (u32, u32),
    pub show: bool,
    pub display: Option<String>,
}
fn monitor_overlap_area(m: &MonitorInfo, x: i32, y: i32, width: i32, height: i32) -> i64 {
    let m_right = i64::from(m.left) + i64::from(m.width);
    let m_bottom = i64::from(m.top) + i64::from(m.height);
    let r_right = i64::from(x) + i64::from(width);
    let r_bottom = i64::from(y) + i64::from(height);
    let ox = (m_right.min(r_right) - i64::from(m.left).max(i64::from(x))).max(0);
    let oy = (m_bottom.min(r_bottom) - i64::from(m.top).max(i64::from(y))).max(0);
    ox * oy
}
fn best_monitor_for_rect(
    monitors: &[MonitorInfo],
    x: i32,
    y: i32,
    width: i32,
    height: i32,
) -> Option<&MonitorInfo> {
    monitors
        .iter()
        .filter_map(|m| {
            let area = monitor_overlap_area(m, x, y, width, height);
            (area > 0).then_some((area, m))
        })
        .max_by_key(|(area, _)| *area)
        .map(|(_, m)| m)
}
pub fn resolve_mirror_placement(
    spec: &MirrorSpec,
    monitors: &[MonitorInfo],
    source_hmonitor: Option<isize>,
    source_size: (i32, i32),
    source_show: bool,
) -> anyhow::Result<MirrorPlacement> {
    anyhow::ensure!(
        spec.x.is_some() == spec.y.is_some(),
        "mirror x and y must both be specified"
    );
    anyhow::ensure!(
        spec.width.is_some() == spec.height.is_some(),
        "mirror width and height must both be specified"
    );
    if let (Some(w), Some(h)) = (spec.width, spec.height) {
        anyhow::ensure!(
            (1..=16384).contains(&w) && (1..=16384).contains(&h),
            "mirror dimensions must be 1..=16384"
        );
    }
    let (src_w, src_h) = source_size;
    anyhow::ensure!(
        (1..=16384).contains(&src_w) && (1..=16384).contains(&src_h),
        "invalid mirror source dimensions"
    );
    let show = spec.show.unwrap_or(source_show);
    if let Some(display_name) = spec.display.as_deref() {
        let m = monitors
            .iter()
            .find(|m| m.device_name.eq_ignore_ascii_case(display_name))
            .ok_or_else(|| anyhow::anyhow!("unknown mirror display: {display_name}"))?;
        let x = spec.x.unwrap_or(m.left);
        let y = spec.y.unwrap_or(m.top);
        let width = spec.width.unwrap_or(m.width);
        let height = spec.height.unwrap_or(m.height);
        if show {
            anyhow::ensure!(
                best_monitor_for_rect(monitors, x, y, width, height).is_some(),
                "visible mirror geometry ({x},{y} {width}x{height}) does not intersect any connected monitor"
            );
        }
        return Ok(MirrorPlacement {
            x,
            y,
            width,
            height,
            dpi: m.dpi,
            show,
            display: Some(m.device_name.clone()),
        });
    }
    if let (Some(x), Some(y)) = (spec.x, spec.y) {
        let width = spec.width.unwrap_or(src_w);
        let height = spec.height.unwrap_or(src_h);
        let matched = best_monitor_for_rect(monitors, x, y, width, height);
        if show {
            let m = matched.ok_or_else(|| {
                anyhow::anyhow!(
                    "visible mirror geometry ({x},{y} {width}x{height}) does not intersect any connected monitor"
                )
            })?;
            return Ok(MirrorPlacement {
                x,
                y,
                width,
                height,
                dpi: m.dpi,
                show: true,
                display: Some(m.device_name.clone()),
            });
        }
        return Ok(MirrorPlacement {
            x,
            y,
            width,
            height,
            dpi: matched.map_or((96, 96), |m| m.dpi),
            show: false,
            display: matched.map(|m| m.device_name.clone()),
        });
    }
    if show {
        let m = monitors
            .iter()
            .find(|m| Some(m.hmonitor) != source_hmonitor)
            .ok_or_else(|| {
                anyhow::anyhow!(
                    "no secondary monitor discovered for mirror; specify display or explicit geometry"
                )
            })?;
        let width = spec.width.unwrap_or(m.width);
        let height = spec.height.unwrap_or(m.height);
        return Ok(MirrorPlacement {
            x: m.left,
            y: m.top,
            width,
            height,
            dpi: m.dpi,
            show: true,
            display: Some(m.device_name.clone()),
        });
    }
    Ok(MirrorPlacement {
        x: -9999,
        y: 0,
        width: spec.width.unwrap_or(src_w),
        height: spec.height.unwrap_or(src_h),
        dpi: (96, 96),
        show: false,
        display: None,
    })
}
/// Level and text of a DevTools `Runtime.consoleAPICalled` or `Runtime.exceptionThrown` event.
pub fn console_entry(event: &serde_json::Value) -> (String, String) {
    let details = &event["exceptionDetails"];
    if details.is_object() {
        let text = details["exception"]["description"]
            .as_str()
            .or(details["text"].as_str());
        return ("EXCEPTION".into(), text.unwrap_or_default().into());
    }
    let text = event["args"].as_array().map(|args| {
        args.iter()
            .map(|arg| match (&arg["value"], &arg["description"]) {
                (serde_json::Value::String(text), _) | (_, serde_json::Value::String(text)) => {
                    text.clone()
                }
                (serde_json::Value::Null, _) => arg["type"].as_str().unwrap_or_default().into(),
                (value, _) => value.to_string(),
            })
            .collect::<Vec<_>>()
            .join(" ")
    });
    (
        format!("CONSOLE.{}", event["type"].as_str().unwrap_or("log")),
        text.unwrap_or_default(),
    )
}
/// What a browser that only shows wallpapers from the disk, with a profile that is thrown away,
/// can do without. Websites keep Chromium's defaults, and a kept profile must stay with one set of
/// switches. A runtime that does not know a switch ignores it.
///
/// - The network code runs in the browser process: one process less. Its own process has no sandbox
///   on Windows, so the page gains no rights.
/// - No component downloads: a new profile fetches and unpacks all of them again at every start.
/// - No shader cache on disk: it would be thrown away with the profile.
const LOCAL_PAGES: &str = "--enable-features=NetworkServiceInProcess2 --disable-component-update --disable-gpu-shader-disk-cache";
pub fn browser_arguments(extra: &str) -> String {
    let mut disabled = vec!["HardwareMediaKeyHandling"];
    let mut enabled = Vec::new();
    let mut rest = Vec::new();
    // Preserve quoted values while finding switches that Chromium must receive once.
    let mut quoted = false;
    let mut slashes = 0;
    let mut start = 0;
    let mut tokens = Vec::new();
    for (index, ch) in extra.char_indices() {
        if ch == '"' && slashes % 2 == 0 {
            quoted = !quoted;
        }
        if ch.is_ascii_whitespace() && !quoted {
            if start < index {
                tokens.push(&extra[start..index]);
            }
            start = index + ch.len_utf8();
        }
        slashes = if ch == '\\' { slashes + 1 } else { 0 };
    }
    if start < extra.len() {
        tokens.push(&extra[start..]);
    }
    for token in tokens {
        // Of a repeated switch Chromium only reads the last one.
        let lists = [
            ("--disable-features=", &mut disabled),
            ("--enable-features=", &mut enabled),
        ];
        if let Some((features, list)) = lists
            .into_iter()
            .find_map(|(switch, list)| Some((token.strip_prefix(switch)?, list)))
        {
            for feature in features
                .trim_matches('"')
                .split(',')
                .filter(|s| !s.is_empty())
            {
                if !list.contains(&feature) {
                    list.push(feature);
                }
            }
        } else if token != "--process-per-site" {
            rest.push(token)
        }
    }
    let enabled = format!("--enable-features={}", enabled.join(","));
    if !enabled.ends_with('=') {
        rest.push(&enabled);
    }
    format!(
        // The third switch saves a second GPU process that Chromium starts two minutes after the
        // browser, only to report what DirectX 12 can do.
        "--autoplay-policy=no-user-gesture-required --process-per-site \
         --disable-gpu-process-for-dx12-info-collection --disable-features={} {}",
        disabled.join(","),
        rest.join(" ")
    )
}
/// Call a page callback if the page declares it. `name` is one of this crate's constant
/// callback names and is written as code, so that a callback declared with `const`,
/// `let` or `class` is found too (those are not properties of `window`). Arguments are
/// JSON data; no untrusted text is interpolated as code.
pub fn script(name: &'static str, args: &[Value]) -> String {
    debug_assert!(name.chars().all(|c| c.is_ascii_alphanumeric()));
    format!(
        "(()=>{{if(typeof {name}==='function')return {name}(...{});}})()",
        json!(args)
    )
}
/// What an `online` wallpaper actually navigates to.
#[derive(Debug, PartialEq, Eq)]
pub enum Target {
    Shadertoy(String),
    Youtube(String),
    Page(String),
}
pub fn online_target(url: &str) -> Target {
    if let Some(shader) = lively_common::links::shadertoy_id(url) {
        Target::Shadertoy(format!(
            "https://www.shadertoy.com/embed/{shader}?gui=false&t=10&paused=false&muted=true"
        ))
    } else if let Some(video) = lively_common::links::youtube_id(url) {
        Target::Youtube(format!(
            "https://www.youtube.com/embed/{video}?version=3&rel=0&autoplay=1&loop=1&controls=0&playlist={video}"
        ))
    } else {
        Target::Page(url.to_owned())
    }
}
/// Address of a local wallpaper's entry page on its virtual host. Upstream inserts the
/// file name unencoded, so a name with `#` or `?` loads the wrong resource there.
pub fn local_url(host: &str, file_name: &str) -> String {
    let name = file_name
        .replace('%', "%25")
        .replace('#', "%23")
        .replace('?', "%3F");
    format!("https://{host}/{name}")
}
/// The address a user's click may hand to the default browser. Upstream passes any URI to
/// `ShellExecute`, which lets a wallpaper start a local program with a `file:` link.
pub fn browser_link(uri: &str) -> Option<String> {
    let url = lively_common::links::sanitize_url(uri).ok()?;
    matches!(url.scheme(), "http" | "https" | "mailto").then(|| url.into())
}
fn escape_html(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}
/// Upstream's page for an online wallpaper that cannot be loaded (CefSharp player).
pub fn error_page(url: &str, error: &str) -> String {
    format!(
        "<!doctype html><head><meta charset=\"utf-8\"><title>Error</title><style>\
* {{ line-height: 1.2; margin: 0; }} html {{ display: table; font-family: sans-serif; height: 100%; \
text-align: center; width: 100%; }} body {{ background-color: #252525; display: table-cell; \
vertical-align: middle; margin: 2em auto; }} h1 {{ color: #e5e5e5; font-size: 2em; font-weight: 400; }} \
p {{ color: #cccccc; margin: 0 auto; width: 280px; }} .url {{ color: #e5e5e5; position: absolute; \
margin: 16px; right: 0; top: 0; }} @media only screen and (max-width: 280px) {{ body, p {{ width: 95%; }} \
h1 {{ font-size: 1.5em; margin: 0 0 0.3em; }} }} </style></head><body><div class=\"url\">{}</div> \
<h1>Unable to load webpage :'(</h1> <p>{}</p></body>",
        escape_html(url),
        escape_html(error)
    )
}
pub fn message_script(msg: &IpcMessage, root: &std::path::Path) -> anyhow::Result<Option<String>> {
    match msg {
        IpcMessage::LivelySystemInformation(data) => {
            return Ok(Some(script(
                "livelySystemInformation",
                &[json!(serde_json::to_string(&data.info)?)],
            )));
        }
        IpcMessage::LivelySystemNowPlaying(data) => {
            return Ok(Some(script(
                "livelyCurrentTrack",
                &[json!(serde_json::to_string(&data.info)?)],
            )));
        }
        IpcMessage::LivelySlider(_)
        | IpcMessage::LivelyTextBox(_)
        | IpcMessage::LivelyDropdown(_)
        | IpcMessage::LivelyDropdownScaler(_)
        | IpcMessage::LivelyColorPicker(_)
        | IpcMessage::LivelyCheckbox(_)
        | IpcMessage::LivelyFolderDropdown(_)
        | IpcMessage::LivelyButton(_) => {}
        _ => return Ok(None),
    }
    let v = serde_json::to_value(msg)?;
    let n = v.get("Name").cloned().unwrap_or(Value::Null);
    let value = v.get("Value").cloned().unwrap_or(Value::Null);
    Ok(match msg {
        IpcMessage::LivelySlider(_)
        | IpcMessage::LivelyTextBox(_)
        | IpcMessage::LivelyDropdown(_)
        | IpcMessage::LivelyDropdownScaler(_)
        | IpcMessage::LivelyColorPicker(_)
        | IpcMessage::LivelyCheckbox(_) => Some(script("livelyPropertyListener", &[n, value])),
        IpcMessage::LivelyFolderDropdown(_) => {
            let value = if value.as_str().is_some_and(|s| root.join(s).is_file()) {
                value
            } else {
                Value::Null
            };
            Some(script("livelyPropertyListener", &[n, value]))
        }
        IpcMessage::LivelyButton(b) if !b.is_default => {
            Some(script("livelyPropertyListener", &[n, json!(true)]))
        }
        _ => None,
    })
}
#[cfg(windows)]
pub mod host;
#[cfg(windows)]
mod still;
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn online_addresses_are_rewritten_like_upstream() {
        let shader =
            "https://www.shadertoy.com/embed/XsXXDn?gui=false&t=10&paused=false&muted=true";
        for url in [
            "https://www.shadertoy.com/view/XsXXDn",
            "https://shadertoy.com/view/XsXXDn",
            "shadertoy.com/view/XsXXDn/",
            "https://www.shadertoy.com/view/XsXXDn/?utm_source=share#shader",
            "https://www.shadertoy.com/view/XsXXDn/details/more?utm_source=share#shader",
        ] {
            assert_eq!(
                online_target(url),
                Target::Shadertoy(shader.into()),
                "{url}"
            );
        }
        let video = "https://www.youtube.com/embed/dQw4w9WgXcQ?version=3&rel=0&autoplay=1&loop=1&controls=0&playlist=dQw4w9WgXcQ";
        for url in [
            "https://www.youtube.com/watch?v=dQw4w9WgXcQ&t=4s",
            "youtube.com/watch?v=dQw4w9WgXcQ",
            "https://youtu.be/dQw4w9WgXcQ",
            "https://www.youtu.be/dQw4w9WgXcQ/",
            "https://www.youtube.com/v/dQw4w9WgXcQ",
            "https://www.youtube.com/watch/dQw4w9WgXcQ",
            "https://www.youtube.com/v=dQw4w9WgXcQ",
            "https://youtube.com/a?u=/watch?v=dQw4w9WgXcQ",
            "https://youtube.com/a?u=%2Fwatch%3Fv%3DdQw4w9WgXcQ%26feature%3Dshare",
            "https://youtube.com/watch?v=dQw4w9WgXcQ&u=/watch?v=AAAAAAAAAAA",
        ] {
            assert_eq!(online_target(url), Target::Youtube(video.into()), "{url}");
        }
        for url in [
            "https://example.com/view/XsXXDn",
            "https://example.com/shadertoy.com/view/XsXXDn/more",
            "https://www.shadertoy.com/view///?id=XsXXDn",
            "https://notyoutube.com/watch?v=dQw4w9WgXcQ",
            "https://www.youtube.com/watch?v=short",
            "https://www.youtube.com/watch?v=dQw4w9WgXcQ&v=AAAAAAAAAAA",
            "https://www.youtube.com/watch?v=short&u=/watch?v=dQw4w9WgXcQ",
            "https://youtube.com.example.com/watch?v=dQw4w9WgXcQ",
        ] {
            assert_eq!(online_target(url), Target::Page(url.into()), "{url}");
        }
    }
    #[test]
    fn media_is_paused_on_request_and_always_for_youtube() {
        let args = |url: &str, pause| StartArgs {
            wallpaper_url: Some(url.into()),
            wallpaper_type: "online".into(),
            wallpaper_pause_media: pause,
            ..Default::default()
        };
        assert!(args("https://youtu.be/dQw4w9WgXcQ", false).pauses_media());
        assert!(args("https://example.com", true).pauses_media());
        assert!(!args("https://example.com", false).pauses_media());
        let mut local = args("https://youtu.be/dQw4w9WgXcQ", false);
        local.wallpaper_type = "local".into();
        assert!(!local.pauses_media());
        local.wallpaper_pause_media = true;
        assert!(local.pauses_media());
    }
    #[test]
    fn only_a_numeric_port_enables_debugging() {
        for (port, expected) in [
            (None, false),
            (Some(""), false),
            (Some("  "), false),
            (Some("off"), false),
            (Some("9222"), true),
        ] {
            let args = StartArgs {
                wallpaper_debug: port.map(str::to_owned),
                ..Default::default()
            };
            assert_eq!(args.debugging(), expected, "{port:?}");
        }
    }
    #[test]
    fn options_an_older_player_does_not_know_are_left_out_when_off() {
        let mut args = StartArgs::default();
        let value = serde_json::to_value(&args).unwrap();
        assert!(value.get("wallpaper_popups_in_view").is_none(), "{value}");
        args.wallpaper_popups_in_view = true;
        let value = serde_json::to_value(&args).unwrap();
        assert_eq!(value["wallpaper_popups_in_view"], true);
    }
    #[test]
    fn upstream_launch_arguments_are_accepted() {
        // What the core makes of `LivelyInfo.Arguments` such as `--audio --pause-event true`.
        let a = StartArgs::try_parse_from([
            "player",
            "--wallpaper-system-information",
            "--wallpaper-system-nowplaying",
            "--wallpaper-pause-event",
            "true",
            "--wallpaper-audio",
            "--wallpaper-audio-id",
            "{0.0.0.00000000}.{8a1c}",
            "--wallpaper-verbose-log",
            "true",
            "--wallpaper-popups-in-view",
        ])
        .unwrap();
        assert!(a.wallpaper_system_information && a.wallpaper_system_nowplaying);
        assert!(a.wallpaper_pause_event && a.wallpaper_audio && a.wallpaper_verbose_log);
        assert!(a.wallpaper_popups_in_view);
        assert_eq!(
            a.wallpaper_audio_id.as_deref(),
            Some("{0.0.0.00000000}.{8a1c}")
        );
    }
    #[test]
    fn only_web_and_mail_links_reach_the_default_browser() {
        assert_eq!(
            browser_link("https://example.com/a b").as_deref(),
            Some("https://example.com/a%20b")
        );
        assert!(browser_link("mailto:someone@example.com").is_some());
        for uri in [
            "file:///C:/Windows/System32/calc.exe",
            "ms-settings:display",
            "javascript:alert(1)",
            "",
        ] {
            assert_eq!(browser_link(uri), None, "{uri}");
        }
    }
    #[test]
    fn local_file_names_stay_one_path_segment() {
        assert_eq!(
            local_url("h.localhost", "index.html"),
            "https://h.localhost/index.html"
        );
        assert_eq!(
            local_url("h.localhost", "50% #1?.html"),
            "https://h.localhost/50%25 %231%3F.html"
        );
    }
    #[test]
    fn console_events_become_log_lines() {
        let entry = |event| console_entry(&event);
        assert_eq!(
            entry(serde_json::json!({"type":"warning","args":[
                {"type":"string","value":"a"}, {"type":"number","value":2,"description":"2"},
                {"type":"boolean","value":true}, {"type":"undefined"},
                {"type":"object","description":"Object"}]})),
            ("CONSOLE.warning".into(), "a 2 true undefined Object".into())
        );
        assert_eq!(
            entry(serde_json::json!({"exceptionDetails":{"text":"Uncaught",
                "exception":{"description":"Error: x"}}})),
            ("EXCEPTION".into(), "Error: x".into())
        );
    }
    #[test]
    fn error_page_shows_address_and_error_as_text() {
        let page = error_page("http://x.invalid/?<script>", "HostNameNotResolved");
        assert!(page.contains("Unable to load webpage :'("));
        assert!(page.contains("http://x.invalid/?&lt;script&gt;"));
        assert!(page.contains("HostNameNotResolved"));
        assert!(!page.contains("<script>"));
    }
    #[test]
    fn callbacks_are_looked_up_as_names_not_window_properties() {
        let code = script("livelyCurrentTrack", &[json!("null")]);
        assert_eq!(
            code,
            "(()=>{if(typeof livelyCurrentTrack==='function')return livelyCurrentTrack(...[\"null\"]);})()"
        );
    }
    #[test]
    fn host_matches_dotnet_utf8_sha1() {
        // Independently computed with Python hashlib.sha1("C:\\Wallpapers\\Café".encode("utf-8")).hexdigest()[:16].
        assert_eq!(
            lively_common::links::stable_host_name(std::path::Path::new(
                r"C:\Wallpapers\Café\index.html"
            )),
            "9bc0f34bd2fb49c4"
        );
    }
    #[test]
    fn feature_flags_merge() {
        let flags = browser_arguments(
            "--disable-features=CalculateNativeWinOcclusion --enable-features=CanvasOopRasterization",
        );
        assert_eq!(flags.matches("--disable-features=").count(), 1);
        assert!(flags.contains("HardwareMediaKeyHandling,CalculateNativeWinOcclusion"));
    }
    #[test]
    fn protocol_rejects_multiple_operations() {
        assert!(
            serde_json::from_str::<Envelope>(r#"{"id":"x","audio":[0],"visible":true}"#).is_err()
        );
    }
    #[test]
    fn args_compat() {
        let a = StartArgs::try_parse_from([
            "p",
            "--wallpaper-url",
            "x",
            "--wallpaper-audio",
            "true",
            "--wallpaper-pause-media",
        ])
        .unwrap();
        assert!(a.wallpaper_audio && a.wallpaper_pause_media);
        a.validate().unwrap();
    }
    #[test]
    fn bad_args() {
        assert!(StartArgs::try_parse_from(["p", "--unknown"]).is_err());
        let mut a = StartArgs {
            wallpaper_url: Some("x".into()),
            ..Default::default()
        };
        a.wallpaper_geometry = "0x20".into();
        assert!(a.validate().is_err());
    }
    #[test]
    fn encoding() {
        let payload = "');throw new Error('injected');//\n\"\\";
        let s = script("livelyPropertyListener", &[json!("n"), json!(payload)]);
        assert!(s.contains(&json!(payload).to_string()));
        assert!(!s.contains("//\n"));
    }
    #[test]
    fn protocol() {
        let e: Envelope =
            serde_json::from_str(r#"{"id":"a","msg":{"Type":13,"Name":"x","Value":"hi"}}"#)
                .unwrap();
        assert_eq!(e.id, "a");
        assert!(matches!(
            e.request,
            Request::Message {
                msg: IpcMessage::LivelyTextBox(_)
            }
        ));
        assert!(serde_json::from_str::<Envelope>(r#"{"id":"a","audio":[NaN]}"#).is_err());
    }
    #[test]
    fn audio() {
        assert!(matches!(
            serde_json::from_str::<Envelope>(r#"{"id":"b","audio":[0,0.5]}"#)
                .unwrap()
                .request,
            Request::Audio { .. }
        ));
    }
    #[test]
    fn mirror_protocol_and_validation() {
        let e: Envelope = serde_json::from_str(r#"{"id":"b","mirror":"a"}"#).unwrap();
        assert!(matches!(e.request, Request::Mirror { mirror, .. } if mirror == "a"));
        let e2: Envelope = serde_json::from_str(
            r#"{"id":"b","mirror":"a","x":10,"y":20,"width":320,"height":240,"show":true}"#,
        )
        .unwrap();
        assert!(matches!(
            e2.request,
            Request::Mirror {
                x: Some(10),
                y: Some(20),
                width: Some(320),
                height: Some(240),
                show: Some(true),
                ..
            }
        ));
        assert!(
            serde_json::from_str::<Envelope>(r#"{"id":"b","mirror":"a","audio":[0]}"#).is_err()
        );
        assert!(
            serde_json::from_str::<Envelope>(r#"{"id":"b","mirror":"a","unknown":1}"#).is_err()
        );
    }
    #[test]
    fn mirror_placement_discovers_or_validates_geometry() {
        let mon_a = MonitorInfo {
            hmonitor: 1,
            device_name: r"\\.\DISPLAY2".into(),
            left: 0,
            top: 0,
            width: 1920,
            height: 1080,
            dpi: (96, 96),
            is_primary: true,
        };
        let mon_b = MonitorInfo {
            hmonitor: 2,
            device_name: r"\\.\DISPLAY1".into(),
            left: -1440,
            top: 0,
            width: 1440,
            height: 2560,
            dpi: (144, 144),
            is_primary: false,
        };
        let auto = resolve_mirror_placement(
            &MirrorSpec::default(),
            &[mon_a.clone(), mon_b.clone()],
            Some(1),
            (1920, 1080),
            true,
        )
        .unwrap();
        assert_eq!(auto.x, -1440);
        assert_eq!(auto.y, 0);
        assert_eq!((auto.width, auto.height), (1440, 2560));
        assert_eq!(auto.dpi, (144, 144));
        assert!(auto.show);

        // Single monitor without explicit geometry must fail rather than hardcoding x=1920.
        assert!(
            resolve_mirror_placement(
                &MirrorSpec::default(),
                std::slice::from_ref(&mon_a),
                Some(1),
                (1920, 1080),
                true,
            )
            .is_err()
        );

        // Explicit geometry on single monitor is validated against discovered monitors.
        let explicit = resolve_mirror_placement(
            &MirrorSpec {
                x: Some(200),
                y: Some(100),
                width: Some(320),
                height: Some(240),
                show: Some(true),
                ..Default::default()
            },
            std::slice::from_ref(&mon_a),
            Some(1),
            (320, 240),
            true,
        )
        .unwrap();
        assert_eq!(
            (explicit.x, explicit.y, explicit.width, explicit.height),
            (200, 100, 320, 240)
        );
        assert_eq!(explicit.dpi, (96, 96));

        // Off-monitor visible geometry is rejected.
        assert!(
            resolve_mirror_placement(
                &MirrorSpec {
                    x: Some(1920),
                    y: Some(0),
                    width: Some(320),
                    height: Some(240),
                    show: Some(true),
                    ..Default::default()
                },
                &[mon_a],
                Some(1),
                (320, 240),
                true,
            )
            .is_err()
        );
    }
}
