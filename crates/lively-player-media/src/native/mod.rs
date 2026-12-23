//! The app's own player for videos, animated pictures and pictures. The desktop compositor
//! shows what it makes; between two frames of an animation, and while a picture is shown,
//! nothing runs.

mod colour;
mod engine;
mod foreign;
mod gif;
mod hdr;
mod sound;
mod source;
mod surface;
mod ticker;
mod video;

use crate::args::NativeArgs;
use crate::window::{Event, HostWindow, SoundAction};
use crate::wmf::{MediaFoundation, common, console, report_load_error, scaler_of};
use crate::{geometry, ipc, launch, picture, window};
use colour::{BT709, Colour};
use foreign::Foreign;
use gif::Gif;
use lively_models::{
    ConsoleMessageType, ControlModel, IpcMessage, LivelyMessageScreenshot, LivelyProperties,
    WallpaperScaler, WallpaperType,
};
use serde_json::Value;
use sound::{Start, Worker as SoundWorker};
use std::path::Path;
use std::time::{Duration, Instant};
use surface::{Filter, Surface};
use ticker::Ticker;
use video::Video;
use windows::Win32::Foundation::HMODULE;
use windows::Win32::Graphics::Direct3D::{D3D_DRIVER_TYPE_HARDWARE, D3D_DRIVER_TYPE_WARP};
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Graphics::Dxgi::Common::DXGI_COLOR_SPACE_RGB_FULL_G2084_NONE_P2020;
use windows::Win32::Graphics::Dxgi::{CreateDXGIFactory1, IDXGIFactory1, IDXGIOutput6};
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

/// Whether Windows uses a screen in HDR mode now.
fn hdr_screen() -> bool {
    // SAFETY: plain queries; the interfaces live through each of them.
    unsafe {
        let Ok(factory) = CreateDXGIFactory1::<IDXGIFactory1>() else {
            return false;
        };
        (0..)
            .map_while(|number| factory.EnumAdapters1(number).ok())
            .flat_map(|adapter| (0..).map_while(move |number| adapter.EnumOutputs(number).ok()))
            .filter_map(|output| output.cast::<IDXGIOutput6>().ok()?.GetDesc1().ok())
            .any(|screen| screen.ColorSpace == DXGI_COLOR_SPACE_RGB_FULL_G2084_NONE_P2020)
    }
}

fn open(
    device: &ID3D11Device,
    host: &HostWindow,
    options: &NativeArgs,
    foreign: bool,
) -> Result<Video> {
    // For the tests, which have no other file that both can open.
    let foreign = foreign
        || cfg!(debug_assertions)
            && std::env::var_os("LIVELY_FFMPEG_ALWAYS").is_some_and(|v| !v.is_empty());
    let hardware = options.hardware_decoding;
    Video::new(device, host.queue(), &options.path, hardware, foreign)
}

/// How often a seek that ends without a picture starts again.
const SEEK_TRIES: u32 = 10;

/// Seeks of a video, one after the other.
#[derive(Debug, Default)]
struct Seeks {
    /// The engine has shown its first picture and is not on its way to another place.
    idle: bool,
    /// Where the last seek goes, until it is there.
    target: Option<i64>,
    /// The engine does not know the target yet.
    waiting: bool,
    /// How often the engine has ended this seek without a picture.
    missed: u32,
}

impl Seeks {
    /// Take a new target. Returns whether the engine can go there now.
    fn go(&mut self, target: i64) -> bool {
        self.target = Some(target);
        self.missed = 0;
        self.waiting = !std::mem::take(&mut self.idle);
        !self.waiting
    }

    /// The engine has ended what it did, perhaps without a picture. Returns where it has to go
    /// next.
    fn arrived(&mut self, picture: bool) -> Option<i64> {
        let waiting = std::mem::take(&mut self.waiting);
        let again = !waiting && !picture && self.missed < SEEK_TRIES;
        if again {
            self.missed += 1;
        }
        if !waiting && !again {
            self.target = None;
        }
        self.idle = self.target.is_none();
        self.target
    }
    /// A new engine takes over and starts from the beginning.
    fn restart(&mut self) {
        self.idle = false;
        self.waiting = self.target.is_some();
    }
}

enum Content {
    Video {
        video: Video,
        sound: Option<SoundWorker>,
    },
    Animation(Gif),
    Picture,
}

struct Player<'a> {
    host: &'a HostWindow,
    options: &'a NativeArgs,
    path: &'a Path,
    device: ID3D11Device,
    /// FFmpeg decodes the video.
    foreign: bool,
    surface: Surface,
    content: Content,
    ticker: Ticker,
    scaler: WallpaperScaler,
    colour: Colour,
    speed: f64,
    volume: i32,
    mute: bool,
    paused: bool,
    /// How long sound has taken to start so far.
    sound_delay: Duration,
    size: (i32, i32),
    /// The first picture is there.
    shown: bool,
    seeks: Seeks,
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
            Some(Content::Animation(Gif::open(path)?))
        } else if kind == WallpaperType::picture {
            Some(Content::Picture)
        } else {
            None
        };
        let device = device(content.is_none())?;
        let mut foreign = false;
        let content = match content {
            Some(content) => content,
            None => Content::Video {
                video: open(&device, host, options, false).or_else(|error| {
                    foreign = true;
                    // The first error tells more if FFmpeg is not there or fails too.
                    open(&device, host, options, true).map_err(|_| error)
                })?,
                sound: None,
            },
        };
        let mut player = Self {
            host,
            options,
            path,
            surface: Surface::new(&device, host.hwnd())?,
            device,
            foreign,
            content,
            ticker: Ticker::new(host.queue()),
            scaler: scaler_of(options.stretch),
            colour: Colour::default(),
            speed: 1.0,
            volume: options.volume,
            mute: false,
            paused: false,
            sound_delay: Duration::ZERO,
            size: host.size(),
            shown: false,
            seeks: Seeks::default(),
            due: Instant::now(),
        };
        player.apply_volume()?;
        player.apply_properties();
        player.start()?;
        Ok(player)
    }

    fn start(&mut self) -> Result<()> {
        match &mut self.content {
            Content::Video { video, .. } => video.pause(false),
            Content::Animation(_) => self.next_frame(),
            Content::Picture => self.place(),
        }
    }

    fn apply_volume(&mut self) -> Result<()> {
        let volume = self.audible();
        match &self.content {
            Content::Video { video, .. } if video.separate_sound().is_none() => {
                video.volume(volume)
            }
            Content::Video {
                sound: Some(sound), ..
            } if volume > 0 && sound.active() => {
                sound.volume(volume);
                Ok(())
            }
            _ => self.start_sound(0),
        }
    }

    fn audible(&self) -> i32 {
        if self.mute { 0 } else { self.volume }
    }

    /// Start the sound of a video where the picture is, or end it if it cannot be heard.
    fn start_sound(&mut self, attempt: u32) -> Result<()> {
        let volume = self.audible();
        let Content::Video { video, sound } = &mut self.content else {
            return Ok(());
        };
        if let Some(sound) = sound {
            self.ticker.cancel();
            sound.stop();
        }
        if let Some(timeline) = video.separate_sound()
            && self.shown
            && !self.paused
            && volume > 0
        {
            let position = video.position()?;
            sound
                .get_or_insert_with(|| SoundWorker::new(self.host.queue()))
                .start(Start {
                    timeline: timeline.clone(),
                    position,
                    speed: self.speed,
                    volume,
                    attempt,
                    delay: self.sound_delay,
                });
        }
        Ok(())
    }

    /// Windows could take the file apart but not decode it. Returns whether FFmpeg can.
    fn try_foreign(&mut self) -> bool {
        let Content::Video { video, .. } = &mut self.content else {
            return false;
        };
        if std::mem::replace(&mut self.foreign, true) {
            return false;
        }
        match open(&self.device, self.host, self.options, true) {
            Ok(other) => {
                *video = other;
                self.seeks.restart();
                self.apply_volume()
                    .and_then(|()| match &self.content {
                        Content::Video { video, .. } => {
                            video.speed(self.speed)?;
                            video.pause(self.paused)
                        }
                        _ => Ok(()),
                    })
                    .is_ok()
            }
            Err(_) => false,
        }
    }

    /// Windows cannot decode the sound. The picture goes on in any case.
    fn try_foreign_sound(&mut self) -> Result<()> {
        if let Content::Video { video, .. } = &self.content
            && let Some(timeline) = video.separate_sound()
            && let Ok(media) = Foreign::open(&self.options.path, None)
            && timeline.replace_sound(Box::new(media))
        {
            return self.start_sound(0);
        }
        console(ConsoleMessageType::error, "The sound cannot be played.");
        Ok(())
    }

    /// Let the sound follow an event of its own. A failure ends the sound, not the picture.
    fn follow(&mut self, ready: bool) -> Result<()> {
        let Content::Video {
            video,
            sound: Some(sound),
        } = &mut self.content
        else {
            return Ok(());
        };
        if sound.active() {
            sound.sync(video.position()?, ready);
        }
        Ok(())
    }

    fn current_sound(&self, generation: u64) -> bool {
        matches!(
            &self.content,
            Content::Video { sound: Some(sound), .. } if sound.current(generation)
        )
    }

    fn sound_progress(&mut self, next: &std::result::Result<SoundAction, i32>) -> Result<()> {
        match next {
            Ok(SoundAction::Nothing) => Ok(()),
            Ok(SoundAction::Schedule { at, delay }) => {
                if let Some(delay) = delay {
                    self.sound_delay = *delay;
                }
                self.ticker.at(*at);
                Ok(())
            }
            Ok(SoundAction::Again { attempt, delay }) => {
                self.sound_delay = *delay;
                self.start_sound(*attempt)
            }
            Err(code) => Err(windows::core::HRESULT(*code).into()),
        }
    }

    fn apply_colour(&mut self) -> Result<()> {
        let (luma, hdr) = match &self.content {
            Content::Video { video, .. } => (video.luma(), video.hdr()),
            _ => (BT709, None),
        };
        self.surface.colour(&self.colour, luma, hdr)
    }

    /// Lay the picture out for the window as it is now.
    fn place(&mut self) -> Result<()> {
        match &self.content {
            // The engine's own border is dark grey, so it only gets the size of the picture.
            Content::Video { video, .. } if self.shown => {
                let Some(placed) = video.place(self.scaler, self.size)? else {
                    return Ok(());
                };
                let whole = (placed.area.width, placed.area.height) == self.size;
                self.surface.black((!whole).then_some(self.size))?;
                self.surface.place(
                    placed.scale,
                    (placed.area.x as f32, placed.area.y as f32),
                    placed.filter,
                )
            }
            Content::Video { .. } => Ok(()),
            Content::Animation(gif) => {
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
                self.surface.place(scale, offset, Filter::Nearest)
            }
            Content::Picture => {
                let bitmap = picture::render(self.path, self.scaler, self.size, BACKGROUND)?;
                self.surface.draw(&bitmap)
            }
        }
    }

    /// Show the next frame of an animation and ask to be called for the one after it.
    fn next_frame(&mut self) -> Result<()> {
        let Content::Animation(gif) = &mut self.content else {
            return Ok(());
        };
        let delay = gif.advance()?;
        self.surface.draw(gif.canvas())?;
        if gif.is_animated() && !self.paused {
            let now = Instant::now();
            let delay = delay.div_f64(self.speed);
            // After a stop the clock starts again instead of catching up.
            self.due = (self.due + delay).max(now);
            self.ticker.at(self.due);
        }
        Ok(())
    }

    fn pause(&mut self, paused: bool) -> Result<()> {
        if paused == self.paused {
            return Ok(());
        }
        self.paused = paused;
        match &self.content {
            Content::Video { video, .. } => {
                video.pause(paused)?;
                self.start_sound(0)
            }
            Content::Animation(_) => {
                if paused {
                    self.ticker.cancel();
                } else {
                    self.due = Instant::now();
                    self.ticker.at(self.due);
                }
                Ok(())
            }
            Content::Picture => Ok(()),
        }
    }

    /// Seek by percent. Pictures ignore it.
    fn seek(&mut self, percent: f64, relative: bool) -> Result<()> {
        let share = percent / 100.0;
        match &mut self.content {
            Content::Video { video, .. } => {
                let from = match (relative, self.seeks.target) {
                    (false, _) => 0,
                    (true, Some(target)) => target,
                    (true, None) => video.position()?,
                };
                match video.target(share, from)? {
                    Some(target) if self.seeks.go(target) => {
                        video.seek(target)?;
                        self.start_sound(0)
                    }
                    _ => Ok(()),
                }
            }
            Content::Animation(gif) => {
                let from = if relative { gif.position() } else { 0.0 };
                let delay = gif.seek(from + share)?;
                self.surface.draw(gif.canvas())?;
                if gif.is_animated() && !self.paused {
                    self.due = Instant::now() + delay.div_f64(self.speed);
                    self.ticker.at(self.due);
                }
                Ok(())
            }
            Content::Picture => Ok(()),
        }
    }

    /// The engine is free again: go on to a place that was asked for meanwhile.
    fn next_seek(&mut self) -> Result<()> {
        let Content::Video { video, .. } = &self.content else {
            return Ok(());
        };
        // While it plays, the next picture comes by itself.
        let picture = !self.paused || video.has_picture();
        if let Some(target) = self.seeks.arrived(picture) {
            video.seek(target)?;
            self.start_sound(0)?;
        }
        Ok(())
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
                    Content::Video { video, .. } => {
                        video.speed(self.speed)?;
                        self.start_sound(0)
                    }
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
        let (mut bitmap, luma) = match &self.content {
            Content::Video { video, .. } => (video.picture()?, video.luma()),
            Content::Animation(_) => {
                return picture::save_first_frame_jpeg(self.path, &target, SCREENSHOT_WIDTH);
            }
            Content::Picture => {
                let size = picture::size(self.path)?;
                let whole = WallpaperScaler::none;
                (picture::render(self.path, whole, size, BACKGROUND)?, BT709)
            }
        };
        self.colour.apply(luma, &mut bitmap.pixels);
        if let Content::Video { video, .. } = &self.content
            && let Some(hdr) = video.hdr()
        {
            hdr.apply(&mut bitmap.pixels);
        }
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
            Event::Tick(number) if self.ticker.is_current(*number) => match &self.content {
                Content::Animation(_) => self.next_frame(),
                _ => self.follow(false),
            },
            Event::Sound { generation, event } if self.current_sound(*generation) => {
                if MF_MEDIA_ENGINE_EVENT(*event) == MF_MEDIA_ENGINE_EVENT_ERROR {
                    return self.try_foreign_sound();
                }
                self.follow(true)
            }
            Event::SoundProgress { generation, next } if self.current_sound(*generation) => {
                self.sound_progress(next)
            }
            Event::Engine { event, .. } => match MF_MEDIA_ENGINE_EVENT(*event) {
                MF_MEDIA_ENGINE_EVENT_FIRSTFRAMEREADY | MF_MEDIA_ENGINE_EVENT_FORMATCHANGE => {
                    let first = !std::mem::replace(&mut self.shown, true);
                    self.place()?;
                    if let Content::Video { video, .. } = &self.content {
                        video.show(&self.surface)?;
                    }
                    if first {
                        // Only the file tells how its colours have to be treated.
                        self.apply_colour()?;
                        self.apply_volume()?;
                    }
                    if MF_MEDIA_ENGINE_EVENT(*event) == MF_MEDIA_ENGINE_EVENT_FIRSTFRAMEREADY {
                        return self.next_seek();
                    }
                    Ok(())
                }
                MF_MEDIA_ENGINE_EVENT_SEEKED => self.next_seek(),
                _ => Ok(()),
            },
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
            HostWindow::composed("MediaPlayer", window::screen_size(), options.windowed)
                .map(|h| (platform, h))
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
        .ok()
        .filter(|player| {
            let refused = options.hdr_by_mpv
                && matches!(&player.content, Content::Video { video, .. } if video.better_in_mpv(hdr_screen));
            if refused {
                console(ConsoleMessageType::error, "This HDR video is left to mpv.");
                ipc::send_to_parent(&ipc::loaded(false));
            }
            !refused
        });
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
            if !player.try_foreign() {
                report_load_error(path, &detail);
            }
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
            content: Content::Video { video, sound },
            ..
        }) = &player
    {
        let (shown, dropped) = video.counts();
        console(
            ConsoleMessageType::log,
            format!("Frames shown: {shown}, dropped: {dropped}"),
        );
        if let (Some(sound), Ok(position)) = (sound, video.position())
            && let Some(ahead) = sound.offset(position)
        {
            let ahead = ahead as f64 / 10_000.0;
            console(
                ConsoleMessageType::log,
                format!("Sound ahead of the picture: {ahead:.1} ms"),
            );
        }
    }
    code
}

#[cfg(test)]
mod tests {
    use super::{SEEK_TRIES, Seeks};

    #[test]
    fn seeks_wait_for_the_engine_and_only_the_last_one_counts() {
        let mut seeks = Seeks::default();
        // Before the first picture nothing goes to the engine.
        assert!(!seeks.go(10));
        assert!(!seeks.go(20));
        assert_eq!(seeks.arrived(true), Some(20));
        // While it is on its way, the next one waits.
        assert!(!seeks.go(30));
        assert_eq!(seeks.arrived(true), Some(30));
        assert_eq!(seeks.arrived(true), None);
        assert_eq!(seeks.target, None);
        assert!(seeks.go(40));
        // Another decoder takes over before it was there.
        seeks.restart();
        assert_eq!(seeks.arrived(true), Some(40));
        assert_eq!(seeks.arrived(true), None);
        assert!(seeks.idle);
    }

    #[test]
    fn a_seek_without_a_picture_starts_again_but_not_for_ever() {
        let mut seeks = Seeks::default();
        assert_eq!(seeks.arrived(false), None);
        assert!(seeks.go(10));
        assert_eq!(seeks.arrived(false), Some(10));
        // A newer target replaces the one that was missed.
        assert!(!seeks.go(20));
        assert_eq!(seeks.arrived(false), Some(20));
        for _ in 0..SEEK_TRIES {
            assert_eq!(seeks.arrived(false), Some(20));
        }
        assert_eq!(seeks.arrived(false), None);
        assert!(seeks.idle);
    }
}
