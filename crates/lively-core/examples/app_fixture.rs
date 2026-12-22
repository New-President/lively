//! Inert owned application wallpaper fixture. Only ordinary windows are created.
//! Optional flags:
//! - `--record <path>`: writes cwd and arguments as JSON
//! - `--delay-ms <ms>`: delays window creation
//! - `--godot`: creates a decoy window plus an `Engine` class window
//! - `--unity-dialog`: creates a dialog with a `"Play!"` button that spawns the game window
//! - `--with-menu`: attaches a Win32 menu bar to the main window
//! - `--audio-after-ms <ms>`: opens an audio session, which never plays, after the window
//! - `--heartbeat <path>`: writes an incrementing counter every 50 ms on a worker thread
/// Initialises a stream on the default output without starting it, and keeps it.
#[cfg(windows)]
fn silent_session() -> windows::core::Result<()> {
    use windows::Win32::{Media::Audio::*, System::Com::*};
    // SAFETY: ordinary COM calls on this thread, which keeps every interface until the end.
    unsafe {
        CoInitializeEx(None, COINIT_MULTITHREADED).ok()?;
        let devices: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
        let output = devices.GetDefaultAudioEndpoint(eRender, eMultimedia)?;
        let client: IAudioClient = output.Activate(CLSCTX_ALL, None)?;
        let format = client.GetMixFormat()?;
        let result = client.Initialize(AUDCLNT_SHAREMODE_SHARED, 0, 1_000_000, 0, format, None);
        CoTaskMemFree(Some(format.cast()));
        result?;
        loop {
            std::thread::park();
        }
    }
}

#[cfg(windows)]
fn main() -> anyhow::Result<()> {
    use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering};
    use std::time::Duration;
    use windows::{
        Win32::{
            Foundation::*, System::LibraryLoader::GetModuleHandleW, UI::WindowsAndMessaging::*,
        },
        core::w,
    };

    let args: Vec<String> = std::env::args().collect();
    let flag = |name: &str| args.iter().any(|a| a == name);
    let value = |name: &str| -> Option<String> {
        args.iter()
            .position(|a| a == name)
            .and_then(|i| args.get(i + 1))
            .cloned()
    };

    if let Some(record) = value("--record") {
        let cwd = std::env::current_dir()?;
        let payload = serde_json::json!({
            "cwd": cwd.to_string_lossy(),
            "args": &args[1..],
        });
        std::fs::write(record, payload.to_string())?;
    }

    if let Some(heartbeat) = value("--heartbeat") {
        std::thread::spawn(move || {
            let mut ticks = 0u64;
            loop {
                ticks += 1;
                let _ = std::fs::write(&heartbeat, ticks.to_string());
                std::thread::sleep(Duration::from_millis(50));
            }
        });
    }

    if let Some(ms) = value("--audio-after-ms").and_then(|s| s.parse::<u64>().ok()) {
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(ms));
            silent_session().unwrap();
        });
    }

    if let Some(ms) = value("--delay-ms").and_then(|s| s.parse::<u64>().ok()) {
        std::thread::sleep(Duration::from_millis(ms));
    }

    static WITH_MENU: AtomicBool = AtomicBool::new(false);
    static GAME_WINDOW: AtomicIsize = AtomicIsize::new(0);
    WITH_MENU.store(flag("--with-menu"), Ordering::SeqCst);

    unsafe extern "system" fn procedure(
        hwnd: HWND,
        message: u32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> LRESULT {
        // SAFETY: Windows supplies a live window and scalar message parameters.
        unsafe { DefWindowProcW(hwnd, message, wparam, lparam) }
    }

    unsafe extern "system" fn unity_dialog_proc(
        hwnd: HWND,
        message: u32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> LRESULT {
        if message == WM_COMMAND && (wparam.0 & 0xffff) == 101 {
            // SAFETY: creates this process's own follow-up game window and hides the dialog.
            unsafe {
                let module = GetModuleHandleW(None).unwrap();
                let menu = if WITH_MENU.load(Ordering::SeqCst) {
                    let menu = CreateMenu().unwrap();
                    let _ = AppendMenuW(menu, MF_STRING, 1, w!("File"));
                    Some(menu)
                } else {
                    None
                };
                let game = CreateWindowExW(
                    WINDOW_EX_STYLE::default(),
                    w!("LivelyRust.Test.Application"),
                    w!("Lively Rust Unity Game"),
                    WS_OVERLAPPEDWINDOW,
                    0,
                    0,
                    160,
                    120,
                    None,
                    menu,
                    Some(module.into()),
                    None,
                )
                .unwrap();
                GAME_WINDOW.store(game.0 as isize, Ordering::SeqCst);
                let _ = ShowWindow(hwnd, SW_HIDE);
                let _ = ShowWindow(game, SW_SHOWNOACTIVATE);
            }
            return LRESULT(0);
        }
        // SAFETY: forwards all other messages to Win32 default handler.
        unsafe { DefWindowProcW(hwnd, message, wparam, lparam) }
    }

    // SAFETY: classes live until this process exits; only its own ordinary windows are created.
    unsafe {
        let module = GetModuleHandleW(None)?;
        let app_class = WNDCLASSW {
            lpfnWndProc: Some(procedure),
            hInstance: module.into(),
            lpszClassName: w!("LivelyRust.Test.Application"),
            ..Default::default()
        };
        anyhow::ensure!(RegisterClassW(&app_class) != 0, "register fixture window");

        let make_menu = || -> anyhow::Result<Option<HMENU>> {
            if !flag("--with-menu") {
                return Ok(None);
            }
            let menu = CreateMenu()?;
            AppendMenuW(menu, MF_STRING, 1, w!("File"))?;
            Ok(Some(menu))
        };

        if flag("--godot") {
            let decoy = CreateWindowExW(
                WINDOW_EX_STYLE::default(),
                app_class.lpszClassName,
                w!("Godot Launcher Decoy"),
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
            let engine_class = WNDCLASSW {
                lpfnWndProc: Some(procedure),
                hInstance: module.into(),
                lpszClassName: w!("Engine"),
                ..Default::default()
            };
            anyhow::ensure!(RegisterClassW(&engine_class) != 0, "register Engine window");
            let engine = CreateWindowExW(
                WINDOW_EX_STYLE::default(),
                engine_class.lpszClassName,
                w!("Godot Engine Fixture"),
                WS_OVERLAPPEDWINDOW,
                0,
                0,
                160,
                120,
                None,
                make_menu()?,
                Some(module.into()),
                None,
            )?;
            let _ = ShowWindow(decoy, SW_SHOWNOACTIVATE);
            let _ = ShowWindow(engine, SW_SHOWNOACTIVATE);
        } else if flag("--unity-dialog") {
            let dialog_class = WNDCLASSW {
                lpfnWndProc: Some(unity_dialog_proc),
                hInstance: module.into(),
                lpszClassName: w!("LivelyRust.Test.UnityDialog"),
                ..Default::default()
            };
            anyhow::ensure!(
                RegisterClassW(&dialog_class) != 0,
                "register Unity dialog window"
            );
            let dialog = CreateWindowExW(
                WINDOW_EX_STYLE::default(),
                dialog_class.lpszClassName,
                w!("Unity Configuration"),
                WS_OVERLAPPEDWINDOW,
                0,
                0,
                200,
                120,
                None,
                None,
                Some(module.into()),
                None,
            )?;
            let _play = CreateWindowExW(
                WINDOW_EX_STYLE::default(),
                w!("Button"),
                w!("Play!"),
                WS_CHILD | WS_VISIBLE,
                10,
                10,
                80,
                25,
                Some(dialog),
                Some(HMENU(101 as *mut _)),
                Some(module.into()),
                None,
            )?;
            let _ = ShowWindow(dialog, SW_SHOWNOACTIVATE);
        } else {
            let window = CreateWindowExW(
                WINDOW_EX_STYLE::default(),
                app_class.lpszClassName,
                w!("Lively Rust test fixture"),
                WS_OVERLAPPEDWINDOW,
                0,
                0,
                160,
                120,
                None,
                make_menu()?,
                Some(module.into()),
                None,
            )?;
            let _ = ShowWindow(window, SW_SHOWNOACTIVATE);
        }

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
