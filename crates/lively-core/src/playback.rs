//! The sole recurring core timer drives lively-desktop's cheap-first playback monitor.
use lively_desktop::{
    contract::{PlaybackCommand, Target},
    monitor::PlaybackMonitor,
    playback::Snapshot,
    session::SessionNotifications,
};
use lively_models::{AppRules, ApplicationRulesModel, SettingsModel};
use windows::Win32::{Foundation::HWND, UI::WindowsAndMessaging::*};
pub const TIMER: usize = 0x4c52;

pub fn session_changed(state: &mut Snapshot, reason: usize) {
    lively_desktop::session::apply_change(state, reason);
    // SessionSwitchReason.SessionUnlock in upstream's Suspend/Playback.cs.
    if reason == 8 {
        tracing::info!("Lockscreen Session ended!");
    }
}

/// PlaybackDeferrer: while any deferral is open the evaluation timer is stopped and the
/// wallpapers play; the last one to close brings the timer back if it was running.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Deferrer {
    open: usize,
    timer_was_running: bool,
}
impl Deferrer {
    /// A deferral opens. True when this is the first one, which stops the timer and plays.
    pub fn begin(&mut self, timer_running: bool) -> bool {
        self.open += 1;
        if self.open == 1 {
            self.timer_was_running = timer_running;
            true
        } else {
            false
        }
    }
    /// A deferral closes. True when the timer must start again.
    pub fn end(&mut self) -> bool {
        self.open = self.open.saturating_sub(1);
        self.open == 0 && std::mem::take(&mut self.timer_was_running)
    }
    pub fn is_open(&self) -> bool {
        self.open != 0
    }
}
pub struct Playback {
    pub monitor: PlaybackMonitor,
    window: HWND,
    period: u32,
    interval: Option<u32>,
    deferrer: Deferrer,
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
            deferrer: Deferrer::default(),
            _session: session,
        })
    }
    pub fn rules(&mut self, rules: &[ApplicationRulesModel]) {
        self.monitor.set_app_rules(process_rules(rules));
        self.monitor.invalidate();
    }
    pub fn reconcile(&mut self, active: bool, manual_pause: bool) -> anyhow::Result<()> {
        self.monitor.state.manual_pause = manual_pause;
        if self.deferrer.is_open() {
            // The timer comes back when the last deferral closes.
            return Ok(());
        }
        self.set_timer(active.then_some(self.period))
    }
    fn set_timer(&mut self, interval: Option<u32>) -> anyhow::Result<()> {
        if self.interval != interval {
            // SAFETY: timer is owned by this main-thread guard and targets the live message window.
            unsafe {
                if self.interval.is_some() {
                    KillTimer(Some(self.window), TIMER)?;
                }
                if let Some(interval) = interval
                    && SetTimer(Some(self.window), TIMER, interval, None) == 0
                {
                    self.interval = None;
                    return Err(std::io::Error::last_os_error().into());
                }
            }
            self.interval = interval;
        }
        Ok(())
    }
    /// DISP-11, upstream `DeferPlayback`: stop the timer and unpause every wallpaper while the
    /// displays are being reconfigured. Pair with [`Self::end_deferral`], or use
    /// [`Self::deferred`], which closes on every path. A failure here leaves nothing open.
    pub fn defer(&mut self, wallpapers: &mut crate::wallpapers::Wallpapers) -> anyhow::Result<()> {
        let first = self.deferrer.begin(self.interval.is_some());
        self.monitor.state.deferrals = self.monitor.state.deferrals.saturating_add(1);
        if first {
            let opened = self
                .set_timer(None)
                .and_then(|()| wallpapers.message("", "", serde_json::json!({"Type":8})));
            if let Err(error) = opened {
                if let Err(close) = self.end_deferral() {
                    tracing::warn!(%close, "cannot close a deferral that failed to open");
                }
                return Err(error);
            }
        }
        Ok(())
    }
    /// The matching close of [`Self::defer`]; pause evaluation resumes from fresh state.
    pub fn end_deferral(&mut self) -> anyhow::Result<()> {
        self.monitor.state.deferrals = self.monitor.state.deferrals.saturating_sub(1);
        self.monitor.invalidate();
        if self.deferrer.end() {
            self.set_timer(Some(self.period))?;
        }
        Ok(())
    }
    /// Upstream `using (playback.DeferPlayback()) { ... }`: runs `body` with a deferral open
    /// and closes it however `body` ends, so an error inside never leaves pause evaluation
    /// stopped. Without wallpapers there is nothing to play and nothing is deferred. The body's
    /// error wins over a failure to close.
    pub fn deferred<S, R>(
        &mut self,
        state: &mut S,
        wallpapers: impl for<'a> FnOnce(&'a mut S) -> Option<&'a mut crate::wallpapers::Wallpapers>,
        body: impl FnOnce(&mut Self, &mut S) -> anyhow::Result<R>,
    ) -> anyhow::Result<R> {
        let deferred = match wallpapers(state) {
            Some(wallpapers) => {
                self.defer(wallpapers)?;
                true
            }
            None => false,
        };
        let result = body(self, state);
        if !deferred {
            return result;
        }
        match (result, self.end_deferral()) {
            (Ok(value), Ok(())) => Ok(value),
            (Ok(_), Err(close)) => Err(close),
            (Err(error), Ok(())) => Err(error),
            (Err(error), Err(close)) => {
                tracing::warn!(%close, "cannot close the display deferral");
                Err(error)
            }
        }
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
    fn an_unlock_is_logged_without_a_wallpaper_reset() {
        let directory = tempfile::tempdir().unwrap();
        let log = lively_shell::logging::RunLog::open(directory.path(), "20260101_000000").unwrap();
        let mut state = Snapshot::default();
        tracing::dispatcher::with_default(&log.dispatch(), || {
            session_changed(&mut state, 7);
            assert!(state.locked);
            session_changed(&mut state, 8);
            assert!(!state.locked);
        });
        let text = std::fs::read_to_string(log.path()).unwrap();
        assert_eq!(text.lines().count(), 1, "{text}");
        assert!(text.contains("|INFO|lively_core::playback|Lockscreen Session ended!"));
    }

    #[test]
    // DISP-11: the deferral state machine; the timer returns only if it was running, and only
    // when the outermost deferral closes.
    fn deferral_stops_the_timer_and_restores_it_once() {
        let mut deferrer = Deferrer::default();
        assert!(!deferrer.is_open());
        assert!(deferrer.begin(true), "the first deferral stops and plays");
        assert!(!deferrer.begin(false), "a nested one does nothing more");
        assert!(deferrer.is_open());
        assert!(!deferrer.end(), "the inner close leaves the timer stopped");
        assert!(deferrer.end(), "the outer close restarts a running timer");
        assert!(!deferrer.is_open());
        assert!(deferrer.begin(false));
        assert!(!deferrer.end(), "a timer that was not running stays off");
        assert!(!deferrer.end(), "an unbalanced close changes nothing");
    }

    #[test]
    // DISP-11 through the production timer owner: defer stops the real timer, the end brings it
    // back, and while deferred `reconcile` keeps it off.
    fn deferral_gates_the_real_timer() {
        let window = MessageWindow::create(false).unwrap();
        let settings = SettingsModel {
            process_timer_interval: 50,
            ..Default::default()
        };
        let mut playback = Playback::new(window.handle(), &settings).unwrap();
        let (web, _web_rx) = tokio::sync::mpsc::unbounded_channel();
        let mut wallpapers = crate::wallpapers::Wallpapers::new(vec![], Box::new(NoLayer), web);
        playback.reconcile(true, false).unwrap();
        assert_eq!(playback.interval, Some(50));
        playback.defer(&mut wallpapers).unwrap();
        assert_eq!(playback.interval, None);
        assert_eq!(playback.monitor.state.deferrals, 1);
        playback.reconcile(true, false).unwrap();
        assert_eq!(playback.interval, None, "reconcile must not restart it");
        assert_eq!(ticks(Duration::from_millis(300)), 0, "deferred core ticked");
        playback.end_deferral().unwrap();
        assert_eq!(playback.monitor.state.deferrals, 0);
        assert_eq!(playback.interval, Some(50));
        playback.reconcile(false, false).unwrap();
        playback.defer(&mut wallpapers).unwrap();
        playback.end_deferral().unwrap();
        assert_eq!(playback.interval, None, "an idle core stays idle");
    }

    #[test]
    // DISP-11, the defect the earlier run left: an error inside the deferred body must still
    // close the deferral, or pause evaluation never comes back.
    fn deferred_closes_on_every_path() {
        struct Host {
            wallpapers: Option<crate::wallpapers::Wallpapers>,
        }
        let window = MessageWindow::create(false).unwrap();
        let settings = SettingsModel {
            process_timer_interval: 50,
            ..Default::default()
        };
        let mut playback = Playback::new(window.handle(), &settings).unwrap();
        let (web, _web_rx) = tokio::sync::mpsc::unbounded_channel();
        let mut host = Host {
            wallpapers: Some(crate::wallpapers::Wallpapers::new(
                vec![],
                Box::new(NoLayer),
                web,
            )),
        };
        playback.reconcile(true, false).unwrap();
        assert_eq!(playback.interval, Some(50));

        // The body sees the deferral open, and an error leaves it closed.
        let failure = playback.deferred(
            &mut host,
            |host| host.wallpapers.as_mut(),
            |playback, _| {
                assert_eq!(playback.interval, None, "deferred while the body runs");
                assert_eq!(playback.monitor.state.deferrals, 1);
                Err::<(), _>(anyhow::anyhow!("display layout failed"))
            },
        );
        assert_eq!(failure.unwrap_err().to_string(), "display layout failed");
        assert_eq!(playback.monitor.state.deferrals, 0);
        assert!(!playback.deferrer.is_open());
        assert_eq!(playback.interval, Some(50), "evaluation came back");
        assert!(
            ticks(Duration::from_millis(300)) > 0,
            "the timer runs again"
        );

        // Success returns the value and closes the same way.
        let value = playback
            .deferred(&mut host, |h| h.wallpapers.as_mut(), |_, _| Ok(7))
            .unwrap();
        assert_eq!(value, 7);
        assert_eq!(playback.monitor.state.deferrals, 0);
        assert_eq!(playback.interval, Some(50));

        // Without wallpapers nothing is deferred and the timer is untouched.
        host.wallpapers = None;
        playback
            .deferred(
                &mut host,
                |host| host.wallpapers.as_mut(),
                |playback, _| {
                    assert_eq!(playback.interval, Some(50));
                    assert_eq!(playback.monitor.state.deferrals, 0);
                    Ok(())
                },
            )
            .unwrap();
        assert_eq!(playback.interval, Some(50));
    }

    struct NoLayer;
    impl lively_desktop::contract::DesktopLayer for NoLayer {
        fn attach(
            &mut self,
            _: lively_desktop::contract::WallpaperSurface,
            _: lively_models::WallpaperArrangement,
        ) -> Result<(), lively_desktop::contract::LayerError> {
            Ok(())
        }
        fn detach(&mut self, _: lively_desktop::contract::WallpaperId) {}
        fn relayout(
            &mut self,
            _: lively_models::WallpaperArrangement,
        ) -> Result<(), lively_desktop::contract::LayerError> {
            Ok(())
        }
    }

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

    #[test]
    // APPR-03: the rules the core hands the monitor (`process_rules`) make `ignore` and `kill`
    // do nothing, and the last rule for a program wins, as `IsPauseRuleApp` does.
    fn ignore_and_kill_rules_never_pause() {
        let rule = |name: &str, rule| ApplicationRulesModel {
            app_name: Some(name.into()),
            rule,
            ..Default::default()
        };
        let paused = |rules: &[ApplicationRulesModel]| {
            let mut cache = lively_desktop::playback::ProcessNameCache::default();
            cache.matches(7, &process_rules(rules), |_| Some("Fixture".into()))
        };
        assert!(paused(&[rule("fixture", AppRules::pause)]));
        assert!(!paused(&[rule("fixture", AppRules::ignore)]));
        assert!(!paused(&[rule("fixture", AppRules::kill)]));
        assert!(!paused(&[rule("other", AppRules::pause)]));
        assert!(!paused(&[
            rule("fixture", AppRules::pause),
            rule("FIXTURE", AppRules::kill),
        ]));
        assert!(paused(&[
            rule("fixture", AppRules::kill),
            rule("fixture", AppRules::pause),
        ]));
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
