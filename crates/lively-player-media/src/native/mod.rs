//! The app's own player for videos, animated pictures and pictures. The desktop compositor
//! shows what it makes; between two frames of an animation, and while a picture is shown,
//! nothing runs.

mod colour;
mod gif;
mod source;
mod surface;
mod video;

use crate::args::NativeArgs;
use crate::window::{Event, HostWindow};
use crate::wmf::{MediaFoundation, common, console, report_load_error, scaler_of};
use crate::{geometry, ipc, launch, picture, window};
use colour::Colour;
use gif::{Gif, Ticker};
use lively_models::{
    ConsoleMessageType, ControlModel, IpcMessage, LivelyMessageScreenshot, LivelyProperties,
    WallpaperScaler, WallpaperType,
};
use serde_json::Value;
use std::path::{Path, PathBuf};
use std::time::Instant;
use surface::Surface;
use video::Video;
use windows::Win32::Foundation::HMODULE;
use windows::Win32::Graphics::Direct3D::{D3D_DRIVER_TYPE_HARDWARE, D3D_DRIVER_TYPE_WARP};
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Media::MediaFoundation::*;
use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx};
use windows::core::{Interface, Result};

/// mpv fills what the picture leaves free with black.
const BACKGROUND: [u8; 3] = [0; 3];
/// Narrower animations are enlarged to this width in a screenshot, as upstream does.
const SCREENSHOT_WIDTH: i32 = 1920;

/// Pictures only have to reach the compositor. The software device does that with less memory
/// than a graphics driver takes, and starts and ends faster.
fn device(video: bool) -> Result<ID3D11Device> {
    let hardware = (D3D_DRIVER_TYPE_HARDWARE, D3D11_CREATE_DEVICE_VIDEO_SUPPORT);
    let software = (D3D_DRIVER_TYPE_WARP, D3D11_CREATE_DEVICE_FLAG(0));
    let mut last = windows::core::Error::empty();
    for (driver, flags) in [hardware, software] {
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
                None,
                D3D11_SDK_VERSION,
                Some(&mut device),
                None,
                None,
            )
        };
        match (created, device) {
            (Ok(()), Some(device)) => {
                // SAFETY: the engine uses the device from its own threads.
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

enum Content {
    Video(Video),
    Animation { gif: Gif, ticker: Ticker },
    Picture,
}

struct Player<'a> {
    host: &'a HostWindow,
    path: &'a Path,
    property: Option<PathBuf>,
    surface: Surface,
    content: Content,
    scaler: WallpaperScaler,
    colour: Colour,
    speed: f64,
    volume: i32,
    mute: bool,
    paused: bool,
    size: (i32, i32),
    /// The first picture is there.
    shown: bool,
    /// When the next frame of an animation is due.
    due: Instant,
}

impl<'a> Player<'a> {
    fn new(host: &'a HostWindow, options: &'a NativeArgs) -> Result<Self> {
        let path = Path::new(&options.path);
        let kind = lively_common::file_util::file_type(path);
        let content = if options.path.contains("://") {
            None
        } else if kind == WallpaperType::gif {
            Some(Content::Animation {
                gif: Gif::open(path)?,
                ticker: Ticker::new(host.queue()),
            })
        } else if kind == WallpaperType::picture {
            Some(Content::Picture)
        } else {
            None
        };
        let device = device(content.is_none())?;
        let content = match content {
            Some(content) => content,
            None => Content::Video(Video::new(
                &device,
                host.queue(),
                &options.path,
                options.hardware_decoding,
                options.volume > 0,
            )?),
        };
        let mut player = Self {
            host,
            path,
            property: options.property.clone(),
            surface: Surface::new(&device, host.hwnd())?,
            content,
            scaler: scaler_of(options.stretch),
            colour: Colour::default(),
            speed: 1.0,
            volume: options.volume,
            mute: false,
            paused: false,
            size: host.size(),
            shown: false,
            due: Instant::now(),
        };
        player.apply_volume()?;
        player.apply_properties();
        player.start()?;
        Ok(player)
    }

    fn start(&mut self) -> Result<()> {
        match &mut self.content {
            Content::Video(video) => video.pause(false),
            Content::Animation { .. } => self.next_frame(),
            Content::Picture => self.place(),
        }
    }

    fn apply_volume(&mut self) -> Result<()> {
        let volume = if self.mute { 0 } else { self.volume };
        match &mut self.content {
            Content::Video(video) => video.volume(volume),
            _ => Ok(()),
        }
    }

    fn apply_colour(&self) -> Result<()> {
        let luma = match &self.content {
            Content::Video(video) => Some(video.luma()),
            _ => None,
        };
        self.surface.colour(&self.colour, luma)
    }

    /// Lay the picture out for the window as it is now.
    fn place(&mut self) -> Result<()> {
        match &self.content {
            // The engine's own border is dark grey, so it only gets the size of the picture.
            Content::Video(video) if self.shown => {
                let Some((area, scale)) = video.place(self.scaler, self.size)? else {
                    return Ok(());
                };
                let whole = (area.width, area.height) == self.size;
                self.surface.black((!whole).then_some(self.size))?;
                self.surface
                    .place(scale, (area.x as f32, area.y as f32), false)
            }
            Content::Video(_) => Ok(()),
            Content::Animation { gif, .. } => {
                let Some(layout) = geometry::layout(self.scaler, gif.size(), self.size) else {
                    return Ok(());
                };
                let (source, target) = (layout.source, layout.target);
                let scale = (
                    target.width as f32 / source.width as f32,
                    target.height as f32 / source.height as f32,
                );
                let offset = (
                    target.x as f32 - source.x as f32 * scale.0,
                    target.y as f32 - source.y as f32 * scale.1,
                );
                self.surface.black(Some(self.size))?;
                self.surface.place(scale, offset, true)
            }
            Content::Picture => {
                let bitmap = picture::render(self.path, self.scaler, self.size, BACKGROUND)?;
                self.surface.draw(&bitmap)
            }
        }
    }

    /// Show the next frame of an animation and ask to be called for the one after it.
    fn next_frame(&mut self) -> Result<()> {
        let Content::Animation { gif, ticker } = &mut self.content else {
            return Ok(());
        };
        let delay = gif.advance()?;
        self.surface.draw(gif.canvas())?;
        if gif.is_animated() && !self.paused {
            let now = Instant::now();
            let delay = delay.div_f64(self.speed);
            // After a stop the clock starts again instead of catching up.
            self.due = (self.due + delay).max(now);
            ticker.at(self.due);
        }
        Ok(())
    }

    fn pause(&mut self, paused: bool) -> Result<()> {
        if paused == self.paused {
            return Ok(());
        }
        self.paused = paused;
        match &mut self.content {
            Content::Video(video) => video.pause(paused),
            Content::Animation { ticker, .. } if paused => {
                ticker.cancel();
                Ok(())
            }
            Content::Animation { ticker, .. } => {
                self.due = Instant::now();
                ticker.at(self.due);
                Ok(())
            }
            Content::Picture => Ok(()),
        }
    }

    /// Seek by percent. Pictures ignore it.
    fn seek(&mut self, percent: f64, relative: bool) -> Result<()> {
        let share = percent / 100.0;
        match &mut self.content {
            Content::Video(video) => video.seek(share, relative),
            Content::Animation { gif, ticker } => {
                let from = if relative { gif.position() } else { 0.0 };
                let delay = gif.seek(from + share)?;
                self.surface.draw(gif.canvas())?;
                if gif.is_animated() && !self.paused {
                    self.due = Instant::now() + delay.div_f64(self.speed);
                    ticker.at(self.due);
                }
                Ok(())
            }
            Content::Picture => Ok(()),
        }
    }

    fn set_scaler(&mut self, scaler: WallpaperScaler) -> Result<()> {
        if !(0..=3).contains(&scaler.0) {
            return Ok(());
        }
        self.scaler = scaler;
        self.place()
    }

    /// Set a property of the wallpaper by its name in mpv.
    fn set(&mut self, name: &str, value: &Value) -> Result<()> {
        let number = value.as_f64();
        match (name, number, value.as_bool()) {
            ("mute", _, Some(mute)) => {
                self.mute = mute;
                self.apply_volume()
            }
            ("pause", _, Some(paused)) => self.pause(paused),
            ("volume", Some(volume), _) => {
                self.volume = volume as i32;
                self.apply_volume()
            }
            ("speed", Some(speed), _) if speed > 0.0 => {
                self.speed = speed.clamp(0.01, 100.0);
                match &self.content {
                    Content::Video(video) => video.speed(self.speed),
                    _ => Ok(()),
                }
            }
            (name, Some(value), _) if self.colour.set(name, value) => self.apply_colour(),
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
        let Some(path) = self.property.clone().filter(|path| path.is_file()) else {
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
        let (mut bitmap, luma) = match &self.content {
            Content::Video(video) => (video.picture()?, Some(video.luma())),
            Content::Animation { .. } => {
                return picture::save_first_frame_jpeg(self.path, &target, SCREENSHOT_WIDTH);
            }
            Content::Picture => {
                let size = picture::size(self.path)?;
                let whole = WallpaperScaler::none;
                (picture::render(self.path, whole, size, BACKGROUND)?, None)
            }
        };
        self.colour.apply(luma, &mut bitmap.pixels);
        bitmap.save_jpeg(&target)
    }

    fn message(&mut self, message: &IpcMessage) -> Result<()> {
        let name = |name: &Option<String>| name.clone().unwrap_or_default();
        match message {
            IpcMessage::LivelySuspendCmd(_) => self.pause(true),
            IpcMessage::LivelyResumeCmd(_) => self.pause(false),
            IpcMessage::LivelyVolumeCmd(m) => {
                self.volume = m.volume;
                self.apply_volume()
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
            Event::Resized if self.host.size() != self.size => {
                self.size = self.host.size();
                self.place()
            }
            Event::Tick(number) => match &self.content {
                Content::Animation { ticker, .. } if ticker.is_current(*number) => {
                    self.next_frame()
                }
                _ => Ok(()),
            },
            Event::Engine { event, .. } => {
                let Content::Video(video) = &self.content else {
                    return Ok(());
                };
                match MF_MEDIA_ENGINE_EVENT(*event) {
                    MF_MEDIA_ENGINE_EVENT_FIRSTFRAMEREADY | MF_MEDIA_ENGINE_EVENT_FORMATCHANGE => {
                        self.shown = true;
                        video.show(&self.surface)?;
                        self.place()
                    }
                    _ => Ok(()),
                }
            }
            _ => Ok(()),
        }
    }
}

fn playback_error(error: &windows::core::Error) {
    console(
        ConsoleMessageType::error,
        format!("Media playback failure: {error}"),
    );
}

/// Run the player until the core closes it. Returns the exit code.
pub fn run(options: NativeArgs) -> i32 {
    window::set_dpi_aware();
    // SAFETY: initialises COM for this thread, which lives as long as the process.
    let started = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }
        .ok()
        .and_then(|()| MediaFoundation::start())
        .and_then(|platform| {
            HostWindow::composed("MediaPlayer", window::screen_size()).map(|h| (platform, h))
        });
    let (_platform, host) = match started {
        Ok(started) => started,
        Err(error) => {
            console(
                ConsoleMessageType::error,
                format!("Initialization failed: {error}"),
            );
            return launch::EXIT_FAILURE;
        }
    };
    host.show();
    ipc::send_to_parent(&ipc::hwnd(host.hwnd().0 as isize));
    host.queue().read_stdin();

    let path = Path::new(&options.path);
    let mut code = 0;
    let mut announced = false;
    let mut player = Player::new(&host, &options)
        .inspect_err(|error| report_load_error(path, &error.to_string()))
        .ok();
    if let Some(player) = &player
        && !matches!(player.content, Content::Video(_))
    {
        announced = true;
        ipc::send_to_parent(&ipc::loaded(true));
    }
    host.run(|event| {
        let Some(player) = player.as_mut() else {
            return common(&event);
        };
        if let Event::Engine { event, error, kind } = &event
            && MF_MEDIA_ENGINE_EVENT(*event) == MF_MEDIA_ENGINE_EVENT_ERROR
        {
            let detail = format!("{kind}, 0x{error:08x}");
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
            content: Content::Video(video),
            ..
        }) = &player
    {
        let (shown, dropped) = video.counts();
        console(
            ConsoleMessageType::log,
            format!("Frames shown: {shown}, dropped: {dropped}"),
        );
    }
    code
}
