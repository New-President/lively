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

#[test]
#[ignore = "starts processes; build the examples and lively-watchdog first"]
// RPC-14: PreviewWallpaper spawns centred on the work area when the UI is hidden, and centred
// on the UI window when the UI is visible.
fn wallpaper_preview_centers_on_ui_or_work_area() {
    use lively_models::{DisplayMonitor, Rectangle};

    let data = Data::new(1, |settings| {
        settings.video_player = lively_models::LivelyMediaPlayer::wmf;
    });
    let work = Rectangle::new(0, 0, 1920, 1040);
    let displays = vec![DisplayMonitor {
        device_id: Some("virtual-1".into()),
        index: 1,
        is_primary: true,
        bounds: Rectangle::new(0, 0, 1920, 1080),
        working_area: work,
        ..Default::default()
    }];
    lively_common::JsonStorage::store(data.temp.path().join("displays.json"), &displays).unwrap();

    let (folder, file) = data.wallpaper("centered-preview", VIDEO, "clip.mp4");
    std::fs::write(file, "stand-in").unwrap();
    let fake = example("fake_media");
    let ui = example("preview_ui");
    let record = data.temp.path().join("ui-record.txt");

    let window_rect = |hwnd: HWND| -> Rectangle {
        let mut rect = RECT::default();
        // SAFETY: read-only rect query on test-owned window.
        unsafe { GetWindowRect(hwnd, &mut rect) }.unwrap();
        Rectangle::new(
            rect.left,
            rect.top,
            rect.right - rect.left,
            rect.bottom - rect.top,
        )
    };

    lively_ipc::runtime().unwrap().block_on(async {
        let mut core = Core::start_configured(&data, "ViewerCenter", &[], |cmd| {
            cmd.env("LIVELY_MEDIA_PLAYER", &fake)
                .env("LIVELY_UI", &ui)
                .env("LIVELY_UI_WINDOW", "1")
                .env("LIVELY_PREVIEW_RECORD", &record);
        })
        .await;

        let request = PreviewWallpaperRequest {
            lively_info_path: folder.clone(),
        };

        // 1. UI hidden: preview spawns centred on the display's working area.
        core.desktop
            .preview_wallpaper(request.clone())
            .await
            .unwrap();
        let hidden_windows = core.windows(viewer::CLASS);
        assert_eq!(hidden_windows.len(), 1);
        let hidden_players = core.wait_players(PLAYER, 1).await;
        // Wait for the player to finish attaching so UI-63 unlocks WM_CLOSE.
        // SAFETY: a query on a window of the core under test.
        until("first preview player is a child", || unsafe {
            GetWindow(hidden_windows[0], GW_CHILD).is_ok()
        })
        .await;
        assert!(core.running().await.is_empty());
        let hidden_rect = window_rect(hidden_windows[0]);
        let expected_work = Rectangle::new(319, 139, 1281, 762);
        assert_eq!(hidden_rect, expected_work);

        send(hidden_windows[0], WM_CLOSE);
        until("first preview closed", || {
            core.windows(viewer::CLASS).is_empty()
        })
        .await;
        for player in hidden_players {
            assert!(player.exited(15_000));
            player.release();
        }

        // 2. UI visible: launch test UI window, then preview spawns centred on UI HWND.
        let mut commands = CommandsClient::new(core.channel());
        commands.show_ui(()).await.unwrap();
        let ui_hwnd = {
            let deadline = Instant::now() + Duration::from_secs(15);
            loop {
                // SAFETY: class name is a static null-terminated UTF-16 literal.
                let h = unsafe { FindWindowW(windows::core::w!("LivelyRust.Test.Ui"), None) };
                if let Ok(hwnd) = h {
                    break hwnd;
                }
                assert!(Instant::now() < deadline, "test UI window did not open");
                tokio::time::sleep(Duration::from_millis(30)).await;
            }
        };
        // SAFETY: move only the test-owned UI window, without activating it or changing Z order.
        unsafe {
            SetWindowPos(
                ui_hwnd,
                None,
                550,
                295,
                500,
                380,
                SWP_NOACTIVATE | SWP_NOZORDER,
            )
            .unwrap();
        }
        assert_eq!(window_rect(ui_hwnd), Rectangle::new(550, 295, 500, 380));

        core.desktop.preview_wallpaper(request).await.unwrap();
        let visible_windows = core.windows(viewer::CLASS);
        assert_eq!(visible_windows.len(), 1);
        let visible_players = core.wait_players(PLAYER, 1).await;
        // Wait for the player to finish attaching so UI-63 unlocks WM_CLOSE.
        // SAFETY: a query on a window of the core under test.
        until("second preview player is a child", || unsafe {
            GetWindow(visible_windows[0], GW_CHILD).is_ok()
        })
        .await;
        assert!(core.running().await.is_empty());
        let visible_rect = window_rect(visible_windows[0]);
        assert_eq!(visible_rect, Rectangle::new(160, 104, 1281, 762));

        send(visible_windows[0], WM_CLOSE);
        until("second preview closed", || {
            core.windows(viewer::CLASS).is_empty()
        })
        .await;
        for player in visible_players {
            assert!(player.exited(15_000));
            player.release();
        }
        core.shut_down().await;
    });
}

#[test]
#[ignore = "starts the core; build lively-watchdog first"]
// UI-60: Debug log viewer shows last 1000 lines live and only one instance can be open.
fn debug_log_viewer_single_instance_cap_and_live_append() {
    use std::io::Write;
    let data = Data::new(1, |_| {});
    let log_dir = data.temp.path().join("logs");
    std::fs::create_dir_all(&log_dir).unwrap();
    let log_file = log_dir.join("zzzz_ui60_test.txt");
    {
        let mut f = std::fs::File::create(&log_file).unwrap();
        for i in 1..=1200 {
            writeln!(f, "line-{i:04}").unwrap();
        }
    }

    let read_edit_text = |edit: HWND| -> String {
        // SAFETY: WM_GETTEXTLENGTH / WM_GETTEXT marshal across process boundaries for child EDIT controls.
        unsafe {
            let len = SendMessageW(edit, WM_GETTEXTLENGTH, None, None).0 as usize;
            let mut buf = vec![0u16; len + 1];
            let got = SendMessageW(
                edit,
                WM_GETTEXT,
                Some(WPARAM(buf.len())),
                Some(LPARAM(buf.as_mut_ptr() as isize)),
            )
            .0 as usize;
            String::from_utf16_lossy(&buf[..got])
        }
    };

    lively_ipc::runtime().unwrap().block_on(async {
        let core = Core::start(&data, "DebugLogViewer", &[]).await;
        let mut client = CommandsClient::new(core.channel());
        client.show_debugger(()).await.unwrap();
        let diag = core.windows(diagnostic::CLASS);
        assert_eq!(diag.len(), 1);

        // Click Developer Log button (id 102) twice; assert single instance.
        // SAFETY: button 102 is the diagnostics window's child.
        let log_btn = unsafe { GetDlgItem(Some(diag[0]), 102) }.unwrap();
        send(log_btn, BM_CLICK);
        until("log viewer opened", || {
            core.windows(diagnostic::LOG_CLASS).len() == 1
        })
        .await;
        send(log_btn, BM_CLICK);
        tokio::time::sleep(Duration::from_millis(150)).await;
        let viewers = core.windows(diagnostic::LOG_CLASS);
        assert_eq!(viewers.len(), 1, "debug log viewer must be single-instance");

        // SAFETY: child EDIT control of the test core's debug log viewer.
        let edit = unsafe { GetDlgItem(Some(viewers[0]), diagnostic::LOG_EDIT_ID) }.unwrap();
        until("initial 1000-line tail loaded", || {
            let text = read_edit_text(edit);
            text.contains("line-1200") && text.contains("line-0201")
        })
        .await;
        let initial = read_edit_text(edit);
        assert!(
            !initial.contains("line-0200"),
            "older lines beyond 1000 must be truncated"
        );
        assert_eq!(initial.lines().count(), diagnostic::LOG_MAX_LINES);

        // Append a new line and verify live tail updates while keeping the 1000-line cap.
        {
            let mut f = std::fs::OpenOptions::new()
                .append(true)
                .open(&log_file)
                .unwrap();
            writeln!(f, "LIVE_APPEND_LINE_1201").unwrap();
        }
        until("live append reflected", || {
            read_edit_text(edit).contains("LIVE_APPEND_LINE_1201")
        })
        .await;
        let updated = read_edit_text(edit);
        assert!(!updated.contains("line-0201"));
        assert_eq!(updated.lines().count(), diagnostic::LOG_MAX_LINES);

        // Replace log with a DIFFERENT file of the EXACT SAME byte length (same-size rotation).
        let old_len = std::fs::metadata(&log_file).unwrap().len() as usize;
        let mut rotated = String::new();
        for i in 1..=1000 {
            if i == 1000 {
                rotated.push_str("SAME_SIZE_ROTATED_LINE\n");
            } else {
                rotated.push_str(&format!("rot-{i:04}\n"));
            }
        }
        assert!(rotated.len() < old_len);
        let pad = old_len - rotated.len();
        let mut padded = "P".repeat(pad.saturating_sub(1));
        if pad > 0 {
            padded.push('\n');
        }
        rotated.insert_str(0, &padded);
        assert_eq!(
            rotated.len(),
            old_len,
            "rotated file must have exact same size"
        );
        let temp_rot = log_dir.join("zzzz_ui60_test.tmp");
        std::fs::write(&temp_rot, &rotated).unwrap();
        std::fs::rename(&temp_rot, &log_file).unwrap();
        until("same-size rotation reflected", || {
            read_edit_text(edit).contains("SAME_SIZE_ROTATED_LINE")
        })
        .await;
        let after_rotate = read_edit_text(edit);
        assert!(!after_rotate.contains("LIVE_APPEND_LINE_1201"));
        assert_eq!(after_rotate.lines().count(), diagnostic::LOG_MAX_LINES);

        send(diag[0], WM_CLOSE);
        until("diag and log viewer closed", || {
            core.windows(diagnostic::CLASS).is_empty()
                && core.windows(diagnostic::LOG_CLASS).is_empty()
        })
        .await;
        core.shut_down().await;
    });
}
