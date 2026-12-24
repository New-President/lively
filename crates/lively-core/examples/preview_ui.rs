//! Dialog transport observer. Tests supply decisions through the public RPC themselves.
//! With `LIVELY_UI_WINDOW` set it also has an ordinary window, which follows `WM RECT` and
//! ends the process when closed, `LIVELY_UI_LINGERS` milliseconds later if that is set.
use std::io::{BufRead, Write};

/// Record every line the core writes to this process, and obey `rectangle` for `WM RECT`.
fn commands(path: &std::path::Path, rectangle: impl Fn(i32, i32, i32, i32)) -> anyhow::Result<()> {
    for line in std::io::stdin().lock().lines() {
        let mut output = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(path)?;
        let line = line?;
        writeln!(output, "{line}")?;
        output.flush()?;
        if let Some(numbers) = line.strip_prefix("WM RECT ") {
            let numbers: Vec<i32> = numbers
                .split_whitespace()
                .filter_map(|n| n.parse().ok())
                .collect();
            if let [x, y, width, height] = numbers[..] {
                rectangle(x, y, width, height);
            }
        }
        // Stands in for a UI that dies with its dialog open.
        if std::env::var_os("LIVELY_PREVIEW_UI_EXITS").is_some()
            && line.starts_with("WM LIBRARY_PREVIEW ")
        {
            break;
        }
    }
    Ok(())
}

#[cfg(windows)]
fn window(path: std::path::PathBuf) -> anyhow::Result<()> {
    use windows::{
        Win32::{
            Foundation::*, System::LibraryLoader::GetModuleHandleW, UI::WindowsAndMessaging::*,
        },
        core::w,
    };
    unsafe extern "system" fn procedure(
        hwnd: HWND,
        message: u32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> LRESULT {
        // SAFETY: Windows supplies a live window and scalar message parameters.
        unsafe {
            if message == WM_DESTROY {
                PostQuitMessage(0);
            }
            DefWindowProcW(hwnd, message, wparam, lparam)
        }
    }
    // SAFETY: the class lives until this process exits; only its own ordinary window is made.
    let handle = unsafe {
        let module = GetModuleHandleW(None)?;
        let class = WNDCLASSW {
            lpfnWndProc: Some(procedure),
            hInstance: module.into(),
            lpszClassName: w!("LivelyRust.Test.Ui"),
            ..Default::default()
        };
        anyhow::ensure!(RegisterClassW(&class) != 0, "register the window class");
        let window = CreateWindowExW(
            WINDOW_EX_STYLE::default(),
            class.lpszClassName,
            w!("Lively Rust test UI"),
            WS_OVERLAPPEDWINDOW,
            100,
            100,
            400,
            300,
            None,
            None,
            Some(module.into()),
            None,
        )?;
        let _ = ShowWindow(window, SW_SHOWNOACTIVATE);
        window.0 as isize
    };
    std::thread::spawn(move || {
        let _ = commands(&path, |x, y, width, height| {
            // SAFETY: a scalar-only call on this process's own window.
            let _ = unsafe {
                SetWindowPos(
                    HWND(handle as *mut _),
                    None,
                    x,
                    y,
                    width,
                    height,
                    SWP_NOZORDER | SWP_NOACTIVATE,
                )
            };
        });
        std::process::exit(0);
    });
    let mut message = MSG::default();
    // SAFETY: the standard message loop of the thread that made the window.
    unsafe {
        while GetMessageW(&mut message, None, 0, 0).as_bool() {
            let _ = TranslateMessage(&message);
            DispatchMessageW(&message);
        }
    }
    // Stands in for a UI that finishes its work after its window is gone, and still reads.
    if let Some(time) = std::env::var("LIVELY_UI_LINGERS")
        .ok()
        .and_then(|time| time.parse().ok())
    {
        std::thread::sleep(std::time::Duration::from_millis(time));
    }
    Ok(())
}

fn main() -> anyhow::Result<()> {
    let path = std::path::PathBuf::from(
        std::env::var_os("LIVELY_PREVIEW_RECORD")
            .ok_or_else(|| anyhow::anyhow!("record missing"))?,
    );
    // One line per start, with the arguments this launch was given.
    let args: Vec<_> = std::env::args().skip(1).collect();
    writeln!(
        std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&path)?,
        "STARTED {}",
        args.join(" ")
    )?;
    #[cfg(windows)]
    if std::env::var_os("LIVELY_UI_WINDOW").is_some() {
        return window(path);
    }
    commands(&path, |_, _, _, _| {})
}
