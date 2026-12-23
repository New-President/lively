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
// PAUSE-06: a spanning wallpaper can still be running without an enumerated display.
fn remote_pause_reaches_a_span_during_a_display_gap() {
    let settings = SettingsModel {
        wallpaper_arrangement: WallpaperArrangement::span,
        display_pause_settings: DisplayPause::all,
        process_monitor_algorithm: ProcessMonitorAlgorithm::foreground,
        app_fullscreen_pause: AppRules::ignore,
        remote_desktop_pause: AppRules::pause,
        ..Default::default()
    };
    let mut state = snapshot();
    state.foreground_valid = false;
    let mut changes = playback::CommandChanges::default();
    assert!(
        changes
            .update(&state.displays, playback::evaluate(&settings, &state))
            .contains(&PlaybackCommand::Play(Target::All))
    );

    let console_displays = std::mem::take(&mut state.displays);
    state.remote = true;
    assert_eq!(
        changes.update(&state.displays, playback::evaluate(&settings, &state)),
        vec![PlaybackCommand::Pause(Target::All)]
    );
    assert!(
        changes
            .update(&state.displays, playback::evaluate(&settings, &state))
            .is_empty()
    );
    changes.reset();
    assert_eq!(
        changes.update(&state.displays, playback::evaluate(&settings, &state)),
        vec![PlaybackCommand::Pause(Target::All)]
    );

    state.remote = false;
    assert!(
        changes
            .update(&state.displays, playback::evaluate(&settings, &state))
            .contains(&PlaybackCommand::Play(Target::All))
    );
    state.displays = console_displays;
    assert!(
        changes
            .update(&state.displays, playback::evaluate(&settings, &state))
            .contains(&PlaybackCommand::Play(Target::All))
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
// DISP-16: a display moves to the left of the primary one. Explorer moves its WorkerW to
// the new corner only after the wallpapers have been placed, and they move along with it.
fn wallpapers_fit_when_explorer_moves_the_worker_later() {
    use fake_desktop::*;
    use windows::Win32::UI::WindowsAndMessaging::*;
    let main = display("a", 0, 0, 1024, 768);
    let right = display("b", 1024, 0, 1600, 1200);
    let left = display("b", -1600, 100, 1600, 1200);
    let progman = make(WS_POPUP, None, 0, 0);
    let view = make(WS_CHILD, Some(progman.0), 0, 0);
    let worker = make(WS_POPUP, None, 0, 0);
    let (first, second) = (make(WS_POPUP, None, 50, 50), make(WS_POPUP, None, 50, 50));
    let on = |window: &Window, id, display: &DisplayMonitor| contract::WallpaperSurface {
        id: WallpaperId(id),
        ..surface(window.0, display)
    };
    let mut layer = layer::WinDesktopLayer::over_windows(
        [progman.0, worker.0, view.0],
        false,
        false,
        vec![main.clone(), right.clone()],
    );
    for surface in [on(&first, 1, &main), on(&second, 2, &right)] {
        layer.attach(surface, WallpaperArrangement::per).unwrap();
    }
    assert_eq!(rect(first.0), (0, 0, 1024, 768));
    assert_eq!(rect(second.0), (1024, 0, 1600, 1200));

    layer.displays = vec![main.clone(), left.clone()];
    for surface in [on(&first, 1, &main), on(&second, 2, &left)] {
        layer.attach(surface, WallpaperArrangement::per).unwrap();
    }
    // SAFETY: Moves a hidden window of this test, as Explorer does with its WorkerW.
    unsafe {
        SetWindowPos(
            worker.0,
            None,
            -1600,
            0,
            2624,
            1300,
            SWP_NOZORDER | SWP_NOACTIVATE,
        )
    }
    .unwrap();
    assert_eq!(rect(first.0), (0, 0, 1024, 768));
    assert_eq!(rect(second.0), (-1600, 100, 1600, 1200));
}

#[test]
// DESK-15: the layer reports whether its WorkerW is still a window; a null one is
// valid, as upstream's `DesktopWorkerW == IntPtr.Zero ||` test has it.
fn worker_validity_follows_the_window() {
    use fake_desktop::*;
    use windows::Win32::UI::WindowsAndMessaging::*;
    let progman = make(WS_POPUP, None, 0, 0);
    let view = make(WS_CHILD, Some(progman.0), 0, 0);
    let worker = make(WS_CHILD, Some(progman.0), 0, 0);
    let layer = layer::WinDesktopLayer::over_windows(
        [progman.0, worker.0, view.0],
        false,
        false,
        Vec::new(),
    );
    assert!(layer.worker_is_valid());
    drop(worker);
    assert!(!layer.worker_is_valid());
    let none = layer::WinDesktopLayer::over_windows(
        [
            progman.0,
            windows::Win32::Foundation::HWND::default(),
            view.0,
        ],
        false,
        false,
        Vec::new(),
    );
    assert!(none.worker_is_valid());
}

#[test]
// DESK-21: on the classic desktop the WorkerW is a top-level window that starts at the
// virtual desktop's negative origin; a monitor left of the primary is still covered exactly.
fn classic_desktop_covers_a_monitor_left_of_the_primary() {
    use fake_desktop::*;
    use windows::Win32::UI::WindowsAndMessaging::*;
    let left = display("a", -1080, 0, 1080, 1920);
    let main = display("b", 0, 0, 1920, 1080);
    let right = display("c", 1920, 0, 1280, 1024);
    let all = vec![left.clone(), main.clone(), right.clone()];
    let progman = make(WS_POPUP, None, -1080, 0);
    let view = make(WS_CHILD, Some(progman.0), 0, 0);
    let worker = make(WS_POPUP, None, -1080, 0);
    let wallpaper = make(WS_POPUP, None, 100, 100);
    let mut layer =
        layer::WinDesktopLayer::over_windows([progman.0, worker.0, view.0], false, false, all);
    for (on, expected) in [
        (&left, (-1080, 0, 1080, 1920)),
        (&main, (0, 0, 1920, 1080)),
        (&right, (1920, 0, 1280, 1024)),
    ] {
        for arrangement in [WallpaperArrangement::per, WallpaperArrangement::duplicate] {
            layer.attach(surface(wallpaper.0, on), arrangement).unwrap();
            assert_eq!(rect(wallpaper.0), expected);
        }
    }
    layer
        .attach(surface(wallpaper.0, &main), WallpaperArrangement::span)
        .unwrap();
    assert_eq!(rect(wallpaper.0), (-1080, 0, 4280, 1920));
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
// DESK-13: a restart within `TaskbarCrashTimeOutDelay` of the previous one is
// unstable, at exactly the delay too (upstream tests `> delay` for the calm
// case); only a restart that changes the Explorer pid counts as a crash.
fn explorer_crash_window_boundaries() {
    use layer::ExplorerAction::{Rebuild, Unstable};
    use std::time::Duration as D;
    let delay = D::from_secs(30);
    let mut events = layer::ExplorerEvents::default();
    assert!(events.taskbar_created(1, D::ZERO, delay).is_empty());
    assert_eq!(
        events.taskbar_created(2, D::from_secs(100), delay),
        [Rebuild]
    );
    // Exactly 30 s later is still "multiple times in the last 30 s".
    assert_eq!(
        events.taskbar_created(3, D::from_secs(130), delay),
        [Unstable, Rebuild]
    );
    // One millisecond over is calm again, and the window restarts from there.
    assert_eq!(
        events.taskbar_created(4, D::from_secs(160) + D::from_millis(1), delay),
        [Rebuild]
    );
    // A DPI change repeats the broadcast with the same pid and moves nothing,
    // including the time of the last crash.
    assert!(
        events
            .taskbar_created(4, D::from_secs(170), delay)
            .is_empty()
    );
    assert_eq!(
        events.taskbar_created(5, D::from_secs(190), delay),
        [Unstable, Rebuild]
    );
    // A delay of zero never reports a second crash as unstable.
    let mut events = layer::ExplorerEvents::default();
    events.taskbar_created(1, D::ZERO, D::ZERO);
    assert_eq!(
        events.taskbar_created(2, D::from_secs(1), D::ZERO),
        [Rebuild]
    );
    assert_eq!(
        events.taskbar_created(3, D::from_secs(2), D::ZERO),
        [Rebuild]
    );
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

#[test]
// AUD-02, AUD-03, AUD-04 (and docs/PARITY.md upstream bug fix): per-display audio selection
// works in foreground, gamemode, all, and grid algorithms, falling back to primary when missing.
fn audio_selection_applies_in_every_algorithm() {
    for algorithm in [
        ProcessMonitorAlgorithm::foreground,
        ProcessMonitorAlgorithm::all,
        ProcessMonitorAlgorithm::grid,
        ProcessMonitorAlgorithm::gamemode,
    ] {
        // Explicit secondary display selected.
        let mut state = snapshot();
        state.displays[0].display.is_primary = true;
        state.displays[0].has_windows = false;
        state.displays[1].has_windows = false;
        state.foreground_desktop = true;
        let settings = SettingsModel {
            process_monitor_algorithm: algorithm,
            display_audio_output: DisplayAudioMode::selection,
            selected_audio_output_display: Some(state.displays[1].display.clone()),
            audio_only_on_desktop: true,
            audio_volume_global: 62,
            ..Default::default()
        };
        let volumes: Vec<_> = playback::evaluate(&settings, &state)
            .into_iter()
            .filter_map(|c| match c {
                PlaybackCommand::Volume(Target::Display(d), v) => Some((d.device_id, v)),
                PlaybackCommand::Volume(Target::All, v) => Some((None, v)),
                _ => None,
            })
            .collect();
        assert_eq!(
            volumes,
            vec![(Some("a".into()), 0), (Some("b".into()), 62)],
            "selected secondary failed for {algorithm:?}"
        );

        // Missing selected display falls back to primary.
        let fallback_settings = SettingsModel {
            selected_audio_output_display: Some(display("missing", 0, 0, 1, 1)),
            ..settings.clone()
        };
        let fallback_volumes: Vec<_> = playback::evaluate(&fallback_settings, &state)
            .into_iter()
            .filter_map(|c| match c {
                PlaybackCommand::Volume(Target::Display(d), v) => Some((d.device_id, v)),
                PlaybackCommand::Volume(Target::All, v) => Some((None, v)),
                _ => None,
            })
            .collect();
        assert_eq!(
            fallback_volumes,
            vec![(Some("a".into()), 62), (Some("b".into()), 0)],
            "primary fallback failed for {algorithm:?}"
        );

        // DisplayAudioOutput::all restores volume across all displays.
        let all_settings = SettingsModel {
            display_audio_output: DisplayAudioMode::all,
            ..settings.clone()
        };
        let all_volumes: Vec<_> = playback::evaluate(&all_settings, &state)
            .into_iter()
            .filter_map(|c| match c {
                PlaybackCommand::Volume(_, v) => Some(v),
                _ => None,
            })
            .collect();
        assert!(
            !all_volumes.is_empty() && all_volumes.iter().all(|&v| v == 62),
            "DisplayAudioOutput::all failed for {algorithm:?}: {all_volumes:?}"
        );
    }

    // AUD-02 in foreground: app in front mutes when AudioOnlyOnDesktop is true, stays audible on
    // the selected display when false.
    let mut state = snapshot();
    state.displays[0].display.is_primary = true;
    state.foreground_desktop = false;
    state.foreground_valid = true;
    state.foreground_covered = false;
    let muted_settings = SettingsModel {
        process_monitor_algorithm: ProcessMonitorAlgorithm::foreground,
        display_audio_output: DisplayAudioMode::selection,
        selected_audio_output_display: Some(state.displays[1].display.clone()),
        audio_only_on_desktop: true,
        audio_volume_global: 62,
        ..Default::default()
    };
    assert!(
        playback::evaluate(&muted_settings, &state)
            .contains(&PlaybackCommand::Volume(Target::All, 0))
    );
    let audible_settings = SettingsModel {
        audio_only_on_desktop: false,
        ..muted_settings
    };
    let volumes: Vec<_> = playback::evaluate(&audible_settings, &state)
        .into_iter()
        .filter_map(|c| match c {
            PlaybackCommand::Volume(Target::Display(d), v) => Some((d.device_id, v)),
            _ => None,
        })
        .collect();
    assert_eq!(volumes, vec![(Some("a".into()), 0), (Some("b".into()), 62)]);
}

/// DESK-01 to DESK-04: the calls that find Explorer's layer, on stand-in windows
/// of this test (never Progman itself, so Explorer is not asked for anything).
mod discovery {
    use super::fake_desktop::Window;
    use super::{LayerError, layer};
    use std::sync::atomic::{AtomicUsize, Ordering::SeqCst};
    use std::time::{Duration, Instant};
    use windows::Win32::Foundation::*;
    use windows::Win32::UI::WindowsAndMessaging::*;
    use windows::core::{PCWSTR, w};

    static MESSAGE: AtomicUsize = AtomicUsize::new(0);
    static WPARAM_SEEN: AtomicUsize = AtomicUsize::new(0);
    static LPARAM_SEEN: AtomicUsize = AtomicUsize::new(0);
    static CALLS: AtomicUsize = AtomicUsize::new(0);

    unsafe extern "system" fn recorder(
        window: HWND,
        message: u32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> LRESULT {
        if message == 0x052c {
            MESSAGE.store(message as usize, SeqCst);
            WPARAM_SEEN.store(wparam.0, SeqCst);
            LPARAM_SEEN.store(lparam.0 as usize, SeqCst);
            CALLS.fetch_add(1, SeqCst);
            return LRESULT(0);
        }
        // SAFETY: forwards the unchanged parameters.
        unsafe { DefWindowProcW(window, message, wparam, lparam) }
    }

    unsafe extern "system" fn plain(
        window: HWND,
        message: u32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> LRESULT {
        // SAFETY: forwards the unchanged parameters.
        unsafe { DefWindowProcW(window, message, wparam, lparam) }
    }

    fn register(name: &str, procedure: WNDPROC) -> Vec<u16> {
        let name: Vec<u16> = name.encode_utf16().chain([0]).collect();
        let descriptor = WNDCLASSW {
            lpfnWndProc: procedure,
            lpszClassName: PCWSTR(name.as_ptr()),
            ..Default::default()
        };
        // SAFETY: the name outlives the call; registering twice fails harmlessly.
        unsafe { RegisterClassW(&descriptor) };
        name
    }

    fn make(
        class: &[u16],
        style: WINDOW_STYLE,
        extended: WINDOW_EX_STYLE,
        parent: Option<HWND>,
    ) -> Window {
        // SAFETY: a hidden window of a class of this process, owned by this thread.
        Window(
            unsafe {
                CreateWindowExW(
                    extended,
                    PCWSTR(class.as_ptr()),
                    w!(""),
                    style,
                    0,
                    0,
                    100,
                    100,
                    parent,
                    None,
                    None,
                    None,
                )
            }
            .unwrap(),
        )
    }

    #[test]
    // DESK-01: message 0x052C, wParam 0xD, lParam 1.
    fn the_worker_request_is_the_progman_message_with_its_parameters() {
        let class = register(
            &format!("LivelyRsTest.Progman{}", std::process::id()),
            Some(recorder),
        );
        let progman = make(&class, WS_POPUP, WINDOW_EX_STYLE(0), None);
        layer::request_worker(progman.0);
        assert_eq!(CALLS.load(SeqCst), 1);
        assert_eq!(MESSAGE.load(SeqCst), 0x052c);
        assert_eq!(WPARAM_SEEN.load(SeqCst), 0xd);
        assert_eq!(LPARAM_SEEN.load(SeqCst), 1);
    }

    #[test]
    // DESK-01: a Progman that does not answer holds the call up for one second only, and a
    // WorkerW made earlier is still found, as in `WinDesktopCore.cs:180-217`.
    fn a_slow_progman_holds_the_setup_up_for_one_second_and_keeps_its_worker() {
        unsafe extern "system" fn slow(
            window: HWND,
            message: u32,
            wparam: WPARAM,
            lparam: LPARAM,
        ) -> LRESULT {
            match message {
                0x052c => {
                    std::thread::sleep(Duration::from_millis(2500));
                    LRESULT(0)
                }
                WM_DESTROY => {
                    // SAFETY: ends this thread's message loop.
                    unsafe { PostQuitMessage(0) };
                    LRESULT(0)
                }
                // SAFETY: forwards the unchanged parameters.
                _ => unsafe { DefWindowProcW(window, message, wparam, lparam) },
            }
        }
        let (sender, receiver) = std::sync::mpsc::channel();
        let thread = std::thread::spawn(move || {
            let class = register(
                &format!("LivelyRsTest.Hung{}", std::process::id()),
                Some(slow),
            );
            let window = make(&class, WS_POPUP, WINDOW_EX_STYLE(0), None);
            let worker = make(
                &register("WorkerW", Some(plain)),
                WS_CHILD,
                WINDOW_EX_STYLE(0),
                Some(window.0),
            );
            sender
                .send((window.0.0 as isize, worker.0.0 as isize))
                .unwrap();
            std::mem::forget(worker);
            let mut message = MSG::default();
            // SAFETY: the loop of the thread that owns the window.
            unsafe {
                while GetMessageW(&mut message, None, 0, 0).as_bool() {
                    let _ = TranslateMessage(&message);
                    DispatchMessageW(&message);
                }
            }
            std::mem::forget(window);
        });
        let (progman, worker) = receiver.recv().unwrap();
        let (progman, worker) = (HWND(progman as *mut _), HWND(worker as *mut _));
        let started = Instant::now();
        layer::request_worker(progman);
        let waited = started.elapsed();
        assert!(
            waited >= Duration::from_millis(900) && waited < Duration::from_millis(2300),
            "{waited:?}"
        );
        assert_eq!(layer::find_worker(progman, progman, true), Ok(worker));
        // SAFETY: asks the window of the other thread to close.
        unsafe { PostMessageW(Some(progman), WM_CLOSE, WPARAM(0), LPARAM(0)) }.unwrap();
        thread.join().unwrap();
    }

    #[test]
    // DESK-03: the raised desktop is the one whose Progman has no redirection bitmap.
    fn the_raised_desktop_is_detected_by_the_no_redirection_style() {
        let class = register(
            &format!("LivelyRsTest.Plain{}", std::process::id()),
            Some(plain),
        );
        let classic = make(&class, WS_POPUP, WINDOW_EX_STYLE(0), None);
        let layered = make(&class, WS_POPUP, WS_EX_LAYERED, None);
        let raised = make(&class, WS_POPUP, WS_EX_NOREDIRECTIONBITMAP, None);
        assert!(!layer::is_raised(classic.0));
        assert!(!layer::is_raised(layered.0));
        assert!(layer::is_raised(raised.0));
    }

    #[test]
    // DESK-02, DESK-04: the classic WorkerW follows the shell view's window; the
    // raised one is a child of Progman.
    fn the_worker_is_found_after_the_host_or_among_the_children_of_progman() {
        let plain_class = register(
            &format!("LivelyRsTest.Host{}", std::process::id()),
            Some(plain),
        );
        let worker_class = register("WorkerW", Some(plain));
        let progman = make(&plain_class, WS_POPUP, WINDOW_EX_STYLE(0), None);
        let child = make(&plain_class, WS_CHILD, WINDOW_EX_STYLE(0), Some(progman.0));
        let host = make(&plain_class, WS_POPUP, WINDOW_EX_STYLE(0), None);
        // Raised: no WorkerW child yet, so there is nothing to find.
        assert_eq!(
            layer::find_worker(progman.0, host.0, true),
            Err(LayerError::NoDesktopLayer)
        );
        let child_worker = make(&worker_class, WS_CHILD, WINDOW_EX_STYLE(0), Some(progman.0));
        assert_eq!(
            layer::find_worker(progman.0, host.0, true),
            Ok(child_worker.0)
        );
        // Classic: a WorkerW above the host is not "the one that follows it".
        let above = make(&worker_class, WS_POPUP, WINDOW_EX_STYLE(0), None);
        let after = make(&worker_class, WS_POPUP, WINDOW_EX_STYLE(0), None);
        // SAFETY: z-order of hidden windows of this test.
        unsafe {
            for (window, behind) in [
                (above.0, None),
                (host.0, Some(above.0)),
                (after.0, Some(host.0)),
            ] {
                SetWindowPos(
                    window,
                    behind,
                    0,
                    0,
                    0,
                    0,
                    SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
                )
                .unwrap();
            }
        }
        assert_eq!(layer::find_worker(progman.0, host.0, false), Ok(after.0));
        drop(child);
    }
}
