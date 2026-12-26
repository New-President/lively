//! One machine-wide source of each kind, subscribed only for active wallpaper demand.
use lively_sysinfo::{
    CallbackSubscription, EventSource, HardwareSampler, HardwareUsage, Source, audio, now_playing,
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
impl Targets {
    fn matches(&self, hardware: &[&str], audio: &[&str], track: &[&str]) -> bool {
        let same = |have: &[String], want: &[&str]| {
            have.len() == want.len() && have.iter().zip(want).all(|(a, b)| a == b)
        };
        same(&self.hardware, hardware) && same(&self.audio, audio) && same(&self.track, track)
    }
}
type HardwareSubscription = CallbackSubscription<Result<HardwareUsage, String>>;
type AudioSubscription = CallbackSubscription<Result<[f64; 128], String>>;
type TrackSubscription = CallbackSubscription<Result<Option<now_playing::NowPlaying>, String>>;
/// The chosen visualiser device; `None` is the default output.
fn audio_device(settings: &lively_models::SettingsModel) -> Option<String> {
    settings
        .visualizer_audio_device_id
        .clone()
        .filter(|id| !id.is_empty())
}
pub struct Telemetry {
    hardware: Source<HardwareUsage>,
    audio: EventSource<Result<[f64; 128], String>>,
    audio_device: Option<String>,
    track: EventSource<Result<Option<now_playing::NowPlaying>, String>>,
    hardware_subscription: Option<HardwareSubscription>,
    audio_subscription: Option<AudioSubscription>,
    track_subscription: Option<TrackSubscription>,
    targets: Arc<RwLock<Targets>>,
    sender: UnboundedSender<Value>,
}
impl Telemetry {
    pub fn new(settings: &lively_models::SettingsModel, sender: UnboundedSender<Value>) -> Self {
        let audio_device = audio_device(settings);
        Self {
            hardware: HardwareSampler::source(),
            audio: audio::source(audio_device.clone()),
            audio_device,
            track: now_playing::source(),
            hardware_subscription: None,
            audio_subscription: None,
            track_subscription: None,
            targets: Arc::new(RwLock::new(Targets::default())),
            sender,
        }
    }
    /// AUD-06: capture from the chosen device as soon as the setting is saved. The next refresh
    /// subscribes again if a wallpaper listens.
    pub fn settings_changed(&mut self, settings: &lively_models::SettingsModel) {
        let device = audio_device(settings);
        if device != self.audio_device {
            self.audio_subscription = None;
            self.audio = audio::source(device.clone());
            self.audio_device = device;
        }
    }
    pub fn refresh(&mut self, wallpapers: &crate::wallpapers::Wallpapers) {
        self.refresh_many([wallpapers]);
    }
    pub fn refresh_many<'a>(
        &mut self,
        wallpapers: impl IntoIterator<Item = &'a crate::wallpapers::Wallpapers>,
    ) {
        // Runs on every message of the main loop, so nothing is copied or locked for writing
        // while the targets stay the same.
        let (mut hardware, mut audio, mut track) = (Vec::new(), Vec::new(), Vec::new());
        for (id, running) in wallpapers.into_iter().flat_map(|w| &w.running) {
            if running.ready && !running.paused {
                if running.hardware {
                    hardware.push(id.as_str());
                }
                if running.audio {
                    audio.push(id.as_str());
                }
                if running.now_playing {
                    track.push(id.as_str());
                }
            }
        }
        let demand = (!hardware.is_empty(), !audio.is_empty(), !track.is_empty());
        let unchanged = self
            .targets
            .read()
            .is_ok_and(|targets| targets.matches(&hardware, &audio, &track));
        if !unchanged && let Ok(mut targets) = self.targets.write() {
            let owned = |ids: Vec<&str>| ids.into_iter().map(str::to_owned).collect();
            *targets = Targets {
                hardware: owned(hardware),
                audio: owned(audio),
                track: owned(track),
            };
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
    // WEB-22, WEB-23, TYPE-06: wallpapers set through the core with each opt-in get that data
    // and no other wallpaper does; `--audio` and the `webaudio` type both get samples.
    fn opted_in_wallpapers_alone_receive_each_kind_of_data() {
        let root = tempfile::tempdir().unwrap();
        let paths =
            lively_common::CommonPaths::new(root.path().join("data"), root.path().join("tmp"));
        let (sender, mut receiver) = tokio::sync::mpsc::unbounded_channel();
        let mut wallpapers = Wallpapers::new(
            (1..=5)
                .map(|index| lively_models::DisplayMonitor {
                    device_id: Some(format!("test-{index}")),
                    index,
                    is_primary: index == 1,
                    bounds: lively_models::Rectangle::new(index * 100, 0, 100, 100),
                    ..Default::default()
                })
                .collect(),
            Box::new(WindowLayer),
            sender.clone(),
        );
        let settings = lively_models::SettingsModel {
            wallpaper_dir: Some(root.path().join("Library").to_string_lossy().into_owned()),
            ..Default::default()
        };
        // Display, type and arguments: nothing, information and track, `--audio`, `webaudio`, a
        // pause listener, which takes nothing from these sources.
        let cases = [
            (1, "", ""),
            (2, "--system-information --system-nowplaying", ""),
            (3, "--audio", ""),
            (4, "", "webaudio"),
            (5, "--pause-event", ""),
        ];
        for (index, arguments, _) in cases {
            let folder = root.path().join(format!("page{index}"));
            std::fs::create_dir(&folder).unwrap();
            let kind = if index == 4 { 2 } else { 1 };
            lively_common::JsonStorage::store(
                folder.join("LivelyInfo.json"),
                &serde_json::json!({"Type":kind,"FileName":"index.html","Arguments":arguments}),
            )
            .unwrap();
            std::fs::write(folder.join("index.html"), "<html></html>").unwrap();
            wallpapers
                .set(&paths, &settings, &folder, &format!("test-{index}"), true)
                .unwrap();
        }
        for running in wallpapers.running.values_mut() {
            running.ready = true;
        }
        while receiver.try_recv().is_ok() {}
        let mut telemetry = Telemetry {
            hardware: Source::new(Duration::from_millis(2), || {
                Ok(Box::new(|| Ok(HardwareUsage::default())))
            }),
            audio: EventSource::new(|_, emit| emit(Ok([0.5; 128]))),
            audio_device: None,
            track: EventSource::new(|_, emit| emit(Ok(None))),
            hardware_subscription: None,
            audio_subscription: None,
            track_subscription: None,
            targets: Arc::new(RwLock::new(Targets::default())),
            sender,
        };
        telemetry.refresh(&wallpapers);
        let (mut hardware, mut audio, mut track) = (Vec::new(), Vec::new(), Vec::new());
        let deadline = Instant::now() + Duration::from_secs(5);
        while hardware.is_empty() || audio.len() < 2 || track.is_empty() {
            assert!(
                Instant::now() < deadline,
                "{hardware:?} {audio:?} {track:?}"
            );
            if let Ok(value) = receiver.try_recv() {
                let id = value["id"].as_str().unwrap().to_owned();
                if value.get("audio").is_some() {
                    assert_eq!(value["audio"][0], 0.5);
                    audio.push(id);
                } else if value.pointer("/msg/Type").and_then(Value::as_i64) == Some(10) {
                    hardware.push(id);
                } else if value.pointer("/msg/Type").and_then(Value::as_i64) == Some(11) {
                    track.push(id);
                }
            } else {
                std::thread::sleep(Duration::from_millis(1));
            }
        }
        audio.sort();
        audio.dedup();
        hardware.dedup();
        track.dedup();
        assert_eq!(hardware, ["2"]);
        assert_eq!(track, ["2"]);
        assert_eq!(audio, ["3", "4"]);
    }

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
            audio_device: None,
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
                    paused_at: None,
                    hardware: true,
                    audio: true,
                    now_playing: true,
                    window: None,
                    muted: false,
                    input: Default::default(),
                    created: None,
                    shared_actor: None,
                    output_index: None,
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

    #[test]
    // AUD-06, SET-82: another visualiser device ends the running capture and is used from then on.
    fn a_new_audio_device_replaces_the_running_capture() {
        let (sender, _receiver) = tokio::sync::mpsc::unbounded_channel();
        let mut settings = lively_models::SettingsModel::default();
        let mut telemetry = Telemetry::new(&settings, sender);
        // A capture that opens no device.
        telemetry.audio = EventSource::new(|_, _| {});
        telemetry.audio_subscription = Some(telemetry.audio.subscribe_with(|_| {}));

        // Other settings, and an empty name for the default output, leave the capture alone.
        settings.visualizer_audio_device_id = Some(String::new());
        telemetry.settings_changed(&settings);
        assert!(telemetry.audio_subscription.is_some());

        settings.visualizer_audio_device_id = Some("another output".into());
        telemetry.settings_changed(&settings);
        assert!(telemetry.audio_subscription.is_none());
        assert_eq!(telemetry.audio_device.as_deref(), Some("another output"));
    }

    #[test]
    fn rpc_refresh_keeps_screensaver_only_subscriptions() {
        use crate::{
            host::telemetry_players, preview::Preview, screensaver::Screensaver, state::State,
            viewer::Viewers,
        };
        use windows::Win32::Foundation::HWND;

        let root = tempfile::tempdir().unwrap();
        let mut state = State::open(root.path(), true).unwrap();
        let (web, _commands) = tokio::sync::mpsc::unbounded_channel();
        let (native, _native_commands) = tokio::sync::mpsc::unbounded_channel();
        let mut screensaver = Screensaver::new(HWND::default(), web.clone(), native.clone(), true);
        screensaver.players.running.insert(
            "saver".into(),
            Running {
                backend: crate::plugins::Backend::Web,
                pid: None,
                volume: 100,
                id: lively_desktop::contract::WallpaperId(1),
                model: Default::default(),
                display: Default::default(),
                property: String::new(),
                exited: false,
                ready: true,
                paused: false,
                paused_at: None,
                hardware: false,
                audio: true,
                now_playing: false,
                window: None,
                muted: false,
                input: Default::default(),
                created: None,
                shared_actor: None,
                output_index: None,
            },
        );
        state.screensaver = Some(screensaver);
        let preview = Preview::new(HWND::default(), web.clone(), native.clone());
        let viewers = Viewers::new(web.clone(), native);
        let mut telemetry = Telemetry::new(&state.settings, web);
        let (started, starts) = std::sync::mpsc::channel();
        telemetry.audio = EventSource::new(move |_, _| started.send(()).unwrap());

        telemetry.refresh(&state.screensaver.as_ref().unwrap().players);
        starts.recv_timeout(Duration::from_secs(2)).unwrap();
        telemetry.refresh_many(telemetry_players(&state, &preview, &viewers));
        assert!(telemetry.audio_subscription.is_some());
        assert_eq!(telemetry.targets.read().unwrap().audio, ["saver"]);

        state.screensaver = None;
        telemetry.refresh_many(telemetry_players(&state, &preview, &viewers));
        assert!(telemetry.audio_subscription.is_none());
        assert!(starts.try_recv().is_err());
    }

    #[test]
    // The main loop refreshes on every message: unchanged demand must not rebuild the target
    // lists, and a changed one must.
    fn unchanged_demand_leaves_the_targets_alone() {
        let (sender, _receiver) = tokio::sync::mpsc::unbounded_channel();
        let mut telemetry = Telemetry {
            hardware: Source::new(Duration::from_secs(60), || {
                Ok(Box::new(|| Ok(HardwareUsage::default())))
            }),
            audio: EventSource::new(|_, _| {}),
            audio_device: None,
            track: EventSource::new(|_, _| {}),
            hardware_subscription: None,
            audio_subscription: None,
            track_subscription: None,
            targets: Arc::new(RwLock::new(Targets::default())),
            sender: sender.clone(),
        };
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
                    ready: id == 1,
                    paused: false,
                    paused_at: None,
                    hardware: true,
                    audio: false,
                    now_playing: false,
                    window: None,
                    muted: false,
                    input: Default::default(),
                    created: None,
                    shared_actor: None,
                    output_index: None,
                },
            );
        }
        let storage = |telemetry: &Telemetry| {
            let targets = telemetry.targets.read().unwrap();
            (targets.hardware.clone(), targets.hardware.as_ptr())
        };
        telemetry.refresh(&wallpapers);
        let (ids, first) = storage(&telemetry);
        assert_eq!(ids, ["1"]);
        for _ in 0..3 {
            telemetry.refresh(&wallpapers);
        }
        assert_eq!(storage(&telemetry).1, first, "rebuilt for the same demand");
        wallpapers.running.get_mut("2").unwrap().ready = true;
        telemetry.refresh(&wallpapers);
        assert_eq!(storage(&telemetry).0, ["1", "2"]);
        wallpapers.running.get_mut("1").unwrap().paused = true;
        telemetry.refresh(&wallpapers);
        assert_eq!(storage(&telemetry).0, ["2"]);
        wallpapers.running.clear();
        telemetry.refresh(&wallpapers);
        assert!(storage(&telemetry).0.is_empty());
    }
}
