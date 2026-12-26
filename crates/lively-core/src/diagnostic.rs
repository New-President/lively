//! `Views/DiagnosticMenu`, `ViewModels/DiagnosticViewModel.cs` and the grid overlay of
//! `Views/WindowCoverageDebugOverlay`. The window has its own thread, so its modal save
//! dialog never stops the core's loop. Nothing exists until it is opened.
use crate::layered;
use lively_common::{CommonPaths, platform};
use lively_models::{DisplayMonitor, Rectangle};
use std::{
    cell::RefCell,
    path::{Path, PathBuf},
    sync::mpsc,
    thread::JoinHandle,
};
use windows::{
    Win32::{
        Foundation::*,
        Graphics::Gdi::*,
        Storage::FileSystem::{
            FILE_NOTIFY_CHANGE_FILE_NAME, FILE_NOTIFY_CHANGE_LAST_WRITE, FILE_NOTIFY_CHANGE_SIZE,
            FindCloseChangeNotification, FindFirstChangeNotificationW, FindNextChangeNotification,
        },
        System::{
            LibraryLoader::GetModuleHandleW,
            Threading::{CreateEventW, INFINITE, SetEvent, WaitForMultipleObjects},
        },
        UI::{Controls::Dialogs::*, HiDpi::GetDpiForWindow, WindowsAndMessaging::*},
    },
    core::{HSTRING, PCWSTR, PWSTR, w},
};

pub const CLASS: &str = "LivelyRust.Diagnostics";
pub const OVERLAY_CLASS: &str = "LivelyRust.Diagnostics.Grid";
pub const LOG_CLASS: &str = "LivelyRust.DebugLog";
pub const LOG_EDIT_ID: i32 = 201;
pub const LOG_MAX_LINES: usize = 1000;
const LOG_TAIL_CHUNK_BYTES: usize = 64 * 1024;
const LOG_TAIL_MAX_BYTES: u64 = 4 * 1024 * 1024;
const HELP: &str = "https://github.com/rocksdanister/lively/wiki/Common-Problems";
const EXPORT: usize = 101;
const LOG: usize = 102;
const REPORT: usize = 103;
const GRID: usize = 104;
const TIMER: usize = 1;
const WM_APP_LOG_CHANGED: u32 = WM_APP + 1;
const EM_LINESCROLL: u32 = 0x00B6;
const EM_GETLINECOUNT: u32 = 0x00BA;
const EM_SETLIMITTEXT: u32 = 0x00C5;

/// UI-60: keep at most the last `max_lines` lines for the live debug log viewer.
pub fn tail_log_lines(content: &str, max_lines: usize) -> String {
    let lines: Vec<&str> = content.lines().collect();
    let start = lines.len().saturating_sub(max_lines);
    lines[start..].join("\r\n")
}

/// UI-60: read at most the last `max_lines` lines by scanning backwards from the end of `path`
/// in bounded chunks (never allocating an arbitrarily large log file into memory).
pub fn read_tail_lines(path: &Path, max_lines: usize) -> std::io::Result<String> {
    use std::io::{Read, Seek, SeekFrom};
    if max_lines == 0 {
        return Ok(String::new());
    }
    let mut file = std::fs::File::open(path)?;
    let file_len = file.metadata()?.len();
    if file_len == 0 {
        return Ok(String::new());
    }
    let floor = file_len.saturating_sub(LOG_TAIL_MAX_BYTES);
    let mut pos = file_len;
    let mut buf = Vec::new();
    let mut newlines = 0usize;
    while pos > floor {
        let step = (pos - floor).min(LOG_TAIL_CHUNK_BYTES as u64) as usize;
        pos -= step as u64;
        file.seek(SeekFrom::Start(pos))?;
        let mut chunk = vec![0u8; step];
        file.read_exact(&mut chunk)?;
        newlines += chunk.iter().filter(|&&b| b == b'\n').count();
        chunk.extend_from_slice(&buf);
        buf = chunk;
        // Need max_lines + 1 newlines to guarantee we captured the start of line -max_lines.
        if newlines > max_lines {
            break;
        }
    }
    let text = String::from_utf8_lossy(&buf);
    Ok(tail_log_lines(&text, max_lines))
}

/// Which tiles of a display some window touches, row by row, as upstream's overlay draws it.
pub fn covered_tiles(
    windows: &[Rectangle],
    screen: Rectangle,
    tile: i32,
) -> (usize, usize, Vec<bool>) {
    let tile = tile.max(1);
    let columns = (screen.width.max(0) as usize).div_ceil(tile as usize);
    let rows = (screen.height.max(0) as usize).div_ceil(tile as usize);
    let mut covered = vec![false; columns * rows];
    for window in windows {
        let left = window.x.max(screen.x) - screen.x;
        let top = window.y.max(screen.y) - screen.y;
        let right = (window.x + window.width).min(screen.x + screen.width) - screen.x;
        let bottom = (window.y + window.height).min(screen.y + screen.height) - screen.y;
        if right <= left || bottom <= top {
            continue;
        }
        for y in top / tile..=(bottom - 1) / tile {
            for x in left / tile..=(right - 1) / tile {
                covered[y as usize * columns + x as usize] = true;
            }
        }
    }
    (columns, rows, covered)
}

/// What the window needs from the core.
#[derive(Clone)]
pub struct Context {
    pub paths: CommonPaths,
    pub displays: Vec<DisplayMonitor>,
    pub tile: i32,
    pub interval_ms: u32,
    /// Button texts: export, developer log, report.
    pub texts: [String; 3],
}

struct LogWatcher {
    stop_event: isize,
    thread: Option<JoinHandle<()>>,
}

impl LogWatcher {
    fn start(log_dir: PathBuf, hwnd: isize) -> Option<Self> {
        let _ = std::fs::create_dir_all(&log_dir);
        // SAFETY: anonymous manual-reset event owned by `LogWatcher` and closed only after
        // the watcher thread has been joined.
        let event = unsafe { CreateEventW(None, true, false, PCWSTR::null()) }.ok()?;
        let stop_raw = event.0 as isize;
        let thread = std::thread::Builder::new()
            .name("lively-debug-log-watch".into())
            .spawn(move || {
                let stop = HANDLE(stop_raw as *mut _);
                let dir = HSTRING::from(log_dir.as_os_str());
                // SAFETY: borrows `stop` (kept alive by `LogWatcher` until after `join()`),
                // watches `log_dir` until `stop` is signaled, and closes only `notify`.
                unsafe {
                    let Ok(notify) = FindFirstChangeNotificationW(
                        &dir,
                        false,
                        FILE_NOTIFY_CHANGE_FILE_NAME
                            | FILE_NOTIFY_CHANGE_LAST_WRITE
                            | FILE_NOTIFY_CHANGE_SIZE,
                    ) else {
                        return;
                    };
                    let handles = [stop, notify];
                    loop {
                        let wait = WaitForMultipleObjects(&handles, false, INFINITE);
                        if wait == WAIT_OBJECT_0 {
                            break;
                        }
                        if wait == WAIT_EVENT(WAIT_OBJECT_0.0 + 1) {
                            let target = HWND(hwnd as *mut _);
                            let _ = PostMessageW(
                                Some(target),
                                WM_APP_LOG_CHANGED,
                                WPARAM(0),
                                LPARAM(0),
                            );
                            if FindNextChangeNotification(notify).is_err() {
                                break;
                            }
                        } else {
                            break;
                        }
                    }
                    let _ = FindCloseChangeNotification(notify);
                }
            })
            .ok();
        let Some(thread) = thread else {
            // SAFETY: thread failed to spawn so we still own `event`.
            unsafe {
                let _ = CloseHandle(event);
            }
            return None;
        };
        Some(Self {
            stop_event: stop_raw,
            thread: Some(thread),
        })
    }

    fn stop_inner(&mut self) -> (windows::core::Result<()>, windows::core::Result<()>) {
        if self.stop_event == 0 {
            return (Ok(()), Ok(()));
        }
        let handle = HANDLE(self.stop_event as *mut _);
        self.stop_event = 0;
        // SAFETY: `LogWatcher` retains ownership of `handle` until after `thread.join()`,
        // so signaling it is always valid even if watcher setup failed and the thread exited early.
        let signaled = unsafe { SetEvent(handle) };
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
        // SAFETY: the watcher thread has exited, so `handle` is exclusively owned here.
        let closed = unsafe { CloseHandle(handle) };
        (signaled, closed)
    }

    fn stop(mut self) {
        let _ = self.stop_inner();
    }
}

impl Drop for LogWatcher {
    fn drop(&mut self) {
        let _ = self.stop_inner();
    }
}

/// The grid over one display.
struct Overlay {
    window: HWND,
    area: Rectangle,
    drawn: Option<(u32, Vec<bool>)>,
}

impl Drop for Overlay {
    fn drop(&mut self) {
        // SAFETY: the window belongs to this thread.
        let _ = unsafe { DestroyWindow(self.window) };
    }
}

struct Open {
    context: Context,
    overlays: Vec<Overlay>,
    log_window: Option<isize>,
    log_watcher: Option<LogWatcher>,
    log_text: String,
}

thread_local! {
    static OPEN: RefCell<Option<Open>> = const { RefCell::new(None) };
}

#[derive(Default)]
pub struct Diagnostic {
    open: Option<(isize, JoinHandle<()>)>,
}

impl Diagnostic {
    /// Show the diagnostic window if it is not already open.
    pub fn show(&mut self, context: Context) -> anyhow::Result<()> {
        if self
            .open
            .as_ref()
            .is_some_and(|(_, thread)| !thread.is_finished())
        {
            return Ok(());
        }
        let (ready, created) = mpsc::channel();
        let thread = std::thread::Builder::new()
            .name("lively-diagnostic".into())
            .spawn(move || run(context, &ready))?;
        let window = created.recv()??;
        self.open = Some((window, thread));
        Ok(())
    }
}

impl Drop for Diagnostic {
    fn drop(&mut self) {
        // A save dialog left open keeps the thread; the process exit ends it.
        if let Some((window, thread)) = self.open.take()
            && !thread.is_finished()
        {
            // SAFETY: asks the owning thread to close; a stale handle only fails.
            unsafe {
                let _ = PostMessageW(Some(HWND(window as *mut _)), WM_CLOSE, WPARAM(0), LPARAM(0));
            }
        }
    }
}

fn run(context: Context, ready: &mpsc::Sender<anyhow::Result<isize>>) {
    let window = match create(&context) {
        Ok(window) => window,
        Err(error) => {
            let _ = ready.send(Err(error));
            return;
        }
    };
    OPEN.with(|open| {
        *open.borrow_mut() = Some(Open {
            context,
            overlays: Vec::new(),
            log_window: None,
            log_watcher: None,
            log_text: String::new(),
        });
    });
    let _ = ready.send(Ok(window.0 as isize));
    let mut message = MSG::default();
    // SAFETY: the standard loop of the windows created on this thread.
    unsafe {
        while GetMessageW(&mut message, None, 0, 0).as_bool() {
            if !IsDialogMessageW(window, &message).as_bool() {
                let _ = TranslateMessage(&message);
                DispatchMessageW(&message);
            }
        }
    }
}

fn create(context: &Context) -> anyhow::Result<HWND> {
    let class = HSTRING::from(CLASS);
    // SAFETY: static procedure, terminated strings that outlive the calls; registering a
    // second time fails harmlessly and window creation reports a missing class.
    unsafe {
        let module = GetModuleHandleW(None)?;
        RegisterClassW(&diagnostic_class(module.into(), PCWSTR(class.as_ptr()))?);
        let window = CreateWindowExW(
            WINDOW_EX_STYLE::default(),
            &class,
            w!("Rustly Diagnostics"),
            WS_OVERLAPPED | WS_CAPTION | WS_SYSMENU | WS_MINIMIZEBOX | WS_VISIBLE,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            300,
            250,
            None,
            None,
            Some(module.into()),
            None,
        )?;
        let mut area = RECT::default();
        GetClientRect(window, &mut area)?;
        let buttons = [
            (EXPORT, context.texts[0].as_str(), BS_PUSHBUTTON),
            (LOG, context.texts[1].as_str(), BS_PUSHBUTTON),
            (REPORT, context.texts[2].as_str(), BS_PUSHBUTTON),
            (
                GRID,
                "Grid Detection Overlay",
                BS_AUTOCHECKBOX | BS_PUSHLIKE,
            ),
        ];
        for (index, (id, text, style)) in buttons.into_iter().enumerate() {
            let button = CreateWindowExW(
                WINDOW_EX_STYLE::default(),
                w!("BUTTON"),
                &HSTRING::from(text),
                WS_CHILD | WS_VISIBLE | WS_TABSTOP | WINDOW_STYLE(style as u32),
                (area.right - 240) / 2,
                14 + index as i32 * 46,
                240,
                36,
                Some(window),
                Some(HMENU(id as *mut _)),
                Some(module.into()),
                None,
            )?;
            SendMessageW(
                button,
                WM_SETFONT,
                Some(WPARAM(GetStockObject(DEFAULT_GUI_FONT).0 as usize)),
                Some(LPARAM(1)),
            );
        }
        Ok(window)
    }
}

fn diagnostic_class(module: HINSTANCE, name: PCWSTR) -> windows::core::Result<WNDCLASSW> {
    // SAFETY: build.rs embeds application icon group 1. Both handles are shared.
    unsafe {
        Ok(WNDCLASSW {
            lpfnWndProc: Some(procedure),
            hInstance: module,
            hIcon: LoadIconW(Some(module), PCWSTR(std::ptr::without_provenance(1)))
                .unwrap_or_default(),
            hbrBackground: HBRUSH((COLOR_BTNFACE.0 + 1) as isize as *mut _),
            hCursor: LoadCursorW(None, IDC_ARROW)?,
            lpszClassName: name,
            ..Default::default()
        })
    }
}

unsafe extern "system" fn procedure(
    window: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match message {
        WM_COMMAND => {
            command(window, wparam.0 & 0xFFFF);
            LRESULT(0)
        }
        WM_TIMER => {
            redraw();
            LRESULT(0)
        }
        WM_DESTROY => {
            overlay(window, false);
            close_log_viewer();
            // SAFETY: ends this thread's loop.
            unsafe { PostQuitMessage(0) };
            LRESULT(0)
        }
        // SAFETY: parameters are passed on unchanged.
        _ => unsafe { DefWindowProcW(window, message, wparam, lparam) },
    }
}

fn context() -> Option<Context> {
    OPEN.with(|open| open.borrow().as_ref().map(|open| open.context.clone()))
}

fn command(window: HWND, id: usize) {
    let Some(context) = context() else {
        return;
    };
    match id {
        EXPORT => {
            if let Some(file) = save_dialog(window)
                && let Err(error) = lively_common::logging::extract_log_files(&context.paths, &file)
            {
                let text = HSTRING::from(format!("Failed to generate log report:\n{error}"));
                // SAFETY: a modal box of this thread's window.
                unsafe {
                    MessageBoxW(Some(window), &text, w!("Rustly Wallpaper"), MB_ICONERROR);
                }
            }
        }
        // UI-60: single-instance live log viewer showing the last 1000 lines.
        LOG => open_log_viewer(window),
        REPORT => match url::Url::parse(HELP) {
            Ok(address) => {
                if let Err(error) = platform::open_browser(&address) {
                    tracing::warn!(%error, "cannot open the help page");
                }
            }
            Err(error) => tracing::warn!(%error, "help address"),
        },
        GRID => {
            // SAFETY: the checkbox is a child of this window.
            let checked = unsafe {
                GetDlgItem(Some(window), GRID as i32)
                    .is_ok_and(|button| SendMessageW(button, BM_GETCHECK, None, None).0 == 1)
            };
            overlay(window, checked);
        }
        _ => {}
    }
}

fn open_log_viewer(owner: HWND) {
    let existing = OPEN.with(|open| open.borrow().as_ref().and_then(|o| o.log_window));
    if let Some(raw) = existing {
        let hwnd = HWND(raw as *mut _);
        // SAFETY: read-only handle validity check on our own thread's window.
        if unsafe { IsWindow(Some(hwnd)) }.as_bool() {
            // SAFETY: brings existing single-instance viewer to front.
            unsafe {
                let _ = ShowWindow(hwnd, SW_RESTORE);
                let _ = SetForegroundWindow(hwnd);
            }
            return;
        }
    }
    let class = HSTRING::from(LOG_CLASS);
    // SAFETY: static wndproc, owned by this diagnostic thread.
    let created = unsafe {
        let Ok(module) = GetModuleHandleW(None) else {
            return;
        };
        RegisterClassW(&WNDCLASSW {
            lpfnWndProc: Some(log_procedure),
            hInstance: module.into(),
            hbrBackground: HBRUSH((COLOR_WINDOW.0 + 1) as isize as *mut _),
            hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(),
            lpszClassName: PCWSTR(class.as_ptr()),
            ..Default::default()
        });
        let Ok(window) = CreateWindowExW(
            WINDOW_EX_STYLE::default(),
            &class,
            w!("Rustly Debug Log"),
            WS_OVERLAPPEDWINDOW | WS_VISIBLE,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            760,
            480,
            Some(owner),
            None,
            Some(module.into()),
            None,
        ) else {
            return;
        };
        let mut area = RECT::default();
        let _ = GetClientRect(window, &mut area);
        if let Ok(edit) = CreateWindowExW(
            WINDOW_EX_STYLE::default(),
            w!("EDIT"),
            PCWSTR::null(),
            WS_CHILD
                | WS_VISIBLE
                | WS_VSCROLL
                | WS_HSCROLL
                | WINDOW_STYLE(
                    (ES_MULTILINE | ES_AUTOVSCROLL | ES_AUTOHSCROLL | ES_READONLY) as u32,
                ),
            0,
            0,
            area.right,
            area.bottom,
            Some(window),
            Some(HMENU(LOG_EDIT_ID as isize as *mut _)),
            Some(module.into()),
            None,
        ) {
            SendMessageW(
                edit,
                WM_SETFONT,
                Some(WPARAM(GetStockObject(ANSI_FIXED_FONT).0 as usize)),
                Some(LPARAM(1)),
            );
            // Allow >64 KiB of log text in the multiline edit control.
            SendMessageW(edit, EM_SETLIMITTEXT, Some(WPARAM(0)), Some(LPARAM(0)));
        }
        window
    };
    let watcher =
        context().and_then(|ctx| LogWatcher::start(ctx.paths.log_dir, created.0 as isize));
    OPEN.with(|open| {
        if let Some(state) = open.borrow_mut().as_mut() {
            state.log_window = Some(created.0 as isize);
            state.log_watcher = watcher;
            state.log_text.clear();
        }
    });
    refresh_log_viewer(created, true);
}

fn close_log_viewer() {
    let existing = OPEN.with(|open| open.borrow_mut().as_mut().and_then(|o| o.log_window.take()));
    if let Some(raw) = existing {
        let hwnd = HWND(raw as *mut _);
        // SAFETY: destroys child-owned log viewer on the same thread.
        unsafe {
            if IsWindow(Some(hwnd)).as_bool() {
                let _ = DestroyWindow(hwnd);
            }
        }
    }
    let watcher = OPEN.with(|open| {
        open.borrow_mut()
            .as_mut()
            .and_then(|o| o.log_watcher.take())
    });
    if let Some(watcher) = watcher {
        watcher.stop();
    }
}

fn refresh_log_viewer(window: HWND, force: bool) {
    let Some(context) = context() else {
        return;
    };
    let Some(log_path) = newest_log(&context.paths.log_dir) else {
        return;
    };
    let Ok(text) = read_tail_lines(&log_path, LOG_MAX_LINES) else {
        return;
    };
    let unchanged = OPEN.with(|open| {
        open.borrow()
            .as_ref()
            .is_some_and(|state| !force && state.log_text == text)
    });
    if unchanged {
        return;
    }
    OPEN.with(|open| {
        if let Some(state) = open.borrow_mut().as_mut() {
            state.log_text = text.clone();
        }
    });
    // SAFETY: updates the read-only EDIT child of our own window.
    unsafe {
        if let Ok(edit) = GetDlgItem(Some(window), LOG_EDIT_ID) {
            let _ = SetWindowTextW(edit, &HSTRING::from(text));
            let count = SendMessageW(edit, EM_GETLINECOUNT, None, None).0 as isize;
            SendMessageW(edit, EM_LINESCROLL, Some(WPARAM(0)), Some(LPARAM(count)));
        }
    }
}

unsafe extern "system" fn log_procedure(
    window: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match message {
        WM_SIZE => {
            let mut area = RECT::default();
            // SAFETY: resizes child edit control to fill client area.
            unsafe {
                if GetClientRect(window, &mut area).is_ok()
                    && let Ok(edit) = GetDlgItem(Some(window), LOG_EDIT_ID)
                {
                    let _ = MoveWindow(edit, 0, 0, area.right, area.bottom, true);
                }
            }
            LRESULT(0)
        }
        WM_APP_LOG_CHANGED => {
            refresh_log_viewer(window, false);
            LRESULT(0)
        }
        WM_DESTROY => {
            let watcher = OPEN.with(|open| {
                open.borrow_mut().as_mut().and_then(|state| {
                    state.log_window = None;
                    state.log_text.clear();
                    state.log_watcher.take()
                })
            });
            if let Some(watcher) = watcher {
                watcher.stop();
            }
            LRESULT(0)
        }
        // SAFETY: default handling for all other messages.
        _ => unsafe { DefWindowProcW(window, message, wparam, lparam) },
    }
}

fn newest_log(directory: &Path) -> Option<PathBuf> {
    std::fs::read_dir(directory)
        .ok()?
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.extension().is_some_and(|e| e == "txt"))
        .max()
}

fn save_dialog(owner: HWND) -> Option<PathBuf> {
    let name = format!("lively_log_{}.zip", lively_shell::logging::local_stamp());
    let mut file = [0u16; 1024];
    for (slot, unit) in file.iter_mut().zip(name.encode_utf16().take(1023)) {
        *slot = unit;
    }
    let mut dialog = OPENFILENAMEW {
        lStructSize: size_of::<OPENFILENAMEW>() as u32,
        hwndOwner: owner,
        lpstrFilter: w!("Compressed archive (.zip)\0*.zip\0"),
        lpstrFile: PWSTR(file.as_mut_ptr()),
        nMaxFile: file.len() as u32,
        lpstrDefExt: w!("zip"),
        Flags: OFN_OVERWRITEPROMPT | OFN_NOCHANGEDIR,
        ..Default::default()
    };
    // SAFETY: the structure and its buffers live across the modal call.
    if !unsafe { GetSaveFileNameW(&mut dialog) }.as_bool() {
        return None;
    }
    let length = file.iter().position(|&unit| unit == 0)?;
    Some(PathBuf::from(String::from_utf16_lossy(&file[..length])))
}

/// Add or remove the grid over every display.
fn overlay(window: HWND, on: bool) {
    // SAFETY: this thread's own timer and windows.
    unsafe {
        let _ = KillTimer(Some(window), TIMER);
    }
    let old = OPEN.with(|open| {
        open.borrow_mut()
            .as_mut()
            .map(|open| std::mem::take(&mut open.overlays))
            .unwrap_or_default()
    });
    drop(old);
    let Some(context) = context() else {
        return;
    };
    if !on {
        return;
    }
    let mut overlays = Vec::new();
    for display in &context.displays {
        match Overlay::new(display.working_area) {
            Ok(Some(overlay)) => overlays.push(overlay),
            Ok(None) => {}
            Err(error) => tracing::warn!(%error, "grid overlay"),
        }
    }
    if overlays.is_empty() {
        return;
    }
    OPEN.with(|open| {
        if let Some(open) = open.borrow_mut().as_mut() {
            open.overlays = overlays;
        }
    });
    // SAFETY: a timer of this thread's window, removed above.
    unsafe {
        SetTimer(Some(window), TIMER, context.interval_ms.max(50), None);
    }
    redraw();
}

unsafe extern "system" fn overlay_procedure(
    window: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    // SAFETY: parameters are passed on unchanged.
    unsafe { DefWindowProcW(window, message, wparam, lparam) }
}

impl Overlay {
    fn new(area: Rectangle) -> windows::core::Result<Option<Self>> {
        if area.width <= 0 || area.height <= 0 {
            return Ok(None);
        }
        let class = HSTRING::from(OVERLAY_CLASS);
        // SAFETY: static procedure and terminated strings.
        unsafe {
            let module = GetModuleHandleW(None)?;
            RegisterClassW(&WNDCLASSW {
                lpfnWndProc: Some(overlay_procedure),
                hInstance: module.into(),
                lpszClassName: PCWSTR(class.as_ptr()),
                ..Default::default()
            });
            let window = CreateWindowExW(
                WS_EX_LAYERED
                    | WS_EX_TRANSPARENT
                    | WS_EX_TOOLWINDOW
                    | WS_EX_TOPMOST
                    | WS_EX_NOACTIVATE,
                &class,
                w!("Lively grid"),
                WS_POPUP,
                area.x,
                area.y,
                area.width,
                area.height,
                None,
                None,
                Some(module.into()),
                None,
            )?;
            Ok(Some(Self {
                window,
                area,
                drawn: None,
            }))
        }
    }

    fn redraw(
        &mut self,
        windows: &[(HMONITOR, Rectangle)],
        tile: i32,
    ) -> windows::core::Result<()> {
        // SAFETY: queries of a window created by this thread.
        let (monitor, dpi) = unsafe {
            (
                MonitorFromWindow(self.window, MONITOR_DEFAULTTONEAREST),
                GetDpiForWindow(self.window).max(USER_DEFAULT_SCREEN_DPI),
            )
        };
        let scale = f64::from(dpi) / f64::from(USER_DEFAULT_SCREEN_DPI);
        // Maximized windows can extend past the edge of their display.
        let local: Vec<_> = windows
            .iter()
            .filter(|(on, _)| *on == monitor)
            .map(|(_, bounds)| to_dips(*bounds, self.area, scale))
            .collect();
        let screen = to_dips(self.area, self.area, scale);
        let (columns, _, covered) = covered_tiles(&local, screen, tile);
        if self
            .drawn
            .as_ref()
            .is_some_and(|(last_dpi, last)| *last_dpi == dpi && *last == covered)
        {
            return Ok(());
        }
        let (width, height) = (self.area.width, self.area.height);
        layered::draw(self.window, (width, height), 255, |pixels| {
            paint_grid(pixels, width as usize, columns, &covered, tile, scale);
        })?;
        // SAFETY: a window created by this thread with WS_EX_NOACTIVATE.
        unsafe {
            let _ = ShowWindow(self.window, SW_SHOWNOACTIVATE);
        }
        self.drawn = Some((dpi, covered));
        Ok(())
    }
}

fn redraw() {
    let mut handles = Vec::new();
    if platform::visible_top_level_windows(&mut handles).is_err() {
        return;
    }
    let windows: Vec<(HMONITOR, Rectangle)> = handles
        .into_iter()
        .filter_map(|handle| {
            // SAFETY: a stale handle only gives the nearest display or no bounds.
            let monitor = unsafe { MonitorFromWindow(handle, MONITOR_DEFAULTTONEAREST) };
            Some((monitor, platform::window_rect(handle).ok()?))
        })
        .collect();
    OPEN.with(|open| {
        let mut open = open.borrow_mut();
        let Some(open) = open.as_mut() else {
            return;
        };
        let tile = open.context.tile.max(1);
        for overlay in &mut open.overlays {
            if let Err(error) = overlay.redraw(&windows, tile) {
                tracing::warn!(%error, "grid overlay");
            }
        }
    });
}

/// `bounds` relative to `screen`, in the device-independent pixels upstream's tiles have.
fn to_dips(bounds: Rectangle, screen: Rectangle, scale: f64) -> Rectangle {
    let dips = |value: i32| (f64::from(value) / scale) as i32;
    let (left, top) = (bounds.x - screen.x, bounds.y - screen.y);
    let (x, y) = (dips(left), dips(top));
    Rectangle::new(
        x,
        y,
        dips(left + bounds.width) - x,
        dips(top + bounds.height) - y,
    )
}

/// Upstream's colours: covered tiles in light red, every tile with a grey line.
fn paint_grid(
    pixels: &mut [u32],
    width: usize,
    columns: usize,
    covered: &[bool],
    tile: i32,
    scale: f64,
) {
    let red = layered::pixel(50, [255, 0, 0]);
    let grey = layered::pixel(100, [128, 128, 128]);
    let line = scale.round().max(1.0) as usize;
    let edge = |index: usize| (index as f64 * f64::from(tile) * scale).round() as usize;
    // For each position its tile, and whether it is on that tile's line.
    let positions = |length: usize| {
        let mut index = 0;
        (0..length)
            .map(|at| {
                if at >= edge(index + 1) {
                    index += 1;
                }
                (
                    index,
                    at < edge(index) + line || at + line >= edge(index + 1),
                )
            })
            .collect::<Vec<_>>()
    };
    let across = positions(width);
    let down = positions(pixels.len() / width.max(1));
    for (row, (tile_y, line_y)) in pixels.chunks_exact_mut(width.max(1)).zip(down) {
        for (pixel, (tile_x, line_x)) in row.iter_mut().zip(&across) {
            *pixel = if line_y || *line_x {
                grey
            } else if covered.get(tile_y * columns + tile_x) == Some(&true) {
                red
            } else {
                0
            };
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn diagnostic_title_bar_uses_the_embedded_application_icon() {
        // SAFETY: both handles are borrowed from the running test executable or the system.
        unsafe {
            let module = GetModuleHandleW(None).unwrap();
            let class = diagnostic_class(module.into(), w!("DiagnosticTest")).unwrap();
            assert!(!class.hIcon.is_invalid());
            assert_ne!(class.hIcon, LoadIconW(None, IDI_APPLICATION).unwrap());
        }
    }

    #[test]
    // DISP-21: the overlay marks exactly the tiles a window touches, on its own display.
    fn overlay_tiles() {
        let screen = Rectangle::new(100, 0, 250, 100);
        let windows = [
            Rectangle::new(100, 0, 101, 100),
            Rectangle::new(1000, 0, 50, 50),
        ];
        let (columns, rows, covered) = covered_tiles(&windows, screen, 100);
        assert_eq!((columns, rows), (3, 1));
        assert_eq!(covered, [true, true, false]);
    }

    #[test]
    fn overlay_draws_only_coverage_from_its_display() {
        assert!(
            Overlay::new(Rectangle::new(0, 0, 0, 100))
                .unwrap()
                .is_none()
        );
        // A small test window outside the workspace, with synthetic coverage.
        let area = Rectangle::new(-30_000, -30_000, 200, 100);
        let mut overlay = Overlay::new(area).unwrap().unwrap();
        // SAFETY: this test owns the window.
        let monitor = unsafe { MonitorFromWindow(overlay.window, MONITOR_DEFAULTTONEAREST) };
        assert_ne!(monitor, HMONITOR::default());
        // SAFETY: the test owns the window.
        let visible = unsafe { IsWindowVisible(overlay.window) };
        assert!(!visible.as_bool());

        overlay.redraw(&[(HMONITOR::default(), area)], 50).unwrap();
        // SAFETY: the test owns the window.
        let visible = unsafe { IsWindowVisible(overlay.window) };
        assert!(visible.as_bool());
        assert_eq!(platform::window_rect(overlay.window).unwrap(), area);
        assert!(
            overlay
                .drawn
                .as_ref()
                .unwrap()
                .1
                .iter()
                .all(|covered| !covered)
        );
        let drawn = overlay.drawn.as_ref().unwrap().1.as_ptr();
        overlay.redraw(&[(HMONITOR::default(), area)], 50).unwrap();
        assert_eq!(overlay.drawn.as_ref().unwrap().1.as_ptr(), drawn);
        overlay.redraw(&[(monitor, area)], 50).unwrap();
        assert!(
            overlay
                .drawn
                .as_ref()
                .unwrap()
                .1
                .iter()
                .all(|covered| *covered)
        );
        let window = overlay.window;
        drop(overlay);
        // SAFETY: IsWindow accepts the destroyed handle for a validity check.
        let alive = unsafe { IsWindow(Some(window)) };
        assert!(!alive.as_bool());
    }

    #[test]
    // UI-61: tiles are as large as upstream's on a scaled display, and drawn in its colours.
    fn overlay_follows_the_scale_and_upstreams_colours() {
        let screen = Rectangle::new(1000, 0, 600, 300);
        let bounds = Rectangle::new(1200, 0, 100, 300);
        let screen_dips = to_dips(screen, screen, 2.0);
        assert_eq!(screen_dips, Rectangle::new(0, 0, 300, 150));
        let (columns, rows, covered) =
            covered_tiles(&[to_dips(bounds, screen, 2.0)], screen_dips, 100);
        assert_eq!((columns, rows), (3, 2));
        assert_eq!(covered, [false, true, false, false, true, false]);

        let mut pixels = vec![1; 600 * 300];
        paint_grid(&mut pixels, 600, columns, &covered, 100, 2.0);
        assert_eq!(pixels[600 * 100 + 100], 0);
        assert_eq!(pixels[600 * 100 + 300], 0x3232_0000);
        assert_eq!(pixels[600 * 100 + 200], 0x6432_3232);
        assert_eq!(pixels[600 * 250 + 300], 0x3232_0000);
    }

    #[test]
    // UI-60: when watcher setup fails (e.g. FindFirstChangeNotificationW on a regular file),
    // the stop-event handle must remain owned and valid through SetEvent, join, and CloseHandle.
    fn log_watcher_stop_after_setup_failure_keeps_handle_valid() {
        let dir = tempfile::tempdir().unwrap();
        let regular_file = dir.path().join("not-a-directory.txt");
        std::fs::write(&regular_file, "x").unwrap();

        let mut watcher =
            LogWatcher::start(regular_file, 0).expect("event creation and thread spawn succeed");
        // Wait for the watcher thread to observe FindFirstChangeNotificationW failure and finish.
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(3);
        while watcher
            .thread
            .as_ref()
            .is_some_and(|handle| !handle.is_finished())
        {
            assert!(
                std::time::Instant::now() < deadline,
                "watcher thread did not exit after setup failure"
            );
            std::thread::sleep(std::time::Duration::from_millis(10));
        }

        let (signaled, closed) = watcher.stop_inner();
        assert!(
            signaled.is_ok(),
            "SetEvent must succeed on still-owned handle: {signaled:?}"
        );
        assert!(
            closed.is_ok(),
            "CloseHandle must succeed once after join: {closed:?}"
        );
    }
}
