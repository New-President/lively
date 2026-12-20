//! The screensaver in a private profile: ordinary windows, no lock, no cursor moves.
#![cfg(windows)]
mod support;

use lively_ipc::{
    CommandsClient,
    commands::{ScreensaverRequest, ScreensaverState},
};
use lively_models::WallpaperArrangement;
use std::{
    sync::mpsc,
    time::{Duration, Instant},
};
use support::{
    Pinned,
    harness::{Core, Data, example},
};
use windows::{
    Win32::{Foundation::*, System::LibraryLoader::GetModuleHandleW, UI::WindowsAndMessaging::*},
    core::w,
};

const VIDEO: i32 = 7;
const PLAYER: &str = "fake_media.exe";
const COVER: &str = "LivelyRust.Screensaver.Cover";

fn data(displays: i32) -> (Data, String) {
    let data = Data::new(displays, |settings| {
        settings.video_player = lively_models::LivelyMediaPlayer::wmf;
        settings.wallpaper_arrangement = WallpaperArrangement::per;
    });
    let (folder, file) = data.wallpaper("saver", VIDEO, "saver.mp4");
    std::fs::write(file, "stand-in").unwrap();
    (data, folder)
}

async fn until(what: &str, mut condition: impl FnMut() -> bool) {
    let deadline = Instant::now() + Duration::from_secs(20);
    while !condition() {
        assert!(Instant::now() < deadline, "{what}");
        tokio::time::sleep(Duration::from_millis(30)).await;
    }
}

/// Placement and window styles of a window.
fn frame(window: HWND) -> (RECT, u32, u32) {
    let mut rect = RECT::default();
    // SAFETY: plain queries of a window that belongs to the core under test.
    unsafe {
        GetWindowRect(window, &mut rect).unwrap();
        (
            rect,
            GetWindowLongPtrW(window, GWL_STYLE) as u32,
            GetWindowLongPtrW(window, GWL_EXSTYLE) as u32,
        )
    }
}

async fn players(core: &Core, count: usize) {
    core.wait_players(PLAYER, count)
        .await
        .into_iter()
        .for_each(Pinned::release);
}

#[test]
#[ignore = "starts processes; build the examples and lively-watchdog first"]
// SCR: show covers every display and starts its own players; stop removes only those.
fn show_and_stop() {
    let (data, folder) = data(2);
    let fake = example("fake_media");
    lively_ipc::runtime().unwrap().block_on(async {
        let mut core = Core::start(&data, "Saver", &[("LIVELY_MEDIA_PLAYER", &fake)]).await;
        core.set(&folder, 1).await.unwrap();
        core.wait_running(1).await;
        core.command(&["screensaver", "--show", "true"])
            .await
            .unwrap();
        // One black window per display, and a second player for the saved layout.
        assert_eq!(core.windows(COVER).len(), 2);
        // SCR-14: borderless, never in the task switcher, exactly over each display.
        let mut covers: Vec<_> = core.windows(COVER).into_iter().map(frame).collect();
        covers.sort_by_key(|c| c.0.left);
        for (index, (rect, style, extended)) in covers.iter().enumerate() {
            let left = index as i32 * 320;
            assert_eq!(
                (rect.left, rect.top, rect.right, rect.bottom),
                (left, 0, left + 320, 240)
            );
            assert_eq!(style & (WS_CAPTION.0 | WS_THICKFRAME.0), 0);
            assert_ne!(style & WS_POPUP.0, 0);
            assert_ne!(extended & WS_EX_TOOLWINDOW.0, 0);
            assert_ne!(extended & WS_EX_NOACTIVATE.0, 0);
            // A private profile keeps them below the topmost band; a real one adds it.
            assert_eq!(extended & WS_EX_TOPMOST.0, 0);
        }
        players(&core, 2).await;
        // The wallpaper list does not show the screensaver's players.
        assert_eq!(core.running().await, ["virtual-1"]);
        core.command(&["screensaver", "--show", "true"])
            .await
            .unwrap();
        players(&core, 2).await;

        core.command(&["screensaver", "--show", "false"])
            .await
            .unwrap();
        assert!(core.windows(COVER).is_empty());
        players(&core, 1).await;
        core.wait_running(1).await;

        // SCR-23: a stop request is ignored while fading; the fade ends in the screensaver.
        let started = Instant::now();
        core.command(&["screensaver", "--show", "true", "--fadeIn", "true"])
            .await
            .unwrap();
        core.command(&["screensaver", "--show", "false"])
            .await
            .unwrap();
        assert_eq!(core.windows(COVER).len(), 1);
        players(&core, 2).await;
        assert!(started.elapsed() >= Duration::from_secs(10));
        until("covers after the fade", || core.windows(COVER).len() == 2).await;
        core.command(&["screensaver", "--show", "false"])
            .await
            .unwrap();
        players(&core, 1).await;

        // A display change calls a fade off before anything starts.
        core.command(&["screensaver", "--show", "true", "--fadeIn", "true"])
            .await
            .unwrap();
        assert_eq!(core.windows(COVER).len(), 1);
        data.set_displays(1);
        core.displays_changed();
        until("the fade is called off", || core.windows(COVER).is_empty()).await;
        core.shut_down().await;
    });
}

async fn screensaver(core: &Core, state: ScreensaverState, preview: i32, fade_in: bool) {
    CommandsClient::new(core.channel())
        .screensaver(ScreensaverRequest {
            state: state.into(),
            preview_hwnd: preview,
            fade_in,
        })
        .await
        .unwrap();
}

#[test]
#[ignore = "starts processes; build the examples and lively-watchdog first"]
// RPC-05: the screensaver call starts, stops, previews and opens the UI to configure.
fn screensaver_call() {
    let (data, folder) = data(1);
    let fake = example("fake_media");
    let ui = example("preview_ui");
    let record = data.temp.path().join("ui.txt");
    let dialog = Dialog::open();
    let handle = dialog.window as i32;
    lively_ipc::runtime().unwrap().block_on(async {
        let mut core = Core::start(
            &data,
            "SaverCall",
            &[
                ("LIVELY_MEDIA_PLAYER", &fake),
                ("LIVELY_UI", &ui),
                ("LIVELY_PREVIEW_RECORD", &record),
            ],
        )
        .await;
        core.set(&folder, 1).await.unwrap();
        core.wait_running(1).await;
        screensaver(&core, ScreensaverState::Start, 0, false).await;
        let covers = core.windows(COVER);
        assert_eq!(covers.len(), 1);
        assert_eq!(frame(covers[0]).2 & WS_EX_LAYERED.0, 0);
        players(&core, 2).await;
        screensaver(&core, ScreensaverState::Stop, 0, false).await;
        assert!(core.windows(COVER).is_empty());
        players(&core, 1).await;

        screensaver(&core, ScreensaverState::Preview, handle, false).await;
        assert!(dialog.has_preview());

        assert!(!record.exists());
        screensaver(&core, ScreensaverState::Configure, 0, false).await;
        until("the UI was started", || record.exists()).await;

        screensaver(&core, ScreensaverState::Start, 0, true).await;
        let covers = core.windows(COVER);
        assert_eq!(covers.len(), 1);
        assert_ne!(frame(covers[0]).2 & WS_EX_LAYERED.0, 0);
        core.shut_down().await;
    });
}

#[test]
#[ignore = "starts processes; build the examples and lively-watchdog first"]
// SCR, CLI: --showExclusive on first launch starts no wallpapers, ignores commands and
// leaves with the screensaver.
fn exclusive_mode() {
    let (data, folder) = data(2);
    let fake = example("fake_media");
    let environment: [(&str, &std::path::Path); 1] = [("LIVELY_MEDIA_PLAYER", &fake)];
    lively_ipc::runtime().unwrap().block_on(async {
        let mut core = Core::start(&data, "SaverSetup", &environment).await;
        core.set(&folder, 1).await.unwrap();
        core.shut_down().await;
        let layout = data.temp.path().join("WallpaperLayout.json");
        let saved = std::fs::read_to_string(&layout).unwrap();

        let mut core = Core::start_with(
            &data,
            "SaverOnly",
            &environment,
            &["screensaver", "--showExclusive", "true"],
        )
        .await;
        until("covers", || core.windows(COVER).len() == 2).await;
        players(&core, 1).await;
        assert!(core.running().await.is_empty());
        core.command(&["screensaver", "--show", "false"])
            .await
            .unwrap();
        assert_eq!(core.windows(COVER).len(), 2);
        // A display change ends the screensaver, and with it the core.
        data.set_displays(1);
        core.displays_changed();
        core.wait_exit().await;
        assert_eq!(std::fs::read_to_string(&layout).unwrap(), saved);
    });
}

#[test]
#[ignore = "starts processes; build the examples and lively-watchdog first"]
// SCR-10, SCR-11: per display, a wallpaper that cannot start leaves its display black and
// an entry for a display that is not there is skipped.
fn per_display_entries_with_a_broken_and_a_missing_one() {
    let data = Data::new(3, |settings| {
        settings.video_player = lively_models::LivelyMediaPlayer::wmf;
        settings.screensaver_type = lively_models::ScreensaverType::different;
        settings.screensaver_arragement = WallpaperArrangement::per;
    });
    let (good, file) = data.wallpaper("good", VIDEO, "good.mp4");
    std::fs::write(file, "stand-in").unwrap();
    let broken = data.temp.path().join("Library/wallpapers/broken");
    std::fs::create_dir_all(&broken).unwrap();
    std::fs::write(broken.join("LivelyInfo.json"), "{").unwrap();
    let entry = |display: &str, folder: &str| serde_json::json!({"LivelyScreen":{"DeviceId":display},"LivelyInfoPath":folder});
    std::fs::write(
        data.temp.path().join("ScreenSaverLayout.json"),
        serde_json::json!([{"Layout":0,"Wallpapers":[
            entry("virtual-1", &good),
            entry("virtual-2", &broken.to_string_lossy()),
            entry("virtual-9", &good),
        ]}])
        .to_string(),
    )
    .unwrap();
    let fake = example("fake_media");
    lively_ipc::runtime().unwrap().block_on(async {
        let mut core = Core::start(&data, "SaverBroken", &[("LIVELY_MEDIA_PLAYER", &fake)]).await;
        core.command(&["screensaver", "--show", "true"])
            .await
            .unwrap();
        // Black windows on all three displays, one player for the one wallpaper that works.
        assert_eq!(core.windows(COVER).len(), 3);
        players(&core, 1).await;
        tokio::time::sleep(Duration::from_millis(800)).await;
        players(&core, 1).await;
        assert_eq!(core.windows(COVER).len(), 3);
        core.command(&["screensaver", "--show", "false"])
            .await
            .unwrap();
        assert!(core.windows(COVER).is_empty());
        core.shut_down().await;
    });
}

#[test]
#[ignore = "starts processes; build the examples and lively-watchdog first"]
// SCR-09: no wallpaper or an empty layout leaves one cover across the virtual desktop.
fn no_layout_leaves_black_windows() {
    for different in [false, true] {
        let data = Data::new(2, |settings| {
            if different {
                settings.screensaver_type = lively_models::ScreensaverType::different;
            }
        });
        let screens = [(-320, -80, false), (0, 0, true)]
            .into_iter()
            .enumerate()
            .map(|(i, (x, y, primary))| lively_models::DisplayMonitor {
                index: i as i32 + 1,
                device_id: Some(format!("virtual-{}", i + 1)),
                bounds: lively_models::Rectangle::new(x, y, 320, 240),
                is_primary: primary,
                ..Default::default()
            })
            .collect::<Vec<_>>();
        lively_common::JsonStorage::store(data.temp.path().join("displays.json"), &screens)
            .unwrap();
        if different {
            std::fs::write(
                data.temp.path().join("ScreenSaverLayout.json"),
                r#"[{"Layout":0,"Wallpapers":[]}]"#,
            )
            .unwrap();
        }
        let fake = example("fake_media");
        lively_ipc::runtime().unwrap().block_on(async {
            let mut core =
                Core::start(&data, "SaverEmpty", &[("LIVELY_MEDIA_PLAYER", &fake)]).await;
            core.command(&["screensaver", "--show", "true"])
                .await
                .unwrap();
            let covers = core.windows(COVER);
            assert_eq!(covers.len(), 1);
            let (bounds, _, _) = frame(covers[0]);
            assert_eq!(
                (bounds.left, bounds.top, bounds.right, bounds.bottom),
                (-320, -80, 320, 240)
            );
            tokio::time::sleep(Duration::from_millis(500)).await;
            players(&core, 0).await;
            core.command(&["screensaver", "--show", "false"])
                .await
                .unwrap();
            assert!(core.windows(COVER).is_empty());
            core.shut_down().await;
        });
    }
}

/// A stand-in for the preview area of the Windows screensaver dialog, with its own thread.
struct Dialog {
    window: isize,
    thread: Option<std::thread::JoinHandle<()>>,
}

impl Dialog {
    fn open() -> Self {
        unsafe extern "system" fn procedure(
            window: HWND,
            message: u32,
            wparam: WPARAM,
            lparam: LPARAM,
        ) -> LRESULT {
            // SAFETY: parameters are passed on unchanged.
            unsafe {
                if message == WM_DESTROY {
                    PostQuitMessage(0);
                }
                DefWindowProcW(window, message, wparam, lparam)
            }
        }
        let (sender, receiver) = mpsc::channel();
        let thread = std::thread::spawn(move || {
            // SAFETY: a class and window owned by this thread, which pumps until destruction.
            unsafe {
                let module = GetModuleHandleW(None).unwrap();
                RegisterClassW(&WNDCLASSW {
                    lpfnWndProc: Some(procedure),
                    hInstance: module.into(),
                    lpszClassName: w!("SSDemoParent"),
                    ..Default::default()
                });
                let window = CreateWindowExW(
                    WINDOW_EX_STYLE::default(),
                    w!("SSDemoParent"),
                    w!("Lively Rust test fixture"),
                    WS_OVERLAPPEDWINDOW,
                    0,
                    0,
                    200,
                    150,
                    None,
                    None,
                    Some(module.into()),
                    None,
                )
                .unwrap();
                sender.send(window.0 as isize).unwrap();
                let mut message = MSG::default();
                while GetMessageW(&mut message, None, 0, 0).as_bool() {
                    DispatchMessageW(&message);
                }
            }
        });
        Self {
            window: receiver.recv().unwrap(),
            thread: Some(thread),
        }
    }

    fn has_preview(&self) -> bool {
        // SAFETY: the window lives as long as this guard.
        unsafe {
            FindWindowExW(
                Some(HWND(self.window as *mut _)),
                None,
                w!("LivelyRust.Screensaver.Preview"),
                None,
            )
            .is_ok()
        }
    }
}

impl Drop for Dialog {
    fn drop(&mut self) {
        // SAFETY: asks the owning thread to destroy its window.
        unsafe {
            let _ = PostMessageW(
                Some(HWND(self.window as *mut _)),
                WM_CLOSE,
                WPARAM(0),
                LPARAM(0),
            );
        }
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

#[test]
#[ignore = "starts the core; build lively-watchdog first"]
// SCR, CLI-40: --preview attaches as a child of the host HWND on a single display and closes
// when the host HWND is destroyed.
fn preview_in_the_screensaver_dialog() {
    let (data, _) = data(1);
    let dialog = Dialog::open();
    let host = HWND(dialog.window as *mut _);
    let handle = (dialog.window as i32).to_string();
    lively_ipc::runtime().unwrap().block_on(async {
        let mut core = Core::start(&data, "SaverPreview", &[]).await;
        core.command(&["screensaver", "--preview", &handle])
            .await
            .unwrap();
        assert!(dialog.has_preview());
        // Verify child attachment and size match the host client area.
        // SAFETY: host and child belong to this test and its isolated core.
        let preview =
            unsafe { FindWindowExW(Some(host), None, w!("LivelyRust.Screensaver.Preview"), None) }
                .unwrap();
        let (mut host_rect, mut preview_rect) = (RECT::default(), RECT::default());
        // SAFETY: host and preview are live HWNDs belonging to this test and its isolated core.
        unsafe {
            assert_eq!(GetParent(preview).unwrap(), host);
            GetClientRect(host, &mut host_rect).unwrap();
            GetClientRect(preview, &mut preview_rect).unwrap();
        }
        assert_eq!(
            (preview_rect.right, preview_rect.bottom),
            (host_rect.right, host_rect.bottom)
        );

        // Destroying the host window closes the attached preview while the core stays alive.
        drop(dialog);
        until("preview closes when host destroys", || {
            // SAFETY: read-only handle validity check.
            !unsafe { IsWindow(Some(preview)) }.as_bool()
                && core.windows("LivelyRust.Screensaver.Preview").is_empty()
        })
        .await;

        // Multi-display skips preview attachment as upstream does.
        let dialog2 = Dialog::open();
        let handle2 = (dialog2.window as i32).to_string();
        data.set_displays(2);
        core.displays_changed();
        core.command(&["screensaver", "--preview", &handle2])
            .await
            .unwrap();
        assert!(!dialog2.has_preview());
        core.shut_down().await;
    });
}

#[test]
#[ignore = "starts processes; build the examples and lively-watchdog first"]
// SCR-14: screensaver cover and player windows are borderless, hidden from the taskbar, and cover
// each display's exact rectangle — including offset/negative-origin and differently sized monitors.
fn screensaver_windows_cover_each_display_rectangle_exactly() {
    use lively_models::{DisplayMonitor, Rectangle};

    let data = Data::new(2, |settings| {
        settings.video_player = lively_models::LivelyMediaPlayer::wmf;
        settings.wallpaper_arrangement = WallpaperArrangement::per;
    });
    let displays = vec![
        DisplayMonitor {
            device_id: Some("virtual-1".into()),
            index: 1,
            is_primary: true,
            bounds: Rectangle::new(0, 0, 400, 300),
            ..Default::default()
        },
        DisplayMonitor {
            device_id: Some("virtual-2".into()),
            index: 2,
            is_primary: false,
            bounds: Rectangle::new(-320, 40, 320, 240),
            ..Default::default()
        },
    ];
    lively_common::JsonStorage::store(data.temp.path().join("displays.json"), &displays).unwrap();
    let (folder, file) = data.wallpaper("saver", VIDEO, "saver.mp4");
    std::fs::write(file, "stand-in").unwrap();
    let fake = example("fake_media");

    let player_window =
        |pid: u32| -> Option<HWND> { lively_common::platform::process_window(pid).ok().flatten() };

    lively_ipc::runtime().unwrap().block_on(async {
        let mut core = Core::start(&data, "SaverRects", &[("LIVELY_MEDIA_PLAYER", &fake)]).await;
        // Set on both displays so the screensaver spawns a player window on each display.
        core.set(&folder, 1).await.unwrap();
        core.set(&folder, 2).await.unwrap();
        core.wait_running(2).await;
        let desktop_pids: std::collections::BTreeSet<u32> = core
            .wait_players(PLAYER, 2)
            .await
            .into_iter()
            .map(|p| {
                let id = p.pid();
                p.release();
                id
            })
            .collect();

        core.command(&["screensaver", "--show", "true"])
            .await
            .unwrap();
        // Cover windows: one per display, covering each display rectangle exactly.
        assert_eq!(core.windows(COVER).len(), 2);
        let mut covers: Vec<_> = core.windows(COVER).into_iter().map(frame).collect();
        covers.sort_by_key(|c| c.0.left);
        let expected = [(-320, 40, 0, 280), (0, 0, 400, 300)];
        for ((rect, style, extended), want) in covers.iter().zip(expected) {
            assert_eq!((rect.left, rect.top, rect.right, rect.bottom), want);
            assert_eq!(style & (WS_CAPTION.0 | WS_THICKFRAME.0), 0);
            assert_ne!(style & WS_POPUP.0, 0);
            assert_ne!(extended & WS_EX_TOOLWINDOW.0, 0);
            assert_ne!(extended & WS_EX_NOACTIVATE.0, 0);
        }

        // Screensaver player windows (placed by TopLayer::attach): both cover their exact displays.
        let saver_pids: Vec<u32> = core
            .wait_players(PLAYER, 4)
            .await
            .into_iter()
            .filter_map(|p| {
                let id = p.pid();
                p.release();
                (!desktop_pids.contains(&id)).then_some(id)
            })
            .collect();
        assert_eq!(saver_pids.len(), 2);
        until("screensaver players placed on their displays", || {
            let mut rects: Vec<_> = saver_pids
                .iter()
                .filter_map(|&pid| player_window(pid))
                .map(|hwnd| {
                    let (r, _, _) = frame(hwnd);
                    (r.left, r.top, r.right, r.bottom)
                })
                .collect();
            rects.sort_unstable();
            rects == expected
        })
        .await;
        for &pid in &saver_pids {
            let hwnd = player_window(pid).expect("screensaver player window");
            let (_, style, extended) = frame(hwnd);
            assert_eq!(style & (WS_CAPTION.0 | WS_THICKFRAME.0), 0);
            assert_ne!(extended & WS_EX_TOOLWINDOW.0, 0);
        }

        core.command(&["screensaver", "--show", "false"])
            .await
            .unwrap();
        assert!(core.windows(COVER).is_empty());

        // Fade-in cover covers the full virtual bounding box of both offset displays.
        core.command(&["screensaver", "--show", "true", "--fadeIn", "true"])
            .await
            .unwrap();
        let fade = core.windows(COVER);
        assert_eq!(fade.len(), 1);
        let (rect, style, extended) = frame(fade[0]);
        assert_eq!(
            (rect.left, rect.top, rect.right, rect.bottom),
            (-320, 0, 400, 300)
        );
        assert_eq!(style & (WS_CAPTION.0 | WS_THICKFRAME.0), 0);
        assert_ne!(extended & WS_EX_LAYERED.0, 0);
        core.shut_down().await;
    });
}
