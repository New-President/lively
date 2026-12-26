//! The app's own player for videos, animated pictures and pictures. The desktop compositor
//! shows what it makes; between two frames of an animation, and while a picture is shown,
//! nothing runs.

pub(crate) mod clock;
mod colour;
mod filter;
mod foreign;
mod gif;
mod hdr;
mod media;
mod preview;
mod scale;
mod sound;
mod stretch;
mod surface;
mod video;
mod view;
mod windows;

use crate::args::NativeArgs;
use crate::window::{Event, Hidden, HostWindow, VideoEvent};
use crate::wmf::{common, console, report_load_error, scaler_of};
use crate::{ipc, launch, picture, window};
use ::windows::Win32::Foundation::{E_POINTER, HMODULE, HWND};
use ::windows::Win32::Graphics::Direct3D::{
    D3D_DRIVER_TYPE_HARDWARE, D3D_DRIVER_TYPE_WARP, D3D_FEATURE_LEVEL_10_0, D3D_FEATURE_LEVEL_10_1,
    D3D_FEATURE_LEVEL_11_0,
};
use ::windows::Win32::Graphics::Direct3D11::*;
use ::windows::Win32::Graphics::Dxgi::Common::DXGI_COLOR_SPACE_RGB_FULL_G2084_NONE_P2020;
use ::windows::Win32::Graphics::Dxgi::{CreateDXGIFactory1, IDXGIFactory1, IDXGIOutput6};
use ::windows::Win32::Graphics::Gdi::{MONITOR_DEFAULTTONEAREST, MonitorFromWindow};
use ::windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx};
use ::windows::Win32::System::Threading::{GetCurrentProcess, TerminateProcess};
use ::windows::Win32::UI::WindowsAndMessaging::{SW_HIDE, ShowWindow};
use ::windows::core::{Error, Interface, Result};
use colour::{BT709, Colour};
use filter::{Detail, Output};
use gif::Gif;
use lively_models::{
    ConsoleMessageType, ControlModel, IpcMessage, LivelyMessageScreenshot, LivelyProperties,
    TargetColorspaceHintMode, WallpaperScaler, WallpaperType,
};
use media::SECOND;
use serde_json::Value;
use sound::Sound;
use std::path::Path;
use std::time::{Duration, Instant};
use surface::Surface;
use video::{Early, Look, Source, Target, Video};
use view::View;

/// mpv fills what the picture leaves free with black.
const BACKGROUND: [u8; 3] = [0; 3];
/// Narrower animations are enlarged to this width in a screenshot, as upstream does.
const SCREENSHOT_WIDTH: i32 = 1920;

/// Animations only have to reach the compositor. The software device does that with less memory
/// than a graphics driver takes, and starts and ends faster.
fn device(video: bool) -> Result<ID3D11Device> {
    // Without helper threads of the driver, which only take part in drawing with many calls.
    let quiet = D3D11_CREATE_DEVICE_PREVENT_INTERNAL_THREADING_OPTIMIZATIONS;
    let ways = [
        (
            D3D_DRIVER_TYPE_HARDWARE,
            D3D11_CREATE_DEVICE_VIDEO_SUPPORT | quiet,
        ),
        // Some cards draw but cannot decode, as those of virtual machines.
        (D3D_DRIVER_TYPE_HARDWARE, quiet),
        // Its helpers draw a video fast where no card does it, but stay as long as the player.
        (
            D3D_DRIVER_TYPE_WARP,
            if video {
                D3D11_CREATE_DEVICE_FLAG(0)
            } else {
                quiet
            },
        ),
    ];
    // What the shader for the pictures needs. VMware's card in Windows 10 has only 9.3.
    let levels = [
        D3D_FEATURE_LEVEL_11_0,
        D3D_FEATURE_LEVEL_10_1,
        D3D_FEATURE_LEVEL_10_0,
    ];
    // To test and to rule out a graphics driver.
    let video = video && std::env::var_os("LIVELY_PLAYER_GRAPHICS").is_none_or(|v| v != "software");
    let mut last = Error::empty();
    for (driver, flags) in ways {
        if !video && driver == D3D_DRIVER_TYPE_HARDWARE {
            continue;
        }
        let mut device = None;
        // SAFETY: only the written output is used.
        let created = unsafe {
            D3D11CreateDevice(
                None,
                driver,
                HMODULE::default(),
                D3D11_CREATE_DEVICE_BGRA_SUPPORT | flags,
                Some(&levels),
                D3D11_SDK_VERSION,
                Some(&mut device),
                None,
                None,
            )
        };
        match (created, device) {
            (Ok(()), Some(device)) => {
                // SAFETY: a new device. The thread of the video uses it as well as this one.
                unsafe {
                    let _ = device
                        .cast::<ID3D11Multithread>()?
                        .SetMultithreadProtected(true);
                }
                return Ok(device);
            }
            (Err(error), _) => last = error,
            _ => {}
        }
    }
    Err(last)
}

/// What the screen under a window takes for a video with a high dynamic range.
fn screen(window: HWND, mode: TargetColorspaceHintMode) -> Output {
    // SAFETY: plain queries; the interfaces live through each of them.
    let peak = unsafe {
        let monitor = MonitorFromWindow(window, MONITOR_DEFAULTTONEAREST);
        CreateDXGIFactory1::<IDXGIFactory1>()
            .ok()
            .and_then(|factory| {
                (0..)
                    .map_while(|number| factory.EnumAdapters1(number).ok())
                    .flat_map(|adapter| {
                        (0..).map_while(move |number| adapter.EnumOutputs(number).ok())
                    })
                    .filter_map(|output| output.cast::<IDXGIOutput6>().ok()?.GetDesc1().ok())
                    .find(|screen| screen.Monitor == monitor)
            })
            .filter(|screen| screen.ColorSpace == DXGI_COLOR_SPACE_RGB_FULL_G2084_NONE_P2020)
            .map(|screen| f64::from(screen.MaxLuminance))
    };
    match peak {
        None => Output::Normal,
        // The screen gets the values of the file and does the rest itself.
        Some(_) if mode != TargetColorspaceHintMode::target => Output::High(hdr::MOST),
        Some(peak) => Output::High(if peak > 0.0 { peak } else { hdr::MOST }),
    }
}

/// Whether [`Player::set`] can do what mpv does with a property of this name and value.
pub fn supports(name: &str, value: f64) -> bool {
    matches!(
        name,
        "volume" | "speed" | "mute" | "pause" | "audio-delay" | "sub-visibility"
    ) || Colour::default().set(name, value)
        || Detail::default().set(name, value)
        || View::new(WallpaperScaler::uniform).set(name, value)
}

/// What a file is to this player: a picture, an animation (`gif`) or something else.
fn kind(options: &NativeArgs) -> WallpaperType {
    if options.path.contains("://") {
        return WallpaperType::video;
    }
    lively_common::file_util::file_type(Path::new(&options.path))
}

enum Content {
    Video { video: Video, sound: Option<Sound> },
    Animation(Box<Gif>),
    Picture,
}

struct Player<'a> {
    host: &'a HostWindow,
    extras: &'a [HostWindow],
    options: &'a NativeArgs,
    path: &'a Path,
    /// One DirectComposition surface per open output window; `None` once that output is closed.
    surfaces: Vec<Option<Surface>>,
    content: Content,
    look: Look,
    speed: f64,
    volume: i32,
    mute: bool,
    /// How much later than the picture the sound comes, in 100 ns.
    sound_delay: i64,
    paused: bool,
    /// Per-output pause state (independent of whether sibling outputs keep the shared decoder running).
    paused_outputs: Vec<bool>,
    /// Per-output close state so closing one display destroys only its surface/window.
    closed_outputs: Vec<bool>,
    /// The first picture is there.
    shown: bool,
    /// Has the picture of a video while no graphics card is there, one per output window.
    hidden: Vec<Option<Hidden>>,
    /// When the next frame of an animation is due.
    due: Instant,
    /// How long a paused animation has to show its frame yet.
    left: Duration,
}

impl<'a> Player<'a> {
    fn new(
        host: &'a HostWindow,
        extras: &'a [HostWindow],
        options: &'a NativeArgs,
        early: Option<Early>,
    ) -> Result<Self> {
        let path = Path::new(&options.path);
        let targets: Vec<Target> = std::iter::once(host)
            .chain(extras.iter())
            .map(|window| Target {
                window: window.size(),
                output: Output::Normal,
                active: true,
            })
            .collect();
        let look = Look {
            colour: Colour::default(),
            detail: Detail::default(),
            view: View::new(scaler_of(options.stretch)),
            targets,
        };
        let (content, surfaces) = match kind(options) {
            WallpaperType::picture => (Content::Picture, vec![Some(Surface::new(host.hwnd())?)]),
            WallpaperType::gif => {
                let gif = Gif::open(path)?;
                clock::hurry();
                let mut surface = Surface::new(host.hwnd())?;
                surface.draw_with(&device(false)?)?;
                (Content::Animation(Box::new(gif)), vec![Some(surface)])
            }
            _ => {
                let source = Source {
                    path: &options.path,
                    hardware: options.hardware_decoding,
                    subtitles_by_mpv: options.subtitles_by_mpv,
                };
                let video = Video::new(host.queue(), &source, look.clone(), early)?;
                let mut surfaces = Vec::with_capacity(1 + extras.len());
                for window in std::iter::once(host).chain(extras.iter()) {
                    surfaces.push(Some(Surface::new(window.hwnd())?));
                }
                (Content::Video { video, sound: None }, surfaces)
            }
        };
        let count = surfaces.len();
        let hidden = (0..count).map(|_| None).collect();
        let mut player = Self {
            host,
            extras,
            options,
            path,
            surfaces,
            content,
            look,
            speed: 1.0,
            volume: options.volume,
            mute: false,
            sound_delay: 0,
            paused: false,
            paused_outputs: vec![false; count],
            closed_outputs: vec![false; count],
            shown: false,
            hidden,
            due: Instant::now(),
            left: Duration::ZERO,
        };
        player.apply_properties();
        match &player.content {
            Content::Video { .. } => {}
            Content::Animation(_) => player.next_frame()?,
            Content::Picture => player.place()?,
        }
        Ok(player)
    }

    fn all_hosts(&self) -> impl Iterator<Item = &HostWindow> {
        std::iter::once(self.host).chain(self.extras.iter())
    }

    /// Start or end the sound of a video. It exists only while it can be heard.
    fn apply_sound(&mut self) -> Result<()> {
        let Content::Video { video, sound } = &mut self.content else {
            return Ok(());
        };
        let volume = if self.mute { 0 } else { self.volume };
        if volume <= 0 {
            *sound = None;
        } else if let Some(sound) = sound {
            sound.volume(volume);
        } else if let Some(shown) = video.shown()
            && !self.paused
            && video.clock.get().started
        {
            let clock = video.clock.clone();
            *sound = Some(Sound::new(shown.timeline, clock, volume, self.sound_delay)?);
        }
        Ok(())
    }

    /// The place, the speed or the delay is another one.
    fn restart_sound(&mut self) -> Result<()> {
        if let Content::Video { sound, .. } = &mut self.content {
            *sound = None;
        }
        self.apply_sound()
    }

    fn apply_look(&mut self) -> Result<()> {
        match &self.content {
            Content::Video { video, .. } => {
                video.look(self.look.clone());
                Ok(())
            }
            Content::Animation(_) => self.draw_frame(false),
            Content::Picture => self.place(),
        }
    }

    /// Lay the picture out for the window as it is now.
    fn place(&mut self) -> Result<()> {
        let size = match &self.content {
            Content::Animation(gif) => gif.size(),
            // It draws its pictures where they belong.
            Content::Video { .. } => return self.apply_look(),
            Content::Picture => return self.paint(),
        };
        let window = self.look.targets[0].window;
        let Some(placed) = self.look.view.place(size, size, window) else {
            return Ok(());
        };
        let surface = self
            .surfaces
            .first_mut()
            .and_then(Option::as_mut)
            .ok_or(E_POINTER)?;
        surface.black((!placed.covers).then_some(window))?;
        surface.place(&placed, size)
    }

    /// Draw a picture onto the DirectComposition surface without a graphics device.
    /// Using DirectComposition (rather than GDI `WM_PAINT`) ensures the picture remains
    /// visible when attached as a layered child of `Progman` on Windows 11 24H2+.
    fn paint(&mut self) -> Result<()> {
        let window = self.look.targets[0].window;
        if window.0 <= 0 || window.1 <= 0 {
            return Ok(());
        }
        let place = |size| self.look.view.layout(size, window);
        let mut bitmap =
            picture::render_turned(self.path, self.look.view.turns(), place, window, BACKGROUND)?;
        self.look.colour.apply(BT709, &mut bitmap.pixels);
        let hidden = Hidden::new(&bitmap)?;
        hidden.wait();
        let surface = self
            .surfaces
            .first_mut()
            .and_then(Option::as_mut)
            .ok_or(E_POINTER)?;
        surface.show_window(&hidden)?;
        surface.wait();
        if let Some(slot) = self.hidden.first_mut() {
            *slot = Some(hidden);
        }
        window::give_back_memory();
        Ok(())
    }

    /// Show the next frame of an animation and ask to be called for the one after it.
    fn next_frame(&mut self) -> Result<()> {
        let Content::Animation(gif) = &mut self.content else {
            return Ok(());
        };
        let delay = gif.advance()?;
        let animated = gif.is_animated();
        self.draw_frame(true)?;
        if !self.shown {
            self.shown = true;
            self.place()?;
        }
        if animated && !self.paused {
            // After a stop the clock starts again instead of catching up.
            self.due = (self.due + delay.div_f64(self.speed)).max(Instant::now());
            self.host.tick_at(self.due)?;
        }
        Ok(())
    }

    /// Hand the canvas of an animation to the compositor.
    /// `follows`: it differs from what the compositor has only where the last frames changed it.
    fn draw_frame(&mut self, follows: bool) -> Result<()> {
        let Content::Animation(gif) = &mut self.content else {
            return Ok(());
        };
        let changed = follows.then_some(gif.take_changed());
        let surface = self
            .surfaces
            .first_mut()
            .and_then(Option::as_mut)
            .ok_or(E_POINTER)?;
        if self.look.colour.is_default() {
            return surface.draw(gif.canvas(), changed);
        }
        let mut canvas = gif.canvas().clone();
        self.look.colour.apply(BT709, &mut canvas.pixels);
        surface.draw(&canvas, changed)
    }

    fn all_open_paused(&self) -> bool {
        self.closed_outputs
            .iter()
            .zip(&self.paused_outputs)
            .all(|(&closed, &paused)| closed || paused)
    }

    fn pause_output(&mut self, index: usize) -> Result<()> {
        if index >= self.paused_outputs.len() || self.closed_outputs[index] {
            return Ok(());
        }
        self.paused_outputs[index] = true;
        if self.all_open_paused() {
            self.pause()
        } else {
            if let Some(target) = self.look.targets.get_mut(index) {
                target.active = false;
            }
            self.apply_look()
        }
    }

    fn resume_output(&mut self, index: usize, behind: Duration) -> Result<()> {
        if index >= self.paused_outputs.len() || self.closed_outputs[index] {
            return Ok(());
        }
        self.paused_outputs[index] = false;
        for (i, target) in self.look.targets.iter_mut().enumerate() {
            target.active = !self.paused_outputs[i] && !self.closed_outputs[i];
        }
        if self.paused {
            self.resume(behind)?;
        }
        self.apply_look()
    }

    /// Close a single output window. Returns `true` if all outputs are now closed.
    fn close_output(&mut self, index: usize) -> Result<bool> {
        if index >= self.closed_outputs.len() {
            return Ok(self.closed_outputs.iter().all(|&c| c));
        }
        if !std::mem::replace(&mut self.closed_outputs[index], true) {
            self.paused_outputs[index] = true;
            if let Some(target) = self.look.targets.get_mut(index) {
                target.active = false;
            }
            if let Some(slot) = self.surfaces.get_mut(index) {
                *slot = None;
            }
            if let Some(slot) = self.hidden.get_mut(index) {
                *slot = None;
            }
            // SAFETY: window owned by this thread.
            unsafe {
                if index == 0 {
                    let _ = ShowWindow(self.host.hwnd(), SW_HIDE);
                } else if let Some(extra) = self.extras.get(index - 1) {
                    let _ = ShowWindow(extra.hwnd(), SW_HIDE);
                    let _ = ::windows::Win32::UI::WindowsAndMessaging::DestroyWindow(extra.hwnd());
                }
            }
        }
        if self.closed_outputs.iter().all(|&c| c) {
            return Ok(true);
        }
        if self.all_open_paused() {
            self.pause()?;
        } else {
            self.apply_look()?;
        }
        Ok(false)
    }

    fn pause(&mut self) -> Result<()> {
        if std::mem::replace(&mut self.paused, true) {
            return Ok(());
        }
        match &mut self.content {
            Content::Video { video, sound } => {
                video.pause();
                if let Some(sound) = sound {
                    sound.pause(true);
                }
                self.apply_sound()
            }
            Content::Animation(_) => {
                let left = self.due.saturating_duration_since(Instant::now());
                self.left = left.mul_f64(self.speed);
                Ok(())
            }
            Content::Picture => Ok(()),
        }
    }

    /// Play again. `behind`: how long another copy of this wallpaper went on meanwhile. This one
    /// goes on where that one is.
    fn resume(&mut self, behind: Duration) -> Result<()> {
        if !std::mem::replace(&mut self.paused, false) {
            return Ok(());
        }
        match &mut self.content {
            Content::Video { video, sound } => {
                video.resume(behind);
                if !behind.is_zero() {
                    // It comes back when the picture has arrived.
                    *sound = None;
                    return Ok(());
                }
                if let Some(sound) = sound {
                    sound.pause(false);
                }
                self.apply_sound()
            }
            Content::Animation(gif) if gif.is_animated() => {
                let left = gif.skip(behind.mul_f64(self.speed), self.left)?;
                self.draw_frame(true)?;
                self.due = Instant::now() + left.div_f64(self.speed);
                self.host.tick_at(self.due)
            }
            _ => Ok(()),
        }
    }

    /// Seek by percent. Pictures ignore it.
    fn seek(&mut self, percent: f64, relative: bool) -> Result<()> {
        let share = percent / 100.0;
        match &mut self.content {
            Content::Video { video, sound } => {
                // It comes back when the picture has arrived.
                *sound = None;
                video.seek(share, relative);
                Ok(())
            }
            Content::Animation(gif) => {
                let from = if relative { gif.position() } else { 0.0 };
                let delay = gif.seek(from + share)?;
                let animated = gif.is_animated();
                self.draw_frame(true)?;
                if self.paused {
                    self.left = delay;
                } else if animated {
                    self.due = Instant::now() + delay.div_f64(self.speed);
                    self.host.tick_at(self.due)?;
                }
                Ok(())
            }
            Content::Picture => Ok(()),
        }
    }

    fn set_scaler(&mut self, scaler: WallpaperScaler) -> Result<()> {
        self.look.view.scaler(scaler);
        self.place()
    }

    /// Set a property of the wallpaper by its name in mpv.
    fn set(&mut self, name: &str, value: &Value) -> Result<()> {
        // mpv takes a checkbox for an option that is on or off, and the numbers for the others.
        let number = value
            .as_f64()
            .or_else(|| value.as_bool().map(|on| f64::from(u8::from(on))));
        let Some(number) = number else {
            return Ok(());
        };
        match name {
            "mute" => {
                self.mute = number != 0.0;
                self.apply_sound()
            }
            "pause" if number != 0.0 => self.pause(),
            "pause" => self.resume(Duration::ZERO),
            "volume" => {
                self.volume = number as i32;
                self.apply_sound()
            }
            "speed" if number > 0.0 => {
                self.speed = number.clamp(0.01, 100.0);
                if let Content::Video { video, .. } = &self.content {
                    video.speed(self.speed);
                }
                self.restart_sound()
            }
            "audio-delay" => {
                self.sound_delay = (number * SECOND as f64) as i64;
                self.restart_sound()
            }
            // This player shows no subtitles.
            "sub-visibility" => Ok(()),
            _ if self.look.colour.set(name, number) || self.look.detail.set(name, number) => {
                self.apply_look()
            }
            _ if self.look.view.set(name, number) => self.place(),
            _ => {
                console(
                    ConsoleMessageType::error,
                    format!("This player has no property '{name}' that can be {value}."),
                );
                Ok(())
            }
        }
    }

    /// Apply the saved values of the properties file.
    fn apply_properties(&mut self) {
        let Some(path) = self.options.property.clone().filter(|path| path.is_file()) else {
            return;
        };
        let controls: LivelyProperties = match lively_common::JsonStorage::load(&path) {
            Ok(controls) => controls,
            Err(error) => {
                console(
                    ConsoleMessageType::error,
                    format!("{}: {error}", path.display()),
                );
                return;
            }
        };
        for (name, control) in &controls {
            let result = match control {
                ControlModel::SliderModel(slider) => self.set(name, &slider.value.into()),
                ControlModel::CheckboxModel(checkbox) => self.set(name, &checkbox.value.into()),
                ControlModel::ScalerDropdownModel(dropdown) => {
                    self.set_scaler(WallpaperScaler(dropdown.value))
                }
                _ => Ok(()),
            };
            if let Err(error) = result {
                playback_error(&error);
            }
        }
    }

    /// The current picture as a JPEG in the size of the media.
    fn screenshot(&self, target: &Path) -> Result<()> {
        let mut target = target.to_owned();
        if !target
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("jpg"))
        {
            target.as_mut_os_string().push(".jpg");
        }
        let bitmap = match &self.content {
            Content::Video { video, .. } => video.picture()?,
            Content::Animation(_) => {
                return picture::save_first_frame_jpeg(self.path, &target, SCREENSHOT_WIDTH);
            }
            Content::Picture => {
                let size = picture::size(self.path)?;
                let whole = WallpaperScaler::none;
                let mut bitmap = picture::render(self.path, whole, size, BACKGROUND)?;
                self.look.colour.apply(BT709, &mut bitmap.pixels);
                bitmap
            }
        };
        bitmap.save_jpeg(&target)
    }

    fn message(&mut self, message: &IpcMessage) -> Result<()> {
        let name = |name: &Option<String>| name.clone().unwrap_or_default();
        match message {
            IpcMessage::LivelySuspendCmd(m) => {
                if let Some(idx) = m.extra.get("Output").and_then(Value::as_u64) {
                    self.pause_output(idx as usize)
                } else {
                    self.paused_outputs.fill(true);
                    self.pause()
                }
            }
            IpcMessage::LivelyResumeCmd(m) => {
                let behind = ipc::behind(m);
                if let Some(idx) = m.extra.get("Output").and_then(Value::as_u64) {
                    self.resume_output(idx as usize, behind)
                } else {
                    for (idx, paused) in self.paused_outputs.iter_mut().enumerate() {
                        if !self.closed_outputs.get(idx).copied().unwrap_or(false) {
                            *paused = false;
                            if let Some(target) = self.look.targets.get_mut(idx) {
                                target.active = true;
                            }
                        }
                    }
                    self.resume(behind)?;
                    self.apply_look()
                }
            }
            IpcMessage::LivelyVolumeCmd(m) => {
                self.volume = m.volume;
                self.apply_sound()
            }
            // A reload starts over. The core adds a position to it to seek.
            IpcMessage::LivelyReloadCmd(m) => {
                let position = m.extra.get("Position").and_then(Value::as_f64);
                let relative = m.extra.get("Relative").and_then(Value::as_bool);
                self.seek(position.unwrap_or(0.0), relative.unwrap_or(false))
            }
            IpcMessage::LivelySlider(m) => self.set(&name(&m.name), &m.value.into()),
            IpcMessage::LivelyCheckbox(m) => self.set(&name(&m.name), &m.value.into()),
            IpcMessage::LivelyDropdownScaler(m) => self.set_scaler(WallpaperScaler(m.value)),
            IpcMessage::LivelyButton(m) if m.is_default => {
                self.apply_properties();
                Ok(())
            }
            IpcMessage::LivelyScreenshotCmd(m) => {
                let Some(target) = m.file_path.as_deref().map(Path::new) else {
                    return Ok(());
                };
                let result = self.screenshot(target);
                let file_name = target.file_name().unwrap_or_default().to_string_lossy();
                ipc::send_to_parent(&IpcMessage::LivelyMessageScreenshot(
                    LivelyMessageScreenshot {
                        file_name: Some(file_name.into_owned()),
                        success: result.is_ok(),
                        ..Default::default()
                    },
                ));
                result
            }
            _ => Ok(()),
        }
    }

    fn event(&mut self, event: &Event) -> Result<()> {
        match event {
            Event::Input(ipc::Input::Message(message)) => self.message(message),
            // A window that draws itself does so again.
            Event::Resized if !self.surfaces.is_empty() => {
                let sizes: Vec<_> = self
                    .all_hosts()
                    .enumerate()
                    .map(|(idx, window)| {
                        if self.closed_outputs.get(idx).copied().unwrap_or(false) {
                            (0, 0)
                        } else {
                            window.size()
                        }
                    })
                    .collect();
                let mut resized = false;
                for (idx, (target, size)) in self.look.targets.iter_mut().zip(sizes).enumerate() {
                    if !self.closed_outputs.get(idx).copied().unwrap_or(false)
                        && target.window != size
                    {
                        target.window = size;
                        resized = true;
                    }
                }
                if resized {
                    self.check_screen()?;
                    self.place()
                } else {
                    Ok(())
                }
            }
            // One from before a pause or a seek does not count.
            Event::Tick if !self.paused => {
                if Instant::now() < self.due {
                    return self.host.tick_at(self.due);
                }
                self.next_frame()
            }
            Event::Video(event) => match event {
                VideoEvent::First => {
                    // Without it, the window is black until the graphics card is there.
                    self.shown = self.show_still(false).is_ok();
                    Ok(())
                }
                VideoEvent::Started => {
                    self.shown = true;
                    self.show()?;
                    self.check_screen()?;
                    self.apply_sound()
                }
                VideoEvent::Changed => self.show(),
                VideoEvent::Sought => self.restart_sound(),
                VideoEvent::Round => self.check_screen(),
                VideoEvent::Rests => {
                    if let Content::Video { sound, .. } = &mut self.content {
                        *sound = None;
                    }
                    self.show_still(true)?;
                    window::give_back_memory();
                    Ok(())
                }
                VideoEvent::Failed(_) => Ok(()),
            },
            _ => Ok(()),
        }
    }

    /// Give the compositor the picture of a video that needs no graphics card now. `follows`: it
    /// takes the place of the same picture, so nothing dark may come between them.
    fn show_still(&mut self, follows: bool) -> Result<()> {
        let Content::Video { video, .. } = &self.content else {
            return Ok(());
        };
        if let Some(pictures) = video.still() {
            for (index, picture) in pictures.into_iter().enumerate() {
                if self.closed_outputs.get(index).copied().unwrap_or(false) {
                    continue;
                }
                let (Some(picture), Some(Some(surface))) = (picture, self.surfaces.get_mut(index))
                else {
                    continue;
                };
                let hidden = Hidden::new(&picture)?;
                if follows {
                    hidden.wait();
                }
                surface.show_window(&hidden)?;
                if let Some(slot) = self.hidden.get_mut(index) {
                    *slot = Some(hidden);
                }
            }
        }
        Ok(())
    }

    /// Give the compositor what the video is drawn into.
    fn show(&mut self) -> Result<()> {
        self.show_still(true)?;
        let Content::Video { video, .. } = &self.content else {
            return Ok(());
        };
        let Some(chains) = video.shown().map(|shown| shown.chains) else {
            return Ok(());
        };
        for (index, chain) in chains.into_iter().enumerate() {
            if self.closed_outputs.get(index).copied().unwrap_or(false) {
                continue;
            }
            let (Some(chain), Some(Some(surface))) = (chain, self.surfaces.get_mut(index)) else {
                continue;
            };
            surface.show(&chain)?;
            if let Some(hidden) = self.hidden.get_mut(index).and_then(Option::take) {
                surface.wait();
                drop(hidden);
            }
        }
        Ok(())
    }

    /// A video with a high dynamic range looks different on a screen that has one.
    fn check_screen(&mut self) -> Result<()> {
        let Content::Video { video, .. } = &self.content else {
            return Ok(());
        };
        if video
            .shown()
            .is_some_and(|shown| shown.timeline.kind().hdr.is_some())
        {
            let outputs: Vec<_> = self
                .all_hosts()
                .map(|window| screen(window.hwnd(), self.options.colour_space))
                .collect();
            for (target, output) in self.look.targets.iter_mut().zip(outputs) {
                target.output = output;
            }
            video.look(self.look.clone());
        }
        Ok(())
    }
}

fn playback_error(error: &Error) {
    console(
        ConsoleMessageType::error,
        format!("Media playback failure: {error}"),
    );
}

/// End the process. Other threads still work with the graphics driver and the decoder. Ending
/// them one by one can take seconds and has nothing left to save.
fn leave(code: i32) -> ! {
    // SAFETY: ends this process only.
    unsafe {
        let _ = TerminateProcess(GetCurrentProcess(), code as u32);
    }
    std::process::exit(code)
}

/// Run the player until the core closes it, and end the process.
pub fn run(options: NativeArgs) -> ! {
    window::set_dpi_aware();
    let early = match kind(&options) {
        WallpaperType::picture | WallpaperType::gif => None,
        _ if options.path.contains("://") => None,
        _ => Early::load(&options.path).ok(),
    };
    // SAFETY: initialises COM for this thread, which lives as long as the process.
    let started = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }
        .ok()
        .and_then(|()| {
            let is_picture = kind(&options) == WallpaperType::picture;
            let host =
                HostWindow::composed("MediaPlayer", window::screen_size(), options.windowed)?;
            let mut extras = Vec::new();
            if !is_picture && kind(&options) != WallpaperType::gif && options.outputs > 1 {
                for _ in 1..options.outputs {
                    extras.push(HostWindow::composed_extra(
                        "MediaPlayer",
                        window::screen_size(),
                        options.windowed,
                        host.queue(),
                    )?);
                }
            }
            Ok((host, extras))
        });
    let (host, extras) = match started {
        Ok(windows) => windows,
        Err(error) => {
            console(
                ConsoleMessageType::error,
                format!("Initialization failed: {error}"),
            );
            leave(launch::EXIT_FAILURE);
        }
    };
    host.show();
    ipc::send_to_parent(&ipc::hwnd(host.hwnd().0 as isize));
    for extra in &extras {
        extra.show();
        ipc::send_to_parent(&ipc::hwnd(extra.hwnd().0 as isize));
    }
    host.queue().read_stdin();

    let path = Path::new(&options.path);
    let mut code = 0;
    let mut announced = false;
    let mut player = Player::new(&host, &extras, &options, early)
        .inspect_err(|error| report_load_error(path, &error.to_string()))
        .ok();
    if let Some(player) = &player
        && !matches!(player.content, Content::Video { .. })
    {
        announced = true;
        ipc::send_to_parent(&ipc::loaded(true));
    }
    host.run(|event| {
        let Some(player) = player.as_mut() else {
            return common(&event);
        };
        if let Event::Video(VideoEvent::Failed(code_of_error)) = &event {
            let result = ::windows::core::HRESULT(*code_of_error);
            let detail = if result == video::SUBTITLES {
                "It has subtitles, which are left to mpv.".into()
            } else {
                Error::from_hresult(result).to_string()
            };
            if announced {
                // It has played before, so a new start can help. The core sees to that.
                console(
                    ConsoleMessageType::error,
                    format!("Media playback failure: {detail}"),
                );
                code = launch::EXIT_FAILURE;
                return false;
            }
            report_load_error(path, &detail);
            return true;
        }
        if let Event::Input(ipc::Input::Message(msg)) = &event
            && let IpcMessage::LivelyCloseCmd(m) = msg.as_ref()
            && let Some(idx) = m.extra.get("Output").and_then(Value::as_u64)
        {
            return match player.close_output(idx as usize) {
                Ok(all_closed) => !all_closed,
                Err(error) => {
                    playback_error(&error);
                    false
                }
            };
        }
        let result = player.event(&event);
        if let Err(error) = &result {
            playback_error(error);
        }
        if player.shown && !announced {
            announced = true;
            ipc::send_to_parent(&ipc::loaded(result.is_ok()));
        }
        common(&event)
    });
    if options.verbose_log
        && let Some(Player {
            content: Content::Video { video, sound },
            ..
        }) = &player
    {
        let [shown, dropped] = video.counts();
        console(
            ConsoleMessageType::log,
            format!("Frames shown: {shown}, dropped: {dropped}"),
        );
        if let Some(ahead) = sound.as_ref().and_then(Sound::ahead) {
            let ahead = ahead as f64 / 10_000.0;
            console(
                ConsoleMessageType::log,
                format!("Sound ahead of the picture: {ahead:.1} ms"),
            );
        }
    }
    // Before the window and the video are taken apart, which can wait for the driver as well.
    // SAFETY: the windows of this thread.
    unsafe {
        let _ = ShowWindow(host.hwnd(), SW_HIDE);
        for extra in &extras {
            let _ = ShowWindow(extra.hwnd(), SW_HIDE);
        }
    }
    lively_common::platform::orphan::finish();
    leave(code)
}

#[cfg(test)]
mod tests {
    use super::*;
    use ::windows::Win32::Graphics::Direct3D11::ID3D11VideoDevice;

    /// So the tests with `LIVELY_PLAYER_GRAPHICS=software` stand for a card that cannot decode.
    #[test]
    fn the_software_device_has_no_decoders() {
        assert!(device(false).unwrap().cast::<ID3D11VideoDevice>().is_err());
    }

    #[test]
    fn every_device_can_run_the_shader() {
        for video in [false, true] {
            // SAFETY: a live device.
            let level = unsafe { device(video).unwrap().GetFeatureLevel() };
            assert!(level.0 >= D3D_FEATURE_LEVEL_10_0.0, "{level:?}");
        }
    }
}
