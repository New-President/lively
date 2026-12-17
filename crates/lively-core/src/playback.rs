//! The sole recurring core timer drives lively-desktop's cheap-first playback monitor.
use lively_desktop::{
    contract::{PlaybackCommand, Target},
    monitor::PlaybackMonitor,
    session::SessionNotifications,
};
use lively_models::{AppRules, ApplicationRulesModel, SettingsModel};
use windows::Win32::{Foundation::HWND, UI::WindowsAndMessaging::*};
pub const TIMER: usize = 0x4c52;
pub struct Playback {
    pub monitor: PlaybackMonitor,
    window: HWND,
    period: u32,
    interval: Option<u32>,
    _session: SessionNotifications,
}
impl Playback {
    pub fn new(window: HWND, settings: &SettingsModel) -> anyhow::Result<Self> {
        let session = SessionNotifications::register(window)?;
        let mut monitor = PlaybackMonitor::new()?;
        if !monitor.state.locked {
            // SAFETY: queries a borrowed HWND without changing focus.
            let foreground = unsafe { GetForegroundWindow() };
            let pid = lively_common::platform::window_pid(foreground);
            monitor.state.locked = lively_common::platform::system::application_from_pid(pid)
                .ok()
                .and_then(|app| app.app_path)
                .is_some_and(|path| is_lock_app(std::path::Path::new(&path)));
        }
        Ok(Self {
            monitor,
            window,
            period: settings.process_timer_interval.max(1) as u32,
            interval: None,
            _session: session,
        })
    }
    pub fn rules(&mut self, rules: &[ApplicationRulesModel]) {
        self.monitor.set_app_rules(process_rules(rules));
        self.monitor.invalidate();
    }
    pub fn reconcile(&mut self, active: bool, manual_pause: bool) -> anyhow::Result<()> {
        self.monitor.state.manual_pause = manual_pause;
        let interval = active.then_some(self.period);
        if self.interval != interval {
            // SAFETY: timer is owned by this main-thread guard and targets the live message window.
            unsafe {
                if self.interval.is_some() {
                    KillTimer(Some(self.window), TIMER)?;
                }
                if let Some(interval) = interval
                    && SetTimer(Some(self.window), TIMER, interval, None) == 0
                {
                    return Err(std::io::Error::last_os_error().into());
                }
            }
            self.interval = interval;
        }
        Ok(())
    }
    pub fn tick(
        &mut self,
        settings: &SettingsModel,
        wallpapers: &mut crate::wallpapers::Wallpapers,
    ) -> anyhow::Result<()> {
        for command in self
            .monitor
            .tick(settings)
            .map_err(|e| anyhow::anyhow!(e.to_string()))?
        {
            let (target, message) = match command {
                PlaybackCommand::Pause(target) => (target, serde_json::json!({"Type":7})),
                PlaybackCommand::Play(target) => (target, serde_json::json!({"Type":8})),
                PlaybackCommand::Volume(target, volume) => {
                    (target, serde_json::json!({"Type":9,"Volume":volume}))
                }
            };
            let monitor = match &target {
                Target::All => "",
                Target::Display(display) => display
                    .device_id
                    .as_deref()
                    .ok_or_else(|| anyhow::anyhow!("playback target has no device id"))?,
            };
            wallpapers.message(monitor, "", message)?;
        }
        Ok(())
    }
}

fn is_lock_app(executable: &std::path::Path) -> bool {
    executable
        .file_stem()
        .and_then(std::ffi::OsStr::to_str)
        .is_some_and(|name| name.eq_ignore_ascii_case("LockApp"))
}

fn process_rules(rules: &[ApplicationRulesModel]) -> Vec<(String, AppRules)> {
    rules
        .iter()
        .filter_map(|rule| rule.app_name.as_ref().map(|name| (name.clone(), rule.rule)))
        .collect()
}
impl Drop for Playback {
    fn drop(&mut self) {
        if self.interval.is_some() {
            // SAFETY: balances this guard's timer registration on its creating thread.
            unsafe {
                let _ = KillTimer(Some(self.window), TIMER);
            }
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::message_window::MessageWindow;
    use std::time::{Duration, Instant};

    #[test]
    fn foreground_lock_app_is_recognized_by_process_name() {
        use std::path::Path;
        for (path, locked) in [
            (r"C:\Windows\SystemApps\LockApp.exe", true),
            ("LOCKAPP.EXE", true),
            ("LockAppHelper.exe", false),
            (r"C:\LockApp\Editor.exe", false),
            ("", false),
        ] {
            assert_eq!(is_lock_app(Path::new(path)), locked, "{path}");
        }
    }

    #[test]
    fn matching_process_rule_pauses_all_displays_in_window_algorithms() {
        use lively_desktop::playback::{DisplayState, ProcessNameCache, Snapshot, evaluate};
        use lively_models::{DisplayMonitor, DisplayPause, ProcessMonitorAlgorithm};

        let rules = process_rules(&[ApplicationRulesModel {
            app_name: Some("fixture".into()),
            rule: AppRules::pause,
            ..Default::default()
        }]);
        let mut cache = ProcessNameCache::default();
        for algorithm in [
            ProcessMonitorAlgorithm::foreground,
            ProcessMonitorAlgorithm::all,
            ProcessMonitorAlgorithm::grid,
        ] {
            let settings = SettingsModel {
                process_monitor_algorithm: algorithm,
                display_pause_settings: DisplayPause::perdisplay,
                app_focus_pause: AppRules::ignore,
                app_fullscreen_pause: AppRules::ignore,
                ..Default::default()
            };
            let mut snapshot = Snapshot {
                displays: ["a", "b"]
                    .into_iter()
                    .map(|id| DisplayState {
                        display: DisplayMonitor {
                            device_id: Some(id.into()),
                            ..Default::default()
                        },
                        ..Default::default()
                    })
                    .collect(),
                app_pause: cache.matches(7, &rules, |_| Some("FIXTURE".into())),
                ..Default::default()
            };
            assert_eq!(
                evaluate(&settings, &snapshot),
                [PlaybackCommand::Pause(Target::All)]
            );
            snapshot.app_pause = cache.matches(8, &rules, |_| Some("other".into()));
            assert!(
                !evaluate(&settings, &snapshot)
                    .iter()
                    .any(|command| matches!(command, PlaybackCommand::Pause(_)))
            );
        }
    }

    /// Counts our WM_TIMER messages that arrive within `span`.
    fn ticks(span: Duration) -> usize {
        let end = Instant::now() + span;
        let mut count = 0;
        while Instant::now() < end {
            let mut msg = MSG::default();
            // SAFETY: PeekMessageW only writes the local message of this thread's queue.
            while unsafe { PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE) }.as_bool() {
                if msg.message == WM_TIMER && msg.wParam.0 == TIMER {
                    count += 1;
                }
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        count
    }

    #[test]
    // PAUSE-01: the period comes from ProcessTimerInterval; no timer while idle or stopped.
    fn timer_period_follows_the_settings_and_only_runs_while_needed() {
        let window = MessageWindow::create(false).unwrap();
        let mut settings = SettingsModel {
            process_timer_interval: 50,
            ..Default::default()
        };
        let mut playback = Playback::new(window.handle(), &settings).unwrap();
        assert_eq!(SettingsModel::default().process_timer_interval, 500);
        playback.reconcile(false, false).unwrap();
        assert_eq!(playback.interval, None);
        assert_eq!(ticks(Duration::from_millis(300)), 0, "idle core ticked");
        playback.reconcile(true, false).unwrap();
        assert_eq!(playback.interval, Some(50));
        let fast = ticks(Duration::from_millis(1000));
        assert!((10..=21).contains(&fast), "{fast} ticks at 50 ms");
        settings.process_timer_interval = 250;
        playback.reconcile(true, false).unwrap();
        assert_eq!(playback.interval, Some(50));
        drop(playback);
        let mut playback = Playback::new(window.handle(), &settings).unwrap();
        playback.reconcile(true, false).unwrap();
        assert_eq!(playback.interval, Some(250));
        let slow = ticks(Duration::from_millis(1000));
        assert!((2..=5).contains(&slow), "{slow} ticks at 250 ms");
        playback.reconcile(false, false).unwrap();
        assert_eq!(ticks(Duration::from_millis(400)), 0, "stopped core ticked");
        playback.reconcile(true, true).unwrap();
        assert!(playback.monitor.state.manual_pause);
    }
}
