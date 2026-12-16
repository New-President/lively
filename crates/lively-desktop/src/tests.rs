use super::*;
use contract::*;
use lively_models::*;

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
                for covered in [false, true] {
                    let settings = SettingsModel {
                        process_monitor_algorithm: algorithm,
                        app_fullscreen_pause: full,
                        app_focus_pause: focus,
                        ..Default::default()
                    };
                    let mut state = snapshot();
                    state.foreground_covered = covered;
                    state.displays[0].covered = covered;
                    let result = playback::evaluate(&settings, &state);
                    assert_eq!(
                        matches!(result[0], PlaybackCommand::Pause(_)),
                        full == AppRules::pause && (focus == AppRules::pause || covered)
                    );
                }
            }
        }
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
    for (swapped, primary, other) in [(false, 0b0011, 0b1100), (true, 0b1100, 0b0011)] {
        let mut held = 0;
        assert_eq!(input::button_messages(primary, swapped, &mut held), click);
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
