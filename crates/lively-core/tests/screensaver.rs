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
// SCR-09: with no wallpaper set, or an empty saved layout, only black windows show.
fn no_layout_leaves_black_windows() {
    for different in [false, true] {
        let data = Data::new(2, |settings| {
            if different {
                settings.screensaver_type = lively_models::ScreensaverType::different;
            }
        });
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
            assert_eq!(core.windows(COVER).len(), 2);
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
// SCR, CLI: --preview attaches to the screensaver dialog on a single display only.
fn preview_in_the_screensaver_dialog() {
    let (data, _) = data(1);
    let dialog = Dialog::open();
    let handle = (dialog.window as i32).to_string();
    lively_ipc::runtime().unwrap().block_on(async {
        let mut core = Core::start(&data, "SaverPreview", &[]).await;
        core.command(&["screensaver", "--preview", &handle])
            .await
            .unwrap();
        assert!(dialog.has_preview());
        data.set_displays(2);
        core.displays_changed();
        core.command(&["screensaver", "--preview", &handle])
            .await
            .unwrap();
        core.shut_down().await;
    });
    assert!(!dialog.has_preview());
}
