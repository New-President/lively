//! `Services/ScreensaverService.cs` and the idle wait of `Core/WinDesktopCore.cs`.
//!
//! The screensaver runs its own [`Wallpapers`] engine, so its players are ordinary supervised
//! players with their own ids. Black windows cover every display first; players go on top, so
//! a display whose wallpaper is missing or fails stays black.
//!
//! In a private profile the windows are not topmost, the cursor stays where it is, user input
//! does not end the screensaver and the workstation is never locked.
use crate::{state::State, wallpapers::Wallpapers};
use lively_desktop::{
    contract::*,
    input::{RawEvent, RawInputRegistration},
};
use lively_models::*;
use std::{
    path::Path,
    sync::mpsc,
    time::{Duration, Instant},
};
use windows::{
    Win32::{
        Foundation::*, Graphics::Gdi::*, System::LibraryLoader::GetModuleHandleW,
        UI::HiDpi::GetDpiForWindow, UI::WindowsAndMessaging::*,
    },
    core::{PCWSTR, w},
};

/// Screensaver player ids start here, so they never meet a wallpaper's.
pub const FIRST_ID: u64 = 1 << 32;
/// Timers on the core's message window.
pub const IDLE_TIMER: usize = 0x5353;
pub const TICK_TIMER: usize = 0x5354;
/// The least time until the idle wait looks at the user's last input again.
const IDLE_RETRY_MS: u32 = 30_000;
const TICK_MS: u32 = 50;
/// While a fade runs.
const FADE_TICK_MS: u32 = 16;
const FADE_IN: Duration = Duration::from_secs(10);
const FADE_OUT: Duration = Duration::from_millis(500);
/// The black layer lifts after this even if a wallpaper has not reported that it loaded.
const REVEAL_LIMIT: Duration = Duration::from_secs(20);
/// One turn of the preview icon, as upstream's storyboard.
const SPIN: Duration = Duration::from_secs(10);
/// Device-independent pixels.
const SPIN_SIZE: i32 = 70;
const SPIN_TIMER: usize = 1;
const COVER_CLASS: PCWSTR = w!("LivelyRust.Screensaver.Cover");
const PREVIEW_CLASS: PCWSTR = w!("LivelyRust.Screensaver.Preview");

/// What the idle wait found out, gathered off the main thread.
pub struct Activity {
    pub media_playing: bool,
    /// Processes with an active audio session; `None` when the check is switched off.
    pub audio: Option<Vec<u32>>,
}

/// Whether the user has been away long enough for the idle checks to begin.
pub fn idle_due(idle: Duration, minutes: i32, exclusive_fullscreen: bool) -> bool {
    minutes > 0 && !exclusive_fullscreen && idle >= Duration::from_secs(minutes as u64 * 60)
}

/// How long to wait before looking again: until the delay can have passed at the earliest, or a
/// while longer if it has passed but something keeps the screensaver from starting.
fn idle_wait(idle: Duration, minutes: i32) -> u32 {
    let delay = Duration::from_secs(u64::try_from(minutes).unwrap_or(0) * 60);
    u32::try_from(delay.saturating_sub(idle).as_millis())
        .unwrap_or(u32::MAX)
        .max(IDLE_RETRY_MS)
}

/// The preview belongs only inside the dialog of a single-display system.
pub fn preview_allowed(active: bool, displays: usize, parent_class: &str) -> bool {
    !active && displays == 1 && parent_class.eq_ignore_ascii_case("SSDemoParent")
}

/// Upstream starts only if no media plays and all audio comes from wallpapers.
pub fn may_start(activity: &Activity, wallpaper_pids: &[u32]) -> bool {
    !activity.media_playing
        && activity
            .audio
            .as_ref()
            .is_none_or(|pids| pids.iter().all(|pid| wallpaper_pids.contains(pid)))
}

/// Resuming locks only after the grace period.
pub fn should_lock(lock_on_resume: bool, elapsed: Duration, grace_seconds: i32) -> bool {
    lock_on_resume && elapsed.as_secs_f64() > f64::from(grace_seconds)
}

/// One wallpaper to start.
#[derive(Debug, PartialEq)]
pub struct Show {
    pub folder: String,
    pub monitor: String,
    pub volume: i32,
}

/// What to start for a layout. Only the primary display is audible.
pub fn plan(
    layout: &[WallpaperLayoutModel],
    arrangement: WallpaperArrangement,
    displays: &[DisplayMonitor],
    volume: i32,
) -> Vec<Show> {
    let primary = displays.iter().find(|d| d.is_primary).or(displays.first());
    let shows = layout.iter().filter_map(|entry| {
        let display = if arrangement == WallpaperArrangement::per {
            let device = &entry.display.as_ref()?.device_id;
            displays.iter().find(|d| d.device_id == *device)?
        } else {
            primary?
        };
        Some(Show {
            folder: entry.lively_info_path.clone()?,
            monitor: display.device_id.clone().unwrap_or_default(),
            volume: if display.is_primary { volume } else { 0 },
        })
    });
    if arrangement == WallpaperArrangement::per {
        shows.collect()
    } else {
        // Span and duplicate show one wallpaper; upstream takes the first entry.
        shows.take(1).collect()
    }
}

/// How far a fade that began `elapsed` ago has come, from 0 to 1.
fn progress(elapsed: Duration, duration: Duration) -> f32 {
    (elapsed.as_secs_f32() / duration.as_secs_f32()).min(1.0)
}

/// `BlankWindow`'s fade in: a WPF `SineEase` that starts slowly.
fn fade_in_alpha(elapsed: Duration) -> u8 {
    let rest = 1.0 - progress(elapsed, FADE_IN);
    ((1.0 - (rest * std::f32::consts::FRAC_PI_2).sin()) * 255.0).round() as u8
}

/// `BlankWindow`'s fade out: a `SineEase` that ends slowly.
fn fade_out_alpha(elapsed: Duration) -> u8 {
    let done = progress(elapsed, FADE_OUT);
    ((1.0 - (done * std::f32::consts::FRAC_PI_2).sin()) * 255.0).round() as u8
}

/// Puts player windows over everything instead of behind the desktop icons.
struct TopLayer {
    private: bool,
}

impl DesktopLayer for TopLayer {
    fn attach(
        &mut self,
        surface: WallpaperSurface,
        _: WallpaperArrangement,
    ) -> Result<(), LayerError> {
        let failed = || LayerError::WindowGone;
        lively_common::platform::borderless_style(surface.window).map_err(|_| failed())?;
        lively_common::platform::remove_from_taskbar(surface.window).map_err(|_| failed())?;
        let bounds = surface.display.bounds;
        let order = if self.private { HWND_TOP } else { HWND_TOPMOST };
        // SAFETY: a player window reported by a supervised player; the call fails if it is gone.
        unsafe {
            SetWindowPos(
                surface.window,
                Some(order),
                bounds.x,
                bounds.y,
                bounds.width,
                bounds.height,
                SWP_NOACTIVATE | SWP_SHOWWINDOW,
            )
            .map_err(|_| failed())
        }
    }
    fn detach(&mut self, _: WallpaperId) {}
    fn relayout(&mut self, _: WallpaperArrangement) -> Result<(), LayerError> {
        Ok(())
    }
}

/// A window the core owns, destroyed on drop.
struct Cover(HWND);

impl Drop for Cover {
    fn drop(&mut self) {
        // SAFETY: created on this thread. A preview may already have gone with its parent.
        unsafe {
            if IsWindow(Some(self.0)).as_bool() {
                let _ = DestroyWindow(self.0);
            }
        }
    }
}

unsafe extern "system" fn cover_procedure(
    window: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    // SAFETY: parameters are passed on unchanged.
    unsafe { DefWindowProcW(window, message, wparam, lparam) }
}

unsafe extern "system" fn preview_procedure(
    window: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    if message == WM_TIMER {
        // SAFETY: repaints this window; the background is redrawn by the paint itself.
        unsafe {
            let _ = InvalidateRect(Some(window), None, false);
        }
        return LRESULT(0);
    }
    if message != WM_PAINT {
        // SAFETY: parameters are passed on unchanged.
        return unsafe { DefWindowProcW(window, message, wparam, lparam) };
    }
    // SAFETY: standard paint of this window between BeginPaint and EndPaint; the bitmap
    // description matches the pixel buffer.
    unsafe {
        let mut paint = PAINTSTRUCT::default();
        let context = BeginPaint(window, &mut paint);
        let mut area = RECT::default();
        if GetClientRect(window, &mut area).is_ok() {
            static STARTED: std::sync::OnceLock<Instant> = std::sync::OnceLock::new();
            let turn =
                STARTED.get_or_init(Instant::now).elapsed().as_secs_f32() / SPIN.as_secs_f32();
            let size = spin_size(GetDpiForWindow(window));
            let pixels = spun_icon(turn.fract() * std::f32::consts::TAU, size);
            let info = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: size,
                    biHeight: -size,
                    biPlanes: 1,
                    biBitCount: 32,
                    biCompression: BI_RGB.0,
                    ..Default::default()
                },
                ..Default::default()
            };
            StretchDIBits(
                context,
                (area.right - size) / 2,
                (area.bottom - size) / 2,
                size,
                size,
                0,
                0,
                size,
                size,
                Some(pixels.as_ptr().cast()),
                &info,
                DIB_RGB_COLORS,
                SRCCOPY,
            );
        }
        let _ = EndPaint(window, &paint);
    }
    LRESULT(0)
}

/// The preview icon's size in physical pixels.
fn spin_size(dpi: u32) -> i32 {
    // Zero means that the window is already gone.
    (SPIN_SIZE as u32 * dpi.max(USER_DEFAULT_SCREEN_DPI)).div_ceil(USER_DEFAULT_SCREEN_DPI) as i32
}

/// Upstream's application icon over black, turned by `angle`, as top-down BGRX pixels of a
/// square with sides of `size`.
fn spun_icon(angle: f32, size: i32) -> Vec<u8> {
    static ICON: std::sync::Mutex<Option<image::RgbaImage>> = std::sync::Mutex::new(None);
    let mut pixels = vec![0u8; (size * size * 4) as usize];
    let Ok(mut icon) = ICON.lock() else {
        return pixels;
    };
    if icon.as_ref().is_none_or(|icon| icon.width() != size as u32) {
        *icon = image::load_from_memory(include_bytes!(
            "../../../src/Lively/Lively/Resources/appicon_96.png"
        ))
        .ok()
        .map(|icon| {
            image::imageops::resize(
                &icon.into_rgba8(),
                size as u32,
                size as u32,
                image::imageops::FilterType::Triangle,
            )
        });
    }
    let Some(icon) = icon.as_ref() else {
        return pixels;
    };
    let (sin, cos) = angle.sin_cos();
    let middle = (size - 1) as f32 / 2.0;
    for (index, pixel) in pixels.as_chunks_mut::<4>().0.iter_mut().enumerate() {
        let x = (index as i32 % size) as f32 - middle;
        let y = (index as i32 / size) as f32 - middle;
        // Each target pixel takes the source pixel that turns onto it.
        let from_x = (cos * x + sin * y + middle).round();
        let from_y = (cos * y - sin * x + middle).round();
        let inside = 0.0..size as f32;
        if inside.contains(&from_x) && inside.contains(&from_y) {
            let [red, green, blue, alpha] = icon.get_pixel(from_x as u32, from_y as u32).0;
            let over_black = |value: u8| (u16::from(value) * u16::from(alpha) / 255) as u8;
            *pixel = [over_black(blue), over_black(green), over_black(red), 0];
        }
    }
    pixels
}

fn window(
    class: PCWSTR,
    procedure: WNDPROC,
    style: WINDOW_STYLE,
    extended: WINDOW_EX_STYLE,
    bounds: Rectangle,
    parent: Option<HWND>,
) -> anyhow::Result<Cover> {
    // SAFETY: static class names and procedures; registering twice fails harmlessly and the
    // window creation reports a class that is missing.
    unsafe {
        let module = GetModuleHandleW(None)?;
        RegisterClassW(&WNDCLASSW {
            lpfnWndProc: procedure,
            hInstance: module.into(),
            hbrBackground: HBRUSH(GetStockObject(BLACK_BRUSH).0),
            lpszClassName: class,
            ..Default::default()
        });
        Ok(Cover(CreateWindowExW(
            extended,
            class,
            w!("Lively screensaver"),
            style,
            bounds.x,
            bounds.y,
            bounds.width,
            bounds.height,
            parent,
            None,
            Some(module.into()),
            None,
        )?))
    }
}

#[derive(Clone, Copy)]
enum Phase {
    Idle,
    Fading {
        since: Instant,
    },
    Running {
        since: Instant,
        /// When the black layer began to lift.
        reveal: Option<Instant>,
    },
    /// Waiting for the lock screen, so the desktop never shows.
    Locking {
        until: Instant,
    },
}

impl Phase {
    fn locking(settings: &SettingsModel, now: Instant) -> Self {
        let wait = Duration::from_secs(settings.screensaver_lock_wait_timeout.max(0) as u64);
        Self::Locking { until: now + wait }
    }
}

pub struct Screensaver {
    owner: HWND,
    pub players: Wallpapers,
    phase: Phase,
    covers: Vec<Cover>,
    fade: Option<Cover>,
    preview: Option<Cover>,
    idle_minutes: i32,
    checking: Option<mpsc::Receiver<Activity>>,
    private: bool,
    stopped: bool,
    raw_input: Option<RawInputRegistration>,
}

impl Screensaver {
    pub fn new(
        owner: HWND,
        web: tokio::sync::mpsc::UnboundedSender<serde_json::Value>,
        native: tokio::sync::mpsc::UnboundedSender<crate::native_players::Command>,
        private: bool,
    ) -> Self {
        let mut players = Wallpapers::new(Vec::new(), Box::new(TopLayer { private }), web);
        players.native_sender = Some(native);
        players.start_ids_at(FIRST_ID..crate::preview::FIRST_ID);
        Self {
            owner,
            players,
            phase: Phase::Idle,
            covers: Vec::new(),
            fade: None,
            preview: None,
            idle_minutes: 0,
            checking: None,
            private,
            stopped: false,
            raw_input: None,
        }
    }

    pub fn active(&self) -> bool {
        !matches!(self.phase, Phase::Idle)
    }

    pub(crate) fn wants_input(&self) -> bool {
        !self.private && matches!(self.phase, Phase::Fading { .. } | Phase::Running { .. })
    }

    pub(crate) fn register_input(&mut self) -> anyhow::Result<()> {
        if self.raw_input.is_none() {
            self.raw_input =
                RawInputRegistration::register(self.owner, InputForwardMode::mousekeyboard)?;
        }
        Ok(())
    }

    pub(crate) fn release_input(&mut self) {
        self.raw_input = None;
    }

    pub(crate) fn input_received(&mut self, state: &State, event: RawEvent) -> anyhow::Result<()> {
        let stop = match event {
            RawEvent::Keyboard { .. } => true,
            RawEvent::Mouse { buttons, .. } => buttons == 0 || buttons & 0x0155 != 0,
        };
        if stop {
            self.stop(state)?;
        }
        Ok(())
    }

    /// Whether the screensaver ended since the last call.
    pub fn take_stopped(&mut self) -> bool {
        std::mem::take(&mut self.stopped)
    }

    fn timer(&self, id: usize, period: Option<u32>) -> anyhow::Result<()> {
        // SAFETY: timers of the live message window on its own thread.
        unsafe {
            match period {
                Some(period) => anyhow::ensure!(
                    SetTimer(Some(self.owner), id, period, None) != 0,
                    "cannot set the screensaver timer"
                ),
                None => {
                    let _ = KillTimer(Some(self.owner), id);
                }
            }
        }
        Ok(())
    }

    /// Follow `ScreensaverIdleDelay`; no timer runs while it is off.
    pub fn sync(&mut self, settings: &SettingsModel) -> anyhow::Result<()> {
        let minutes = settings.screensaver_idle_delay.0;
        if minutes != self.idle_minutes {
            self.idle_minutes = minutes;
            if minutes > 0 {
                tracing::info!("Starting screensaver idle wait {}ms..", minutes * 60_000);
            } else {
                tracing::info!("Stopping screensaver idle wait..");
            }
            self.wait_for_idle()?;
        }
        Ok(())
    }

    fn wait_for_idle(&self) -> anyhow::Result<()> {
        // Tests count the beats, so theirs come quickly.
        let wait = if cfg!(test) {
            40
        } else {
            idle_wait(idle_time(), self.idle_minutes)
        };
        self.timer(IDLE_TIMER, (self.idle_minutes > 0).then_some(wait))
    }

    pub fn start(&mut self, state: &State, fade: bool) -> anyhow::Result<()> {
        if self.active() {
            return Ok(());
        }
        let displays = displays(state)?;
        self.players.displays = displays.clone();
        self.preview = None;
        if fade {
            let bounds = lively_desktop::display::virtual_bounds(&displays)
                .ok_or_else(|| anyhow::anyhow!("no displays"))?;
            let cover = window(
                COVER_CLASS,
                Some(cover_procedure),
                WS_POPUP,
                self.extended() | WS_EX_LAYERED,
                bounds,
                None,
            )?;
            // SAFETY: the cover was just created with the layered style.
            unsafe {
                SetLayeredWindowAttributes(cover.0, COLORREF(0), 0, LWA_ALPHA)?;
                let _ = ShowWindow(cover.0, SW_SHOWNOACTIVATE);
            }
            self.fade = Some(cover);
            self.phase = Phase::Fading {
                since: Instant::now(),
            };
            self.timer(TICK_TIMER, Some(FADE_TICK_MS))
        } else {
            self.show(state)?;
            self.timer(TICK_TIMER, Some(TICK_MS))
        }
    }

    fn extended(&self) -> WINDOW_EX_STYLE {
        let style = WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE;
        if self.private {
            style
        } else {
            style | WS_EX_TOPMOST
        }
    }

    fn show(&mut self, state: &State) -> anyhow::Result<()> {
        let displays = self.players.displays.clone();
        let (layout, arrangement) = saved_layout(state);
        let cover_bounds: Vec<_> = if layout.is_empty() {
            lively_desktop::display::virtual_bounds(&displays)
                .into_iter()
                .collect()
        } else {
            displays.iter().map(|display| display.bounds).collect()
        };
        if !self.private {
            // SAFETY: a pointer-free call; upstream moves the cursor off screen.
            unsafe {
                let _ = SetCursorPos(i32::MAX, 0);
            }
        }
        for bounds in cover_bounds {
            let cover = window(
                COVER_CLASS,
                Some(cover_procedure),
                WS_POPUP,
                self.extended(),
                bounds,
                None,
            )?;
            // SAFETY: the cover was just created.
            unsafe {
                let _ = ShowWindow(cover.0, SW_SHOWNOACTIVATE);
            }
            self.covers.push(cover);
        }
        self.phase = Phase::Running {
            since: Instant::now(),
            reveal: None,
        };
        for show in plan(
            &layout,
            arrangement,
            &displays,
            state.settings.screensaver_global_volume,
        ) {
            let mut settings = state.settings.clone();
            settings.wallpaper_arrangement = arrangement;
            settings.audio_volume_global = show.volume;
            // Ordinary windows even for a picture: the system wallpaper is left alone.
            if let Err(error) = self.players.set(
                &state.paths,
                &settings,
                Path::new(&show.folder),
                &show.monitor,
                true,
            ) {
                tracing::warn!(%error, folder = show.folder, "screensaver wallpaper failed");
            }
        }
        Ok(())
    }

    /// A stop command. Like upstream, it is ignored while the screensaver is still fading in.
    pub fn request_stop(&mut self, state: &State) -> anyhow::Result<()> {
        if matches!(self.phase, Phase::Fading { .. }) {
            return Ok(());
        }
        self.stop(state)
    }

    /// Input or a display change ends it, also during the fade.
    pub fn stop(&mut self, state: &State) -> anyhow::Result<()> {
        self.stop_with(state, Self::lock)
    }

    /// `stop` with the lock supplied, so a test can see whether and when it is asked for.
    fn stop_with(&mut self, state: &State, lock: fn(&Self) -> bool) -> anyhow::Result<()> {
        match self.phase {
            Phase::Idle | Phase::Locking { .. } => Ok(()),
            Phase::Fading { .. } => self.close(),
            Phase::Running { since, .. } => {
                if should_lock(
                    state.settings.screensaver_lock_on_resume,
                    since.elapsed(),
                    state.settings.screensaver_grace_period,
                ) && lock(self)
                {
                    self.phase = Phase::locking(&state.settings, Instant::now());
                    return Ok(());
                }
                self.close()
            }
        }
    }

    /// Whether a lock is on its way.
    fn lock(&self) -> bool {
        if self.private {
            tracing::info!("private profile: the workstation is not locked");
            return false;
        }
        // SAFETY: asks Windows to lock; it happens asynchronously.
        match unsafe { windows::Win32::System::Shutdown::LockWorkStation() } {
            Ok(()) => true,
            Err(error) => {
                tracing::error!(%error, "cannot lock the workstation");
                false
            }
        }
    }

    pub fn session_locked(&mut self) -> anyhow::Result<()> {
        if matches!(self.phase, Phase::Locking { .. }) {
            self.close()?;
        }
        Ok(())
    }

    fn close(&mut self) -> anyhow::Result<()> {
        self.release_input();
        self.players.close_all()?;
        self.covers.clear();
        self.fade = None;
        self.phase = Phase::Idle;
        self.stopped = true;
        self.timer(TICK_TIMER, None)
    }

    pub fn tick(&mut self, state: &State) -> anyhow::Result<()> {
        match self.phase {
            Phase::Idle => self.timer(TICK_TIMER, None),
            Phase::Fading { since } => {
                let elapsed = since.elapsed();
                if elapsed >= FADE_IN {
                    self.timer(TICK_TIMER, Some(TICK_MS))?;
                    return self.show(state);
                }
                if let Some(cover) = self.fade.as_ref() {
                    let alpha = fade_in_alpha(elapsed);
                    // SAFETY: the owned layered cover.
                    unsafe { SetLayeredWindowAttributes(cover.0, COLORREF(0), alpha, LWA_ALPHA)? };
                }
                Ok(())
            }
            Phase::Running { since, reveal } => self.reveal(since, reveal),
            Phase::Locking { until } => {
                if Instant::now() >= until {
                    return self.close();
                }
                Ok(())
            }
        }
    }

    /// The fade-in layer stays over the loading players, then fades away.
    fn reveal(&mut self, since: Instant, reveal: Option<Instant>) -> anyhow::Result<()> {
        let Some(cover) = self.fade.as_ref() else {
            return Ok(());
        };
        let order = if self.private { HWND_TOP } else { HWND_TOPMOST };
        // SAFETY: the owned layered cover; only its order and opacity change.
        unsafe {
            // Players arrive above it, so it is raised again until it is gone.
            SetWindowPos(
                cover.0,
                Some(order),
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
            )?;
        }
        match reveal {
            None => {
                let loaded = self.players.running.values().all(|r| r.ready);
                if loaded || since.elapsed() >= REVEAL_LIMIT {
                    self.phase = Phase::Running {
                        since,
                        reveal: Some(Instant::now()),
                    };
                    self.timer(TICK_TIMER, Some(FADE_TICK_MS))?;
                }
            }
            Some(began) if began.elapsed() >= FADE_OUT => {
                self.fade = None;
                self.timer(TICK_TIMER, Some(TICK_MS))?;
            }
            Some(began) => {
                // SAFETY: the owned layered cover.
                unsafe {
                    SetLayeredWindowAttributes(
                        cover.0,
                        COLORREF(0),
                        fade_out_alpha(began.elapsed()),
                        LWA_ALPHA,
                    )?;
                }
            }
        }
        Ok(())
    }

    /// The idle timer fired. The slow checks run on their own thread, which wakes `thread`.
    pub fn idle(&mut self, state: &State, thread: u32) {
        if let Err(error) = self.wait_for_idle() {
            tracing::warn!(%error, "screensaver idle wait");
        }
        if self.active() || self.checking.is_some() || self.idle_minutes <= 0 {
            return;
        }
        if !idle_due(idle_time(), self.idle_minutes, exclusive_fullscreen()) {
            return;
        }
        let (sender, receiver) = mpsc::channel();
        let audio = state.settings.screensaver_audio_idle_check;
        std::thread::spawn(move || {
            let _ = sender.send(activity(audio));
            // SAFETY: wakes the core's loop with a pointer-free message.
            unsafe {
                let _ = PostThreadMessageW(thread, WM_APP, WPARAM(0), LPARAM(0));
            }
        });
        self.checking = Some(receiver);
    }

    /// Start if a finished idle check allows it.
    pub fn poll_idle(&mut self, state: &State) -> anyhow::Result<()> {
        let Some(receiver) = self.checking.as_ref() else {
            return Ok(());
        };
        let activity = match receiver.try_recv() {
            Ok(activity) => activity,
            Err(mpsc::TryRecvError::Empty) => return Ok(()),
            Err(mpsc::TryRecvError::Disconnected) => {
                self.checking = None;
                return Ok(());
            }
        };
        self.checking = None;
        let pids: Vec<u32> = state
            .wallpapers
            .iter()
            .flat_map(|wallpapers| wallpapers.running.values())
            .filter_map(|running| running.pid)
            .collect();
        // Input, fullscreen state, or the configured delay may have changed during the check.
        if !self.active()
            && idle_due(idle_time(), self.idle_minutes, exclusive_fullscreen())
            && may_start(&activity, &pids)
        {
            self.start(state, state.settings.screensaver_fade_in)?;
        }
        Ok(())
    }

    /// The small preview of the Windows screensaver dialog; single display only.
    pub fn show_preview(&mut self, state: &State, parent: HWND) -> anyhow::Result<()> {
        let count = displays(state)?.len();
        let mut class = [0u16; 256];
        // SAFETY: a stale handle only makes the calls fail.
        let length = unsafe { GetClassNameW(parent, &mut class) } as usize;
        let class = String::from_utf16_lossy(&class[..length]);
        if !preview_allowed(self.active(), count, &class) {
            tracing::info!(class, count, "no screensaver preview here");
            return Ok(());
        }
        let mut area = RECT::default();
        // SAFETY: writable rectangle.
        unsafe { GetClientRect(parent, &mut area)? };
        self.preview = Some(window(
            PREVIEW_CLASS,
            Some(preview_procedure),
            WS_CHILD | WS_VISIBLE,
            WS_EX_NOACTIVATE,
            Rectangle::new(0, 0, area.right - area.left, area.bottom - area.top),
            Some(parent),
        )?);
        if let Some(preview) = self.preview.as_ref() {
            // SAFETY: a timer of the preview window, which ends with that window.
            unsafe {
                SetTimer(Some(preview.0), SPIN_TIMER, TICK_MS, None);
            }
        }
        Ok(())
    }
}

fn displays(state: &State) -> anyhow::Result<Vec<DisplayMonitor>> {
    Ok(state
        .wallpapers
        .as_ref()
        .ok_or_else(|| anyhow::anyhow!("wallpaper engine stopped"))?
        .displays
        .clone())
}

/// The current wallpapers, or the screensaver's own choice from `ScreenSaverLayout.json`.
fn saved_layout(state: &State) -> (Vec<WallpaperLayoutModel>, WallpaperArrangement) {
    if state.settings.screensaver_type == ScreensaverType::wallpaper {
        return (state.layouts.clone(), state.settings.wallpaper_arrangement);
    }
    let arrangement = state.settings.screensaver_arragement;
    let saved: Vec<ScreenSaverLayoutModel> =
        match lively_common::JsonStorage::load(&state.paths.screensaver_layout_path) {
            Ok(saved) => saved,
            Err(error) => {
                tracing::warn!(%error, "cannot read the screensaver layout");
                Vec::new()
            }
        };
    let wallpapers = saved
        .into_iter()
        .find(|entry| entry.layout == arrangement)
        .and_then(|entry| entry.wallpapers)
        .unwrap_or_default();
    (wallpapers, arrangement)
}

fn last_input() -> u32 {
    use windows::Win32::UI::Input::KeyboardAndMouse::{GetLastInputInfo, LASTINPUTINFO};
    let mut info = LASTINPUTINFO {
        cbSize: size_of::<LASTINPUTINFO>() as u32,
        dwTime: 0,
    };
    // SAFETY: a correctly sized, writable structure.
    unsafe {
        let _ = GetLastInputInfo(&mut info);
    }
    info.dwTime
}

fn idle_time() -> Duration {
    // SAFETY: returns a plain value. The difference survives the 49 day wrap.
    let now = unsafe { windows::Win32::System::SystemInformation::GetTickCount() };
    Duration::from_millis(u64::from(now.wrapping_sub(last_input())))
}

fn exclusive_fullscreen() -> bool {
    use windows::Win32::UI::Shell::{QUNS_RUNNING_D3D_FULL_SCREEN, SHQueryUserNotificationState};
    // SAFETY: returns a plain value.
    unsafe { SHQueryUserNotificationState() }
        .is_ok_and(|state| state == QUNS_RUNNING_D3D_FULL_SCREEN)
}

fn activity(check_audio: bool) -> Activity {
    // SCR-05: any system media session playing, with the 5 second limit of upstream.
    activity_with(
        lively_sysinfo::now_playing::any_session_playing,
        check_audio,
    )
}

/// `activity` with the media query supplied; a failed query counts as nothing playing, as
/// upstream's `IsSmtcPlayingAsync` does.
fn activity_with(media: impl FnOnce() -> Result<bool, String>, check_audio: bool) -> Activity {
    use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx, CoUninitialize};
    // SAFETY: this thread's own apartment, balanced below after all COM objects are gone.
    let apartment = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.is_ok();
    let media_playing = media().unwrap_or_else(|error| {
        tracing::warn!(%error, "cannot query media sessions");
        false
    });
    let audio = check_audio.then(|| {
        audio_processes().unwrap_or_else(|error| {
            tracing::warn!(%error, "cannot list audio sessions");
            Vec::new()
        })
    });
    if apartment {
        // SAFETY: balances the successful initialization on this thread.
        unsafe { CoUninitialize() };
    }
    Activity {
        media_playing,
        audio,
    }
}

fn audio_processes() -> windows::core::Result<Vec<u32>> {
    use windows::{
        Win32::{
            Media::Audio::*,
            System::Com::{CLSCTX_ALL, CoCreateInstance},
        },
        core::Interface,
    };
    // SAFETY: plain Core Audio enumeration on a COM-initialized thread.
    unsafe {
        let devices: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
        let device = devices.GetDefaultAudioEndpoint(eRender, eMultimedia)?;
        let manager: IAudioSessionManager2 = device.Activate(CLSCTX_ALL, None)?;
        let sessions = manager.GetSessionEnumerator()?;
        let mut processes = Vec::new();
        for index in 0..sessions.GetCount()? {
            let session = sessions.GetSession(index)?;
            if session.GetState()? == AudioSessionStateActive {
                processes.push(session.cast::<IAudioSessionControl2>()?.GetProcessId()?);
            }
        }
        Ok(processes)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn display(index: i32) -> DisplayMonitor {
        DisplayMonitor {
            device_id: Some(format!("d{index}")),
            index,
            is_primary: index == 1,
            ..Default::default()
        }
    }

    fn entry(folder: &str, index: i32) -> WallpaperLayoutModel {
        WallpaperLayoutModel {
            display: Some(display(index)),
            lively_info_path: Some(folder.into()),
            ..Default::default()
        }
    }

    fn show(folder: &str, monitor: &str, volume: i32) -> Show {
        Show {
            folder: folder.into(),
            monitor: monitor.into(),
            volume,
        }
    }

    #[test]
    fn screensaver_registers_mouse_and_keyboard_with_forwarding_off() {
        use windows::Win32::UI::Input::{GetRegisteredRawInputDevices, RAWINPUTDEVICE};

        let root = tempfile::tempdir().unwrap();
        let mut state = State::open(root.path(), true).unwrap();
        state.settings.input_forward = InputForwardMode::off;
        let owner = crate::message_window::MessageWindow::create(false).unwrap();
        let (web, _web_commands) = tokio::sync::mpsc::unbounded_channel();
        let (native, _native_commands) = tokio::sync::mpsc::unbounded_channel();
        state.wallpapers = Some(Wallpapers::new(
            vec![],
            Box::new(crate::wallpapers::WindowLayer),
            web.clone(),
        ));
        let mut saver = Screensaver::new(owner.handle(), web, native, true);
        saver.start(&state, false).unwrap();
        saver.register_input().unwrap();
        let mut devices = [RAWINPUTDEVICE::default(); 2];
        let size = std::mem::size_of::<RAWINPUTDEVICE>() as u32;
        let mut count = devices.len() as u32;
        // SAFETY: the array is writable and count is its capacity. These are this
        // test process's registrations.
        let read =
            unsafe { GetRegisteredRawInputDevices(Some(devices.as_mut_ptr()), &mut count, size) };
        assert_eq!(read, 2);
        assert!(
            devices
                .iter()
                .all(|device| device.hwndTarget == owner.handle() && device.usUsagePage == 1)
        );
        let mut usages = devices.map(|device| device.usUsage);
        usages.sort_unstable();
        assert_eq!(usages, [2, 6]);
        saver
            .input_received(
                &state,
                RawEvent::Keyboard {
                    message: WM_KEYDOWN,
                    key: 65,
                    scan_code: 30,
                    flags: 0,
                },
            )
            .unwrap();
        assert!(!saver.active());
        // SAFETY: null device array only queries the number of registrations.
        unsafe {
            GetRegisteredRawInputDevices(None, &mut count, size);
        }
        assert_eq!(count, 0);
    }

    #[test]
    // SCR: the primary display alone is audible; missing displays are skipped.
    fn screensaver_plan_follows_the_arrangement() {
        let displays = [display(1), display(2)];
        let layout = [entry("b", 2), entry("a", 1), entry("gone", 3)];
        assert_eq!(
            plan(&layout, WallpaperArrangement::per, &displays, 30),
            [show("b", "d2", 0), show("a", "d1", 30)]
        );
        assert_eq!(
            plan(&layout, WallpaperArrangement::span, &displays, 30),
            [show("b", "d1", 30)]
        );
        assert!(plan(&[], WallpaperArrangement::duplicate, &displays, 30).is_empty());
    }

    #[test]
    // SCR: the idle wait respects media playback and other programs' audio.
    fn idle_start_needs_silence_from_other_programs() {
        let activity = |media_playing, audio: Option<&[u32]>| Activity {
            media_playing,
            audio: audio.map(<[u32]>::to_vec),
        };
        assert!(may_start(&activity(false, Some(&[])), &[]));
        assert!(may_start(&activity(false, Some(&[7])), &[7, 8]));
        assert!(!may_start(&activity(false, Some(&[7, 9])), &[7]));
        assert!(may_start(&activity(false, None), &[]));
        assert!(!may_start(&activity(true, None), &[]));
    }

    #[test]
    // SCR-05: the idle check asks the media sessions (`activity` passes the real query) and a
    // playing session, or only that, keeps the screensaver from starting.
    fn a_playing_media_session_blocks_the_idle_start() {
        let playing = activity_with(|| Ok(true), false);
        assert!(playing.media_playing);
        assert!(!may_start(&playing, &[]));
        let silent = activity_with(|| Ok(false), false);
        assert!(!silent.media_playing && silent.audio.is_none());
        assert!(may_start(&silent, &[]));
        // A query that fails or times out counts as nothing playing.
        let failed = activity_with(|| Err("GSMTC query timed out after 5s".into()), false);
        assert!(!failed.media_playing);
        assert!(may_start(&failed, &[]));
    }

    #[test]
    // SCR-02, SCR-04: idle start by a fake idle time; never over exclusive fullscreen.
    fn idle_start_waits_for_the_delay() {
        let minutes = |m: u64| Duration::from_secs(m * 60);
        assert!(!idle_due(minutes(5) - Duration::from_millis(1), 5, false));
        assert!(idle_due(minutes(5), 5, false));
        assert!(!idle_due(minutes(50), 0, false));
        assert!(!idle_due(minutes(50), 5, true));
        // Nothing wakes the core before the delay can have passed.
        assert_eq!(idle_wait(Duration::ZERO, 5), 300_000);
        assert_eq!(idle_wait(minutes(4), 5), 60_000);
        assert_eq!(idle_wait(minutes(5), 5), IDLE_RETRY_MS);
        assert_eq!(idle_wait(minutes(50), 5), IDLE_RETRY_MS);
    }

    #[test]
    // SCR-25: one display and the dialog's own preview window only.
    fn preview_guard() {
        assert!(preview_allowed(false, 1, "ssdemoparent"));
        assert!(!preview_allowed(false, 2, "SSDemoParent"));
        assert!(!preview_allowed(false, 1, "Notepad"));
        assert!(!preview_allowed(true, 1, "SSDemoParent"));
    }

    #[test]
    // SCR-24: the icon really turns.
    fn preview_icon_spins() {
        let upright = spun_icon(0.0, 70);
        assert!(upright.iter().any(|&value| value != 0));
        assert_ne!(spun_icon(1.0, 70), upright);
    }

    #[test]
    // SCR-24: the icon is as large on a scaled display, and is drawn in that size.
    fn preview_icon_follows_the_scale() {
        for (dpi, size) in [(96, 70), (144, 105), (192, 140), (0, 70)] {
            assert_eq!(spin_size(dpi), size, "{dpi}");
            let pixels = spun_icon(0.0, size);
            assert_eq!(pixels.len(), (size * size * 4) as usize);
            // The icon reaches into the last quarter of the square.
            let start = pixels.len() / 4 * 3;
            assert!(pixels[start..].iter().any(|&value| value != 0), "{dpi}");
        }
    }

    #[test]
    // SCR-16: `BlankWindow` fades with a sine, slowly at first and slowly at last.
    fn fades_follow_upstreams_easing() {
        let at = |duration: Duration, part: f32| duration.mul_f32(part);
        let fade_in = [0.0, 0.25, 0.5, 0.75, 1.0].map(|part| fade_in_alpha(at(FADE_IN, part)));
        assert_eq!(fade_in, [0, 19, 75, 157, 255]);
        let fade_out = [0.0, 0.25, 0.5, 0.75, 1.0].map(|part| fade_out_alpha(at(FADE_OUT, part)));
        assert_eq!(fade_out, [255, 157, 75, 19, 0]);
    }

    #[test]
    // SCR-07, SCR-08: the live layout, or upstream's ScreenSaverLayout.json.
    fn layout_follows_the_screensaver_type() {
        let root = tempfile::tempdir().unwrap();
        let mut state = State::open(root.path(), true).unwrap();
        state.layouts = vec![entry("current", 1)];
        state.settings.wallpaper_arrangement = WallpaperArrangement::span;
        state.settings.screensaver_type = ScreensaverType::wallpaper;
        let (layout, arrangement) = saved_layout(&state);
        assert_eq!(arrangement, WallpaperArrangement::span);
        assert_eq!(layout[0].lively_info_path.as_deref(), Some("current"));

        std::fs::write(
            &state.paths.screensaver_layout_path,
            r#"[{"Wallpapers":[{"LivelyScreen":{"DeviceId":"d1"},"LivelyInfoPath":"chosen"}],"Layout":2},
                {"Wallpapers":[],"Layout":0}]"#,
        )
        .unwrap();
        state.settings.screensaver_type = ScreensaverType::different;
        state.settings.screensaver_arragement = WallpaperArrangement::duplicate;
        let (layout, arrangement) = saved_layout(&state);
        assert_eq!(arrangement, WallpaperArrangement::duplicate);
        assert_eq!(layout[0].lively_info_path.as_deref(), Some("chosen"));
        state.settings.screensaver_arragement = WallpaperArrangement::span;
        assert!(saved_layout(&state).0.is_empty());
    }

    /// A screensaver with no windows, for its state machine.
    fn detached() -> Screensaver {
        let (web, _) = tokio::sync::mpsc::unbounded_channel();
        let (native, _) = tokio::sync::mpsc::unbounded_channel();
        Screensaver::new(HWND::default(), web, native, true)
    }

    #[test]
    // SCR-14: the cover windows `start` and `show` create are popups kept out of the task
    // switcher, topmost on a real desktop and not topmost in a private profile.
    fn cover_windows_are_topmost_except_in_a_private_profile() {
        let (web, _) = tokio::sync::mpsc::unbounded_channel();
        let (native, _) = tokio::sync::mpsc::unbounded_channel();
        let real = Screensaver::new(HWND::default(), web, native, false);
        let private = detached();
        for (saver, topmost) in [(&real, true), (&private, false)] {
            let extended = saver.extended();
            assert_eq!(extended.0 & WS_EX_TOPMOST.0 != 0, topmost);
            assert_ne!(extended.0 & WS_EX_TOOLWINDOW.0, 0);
            assert_ne!(extended.0 & WS_EX_NOACTIVATE.0, 0);
        }
    }

    #[test]
    // SCR-22, SCR-23: a lock in progress ignores requests and ends at the session event.
    fn lock_waits_for_the_session_event() {
        let root = tempfile::tempdir().unwrap();
        let state = State::open(root.path(), true).unwrap();
        let mut saver = detached();
        saver.session_locked().unwrap();
        assert!(!saver.take_stopped());
        saver.phase = Phase::Locking {
            until: Instant::now() + Duration::from_secs(60),
        };
        saver.request_stop(&state).unwrap();
        saver.start(&state, false).unwrap();
        saver.tick(&state).unwrap();
        assert!(saver.active());
        saver.session_locked().unwrap();
        assert!(!saver.active());
        assert!(saver.take_stopped());
        // Without the event the wait ends at its limit.
        saver.phase = Phase::Locking {
            until: Instant::now(),
        };
        saver.tick(&state).unwrap();
        assert!(!saver.active());
    }

    #[test]
    // SCR-21, SCR-22: the defaults and the rule for locking on resume.
    fn locking_waits_for_the_grace_period() {
        let defaults = SettingsModel::default();
        assert_eq!(defaults.screensaver_grace_period, 5);
        assert_eq!(defaults.screensaver_lock_wait_timeout, 5);
        assert!(!should_lock(false, Duration::from_secs(60), 5));
        assert!(!should_lock(true, Duration::from_secs(5), 5));
        assert!(should_lock(true, Duration::from_millis(5001), 5));
        assert!(!should_lock(true, Duration::from_secs(8), 9));
        assert!(should_lock(true, Duration::from_secs(8), 7));
    }

    #[test]
    // SCR-21: stopping asks for the lock only with the setting on and after more than the
    // grace period, and then waits for the session event; otherwise it just closes.
    fn stopping_locks_only_after_the_grace_period() {
        use std::cell::Cell;
        thread_local!(static ASKED: Cell<u32> = const { Cell::new(0) });
        fn ask(_: &Screensaver) -> bool {
            ASKED.with(|asked| asked.set(asked.get() + 1));
            true
        }
        let root = tempfile::tempdir().unwrap();
        let mut state = State::open(root.path(), true).unwrap();
        assert_eq!(state.settings.screensaver_grace_period, 5);
        for (lock_on_resume, seconds, locks) in [
            (true, 6, true),
            (true, 4, false),
            (true, 2, false),
            (false, 600, false),
        ] {
            state.settings.screensaver_lock_on_resume = lock_on_resume;
            let mut saver = detached();
            saver.phase = Phase::Running {
                since: Instant::now() - Duration::from_secs(seconds),
                reveal: None,
            };
            ASKED.with(|asked| asked.set(0));
            saver.stop_with(&state, ask).unwrap();
            assert_eq!(
                ASKED.with(Cell::get),
                u32::from(locks),
                "{lock_on_resume} {seconds}"
            );
            assert_eq!(
                matches!(saver.phase, Phase::Locking { .. }),
                locks,
                "{lock_on_resume} {seconds}"
            );
            assert_eq!(matches!(saver.phase, Phase::Idle), !locks);
        }
    }

    #[test]
    fn lock_wait_deadline_follows_saved_timeout() {
        let now = Instant::now();
        assert_eq!(SettingsModel::default().screensaver_lock_wait_timeout, 5);
        for (seconds, expected_wait) in [(5, 5), (12, 12), (0, 0), (-3, 0)] {
            let settings = SettingsModel {
                screensaver_lock_wait_timeout: seconds,
                ..Default::default()
            };
            let Phase::Locking { until } = Phase::locking(&settings, now) else {
                panic!("the screensaver should wait for the lock");
            };
            assert_eq!(until - now, Duration::from_secs(expected_wait));
        }
    }

    #[test]
    // SCR-03: a changed idle delay starts, keeps, restarts or stops the wait at once, and
    // nothing is scheduled while there is no delay.
    fn idle_delay_changes_start_and_stop_the_wait() {
        let window = crate::message_window::MessageWindow::create(false).unwrap();
        let (web, _) = tokio::sync::mpsc::unbounded_channel();
        let (native, _) = tokio::sync::mpsc::unbounded_channel();
        let mut saver = Screensaver::new(window.handle(), web, native, true);
        let beats = |span: Duration| {
            let end = Instant::now() + span;
            let mut count = 0;
            while Instant::now() < end {
                let mut msg = MSG::default();
                // SAFETY: reads this thread's own queue into a local message.
                while unsafe { PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE) }.as_bool() {
                    count += usize::from(msg.message == WM_TIMER && msg.wParam.0 == IDLE_TIMER);
                }
                std::thread::sleep(Duration::from_millis(5));
            }
            count
        };
        let delay = |minutes| SettingsModel {
            screensaver_idle_delay: ScreensaverIdleTime(minutes),
            ..Default::default()
        };
        saver.sync(&delay(0)).unwrap();
        assert_eq!(
            beats(Duration::from_millis(250)),
            0,
            "waiting without a delay"
        );
        saver.sync(&delay(5)).unwrap();
        assert_eq!(saver.idle_minutes, 5);
        assert!(
            beats(Duration::from_millis(400)) >= 3,
            "no wait after setting a delay"
        );
        saver.sync(&delay(10)).unwrap();
        assert_eq!(saver.idle_minutes, 10);
        assert!(
            beats(Duration::from_millis(400)) >= 3,
            "no wait after changing it"
        );
        saver.sync(&delay(0)).unwrap();
        beats(Duration::from_millis(100));
        assert_eq!(
            beats(Duration::from_millis(300)),
            0,
            "wait kept running at none"
        );
    }
}
