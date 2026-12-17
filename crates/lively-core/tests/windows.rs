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
