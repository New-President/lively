//! One blocking command queue and one current-thread Tokio runtime. Idle means a
//! blocked receiver, with no timer, busy loop or installed-Lively discovery.
use crate::{
    UiError,
    settings_controls::{self, Context},
    settings_effects::{self, DesktopIcons, RpcEffects, WallpaperEffects},
    themes, thumbnails,
};
use lively_ipc::{self as ipc, desktop, settings};
use lively_models::{AppThemeBackground, SettingsModel, WallpaperType};
use std::{
    path::{Path, PathBuf},
    sync::{Mutex, mpsc},
    time::Duration,
};
#[path = "settings_wire.rs"]
pub mod settings_wire;

/// A core that does not answer must not hang the window.
const TIMEOUT: Duration = Duration::from_secs(8);
/// Starting wallpapers waits on their windows (`WallpaperWaitTime` each), and
/// giving up half way through a restart would leave displays empty.
const LONG_TIMEOUT: Duration = Duration::from_secs(180);
/// A download and a silent setup, which can take a while on a slow line.
const INSTALL_TIMEOUT: Duration = Duration::from_secs(900);

pub enum Command {
    #[doc(hidden)]
    ShutdownWorker,
    #[doc(hidden)]
    CreationFinished,
    Settings,
    /// Settings, language, page context and background.
    SettingsUi,
    EditSetting {
        key: String,
        input: String,
    },
    MoveWallpaperDir {
        chosen: PathBuf,
    },
    AddTheme {
        picture: PathBuf,
    },
    DeleteTheme,
    /// The restart button after a visualiser device change.
    RestartMusicWallpapers,
    /// The restart button after a web player setting change (`CefDiskCache` / `WebDebugPort`, UI-47).
    RestartWebWallpapers,
    ShowDebugger,
    ExportLogs {
        destination: PathBuf,
    },
    AddUrl {
        address: String,
    },
    Library {
        root: String,
    },
    Thumbnails(Vec<(String, String)>),
    Animation {
        id: String,
        path: String,
    },
    CloseAll,
    /// The running programs of the application picker.
    RunningApps,
    /// One program chosen with the file dialog.
    AppFromPath(PathBuf),
    MusicRules,
    AddMusicRule(PathBuf),
    RemoveMusicRule {
        index: usize,
        name: String,
    },
    SaveSettings(Box<SettingsModel>),
    Displays,
    /// The wallpapers the core is running.
    Running,
    /// Size of one item's folder, for the details page.
    FolderSize {
        folder: String,
    },
    SetWallpaper {
        wallpaper: String,
        display: String,
    },
    Property {
        wallpaper: String,
        display: String,
        message: serde_json::Value,
    },
    OpenProperties {
        wallpaper: String,
        library_root: String,
        selected: ipc::display::ScreenData,
        arrangement: lively_models::WallpaperArrangement,
    },
    ChangeProperties {
        wallpaper: String,
        display: String,
        name: String,
        value: serde_json::Value,
    },
    ResetProperties,
    /// Delete one file of a folder control, selected or not.
    DeletePropertyFile {
        name: String,
        file: String,
    },
    ImportPropertyFiles {
        name: String,
        sources: Vec<PathBuf>,
    },
    Edit {
        wallpaper: String,
    },
    Create {
        path: String,
        category: i32,
        /// Command line of a program wallpaper.
        arguments: String,
    },
    ImportPackage {
        path: String,
        library_root: String,
    },
    Close {
        wallpaper: String,
    },
    Delete {
        wallpaper: String,
        library_root: String,
    },
    Export {
        wallpaper: String,
        destination: String,
    },
    Preview {
        wallpaper: String,
    },
    Rules,
    SaveRules(settings::AppRulesSettings),
    UpdateStatus,
    CheckUpdate,
    StartUpdate,
    SwitchReleaseChannel {
        beta: bool,
        cancelled: tokio::sync::oneshot::Receiver<()>,
    },
    /// Install the WebView2 runtime from its bar (UI-12); the reply says whether it worked.
    InstallWebView2,
    /// Start the window again with these arguments.
    RestartUi {
        arguments: String,
    },
    Screensaver {
        start: bool,
    },
    /// Show, change or read again the screensaver tab of the control panel.
    ScreensaverTab(Box<crate::screensaver::Request>),
}

impl Command {
    fn timeout(&self) -> Duration {
        match self {
            Self::EditSetting { .. }
            | Self::MoveWallpaperDir { .. }
            | Self::RestartMusicWallpapers
            | Self::RestartWebWallpapers
            | Self::SetWallpaper { .. }
            | Self::Create { .. }
            | Self::AddUrl { .. } => LONG_TIMEOUT,
            Self::InstallWebView2 | Self::SwitchReleaseChannel { .. } => INSTALL_TIMEOUT,
            _ => TIMEOUT,
        }
    }
}

#[derive(Debug)]
pub struct SettingsBundle {
    pub settings: Box<SettingsModel>,
    pub resources: crate::Resources,
    pub context: Context,
    pub background: Option<thumbnails::Thumbnail>,
    pub warning: Option<String>,
}

#[derive(Debug)]
pub enum Reply {
    Done,
    SettingsUi(Box<SettingsBundle>),
    Library {
        entries: Vec<crate::LibraryEntry>,
        warnings: Vec<String>,
    },
    Settings(Box<SettingsModel>),
    Displays(ipc::display::GetScreensResponse),
    Created(crate::LibraryEntry),
    Edited(crate::LibraryEntry),
    Running(Vec<desktop::GetWallpapersResponse>),
    FolderSize {
        folder: String,
        bytes: u64,
    },
    /// The user cancelled the preview of a new or edited wallpaper.
    Cancelled,
    Deleted(String),
    Customise(Box<crate::CustomiseViewModel>),
    /// The wallpaper has controls the panel cannot show (PROP-12).
    CustomiseFailed(String),
    Thumbnails {
        images: Vec<(String, thumbnails::Thumbnail)>,
        warnings: Vec<String>,
    },
    Animation {
        id: String,
        frames: Vec<thumbnails::Frame>,
    },
    Rules(settings::AppRulesSettings),
    Apps(Vec<crate::apps::App>),
    App(Box<crate::apps::App>),
    MusicRules {
        rules: crate::music_exclusion::Rules,
        restart_needed: bool,
    },
    Update(ipc::update::UpdateResponse),
    ScreensaverTab(Box<ScreensaverTab>),
    /// Whether the WebView2 runtime was installed.
    WebView2Installed(bool),
}

/// Each display with the picture it shows.
pub type DisplayPictures = Vec<(lively_models::DisplayMonitor, Option<thumbnails::Thumbnail>)>;

/// The control panel's screensaver tab, and the display map of its wallpaper tab.
#[derive(Debug)]
pub struct ScreensaverTab {
    pub tiles: DisplayPictures,
    pub wallpapers: DisplayPictures,
    pub can_remove: bool,
    /// Layout file and picture problems, for the notification.
    pub warnings: Vec<String>,
}

/// Facts about this PC that only Windows knows.
#[derive(Debug, Clone, Default)]
pub struct HostFacts {
    pub audio_devices: Vec<(String, String)>,
    pub default_audio_device: Option<String>,
    pub taskbar_supported: bool,
    pub packaged: bool,
}

/// Everything the worker takes from the machine, so that tests can replace it.
pub struct WorkerOptions {
    pub icons: Box<dyn DesktopIcons>,
    /// Lively's data folder (themes, logs, cache). `None`: `LIVELY_DATA_DIR`,
    /// else the current user's profile.
    pub data_root: Option<PathBuf>,
    /// `None`: ask Windows.
    pub host: Option<HostFacts>,
    /// What installing the WebView2 runtime does to the PC (UI-12). `None`: the real download
    /// and setup.
    pub webview: Option<std::sync::Arc<Mutex<dyn crate::webview::Steps + Send>>>,
    /// Read the library and its first pictures as soon as the settings name its folder: the
    /// window is still being made then, and asks for both next.
    pub read_ahead: bool,
}

impl Default for WorkerOptions {
    fn default() -> Self {
        Self {
            icons: Box::new(settings_effects::WindowsDesktopIcons),
            data_root: None,
            host: None,
            webview: None,
            read_ahead: false,
        }
    }
}

type Callback = Box<dyn FnOnce(Result<Reply, UiError>) + Send>;

#[derive(Default)]
struct PropertyCapture(Option<serde_json::Value>);
impl crate::CoreConnection for PropertyCapture {
    fn settings(&mut self) -> Result<SettingsModel, UiError> {
        Err(UiError("Property-only connection".into()))
    }
    fn save_settings(&mut self, _: &SettingsModel) -> Result<(), UiError> {
        Err(UiError("Property-only connection".into()))
    }
    fn property(&mut self, _: &str, _: &str, message: serde_json::Value) -> Result<(), UiError> {
        self.0 = Some(message);
        Ok(())
    }
}

pub struct Worker {
    sender: Option<mpsc::Sender<(Command, Callback)>>,
    thread: Option<std::thread::JoinHandle<()>>,
}

#[derive(Clone)]
pub struct Queue(mpsc::Sender<(Command, Callback)>);
impl Queue {
    pub fn send(
        &self,
        command: Command,
        callback: impl FnOnce(Result<Reply, UiError>) + Send + 'static,
    ) -> Result<(), UiError> {
        self.0
            .send((command, Box::new(callback)))
            .map_err(|e| UiError(e.to_string()))
    }
}

impl Worker {
    /// The caller supplies the Rust core default pipe or an explicit test pipe.
    pub fn spawn(pipe: String) -> Result<Self, UiError> {
        Self::spawn_with(pipe, WorkerOptions::default())
    }

    pub fn spawn_with(pipe: String, options: WorkerOptions) -> Result<Self, UiError> {
        if !pipe.starts_with(r"\\.\pipe\") {
            return Err(UiError("Expected a full local named-pipe path".into()));
        }
        let (sender, receiver) = mpsc::channel::<(Command, Callback)>();
        let thread = std::thread::Builder::new()
            .name("lively-ui-ipc".into())
            .spawn({
                let wake = sender.clone();
                move || run(&pipe, options, receiver, wake)
            })
            .map_err(|e| UiError(e.to_string()))?;
        Ok(Self {
            sender: Some(sender),
            thread: Some(thread),
        })
    }

    pub fn queue(&self) -> Result<Queue, UiError> {
        self.sender
            .as_ref()
            .cloned()
            .map(Queue)
            .ok_or_else(|| UiError("Worker stopped".into()))
    }

    pub fn send(
        &self,
        command: Command,
        callback: impl FnOnce(Result<Reply, UiError>) + Send + 'static,
    ) -> Result<(), UiError> {
        self.queue()?.send(command, callback)
    }
}

impl Drop for Worker {
    fn drop(&mut self) {
        if let Some(sender) = self.sender.take() {
            let _ = sender.send((Command::ShutdownWorker, Box::new(|_| {})));
        }
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

fn run(
    pipe: &str,
    options: WorkerOptions,
    receiver: mpsc::Receiver<(Command, Callback)>,
    wake: mpsc::Sender<(Command, Callback)>,
) {
    let runtime = match ipc::runtime() {
        Ok(runtime) => runtime,
        Err(error) => {
            for (_, callback) in receiver {
                callback(Err(UiError(error.to_string())));
            }
            return;
        }
    };
    let mut creation: Option<CreationOperation> = None;
    let mut pending: std::collections::VecDeque<(Command, Callback)> = Default::default();
    let mut session = Session::new(options);
    let mut cache = thumbnails::ThumbnailCache::default();
    let mut ahead = Ahead::default();
    let mut read_ahead = session.options.read_ahead;
    loop {
        let next = match receiver.try_recv() {
            Err(mpsc::TryRecvError::Empty) if ahead.step(&session, &mut cache) => continue,
            Err(mpsc::TryRecvError::Empty) => receiver.recv().ok(),
            next => next.ok(),
        };
        let Some((command, callback)) = next else {
            break;
        };
        if matches!(command, Command::CreationFinished) {
            drop(creation.take());
            if let Some((command, callback)) = pending.pop_front() {
                creation = Some(start_creation(
                    pipe.to_owned(),
                    session.options.data_root.clone(),
                    command,
                    callback,
                    wake.clone(),
                ));
            }
            continue;
        }
        if matches!(
            command,
            Command::Create { .. } | Command::AddUrl { .. } | Command::Edit { .. }
        ) {
            if creation.is_some() {
                if pending.len() < 128 {
                    pending.push_back((command, callback));
                } else {
                    callback(Err(UiError(
                        "Too many pending wallpaper imports (maximum 128)".into(),
                    )));
                }
            } else {
                creation = Some(start_creation(
                    pipe.to_owned(),
                    session.options.data_root.clone(),
                    command,
                    callback,
                    wake.clone(),
                ));
            }
            continue;
        }
        let result = match command {
            Command::ShutdownWorker => break,
            // File work needs no core and must not count against its timeout.
            Command::ImportPackage { path, library_root } => session
                .paths()
                .map_err(|status| UiError(status_text(&status)))
                .and_then(|paths| {
                    crate::imports::import_package(
                        Path::new(&path),
                        Path::new(&library_root),
                        &paths,
                        &session.culture(),
                    )
                })
                .map(Reply::Created),
            Command::ScreensaverTab(request) => session
                .paths()
                .map_err(|status| UiError(status_text(&status)))
                .and_then(|paths| crate::screensaver::apply(&paths, &request))
                .map(|view| Reply::ScreensaverTab(Box::new(screensaver_tab(&mut cache, view)))),
            Command::Thumbnails(paths) => Ok(load_thumbnails(&mut cache, paths)),
            Command::Library { ref root } if ahead.has(root, &session.culture()) => {
                Ok(ahead.library())
            }
            Command::Animation { id, path } => thumbnails::animation(Path::new(&path))
                .map(|frames| Reply::Animation { id, frames }),
            Command::RunningApps => crate::apps::running().map(Reply::Apps),
            Command::AppFromPath(path) => {
                crate::apps::from_path(&path).map(|app| Reply::App(Box::new(app)))
            }
            Command::FolderSize { folder } => Ok(Reply::FolderSize {
                bytes: crate::library::folder_size(Path::new(&folder)),
                folder,
            }),
            command @ (Command::MusicRules
            | Command::AddMusicRule(_)
            | Command::RemoveMusicRule { .. }) => session.music_rules(command),
            command => {
                let limit = command.timeout();
                runtime.block_on(async {
                    let channel = ipc::connect(pipe, Duration::from_secs(3))
                        .await
                        .map_err(|e| UiError(e.to_string()))?;
                    let call = session.handle(Clients::new(channel), command);
                    match tokio::time::timeout(limit, call).await {
                        Ok(result) => result.map_err(|status| UiError(status_text(&status))),
                        Err(_) => Err(UiError(
                            "Core request timed out; the action may have completed. \
                             Refresh before retrying."
                                .into(),
                        )),
                    }
                })
            }
        };
        if read_ahead && let Ok(Reply::SettingsUi(bundle)) = &result {
            read_ahead = false;
            ahead.folder = crate::library::root(&bundle.settings);
        }
        callback(result);
    }
}

/// The library and its first pictures, read before the window asks for them. Every command goes
/// first: one step is one folder scan or one picture.
#[derive(Default)]
struct Ahead {
    /// Still to be read.
    folder: Option<String>,
    read: Option<AheadLibrary>,
    /// Still to be decoded into the cache, the last one first.
    pictures: Vec<String>,
}

struct AheadLibrary {
    folder: String,
    culture: String,
    at: std::time::Instant,
    entries: Vec<crate::LibraryEntry>,
    warnings: Vec<String>,
}

impl Ahead {
    /// More than the first page of a usual window.
    const PICTURES: usize = 24;
    /// Older than this, the folder is read again.
    const FRESH: Duration = Duration::from_secs(2);

    /// Do one step. False: nothing is left to do.
    fn step(&mut self, session: &Session, cache: &mut thumbnails::ThumbnailCache) -> bool {
        if let Some(folder) = self.folder.take() {
            let culture = session.culture();
            // The window asks again after a failure and shows it.
            if let Ok((entries, warnings)) = session.library(&folder) {
                let order = crate::LibraryViewModel {
                    entries,
                    ..Default::default()
                };
                self.pictures = order
                    .filtered()
                    .into_iter()
                    .filter_map(|entry| entry.thumbnail.clone())
                    .take(Self::PICTURES)
                    .collect();
                self.pictures.reverse();
                self.read = Some(AheadLibrary {
                    folder,
                    culture,
                    at: std::time::Instant::now(),
                    entries: order.entries,
                    warnings,
                });
            }
            return true;
        }
        match self.pictures.pop() {
            Some(picture) => {
                let _ = cache.load(Path::new(&picture));
                true
            }
            None => false,
        }
    }

    fn has(&mut self, folder: &str, culture: &str) -> bool {
        // Any request for the library settles the matter.
        self.folder = None;
        self.read = self.read.take().filter(|read| {
            read.folder == folder && read.culture == culture && read.at.elapsed() < Self::FRESH
        });
        self.read.is_some()
    }

    fn library(&mut self) -> Reply {
        let (entries, warnings) = self
            .read
            .take()
            .map(|read| (read.entries, read.warnings))
            .unwrap_or_default();
        Reply::Library { entries, warnings }
    }
}

/// Independent RPC lifetime: ordinary queue commands remain responsive while
/// the user chooses metadata. Dropping the worker cancels the pending RPC and
/// joins its thread, so the core sees caller disappearance and cleans up.
struct CreationOperation {
    cancel: Option<tokio::sync::oneshot::Sender<()>>,
    thread: Option<std::thread::JoinHandle<()>>,
}
impl Drop for CreationOperation {
    fn drop(&mut self) {
        if let Some(cancel) = self.cancel.take() {
            let _ = cancel.send(());
        }
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}
fn start_creation(
    pipe: String,
    data_root: Option<PathBuf>,
    command: Command,
    callback: Callback,
    wake: mpsc::Sender<(Command, Callback)>,
) -> CreationOperation {
    let (cancel, cancelled) = tokio::sync::oneshot::channel();
    let thread = std::thread::spawn(move || {
        let result = match ipc::runtime() {
            Ok(runtime) => runtime.block_on(async {
                let call = async {
                    let channel = ipc::connect(&pipe, Duration::from_secs(3)).await.map_err(|e| UiError(e.to_string()))?;
                    let mut clients = Clients::new(channel);
                    let paths = crate::profile_paths(data_root.as_deref());
                    let result = match command {
                        Command::Create { path, category, arguments } => {
                            create_wallpaper(&mut clients, paths, path, category, arguments).await
                        }
                        Command::Edit { wallpaper } => {
                            edit_wallpaper(&mut clients, paths, wallpaper).await
                        }
                        Command::AddUrl { address } => {
                            // This operation only uses settings RPCs and the
                            // profile's folders; it starts no machine service.
                            let mut session = Session::new(WorkerOptions::default());
                            session.options.data_root = data_root;
                            session.add_url(&mut clients, &address).await
                        }
                        _ => unreachable!("creation command checked before dispatch"),
                    };
                    result.map_err(|status| UiError(status_text(&status)))
                };
                tokio::select! {
                    _ = cancelled => Err(UiError("Wallpaper preview cancelled because the UI closed".into())),
                    result = tokio::time::timeout(Duration::from_secs(900), call) => result.unwrap_or_else(|_| Err(UiError("Wallpaper preview timed out; refresh the library before retrying".into()))),
                }
            }),
            Err(error) => Err(UiError(error.to_string())),
        };
        callback(result);
        let _ = wake.send((Command::CreationFinished, Box::new(|_| {})));
    });
    CreationOperation {
        cancel: Some(cancel),
        thread: Some(thread),
    }
}

fn status_text(status: &tonic::Status) -> String {
    if status.message().is_empty() {
        status.code().to_string()
    } else {
        status.message().into()
    }
}

fn load_thumbnails(cache: &mut thumbnails::ThumbnailCache, paths: Vec<(String, String)>) -> Reply {
    let mut images = Vec::new();
    let mut warnings = Vec::new();
    for (id, path) in paths {
        match cache.load(Path::new(&path)) {
            Ok(thumbnail) => images.push((id, thumbnail)),
            Err(error) => warnings.push(format!("{path}: {}", error.0)),
        }
    }
    Reply::Thumbnails { images, warnings }
}

fn screensaver_tab(
    cache: &mut thumbnails::ThumbnailCache,
    view: crate::screensaver::View,
) -> ScreensaverTab {
    let mut warnings: Vec<String> = view.warning.into_iter().collect();
    let mut pictures = |tiles: Vec<crate::screensaver::Tile>| -> DisplayPictures {
        tiles
            .into_iter()
            .map(|tile| {
                let picture = tile
                    .picture
                    .and_then(|path| match cache.load(Path::new(&path)) {
                        Ok(picture) => Some(picture),
                        Err(error) => {
                            let warning = format!("{path}: {}", error.0);
                            // Both maps can show the same wallpaper.
                            if !warnings.contains(&warning) {
                                warnings.push(warning);
                            }
                            None
                        }
                    });
                (tile.display, picture)
            })
            .collect()
    };
    let tiles = pictures(view.tiles);
    let wallpapers = pictures(view.wallpapers);
    ScreensaverTab {
        tiles,
        wallpapers,
        can_remove: view.can_remove,
        warnings,
    }
}

struct Clients {
    channel: tonic::transport::Channel,
    settings: ipc::UserSettingsClient<tonic::transport::Channel>,
    desktop: ipc::WinDesktopCoreClient<tonic::transport::Channel>,
}
impl Clients {
    fn new(channel: tonic::transport::Channel) -> Self {
        Self {
            settings: ipc::UserSettingsClient::new(channel.clone()),
            desktop: ipc::WinDesktopCoreClient::new(channel.clone()),
            channel,
        }
    }
    async fn screens(&self) -> Result<Vec<ipc::display::ScreenData>, tonic::Status> {
        Ok(ipc::DisplayManagerClient::new(self.channel.clone())
            .get_screens(())
            .await?
            .into_inner()
            .screens)
    }
    async fn running(&mut self) -> Result<Vec<desktop::GetWallpapersResponse>, tonic::Status> {
        RpcEffects(&mut self.desktop).running().await.map_err(ui)
    }
}

fn internal(error: impl std::fmt::Display) -> tonic::Status {
    tonic::Status::internal(error.to_string())
}
fn ui_status(status: tonic::Status) -> UiError {
    UiError(status_text(&status))
}
fn ui(error: UiError) -> tonic::Status {
    tonic::Status::internal(error.0)
}
fn invalid(error: impl std::fmt::Display) -> tonic::Status {
    tonic::Status::invalid_argument(error.to_string())
}

struct Session {
    backdrop: thumbnails::BackdropCache,
    options: WorkerOptions,
    /// The last wire settings read, so fields unknown to the model survive.
    previous: settings::SettingsDataModel,
    host: Option<HostFacts>,
    /// The core's folder, once the core has told it.
    application: PathBuf,
    customisation: Option<crate::CustomiseViewModel>,
    music_restart_needed: bool,
    web_restart_needed: bool,
    /// The texts in use. A language the setter ignores leaves them as they are (`L10N-06`).
    resources: Option<crate::Resources>,
}

impl Session {
    fn new(mut options: WorkerOptions) -> Self {
        Self {
            backdrop: Default::default(),
            host: options.host.take(),
            options,
            previous: Default::default(),
            application: PathBuf::new(),
            customisation: None,
            music_restart_needed: false,
            web_restart_needed: false,
            resources: None,
        }
    }

    /// Apply the saved language like upstream's `ResourceService.SetCulture`: a malformed code
    /// keeps the texts in use (the system's language before any was set), an unsupported one
    /// falls back to English.
    fn localize(&mut self, language: &str) -> Result<crate::Resources, UiError> {
        let preferred = crate::localization::preferred_ui_languages()?;
        let mut resources = match &self.resources {
            Some(resources) => resources.clone(),
            None => crate::Resources::load(&crate::localization::resolve_culture("", &preferred))?,
        };
        crate::localization::set_culture_with_preferred(&mut resources, language, &preferred)?;
        self.resources = Some(resources.clone());
        Ok(resources)
    }

    fn paths(&self) -> Result<lively_common::CommonPaths, tonic::Status> {
        // An injected folder, else `LIVELY_DATA_DIR`, else the identity's own
        // profile. The first two keep their cache inside themselves, so a test
        // never writes to the temp folder of an installed Lively.
        crate::profile_paths(self.options.data_root.as_deref()).map_err(|e| internal(e.0))
    }

    /// The exclusion list is a file of the UI itself; the core only reads it.
    fn music_rules(&mut self, command: Command) -> Result<Reply, UiError> {
        let file = self
            .paths()
            .map_err(|status| UiError(status_text(&status)))?
            .music_app_exclusion_rules_path;
        let (rules, changed) = match command {
            Command::AddMusicRule(executable) => crate::music_exclusion::add(&file, &executable)?,
            Command::RemoveMusicRule { index, name } => {
                (crate::music_exclusion::remove(&file, index, &name)?, true)
            }
            _ => (crate::music_exclusion::load(&file)?, false),
        };
        // Music wallpapers read the list when they start.
        self.music_restart_needed |= changed;
        Ok(Reply::MusicRules {
            rules,
            restart_needed: self.music_restart_needed,
        })
    }

    /// The language of wallpaper texts, from the last settings read.
    fn culture(&self) -> String {
        crate::localization::metadata_culture(&self.previous.language)
    }

    /// What is in the library folder, and what can still be downloaded.
    fn library(&self, root: &str) -> Result<(Vec<crate::LibraryEntry>, Vec<String>), UiError> {
        let paths = self.paths().map_err(ui_status)?;
        let root = Path::new(root);
        let (mut entries, mut warnings) = crate::library::scan(root, &paths, &self.culture())?;
        let had = self.previous.wallpaper_bundle_version;
        match crate::offers::list(&self.application, root, &paths, had) {
            Ok(offers) => entries.extend(offers),
            Err(error) => warnings.push(error.0),
        }
        Ok((entries, warnings))
    }

    async fn read_settings(
        &mut self,
        clients: &mut Clients,
    ) -> Result<SettingsModel, tonic::Status> {
        self.previous = clients.settings.get_settings(()).await?.into_inner();
        Ok(settings_wire::from_wire(&self.previous))
    }

    /// Store `value` and return what the core now holds.
    async fn write_settings(
        &mut self,
        clients: &mut Clients,
        value: &SettingsModel,
    ) -> Result<SettingsModel, tonic::Status> {
        let wire = settings_wire::to_wire(value, &self.previous);
        clients.settings.set_settings(wire).await?;
        self.read_settings(clients).await
    }

    async fn context(&mut self, clients: &mut Clients) -> Result<Context, tonic::Status> {
        if self.host.is_none() {
            let (audio_devices, default_audio_device) =
                crate::settings_environment::audio_devices().map_err(ui)?;
            self.host = Some(HostFacts {
                audio_devices,
                default_audio_device,
                taskbar_supported: crate::settings_environment::taskbar_supported(),
                packaged: crate::webview::is_packaged(),
            });
        }
        let host = self.host.clone().unwrap_or_default();
        let (core_initialized, (missing_video_players, missing_web_browsers)) =
            match clients.desktop.get_core_stats(()).await {
                Ok(stats) => {
                    let stats = stats.into_inner();
                    self.application = stats.base_directory.into();
                    (
                        Some(stats.is_core_initialized),
                        missing_players(&self.application),
                    )
                }
                // Without the core's folder nothing can be reported as missing.
                Err(status) if status.code() == tonic::Code::Unimplemented => Default::default(),
                Err(status) => return Err(status),
            };
        Ok(Context {
            core_initialized,
            packaged: host.packaged,
            beta_build: cfg!(feature = "beta"),
            displays: clients.screens().await?,
            audio_devices: host.audio_devices,
            default_audio_device: host.default_audio_device,
            taskbar_supported: host.taskbar_supported,
            missing_video_players,
            missing_web_browsers,
            plugin_missing: None,
            themes: themes::list(&self.paths()?.theme_dir),
            music_restart_needed: self.music_restart_needed,
            web_restart_needed: self.web_restart_needed,
        })
    }

    /// The window background picture for the current theme setting.
    async fn background(
        &mut self,
        clients: &mut Clients,
        value: &SettingsModel,
        context: &Context,
    ) -> Result<Option<thumbnails::Thumbnail>, tonic::Status> {
        let picture = match value.application_theme_background {
            AppThemeBackground::custom => value
                .application_theme_background_path
                .as_deref()
                .and_then(|path| themes::load(Path::new(path)).ok())
                .and_then(|theme| theme.picture),
            AppThemeBackground::dynamic => {
                let primary = context.displays.iter().find(|d| d.is_primary);
                let running = clients.running().await?;
                let wallpaper = running.iter().find(|w| {
                    w.screen.as_ref().map(|s| &s.device_id) == primary.map(|d| &d.device_id)
                });
                match (wallpaper, primary) {
                    (Some(wallpaper), Some(primary)) => {
                        let cache = self.paths()?.theme_cache_dir;
                        match themes::dynamic(Path::new(&wallpaper.lively_info_path), &cache) {
                            themes::Dynamic::Picture(picture) => picture,
                            themes::Dynamic::Screenshot(file) => {
                                std::fs::create_dir_all(&cache).map_err(internal)?;
                                clients
                                    .desktop
                                    .take_screenshot(desktop::WallpaperScreenshotRequest {
                                        monitor_id: primary.device_id.clone(),
                                        save_path: file.to_string_lossy().into_owned(),
                                    })
                                    .await?;
                                Some(file)
                            }
                        }
                    }
                    _ => None,
                }
            }
            _ => None,
        };
        self.backdrop.load(picture).map_err(ui)
    }

    async fn bundle(
        &mut self,
        clients: &mut Clients,
        context: Context,
        mut warnings: Vec<String>,
    ) -> Result<Reply, tonic::Status> {
        let value = settings_wire::from_wire(&self.previous);
        let resources = self
            .localize(value.language.as_deref().unwrap_or_default())
            .map_err(ui)?;
        let background = match self.background(clients, &value, &context).await {
            Ok(background) => background,
            Err(status) => {
                warnings.push(status_text(&status));
                None
            }
        };
        Ok(Reply::SettingsUi(Box::new(SettingsBundle {
            settings: Box::new(value),
            resources,
            context,
            background,
            warning: (!warnings.is_empty()).then(|| warnings.join("\n")),
        })))
    }

    /// Change one setting, wait for the core to store it, then apply the
    /// effects that upstream leaves to the UI.
    async fn edit(
        &mut self,
        clients: &mut Clients,
        key: &str,
        input: &str,
    ) -> Result<Reply, tonic::Status> {
        let before = self.read_settings(clients).await?;
        let mut context = self.context(clients).await?;
        let resources = self
            .localize(before.language.as_deref().unwrap_or_default())
            .map_err(ui)?;
        let candidate = settings_controls::edit(&before, key, input, &resources, &context)
            .map_err(|e| invalid(e.0))?;
        context.plugin_missing = settings_controls::missing_plugin(&before, &candidate, &context);
        if candidate == before || context.plugin_missing.is_some() {
            return self.bundle(clients, context, Vec::new()).await;
        }
        // Load the prospective catalogue before accepting a language change.
        crate::localization::load(candidate.language.as_deref().unwrap_or_default()).map_err(ui)?;
        let running = if key == "WallpaperArrangement" {
            clients.running().await?
        } else {
            Vec::new()
        };
        let after = self.write_settings(clients, &candidate).await?;
        let field = |model: &SettingsModel| {
            serde_json::to_value(model)
                .ok()
                .and_then(|value| value.get(key).cloned())
                .unwrap_or_default()
        };
        // The core fills a display's rectangles in; its identity is the value.
        let same = |a: &SettingsModel, b: &SettingsModel| {
            let (a, b) = (field(a), field(b));
            if a.get("DeviceId").is_some() {
                a["DeviceId"] == b["DeviceId"]
            } else {
                a == b
            }
        };
        let mut warnings = Vec::new();
        if !same(&candidate, &after) {
            warnings.push(format!("The core did not keep the new value of {key}"));
        }
        if !same(&before, &after) {
            let arrangement = after.wallpaper_arrangement.0;
            let effect = if key == "WallpaperArrangement" {
                let screens = &context.displays;
                let primary = screens
                    .iter()
                    .find(|d| d.is_primary)
                    .or_else(|| screens.first())
                    .map(|d| d.device_id.clone())
                    .unwrap_or_default();
                let selected = after
                    .selected_display
                    .as_ref()
                    .and_then(|d| d.device_id.clone())
                    .unwrap_or_else(|| primary.clone());
                settings_effects::rearrange(
                    &mut RpcEffects(&mut clients.desktop),
                    &running,
                    before.wallpaper_arrangement.0,
                    arrangement,
                    &selected,
                    &primary,
                )
                .await
            } else {
                settings_effects::restart(&mut RpcEffects(&mut clients.desktop), key, arrangement)
                    .await
            };
            if let Err(error) = effect {
                warnings.push(format!("Saved, but wallpapers: {}", error.0));
            }
            if let Err(error) =
                settings_effects::apply_input(&before, &after, self.options.icons.as_mut())
            {
                warnings.push(format!("Saved, but desktop icons: {}", error.0));
            }
            if key == "VisualizerAudioDeviceId" {
                self.music_restart_needed = true;
                context.music_restart_needed = true;
            }
            if matches!(key, "CefDiskCache" | "WebDebugPort") {
                self.web_restart_needed = true;
                context.web_restart_needed = true;
            }
        }
        self.bundle(clients, context, warnings).await
    }

    async fn move_wallpaper_dir(
        &mut self,
        clients: &mut Clients,
        chosen: &Path,
    ) -> Result<Reply, tonic::Status> {
        let before = self.read_settings(clients).await?;
        let current = PathBuf::from(
            before
                .wallpaper_dir
                .clone()
                .filter(|dir| !dir.is_empty())
                .ok_or_else(|| tonic::Status::failed_precondition("No wallpaper folder is set"))?,
        );
        let Some(destination) =
            crate::wallpaper_dir::destination(&current, chosen).map_err(|e| invalid(e.0))?
        else {
            let context = self.context(clients).await?;
            return self.bundle(clients, context, Vec::new()).await;
        };
        let prepared = crate::wallpaper_dir::prepare(
            &current,
            &destination,
            before.wallpaper_dir_move_existing_wallpaper_new_dir,
        )
        .map_err(ui)?;
        let mut next = before.clone();
        next.wallpaper_dir = Some(destination.to_string_lossy().into_owned());
        let stored = async {
            clients
                .desktop
                .close_all_wallpapers(desktop::CloseAllWallpapersRequest::default())
                .await?;
            let after = self.write_settings(clients, &next).await?;
            if after.wallpaper_dir != next.wallpaper_dir {
                return Err(tonic::Status::failed_precondition(
                    "The core did not keep the new wallpaper folder",
                ));
            }
            Ok(())
        }
        .await;
        if let Err(status) = stored {
            prepared.undo();
            return Err(status);
        }
        let warnings = if prepared.moved {
            crate::wallpaper_dir::remove_old(&current)
        } else {
            Vec::new()
        };
        let context = self.context(clients).await?;
        self.bundle(clients, context, warnings).await
    }

    async fn handle(
        &mut self,
        mut clients: Clients,
        command: Command,
    ) -> Result<Reply, tonic::Status> {
        let clients = &mut clients;
        Ok(match command {
            Command::ShutdownWorker
            | Command::CreationFinished
            | Command::Thumbnails(_)
            | Command::Animation { .. }
            | Command::ImportPackage { .. }
            | Command::ScreensaverTab(_)
            | Command::RunningApps
            | Command::AppFromPath(_)
            | Command::MusicRules
            | Command::AddMusicRule(_)
            | Command::RemoveMusicRule { .. }
            | Command::FolderSize { .. } => Reply::Done,
            Command::Running => Reply::Running(clients.running().await?),
            Command::Settings => Reply::Settings(Box::new(self.read_settings(clients).await?)),
            Command::SaveSettings(value) => {
                Reply::Settings(Box::new(self.write_settings(clients, &value).await?))
            }
            Command::SettingsUi => {
                self.read_settings(clients).await?;
                let context = self.context(clients).await?;
                self.bundle(clients, context, Vec::new()).await?
            }
            Command::EditSetting { key, input } => self.edit(clients, &key, &input).await?,
            Command::MoveWallpaperDir { chosen } => {
                self.move_wallpaper_dir(clients, &chosen).await?
            }
            Command::AddTheme { picture } => {
                let theme = themes::create(&self.paths()?.theme_dir, &picture).map_err(ui)?;
                let mut value = self.read_settings(clients).await?;
                themes::select(&mut value, 2, std::slice::from_ref(&theme));
                self.write_settings(clients, &value).await?;
                let context = self.context(clients).await?;
                self.bundle(clients, context, Vec::new()).await?
            }
            Command::DeleteTheme => {
                let mut value = self.read_settings(clients).await?;
                if value.application_theme_background != AppThemeBackground::custom {
                    return Err(tonic::Status::failed_precondition("Select a user theme"));
                }
                let directory = PathBuf::from(
                    value
                        .application_theme_background_path
                        .clone()
                        .unwrap_or_default(),
                );
                // As upstream: select "Default" first, then remove the folder.
                themes::select(&mut value, 0, &[]);
                self.write_settings(clients, &value).await?;
                themes::delete(&self.paths()?.theme_dir, &directory).map_err(ui)?;
                let context = self.context(clients).await?;
                self.bundle(clients, context, Vec::new()).await?
            }
            Command::RestartMusicWallpapers => {
                let value = self.read_settings(clients).await?;
                settings_effects::restart(
                    &mut RpcEffects(&mut clients.desktop),
                    "MusicWallpapers",
                    value.wallpaper_arrangement.0,
                )
                .await
                .map_err(ui)?;
                self.music_restart_needed = false;
                let context = self.context(clients).await?;
                self.bundle(clients, context, Vec::new()).await?
            }
            Command::RestartWebWallpapers => {
                let value = self.read_settings(clients).await?;
                settings_effects::restart(
                    &mut RpcEffects(&mut clients.desktop),
                    "WebBrowser",
                    value.wallpaper_arrangement.0,
                )
                .await
                .map_err(ui)?;
                self.web_restart_needed = false;
                let context = self.context(clients).await?;
                self.bundle(clients, context, Vec::new()).await?
            }
            Command::ShowDebugger => {
                ipc::CommandsClient::new(clients.channel.clone())
                    .show_debugger(())
                    .await?;
                Reply::Done
            }
            Command::ExportLogs { destination } => {
                lively_common::logging::extract_log_files(&self.paths()?, &destination)
                    .map_err(internal)?;
                Reply::Done
            }
            Command::AddUrl { address } => self.add_url(clients, &address).await?,
            Command::Library { root } => {
                let (entries, warnings) = self.library(&root).map_err(ui)?;
                Reply::Library { entries, warnings }
            }
            Command::CloseAll => {
                clients
                    .desktop
                    .close_all_wallpapers(desktop::CloseAllWallpapersRequest::default())
                    .await?;
                Reply::Done
            }
            Command::Displays => Reply::Displays(ipc::display::GetScreensResponse {
                screens: clients.screens().await?,
            }),
            Command::SetWallpaper { wallpaper, display } => {
                clients
                    .desktop
                    .set_wallpaper(desktop::SetWallpaperRequest {
                        lively_info_path: wallpaper,
                        monitor_id: display,
                        ..Default::default()
                    })
                    .await?;
                Reply::Done
            }
            Command::Property {
                wallpaper,
                display,
                message,
            } => {
                send_property(clients, wallpaper, display, &message).await?;
                Reply::Done
            }
            Command::OpenProperties {
                wallpaper,
                library_root,
                selected,
                arrangement,
            } => {
                let running = clients.running().await?;
                let root = Path::new(&library_root);
                let folder = Path::new(&wallpaper);
                let target = crate::property_target::select_property_target(
                    folder,
                    root,
                    &selected,
                    arrangement,
                    &running,
                )
                .map_err(|e| invalid(e.0))?;
                // WallpaperDir may have moved independently from the profile that
                // holds the default-media controls.
                let factory = lively_common::factories::WallpaperLibraryFactory {
                    paths: self.paths()?,
                };
                let model = factory.create_from_directory(folder).map_err(invalid)?;
                // A media wallpaper without translations of its own uses the
                // default controls' ones.
                let localization = model
                    .lively_property_localization_path
                    .as_deref()
                    .map_or_else(|| folder.join("LivelyProperties.loc.json"), PathBuf::from);
                let source = model.lively_property_path.ok_or_else(|| {
                    tonic::Status::failed_precondition(
                        "Customization is not supported by this wallpaper",
                    )
                })?;
                let loaded = crate::CustomiseViewModel::load_at(
                    wallpaper,
                    target.message_display,
                    Path::new(&source),
                    &target.copy_path,
                )
                .and_then(|mut vm| vm.refresh_folder_items().map(|()| vm));
                let mut vm = match loaded {
                    Ok(vm) => vm,
                    Err(error) => {
                        self.customisation = None;
                        return Ok(Reply::CustomiseFailed(error.0));
                    }
                };
                for (name, file) in vm.missing_selections() {
                    // The player may not be running; the copy is saved anyway.
                    let _ = select_file(clients, &mut vm, &name, &file).await;
                }
                // The language may have changed since the last read.
                self.read_settings(clients).await?;
                vm.localize(&localization, &self.culture());
                vm.refresh_previews_in(self.paths().ok().as_ref().map(|p| p.temp_dir.as_path()));
                self.customisation = Some(vm.clone());
                Reply::Customise(Box::new(vm))
            }
            Command::DeletePropertyFile { name, file } => {
                let mut vm = self.customising()?;
                let (path, after) = vm.deletion(&name, &file).map_err(ui)?;
                match after {
                    // Away from the file first, so that the player releases it.
                    crate::FileDeletion::Select(file) => {
                        select_file(clients, &mut vm, &name, &file).await?
                    }
                    crate::FileDeletion::Clear => vm.clear_selection(&name).map_err(ui)?,
                    // Another file: the selection and the player stay as they are.
                    crate::FileDeletion::Keep => {}
                }
                std::fs::remove_file(&path).map_err(internal)?;
                let temp_dir = self.paths().ok();
                crate::invalidate_folder_dropdown_cache(
                    temp_dir.as_ref().map(|p| p.temp_dir.as_path()),
                    &vm.wallpaper,
                    &path,
                );
                vm.refresh_folder_items().map_err(ui)?;
                vm.refresh_previews_in(temp_dir.as_ref().map(|p| p.temp_dir.as_path()));
                self.customisation = Some(vm.clone());
                Reply::Customise(Box::new(vm))
            }
            Command::ChangeProperties {
                wallpaper,
                display,
                name,
                value,
            } => {
                let mut vm = self.customising()?;
                if vm.wallpaper != wallpaper || vm.display != display {
                    return Err(tonic::Status::failed_precondition(
                        "Customization selection changed; try again",
                    ));
                }
                let path = vm.copy_path.take();
                let mut capture = PropertyCapture::default();
                vm.change(&mut capture, &name, value)
                    .map_err(|e| invalid(e.0))?;
                if let Some(message) = capture.0 {
                    send_property(clients, vm.wallpaper.clone(), vm.display.clone(), &message)
                        .await?;
                    if let Some(path) = &path {
                        lively_common::JsonStorage::store(path, &vm.controls).map_err(|e| {
                            internal(format!(
                                "Wallpaper updated but properties could not be saved: {e}"
                            ))
                        })?;
                    }
                }
                vm.copy_path = path;
                vm.refresh_previews_in(self.paths().ok().as_ref().map(|p| p.temp_dir.as_path()));
                self.customisation = Some(vm.clone());
                Reply::Customise(Box::new(vm))
            }
            Command::ResetProperties => {
                let mut vm = self.customising()?;
                let path = vm.copy_path.take();
                let mut capture = PropertyCapture::default();
                vm.reset(&mut capture).map_err(ui)?;
                // Persist defaults before the player reloads its property file.
                if let Some(path) = &path {
                    lively_common::JsonStorage::store(path, &vm.controls).map_err(internal)?;
                }
                let message = capture
                    .0
                    .ok_or_else(|| internal("reset produced no message"))?;
                send_property(clients, vm.wallpaper.clone(), vm.display.clone(), &message).await?;
                vm.copy_path = path;
                vm.refresh_previews_in(self.paths().ok().as_ref().map(|p| p.temp_dir.as_path()));
                self.customisation = Some(vm.clone());
                Reply::Customise(Box::new(vm))
            }
            Command::ImportPropertyFiles { name, sources } => {
                let mut vm = self.customising()?;
                if let Some(selection) = vm.import_folder_files(&name, &sources).map_err(ui)? {
                    let mut capture = PropertyCapture::default();
                    vm.change(&mut capture, &name, serde_json::json!(selection))
                        .map_err(ui)?;
                    if let Some(message) = capture.0 {
                        send_property(clients, vm.wallpaper.clone(), vm.display.clone(), &message)
                            .await?;
                    }
                }
                vm.refresh_previews_in(self.paths().ok().as_ref().map(|p| p.temp_dir.as_path()));
                self.customisation = Some(vm.clone());
                Reply::Customise(Box::new(vm))
            }
            Command::Create {
                path,
                category,
                arguments,
            } => {
                create_wallpaper(
                    clients,
                    self.paths().map_err(ui_status),
                    path,
                    category,
                    arguments,
                )
                .await?
            }
            Command::Edit { wallpaper } => {
                edit_wallpaper(clients, self.paths().map_err(ui_status), wallpaper).await?
            }
            Command::Close { wallpaper } => {
                clients
                    .desktop
                    .close_wallpaper_library(desktop::CloseWallpaperLibraryRequest {
                        lively_info_path: wallpaper,
                        ..Default::default()
                    })
                    .await?;
                Reply::Done
            }
            Command::Preview { wallpaper } => {
                clients
                    .desktop
                    .preview_wallpaper(desktop::PreviewWallpaperRequest {
                        lively_info_path: wallpaper,
                    })
                    .await?;
                Reply::Done
            }
            Command::Delete {
                wallpaper,
                library_root,
            } => {
                if let Some(folder) = crate::offers::folder_name(&wallpaper) {
                    crate::offers::hide(&self.paths()?, folder).map_err(ui)?;
                    return Ok(Reply::Deleted(wallpaper));
                }
                let root = Path::new(&library_root);
                let folder = Path::new(&wallpaper);
                // Refuse before closing anything.
                crate::library::item_folder(root, folder).map_err(|e| invalid(e.0))?;
                clients
                    .desktop
                    .close_wallpaper_library(desktop::CloseWallpaperLibraryRequest {
                        lively_info_path: wallpaper.clone(),
                        ..Default::default()
                    })
                    .await?;
                crate::library::delete(root, folder).map_err(ui)?;
                Reply::Deleted(wallpaper)
            }
            Command::Export {
                wallpaper,
                destination,
            } => {
                // LIB-50 to 52: an installed item is its folder; a link or stream is metadata
                // and pictures; an item that points at files elsewhere carries them.
                let factory = lively_common::factories::WallpaperLibraryFactory {
                    paths: self.paths()?,
                };
                let item = factory
                    .create_from_directory(Path::new(&wallpaper))
                    .map_err(internal)?;
                factory
                    .export(&item, Path::new(&destination))
                    .map_err(internal)?;
                Reply::Done
            }
            Command::Rules => Reply::Rules(
                clients
                    .settings
                    .get_app_rules_settings(())
                    .await?
                    .into_inner(),
            ),
            Command::SaveRules(value) => {
                clients.settings.set_app_rules_settings(value).await?;
                Reply::Rules(
                    clients
                        .settings
                        .get_app_rules_settings(())
                        .await?
                        .into_inner(),
                )
            }
            Command::UpdateStatus => Reply::Update(
                ipc::AppUpdaterClient::new(clients.channel.clone())
                    .get_update_status(())
                    .await?
                    .into_inner(),
            ),
            Command::CheckUpdate => {
                ipc::AppUpdaterClient::new(clients.channel.clone())
                    .check_update(())
                    .await?;
                Reply::Done
            }
            Command::StartUpdate => {
                ipc::AppUpdaterClient::new(clients.channel.clone())
                    .start_update(())
                    .await?;
                Reply::Done
            }
            Command::InstallWebView2 => {
                let temp = self.paths()?.temp_dir;
                let packaged = self
                    .host
                    .as_ref()
                    .map_or_else(crate::webview::is_packaged, |host| host.packaged);
                let steps = self.options.webview.clone();
                let installed = tokio::task::spawn_blocking(move || match steps {
                    Some(steps) => {
                        let mut steps = steps.lock().unwrap_or_else(|e| e.into_inner());
                        crate::webview::install(packaged, &temp, &mut *steps)
                    }
                    None => crate::webview::install(packaged, &temp, &mut crate::webview::System),
                })
                .await
                .map_err(internal)?;
                Reply::WebView2Installed(installed)
            }
            Command::SwitchReleaseChannel { beta, cancelled } => {
                let mut updater = ipc::AppUpdaterClient::new(clients.channel.clone());
                tokio::select! {
                    biased;
                    _ = cancelled => Reply::Cancelled,
                    result = updater.switch_release_channel(ipc::update::SwitchReleaseChannelRequest {
                        channel: if beta { 1 } else { 0 },
                    }) => {
                        result?;
                        Reply::Done
                    }
                }
            }
            Command::RestartUi { arguments } => {
                ipc::CommandsClient::new(clients.channel.clone())
                    .restart_ui_with_args(ipc::commands::RestartRequest {
                        start_args: arguments,
                    })
                    .await?;
                Reply::Done
            }
            Command::Screensaver { start } => {
                ipc::CommandsClient::new(clients.channel.clone())
                    .screensaver(ipc::commands::ScreensaverRequest {
                        state: if start { 0 } else { 1 },
                        ..Default::default()
                    })
                    .await?;
                Reply::Done
            }
        })
    }

    fn customising(&self) -> Result<crate::CustomiseViewModel, tonic::Status> {
        self.customisation
            .clone()
            .ok_or_else(|| tonic::Status::failed_precondition("Open customization first"))
    }

    /// `AddWallpaperViewModel.WebBrowseAction` and `LibraryViewModel.AddWallpaperLink`.
    async fn add_url(
        &mut self,
        clients: &mut Clients,
        address: &str,
    ) -> Result<Reply, tonic::Status> {
        let address = address.trim();
        let parsed = lively_common::links::sanitize_url(address).map_err(invalid)?;
        // Keep what was typed, with the scheme that was assumed for it.
        let url = if address.contains("://") {
            address.to_owned()
        } else {
            parsed.to_string()
        };
        let mut value = self.read_settings(clients).await?;
        value.saved_url = Some(url.clone());
        let value = self.write_settings(clients, &value).await?;
        let category = if value.auto_detect_online_streams
            && lively_common::links::is_supported_video_stream(&url)
        {
            WallpaperType::videostream
        } else {
            WallpaperType::url
        };
        create_wallpaper(
            clients,
            self.paths().map_err(ui_status),
            url,
            category.0,
            String::new(),
        )
        .await
    }
}

/// Select `file` in a folder control, telling the player.
async fn select_file(
    clients: &mut Clients,
    vm: &mut crate::CustomiseViewModel,
    name: &str,
    file: &str,
) -> Result<(), tonic::Status> {
    let mut capture = PropertyCapture::default();
    vm.change(&mut capture, name, serde_json::json!(file))
        .map_err(ui)?;
    if let Some(message) = capture.0 {
        send_property(clients, vm.wallpaper.clone(), vm.display.clone(), &message).await?;
    }
    Ok(())
}

async fn send_property(
    clients: &mut Clients,
    wallpaper: String,
    display: String,
    message: &serde_json::Value,
) -> Result<(), tonic::Status> {
    clients
        .desktop
        .send_message_wallpaper(desktop::WallpaperMessageRequest {
            lively_info_path: wallpaper,
            monitor_id: display,
            msg: message.to_string(),
        })
        .await?;
    Ok(())
}

async fn create_wallpaper(
    clients: &mut Clients,
    paths: Result<lively_common::CommonPaths, UiError>,
    path: String,
    category: i32,
    arguments: String,
) -> Result<Reply, tonic::Status> {
    let reply = clients
        .desktop
        .create_wallpaper(desktop::CreateWallpaperRequest {
            file_path: path,
            category,
            arguments,
        })
        .await?
        .into_inner();
    if !reply.is_success {
        // The core sends no error when the user cancelled.
        return match reply.error {
            None => Ok(Reply::Cancelled),
            Some(error) => Err(internal(error.error_msg)),
        };
    }
    created(
        clients,
        &paths.map_err(ui)?,
        Path::new(&reply.lively_info_path),
    )
    .await
}

async fn created(
    clients: &mut Clients,
    paths: &lively_common::CommonPaths,
    folder: &Path,
) -> Result<Reply, tonic::Status> {
    let language = clients
        .settings
        .get_settings(())
        .await?
        .into_inner()
        .language;
    crate::library::entry(
        paths,
        folder,
        &crate::localization::metadata_culture(&language),
    )
    .map(Reply::Created)
    .map_err(ui)
}

async fn edit_wallpaper(
    clients: &mut Clients,
    paths: Result<lively_common::CommonPaths, UiError>,
    wallpaper: String,
) -> Result<Reply, tonic::Status> {
    let reply = clients
        .desktop
        .edit_wallpaper(desktop::EditWallpaperRequest {
            lively_info_path: wallpaper.clone(),
        })
        .await?
        .into_inner();
    if !reply.is_success {
        return match reply.error {
            None => Ok(Reply::Cancelled),
            Some(error) => Err(internal(error.error_msg)),
        };
    }
    match created(clients, &paths.map_err(ui)?, Path::new(&wallpaper)).await? {
        Reply::Created(entry) => Ok(Reply::Edited(entry)),
        other => Ok(other),
    }
}

/// Which players are absent next to the core. The `LIVELY_*` overrides are the
/// ones the core itself honours.
fn missing_players(base: &Path) -> (Vec<i32>, Vec<i32>) {
    missing_players_with(base, |variable| {
        std::env::var_os(variable).map(PathBuf::from)
    })
}

/// UI-46: the availability filter, with the overrides given by `overrides`.
fn missing_players_with(
    base: &Path,
    overrides: impl Fn(&str) -> Option<PathBuf>,
) -> (Vec<i32>, Vec<i32>) {
    if base.as_os_str().is_empty() {
        return Default::default();
    }
    let present = |variable: &str, relative: &str| {
        overrides(variable)
            .unwrap_or_else(|| base.join(relative))
            .is_file()
    };
    let libvlc = overrides("LIVELY_LIBVLC_DIR")
        .unwrap_or_else(|| base.join("plugins/vlc"))
        .join("libvlc.dll")
        .is_file();
    let media = present("LIVELY_MEDIA_PLAYER", "Lively.Player.Media.exe");
    let video = [
        (0, media),
        (2, media && libvlc),
        // Lively's own player, which fetches mpv for the few files that need it.
        (5, media || present("LIVELY_MPV", "plugins/mpv/mpv.exe")),
        (6, present("LIVELY_VLC", "plugins/vlc/vlc.exe")),
    ];
    let web = [
        (
            0,
            base.join(lively_common::constants::player_paths::CEF)
                .is_file(),
        ),
        (1, present("LIVELY_WEB_PLAYER", "Lively.Player.Web.exe")),
    ];
    let missing = |players: &[(i32, bool)]| {
        players
            .iter()
            .filter(|(_, present)| !present)
            .map(|(value, _)| *value)
            .collect()
    };
    (missing(&video), missing(&web))
}

#[cfg(test)]
mod availability_tests {
    use super::*;

    #[test]
    // UI-46: a video player is missing when its program is absent; deprecated values are never
    // offered, so they are never reported either.
    fn video_players_are_missing_until_their_program_exists() {
        let core = tempfile::tempdir().unwrap();
        let none = |_: &str| None;
        let (video, web) = missing_players_with(core.path(), none);
        assert_eq!(video, [0, 2, 5, 6]);
        assert_eq!(web, [0, 1]);
        std::fs::write(core.path().join("Lively.Player.Media.exe"), "").unwrap();
        let (video, _) = missing_players_with(core.path(), none);
        assert_eq!(video, [2, 6]);
        // A VLC added to the application folder brings both players back.
        std::fs::create_dir_all(core.path().join("plugins/vlc")).unwrap();
        std::fs::write(core.path().join("plugins/vlc/libvlc.dll"), "").unwrap();
        let (video, _) = missing_players_with(core.path(), none);
        assert_eq!(video, [6]);
        // An override names the program the core itself would run.
        let vlc = core.path().join("elsewhere.exe");
        std::fs::write(&vlc, "").unwrap();
        let (video, _) = missing_players_with(core.path(), |name| {
            (name == "LIVELY_VLC").then(|| vlc.clone())
        });
        assert!(video.is_empty());
        // No core folder: nothing can be called missing.
        assert_eq!(
            missing_players_with(Path::new(""), none),
            Default::default()
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_library_is_there_before_the_window_asks_for_it() {
        let temp = tempfile::tempdir().unwrap();
        let folder = temp.path().join("Library");
        let item = folder.join("wallpapers").join("one");
        std::fs::create_dir_all(&item).unwrap();
        image::RgbImage::new(8, 8).save(item.join("t.png")).unwrap();
        std::fs::write(
            item.join("LivelyInfo.json"),
            r#"{"Title":"One","Type":4,"FileName":"a.gif","Thumbnail":"t.png"}"#,
        )
        .unwrap();
        std::fs::write(item.join("a.gif"), "x").unwrap();
        let folder = folder.to_string_lossy().into_owned();
        let session = Session::new(WorkerOptions {
            data_root: Some(temp.path().join("data")),
            ..Default::default()
        });
        let culture = session.culture();
        let read = |ahead: &mut Ahead, cache: &mut thumbnails::ThumbnailCache| {
            ahead.folder = Some(folder.clone());
            while ahead.step(&session, cache) {}
        };
        let mut cache = thumbnails::ThumbnailCache::default();
        let mut ahead = Ahead::default();

        read(&mut ahead, &mut cache);
        assert!(cache.bytes_used() > 0, "the picture is decoded");
        assert!(ahead.has(&folder, &culture));
        let Reply::Library { entries, warnings } = ahead.library() else {
            panic!("no library");
        };
        assert_eq!((entries[0].title.as_str(), warnings.len()), ("One", 0));
        assert!(!ahead.has(&folder, &culture), "the next one is read again");

        read(&mut ahead, &mut cache);
        assert!(!ahead.has("another folder", &culture));
        read(&mut ahead, &mut cache);
        assert!(!ahead.has(&folder, "another language"));
        read(&mut ahead, &mut cache);
        ahead.read.as_mut().unwrap().at -= Ahead::FRESH;
        assert!(!ahead.has(&folder, &culture), "too old");
    }
}
