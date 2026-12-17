//! `Views/DiagnosticMenu`, `ViewModels/DiagnosticViewModel.cs` and the grid overlay of
//! `Views/WindowCoverageDebugOverlay`. The window has its own thread, so its modal save
//! dialog never stops the core's loop. Nothing exists until it is opened.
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
        System::LibraryLoader::GetModuleHandleW,
        UI::{Controls::Dialogs::*, Shell::ShellExecuteW, WindowsAndMessaging::*},
    },
    core::{HSTRING, PCWSTR, PWSTR, w},
};

pub const CLASS: &str = "LivelyRust.Diagnostics";
pub const OVERLAY_CLASS: &str = "LivelyRust.Diagnostics.Grid";
const HELP: &str = "https://github.com/rocksdanister/lively/wiki/Common-Problems";
const EXPORT: usize = 101;
const LOG: usize = 102;
const REPORT: usize = 103;
const GRID: usize = 104;
const TIMER: usize = 1;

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

struct Open {
    context: Context,
    overlays: Vec<(isize, Rectangle)>,
}

thread_local! {
    static OPEN: RefCell<Option<Open>> = const { RefCell::new(None) };
}

#[derive(Default)]
pub struct Diagnostic {
    open: Option<(isize, JoinHandle<()>)>,
}

impl Diagnostic {
    /// Show the window, or bring the one that is open to the front.
    pub fn show(&mut self, context: Context) -> anyhow::Result<()> {
        if let Some((window, thread)) = self.open.as_ref()
            && !thread.is_finished()
        {
            // SAFETY: a handle of this process; a stale one only makes the calls fail.
            unsafe {
                let window = HWND(*window as *mut _);
                let _ = ShowWindow(window, SW_RESTORE);
                let _ = SetForegroundWindow(window);
            }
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
        RegisterClassW(&WNDCLASSW {
            lpfnWndProc: Some(procedure),
            hInstance: module.into(),
            hbrBackground: HBRUSH((COLOR_BTNFACE.0 + 1) as isize as *mut _),
            hCursor: LoadCursorW(None, IDC_ARROW)?,
            lpszClassName: PCWSTR(class.as_ptr()),
            ..Default::default()
        });
        let window = CreateWindowExW(
            WINDOW_EX_STYLE::default(),
            &class,
            w!("Lively Diagnostics"),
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
                    MessageBoxW(Some(window), &text, w!("Lively Wallpaper"), MB_ICONERROR);
                }
            }
        }
        // Upstream shows its own log viewer; the newest log opens in the user's editor.
        LOG => {
            if let Some(log) = newest_log(&context.paths.log_dir) {
                // SAFETY: terminated strings that outlive the call.
                unsafe {
                    ShellExecuteW(
                        Some(window),
                        w!("open"),
                        &HSTRING::from(log.as_os_str()),
                        PCWSTR::null(),
                        PCWSTR::null(),
                        SW_SHOWNORMAL,
                    );
                }
            }
        }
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
    for (handle, _) in old {
        // SAFETY: an overlay created by this thread.
        unsafe {
            let _ = DestroyWindow(HWND(handle as *mut _));
        }
    }
    let Some(context) = context() else {
        return;
    };
    if !on {
        return;
    }
    let mut overlays = Vec::new();
    for display in &context.displays {
        match overlay_window(display.working_area) {
            Ok(handle) => overlays.push((handle.0 as isize, display.working_area)),
            Err(error) => tracing::warn!(%error, "grid overlay"),
        }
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

/// Black is transparent in these windows.
fn overlay_window(area: Rectangle) -> windows::core::Result<HWND> {
    let class = HSTRING::from(OVERLAY_CLASS);
    // SAFETY: static procedure and terminated strings; the window is layered as required by
    // the attribute call.
    unsafe {
        let module = GetModuleHandleW(None)?;
        RegisterClassW(&WNDCLASSW {
            lpfnWndProc: Some(overlay_procedure),
            hInstance: module.into(),
            hbrBackground: HBRUSH(GetStockObject(BLACK_BRUSH).0),
            lpszClassName: PCWSTR(class.as_ptr()),
            ..Default::default()
        });
        let window = CreateWindowExW(
            WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_TOOLWINDOW | WS_EX_TOPMOST | WS_EX_NOACTIVATE,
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
        SetLayeredWindowAttributes(window, COLORREF(0), 100, LWA_COLORKEY | LWA_ALPHA)?;
        let _ = ShowWindow(window, SW_SHOWNOACTIVATE);
        Ok(window)
    }
}

fn redraw() {
    let Some((overlays, tile)) = OPEN.with(|open| {
        open.borrow()
            .as_ref()
            .map(|open| (open.overlays.clone(), open.context.tile.max(1)))
    }) else {
        return;
    };
    let mut handles = Vec::new();
    if platform::visible_top_level_windows(&mut handles).is_err() {
        return;
    }
    let windows: Vec<Rectangle> = handles
        .into_iter()
        .filter_map(|handle| platform::window_rect(handle).ok())
        .collect();
    for (handle, area) in overlays {
        let (columns, _, covered) = covered_tiles(&windows, area, tile);
        let handle = HWND(handle as *mut _);
        // SAFETY: painting an overlay of this thread; every GDI object created is deleted.
        unsafe {
            let context = GetDC(Some(handle));
            let red = CreateSolidBrush(COLORREF(0x0000_00FF));
            let grey = CreateSolidBrush(COLORREF(0x0080_8080));
            let black = HBRUSH(GetStockObject(BLACK_BRUSH).0);
            for (index, covered) in covered.into_iter().enumerate() {
                let x = (index % columns) as i32 * tile;
                let y = (index / columns) as i32 * tile;
                let square = RECT {
                    left: x,
                    top: y,
                    right: x + tile,
                    bottom: y + tile,
                };
                FillRect(context, &square, if covered { red } else { black });
                FrameRect(context, &square, grey);
            }
            let _ = DeleteObject(red.into());
            let _ = DeleteObject(grey.into());
            ReleaseDC(Some(handle), context);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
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
}
