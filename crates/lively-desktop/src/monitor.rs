//! Read-only snapshot collector. No process enumeration or desktop mutations.
use crate::{
    contract::PlaybackCommand,
    display,
    events::Watched,
    playback::{self, CommandChanges, DisplayState, Snapshot},
};
use lively_common::{
    platform,
    window::{CoverageGrid, WindowSnapshot},
};
use lively_models::*;
use windows::Win32::{
    Foundation::HWND,
    Graphics::Gdi::{MONITOR_DEFAULTTONEAREST, MonitorFromWindow},
    System::Power::*,
    UI::{Shell::*, WindowsAndMessaging::*},
};
/// Window rectangles of the last pass, so unchanged ticks skip the coverage work.
#[derive(Default)]
struct Coverage {
    /// `None` until computed, and again after `invalidate`. An empty list is a
    /// real observation: it must still clear what the displays showed before.
    previous: Option<Vec<(isize, Rectangle, bool)>>,
    grid_settings: Option<(i32, u64)>,
    grid: CoverageGrid,
}
impl Coverage {
    fn refresh(
        &mut self,
        displays: &mut [DisplayState],
        settings: &SettingsModel,
        next: Vec<(isize, Rectangle, bool)>,
        on_display: impl Fn(isize, &DisplayMonitor) -> bool,
    ) {
        let grid_settings = (settings.process_monitor_algorithm == ProcessMonitorAlgorithm::grid)
            .then_some((
                settings.process_monitor_grid_tile_size,
                settings
                    .process_monitor_grid_tile_coverage_threshold
                    .to_bits(),
            ));
        if self.previous.as_ref() == Some(&next) && self.grid_settings == grid_settings {
            return;
        }
        for display in displays {
            let windows: Vec<_> = next
                .iter()
                .filter(|(handle, _, _)| on_display(*handle, &display.display))
                .map(|(_, bounds, maximized)| WindowSnapshot {
                    bounds: *bounds,
                    maximized: *maximized,
                })
                .collect();
            display.has_windows = !windows.is_empty();
            display.covered = if grid_settings.is_some() {
                self.grid.is_display_covered_by_window_grid(
                    &windows,
                    display.display.working_area,
                    settings.process_monitor_grid_tile_size,
                    settings.process_monitor_grid_tile_coverage_threshold,
                )
            } else {
                lively_common::window::is_display_covered_by_any_window(
                    &windows,
                    display.display.working_area,
                    0.95,
                )
            };
        }
        self.previous = Some(next);
        self.grid_settings = grid_settings;
    }
}
/// (on battery, battery saver on), as upstream's `PowerUtil` reads them
/// (`GetACPowerStatus`, `GetBatterySaverStatus`). A failed query counts as AC
/// power with battery saver off.
fn power_flags(status: Option<&SYSTEM_POWER_STATUS>) -> (bool, bool) {
    (
        platform::system::is_on_battery_status(status.copied()),
        status.is_some_and(|status| status.SystemStatusFlag == 1),
    )
}
pub struct PlaybackMonitor {
    pub state: Snapshot,
    handles: Vec<HWND>,
    coverage: Coverage,
    changes: CommandChanges,
    app_rules: Option<Vec<(String, AppRules)>>,
    process_names: playback::ProcessNameCache,
    rule_pids: Vec<u32>,
}
impl PlaybackMonitor {
    pub fn new() -> windows::core::Result<Self> {
        let displays = display::enumerate()?
            .into_iter()
            .map(|d| DisplayState {
                display: d.monitor,
                ..Default::default()
            })
            .collect();
        Ok(Self {
            state: Snapshot {
                displays,
                locked: crate::session::is_locked()?,
                ..Default::default()
            },
            handles: Vec::new(),
            coverage: Coverage::default(),
            changes: CommandChanges::default(),
            app_rules: None,
            process_names: Default::default(),
            rule_pids: Vec::new(),
        })
    }
    /// The core supplies lock, remote, per-app and screensaver state through
    /// `state`; invalidate after settings changes or when adding wallpapers.
    pub fn invalidate(&mut self) {
        self.coverage.previous = None;
        self.changes.reset();
    }
    /// Enable native per-app evaluation. Without this call the core can supply
    /// state.app_pause itself. Empty rules disable native app pauses immediately.
    pub fn set_app_rules(&mut self, rules: Vec<(String, AppRules)>) {
        self.app_rules = Some(rules);
        self.state.app_pause = false;
    }
    /// The windows that can change what the next pass finds. `None` for exclusive fullscreen
    /// games, which Windows does not report: only looking again finds them.
    pub fn watched(settings: &SettingsModel) -> Option<Watched> {
        match settings.process_monitor_algorithm {
            ProcessMonitorAlgorithm::foreground => {
                // SAFETY: Read-only query; no handle ownership is transferred.
                let window = unsafe { GetForegroundWindow() };
                let pid = platform::window_pid(window);
                Some(
                    if pid == 0
                        || lively_common::window::is_excluded_desktop_class(&platform::class_name(
                            window,
                        ))
                    {
                        Watched::Foreground
                    } else {
                        Watched::Process(pid)
                    },
                )
            }
            ProcessMonitorAlgorithm::all | ProcessMonitorAlgorithm::grid => Some(Watched::All),
            _ => None,
        }
    }
    /// Whether `watched` still names the window in front. Windows reports a window that another
    /// program brings to the front before that window's own program has made it active. Until
    /// then there is none in front, and Windows does not report again when there is.
    pub fn is_settled(settings: &SettingsModel, watched: Watched) -> bool {
        settings.process_monitor_algorithm != ProcessMonitorAlgorithm::foreground
            // SAFETY: Read-only query; no handle ownership is transferred.
            || (!unsafe { GetForegroundWindow() }.is_invalid()
                && Self::watched(settings) == Some(watched))
    }
    pub fn tick(
        &mut self,
        settings: &SettingsModel,
    ) -> Result<Vec<PlaybackCommand>, Box<dyn std::error::Error>> {
        let algorithm = settings.process_monitor_algorithm;
        let visible_windows = matches!(
            algorithm,
            ProcessMonitorAlgorithm::all | ProcessMonitorAlgorithm::grid
        );
        if visible_windows {
            platform::visible_top_level_windows(&mut self.handles)?;
        }
        let foreground = if algorithm == ProcessMonitorAlgorithm::foreground {
            // SAFETY: Read-only query; no handle ownership is transferred.
            unsafe { GetForegroundWindow() }
        } else {
            HWND::default()
        };
        if let Some(rules) = &self.app_rules {
            self.rule_pids.clear();
            if !rules.is_empty() {
                if algorithm == ProcessMonitorAlgorithm::foreground {
                    self.rule_pids.push(platform::window_pid(foreground));
                } else if visible_windows {
                    self.rule_pids
                        .extend(self.handles.iter().map(|h| platform::window_pid(*h)));
                }
            }
            self.rule_pids.retain(|pid| *pid != 0);
            self.rule_pids.sort_unstable();
            self.rule_pids.dedup();
            self.process_names.retain(&self.rule_pids);
            self.state.app_pause = self.rule_pids.iter().any(|pid| {
                self.process_names.matches(*pid, rules, |pid| {
                    let app = platform::system::application_from_pid(pid).ok()?;
                    std::path::Path::new(app.app_path.as_deref()?)
                        .file_stem()
                        .map(|s| s.to_string_lossy().into_owned())
                })
            });
        }
        if visible_windows {
            let next = self
                .handles
                .iter()
                .filter_map(|h| {
                    platform::window_rect(*h).ok().map(|r| {
                        // SAFETY: Read-only query on a borrowed enumerated HWND.
                        (h.0 as isize, r, unsafe { IsZoomed(*h).as_bool() })
                    })
                })
                .collect();
            self.coverage.refresh(
                &mut self.state.displays,
                settings,
                next,
                |handle, display| {
                    // SAFETY: Read-only monitor query on a borrowed window; no ownership transfer.
                    let monitor = unsafe {
                        MonitorFromWindow(HWND(handle as *mut _), MONITOR_DEFAULTTONEAREST)
                    };
                    monitor.0 as i64 == display.h_monitor.value
                },
            );
        }
        if algorithm == ProcessMonitorAlgorithm::foreground {
            self.state.foreground_valid = platform::is_visible_top_level_window(foreground);
            self.state.foreground_desktop =
                lively_common::window::is_excluded_desktop_class(&platform::class_name(foreground));
            self.state.foreground_display = None;
            self.state.foreground_covered = false;
            if self.state.foreground_valid && !self.state.foreground_desktop {
                // SAFETY: Read-only monitor query on a borrowed foreground HWND.
                let monitor = unsafe { MonitorFromWindow(foreground, MONITOR_DEFAULTTONEAREST) };
                self.state.foreground_display = self
                    .state
                    .displays
                    .iter()
                    .position(|display| display.display.h_monitor.value == monitor.0 as i64)
                    .or_else(|| {
                        self.state
                            .displays
                            .iter()
                            .position(|display| display.display.is_primary)
                    });
                if let Some(i) = self.state.foreground_display {
                    // SAFETY: Read-only query on the borrowed foreground HWND.
                    self.state.foreground_covered = unsafe { IsZoomed(foreground).as_bool() }
                        || platform::window_rect(foreground).is_ok_and(|rect| {
                            lively_common::window::is_window_covering_target(
                                rect,
                                self.state.displays[i].display.working_area,
                                0.95,
                            )
                        });
                }
            }
        }
        let power = platform::system::power_status().ok();
        // SAFETY: SM_REMOTESESSION is a scalar, read-only query and transfers no handles.
        self.state.remote = unsafe { GetSystemMetrics(SM_REMOTESESSION) } != 0;
        (self.state.battery, self.state.power_saver) = power_flags(power.as_ref());
        self.state.game_fullscreen = algorithm == ProcessMonitorAlgorithm::gamemode
            // SAFETY: Read-only system query with no borrowed storage.
            && game_fullscreen(unsafe { SHQueryUserNotificationState() });
        Ok(self.changes.update(
            &self.state.displays,
            playback::evaluate(settings, &self.state),
        ))
    }
}

fn game_fullscreen(state: windows::core::Result<QUERY_USER_NOTIFICATION_STATE>) -> bool {
    state.is_ok_and(|state| state == QUNS_RUNNING_D3D_FULL_SCREEN)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::contract::{PlaybackCommand, Target};

    fn display(x: i32) -> DisplayState {
        DisplayState {
            display: DisplayMonitor {
                device_id: Some(x.to_string()),
                bounds: Rectangle::new(x, 0, 1000, 1000),
                working_area: Rectangle::new(x, 0, 1000, 950),
                ..Default::default()
            },
            ..Default::default()
        }
    }
    fn on(handle: isize, display: &DisplayMonitor) -> bool {
        (handle < 100) == (display.bounds.x == 0)
    }

    #[test]
    // PAUSE-17, PAUSE-23: a pass with no windows after invalidation must not keep
    // the previous coverage.
    fn invalidated_coverage_is_recomputed_even_without_windows() {
        // Creating a monitor only reads the display list.
        let mut monitor = PlaybackMonitor::new().unwrap();
        let mut displays = [display(0), display(1000)];
        let settings = SettingsModel::default();
        let full = vec![(1, Rectangle::new(0, 0, 1000, 950), false)];
        monitor
            .coverage
            .refresh(&mut displays, &settings, full.clone(), on);
        assert!(displays[0].covered && displays[0].has_windows);
        assert!(!displays[1].covered && !displays[1].has_windows);
        // The same windows are evaluated again after invalidation.
        displays[0].covered = false;
        monitor.invalidate();
        monitor.coverage.refresh(&mut displays, &settings, full, on);
        assert!(displays[0].covered);
        monitor.invalidate();
        monitor
            .coverage
            .refresh(&mut displays, &settings, Vec::new(), on);
        assert!(!displays[0].covered && !displays[0].has_windows);
    }

    #[test]
    // PAUSE-09, PAUSE-19: the grid settings come from the settings file and only
    // the grid algorithm uses them.
    fn grid_settings_and_algorithm_choose_the_coverage_check() {
        // Two windows that together cover 90% of the 1000x950 working area.
        let windows = vec![
            (1, Rectangle::new(0, 0, 500, 950), false),
            (2, Rectangle::new(500, 0, 400, 950), false),
        ];
        let mut coverage = Coverage::default();
        let mut displays = [display(0)];
        let mut covered = |json: &str| {
            let settings: SettingsModel = lively_models::from_slice(json.as_bytes()).unwrap();
            coverage.refresh(&mut displays, &settings, windows.clone(), on);
            displays[0].covered
        };
        // 1 = all, 3 = grid (2 is gamemode). Defaults: 50 px tiles, 5% allowed uncovered.
        assert!(!covered(
            r#"{"ProcessMonitorAlgorithm":1,"ProcessMonitorGridTileCoverageThreshold":0.2}"#
        ));
        assert!(!covered(r#"{"ProcessMonitorAlgorithm":2}"#));
        assert!(covered(
            r#"{"ProcessMonitorAlgorithm":3,"ProcessMonitorGridTileCoverageThreshold":0.2}"#
        ));
        assert!(!covered(r#"{"ProcessMonitorAlgorithm":3}"#));
        // One tile spanning the whole display is touched by any window.
        assert!(covered(
            r#"{"ProcessMonitorAlgorithm":3,"ProcessMonitorGridTileSize":1000}"#
        ));
        assert!(!covered(r#"{"ProcessMonitorAlgorithm":1}"#));
    }

    #[test]
    fn game_notification_state_requires_exclusive_d3d() {
        for state in [
            QUNS_NOT_PRESENT,
            QUNS_BUSY,
            QUNS_RUNNING_D3D_FULL_SCREEN,
            QUNS_PRESENTATION_MODE,
            QUNS_ACCEPTS_NOTIFICATIONS,
            QUNS_QUIET_TIME,
            QUNS_APP,
        ] {
            assert_eq!(
                game_fullscreen(Ok(state)),
                state == QUNS_RUNNING_D3D_FULL_SCREEN
            );
        }
        assert!(!game_fullscreen(Err(windows::core::Error::from(
            windows::Win32::Foundation::E_FAIL
        ))));
    }

    #[test]
    // PAUSE-07: upstream `GetACPowerStatus` returns Online when the query fails, and
    // does not look at `BatteryFlag`, so AC offline with no system battery is battery.
    fn failed_power_query_is_ac_and_battery_flag_is_ignored() {
        assert_eq!(power_flags(None), (false, false));
        let no_battery = SYSTEM_POWER_STATUS {
            ACLineStatus: 0,
            BatteryFlag: 128,
            ..Default::default()
        };
        assert_eq!(power_flags(Some(&no_battery)), (true, false));
        assert!(platform::system::is_on_battery_status(Some(no_battery)));
        let settings = SettingsModel {
            battery_pause: AppRules::pause,
            ..Default::default()
        };
        let (battery, power_saver) = power_flags(Some(&no_battery));
        let state = Snapshot {
            battery,
            power_saver,
            ..Default::default()
        };
        assert!(
            playback::evaluate(&settings, &state).contains(&PlaybackCommand::Pause(Target::All))
        );
    }

    #[test]
    // PAUSE-07, PAUSE-08: fake power status through to the playback decision.
    fn fake_power_status_pauses_as_configured() {
        for (line, saver, on_battery, on_saver) in [
            (1, 0, false, false),
            (0, 0, true, false),
            (1, 1, false, true),
            (255, 0, false, false),
        ] {
            let status = SYSTEM_POWER_STATUS {
                ACLineStatus: line,
                SystemStatusFlag: saver,
                ..Default::default()
            };
            assert_eq!(power_flags(Some(&status)), (on_battery, on_saver));
            for (battery_rule, saver_rule) in [
                (AppRules::pause, AppRules::ignore),
                (AppRules::ignore, AppRules::pause),
                (AppRules::ignore, AppRules::ignore),
            ] {
                let settings = SettingsModel {
                    battery_pause: battery_rule,
                    power_save_mode_pause: saver_rule,
                    ..Default::default()
                };
                let (battery, power_saver) = power_flags(Some(&status));
                let state = Snapshot {
                    battery,
                    power_saver,
                    ..Default::default()
                };
                let paused = playback::evaluate(&settings, &state)
                    .contains(&PlaybackCommand::Pause(Target::All));
                assert_eq!(
                    paused,
                    (on_battery && battery_rule == AppRules::pause)
                        || (on_saver && saver_rule == AppRules::pause)
                );
            }
        }
    }
}
