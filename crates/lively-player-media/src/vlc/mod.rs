//! The libVLC player (`Lively.Player.Vlc`). libVLC is not shipped: it is loaded
//! from the plugin directory at run time.

pub mod ffi;
pub mod properties;
mod snapshot;

use crate::args::VlcArgs;
use crate::window::{Event, HostWindow, Queue};
use crate::{ipc, launch, window};
use ffi::{EventData, LibVlc};
use lively_models::{AppTheme, ConsoleMessageType, IpcMessage, LivelyProperties, WallpaperScaler};
use properties::Action;
use serde_json::{Value, json};
use std::ffi::{CString, c_char, c_void};
use std::path::{Path, PathBuf};
use std::time::Duration;
use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx};

const DARK: [u8; 3] = [30, 30, 30];
const LIGHT: [u8; 3] = [240, 240, 240];

/// `libvlc_video_adjust_option_t`.
const ADJUST_ENABLE: u32 = 0;
const ADJUST_CONTRAST: u32 = 1;
const ADJUST_BRIGHTNESS: u32 = 2;
const ADJUST_HUE: u32 = 3;
const ADJUST_SATURATION: u32 = 4;

/// Upstream's instance options, written as options rather than bare words.
const INSTANCE_ARGUMENTS: [&std::ffi::CStr; 6] = [
    c"--no-disable-screensaver",
    c"--no-stats",
    c"--no-osd",
    c"--no-spu",
    c"--no-sub-autodetect-file",
    c"--no-snapshot-preview",
];

fn console(category: ConsoleMessageType, text: impl Into<String>) {
    ipc::send_to_parent(&ipc::console(category, text));
}

/// Where to look for `libvlc.dll`: the given directory, or else the working and
/// executable directories. Each is also tried with the NuGet package's
/// `libvlc/win-x64` layout, which upstream's plugin folder has.
pub fn library_directories(
    given: Option<&Path>,
    working: Option<&Path>,
    executable: Option<&Path>,
) -> Vec<PathBuf> {
    let roots: Vec<&Path> = match given {
        Some(given) => vec![given],
        None => working.into_iter().chain(executable).collect(),
    };
    roots
        .into_iter()
        .flat_map(|root| [root.to_owned(), root.join("libvlc").join("win-x64")])
        .collect()
}

fn find_library(options: &VlcArgs) -> Result<PathBuf, String> {
    let working = std::env::current_dir().ok();
    let executable = std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(Path::to_owned));
    let candidates = library_directories(
        options.libvlc_dir.as_deref(),
        working.as_deref(),
        executable.as_deref(),
    );
    candidates
        .iter()
        .find(|d| d.join("libvlc.dll").is_file())
        .cloned()
        .ok_or_else(|| {
            let searched: Vec<_> = candidates.iter().map(|d| d.display().to_string()).collect();
            format!("libvlc.dll not found in {}", searched.join(", "))
        })
}

unsafe extern "C" fn on_event(event: *const EventData, data: *mut c_void) {
    // SAFETY: libVLC passes a valid event, and `data` is the boxed `Queue` that
    // lives until the events are detached.
    let (kind, queue) = unsafe { ((*event).kind, &*(data as *const Queue)) };
    match kind {
        ffi::EVENT_PLAYING => queue.push(Event::VlcPlaying),
        // SAFETY: For Vout, the union begins with an integer `new_count`.
        ffi::EVENT_VOUT if unsafe { (*event).video_outputs } > 0 => {
            queue.push(Event::VlcVideoReady)
        }
        ffi::EVENT_END_REACHED => queue.push(Event::VlcEnded),
        ffi::EVENT_ENCOUNTERED_ERROR => queue.push(Event::VlcError),
        _ => {}
    }
}

const EVENTS: [i32; 4] = [
    ffi::EVENT_PLAYING,
    ffi::EVENT_END_REACHED,
    ffi::EVENT_ENCOUNTERED_ERROR,
    ffi::EVENT_VOUT,
];

/// One instance, media and media player, released in reverse order.
struct Session {
    library: LibVlc,
    instance: *mut c_void,
    media: *mut c_void,
    player: *mut c_void,
    events: Option<(*mut c_void, Box<Queue>)>,
    hardware_decoding: bool,
    scaler: WallpaperScaler,
    volume: i32,
    mute: Option<bool>,
}

impl Drop for Session {
    fn drop(&mut self) {
        // Keep callback userdata alive through native stop/release as well:
        // an event already in flight may still be finishing its callback.
        let callbacks = self.events.take();
        // SAFETY: Each non-null pointer was returned by this library and is
        // released once, after the callbacks that use `events` are detached.
        unsafe {
            if let Some((manager, queue)) = &callbacks {
                let data = (queue.as_ref() as *const Queue) as *mut c_void;
                for event in EVENTS {
                    (self.library.event_detach)(*manager, event, on_event, data);
                }
            }
            if !self.player.is_null() {
                (self.library.player_stop)(self.player);
                (self.library.player_release)(self.player);
            }
            if !self.media.is_null() {
                (self.library.media_release)(self.media);
            }
            (self.library.release)(self.instance);
        }
    }
}

fn text(value: &str) -> Result<CString, String> {
    CString::new(value).map_err(|_| "text contains a null character".to_owned())
}

impl Session {
    fn new(library: LibVlc, options: &VlcArgs) -> Result<Self, String> {
        let mut arguments: Vec<*const c_char> =
            INSTANCE_ARGUMENTS.iter().map(|a| a.as_ptr()).collect();
        if options.verbose_log {
            arguments.push(c"--verbose=2".as_ptr());
        }
        // SAFETY: `arguments` points at static null terminated strings.
        let instance = unsafe { (library.new)(arguments.len() as i32, arguments.as_ptr()) };
        if instance.is_null() {
            return Err("libvlc_new failed (are libVLC's plugins beside it?)".into());
        }
        Ok(Self {
            library,
            instance,
            media: std::ptr::null_mut(),
            player: std::ptr::null_mut(),
            events: None,
            hardware_decoding: options.hardware_decoding,
            scaler: WallpaperScaler::uniform,
            volume: options.volume,
            mute: None,
        })
    }

    fn open(&mut self, path: &str, host: &HostWindow) -> Result<(), String> {
        let location = text(path)?;
        let hardware = if self.hardware_decoding {
            c":avcodec-hw=any"
        } else {
            c":avcodec-hw=none"
        };
        let library = &self.library;
        // SAFETY: The instance is live, strings are null terminated, the window
        // outlives the session, and the queue is boxed until the events are
        // detached in Drop.
        unsafe {
            self.media = if path.contains("://") {
                (library.media_new_location)(self.instance, location.as_ptr())
            } else {
                (library.media_new_path)(self.instance, location.as_ptr())
            };
            if self.media.is_null() {
                return Err(format!("cannot open {path}"));
            }
            (library.media_add_option)(self.media, hardware.as_ptr());
            self.player = (library.player_new)(self.instance);
            if self.player.is_null() {
                return Err("libvlc_media_player_new failed".into());
            }
            (library.player_set_hwnd)(self.player, host.hwnd().0);
            (library.set_key_input)(self.player, 0);
            (library.set_mouse_input)(self.player, 0);
            let manager = (library.player_event_manager)(self.player);
            let queue = Box::new(host.queue());
            let data = (&*queue as *const Queue) as *mut c_void;
            self.events = Some((manager, queue));
            for event in EVENTS {
                if (library.event_attach)(manager, event, on_event, data) != 0 {
                    return Err("libvlc_event_attach failed".into());
                }
            }
        }
        self.set_volume(self.volume);
        self.enable_adjust(true);
        self.set_scaler(self.scaler, host.size());
        self.restart()
    }

    /// Play the media from the start (also upstream's way of looping).
    fn restart(&self) -> Result<(), String> {
        // SAFETY: Live player and media.
        unsafe {
            (self.library.player_set_media)(self.player, self.media);
            if (self.library.player_play)(self.player) != 0 {
                return Err("libvlc_media_player_play failed".into());
            }
        }
        Ok(())
    }

    fn play(&self) {
        // SAFETY: Live player.
        unsafe {
            (self.library.player_play)(self.player);
        }
    }

    /// Play again where another copy is that went on for `behind` meanwhile.
    fn resume(&self, behind: Duration) {
        if !behind.is_zero() {
            // SAFETY: Live player; the calls read and write scalars.
            unsafe {
                let length = (self.library.player_get_length)(self.player) as f64;
                let position = (self.library.player_get_time)(self.player).max(0) as f64;
                let speed = f64::from((self.library.player_get_rate)(self.player));
                let behind = behind.as_secs_f64() * 1000.0;
                if let Some(target) = ipc::later(position, behind, speed, length) {
                    (self.library.player_set_position)(self.player, (target / length) as f32);
                }
            }
        }
        self.play();
    }

    fn pause(&self) {
        // SAFETY: Live player.
        unsafe { (self.library.player_set_pause)(self.player, 1) }
    }

    fn rewind(&self) {
        // SAFETY: Live player.
        unsafe { (self.library.player_set_position)(self.player, 0.0) }
    }

    fn set_volume(&mut self, volume: i32) {
        self.volume = volume;
        // SAFETY: Live player.
        unsafe {
            (self.library.audio_set_volume)(self.player, volume);
        }
    }

    fn set_mute(&mut self, mute: bool) {
        self.mute = Some(mute);
        // SAFETY: Live player.
        unsafe { (self.library.audio_set_mute)(self.player, i32::from(mute)) }
    }

    fn enable_adjust(&self, enable: bool) {
        if !self.hardware_decoding {
            console(
                ConsoleMessageType::log,
                "Hardware decoding is disabled, filters turned off for stability.",
            );
            return;
        }
        // SAFETY: Live player.
        unsafe { (self.library.set_adjust_int)(self.player, ADJUST_ENABLE, i32::from(enable)) }
    }

    fn adjust(&self, option: u32, value: f32) {
        // libVLC crashes post-processing without hardware decoding.
        if self.hardware_decoding {
            // SAFETY: Live player.
            unsafe { (self.library.set_adjust_float)(self.player, option, value) }
        }
    }

    fn set_scaler(&mut self, scaler: WallpaperScaler, window: (i32, i32)) {
        let Some(scale) = properties::scale(scaler, window) else {
            return;
        };
        self.scaler = scaler;
        let aspect = scale.aspect_ratio.as_deref().and_then(|s| text(s).ok());
        let crop = scale.crop.as_deref().and_then(|s| text(s).ok());
        let pointer = |s: &Option<CString>| s.as_ref().map_or(std::ptr::null(), |s| s.as_ptr());
        // SAFETY: Live player; the strings live through the calls.
        unsafe {
            (self.library.set_scale)(self.player, scale.factor);
            (self.library.set_aspect_ratio)(self.player, pointer(&aspect));
            (self.library.set_crop_geometry)(self.player, pointer(&crop));
        }
    }

    fn set_property(&mut self, key: &str, value: &Value, window: (i32, i32)) {
        let action = properties::action(key, value);
        match action {
            Ok(Action::Saturation(v)) => self.adjust(ADJUST_SATURATION, v),
            Ok(Action::Brightness(v)) => self.adjust(ADJUST_BRIGHTNESS, v),
            Ok(Action::Contrast(v)) => self.adjust(ADJUST_CONTRAST, v),
            Ok(Action::Hue(v)) => self.adjust(ADJUST_HUE, v),
            Ok(Action::Speed(rate)) => {
                // SAFETY: Live player.
                unsafe {
                    (self.library.player_set_rate)(self.player, rate);
                }
            }
            Ok(Action::Scaler(scaler)) => self.set_scaler(scaler, window),
            Ok(Action::Mute(mute)) => self.set_mute(mute),
            Ok(Action::Unknown(key)) => console(
                ConsoleMessageType::log,
                format!("Unknown livelyproperty: {key}"),
            ),
            Err(reason) => console(ConsoleMessageType::error, reason),
        }
    }

    /// Apply the saved `LivelyProperties.json` values.
    fn restore(&mut self, property: Option<&Path>, media: &str, window: (i32, i32)) {
        if let Some(property) = property.filter(|p| p.is_file()) {
            let root = Path::new(media).parent().unwrap_or(Path::new(""));
            let result = lively_common::JsonStorage::load::<LivelyProperties>(property).and_then(
                |controls| {
                    lively_common::properties::apply_properties(&controls, root, |key, value| {
                        self.set_property(key, &value, window);
                        Ok(())
                    })
                },
            );
            if let Err(error) = result {
                console(ConsoleMessageType::error, error.to_string());
            }
        }
    }

    fn screenshot(&self, media: &str, file: &str, window: (i32, i32)) -> bool {
        match snapshot::capture(&self.library, media, self.player, file, self.scaler, window) {
            Ok(()) => true,
            Err(error) => {
                console(
                    ConsoleMessageType::error,
                    format!("Snapshot failed: {error}"),
                );
                false
            }
        }
    }

    /// Act on one message. Returns false when the player must exit.
    fn handle(&mut self, message: &IpcMessage, options: &VlcArgs, window: (i32, i32)) -> bool {
        let name = |n: &Option<String>| n.clone().unwrap_or_default();
        match message {
            IpcMessage::LivelyReloadCmd(_) => self.rewind(),
            IpcMessage::LivelyScreenshotCmd(m) => {
                let file = m.file_path.clone().unwrap_or_default();
                let success = self.screenshot(&options.path, &file, window);
                let file_name = Path::new(&file)
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_default();
                ipc::send_to_parent(&ipc::screenshot(file_name, success));
            }
            IpcMessage::LivelySlider(m) => {
                self.set_property(&name(&m.name), &json!(m.value), window);
            }
            IpcMessage::LivelyCheckbox(m) => {
                self.set_property(&name(&m.name), &json!(m.value), window);
            }
            IpcMessage::LivelyDropdownScaler(m) => {
                self.set_property(&name(&m.name), &json!(m.value), window);
            }
            IpcMessage::LivelySuspendCmd(_) => self.pause(),
            IpcMessage::LivelyResumeCmd(m) => self.resume(ipc::behind(m)),
            IpcMessage::LivelyCloseCmd(_) => return false,
            IpcMessage::LivelyVolumeCmd(m) => self.set_volume(m.volume),
            IpcMessage::LivelyButton(m) if m.is_default => {
                self.restore(options.property.as_deref(), &options.path, window);
            }
            _ => {}
        }
        true
    }
}

fn background(theme: AppTheme) -> [u8; 3] {
    match theme {
        AppTheme::Light => LIGHT,
        AppTheme::Auto => match lively_common::platform::system::windows_theme() {
            AppTheme::Light => LIGHT,
            _ => DARK,
        },
        _ => DARK,
    }
}

/// Run the player until the core closes it. Returns the exit code.
pub fn run(options: VlcArgs) -> i32 {
    window::set_dpi_aware();
    // Loaded before the window handle is sent, so the core sees a failed start.
    let library = match find_library(&options).and_then(|d| LibVlc::load(&d)) {
        Ok(library) => library,
        Err(reason) => {
            console(
                ConsoleMessageType::error,
                format!("Plugin not found: {reason}"),
            );
            return launch::EXIT_PLUGIN_NOT_FOUND;
        }
    };
    // SAFETY: Initialises COM for this thread, which lives as long as the
    // process. libVLC's outputs initialise their own threads; failure here is
    // not fatal to them.
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
    }
    let fail = |reason: String| {
        console(
            ConsoleMessageType::error,
            format!("Failed to initialize player: {reason}"),
        );
        launch::EXIT_INVALID_ARGUMENTS
    };
    // The window is declared before the session so libVLC lets go of it first.
    let host = match HostWindow::new(
        "Lively.Player.Vlc",
        options.geometry.unwrap_or_else(window::screen_size),
        background(options.theme),
    ) {
        Ok(host) => host,
        Err(error) => return fail(error.to_string()),
    };
    let mut session = match Session::new(library, &options) {
        Ok(session) => session,
        Err(reason) => return fail(reason),
    };
    host.show();
    ipc::send_to_parent(&ipc::hwnd(host.hwnd().0 as isize));
    if let Err(reason) = session.open(&options.path, &host) {
        return fail(reason);
    }
    session.restore(options.property.as_deref(), &options.path, host.size());
    host.queue().read_stdin();
    let mut announced = false;
    let mut failed = false;
    host.run(|event| {
        match event {
            Event::Input(ipc::Input::Message(message)) => {
                return session.handle(&message, &options, host.size());
            }
            Event::Input(ipc::Input::Closed) | Event::Close => return false,
            Event::Input(ipc::Input::Invalid(reason)) => {
                console(ConsoleMessageType::error, reason);
            }
            Event::Resized => session.set_scaler(session.scaler, host.size()),
            Event::VlcPlaying => {
                // The audio output only exists once playing.
                session.set_volume(session.volume);
                if let Some(mute) = session.mute {
                    session.set_mute(mute);
                }
            }
            Event::VlcVideoReady => {
                if !announced {
                    announced = true;
                    ipc::send_to_parent(&ipc::loaded(true));
                }
            }
            Event::VlcEnded => {
                if !announced {
                    console(
                        ConsoleMessageType::error,
                        "The media ended before any video output was created.",
                    );
                    ipc::send_to_parent(&ipc::loaded(false));
                    failed = true;
                    return false;
                }
                if let Err(reason) = session.restart() {
                    console(ConsoleMessageType::error, reason);
                    failed = true;
                    return false;
                } else if options.verbose_log {
                    console(ConsoleMessageType::log, "Loop");
                }
            }
            Event::VlcError => {
                console(ConsoleMessageType::error, "MediaPlayer_EncounteredError");
                ipc::send_to_parent(&ipc::loaded(false));
                failed = true;
                return false;
            }
            Event::MfPlay { .. } | Event::Video(_) | Event::Tick => {}
        }
        true
    });
    if failed {
        launch::EXIT_INVALID_ARGUMENTS
    } else {
        0
    }
}
