use super::*;
use contract::*;
use lively_models::*;
use windows::Win32::Foundation::HWND;

#[test]
// APPR-01, APPR-02, APPR-03: one process lookup per live PID; invalidation on removal.
fn app_rule_lookup_is_cached() {
    let rules = vec![("game".into(), AppRules::pause)];
    let mut cache = playback::ProcessNameCache::default();
    assert!(cache.matches(7, &rules, |_| Some("GAME".into())));
    assert!(cache.matches(7, &rules, |_| panic!("process reopened on unchanged tick")));
    cache.retain(&[]);
    assert!(!cache.matches(7, &rules, |_| None));
    assert!(!cache.matches(7, &rules, |_| panic!("failed lookup repeated")));
}

#[test]
// DISP-03, DISP-04: fixed .NET SHA256 reference for the exact upstream string.
fn stable_display_identity() {
    let bounds = Rectangle::new(0, 0, 1920, 1080);
    assert_eq!(
        display::fallback_id(bounds, false),
        "\\\\?\\DISPLAY#LOCALDISPLAY#2cf5abcfa175606a4a5351a983640c4731fca35e3e683755eae0c2cdfac6929d"
    );
    assert_eq!(
        display::fallback_id(bounds, true),
        "\\\\?\\DISPLAY#REMOTEDISPLAY#2cf5abcfa175606a4a5351a983640c4731fca35e3e683755eae0c2cdfac6929d"
    );
    let mut a = display("a", 0, 0, 1920, 1080);
    let b = a.clone();
    a.bounds.x = 1920;
    assert!(display::same_display(
        &a,
        &b,
        DisplayIdentificationMode::deviceId
    ));
    assert!(!display::same_display(
        &a,
        &b,
        DisplayIdentificationMode::screenLayout
    ));
}
fn display(id: &str, x: i32, y: i32, w: i32, h: i32) -> DisplayMonitor {
    DisplayMonitor {
        device_id: Some(id.into()),
        bounds: Rectangle::new(x, y, w, h),
        working_area: Rectangle::new(x, y, w, h),
        ..Default::default()
    }
}
fn snapshot() -> playback::Snapshot {
    playback::Snapshot {
        displays: vec![
            playback::DisplayState {
                display: display("a", 0, 0, 1920, 1080),
                has_windows: true,
                covered: true,
            },
            playback::DisplayState {
                display: display("b", 1920, 0, 1080, 1920),
                ..Default::default()
            },
        ],
        foreground_valid: true,
        foreground_display: Some(0),
        foreground_covered: true,
        ..Default::default()
    }
}
#[test]
// PAUSE-09, PAUSE-11, PAUSE-12, PAUSE-13.
fn fullscreen_focus_table() {
    for algorithm in [
        ProcessMonitorAlgorithm::foreground,
        ProcessMonitorAlgorithm::all,
        ProcessMonitorAlgorithm::grid,
    ] {
        for full in [AppRules::pause, AppRules::ignore, AppRules::kill] {
            for focus in [AppRules::pause, AppRules::ignore, AppRules::kill] {
                for (foreground_covered, display_covered) in
                    [(false, false), (false, true), (true, false), (true, true)]
                {
                    let settings = SettingsModel {
                        process_monitor_algorithm: algorithm,
                        app_fullscreen_pause: full,
                        app_focus_pause: focus,
                        ..Default::default()
                    };
                    let mut state = snapshot();
                    state.foreground_covered = foreground_covered;
                    state.displays[0].covered = display_covered;
                    let covered = if algorithm == ProcessMonitorAlgorithm::foreground {
                        foreground_covered
                    } else {
                        display_covered
                    };
                    let result = playback::evaluate(&settings, &state);
                    assert_eq!(
                        matches!(result[0], PlaybackCommand::Pause(_)),
                        full == AppRules::pause && (focus == AppRules::pause || covered),
                        "{algorithm:?}, fullscreen {full:?}, focus {focus:?}, foreground coverage {foreground_covered}, display coverage {display_covered}"
                    );
                }
            }
        }
    }
}
#[test]
// PAUSE-14: one affected secondary display is enough for a global pause.
fn all_display_pause_follows_the_affected_secondary() {
    for algorithm in [
        ProcessMonitorAlgorithm::foreground,
        ProcessMonitorAlgorithm::all,
        ProcessMonitorAlgorithm::grid,
    ] {
        let settings = SettingsModel {
            process_monitor_algorithm: algorithm,
            display_pause_settings: DisplayPause::all,
            app_fullscreen_pause: AppRules::pause,
            app_focus_pause: AppRules::ignore,
            ..Default::default()
        };
        let mut state = snapshot();
        state.foreground_display = Some(1);
        state.displays[0].covered = false;
        assert_eq!(
            playback::evaluate(&settings, &state)[0],
            if algorithm == ProcessMonitorAlgorithm::foreground {
                PlaybackCommand::Pause(Target::All)
            } else {
                PlaybackCommand::Play(Target::All)
            }
        );
        state.displays[1].covered = true;
        assert_eq!(
            playback::evaluate(&settings, &state)[0],
            PlaybackCommand::Pause(Target::All)
        );
        state.foreground_covered = false;
        state.displays[1].covered = false;
        assert_eq!(
            playback::evaluate(&settings, &state)[0],
            PlaybackCommand::Play(Target::All)
        );
    }
}
#[test]
// PAUSE-03, PAUSE-04, PAUSE-06, PAUSE-07, PAUSE-08, PAUSE-22.
fn system_rules_table() {
    for rule in [AppRules::pause, AppRules::ignore, AppRules::kill] {
        for source in 0..5 {
            let settings = SettingsModel {
                battery_pause: rule,
                power_save_mode_pause: rule,
                remote_desktop_pause: rule,
                process_monitor_algorithm: ProcessMonitorAlgorithm::gamemode,
                ..Default::default()
            };
            let mut state = snapshot();
            state.battery = source == 0;
            state.power_saver = source == 1;
            state.remote = source == 2;
            state.locked = source == 3;
            state.manual_pause = source == 4;
            let result = playback::evaluate(&settings, &state);
            assert_eq!(
                matches!(result[0], PlaybackCommand::Pause(_)),
                source >= 3 || rule == AppRules::pause
            );
        }
    }
}
#[test]
// PAUSE-02, DISP-11.
fn screensaver_and_deferral() {
    let settings = SettingsModel::default();
    let mut state = snapshot();
    state.locked = true;
    state.screensaver = Some(false);
    assert!(!matches!(
        playback::evaluate(&settings, &state)[0],
        PlaybackCommand::Pause(Target::All)
    ));
    state.screensaver = Some(true);
    assert_eq!(
        playback::evaluate(&settings, &state),
        vec![PlaybackCommand::Pause(Target::All)]
    );
    state.deferrals = 1;
    assert_eq!(
        playback::evaluate(&settings, &state),
        vec![PlaybackCommand::Play(Target::All)]
    );
}
#[test]
// PAUSE-15, PAUSE-16.
fn span_duplicate_pause() {
    for arrangement in [
        WallpaperArrangement::per,
        WallpaperArrangement::span,
        WallpaperArrangement::duplicate,
    ] {
        let settings = SettingsModel {
            wallpaper_arrangement: arrangement,
            ..Default::default()
        };
        let result = playback::evaluate(&settings, &snapshot());
        assert_eq!(
            matches!(result[0], PlaybackCommand::Pause(_)),
            arrangement != WallpaperArrangement::span
        );
    }
}
#[test]
// PAUSE-15, PAUSE-16: all and grid, per-display setting, one of two displays covered.
fn span_and_duplicate_pause_in_all_and_grid() {
    for algorithm in [ProcessMonitorAlgorithm::all, ProcessMonitorAlgorithm::grid] {
        for arrangement in [
            WallpaperArrangement::per,
            WallpaperArrangement::span,
            WallpaperArrangement::duplicate,
        ] {
            for covered in [(false, false), (true, false), (false, true), (true, true)] {
                let settings = SettingsModel {
                    process_monitor_algorithm: algorithm,
                    wallpaper_arrangement: arrangement,
                    display_pause_settings: DisplayPause::perdisplay,
                    app_fullscreen_pause: AppRules::pause,
                    app_focus_pause: AppRules::ignore,
                    ..Default::default()
                };
                let mut state = snapshot();
                state.displays[0].covered = covered.0;
                state.displays[1].covered = covered.1;
                let commands = playback::evaluate(&settings, &state);
                let paused: Vec<_> = commands
                    .iter()
                    .filter_map(|c| match c {
                        PlaybackCommand::Pause(t) => Some(t.clone()),
                        _ => None,
                    })
                    .collect();
                let any = covered.0 || covered.1;
                match arrangement {
                    WallpaperArrangement::duplicate => assert_eq!(
                        paused,
                        if any { vec![Target::All] } else { vec![] },
                        "{algorithm:?} duplicate {covered:?}"
                    ),
                    WallpaperArrangement::span => assert_eq!(
                        paused,
                        if covered.0 && covered.1 {
                            vec![Target::All]
                        } else {
                            vec![]
                        },
                        "{algorithm:?} span {covered:?}"
                    ),
                    _ => {
                        let expected: Vec<_> = [covered.0, covered.1]
                            .iter()
                            .zip(&state.displays)
                            .filter(|(c, _)| **c)
                            .map(|(_, d)| Target::Display(d.display.clone()))
                            .collect();
                        assert_eq!(paused, expected, "{algorithm:?} per {covered:?}");
                    }
                }
            }
        }
    }
}
#[test]
// PAUSE-23: changed commands only, including global/per-display transitions.
fn dedup_all_to_display() {
    let state = snapshot();
    let mut changes = playback::CommandChanges::default();
    assert_eq!(
        changes
            .update(&state.displays, vec![PlaybackCommand::Pause(Target::All)])
            .len(),
        1
    );
    assert!(
        changes
            .update(
                &state.displays,
                vec![PlaybackCommand::Pause(Target::Display(
                    state.displays[0].display.clone()
                ))]
            )
            .is_empty()
    );
    assert_eq!(
        changes
            .update(&state.displays, vec![PlaybackCommand::Play(Target::All)])
            .len(),
        1
    );
}
#[test]
// DESK-21, DESK-22, DISP-15: physical pixels, negative origins and portrait.
fn negative_portrait_layout() {
    let a = display("a", -1080, -200, 1080, 1920);
    let b = display("b", 0, 0, 3840, 2160);
    let all = [a.clone(), b.clone()];
    assert_eq!(
        display::virtual_bounds(&all),
        Some(Rectangle::new(-1080, -200, 4920, 2360))
    );
    assert_eq!(
        layer::placement(&a, &all, WallpaperArrangement::per),
        Ok(a.bounds)
    );
    assert_eq!(
        layer::placement(&a, &[b], WallpaperArrangement::per),
        Err(LayerError::ScreenNotFound)
    );
}
#[test]
// DESK-05, DESK-07, DESK-16: parenting decisions; native effects unverified.
fn raised_and_classic_selection() {
    assert_eq!(
        layer::select_layer(1, 2, 3, false, false).unwrap().parent,
        2
    );
    let raised = layer::select_layer(1, 2, 3, true, false).unwrap();
    assert_eq!(
        (raised.parent, raised.insert_after, raised.layered),
        (1, Some(3), true)
    );
    assert_eq!(layer::select_layer(1, 2, 3, true, true).unwrap().parent, 2);
    assert!(layer::select_layer(1, 0, 3, false, false).is_err());
}
#[test]
fn move_coalescing_keeps_last() {
    let mut moves = input::MoveCoalescer::default();
    for x in 0..8000 {
        moves.push(WallpaperId(1), x, -x);
    }
    let mut sent = Vec::new();
    moves.frame(|id, x, y| sent.push((id, x, y)));
    assert_eq!(sent, [(WallpaperId(1), 7999, -7999)]);
    moves.frame(|_, _, _| panic!("duplicate move"));
}
#[test]
// INP-05: only the primary button is forwarded, always as a left click.
fn only_the_primary_button_is_forwarded() {
    use windows::Win32::UI::WindowsAndMessaging::{WM_LBUTTONDOWN, WM_LBUTTONUP};
    let click = [(WM_LBUTTONDOWN, 1), (WM_LBUTTONUP, 0)];
    for (swapped, down, up, other) in [(false, 1, 2, 0b1100), (true, 4, 8, 0b0011)] {
        let mut held = 0;
        assert_eq!(input::button_messages(down, swapped, &mut held), click[..1]);
        assert_eq!(held, 1);
        assert_eq!(input::button_messages(up, swapped, &mut held), click[1..]);
        assert_eq!(held, 0);
        assert_eq!(input::button_messages(down | up, swapped, &mut held), click);
        assert_eq!(held, 0);
        // The other button, middle and X buttons send nothing.
        assert!(input::button_messages(other | 0x3f0, swapped, &mut held).is_empty());
    }
}
#[test]
// INP-01, INP-03, INP-04.
fn input_modes() {
    for mode in [
        InputForwardMode::off,
        InputForwardMode::mouse,
        InputForwardMode::mousekeyboard,
    ] {
        for desktop in [false, true] {
            for always in [false, true] {
                assert_eq!(
                    input::allowed(mode, desktop, always, true, false),
                    mode == InputForwardMode::mousekeyboard && desktop
                );
                assert_eq!(
                    input::allowed(mode, desktop, always, false, false),
                    mode != InputForwardMode::off && desktop
                );
                assert_eq!(
                    input::allowed(mode, desktop, always, false, true),
                    mode != InputForwardMode::off && (desktop || always)
                );
            }
        }
    }
}
#[test]
// INP-07.
fn input_negative_mapping() {
    let d = Rectangle::new(-1080, 0, 1080, 1920);
    let v = Rectangle::new(-1080, -200, 4920, 2360);
    assert_eq!(
        input::map_position(-500, 50, d, v, WallpaperArrangement::per),
        (580, 50)
    );
    assert_eq!(
        input::map_position(-500, 50, d, v, WallpaperArrangement::span),
        (580, 250)
    );
}
#[test]
// APPR-01, APPR-03.
fn app_rule_last_match() {
    assert!(!playback::app_rule_pause(
        "GAME",
        &[
            ("game".into(), AppRules::pause),
            ("Game".into(), AppRules::ignore)
        ]
    ));
}
/// Hidden stand-ins for Explorer's windows: the real window calls run against
/// them, so nothing on the user's desktop is touched.
mod fake_desktop {
    use windows::Win32::Foundation::{HWND, RECT};
    use windows::Win32::UI::WindowsAndMessaging::*;
    use windows::core::w;

    pub struct Window(pub HWND);
    impl Drop for Window {
        fn drop(&mut self) {
            // SAFETY: Destroys a window this test made on this thread.
            unsafe {
                let _ = DestroyWindow(self.0);
            }
        }
    }
    pub fn make(style: WINDOW_STYLE, parent: Option<HWND>, x: i32, y: i32) -> Window {
        // SAFETY: A system class window, hidden, owned by this test thread.
        let hwnd = unsafe {
            CreateWindowExW(
                WINDOW_EX_STYLE(0),
                w!("STATIC"),
                w!(""),
                style,
                x,
                y,
                400,
                300,
                parent,
                None,
                None,
                None,
            )
        }
        .unwrap();
        Window(hwnd)
    }
    pub fn rect(window: HWND) -> (i32, i32, i32, i32) {
        let mut r = RECT::default();
        // SAFETY: A live window and a writable rectangle.
        unsafe { GetWindowRect(window, &mut r) }.unwrap();
        (r.left, r.top, r.right - r.left, r.bottom - r.top)
    }
    /// Child windows from the top of the z-order to the bottom.
    pub fn children(parent: HWND) -> Vec<HWND> {
        let mut list = Vec::new();
        // SAFETY: Walks the sibling chain of a live window.
        unsafe {
            let mut next = GetWindow(parent, GW_CHILD).ok();
            while let Some(window) = next {
                list.push(window);
                next = GetWindow(window, GW_HWNDNEXT).ok();
            }
        }
        list
    }
}

fn surface(window: HWND, on: &DisplayMonitor) -> contract::WallpaperSurface {
    contract::WallpaperSurface {
        id: WallpaperId(1),
        window,
        input: None,
        category: WallpaperType::video,
        display: on.clone(),
        pid: None,
    }
}

#[test]
// DESK-05, DESK-16, DESK-21, DESK-22: the real window calls, on hidden stand-ins
// for the raised desktop (Progman with the DefView and WorkerW children).
fn raised_desktop_attach_layers_orders_and_places_the_window() {
    use fake_desktop::*;
    use windows::Win32::UI::WindowsAndMessaging::*;
    // Virtual desktop with a monitor at a negative origin, like upstream's.
    let left = display("a", -1080, -200, 1080, 1920);
    let main = display("b", 0, 0, 3840, 2160);
    let all = vec![left.clone(), main.clone()];
    let progman = make(WS_POPUP, None, -1080, -200);
    // WorkerW is made last so it starts on top: the layer has to send it down.
    let view = make(WS_CHILD, Some(progman.0), 0, 0);
    let worker = make(WS_CHILD, Some(progman.0), 0, 0);
    let wallpaper = make(WS_POPUP, None, 100, 100);
    let mut layer = layer::WinDesktopLayer::over_windows(
        [progman.0, worker.0, view.0],
        true,
        false,
        all.clone(),
    );
    layer
        .attach(surface(wallpaper.0, &main), WallpaperArrangement::per)
        .unwrap();
    // SAFETY: Read-only window queries on windows of this thread.
    unsafe {
        assert_eq!(GetAncestor(wallpaper.0, GA_PARENT), progman.0);
        let style = GetWindowLongPtrW(wallpaper.0, GWL_STYLE) as u32;
        let ex = GetWindowLongPtrW(wallpaper.0, GWL_EXSTYLE) as u32;
        assert_ne!(style & WS_CHILD.0, 0);
        assert_ne!(ex & WS_EX_LAYERED.0, 0);
        let (mut key, mut alpha, mut flags) =
            (Default::default(), 0u8, LAYERED_WINDOW_ATTRIBUTES_FLAGS(0));
        GetLayeredWindowAttributes(
            wallpaper.0,
            Some(&mut key),
            Some(&mut alpha),
            Some(&mut flags),
        )
        .unwrap();
        assert_eq!(alpha, 255);
    }
    // Icons above the wallpaper, WorkerW at the very bottom.
    assert_eq!(children(progman.0), [view.0, wallpaper.0, worker.0]);
    // It covers its monitor exactly, in screen pixels.
    assert_eq!(rect(wallpaper.0), (0, 0, 3840, 2160));
    // The portrait monitor left of the origin, and the span of everything.
    layer
        .attach(surface(wallpaper.0, &left), WallpaperArrangement::per)
        .unwrap();
    assert_eq!(rect(wallpaper.0), (-1080, -200, 1080, 1920));
    layer.relayout(WallpaperArrangement::span).unwrap();
    assert_eq!(rect(wallpaper.0), (-1080, -200, 4920, 2360));
    assert_eq!(children(progman.0), [view.0, wallpaper.0, worker.0]);
    // A display that is gone is an error, not a guess.
    assert_eq!(
        layer.attach(
            surface(wallpaper.0, &display("c", 9000, 0, 10, 10)),
            WallpaperArrangement::per
        ),
        Err(LayerError::ScreenNotFound)
    );
    // Detaching on the raised desktop leaves the window parentless and does not
    // repaint the user's wallpaper.
    layer.detach(WallpaperId(1));
    // SAFETY: Read-only query.
    assert_ne!(unsafe { GetAncestor(wallpaper.0, GA_PARENT) }, progman.0);
}

#[test]
// DESK-07, DESK-16: the classic desktop, and the hand-edited IsWorkerWParent flag
// on the raised one, parent the window to WorkerW with no layering.
fn classic_and_worker_parent_modes_parent_to_the_worker() {
    use fake_desktop::*;
    use windows::Win32::UI::WindowsAndMessaging::*;
    let main = display("b", 0, 0, 1920, 1080);
    for (raised, worker_parent) in [(false, false), (true, true)] {
        let progman = make(WS_POPUP, None, 0, 0);
        let view = make(WS_CHILD, Some(progman.0), 0, 0);
        let worker = make(WS_CHILD, Some(progman.0), 0, 0);
        let wallpaper = make(WS_POPUP, None, 50, 50);
        let mut layer = layer::WinDesktopLayer::over_windows(
            [progman.0, worker.0, view.0],
            raised,
            worker_parent,
            vec![main.clone()],
        );
        layer
            .attach(surface(wallpaper.0, &main), WallpaperArrangement::per)
            .unwrap();
        // SAFETY: Read-only window queries.
        unsafe {
            assert_eq!(GetAncestor(wallpaper.0, GA_PARENT), worker.0);
            let ex = GetWindowLongPtrW(wallpaper.0, GWL_EXSTYLE) as u32;
            assert_eq!(ex & WS_EX_LAYERED.0, 0, "raised {raised}");
        }
        assert_eq!(rect(wallpaper.0), (0, 0, 1920, 1080));
        // A window that was closed is reported, not attached.
        let gone = wallpaper.0;
        drop(wallpaper);
        assert_eq!(
            layer.attach(surface(gone, &main), WallpaperArrangement::per),
            Err(LayerError::WindowGone)
        );
    }
}

#[test]
// DESK-25: the Windows wallpaper position for each scaler and for span.
fn windows_wallpaper_position_follows_scaler_and_span() {
    use windows::Win32::UI::Shell::*;
    let per = WallpaperArrangement::per;
    for (scaler, expected) in [
        (WallpaperScaler::none, DWPOS_CENTER),
        (WallpaperScaler::fill, DWPOS_STRETCH),
        (WallpaperScaler::uniform, DWPOS_FIT),
        (WallpaperScaler::uniformFill, DWPOS_FILL),
        (WallpaperScaler(99), DWPOS_FILL),
    ] {
        assert_eq!(picture::position(per, scaler), expected, "{}", scaler.0);
        assert_eq!(
            picture::position(WallpaperArrangement::duplicate, scaler),
            expected
        );
        assert_eq!(
            picture::position(WallpaperArrangement::span, scaler),
            DWPOS_SPAN
        );
    }
}

#[test]
// PIC-03 (the registration; what DWM draws needs a desktop): a thumbnail of a
// window of this test onto another, and the failure for a window that is gone.
fn dwm_thumbnail_registers_between_two_windows_and_reports_a_missing_source() {
    use fake_desktop::*;
    use windows::Win32::Foundation::RECT;
    use windows::Win32::UI::WindowsAndMessaging::*;
    let source = make(WS_POPUP, None, -20000, -20000);
    let destination = make(WS_POPUP, None, -20000, -20000);
    let thumbnail = thumbnail::Thumbnail::register(source.0, destination.0).unwrap();
    let rect = RECT {
        left: 0,
        top: 0,
        right: 100,
        bottom: 80,
    };
    thumbnail.update(rect, rect, true).unwrap();
    drop(thumbnail);
    let gone = make(WS_POPUP, None, -20000, -20000);
    let handle = gone.0;
    drop(gone);
    assert!(thumbnail::Thumbnail::register(handle, destination.0).is_err());
}

#[test]
// DESK-12, DESK-13: same-PID broadcasts and rapid successive crashes.
fn explorer_event_order() {
    use std::time::Duration as D;
    let mut events = layer::ExplorerEvents::default();
    assert!(
        events
            .taskbar_created(1, D::ZERO, D::from_secs(30))
            .is_empty()
    );
    assert!(
        events
            .taskbar_created(1, D::from_secs(1), D::from_secs(30))
            .is_empty()
    );
    assert!(matches!(
        events.taskbar_created(2, D::from_secs(2), D::from_secs(30))[0],
        layer::ExplorerAction::Rebuild
    ));
    assert!(matches!(
        events.taskbar_created(3, D::from_secs(3), D::from_secs(30))[0],
        layer::ExplorerAction::Unstable
    ));
}
#[test]
// DESK-01: integration only; this does not provide rollback of Explorer state.
#[ignore = "SUPERVISED ONLY: sends Progman 0x052c; conflicts with installed Lively"]
fn supervised_create_real_workerw() {
    assert!(layer::WinDesktopLayer::initialize(Vec::new(), false).is_ok());
}

#[test]
// PAUSE-17, PAUSE-18, PAUSE-19: 400 tiles, exactly 20 uncovered; no single
// rectangle reaches the 95% shortcut, so the union grid branch must decide.
fn grid_threshold_boundaries() {
    use lively_common::window::{CoverageGrid, WindowSnapshot};
    let screen = Rectangle::new(-1000, 0, 1000, 1000);
    let windows = [
        WindowSnapshot {
            bounds: Rectangle::new(-1000, 0, 500, 1000),
            maximized: false,
        },
        WindowSnapshot {
            bounds: Rectangle::new(-500, 0, 450, 1000),
            maximized: false,
        },
    ];
    let mut grid = CoverageGrid::default();
    assert!(grid.is_display_covered_by_window_grid(&windows, screen, 50, 0.05));
    assert!(!grid.is_display_covered_by_window_grid(&windows, screen, 50, 0.049999));
    assert!(grid.is_display_covered_by_window_grid(&windows, screen, 50, 0.050001));
    let mut less = windows;
    less[1].bounds.width = 400;
    assert!(!grid.is_display_covered_by_window_grid(&less, screen, 50, 0.05));
    assert!(grid.is_display_covered_by_window_grid(&less, screen, 50, 0.1));
    assert!(grid.is_display_covered_by_window_grid(&windows, screen, 100, 0.0));
    assert!(grid.is_display_covered_by_window_grid(
        &[WindowSnapshot {
            bounds: Rectangle::new(0, 0, 1, 1),
            maximized: true
        }],
        screen,
        50,
        0.05
    ));
}

#[test]
// AUD-01, AUD-02, AUD-03, AUD-04: selected output falls back to primary.
fn audio_display_table() {
    for mode in [DisplayAudioMode::all, DisplayAudioMode::selection] {
        for desktop_only in [false, true] {
            let mut state = snapshot();
            state.displays[1].display.is_primary = true;
            let settings = SettingsModel {
                display_audio_output: mode,
                audio_only_on_desktop: desktop_only,
                selected_audio_output_display: Some(display("unplugged", 0, 0, 1, 1)),
                audio_volume_global: 37,
                ..Default::default()
            };
            let result = playback::evaluate(&settings, &state);
            let volumes: Vec<_> = result
                .iter()
                .filter_map(|c| {
                    if let PlaybackCommand::Volume(_, v) = c {
                        Some(*v)
                    } else {
                        None
                    }
                })
                .collect();
            assert_eq!(
                volumes,
                vec![
                    if desktop_only || mode == DisplayAudioMode::selection {
                        0
                    } else {
                        37
                    },
                    37
                ]
            );
        }
    }
}

#[test]
// PAUSE-10: uncertain foreground resumes playback at global volume.
fn foreground_desktop_volume() {
    let settings = SettingsModel {
        process_monitor_algorithm: ProcessMonitorAlgorithm::foreground,
        ..Default::default()
    };
    let mut state = snapshot();
    state.foreground_valid = false;
    let result = playback::evaluate(&settings, &state);
    assert_eq!(
        result,
        vec![
            PlaybackCommand::Play(Target::All),
            PlaybackCommand::Volume(Target::All, 75)
        ]
    );
}

#[test]
// DESK-10: two destructions must register against both replacement HWNDs;
// registering the new hook happens before the old fake hook is dropped.
fn replacement_worker_is_rehooked() {
    use std::{cell::RefCell, rc::Rc};
    struct FakeHook(usize, Rc<RefCell<Vec<String>>>);
    impl Drop for FakeHook {
        fn drop(&mut self) {
            self.1.borrow_mut().push(format!("drop:{}", self.0));
        }
    }
    let events = Rc::new(RefCell::new(Vec::new()));
    let mut watch = events::WorkerSubscription::default();
    // Fake raised window tree: Progman=1, DefView=3; WorkerW is recreated.
    for worker in [2, 4, 5] {
        let selected = layer::select_layer(1, worker, 3, true, true).unwrap();
        watch
            .bind(selected.parent, |window| -> Result<_, ()> {
                events.borrow_mut().push(format!("add:{window}"));
                Ok(FakeHook(window, events.clone()))
            })
            .unwrap();
        assert_eq!(watch.window(), Some(worker));
    }
    drop(watch);
    assert_eq!(
        *events.borrow(),
        ["add:2", "add:4", "drop:2", "add:5", "drop:4", "drop:5"]
    );
}

#[test]
// PAUSE-09: game mode ignores covered windows and follows only the D3D state.
fn gamemode_dispatch() {
    let settings = SettingsModel {
        process_monitor_algorithm: ProcessMonitorAlgorithm::gamemode,
        audio_volume_global: 33,
        ..Default::default()
    };
    let mut state = snapshot();
    assert_eq!(
        playback::evaluate(&settings, &state),
        vec![
            PlaybackCommand::Play(Target::All),
            PlaybackCommand::Volume(Target::All, 33)
        ]
    );
    state.game_fullscreen = true;
    assert_eq!(
        playback::evaluate(&settings, &state),
        vec![PlaybackCommand::Pause(Target::All)]
    );
}
