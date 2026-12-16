//! Read-only snapshot collector. No process enumeration or desktop mutations.
use crate::{
    contract::PlaybackCommand,
    display,
    playback::{self, CommandChanges, DisplayState, Snapshot},
};
use lively_common::{
    platform,
    window::{CoverageGrid, WindowSnapshot},
};
use lively_models::*;
use windows::Win32::{
    Foundation::HWND,
    System::Power::*,
    UI::{Shell::*, WindowsAndMessaging::*},
};
/// Window rectangles of the last pass, so unchanged ticks skip the coverage work.
#[derive(Default)]
struct Coverage {
    /// `None` until computed, and again after `invalidate`. An empty list is a
    /// real observation: it must still clear what the displays showed before.
    previous: Option<Vec<(isize, Rectangle, bool)>>,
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
        if self.previous.as_ref() == Some(&next) {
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
            display.covered = if settings.process_monitor_algorithm == ProcessMonitorAlgorithm::grid
            {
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
    }
}
/// (on battery, battery saver on), as upstream's `PowerUtil` reads them.
fn power_flags(status: &SYSTEM_POWER_STATUS) -> (bool, bool) {
    (status.ACLineStatus == 0, status.SystemStatusFlag == 1)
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
    pub fn tick(
        &mut self,
        settings: &SettingsModel,
    ) -> Result<Vec<PlaybackCommand>, Box<dyn std::error::Error>> {
        platform::visible_top_level_windows(&mut self.handles)?;
        if let Some(rules) = &self.app_rules {
            self.rule_pids.clear();
            if !rules.is_empty() {
                if settings.process_monitor_algorithm == ProcessMonitorAlgorithm::foreground {
                    // SAFETY: Read-only foreground query; no handle ownership is transferred.
                    self.rule_pids
                        .push(platform::window_pid(unsafe { GetForegroundWindow() }));
                } else if settings.process_monitor_algorithm != ProcessMonitorAlgorithm::gamemode {
                    self.rule_pids
                        .extend(self.handles.iter().map(|h| platform::window_pid(*h)));
                }
            }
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
        let next: Vec<_> = self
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
                    windows::Win32::Graphics::Gdi::MonitorFromWindow(
                        HWND(handle as *mut _),
                        windows::Win32::Graphics::Gdi::MONITOR_DEFAULTTONEAREST,
                    )
                };
                monitor.0 as i64 == display.h_monitor.value
            },
        );
        // SAFETY: Foreground and power queries are read-only, with valid output storage.
        unsafe {
            let foreground = GetForegroundWindow();
            self.state.foreground_valid = platform::is_visible_top_level_window(foreground);
            self.state.foreground_desktop =
                lively_common::window::is_excluded_desktop_class(&platform::class_name(foreground));
            self.state.foreground_display = None;
            self.state.foreground_covered = false;
            if let Ok(r) = platform::window_rect(foreground) {
                self.state.foreground_display = self
                    .state
                    .displays
                    .iter()
                    .enumerate()
                    .max_by_key(|(_, d)| {
                        let b = d.display.bounds;
                        (r.right().min(b.right()) - i64::from(r.x.max(b.x))).max(0)
                            * (r.bottom().min(b.bottom()) - i64::from(r.y.max(b.y))).max(0)
                    })
                    .map(|(i, _)| i);
                if let Some(i) = self.state.foreground_display {
                    self.state.foreground_covered = IsZoomed(foreground).as_bool()
                        || lively_common::window::is_window_covering_target(
                            r,
                            self.state.displays[i].display.working_area,
                            0.95,
                        );
                }
            }
            let mut power = SYSTEM_POWER_STATUS::default();
            GetSystemPowerStatus(&mut power)?;
            (self.state.battery, self.state.power_saver) = power_flags(&power);
            self.state.remote = GetSystemMetrics(SM_REMOTESESSION) != 0;
            self.state.game_fullscreen =
                SHQueryUserNotificationState()? == QUNS_RUNNING_D3D_FULL_SCREEN;
        }
        Ok(self.changes.update(
            &self.state.displays,
            playback::evaluate(settings, &self.state),
        ))
    }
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
        let mut coverage = Coverage::default();
        let mut displays = [display(0), display(1000)];
        let settings = SettingsModel::default();
        let full = vec![(1, Rectangle::new(0, 0, 1000, 950), false)];
        coverage.refresh(&mut displays, &settings, full, on);
        assert!(displays[0].covered && displays[0].has_windows);
        assert!(!displays[1].covered && !displays[1].has_windows);
        coverage.previous = None;
        coverage.refresh(&mut displays, &settings, Vec::new(), on);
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
        let covered = |json: &str| {
            let settings: SettingsModel = lively_models::from_slice(json.as_bytes()).unwrap();
            let mut displays = [display(0)];
            Coverage::default().refresh(&mut displays, &settings, windows.clone(), on);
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
        // One tile spanning the whole display is touched by any window.
        assert!(covered(
            r#"{"ProcessMonitorAlgorithm":3,"ProcessMonitorGridTileSize":1000}"#
        ));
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
            assert_eq!(power_flags(&status), (on_battery, on_saver));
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
                let (battery, power_saver) = power_flags(&status);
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
