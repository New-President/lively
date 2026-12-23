//! The window's own title bar over the Mica material (UI-02, THEME-02, THEME-14).
//!
//! The page is drawn up to the top edge, with a search box and its own caption buttons in
//! that strip. Windows is told which part is which, so dragging, double click, snap layouts,
//! the system menu and the resize borders stay the system's. Upstream does the same with
//! `ExtendsContentIntoTitleBar` and `MicaBackdrop` (`MainWindow.xaml.cs:57-75`).
//!
//! Windows would draw its own buttons over ours for as long as the window has the style
//! `WS_SYSMENU`, so the style is taken away and the system menu is opened from here.
//!
//! Before Windows 11 the normal title bar stays, as in upstream where the title bar
//! cannot be customised. Nothing here polls: Windows reports every change as a message.
use std::cell::{Cell, RefCell};
use windows::{
    Win32::{
        Foundation::{COLORREF, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM},
        Graphics::{
            Dwm::{
                DWM_SYSTEMBACKDROP_TYPE, DWMSBT_MAINWINDOW, DWMSBT_NONE, DWMWA_CAPTION_COLOR,
                DWMWA_COLOR_DEFAULT, DWMWA_SYSTEMBACKDROP_TYPE, DWMWA_USE_IMMERSIVE_DARK_MODE,
                DWMWINDOWATTRIBUTE, DwmExtendFrameIntoClientArea, DwmSetWindowAttribute,
            },
            Gdi::{
                BLACK_BRUSH, ClientToScreen, FillRect, GetStockObject, HBRUSH, HDC, ScreenToClient,
            },
        },
        System::{
            LibraryLoader::GetModuleHandleW,
            Registry::{HKEY_CURRENT_USER, RRF_RT_REG_DWORD, RegGetValueW},
            Threading::GetCurrentThreadId,
        },
        UI::{
            Accessibility::{HCF_HIGHCONTRASTON, HIGHCONTRASTW},
            Controls::MARGINS,
            HiDpi::{GetDpiForWindow, GetSystemMetricsForDpi},
            Input::{
                KeyboardAndMouse::{
                    TME_LEAVE, TME_NONCLIENT, TRACKMOUSEEVENT, TrackMouseEvent, VK_SPACE,
                },
                RAWINPUTDEVICE, RIDEV_REMOVE, RegisterRawInputDevices,
            },
            Shell::{DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass},
            WindowsAndMessaging::*,
        },
    },
    core::{PCWSTR, w},
};

/// The height of the strip, in logical pixels: as tall as the caption buttons
/// (`MainWindow.strip` in `main.slint`).
pub const HEIGHT: i32 = 48;
/// The width of a caption button (`CaptionButton` in `title.slint`).
pub const BUTTON: i32 = 46;
/// The app icon at the start of the strip opens the system menu, as in any title bar.
const ICON_END: i32 = 42;
const SUBCLASS: usize = 0x4c56;
/// The first Windows 11, which can colour the caption.
const OWN_TITLE_BAR: u32 = 22000;
/// Windows 11 22H2, the first with `DWMWA_SYSTEMBACKDROP_TYPE`.
const MICA: u32 = 22621;

/// What the window draws behind its page.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub enum Backdrop {
    /// The title bar is Windows' own and the page is opaque.
    Native = 0,
    /// Own title bar over the plain background colour.
    Plain = 1,
    /// Own title bar and page over Mica.
    Mica = 2,
}

/// Which backdrop fits this PC. `mica`: Windows accepted the backdrop type (22H2).
pub fn choose(own: bool, transparency: bool, high_contrast: bool, mica: bool) -> Backdrop {
    if !own {
        Backdrop::Native
    } else if transparency && !high_contrast && mica {
        Backdrop::Mica
    } else {
        Backdrop::Plain
    }
}

/// The colours of the page: whether they are dark, and the plain background as `0xRRGGBB`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Colors {
    pub dark: bool,
    pub background: u32,
}

/// What the page has to draw differently.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Event {
    Backdrop(Backdrop),
    /// The caption button under the pointer (1 minimise, 2 maximise, 3 close, 0 none) and
    /// whether it is held down.
    Buttons {
        hot: i32,
        down: bool,
    },
    Maximized(bool),
}

type Changed = Box<dyn Fn(Event)>;

thread_local! {
    static HOOK: Cell<Option<HHOOK>> = const { Cell::new(None) };
    static WINDOW: Cell<isize> = const { Cell::new(0) };
    static COLORS: Cell<Colors> = const { Cell::new(Colors { dark: false, background: 0xff_ffff }) };
    static SHOWN: Cell<Backdrop> = const { Cell::new(Backdrop::Native) };
    /// Windows 11 or later: the title bar is drawn by the page.
    static OWN: Cell<bool> = const { Cell::new(false) };
    static CHANGED: RefCell<Option<Changed>> = const { RefCell::new(None) };
    /// Left edge and width of the search box in the strip, in logical pixels.
    static SEARCH: Cell<(f32, f32)> = const { Cell::new((0., 0.)) };
    static BUTTONS: Cell<(i32, bool)> = const { Cell::new((0, false)) };
    /// The caption button that was pressed and not yet let go.
    static PRESSED: Cell<i32> = const { Cell::new(0) };
    /// Kept from before the window lost `WS_SYSMENU`.
    static MENU: Cell<isize> = const { Cell::new(0) };
}

fn tell(event: Event) {
    CHANGED.with(|slot| {
        if let Some(changed) = slot.borrow().as_ref() {
            changed(event);
        }
    });
}

/// The search box moved. It is not for dragging the window.
pub fn set_search(left: f32, width: f32) {
    SEARCH.set((left, width));
}

pub fn windows_build() -> u32 {
    crate::settings_environment::windows_version().2
}

/// Take over the next top-level window this thread creates. winit creates and shows a window
/// in one step, so a hook on the creation is the only way without a flash of the old frame.
/// Returns the backdrop the window starts with; `changed` hears every later change, in the
/// middle of a window message.
pub fn prepare(colors: Colors, changed: impl Fn(Event) + 'static) -> Backdrop {
    CHANGED.with(|slot| *slot.borrow_mut() = Some(Box::new(changed)));
    COLORS.set(colors);
    let build = windows_build();
    OWN.set(build >= OWN_TITLE_BAR);
    let first = choose(OWN.get(), transparency(), high_contrast(), build >= MICA);
    SHOWN.set(first);
    // SAFETY: a hook on this thread only; `created` removes it at the first window.
    let hook = unsafe { SetWindowsHookExW(WH_CBT, Some(created), None, GetCurrentThreadId()) };
    HOOK.set(hook.ok());
    if HOOK.get().is_none() {
        OWN.set(false);
        SHOWN.set(Backdrop::Native);
    }
    SHOWN.get()
}

/// The theme of the window changed: recolour the caption and its buttons.
pub fn set_colors(colors: Colors) {
    if COLORS.replace(colors) != colors {
        apply(HWND(WINDOW.get() as *mut _));
    }
}

unsafe extern "system" fn created(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if code == HCBT_CREATEWND as i32 {
        let window = HWND(wparam.0 as *mut _);
        // SAFETY: for HCBT_CREATEWND `wparam` is the new window and `lparam` its CREATESTRUCT.
        let style = unsafe { (*(*(lparam.0 as *const CBT_CREATEWNDW)).lpcs).style } as u32;
        if style & (WS_CAPTION.0 | WS_CHILD.0) == WS_CAPTION.0 {
            // SAFETY: the window belongs to this thread and removes the subclass at its end.
            if unsafe { SetWindowSubclass(window, Some(procedure), SUBCLASS, 0) }.as_bool() {
                WINDOW.set(window.0 as isize);
            }
            if let Some(hook) = HOOK.take() {
                // SAFETY: the hook set by `prepare`, removed once.
                let _ = unsafe { UnhookWindowsHookEx(hook) };
            }
        }
    }
    // SAFETY: passes the call on unchanged.
    unsafe { CallNextHookEx(None, code, wparam, lparam) }
}

fn set<T>(window: HWND, attribute: DWMWINDOWATTRIBUTE, value: T) -> bool {
    // SAFETY: the value outlives the call and its size is passed with it.
    unsafe {
        DwmSetWindowAttribute(
            window,
            attribute,
            (&raw const value).cast(),
            size_of::<T>() as u32,
        )
    }
    .is_ok()
}

fn transparency() -> bool {
    let (mut value, mut size) = (1u32, 4u32);
    // SAFETY: reads one DWORD into `value`; a missing value leaves the default, on.
    let _ = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            w!("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize"),
            w!("EnableTransparency"),
            RRF_RT_REG_DWORD,
            None,
            Some((&raw mut value).cast()),
            Some(&mut size),
        )
    };
    value != 0
}

fn high_contrast() -> bool {
    let mut info = HIGHCONTRASTW {
        cbSize: size_of::<HIGHCONTRASTW>() as u32,
        ..Default::default()
    };
    // SAFETY: `info` is writable and states its size.
    unsafe {
        SystemParametersInfoW(
            SPI_GETHIGHCONTRAST,
            info.cbSize,
            Some((&raw mut info).cast()),
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
        )
    }
    .is_ok()
        && info.dwFlags.contains(HCF_HIGHCONTRASTON)
}

/// Colour the frame and choose the backdrop; report it when it differs from the last one.
fn apply(window: HWND) {
    if window.is_invalid() {
        return;
    }
    let colors = COLORS.get();
    set(
        window,
        DWMWA_USE_IMMERSIVE_DARK_MODE,
        i32::from(colors.dark),
    );
    let mut backdrop = choose(
        OWN.get(),
        transparency(),
        high_contrast(),
        windows_build() >= MICA,
    );
    if backdrop != Backdrop::Native {
        let wanted: DWM_SYSTEMBACKDROP_TYPE = if backdrop == Backdrop::Mica {
            DWMSBT_MAINWINDOW
        } else {
            DWMSBT_NONE
        };
        if !set(window, DWMWA_SYSTEMBACKDROP_TYPE, wanted) {
            backdrop = Backdrop::Plain;
        }
        let [_, red, green, blue] = colors.background.to_be_bytes();
        let caption = if backdrop == Backdrop::Mica {
            DWMWA_COLOR_DEFAULT
        } else {
            u32::from_be_bytes([0, blue, green, red])
        };
        set(window, DWMWA_CAPTION_COLOR, COLORREF(caption));
        let margins = if backdrop == Backdrop::Mica {
            MARGINS {
                cxLeftWidth: -1,
                cxRightWidth: -1,
                cyTopHeight: -1,
                cyBottomHeight: -1,
            }
        } else {
            MARGINS {
                cyTopHeight: scaled(window, HEIGHT),
                ..Default::default()
            }
        };
        // SAFETY: plain data for a live window of this thread.
        let _ = unsafe { DwmExtendFrameIntoClientArea(window, &margins) };
    }
    if SHOWN.replace(backdrop) != backdrop {
        tell(Event::Backdrop(backdrop));
    }
}

fn dpi(window: HWND) -> u32 {
    // SAFETY: a query; an invalid window gives 0.
    unsafe { GetDpiForWindow(window) }.max(96)
}

fn scaled(window: HWND, value: i32) -> i32 {
    value * dpi(window) as i32 / 96
}

/// The program's own icon, for the title bar, the taskbar and Alt+Tab. winit's window class has
/// none, and Windows does not look into the program by itself.
fn set_icons(window: HWND) {
    let dpi = dpi(window);
    // SAFETY: icon 1 is a resource of this program (build.rs). The window keeps the new icon
    // until the next one replaces it; the one it gives back was made here.
    unsafe {
        let Ok(program) = GetModuleHandleW(None) else {
            return;
        };
        for (kind, metric) in [(ICON_SMALL, SM_CXSMICON), (ICON_BIG, SM_CXICON)] {
            let size = GetSystemMetricsForDpi(metric, dpi);
            let name = PCWSTR(std::ptr::without_provenance(1));
            if let Ok(icon) = LoadImageW(
                Some(program.into()),
                name,
                IMAGE_ICON,
                size,
                size,
                LR_DEFAULTCOLOR,
            ) {
                let old = SendMessageW(
                    window,
                    WM_SETICON,
                    Some(WPARAM(kind as usize)),
                    Some(LPARAM(icon.0 as isize)),
                );
                if old.0 != 0 {
                    let _ = DestroyIcon(HICON(old.0 as *mut _));
                }
            }
        }
    }
}

/// winit asks for raw mouse and keyboard input, which the interface does not use. It costs a
/// wake-up for each movement, and while it is on and the window is in front, Windows does not
/// call this program's own keyboard hook, with which any key ends the eye-dropper (PROP-29).
fn stop_raw_input() {
    // Mouse and keyboard on the page of generic desktop devices.
    let devices = [2, 6].map(|usage| RAWINPUTDEVICE {
        usUsagePage: 1,
        usUsage: usage,
        dwFlags: RIDEV_REMOVE,
        hwndTarget: HWND::default(),
    });
    // SAFETY: plain structures, whose size is passed along. Without it all still works, but
    // for that key.
    let _ = unsafe { RegisterRawInputDevices(&devices, size_of::<RAWINPUTDEVICE>() as u32) };
}

fn borders(window: HWND) -> (i32, i32) {
    let dpi = dpi(window);
    // SAFETY: queries only.
    unsafe {
        let padding = GetSystemMetricsForDpi(SM_CXPADDEDBORDER, dpi);
        (
            GetSystemMetricsForDpi(SM_CXSIZEFRAME, dpi) + padding,
            GetSystemMetricsForDpi(SM_CYSIZEFRAME, dpi) + padding,
        )
    }
}

fn maximized(window: HWND) -> bool {
    // SAFETY: a query on a live window.
    unsafe { IsZoomed(window) }.as_bool()
}

/// What Windows has to know about the window to say which part a point is on.
struct Layout {
    width: i32,
    height: i32,
    /// The resize borders at the sides and at the top and bottom; 0 while maximised.
    border: (i32, i32),
    maximized: bool,
    dpi: u32,
    search: (f32, f32),
}

impl Layout {
    fn of(window: HWND) -> Self {
        let mut area = RECT::default();
        // SAFETY: the client bounds are written to a local rectangle.
        let _ = unsafe { GetClientRect(window, &mut area) };
        let maximized = maximized(window);
        Self {
            width: area.right,
            height: area.bottom,
            border: if maximized { (0, 0) } else { borders(window) },
            maximized,
            dpi: dpi(window),
            search: SEARCH.get(),
        }
    }

    fn scaled(&self, value: f32) -> i32 {
        (value * self.dpi as f32 / 96.).round() as i32
    }

    fn hit(&self, mut point: POINT) -> u32 {
        // ScreenToClient can leave a sliver of the maximised frame outside the
        // client. Extend the caption to those pixels without moving its buttons.
        if self.maximized {
            point.y = point.y.max(0);
            point.x = point.x.min(self.width - 1);
        }
        let strip = point.y < self.scaled(HEIGHT as f32);
        // From the right: 0 close, 1 maximise, 2 minimise.
        let button = (self.width - 1 - point.x) / self.scaled(BUTTON as f32);
        let on_button = strip && point.x < self.width && button < 3;
        // The buttons reach closer to the edges, so that the corner of the window closes it.
        let (wide, high) = if on_button {
            (self.border.0 / 4, self.border.1 / 4)
        } else {
            self.border
        };
        let (left, right) = (point.x < wide, point.x >= self.width - wide);
        if point.y < high {
            return match (left, right) {
                (true, _) => HTTOPLEFT,
                (_, true) => HTTOPRIGHT,
                _ => HTTOP,
            };
        }
        if point.y >= self.height - high {
            return match (left, right) {
                (true, _) => HTBOTTOMLEFT,
                (_, true) => HTBOTTOMRIGHT,
                _ => HTBOTTOM,
            };
        }
        if left {
            return HTLEFT;
        }
        if right {
            return HTRIGHT;
        }
        let (start, width) = self.search;
        if !strip {
            HTCLIENT
        } else if on_button {
            [HTCLOSE, HTMAXBUTTON, HTMINBUTTON][button as usize]
        } else if width > 0. && (self.scaled(start)..self.scaled(start + width)).contains(&point.x)
        {
            HTCLIENT
        } else if point.x < self.scaled(ICON_END as f32) {
            HTSYSMENU
        } else {
            HTCAPTION
        }
    }
}

fn button_at(hit: u32) -> i32 {
    match hit {
        HTMINBUTTON => 1,
        HTMAXBUTTON => 2,
        HTCLOSE => 3,
        _ => 0,
    }
}

fn show_buttons(hot: i32, down: bool) {
    if BUTTONS.replace((hot, down)) != (hot, down) {
        tell(Event::Buttons { hot, down });
    }
}

/// Do what a caption button does (1 minimise, 2 maximise or restore, 3 close). Posted, so
/// that it may be called from the page.
pub fn press(button: i32) {
    let window = HWND(WINDOW.get() as *mut _);
    if window.is_invalid() {
        return;
    }
    match button {
        1 => command(window, SC_MINIMIZE),
        2 if maximized(window) => command(window, SC_RESTORE),
        2 => command(window, SC_MAXIMIZE),
        3 => command(window, SC_CLOSE),
        _ => {}
    }
}

fn command(window: HWND, command: u32) {
    // SAFETY: messages without pointers to a window of this thread.
    let _ = unsafe {
        if command == SC_CLOSE {
            PostMessageW(Some(window), WM_CLOSE, WPARAM(0), LPARAM(0))
        } else {
            PostMessageW(
                Some(window),
                WM_SYSCOMMAND,
                WPARAM(command as usize),
                LPARAM(0),
            )
        }
    };
}

/// The system menu at a point of the screen, with the entries that fit the window.
fn system_menu(window: HWND, at: POINT) {
    let menu = HMENU(MENU.get() as *mut _);
    if menu.is_invalid() {
        return;
    }
    let zoomed = maximized(window);
    // SAFETY: the menu belongs to this window, and the call returns the chosen command.
    let chosen = unsafe {
        for (item, usable) in [
            (SC_RESTORE, zoomed),
            (SC_MOVE, !zoomed),
            (SC_SIZE, !zoomed),
            (SC_MINIMIZE, true),
            (SC_MAXIMIZE, !zoomed),
            (SC_CLOSE, true),
        ] {
            let state = if usable { MF_ENABLED } else { MF_GRAYED };
            let _ = EnableMenuItem(menu, item, MF_BYCOMMAND | state);
        }
        TrackPopupMenu(
            menu,
            TPM_RETURNCMD | TPM_RIGHTBUTTON,
            at.x,
            at.y,
            None,
            window,
            None,
        )
    };
    if chosen.0 != 0 {
        command(window, chosen.0 as u32);
    }
}

/// Below the icon, where the keyboard and a click on the icon open the menu.
fn menu_corner(window: HWND) -> POINT {
    let mut at = POINT {
        x: 0,
        y: scaled(window, HEIGHT),
    };
    // SAFETY: `at` is writable.
    let _ = unsafe { ClientToScreen(window, &mut at) };
    at
}

fn screen_point(lparam: LPARAM) -> POINT {
    POINT {
        x: i32::from(lparam.0 as i16),
        y: i32::from((lparam.0 >> 16) as i16),
    }
}

unsafe extern "system" fn procedure(
    window: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    _: usize,
    _: usize,
) -> LRESULT {
    // SAFETY: forwards the message unchanged.
    let next = || unsafe { DefSubclassProc(window, message, wparam, lparam) };
    match message {
        WM_NCDESTROY => {
            // SAFETY: the last message of the window this subclass belongs to.
            let _ = unsafe { RemoveWindowSubclass(window, Some(procedure), SUBCLASS) };
            WINDOW.set(0);
            return next();
        }
        WM_CREATE => {
            let result = next();
            apply(window);
            set_icons(window);
            stop_raw_input();
            if OWN.get() {
                // SAFETY: a window of this thread. The menu stays its own when the style goes.
                unsafe {
                    MENU.set(GetSystemMenu(window, false).0 as isize);
                    // `WM_STYLECHANGING` takes the menu away.
                    let style = GetWindowLongPtrW(window, GWL_STYLE);
                    SetWindowLongPtrW(window, GWL_STYLE, style);
                }
            }
            return result;
        }
        // The transparency, theme or contrast setting may have changed. winit has just
        // coloured the frame after Windows, so the app's own theme is applied again.
        WM_SETTINGCHANGE | WM_THEMECHANGED => {
            let result = next();
            apply(window);
            return result;
        }
        WM_DPICHANGED => {
            let result = next();
            apply(window);
            set_icons(window);
            return result;
        }
        _ if !OWN.get() => return next(),
        _ => {}
    }
    match message {
        WM_NCCALCSIZE => {
            // Slint tells winit the window is frameless. The Win32 styles still
            // provide snap and caption buttons, while winit sizes the client directly.
            if maximized(window) {
                // rgrc[0] is also the first field of NCCALCSIZE_PARAMS.
                // SAFETY: either form of this message starts with a writable RECT.
                let area = unsafe { &mut *(lparam.0 as *mut RECT) };
                let (wide, high) = borders(window);
                area.left += wide;
                area.right -= wide;
                area.top += high;
                area.bottom -= high;
            }
            LRESULT(0)
        }
        WM_NCHITTEST => {
            let mut point = screen_point(lparam);
            // SAFETY: `point` is writable.
            let _ = unsafe { ScreenToClient(window, &mut point) };
            LRESULT(Layout::of(window).hit(point) as isize)
        }
        // Windows asks before every change of the style; winit puts the menu back otherwise.
        WM_STYLECHANGING if wparam.0 as i32 == GWL_STYLE.0 => {
            // SAFETY: for this message `lparam` is a writable STYLESTRUCT.
            unsafe { (*(lparam.0 as *mut STYLESTRUCT)).styleNew &= !WS_SYSMENU.0 };
            next()
        }
        WM_SIZE => {
            match wparam.0 as u32 {
                SIZE_MAXIMIZED => tell(Event::Maximized(true)),
                SIZE_RESTORED => tell(Event::Maximized(false)),
                _ => {}
            }
            next()
        }
        WM_NCMOUSEMOVE => {
            let hot = button_at(wparam.0 as u32);
            show_buttons(hot, hot != 0 && hot == PRESSED.get());
            let mut track = TRACKMOUSEEVENT {
                cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
                dwFlags: TME_LEAVE | TME_NONCLIENT,
                hwndTrack: window,
                dwHoverTime: 0,
            };
            // SAFETY: the structure states its size and names a window of this thread.
            let _ = unsafe { TrackMouseEvent(&mut track) };
            next()
        }
        WM_NCMOUSELEAVE => {
            PRESSED.set(0);
            show_buttons(0, false);
            next()
        }
        WM_NCLBUTTONDOWN | WM_NCLBUTTONDBLCLK => {
            let hit = wparam.0 as u32;
            let button = button_at(hit);
            PRESSED.set(button);
            if button != 0 {
                // The default would draw and follow buttons of its own.
                show_buttons(button, true);
                return LRESULT(0);
            }
            if hit == HTSYSMENU {
                if message == WM_NCLBUTTONDBLCLK {
                    command(window, SC_CLOSE);
                } else {
                    system_menu(window, menu_corner(window));
                }
                return LRESULT(0);
            }
            next()
        }
        WM_NCLBUTTONUP if button_at(wparam.0 as u32) != 0 => {
            let button = button_at(wparam.0 as u32);
            show_buttons(button, false);
            if PRESSED.replace(0) == button {
                press(button);
            }
            LRESULT(0)
        }
        WM_NCRBUTTONUP
            if matches!(wparam.0 as u32, HTCAPTION | HTSYSMENU)
                || button_at(wparam.0 as u32) != 0 =>
        {
            system_menu(window, screen_point(lparam));
            LRESULT(0)
        }
        // Alt+Space.
        WM_SYSKEYDOWN if wparam.0 == usize::from(VK_SPACE.0) => {
            system_menu(window, menu_corner(window));
            LRESULT(0)
        }
        WM_SYSCHAR if wparam.0 == usize::from(VK_SPACE.0) => LRESULT(0),
        // winit's class has no brush; black without alpha shows the backdrop, not white.
        WM_ERASEBKGND => {
            let mut area = RECT::default();
            // SAFETY: for this message `wparam` is the device context to draw into.
            unsafe {
                let _ = GetClientRect(window, &mut area);
                FillRect(
                    HDC(wparam.0 as *mut _),
                    &area,
                    HBRUSH(GetStockObject(BLACK_BRUSH).0),
                );
            }
            LRESULT(1)
        }
        _ => next(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mica_needs_windows_11_transparency_and_normal_contrast() {
        assert_eq!(choose(false, true, false, true), Backdrop::Native);
        assert_eq!(choose(true, true, false, true), Backdrop::Mica);
        assert_eq!(choose(true, false, false, true), Backdrop::Plain);
        assert_eq!(choose(true, true, true, true), Backdrop::Plain);
        assert_eq!(choose(true, true, false, false), Backdrop::Plain);
    }

    #[test]
    fn every_part_of_the_strip_has_its_own_meaning() {
        let mut layout = Layout {
            width: 1000,
            height: 800,
            border: (8, 8),
            maximized: false,
            dpi: 96,
            search: (320., 360.),
        };
        let hit = |layout: &Layout, x, y| layout.hit(POINT { x, y });
        assert_eq!(hit(&layout, 20, 24), HTSYSMENU);
        assert_eq!(hit(&layout, 100, 24), HTCAPTION);
        assert_eq!(hit(&layout, 319, 24), HTCAPTION);
        assert_eq!(hit(&layout, 320, 24), HTCLIENT);
        assert_eq!(hit(&layout, 679, 24), HTCLIENT);
        assert_eq!(hit(&layout, 680, 24), HTCAPTION);
        assert_eq!(hit(&layout, 861, 24), HTCAPTION);
        assert_eq!(hit(&layout, 862, 24), HTMINBUTTON);
        assert_eq!(hit(&layout, 908, 24), HTMAXBUTTON);
        assert_eq!(hit(&layout, 954, 24), HTCLOSE);
        assert_eq!(hit(&layout, 500, 48), HTCLIENT);
        // The window can be sized at every edge, also beside the buttons.
        assert_eq!(hit(&layout, 0, 0), HTTOPLEFT);
        assert_eq!(hit(&layout, 500, 7), HTTOP);
        assert_eq!(hit(&layout, 999, 0), HTTOPRIGHT);
        assert_eq!(hit(&layout, 960, 1), HTTOP);
        assert_eq!(hit(&layout, 960, 4), HTCLOSE);
        assert_eq!(hit(&layout, 3, 400), HTLEFT);
        assert_eq!(hit(&layout, 995, 400), HTRIGHT);
        assert_eq!(hit(&layout, 500, 799), HTBOTTOM);
        // Maximised, the corner of the screen closes the window.
        layout.border = (0, 0);
        layout.maximized = true;
        assert_eq!(hit(&layout, 999, 0), HTCLOSE);
        assert_eq!(hit(&layout, 0, 0), HTSYSMENU);
        // The search box is hidden on pages without one.
        layout.search = (500., 0.);
        assert_eq!(hit(&layout, 500, 24), HTCAPTION);
        // Everything grows with the scale of the display.
        layout.dpi = 192;
        assert_eq!(hit(&layout, 999 - 2 * 46, 24), HTMAXBUTTON);
        assert_eq!(hit(&layout, 80, 90), HTSYSMENU);
    }

    #[test]
    fn maximized_caption_buttons_reach_the_screen_edges() {
        for (dpi, inset) in [(96, 8), (144, 12), (192, 16)] {
            let layout = Layout {
                width: 1000,
                height: 800,
                border: (0, 0),
                maximized: true,
                dpi,
                search: (0., 0.),
            };
            let width = layout.scaled(BUTTON as f32);
            let height = layout.scaled(HEIGHT as f32);
            let hit = |x, y| layout.hit(POINT { x, y });
            for y in -inset..height {
                assert_eq!(hit(1000 - 3 * width, y), HTMINBUTTON);
                assert_eq!(hit(1000 - 2 * width, y), HTMAXBUTTON);
                assert_eq!(hit(1000 - width, y), HTCLOSE);
                assert_eq!(hit(999 + inset, y), HTCLOSE);
            }
            assert_eq!(hit(1000 - 3 * width - 1, 0), HTCAPTION);
            assert_eq!(hit(999 + inset, height), HTCLIENT);
        }
    }
}
