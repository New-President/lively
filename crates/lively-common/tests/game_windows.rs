//! APP-03 and APP-04: Godot `Engine` window-class lookup and Unity `"Play!"` dialog dismissal.
#![cfg(windows)]

use lively_common::platform::system::probe_process_or_game_window;
use lively_models::WallpaperType;
use std::{
    sync::{
        Mutex,
        atomic::{AtomicBool, AtomicIsize, Ordering},
        mpsc,
    },
    time::{Duration, Instant},
};
use windows::{
    Win32::{Foundation::*, UI::WindowsAndMessaging::*},
    core::w,
};

static WINDOW_TEST_LOCK: Mutex<()> = Mutex::new(());

/// Probe this process as the core's player loop does, until a window turns up.
fn poll_for_window(kind: WallpaperType, timeout: Duration) -> Option<HWND> {
    let deadline = Instant::now() + timeout;
    let mut dismissed = None;
    loop {
        let found = probe_process_or_game_window(std::process::id(), kind, &mut dismissed).unwrap();
        if found.is_some() || Instant::now() >= deadline {
            return found;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
}

#[test]
// APP-03: Godot window discovery selects the process's `Engine` class window over other windows.
fn godot_lookup_selects_engine_window_class() {
    let _serial = WINDOW_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let (ready_tx, ready_rx) = mpsc::channel();
    let (stop_tx, stop_rx) = mpsc::channel();
    let thread = std::thread::spawn(move || {
        unsafe extern "system" fn wndproc(
            hwnd: HWND,
            message: u32,
            wparam: WPARAM,
            lparam: LPARAM,
        ) -> LRESULT {
            if message == WM_APP + 1 {
                // SAFETY: called on the message-loop thread to quit cleanly.
                unsafe { PostQuitMessage(0) };
                return LRESULT(0);
            }
            // SAFETY: forwards unhandled messages to Win32 default handler.
            unsafe { DefWindowProcW(hwnd, message, wparam, lparam) }
        }
        // SAFETY: registers test-local window classes and destroys both windows before exiting.
        unsafe {
            let instance = HINSTANCE::default();
            let decoy_class = WNDCLASSW {
                lpfnWndProc: Some(wndproc),
                hInstance: instance,
                lpszClassName: w!("LivelyCommon.Test.Decoy"),
                ..Default::default()
            };
            let engine_class = WNDCLASSW {
                lpfnWndProc: Some(wndproc),
                hInstance: instance,
                lpszClassName: w!("Engine"),
                ..Default::default()
            };
            let _ = RegisterClassW(&decoy_class);
            let _ = RegisterClassW(&engine_class);
            let decoy = CreateWindowExW(
                WINDOW_EX_STYLE::default(),
                decoy_class.lpszClassName,
                w!("Decoy Window"),
                WS_OVERLAPPEDWINDOW,
                -32000,
                -32000,
                100,
                100,
                None,
                None,
                Some(instance),
                None,
            )
            .unwrap();
            let engine = CreateWindowExW(
                WINDOW_EX_STYLE::default(),
                engine_class.lpszClassName,
                w!("Godot Engine Window"),
                WS_OVERLAPPEDWINDOW,
                -32000,
                -32000,
                100,
                100,
                None,
                None,
                Some(instance),
                None,
            )
            .unwrap();
            let _ = ShowWindow(decoy, SW_SHOWNOACTIVATE);
            let _ = ShowWindow(engine, SW_SHOWNOACTIVATE);
            ready_tx
                .send((decoy.0 as isize, engine.0 as isize))
                .unwrap();
            let mut msg = MSG::default();
            while GetMessageW(&mut msg, None, 0, 0).as_bool() {
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
                if stop_rx.try_recv().is_ok() {
                    break;
                }
            }
            let _ = DestroyWindow(engine);
            let _ = DestroyWindow(decoy);
        }
    });

    let (decoy, engine) = ready_rx.recv_timeout(Duration::from_secs(5)).unwrap();
    let found = poll_for_window(WallpaperType::godot, Duration::from_secs(3));
    let _ = stop_tx.send(());
    // SAFETY: posts scalar quit message to the test thread's owned window.
    unsafe {
        let _ = PostMessageW(
            Some(HWND(engine as *mut _)),
            WM_APP + 1,
            WPARAM(0),
            LPARAM(0),
        );
    }
    thread.join().unwrap();

    assert_eq!(found.map(|h| h.0 as isize), Some(engine));
    assert_ne!(found.map(|h| h.0 as isize), Some(decoy));
}

#[test]
// APP-04: Unity configuration dialog with a `"Play!"` button is clicked automatically and the
// subsequent game window is returned.
fn unity_play_dialog_is_clicked_and_game_window_is_returned() {
    let _serial = WINDOW_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    static CLICKED: AtomicBool = AtomicBool::new(false);
    static GAME_HWND: AtomicIsize = AtomicIsize::new(0);
    CLICKED.store(false, Ordering::SeqCst);
    GAME_HWND.store(0, Ordering::SeqCst);

    let (ready_tx, ready_rx) = mpsc::channel();
    let (done_tx, done_rx) = mpsc::channel();
    let thread = std::thread::spawn(move || {
        unsafe extern "system" fn dialog_proc(
            hwnd: HWND,
            message: u32,
            wparam: WPARAM,
            lparam: LPARAM,
        ) -> LRESULT {
            if message == WM_COMMAND && (wparam.0 & 0xffff) == 101 {
                CLICKED.store(true, Ordering::SeqCst);
                // SAFETY: creates the follow-up game window and hides the config dialog on this thread.
                unsafe {
                    let instance = HINSTANCE::default();
                    let game = CreateWindowExW(
                        WINDOW_EX_STYLE::default(),
                        w!("LivelyCommon.Test.UnityGame"),
                        w!("Unity Game"),
                        WS_OVERLAPPEDWINDOW,
                        -32000,
                        -32000,
                        160,
                        120,
                        None,
                        None,
                        Some(instance),
                        None,
                    )
                    .unwrap();
                    GAME_HWND.store(game.0 as isize, Ordering::SeqCst);
                    let _ = ShowWindow(hwnd, SW_HIDE);
                    let _ = ShowWindow(game, SW_SHOWNOACTIVATE);
                }
                return LRESULT(0);
            }
            if message == WM_APP + 1 {
                // SAFETY: exits this test thread's message loop.
                unsafe { PostQuitMessage(0) };
                return LRESULT(0);
            }
            // SAFETY: default handler for all other window messages.
            unsafe { DefWindowProcW(hwnd, message, wparam, lparam) }
        }
        unsafe extern "system" fn game_proc(
            hwnd: HWND,
            message: u32,
            wparam: WPARAM,
            lparam: LPARAM,
        ) -> LRESULT {
            // SAFETY: default handler for the game window.
            unsafe { DefWindowProcW(hwnd, message, wparam, lparam) }
        }
        // SAFETY: registers test-local classes and destroys all created windows before exit.
        unsafe {
            let instance = HINSTANCE::default();
            let dialog_class = WNDCLASSW {
                lpfnWndProc: Some(dialog_proc),
                hInstance: instance,
                lpszClassName: w!("LivelyCommon.Test.UnityDialog"),
                ..Default::default()
            };
            let game_class = WNDCLASSW {
                lpfnWndProc: Some(game_proc),
                hInstance: instance,
                lpszClassName: w!("LivelyCommon.Test.UnityGame"),
                ..Default::default()
            };
            let _ = RegisterClassW(&dialog_class);
            let _ = RegisterClassW(&game_class);
            let dialog = CreateWindowExW(
                WINDOW_EX_STYLE::default(),
                dialog_class.lpszClassName,
                w!("Unity Configuration"),
                WS_OVERLAPPEDWINDOW,
                -32000,
                -32000,
                200,
                120,
                None,
                None,
                Some(instance),
                None,
            )
            .unwrap();
            let _button = CreateWindowExW(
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
                Some(instance),
                None,
            )
            .unwrap();
            let _ = ShowWindow(dialog, SW_SHOWNOACTIVATE);
            ready_tx.send(dialog.0 as isize).unwrap();
            let mut msg = MSG::default();
            while GetMessageW(&mut msg, None, 0, 0).as_bool() {
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
                if done_rx.try_recv().is_ok() {
                    break;
                }
            }
            let game = GAME_HWND.load(Ordering::SeqCst);
            if game != 0 {
                let _ = DestroyWindow(HWND(game as *mut _));
            }
            let _ = DestroyWindow(dialog);
        }
    });

    let dialog = ready_rx.recv_timeout(Duration::from_secs(5)).unwrap();
    let found = poll_for_window(WallpaperType::unity, Duration::from_secs(5));
    let _ = done_tx.send(());
    // SAFETY: posts scalar quit message to the test thread's dialog window.
    unsafe {
        let _ = PostMessageW(
            Some(HWND(dialog as *mut _)),
            WM_APP + 1,
            WPARAM(0),
            LPARAM(0),
        );
    }
    thread.join().unwrap();

    assert!(
        CLICKED.load(Ordering::SeqCst),
        "Play! button was not clicked"
    );
    let expected_game = GAME_HWND.load(Ordering::SeqCst);
    assert_ne!(expected_game, 0);
    assert_eq!(found.map(|h| h.0 as isize), Some(expected_game));
    assert_ne!(found.map(|h| h.0 as isize), Some(dialog));
}

#[test]
// APP-04: a game that hangs in its `"Play!"` click handler must not block the poller (the
// lively-core player loop runs on one current_thread runtime), and the hung dialog is neither
// returned as the game window nor clicked a second time.
fn unity_play_click_does_not_block_a_hung_dialog() {
    use std::sync::atomic::AtomicU32;

    let _serial = WINDOW_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    static CLICKS: AtomicU32 = AtomicU32::new(0);
    static HANDLER_ENTERED: AtomicBool = AtomicBool::new(false);
    CLICKS.store(0, Ordering::SeqCst);
    HANDLER_ENTERED.store(false, Ordering::SeqCst);

    let (ready_tx, ready_rx) = mpsc::channel();
    let thread = std::thread::spawn(move || {
        unsafe extern "system" fn hung_proc(
            hwnd: HWND,
            message: u32,
            wparam: WPARAM,
            lparam: LPARAM,
        ) -> LRESULT {
            if message == WM_COMMAND && (wparam.0 & 0xffff) == 101 {
                CLICKS.fetch_add(1, Ordering::SeqCst);
                HANDLER_ENTERED.store(true, Ordering::SeqCst);
                // The game is stuck in its click handler and pumps no messages for a while.
                std::thread::sleep(Duration::from_secs(3));
                return LRESULT(0);
            }
            if message == WM_APP + 1 {
                // SAFETY: exits this test thread's message loop.
                unsafe { PostQuitMessage(0) };
                return LRESULT(0);
            }
            // SAFETY: default handler for all other window messages.
            unsafe { DefWindowProcW(hwnd, message, wparam, lparam) }
        }
        // SAFETY: registers a test-local class and destroys the window before the thread exits.
        unsafe {
            let instance = HINSTANCE::default();
            let class = WNDCLASSW {
                lpfnWndProc: Some(hung_proc),
                hInstance: instance,
                lpszClassName: w!("LivelyCommon.Test.HungUnityDialog"),
                ..Default::default()
            };
            let _ = RegisterClassW(&class);
            let dialog = CreateWindowExW(
                WINDOW_EX_STYLE::default(),
                class.lpszClassName,
                w!("Unity Configuration"),
                WS_OVERLAPPEDWINDOW,
                -32000,
                -32000,
                200,
                120,
                None,
                None,
                Some(instance),
                None,
            )
            .unwrap();
            let _button = CreateWindowExW(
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
                Some(instance),
                None,
            )
            .unwrap();
            let _ = ShowWindow(dialog, SW_SHOWNOACTIVATE);
            ready_tx.send(dialog.0 as isize).unwrap();
            let mut msg = MSG::default();
            while GetMessageW(&mut msg, None, 0, 0).as_bool() {
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
            let _ = DestroyWindow(dialog);
        }
    });

    let dialog = ready_rx.recv_timeout(Duration::from_secs(5)).unwrap();
    let mut dismissed = None;
    let started = Instant::now();
    let first =
        probe_process_or_game_window(std::process::id(), WallpaperType::unity, &mut dismissed)
            .unwrap();
    let elapsed = started.elapsed();
    assert!(
        elapsed < Duration::from_millis(500),
        "the probe blocked for {elapsed:?} on a hung click handler"
    );
    assert_eq!(first, None, "the dialog must not be the game window");
    assert_eq!(dismissed.map(|h| h.0 as isize), Some(dialog));

    // The handler runs on the dialog's thread; once it hangs, probe again several times.
    let deadline = Instant::now() + Duration::from_secs(2);
    while !HANDLER_ENTERED.load(Ordering::SeqCst) && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(5));
    }
    assert!(
        HANDLER_ENTERED.load(Ordering::SeqCst),
        "Play! was not clicked"
    );
    for _ in 0..5 {
        let started = Instant::now();
        let again =
            probe_process_or_game_window(std::process::id(), WallpaperType::unity, &mut dismissed)
                .unwrap();
        assert!(started.elapsed() < Duration::from_millis(500));
        assert_eq!(
            again, None,
            "the hung dialog was returned as the game window"
        );
    }

    // SAFETY: posts a scalar quit message to the test thread's dialog window.
    unsafe {
        let _ = PostMessageW(
            Some(HWND(dialog as *mut _)),
            WM_APP + 1,
            WPARAM(0),
            LPARAM(0),
        );
    }
    thread.join().unwrap();
    assert_eq!(CLICKS.load(Ordering::SeqCst), 1, "Play! was clicked twice");
}
