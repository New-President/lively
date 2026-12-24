//! Drives lively-desktop's playback monitor. The rules are looked at when something happened
//! that can change them, at most once per `ProcessTimerInterval`, instead of all the time.
use lively_desktop::{
    contract::{PlaybackCommand, Target},
    events::WindowWatch,
    monitor::PlaybackMonitor,
    playback::Snapshot,
    session::{PowerNotifications, SessionNotifications},
};
use lively_models::{AppRules, ApplicationRulesModel, ProcessMonitorAlgorithm, SettingsModel};
use std::time::Instant;
use windows::Win32::{Foundation::HWND, UI::WindowsAndMessaging::*};
pub const TIMER: usize = 0x4c52;
/// Posted once when a window changed; see [`WindowWatch`].
const WINDOW_CHANGED: u32 = WM_APP + 5;
/// While nothing happens the rules are still looked at this often, in case Windows kept a
/// change to itself.
const QUIET_MS: u32 = 10_000;
/// How often the rules are looked at soon again while a window is still coming to the front.
const MOST_UNSETTLED: u32 = 10;

/// What the evaluation timer is set to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Timer {
    /// Something happened: look at the rules soon.
    Soon,
    /// Changes cannot be noticed: look every period.
    Always,
    /// Nothing happened since the last look, and a change will be told.
    Quiet,
}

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
    timer: Option<Timer>,
    evaluated: Option<Instant>,
    watch: Option<WindowWatch>,
    /// How often the window in front was not ready yet since the last change.
    unsettled: u32,
    /// Reported to come to the front, but not there yet. Windows reports it before the program
    /// has made it active, and not again when it has.
    coming: Option<HWND>,
    deferrer: Deferrer,
    _session: SessionNotifications,
    _power: Option<PowerNotifications>,
}
impl Playback {
    pub fn new(window: HWND, settings: &SettingsModel) -> anyhow::Result<Self> {
        let session = SessionNotifications::register(window)?;
        let power = PowerNotifications::register(window)
            .inspect_err(|error| tracing::warn!(%error, "cannot follow the battery saver"))
            .ok();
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
            timer: None,
            evaluated: None,
            watch: None,
            unsettled: 0,
            coming: None,
            deferrer: Deferrer::default(),
            _session: session,
            _power: power,
        })
    }
    pub fn rules(&mut self, rules: &[ApplicationRulesModel]) {
        self.monitor.set_app_rules(process_rules(rules));
        self.monitor.invalidate();
    }
    /// After every message of the core. `happened` unless the message was the evaluation timer
    /// or mouse movement: whatever it was, it may have changed what the rules say.
    pub fn reconcile(
        &mut self,
        active: bool,
        manual_pause: bool,
        happened: bool,
    ) -> anyhow::Result<()> {
        self.monitor.state.manual_pause = manual_pause;
        if self.deferrer.is_open() {
            // The timer comes back when the last deferral closes.
            return Ok(());
        }
        if !active {
            self.set_timer(None)
        } else if self.timer.is_none() || (happened && self.timer == Some(Timer::Quiet)) {
            self.set_timer(Some(Timer::Soon))
        } else {
            Ok(())
        }
    }
    /// Milliseconds until the timer fires, and how much later it may be.
    fn interval(&self, timer: Timer) -> (u32, u32) {
        match timer {
            // At once after a quiet time, but never more often than the setting says.
            Timer::Soon => (
                self.evaluated
                    .map_or(self.period, |last| {
                        let since = last.elapsed().as_millis().min(u128::from(u32::MAX));
                        self.period.saturating_sub(since as u32)
                    })
                    .max(self.period / 10),
                TIMERV_DEFAULT_COALESCING,
            ),
            Timer::Always => (self.period, TIMERV_DEFAULT_COALESCING),
            Timer::Quiet => (self.period.max(QUIET_MS), QUIET_MS / 5),
        }
    }
    fn set_timer(&mut self, timer: Option<Timer>) -> anyhow::Result<()> {
        if self.timer == timer {
            return Ok(());
        }
        if timer != Some(Timer::Quiet) {
            self.watch = None;
        }
        if timer == Some(Timer::Soon) {
            self.unsettled = 0;
        }
        // SAFETY: timer is owned by this main-thread guard and targets the live message window.
        unsafe {
            if self.timer.take().is_some() {
                KillTimer(Some(self.window), TIMER)?;
            }
            let Some(next) = timer else {
                return Ok(());
            };
            let (interval, tolerance) = self.interval(next);
            if SetCoalescableTimer(Some(self.window), TIMER, interval, None, tolerance) == 0 {
                return Err(std::io::Error::last_os_error().into());
            }
        }
        self.timer = timer;
        Ok(())
    }
    /// DISP-11, upstream `DeferPlayback`: stop the timer and unpause every wallpaper while the
    /// displays are being reconfigured. Pair with [`Self::end_deferral`], or use
    /// [`Self::deferred`], which closes on every path. A failure here leaves nothing open.
    pub fn defer(&mut self, wallpapers: &mut crate::wallpapers::Wallpapers) -> anyhow::Result<()> {
        let first = self.deferrer.begin(self.timer.is_some());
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
            self.set_timer(Some(Timer::Soon))?;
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
        // Listen first, so that nothing is missed while looking.
        self.watch = None;
        let watched = PlaybackMonitor::watched(settings);
        if self.timer.is_some() {
            self.watch = watched.and_then(|watched| {
                WindowWatch::register(self.window, WINDOW_CHANGED, watched)
                    .inspect_err(|error| tracing::debug!(%error, "cannot follow the windows"))
                    .ok()
            });
            self.set_timer(Some(if self.watch.is_some() {
                Timer::Quiet
            } else {
                Timer::Always
            }))?;
        }
        self.evaluated = Some(Instant::now());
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
        // SAFETY: a read-only query.
        let arrived = self.arrived(WindowWatch::take_reported_front(), unsafe {
            GetForegroundWindow()
        });
        self.settle(watched.is_none_or(|watched| {
            settings.process_monitor_algorithm != ProcessMonitorAlgorithm::foreground
                || (arrived && self.monitor.is_settled(settings, watched))
        }))
    }
    /// Whether the last window that was reported to come to the front is there.
    fn arrived(&mut self, reported: Option<HWND>, front: HWND) -> bool {
        self.coming = reported.or(self.coming).filter(|coming| *coming != front);
        self.coming.is_none()
    }
    /// Look again soon, for some time, if the window in front is not known yet.
    fn settle(&mut self, settled: bool) -> anyhow::Result<()> {
        if settled || self.timer != Some(Timer::Quiet) {
            return Ok(());
        }
        if self.unsettled == MOST_UNSETTLED {
            self.coming = None;
            return Ok(());
        }
        self.unsettled += 1;
        self.set_timer(Some(Timer::Always))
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
        if self.timer.is_some() {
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
        playback.reconcile(true, false, true).unwrap();
        assert_eq!(playback.timer, Some(Timer::Soon));
        playback.defer(&mut wallpapers).unwrap();
        assert_eq!(playback.timer, None);
        assert_eq!(playback.monitor.state.deferrals, 1);
        playback.reconcile(true, false, true).unwrap();
        assert_eq!(playback.timer, None, "reconcile must not restart it");
        assert_eq!(ticks(Duration::from_millis(300)), 0, "deferred core ticked");
        playback.end_deferral().unwrap();
        assert_eq!(playback.monitor.state.deferrals, 0);
        assert_eq!(playback.timer, Some(Timer::Soon));
        playback.reconcile(false, false, true).unwrap();
        playback.defer(&mut wallpapers).unwrap();
        playback.end_deferral().unwrap();
        assert_eq!(playback.timer, None, "an idle core stays idle");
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
        playback.reconcile(true, false, true).unwrap();
        assert_eq!(playback.timer, Some(Timer::Soon));

        // The body sees the deferral open, and an error leaves it closed.
        let failure = playback.deferred(
            &mut host,
            |host| host.wallpapers.as_mut(),
            |playback, _| {
                assert_eq!(playback.timer, None, "deferred while the body runs");
                assert_eq!(playback.monitor.state.deferrals, 1);
                Err::<(), _>(anyhow::anyhow!("display layout failed"))
            },
        );
        assert_eq!(failure.unwrap_err().to_string(), "display layout failed");
        assert_eq!(playback.monitor.state.deferrals, 0);
        assert!(!playback.deferrer.is_open());
        assert_eq!(playback.timer, Some(Timer::Soon), "evaluation came back");
        next_tick(); // the timer runs again

        // Success returns the value and closes the same way.
        let value = playback
            .deferred(&mut host, |h| h.wallpapers.as_mut(), |_, _| Ok(7))
            .unwrap();
        assert_eq!(value, 7);
        assert_eq!(playback.monitor.state.deferrals, 0);
        assert_eq!(playback.timer, Some(Timer::Soon));

        // Without wallpapers nothing is deferred and the timer is untouched.
        host.wallpapers = None;
        playback
            .deferred(
                &mut host,
                |host| host.wallpapers.as_mut(),
                |playback, _| {
                    assert_eq!(playback.timer, Some(Timer::Soon));
                    assert_eq!(playback.monitor.state.deferrals, 0);
                    Ok(())
                },
            )
            .unwrap();
        assert_eq!(playback.timer, Some(Timer::Soon));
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

    /// Windows' timers go by its clock ticks and may be this much early.
    const CLOCK: Duration = Duration::from_millis(32);

    /// Counts our WM_TIMER messages that arrive within `span`.
    fn ticks(span: Duration) -> usize {
        let end = Instant::now() + span;
        let mut count = 0;
        loop {
            let mut msg = MSG::default();
            // SAFETY: PeekMessageW only writes the local message of this thread's queue.
            while unsafe { PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE) }.as_bool() {
                if msg.message == WM_TIMER && msg.wParam.0 == TIMER {
                    count += 1;
                }
            }
            std::thread::sleep(Duration::from_millis(5));
            if Instant::now() >= end {
                return count;
            }
        }
    }

    /// Waits for our next WM_TIMER message, however long a busy computer takes.
    fn next_tick() -> Instant {
        let began = Instant::now();
        while ticks(Duration::ZERO) == 0 {
            assert!(began.elapsed() < Duration::from_secs(30), "no tick");
        }
        Instant::now()
    }

    fn no_wallpapers() -> crate::wallpapers::Wallpapers {
        let (web, _) = tokio::sync::mpsc::unbounded_channel();
        crate::wallpapers::Wallpapers::new(vec![], Box::new(NoLayer), web)
    }

    #[test]
    // PAUSE-01: the period comes from ProcessTimerInterval; no timer while idle or stopped.
    fn timer_period_follows_the_settings_and_only_runs_while_needed() {
        let window = MessageWindow::create(false).unwrap();
        // Fullscreen games are not reported by Windows, so this rule looks all the time.
        let mut settings = SettingsModel {
            process_timer_interval: 50,
            process_monitor_algorithm: lively_models::ProcessMonitorAlgorithm::gamemode,
            ..Default::default()
        };
        let mut wallpapers = no_wallpapers();
        let mut playback = Playback::new(window.handle(), &settings).unwrap();
        assert_eq!(SettingsModel::default().process_timer_interval, 500);
        playback.reconcile(false, false, true).unwrap();
        assert_eq!(playback.timer, None);
        assert_eq!(ticks(Duration::from_millis(300)), 0, "idle core ticked");
        playback.reconcile(true, false, true).unwrap();
        playback.tick(&settings, &mut wallpapers).unwrap();
        assert_eq!(playback.timer, Some(Timer::Always));
        assert_eq!(playback.interval(Timer::Always).0, 50);
        next_tick();
        next_tick(); // it goes on
        settings.process_timer_interval = 250;
        playback.reconcile(true, false, true).unwrap();
        assert_eq!(
            playback.period, 50,
            "the setting is read once, at the start"
        );
        drop(playback);
        let mut playback = Playback::new(window.handle(), &settings).unwrap();
        let began = Instant::now();
        playback.reconcile(true, false, true).unwrap();
        assert!(next_tick() - began >= Duration::from_millis(250) - CLOCK);
        playback.tick(&settings, &mut wallpapers).unwrap();
        assert_eq!(playback.interval(Timer::Always).0, 250);
        playback.reconcile(false, false, true).unwrap();
        assert_eq!(ticks(Duration::from_millis(400)), 0, "stopped core ticked");
        playback.reconcile(true, true, true).unwrap();
        assert!(playback.monitor.state.manual_pause);
    }

    #[test]
    // PAUSE-01: the rules that follow windows are looked at once after something happened and
    // then not again until the next thing happens, however often it does.
    fn the_rules_rest_until_something_happens() {
        let window = MessageWindow::create(false).unwrap();
        let settings = SettingsModel {
            process_timer_interval: 200,
            process_monitor_algorithm: lively_models::ProcessMonitorAlgorithm::foreground,
            ..Default::default()
        };
        let mut wallpapers = no_wallpapers();
        let mut playback = Playback::new(window.handle(), &settings).unwrap();
        playback.reconcile(true, false, true).unwrap();
        assert_eq!(playback.timer, Some(Timer::Soon));
        next_tick();
        // A test computer can have no window in front.
        for _ in 0..=MOST_UNSETTLED {
            playback.tick(&settings, &mut wallpapers).unwrap();
        }
        playback.reconcile(true, false, false).unwrap();
        assert_eq!(playback.timer, Some(Timer::Quiet));
        assert!(playback.watch.is_some());
        assert_eq!(ticks(Duration::from_millis(700)), 0, "nothing happened");
        // Many events within one period lead to one look, and not before the period is over.
        for _ in 0..50 {
            playback.reconcile(true, false, true).unwrap();
        }
        assert_eq!(playback.timer, Some(Timer::Soon));
        assert!(playback.watch.is_none(), "nothing more to listen for");
        assert_eq!(
            playback.interval(Timer::Soon).0,
            20,
            "after a rest it is quick"
        );
        next_tick();
        let looked = Instant::now();
        playback.tick(&settings, &mut wallpapers).unwrap();
        playback.reconcile(true, false, true).unwrap();
        assert!(
            next_tick() - looked >= Duration::from_millis(200) - CLOCK,
            "never more often"
        );
    }

    // PAUSE-01: Windows tells of a new window before its program has made it active.
    #[test]
    fn a_reported_window_is_waited_for_until_it_is_in_front() {
        let window = MessageWindow::create(false).unwrap();
        let mut playback = Playback::new(window.handle(), &SettingsModel::default()).unwrap();
        let [desktop, slow, other] = [1_isize, 2, 3].map(|handle| HWND(handle as _));
        assert!(playback.arrived(None, desktop));
        assert!(!playback.arrived(Some(slow), desktop), "still the old one");
        assert!(!playback.arrived(None, desktop), "remembered");
        assert!(playback.arrived(None, slow));
        assert!(
            playback.arrived(None, desktop),
            "forgotten once it was there"
        );
        assert!(!playback.arrived(Some(slow), desktop));
        assert!(playback.arrived(Some(other), other), "the last one counts");
        // One that never comes is given up.
        assert!(!playback.arrived(Some(slow), desktop));
        playback.unsettled = MOST_UNSETTLED;
        playback.timer = Some(Timer::Quiet);
        playback.settle(false).unwrap();
        assert!(playback.arrived(None, desktop));
    }

    #[test]
    fn a_window_that_is_not_active_yet_is_looked_for_again() {
        let window = MessageWindow::create(false).unwrap();
        let settings = SettingsModel::default();
        let mut playback = Playback::new(window.handle(), &settings).unwrap();
        for _ in 0..2 {
            playback.set_timer(Some(Timer::Soon)).unwrap();
            for _ in 0..MOST_UNSETTLED {
                playback.set_timer(Some(Timer::Quiet)).unwrap();
                playback.settle(false).unwrap();
                assert_eq!(playback.timer, Some(Timer::Always));
            }
            playback.set_timer(Some(Timer::Quiet)).unwrap();
            playback.settle(false).unwrap();
            assert_eq!(playback.timer, Some(Timer::Quiet), "not for ever");
        }
        playback.set_timer(Some(Timer::Soon)).unwrap();
        playback.set_timer(Some(Timer::Quiet)).unwrap();
        playback.settle(true).unwrap();
        assert_eq!(playback.timer, Some(Timer::Quiet));
    }
}
