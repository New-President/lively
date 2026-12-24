//! Accepted-final Create/Edit dialog: isolated players, owned staging and atomic publication.
//! The existing AutomationCommand RPC carries decisions; PREVIEW_PROTOCOL.md is the UI contract.
use crate::{rpc::Call, state::State, wallpapers::Wallpapers};
use lively_common::{CommonPaths, JsonStorage, factories::WallpaperLibraryFactory};
use lively_desktop::contract::*;
use lively_ipc::{commands, desktop};
use lively_models::*;
use prost::Message;
use serde::Deserialize;
use serde_json::{Value, json};
use std::{
    fs,
    io::{Read, Write},
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};
use tonic::Status;
use windows::Win32::{Foundation::*, UI::WindowsAndMessaging::*};

pub const FIRST_ID: u64 = 1 << 40;
const TIMER: usize = 0x5052;
const GIF_WIDTH: u32 = 384;
/// Staging lives beside the destination, so publication is a rename on one volume.
const WORK_DIR: &str = ".lively-preview-work";
/// Copying a large project after Accept takes as long as the disk needs.
const FINALIZE_LIMIT: Duration = Duration::from_secs(30 * 60);
type Reply = tokio::sync::oneshot::Sender<Result<Vec<u8>, Status>>;

/// A visible ordinary preview. Never discovers Explorer or attaches to the desktop.
struct Layer;
impl DesktopLayer for Layer {
    fn attach(
        &mut self,
        surface: WallpaperSurface,
        _: WallpaperArrangement,
    ) -> Result<(), LayerError> {
        let r = surface.display.bounds;
        // SAFETY: only the supervised player's own window is moved.
        unsafe {
            SetWindowPos(
                surface.window,
                Some(HWND_TOP),
                r.x,
                r.y,
                r.width,
                r.height,
                SWP_NOACTIVATE | SWP_SHOWWINDOW,
            )
        }
        .map_err(|_| LayerError::WindowGone)
    }
    fn detach(&mut self, _: WallpaperId) {}
    fn relayout(&mut self, _: WallpaperArrangement) -> Result<(), LayerError> {
        Ok(())
    }
}

/// Owned staging is the only directory removed on cancellation, including worker failure.
struct Stage(PathBuf);
impl Drop for Stage {
    fn drop(&mut self) {
        if let Err(error) = fs::remove_dir_all(&self.0)
            && error.kind() != std::io::ErrorKind::NotFound
        {
            tracing::warn!(%error, path = %self.0.display(), "preview staging cleanup failed");
        }
        // Fails while another session's staging is inside, which is what is wanted.
        if let Some(parent) = self.0.parent() {
            let _ = fs::remove_dir(parent);
        }
    }
}
/// Staging that a killed or crashed core left behind. Call before any session starts.
pub fn remove_leftovers(library: &Path) {
    for parent in ["SaveData/wptmp", "wallpapers"] {
        let work = library.join(parent).join(WORK_DIR);
        if let Err(error) = fs::remove_dir_all(&work)
            && error.kind() != std::io::ErrorKind::NotFound
        {
            tracing::warn!(%error, path = %work.display(), "old preview staging not removed");
        }
    }
}
struct Package {
    stage: Stage,
    folder: PathBuf,
    destination: PathBuf,
    original: Option<Vec<u8>>,
    info: LivelyInfoModel,
    source: String,
    /// Accepting copies the source into the package: a new import, or an edit of an item
    /// that still points outside its folder.
    import: bool,
}
impl Package {
    /// Copying a whole project directory needs the user's explicit consent.
    fn project_source(&self) -> Option<&Path> {
        (self.import && lively_common::factories::is_directory_project(self.info.kind))
            .then(|| Path::new(&self.source).parent())
            .flatten()
    }
}
#[derive(Deserialize)]
struct Decision {
    session: String,
    action: String,
    #[serde(default)]
    title: String,
    #[serde(default)]
    author: String,
    #[serde(default)]
    description: String,
    #[serde(default)]
    website: String,
    #[serde(default)]
    project_confirmed: bool,
}
enum Work {
    Preparing(mpsc::Receiver<anyhow::Result<Package>>),
    Starting,
    Loading,
    Choosing,
    Capturing {
        next: Instant,
        waiting: bool,
        count: usize,
    },
    Finalizing(mpsc::Receiver<anyhow::Result<Package>>),
    Closing,
}
struct Session {
    token: String,
    reply: Option<Reply>,
    cancel: Arc<AtomicBool>,
    package: Option<Package>,
    work: Work,
    id: Option<String>,
    close_ids: std::collections::BTreeSet<String>,
    error: Option<String>,
    accepted: bool,
    gif: bool,
    deadline: Instant,
    /// The UI process that was shown the dialog. Its exit or replacement cancels.
    ui: Option<u32>,
    edit: bool,
    original_closes: std::collections::BTreeSet<String>,
    captures: Vec<Instant>,
    cleanup: Option<mpsc::Receiver<anyhow::Result<Package>>>,
}
pub struct Preview {
    players: Wallpapers,
    window: HWND,
    current: Option<Session>,
}
impl Preview {
    pub fn players(&self) -> &Wallpapers {
        &self.players
    }
    pub fn new(
        window: HWND,
        web: tokio::sync::mpsc::UnboundedSender<Value>,
        native: tokio::sync::mpsc::UnboundedSender<crate::native_players::Command>,
    ) -> Self {
        let mut players = Wallpapers::new(Vec::new(), Box::new(Layer), web);
        players.native_sender = Some(native);
        players.start_ids_at(FIRST_ID..crate::viewer::FIRST_ID);
        Self {
            players,
            window,
            current: None,
        }
    }

    pub fn begin(&mut self, state: &mut State, call: Call) {
        if self.current.is_some() {
            let _ = call.reply.send(Err(Status::resource_exhausted(
                "a library preview is already open",
            )));
            return;
        }
        let request = if call.method == "desktop.create_wallpaper" {
            desktop::CreateWallpaperRequest::decode(call.payload.as_slice()).map(|r| {
                (
                    Some((r.file_path, WallpaperType(r.category), r.arguments)),
                    None,
                )
            })
        } else {
            desktop::EditWallpaperRequest::decode(call.payload.as_slice())
                .map(|r| (None, Some(PathBuf::from(r.lively_info_path))))
        };
        let (create, edit) = match request {
            Ok(r) => r,
            Err(e) => {
                let _ = call
                    .reply
                    .send(Err(Status::invalid_argument(e.to_string())));
                return;
            }
        };
        let is_edit = edit.is_some();
        let token = format!(
            "{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap_or_default()
                .as_nanos()
        );
        let cancel = Arc::new(AtomicBool::new(false));
        let (sender, receiver) = mpsc::channel();
        let paths = state.paths.clone();
        let library = state.settings.wallpaper_dir.clone().unwrap_or_default();
        let worker_token = token.clone();
        let worker_cancel = cancel.clone();
        std::thread::spawn(move || {
            let _ = sender.send(prepare(
                &paths,
                Path::new(&library),
                &worker_token,
                create,
                edit,
                &worker_cancel,
            ));
        });
        busy(state, true);
        self.current = Some(Session {
            token,
            reply: Some(call.reply),
            cancel,
            package: None,
            work: Work::Preparing(receiver),
            id: None,
            close_ids: Default::default(),
            error: None,
            accepted: false,
            gif: state.settings.gif_capture,
            deadline: Instant::now() + Duration::from_secs(600),
            ui: None,
            edit: is_edit,
            original_closes: Default::default(),
            captures: Vec::new(),
            cleanup: None,
        });
        // SAFETY: timer belongs to this main-thread window and is removed when the session ends.
        unsafe {
            SetTimer(Some(self.window), TIMER, 50, None);
        }
    }
    pub fn decision(&mut self, payload: &[u8]) -> Result<bool, Status> {
        let request = commands::AutomationCommandRequest::decode(payload)
            .map_err(|e| Status::invalid_argument(e.to_string()))?;
        if request.args.first().is_none_or(|s| s != "library-preview") {
            return Ok(false);
        }
        if request.args.len() != 2 {
            return Err(Status::invalid_argument(
                "library-preview expects one JSON decision",
            ));
        }
        let decision: Decision = serde_json::from_str(&request.args[1])
            .map_err(|e| Status::invalid_argument(e.to_string()))?;
        let session = self
            .current
            .as_mut()
            .ok_or_else(|| Status::not_found("preview session ended"))?;
        if decision.session != session.token {
            return Err(Status::not_found("preview session does not match"));
        }
        if decision.action == "cancel" {
            session.cancel.store(true, Ordering::Release);
            return Ok(true);
        }
        if decision.action != "accept" {
            return Err(Status::invalid_argument("expected accept or cancel"));
        }
        if !matches!(session.work, Work::Choosing) {
            return Err(Status::failed_precondition(
                "preview is not ready for acceptance",
            ));
        }
        if decision.title.chars().count() > 100
            || decision.author.chars().count() > 100
            || decision.description.chars().count() > 5000
        {
            return Err(Status::invalid_argument(
                "title/author limit is 100 characters; description limit is 5000",
            ));
        }
        let package = session.package.as_mut().expect("choosing owns package");
        if package.project_source().is_some() && !decision.project_confirmed {
            return Err(Status::failed_precondition(
                "confirm copying the entire source project directory before accepting",
            ));
        }
        package.info.title = Some(decision.title);
        package.info.author = Some(decision.author);
        package.info.desc = Some(decision.description);
        package.info.contact = Some(decision.website);
        session.accepted = true;
        session.work = Work::Capturing {
            next: Instant::now(),
            waiting: false,
            count: 0,
        };
        session.deadline = Instant::now() + Duration::from_secs(120);
        Ok(true)
    }
    pub fn event(&mut self, event: &Value) {
        let owner = event["id"].as_str().and_then(|s| s.parse::<u64>().ok());
        if owner.is_some_and(|id| !(FIRST_ID..crate::viewer::FIRST_ID).contains(&id)) {
            return;
        }
        if let Err(error) = self.players.event(event.clone(), WallpaperArrangement::per)
            && let Some(session) = self.current.as_mut()
        {
            session.error = Some(error.to_string());
        }
        if let Some(session) = self.current.as_mut() {
            for (id, result) in self.players.take_close_results() {
                session.close_ids.remove(&id);
                if let Err(error) = result {
                    session.error = Some(error);
                }
            }
            if owner.is_none()
                && event["host_exit"].as_bool() == Some(true)
                && session.id.as_ref().is_some_and(|id| {
                    self.players
                        .running
                        .get(id)
                        .is_some_and(|r| r.backend == crate::plugins::Backend::Web)
                })
            {
                session.error = Some("preview player exited".into());
            }
            if event["id"].as_str() == session.id.as_deref() {
                if event["gave_up"].as_bool() == Some(true)
                    || event["instance_exit"].as_bool() == Some(true)
                {
                    session
                        .error
                        .get_or_insert_with(|| "preview player exited".into());
                }
                if event.pointer("/msg/Type").and_then(Value::as_i64) == Some(3)
                    && let Work::Capturing {
                        next,
                        waiting,
                        count,
                    } = &mut session.work
                    && *waiting
                {
                    let expected = format!("capture-{count}.jpg");
                    if event.pointer("/msg/FileName").and_then(Value::as_str)
                        == Some(expected.as_str())
                    {
                        if event.pointer("/msg/Success").and_then(Value::as_bool) == Some(true) {
                            session.captures.push(Instant::now());
                            *waiting = false;
                            *count += 1;
                            *next = Instant::now() + Duration::from_millis(33);
                        } else {
                            session.error = Some("preview screenshot failed".into());
                        }
                    }
                }
            }
        }
    }
    /// Only active sessions install a timer. Copying and image encoding stay off this thread.
    pub fn original_close_results(&mut self, results: &[(String, Result<(), String>)]) {
        if let Some(session) = self.current.as_mut() {
            for (id, result) in results {
                if session.original_closes.remove(id)
                    && let Err(error) = result
                {
                    session.error = Some(error.clone());
                }
            }
        }
    }
    pub fn tick(&mut self, state: &mut State) {
        let Some(mut session) = self.current.take() else {
            return;
        };
        if session.reply.as_ref().is_none_or(Reply::is_closed) {
            session.cancel.store(true, Ordering::Release);
        }
        if Instant::now() >= session.deadline {
            session
                .error
                .get_or_insert_with(|| "library preview timed out".into());
            if matches!(session.work, Work::Closing) {
                session.close_ids.clear();
                session.cleanup = None;
            }
        }
        if session.ui.is_some()
            && state
                .runner
                .as_mut()
                .is_none_or(|r| r.alive().ok() != Some(true) || r.pid() != session.ui)
        {
            session.cancel.store(true, Ordering::Release);
        }
        if !matches!(session.work, Work::Closing)
            && (session.error.is_some() || session.cancel.load(Ordering::Acquire))
        {
            self.close(&mut session);
        }
        if session
            .cleanup
            .as_ref()
            .is_some_and(|receiver| !matches!(receiver.try_recv(), Err(mpsc::TryRecvError::Empty)))
        {
            session.cleanup = None;
        }
        let result: anyhow::Result<()> = (|| {
            match &mut session.work {
                Work::Preparing(receiver) => match receiver.try_recv() {
                    Ok(result) => {
                        let package = result?;
                        if package.original.is_some()
                            && let Some(wallpapers) = state.wallpapers.as_mut()
                        {
                            let dest = package.destination.to_string_lossy();
                            wallpapers.request_close(|s| {
                                s.folder
                                    .is_some_and(|f| crate::commandline::same_folder(f, &dest))
                            })?;
                            session.original_closes = wallpapers.take_close_requests();
                            state.sync_layouts()?;
                        }
                        session.package = Some(package);
                        session.work = Work::Starting;
                        session.deadline = Instant::now() + Duration::from_secs(60);
                    }
                    Err(mpsc::TryRecvError::Disconnected) => {
                        anyhow::bail!("preview preparation worker stopped")
                    }
                    Err(mpsc::TryRecvError::Empty) => {}
                },
                Work::Starting => {
                    if session.original_closes.is_empty() {
                        let package = session.package.as_ref().expect("starting owns package");
                        let mut display = state
                            .wallpapers
                            .as_ref()
                            .and_then(|w| {
                                w.displays
                                    .iter()
                                    .find(|d| d.is_primary)
                                    .or(w.displays.first())
                            })
                            .cloned()
                            .ok_or_else(|| anyhow::anyhow!("display not found"))?;
                        display.bounds = Rectangle::new(
                            display.working_area.x + 40,
                            display.working_area.y + 40,
                            960,
                            540,
                        );
                        self.players.displays = vec![display];
                        let mut settings = state.settings.clone();
                        settings.wallpaper_arrangement = WallpaperArrangement::per;
                        // Property copies are also private staging; edit cancellation cannot touch the original copies.
                        settings.wallpaper_dir =
                            Some(package.stage.0.to_string_lossy().into_owned());
                        self.players
                            .set(&state.paths, &settings, &package.folder, "", true)?;
                        session.id = self.players.running.keys().next().cloned();
                        session.gif &= package.info.kind != WallpaperType::picture;
                        session.work = Work::Loading;
                        session.deadline = Instant::now() + Duration::from_secs(60);
                    }
                }
                Work::Loading => {
                    if let Some(running) = session
                        .id
                        .as_ref()
                        .and_then(|id| self.players.running.get(id))
                        .filter(|r| r.ready && r.window.is_some())
                    {
                        let package = session.package.as_ref().expect("loading owns package");
                        let info = &package.info;
                        let source_folder = package.project_source();
                        let line = format!(
                            "WM LIBRARY_PREVIEW {}",
                            json!({"session":session.token,"folder":package.destination,"title":info.title,"author":info.author,"description":info.desc,"website":info.contact,"hwnd":running.window.map(|h| h.0 as i64),"gif_capture":session.gif,"source_folder":source_folder})
                        );
                        let runner = state
                            .runner
                            .as_mut()
                            .ok_or_else(|| anyhow::anyhow!("UI runner unavailable"))?;
                        runner.show(&[])?;
                        runner.send("LM SHOWBUSY")?;
                        runner.send(&line)?;
                        session.ui = runner.pid();
                        session.work = Work::Choosing;
                        session.deadline = Instant::now() + choosing_limit();
                    }
                }
                Work::Choosing => {}
                Work::Capturing {
                    next,
                    waiting,
                    count,
                } => {
                    let total = if session.gif { 60 } else { 1 };
                    if *count == total {
                        let package = session.package.take().expect("capture owns package");
                        let cancel = session.cancel.clone();
                        let gif = session.gif;
                        let delays: Vec<_> = session
                            .captures
                            .windows(2)
                            .map(|w| {
                                w[1].duration_since(w[0])
                                    .as_millis()
                                    .clamp(10, u128::from(u32::MAX))
                                    as u32
                            })
                            .collect();
                        let (send, receive) = mpsc::channel();
                        std::thread::spawn(move || {
                            let _ = send.send(finalize(package, gif, &delays, &cancel));
                        });
                        session.work = Work::Finalizing(receive);
                        session.deadline = Instant::now() + FINALIZE_LIMIT;
                    } else if !*waiting && Instant::now() >= *next {
                        let path = session
                            .package
                            .as_ref()
                            .expect("capture owns package")
                            .stage
                            .0
                            .join(format!("capture-{count}.jpg"));
                        self.players.screenshot(
                            session.id.as_deref().expect("capture owns player"),
                            &path.to_string_lossy(),
                        )?;
                        *waiting = true;
                    }
                }
                Work::Finalizing(receiver) => match receiver.try_recv() {
                    Ok(result) => {
                        session.package = Some(result?);
                        self.close(&mut session);
                    }
                    Err(mpsc::TryRecvError::Disconnected) => {
                        anyhow::bail!("preview publication worker stopped")
                    }
                    Err(mpsc::TryRecvError::Empty) => {}
                },
                Work::Closing => {}
            }
            Ok(())
        })();
        if let Err(error) = result {
            session.error = Some(error.to_string());
            self.close(&mut session);
        }
        if matches!(session.work, Work::Closing)
            && session.close_ids.is_empty()
            && session.cleanup.is_none()
        {
            self.finish(state, session);
        } else {
            self.current = Some(session);
        }
    }
    fn close(&mut self, session: &mut Session) {
        if matches!(session.work, Work::Closing) {
            return;
        }
        if let Err(error) = self.players.request_close(|_| true) {
            session.error = Some(error.to_string());
        }
        session.close_ids = self.players.take_close_requests();
        let prior = std::mem::replace(&mut session.work, Work::Closing);
        if let Work::Preparing(receiver) | Work::Finalizing(receiver) = prior {
            if session.package.is_none() {
                session.cancel.store(true, Ordering::Release);
            }
            session.cleanup = Some(receiver);
        }
        session.deadline = Instant::now() + Duration::from_secs(10);
    }
    fn finish(&self, state: &mut State, mut session: Session) {
        // SAFETY: this instance owns this timer; there is at most one session.
        unsafe {
            let _ = KillTimer(Some(self.window), TIMER);
        }
        let mut success = false;
        let mut path = String::new();
        if let Some(package) = session.package.as_ref() {
            path = package.destination.to_string_lossy().into_owned();
            if session.accepted
                && session.error.is_none()
                && !session.cancel.load(Ordering::Acquire)
                && session.reply.as_ref().is_some_and(|r| !r.is_closed())
            {
                match publish(package) {
                    Ok(()) => success = true,
                    Err(error) => session.error = Some(error.to_string()),
                }
            }
        }
        // Staging is gone before anyone hears that the session ended.
        session.package = None;
        busy(state, false);
        if let Some(runner) = state.runner.as_mut() {
            let _ = runner.send(&format!("WM LIBRARY_PREVIEW_CLOSED {}", json!({"session":session.token,"success":success,"error":session.error.as_deref().unwrap_or_default()})));
        }
        if let Some(reply) = session.reply.take() {
            let error = session
                .error
                .map(|error_msg| desktop::WallpaperErrorResponse {
                    error: crate::plugins::error_category(&error_msg),
                    error_msg,
                });
            let response = if session.edit {
                desktop::EditWallpaperResponse {
                    is_success: success,
                    error,
                }
                .encode_to_vec()
            } else {
                desktop::CreateWallpaperResponse {
                    is_success: success,
                    lively_info_path: if success { path } else { String::new() },
                    error,
                }
                .encode_to_vec()
            };
            let _ = reply.send(Ok(response));
        }
    }
}
impl Drop for Preview {
    fn drop(&mut self) {
        if let Some(session) = self.current.as_mut() {
            session.cancel.store(true, Ordering::Release);
            // Wait for the worker, which stops at its next chunk; its package then removes
            // the staging directory before the process can end.
            let prior = std::mem::replace(&mut session.work, Work::Closing);
            if let Work::Preparing(receiver) | Work::Finalizing(receiver) = prior {
                let _ = receiver.recv();
            }
            if let Some(receiver) = session.cleanup.take() {
                let _ = receiver.recv();
            }
        }
        let _ = self.players.close_all();
        // SAFETY: main-thread owner; removing an absent timer is harmless.
        unsafe {
            let _ = KillTimer(Some(self.window), TIMER);
        }
    }
}

/// Upstream marks the tray and UI busy for as long as a Create or Edit runs (`LIB-29`).
fn busy(state: &mut State, on: bool) {
    state.busy = on;
    if let Some(runner) = state.runner.as_mut() {
        let _ = runner.send(if on { "LM SHOWBUSY" } else { "LM HIDEBUSY" });
    }
}
/// How long the dialog may stay unanswered. The timeout test shortens it in a debug build.
fn choosing_limit() -> Duration {
    #[cfg(debug_assertions)]
    if let Some(limit) = std::env::var("LIVELY_PREVIEW_TIMEOUT_MS")
        .ok()
        .and_then(|value| value.parse().ok())
    {
        return Duration::from_millis(limit);
    }
    Duration::from_secs(600)
}
fn check(cancel: &AtomicBool) -> anyhow::Result<()> {
    anyhow::ensure!(!cancel.load(Ordering::Acquire), "preview cancelled");
    Ok(())
}
fn prepare(
    paths: &CommonPaths,
    library: &Path,
    token: &str,
    create: Option<(String, WallpaperType, String)>,
    edit: Option<PathBuf>,
    cancel: &AtomicBool,
) -> anyhow::Result<Package> {
    check(cancel)?;
    if let Some((file, kind, _)) = create.as_ref()
        && lively_common::factories::is_directory_project(*kind)
        && Path::new(file).is_absolute()
    {
        project_directory(Path::new(file))?;
    }
    let destination = edit.unwrap_or_else(|| library.join("SaveData/wptmp").join(token));
    let parent = destination
        .parent()
        .ok_or_else(|| anyhow::anyhow!("invalid wallpaper folder"))?;
    let stage = Stage(parent.join(WORK_DIR).join(token));
    fs::create_dir_all(&stage.0)?;
    let folder = stage.0.join("item");
    fs::create_dir(&folder)?;
    let factory = WallpaperLibraryFactory {
        paths: paths.clone(),
    };
    let (mut info, original, source) = if let Some((file, kind, arguments)) = create {
        let source = if lively_common::factories::is_online(kind) {
            file
        } else {
            fs::canonicalize(file)?.to_string_lossy().into_owned()
        };
        if lively_common::factories::is_directory_project(kind) {
            project_directory(Path::new(&source))?;
        }
        let info = factory.create_wallpaper_package(&source, &folder, kind, Some(arguments))?;
        (info, None, source)
    } else {
        let original = fs::read(destination.join("LivelyInfo.json"))?;
        let model = factory.create_from_directory(&destination)?;
        let info = model
            .lively_info
            .ok_or_else(|| anyhow::anyhow!("metadata missing"))?;
        let source = model
            .file_path
            .ok_or_else(|| anyhow::anyhow!("wallpaper file missing"))?;
        (info, Some(original), source)
    };
    let import = match original.as_deref() {
        None => !lively_common::factories::is_online(info.kind),
        Some(bytes) => {
            let old: LivelyInfoModel = lively_models::from_slice(bytes)?;
            let outside = old.is_absolute_path
                && !lively_common::factories::is_online(info.kind)
                && !fs::canonicalize(&source)?.starts_with(fs::canonicalize(&destination)?);
            if outside && lively_common::factories::is_directory_project(info.kind) {
                project_directory(Path::new(&source))?;
            }
            outside
        }
    };
    // The player reads private metadata but continues to render the original source.
    info.file_name = Some(source.clone());
    info.is_absolute_path = true;
    JsonStorage::store(folder.join("LivelyInfo.json"), &info)?;
    check(cancel)?;
    Ok(Package {
        stage,
        folder,
        destination,
        original,
        info,
        source,
        import,
    })
}

fn project_directory(source: &Path) -> anyhow::Result<&Path> {
    let directory = source
        .parent()
        .ok_or_else(|| anyhow::anyhow!("project has no directory"))?;
    anyhow::ensure!(
        directory.parent().is_some(),
        "drive/share root cannot be imported as a project directory"
    );
    Ok(directory)
}

/// Copy without following links; a cancelled import stops between bounded 64 KiB reads.
fn copy(source: &Path, destination: &Path, cancel: &AtomicBool) -> anyhow::Result<()> {
    check(cancel)?;
    let metadata = fs::symlink_metadata(source)?;
    use std::os::windows::fs::MetadataExt;
    anyhow::ensure!(
        metadata.file_attributes() & 0x400 == 0,
        "project contains a reparse point"
    );
    if metadata.is_dir() {
        fs::create_dir_all(destination)?;
        for entry in fs::read_dir(source)? {
            let entry = entry?;
            copy(&entry.path(), &destination.join(entry.file_name()), cancel)?;
        }
    } else {
        let mut input = fs::File::open(source)?;
        let mut output = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(destination)?;
        let mut buffer = [0u8; 65536];
        loop {
            check(cancel)?;
            let n = input.read(&mut buffer)?;
            if n == 0 {
                break;
            }
            output.write_all(&buffer[..n])?;
        }
        output.sync_all()?;
    }
    Ok(())
}

fn captured(path: &Path) -> anyhow::Result<image::DynamicImage> {
    Ok(image::ImageReader::open(path)?
        .with_guessed_format()?
        .decode()?)
}
fn finalize(
    mut package: Package,
    gif: bool,
    delays: &[u32],
    cancel: &AtomicBool,
) -> anyhow::Result<Package> {
    check(cancel)?;
    let thumb_name = format!(
        "preview-{}.jpg",
        package.stage.0.file_name().unwrap().to_string_lossy()
    );
    let thumb = package.folder.join(&thumb_name);
    // Decode first so an empty/truncated player receipt cannot be published as success.
    let image = captured(&package.stage.0.join("capture-0.jpg"))?;
    // `image.save` would bring the encoders of every format along.
    let mut file = std::io::BufWriter::new(fs::File::create(&thumb)?);
    image.write_with_encoder(image::codecs::jpeg::JpegEncoder::new(&mut file))?;
    // Closed here: Windows moves no folder with an open file.
    file.into_inner().map_err(|error| error.into_error())?;
    package.info.thumbnail = Some(thumb_name);
    package.info.preview = None;
    if gif {
        let name = format!(
            "preview-{}.gif",
            package.stage.0.file_name().unwrap().to_string_lossy()
        );
        // Speed 10 is the quantizer's usual quality/time balance; the default (1) takes
        // seconds per frame and library tiles show no difference.
        let mut encoder = image::codecs::gif::GifEncoder::new_with_speed(
            std::io::BufWriter::new(fs::File::create(package.folder.join(&name))?),
            10,
        );
        encoder.set_repeat(image::codecs::gif::Repeat::Infinite)?;
        for index in 0..60 {
            check(cancel)?;
            let frame = captured(&package.stage.0.join(format!("capture-{index}.jpg")))?;
            // Upstream records its own preview window, which is about this wide.
            let mut rgba = frame.into_rgba8();
            let (width, height) = rgba.dimensions();
            if width > GIF_WIDTH {
                let height = f64::from(height) * f64::from(GIF_WIDTH) / f64::from(width);
                let height = height.round().max(1.0) as u32;
                rgba = image::imageops::thumbnail(&rgba, GIF_WIDTH, height);
            }
            encoder.encode_frame(image::Frame::from_parts(
                rgba,
                0,
                0,
                image::Delay::from_numer_denom_ms(
                    delays
                        .get(index)
                        .or_else(|| delays.last())
                        .copied()
                        .unwrap_or(33),
                    1,
                ),
            ))?;
        }
        package.info.preview = Some(name);
    }
    if package.import {
        let source = Path::new(&package.source);
        let name = source
            .file_name()
            .ok_or_else(|| anyhow::anyhow!("invalid source filename"))?;
        if lively_common::factories::is_directory_project(package.info.kind) {
            let directory = project_directory(source)?;
            anyhow::ensure!(
                !fs::canonicalize(&package.stage.0)?.starts_with(fs::canonicalize(directory)?),
                "project contains the staging directory"
            );
            for entry in fs::read_dir(directory)? {
                let entry = entry?;
                if entry.file_name() == "LivelyInfo.json" {
                    anyhow::ensure!(package.original.is_some(), "project already packaged");
                    continue;
                }
                copy(
                    &entry.path(),
                    &package.folder.join(entry.file_name()),
                    cancel,
                )?;
            }
        } else {
            copy(source, &package.folder.join(name), cancel)?;
        }
        package.info.file_name = Some(name.to_string_lossy().into_owned());
    } else if let Some(bytes) = package.original.as_ref() {
        let original: LivelyInfoModel = lively_models::from_slice(bytes)?;
        package.info.file_name = if !original.is_absolute_path
            || lively_common::factories::is_online(package.info.kind)
        {
            original.file_name
        } else {
            // Already inside the item: only the stored path changes.
            let inside = fs::canonicalize(&package.source)?
                .strip_prefix(fs::canonicalize(&package.destination)?)?
                .to_string_lossy()
                .into_owned();
            Some(inside)
        };
    }
    // Accepted items are stored relative to their folder, as upstream converts them.
    package.info.is_absolute_path = false;
    JsonStorage::store(package.folder.join("LivelyInfo.json"), &package.info)?;
    check(cancel)?;
    Ok(package)
}

/// Files moved into a live item, so a failure can take every one of them back.
#[derive(Default)]
struct Installed(Vec<(PathBuf, Option<PathBuf>)>);
impl Installed {
    /// Move the staged tree into `target`, merging directories and keeping replaced files.
    fn merge(&mut self, staged: &Path, target: &Path, backup: &Path) -> anyhow::Result<()> {
        for entry in fs::read_dir(staged)? {
            let entry = entry?;
            let name = entry.file_name();
            let from = entry.path();
            let to = target.join(&name);
            if entry.file_type()?.is_dir() && to.is_dir() {
                self.merge(&from, &to, &backup.join(&name))?;
                continue;
            }
            let kept = if to.exists() {
                fs::create_dir_all(backup)?;
                let kept = backup.join(&name);
                fs::rename(&to, &kept)?;
                Some(kept)
            } else {
                None
            };
            // Recorded before the move, so the replaced file returns if the move fails.
            self.0.push((to.clone(), kept));
            fs::rename(&from, &to)?;
        }
        Ok(())
    }
    fn undo(self) {
        for (target, kept) in self.0.into_iter().rev() {
            let removed = if target.is_dir() {
                fs::remove_dir_all(&target)
            } else {
                fs::remove_file(&target)
            };
            if let Err(error) = removed
                && error.kind() != std::io::ErrorKind::NotFound
            {
                tracing::error!(%error, path = %target.display(), "rollback: cannot remove");
            }
            if let Some(kept) = kept
                && let Err(error) = fs::rename(&kept, &target)
            {
                tracing::error!(%error, path = %target.display(), "rollback: cannot restore");
            }
        }
    }
    fn contains(&self, path: &Path) -> bool {
        self.0.iter().any(|(target, _)| target == path)
    }
}

fn publish(package: &Package) -> anyhow::Result<()> {
    let Some(original) = package.original.as_ref() else {
        anyhow::ensure!(
            !package.destination.exists(),
            "wallpaper destination already exists"
        );
        // Staging and destination are below the same parent: publication is one directory rename.
        fs::rename(&package.folder, &package.destination)?;
        return Ok(());
    };
    let metadata = package.destination.join("LivelyInfo.json");
    anyhow::ensure!(
        fs::read(&metadata)? == *original,
        "metadata changed while the preview was open"
    );
    let old: LivelyInfoModel = lively_models::from_slice(original)?;
    // The staged metadata is written last and atomically; everything else moves first.
    fs::remove_file(package.folder.join("LivelyInfo.json"))?;
    let mut installed = Installed::default();
    let result = installed
        .merge(
            &package.folder,
            &package.destination,
            &package.stage.0.join("replaced"),
        )
        .and_then(|()| Ok(JsonStorage::store(&metadata, &package.info)?));
    if let Err(error) = result {
        installed.undo();
        return Err(error);
    }
    let kept = package
        .info
        .file_name
        .as_ref()
        .map(|name| package.destination.join(name));
    for name in [old.thumbnail, old.preview].into_iter().flatten() {
        if let Some(name) = Path::new(&name).file_name() {
            let path = package.destination.join(name);
            if path != Path::new(&package.source)
                && Some(&path) != kept.as_ref()
                && name != "LivelyInfo.json"
                && !installed.contains(&path)
            {
                let _ = fs::remove_file(path);
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    fn cancellation() -> AtomicBool {
        AtomicBool::new(false)
    }
    #[test]
    fn drive_and_share_root_projects_are_rejected_before_staging() {
        let temp = tempfile::tempdir().unwrap();
        let paths = CommonPaths::new(temp.path(), temp.path().join("temp"));
        let library = temp.path().join("Library");
        for source in [r"C:\index.html", r"\\server\share\index.html"] {
            let result = prepare(
                &paths,
                &library,
                "root",
                Some((source.into(), WallpaperType::web, String::new())),
                None,
                &cancellation(),
            );
            assert!(result.err().unwrap().to_string().contains("root"));
        }
        assert!(!library.exists());
    }
    fn jpeg(path: &Path) {
        image::RgbImage::from_pixel(8, 6, image::Rgb([180, 40, 20]))
            .save(path)
            .unwrap();
    }
    fn imported(root: &Path) -> Package {
        let source = root.join("sample.mp4");
        fs::write(&source, "media fixture").unwrap();
        let paths = CommonPaths::new(root, root.join("temp"));
        prepare(
            &paths,
            &root.join("Library"),
            "test",
            Some((
                source.to_string_lossy().into_owned(),
                WallpaperType::video,
                String::new(),
            )),
            None,
            &cancellation(),
        )
        .unwrap()
    }
    fn edited(root: &Path) -> Package {
        let folder = root.join("Library/wallpapers/existing");
        fs::create_dir_all(&folder).unwrap();
        fs::write(folder.join("media.mp4"), "original media").unwrap();
        fs::write(folder.join("old.jpg"), "old capture").unwrap();
        fs::write(folder.join("LivelyInfo.json"), br#"{"Type":7,"FileName":"media.mp4","Title":"Original","Thumbnail":"old.jpg","Future":{"keep":true}}"#).unwrap();
        let paths = CommonPaths::new(root, root.join("temp"));
        prepare(
            &paths,
            &root.join("Library"),
            "edit",
            None,
            Some(folder),
            &cancellation(),
        )
        .unwrap()
    }
    #[test]
    fn create_is_private_until_atomic_accept_and_copies_source() {
        let temp = tempfile::tempdir().unwrap();
        let mut package = imported(temp.path());
        assert!(!package.destination.exists());
        let stage = package.stage.0.clone();
        jpeg(&stage.join("capture-0.jpg"));
        package.info.title = Some("Accepted".into());
        let package = finalize(package, false, &[], &cancellation()).unwrap();
        assert!(!package.destination.exists());
        publish(&package).unwrap();
        let saved: LivelyInfoModel =
            JsonStorage::load(package.destination.join("LivelyInfo.json")).unwrap();
        assert_eq!(saved.title.as_deref(), Some("Accepted"));
        assert!(!saved.is_absolute_path);
        assert_eq!(
            fs::read(package.destination.join("sample.mp4")).unwrap(),
            b"media fixture"
        );
        assert!(image::open(package.destination.join(saved.thumbnail.unwrap())).is_ok());
        let destination = package.destination.clone();
        drop(package);
        assert!(!stage.exists());
        assert!(destination.join("LivelyInfo.json").is_file());
    }
    #[test]
    // FIRST-26: upstream reads a LivelyInfo.json with a UTF-8 byte order mark; Edit does
    // too, at the open, the file name merge and the publication, and the conflict check
    // still compares the bytes as they were read.
    fn edit_accepts_metadata_with_a_byte_order_mark() {
        let temp = tempfile::tempdir().unwrap();
        let folder = temp.path().join("Library/wallpapers/existing");
        fs::create_dir_all(&folder).unwrap();
        fs::write(folder.join("media.mp4"), "original media").unwrap();
        fs::write(folder.join("old.jpg"), "old capture").unwrap();
        let mut bytes = vec![0xef, 0xbb, 0xbf];
        bytes.extend_from_slice(br#"{"Type":7,"FileName":"media.mp4","Title":"Original","Thumbnail":"old.jpg","Future":{"keep":true}}"#);
        fs::write(folder.join("LivelyInfo.json"), &bytes).unwrap();
        let paths = CommonPaths::new(temp.path(), temp.path().join("temp"));
        let mut package = prepare(
            &paths,
            &temp.path().join("Library"),
            "edit",
            None,
            Some(folder),
            &cancellation(),
        )
        .unwrap();
        assert_eq!(package.original.as_deref(), Some(bytes.as_slice()));
        jpeg(&package.stage.0.join("capture-0.jpg"));
        package.info.title = Some("Changed".into());
        let package = finalize(package, false, &[], &cancellation()).unwrap();
        publish(&package).unwrap();
        let saved: Value = JsonStorage::load(package.destination.join("LivelyInfo.json")).unwrap();
        assert_eq!(saved["Future"]["keep"], true);
        assert_eq!(saved["FileName"], "media.mp4");
        assert_eq!(saved["Title"], "Changed");
    }
    #[test]
    fn cancellation_removes_only_owned_stage() {
        let temp = tempfile::tempdir().unwrap();
        let package = edited(temp.path());
        let original = fs::read(package.destination.join("LivelyInfo.json")).unwrap();
        let stage = package.stage.0.clone();
        let destination = package.destination.clone();
        let cancelled = AtomicBool::new(true);
        assert!(finalize(package, false, &[], &cancelled).is_err());
        assert!(!stage.exists());
        assert_eq!(
            fs::read(destination.join("LivelyInfo.json")).unwrap(),
            original
        );
        assert_eq!(
            fs::read(destination.join("old.jpg")).unwrap(),
            b"old capture"
        );
    }
    #[test]
    fn edit_preserves_unknown_fields_and_source_and_replaces_captures_after_success() {
        let temp = tempfile::tempdir().unwrap();
        let mut package = edited(temp.path());
        jpeg(&package.stage.0.join("capture-0.jpg"));
        package.info.title = Some("Changed".into());
        let package = finalize(package, false, &[], &cancellation()).unwrap();
        publish(&package).unwrap();
        let saved: Value = JsonStorage::load(package.destination.join("LivelyInfo.json")).unwrap();
        assert_eq!(saved["Future"]["keep"], true);
        assert_eq!(saved["FileName"], "media.mp4");
        assert_eq!(saved["Title"], "Changed");
        assert!(!package.destination.join("old.jpg").exists());
    }
    #[test]
    fn concurrent_metadata_change_prevents_publication() {
        let temp = tempfile::tempdir().unwrap();
        let package = edited(temp.path());
        jpeg(&package.stage.0.join("capture-0.jpg"));
        let package = finalize(package, false, &[], &cancellation()).unwrap();
        let path = package.destination.join("LivelyInfo.json");
        fs::write(&path, "user changed metadata").unwrap();
        assert!(
            publish(&package)
                .unwrap_err()
                .to_string()
                .contains("changed")
        );
        assert_eq!(fs::read_to_string(path).unwrap(), "user changed metadata");
        assert!(package.destination.join("old.jpg").is_file());
        assert!(
            !package
                .destination
                .join(package.info.thumbnail.as_ref().unwrap())
                .exists()
        );
    }
    #[test]
    fn metadata_replace_failure_rolls_back_new_captures() {
        use std::os::windows::fs::OpenOptionsExt;
        let temp = tempfile::tempdir().unwrap();
        let package = edited(temp.path());
        jpeg(&package.stage.0.join("capture-0.jpg"));
        let package = finalize(package, false, &[], &cancellation()).unwrap();
        let path = package.destination.join("LivelyInfo.json");
        // Permit readers while refusing replacement/deletion of the original metadata.
        let _lock = fs::OpenOptions::new()
            .read(true)
            .share_mode(1)
            .open(&path)
            .unwrap();
        assert!(publish(&package).is_err());
        assert_eq!(fs::read(path).unwrap(), *package.original.as_ref().unwrap());
        assert!(package.destination.join("old.jpg").is_file());
        assert!(
            !package
                .destination
                .join(package.info.thumbnail.as_ref().unwrap())
                .exists()
        );
    }
    /// An item that still points at a file outside the library.
    fn absolute(root: &Path, kind: i32) -> Package {
        let source = root.join("outside");
        fs::create_dir_all(source.join("assets")).unwrap();
        fs::write(source.join("main.mp4"), "media").unwrap();
        fs::write(source.join("assets/extra.txt"), "extra").unwrap();
        let folder = root.join("Library/wallpapers/linked");
        fs::create_dir_all(folder.join("assets")).unwrap();
        fs::write(folder.join("assets/extra.txt"), "earlier").unwrap();
        fs::write(folder.join("old.jpg"), "old capture").unwrap();
        fs::write(
            folder.join("LivelyInfo.json"),
            serde_json::to_vec(&json!({"Type":kind,"FileName":source.join("main.mp4"),
                "IsAbsolutePath":true,"Thumbnail":"old.jpg"}))
            .unwrap(),
        )
        .unwrap();
        let paths = CommonPaths::new(root, root.join("temp"));
        let package = prepare(
            &paths,
            &root.join("Library"),
            "linked",
            None,
            Some(folder),
            &cancellation(),
        )
        .unwrap();
        jpeg(&package.stage.0.join("capture-0.jpg"));
        finalize(package, false, &[], &cancellation()).unwrap()
    }
    #[test]
    fn editing_an_absolute_item_copies_its_source_into_the_library() {
        let temp = tempfile::tempdir().unwrap();
        let package = absolute(temp.path(), WallpaperType::video.0);
        assert!(package.project_source().is_none());
        publish(&package).unwrap();
        let saved: LivelyInfoModel =
            JsonStorage::load(package.destination.join("LivelyInfo.json")).unwrap();
        assert!(!saved.is_absolute_path);
        assert_eq!(saved.file_name.as_deref(), Some("main.mp4"));
        assert_eq!(
            fs::read(package.destination.join("main.mp4")).unwrap(),
            b"media"
        );
        assert!(!package.destination.join("old.jpg").exists());
        assert_eq!(
            fs::read(package.destination.join("assets/extra.txt")).unwrap(),
            b"earlier",
            "a media item copies only its file"
        );
    }
    #[test]
    fn failed_project_conversion_restores_the_item() {
        use std::os::windows::fs::OpenOptionsExt;
        let temp = tempfile::tempdir().unwrap();
        let package = absolute(temp.path(), WallpaperType::web.0);
        assert!(package.project_source().is_some(), "needs confirmation");
        let path = package.destination.join("LivelyInfo.json");
        let _lock = fs::OpenOptions::new()
            .read(true)
            .share_mode(1)
            .open(&path)
            .unwrap();
        assert!(publish(&package).is_err());
        assert_eq!(
            fs::read(&path).unwrap(),
            *package.original.as_ref().unwrap()
        );
        assert!(!package.destination.join("main.mp4").exists());
        assert_eq!(
            fs::read(package.destination.join("assets/extra.txt")).unwrap(),
            b"earlier"
        );
        assert!(package.destination.join("old.jpg").is_file());
    }
    #[test]
    fn partial_capture_never_publishes_and_gif_has_sixty_real_frames() {
        use image::AnimationDecoder;
        let temp = tempfile::tempdir().unwrap();
        let package = imported(temp.path());
        let destination = package.destination.clone();
        jpeg(&package.stage.0.join("capture-0.jpg"));
        assert!(finalize(package, true, &[], &cancellation()).is_err());
        assert!(!destination.exists());
        let package = imported(temp.path());
        for n in 0..60 {
            jpeg(&package.stage.0.join(format!("capture-{n}.jpg")));
        }
        let package = finalize(package, true, &[], &cancellation()).unwrap();
        let gif = package.folder.join(package.info.preview.as_ref().unwrap());
        let decoder = image::codecs::gif::GifDecoder::new(std::io::BufReader::new(
            fs::File::open(gif).unwrap(),
        ))
        .unwrap();
        let frames = decoder.into_frames().collect_frames().unwrap();
        assert_eq!(frames.len(), 60);
        assert_eq!(frames[0].buffer().dimensions(), (8, 6));
        assert_eq!(frames[0].delay().numer_denom_ms(), (30, 1)); // GIF has 10 ms resolution.
    }
    #[test]
    fn png_receipt_in_jpeg_path_is_sniffed_and_gif_uses_actual_intervals() {
        use image::AnimationDecoder;
        let temp = tempfile::tempdir().unwrap();
        let package = imported(temp.path());
        for index in 0..60 {
            image::RgbImage::from_pixel(8, 6, image::Rgb([0, 190, 30]))
                .save_with_format(
                    package.stage.0.join(format!("capture-{index}.jpg")),
                    image::ImageFormat::Png,
                )
                .unwrap();
        }
        let package = finalize(package, true, &[120; 59], &cancellation()).unwrap();
        let file =
            fs::File::open(package.folder.join(package.info.preview.as_ref().unwrap())).unwrap();
        let decoder = image::codecs::gif::GifDecoder::new(std::io::BufReader::new(file)).unwrap();
        let frames = decoder.into_frames().collect_frames().unwrap();
        assert_eq!(frames.len(), 60);
        assert!(
            frames
                .iter()
                .all(|frame| frame.delay().numer_denom_ms() == (120, 1))
        );
        assert!(
            captured(
                &package
                    .folder
                    .join(package.info.thumbnail.as_ref().unwrap())
            )
            .is_ok()
        );
    }
    fn staged(root: &Path, source: &str, kind: WallpaperType, token: &str) -> Package {
        let paths = CommonPaths::new(root, root.join("temp"));
        let package = prepare(
            &paths,
            &root.join("Library"),
            token,
            Some((source.into(), kind, String::new())),
            None,
            &cancellation(),
        )
        .unwrap();
        jpeg(&package.stage.0.join("capture-0.jpg"));
        package
    }
    fn names(folder: &Path) -> Vec<String> {
        let mut names: Vec<_> = fs::read_dir(folder)
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        names.sort();
        names
    }
    #[test]
    // LIB-26, LIB-37: a link copies nothing and keeps its address; a web project copies its
    // whole folder; the staged package names the file absolutely until it is accepted.
    fn what_an_item_copies_depends_on_its_kind() {
        let temp = tempfile::tempdir().unwrap();
        let site = temp.path().join("site");
        fs::create_dir_all(site.join("css")).unwrap();
        fs::write(site.join("index.html"), "<html></html>").unwrap();
        fs::write(site.join("css/style.css"), "body{}").unwrap();
        fs::write(site.join("data.txt"), "data").unwrap();
        let index = site.join("index.html").to_string_lossy().into_owned();
        let package = staged(temp.path(), &index, WallpaperType::web, "web");
        let staged_info: Value = JsonStorage::load(package.folder.join("LivelyInfo.json")).unwrap();
        assert_eq!(staged_info["IsAbsolutePath"], true);
        assert!(
            staged_info["FileName"]
                .as_str()
                .unwrap()
                .ends_with("index.html")
        );
        assert_eq!(staged_info["Title"], "index");
        let package = finalize(package, false, &[], &cancellation()).unwrap();
        publish(&package).unwrap();
        let kept = names(&package.destination);
        assert_eq!(kept.iter().filter(|n| n.ends_with(".jpg")).count(), 1);
        for name in ["LivelyInfo.json", "css", "data.txt", "index.html"] {
            assert!(kept.contains(&name.to_owned()), "{kept:?}");
        }
        assert!(package.destination.join("css/style.css").is_file());
        let saved: Value = JsonStorage::load(package.destination.join("LivelyInfo.json")).unwrap();
        assert_eq!(
            (&saved["FileName"], &saved["IsAbsolutePath"]),
            (&json!("index.html"), &json!(false))
        );

        let address = "https://example.com/watch/clip";
        let package = staged(temp.path(), address, WallpaperType::url, "link");
        let staged_info: Value = JsonStorage::load(package.folder.join("LivelyInfo.json")).unwrap();
        assert_eq!(staged_info["Contact"], address);
        assert_eq!(staged_info["Title"], "clip");
        let package = finalize(package, false, &[], &cancellation()).unwrap();
        publish(&package).unwrap();
        let kept = names(&package.destination);
        assert_eq!(kept.len(), 2, "{kept:?}");
        assert!(kept.contains(&"LivelyInfo.json".to_owned()));
        let saved: Value = JsonStorage::load(package.destination.join("LivelyInfo.json")).unwrap();
        assert_eq!(saved["FileName"], address);
        assert_eq!(saved["Contact"], address);
    }
    #[test]
    // LIB-37: accepting an application project copies all its files and uses relative paths.
    fn accepting_program_copies_the_whole_project() {
        let temp = tempfile::tempdir().unwrap();
        let project = temp.path().join("program");
        fs::create_dir_all(project.join("assets/textures")).unwrap();
        let files = [
            ("wallpaper.exe", b"stand-in executable".as_slice()),
            ("config.ini", b"asset=assets/textures/frame.bin"),
            ("assets/textures/frame.bin", b"image data"),
        ];
        for (name, contents) in files {
            fs::write(project.join(name), contents).unwrap();
        }
        let source = project.join("wallpaper.exe");
        let package = staged(
            temp.path(),
            &source.to_string_lossy(),
            WallpaperType::app,
            "app",
        );
        let package = finalize(package, false, &[], &cancellation()).unwrap();
        publish(&package).unwrap();

        for (name, contents) in files {
            assert_eq!(
                fs::read(package.destination.join(name)).unwrap(),
                contents,
                "{name}"
            );
        }
        let saved: LivelyInfoModel =
            JsonStorage::load(package.destination.join("LivelyInfo.json")).unwrap();
        assert_eq!(saved.kind, WallpaperType::app);
        assert!(!saved.is_absolute_path);
        assert_eq!(saved.file_name.as_deref(), Some("wallpaper.exe"));
        let thumbnail = Path::new(saved.thumbnail.as_deref().unwrap());
        assert!(thumbnail.is_relative());
        assert!(package.destination.join(thumbnail).is_file());
    }
    #[test]
    // LIB-25: a project folder that already holds a LivelyInfo.json is not packaged again.
    fn a_packaged_project_is_refused() {
        let temp = tempfile::tempdir().unwrap();
        let site = temp.path().join("done");
        fs::create_dir_all(&site).unwrap();
        fs::write(site.join("index.html"), "<html></html>").unwrap();
        fs::write(
            site.join("LivelyInfo.json"),
            r#"{"Type":1,"FileName":"index.html"}"#,
        )
        .unwrap();
        let paths = CommonPaths::new(temp.path(), temp.path().join("temp"));
        let error = prepare(
            &paths,
            &temp.path().join("Library"),
            "again",
            Some((
                site.join("index.html").to_string_lossy().into_owned(),
                WallpaperType::web,
                String::new(),
            )),
            None,
            &cancellation(),
        )
        .err()
        .unwrap();
        assert!(error.to_string().contains("already packaged"), "{error}");
        assert!(
            !temp
                .path()
                .join("Library/SaveData/wptmp")
                .join("again")
                .exists()
        );
    }
}
