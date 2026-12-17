//! One machine-wide source of each kind, subscribed only for active wallpaper demand.
use lively_sysinfo::{
    CallbackSubscription, EventSource, GpuNameSelection, HardwareSampler, HardwareUsage,
    NetworkSelection, Source, audio, now_playing,
};
use serde_json::{Value, json};
use std::sync::{Arc, RwLock};
use tokio::sync::mpsc::UnboundedSender;
#[derive(Default)]
struct Targets {
    hardware: Vec<String>,
    audio: Vec<String>,
    track: Vec<String>,
}
type HardwareSubscription = CallbackSubscription<Result<HardwareUsage, String>>;
type AudioSubscription = CallbackSubscription<Result<[f64; 128], String>>;
type TrackSubscription = CallbackSubscription<Result<Option<now_playing::NowPlaying>, String>>;
pub struct Telemetry {
    hardware: Source<HardwareUsage>,
    audio: EventSource<Result<[f64; 128], String>>,
    track: EventSource<Result<Option<now_playing::NowPlaying>, String>>,
    hardware_subscription: Option<HardwareSubscription>,
    audio_subscription: Option<AudioSubscription>,
    track_subscription: Option<TrackSubscription>,
    targets: Arc<RwLock<Targets>>,
    sender: UnboundedSender<Value>,
}
impl Telemetry {
    pub fn new(settings: &lively_models::SettingsModel, sender: UnboundedSender<Value>) -> Self {
        let network = if settings
            .extra
            .get("HardwarePreferDefaultRoute")
            .and_then(Value::as_bool)
            == Some(true)
        {
            NetworkSelection::DefaultRoute
        } else {
            NetworkSelection::UpstreamFirst
        };
        let gpu = if settings
            .extra
            .get("HardwarePreferActiveGpu")
            .and_then(Value::as_bool)
            == Some(true)
        {
            GpuNameSelection::MostActivePhysical
        } else {
            GpuNameSelection::UpstreamFirst
        };
        Self {
            hardware: HardwareSampler::source_with_gpu_name(network, gpu),
            audio: audio::source(
                settings
                    .visualizer_audio_device_id
                    .clone()
                    .filter(|s| !s.is_empty()),
            ),
            track: now_playing::source(),
            hardware_subscription: None,
            audio_subscription: None,
            track_subscription: None,
            targets: Arc::new(RwLock::new(Targets::default())),
            sender,
        }
    }
    pub fn refresh(&mut self, wallpapers: &crate::wallpapers::Wallpapers) {
        self.refresh_many([wallpapers]);
    }
    pub fn refresh_many<'a>(
        &mut self,
        wallpapers: impl IntoIterator<Item = &'a crate::wallpapers::Wallpapers>,
    ) {
        let mut next = Targets::default();
        for (id, running) in wallpapers.into_iter().flat_map(|w| &w.running) {
            if running.ready && !running.paused {
                if running.hardware {
                    next.hardware.push(id.clone());
                }
                if running.audio {
                    next.audio.push(id.clone());
                }
                if running.now_playing {
                    next.track.push(id.clone());
                }
            }
        }
        let demand = (
            !next.hardware.is_empty(),
            !next.audio.is_empty(),
            !next.track.is_empty(),
        );
        if let Ok(mut targets) = self.targets.write() {
            *targets = next;
        }
        if !demand.0 {
            self.hardware_subscription = None;
        } else if self.hardware_subscription.is_none() {
            let targets = self.targets.clone();
            let sender = self.sender.clone();
            self.hardware_subscription =
                Some(self.hardware.subscribe_with(move |event| match event {
                    Ok(info) => {
                        if let Ok(targets) = targets.read() {
                            for id in &targets.hardware {
                                let _ = sender.send(json!({"id":id,"msg":{"Type":10,"Info":info}}));
                            }
                        }
                    }
                    Err(error) => tracing::warn!("hardware source: {error}"),
                }));
        }
        if !demand.1 {
            self.audio_subscription = None;
        } else if self.audio_subscription.is_none() {
            let targets = self.targets.clone();
            let sender = self.sender.clone();
            self.audio_subscription = Some(self.audio.subscribe_with(move |event| match event {
                Ok(frame) => {
                    if let Ok(targets) = targets.read() {
                        for id in &targets.audio {
                            let _ = sender.send(json!({"id":id,"audio":frame.as_slice()}));
                        }
                    }
                }
                Err(error) => tracing::warn!("audio source: {error}"),
            }));
        }
        if !demand.2 {
            self.track_subscription = None;
        } else if self.track_subscription.is_none() {
            let targets = self.targets.clone();
            let sender = self.sender.clone();
            self.track_subscription = Some(self.track.subscribe_with(move |event| match event {
                Ok(info) => {
                    if let Ok(targets) = targets.read() {
                        for id in &targets.track {
                            let _ = sender.send(json!({"id":id,"msg":{"Type":11,"Info":info}}));
                        }
                    }
                }
                Err(error) => tracing::warn!("now-playing source: {error}"),
            }));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::wallpapers::{Running, Wallpapers, WindowLayer};
    use std::{
        sync::atomic::{AtomicUsize, Ordering},
        time::{Duration, Instant},
    };
    #[test]
    // HW-01/HW-02, AV-01, NP-01: one subscription per source, only loaded unpaused demand.
    fn sources_have_shared_demand_and_stop_when_paused_or_closed() {
        let starts = Arc::new(AtomicUsize::new(0));
        let observed = starts.clone();
        let (sender, mut receiver) = tokio::sync::mpsc::unbounded_channel();
        let mut telemetry = Telemetry {
            hardware: Source::new(Duration::from_millis(2), move || {
                observed.fetch_add(1, Ordering::SeqCst);
                Ok(Box::new(|| Ok(HardwareUsage::default())))
            }),
            audio: EventSource::new(|_, emit| emit(Ok([0.; 128]))),
            track: EventSource::new(|_, emit| emit(Ok(None))),
            hardware_subscription: None,
            audio_subscription: None,
            track_subscription: None,
            targets: Arc::new(RwLock::new(Targets::default())),
            sender: sender.clone(),
        };
        let mut preview = Wallpapers::new(vec![], Box::new(WindowLayer), sender.clone());
        let mut wallpapers = Wallpapers::new(vec![], Box::new(WindowLayer), sender);
        for id in 1..=2 {
            wallpapers.running.insert(
                id.to_string(),
                Running {
                    backend: crate::plugins::Backend::Web,
                    pid: None,
                    volume: 100,
                    id: lively_desktop::contract::WallpaperId(id),
                    model: Default::default(),
                    display: Default::default(),
                    property: String::new(),
                    exited: false,
                    ready: false,
                    paused: false,
                    hardware: true,
                    audio: true,
                    now_playing: true,
                    window: None,
                    muted: false,
                    input: Default::default(),
                },
            );
        }
        telemetry.refresh(&wallpapers);
        assert_eq!(starts.load(Ordering::SeqCst), 0);
        assert!(telemetry.hardware_subscription.is_none());
        preview.running = wallpapers.running.split_off("2");
        preview.running.get_mut("2").unwrap().ready = true;
        // Preview-only demand starts the same one source used by ordinary wallpapers.
        telemetry.refresh_many([&wallpapers, &preview]);
        assert_eq!(telemetry.targets.read().unwrap().hardware, ["2"]);
        for running in wallpapers.running.values_mut() {
            running.ready = true;
        }
        telemetry.refresh_many([&wallpapers, &preview]);
        let deadline = Instant::now() + Duration::from_secs(2);
        let mut hardware_ids = std::collections::BTreeSet::new();
        while hardware_ids.len() < 2 {
            if let Ok(value) = receiver.try_recv()
                && value.pointer("/msg/Type").and_then(Value::as_i64) == Some(10)
            {
                hardware_ids.insert(value["id"].as_str().unwrap().to_owned());
            }
            assert!(
                Instant::now() < deadline,
                "missing shared hardware delivery"
            );
            std::thread::sleep(Duration::from_millis(1));
        }
        assert_eq!(starts.load(Ordering::SeqCst), 1);
        preview.running.get_mut("2").unwrap().paused = true;
        telemetry.refresh_many([&wallpapers, &preview]);
        assert_eq!(telemetry.targets.read().unwrap().hardware, ["1"]);
        for running in wallpapers.running.values_mut() {
            running.paused = true;
        }
        telemetry.refresh_many([&wallpapers, &preview]);
        assert!(
            telemetry.hardware_subscription.is_none()
                && telemetry.audio_subscription.is_none()
                && telemetry.track_subscription.is_none()
        );
        wallpapers.running.clear();
        preview.running.clear();
        telemetry.refresh_many([&wallpapers, &preview]);
        assert_eq!(starts.load(Ordering::SeqCst), 1);
    }
}
