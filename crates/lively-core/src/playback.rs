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
