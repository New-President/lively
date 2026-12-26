//! The player's borderless window and its event queue. Other threads (stdin,
//! Media Foundation, libVLC) post events; the window thread sleeps in
//! `GetMessageW` until one arrives, so an idle player uses no CPU.

use crate::ipc;
use crate::native::clock::Handle;
use crate::picture::Bitmap;
use std::cell::{OnceCell, RefCell};
use std::sync::mpsc;
use std::time::Instant;
use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::Graphics::Dwm::{DWMWA_CLOAK, DwmFlush, DwmSetWindowAttribute};
use windows::Win32::Graphics::Gdi::{
    BeginPaint, CreateSolidBrush, DeleteObject, EndPaint, FillRect, GdiFlush, HBRUSH, HDC,
    InvalidateRect, PAINTSTRUCT, UpdateWindow,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Memory::{HeapOptimizeResources, HeapSetInformation};
use windows::Win32::System::Threading::{GetCurrentProcess, SetProcessWorkingSetSize};
use windows::Win32::UI::HiDpi::{
    DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetProcessDpiAwarenessContext,
};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{HSTRING, PCWSTR, w};

const WM_WAKE: u32 = WM_APP + 1;
const CLASS: PCWSTR = w!("LivelyPlayerMedia");

/// What the thread of a video tells.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum VideoEvent {
    /// The first picture is there, but stands until the graphics card is ready.
    First,
    /// The first picture is there, and the others follow.
    Started,
    /// The picture of the new place is there.
    Sought,
    /// The pictures come through something else now.
    Changed,
    /// A video with a high dynamic range starts again.
    Round,
    /// It has been paused for a while, so the decoder is gone.
    Rests,
    /// It cannot go on, with the code of the error.
    Failed(i32),
}

/// Something the player's window thread has to act on.
#[derive(Debug, Clone, PartialEq)]
pub enum Event {
    /// From the core.
    Input(ipc::Input),
    /// The window got a new client size.
    Resized,
    /// A native MFPlay callback, copied before its borrowed header expires.
    MfPlay { event: i32, result: i32 },
    /// From the thread of a video.
    Video(VideoEvent),
    /// The time given to [`HostWindow::tick_at`] has come.
    Tick,
    /// libVLC started playing.
    VlcPlaying,
    /// libVLC created a video output that can accept filters and snapshots.
    VlcVideoReady,
    /// libVLC reached the end of the media.
    VlcEnded,
    /// libVLC could not continue.
    VlcError,
    /// The window was asked to close.
    Close,
}

/// Sends events to the window thread from any thread.
#[derive(Debug, Clone)]
pub struct Queue {
    sender: mpsc::Sender<Event>,
    window: isize,
}

impl Queue {
    /// Queue an event and wake the window thread.
    pub fn push(&self, event: Event) {
        if self.sender.send(event).is_ok() {
            // SAFETY: Posting scalar parameters; a destroyed window only makes it fail.
            unsafe {
                let _ = PostMessageW(Some(HWND(self.window as _)), WM_WAKE, WPARAM(0), LPARAM(0));
            }
        }
    }

    /// Read the core's messages from stdin on a new thread.
    pub fn read_stdin(&self) {
        let queue = self.clone();
        std::thread::spawn(move || {
            let mut closing = false;
            ipc::read_messages(std::io::stdin().lock(), |input| {
                match &input {
                    ipc::Input::Message(message) => {
                        closing |=
                            matches!(**message, lively_models::IpcMessage::LivelyCloseCmd(_));
                    }
                    ipc::Input::Closed if !closing => {
                        lively_common::platform::orphan::input_ended();
                    }
                    _ => {}
                }
                queue.push(Event::Input(input));
                true
            });
        });
    }
}

/// Draws the client area: device context, width, height.
pub type Painter = Box<dyn Fn(HDC, i32, i32)>;

struct State {
    background: HBRUSH,
    painter: RefCell<Option<Painter>>,
    queue: RefCell<Option<Queue>>,
}

/// Make coordinates physical pixels, as upstream's manifests do.
pub fn set_dpi_aware() {
    // SAFETY: Changes only this process; failing means it is already set.
    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    }
}

/// Give back memory that this process will not need soon.
pub fn give_back_memory() {
    // SAFETY: plain calls for this process; the structure lives through its call.
    unsafe {
        // `HEAP_OPTIMIZE_RESOURCES_INFORMATION`: version 1 and no flags.
        let information = [1u32, 0];
        let _ = HeapSetInformation(
            None,
            HeapOptimizeResources,
            Some((&raw const information).cast()),
            size_of_val(&information),
        );
        let _ = SetProcessWorkingSetSize(GetCurrentProcess(), usize::MAX, usize::MAX);
    }
}

/// Size of the primary screen in pixels.
pub fn screen_size() -> (i32, i32) {
    // SAFETY: Read-only system queries.
    unsafe { (GetSystemMetrics(SM_CXSCREEN), GetSystemMetrics(SM_CYSCREEN)) }
}

/// A player window that starts off screen, stays out of the taskbar and
/// never takes focus. The core moves it onto the desktop.
pub struct HostWindow {
    hwnd: HWND,
    state: Box<State>,
    receiver: mpsc::Receiver<Event>,
    queue: Queue,
    /// Made when a time is asked for the first time.
    timer: OnceCell<Handle>,
}

impl HostWindow {
    /// Create the hidden window. `background` is `[red, green, blue]`.
    pub fn new(title: &str, size: (i32, i32), background: [u8; 3]) -> windows::core::Result<Self> {
        Self::create(title, size, background, None)
    }

    /// Like `new`, for a window that only shows DirectComposition content.
    pub fn composed(title: &str, size: (i32, i32), windowed: bool) -> windows::core::Result<Self> {
        Self::player(title, size, windowed, WS_EX_NOREDIRECTIONBITMAP)
    }

    /// An additional DirectComposition window whose events wake `queue`.
    pub fn composed_extra(
        title: &str,
        size: (i32, i32),
        windowed: bool,
        queue: Queue,
    ) -> windows::core::Result<Self> {
        let host = Self::composed(title, size, windowed)?;
        *host.state.queue.borrow_mut() = Some(queue);
        Ok(host)
    }

    /// Like `new`, with a frame if it is `windowed`.
    pub fn painted(title: &str, size: (i32, i32), windowed: bool) -> windows::core::Result<Self> {
        Self::player(title, size, windowed, WINDOW_EX_STYLE(0))
    }

    fn player(
        title: &str,
        size: (i32, i32),
        windowed: bool,
        extended: WINDOW_EX_STYLE,
    ) -> windows::core::Result<Self> {
        let style = if windowed {
            WS_OVERLAPPEDWINDOW
        } else {
            WS_POPUP
        };
        Self::create_with(title, size, [0; 3], None, style, extended)
    }

    /// An owned child render surface. Its events wake the parent's loop.
    pub fn child(parent: &Self, background: [u8; 3]) -> windows::core::Result<Self> {
        let child = Self::create("Video", (1, 1), background, Some(parent.hwnd()))?;
        *child.state.queue.borrow_mut() = Some(parent.queue());
        Ok(child)
    }

    fn create(
        title: &str,
        size: (i32, i32),
        background: [u8; 3],
        parent: Option<HWND>,
    ) -> windows::core::Result<Self> {
        Self::create_with(
            title,
            size,
            background,
            parent,
            WS_POPUP,
            WINDOW_EX_STYLE(0),
        )
    }

    fn create_with(
        title: &str,
        size: (i32, i32),
        background: [u8; 3],
        parent: Option<HWND>,
        style: WINDOW_STYLE,
        extended: WINDOW_EX_STYLE,
    ) -> windows::core::Result<Self> {
        let [red, green, blue] = background.map(u32::from);
        // SAFETY: Creates a brush from a scalar colour; freed in Drop.
        let brush = unsafe { CreateSolidBrush(COLORREF(red | (green << 8) | (blue << 16))) };
        let state = Box::new(State {
            background: brush,
            painter: RefCell::new(None),
            queue: RefCell::new(None),
        });
        // SAFETY: The class and title strings outlive the calls; `state` is boxed,
        // owned by the returned value, and outlives the window (Drop destroys the
        // window first).
        let hwnd = unsafe {
            let instance = GetModuleHandleW(None)?;
            let class = WNDCLASSEXW {
                cbSize: size_of::<WNDCLASSEXW>() as u32,
                lpfnWndProc: Some(procedure),
                hInstance: instance.into(),
                hCursor: LoadCursorW(None, IDC_ARROW)?,
                lpszClassName: CLASS,
                ..Default::default()
            };
            // A second window in the same process finds the class registered.
            RegisterClassExW(&class);
            CreateWindowExW(
                WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | extended,
                CLASS,
                &HSTRING::from(title),
                if parent.is_some() {
                    WS_CHILD | WS_CLIPCHILDREN | WS_VISIBLE
                } else {
                    style | WS_CLIPCHILDREN
                },
                if parent.is_some() { 0 } else { -9999 },
                0,
                size.0,
                size.1,
                parent,
                None,
                Some(instance.into()),
                Some((&*state as *const State).cast()),
            )?
        };
        let (sender, receiver) = mpsc::channel();
        let queue = Queue {
            sender,
            window: hwnd.0 as isize,
        };
        *state.queue.borrow_mut() = Some(queue.clone());
        Ok(Self {
            hwnd,
            state,
            receiver,
            queue,
            timer: OnceCell::new(),
        })
    }

    /// The window handle.
    pub fn hwnd(&self) -> HWND {
        self.hwnd
    }

    /// Client width and height.
    pub fn size(&self) -> (i32, i32) {
        let mut rect = RECT::default();
        // SAFETY: `rect` is a writable output for a window this value owns.
        match unsafe { GetClientRect(self.hwnd, &mut rect) } {
            Ok(()) => (rect.right - rect.left, rect.bottom - rect.top),
            Err(_) => (0, 0),
        }
    }

    /// A sender for this window's events.
    pub fn queue(&self) -> Queue {
        self.queue.clone()
    }

    /// Show without activating.
    pub fn show(&self) {
        // SAFETY: Our own window.
        unsafe {
            let _ = ShowWindow(self.hwnd, SW_SHOWNOACTIVATE);
        }
    }

    /// Replace what `WM_PAINT` draws and repaint.
    pub fn set_painter(&self, painter: Painter) {
        *self.state.painter.borrow_mut() = Some(painter);
        // SAFETY: Our own window.
        unsafe {
            let _ = InvalidateRect(Some(self.hwnd), None, false);
        }
    }

    /// Draw now what has to be drawn.
    pub fn paint(&self) {
        // SAFETY: Our own window.
        unsafe {
            let _ = UpdateWindow(self.hwnd);
        }
    }

    /// Handle [`Event::Tick`] at this time, and no longer at the last one that was asked for.
    pub fn tick_at(&self, due: Instant) -> windows::core::Result<()> {
        if self.timer.get().is_none() {
            let _ = self.timer.set(Handle::timer()?);
        }
        let left = due.saturating_duration_since(Instant::now());
        if let Some(timer) = self.timer.get() {
            timer.after((left.as_nanos() / 100) as i64);
        }
        Ok(())
    }

    /// Handle messages and events until `handle` returns false.
    pub fn run(&self, mut handle: impl FnMut(Event) -> bool) {
        let mut message = MSG::default();
        loop {
            while let Ok(event) = self.receiver.try_recv() {
                if !handle(event) {
                    return;
                }
            }
            // SAFETY: `message` is a writable MSG; this thread owns the queue.
            unsafe {
                // Looking first and fetching later would miss the timer: a request to paint can
                // be gone by then, and the fetch would wait for something else.
                if let Some(timer) = self.timer.get() {
                    if !PeekMessageW(&mut message, None, 0, 0, PM_REMOVE).as_bool() {
                        if timer.wait_or_message() && !handle(Event::Tick) {
                            return;
                        }
                        continue;
                    }
                    if message.message == WM_QUIT {
                        return;
                    }
                } else if GetMessageW(&mut message, None, 0, 0).0 <= 0 {
                    return;
                }
                let _ = TranslateMessage(&message);
                DispatchMessageW(&message);
            }
        }
    }
}

/// A window that nobody sees. The desktop compositor has its picture, so DirectComposition can show
/// it without a graphics device.
pub struct Hidden(HWND);

impl Hidden {
    pub fn new(picture: &Bitmap) -> windows::core::Result<Self> {
        // SAFETY: Windows' own window class, and a value of the size that is given. The window
        // belongs to the new value.
        unsafe {
            let hidden = Self(CreateWindowExW(
                WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
                w!("STATIC"),
                PCWSTR::null(),
                WS_POPUP | WS_DISABLED,
                -9999,
                0,
                picture.width,
                picture.height,
                None,
                None,
                None,
                None,
            )?);
            let cloak = windows::core::BOOL::from(true);
            DwmSetWindowAttribute(
                hidden.0,
                DWMWA_CLOAK,
                (&raw const cloak).cast(),
                size_of_val(&cloak) as u32,
            )?;
            picture.layer(hidden.0)?;
            let _ = ShowWindow(hidden.0, SW_SHOWNOACTIVATE);
            Ok(hidden)
        }
    }

    /// Wait until the desktop compositor has its picture. Until then it would show it black.
    pub fn wait(&self) {
        // The first round can have begun before the picture was there.
        for _ in 0..2 {
            // SAFETY: a plain call. It fails while there is no screen, and then nobody sees it.
            let _ = unsafe { DwmFlush() };
        }
    }

    pub fn hwnd(&self) -> HWND {
        self.0
    }
}

impl Drop for Hidden {
    fn drop(&mut self) {
        // SAFETY: owned by this value, which stays on the thread that made it.
        unsafe {
            let _ = DestroyWindow(self.0);
        }
    }
}

impl Drop for HostWindow {
    fn drop(&mut self) {
        // SAFETY: The window and brush belong to this value; the window goes
        // first so nothing can use `state` or the brush afterwards.
        unsafe {
            let _ = DestroyWindow(self.hwnd);
            let _ = DeleteObject(self.state.background.into());
        }
    }
}

unsafe extern "system" fn procedure(
    hwnd: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    // SAFETY: `GWLP_USERDATA` holds the `State` pointer passed at creation, which
    // lives until the window is destroyed; all access is on the window thread.
    // `CREATESTRUCTW` is valid for `WM_NCCREATE`, `PAINTSTRUCT` for the paint pair.
    unsafe {
        if message == WM_NCCREATE {
            let create = &*(lparam.0 as *const CREATESTRUCTW);
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, create.lpCreateParams as isize);
        }
        let Some(state) = (GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *const State).as_ref() else {
            return DefWindowProcW(hwnd, message, wparam, lparam);
        };
        match message {
            WM_SIZE => {
                if let Some(queue) = state.queue.borrow().as_ref() {
                    queue.push(Event::Resized);
                }
                let _ = InvalidateRect(Some(hwnd), None, false);
                LRESULT(0)
            }
            WM_PAINT => {
                let mut paint = PAINTSTRUCT::default();
                let dc = BeginPaint(hwnd, &mut paint);
                let mut rect = RECT::default();
                let _ = GetClientRect(hwnd, &mut rect);
                match state.painter.borrow().as_ref() {
                    Some(painter) => painter(dc, rect.right, rect.bottom),
                    None => {
                        FillRect(dc, &rect, state.background);
                    }
                }
                let _ = EndPaint(hwnd, &paint);
                LRESULT(0)
            }
            WM_PRINT | WM_PRINTCLIENT => {
                let dc = HDC(wparam.0 as _);
                let mut rect = RECT::default();
                let _ = GetClientRect(hwnd, &mut rect);
                match state.painter.borrow().as_ref() {
                    Some(painter) => painter(dc, rect.right, rect.bottom),
                    None => {
                        FillRect(dc, &rect, state.background);
                    }
                }
                // The memory DC belongs to the requesting process. Flush this
                // thread's GDI batch before it reads that DC's bitmap.
                let _ = GdiFlush();
                if message == WM_PRINT {
                    DefWindowProcW(hwnd, message, wparam, lparam)
                } else {
                    LRESULT(0)
                }
            }
            WM_ERASEBKGND => LRESULT(1),
            // The core closes the players when the session ends. Upstream answers no here, which
            // holds up the logoff.
            WM_QUERYENDSESSION => LRESULT(1),
            WM_MOUSEACTIVATE => LRESULT(MA_NOACTIVATE as isize),
            WM_CLOSE => {
                if let Some(queue) = state.queue.borrow().as_ref() {
                    queue.push(Event::Close);
                }
                LRESULT(0)
            }
            _ => DefWindowProcW(hwnd, message, wparam, lparam),
        }
    }
}
