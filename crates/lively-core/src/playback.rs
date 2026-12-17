//! The sole recurring core timer drives lively-desktop's cheap-first playback monitor.
use lively_desktop::{
    contract::{PlaybackCommand, Target},
    monitor::PlaybackMonitor,
    session::SessionNotifications,
};
use lively_models::{ApplicationRulesModel, SettingsModel};
use windows::Win32::{Foundation::HWND, UI::WindowsAndMessaging::*};
pub const TIMER: usize = 0x4c52;
pub struct Playback {
    pub monitor: PlaybackMonitor,
    window: HWND,
    interval: Option<u32>,
    _session: SessionNotifications,
}
impl Playback {
    pub fn new(window: HWND) -> anyhow::Result<Self> {
        Ok(Self {
            monitor: PlaybackMonitor::new()?,
            window,
            interval: None,
            _session: SessionNotifications::register(window)?,
        })
    }
    pub fn rules(&mut self, rules: &[ApplicationRulesModel]) {
        self.monitor.set_app_rules(
            rules
                .iter()
                .filter_map(|r| r.app_name.as_ref().map(|name| (name.clone(), r.rule)))
                .collect(),
        );
        self.monitor.invalidate();
    }
    pub fn reconcile(
        &mut self,
        settings: &SettingsModel,
        active: bool,
        manual_pause: bool,
    ) -> anyhow::Result<()> {
        self.monitor.state.manual_pause = manual_pause;
        let interval = active.then_some(settings.process_timer_interval.max(1) as u32);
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
        let mut playback = Playback::new(window.handle()).unwrap();
        let mut settings = SettingsModel {
            process_timer_interval: 50,
            ..Default::default()
        };
        assert_eq!(SettingsModel::default().process_timer_interval, 500);
        playback.reconcile(&settings, false, false).unwrap();
        assert_eq!(playback.interval, None);
        assert_eq!(ticks(Duration::from_millis(300)), 0, "idle core ticked");
        playback.reconcile(&settings, true, false).unwrap();
        assert_eq!(playback.interval, Some(50));
        let fast = ticks(Duration::from_millis(1000));
        assert!((10..=21).contains(&fast), "{fast} ticks at 50 ms");
        settings.process_timer_interval = 250;
        playback.reconcile(&settings, true, false).unwrap();
        assert_eq!(playback.interval, Some(250));
        let slow = ticks(Duration::from_millis(1000));
        assert!((2..=5).contains(&slow), "{slow} ticks at 250 ms");
        playback.reconcile(&settings, false, false).unwrap();
        assert_eq!(ticks(Duration::from_millis(400)), 0, "stopped core ticked");
        playback.reconcile(&settings, true, true).unwrap();
        assert!(playback.monitor.state.manual_pause);
    }
}
