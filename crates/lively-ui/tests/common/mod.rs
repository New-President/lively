//! A fake core on a private pipe, and a worker whose machine access is faked.
//! Nothing here touches the desktop, the registry or an installed Lively.
use lively_ipc::*;
use lively_models::SettingsModel;
use lively_ui::settings_effects::DesktopIcons;
use lively_ui::worker::{
    Command, HostFacts, Reply, SettingsBundle, Worker, WorkerOptions, settings_wire,
};
use lively_ui::{UiError, settings_controls};
use std::{
    path::{Path, PathBuf},
    pin::Pin,
    sync::{
        Arc, Mutex,
        atomic::{AtomicUsize, Ordering},
        mpsc,
    },
    time::Duration,
};
use tokio_stream::Stream;
use tonic::{Request, Response, Status};

/// What the fake core holds, and what it was asked to do.
#[derive(Default)]
pub struct Core {
    pub initialized: bool,
    /// Metadata returned after a successful edit, for the preview RPC fake.
    pub edit_title: Option<String>,
    /// Answer an edit like the core after the user closed its dialog (no success, no error).
    pub edit_cancelled: bool,
    /// Answer an edit with this error.
    pub edit_error: Option<String>,
    pub switch_pending: bool,
    pub switch_fails: bool,
    pub display_suffix: String,
    pub display_count: Option<i32>,
    pub settings: settings::SettingsDataModel,
    pub rules: settings::AppRulesSettings,
    pub reject_rules: bool,
    pub fail_rule_read: bool,
    pub canonical_rule_name: Option<String>,
    pub log: Vec<String>,
    /// Display and text of every message sent to a wallpaper, in order.
    pub messages: Vec<(String, String)>,
    pub running: Vec<desktop::GetWallpapersResponse>,
    pub reject_settings: Option<String>,
    pub create_unimplemented: bool,
    /// Answer Create like the core after the user cancelled.
    pub create_cancelled: bool,
    /// Refuse preview decisions with this message.
    pub reject_decision: Option<String>,
    /// Never answer preview decisions.
    pub ignore_decisions: bool,
    /// The argument lists of the automation commands.
    pub decisions: Vec<Vec<String>>,
    pub base_directory: String,
    pub library: PathBuf,
    /// One sender per subscriber of the change streams.
    pub wallpaper_events: Vec<Sender<()>>,
    pub error_events: Vec<Sender<desktop::WallpaperErrorResponse>>,
    pub display_events: Vec<Sender<()>>,
    pub update_events: Vec<Sender<()>>,
    /// `get_update_status` answers with this; `None`: unimplemented.
    pub update_status: Option<i32>,
    /// `start_update` waits while this is set, like a core that is still running the update.
    pub start_update_hold: bool,
}

pub type Sender<T> = tokio::sync::mpsc::UnboundedSender<Result<T, Status>>;

#[allow(dead_code)] // Used by the window tests.
impl Core {
    pub fn wallpapers_changed(&self) {
        for sender in &self.wallpaper_events {
            let _ = sender.send(Ok(()));
        }
    }
    pub fn wallpaper_failed(&self, error: i32, message: &str) {
        for sender in &self.error_events {
            let _ = sender.send(Ok(desktop::WallpaperErrorResponse {
                error,
                error_msg: message.into(),
            }));
        }
    }
    pub fn update_checked(&self) {
        for sender in &self.update_events {
            let _ = sender.send(Ok(()));
        }
    }
    pub fn displays_changed(&self) {
        for sender in &self.display_events {
            let _ = sender.send(Ok(()));
        }
    }
    /// End every stream, as a core that exits does.
    pub fn disconnect(&mut self) {
        self.wallpaper_events.clear();
        self.error_events.clear();
        self.display_events.clear();
        self.update_events.clear();
    }
}

#[derive(Clone)]
struct Fake(Arc<Mutex<Core>>);

impl Fake {
    fn core(&self) -> std::sync::MutexGuard<'_, Core> {
        self.0.lock().unwrap()
    }
    fn record(&self, entry: impl Into<String>) {
        self.core().log.push(entry.into());
    }
}

type Events<T> = Pin<Box<dyn Stream<Item = Result<T, Status>> + Send>>;

fn ok<T>(value: T) -> Result<Response<T>, Status> {
    Ok(Response::new(value))
}
fn empty<T: Send + 'static>() -> Events<T> {
    Box::pin(tokio_stream::iter(Vec::new()))
}
/// A stream that stays open while its sender is kept.
fn stream<T: Send + 'static>(senders: &mut Vec<Sender<T>>) -> Events<T> {
    let (sender, receiver) = tokio::sync::mpsc::unbounded_channel();
    senders.push(sender);
    Box::pin(tokio_stream::wrappers::UnboundedReceiverStream::new(
        receiver,
    ))
}
fn unused<T>() -> Result<Response<T>, Status> {
    Err(Status::unimplemented("not used by these tests"))
}

#[tonic::async_trait]
impl commands::commands_service_server::CommandsService for Fake {
    async fn show_ui(&self, _: Request<()>) -> Result<Response<()>, Status> {
        unused()
    }
    async fn close_ui(&self, _: Request<()>) -> Result<Response<()>, Status> {
        unused()
    }
    async fn restart_ui(&self, _: Request<()>) -> Result<Response<()>, Status> {
        unused()
    }
    async fn show_debugger(&self, _: Request<()>) -> Result<Response<()>, Status> {
        self.record("show_debugger");
        ok(())
    }
    async fn screensaver(
        &self,
        _: Request<commands::ScreensaverRequest>,
    ) -> Result<Response<()>, Status> {
        unused()
    }
    async fn shut_down(&self, _: Request<()>) -> Result<Response<()>, Status> {
        unused()
    }
    async fn automation_command(
        &self,
        request: Request<commands::AutomationCommandRequest>,
    ) -> Result<Response<()>, Status> {
        let silent = {
            let mut core = self.core();
            core.decisions.push(request.into_inner().args);
            if let Some(message) = core.reject_decision.clone() {
                return Err(Status::failed_precondition(message));
            }
            core.ignore_decisions
        };
        if silent {
            std::future::pending::<()>().await;
        }
        ok(())
    }
    async fn save_rect_ui(&self, _: Request<()>) -> Result<Response<()>, Status> {
        unused()
    }
    async fn restart_ui_with_args(
        &self,
        request: Request<commands::RestartRequest>,
    ) -> Result<Response<()>, Status> {
        self.record(format!("restart-ui {}", request.into_inner().start_args));
        ok(())
    }
}

#[tonic::async_trait]
impl display::display_service_server::DisplayService for Fake {
    async fn get_screens(
        &self,
        _: Request<()>,
    ) -> Result<Response<display::GetScreensResponse>, Status> {
        let count = self.core().display_count.unwrap_or(2);
        let suffix = self.core().display_suffix.clone();
        ok(display::GetScreensResponse {
            screens: (1..=count)
                .map(|index| display::ScreenData {
                    device_id: format!("display-{index}"),
                    device_name: format!("DISPLAY{index}"),
                    display_name: format!("Test display {index}{suffix}"),
                    index,
                    is_primary: index == 1,
                    bounds: Some(display::Rectangle {
                        x: (index - 1) * 1920,
                        y: 0,
                        width: 1920,
                        height: 1080,
                    }),
                    ..Default::default()
                })
                .collect(),
        })
    }
    async fn get_virtual_screen_bounds(
        &self,
        _: Request<()>,
    ) -> Result<Response<display::Rectangle>, Status> {
        unused()
    }
    type SubscribeDisplayChangedStream = Events<()>;
    async fn subscribe_display_changed(
        &self,
        _: Request<()>,
    ) -> Result<Response<Self::SubscribeDisplayChangedStream>, Status> {
        ok(stream(&mut self.core().display_events))
    }
}

#[tonic::async_trait]
impl settings::settings_service_server::SettingsService for Fake {
    async fn get_settings(
        &self,
        _: Request<()>,
    ) -> Result<Response<settings::SettingsDataModel>, Status> {
        ok(self.core().settings.clone())
    }
    async fn set_settings(
        &self,
        request: Request<settings::SettingsDataModel>,
    ) -> Result<Response<()>, Status> {
        let mut core = self.core();
        if let Some(message) = core.reject_settings.clone() {
            core.log.push("set_settings rejected".into());
            return Err(Status::failed_precondition(message));
        }
        core.log.push("set_settings".into());
        core.settings = request.into_inner();
        ok(())
    }
    async fn get_app_rules_settings(
        &self,
        _: Request<()>,
    ) -> Result<Response<settings::AppRulesSettings>, Status> {
        let mut core = self.core();
        core.log.push("get_rules".into());
        if core.fail_rule_read {
            return Err(Status::unavailable("rule read failed"));
        }
        ok(core.rules.clone())
    }
    async fn set_app_rules_settings(
        &self,
        request: Request<settings::AppRulesSettings>,
    ) -> Result<Response<()>, Status> {
        let mut core = self.core();
        core.log.push("set_rules".into());
        if core.reject_rules {
            return Err(Status::permission_denied("rule save rejected"));
        }
        core.rules = request.into_inner();
        if let Some(name) = core.canonical_rule_name.clone()
            && let Some(rule) = core.rules.app_rules.first_mut()
        {
            rule.app_name = name;
        }
        ok(())
    }
}

#[tonic::async_trait]
impl update::update_service_server::UpdateService for Fake {
    async fn check_update(&self, _: Request<()>) -> Result<Response<()>, Status> {
        self.record("check-update");
        ok(())
    }
    async fn get_update_status(
        &self,
        _: Request<()>,
    ) -> Result<Response<update::UpdateResponse>, Status> {
        match self.core().update_status {
            Some(status) => ok(update::UpdateResponse {
                status,
                ..Default::default()
            }),
            None => unused(),
        }
    }
    async fn start_update(&self, _: Request<()>) -> Result<Response<()>, Status> {
        self.record("start-update");
        while self.core().start_update_hold {
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
        ok(())
    }
    type SubscribeUpdateCheckedStream = Events<()>;
    async fn subscribe_update_checked(
        &self,
        _: Request<()>,
    ) -> Result<Response<Self::SubscribeUpdateCheckedStream>, Status> {
        ok(stream(&mut self.core().update_events))
    }
    async fn get_latest_release(
        &self,
        _: Request<update::GetLatestReleaseRequest>,
    ) -> Result<Response<update::GetLatestReleaseResponse>, Status> {
        unused()
    }
    async fn switch_release_channel(
        &self,
        request: Request<update::SwitchReleaseChannelRequest>,
    ) -> Result<Response<()>, Status> {
        self.record(format!("switch-channel {}", request.into_inner().channel));
        let (pending, fails) = {
            let core = self.core();
            (core.switch_pending, core.switch_fails)
        };
        if pending {
            return std::future::pending().await;
        }
        if fails {
            return Err(Status::unavailable("fake update failure"));
        }
        ok(())
    }
}

#[tonic::async_trait]
impl desktop::desktop_service_server::DesktopService for Fake {
    async fn set_wallpaper(
        &self,
        request: Request<desktop::SetWallpaperRequest>,
    ) -> Result<Response<()>, Status> {
        let request = request.into_inner();
        self.record(format!(
            "set {} on {}",
            request.lively_info_path, request.monitor_id
        ));
        ok(())
    }
    type GetWallpapersStream = Events<desktop::GetWallpapersResponse>;
    async fn get_wallpapers(
        &self,
        _: Request<()>,
    ) -> Result<Response<Self::GetWallpapersStream>, Status> {
        let running = self.core().running.clone();
        ok(Box::pin(tokio_stream::iter(running.into_iter().map(Ok))))
    }
    async fn preview_wallpaper(
        &self,
        _: Request<desktop::PreviewWallpaperRequest>,
    ) -> Result<Response<()>, Status> {
        unused()
    }
    async fn close_all_wallpapers(
        &self,
        _: Request<desktop::CloseAllWallpapersRequest>,
    ) -> Result<Response<()>, Status> {
        self.record("close all");
        ok(())
    }
    async fn close_wallpaper_monitor(
        &self,
        _: Request<desktop::CloseWallpaperMonitorRequest>,
    ) -> Result<Response<()>, Status> {
        unused()
    }
    async fn close_wallpaper_library(
        &self,
        request: Request<desktop::CloseWallpaperLibraryRequest>,
    ) -> Result<Response<()>, Status> {
        self.record(format!("close {}", request.into_inner().lively_info_path));
        ok(())
    }
    async fn close_wallpaper_category(
        &self,
        request: Request<desktop::CloseWallpaperCategoryRequest>,
    ) -> Result<Response<()>, Status> {
        self.record(format!("close category {}", request.into_inner().category));
        ok(())
    }
    type SubscribeWallpaperChangedStream = Events<()>;
    async fn subscribe_wallpaper_changed(
        &self,
        _: Request<()>,
    ) -> Result<Response<Self::SubscribeWallpaperChangedStream>, Status> {
        ok(stream(&mut self.core().wallpaper_events))
    }
    type SubscribeWallpaperErrorStream = Events<desktop::WallpaperErrorResponse>;
    async fn subscribe_wallpaper_error(
        &self,
        _: Request<()>,
    ) -> Result<Response<Self::SubscribeWallpaperErrorStream>, Status> {
        ok(stream(&mut self.core().error_events))
    }
    type SubscribeUpdateWallpaperStream = Events<desktop::UpdateWallpaperResponse>;
    async fn subscribe_update_wallpaper(
        &self,
        _: Request<()>,
    ) -> Result<Response<Self::SubscribeUpdateWallpaperStream>, Status> {
        ok(empty())
    }
    async fn send_message_wallpaper(
        &self,
        request: Request<desktop::WallpaperMessageRequest>,
    ) -> Result<Response<()>, Status> {
        let request = request.into_inner();
        self.core()
            .messages
            .push((request.monitor_id, request.msg.clone()));
        self.record(format!("message {}", request.msg));
        ok(())
    }
    async fn get_core_stats(
        &self,
        _: Request<()>,
    ) -> Result<Response<desktop::GetCoreStatsResponse>, Status> {
        let core = self.core();
        ok(desktop::GetCoreStatsResponse {
            base_directory: core.base_directory.clone(),
            is_core_initialized: core.initialized,
            ..Default::default()
        })
    }
    async fn take_screenshot(
        &self,
        request: Request<desktop::WallpaperScreenshotRequest>,
    ) -> Result<Response<()>, Status> {
        let request = request.into_inner();
        self.record(format!("screenshot {}", request.monitor_id));
        picture(Path::new(&request.save_path));
        ok(())
    }
    async fn edit_wallpaper(
        &self,
        request: Request<desktop::EditWallpaperRequest>,
    ) -> Result<Response<desktop::EditWallpaperResponse>, Status> {
        let folder = PathBuf::from(request.into_inner().lively_info_path);
        self.record(format!("edit {}", folder.display()));
        let (cancelled, error) = {
            let core = self.core();
            (core.edit_cancelled, core.edit_error.clone())
        };
        if cancelled {
            return ok(Default::default());
        }
        if let Some(message) = error {
            return ok(desktop::EditWallpaperResponse {
                is_success: false,
                error: Some(desktop::WallpaperErrorResponse {
                    error: 9,
                    error_msg: message,
                }),
            });
        }
        let Some(title) = self.core().edit_title.clone() else {
            return unused();
        };
        let path = folder.join("LivelyInfo.json");
        let mut info: serde_json::Value =
            serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
        info["Title"] = title.into();
        std::fs::write(path, serde_json::to_vec(&info).unwrap()).unwrap();
        ok(desktop::EditWallpaperResponse {
            is_success: true,
            error: None,
        })
    }
    async fn create_wallpaper(
        &self,
        request: Request<desktop::CreateWallpaperRequest>,
    ) -> Result<Response<desktop::CreateWallpaperResponse>, Status> {
        let request = request.into_inner();
        self.record(format!("create {} {}", request.category, request.file_path));
        let core = self.core();
        if core.create_cancelled {
            return ok(Default::default());
        }
        if core.create_unimplemented {
            return Err(Status::unimplemented("requires staged preview acceptance"));
        }
        let folder = core.library.join("created");
        wallpaper(&folder, "Created");
        ok(desktop::CreateWallpaperResponse {
            is_success: true,
            lively_info_path: folder.to_string_lossy().into_owned(),
            error: None,
        })
    }
}

/// A 4x4 picture in the format of the file extension.
pub fn picture(path: &Path) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    image::RgbImage::from_pixel(4, 4, image::Rgb([30, 90, 160]))
        .save(path)
        .unwrap();
}

/// A minimal web wallpaper folder.
pub fn wallpaper(folder: &Path, title: &str) {
    std::fs::create_dir_all(folder).unwrap();
    std::fs::write(
        folder.join("LivelyInfo.json"),
        serde_json::json!({ "Title": title, "Type": 1, "FileName": "index.html" }).to_string(),
    )
    .unwrap();
    std::fs::write(folder.join("index.html"), "<p>test</p>").unwrap();
}

pub fn running(path: &str, category: i32, display: &str) -> desktop::GetWallpapersResponse {
    let mut response = desktop::GetWallpapersResponse {
        lively_info_path: path.into(),
        category,
        screen: Some(Default::default()),
        ..Default::default()
    };
    if let Some(screen) = response.screen.as_mut() {
        screen.device_id = display.into();
    }
    response
}

/// The WebView2 installer in tests: it notes what it was asked and never touches the network
/// or starts a setup.
#[derive(Default)]
pub struct FakeSetup {
    pub calls: Vec<String>,
    pub fail: bool,
}

impl lively_ui::webview::Steps for FakeSetup {
    fn download(&mut self, url: &str, file: &Path) -> Result<(), UiError> {
        self.calls.push(format!("download {url}"));
        if self.fail {
            return Err(UiError("offline".into()));
        }
        std::fs::write(file, "setup").map_err(|e| UiError(e.to_string()))
    }
    fn run(&mut self, file: &Path, arguments: &[&str]) -> Result<(), UiError> {
        assert!(file.is_file(), "the setup runs only once it is saved");
        self.calls.push(format!("run {}", arguments.join(" ")));
        Ok(())
    }
}

struct FakeIcons(Arc<Mutex<Vec<bool>>>);
impl DesktopIcons for FakeIcons {
    fn visible(&mut self, visible: bool) -> Result<(), UiError> {
        self.0.lock().unwrap().push(visible);
        Ok(())
    }
}

pub struct Rig {
    #[allow(dead_code)] // Used by the window and independent-preview tests.
    pub pipe: String,
    pub worker: Worker,
    core: Arc<Mutex<Core>>,
    /// Every call to the desktop icons, newest last.
    pub icons: Arc<Mutex<Vec<bool>>>,
    /// What the WebView2 installer was asked.
    #[allow(dead_code)] // Used by the window tests.
    pub setup: Arc<Mutex<FakeSetup>>,
    /// Lively's data folder for this test.
    pub data: tempfile::TempDir,
}

impl Rig {
    pub fn new(edit: impl FnOnce(&mut SettingsModel)) -> Self {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let name = format!(
            r"\\.\pipe\Grpc_LIVELY-RS:test:ui-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        );
        let data = tempfile::tempdir().unwrap();
        let library = data.path().join("Library");
        std::fs::create_dir_all(&library).unwrap();
        let mut model = SettingsModel {
            // A fixed language keeps results independent of this PC.
            language: Some("en-US".into()),
            wallpaper_dir: Some(library.to_string_lossy().into_owned()),
            ..Default::default()
        };
        edit(&mut model);
        let core = Arc::new(Mutex::new(Core {
            initialized: true,
            settings: settings_wire::to_wire(&model, &Default::default()),
            library,
            ..Default::default()
        }));
        let fake = Fake(core.clone());
        let (ready, listening) = mpsc::channel();
        let pipe = name.clone();
        // Ends with the test process.
        std::thread::spawn(move || {
            runtime().unwrap().block_on(async move {
                let listener = PipeListener::bind(&pipe).unwrap();
                ready.send(()).unwrap();
                ServerBuilder {
                    commands: fake.clone(),
                    display: fake.clone(),
                    settings: fake.clone(),
                    update: fake.clone(),
                    desktop: fake,
                }
                .serve(listener, std::future::pending())
                .await
                .unwrap();
            });
        });
        listening.recv_timeout(Duration::from_secs(10)).unwrap();
        let icons = Arc::new(Mutex::new(Vec::new()));
        let setup = Arc::new(Mutex::new(FakeSetup::default()));
        let worker = Worker::spawn_with(
            name.clone(),
            WorkerOptions {
                icons: Box::new(FakeIcons(icons.clone())),
                data_root: Some(data.path().to_path_buf()),
                host: Some(HostFacts {
                    audio_devices: vec![("speakers".into(), "Test speakers".into())],
                    default_audio_device: Some("Test speakers".into()),
                    taskbar_supported: true,
                    packaged: false,
                }),
                webview: Some(setup.clone()),
                ..Default::default()
            },
        )
        .unwrap();
        Self {
            pipe: name,
            worker,
            core,
            icons,
            setup,
            data,
        }
    }

    pub fn core(&self) -> std::sync::MutexGuard<'_, Core> {
        self.core.lock().unwrap()
    }

    /// Settings as the fake core holds them.
    pub fn stored(&self) -> SettingsModel {
        settings_wire::from_wire(&self.core().settings)
    }

    /// Calls made since the last `take_log`.
    pub fn take_log(&self) -> Vec<String> {
        std::mem::take(&mut self.core().log)
    }

    pub fn send(&self, command: Command) -> Result<Reply, UiError> {
        let (sender, receiver) = mpsc::channel();
        self.worker
            .send(command, move |result| {
                let _ = sender.send(result);
            })
            .unwrap();
        receiver
            .recv_timeout(Duration::from_secs(60))
            .expect("the worker answers")
    }

    pub fn bundle(&self, command: Command) -> SettingsBundle {
        match self.send(command).unwrap() {
            Reply::SettingsUi(bundle) => *bundle,
            other => panic!("expected settings, got {other:?}"),
        }
    }

    pub fn edit(&self, key: &str, input: &str) -> SettingsBundle {
        self.bundle(Command::EditSetting {
            key: key.into(),
            input: input.into(),
        })
    }

    /// Pick the choice of `key` whose stored value is `value`.
    pub fn choose(&self, key: &str, value: serde_json::Value) -> SettingsBundle {
        let bundle = self.bundle(Command::SettingsUi);
        let index = settings_controls::PAGES
            .iter()
            .flat_map(|page| {
                settings_controls::controls(
                    &bundle.settings,
                    page,
                    &bundle.resources,
                    &bundle.context,
                )
            })
            .find(|row| row.key == key)
            .unwrap_or_else(|| panic!("no control for {key}"))
            .choices
            .iter()
            .position(|choice| choice.value == value)
            .unwrap_or_else(|| panic!("{key} does not offer {value}"));
        self.edit(key, &index.to_string())
    }
}
