//! The window's own title bar over the Mica material (UI-02, THEME-02, THEME-14).
//!
//! The page is drawn up to the top edge, and Windows itself draws the caption buttons into
//! that strip, so snap layouts, the system menu, double click and the resize borders stay
//! the system's. Upstream does the same with `ExtendsContentIntoTitleBar` and
//! `MicaBackdrop` (`MainWindow.xaml.cs:57-75`).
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
                DWMWINDOWATTRIBUTE, DwmDefWindowProc, DwmExtendFrameIntoClientArea,
                DwmSetWindowAttribute,
            },
            Gdi::{BLACK_BRUSH, FillRect, GetStockObject, HBRUSH, HDC, ScreenToClient},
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
            Shell::{DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass},
            WindowsAndMessaging::*,
        },
    },
    core::{PCWSTR, w},
};

/// The height of the strip, in logical pixels: as tall as the caption buttons.
pub const HEIGHT: i32 = 32;
/// The app icon at the start of the strip opens the system menu, as in any title bar.
const ICON_END: i32 = 36;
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

type Changed = Box<dyn Fn(Backdrop)>;

thread_local! {
    static HOOK: Cell<Option<HHOOK>> = const { Cell::new(None) };
    static WINDOW: Cell<isize> = const { Cell::new(0) };
    static COLORS: Cell<Colors> = const { Cell::new(Colors { dark: false, background: 0xff_ffff }) };
    static SHOWN: Cell<Backdrop> = const { Cell::new(Backdrop::Native) };
    /// Windows 11 or later: the title bar is drawn by the page.
    static OWN: Cell<bool> = const { Cell::new(false) };
    static CHANGED: RefCell<Option<Changed>> = const { RefCell::new(None) };
}

pub fn windows_build() -> u32 {
    crate::settings_environment::windows_version().2
}

/// Take over the next top-level window this thread creates. winit creates and shows a window
/// in one step, so a hook on the creation is the only way without a flash of the old frame.
/// Returns the backdrop the window starts with; `changed` hears every later one, in the
/// middle of a window message.
pub fn prepare(colors: Colors, changed: impl Fn(Backdrop) + 'static) -> Backdrop {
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
        CHANGED.with(|slot| {
            if let Some(changed) = slot.borrow().as_ref() {
                changed(backdrop);
            }
        });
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

fn client_hit(window: HWND, point: POINT) -> u32 {
    if !maximized(window) {
        let mut area = RECT::default();
        // SAFETY: the client bounds are written to a local rectangle.
        let _ = unsafe { GetClientRect(window, &mut area) };
        let (wide, high) = borders(window);
        let left = point.x < wide;
        let right = point.x >= area.right - wide;
        if point.y < high {
            return if left {
                HTTOPLEFT
            } else if right {
                HTTOPRIGHT
            } else {
                HTTOP
            };
        }
        if point.y >= area.bottom - high {
            return if left {
                HTBOTTOMLEFT
            } else if right {
                HTBOTTOMRIGHT
            } else {
                HTBOTTOM
            };
        }
        if left {
            return HTLEFT;
        }
        if right {
            return HTRIGHT;
        }
    }
    if point.y >= scaled(window, HEIGHT) {
        HTCLIENT
    } else if point.x < scaled(window, ICON_END) {
        HTSYSMENU
    } else {
        HTCAPTION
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
        WM_NCHITTEST | WM_NCMOUSELEAVE | WM_NCMOUSEMOVE..=WM_NCMBUTTONDBLCLK => {
            let mut result = LRESULT(0);
            // SAFETY: `result` is writable. DWM owns the caption buttons and their hover.
            if unsafe { DwmDefWindowProc(window, message, wparam, lparam, &mut result) }.as_bool() {
                return result;
            }
            if message != WM_NCHITTEST {
                return next();
            }
            let mut point = POINT {
                x: i32::from(lparam.0 as i16),
                y: i32::from((lparam.0 >> 16) as i16),
            };
            // SAFETY: `point` is writable.
            let _ = unsafe { ScreenToClient(window, &mut point) };
            LRESULT(client_hit(window, point) as isize)
        }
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
}
