//! Inert owned application wallpaper fixture. Only an ordinary window is created.
#[cfg(windows)]
fn main() -> anyhow::Result<()> {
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
        unsafe { DefWindowProcW(hwnd, message, wparam, lparam) }
    }
    // SAFETY: the class lives until this process exits; only its own ordinary window is created.
    unsafe {
        let module = GetModuleHandleW(None)?;
        let class = WNDCLASSW {
            lpfnWndProc: Some(procedure),
            hInstance: module.into(),
            lpszClassName: w!("LivelyRust.Test.Application"),
            ..Default::default()
        };
        anyhow::ensure!(RegisterClassW(&class) != 0, "register fixture window");
        let window = CreateWindowExW(
            WINDOW_EX_STYLE::default(),
            class.lpszClassName,
            w!("Lively Rust test fixture"),
            WS_OVERLAPPEDWINDOW,
            0,
            0,
            160,
            120,
            None,
            None,
            Some(module.into()),
            None,
        )?;
        let _ = ShowWindow(window, SW_SHOWNOACTIVATE);
        let mut message = MSG::default();
        while GetMessageW(&mut message, None, 0, 0).as_bool() {
            let _ = TranslateMessage(&message);
            DispatchMessageW(&message);
        }
    }
    Ok(())
}
#[cfg(not(windows))]
fn main() {}
