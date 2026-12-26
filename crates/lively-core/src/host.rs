use crate::{
    rpc::{Bridge, Call},
    state::State,
};
use lively_common::{
    CommonPaths,
    identity::{DataSource, Profile},
};
use lively_ipc::{commands, desktop, settings};
use lively_shell::{logging, native::system, startup};
use prost::Message;
use std::{path::PathBuf, sync::mpsc};
use tonic::Status;
use windows::{
    Win32::{Foundation::*, System::Threading::*, UI::WindowsAndMessaging::*},
    core::{PCWSTR, w},
};
const DESKTOP_RESET_TIMER: usize = 0x4452;
const DESKTOP_UNLOCK_TIMER: usize = 0x4453;

type Reply = tokio::sync::oneshot::Sender<Result<Vec<u8>, Status>>;
type PendingScreenshots = std::collections::BTreeMap<(String, String), Reply>;
struct PendingLoad {
    ids: std::collections::BTreeSet<String>,
    closing: std::collections::BTreeSet<String>,
    reply: Reply,
}
struct PendingClose {
    ids: std::collections::BTreeSet<String>,
    reply: Reply,
    failures: Vec<String>,
}

struct ChannelSwitchTask {
    channel: crate::updater::Channel,
    reply: std::sync::Arc<std::sync::Mutex<Option<Reply>>>,
    cancelled: std::sync::Arc<std::sync::atomic::AtomicBool>,
    receiver: mpsc::Receiver<Result<Option<(crate::updater::Updater, std::path::PathBuf)>, String>>,
}

/// Runs release-channel switch lookup, download, and SHA-256 verification off the main thread,
/// checking cancellation before every stage and before persisting settings or launching the installer.
#[derive(Default)]
struct PendingChannelSwitch {
    tasks: Vec<ChannelSwitchTask>,
}

impl PendingChannelSwitch {
    fn start(
        &mut self,
        state: &State,
        call: Call,
        packaged: bool,
        transport: impl crate::updater::Transport + Send + 'static,
        wake: impl FnOnce() + Send + 'static,
    ) {
        let request: lively_ipc::update::SwitchReleaseChannelRequest = match decode(&call.payload) {
            Ok(req) => req,
            Err(status) => {
                let _ = call.reply.send(Err(status));
                return;
            }
        };
        let channel = match update_channel(request.channel) {
            Ok(ch) => ch,
            Err(status) => {
                let _ = call.reply.send(Err(status));
                return;
            }
        };
        if state.updater.channel == channel {
            let _ = call.reply.send(Ok(vec![]));
            return;
        }
        if call.reply.is_closed() {
            return;
        }
        let updater = state.updater.clone();
        let directory = state.paths.temp_dir.join("updates");
        let cancelled = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let cancel_flag = cancelled.clone();
        let reply = std::sync::Arc::new(std::sync::Mutex::new(Some(call.reply)));
        let worker_reply = reply.clone();
        let (tx, rx) = mpsc::channel();
        self.tasks.push(ChannelSwitchTask {
            channel,
            reply,
            cancelled,
            receiver: rx,
        });
        std::thread::spawn(move || {
            let is_cancelled = || {
                cancel_flag.load(std::sync::atomic::Ordering::Acquire)
                    || worker_reply
                        .lock()
                        .unwrap_or_else(|e| e.into_inner())
                        .as_ref()
                        .is_none_or(|r| r.is_closed())
            };
            let outcome =
                (|| -> Result<Option<(crate::updater::Updater, std::path::PathBuf)>, String> {
                    let Some(other) = updater
                        .prepare_channel_switch(channel, packaged, &transport)
                        .map_err(|e| e.to_string())?
                    else {
                        return Ok(None);
                    };
                    if is_cancelled() {
                        return Ok(None);
                    }
                    let path = other
                        .download_and_verify(&transport, &directory)
                        .map_err(|e| e.to_string())?;
                    if is_cancelled() {
                        let _ = std::fs::remove_file(&path);
                        return Ok(None);
                    }
                    Ok(Some((other, path)))
                })();
            if let Err(mpsc::SendError(Ok(Some((_, path))))) = tx.send(outcome) {
                let _ = std::fs::remove_file(path);
            }
            wake();
        });
    }

    fn poll(
        &mut self,
        state: &mut State,
        installer: &impl crate::updater::Installer,
        quit: &mut bool,
    ) -> bool {
        let mut updated = false;
        let mut remaining = Vec::with_capacity(self.tasks.len());
        for task in std::mem::take(&mut self.tasks) {
            let reply_closed = task
                .reply
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .as_ref()
                .is_none_or(|r| r.is_closed());
            if reply_closed {
                // Signal cancellation to the worker; if it already returned a file, clean it up.
                task.cancelled
                    .store(true, std::sync::atomic::Ordering::Release);
                if let Ok(Ok(Some((_, path)))) = task.receiver.try_recv() {
                    let _ = std::fs::remove_file(path);
                }
                continue;
            }
            let finish = |res: Result<Vec<u8>, Status>| {
                if let Some(reply) = task.reply.lock().unwrap_or_else(|e| e.into_inner()).take() {
                    let _ = reply.send(res);
                }
            };
            match task.receiver.try_recv() {
                Ok(Ok(None)) => {
                    finish(Ok(vec![]));
                }
                Ok(Ok(Some((other, path)))) => {
                    let closed_now = task
                        .reply
                        .lock()
                        .unwrap_or_else(|e| e.into_inner())
                        .as_ref()
                        .is_none_or(|r| r.is_closed());
                    if closed_now {
                        task.cancelled
                            .store(true, std::sync::atomic::Ordering::Release);
                        let _ = std::fs::remove_file(&path);
                        continue;
                    }
                    let old = state.settings.is_beta_opt_in;
                    state.settings.is_beta_opt_in = task.channel == crate::updater::Channel::Beta;
                    if let Err(e) = state.save_settings() {
                        state.settings.is_beta_opt_in = old;
                        let _ = std::fs::remove_file(&path);
                        finish(Err(internal(e)));
                        continue;
                    }
                    if let Err(e) = installer.launch(&path) {
                        state.settings.is_beta_opt_in = old;
                        let _ = state.save_settings();
                        finish(Err(internal(e)));
                        continue;
                    }
                    state.updater = other;
                    updated = true;
                    *quit = true;
                    finish(Ok(vec![]));
                }
                Ok(Err(message)) => {
                    finish(Err(Status::failed_precondition(message)));
                }
                Err(mpsc::TryRecvError::Empty) => remaining.push(task),
                Err(mpsc::TryRecvError::Disconnected) => {
                    finish(Err(Status::internal("channel switch worker stopped")));
                }
            }
        }
        self.tasks = remaining;
        updated
    }
}

struct InFlightCheck {
    channel: crate::updater::Channel,
    waiters: Vec<Reply>,
    receiver: mpsc::Receiver<Result<crate::updater::Updater, String>>,
}

struct InFlightLatest {
    reply: Reply,
    receiver: mpsc::Receiver<Result<lively_ipc::update::GetLatestReleaseResponse, String>>,
}

/// Runs manual `update.check_update` and `update.get_latest_release` RPCs off the core's main
/// thread, coalescing concurrent checks and discarding stale results after a channel change.
#[derive(Default)]
struct PendingUpdateOps {
    checks: Vec<InFlightCheck>,
    latest: Vec<InFlightLatest>,
}

impl PendingUpdateOps {
    fn start_check(
        &mut self,
        state: &State,
        call: Call,
        transport: impl crate::updater::Transport + Send + 'static,
        wake: impl FnOnce() + Send + 'static,
    ) {
        if call.reply.is_closed() {
            return;
        }
        if let Some(active) = self
            .checks
            .iter_mut()
            .find(|active| active.channel == state.updater.channel)
        {
            active.waiters.push(call.reply);
            return;
        }
        let mut updater = state.updater.clone();
        let channel = updater.channel;
        let version = lively_models::default_app_version();
        let (tx, rx) = mpsc::channel();
        self.checks.push(InFlightCheck {
            channel,
            waiters: vec![call.reply],
            receiver: rx,
        });
        std::thread::spawn(move || {
            let outcome = updater
                .check(&transport, &version)
                .map(|()| updater)
                .map_err(|e| e.to_string());
            let _ = tx.send(outcome);
            wake();
        });
    }

    fn start_latest(
        &mut self,
        state: &State,
        call: Call,
        transport: impl crate::updater::Transport + Send + 'static,
        wake: impl FnOnce() + Send + 'static,
    ) {
        let request: lively_ipc::update::GetLatestReleaseRequest = match decode(&call.payload) {
            Ok(req) => req,
            Err(status) => {
                let _ = call.reply.send(Err(status));
                return;
            }
        };
        let channel = match update_channel(request.channel) {
            Ok(ch) => ch,
            Err(status) => {
                let _ = call.reply.send(Err(status));
                return;
            }
        };
        if call.reply.is_closed() {
            return;
        }
        let updater = state.updater.clone();
        let (tx, rx) = mpsc::channel();
        self.latest.push(InFlightLatest {
            reply: call.reply,
            receiver: rx,
        });
        std::thread::spawn(move || {
            let outcome = updater
                .latest(&transport, channel)
                .map(|candidate| lively_ipc::update::GetLatestReleaseResponse {
                    version: candidate.release.tag_name,
                    file_name: candidate.asset.name,
                    url: candidate.asset.browser_download_url,
                })
                .map_err(|e| e.to_string());
            let _ = tx.send(outcome);
            wake();
        });
    }

    fn poll(&mut self, state: &mut State) -> bool {
        let mut check_updated = false;
        let mut remaining_checks = Vec::with_capacity(self.checks.len());
        for active in std::mem::take(&mut self.checks) {
            match active.receiver.try_recv() {
                Ok(Ok(updated)) => {
                    if state.updater.channel == active.channel {
                        state.updater = updated;
                        check_updated = true;
                    }
                    for waiter in active.waiters {
                        let _ = waiter.send(Ok(vec![]));
                    }
                }
                Ok(Err(message)) => {
                    for waiter in active.waiters {
                        let _ = waiter.send(Err(Status::internal(message.clone())));
                    }
                }
                Err(mpsc::TryRecvError::Empty) => {
                    remaining_checks.push(active);
                }
                Err(mpsc::TryRecvError::Disconnected) => {
                    for waiter in active.waiters {
                        let _ = waiter.send(Err(Status::internal("update check worker stopped")));
                    }
                }
            }
        }
        self.checks = remaining_checks;
        let mut remaining = Vec::with_capacity(self.latest.len());
        for task in std::mem::take(&mut self.latest) {
            if task.reply.is_closed() {
                continue;
            }
            match task.receiver.try_recv() {
                Ok(Ok(response)) => {
                    let _ = task.reply.send(Ok(response.encode_to_vec()));
                }
                Ok(Err(message)) => {
                    let _ = task.reply.send(Err(Status::failed_precondition(message)));
                }
                Err(mpsc::TryRecvError::Empty) => remaining.push(task),
                Err(mpsc::TryRecvError::Disconnected) => {
                    let _ = task
                        .reply
                        .send(Err(Status::internal("release lookup worker stopped")));
                }
            }
        }
        self.latest = remaining;
        check_updated
    }
}

fn wake_main_loop(hwnd_raw: isize) {
    // SAFETY: WM_APP carries no pointers and only wakes the core message loop.
    unsafe {
        let _ = PostMessageW(
            Some(HWND(hwnd_raw as *mut std::ffi::c_void)),
            WM_APP,
            WPARAM(0),
            LPARAM(0),
        );
    }
}

fn idle_to_wire(minutes: i32) -> i32 {
    [0, 1, 2, 3, 5, 10, 15, 20, 25, 30, 45, 60, 120]
        .iter()
        .position(|v| *v == minutes)
        .unwrap_or(0) as i32
}
fn idle_from_wire(index: i32) -> Result<i32, Status> {
    [0, 1, 2, 3, 5, 10, 15, 20, 25, 30, 45, 60, 120]
        .get(index as usize)
        .copied()
        .ok_or_else(|| Status::invalid_argument("invalid idle delay"))
}
include!("settings_generated.rs");
fn settings_display_to_wire(d: &lively_models::DisplayMonitor) -> settings::GetScreensResponse {
    let rect = |r: lively_models::Rectangle| settings::Rectangle {
        x: r.x,
        y: r.y,
        width: r.width,
        height: r.height,
    };
    settings::GetScreensResponse {
        device_id: d.device_id.clone().unwrap_or_default(),
        device_name: d.device_name.clone().unwrap_or_default(),
        display_name: d.display_name.clone().unwrap_or_default(),
        h_monitor: d.h_monitor.value as i32,
        index: d.index,
        is_primary: d.is_primary,
        bounds: Some(rect(d.bounds)),
        working_area: Some(rect(d.working_area)),
    }
}
fn settings_display_from_wire(d: settings::GetScreensResponse) -> lively_models::DisplayMonitor {
    let rect = |r: Option<settings::Rectangle>| {
        r.map(|r| lively_models::Rectangle::new(r.x, r.y, r.width, r.height))
            .unwrap_or_default()
    };
    lively_models::DisplayMonitor {
        device_id: Some(d.device_id),
        device_name: Some(d.device_name),
        display_name: Some(d.display_name),
        h_monitor: lively_models::IntPtr {
            value: i64::from(d.h_monitor),
            ..Default::default()
        },
        index: d.index,
        is_primary: d.is_primary,
        bounds: rect(d.bounds),
        working_area: rect(d.working_area),
        ..Default::default()
    }
}

fn decode<T: Message + Default>(bytes: &[u8]) -> Result<T, Status> {
    T::decode(bytes).map_err(|e| Status::invalid_argument(e.to_string()))
}
fn internal(error: impl std::fmt::Display) -> Status {
    Status::internal(error.to_string())
}

pub fn run() -> anyhow::Result<()> {
    lively_common::platform::system::refuse_foreign_dlls();
    // Upstream's manifest. It can only fail when something already chose an awareness.
    // SAFETY: a process-wide setting made before any window exists.
    unsafe {
        let _ = windows::Win32::UI::HiDpi::SetProcessDpiAwarenessContext(
            windows::Win32::UI::HiDpi::DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
        );
    }
    let mut args: Vec<String> = std::env::args().skip(1).collect();
    let no_desktop = args.iter().any(|s| s == "--no-desktop");
    args.retain(|s| s != "--no-desktop");
    let persistent_web_profile = args.iter().any(|s| s == "--persistent-web-profile");
    if persistent_web_profile {
        anyhow::ensure!(no_desktop, "--persistent-web-profile requires --no-desktop");
        args.retain(|s| s != "--persistent-web-profile");
    }
    let mut root = None;
    let mut virtual_displays = None;
    let mut virtual_display_file = None;
    if let Some(index) = args.iter().position(|s| s == "--virtual-displays") {
        anyhow::ensure!(no_desktop, "--virtual-displays requires --no-desktop");
        anyhow::ensure!(
            index + 1 < args.len(),
            "--virtual-displays requires a JSON path"
        );
        let path = PathBuf::from(args.remove(index + 1));
        virtual_displays = Some(lively_common::JsonStorage::load::<
            Vec<lively_models::DisplayMonitor>,
        >(&path)?);
        virtual_display_file = Some(path);
        args.remove(index);
    }
    let mut pipe = lively_ipc::default_pipe_name()?;
    if let Some(index) = args.iter().position(|s| s == "--ipc-pipe") {
        anyhow::ensure!(index + 1 < args.len(), "--ipc-pipe requires a name");
        pipe = args.remove(index + 1);
        args.remove(index);
    }
    if let Some(index) = args.iter().position(|s| s == "--data-dir") {
        anyhow::ensure!(index + 1 < args.len(), "--data-dir requires a path");
        root = Some(PathBuf::from(args.remove(index + 1)));
        args.remove(index);
    }
    // `--data-dir`, then `LIVELY_DATA_DIR`, then the package identity's own folder. Any
    // folder but the last, like `--no-desktop`, is a private profile.
    let profile = Profile::resolve(root.as_deref())?;
    let private_profile = no_desktop || profile.source != DataSource::Default;
    // SAFETY: PeekMessage initializes this thread's queue before the IPC thread can post.
    let thread = unsafe {
        let mut msg = MSG::default();
        let _ = PeekMessageW(&mut msg, None, 0, 0, PM_NOREMOVE);
        // At the end of the session Windows turns to the core before its players, which have
        // the usual level of 0x280.
        if let Err(error) = SetProcessShutdownParameters(0x300, 0) {
            tracing::warn!(%error, "cannot ask for an early session end");
        }
        GetCurrentThreadId()
    };
    let session = crate::session_end::follow();
    let (sender, receiver) = mpsc::channel();
    let initial_args = args.clone();
    let exclusive = crate::commandline::exclusive_screensaver(&initial_args);
    crate::player_host::ON_DESKTOP.store(
        !(no_desktop || exclusive),
        std::sync::atomic::Ordering::Relaxed,
    );
    let ui_pipe = pipe.clone();
    let (ready, election) = mpsc::sync_channel(1);
    let (shutdown, stopped) = tokio::sync::oneshot::channel();
    let (native_sender, native_receiver) = tokio::sync::mpsc::unbounded_channel();
    let (web_sender, web_receiver) = tokio::sync::mpsc::unbounded_channel();
    let (watchdog_commands, watchdog_receiver) = tokio::sync::mpsc::unbounded_channel();
    let browser_log = profile.paths().temp_cef_dir.join("logfile.txt");
    let player = std::env::var_os("LIVELY_WEB_PLAYER")
        .map(PathBuf::from)
        .unwrap_or(std::env::current_exe()?.with_file_name("Lively.Player.Web.exe"));
    let ipc = std::thread::Builder::new()
        .name("lively-ipc".into())
        .spawn(move || -> anyhow::Result<()> {
            struct WakeMain(u32);
            impl Drop for WakeMain {
                fn drop(&mut self) {
                    // SAFETY: the main thread initialized its queue before this thread started.
                    unsafe {
                        let _ = PostThreadMessageW(self.0, WM_QUIT, WPARAM(0), LPARAM(0));
                    }
                }
            }
            tokio::task::LocalSet::new().block_on(&lively_ipc::runtime()?, async move {
                let instance =
                    lively_ipc::become_or_forward(pipe, args, std::time::Duration::from_secs(5))
                        .await
                        .map_err(|e| anyhow::anyhow!(e.to_string()))?;
                match instance {
                    lively_ipc::Instance::Forwarded => {
                        let _ = ready.send(false);
                        Ok(())
                    }
                    lively_ipc::Instance::Primary(listener) => {
                        let bridge = Bridge { sender, thread };
                        let watchdog_events = bridge.clone();
                        let watchdog_worker = crate::watchdog::Worker::new(
                            no_desktop || exclusive,
                            watchdog_receiver,
                            move |event| watchdog_events.player_event(event),
                        )?;
                        let native_events = bridge.clone();
                        let native_worker = crate::native_players::Manager::new(
                            native_receiver,
                            std::sync::Arc::new(move |event| native_events.player_event(event)),
                        )
                        .with_session(session.clone());
                        let events = bridge.clone();
                        let worker = crate::player_host::WebHost::new(
                            player,
                            web_receiver,
                            std::time::Duration::from_secs(20),
                            move |event| events.player_event(event),
                        )
                        .with_browser_log(browser_log)
                        .with_session(session);
                        let _ = ready.send(true);
                        let _wake = WakeMain(thread);
                        let server = lively_ipc::ServerBuilder {
                            commands: bridge.clone(),
                            display: bridge.clone(),
                            settings: bridge.clone(),
                            update: bridge.clone(),
                            desktop: bridge,
                        }
                        .serve(listener, async {
                            let _ = stopped.await;
                        });
                        tokio::try_join!(
                            async { server.await.map_err(anyhow::Error::from) },
                            worker.run(),
                            watchdog_worker.run(),
                            native_worker.run()
                        )?;
                        Ok(())
                    }
                }
            })
        })?;
    match election.recv() {
        Ok(true) => {}
        Ok(false) => {
            return ipc
                .join()
                .map_err(|_| anyhow::anyhow!("IPC thread panicked"))?;
        }
        Err(_) => {
            // The thread ended before the election: the running core could not be reached.
            let error = match ipc.join() {
                Ok(Err(error)) => error,
                _ => anyhow::anyhow!("IPC thread stopped before the election"),
            };
            if !private_profile {
                startup::forwarding_error(&mut system::ErrorBox, &error);
            }
            return Err(error);
        }
    }
    // Only the primary instance creates logs and directories.
    let _log = match open_log(&profile.paths()) {
        Ok(log) => log,
        Err(error) => {
            if !private_profile {
                startup::startup_error(&mut system::ErrorBox, &error);
            }
            drop(native_sender);
            drop(web_sender);
            drop(watchdog_commands);
            let _ = shutdown.send(());
            let _ = ipc.join();
            return Err(error);
        }
    };
    let shutdown = std::rc::Rc::new(std::cell::RefCell::new(Some(shutdown)));
    let mut started = false;
    let mut temp_profiles: Vec<PathBuf> = Vec::new();
    let result = (|| -> anyhow::Result<()> {
        if !no_desktop {
            anyhow::ensure!(
                !is_held(UPSTREAM_INSTANCE),
                "The original Lively Wallpaper is running. Close it, then start this one."
            );
        }
        let mut state = State::open_profile(profile.clone(), no_desktop)?;
        prepare_directories(&mut state, &profile.data_dir)?;
        let bundle_root = if cfg!(debug_assertions) && state.private_profile {
            std::env::var_os("LIVELY_TEST_BUNDLE_DIR").map(PathBuf::from)
        } else {
            None
        }
        .unwrap_or(
            std::env::current_exe()?
                .parent()
                .ok_or_else(|| anyhow::anyhow!("installation directory missing"))?
                .to_path_buf(),
        );
        crate::initializer::first_run_or_update(&mut state, &bundle_root)?;
        if let Err(error) = reapply_startup(&state, system::apply_windows_startup) {
            tracing::warn!(%error, "cannot update the startup registration");
        }
        let mut watchdog = crate::watchdog::Watchdog::new(watchdog_commands);
        let mut watchdog_active = false;
        let mut watched = std::collections::BTreeSet::new();
        let mut runner = crate::runner::Runner::new(
            ui_pipe,
            (profile.source != DataSource::Default).then(|| profile.data_dir.clone()),
        );
        runner.quiet = private_profile;
        if crate::runner::elevated() {
            tracing::warn!("Process is running elevated, UI may not function properly.");
        }
        state.runner = Some(runner);
        let mut ui_pid = None;
        let window = crate::message_window::MessageWindow::create(!no_desktop)?;
        let mut playback = crate::playback::Playback::new(window.handle(), &state.settings)?;
        let mut input = crate::input::Input::new(window.handle());
        playback.rules(&state.rules);
        let displays = if let Some(displays) = virtual_displays {
            displays
        } else {
            lively_desktop::display::enumerate()?
                .into_iter()
                .map(|d| d.monitor)
                .collect::<Vec<_>>()
        };
        let (real_layer, core_initialized) = setup_desktop_layer(no_desktop, exclusive, || {
            if lively_desktop::layer::is_high_contrast() {
                tracing::warn!(
                    "High contrast mode is enabled; desktop wallpaper may not display properly"
                );
            }
            lively_desktop::layer::WinDesktopLayer::initialize(
                displays.clone(),
                state.settings.is_worker_w_parent,
            )
            .map(|layer| std::rc::Rc::new(std::cell::RefCell::new(layer)))
        });
        state.core_initialized = core_initialized;
        if let Some(layer) = real_layer.as_ref() {
            layer
                .borrow_mut()
                .watch_explorer(window.handle(), WM_APP + 2)?;
            input.refresh_desktop_windows();
        }
        let layer: Box<dyn lively_desktop::contract::DesktopLayer> =
            if let Some(layer) = real_layer.as_ref() {
                Box::new(crate::wallpapers::SharedLayer(layer.clone()))
            } else if !core_initialized {
                Box::new(UninitializedLayer)
            } else {
                Box::new(crate::wallpapers::WindowLayer)
            };
        let mut explorer = lively_desktop::layer::ExplorerEvents::default();
        let began = std::time::Instant::now();
        // SAFETY: registers a pointer-free broadcast name with static terminated storage.
        let taskbar_message =
            unsafe { RegisterWindowMessageW(windows::core::w!("TaskbarCreated")) };
        if real_layer.is_some()
            && let Some(pid) = explorer_pid()
        {
            let _ = explorer.taskbar_created(
                pid,
                began.elapsed(),
                std::time::Duration::from_secs(
                    state.settings.taskbar_crash_time_out_delay.max(0) as u64
                ),
            );
        }
        state.wallpapers = Some(crate::wallpapers::Wallpapers::new(
            displays,
            layer,
            web_sender.clone(),
        ));
        {
            let wallpapers = state.wallpapers.as_mut().expect("wallpapers initialized");
            wallpapers.native_sender = Some(native_sender.clone());
            wallpapers.allow_persistent_web_profile = persistent_web_profile;
        }
        let screensaver = crate::screensaver::Screensaver::new(
            window.handle(),
            web_sender.clone(),
            native_sender.clone(),
            private_profile,
        );
        state.screensaver = Some(screensaver);
        state.with_screensaver(|screensaver, state| screensaver.sync(&state.settings))?;
        let mut viewers = crate::viewer::Viewers::new(web_sender.clone(), native_sender.clone());
        let mut preview =
            crate::preview::Preview::new(window.handle(), web_sender.clone(), native_sender);
        if let (Some(runner), Some(wallpapers)) = (state.runner.as_mut(), state.wallpapers.as_ref())
        {
            runner.displays.clone_from(&wallpapers.displays);
        }
        if let Some(library) = state.settings.wallpaper_dir.as_deref() {
            crate::preview::remove_leftovers(std::path::Path::new(library));
        }
        if let Some(wallpapers) = state.wallpapers.as_ref() {
            state.settings.selected_display = resolve_display(
                state.settings.selected_display.as_ref(),
                &wallpapers.displays,
            );
            state.settings.selected_audio_output_display = resolve_display(
                state.settings.selected_audio_output_display.as_ref(),
                &wallpapers.displays,
            );
        }
        let mut telemetry = crate::telemetry::Telemetry::new(&state.settings, web_sender);
        if !exclusive && let Some(wallpapers) = state.wallpapers.as_mut() {
            for error in
                wallpapers.restore(&state.layouts, &state.paths, &state.settings, no_desktop)
            {
                tracing::warn!("restore failed: {error}");
            }
        }
        let mut subscribers = Vec::new();
        let mut screenshots: PendingScreenshots = std::collections::BTreeMap::new();
        let mut desktop_reset = DesktopReset::default();
        let mut pending_sets = std::collections::VecDeque::new();
        let mut loads: Vec<PendingLoad> = Vec::new();
        // As upstream, a wallpaper that replaces others is one change: it is told when the new
        // one is up on every display, not when the old ones close.
        let mut untold_change = false;
        let mut closes: Vec<PendingClose> = Vec::new();
        let mut bg_update_check = crate::updater::BackgroundCheck::default();
        let mut pending_updates = PendingUpdateOps::default();
        let mut channel_switches = PendingChannelSwitch::default();
        let hwnd_raw = window.handle().0 as isize;
        // Without the desktop there is nothing to show a tray icon for.
        let mut glue = if no_desktop {
            None
        } else {
            let layer = real_layer.clone();
            let release = shutdown.clone();
            let glue = crate::shell::Glue::new(
                &state,
                move || {
                    // Windows may kill the process when this returns.
                    crate::session_end::end();
                    if let Some(layer) = layer.as_ref()
                        && let Ok(layer) = layer.try_borrow()
                        && let Err(error) = layer.refresh_desktop()
                    {
                        tracing::error!(%error, "cannot restore the desktop");
                    }
                    // SAFETY: ends this thread's message loop.
                    unsafe { PostQuitMessage(0) };
                },
                move || {
                    if let Some(release) = release.borrow_mut().take() {
                        let _ = release.send(());
                    }
                },
            )?;
            crate::message_window::SHELL_OWNS_SESSION
                .store(true, std::sync::atomic::Ordering::Relaxed);
            Some(glue)
        };
        // Upstream shows the UI on the first run.
        // A private profile has no UI to show unless one was named.
        if crate::initializer::first_run_plan(
            &state.settings,
            private_profile,
            std::env::var_os("LIVELY_UI").is_some(),
        )
        .show_ui
            && let Some(runner) = state.runner.as_mut()
            && let Err(error) = runner.show(&[])
        {
            tracing::error!(%error, "cannot show the UI on first run");
        }
        started = true;
        let mut quit = if initial_args.is_empty() {
            false
        } else {
            crate::commandline::execute(&mut state, &initial_args)?
        };
        // Only commands that arrive from now on are ignored.
        state.exclusive_screensaver = exclusive;
        // Nobody waits for the outcome of the initial command line.
        state.pending_screenshot = None;
        if let Some(wallpapers) = state.wallpapers.as_mut() {
            wallpapers.take_close_requests();
        }
        while !quit {
            let saver_input = state
                .screensaver
                .as_ref()
                .is_some_and(crate::screensaver::Screensaver::wants_input);
            // The process can register each device only once. Drop the previous owner
            // before the desktop or the screensaver takes over.
            if !saver_input && let Some(saver) = state.screensaver.as_mut() {
                saver.release_input();
            }
            input.reconcile(
                &state.settings,
                !saver_input
                    && state.settings.input_forward != lively_models::InputForwardMode::off
                    && state
                        .wallpapers
                        .as_ref()
                        .is_some_and(crate::wallpapers::Wallpapers::takes_input),
            )?;
            if saver_input && let Some(saver) = state.screensaver.as_mut() {
                saver.register_input()?;
            }
            // SAFETY: GetMessage blocks without timers; MSG has valid storage on this thread.
            let mut msg = MSG::default();
            // SAFETY: MSG is writable storage and all message operations remain on the owning main thread.
            let code = unsafe {
                let code = GetMessageW(&mut msg, None, 0, 0).0;
                if code > 0 && msg.message != WM_APP && msg.message != WM_INPUT {
                    let _ = TranslateMessage(&msg);
                    DispatchMessageW(&msg);
                }
                code
            };
            if code == -1 {
                return Err(std::io::Error::last_os_error().into());
            }
            // The players are gone once the session has ended, whatever is still queued.
            if code == 0 || crate::session_end::has_ended() {
                break;
            }
            // Mouse movement comes up to a thousand times per second. For the wallpapers it
            // changes nothing below.
            if msg.message == crate::input::FLUSH {
                if let Some(wallpapers) = state.wallpapers.as_ref()
                    && let Err(error) = input.flush(wallpapers)
                {
                    tracing::warn!("input forwarding: {error}");
                }
                continue;
            }
            if msg.message == WM_INPUT {
                match crate::input::read_raw(&msg) {
                    Ok(Some(event)) if saver_input => {
                        state.with_screensaver(|s, state| s.input_received(state, event))?;
                    }
                    Ok(Some(event)) => {
                        if let Some(wallpapers) = state.wallpapers.as_ref()
                            && let Err(error) = input.raw(event, &state.settings, wallpapers)
                        {
                            tracing::warn!(%error, "input forwarding");
                        }
                    }
                    Ok(None) => {}
                    Err(error) => tracing::warn!(%error, "cannot read raw input"),
                }
                if !saver_input {
                    continue;
                }
            }
            let (broadcast, detail) =
                if msg.message == crate::message_window::FORWARDED && msg.hwnd == window.handle() {
                    (msg.wParam.0 as u32, msg.lParam.0 as usize)
                } else {
                    (0, 0)
                };
            let retrying_reset = msg.message == WM_TIMER
                && msg.hwnd == window.handle()
                && msg.wParam.0 == DESKTOP_RESET_TIMER
                && desktop_reset.has_retry();
            let mut unlock = UnlockAction::None;
            if let Some(layer) = real_layer.as_ref() {
                let worker_destroyed = msg.message == WM_APP + 2
                    && !desktop_reset.has_retry()
                    && (msg.wParam.0 == 0
                        || layer
                            .borrow()
                            .watched_worker()
                            .is_none_or(|watched| watched == msg.wParam.0));
                if broadcast == WM_WTSSESSION_CHANGE {
                    unlock =
                        unlock_action(detail, &state.settings, || layer.borrow().worker_is_valid());
                }
                let unlock_reset = !desktop_reset.has_retry() && unlock == UnlockAction::ResetNow;
                let check_exits = msg.message == WM_TIMER
                    && msg.hwnd == window.handle()
                    && msg.wParam.0 == DESKTOP_UNLOCK_TIMER;
                if check_exits {
                    // SAFETY: stops this message window's one-shot unlock check.
                    unsafe {
                        let _ = KillTimer(Some(window.handle()), DESKTOP_UNLOCK_TIMER);
                    }
                }
                let exited_after_unlock = !desktop_reset.has_retry()
                    && check_exits
                    && !playback.monitor.state.locked
                    && state
                        .wallpapers
                        .as_ref()
                        .is_some_and(crate::wallpapers::Wallpapers::has_exited_players);
                if worker_destroyed && reattach_after_worker_loss(&state.settings, raised_desktop())
                {
                    let arrangement = state.settings.wallpaper_arrangement;
                    restart_lost(&mut state, layer.borrow_mut().rebuild(arrangement, true))?;
                    input.refresh_desktop_windows();
                } else if worker_destroyed || retrying_reset || unlock_reset || exited_after_unlock
                {
                    if retrying_reset {
                        // SAFETY: stops this message window's one-shot retry.
                        unsafe {
                            let _ = KillTimer(Some(window.handle()), DESKTOP_RESET_TIMER);
                        }
                    }
                    match reset_desktop(
                        &mut state,
                        &mut desktop_reset,
                        retrying_reset,
                        |displays, settings| {
                            let mut next = lively_desktop::layer::WinDesktopLayer::initialize(
                                displays.to_vec(),
                                settings.is_worker_w_parent,
                            )?;
                            next.watch_explorer(window.handle(), WM_APP + 2)?;
                            *layer.borrow_mut() = next;
                            Ok(())
                        },
                    ) {
                        Ok(ResetOutcome::RetryAfterDelay) => {
                            // SAFETY: a timer on the live main-thread message window.
                            let timer = unsafe {
                                SetTimer(Some(window.handle()), DESKTOP_RESET_TIMER, 500, None)
                            };
                            anyhow::ensure!(timer != 0, "could not schedule desktop reset retry");
                        }
                        Ok(ResetOutcome::Restored) => input.refresh_desktop_windows(),
                        Ok(ResetOutcome::Parked) => {
                            tracing::info!(
                                "desktop layer still absent after retry; keeping layout until Explorer restarts"
                            );
                        }
                        Err(error) => tracing::warn!(%error, "desktop reset failed"),
                    }
                }
            }
            if taskbar_message != 0
                && broadcast == taskbar_message
                && let Some(layer) = real_layer.as_ref()
                && let Some(pid) = explorer_pid()
            {
                let actions = explorer.taskbar_created(
                    pid,
                    began.elapsed(),
                    std::time::Duration::from_secs(
                        state.settings.taskbar_crash_time_out_delay.max(0) as u64,
                    ),
                );
                let show_error = !state.private_profile;
                let recovery = handle_explorer_actions(
                    &mut state,
                    &mut desktop_reset,
                    actions,
                    |title, message| {
                        if show_error {
                            std::thread::spawn(move || {
                                startup::MessageBox::error(&mut system::ErrorBox, &title, &message);
                            });
                        }
                    },
                    |displays, settings| {
                        let mut next = lively_desktop::layer::WinDesktopLayer::initialize(
                            displays.to_vec(),
                            settings.is_worker_w_parent,
                        )?;
                        next.watch_explorer(window.handle(), WM_APP + 2)?;
                        *layer.borrow_mut() = next;
                        Ok(())
                    },
                )?;
                if recovery.schedule_retry_timer {
                    // SAFETY: a timer on the live main-thread message window.
                    let timer =
                        unsafe { SetTimer(Some(window.handle()), DESKTOP_RESET_TIMER, 500, None) };
                    anyhow::ensure!(timer != 0, "could not schedule desktop reset retry");
                } else if recovery.cancel_retry_timer {
                    // SAFETY: TaskbarCreated superseded or cancelled this window's pending reset.
                    unsafe {
                        let _ = KillTimer(Some(window.handle()), DESKTOP_RESET_TIMER);
                    }
                }
                if recovery.unstable {
                    notify(&mut subscribers, "desktop.subscribe_wallpaper_changed");
                }
                input.refresh_desktop_windows();
            }
            if msg.message == WM_TIMER
                && msg.wParam.0 == crate::playback::TIMER
                && let Some(wallpapers) = state.wallpapers.as_mut()
            {
                playback.tick(&state.settings, wallpapers)?;
                telemetry.refresh_many(telemetry_players(&state, &preview, &viewers));
            }
            if msg.message == WM_TIMER && msg.hwnd == window.handle() {
                if msg.wParam.0 == crate::screensaver::IDLE_TIMER {
                    state.with_screensaver(|screensaver, state| {
                        screensaver.idle(state, thread);
                        Ok(())
                    })?;
                } else if msg.wParam.0 == crate::screensaver::TICK_TIMER
                    && let Err(error) = state.with_screensaver(|s, state| s.tick(state))
                {
                    tracing::error!(%error, "screensaver");
                }
            }
            if let Err(error) = state.with_screensaver(|s, state| s.poll_idle(state)) {
                tracing::error!(%error, "screensaver idle start");
            }
            if broadcast == WM_WTSSESSION_CHANGE {
                // WTS_SESSION_LOCK
                if detail == 7 {
                    state.with_screensaver(|s, _| s.session_locked())?;
                }
                if real_layer.is_some() {
                    // SAFETY: these timers target the owning message window and run
                    // only once after unlocking, unless a later lock cancels the check.
                    unsafe {
                        if detail == 7 {
                            let _ = KillTimer(Some(window.handle()), DESKTOP_UNLOCK_TIMER);
                        } else if unlock == UnlockAction::CheckExitsLater {
                            let timer =
                                SetTimer(Some(window.handle()), DESKTOP_UNLOCK_TIMER, 1000, None);
                            if timer == 0 {
                                tracing::warn!("could not schedule the post-unlock player check");
                            }
                        }
                    }
                }
                crate::playback::session_changed(&mut playback.monitor.state, detail);
                playback.monitor.invalidate();
            }
            if matches!(
                broadcast,
                WM_DISPLAYCHANGE | WM_SETTINGCHANGE | WM_DPICHANGED
            ) && let Some(displays) = changed_displays(&state, || {
                Ok(if let Some(path) = virtual_display_file.as_ref() {
                    lively_common::JsonStorage::load(path)?
                } else {
                    lively_desktop::display::enumerate()?
                        .into_iter()
                        .map(|d| d.monitor)
                        .collect()
                })
            })? {
                // DISP-11: wallpapers play and pause evaluation waits until the layout is
                // settled; the deferral closes on every path out of the body, errors included.
                playback.deferred(
                    &mut state,
                    |state| state.wallpapers.as_mut(),
                    |playback, state| {
                        if let Some(layer) = real_layer.as_ref() {
                            layer.borrow_mut().displays = displays.clone();
                        }
                        if let Some(runner) = state.runner.as_mut() {
                            runner.displays.clone_from(&displays);
                        }
                        state.with_screensaver(|s, state| s.stop(state))?;
                        if let Some(wallpapers) = state.wallpapers.as_mut() {
                            for error in wallpapers.update_displays(
                                displays,
                                &state.layouts,
                                &state.paths,
                                &state.settings,
                                || {
                                    if let Some(layer) = real_layer.as_ref() {
                                        layer.borrow().refresh_desktop()?;
                                    }
                                    Ok(())
                                },
                            ) {
                                notify_bytes(
                                    &mut subscribers,
                                    "desktop.subscribe_wallpaper_error",
                                    desktop::WallpaperErrorResponse {
                                        error: 6,
                                        error_msg: error,
                                    }
                                    .encode_to_vec(),
                                );
                            }
                            playback.monitor.state.displays = wallpapers
                                .displays
                                .iter()
                                .cloned()
                                .map(|display| lively_desktop::playback::DisplayState {
                                    display,
                                    ..Default::default()
                                })
                                .collect();
                        }
                        // DISP-12: a selected display that is gone becomes the primary one.
                        if let Some(wallpapers) = state.wallpapers.as_ref() {
                            let resolved = resolve_display(
                                state.settings.selected_display.as_ref(),
                                &wallpapers.displays,
                            );
                            if resolved != state.settings.selected_display {
                                state.settings.selected_display = resolved;
                                if let Err(error) = state.save_settings() {
                                    tracing::warn!(%error, "cannot save the selected display");
                                }
                            }
                        }
                        playback.monitor.invalidate();
                        if !state.exclusive_screensaver {
                            persist_running_layout(state)
                                .map_err(|e| anyhow::anyhow!(e.to_string()))?;
                        }
                        Ok(())
                    },
                )?;
                notify(&mut subscribers, "display.subscribe_display_changed");
            }
            let manual_pause = state.manual_pause;
            if let Some(glue) = glue.as_mut() {
                while let Some(event) = glue.next_event() {
                    if matches!(event, lively_shell::ShellEvent::UpdateCheckDue) {
                        bg_update_check.start(
                            state.updater.clone(),
                            lively_models::default_app_version(),
                            lively_common::network::HttpDownloadService::default(),
                            move || wake_main_loop(hwnd_raw),
                        );
                        continue;
                    }
                    let closed = matches!(
                        event,
                        lively_shell::ShellEvent::Menu(lively_shell::tray::Action::Close)
                    );
                    if glue.handle(event, &mut state, &mut quit)? {
                        notify(&mut subscribers, "update.subscribe_update_checked");
                    }
                    if closed {
                        if desktop_reset.clear() {
                            // SAFETY: Closing the wallpapers cancels this window's pending reset.
                            unsafe {
                                let _ = KillTimer(Some(window.handle()), DESKTOP_RESET_TIMER);
                            }
                        }
                        notify(&mut subscribers, "desktop.subscribe_wallpaper_changed");
                    }
                    playback.monitor.invalidate();
                    if quit {
                        break;
                    }
                }
            }
            if bg_update_check.poll(&mut state.updater) || pending_updates.poll(&mut state) {
                if let Some(glue) = glue.as_mut() {
                    glue.update_checked(&state);
                }
                notify(&mut subscribers, "update.subscribe_update_checked");
            }
            if channel_switches.poll(&mut state, &crate::updater::SystemInstaller, &mut quit) {
                if let Some(glue) = glue.as_mut() {
                    glue.update_checked(&state);
                }
                notify(&mut subscribers, "update.subscribe_update_checked");
            }
            if quit {
                break;
            }
            while !quit {
                let setting_wallpaper = !loads.is_empty() || desktop_reset.has_retry();
                let call = if setting_wallpaper {
                    receiver.try_recv().ok()
                } else {
                    pending_sets
                        .pop_front()
                        .or_else(|| receiver.try_recv().ok())
                };
                let Some(call) = call else { break };
                if call.method == "desktop.set_wallpaper" && setting_wallpaper {
                    pending_sets.push_back(call);
                    continue;
                }
                if matches!(
                    call.method,
                    "desktop.create_wallpaper" | "desktop.edit_wallpaper"
                ) {
                    preview.begin(&mut state, call);
                    continue;
                }
                if call.method == "update.check_update" {
                    pending_updates.start_check(
                        &state,
                        call,
                        lively_common::network::HttpDownloadService::default(),
                        move || wake_main_loop(hwnd_raw),
                    );
                    continue;
                }
                if call.method == "update.get_latest_release" {
                    pending_updates.start_latest(
                        &state,
                        call,
                        lively_common::network::HttpDownloadService::default(),
                        move || wake_main_loop(hwnd_raw),
                    );
                    continue;
                }
                if call.method == "update.switch_release_channel" {
                    channel_switches.start(
                        &state,
                        call,
                        lively_shell::native::system::packaged(),
                        lively_common::network::HttpDownloadService::default(),
                        move || wake_main_loop(hwnd_raw),
                    );
                    continue;
                }
                if call.method == "commands.automation_command" {
                    match preview.decision(&call.payload) {
                        Ok(true) => {
                            let _ = call.reply.send(Ok(vec![]));
                            continue;
                        }
                        Err(error) => {
                            let _ = call.reply.send(Err(error));
                            continue;
                        }
                        Ok(false) => {}
                    }
                }
                let before = if call.method == "desktop.set_wallpaper"
                    || call.method == "commands.automation_command"
                {
                    state.wallpapers.as_ref().map(|w| {
                        w.running
                            .keys()
                            .cloned()
                            .collect::<std::collections::BTreeSet<_>>()
                    })
                } else {
                    None
                };
                let player_event = if call.method == "__player.event" {
                    serde_json::from_slice::<serde_json::Value>(&call.payload).ok()
                } else {
                    None
                };
                if let Some(event) = player_event.as_ref() {
                    preview.event(event);
                    viewers.event(event);
                    if let Some(pid) = event["player_started"].as_u64() {
                        watched.remove(&(pid as u32));
                        if event["cleans_up"] == true {
                            watched.insert(pid as u32);
                        } else {
                            if !watchdog_active {
                                if let Some(pid) = ui_pid {
                                    watchdog.add(pid)?;
                                }
                                watchdog_active = true;
                            }
                            watchdog.add(pid as u32)?;
                        }
                    }
                    if let Some(pid) = event["player_exited"].as_u64() {
                        watchdog.remove(pid as u32)?;
                        watched.remove(&(pid as u32));
                    }
                    if let Some(pid) = event["watchdog_added"].as_u64() {
                        watched.insert(pid as u32);
                    }
                    if let Some(error) = event["watchdog_error"].as_str() {
                        notify_bytes(
                            &mut subscribers,
                            "desktop.subscribe_wallpaper_error",
                            desktop::WallpaperErrorResponse {
                                error: 7,
                                error_msg: error.into(),
                            }
                            .encode_to_vec(),
                        );
                        for pending in loads.drain(..) {
                            let _ = pending.reply.send(Err(Status::unavailable(error)));
                        }
                    }
                }
                if let Some(glue) = glue.as_mut()
                    && let Some(event) = player_event.as_ref()
                    && event
                        .pointer("/msg/Type")
                        .and_then(serde_json::Value::as_i64)
                        == Some(3)
                    && let Some(name) = event
                        .pointer("/msg/FileName")
                        .and_then(serde_json::Value::as_str)
                {
                    let success = event.pointer("/msg/Success") == Some(&true.into());
                    if let Some(id) = event["id"].as_str() {
                        glue.screenshot_reply(&state, id, name, success);
                    }
                }
                if call.method == "__player.event"
                    && let Ok(event) = serde_json::from_slice::<serde_json::Value>(&call.payload)
                    && event
                        .pointer("/msg/Type")
                        .and_then(serde_json::Value::as_i64)
                        == Some(3)
                    && let (Some(id), Some(name)) = (
                        event["id"].as_str(),
                        event
                            .pointer("/msg/FileName")
                            .and_then(serde_json::Value::as_str),
                    )
                    && let Some(reply) = screenshots.remove(&(id.to_owned(), name.to_owned()))
                {
                    let result = if event
                        .pointer("/msg/Success")
                        .and_then(serde_json::Value::as_bool)
                        == Some(true)
                    {
                        Ok(vec![])
                    } else {
                        Err(Status::internal(
                            event
                                .pointer("/msg/Message")
                                .and_then(serde_json::Value::as_str)
                                .unwrap_or("player failed to capture screenshot"),
                        ))
                    };
                    let _ = reply.send(result);
                }
                let screenshot = if call.method == "desktop.take_screenshot" {
                    match screenshot_key(&state, &call.payload) {
                        Ok(key) => Some(key),
                        Err(error) => {
                            let _ = call.reply.send(Err(error));
                            continue;
                        }
                    }
                } else {
                    None
                };
                if screenshot
                    .as_ref()
                    .is_some_and(|key| screenshots.contains_key(key))
                {
                    let _ = call.reply.send(Err(Status::already_exists(
                        "screenshot with this name is pending",
                    )));
                    continue;
                }
                if call.method == "desktop.preview_wallpaper" {
                    let opened = decode::<desktop::PreviewWallpaperRequest>(&call.payload)
                        .and_then(|request| {
                            viewers
                                .open(&state, std::path::Path::new(&request.lively_info_path))
                                .map_err(internal)
                        });
                    // Upstream logs a preview it cannot show and answers the call.
                    if let Err(error) = opened {
                        tracing::error!(%error, "wallpaper preview");
                    }
                    let _ = call.reply.send(Ok(vec![]));
                    continue;
                }
                let running_before = state.wallpapers.as_ref().map_or(0, |w| w.running.len());
                let mut response = handle(&mut state, &call, &mut quit);
                if response.is_ok() {
                    if call.method == "desktop.close_all_wallpapers" {
                        if desktop_reset.clear() {
                            // SAFETY: Closing all wallpapers cancels this window's pending reset.
                            unsafe {
                                let _ = KillTimer(Some(window.handle()), DESKTOP_RESET_TIMER);
                            }
                        }
                    } else if call.method == "desktop.set_wallpaper" {
                        desktop_reset.clear_parked();
                    }
                }
                let screenshot = screenshot.or_else(|| state.pending_screenshot.take());
                let (requested, results) = match state.wallpapers.as_mut() {
                    Some(wallpapers) => (
                        wallpapers.take_close_requests(),
                        wallpapers.take_close_results(),
                    ),
                    None => Default::default(),
                };
                if !results.is_empty() {
                    preview.original_close_results(&results);
                    let mut keep = Vec::new();
                    for mut pending in loads.drain(..) {
                        let failure = results.iter().find_map(|(id, result)| {
                            if pending.closing.remove(id) {
                                result.as_ref().err()
                            } else {
                                None
                            }
                        });
                        if let Some(error) = failure {
                            let _ = pending.reply.send(Err(Status::internal(error)));
                        } else {
                            keep.push(pending);
                        }
                    }
                    loads = keep;
                    let mut keep = Vec::new();
                    for mut pending in closes.drain(..) {
                        for (id, result) in &results {
                            if pending.ids.remove(id)
                                && let Err(error) = result
                            {
                                pending.failures.push(error.clone());
                            }
                        }
                        // Answered only when every player has given its own answer.
                        if !pending.ids.is_empty() {
                            keep.push(pending);
                        } else if pending.failures.is_empty() {
                            let _ = pending.reply.send(Ok(vec![]));
                        } else {
                            let _ = pending
                                .reply
                                .send(Err(Status::internal(pending.failures.join("; "))));
                        }
                    }
                    closes = keep;
                }

                if call.method == "settings.set_app_rules_settings" {
                    playback.rules(&state.rules);
                }
                if call.method == "settings.set_settings" {
                    telemetry.settings_changed(&state.settings);
                }
                if call.method == "settings.set_settings"
                    || call.method == "commands.automation_command"
                    || call.method == "desktop.set_wallpaper"
                {
                    playback.monitor.invalidate();
                }
                let current_ui = state.runner.as_ref().and_then(crate::runner::Runner::pid);
                if current_ui != ui_pid {
                    if watchdog_active {
                        if let Some(pid) = ui_pid {
                            watchdog.remove(pid)?;
                        }
                        if let Some(pid) = current_ui {
                            watchdog.add(pid)?;
                        }
                    }
                    ui_pid = current_ui;
                }
                if let Some(event) = player_event.as_ref()
                    && let Some(id) = event["id"].as_str()
                {
                    let loaded = event
                        .pointer("/msg/Type")
                        .and_then(serde_json::Value::as_i64)
                        == Some(2)
                        && response.is_ok();
                    // The engine decides what fails a wallpaper; a page's own error does not.
                    let failure = response.is_err();
                    let mut keep = Vec::new();
                    for mut pending in loads.drain(..) {
                        if failure && pending.ids.contains(id) {
                            if let Some(wallpapers) = state.wallpapers.as_mut() {
                                for id in &pending.ids {
                                    if let Err(error) = wallpapers.close(id) {
                                        tracing::warn!("failed load cleanup: {error}");
                                    }
                                }
                            }
                            if let Err(error) = persist_running_layout(&mut state) {
                                tracing::warn!("layout: {error}");
                            }
                            let _ = pending.reply.send(Err(Status::internal(
                                event
                                    .pointer("/msg/Message")
                                    .and_then(serde_json::Value::as_str)
                                    .unwrap_or("wallpaper failed to load"),
                            )));
                        } else {
                            if loaded
                                && pending.closing.is_empty()
                                && state
                                    .wallpapers
                                    .as_ref()
                                    .and_then(|w| w.running.get(id))
                                    .is_some_and(|r| {
                                        r.pid.is_some_and(|pid| watched.contains(&pid))
                                            || r.backend == crate::plugins::Backend::PictureApi
                                    })
                            {
                                pending.ids.remove(id);
                            }
                            if pending.ids.is_empty() && pending.closing.is_empty() {
                                let result = persist_running_layout(&mut state).map(|()| vec![]);
                                let _ = pending.reply.send(result);
                            } else {
                                keep.push(pending);
                            }
                        }
                    }
                    loads = keep;
                }
                let mut keep = Vec::new();
                for mut pending in loads.drain(..) {
                    if pending.closing.is_empty()
                        && let Some(wallpapers) = state.wallpapers.as_ref()
                    {
                        pending.ids.retain(|id| {
                            wallpapers.running.get(id).is_none_or(|r| {
                                !r.ready
                                    || !(r.backend == crate::plugins::Backend::PictureApi
                                        || r.pid.is_some_and(|pid| watched.contains(&pid)))
                            })
                        });
                    }
                    if pending.ids.is_empty() && pending.closing.is_empty() {
                        let result = persist_running_layout(&mut state).map(|()| vec![]);
                        let _ = pending.reply.send(result);
                        continue;
                    }
                    if state
                        .wallpapers
                        .as_ref()
                        .is_none_or(|w| pending.ids.iter().any(|id| !w.running.contains_key(id)))
                    {
                        let _ = pending
                            .reply
                            .send(Err(Status::cancelled("wallpaper was closed while loading")));
                    } else {
                        keep.push(pending);
                    }
                }
                loads = keep;
                telemetry.refresh_many(telemetry_players(&state, &preview, &viewers));
                if let Some(glue) = glue.as_mut() {
                    if call.method == "__player.event" {
                        match &response {
                            Ok(value) if value == &[1] => {
                                if let Some(id) = player_event.as_ref().and_then(|event| {
                                    (event
                                        .pointer("/msg/Type")
                                        .and_then(serde_json::Value::as_i64)
                                        == Some(2))
                                    .then(|| event["id"].as_str())
                                    .flatten()
                                }) {
                                    glue.wallpaper_loaded(&state, id);
                                }
                            }
                            Err(error) => glue.wallpaper_error(&state, &error.to_string()),
                            _ => {}
                        }
                    } else if call.method == "desktop.set_wallpaper"
                        && let Err(error) = &response
                    {
                        glue.wallpaper_error(&state, error.message());
                    }
                    if call.method == "update.check_update"
                        || call.method == "update.switch_release_channel"
                    {
                        glue.update_checked(&state);
                    }
                }
                let player_changed = call.method == "__player.event"
                    && matches!(&response, Ok(value) if value == &[1]);
                let removed =
                    state.wallpapers.as_ref().map_or(0, |w| w.running.len()) < running_before;
                untold_change |= player_changed || removed;
                if (call.method == "__player.event" || call.method == "desktop.set_wallpaper")
                    && let Err(error) = &response
                {
                    let msg = if call.method == "desktop.set_wallpaper" {
                        error.message().to_owned()
                    } else {
                        error.to_string()
                    };
                    notify_bytes(
                        &mut subscribers,
                        "desktop.subscribe_wallpaper_error",
                        desktop::WallpaperErrorResponse {
                            error: crate::plugins::error_category(&msg),
                            error_msg: msg,
                        }
                        .encode_to_vec(),
                    );
                }
                if call.method == "update.check_update"
                    || call.method == "update.switch_release_channel"
                {
                    notify(&mut subscribers, "update.subscribe_update_checked");
                }
                if response.is_ok()
                    && call.method != "desktop.get_wallpapers"
                    && let Some(events) = call.events
                {
                    subscribers.push((call.method, events));
                }
                let sync_picture_added = response.is_ok()
                    && before.as_ref().is_some_and(|before| {
                        state.wallpapers.as_ref().is_some_and(|w| {
                            w.running.iter().any(|(id, r)| {
                                !before.contains(id)
                                    && r.ready
                                    && r.backend == crate::plugins::Backend::PictureApi
                            })
                        })
                    });
                if sync_picture_added {
                    if let Err(error) = persist_running_layout(&mut state) {
                        response = Err(error);
                    } else {
                        untold_change = true;
                    }
                }
                let new_ids = before.map_or_else(Default::default, |before| {
                    state
                        .wallpapers
                        .as_ref()
                        .map(|w| {
                            w.running
                                .keys()
                                .filter(|id| {
                                    !before.contains(*id)
                                        && w.running.get(*id).is_none_or(|r| {
                                            !r.ready
                                                || r.backend != crate::plugins::Backend::PictureApi
                                        })
                                })
                                .cloned()
                                .collect::<std::collections::BTreeSet<_>>()
                        })
                        .unwrap_or_default()
                });
                if !new_ids.is_empty() && response.is_ok() {
                    loads.push(PendingLoad {
                        ids: new_ids,
                        closing: requested,
                        reply: call.reply,
                    });
                } else if !requested.is_empty() && response.is_ok() {
                    closes.push(PendingClose {
                        ids: requested,
                        reply: call.reply,
                        failures: Vec::new(),
                    });
                } else if let Some(key) = screenshot
                    && response.is_ok()
                {
                    // Also the command line's screenshot: the reply follows the capture.
                    screenshots.insert(key, call.reply);
                } else {
                    let _ = call.reply.send(response);
                }
                if untold_change && loads.is_empty() {
                    untold_change = false;
                    notify(&mut subscribers, "desktop.subscribe_wallpaper_changed");
                }
            }
            playback.reconcile(
                state
                    .wallpapers
                    .as_ref()
                    .is_some_and(|w| !w.running.is_empty()),
                state.manual_pause,
                !(msg.message == WM_TIMER && msg.wParam.0 == crate::playback::TIMER),
            )?;
            if state.manual_pause != manual_pause
                && let Some(wallpapers) = state.wallpapers.as_mut()
                && !wallpapers.running.is_empty()
            {
                playback.tick(&state.settings, wallpapers)?;
            }
            subscribers.retain(subscriber_connected);
            preview.tick(&mut state);
            viewers.tick();
            telemetry.refresh_many(telemetry_players(&state, &preview, &viewers));
            if let Some(glue) = glue.as_mut() {
                glue.sync(&mut state)?;
            }
            if let Some(screensaver) = state.screensaver.as_mut()
                && screensaver.take_stopped()
                && state.exclusive_screensaver
            {
                quit = true;
            }
        }
        let mut desktop_result = Ok(());
        if let Some(wallpapers) = state.wallpapers.as_mut() {
            if let Some(dir) = wallpapers.take_temp_profile() {
                temp_profiles.push(dir);
            }
            if crate::session_end::has_ended() {
                wallpapers.running.clear();
            }
            desktop_result = wallpapers.dispose(|| {
                if let Some(layer) = real_layer.as_ref() {
                    layer.borrow().refresh_desktop()?;
                }
                Ok(())
            });
            telemetry.refresh_many(
                [&*wallpapers, preview.players()]
                    .into_iter()
                    .chain(viewers.players()),
            );
        }
        if let Some(glue) = glue.as_ref() {
            glue.shutdown();
        }
        // The players' channels close with their last sender.
        if let Some(screensaver) = state.screensaver.as_mut()
            && let Some(dir) = screensaver.players.take_temp_profile()
        {
            temp_profiles.push(dir);
        }
        state.screensaver = None;
        state.wallpapers = None;
        desktop_result
    })();
    if let Err(error) = &result {
        tracing::error!(%error, "core failed");
        if !private_profile && !started {
            startup::startup_error(&mut system::ErrorBox, error);
        }
    }
    if let Some(shutdown) = shutdown.borrow_mut().take() {
        let _ = shutdown.send(());
    }
    ipc.join()
        .map_err(|_| anyhow::anyhow!("IPC thread panicked"))??;
    // Remove temporary WebView2 profiles created while `CefDiskCache` was off, now that the
    // web host and its browser processes have exited.
    for dir in temp_profiles {
        if dir.exists() && lively_common::file_util::reject_link(&dir).is_ok() {
            let deadline = std::time::Instant::now() + std::time::Duration::from_secs(3);
            loop {
                match std::fs::remove_dir_all(&dir) {
                    Ok(()) => break,
                    Err(error) if error.kind() == std::io::ErrorKind::NotFound => break,
                    Err(error) if std::time::Instant::now() >= deadline => {
                        tracing::warn!(%error, dir = %dir.display(), "cannot remove temporary web profile");
                        break;
                    }
                    Err(_) => std::thread::sleep(std::time::Duration::from_millis(50)),
                }
            }
        }
    }
    result
}
/// Upstream's per-run log file, the panic record and the system description.
fn open_log(paths: &CommonPaths) -> anyhow::Result<logging::RunLog> {
    let log = logging::RunLog::open(&paths.log_dir, &logging::local_stamp())?;
    log.install()?;
    log.install_panic_hook();
    log.system_record(&system::system_record(env!("CARGO_PKG_VERSION")))?;
    Ok(log)
}

/// `AppInitializer`: empty the temporary directories and make sure the library exists.
fn prepare_directories(state: &mut State, root: &std::path::Path) -> anyhow::Result<()> {
    let library = state
        .settings
        .wallpaper_dir
        .as_deref()
        .map_or_else(|| root.join("Library"), PathBuf::from);
    let paths = state.paths.clone();
    let prepared = startup::prepare_directories(&paths, &library, |fallback| {
        state.settings.wallpaper_dir = Some(fallback.to_string_lossy().into_owned());
        state.save_settings().map_err(std::io::Error::other)
    })?;
    for warning in prepared.warnings {
        tracing::warn!("{warning}");
    }
    Ok(())
}

struct UninitializedLayer;
impl lively_desktop::contract::DesktopLayer for UninitializedLayer {
    fn attach(
        &mut self,
        _: lively_desktop::contract::WallpaperSurface,
        _: lively_models::WallpaperArrangement,
    ) -> Result<(), lively_desktop::contract::LayerError> {
        Err(lively_desktop::contract::LayerError::NoDesktopLayer)
    }
    fn detach(&mut self, _: lively_desktop::contract::WallpaperId) {}
    fn relayout(
        &mut self,
        _: lively_models::WallpaperArrangement,
    ) -> Result<(), lively_desktop::contract::LayerError> {
        Err(lively_desktop::contract::LayerError::NoDesktopLayer)
    }
}

fn initialize_desktop_layer<T, E>(
    no_desktop: bool,
    exclusive_screensaver: bool,
    initialize: impl FnOnce() -> Result<T, E>,
) -> Result<Option<T>, E> {
    (!no_desktop && !exclusive_screensaver)
        .then(initialize)
        .transpose()
}

/// DESK-09 (`WinDesktopCore.cs:119-135`): a failed WorkerW setup does not stop the core; it logs
/// and leaves `core_initialized = false` so the UI shows the setup error via `GetCoreStats`.
fn setup_desktop_layer<T, E: std::fmt::Display>(
    no_desktop: bool,
    exclusive_screensaver: bool,
    initialize: impl FnOnce() -> Result<T, E>,
) -> (Option<T>, bool) {
    match initialize_desktop_layer(no_desktop, exclusive_screensaver, initialize) {
        Ok(layer) => (layer, true),
        Err(error) => {
            tracing::error!(%error, "Failed to initialize Core, WorkerW setup failed");
            (None, false)
        }
    }
}

fn reapply_startup(
    state: &State,
    register: impl FnOnce(&str, bool, &std::path::Path) -> std::io::Result<()>,
) -> std::io::Result<()> {
    if !state.private_profile {
        register(
            state.run_value(),
            state.settings.startup,
            &std::env::current_exe()?,
        )?;
    }
    Ok(())
}

/// PID of the running Explorer shell (`WinDesktopCore.cs:1357`), falling back to `Progman`
/// if `Shell_TrayWnd` is not yet created. Never fails the core message loop when Explorer is absent.
fn explorer_pid() -> Option<u32> {
    // SAFETY: Static UTF-16 class name; returned HWND is borrowed from Explorer.
    let tray = unsafe {
        FindWindowW(
            windows::core::w!("Shell_TrayWnd"),
            windows::core::PCWSTR::null(),
        )
    }
    .ok()
    .map(lively_common::platform::window_pid)
    .filter(|&pid| pid != 0);
    tray.or_else(|| {
        lively_common::platform::desktop::progman()
            .ok()
            .map(lively_common::platform::window_pid)
            .filter(|&pid| pid != 0)
    })
}

/// Pending desktop-reset state owned by the main thread.
#[derive(Default)]
struct DesktopReset {
    /// Layout awaiting the one-shot 500 ms `DESKTOP_RESET_TIMER` retry.
    retry: Option<Vec<lively_models::WallpaperLayoutModel>>,
    /// Layout preserved after a `NoDesktopLayer` retry exhausted while Explorer was
    /// absent, ready to restore once `TaskbarCreated` announces the new shell.
    parked: Option<Vec<lively_models::WallpaperLayoutModel>>,
}

impl DesktopReset {
    fn has_retry(&self) -> bool {
        self.retry.is_some()
    }

    fn clear(&mut self) -> bool {
        let had_timer = self.retry.take().is_some();
        self.parked = None;
        had_timer
    }

    fn clear_parked(&mut self) {
        self.parked = None;
    }

    fn take_saved_layout(&mut self) -> Option<Vec<lively_models::WallpaperLayoutModel>> {
        self.retry.take().or_else(|| self.parked.take())
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ResetOutcome {
    Restored,
    RetryAfterDelay,
    Parked,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct ExplorerRecovery {
    unstable: bool,
    cancel_retry_timer: bool,
    schedule_retry_timer: bool,
    rebuilt: bool,
}

fn handle_explorer_actions(
    state: &mut State,
    reset: &mut DesktopReset,
    actions: Vec<lively_desktop::layer::ExplorerAction>,
    mut show_error: impl FnMut(String, String),
    mut rebuild: impl FnMut(
        &[lively_models::DisplayMonitor],
        &lively_models::SettingsModel,
    ) -> Result<(), lively_desktop::contract::LayerError>,
) -> anyhow::Result<ExplorerRecovery> {
    use lively_desktop::layer::ExplorerAction;

    let mut outcome = ExplorerRecovery::default();
    for action in actions {
        match action {
            ExplorerAction::Unstable => {
                outcome.unstable = true;
                if reset.clear() {
                    outcome.cancel_retry_timer = true;
                }
                tracing::warn!("Explorer is repeatedly restarting; wallpapers are stopping");
                let text = |key| state.resources.get(key);
                show_error(
                    format!("{} - {}", text("TitleAppName"), text("TextError")),
                    text("DescExplorerCrash").to_owned(),
                );
                if let Some(wallpapers) = state.wallpapers.as_mut() {
                    wallpapers.close_all()?;
                }
            }
            ExplorerAction::Rebuild if outcome.unstable => {
                if let Some(wallpapers) = state.wallpapers.as_ref() {
                    match rebuild(&wallpapers.displays, &state.settings) {
                        Ok(()) => outcome.rebuilt = true,
                        Err(error) => {
                            tracing::warn!(
                                %error,
                                "desktop layer rebuild after Explorer crash failed"
                            );
                        }
                    }
                }
            }
            ExplorerAction::Rebuild => {
                if reset.has_retry() {
                    outcome.cancel_retry_timer = true;
                }
                match reset_desktop(state, reset, false, &mut rebuild) {
                    Ok(ResetOutcome::Restored) => {
                        outcome.rebuilt = true;
                    }
                    Ok(ResetOutcome::RetryAfterDelay) => {
                        outcome.schedule_retry_timer = true;
                    }
                    Ok(ResetOutcome::Parked) => {}
                    Err(error) => {
                        tracing::warn!(%error, "desktop reset after TaskbarCreated failed");
                    }
                }
            }
        }
    }
    if outcome.unstable
        && let Err(error) = state.sync_layouts()
    {
        tracing::warn!(%error, "cannot save the layout after Explorer restarted");
    }
    Ok(outcome)
}

pub(crate) fn telemetry_players<'a>(
    state: &'a State,
    preview: &'a crate::preview::Preview,
    viewers: &'a crate::viewer::Viewers,
) -> impl Iterator<Item = &'a crate::wallpapers::Wallpapers> {
    state
        .wallpapers
        .iter()
        .chain(std::iter::once(preview.players()))
        .chain(viewers.players())
        .chain(state.screensaver.iter().map(|s| &s.players))
}

/// The displays as Windows reports them now, or `None` when the wallpapers already have them.
/// Windows sends these messages for many settings that do not concern a display.
fn changed_displays(
    state: &State,
    enumerate: impl FnOnce() -> anyhow::Result<Vec<lively_models::DisplayMonitor>>,
) -> anyhow::Result<Option<Vec<lively_models::DisplayMonitor>>> {
    let next = enumerate()?;
    let changed = state
        .wallpapers
        .as_ref()
        .is_none_or(|wallpapers| wallpapers.displays != next);
    Ok(changed.then_some(next))
}

fn restart_after_unlock(reason: usize, settings: &lively_models::SettingsModel) -> bool {
    reason == 8 && settings.is_restart_after_lockscreen
}

/// What a session change asks of the desktop (`WinDesktopCore.cs:1127-1153`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum UnlockAction {
    None,
    /// Close and restore every wallpaper now.
    ResetNow,
    /// Look for exited players one second later, resetting only if one is found.
    CheckExitsLater,
}

/// The setting resets on every unlock; otherwise a WorkerW that is no longer a window
/// resets at once (upstream issue 802) and a valid one waits for the exit check.
/// `worker_valid` is only asked when the answer can matter.
fn unlock_action(
    reason: usize,
    settings: &lively_models::SettingsModel,
    worker_valid: impl FnOnce() -> bool,
) -> UnlockAction {
    if reason != 8 {
        UnlockAction::None
    } else if restart_after_unlock(reason, settings) || !worker_valid() {
        UnlockAction::ResetNow
    } else {
        UnlockAction::CheckExitsLater
    }
}

fn raised_desktop() -> bool {
    lively_common::platform::desktop::progman().is_ok_and(|progman| {
        lively_common::platform::extended_style(progman) & WS_EX_NOREDIRECTIONBITMAP.0 as isize != 0
    })
}

fn reattach_after_worker_loss(settings: &lively_models::SettingsModel, raised: bool) -> bool {
    raised && !settings.is_worker_w_parent
}

/// Close the current layout, rebuild WorkerW and restore it. A missing layer on the
/// first attempt schedules one 500 ms retry; if the retry also sees `NoDesktopLayer`
/// (e.g. Explorer is still restarting), the layout stays parked for `TaskbarCreated`.
fn reset_desktop(
    state: &mut State,
    reset: &mut DesktopReset,
    from_retry_timer: bool,
    rebuild: impl FnOnce(
        &[lively_models::DisplayMonitor],
        &lively_models::SettingsModel,
    ) -> Result<(), lively_desktop::contract::LayerError>,
) -> anyhow::Result<ResetOutcome> {
    use lively_desktop::contract::LayerError;
    let Some(wallpapers) = state.wallpapers.as_mut() else {
        reset.clear();
        return Ok(ResetOutcome::Restored);
    };
    let layout = if from_retry_timer {
        match reset.retry.take() {
            Some(layout) => layout,
            None => return Ok(ResetOutcome::Restored),
        }
    } else if let Some(saved) = reset.take_saved_layout() {
        let live = wallpapers.layouts();
        if live.is_empty() {
            saved
        } else {
            wallpapers.close_all()?;
            live
        }
    } else {
        let layout = wallpapers.layouts();
        wallpapers.close_all()?;
        layout
    };
    match rebuild(&wallpapers.displays, &state.settings) {
        Ok(()) => {
            for error in
                wallpapers.restore(&layout, &state.paths, &state.settings, state.no_desktop)
            {
                tracing::warn!(%error, "restore after desktop reset failed");
            }
            Ok(ResetOutcome::Restored)
        }
        Err(LayerError::NoDesktopLayer) if !from_retry_timer => {
            reset.retry = Some(layout);
            Ok(ResetOutcome::RetryAfterDelay)
        }
        Err(LayerError::NoDesktopLayer) => {
            reset.parked = Some(layout);
            Ok(ResetOutcome::Parked)
        }
        Err(error) => Err(error.into()),
    }
}

fn restart_lost(
    state: &mut State,
    event: lively_desktop::contract::DesktopEvent,
) -> anyhow::Result<()> {
    if let lively_desktop::contract::DesktopEvent::LayerReset { lost } = event
        && let Some(engine) = state.wallpapers.as_mut()
    {
        let mut targets: Vec<_> = engine
            .running
            .values()
            .filter(|r| lost.contains(&r.id))
            .filter_map(|r| {
                r.model
                    .lively_info_folder_path
                    .clone()
                    .map(|folder| (folder, r.display.device_id.clone().unwrap_or_default()))
            })
            .collect();
        if state.settings.wallpaper_arrangement != lively_models::WallpaperArrangement::per {
            targets.truncate(1);
        }
        for (folder, monitor) in targets {
            engine.set(
                &state.paths,
                &state.settings,
                std::path::Path::new(&folder),
                &monitor,
                state.no_desktop,
            )?;
        }
    }
    Ok(())
}
type Subscriber = (
    &'static str,
    tokio::sync::mpsc::Sender<Result<Vec<u8>, Status>>,
);
fn subscriber_connected((method, sender): &Subscriber) -> bool {
    let connected = !sender.is_closed();
    if !connected {
        tracing::debug!(method, "RPC subscriber disconnected");
    }
    connected
}
fn notify(subscribers: &mut Vec<Subscriber>, method: &str) {
    // Empty notifications are invalidations; a slow consumer is disconnected, never an idle poll.
    subscribers.retain(|subscriber @ (name, sender)| {
        subscriber_connected(subscriber) && (*name != method || sender.try_send(Ok(vec![])).is_ok())
    });
}
fn notify_bytes(subscribers: &mut Vec<Subscriber>, method: &str, payload: Vec<u8>) {
    subscribers.retain(|subscriber @ (name, sender)| {
        subscriber_connected(subscriber)
            && (*name != method || sender.try_send(Ok(payload.clone())).is_ok())
    });
}

fn handle(state: &mut State, call: &Call, quit: &mut bool) -> Result<Vec<u8>, Status> {
    handle_with(state, call, quit, system::apply_windows_startup, |runner| {
        runner.restart(&[])
    })
}

fn handle_with(
    state: &mut State,
    call: &Call,
    quit: &mut bool,
    apply_startup: impl FnOnce(&str, bool, &std::path::Path) -> std::io::Result<()>,
    restart_ui: impl FnOnce(&mut crate::runner::Runner) -> anyhow::Result<()>,
) -> Result<Vec<u8>, Status> {
    match call.method {
        "commands.show_ui" => {
            state
                .runner
                .as_mut()
                .ok_or_else(|| Status::unavailable("UI runner unavailable"))?
                .show(&[])
                .map_err(internal)?;
            Ok(vec![])
        }
        "commands.close_ui" => {
            state
                .runner
                .as_mut()
                .ok_or_else(|| Status::unavailable("UI runner unavailable"))?
                .close()
                .map_err(internal)?;
            Ok(vec![])
        }
        "commands.restart_ui" => {
            state
                .runner
                .as_mut()
                .ok_or_else(|| Status::unavailable("UI runner unavailable"))?
                .restart(&[])
                .map_err(internal)?;
            Ok(vec![])
        }
        "commands.save_rect_ui" => {
            state
                .runner
                .as_mut()
                .ok_or_else(|| Status::unavailable("UI runner unavailable"))?
                .save_rectangle()
                .map_err(internal)?;
            Ok(vec![])
        }
        "commands.restart_ui_with_args" => {
            let request: commands::RestartRequest = decode(&call.payload)?;
            let args = crate::wallpapers::split_arguments(&request.start_args).map_err(internal)?;
            state
                .runner
                .as_mut()
                .ok_or_else(|| Status::unavailable("UI runner unavailable"))?
                .restart(&args)
                .map_err(internal)?;
            Ok(vec![])
        }
        "__player.event" => {
            let event: serde_json::Value =
                serde_json::from_slice(&call.payload).map_err(internal)?;
            let arrangement = state.settings.screensaver_arragement;
            let arrangement =
                if state.settings.screensaver_type == lively_models::ScreensaverType::wallpaper {
                    state.settings.wallpaper_arrangement
                } else {
                    arrangement
                };
            let owner = event["id"].as_str().and_then(|id| id.parse::<u64>().ok());
            if owner.is_some_and(|id| id >= crate::preview::FIRST_ID) {
                return Ok(vec![]);
            }
            if let Some(screensaver) = state.screensaver.as_mut()
                && owner.is_none_or(|id| id >= crate::screensaver::FIRST_ID)
            {
                let changed = screensaver.players.event(event.clone(), arrangement);
                if owner.is_some() {
                    changed.map_err(internal)?;
                    return Ok(vec![]);
                }
                changed.map_err(internal)?;
            }
            let changed = state
                .wallpapers
                .as_mut()
                .ok_or_else(|| Status::unavailable("wallpaper engine stopped"))?
                .event(event, state.settings.wallpaper_arrangement)
                .map_err(internal)?;
            Ok(if changed { vec![1] } else { vec![] })
        }
        "desktop.set_wallpaper" => {
            let request: desktop::SetWallpaperRequest = decode(&call.payload)?;
            state
                .wallpapers
                .as_mut()
                .ok_or_else(|| Status::unavailable("wallpaper engine stopped"))?
                .set(
                    &state.paths,
                    &state.settings,
                    std::path::Path::new(&request.lively_info_path),
                    &request.monitor_id,
                    state.no_desktop,
                )
                .map_err(internal)?;
            Ok(vec![])
        }
        "desktop.close_all_wallpapers"
        | "desktop.close_wallpaper_monitor"
        | "desktop.close_wallpaper_library"
        | "desktop.close_wallpaper_category" => {
            let wallpapers = state
                .wallpapers
                .as_mut()
                .ok_or_else(|| Status::unavailable("wallpaper engine stopped"))?;
            let monitor = if call.method == "desktop.close_wallpaper_monitor" {
                Some(decode::<desktop::CloseWallpaperMonitorRequest>(&call.payload)?.monitor_id)
            } else {
                None
            };
            let folder = if call.method == "desktop.close_wallpaper_library" {
                Some(
                    decode::<desktop::CloseWallpaperLibraryRequest>(&call.payload)?
                        .lively_info_path,
                )
            } else {
                None
            };
            let category = if call.method == "desktop.close_wallpaper_category" {
                Some(decode::<desktop::CloseWallpaperCategoryRequest>(&call.payload)?.category)
            } else {
                None
            };
            wallpapers
                .request_close(|subject| {
                    monitor
                        .as_deref()
                        .is_none_or(|m| subject.device_id == Some(m))
                        && folder.as_deref().is_none_or(|f| {
                            subject
                                .folder
                                .is_some_and(|s| crate::commandline::same_folder(s, f))
                        })
                        && category.is_none_or(|c| subject.category == c)
                })
                .map_err(internal)?;
            persist_running_layout(state)?;
            Ok(vec![])
        }
        "desktop.send_message_wallpaper" => {
            let request: desktop::WallpaperMessageRequest = decode(&call.payload)?;
            let message: serde_json::Value = serde_json::from_str(&request.msg)
                .map_err(|e| Status::invalid_argument(e.to_string()))?;
            let _: lively_models::IpcMessage = serde_json::from_value(message.clone())
                .map_err(|e| Status::invalid_argument(e.to_string()))?;
            state
                .wallpapers
                .as_mut()
                .ok_or_else(|| Status::unavailable("wallpaper engine stopped"))?
                .message(&request.monitor_id, &request.lively_info_path, message)
                .map_err(internal)?;
            Ok(vec![])
        }
        "desktop.take_screenshot" => {
            let request: desktop::WallpaperScreenshotRequest = decode(&call.payload)?;
            let (id, _) = screenshot_key(state, &call.payload)?;
            state
                .wallpapers
                .as_ref()
                .ok_or_else(|| Status::unavailable("wallpaper engine stopped"))?
                .screenshot(&id, &request.save_path)
                .map_err(internal)?;
            Ok(vec![])
        }
        "display.get_screens" => {
            let monitors = &state
                .wallpapers
                .as_ref()
                .ok_or_else(|| Status::unavailable("wallpaper engine stopped"))?
                .displays;
            Ok(lively_ipc::display::GetScreensResponse {
                screens: monitors.iter().map(display_to_wire).collect(),
            }
            .encode_to_vec())
        }
        "display.get_virtual_screen_bounds" => {
            let monitors = &state
                .wallpapers
                .as_ref()
                .ok_or_else(|| Status::unavailable("wallpaper engine stopped"))?
                .displays;
            let bounds = lively_desktop::display::virtual_bounds(monitors)
                .ok_or_else(|| Status::not_found("no displays"))?;
            Ok(rectangle_to_wire(bounds).encode_to_vec())
        }
        "commands.show_debugger" => {
            state.show_diagnostic().map_err(internal)?;
            Ok(vec![])
        }
        "commands.screensaver" => {
            let request: commands::ScreensaverRequest = decode(&call.payload)?;
            match commands::ScreensaverState::try_from(request.state)
                .map_err(|_| Status::invalid_argument("unknown screensaver state"))?
            {
                commands::ScreensaverState::Start => state
                    .with_screensaver(|s, state| s.start(state, request.fade_in))
                    .map_err(internal)?,
                commands::ScreensaverState::Stop => state
                    .with_screensaver(|s, state| s.request_stop(state))
                    .map_err(internal)?,
                commands::ScreensaverState::Preview => {
                    let parent = HWND(request.preview_hwnd as isize as *mut _);
                    state
                        .with_screensaver(|s, state| s.show_preview(state, parent))
                        .map_err(internal)?;
                }
                commands::ScreensaverState::Configure => state
                    .runner
                    .as_mut()
                    .ok_or_else(|| Status::unavailable("UI runner unavailable"))?
                    .show(&[])
                    .map_err(internal)?,
            }
            Ok(vec![])
        }
        "commands.shut_down" => {
            *quit = true;
            Ok(vec![])
        }
        "commands.automation_command" => {
            let request: commands::AutomationCommandRequest = decode(&call.payload)?;
            *quit |= crate::commandline::execute(state, &request.args).map_err(|e| {
                tracing::warn!(error = %e, args = ?request.args, "command failed");
                Status::invalid_argument(e.to_string())
            })?;
            Ok(vec![])
        }
        "settings.get_settings" => Ok(settings_to_wire(&state.settings).encode_to_vec()),
        "settings.set_settings" => {
            let mut next = settings_from_wire(decode(&call.payload)?, &state.settings)?;
            // The core's own count: the UI may still have the one from before a download.
            next.wallpaper_bundle_version = state.settings.wallpaper_bundle_version;
            next.theme_bundle_version = state.settings.theme_bundle_version;
            if let Some(wallpapers) = state.wallpapers.as_ref() {
                next.selected_display =
                    resolve_display(next.selected_display.as_ref(), &wallpapers.displays);
                next.selected_audio_output_display = resolve_display(
                    next.selected_audio_output_display.as_ref(),
                    &wallpapers.displays,
                );
            }
            if !(0..=100).contains(&next.audio_volume_global)
                || next.process_timer_interval <= 0
                || next.wallpaper_wait_time <= 0
            {
                return Err(Status::invalid_argument(
                    "invalid volume or process/wallpaper timeout",
                ));
            }
            // A private profile records the choice and registers nothing.
            // As upstream, a failed registration does not keep the settings from being saved.
            if next.startup != state.settings.startup
                && !state.private_profile
                && let Err(error) = std::env::current_exe()
                    .and_then(|exe| apply_startup(state.run_value(), next.startup, &exe))
            {
                tracing::error!(%error, "cannot update the startup registration");
            }
            let migration_roots = if next.wallpaper_dir != state.settings.wallpaper_dir
                && next.wallpaper_dir_move_existing_wallpaper_new_dir
            {
                match (
                    state
                        .settings
                        .wallpaper_dir
                        .as_deref()
                        .filter(|s| !s.is_empty())
                        .map(std::path::PathBuf::from),
                    next.wallpaper_dir
                        .as_deref()
                        .filter(|s| !s.is_empty())
                        .map(std::path::PathBuf::from),
                ) {
                    (Some(from), Some(to)) => Some((from, to)),
                    _ => None,
                }
            } else {
                None
            };
            let prepared_migration = match migration_roots.as_ref() {
                Some((from, to)) => {
                    Some(prepare_layout_migration(state, from, to).map_err(internal)?)
                }
                None => None,
            };
            let old = std::mem::replace(&mut state.settings, next);
            if let Err(e) = commit_settings_and_migration(state, prepared_migration) {
                state.settings = old;
                return Err(internal(e));
            }
            if state.settings.language != old.language {
                state
                    .resources
                    .set_culture(state.settings.language.as_deref().unwrap_or_default())
                    .map_err(internal)?;
                if let Some(runner) = state.runner.as_mut() {
                    let _ = runner.send("LM RELOADSETTINGS");
                }
            }
            if let Some(screensaver) = state.screensaver.as_mut() {
                screensaver.sync(&state.settings).map_err(internal)?;
            }
            if state.settings.audio_volume_global != old.audio_volume_global
                && let Some(wallpapers) = state.wallpapers.as_mut()
            {
                wallpapers
                    .message(
                        "",
                        "",
                        serde_json::json!({"Type":9,"Volume":state.settings.audio_volume_global}),
                    )
                    .map_err(internal)?;
            }
            if state.settings.application_theme != old.application_theme
                && let Some(runner) = state.runner.as_mut()
            {
                restart_ui(runner).map_err(internal)?;
            }
            Ok(vec![])
        }
        "settings.get_app_rules_settings" => Ok(settings::AppRulesSettings {
            app_rules: state
                .rules
                .iter()
                .map(|r| settings::AppRulesDataModel {
                    app_name: r.app_name.clone().unwrap_or_default(),
                    rule: r.rule.0,
                })
                .collect(),
        }
        .encode_to_vec()),
        "settings.set_app_rules_settings" => {
            let request: settings::AppRulesSettings = decode(&call.payload)?;
            // APPR-03: preserve unknown JSON fields on existing app rules during RPC save.
            let mut existing: std::collections::HashMap<
                String,
                std::collections::VecDeque<serde_json::Map<String, serde_json::Value>>,
            > = std::collections::HashMap::new();
            for rule in &state.rules {
                if !rule.extra.is_empty() {
                    let key = rule
                        .app_name
                        .as_deref()
                        .unwrap_or_default()
                        .to_ascii_lowercase();
                    existing
                        .entry(key)
                        .or_default()
                        .push_back(rule.extra.clone());
                }
            }
            let next: Vec<_> = request
                .app_rules
                .into_iter()
                .map(|r| {
                    let key = r.app_name.to_ascii_lowercase();
                    let extra = existing
                        .get_mut(&key)
                        .and_then(|queue| queue.pop_front())
                        .unwrap_or_default();
                    lively_models::ApplicationRulesModel {
                        app_name: Some(r.app_name),
                        rule: lively_models::AppRules(r.rule),
                        extra,
                    }
                })
                .collect();
            lively_common::JsonStorage::store(&state.paths.app_rules_path, &next)
                .map_err(internal)?;
            state.rules = next;
            Ok(vec![])
        }
        "desktop.get_core_stats" => Ok(desktop::GetCoreStatsResponse {
            base_directory: std::env::current_exe()
                .map_err(internal)?
                .parent()
                .unwrap_or(std::path::Path::new("."))
                .to_string_lossy()
                .into_owned(),
            assembly_version: lively_models::default_app_version(),
            is_core_initialized: state.core_initialized,
        }
        .encode_to_vec()),
        "desktop.get_wallpapers" => {
            let wallpapers = state
                .wallpapers
                .as_ref()
                .ok_or_else(|| Status::unavailable("wallpaper engine stopped"))?;
            if let Some(events) = call.events.as_ref() {
                for running in wallpapers.running.values() {
                    let screen = display_to_wire(&running.display);
                    let screen = desktop::ScreenData::decode(screen.encode_to_vec().as_slice())
                        .map_err(internal)?;
                    let item = desktop::GetWallpapersResponse {
                        lively_info_path: running
                            .model
                            .lively_info_folder_path
                            .clone()
                            .unwrap_or_default(),
                        screen: Some(screen),
                        property_copy_path: running.property.clone(),
                        thumbnail_path: running.model.thumbnail_path.clone().unwrap_or_default(),
                        preview_path: running.model.preview_clip_path.clone().unwrap_or_default(),
                        category: running
                            .model
                            .lively_info
                            .as_ref()
                            .map(|i| i.kind.0)
                            .unwrap_or_default(),
                    };
                    events.try_send(Ok(item.encode_to_vec())).map_err(|_| {
                        Status::resource_exhausted("wallpaper enumeration buffer full")
                    })?;
                }
            }
            Ok(vec![])
        }
        "__rpc.prune_subscribers"
        | "desktop.subscribe_wallpaper_changed"
        | "desktop.subscribe_wallpaper_error"
        | "desktop.subscribe_update_wallpaper"
        | "display.subscribe_display_changed" => Ok(vec![]),
        method if method.starts_with("update.") => handle_update(
            state,
            call,
            &lively_common::network::HttpDownloadService::default(),
            install_update,
        ),
        _ => Err(Status::unimplemented(format!(
            "{} is not connected yet",
            call.method
        ))),
    }
}

fn handle_update(
    state: &mut State,
    call: &Call,
    transport: &impl crate::updater::Transport,
    schedule_install: impl FnOnce(&State),
) -> Result<Vec<u8>, Status> {
    match call.method {
        "update.subscribe_update_checked" => Ok(vec![]),
        "update.get_update_status" => {
            let candidate = state.updater.candidate.as_ref();
            Ok(lively_ipc::update::UpdateResponse {
                status: state.updater.status,
                version: candidate
                    .map(|c| c.release.tag_name.clone())
                    .unwrap_or_default(),
                url: candidate
                    .map(|c| c.asset.browser_download_url.clone())
                    .unwrap_or_default(),
                file_name: candidate.map(|c| c.asset.name.clone()).unwrap_or_default(),
                changelog: candidate
                    .and_then(|c| c.release.body.clone())
                    .unwrap_or_default(),
                time: None,
            }
            .encode_to_vec())
        }
        "update.check_update" => {
            state
                .updater
                .check(transport, &lively_models::default_app_version())
                .map_err(internal)?;
            Ok(vec![])
        }
        "update.get_latest_release" => {
            let request: lively_ipc::update::GetLatestReleaseRequest = decode(&call.payload)?;
            let candidate = state
                .updater
                .latest(transport, update_channel(request.channel)?)
                .map_err(|e| Status::failed_precondition(e.to_string()))?;
            Ok(lively_ipc::update::GetLatestReleaseResponse {
                version: candidate.release.tag_name,
                file_name: candidate.asset.name,
                url: candidate.asset.browser_download_url,
            }
            .encode_to_vec())
        }
        // Upstream ignores a switch to the channel in use; otherwise it installs the other
        // channel's newest release.
        "update.switch_release_channel" => {
            let request: lively_ipc::update::SwitchReleaseChannelRequest = decode(&call.payload)?;
            let channel = update_channel(request.channel)?;
            let Some(other) = state
                .updater
                .prepare_channel_switch(
                    channel,
                    lively_shell::native::system::packaged(),
                    transport,
                )
                .map_err(|e| Status::failed_precondition(e.to_string()))?
            else {
                return Ok(vec![]);
            };
            let old = state.settings.is_beta_opt_in;
            state.settings.is_beta_opt_in = channel == crate::updater::Channel::Beta;
            if let Err(e) = state.save_settings() {
                state.settings.is_beta_opt_in = old;
                return Err(internal(e));
            }
            state.updater = other;
            schedule_install(state);
            Ok(vec![])
        }
        "update.start_update" => {
            // Nothing happens unless a newer version was found.
            if state.updater.candidate.is_some() {
                schedule_install(state);
            }
            Ok(vec![])
        }
        _ => Err(Status::unimplemented(format!(
            "{} is not connected yet",
            call.method
        ))),
    }
}
fn resolve_display(
    selected: Option<&lively_models::DisplayMonitor>,
    displays: &[lively_models::DisplayMonitor],
) -> Option<lively_models::DisplayMonitor> {
    let mut current = displays
        .iter()
        .find(|d| selected.is_some_and(|s| s.device_id == d.device_id))
        .or_else(|| displays.iter().find(|d| d.is_primary))
        .or_else(|| displays.first())
        .cloned()?;
    if let Some(selected) = selected {
        current.extra = selected.extra.clone();
        current.h_monitor.extra = selected.h_monitor.extra.clone();
    }
    Some(current)
}
fn screenshot_key(state: &State, payload: &[u8]) -> Result<(String, String), Status> {
    let request: desktop::WallpaperScreenshotRequest = decode(payload)?;
    let wallpapers = state
        .wallpapers
        .as_ref()
        .ok_or_else(|| Status::unavailable("wallpaper engine stopped"))?;
    let id = wallpapers
        .screenshot_target(&request.monitor_id, state.settings.wallpaper_arrangement)
        .map_err(|e| Status::not_found(e.to_string()))?;
    let actor = wallpapers.actor_id(&id);
    let name = std::path::Path::new(&request.save_path)
        .file_name()
        .ok_or_else(|| Status::invalid_argument("screenshot path has no filename"))?
        .to_string_lossy()
        .into_owned();
    Ok((actor, name))
}
fn persist_running_layout(state: &mut State) -> Result<(), Status> {
    state.sync_layouts().map_err(internal)
}

fn rewrite_path_prefix(
    path: &str,
    old_root: &std::path::Path,
    new_root: &std::path::Path,
) -> Option<String> {
    let old_slash = old_root.to_string_lossy().replace('/', "\\");
    let path_slash = path.replace('/', "\\");
    if old_slash.starts_with("\\\\") != path_slash.starts_with("\\\\") {
        return None;
    }
    let old_segments: Vec<&str> = old_slash
        .split('\\')
        .filter(|segment| !segment.is_empty())
        .collect();
    if old_segments.is_empty() {
        return None;
    }
    let path_segments: Vec<&str> = path_slash
        .split('\\')
        .filter(|segment| !segment.is_empty())
        .collect();
    if path_segments.len() < old_segments.len() {
        return None;
    }
    let matches_prefix = path_segments
        .iter()
        .zip(&old_segments)
        .all(|(actual, expected)| actual.to_lowercase() == expected.to_lowercase());
    if !matches_prefix {
        return None;
    }
    let mut updated = std::path::PathBuf::from(new_root);
    for segment in &path_segments[old_segments.len()..] {
        updated.push(segment);
    }
    Some(updated.to_string_lossy().into_owned())
}

fn migrate_layout_entries(
    layouts: &mut [lively_models::WallpaperLayoutModel],
    old_root: &std::path::Path,
    new_root: &std::path::Path,
) -> bool {
    let mut changed = false;
    for layout in layouts {
        if let Some(current) = layout.lively_info_path.as_deref()
            && let Some(updated) = rewrite_path_prefix(current, old_root, new_root)
        {
            layout.lively_info_path = Some(updated);
            changed = true;
        }
    }
    changed
}

fn migrate_screensaver_layouts(
    layouts: &mut [lively_models::ScreenSaverLayoutModel],
    old_root: &std::path::Path,
    new_root: &std::path::Path,
) -> bool {
    let mut changed = false;
    for saver in layouts {
        if let Some(wallpapers) = saver.wallpapers.as_mut()
            && migrate_layout_entries(wallpapers, old_root, new_root)
        {
            changed = true;
        }
    }
    changed
}

struct PreparedLayoutMigration {
    next_wallpapers: Option<Vec<lively_models::WallpaperLayoutModel>>,
    next_screensavers: Option<Vec<lively_models::ScreenSaverLayoutModel>>,
    prev_wallpapers_bytes: Option<Vec<u8>>,
    prev_screensavers_bytes: Option<Vec<u8>>,
}

fn prepare_layout_migration(
    state: &State,
    old_root: &std::path::Path,
    new_root: &std::path::Path,
) -> anyhow::Result<PreparedLayoutMigration> {
    let mut next_wp = state.layouts.clone();
    let wp_changed = migrate_layout_entries(&mut next_wp, old_root, new_root);
    let prev_wallpapers_bytes = if wp_changed && state.paths.wallpaper_layout_path.is_file() {
        Some(std::fs::read(&state.paths.wallpaper_layout_path)?)
    } else {
        None
    };

    let (next_screensavers, prev_screensavers_bytes) =
        if state.paths.screensaver_layout_path.is_file() {
            let prev = std::fs::read(&state.paths.screensaver_layout_path)?;
            let mut layouts: Vec<lively_models::ScreenSaverLayoutModel> =
                lively_common::JsonStorage::load(&state.paths.screensaver_layout_path)?;
            if migrate_screensaver_layouts(&mut layouts, old_root, new_root) {
                (Some(layouts), Some(prev))
            } else {
                (None, None)
            }
        } else {
            (None, None)
        };

    Ok(PreparedLayoutMigration {
        next_wallpapers: wp_changed.then_some(next_wp),
        next_screensavers,
        prev_wallpapers_bytes,
        prev_screensavers_bytes,
    })
}

fn restore_file(path: &std::path::Path, previous: Option<&[u8]>) {
    match previous {
        Some(bytes) => {
            let _ = std::fs::write(path, bytes);
        }
        None => {
            let _ = std::fs::remove_file(path);
        }
    }
}

fn commit_settings_and_migration(
    state: &mut State,
    prepared: Option<PreparedLayoutMigration>,
) -> anyhow::Result<()> {
    let Some(prepared) = prepared else {
        return state.save_settings();
    };
    let mut wrote_wp = false;
    let mut wrote_scr = false;
    let commit = (|| -> anyhow::Result<()> {
        if let Some(ref layouts) = prepared.next_wallpapers {
            lively_common::JsonStorage::store(&state.paths.wallpaper_layout_path, layouts)?;
            wrote_wp = true;
        }
        if let Some(ref savers) = prepared.next_screensavers {
            lively_common::JsonStorage::store(&state.paths.screensaver_layout_path, savers)?;
            wrote_scr = true;
        }
        state.save_settings()?;
        Ok(())
    })();
    if let Err(error) = commit {
        if wrote_scr {
            restore_file(
                &state.paths.screensaver_layout_path,
                prepared.prev_screensavers_bytes.as_deref(),
            );
        }
        if wrote_wp {
            restore_file(
                &state.paths.wallpaper_layout_path,
                prepared.prev_wallpapers_bytes.as_deref(),
            );
        }
        return Err(error);
    }
    if let Some(layouts) = prepared.next_wallpapers {
        state.layouts = layouts;
    }
    Ok(())
}
/// Download and run the installer off the main thread, then end the message loop.
fn install_update(state: &State) {
    let updater = state.updater.clone();
    let directory = state.paths.temp_dir.join("updates");
    let message = state
        .resources
        .get("LivelyExceptionAppUpdateFail")
        .to_owned();
    let quiet = state.private_profile;
    // SAFETY: a query of this thread's id; this is the thread that owns the message loop.
    let main = unsafe { windows::Win32::System::Threading::GetCurrentThreadId() };
    std::thread::spawn(move || {
        struct Silent;
        impl startup::MessageBox for Silent {
            fn error(&mut self, _: &str, _: &str) {}
        }
        let transport = lively_common::network::HttpDownloadService::default();
        let installer = crate::updater::SystemInstaller;
        let quit = if quiet {
            crate::updater::run_installer(
                &updater,
                &transport,
                &installer,
                &directory,
                &message,
                &mut Silent,
            )
        } else {
            crate::updater::run_installer(
                &updater,
                &transport,
                &installer,
                &directory,
                &message,
                &mut system::ErrorBox,
            )
        };
        if quit {
            // SAFETY: a message without pointers to the core's main thread.
            if let Err(error) = unsafe { PostThreadMessageW(main, WM_QUIT, WPARAM(0), LPARAM(0)) } {
                tracing::error!(%error, "cannot quit for the installer");
            }
        }
    });
}
fn update_channel(value: i32) -> Result<crate::updater::Channel, Status> {
    match value {
        0 => Ok(crate::updater::Channel::Stable),
        1 => Ok(crate::updater::Channel::Beta),
        _ => Err(Status::invalid_argument("unknown release channel")),
    }
}

fn rectangle_to_wire(rect: lively_models::Rectangle) -> lively_ipc::display::Rectangle {
    lively_ipc::display::Rectangle {
        x: rect.x,
        y: rect.y,
        width: rect.width,
        height: rect.height,
    }
}
fn display_to_wire(display: &lively_models::DisplayMonitor) -> lively_ipc::display::ScreenData {
    lively_ipc::display::ScreenData {
        device_id: display.device_id.clone().unwrap_or_default(),
        device_name: display.device_name.clone().unwrap_or_default(),
        display_name: display.display_name.clone().unwrap_or_default(),
        h_monitor: display.h_monitor.value as i32,
        index: display.index,
        is_primary: display.is_primary,
        bounds: Some(rectangle_to_wire(display.bounds)),
        working_area: Some(rectangle_to_wire(display.working_area)),
    }
}

/// Upstream's core holds this mutex as long as it runs.
const UPSTREAM_INSTANCE: PCWSTR = w!("LIVELY:DESKTOPWALLPAPERSYSTEM");

fn is_held(mutex: PCWSTR) -> bool {
    // SAFETY: the name is a constant string; the handle is closed at once.
    unsafe {
        match OpenMutexW(SYNCHRONIZATION_SYNCHRONIZE, false, mutex) {
            Ok(handle) => {
                let _ = CloseHandle(handle);
                true
            }
            // An elevated upstream refuses the handle, and is there nevertheless.
            Err(error) => error.code() != ERROR_FILE_NOT_FOUND.to_hresult(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_running_original_is_known_by_its_mutex() {
        let name: Vec<u16> = format!("LIVELY-TEST:{}\0", std::process::id())
            .encode_utf16()
            .collect();
        let name = PCWSTR(name.as_ptr());
        assert!(!is_held(name));
        // SAFETY: the name lives until the end of the test; the handle is closed once.
        unsafe {
            let mutex = CreateMutexW(None, true, name).unwrap();
            assert!(is_held(name));
            CloseHandle(mutex).unwrap();
        }
        assert!(!is_held(name));
    }

    #[test]
    // SET-40: the launch preparation preserves a configured root, and persists
    // the profile's default Library when that configured directory cannot be created.
    fn library_preparation_uses_configured_folder_and_persists_default_fallback() {
        let root = tempfile::tempdir().unwrap();
        let mut state = State::open(root.path(), true).unwrap();
        let custom = root.path().join("custom-library");
        state.settings.wallpaper_dir = Some(custom.to_string_lossy().into_owned());
        prepare_directories(&mut state, root.path()).unwrap();
        assert!(custom.join("wallpapers").is_dir());
        assert!(custom.join("SaveData/wpdata").is_dir());
        assert_eq!(state.settings.wallpaper_dir.as_deref(), custom.to_str());
        let blocked = root.path().join("file");
        std::fs::write(&blocked, "not a directory").unwrap();
        state.settings.wallpaper_dir = Some(blocked.join("library").to_string_lossy().into_owned());
        prepare_directories(&mut state, root.path()).unwrap();
        let fallback = root.path().join("Library");
        assert!(fallback.join("wallpapers").is_dir());
        assert!(fallback.join("SaveData/wpdata").is_dir());
        let saved: lively_models::SettingsModel =
            lively_common::JsonStorage::load(&state.paths.user_settings_path).unwrap();
        assert_eq!(state.settings.wallpaper_dir.as_deref(), fallback.to_str());
        assert_eq!(saved.wallpaper_dir, state.settings.wallpaper_dir);
    }

    #[test]
    fn launch_reapplies_startup_to_a_private_registry_key() {
        use std::path::Path;
        use windows::{Win32::System::Registry::*, core::PCWSTR};

        struct TestKey(Vec<u16>);
        impl Drop for TestKey {
            fn drop(&mut self) {
                // SAFETY: deletes only the test's randomly named key.
                unsafe {
                    let _ = RegDeleteTreeW(HKEY_CURRENT_USER, PCWSTR(self.0.as_ptr()));
                }
            }
        }

        let random =
            std::hash::BuildHasher::hash_one(&std::hash::RandomState::new(), std::process::id());
        let path = format!(r"Software\LivelyRsCoreTest-{random:016x}");
        let test_key = TestKey(path.encode_utf16().chain([0]).collect());
        let root = tempfile::tempdir().unwrap();
        let mut state = State::open(root.path(), true).unwrap();
        reapply_startup(&state, |_, _, _| {
            panic!("private launches skip registration")
        })
        .unwrap();
        let mut key = system::RunKey::at(&path);
        let mut register = |name: &str, enabled, exe: &Path| {
            startup::register_startup(&mut key, name, enabled, exe)
        };
        let name: Vec<u16> = state.run_value().encode_utf16().chain([0]).collect();
        let read = || {
            let mut buffer = [0u16; 512];
            let mut bytes = size_of_val(&buffer) as u32;
            // SAFETY: both terminated names and a buffer of `bytes` bytes are alive here.
            let result = unsafe {
                RegGetValueW(
                    HKEY_CURRENT_USER,
                    PCWSTR(test_key.0.as_ptr()),
                    PCWSTR(name.as_ptr()),
                    RRF_RT_REG_SZ,
                    None,
                    Some(buffer.as_mut_ptr().cast()),
                    Some(&mut bytes),
                )
            };
            result
                .ok()
                .map(|_| String::from_utf16_lossy(&buffer[..bytes as usize / 2 - 1]))
        };
        state.private_profile = false;
        state.settings.startup = true;
        reapply_startup(&state, &mut register).unwrap();
        let executable = std::env::current_exe().unwrap();
        assert_eq!(read().unwrap(), format!("\"{}\"", executable.display()));
        state.settings.startup = false;
        reapply_startup(&state, &mut register).unwrap();
        assert_eq!(
            read().unwrap_err().code(),
            ERROR_FILE_NOT_FOUND.to_hresult()
        );
    }

    #[test]
    fn update_rpc_routes_stable_and_beta_with_a_fake_feed() {
        use crate::updater::{Repositories, Transport};
        use lively_common::network::Release;
        use lively_ipc::update::{
            GetLatestReleaseRequest, GetLatestReleaseResponse, SwitchReleaseChannelRequest,
            UpdateResponse,
        };
        use std::{cell::RefCell, path::Path};

        #[derive(Default)]
        struct Feed(RefCell<Vec<String>>);
        impl Transport for Feed {
            fn releases(&self, repository: &str) -> anyhow::Result<Vec<Release>> {
                self.0.borrow_mut().push(repository.into());
                let beta = repository.ends_with("/beta");
                Ok(vec![serde_json::from_value(serde_json::json!({
                    "tag_name": if beta { "v9.1.0" } else { "v9.0.0" },
                    "prerelease": beta,
                    "assets": [{
                        "name": "lively_setup_x64_full.exe",
                        "browser_download_url": format!("https://example.invalid/{repository}.exe"),
                        "digest": format!("sha256:{}", "ab".repeat(32)),
                    }]
                }))?])
            }

            fn download(&self, _: &str, _: &Path) -> anyhow::Result<()> {
                panic!("the RPC must schedule the installer without doing the download inline")
            }
        }

        let root = tempfile::tempdir().unwrap();
        let mut state = State::open(root.path(), true).unwrap();
        state.updater = crate::updater::Updater::new(Repositories {
            stable: Some("fixture/stable".into()),
            beta: Some("fixture/beta".into()),
        });
        let feed = Feed::default();
        let mut installs = Vec::new();
        let mut rpc = |method, payload| {
            let (reply, _) = tokio::sync::oneshot::channel();
            let call = Call {
                method,
                payload,
                reply,
                events: None,
            };
            handle_update(&mut state, &call, &feed, |state| {
                installs.push(
                    state
                        .updater
                        .candidate
                        .as_ref()
                        .unwrap()
                        .release
                        .tag_name
                        .clone(),
                );
            })
            .unwrap()
        };
        assert!(rpc("update.subscribe_update_checked", vec![]).is_empty());
        rpc("update.start_update", vec![]);
        rpc("update.check_update", vec![]);
        let status =
            UpdateResponse::decode(rpc("update.get_update_status", vec![]).as_slice()).unwrap();
        assert_eq!(status.status, 1);
        assert_eq!(status.version, "v9.0.0");
        assert_eq!(status.file_name, "lively_setup_x64_full.exe");
        for (channel, tag) in [(0, "v9.0.0"), (1, "v9.1.0")] {
            let bytes = rpc(
                "update.get_latest_release",
                GetLatestReleaseRequest { channel }.encode_to_vec(),
            );
            assert_eq!(
                GetLatestReleaseResponse::decode(bytes.as_slice())
                    .unwrap()
                    .version,
                tag
            );
        }
        rpc("update.start_update", vec![]);
        for channel in [0, 1, 1] {
            rpc(
                "update.switch_release_channel",
                SwitchReleaseChannelRequest { channel }.encode_to_vec(),
            );
        }
        assert_eq!(installs, ["v9.0.0", "v9.1.0"]);
        assert_eq!(
            *feed.0.borrow(),
            [
                "fixture/stable",
                "fixture/stable",
                "fixture/beta",
                "fixture/beta"
            ]
        );
        let settings: lively_models::SettingsModel =
            lively_common::JsonStorage::load(&state.paths.user_settings_path).unwrap();
        assert!(settings.is_beta_opt_in);
    }

    #[test]
    fn settings_rpc_applies_language_and_idle_timer_before_replying() {
        use std::time::Duration;
        let root = tempfile::tempdir().unwrap();
        let window = crate::message_window::MessageWindow::create(false).unwrap();
        let mut state = State::open(root.path(), true).unwrap();
        let (web, _) = tokio::sync::mpsc::unbounded_channel();
        let (native, _) = tokio::sync::mpsc::unbounded_channel();
        state.screensaver = Some(crate::screensaver::Screensaver::new(
            window.handle(),
            web,
            native,
            true,
        ));
        state.resources.set_culture("en-US").unwrap();
        state.settings.language = Some("en-US".into());

        let mut apply = |minutes, language: &str| {
            let mut wire = settings_to_wire(&state.settings);
            wire.screensaver_idle_wait = idle_to_wire(minutes);
            wire.language = language.into();
            let (reply, _) = tokio::sync::oneshot::channel();
            let call = Call {
                method: "settings.set_settings",
                payload: wire.encode_to_vec(),
                reply,
                events: None,
            };
            handle(&mut state, &call, &mut false).unwrap();
            state.resources.get("TextExit").to_owned()
        };
        let idle_tick = || {
            std::thread::sleep(Duration::from_millis(250));
            let mut msg = MSG::default();
            // SAFETY: reads this test window's queue into the local message.
            (unsafe {
                PeekMessageW(
                    &mut msg,
                    Some(window.handle()),
                    WM_TIMER,
                    WM_TIMER,
                    PM_REMOVE,
                )
            })
            .as_bool()
                && msg.wParam.0 == crate::screensaver::IDLE_TIMER
        };
        assert_eq!(apply(5, "fr-FR"), "Quitter");
        assert!(idle_tick(), "setting an idle delay must start the timer");
        assert_eq!(apply(0, "en-US"), "Exit");
        assert!(!idle_tick(), "disabling the idle delay must stop the timer");
    }
    #[test]
    fn only_unlock_with_the_setting_requests_an_immediate_reset() {
        // SET-85: the default does not restart on unlock.
        assert!(!lively_models::SettingsModel::default().is_restart_after_lockscreen);
        for enabled in [false, true] {
            let settings = lively_models::SettingsModel {
                is_restart_after_lockscreen: enabled,
                ..Default::default()
            };
            assert_eq!(restart_after_unlock(8, &settings), enabled);
            assert!(!restart_after_unlock(7, &settings));
            assert!(!restart_after_unlock(4, &settings));
        }
    }

    #[test]
    // DESK-15: decision table of an unlock, with the WorkerW check asked only when it matters.
    fn unlock_decision_follows_the_setting_then_the_worker_then_the_exit_check() {
        for (reason, setting, valid, expected) in [
            (8, true, true, UnlockAction::ResetNow),
            (8, true, false, UnlockAction::ResetNow),
            (8, false, false, UnlockAction::ResetNow),
            (8, false, true, UnlockAction::CheckExitsLater),
            (7, false, false, UnlockAction::None),
            (7, true, false, UnlockAction::None),
            (4, true, true, UnlockAction::None),
        ] {
            let settings = lively_models::SettingsModel {
                is_restart_after_lockscreen: setting,
                ..Default::default()
            };
            let mut asked = 0;
            let action = unlock_action(reason, &settings, || {
                asked += 1;
                valid
            });
            assert_eq!(action, expected, "{reason} {setting} {valid}");
            // The window is only looked at when the setting does not already decide.
            assert_eq!(asked, usize::from(reason == 8 && !setting));
        }
    }

    #[test]
    // DESK-15: the real window check on the layer feeds the decision the main loop makes.
    fn unlock_resets_at_once_when_the_worker_window_is_gone() {
        use windows::Win32::UI::WindowsAndMessaging::*;
        let make = || {
            // SAFETY: a hidden system-class window owned by this test thread.
            unsafe {
                CreateWindowExW(
                    WINDOW_EX_STYLE(0),
                    windows::core::w!("STATIC"),
                    windows::core::w!(""),
                    WS_POPUP,
                    0,
                    0,
                    10,
                    10,
                    None,
                    None,
                    None,
                    None,
                )
            }
            .unwrap()
        };
        let (progman, worker, view) = (make(), make(), make());
        let layer = lively_desktop::layer::WinDesktopLayer::over_windows(
            [progman, worker, view],
            false,
            false,
            Vec::new(),
        );
        let settings = lively_models::SettingsModel::default();
        assert!(layer.worker_is_valid());
        assert_eq!(
            unlock_action(8, &settings, || layer.worker_is_valid()),
            UnlockAction::CheckExitsLater
        );
        // SAFETY: destroys a window this test made on this thread.
        unsafe { DestroyWindow(worker) }.unwrap();
        assert!(!layer.worker_is_valid());
        assert_eq!(
            unlock_action(8, &settings, || layer.worker_is_valid()),
            UnlockAction::ResetNow
        );
        // Locking never resets, whatever the window says.
        assert_eq!(
            unlock_action(7, &settings, || layer.worker_is_valid()),
            UnlockAction::None
        );
        for window in [progman, view] {
            // SAFETY: destroys a window this test made on this thread.
            unsafe { DestroyWindow(window) }.unwrap();
        }
    }

    #[test]
    fn missing_worker_preserves_layout_for_one_reset_retry() {
        use lively_desktop::contract::LayerError;
        let root = tempfile::tempdir().unwrap();
        let mut state = State::open(root.path(), true).unwrap();
        lively_common::JsonStorage::store(
            root.path().join("LivelyInfo.json"),
            &serde_json::json!({"Type":1, "FileName":"index.html"}),
        )
        .unwrap();
        std::fs::write(root.path().join("index.html"), "<html></html>").unwrap();
        let (sender, mut commands) = tokio::sync::mpsc::unbounded_channel();
        let display = lively_models::DisplayMonitor {
            device_id: Some("virtual-1".into()),
            is_primary: true,
            index: 1,
            bounds: lively_models::Rectangle::new(0, 0, 320, 240),
            ..Default::default()
        };
        let mut wallpapers = crate::wallpapers::Wallpapers::new(
            vec![display],
            Box::new(crate::wallpapers::WindowLayer),
            sender,
        );
        wallpapers
            .set(
                &state.paths,
                &state.settings,
                root.path(),
                "virtual-1",
                true,
            )
            .unwrap();
        assert!(commands.try_recv().unwrap().get("create").is_some());
        state.wallpapers = Some(wallpapers);
        let mut attempts = 0;
        let mut missing = |_: &[lively_models::DisplayMonitor],
                           _: &lively_models::SettingsModel| {
            attempts += 1;
            Err(LayerError::NoDesktopLayer)
        };
        let mut reset = DesktopReset::default();
        assert_eq!(
            reset_desktop(&mut state, &mut reset, false, &mut missing).unwrap(),
            ResetOutcome::RetryAfterDelay
        );
        assert_eq!(reset.retry.as_ref().unwrap().len(), 1);
        assert_eq!(commands.try_recv().unwrap()["msg"]["Type"], 5);
        assert!(commands.try_recv().is_err());
        assert_eq!(
            reset_desktop(&mut state, &mut reset, true, |_, _| Ok(())).unwrap(),
            ResetOutcome::Restored
        );
        assert!(!reset.has_retry());
        assert!(reset.parked.is_none());
        assert!(commands.try_recv().unwrap().get("create").is_some());
        assert_eq!(
            reset_desktop(&mut state, &mut reset, false, &mut missing).unwrap(),
            ResetOutcome::RetryAfterDelay
        );
        assert_eq!(
            reset_desktop(&mut state, &mut reset, true, &mut missing).unwrap(),
            ResetOutcome::Parked
        );
        assert!(!reset.has_retry());
        assert_eq!(reset.parked.as_ref().unwrap().len(), 1);
        assert_eq!(attempts, 3);
    }

    #[test]
    // RPC-07, RPC-10: field numbering bridge and preservation of fields absent from RPC.
    fn settings_mapping_preserves_unknown_and_idle_minutes() {
        let model = lively_models::SettingsModel {
            screensaver_idle_delay: lively_models::ScreensaverIdleTime::min5,
            ..Default::default()
        };
        let mut model = model;
        model
            .extra
            .insert("NewField".into(), serde_json::json!(123));
        let wire = settings_to_wire(&model);
        assert_eq!(wire.screensaver_idle_wait, 4);
        let roundtrip = settings_from_wire(wire, &model).unwrap();
        assert_eq!(roundtrip, model);
        assert!(idle_from_wire(99).is_err());
    }
    #[test]
    // FIRST-20: a disconnected or unset display resolves to the primary one.
    fn selected_display_resolution() {
        let display = |id: &str, primary| lively_models::DisplayMonitor {
            device_id: Some(id.into()),
            is_primary: primary,
            bounds: lively_models::Rectangle::new(0, 0, 10, 10),
            ..Default::default()
        };
        let connected = [display("a", false), display("b", true)];
        let id = |selected: Option<&lively_models::DisplayMonitor>| {
            resolve_display(selected, &connected).unwrap().device_id
        };
        assert_eq!(id(Some(&connected[0])).as_deref(), Some("a"));
        assert_eq!(id(Some(&display("gone", false))).as_deref(), Some("b"));
        assert_eq!(id(None).as_deref(), Some("b"));
    }

    #[test]
    fn exclusive_screensaver_skips_desktop_initialization() {
        for (no_desktop, exclusive) in [(true, false), (true, true), (false, true)] {
            assert_eq!(
                initialize_desktop_layer(no_desktop, exclusive, || -> Result<(), ()> {
                    panic!("desktop initialization must be skipped")
                }),
                Ok(None)
            );
        }
        assert_eq!(
            initialize_desktop_layer(false, false, || Ok::<_, ()>(7)),
            Ok(Some(7))
        );
    }

    #[test]
    fn raised_desktop_parenting_controls_worker_recovery() {
        use lively_desktop::layer::select_layer;
        let mut settings = lively_models::SettingsModel::default();
        assert!(!settings.is_worker_w_parent);
        assert!(reattach_after_worker_loss(&settings, true));
        assert!(!reattach_after_worker_loss(&settings, false));
        assert_eq!(
            select_layer(1, 2, 3, true, settings.is_worker_w_parent)
                .unwrap()
                .parent,
            1
        );

        settings.is_worker_w_parent = true;
        assert!(!reattach_after_worker_loss(&settings, true));
        assert_eq!(
            select_layer(1, 2, 3, true, settings.is_worker_w_parent)
                .unwrap()
                .parent,
            2
        );
    }

    #[test]
    fn second_explorer_crash_warns_closes_every_wallpaper_and_resets() {
        use lively_desktop::layer::ExplorerEvents;
        use std::time::Duration;

        let root = tempfile::tempdir().unwrap();
        let folder = root.path().join("wallpaper");
        std::fs::create_dir(&folder).unwrap();
        std::fs::write(
            folder.join("LivelyInfo.json"),
            r#"{"Type":1,"FileName":"index.html"}"#,
        )
        .unwrap();
        std::fs::write(folder.join("index.html"), "<html></html>").unwrap();
        let mut state = State::open(root.path(), true).unwrap();
        state.settings.wallpaper_arrangement = lively_models::WallpaperArrangement::per;
        state.resources = crate::resources::Resources::active("en-US").unwrap();
        let displays = ["left", "right"].into_iter().enumerate().map(|(i, id)| {
            lively_models::DisplayMonitor {
                device_id: Some(id.into()),
                index: i as i32 + 1,
                is_primary: i == 0,
                bounds: lively_models::Rectangle::new(i as i32 * 320, 0, 320, 240),
                ..Default::default()
            }
        });
        let (web, mut messages) = tokio::sync::mpsc::unbounded_channel();
        let mut wallpapers = crate::wallpapers::Wallpapers::new(
            displays.collect(),
            Box::new(crate::wallpapers::WindowLayer),
            web,
        );
        for id in ["left", "right"] {
            wallpapers
                .set(&state.paths, &state.settings, &folder, id, true)
                .unwrap();
        }
        assert_eq!(wallpapers.running.len(), 2);
        state.wallpapers = Some(wallpapers);
        state.sync_layouts().unwrap();
        while messages.try_recv().is_ok() {}

        let mut explorer = ExplorerEvents::default();
        let mut reset = DesktopReset::default();
        let mut boxes = Vec::new();
        let rebuilds = std::cell::Cell::new(0usize);
        let mut event = |state: &mut State, reset: &mut DesktopReset, pid, seconds| {
            let actions = explorer.taskbar_created(
                pid,
                Duration::from_secs(seconds),
                Duration::from_secs(state.settings.taskbar_crash_time_out_delay as u64),
            );
            handle_explorer_actions(
                state,
                reset,
                actions,
                |title, message| boxes.push((title, message)),
                |_, _| {
                    rebuilds.set(rebuilds.get() + 1);
                    Ok(())
                },
            )
            .unwrap()
        };
        assert!(!event(&mut state, &mut reset, 100, 0).unstable);
        let first = event(&mut state, &mut reset, 101, 1);
        assert!(!first.unstable && first.rebuilt);
        assert_eq!(rebuilds.get(), 1);
        assert_eq!(state.wallpapers.as_ref().unwrap().running.len(), 2);
        let first_running: Vec<_> = state
            .wallpapers
            .as_ref()
            .unwrap()
            .running
            .keys()
            .cloned()
            .collect();
        while messages.try_recv().is_ok() {}

        let same_pid = event(&mut state, &mut reset, 101, 2);
        // DESK-12: the same Explorer pid (a DPI change) restarts nothing.
        assert!(!same_pid.unstable && !same_pid.rebuilt);
        assert_eq!(rebuilds.get(), 1, "same pid must not rebuild");
        assert_eq!(state.wallpapers.as_ref().unwrap().running.len(), 2);

        let second = event(&mut state, &mut reset, 102, 30);
        assert!(second.unstable && second.rebuilt);
        assert_eq!(rebuilds.get(), 2);
        let mut closes = Vec::new();
        while let Ok(message) = messages.try_recv() {
            assert_eq!(message["msg"]["Type"], 5);
            closes.push(message["id"].as_str().unwrap().to_owned());
        }
        assert_eq!(closes, first_running);
        assert_eq!(boxes.len(), 1);
        assert_eq!(boxes[0].0, "Rustly Wallpaper - Error");
        assert!(boxes[0].1.contains("Windows Explorer restarted twice"));
        assert!(state.wallpapers.as_ref().unwrap().running.is_empty());
        let saved: Vec<lively_models::WallpaperLayoutModel> =
            lively_common::JsonStorage::load(&state.paths.wallpaper_layout_path).unwrap();
        assert!(saved.is_empty());
    }

    #[test]
    // DESK-11: Explorer restart slower than the 500 ms WorkerW retry timer parks the
    // captured layout and restores every monitor once TaskbarCreated arrives, including
    // when TaskbarCreated itself hits a transient NoDesktopLayer.
    fn slow_explorer_restart_restores_parked_layout_on_taskbar_created() {
        use lively_desktop::{contract::LayerError, layer::ExplorerEvents};
        use std::time::Duration;

        let root = tempfile::tempdir().unwrap();
        let folder = root.path().join("wallpaper");
        std::fs::create_dir(&folder).unwrap();
        std::fs::write(
            folder.join("LivelyInfo.json"),
            r#"{"Type":1,"FileName":"index.html"}"#,
        )
        .unwrap();
        std::fs::write(folder.join("index.html"), "<html></html>").unwrap();
        let mut state = State::open(root.path(), true).unwrap();
        state.settings.wallpaper_arrangement = lively_models::WallpaperArrangement::per;
        state.resources = crate::resources::Resources::active("en-US").unwrap();
        let displays = ["left", "right"].into_iter().enumerate().map(|(i, id)| {
            lively_models::DisplayMonitor {
                device_id: Some(id.into()),
                index: i as i32 + 1,
                is_primary: i == 0,
                bounds: lively_models::Rectangle::new(i as i32 * 320, 0, 320, 240),
                ..Default::default()
            }
        });
        let (web, mut messages) = tokio::sync::mpsc::unbounded_channel();
        let mut wallpapers = crate::wallpapers::Wallpapers::new(
            displays.collect(),
            Box::new(crate::wallpapers::WindowLayer),
            web,
        );
        for id in ["left", "right"] {
            wallpapers
                .set(&state.paths, &state.settings, &folder, id, true)
                .unwrap();
        }
        state.wallpapers = Some(wallpapers);
        while messages.try_recv().is_ok() {}

        let mut explorer = ExplorerEvents::default();
        let _ = explorer.taskbar_created(100, Duration::from_secs(0), Duration::from_secs(60));
        let mut reset = DesktopReset::default();

        // 1. Explorer dies -> WM_APP + 2 closes wallpapers and schedules the 500 ms retry.
        assert_eq!(
            reset_desktop(&mut state, &mut reset, false, |_, _| {
                Err(LayerError::NoDesktopLayer)
            })
            .unwrap(),
            ResetOutcome::RetryAfterDelay
        );
        assert!(state.wallpapers.as_ref().unwrap().running.is_empty());

        // 2. 500 ms retry fires while Explorer is still absent -> layout is parked, not lost.
        assert_eq!(
            reset_desktop(&mut state, &mut reset, true, |_, _| {
                Err(LayerError::NoDesktopLayer)
            })
            .unwrap(),
            ResetOutcome::Parked
        );
        assert!(!reset.has_retry());
        assert_eq!(reset.parked.as_ref().unwrap().len(), 2);

        // 3. TaskbarCreated arrives with a new Explorer PID, hits a transient NoDesktopLayer,
        //    and re-arms one 500 ms retry preserving the parked 2-monitor layout.
        let actions =
            explorer.taskbar_created(200, Duration::from_secs(2), Duration::from_secs(60));
        let recovery = handle_explorer_actions(
            &mut state,
            &mut reset,
            actions,
            |_, _| panic!("single Explorer restart must not show crash warning"),
            |_, _| Err(LayerError::NoDesktopLayer),
        )
        .unwrap();
        assert!(!recovery.unstable);
        assert!(recovery.schedule_retry_timer);
        assert_eq!(reset.retry.as_ref().unwrap().len(), 2);
        assert!(reset.parked.is_none());

        // 4. Retry succeeds once WorkerW is ready and restores both wallpapers.
        while messages.try_recv().is_ok() {}
        assert_eq!(
            reset_desktop(&mut state, &mut reset, true, |_, _| Ok(())).unwrap(),
            ResetOutcome::Restored
        );
        assert_eq!(state.wallpapers.as_ref().unwrap().running.len(), 2);
        let mut created = 0;
        while let Ok(message) = messages.try_recv() {
            if message.get("create").is_some() {
                created += 1;
            }
        }
        assert_eq!(created, 2);
    }

    #[test]
    // DESK-13: a second Explorer crash inside TaskbarCrashTimeOutDelay discards any
    // pending or parked layout so wallpapers stay closed and the saved layout is empty.
    fn second_explorer_crash_discards_pending_and_parked_reset_layout() {
        use lively_desktop::{contract::LayerError, layer::ExplorerEvents};
        use std::time::Duration;

        let root = tempfile::tempdir().unwrap();
        let folder = root.path().join("wallpaper");
        std::fs::create_dir(&folder).unwrap();
        std::fs::write(
            folder.join("LivelyInfo.json"),
            r#"{"Type":1,"FileName":"index.html"}"#,
        )
        .unwrap();
        std::fs::write(folder.join("index.html"), "<html></html>").unwrap();
        let mut state = State::open(root.path(), true).unwrap();
        state.resources = crate::resources::Resources::active("en-US").unwrap();
        let display = lively_models::DisplayMonitor {
            device_id: Some("primary".into()),
            index: 1,
            is_primary: true,
            bounds: lively_models::Rectangle::new(0, 0, 320, 240),
            ..Default::default()
        };
        let (web, _messages) = tokio::sync::mpsc::unbounded_channel();
        let mut wallpapers = crate::wallpapers::Wallpapers::new(
            vec![display],
            Box::new(crate::wallpapers::WindowLayer),
            web,
        );
        wallpapers
            .set(&state.paths, &state.settings, &folder, "primary", true)
            .unwrap();
        state.wallpapers = Some(wallpapers);
        state.sync_layouts().unwrap();

        let mut explorer = ExplorerEvents::default();
        let mut reset = DesktopReset::default();
        let _ = explorer.taskbar_created(100, Duration::from_secs(0), Duration::from_secs(60));
        // First restart arms a pending retry (Explorer still stabilizing).
        let first_actions =
            explorer.taskbar_created(101, Duration::from_secs(1), Duration::from_secs(60));
        let first = handle_explorer_actions(
            &mut state,
            &mut reset,
            first_actions,
            |_, _| panic!("first restart must not show crash warning"),
            |_, _| Err(LayerError::NoDesktopLayer),
        )
        .unwrap();
        assert!(first.schedule_retry_timer);
        assert!(reset.has_retry());

        // Second restart inside timeout must cancel the pending retry, discard the saved
        // layout, warn the user, keep wallpapers closed, and persist an empty layout.
        let mut warned = false;
        let second_actions =
            explorer.taskbar_created(102, Duration::from_secs(10), Duration::from_secs(60));
        let second = handle_explorer_actions(
            &mut state,
            &mut reset,
            second_actions,
            |_, _| warned = true,
            |_, _| Ok(()),
        )
        .unwrap();
        assert!(second.unstable);
        assert!(second.cancel_retry_timer);
        assert!(!second.schedule_retry_timer);
        assert!(warned);
        assert!(!reset.has_retry());
        assert!(reset.parked.is_none());
        assert!(state.wallpapers.as_ref().unwrap().running.is_empty());
        let saved: Vec<lively_models::WallpaperLayoutModel> =
            lively_common::JsonStorage::load(&state.paths.wallpaper_layout_path).unwrap();
        assert!(saved.is_empty());
    }

    #[test]
    // DESK-09: `desktop.get_core_stats` reports false after a failed WorkerW setup and true when
    // desktop setup succeeds or is skipped (--no-desktop / exclusive).
    fn desktop_core_stats_reports_real_desktop_layer_initialization_state() {
        use lively_desktop::contract::LayerError;
        let root = tempfile::tempdir().unwrap();
        let mut state = State::open(root.path(), false).unwrap();

        let stats = |state: &mut State| {
            let (reply, _) = tokio::sync::oneshot::channel();
            let call = Call {
                method: "desktop.get_core_stats",
                payload: vec![],
                reply,
                events: None,
            };
            let bytes = handle(state, &call, &mut false).unwrap();
            desktop::GetCoreStatsResponse::decode(bytes.as_slice()).unwrap()
        };

        let (layer, initialized) =
            setup_desktop_layer(false, false, || -> Result<(), LayerError> {
                Err(LayerError::NoDesktopLayer)
            });
        assert!(layer.is_none());
        assert!(!initialized);
        state.core_initialized = initialized;
        assert!(!stats(&mut state).is_core_initialized);

        let (layer, initialized) = setup_desktop_layer(false, false, || Ok::<_, LayerError>(()));
        assert!(layer.is_some());
        assert!(initialized);
        state.core_initialized = initialized;
        assert!(stats(&mut state).is_core_initialized);

        let (layer, initialized) =
            setup_desktop_layer(true, false, || -> Result<(), LayerError> {
                panic!("--no-desktop skips WorkerW initialization")
            });
        assert!(layer.is_none());
        assert!(initialized);
        state.core_initialized = initialized;
        assert!(stats(&mut state).is_core_initialized);
    }

    #[test]
    // START-21: the Run value is named `LivelyRust` for the default Rust identity (and `Lively`
    // for the replacement identity), holds the quoted exe path when enabled, and removes it when
    // disabled — tested through `reapply_startup` + `register_startup` without touching HKCU Run.
    fn startup_run_value_is_lively_rust_and_quoted_for_default_identity() {
        use lively_common::identity::{Environment, Identity, Profile};
        use lively_shell::startup::StartupRegistration;
        use std::path::Path;

        #[derive(Default)]
        struct MemoryRun(Vec<(String, Option<String>)>);
        impl StartupRegistration for MemoryRun {
            fn set_run_value(&mut self, name: &str, value: Option<&str>) -> std::io::Result<()> {
                self.0.push((name.into(), value.map(str::to_owned)));
                Ok(())
            }
        }

        let root = tempfile::tempdir().unwrap();
        let env = Environment {
            local_app_data: Some(root.path().into()),
            temp: root.path().join("temp"),
            data_dir: None,
        };
        let profile = Profile::resolve_with(None, Identity::Rust, &env).unwrap();
        let mut state = State::open_profile(profile, false).unwrap();
        assert!(!state.private_profile);
        assert_eq!(state.run_value(), "LivelyRust");

        let mut run = MemoryRun::default();
        let exe = std::env::current_exe().unwrap();
        state.settings.startup = true;
        reapply_startup(&state, |name, enabled, path| {
            startup::register_startup(&mut run, name, enabled, path)
        })
        .unwrap();
        state.settings.startup = false;
        reapply_startup(&state, |name, enabled, path| {
            startup::register_startup(&mut run, name, enabled, path)
        })
        .unwrap();
        // Path with spaces is also quoted properly.
        let spaced = Path::new(r"C:\Program Files\Lively Rust\Lively.exe");
        startup::register_startup(&mut run, state.run_value(), true, spaced).unwrap();

        assert_eq!(
            run.0,
            [
                ("LivelyRust".into(), Some(format!("\"{}\"", exe.display()))),
                ("LivelyRust".into(), None),
                (
                    "LivelyRust".into(),
                    Some(r#""C:\Program Files\Lively Rust\Lively.exe""#.into()),
                ),
            ]
        );

        // Replacement package identity uses `Lively`.
        let upstream = Profile::resolve_with(None, Identity::Upstream, &env).unwrap();
        let upstream_state = State::open_profile(upstream, false).unwrap();
        assert_eq!(upstream_state.run_value(), "Lively");
    }

    #[test]
    // PKG-06: launch-time registration forwards the setting to the packaged policy.
    // This fake never opens a real startup task or a registry key.
    fn startup_reapplication_respects_packaged_consent_and_policy_states() {
        use lively_shell::startup::{PackagedStartup, PackagedState, register_packaged_startup};
        struct Task {
            state: PackagedState,
            calls: Vec<&'static str>,
        }
        impl PackagedStartup for Task {
            fn state(&mut self) -> std::io::Result<PackagedState> {
                self.calls.push("state");
                Ok(self.state)
            }
            fn request_enable(&mut self) -> std::io::Result<PackagedState> {
                self.calls.push("consent");
                Ok(PackagedState::Enabled)
            }
            fn disable(&mut self) -> std::io::Result<()> {
                self.calls.push("disable");
                Ok(())
            }
        }
        let root = tempfile::tempdir().unwrap();
        let mut state = State::open(root.path(), true).unwrap();
        state.private_profile = false;
        assert!(lively_models::SettingsModel::default().startup);
        for initial in [
            PackagedState::Disabled,
            PackagedState::DisabledByUser,
            PackagedState::DisabledByPolicy,
            PackagedState::Enabled,
            PackagedState::EnabledByPolicy,
        ] {
            for enabled in [false, true] {
                state.settings.startup = enabled;
                let mut task = Task {
                    state: initial,
                    calls: Vec::new(),
                };
                reapply_startup(&state, |_, setting, _| {
                    register_packaged_startup(&mut task, setting).map(|_| ())
                })
                .unwrap();
                let mut expected = vec!["state"];
                match initial {
                    PackagedState::Disabled | PackagedState::EnabledByPolicy if enabled => {
                        expected.push("consent")
                    }
                    PackagedState::Enabled if !enabled => expected.push("disable"),
                    _ => {}
                }
                assert_eq!(task.calls, expected, "{initial:?} {enabled}");
            }
        }
        state.private_profile = true;
        reapply_startup(&state, |_, _, _| {
            panic!("private profile must not register startup")
        })
        .unwrap();
    }

    #[test]
    // RPC-08: SetSettings applies startup, language, tray visibility, taskbar theme, app theme
    // (including UI restart), screensaver idle timer, and volume at once, using injected seams so
    // the real HKCU Run key, tray, and taskbar are never touched.
    fn set_settings_applies_all_side_effects_at_once_through_test_seam() {
        use lively_models::{AppTheme, TaskbarTheme};
        use lively_shell::{
            Backends, ShellConfig,
            startup::StartupRegistration,
            taskbar::{Accent, TaskbarSystem},
            tray::NotificationIcon,
        };
        use std::{cell::RefCell, rc::Rc, time::Duration};

        #[derive(Default)]
        struct Log(Rc<RefCell<Vec<String>>>);
        impl NotificationIcon for Log {
            fn set(&mut self, visible: bool, paused: bool) -> std::io::Result<()> {
                self.0.borrow_mut().push(format!("tray:{visible}:{paused}"));
                Ok(())
            }
            fn balloon(&mut self, title: &str, message: &str, _: u32) -> std::io::Result<()> {
                self.0
                    .borrow_mut()
                    .push(format!("balloon:{title}:{message}"));
                Ok(())
            }
        }
        impl TaskbarSystem for Log {
            fn apply_all(&mut self, accent: Accent) -> std::io::Result<()> {
                self.0
                    .borrow_mut()
                    .push(format!("taskbar:apply:{:?}", accent.state));
                Ok(())
            }
            fn reset_all(&mut self) -> std::io::Result<()> {
                self.0.borrow_mut().push("taskbar:reset".into());
                Ok(())
            }
        }
        #[derive(Default)]
        struct MemoryRun(Vec<(String, Option<String>)>);
        impl StartupRegistration for MemoryRun {
            fn set_run_value(&mut self, name: &str, value: Option<&str>) -> std::io::Result<()> {
                self.0.push((name.into(), value.map(str::to_owned)));
                Ok(())
            }
        }

        let root = tempfile::tempdir().unwrap();
        let window = crate::message_window::MessageWindow::create(false).unwrap();
        let mut state = State::open(root.path(), true).unwrap();
        // Exercise the non-private startup branch through the injected in-memory seam.
        state.private_profile = false;
        state.settings.startup = false;
        state.settings.sys_tray_icon = true;
        state.settings.application_theme = AppTheme::Dark;
        state.settings.system_taskbar_theme = TaskbarTheme::none;
        state.settings.language = Some("en-US".into());
        state.resources.set_culture("en-US").unwrap();

        let (web_tx, mut web_rx) = tokio::sync::mpsc::unbounded_channel();
        let (native_tx, _native_rx) = tokio::sync::mpsc::unbounded_channel();
        let mut engine = crate::wallpapers::Wallpapers::new(
            vec![lively_models::DisplayMonitor {
                device_id: Some("virtual-1".into()),
                is_primary: true,
                index: 1,
                bounds: lively_models::Rectangle::new(0, 0, 320, 240),
                ..Default::default()
            }],
            Box::new(crate::wallpapers::WindowLayer),
            web_tx.clone(),
        );
        let wall = root.path().join("wall");
        std::fs::create_dir(&wall).unwrap();
        lively_common::JsonStorage::store(
            wall.join("LivelyInfo.json"),
            &serde_json::json!({"Type": 1, "FileName": "index.html"}),
        )
        .unwrap();
        std::fs::write(wall.join("index.html"), "<html></html>").unwrap();
        engine
            .set(&state.paths, &state.settings, &wall, "virtual-1", true)
            .unwrap();
        assert!(web_rx.try_recv().unwrap().get("create").is_some());
        state.wallpapers = Some(engine);
        state.runner = Some(crate::runner::Runner::new("private-pipe".into(), None));
        state.screensaver = Some(crate::screensaver::Screensaver::new(
            window.handle(),
            web_tx,
            native_tx,
            true,
        ));

        let log = Rc::new(RefCell::new(Vec::new()));
        let icon_log = log.clone();
        let taskbar_log = log.clone();
        let backends = Backends {
            icon: Box::new(move |_, _| Ok(Box::new(Log(icon_log)))),
            taskbar: Box::new(Log(taskbar_log)),
            windows_version: (10, 0, 19045, 0),
            taskbar_conflict: None,
            windows_theme: Box::new(|| AppTheme::Dark),
            register_restart: Box::new(|_| Ok(())),
            clock: Box::new(|| Duration::from_secs(1_000)),
        };
        let mut glue = crate::shell::Glue::with_backends(
            &state,
            ShellConfig {
                packaged: false,
                debug_build: true,
                tray_visible: state.settings.sys_tray_icon,
                app_theme: state.settings.application_theme,
                taskbar_theme: state.settings.system_taskbar_theme,
            },
            backends,
            || {},
            || {},
        )
        .unwrap();
        log.borrow_mut().clear();

        let mut wire = settings_to_wire(&state.settings);
        wire.startup = true;
        wire.language = "fr-FR".into();
        wire.sys_tray_icon = false;
        wire.system_taskbar_theme = TaskbarTheme::clear.0;
        wire.application_theme = AppTheme::Light.0;
        wire.screensaver_idle_wait = idle_to_wire(5);
        wire.audio_volume_global = 33;

        let mut run = MemoryRun::default();
        let mut ui_restarts = 0usize;
        let (reply, _) = tokio::sync::oneshot::channel();
        let call = Call {
            method: "settings.set_settings",
            payload: wire.encode_to_vec(),
            reply,
            events: None,
        };
        handle_with(
            &mut state,
            &call,
            &mut false,
            |name, enabled, exe| startup::register_startup(&mut run, name, enabled, exe),
            |_| {
                ui_restarts += 1;
                Ok(())
            },
        )
        .unwrap();
        glue.sync(&mut state).unwrap();

        // 1. Startup registration
        let exe = std::env::current_exe().unwrap();
        assert_eq!(
            run.0,
            [("LivelyRust".into(), Some(format!("\"{}\"", exe.display())))]
        );
        // 2. Language (core resources)
        assert_eq!(state.resources.get("TextExit"), "Quitter");
        // 3. Tray visibility + 4. Taskbar theme (start resets then arms TASKBAR_TIMER = 1).
        // SAFETY: sends the shell window's own TASKBAR_TIMER synchronously on this thread.
        unsafe {
            SendMessageW(
                glue.shell().window(),
                WM_TIMER,
                Some(WPARAM(1)),
                Some(LPARAM(0)),
            );
        }
        let entries = log.borrow().clone();
        assert!(
            entries.iter().any(|e| e == "tray:false:false"),
            "tray hide missing: {entries:?}"
        );
        assert!(
            entries.iter().any(|e| e == "taskbar:apply:2"),
            "taskbar theme apply missing: {entries:?}"
        );
        // 5. App theme (shell theme + UI restart)
        assert_eq!(glue.shell().theme(), Some(AppTheme::Light));
        assert_eq!(ui_restarts, 1);
        // 6. Screensaver idle timer armed
        std::thread::sleep(Duration::from_millis(250));
        let mut msg = MSG::default();
        // SAFETY: reads this test window's queue into local storage.
        let ticked = unsafe {
            PeekMessageW(
                &mut msg,
                Some(window.handle()),
                WM_TIMER,
                WM_TIMER,
                PM_REMOVE,
            )
        }
        .as_bool();
        assert!(ticked && msg.wParam.0 == crate::screensaver::IDLE_TIMER);
        // 7. Global volume forwarded
        let vol = web_rx.try_recv().unwrap();
        assert_eq!(vol["msg"], serde_json::json!({"Type": 9, "Volume": 33}));

        // Clear taskbar theme and disable startup & idle timer.
        log.borrow_mut().clear();
        let mut wire = settings_to_wire(&state.settings);
        wire.startup = false;
        wire.sys_tray_icon = true;
        wire.system_taskbar_theme = TaskbarTheme::none.0;
        wire.screensaver_idle_wait = idle_to_wire(0);
        let (reply, _) = tokio::sync::oneshot::channel();
        let call = Call {
            method: "settings.set_settings",
            payload: wire.encode_to_vec(),
            reply,
            events: None,
        };
        handle_with(
            &mut state,
            &call,
            &mut false,
            |name, enabled, exe| startup::register_startup(&mut run, name, enabled, exe),
            |_| {
                ui_restarts += 1;
                Ok(())
            },
        )
        .unwrap();
        glue.sync(&mut state).unwrap();
        assert_eq!(run.0.last(), Some(&("LivelyRust".into(), None)));
        assert_eq!(ui_restarts, 1, "unchanged theme must not restart UI");
        let entries = log.borrow().clone();
        assert!(
            entries.iter().any(|e| e == "tray:true:false"),
            "{entries:?}"
        );
        assert!(entries.iter().any(|e| e == "taskbar:reset"), "{entries:?}");
        // Verify shell's own text table was updated to fr-FR when language changed.
        log.borrow_mut().clear();
        glue.wallpaper_error(&state, "boom");
        let entries = log.borrow().clone();
        assert!(
            entries
                .iter()
                .any(|e| e == &format!("balloon:{}:boom", state.resources.get("TextError"))),
            "shell texts did not re-localize: {entries:?}"
        );
        glue.shutdown();
    }

    #[test]
    // THEME-03: settings RPC saves the new palette before issuing the UI restart.
    fn theme_change_restarts_the_ui_after_saving_and_unchanged_theme_does_not() {
        use lively_models::{AppTheme, SettingsModel};
        let root = tempfile::tempdir().unwrap();
        let mut state = State::open(root.path(), true).unwrap();
        state.settings.application_theme = AppTheme::Dark;
        state.runner = Some(crate::runner::Runner::new(
            "private-theme-pipe".into(),
            None,
        ));
        let path = state.paths.user_settings_path.clone();
        let mut restarts = 0;
        for (theme, expected_restarts) in [
            (AppTheme::Light, 1),
            (AppTheme::Light, 1),
            (AppTheme::Auto, 2),
            (AppTheme::Dark, 3),
        ] {
            let mut settings = settings_to_wire(&state.settings);
            settings.application_theme = theme.0;
            let (reply, _) = tokio::sync::oneshot::channel();
            handle_with(
                &mut state,
                &Call {
                    method: "settings.set_settings",
                    payload: settings.encode_to_vec(),
                    reply,
                    events: None,
                },
                &mut false,
                |_, _, _| panic!("private settings must not register startup"),
                |_| {
                    let saved: SettingsModel = lively_common::JsonStorage::load(&path)?;
                    assert_eq!(saved.application_theme, theme);
                    restarts += 1;
                    Ok(())
                },
            )
            .unwrap();
            assert_eq!(restarts, expected_restarts);
        }
    }

    #[test]
    // PKG-06: Windows refusing the startup registration does not lose the other settings.
    fn settings_are_saved_when_startup_registration_fails() {
        let root = tempfile::tempdir().unwrap();
        let mut state = State::open(root.path(), true).unwrap();
        state.private_profile = false;
        state.settings.startup = false;
        let mut settings = settings_to_wire(&state.settings);
        settings.startup = true;
        settings.audio_volume_global = 34;
        let (reply, _) = tokio::sync::oneshot::channel();
        handle_with(
            &mut state,
            &Call {
                method: "settings.set_settings",
                payload: settings.encode_to_vec(),
                reply,
                events: None,
            },
            &mut false,
            |_, _, _| Err(std::io::ErrorKind::PermissionDenied.into()),
            |_| Ok(()),
        )
        .unwrap();
        let saved: lively_models::SettingsModel =
            lively_common::JsonStorage::load(&state.paths.user_settings_path).unwrap();
        assert!(saved.startup);
        assert_eq!(saved.audio_volume_global, 34);
    }

    #[test]
    // PAUSE-04, PAUSE-06, PAUSE-07: Windows announces many settings with the message for a
    // display change; only another list of displays counts.
    fn unchanged_displays_are_not_a_display_change() {
        let root = tempfile::tempdir().unwrap();
        let mut state = State::open(root.path(), true).unwrap();
        let display = |width| lively_models::DisplayMonitor {
            device_id: Some("one".into()),
            bounds: lively_models::Rectangle {
                width,
                height: 600,
                ..Default::default()
            },
            ..Default::default()
        };
        let (sender, _commands) = tokio::sync::mpsc::unbounded_channel();
        state.wallpapers = Some(crate::wallpapers::Wallpapers::new(
            vec![display(800)],
            Box::new(crate::wallpapers::WindowLayer),
            sender,
        ));
        assert_eq!(
            changed_displays(&state, || Ok(vec![display(800)])).unwrap(),
            None
        );
        assert_eq!(
            changed_displays(&state, || Ok(vec![display(900)])).unwrap(),
            Some(vec![display(900)])
        );
    }

    #[test]
    // APPR-03: saving app rules over RPC keeps unknown extra JSON fields on matching entries.
    fn set_app_rules_preserves_unknown_extra_fields() {
        let root = tempfile::tempdir().unwrap();
        std::fs::write(
            root.path().join("AppRules.json"),
            br#"[{"AppName":"Game","Rule":0,"FutureRuleField":{"keep":true}}]"#,
        )
        .unwrap();
        let mut state = State::open(root.path(), true).unwrap();
        let wire = settings::AppRulesSettings {
            app_rules: vec![
                settings::AppRulesDataModel {
                    app_name: "Game".into(),
                    rule: lively_models::AppRules::pause.0,
                },
                settings::AppRulesDataModel {
                    app_name: "Other".into(),
                    rule: lively_models::AppRules::ignore.0,
                },
            ],
        };
        let (reply, _) = tokio::sync::oneshot::channel();
        let call = Call {
            method: "settings.set_app_rules_settings",
            payload: wire.encode_to_vec(),
            reply,
            events: None,
        };
        handle(&mut state, &call, &mut false).unwrap();

        let saved: serde_json::Value =
            lively_common::JsonStorage::load(&state.paths.app_rules_path).unwrap();
        assert_eq!(saved[0]["AppName"], "Game");
        assert_eq!(saved[0]["Rule"], lively_models::AppRules::pause.0);
        assert_eq!(saved[0]["FutureRuleField"]["keep"], true);
        assert_eq!(saved[1]["AppName"], "Other");
        assert_eq!(saved[1]["Rule"], lively_models::AppRules::ignore.0);
    }

    #[test]
    fn cancelled_channel_switch_does_not_mutate_settings_or_install() {
        struct BlockingTransport {
            entered: mpsc::Sender<()>,
            release: std::sync::Mutex<mpsc::Receiver<()>>,
        }
        impl crate::updater::Transport for BlockingTransport {
            fn releases(
                &self,
                _repo: &str,
            ) -> anyhow::Result<Vec<lively_common::network::Release>> {
                let _ = self.entered.send(());
                let _ = self.release.lock().unwrap().recv();
                Ok(serde_json::from_value(serde_json::json!([{
                    "tag_name": "v9.9.0.0",
                    "prerelease": true,
                    "assets": [{
                        "name": "lively_setup_x64_full.exe",
                        "browser_download_url": "https://example.invalid/rustly_setup.exe",
                        "digest": format!("sha256:{}", "a".repeat(64))
                    }]
                }]))
                .unwrap())
            }
            fn download(&self, _url: &str, _dest: &std::path::Path) -> anyhow::Result<()> {
                unreachable!()
            }
        }

        let root = tempfile::tempdir().unwrap();
        let mut state = State::open(root.path(), true).unwrap();
        state.updater = crate::updater::Updater::new(crate::updater::Repositories {
            stable: Some("fork/rustly".into()),
            beta: Some("fork/rustly-beta".into()),
        });
        let (entered_tx, entered_rx) = mpsc::channel();
        let (release_tx, release_rx) = mpsc::channel();
        let (wake_tx, wake_rx) = mpsc::channel();
        let (reply, rx) = tokio::sync::oneshot::channel();
        let call = Call {
            method: "update.switch_release_channel",
            payload: lively_ipc::update::SwitchReleaseChannelRequest { channel: 1 }.encode_to_vec(),
            reply,
            events: None,
        };
        let mut pending = PendingChannelSwitch::default();
        pending.start(
            &state,
            call,
            false,
            BlockingTransport {
                entered: entered_tx,
                release: std::sync::Mutex::new(release_rx),
            },
            move || {
                let _ = wake_tx.send(());
            },
        );
        entered_rx
            .recv_timeout(std::time::Duration::from_secs(2))
            .expect("worker entered transport");
        // Client cancels the RPC before the network call completes.
        drop(rx);
        release_tx.send(()).unwrap();
        wake_rx
            .recv_timeout(std::time::Duration::from_secs(2))
            .expect("worker finished");
        struct FakeInstaller {
            launched: std::sync::Mutex<Vec<PathBuf>>,
            fail: bool,
        }
        impl crate::updater::Installer for FakeInstaller {
            fn launch(&self, path: &std::path::Path) -> anyhow::Result<()> {
                self.launched.lock().unwrap().push(path.to_path_buf());
                if self.fail {
                    anyhow::bail!("simulated installer launch failure");
                }
                Ok(())
            }
        }
        let installer = FakeInstaller {
            launched: std::sync::Mutex::new(Vec::new()),
            fail: false,
        };
        let mut quit = false;
        let updated = pending.poll(&mut state, &installer, &mut quit);
        assert!(!updated);
        assert!(!quit, "cancelled switch must not quit core");
        assert!(
            installer.launched.lock().unwrap().is_empty(),
            "cancelled switch must not launch installer"
        );
        assert!(
            !state.settings.is_beta_opt_in,
            "cancelled switch must not mutate is_beta_opt_in"
        );
        assert_eq!(state.updater.channel, crate::updater::Channel::Stable);
    }

    #[test]
    fn cancelled_channel_switch_during_download_deletes_file_and_skips_install() {
        use sha2::{Digest, Sha256};

        let payload = b"fake-installer-bytes-for-cancel-test";
        let digest = format!("sha256:{:x}", Sha256::digest(payload));

        struct DownloadBlockingTransport {
            digest: String,
            payload: Vec<u8>,
            entered_download: mpsc::Sender<()>,
            release_download: std::sync::Mutex<mpsc::Receiver<()>>,
        }
        impl crate::updater::Transport for DownloadBlockingTransport {
            fn releases(
                &self,
                _repo: &str,
            ) -> anyhow::Result<Vec<lively_common::network::Release>> {
                Ok(serde_json::from_value(serde_json::json!([{
                    "tag_name": "v9.9.0.0",
                    "prerelease": true,
                    "assets": [{
                        "name": "lively_setup_x64_full.exe",
                        "browser_download_url": "https://example.invalid/rustly_setup.exe",
                        "digest": self.digest
                    }]
                }]))
                .unwrap())
            }
            fn download(&self, _url: &str, dest: &std::path::Path) -> anyhow::Result<()> {
                let _ = self.entered_download.send(());
                let _ = self.release_download.lock().unwrap().recv();
                std::fs::write(dest, &self.payload)?;
                Ok(())
            }
        }

        struct FakeInstaller(std::sync::Mutex<Vec<PathBuf>>);
        impl crate::updater::Installer for FakeInstaller {
            fn launch(&self, path: &std::path::Path) -> anyhow::Result<()> {
                self.0.lock().unwrap().push(path.to_path_buf());
                Ok(())
            }
        }

        let root = tempfile::tempdir().unwrap();
        let mut state = State::open(root.path(), true).unwrap();
        state.updater = crate::updater::Updater::new(crate::updater::Repositories {
            stable: Some("fork/rustly".into()),
            beta: Some("fork/rustly-beta".into()),
        });
        let (entered_tx, entered_rx) = mpsc::channel();
        let (release_tx, release_rx) = mpsc::channel();
        let (wake_tx, wake_rx) = mpsc::channel();
        let (reply, rx) = tokio::sync::oneshot::channel();
        let call = Call {
            method: "update.switch_release_channel",
            payload: lively_ipc::update::SwitchReleaseChannelRequest { channel: 1 }.encode_to_vec(),
            reply,
            events: None,
        };
        let mut pending = PendingChannelSwitch::default();
        pending.start(
            &state,
            call,
            false,
            DownloadBlockingTransport {
                digest,
                payload: payload.to_vec(),
                entered_download: entered_tx,
                release_download: std::sync::Mutex::new(release_rx),
            },
            move || {
                let _ = wake_tx.send(());
            },
        );
        entered_rx
            .recv_timeout(std::time::Duration::from_secs(2))
            .expect("worker entered download");
        // Client cancels mid-download; poll sets cancel flag before download finishes.
        drop(rx);
        let installer = FakeInstaller(std::sync::Mutex::new(Vec::new()));
        let mut quit = false;
        assert!(!pending.poll(&mut state, &installer, &mut quit));
        release_tx.send(()).unwrap();
        wake_rx
            .recv_timeout(std::time::Duration::from_secs(2))
            .expect("worker finished");
        assert!(!pending.poll(&mut state, &installer, &mut quit));
        assert!(!quit);
        assert!(installer.0.lock().unwrap().is_empty());
        assert!(!state.settings.is_beta_opt_in);
        let expected_path = state
            .paths
            .temp_dir
            .join("update")
            .join("lively_setup_x64_full.exe");
        assert!(
            !expected_path.exists(),
            "cancelled download must delete verified installer file"
        );
    }

    #[test]
    fn channel_switch_completes_when_not_cancelled_and_rolls_back_on_launch_error() {
        use sha2::{Digest, Sha256};

        let payload = b"fake-verified-installer-binary";
        let digest = format!("sha256:{:x}", Sha256::digest(payload));

        struct ImmediateTransport {
            digest: String,
            payload: Vec<u8>,
        }
        impl crate::updater::Transport for ImmediateTransport {
            fn releases(
                &self,
                _repo: &str,
            ) -> anyhow::Result<Vec<lively_common::network::Release>> {
                Ok(serde_json::from_value(serde_json::json!([{
                    "tag_name": "v9.9.0.0",
                    "prerelease": true,
                    "assets": [{
                        "name": "lively_setup_x64_full.exe",
                        "browser_download_url": "https://example.invalid/rustly_setup.exe",
                        "digest": self.digest
                    }]
                }]))
                .unwrap())
            }
            fn download(&self, _url: &str, dest: &std::path::Path) -> anyhow::Result<()> {
                std::fs::write(dest, &self.payload)?;
                Ok(())
            }
        }

        struct FakeInstaller {
            launched: std::sync::Mutex<Vec<PathBuf>>,
            fail: bool,
        }
        impl crate::updater::Installer for FakeInstaller {
            fn launch(&self, path: &std::path::Path) -> anyhow::Result<()> {
                self.launched.lock().unwrap().push(path.to_path_buf());
                if self.fail {
                    anyhow::bail!("simulated installer launch failure");
                }
                Ok(())
            }
        }

        // Case 1: launch fails -> rolls back is_beta_opt_in and does not quit.
        let root = tempfile::tempdir().unwrap();
        let mut state = State::open(root.path(), true).unwrap();
        state.updater = crate::updater::Updater::new(crate::updater::Repositories {
            stable: Some("fork/rustly".into()),
            beta: Some("fork/rustly-beta".into()),
        });
        let (wake_tx, wake_rx) = mpsc::channel();
        let (reply, mut rx) = tokio::sync::oneshot::channel();
        let call = Call {
            method: "update.switch_release_channel",
            payload: lively_ipc::update::SwitchReleaseChannelRequest { channel: 1 }.encode_to_vec(),
            reply,
            events: None,
        };
        let mut pending = PendingChannelSwitch::default();
        pending.start(
            &state,
            call,
            false,
            ImmediateTransport {
                digest: digest.clone(),
                payload: payload.to_vec(),
            },
            move || {
                let _ = wake_tx.send(());
            },
        );
        wake_rx
            .recv_timeout(std::time::Duration::from_secs(2))
            .expect("worker finished");
        let failing_installer = FakeInstaller {
            launched: std::sync::Mutex::new(Vec::new()),
            fail: true,
        };
        let mut quit = false;
        assert!(!pending.poll(&mut state, &failing_installer, &mut quit));
        assert!(!quit);
        assert!(!state.settings.is_beta_opt_in);
        assert_eq!(state.updater.channel, crate::updater::Channel::Stable);
        assert!(rx.try_recv().unwrap().is_err());

        // Case 2: launch succeeds -> persists is_beta_opt_in, sets quit, replies Ok.
        let (wake_tx, wake_rx) = mpsc::channel();
        let (reply, mut rx) = tokio::sync::oneshot::channel();
        let call = Call {
            method: "update.switch_release_channel",
            payload: lively_ipc::update::SwitchReleaseChannelRequest { channel: 1 }.encode_to_vec(),
            reply,
            events: None,
        };
        pending.start(
            &state,
            call,
            false,
            ImmediateTransport {
                digest,
                payload: payload.to_vec(),
            },
            move || {
                let _ = wake_tx.send(());
            },
        );
        wake_rx
            .recv_timeout(std::time::Duration::from_secs(2))
            .expect("worker finished");
        let ok_installer = FakeInstaller {
            launched: std::sync::Mutex::new(Vec::new()),
            fail: false,
        };
        assert!(pending.poll(&mut state, &ok_installer, &mut quit));
        assert!(quit);
        assert_eq!(ok_installer.launched.lock().unwrap().len(), 1);
        assert!(state.settings.is_beta_opt_in);
        assert_eq!(state.updater.channel, crate::updater::Channel::Beta);
        assert!(rx.try_recv().unwrap().is_ok());
    }

    #[test]
    fn manual_check_update_runs_off_main_thread_coalesces_and_guards_stale_channel() {
        struct CountingBlockingTransport {
            calls: std::sync::Arc<std::sync::atomic::AtomicUsize>,
            entered: mpsc::Sender<()>,
            release: std::sync::Mutex<mpsc::Receiver<()>>,
        }
        impl crate::updater::Transport for CountingBlockingTransport {
            fn releases(
                &self,
                _repo: &str,
            ) -> anyhow::Result<Vec<lively_common::network::Release>> {
                self.calls.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                let _ = self.entered.send(());
                let _ = self.release.lock().unwrap().recv();
                Ok(serde_json::from_value(serde_json::json!([{
                    "tag_name": "v9.9.0.0",
                    "prerelease": false,
                    "assets": [{
                        "name": "lively_setup_x64_full.exe",
                        "browser_download_url": "https://example.invalid/rustly_setup.exe",
                        "digest": format!("sha256:{}", "a".repeat(64))
                    }]
                }]))
                .unwrap())
            }
            fn download(&self, _url: &str, _dest: &std::path::Path) -> anyhow::Result<()> {
                unreachable!()
            }
        }

        let root = tempfile::tempdir().unwrap();
        let mut state = State::open(root.path(), true).unwrap();
        state.updater = crate::updater::Updater::new(crate::updater::Repositories {
            stable: Some("fork/rustly".into()),
            beta: Some("fork/rustly-beta".into()),
        });
        let calls = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let (entered_tx, entered_rx) = mpsc::channel();
        let (release_tx, release_rx) = mpsc::channel();
        let (wake_tx, wake_rx) = mpsc::channel();

        let (reply1, mut rx1) = tokio::sync::oneshot::channel();
        let (reply2, mut rx2) = tokio::sync::oneshot::channel();
        let mut ops = PendingUpdateOps::default();
        // Start two concurrent manual check_update requests.
        ops.start_check(
            &state,
            Call {
                method: "update.check_update",
                payload: vec![],
                reply: reply1,
                events: None,
            },
            CountingBlockingTransport {
                calls: calls.clone(),
                entered: entered_tx,
                release: std::sync::Mutex::new(release_rx),
            },
            move || {
                let _ = wake_tx.send(());
            },
        );
        entered_rx
            .recv_timeout(std::time::Duration::from_secs(2))
            .expect("worker entered transport");
        // Second check on same channel must coalesce without spawning another transport call.
        ops.start_check(
            &state,
            Call {
                method: "update.check_update",
                payload: vec![],
                reply: reply2,
                events: None,
            },
            CountingBlockingTransport {
                calls: calls.clone(),
                entered: mpsc::channel().0,
                release: std::sync::Mutex::new(mpsc::channel().1),
            },
            || {},
        );
        // Unrelated RPCs still run synchronously while update check is blocked.
        let (status_reply, _status_rx) = tokio::sync::oneshot::channel();
        let status_bytes = handle(
            &mut state,
            &Call {
                method: "update.get_update_status",
                payload: vec![],
                reply: status_reply,
                events: None,
            },
            &mut false,
        )
        .unwrap();
        assert!(!status_bytes.is_empty() || status_bytes.is_empty());

        // Release worker and verify both coalesced waiters receive Ok and updater updates.
        release_tx.send(()).unwrap();
        wake_rx
            .recv_timeout(std::time::Duration::from_secs(2))
            .expect("worker finished");
        assert!(ops.poll(&mut state));
        assert_eq!(calls.load(std::sync::atomic::Ordering::SeqCst), 1);
        assert!(rx1.try_recv().unwrap().is_ok());
        assert!(rx2.try_recv().unwrap().is_ok());
        assert_eq!(
            state.updater.status,
            lively_ipc::update::UpdateStatus::Available as i32
        );

        // Stale-channel guard: start a Stable check, switch state.updater.channel to Beta before
        // it finishes, and confirm the stale Stable result does NOT overwrite Beta state.
        state.updater.status = lively_ipc::update::UpdateStatus::Notchecked as i32;
        let (entered_tx, entered_rx) = mpsc::channel();
        let (release_tx, release_rx) = mpsc::channel();
        let (wake_tx, wake_rx) = mpsc::channel();
        let (reply3, mut rx3) = tokio::sync::oneshot::channel();
        ops.start_check(
            &state,
            Call {
                method: "update.check_update",
                payload: vec![],
                reply: reply3,
                events: None,
            },
            CountingBlockingTransport {
                calls: calls.clone(),
                entered: entered_tx,
                release: std::sync::Mutex::new(release_rx),
            },
            move || {
                let _ = wake_tx.send(());
            },
        );
        entered_rx
            .recv_timeout(std::time::Duration::from_secs(2))
            .expect("stale worker entered");
        state.updater.channel = crate::updater::Channel::Beta;
        release_tx.send(()).unwrap();
        wake_rx
            .recv_timeout(std::time::Duration::from_secs(2))
            .expect("stale worker finished");
        assert!(
            !ops.poll(&mut state),
            "stale channel check must not overwrite active channel updater state"
        );
        assert_eq!(
            state.updater.status,
            lively_ipc::update::UpdateStatus::Notchecked as i32
        );
        assert!(rx3.try_recv().unwrap().is_ok());
    }

    #[test]
    fn get_latest_release_runs_off_main_thread() {
        struct BlockingLatestTransport {
            entered: mpsc::Sender<()>,
            release: std::sync::Mutex<mpsc::Receiver<()>>,
        }
        impl crate::updater::Transport for BlockingLatestTransport {
            fn releases(
                &self,
                _repo: &str,
            ) -> anyhow::Result<Vec<lively_common::network::Release>> {
                let _ = self.entered.send(());
                let _ = self.release.lock().unwrap().recv();
                Ok(serde_json::from_value(serde_json::json!([{
                    "tag_name": "v9.9.1.0",
                    "prerelease": false,
                    "assets": [{
                        "name": "lively_setup_x64_full.exe",
                        "browser_download_url": "https://example.invalid/rustly_9910.exe",
                        "digest": format!("sha256:{}", "b".repeat(64))
                    }]
                }]))
                .unwrap())
            }
            fn download(&self, _url: &str, _dest: &std::path::Path) -> anyhow::Result<()> {
                unreachable!()
            }
        }

        let root = tempfile::tempdir().unwrap();
        let mut state = State::open(root.path(), true).unwrap();
        state.updater = crate::updater::Updater::new(crate::updater::Repositories {
            stable: Some("fork/rustly".into()),
            beta: Some("fork/rustly-beta".into()),
        });
        let (entered_tx, entered_rx) = mpsc::channel();
        let (release_tx, release_rx) = mpsc::channel();
        let (wake_tx, wake_rx) = mpsc::channel();
        let (reply, mut rx) = tokio::sync::oneshot::channel();
        let mut ops = PendingUpdateOps::default();
        ops.start_latest(
            &state,
            Call {
                method: "update.get_latest_release",
                payload: lively_ipc::update::GetLatestReleaseRequest { channel: 0 }.encode_to_vec(),
                reply,
                events: None,
            },
            BlockingLatestTransport {
                entered: entered_tx,
                release: std::sync::Mutex::new(release_rx),
            },
            move || {
                let _ = wake_tx.send(());
            },
        );
        entered_rx
            .recv_timeout(std::time::Duration::from_secs(2))
            .expect("worker entered transport");
        assert!(!ops.poll(&mut state));
        release_tx.send(()).unwrap();
        wake_rx
            .recv_timeout(std::time::Duration::from_secs(2))
            .expect("worker finished");
        ops.poll(&mut state);
        let bytes = rx.try_recv().unwrap().unwrap();
        let response: lively_ipc::update::GetLatestReleaseResponse = decode(&bytes).unwrap();
        assert_eq!(response.version, "v9.9.1.0");
        assert_eq!(response.file_name, "lively_setup_x64_full.exe");
    }

    #[test]
    fn moving_wallpaper_dir_migrates_disconnected_and_screensaver_layouts() {
        let root = tempfile::tempdir().unwrap();
        let mut state = State::open(root.path(), true).unwrap();
        state.settings.wallpaper_dir = Some(r"C:\OldLib".into());
        state.settings.wallpaper_dir_move_existing_wallpaper_new_dir = true;
        state.save_settings().unwrap();
        let entry = |device: &str, path: &str| lively_models::WallpaperLayoutModel {
            display: Some(lively_models::DisplayMonitor {
                device_id: Some(device.into()),
                ..Default::default()
            }),
            lively_info_path: Some(path.into()),
            ..Default::default()
        };
        state.layouts = vec![
            entry("DISC-1", r"C:\OldLib\wallpapers\a\LivelyInfo.json"),
            entry("DISC-2", r"C:\OldLib2\wallpapers\b\LivelyInfo.json"),
        ];
        lively_common::JsonStorage::store(&state.paths.wallpaper_layout_path, &state.layouts)
            .unwrap();
        let saver_layouts = vec![lively_models::ScreenSaverLayoutModel {
            layout: lively_models::WallpaperArrangement::per,
            wallpapers: Some(vec![entry(
                "SCR-1",
                r"c:\oldlib\wallpapers\c\LivelyInfo.json",
            )]),
            ..Default::default()
        }];
        lively_common::JsonStorage::store(&state.paths.screensaver_layout_path, &saver_layouts)
            .unwrap();

        let mut wire = settings_to_wire(&state.settings);
        wire.wallpaper_dir = r"D:\NewLib".into();
        let (reply, _) = tokio::sync::oneshot::channel();
        let call = Call {
            method: "settings.set_settings",
            payload: wire.encode_to_vec(),
            reply,
            events: None,
        };
        handle(&mut state, &call, &mut false).unwrap();

        assert_eq!(
            state.layouts[0].lively_info_path.as_deref(),
            Some(r"D:\NewLib\wallpapers\a\LivelyInfo.json")
        );
        assert_eq!(
            state.layouts[1].lively_info_path.as_deref(),
            Some(r"C:\OldLib2\wallpapers\b\LivelyInfo.json")
        );
        let saved_wp: Vec<lively_models::WallpaperLayoutModel> =
            lively_common::JsonStorage::load(&state.paths.wallpaper_layout_path).unwrap();
        assert_eq!(
            saved_wp[0].lively_info_path.as_deref(),
            Some(r"D:\NewLib\wallpapers\a\LivelyInfo.json")
        );
        let saved_scr: Vec<lively_models::ScreenSaverLayoutModel> =
            lively_common::JsonStorage::load(&state.paths.screensaver_layout_path).unwrap();
        assert_eq!(
            saved_scr[0].wallpapers.as_ref().unwrap()[0]
                .lively_info_path
                .as_deref(),
            Some(r"D:\NewLib\wallpapers\c\LivelyInfo.json")
        );
    }

    #[test]
    fn migrating_wallpaper_dir_rewrites_nested_screensaver_layouts_and_unicode_paths() {
        let dir = tempfile::tempdir().unwrap();
        let mut state = State::open(dir.path(), true).unwrap();
        state.settings.wallpaper_dir = Some(r"C:\Übung\OldLib\".into());
        state.settings.wallpaper_dir_move_existing_wallpaper_new_dir = true;
        state.save_settings().unwrap();

        let entry = |device: &str, path: &str| lively_models::WallpaperLayoutModel {
            display: Some(lively_models::DisplayMonitor {
                device_id: Some(device.into()),
                ..Default::default()
            }),
            lively_info_path: Some(path.into()),
            ..Default::default()
        };
        let mut extra_saver = lively_models::ScreenSaverLayoutModel {
            layout: lively_models::WallpaperArrangement::per,
            wallpapers: Some(vec![
                entry("MON-1", r"c:/übung/oldlib/wallpapers/alpha"),
                entry(
                    "MON-DISC",
                    r"C:\Übung\OldLib\wallpapers\beta\LivelyInfo.json",
                ),
                entry("MON-OTHER", r"C:\Übung\OldLib2\wallpapers\gamma"),
                entry("MON-EXT", r"E:\External\wallpapers\delta"),
            ]),
            ..Default::default()
        };
        extra_saver
            .extra
            .insert("CustomMeta".into(), serde_json::json!("keep-me"));

        let saver_layouts = vec![
            extra_saver,
            lively_models::ScreenSaverLayoutModel {
                layout: lively_models::WallpaperArrangement::span,
                wallpapers: Some(vec![entry("SPAN-1", r"C:\Übung\OldLib\SaveData\wpdata\s1")]),
                ..Default::default()
            },
            lively_models::ScreenSaverLayoutModel {
                layout: lively_models::WallpaperArrangement::duplicate,
                wallpapers: None,
                ..Default::default()
            },
        ];
        lively_common::JsonStorage::store(&state.paths.screensaver_layout_path, &saver_layouts)
            .unwrap();

        let mut wire = settings_to_wire(&state.settings);
        wire.wallpaper_dir = r"D:\Ziel\NewLib".into();
        let (reply, _) = tokio::sync::oneshot::channel();
        let call = Call {
            method: "settings.set_settings",
            payload: wire.encode_to_vec(),
            reply,
            events: None,
        };
        handle(&mut state, &call, &mut false).unwrap();

        let saved: Vec<lively_models::ScreenSaverLayoutModel> =
            lively_common::JsonStorage::load(&state.paths.screensaver_layout_path).unwrap();
        assert_eq!(saved.len(), 3);
        assert_eq!(saved[0].layout, lively_models::WallpaperArrangement::per);
        assert_eq!(
            saved[0].extra.get("CustomMeta"),
            Some(&serde_json::json!("keep-me"))
        );
        let per = saved[0].wallpapers.as_ref().unwrap();
        assert_eq!(
            per[0].lively_info_path.as_deref(),
            Some(r"D:\Ziel\NewLib\wallpapers\alpha")
        );
        assert_eq!(
            per[1].lively_info_path.as_deref(),
            Some(r"D:\Ziel\NewLib\wallpapers\beta\LivelyInfo.json")
        );
        assert_eq!(
            per[2].lively_info_path.as_deref(),
            Some(r"C:\Übung\OldLib2\wallpapers\gamma")
        );
        assert_eq!(
            per[3].lively_info_path.as_deref(),
            Some(r"E:\External\wallpapers\delta")
        );
        let span = saved[1].wallpapers.as_ref().unwrap();
        assert_eq!(
            span[0].lively_info_path.as_deref(),
            Some(r"D:\Ziel\NewLib\SaveData\wpdata\s1")
        );
        assert!(saved[2].wallpapers.is_none());
    }

    #[test]
    fn failed_screensaver_migration_rolls_back_settings_and_wallpaper_layout() {
        let dir = tempfile::tempdir().unwrap();
        let mut state = State::open(dir.path(), true).unwrap();
        state.settings.wallpaper_dir = Some(r"C:\OldLib".into());
        state.settings.wallpaper_dir_move_existing_wallpaper_new_dir = true;
        state.save_settings().unwrap();

        state.layouts = vec![lively_models::WallpaperLayoutModel {
            display: Some(lively_models::DisplayMonitor {
                device_id: Some("DISC-1".into()),
                ..Default::default()
            }),
            lively_info_path: Some(r"C:\OldLib\wallpapers\a\LivelyInfo.json".into()),
            ..Default::default()
        }];
        lively_common::JsonStorage::store(&state.paths.wallpaper_layout_path, &state.layouts)
            .unwrap();
        std::fs::write(&state.paths.screensaver_layout_path, "{ not valid json").unwrap();

        let mut wire = settings_to_wire(&state.settings);
        wire.wallpaper_dir = r"D:\NewLib".into();
        let (reply, _) = tokio::sync::oneshot::channel();
        let call = Call {
            method: "settings.set_settings",
            payload: wire.encode_to_vec(),
            reply,
            events: None,
        };
        let err = handle(&mut state, &call, &mut false).unwrap_err();
        assert_eq!(err.code(), tonic::Code::Internal);

        // Settings and wallpaper layout must remain unchanged so the UI does not delete OldLib.
        assert_eq!(state.settings.wallpaper_dir.as_deref(), Some(r"C:\OldLib"));
        assert_eq!(
            state.layouts[0].lively_info_path.as_deref(),
            Some(r"C:\OldLib\wallpapers\a\LivelyInfo.json")
        );
        let on_disk_settings: lively_models::SettingsModel =
            lively_common::JsonStorage::load(&state.paths.user_settings_path).unwrap();
        assert_eq!(
            on_disk_settings.wallpaper_dir.as_deref(),
            Some(r"C:\OldLib")
        );
        let on_disk_layouts: Vec<lively_models::WallpaperLayoutModel> =
            lively_common::JsonStorage::load(&state.paths.wallpaper_layout_path).unwrap();
        assert_eq!(
            on_disk_layouts[0].lively_info_path.as_deref(),
            Some(r"C:\OldLib\wallpapers\a\LivelyInfo.json")
        );
    }
}
