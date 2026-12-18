//! The core's own windows in a private profile: diagnostics and the wallpaper preview.
#![cfg(windows)]
mod support;

use lively_core::{diagnostic, viewer};
use lively_ipc::{CommandsClient, desktop::PreviewWallpaperRequest};
use std::time::{Duration, Instant};
use support::{
    Pinned,
    harness::{Core, Data, example},
};
use windows::Win32::{Foundation::*, UI::WindowsAndMessaging::*};

const VIDEO: i32 = 7;
const PLAYER: &str = "fake_media.exe";

async fn until(what: &str, mut condition: impl FnMut() -> bool) {
    let deadline = Instant::now() + Duration::from_secs(20);
    while !condition() {
        assert!(Instant::now() < deadline, "{what}");
        tokio::time::sleep(Duration::from_millis(30)).await;
    }
}

/// Send one message to a window of the core under test.
fn send(window: HWND, message: u32) {
    let mut answer = 0;
    // SAFETY: scalar messages to a window of the test's own core, with a time limit.
    let sent = unsafe {
        SendMessageTimeoutW(
            window,
            message,
            WPARAM(0),
            LPARAM(0),
            SMTO_ABORTIFHUNG,
            10_000,
            Some(&mut answer),
        )
    };
    assert_ne!(sent.0, 0);
}

#[test]
#[ignore = "starts the core; build lively-watchdog first"]
// RPC-04, DISP-21: one diagnostics window; its grid toggle covers every display and leaves.
fn diagnostics_window() {
    let data = Data::new(2, |_| {});
    lively_ipc::runtime().unwrap().block_on(async {
        let core = Core::start(&data, "Diagnostics", &[]).await;
        let mut client = CommandsClient::new(core.channel());
        assert!(core.windows(diagnostic::CLASS).is_empty());
        client.show_debugger(()).await.unwrap();
        client.show_debugger(()).await.unwrap();
        let windows = core.windows(diagnostic::CLASS);
        assert_eq!(windows.len(), 1);

        // SAFETY: the grid checkbox is the diagnostics window's child with this id.
        let toggle = unsafe { GetDlgItem(Some(windows[0]), 104) }.unwrap();
        send(toggle, BM_CLICK);
        until("overlays", || {
            core.windows(diagnostic::OVERLAY_CLASS).len() == 2
        })
        .await;
        send(toggle, BM_CLICK);
        until("overlays gone", || {
            core.windows(diagnostic::OVERLAY_CLASS).is_empty()
        })
        .await;

        send(toggle, BM_CLICK);
        send(windows[0], WM_CLOSE);
        until("closed", || {
            core.windows(diagnostic::CLASS).is_empty()
                && core.windows(diagnostic::OVERLAY_CLASS).is_empty()
        })
        .await;
        client.show_debugger(()).await.unwrap();
        assert_eq!(core.windows(diagnostic::CLASS).len(), 1);
        core.shut_down().await;
    });
}

#[test]
#[ignore = "starts processes; build the examples and lively-watchdog first"]
// RPC-14: preview opens a window with its own player, which ends with the window and never
// joins the wallpaper list.
fn wallpaper_preview_window() {
    let data = Data::new(1, |settings| {
        settings.video_player = lively_models::LivelyMediaPlayer::wmf;
    });
    let (folder, file) = data.wallpaper("previewed", VIDEO, "clip.mp4");
    std::fs::write(file, "stand-in").unwrap();
    let fake = example("fake_media");
    lively_ipc::runtime().unwrap().block_on(async {
        let mut core = Core::start(&data, "Viewer", &[("LIVELY_MEDIA_PLAYER", &fake)]).await;
        let request = PreviewWallpaperRequest {
            lively_info_path: folder.clone(),
        };
        core.desktop
            .preview_wallpaper(request.clone())
            .await
            .unwrap();
        let windows = core.windows(viewer::CLASS);
        assert_eq!(windows.len(), 1);
        let players = core.wait_players(PLAYER, 1).await;
        // The player's window ends up inside the preview window.
        // SAFETY: a query on a window of the core under test.
        until("the player is a child", || unsafe {
            GetWindow(windows[0], GW_CHILD).is_ok()
        })
        .await;
        assert!(core.running().await.is_empty());

        send(windows[0], WM_CLOSE);
        until("the window is destroyed", || {
            core.windows(viewer::CLASS).is_empty()
        })
        .await;
        for player in players {
            assert!(player.exited(15000), "the preview player survived");
            player.release();
        }

        // Still open when the core leaves: nothing may remain.
        core.desktop.preview_wallpaper(request).await.unwrap();
        core.wait_players(PLAYER, 1)
            .await
            .into_iter()
            .for_each(Pinned::release);
        core.shut_down().await;
    });
}

#[test]
#[ignore = "starts processes; build the examples and lively-watchdog first"]
// UI-63, UI-64: preview cannot be closed while loading; resizing updates the child bounds
// and formats the window title as "WxH - title".
fn wallpaper_preview_locks_close_while_loading_and_formats_title_on_resize() {
    let data = Data::new(1, |settings| {
        settings.video_player = lively_models::LivelyMediaPlayer::wmf;
    });
    let (folder, file) = data.wallpaper("slow-preview", VIDEO, "held-load.mp4");
    std::fs::write(
        std::path::Path::new(&folder).join("LivelyInfo.json"),
        serde_json::json!({"Title": "Slow Preview", "Type": VIDEO, "FileName": "held-load.mp4"})
            .to_string(),
    )
    .unwrap();
    std::fs::write(&file, "stand-in").unwrap();
    let release = format!("{}.release", file.display());
    let fake = example("fake_media");

    let window_text = |hwnd: HWND| -> String {
        let mut buf = [0u16; 256];
        // SAFETY: read-only window title query on the test core's own preview window.
        let len = unsafe { GetWindowTextW(hwnd, &mut buf) } as usize;
        String::from_utf16_lossy(&buf[..len])
    };

    lively_ipc::runtime().unwrap().block_on(async {
        let mut core = Core::start(&data, "ViewerResize", &[("LIVELY_MEDIA_PLAYER", &fake)]).await;
        core.desktop
            .preview_wallpaper(PreviewWallpaperRequest {
                lively_info_path: folder.clone(),
            })
            .await
            .unwrap();
        let windows = core.windows(viewer::CLASS);
        assert_eq!(windows.len(), 1);
        let hwnd = windows[0];
        let players = core.wait_players(PLAYER, 1).await;

        // Child attaches on Type:0, while Type:2 (loaded) is still held by `held-load`.
        // SAFETY: read-only query on the test core's preview window.
        until("the player is a child", || unsafe {
            GetWindow(hwnd, GW_CHILD).is_ok()
        })
        .await;

        // UI-63: WM_CLOSE while still loading must be ignored.
        send(hwnd, WM_CLOSE);
        tokio::time::sleep(Duration::from_millis(250)).await;
        // SAFETY: read-only visibility query on the test core's own preview window.
        let visible = unsafe { IsWindowVisible(hwnd) }.as_bool();
        assert!(visible, "preview window closed while still loading");
        assert!(!players[0].exited(0), "player exited while still loading");

        // Release load completion.
        std::fs::write(&release, "go").unwrap();
        tokio::time::sleep(Duration::from_millis(250)).await;

        // UI-64: resizing resizes the child player and updates the title to "WxH - title".
        // SAFETY: resizes only the test core's own preview window.
        unsafe {
            SetWindowPos(
                hwnd,
                None,
                0,
                0,
                640,
                480,
                SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE,
            )
            .unwrap();
        }
        let mut client = RECT::default();
        // SAFETY: read-only client rect query on the test core's preview window.
        unsafe { GetClientRect(hwnd, &mut client) }.unwrap();
        let expected_title = format!("{}x{} - Slow Preview", client.right, client.bottom);
        until("preview title reflects resized dimensions", || {
            window_text(hwnd) == expected_title
        })
        .await;

        // SAFETY: read-only child lookup on the test core's preview window.
        let child = unsafe { GetWindow(hwnd, GW_CHILD) }.unwrap();
        let mut child_rect = RECT::default();
        // SAFETY: read-only rect query on the test core's embedded player window.
        unsafe { GetClientRect(child, &mut child_rect) }.unwrap();
        assert_eq!(
            (child_rect.right, child_rect.bottom),
            (client.right, client.bottom)
        );

        // Now that loading completed, WM_CLOSE destroys the preview and exits its player.
        send(hwnd, WM_CLOSE);
        until("the window is destroyed", || {
            core.windows(viewer::CLASS).is_empty()
        })
        .await;
        for player in players {
            assert!(player.exited(15_000), "the preview player survived");
            player.release();
        }
        core.shut_down().await;
    });
}
