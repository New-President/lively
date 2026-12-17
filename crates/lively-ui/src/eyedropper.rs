//! Eye-dropper for colour properties (PROP-29).
//!
//! Upstream (`EyeDropper.xaml.cs`, `ColorPickerButton.xaml.cs`): a small window
//! follows the cursor and shows the colour under it as `rgb(r, g, b)`. A left
//! click picks that colour; any other mouse button cancels; the click never reaches
//! the window below. The Rust version also cancels on any key press (the row's
//! "or key") and swallows the matching button release, so the window below never
//! sees half a click.
//!
//! The decisions are in [`Dropper`], which has no Windows calls and is tested
//! directly. [`pick`] wraps it in a low-level mouse and keyboard hook plus a
//! preview window on the calling thread. Nothing polls: the thread sleeps in
//! `GetMessage`, the hooks post a wake-up, and cursor moves are coalesced.

/// A colour as the preview window shows it and the property stores it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rgb {
    pub r: u8,
    pub g: u8,
    pub b: u8,
}

impl Rgb {
    /// `EyeDropper.SetPreviewColor`: `rgb(r, g, b)`.
    pub fn css(self) -> String {
        format!("rgb({}, {}, {})", self.r, self.g, self.b)
    }

    /// `ColorExtensions.ToHex`: `#RRGGBB`, upper case.
    pub fn hex(self) -> String {
        format!("#{:02X}{:02X}{:02X}", self.r, self.g, self.b)
    }

    /// A GDI `COLORREF` is `0x00BBGGRR`.
    pub fn from_colorref(value: u32) -> Self {
        Self {
            r: (value & 0xff) as u8,
            g: ((value >> 8) & 0xff) as u8,
            b: ((value >> 16) & 0xff) as u8,
        }
    }
}

/// The mouse buttons that can be pressed during the pick.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Button {
    Left,
    Right,
    Middle,
    X,
}

/// What a low-level mouse message means to the eye-dropper.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MouseEvent {
    Move,
    Down(Button),
    Up(Button),
}

const WM_MOUSEMOVE: u32 = 0x0200;
const WM_LBUTTONDOWN: u32 = 0x0201;
const WM_LBUTTONUP: u32 = 0x0202;
const WM_RBUTTONDOWN: u32 = 0x0204;
const WM_RBUTTONUP: u32 = 0x0205;
const WM_MBUTTONDOWN: u32 = 0x0207;
const WM_MBUTTONUP: u32 = 0x0208;
const WM_XBUTTONDOWN: u32 = 0x020B;
const WM_XBUTTONUP: u32 = 0x020C;

/// Translates a `WH_MOUSE_LL` message. The wheel is not a button, so it passes.
pub fn decode_mouse(message: u32) -> Option<MouseEvent> {
    Some(match message {
        WM_MOUSEMOVE => MouseEvent::Move,
        WM_LBUTTONDOWN => MouseEvent::Down(Button::Left),
        WM_LBUTTONUP => MouseEvent::Up(Button::Left),
        WM_RBUTTONDOWN => MouseEvent::Down(Button::Right),
        WM_RBUTTONUP => MouseEvent::Up(Button::Right),
        WM_MBUTTONDOWN => MouseEvent::Down(Button::Middle),
        WM_MBUTTONUP => MouseEvent::Up(Button::Middle),
        WM_XBUTTONDOWN => MouseEvent::Down(Button::X),
        WM_XBUTTONUP => MouseEvent::Up(Button::X),
        _ => return None,
    })
}

/// What the hook must do with one message.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Reaction {
    /// The message must not reach the window below.
    pub swallow: bool,
    /// The preview thread has something to do.
    pub wake: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Phase {
    Active,
    /// Decided; waiting for this button's release so it can be swallowed too.
    Draining(Button),
    Done,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Decision {
    Pick((i32, i32)),
    Cancel,
}

/// What the preview thread should do after a wake-up.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Update {
    Nothing,
    Preview { point: (i32, i32), color: Rgb },
}

/// The eye-dropper's state machine. It never calls Windows itself: the screen is
/// read through `sampler`.
pub struct Dropper {
    phase: Phase,
    point: (i32, i32),
    dirty: bool,
    decision: Option<Decision>,
    sampler: Box<dyn Fn(i32, i32) -> Rgb>,
    result: Option<Option<Rgb>>,
}

impl Dropper {
    pub fn new(start: (i32, i32), sampler: Box<dyn Fn(i32, i32) -> Rgb>) -> Self {
        Self {
            phase: Phase::Active,
            point: start,
            dirty: false,
            decision: None,
            sampler,
            result: None,
        }
    }

    /// One low-level mouse message (called by the hook).
    pub fn mouse(&mut self, event: MouseEvent, point: (i32, i32)) -> Reaction {
        match (self.phase, event) {
            (Phase::Active, MouseEvent::Move) => {
                self.point = point;
                Reaction {
                    swallow: false,
                    wake: self.mark_dirty(),
                }
            }
            (Phase::Active, MouseEvent::Down(button)) => {
                self.decision = Some(if button == Button::Left {
                    Decision::Pick(point)
                } else {
                    Decision::Cancel
                });
                self.phase = Phase::Draining(button);
                Reaction {
                    swallow: true,
                    wake: self.mark_dirty(),
                }
            }
            // A release that belongs to a click made before the dropper opened.
            (Phase::Active, MouseEvent::Up(_)) => Reaction {
                swallow: false,
                wake: false,
            },
            (Phase::Draining(waiting), MouseEvent::Up(button)) if waiting == button => {
                self.phase = Phase::Done;
                Reaction {
                    swallow: true,
                    wake: self.mark_dirty(),
                }
            }
            // Anything else while the decided click is still held stays away from
            // the window below, except cursor moves.
            (Phase::Draining(_), MouseEvent::Move) | (Phase::Done, MouseEvent::Move) => Reaction {
                swallow: false,
                wake: false,
            },
            (Phase::Draining(_), _) => Reaction {
                swallow: true,
                wake: false,
            },
            (Phase::Done, _) => Reaction {
                swallow: false,
                wake: false,
            },
        }
    }

    /// Any key cancels. The key itself is not swallowed.
    pub fn key_down(&mut self) -> Reaction {
        if self.phase == Phase::Active {
            self.decision = Some(Decision::Cancel);
            self.phase = Phase::Done;
            return Reaction {
                swallow: false,
                wake: self.mark_dirty(),
            };
        }
        Reaction {
            swallow: false,
            wake: false,
        }
    }

    /// Cancels from outside (the preview window was closed).
    pub fn close(&mut self) {
        if self.decision.is_none() {
            self.decision = Some(Decision::Cancel);
        }
        self.phase = Phase::Done;
    }

    fn mark_dirty(&mut self) -> bool {
        !std::mem::replace(&mut self.dirty, true)
    }

    /// Runs on the preview thread after a wake-up. Reads the screen at most once.
    pub fn update(&mut self) -> Update {
        self.dirty = false;
        match self.decision {
            Some(Decision::Pick(point)) if self.result.is_none() => {
                self.result = Some(Some((self.sampler)(point.0, point.1)));
                Update::Nothing
            }
            Some(Decision::Cancel) if self.result.is_none() => {
                self.result = Some(None);
                Update::Nothing
            }
            Some(_) => Update::Nothing,
            None => Update::Preview {
                point: self.point,
                color: (self.sampler)(self.point.0, self.point.1),
            },
        }
    }

    /// True once the decision is made and a pick's release was swallowed.
    pub fn is_done(&self) -> bool {
        self.phase == Phase::Done
    }

    /// `Some(Some(colour))` picked, `Some(None)` cancelled, `None` still running.
    pub fn result(&self) -> Option<Option<Rgb>> {
        self.result
    }
}

/// Where the preview window goes: 25 px right and below the cursor like upstream,
/// flipped to the other side when it would leave the work area (upstream lets it
/// run off the screen).
pub fn preview_origin(
    cursor: (i32, i32),
    size: (i32, i32),
    offset: i32,
    work: (i32, i32, i32, i32),
) -> (i32, i32) {
    let (left, top, right, bottom) = work;
    let mut x = cursor.0 + offset;
    if x + size.0 > right {
        x = cursor.0 - offset - size.0;
    }
    let mut y = cursor.1 + offset;
    if y + size.1 > bottom {
        y = cursor.1 - offset - size.1;
    }
    (x.max(left), y.max(top))
}

#[cfg(windows)]
pub use native::pick;

#[cfg(not(windows))]
pub fn pick(_dark: bool) -> Result<Option<Rgb>, crate::UiError> {
    Err(crate::UiError("The eye-dropper requires Windows".into()))
}

#[cfg(windows)]
pub mod native {
    use super::{Dropper, Rgb, Update, decode_mouse, preview_origin};
    use crate::UiError;
    use std::cell::RefCell;
    #[cfg(test)]
    use windows::Win32::Storage::Xps::{PRINT_WINDOW_FLAGS, PrintWindow};
    use windows::Win32::{
        Foundation::{COLORREF, HINSTANCE, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM},
        Graphics::Gdi::*,
        System::LibraryLoader::GetModuleHandleW,
        UI::{HiDpi::GetDpiForWindow, WindowsAndMessaging::*},
    };
    use windows::core::w;

    const WAKE: u32 = WM_APP + 1;
    const OFFSET: i32 = 25;

    struct Run {
        dropper: Dropper,
        window: HWND,
        dark: bool,
        color: Rgb,
        size: (i32, i32),
    }

    thread_local! {
        static RUN: RefCell<Option<Run>> = const { RefCell::new(None) };
    }

    /// Reads one screen pixel from the desktop device context.
    pub fn screen_color(x: i32, y: i32) -> Rgb {
        // SAFETY: the desktop window handle is always valid; the context is
        // released before returning.
        unsafe {
            let desktop = GetDesktopWindow();
            let dc = GetWindowDC(Some(desktop));
            let value = GetPixel(dc, x, y);
            ReleaseDC(Some(desktop), dc);
            Rgb::from_colorref(value.0)
        }
    }

    struct Hooks(Vec<HHOOK>);
    impl Drop for Hooks {
        fn drop(&mut self) {
            for hook in self.0.drain(..) {
                // SAFETY: each handle came from SetWindowsHookExW on this thread.
                let _ = unsafe { UnhookWindowsHookEx(hook) };
            }
        }
    }

    /// Shows the eye-dropper until a click or key. Blocks the calling thread (run it
    /// on a worker thread). `Ok(None)` is a cancel.
    pub fn pick(dark: bool) -> Result<Option<Rgb>, UiError> {
        run(dark, None, Box::new(screen_color), |_| {})
    }

    pub(super) fn run(
        dark: bool,
        start: Option<(i32, i32)>,
        sampler: Box<dyn Fn(i32, i32) -> Rgb>,
        ready: impl FnOnce(HWND),
    ) -> Result<Option<Rgb>, UiError> {
        let fail = |what: &str, error: windows::core::Error| {
            UiError(format!("Eye-dropper: {what}: {error}"))
        };
        // SAFETY: plain Win32 window and hook creation on this thread; every handle
        // is destroyed or unhooked before returning (Hooks and the guard below).
        unsafe {
            let instance: HINSTANCE = GetModuleHandleW(None)
                .map_err(|e| fail("module", e))?
                .into();
            let class = WNDCLASSEXW {
                cbSize: size_of::<WNDCLASSEXW>() as u32,
                lpfnWndProc: Some(procedure),
                hInstance: instance,
                hCursor: LoadCursorW(None, IDC_CROSS).map_err(|e| fail("cursor", e))?,
                lpszClassName: w!("LivelyUiEyeDropper"),
                ..Default::default()
            };
            // A second pick in the same process finds the class registered.
            RegisterClassExW(&class);
            let mut cursor = POINT::default();
            match start {
                Some((x, y)) => (cursor.x, cursor.y) = (x, y),
                None => GetCursorPos(&mut cursor).map_err(|e| fail("cursor position", e))?,
            }
            let window = CreateWindowExW(
                WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_TRANSPARENT,
                w!("LivelyUiEyeDropper"),
                w!(""),
                WS_POPUP,
                cursor.x + OFFSET,
                cursor.y + OFFSET,
                182,
                65,
                None,
                None,
                Some(instance),
                None,
            )
            .map_err(|e| fail("window", e))?;
            struct Window(HWND);
            impl Drop for Window {
                fn drop(&mut self) {
                    // SAFETY: the window belongs to this thread.
                    let _ = unsafe { DestroyWindow(self.0) };
                }
            }
            let _window = Window(window);
            let scale = GetDpiForWindow(window).max(96) as i32;
            let size = (182 * scale / 96, 65 * scale / 96);
            let color = sampler(cursor.x, cursor.y);
            RUN.with(|run| {
                *run.borrow_mut() = Some(Run {
                    dropper: Dropper::new((cursor.x, cursor.y), sampler),
                    window,
                    dark,
                    color,
                    size,
                });
            });
            struct Clear;
            impl Drop for Clear {
                fn drop(&mut self) {
                    RUN.with(|run| *run.borrow_mut() = None);
                }
            }
            let _clear = Clear;

            let mut hooks = Hooks(Vec::new());
            hooks.0.push(
                SetWindowsHookExW(WH_MOUSE_LL, Some(mouse_hook), Some(instance), 0)
                    .map_err(|e| fail("mouse hook", e))?,
            );
            hooks.0.push(
                SetWindowsHookExW(WH_KEYBOARD_LL, Some(keyboard_hook), Some(instance), 0)
                    .map_err(|e| fail("keyboard hook", e))?,
            );
            place(window, cursor, size);
            let _ = ShowWindow(window, SW_SHOWNOACTIVATE);
            ready(window);

            let mut message = MSG::default();
            while GetMessageW(&mut message, None, 0, 0).as_bool() {
                let _ = TranslateMessage(&message);
                DispatchMessageW(&message);
            }
            drop(hooks);
            Ok(RUN
                .with(|run| run.borrow().as_ref().and_then(|run| run.dropper.result()))
                .flatten())
        }
    }

    /// Positions the preview next to the cursor, inside the monitor's work area.
    unsafe fn place(window: HWND, cursor: POINT, size: (i32, i32)) {
        // SAFETY: monitor queries take plain values and an out structure.
        let work = unsafe {
            let monitor = MonitorFromPoint(cursor, MONITOR_DEFAULTTONEAREST);
            let mut info = MONITORINFO {
                cbSize: size_of::<MONITORINFO>() as u32,
                ..Default::default()
            };
            if GetMonitorInfoW(monitor, &mut info).as_bool() {
                let r = info.rcWork;
                (r.left, r.top, r.right, r.bottom)
            } else {
                (i32::MIN, i32::MIN, i32::MAX, i32::MAX)
            }
        };
        let (x, y) = preview_origin((cursor.x, cursor.y), size, OFFSET, work);
        // SAFETY: the window handle is live and owned by this thread.
        let _ = unsafe {
            SetWindowPos(
                window,
                Some(HWND_TOPMOST),
                x,
                y,
                size.0,
                size.1,
                SWP_NOACTIVATE,
            )
        };
    }

    pub(super) unsafe extern "system" fn mouse_hook(
        code: i32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> LRESULT {
        if code >= 0
            && let Some(event) = decode_mouse(wparam.0 as u32)
        {
            // SAFETY: for WH_MOUSE_LL with code >= 0, lparam points to an MSLLHOOKSTRUCT.
            let info = unsafe { &*(lparam.0 as *const MSLLHOOKSTRUCT) };
            let reaction = RUN.with(|run| {
                run.borrow_mut().as_mut().map(|run| {
                    let reaction = run.dropper.mouse(event, (info.pt.x, info.pt.y));
                    (reaction, run.window)
                })
            });
            if let Some((reaction, window)) = reaction {
                if reaction.wake {
                    // SAFETY: posting to a window of this thread.
                    let _ = unsafe { PostMessageW(Some(window), WAKE, WPARAM(0), LPARAM(0)) };
                }
                if reaction.swallow {
                    return LRESULT(1);
                }
            }
        }
        // SAFETY: forwards the unchanged hook arguments.
        unsafe { CallNextHookEx(None, code, wparam, lparam) }
    }

    pub(super) unsafe extern "system" fn keyboard_hook(
        code: i32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> LRESULT {
        if code >= 0 && matches!(wparam.0 as u32, WM_KEYDOWN | WM_SYSKEYDOWN) {
            let reaction = RUN.with(|run| {
                run.borrow_mut()
                    .as_mut()
                    .map(|run| (run.dropper.key_down(), run.window))
            });
            if let Some((reaction, window)) = reaction
                && reaction.wake
            {
                // SAFETY: posting to a window of this thread.
                let _ = unsafe { PostMessageW(Some(window), WAKE, WPARAM(0), LPARAM(0)) };
            }
        }
        // SAFETY: forwards the unchanged hook arguments.
        unsafe { CallNextHookEx(None, code, wparam, lparam) }
    }

    unsafe extern "system" fn procedure(
        window: HWND,
        message: u32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> LRESULT {
        match message {
            WAKE => {
                let finished = RUN.with(|run| {
                    let mut run = run.borrow_mut();
                    let Some(run) = run.as_mut() else {
                        return false;
                    };
                    if let Update::Preview { point, color } = run.dropper.update() {
                        run.color = color;
                        // SAFETY: the window is live while the loop runs.
                        unsafe {
                            place(
                                window,
                                POINT {
                                    x: point.0,
                                    y: point.1,
                                },
                                run.size,
                            );
                            let _ = InvalidateRect(Some(window), None, false);
                        }
                    }
                    run.dropper.is_done()
                });
                if finished {
                    // SAFETY: ends this thread's message loop.
                    unsafe { PostQuitMessage(0) };
                }
                LRESULT(0)
            }
            WM_CLOSE => {
                RUN.with(|run| {
                    if let Some(run) = run.borrow_mut().as_mut() {
                        run.dropper.close();
                        let _ = run.dropper.update();
                    }
                });
                // SAFETY: ends this thread's message loop.
                unsafe { PostQuitMessage(0) };
                LRESULT(0)
            }
            WM_ERASEBKGND => LRESULT(1),
            WM_PAINT | WM_PRINTCLIENT => {
                let (color, dark, size) = RUN.with(|run| {
                    run.borrow()
                        .as_ref()
                        .map(|run| (run.color, run.dark, run.size))
                        .unwrap_or((
                            Rgb {
                                r: 128,
                                g: 128,
                                b: 128,
                            },
                            false,
                            (182, 65),
                        ))
                });
                // SAFETY: paints into the device context of this window's paint cycle.
                unsafe {
                    paint(
                        window,
                        color,
                        dark,
                        size,
                        (message == WM_PRINTCLIENT).then_some(HDC(wparam.0 as *mut _)),
                    )
                };
                LRESULT(0)
            }
            // SAFETY: default handling of the unchanged message.
            _ => unsafe { DefWindowProcW(window, message, wparam, lparam) },
        }
    }

    fn colorref(r: u8, g: u8, b: u8) -> COLORREF {
        COLORREF(u32::from(r) | (u32::from(g) << 8) | (u32::from(b) << 16))
    }

    /// Card background, swatch and bold text, as `EyeDropper.xaml` lays them out.
    unsafe fn paint(window: HWND, color: Rgb, dark: bool, size: (i32, i32), target: Option<HDC>) {
        // SAFETY: GDI calls on the paint context and on objects created and deleted here.
        unsafe {
            let mut paint = PAINTSTRUCT::default();
            let dc = target.unwrap_or_else(|| BeginPaint(window, &mut paint));
            let unit = |dip: i32| dip * size.0 / 182;
            let (back, text) = if dark {
                (colorref(0x2b, 0x2b, 0x2b), colorref(0xff, 0xff, 0xff))
            } else {
                (colorref(0xfb, 0xfb, 0xfb), colorref(0, 0, 0))
            };
            let brush = CreateSolidBrush(back);
            FillRect(
                dc,
                &RECT {
                    left: 0,
                    top: 0,
                    right: size.0,
                    bottom: size.1,
                },
                brush,
            );
            let _ = DeleteObject(brush.into());
            let swatch = CreateSolidBrush(colorref(color.r, color.g, color.b));
            let pen = CreatePen(PS_SOLID, 1, colorref(0x80, 0x80, 0x80));
            let old_brush = SelectObject(dc, swatch.into());
            let old_pen = SelectObject(dc, pen.into());
            let top = (size.1 - unit(35)) / 2;
            let _ = RoundRect(
                dc,
                unit(10),
                top,
                unit(10) + unit(35),
                top + unit(35),
                unit(5),
                unit(5),
            );
            SelectObject(dc, old_brush);
            SelectObject(dc, old_pen);
            let _ = DeleteObject(swatch.into());
            let _ = DeleteObject(pen.into());
            let font = CreateFontW(
                -unit(14),
                0,
                0,
                0,
                700,
                0,
                0,
                0,
                DEFAULT_CHARSET,
                OUT_DEFAULT_PRECIS,
                CLIP_DEFAULT_PRECIS,
                CLEARTYPE_QUALITY,
                0,
                w!("Segoe UI"),
            );
            let old_font = SelectObject(dc, font.into());
            SetBkMode(dc, TRANSPARENT);
            SetTextColor(dc, text);
            let mut line: Vec<u16> = color.css().encode_utf16().collect();
            let mut area = RECT {
                left: unit(10) + unit(35) + unit(5),
                top: 0,
                right: size.0,
                bottom: size.1,
            };
            DrawTextW(
                dc,
                &mut line,
                &mut area,
                DT_SINGLELINE | DT_VCENTER | DT_LEFT | DT_NOPREFIX,
            );
            SelectObject(dc, old_font);
            let _ = DeleteObject(font.into());
            if target.is_none() {
                let _ = EndPaint(window, &paint);
            }
        }
    }

    #[cfg(test)]
    pub(super) fn pixel_of_window(window: HWND, x: i32, y: i32) -> Option<Rgb> {
        // SAFETY: renders the window into a private memory bitmap and reads it back.
        unsafe {
            let screen = GetDC(None);
            let memory = CreateCompatibleDC(Some(screen));
            let bitmap = CreateCompatibleBitmap(screen, 400, 200);
            let old = SelectObject(memory, bitmap.into());
            let ok = PrintWindow(window, memory, PRINT_WINDOW_FLAGS(0)).as_bool();
            let value = GetPixel(memory, x, y);
            SelectObject(memory, old);
            let _ = DeleteObject(bitmap.into());
            let _ = DeleteDC(memory);
            ReleaseDC(None, screen);
            ok.then(|| Rgb::from_colorref(value.0))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;
    use std::rc::Rc;

    fn dropper() -> (Dropper, Rc<Cell<u32>>) {
        let reads = Rc::new(Cell::new(0));
        let counter = reads.clone();
        let sampler = Box::new(move |x: i32, y: i32| {
            counter.set(counter.get() + 1);
            Rgb {
                r: (x % 256) as u8,
                g: (y % 256) as u8,
                b: 7,
            }
        });
        (Dropper::new((10, 20), sampler), reads)
    }

    #[test]
    fn colour_text_matches_upstream_formats() {
        let color = Rgb {
            r: 1,
            g: 171,
            b: 255,
        };
        assert_eq!(color.css(), "rgb(1, 171, 255)");
        assert_eq!(color.hex(), "#01ABFF");
        // GDI COLORREF is blue-green-red.
        assert_eq!(Rgb::from_colorref(0x00FF_AB01), color);
    }

    #[test]
    fn the_preview_follows_the_cursor_and_shows_the_colour_under_it() {
        let (mut dropper, _) = dropper();
        assert!(dropper.mouse(MouseEvent::Move, (30, 40)).wake);
        assert_eq!(
            dropper.update(),
            Update::Preview {
                point: (30, 40),
                color: Rgb { r: 30, g: 40, b: 7 }
            }
        );
        // Moves are never swallowed: the cursor keeps moving.
        assert!(!dropper.mouse(MouseEvent::Move, (31, 41)).swallow);
    }

    #[test]
    fn moves_between_wakeups_are_coalesced_and_the_screen_is_read_once() {
        let (mut dropper, reads) = dropper();
        let first = dropper.mouse(MouseEvent::Move, (1, 1));
        let second = dropper.mouse(MouseEvent::Move, (2, 2));
        let third = dropper.mouse(MouseEvent::Move, (3, 3));
        // Only the first message asks for a wake-up; the rest ride on it.
        assert!(first.wake && !second.wake && !third.wake);
        let before = reads.get();
        assert_eq!(
            dropper.update(),
            Update::Preview {
                point: (3, 3),
                color: Rgb { r: 3, g: 3, b: 7 }
            }
        );
        assert_eq!(reads.get(), before + 1);
        assert!(dropper.mouse(MouseEvent::Move, (4, 4)).wake);
    }

    #[test]
    fn a_left_click_picks_the_colour_at_the_click_and_is_swallowed_with_its_release() {
        let (mut dropper, _) = dropper();
        let down = dropper.mouse(MouseEvent::Down(Button::Left), (100, 50));
        assert!(down.swallow);
        // The cursor moves before the preview thread reads the screen: the colour of
        // the click position wins.
        dropper.mouse(MouseEvent::Move, (200, 90));
        dropper.update();
        assert_eq!(
            dropper.result(),
            Some(Some(Rgb {
                r: 100,
                g: 50,
                b: 7
            }))
        );
        assert!(!dropper.is_done(), "the release has not been swallowed yet");
        let up = dropper.mouse(MouseEvent::Up(Button::Left), (200, 90));
        assert!(up.swallow);
        assert!(dropper.is_done());
        // Once done, nothing is swallowed any more.
        assert!(
            !dropper
                .mouse(MouseEvent::Down(Button::Left), (1, 1))
                .swallow
        );
    }

    #[test]
    fn any_other_button_cancels_and_is_swallowed() {
        for button in [Button::Right, Button::Middle, Button::X] {
            let (mut dropper, _) = dropper();
            assert!(dropper.mouse(MouseEvent::Down(button), (5, 5)).swallow);
            dropper.update();
            assert_eq!(dropper.result(), Some(None), "{button:?}");
            assert!(dropper.mouse(MouseEvent::Up(button), (5, 5)).swallow);
            assert!(dropper.is_done());
        }
    }

    #[test]
    fn a_second_button_while_the_first_is_held_changes_nothing_and_is_swallowed() {
        let (mut dropper, _) = dropper();
        dropper.mouse(MouseEvent::Down(Button::Left), (9, 9));
        assert!(
            dropper
                .mouse(MouseEvent::Down(Button::Right), (9, 9))
                .swallow
        );
        assert!(dropper.mouse(MouseEvent::Up(Button::Right), (9, 9)).swallow);
        assert!(!dropper.is_done());
        dropper.update();
        assert!(matches!(dropper.result(), Some(Some(_))));
        dropper.mouse(MouseEvent::Up(Button::Left), (9, 9));
        assert!(dropper.is_done());
    }

    #[test]
    fn a_release_from_before_the_dropper_opened_is_not_swallowed() {
        let (mut dropper, _) = dropper();
        assert!(!dropper.mouse(MouseEvent::Up(Button::Left), (1, 1)).swallow);
        assert!(!dropper.is_done());
    }

    #[test]
    fn a_key_cancels_without_being_swallowed() {
        let (mut dropper, _) = dropper();
        let reaction = dropper.key_down();
        assert!(!reaction.swallow && reaction.wake);
        dropper.update();
        assert_eq!(dropper.result(), Some(None));
        assert!(dropper.is_done());
    }

    #[test]
    fn a_key_after_a_pick_does_not_turn_it_into_a_cancel() {
        let (mut dropper, _) = dropper();
        dropper.mouse(MouseEvent::Down(Button::Left), (1, 2));
        dropper.key_down();
        dropper.update();
        assert!(matches!(dropper.result(), Some(Some(_))));
    }

    #[test]
    fn low_level_messages_are_decoded() {
        assert_eq!(decode_mouse(0x200), Some(MouseEvent::Move));
        assert_eq!(decode_mouse(0x201), Some(MouseEvent::Down(Button::Left)));
        assert_eq!(decode_mouse(0x202), Some(MouseEvent::Up(Button::Left)));
        assert_eq!(decode_mouse(0x204), Some(MouseEvent::Down(Button::Right)));
        assert_eq!(decode_mouse(0x207), Some(MouseEvent::Down(Button::Middle)));
        assert_eq!(decode_mouse(0x20B), Some(MouseEvent::Down(Button::X)));
        assert_eq!(decode_mouse(0x20A), None, "the wheel is not a button");
    }

    #[test]
    fn the_preview_flips_at_the_edges_of_the_work_area() {
        let work = (0, 0, 1000, 600);
        assert_eq!(preview_origin((100, 100), (182, 65), 25, work), (125, 125));
        assert_eq!(preview_origin((900, 100), (182, 65), 25, work), (693, 125));
        assert_eq!(preview_origin((100, 580), (182, 65), 25, work), (125, 490));
        assert_eq!(
            preview_origin((5, 5), (182, 65), 25, (0, 0, 100, 50)),
            (0, 0)
        );
    }

    /// Drives the real hook procedures with the structures Windows would pass, on
    /// the thread that owns the hooks, so no input is injected into the desktop.
    #[cfg(windows)]
    #[test]
    fn the_hook_procedures_swallow_the_click_and_end_the_pick() {
        use windows::Win32::{
            Foundation::{LPARAM, POINT, WPARAM},
            UI::WindowsAndMessaging::{MSLLHOOKSTRUCT, WM_KEYDOWN},
        };
        let call = |message: u32, x: i32, y: i32| {
            let info = MSLLHOOKSTRUCT {
                pt: POINT { x, y },
                ..Default::default()
            };
            // SAFETY: the structure outlives the call, as for a real hook.
            unsafe {
                native::mouse_hook(
                    0,
                    WPARAM(message as usize),
                    LPARAM(&info as *const _ as isize),
                )
            }
            .0
        };
        let picked = native::run(
            false,
            Some((300, 300)),
            Box::new(|x, y| Rgb {
                r: (x % 256) as u8,
                g: (y % 256) as u8,
                b: 9,
            }),
            |_| {
                assert_eq!(call(0x200, 40, 50), 0, "moves pass");
                assert_eq!(call(0x201, 60, 70), 1, "the left press is swallowed");
                assert_eq!(call(0x202, 61, 71), 1, "and so is its release");
            },
        )
        .unwrap();
        assert_eq!(picked, Some(Rgb { r: 60, g: 70, b: 9 }));
        let cancelled = native::run(
            false,
            Some((300, 300)),
            Box::new(|_, _| Rgb { r: 1, g: 2, b: 3 }),
            |_| {
                assert_eq!(call(0x204, 5, 5), 1, "the right press is swallowed");
                assert_eq!(call(0x205, 5, 5), 1);
            },
        )
        .unwrap();
        assert_eq!(cancelled, None);
        let by_key = native::run(
            false,
            Some((300, 300)),
            Box::new(|_, _| Rgb { r: 1, g: 2, b: 3 }),
            |_| {
                // SAFETY: a key hook call without a structure; the procedure ignores it.
                unsafe { native::keyboard_hook(0, WPARAM(WM_KEYDOWN as usize), LPARAM(0)) };
            },
        )
        .unwrap();
        assert_eq!(by_key, None);
    }

    #[cfg(windows)]
    #[test]
    fn the_native_window_paints_the_colour_and_closes_cleanly() {
        use std::sync::mpsc;
        use windows::Win32::{
            Foundation::{HWND, LPARAM, WPARAM},
            Graphics::Gdi::UpdateWindow,
            UI::WindowsAndMessaging::{IsWindow, PostMessageW, WM_CLOSE},
        };
        let (sender, receiver) = mpsc::channel();
        let thread = std::thread::spawn(move || {
            native::run(
                false,
                Some((300, 300)),
                Box::new(|_, _| Rgb {
                    r: 18,
                    g: 52,
                    b: 86,
                }),
                move |window| {
                    // SAFETY: the window is live inside the ready callback.
                    unsafe {
                        let _ = UpdateWindow(window);
                    }
                    let painted = native::pixel_of_window(window, 20, 30);
                    sender.send((window.0 as isize, painted)).unwrap();
                },
            )
        });
        let (handle, painted) = receiver
            .recv_timeout(std::time::Duration::from_secs(10))
            .unwrap();
        assert_eq!(
            painted,
            Some(Rgb {
                r: 18,
                g: 52,
                b: 86
            }),
            "the swatch shows the colour under the cursor"
        );
        let window = HWND(handle as *mut _);
        // SAFETY: posts WM_CLOSE to the preview window created by the thread above.
        unsafe {
            PostMessageW(Some(window), WM_CLOSE, WPARAM(0), LPARAM(0)).unwrap();
        }
        let result = thread.join().unwrap().unwrap();
        assert_eq!(result, None, "closing the window cancels");
        // SAFETY: a stale handle is only queried.
        let alive = unsafe { IsWindow(Some(window)) }.as_bool();
        assert!(!alive, "window is gone");
    }
}
