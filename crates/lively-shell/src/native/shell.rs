//! The one object the core holds. It owns a hidden top-level window that
//! receives the tray callbacks and the Windows broadcasts, and arms timers only
//! while there is something to time. The core's ordinary `GetMessageW` /
//! `DispatchMessageW` loop drives it; there are no threads.
use std::{
    cell::{Cell, RefCell},
    io,
    rc::{Rc, Weak},
    time::Duration,
};

use lively_models::{AppTheme, AppUpdateStatus, TaskbarTheme};
use windows::{
    Win32::{Foundation::*, System::RemoteDesktop::*, UI::WindowsAndMessaging::*},
    core::{PCWSTR, w},
};

use super::{
    icon::WinIcon,
    io_error,
    menu::{MenuTheme, Popup},
    system,
    taskbar::{WinConflicts, WinTaskbars},
};
use crate::{
    startup::{
        SessionSystem, ThemeState, UpdateSchedule, WM_ENDSESSION, WM_QUERYENDSESSION,
        session_message, wall_clock,
    },
    taskbar::{Taskbar, TaskbarSystem, incompatible},
    tray::{Action, Menu, NotificationIcon, Tray},
};

/// Private messages of the shell window. The core's own window messages must
/// stay clear of `WM_APP + 0x150..0x160`.
const TRAY_CALLBACK: u32 = WM_APP + 0x150;
const REFRESH_ICON: u32 = WM_APP + 0x151;
const RECHECK_THEME: u32 = WM_APP + 0x152;

const TASKBAR_TIMER: usize = 1;
const UPDATE_TIMER: usize = 2;
const ICON_TIMER: usize = 3;
/// Adding the icon can fail while Explorer is still busy at logon.
const ICON_RETRIES: [u32; 6] = [2, 4, 8, 16, 32, 60];

const PBT_APMRESUMEAUTOMATIC: usize = 0x12;
const WTS_SESSION_UNLOCK: usize = 8;

/// The settings the shell starts from.
#[derive(Clone, Debug)]
pub struct ShellConfig {
    /// MSIX build: no update item and no update checks.
    pub packaged: bool,
    /// Debug builds do not check for updates.
    pub debug_build: bool,
    /// `SysTrayIcon`.
    pub tray_visible: bool,
    /// `ApplicationTheme`.
    pub app_theme: AppTheme,
    /// `SystemTaskbarTheme`.
    pub taskbar_theme: TaskbarTheme,
}

/// What the core has to act on. Delivered on the main thread from inside
/// message dispatch; the handler may call back into the [`Shell`].
/// `ReleaseInstance` and `EndSession` come from sent messages, which do not make
/// `GetMessageW` return: act on those two inside the handler, not from a queue.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ShellEvent {
    /// A menu item, or `Open` for a double click on the icon.
    Menu(Action),
    /// Check for an update, then report it with [`Shell::update_checked`].
    UpdateCheckDue,
    /// The effective theme changed; always `Light` or `Dark`.
    ThemeChanged(AppTheme),
    /// Restart Manager wants to replace the program: give up single instance.
    ReleaseInstance,
    /// The session is ending. Close wallpapers and restore the desktop before
    /// returning; Windows may kill the process right after.
    EndSession,
}

/// Every outside effect of the shell. [`Backends::windows`] is the real set;
/// tests pass fakes.
pub struct Backends {
    #[allow(clippy::type_complexity)]
    pub icon: Box<dyn FnOnce(HWND, u32) -> io::Result<Box<dyn NotificationIcon>>>,
    pub taskbar: Box<dyn TaskbarSystem>,
    pub windows_version: (u32, u32, u32, u32),
    /// Another taskbar tool that was running at start.
    pub taskbar_conflict: Option<&'static str>,
    pub windows_theme: Box<dyn Fn() -> AppTheme>,
    pub register_restart: Box<dyn Fn(u32) -> io::Result<()>>,
    pub clock: Box<dyn Fn() -> Duration>,
}

impl Backends {
    pub fn windows() -> Self {
        Self {
            icon: Box::new(|window, message| {
                Ok(Box::new(WinIcon::new(window, message)?) as Box<dyn NotificationIcon>)
            }),
            taskbar: Box::new(WinTaskbars::default()),
            windows_version: system::windows_version(),
            taskbar_conflict: incompatible(&WinConflicts::default()),
            windows_theme: Box::new(system::windows_theme),
            register_restart: Box::new(system::register_restart),
            clock: Box::new(wall_clock),
        }
    }
}

type Handler = Box<dyn Fn(&Shell, ShellEvent)>;
type Texts = Rc<dyn Fn(&str) -> String>;

struct State {
    tray: Tray<Box<dyn NotificationIcon>>,
    taskbar: Taskbar<Box<dyn TaskbarSystem>>,
    theme: ThemeState,
    menu_theme: MenuTheme,
    schedule: UpdateSchedule,
    icon_retries: usize,
    taskbar_timer: bool,
}

/// The window, destroyed after everything that refers to it.
struct Window(HWND);

impl Drop for Window {
    fn drop(&mut self) {
        // SAFETY: created by this thread; `Inner` is not `Send`.
        unsafe {
            let _ = WTSUnRegisterSessionNotification(self.0);
            let _ = DestroyWindow(self.0);
        }
    }
}

struct Inner {
    // Field order matters: the icon is removed while the window still exists.
    state: RefCell<State>,
    window: Window,
    texts: RefCell<Texts>,
    handler: Handler,
    windows_theme: Box<dyn Fn() -> AppTheme>,
    register_restart: Box<dyn Fn(u32) -> io::Result<()>>,
    clock: Box<dyn Fn() -> Duration>,
    taskbar_created: u32,
    menu_open: Cell<bool>,
    stopped: Cell<bool>,
}

/// The tray icon, taskbar theme, update timer, theme and session watcher.
/// Dropping it removes the icon and restores the taskbar.
pub struct Shell(Rc<Inner>);

impl Shell {
    /// Show the tray icon and start watching. `texts` looks up a RESX key in the
    /// current language. Call on the thread that runs the message loop.
    pub fn new(
        config: ShellConfig,
        texts: impl Fn(&str) -> String + 'static,
        handler: impl Fn(&Shell, ShellEvent) + 'static,
    ) -> io::Result<Self> {
        Self::with_backends(config, Backends::windows(), texts, handler)
    }

    pub fn with_backends(
        config: ShellConfig,
        backends: Backends,
        texts: impl Fn(&str) -> String + 'static,
        handler: impl Fn(&Shell, ShellEvent) + 'static,
    ) -> io::Result<Self> {
        let window = create_window()?;
        // SAFETY: registers a static, terminated message name.
        let taskbar_created = unsafe { RegisterWindowMessageW(w!("TaskbarCreated")) };
        // SAFETY: lets an elevated core hear the unelevated Explorer, and asks
        // for lock and unlock notifications for this window.
        unsafe {
            for message in [taskbar_created, TRAY_CALLBACK] {
                let _ = ChangeWindowMessageFilterEx(window.0, message, MSGFLT_ALLOW, None);
            }
            if let Err(error) = WTSRegisterSessionNotification(window.0, NOTIFY_FOR_THIS_SESSION) {
                tracing::warn!(%error, "no lock and unlock notifications");
            }
        }
        let icon = (backends.icon)(window.0, TRAY_CALLBACK)?;
        let theme = ThemeState::new(config.app_theme, (backends.windows_theme)());
        let menu_theme = MenuTheme::load(backends.windows_version.2);
        menu_theme.apply(theme.effective());
        let state = State {
            tray: Tray::new(icon, config.packaged, config.tray_visible),
            taskbar: Taskbar::new(
                backends.taskbar,
                backends.windows_version,
                backends.taskbar_conflict,
            ),
            theme,
            menu_theme,
            schedule: UpdateSchedule::new((backends.clock)(), config.packaged, config.debug_build),
            icon_retries: 0,
            taskbar_timer: false,
        };
        let shell = Self(Rc::new(Inner {
            state: RefCell::new(state),
            window,
            texts: RefCell::new(Rc::new(texts)),
            handler: Box::new(handler),
            windows_theme: backends.windows_theme,
            register_restart: backends.register_restart,
            clock: backends.clock,
            taskbar_created,
            menu_open: Cell::new(false),
            stopped: Cell::new(false),
        }));
        let link = Box::into_raw(Box::new(Rc::downgrade(&shell.0)));
        // SAFETY: the window is ours; the box is freed at WM_NCDESTROY.
        unsafe { SetWindowLongPtrW(shell.window(), GWLP_USERDATA, link as isize) };
        // A missing icon or taskbar is not a reason to stop the program.
        shell.refresh_icon();
        shell.arm_update_timer();
        let _ = shell.set_taskbar_theme(config.taskbar_theme);
        Ok(shell)
    }

    pub fn window(&self) -> HWND {
        self.0.window.0
    }

    /// The menu as it would be drawn now.
    pub fn menu(&self) -> Option<Menu> {
        let state = self.0.state.try_borrow().ok()?;
        Some(state.tray.menu().clone())
    }

    /// The effective theme, `Light` or `Dark`.
    pub fn theme(&self) -> Option<AppTheme> {
        let state = self.0.state.try_borrow().ok()?;
        Some(state.theme.effective())
    }

    /// Run `action` on the state unless the shell has shut down.
    fn with_state<T>(&self, action: impl FnOnce(&mut State) -> T) -> Option<T> {
        if self.0.stopped.get() {
            return None;
        }
        match self.0.state.try_borrow_mut() {
            Ok(mut state) => Some(action(&mut state)),
            Err(_) => {
                tracing::error!("shell called while it was already busy");
                None
            }
        }
    }

    fn set_timer(&self, id: usize, after: Duration) {
        let milliseconds = u32::try_from(after.as_millis()).unwrap_or(u32::MAX);
        // SAFETY: a window timer without a callback.
        if unsafe { SetTimer(Some(self.window()), id, milliseconds.max(10), None) } == 0 {
            tracing::error!(error = %io::Error::last_os_error(), "cannot set a timer");
        }
    }

    fn kill_timer(&self, id: usize) {
        // SAFETY: killing a timer that does not exist is harmless.
        unsafe {
            let _ = KillTimer(Some(self.window()), id);
        }
    }

    fn post(&self, message: u32) {
        let window = Some(self.window());
        // SAFETY: a private message without pointers to our own window.
        let posted = unsafe { PostMessageW(window, message, WPARAM(0), LPARAM(0)) };
        if let Err(error) = posted {
            tracing::warn!(%error, "cannot post to the shell window");
        }
    }

    fn emit(&self, event: ShellEvent) {
        (self.0.handler)(self, event);
    }

    /// Retry a tray change that Explorer did not accept.
    fn after_icon(&self, result: io::Result<()>) {
        match result {
            Ok(()) => {
                self.with_state(|state| state.icon_retries = 0);
                self.kill_timer(ICON_TIMER);
            }
            Err(error) => {
                tracing::warn!(%error, "tray icon not updated");
                let next = self.with_state(|state| {
                    let seconds = ICON_RETRIES.get(state.icon_retries).copied();
                    state.icon_retries += 1;
                    seconds
                });
                match next.flatten() {
                    Some(seconds) => {
                        self.set_timer(ICON_TIMER, Duration::from_secs(seconds.into()))
                    }
                    None => self.kill_timer(ICON_TIMER),
                }
            }
        }
    }

    fn refresh_icon(&self) {
        if let Some(result) = self.with_state(|state| state.tray.refresh()) {
            self.after_icon(result);
        }
    }

    /// `SysTrayIcon` changed.
    pub fn set_tray_visible(&self, visible: bool) {
        if let Some(result) = self.with_state(|state| state.tray.set_visible(visible)) {
            self.after_icon(result);
        }
    }

    /// The playback policy changed to or from "always paused".
    pub fn set_paused(&self, paused: bool) {
        if let Some(result) = self.with_state(|state| state.tray.set_paused(paused)) {
            self.after_icon(result);
        }
    }

    /// LIB-29: the core is busy (for example while an import preview dialog is active).
    pub fn set_busy(&self, busy: bool) {
        if let Some(result) = self.with_state(|state| state.tray.set_busy(busy)) {
            tracing::info!(busy, "tray busy state changed");
            self.after_icon(result);
        }
    }

    /// The running wallpapers changed: pass each one's property file path.
    pub fn wallpapers_changed<'a>(
        &self,
        property_paths: impl IntoIterator<Item = Option<&'a str>>,
    ) {
        self.with_state(|state| state.tray.wallpapers_changed(property_paths));
    }

    fn text(&self, key: &str) -> String {
        let texts = self.0.texts.borrow().clone();
        texts(key)
    }

    /// The app language changed. The next opening of the menu uses the new texts.
    pub fn set_texts(&self, texts: impl Fn(&str) -> String + 'static) {
        *self.0.texts.borrow_mut() = Rc::new(texts);
    }

    /// A wallpaper failed; shows a balloon only while the UI is hidden.
    pub fn wallpaper_error(&self, ui_visible: bool, message: &str) {
        let title = self.text("TextError");
        if let Some(Err(error)) =
            self.with_state(|state| state.tray.wallpaper_error(ui_visible, &title, message))
        {
            tracing::warn!(%error, "cannot show the error balloon");
        }
    }

    /// Every finished update check, scheduled or not.
    pub fn update_checked(&self, status: AppUpdateStatus, ui_visible: bool) {
        let message = self.text("TextUpdateAvailable");
        let now = (self.0.clock)();
        if let Some(Err(error)) = self.with_state(|state| {
            state
                .schedule
                .completed(now, status == AppUpdateStatus::error);
            state.tray.update_checked(status, ui_visible, &message)
        }) {
            tracing::warn!(%error, "cannot show the update balloon");
        }
        self.arm_update_timer();
    }

    fn arm_update_timer(&self) {
        let now = (self.0.clock)();
        self.kill_timer(UPDATE_TIMER);
        if let Some(delay) = self.with_state(|state| state.schedule.delay(now)).flatten() {
            self.set_timer(UPDATE_TIMER, delay);
        }
    }

    /// The `ApplicationTheme` setting changed.
    pub fn set_app_theme(&self, setting: AppTheme) {
        let windows = (self.0.windows_theme)();
        self.theme_changed(|theme| theme.set_setting(setting, windows));
    }

    fn theme_changed(&self, change: impl FnOnce(&mut ThemeState) -> Option<AppTheme>) {
        let changed = self.with_state(|state| {
            let next = change(&mut state.theme)?;
            state.menu_theme.apply(next);
            Some(next)
        });
        if let Some(theme) = changed.flatten() {
            tracing::info!(theme = theme.0, "theme changed");
            self.emit(ShellEvent::ThemeChanged(theme));
        }
    }

    /// The `SystemTaskbarTheme` setting changed.
    pub fn set_taskbar_theme(&self, theme: TaskbarTheme) -> io::Result<()> {
        self.taskbar(|taskbar| taskbar.start(theme))
    }

    /// The average colour of a new screenshot; see
    /// [`crate::taskbar::needs_accent`] and [`crate::taskbar::average_image`].
    pub fn set_taskbar_color(&self, rgb: [u8; 3]) -> io::Result<()> {
        self.taskbar(|taskbar| taskbar.set_color(rgb))
    }

    fn taskbar(
        &self,
        action: impl FnOnce(&mut Taskbar<Box<dyn TaskbarSystem>>) -> io::Result<()>,
    ) -> io::Result<()> {
        let done = self.with_state(|state| {
            let result = action(&mut state.taskbar);
            let interval = state.taskbar.interval();
            let change = (interval.is_some() != state.taskbar_timer).then_some(interval);
            state.taskbar_timer = interval.is_some();
            (result, change)
        });
        let Some((result, change)) = done else {
            return Ok(());
        };
        match change {
            Some(Some(interval)) => self.set_timer(TASKBAR_TIMER, interval),
            Some(None) => self.kill_timer(TASKBAR_TIMER),
            None => {}
        }
        if let Err(error) = &result {
            tracing::error!(%error, "taskbar theme failed");
        }
        result
    }

    /// Open the menu at the cursor and report the chosen item. Blocks in the
    /// menu's modal loop.
    pub fn show_menu(&self) {
        if self.0.menu_open.get() {
            return;
        }
        let Some(model) = self.menu() else {
            return;
        };
        let texts = self.0.texts.borrow().clone();
        let popup = match Popup::build(&model, &*texts) {
            Ok(popup) => popup,
            Err(error) => {
                tracing::error!(%error, "cannot build the tray menu");
                return;
            }
        };
        self.0.menu_open.set(true);
        let chosen = popup.show(self.window());
        self.0.menu_open.set(false);
        match chosen {
            Ok(Some(action)) if self.menu().is_some_and(|menu| menu.allows(action)) => {
                self.emit(ShellEvent::Menu(action));
            }
            Ok(_) => {}
            Err(error) => tracing::error!(%error, "cannot show the tray menu"),
        }
    }

    /// Remove the icon, restore the taskbar and stop all timers. Part of the
    /// orderly quit; dropping the shell does the same.
    pub fn shutdown(&self) {
        let Ok(mut state) = self.0.state.try_borrow_mut() else {
            tracing::error!("shell busy at shutdown");
            return;
        };
        if self.0.stopped.replace(true) {
            return;
        }
        for timer in [TASKBAR_TIMER, UPDATE_TIMER, ICON_TIMER] {
            self.kill_timer(timer);
        }
        if let Err(error) = state.tray.remove() {
            tracing::warn!(%error, "cannot remove the tray icon");
        }
        if let Err(error) = state.taskbar.stop() {
            tracing::warn!(%error, "cannot restore the taskbar");
        }
    }

    fn timer(&self, id: usize) {
        match id {
            TASKBAR_TIMER => {
                let _ = self.taskbar(Taskbar::tick);
            }
            UPDATE_TIMER => {
                let now = (self.0.clock)();
                self.kill_timer(UPDATE_TIMER);
                match self.with_state(|state| state.schedule.take_due(now)) {
                    Some(true) => self.emit(ShellEvent::UpdateCheckDue),
                    // The wait was cut short: arm it again.
                    _ => self.arm_update_timer(),
                }
            }
            ICON_TIMER => {
                self.kill_timer(ICON_TIMER);
                self.refresh_icon();
            }
            _ => {}
        }
    }

    /// `Some` when the message was handled.
    fn message(&self, message: u32, wparam: WPARAM, lparam: LPARAM) -> Option<LRESULT> {
        match message {
            TRAY_CALLBACK => {
                if wparam.0 == WinIcon::ID as usize {
                    match lparam.0 as u32 {
                        WM_LBUTTONDBLCLK => self.emit(ShellEvent::Menu(Action::Open)),
                        WM_RBUTTONUP | WM_CONTEXTMENU => self.show_menu(),
                        _ => {}
                    }
                }
            }
            // Broadcasts are handled after returning, when nothing is busy.
            _ if message == self.0.taskbar_created && message != 0 => self.post(REFRESH_ICON),
            WM_SETTINGCHANGE => self.post(RECHECK_THEME),
            REFRESH_ICON => {
                self.with_state(|state| state.icon_retries = 0);
                self.refresh_icon();
            }
            RECHECK_THEME => {
                let windows = (self.0.windows_theme)();
                self.theme_changed(|theme| theme.windows_changed(windows));
            }
            WM_TIMER => self.timer(wparam.0),
            WM_WTSSESSION_CHANGE => {
                if wparam.0 == WTS_SESSION_UNLOCK {
                    let _ = self.taskbar(Taskbar::unlocked);
                }
            }
            WM_POWERBROADCAST => {
                if wparam.0 == PBT_APMRESUMEAUTOMATIC {
                    self.arm_update_timer();
                }
                return Some(LRESULT(1));
            }
            WM_QUERYENDSESSION | WM_ENDSESSION => {
                return session_message(&mut Session(self), message, wparam.0, lparam.0)
                    .map(LRESULT);
            }
            // The core's own window decides about closing.
            WM_CLOSE => {}
            _ => return None,
        }
        Some(LRESULT(0))
    }
}

struct Session<'a>(&'a Shell);

impl SessionSystem for Session<'_> {
    fn release_instance(&mut self) {
        self.0.emit(ShellEvent::ReleaseInstance);
    }
    fn register_restart(&mut self, flags: u32) -> io::Result<()> {
        (self.0.0.register_restart)(flags)
    }
    fn quit(&mut self) {
        self.0.shutdown();
        self.0.emit(ShellEvent::EndSession);
    }
}

const CLASS: PCWSTR = w!("LivelyRust.Shell.Window");

/// A hidden top-level window: message-only windows get no broadcasts.
fn create_window() -> io::Result<Window> {
    let class = WNDCLASSW {
        lpfnWndProc: Some(procedure),
        lpszClassName: CLASS,
        ..Default::default()
    };
    // SAFETY: the procedure and class name are static. The class stays
    // registered for the life of the process.
    unsafe {
        if RegisterClassW(&class) == 0 {
            let error = windows::core::Error::from_thread();
            if error.code() != ERROR_CLASS_ALREADY_EXISTS.to_hresult() {
                return Err(io_error(error));
            }
        }
        CreateWindowExW(
            WS_EX_TOOLWINDOW,
            CLASS,
            w!("Lively shell"),
            WS_POPUP,
            0,
            0,
            0,
            0,
            None,
            None,
            None,
            None,
        )
        .map(Window)
        .map_err(io_error)
    }
}

unsafe extern "system" fn procedure(
    window: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    // SAFETY: the user data is null or the box set in `with_backends`, used only
    // on the window's thread and freed exactly once.
    let inner = unsafe {
        let link = GetWindowLongPtrW(window, GWLP_USERDATA) as *mut Weak<Inner>;
        if link.is_null() {
            None
        } else if message == WM_NCDESTROY {
            SetWindowLongPtrW(window, GWLP_USERDATA, 0);
            drop(Box::from_raw(link));
            None
        } else {
            (*link).upgrade()
        }
    };
    if let Some(inner) = inner
        && let Some(result) = Shell(inner).message(message, wparam, lparam)
    {
        return result;
    }
    // SAFETY: unchanged parameters.
    unsafe { DefWindowProcW(window, message, wparam, lparam) }
}

#[cfg(test)]
mod tests {
    use std::time::Instant;

    use super::*;

    type Log = Rc<RefCell<Vec<String>>>;

    struct FakeIcon {
        log: Log,
        failures: u32,
    }

    impl NotificationIcon for FakeIcon {
        fn set(&mut self, visible: bool, paused: bool) -> io::Result<()> {
            if self.failures > 0 {
                self.failures -= 1;
                self.log.borrow_mut().push("icon failed".into());
                return Err(io::Error::other("Explorer is busy"));
            }
            self.log
                .borrow_mut()
                .push(format!("icon {visible} {paused}"));
            Ok(())
        }
        fn balloon(&mut self, title: &str, message: &str, _: u32) -> io::Result<()> {
            self.log
                .borrow_mut()
                .push(format!("balloon {title}: {message}"));
            Ok(())
        }
    }

    struct FakeTaskbar(Log);

    impl TaskbarSystem for FakeTaskbar {
        fn apply_all(&mut self, accent: crate::taskbar::Accent) -> io::Result<()> {
            self.0.borrow_mut().push(format!("apply {}", accent.state));
            Ok(())
        }
        fn reset_all(&mut self) -> io::Result<()> {
            self.0.borrow_mut().push("reset".into());
            Ok(())
        }
    }

    struct Fixture {
        log: Log,
        events: Rc<RefCell<Vec<ShellEvent>>>,
        clock: Rc<Cell<u64>>,
        windows_theme: Rc<Cell<AppTheme>>,
        icon_failures: u32,
        config: ShellConfig,
    }

    impl Fixture {
        fn new() -> Self {
            Self {
                log: Log::default(),
                events: Rc::default(),
                clock: Rc::new(Cell::new(1_000)),
                windows_theme: Rc::new(Cell::new(AppTheme::Light)),
                icon_failures: 0,
                config: ShellConfig {
                    packaged: false,
                    debug_build: false,
                    tray_visible: true,
                    app_theme: AppTheme::Auto,
                    taskbar_theme: TaskbarTheme::none,
                },
            }
        }

        fn shell(&self) -> Shell {
            let events = self.events.clone();
            self.shell_with(move |_, event| events.borrow_mut().push(event))
        }

        fn shell_with(&self, handler: impl Fn(&Shell, ShellEvent) + 'static) -> Shell {
            let (icon_log, failures) = (self.log.clone(), self.icon_failures);
            let (clock, theme) = (self.clock.clone(), self.windows_theme.clone());
            let restart_log = self.log.clone();
            let backends = Backends {
                icon: Box::new(move |_, _| {
                    Ok(Box::new(FakeIcon {
                        log: icon_log,
                        failures,
                    }) as Box<dyn NotificationIcon>)
                }),
                taskbar: Box::new(FakeTaskbar(self.log.clone())),
                windows_version: (10, 0, 19045, 0),
                taskbar_conflict: None,
                windows_theme: Box::new(move || theme.get()),
                register_restart: Box::new(move |flags| {
                    restart_log.borrow_mut().push(format!("restart {flags}"));
                    Ok(())
                }),
                clock: Box::new(move || Duration::from_secs(clock.get())),
            };
            Shell::with_backends(
                self.config.clone(),
                backends,
                |key| format!("t:{key}"),
                handler,
            )
            .unwrap()
        }

        fn log(&self) -> Vec<String> {
            std::mem::take(&mut self.log.borrow_mut())
        }

        fn events(&self) -> Vec<ShellEvent> {
            std::mem::take(&mut self.events.borrow_mut())
        }
    }

    /// Deliver to the shell's own window only.
    fn send(shell: &Shell, message: u32, wparam: usize, lparam: isize) -> isize {
        // SAFETY: our own window on this thread; scalar parameters.
        unsafe {
            SendMessageW(
                shell.window(),
                message,
                Some(WPARAM(wparam)),
                Some(LPARAM(lparam)),
            )
        }
        .0
    }

    fn pump() {
        let mut message = MSG::default();
        // SAFETY: an ordinary message loop step on this thread.
        unsafe {
            while PeekMessageW(&mut message, None, 0, 0, PM_REMOVE).as_bool() {
                DispatchMessageW(&message);
            }
        }
    }

    fn pump_until(mut done: impl FnMut() -> bool) {
        let began = Instant::now();
        while !done() {
            assert!(began.elapsed() < Duration::from_secs(10), "timed out");
            std::thread::sleep(Duration::from_millis(20));
            pump();
        }
    }

    #[test]
    fn creation_shows_the_icon_and_drop_removes_it() {
        let fixture = Fixture::new();
        let shell = fixture.shell();
        assert_eq!(fixture.log(), ["icon true false"]);
        let window = shell.window();
        drop(shell);
        assert_eq!(fixture.log(), ["icon false false"]);
        // SAFETY: IsWindow accepts any handle value.
        assert!(!unsafe { IsWindow(Some(window)) }.as_bool());
    }

    #[test]
    fn a_hidden_icon_is_not_shown() {
        let mut fixture = Fixture::new();
        fixture.config.tray_visible = false;
        let shell = fixture.shell();
        assert_eq!(fixture.log(), ["icon false false"]);
        shell.set_tray_visible(true);
        shell.set_paused(true);
        assert_eq!(fixture.log(), ["icon true false", "icon true true"]);
        assert!(shell.menu().unwrap().paused);
    }

    #[test]
    fn double_click_opens_and_other_ids_are_ignored() {
        let fixture = Fixture::new();
        let shell = fixture.shell();
        let double = WM_LBUTTONDBLCLK as isize;
        send(&shell, TRAY_CALLBACK, 99, double);
        send(&shell, TRAY_CALLBACK, 1, WM_LBUTTONUP as isize);
        assert!(fixture.events().is_empty());
        send(&shell, TRAY_CALLBACK, 1, double);
        assert_eq!(fixture.events(), [ShellEvent::Menu(Action::Open)]);
    }

    #[test]
    fn the_handler_can_call_back_into_the_shell() {
        let fixture = Fixture::new();
        let shell = fixture.shell_with(|shell, _| shell.set_paused(true));
        send(&shell, TRAY_CALLBACK, 1, WM_LBUTTONDBLCLK as isize);
        assert!(shell.menu().unwrap().paused);
    }

    #[test]
    fn taskbar_created_adds_the_icon_again() {
        let fixture = Fixture::new();
        let shell = fixture.shell();
        fixture.log();
        let taskbar_created = shell.0.taskbar_created;
        send(&shell, taskbar_created, 0, 0);
        pump();
        assert_eq!(fixture.log(), ["icon true false"]);
    }

    #[test]
    fn a_refused_icon_is_retried_and_is_not_fatal() {
        let mut fixture = Fixture::new();
        fixture.icon_failures = 2;
        let shell = fixture.shell();
        assert_eq!(fixture.log(), ["icon failed"]);
        send(&shell, WM_TIMER, ICON_TIMER, 0);
        assert_eq!(fixture.log(), ["icon failed"]);
        send(&shell, WM_TIMER, ICON_TIMER, 0);
        assert_eq!(fixture.log(), ["icon true false"]);
    }

    #[test]
    fn balloons_use_the_callers_texts() {
        let fixture = Fixture::new();
        let shell = fixture.shell();
        fixture.log();
        shell.wallpaper_error(true, "gone");
        shell.wallpaper_error(false, "gone");
        shell.update_checked(AppUpdateStatus::available, false);
        shell.update_checked(AppUpdateStatus::available, false);
        shell.set_texts(|key| format!("neu:{key}"));
        shell.wallpaper_error(false, "weg");
        assert_eq!(
            fixture.log(),
            [
                "balloon t:TextError: gone",
                "balloon Lively Wallpaper: t:TextUpdateAvailable",
                "balloon neu:TextError: weg"
            ]
        );
    }

    #[test]
    fn customise_follows_the_running_wallpapers() {
        let fixture = Fixture::new();
        let shell = fixture.shell();
        shell.wallpapers_changed([Some("properties.json")]);
        assert!(shell.menu().unwrap().has_properties);
        shell.wallpapers_changed([None]);
        assert!(!shell.menu().unwrap().has_properties);
    }

    #[test]
    fn update_checks_are_due_on_schedule() {
        let fixture = Fixture::new();
        let shell = fixture.shell();
        fixture.clock.set(1_029);
        send(&shell, WM_TIMER, UPDATE_TIMER, 0);
        assert!(fixture.events().is_empty());
        fixture.clock.set(1_030);
        send(&shell, WM_TIMER, UPDATE_TIMER, 0);
        assert_eq!(fixture.events(), [ShellEvent::UpdateCheckDue]);
        shell.update_checked(AppUpdateStatus::error, false);
        fixture.clock.set(1_030 + 1800);
        send(&shell, WM_POWERBROADCAST, PBT_APMRESUMEAUTOMATIC, 0);
        pump_until(|| !fixture.events.borrow().is_empty());
        assert_eq!(fixture.events(), [ShellEvent::UpdateCheckDue]);
    }

    #[test]
    fn the_taskbar_timer_runs_only_while_a_theme_is_active() {
        let fixture = Fixture::new();
        let shell = fixture.shell();
        fixture.log();
        assert!(!shell.0.state.borrow().taskbar_timer);
        shell.set_taskbar_theme(TaskbarTheme::clear).unwrap();
        pump_until(|| {
            fixture
                .log
                .borrow()
                .iter()
                .filter(|entry| *entry == "apply 2")
                .count()
                >= 2
        });
        fixture.log();
        send(&shell, WM_WTSSESSION_CHANGE, 7, 0);
        send(&shell, WM_WTSSESSION_CHANGE, WTS_SESSION_UNLOCK, 0);
        assert_eq!(fixture.log(), ["reset"]);
        shell.set_taskbar_theme(TaskbarTheme::none).unwrap();
        assert!(!shell.0.state.borrow().taskbar_timer);
        fixture.log();
        std::thread::sleep(Duration::from_millis(700));
        pump();
        assert!(fixture.log().is_empty());
    }

    #[test]
    fn windows_theme_changes_are_followed_while_auto() {
        let fixture = Fixture::new();
        let shell = fixture.shell();
        send(&shell, WM_SETTINGCHANGE, 0, 0);
        pump();
        assert!(fixture.events().is_empty());
        fixture.windows_theme.set(AppTheme::Dark);
        send(&shell, WM_SETTINGCHANGE, 0, 0);
        pump();
        assert_eq!(fixture.events(), [ShellEvent::ThemeChanged(AppTheme::Dark)]);
        shell.set_app_theme(AppTheme::Light);
        assert_eq!(
            fixture.events(),
            [ShellEvent::ThemeChanged(AppTheme::Light)]
        );
        assert_eq!(shell.theme(), Some(AppTheme::Light));
    }

    #[test]
    fn restart_manager_query_releases_and_answers_yes() {
        let fixture = Fixture::new();
        let shell = fixture.shell();
        fixture.log();
        assert_eq!(send(&shell, WM_QUERYENDSESSION, 0, 1), 1);
        assert_eq!(fixture.events(), [ShellEvent::ReleaseInstance]);
        assert_eq!(fixture.log(), ["restart 11"]);
    }

    #[test]
    fn end_session_cleans_up_before_the_core_quits() {
        let mut fixture = Fixture::new();
        fixture.config.taskbar_theme = TaskbarTheme::blur;
        let log = fixture.log.clone();
        let shell = fixture.shell_with(move |_, event| log.borrow_mut().push(format!("{event:?}")));
        assert_eq!(send(&shell, WM_QUERYENDSESSION, 0, 0), 1);
        fixture.log();
        send(&shell, WM_ENDSESSION, 0, 0);
        assert!(fixture.log().is_empty());
        send(&shell, WM_ENDSESSION, 1, 0);
        assert_eq!(fixture.log(), ["icon false false", "reset", "EndSession"]);
        // Nothing comes back after shutting down.
        shell.set_tray_visible(true);
        shell.set_taskbar_theme(TaskbarTheme::clear).unwrap();
        shell.shutdown();
        drop(shell);
        assert!(fixture.log().is_empty());
    }

    #[test]
    fn closing_the_hidden_window_is_ignored() {
        let fixture = Fixture::new();
        let shell = fixture.shell();
        send(&shell, WM_CLOSE, 0, 0);
        // SAFETY: IsWindow accepts any handle value.
        assert!(unsafe { IsWindow(Some(shell.window())) }.as_bool());
    }

    #[test]
    #[ignore = "shows the real tray icon for a moment on this desktop"]
    fn real_tray_icon_is_added_changed_and_removed() {
        // The real backends; theme `none` leaves the taskbar alone.
        let shell = Shell::new(Fixture::new().config, |key| key.to_owned(), |_, _| {}).unwrap();
        let retries = || shell.0.state.borrow().icon_retries;
        assert_eq!(retries(), 0, "the icon was not added");
        std::thread::sleep(Duration::from_millis(700));
        shell.set_paused(true);
        assert_eq!(retries(), 0);
        // Adding again, as after TaskbarCreated, must not fail.
        send(&shell, shell.0.taskbar_created, 0, 0);
        pump();
        assert_eq!(retries(), 0);
        std::thread::sleep(Duration::from_millis(700));
        shell.shutdown();
    }
}
