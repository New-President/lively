//! The gallery pages' logic (GAL-06, 09..12, 14..20): one actor thread with its own
//! runtime owns the `lively-gallery` client, so no request ever waits behind the
//! settings worker and nothing blocks the window.
//!
//! The window sends [`Command`]s through [`Gallery`]; everything the pages show
//! comes back as [`Update`]s, so there is no polling. Upstream sources:
//! `GalleryViewModel`, `GalleryLoginViewModel`, `ManageAccountViewModel`,
//! `GallerySubscriptionViewModel`, `RestoreWallpaperViewModel`,
//! `LibraryViewModel.AddWallpaperGallery`.
use lively_gallery::{
    AuthProvider, DiskCache, Downloads, FileTokenStore, GalleryClient, GalleryConfig, GalleryError,
    GalleryEvent, GalleryPager, InstallDirs, WallpaperDto, missing_subscriptions, progress_text,
};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;
use tokio::sync::mpsc;
use tokio_util::sync::CancellationToken;

/// What the library holds of one gallery wallpaper.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Held {
    /// In the library and ready to set.
    pub ready: bool,
    pub downloading: bool,
}

/// The library as the gallery sees it: gallery id to state. The window keeps it
/// up to date whenever the library changes.
#[derive(Clone, Default)]
pub struct LibraryView(Arc<Mutex<HashMap<String, Held>>>);

impl LibraryView {
    pub fn set(&self, items: impl IntoIterator<Item = (String, Held)>) {
        *self.0.lock().unwrap_or_else(PoisonError::into_inner) = items.into_iter().collect();
    }

    pub fn get(&self, id: &str) -> Option<Held> {
        self.0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get(id)
            .copied()
    }

    /// Whether the id is in the library (a placeholder does not count as ready).
    pub fn contains(&self, id: &str) -> bool {
        self.get(id).is_some()
    }
}

pub type OpenBrowser = Arc<dyn Fn(&str) + Send + Sync>;

/// Everything the gallery needs from the application.
#[derive(Clone)]
pub struct Setup {
    pub config: GalleryConfig,
    pub tokens_path: PathBuf,
    pub cache_dir: PathBuf,
    /// Holds the temporary `<id>.zip` of a download.
    pub temp_dir: PathBuf,
    /// The pause between signing in and the restore dialog (3.5 s upstream).
    pub restore_delay: Duration,
    pub open_browser: OpenBrowser,
    pub library: LibraryView,
}

/// A wallpaper of the collection, the subscriptions or the restore dialog.
#[derive(Clone, Debug, PartialEq)]
pub struct Tile {
    pub id: String,
    pub title: String,
    pub author: String,
    pub description: String,
    pub installed: bool,
    pub downloading: bool,
}

impl Tile {
    fn new(dto: &WallpaperDto, installed: bool, downloading: bool) -> Self {
        Self {
            id: dto.id.clone(),
            title: dto.title.clone(),
            author: dto
                .author
                .as_ref()
                .map(|author| author.display_name.clone())
                .unwrap_or_default(),
            description: dto.description.clone().unwrap_or_default(),
            installed,
            downloading,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Session {
    SignedOut,
    SignedIn { name: String },
}

#[derive(Clone, Debug, PartialEq)]
pub enum Update {
    Session(Session),
    SignInFailed(String),
    /// New pages of the collection; `reset` starts the list again.
    Collection {
        reset: bool,
        tiles: Vec<Tile>,
        count: usize,
        finished: bool,
    },
    CollectionFailed(String),
    /// A picture was cached (`id` is a wallpaper id; the empty string is the avatar).
    Picture {
        id: String,
        path: PathBuf,
    },
    Subscriptions(Vec<Tile>),
    /// Some subscription changed on the server; read the page again.
    SubscriptionsChanged,
    RestoreOffer(Vec<Tile>),
    Download {
        id: String,
        text: String,
        percent: u8,
    },
    Installed {
        id: String,
        folder: PathBuf,
    },
    DownloadFailed {
        id: String,
        cancelled: bool,
        error: String,
    },
    AccountDeleteFailed(String),
    UploadDone,
    UploadFailed(String),
}

#[derive(Debug)]
pub enum Command {
    /// Restore the stored session (GAL-06).
    Start,
    SignIn(AuthProvider),
    CancelSignIn,
    SignOut,
    DeleteAccount,
    /// The first page again, after signing in.
    ResetCollection,
    LoadNext,
    Subscriptions,
    /// `wallpaper_dir` is the library's folder at the time of the request.
    Download {
        id: String,
        wallpaper_dir: PathBuf,
    },
    CancelDownload {
        id: String,
    },
    CancelAllDownloads,
    /// A wallpaper was deleted from the library (`from_library`) or from the
    /// subscriptions page.
    Deleted {
        id: String,
        from_library: bool,
    },
    /// Unsubscribe something that is not in the library.
    Unsubscribe {
        id: String,
    },
    Upload {
        zip: PathBuf,
    },
    Shutdown,
}

/// The handle of the gallery actor.
pub struct Gallery {
    commands: mpsc::UnboundedSender<Command>,
    thread: Option<std::thread::JoinHandle<()>>,
    login_enabled: bool,
    uploads: Arc<std::sync::atomic::AtomicBool>,
}

impl Gallery {
    pub fn start(
        setup: Setup,
        updates: Arc<dyn Fn(Update) + Send + Sync>,
    ) -> Result<Self, GalleryError> {
        let tokens = Arc::new(FileTokenStore::new(&setup.tokens_path));
        let client = GalleryClient::new(setup.config.clone(), tokens)?;
        let cache = DiskCache::new(&setup.cache_dir)?;
        let (commands, receiver) = mpsc::unbounded_channel();
        let login_enabled = setup.config.login_enabled;
        let uploads = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let actor = Actor {
            client,
            cache,
            downloads: Arc::new(Downloads::new()),
            pager: Arc::new(tokio::sync::Mutex::new(GalleryPager::new())),
            setup,
            updates,
            sign_in: Arc::new(Mutex::new(None)),
            uploads: uploads.clone(),
        };
        let thread = std::thread::Builder::new()
            .name("lively-ui-gallery".into())
            .spawn(move || actor.run(receiver))
            .map_err(|error| GalleryError::Io(Arc::new(error)))?;
        Ok(Self {
            commands,
            thread: Some(thread),
            login_enabled,
            uploads,
        })
    }

    pub fn send(&self, command: Command) {
        // The actor ends only on `Shutdown`, after which nothing is sent.
        let _ = self.commands.send(command);
    }

    /// Whether sign-in is offered at all: debug builds only, as upstream.
    pub fn login_enabled(&self) -> bool {
        self.login_enabled
    }

    /// `ShareWallpaperViewModel.IsUploadEnabled`: debug builds, signed in.
    pub fn can_upload(&self) -> bool {
        self.uploads.load(std::sync::atomic::Ordering::Relaxed)
    }
}

impl Drop for Gallery {
    fn drop(&mut self) {
        let _ = self.commands.send(Command::Shutdown);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

struct Actor {
    client: GalleryClient,
    cache: DiskCache,
    downloads: Arc<Downloads>,
    pager: Arc<tokio::sync::Mutex<GalleryPager>>,
    setup: Setup,
    updates: Arc<dyn Fn(Update) + Send + Sync>,
    sign_in: Arc<Mutex<Option<CancellationToken>>>,
    uploads: Arc<std::sync::atomic::AtomicBool>,
}

impl Actor {
    fn run(self, mut receiver: mpsc::UnboundedReceiver<Command>) {
        let Ok(runtime) = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
        else {
            return;
        };
        let local = tokio::task::LocalSet::new();
        let this = Arc::new(self);
        local.block_on(&runtime, async {
            // Session and account changes made anywhere arrive as events.
            let events = this.clone();
            let mut stream = this.client.subscribe_events();
            tokio::task::spawn_local(async move {
                use tokio::sync::broadcast::error::RecvError;
                loop {
                    match stream.recv().await {
                        Ok(event) => events.event(event),
                        Err(RecvError::Lagged(_)) => {}
                        Err(RecvError::Closed) => break,
                    }
                }
            });
            while let Some(command) = receiver.recv().await {
                if matches!(command, Command::Shutdown) {
                    this.downloads.cancel_all();
                    break;
                }
                let task = this.clone();
                tokio::task::spawn_local(async move { task.handle(command).await });
            }
        });
    }

    fn emit(&self, update: Update) {
        (self.updates)(update);
    }

    fn event(self: &Arc<Self>, event: GalleryEvent) {
        match event {
            GalleryEvent::LoggedIn => {
                let actor = self.clone();
                tokio::task::spawn_local(async move { actor.signed_in().await });
            }
            GalleryEvent::LoggedOut => {
                self.uploads
                    .store(false, std::sync::atomic::Ordering::Relaxed);
                self.emit(Update::Session(Session::SignedOut));
            }
            GalleryEvent::WallpaperSubscribed(_) | GalleryEvent::WallpaperUnsubscribed(_) => {
                self.emit(Update::SubscriptionsChanged);
            }
        }
    }

    /// The session changed to signed in: show the name, then the avatar.
    async fn signed_in(self: &Arc<Self>) {
        self.uploads.store(
            self.client.can_upload(),
            std::sync::atomic::Ordering::Relaxed,
        );
        let Some(user) = self.client.current_user() else {
            return;
        };
        self.emit(Update::Session(Session::SignedIn {
            name: user.display_name.clone(),
        }));
        if let Some(avatar) = user.avatar_url.filter(|url| !url.is_empty()) {
            self.picture(String::new(), avatar).await;
        }
    }

    async fn picture(&self, id: String, url: String) {
        match self.cache.get_file(&url).await {
            Ok(path) => self.emit(Update::Picture { id, path }),
            Err(error) => tracing::warn!("cannot load the gallery picture {url}: {error}"),
        }
    }

    fn pictures(self: &Arc<Self>, tiles: &[(String, Option<String>)]) {
        for (id, url) in tiles {
            if let Some(url) = url {
                let actor = self.clone();
                let (id, url) = (id.clone(), url.clone());
                tokio::task::spawn_local(async move { actor.picture(id, url).await });
            }
        }
    }

    async fn handle(self: Arc<Self>, command: Command) {
        match command {
            Command::Start => {
                self.client.restore_session().await;
            }
            Command::SignIn(provider) => self.sign_in(provider).await,
            Command::CancelSignIn => {
                if let Some(token) = self
                    .sign_in
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .take()
                {
                    token.cancel();
                }
            }
            Command::SignOut => {
                if let Err(error) = self.client.logout().await {
                    tracing::error!("cannot sign out of the gallery: {error}");
                }
            }
            Command::DeleteAccount => {
                if let Err(error) = self.client.delete_account().await {
                    self.emit(Update::AccountDeleteFailed(error.to_string()));
                }
            }
            Command::ResetCollection => {
                self.pager.lock().await.reset();
                self.load(true).await;
            }
            Command::LoadNext => self.load(false).await,
            Command::Subscriptions => self.subscriptions().await,
            Command::Download { id, wallpaper_dir } => self.download(id, wallpaper_dir).await,
            Command::CancelDownload { id } => {
                self.downloads.cancel(&id);
            }
            Command::CancelAllDownloads => self.downloads.cancel_all(),
            Command::Deleted { id, from_library } => {
                self.client.unsubscribe_deleted(&id, from_library).await;
            }
            Command::Unsubscribe { id } => {
                if let Err(error) = self.client.unsubscribe_from_wallpaper(&id).await {
                    tracing::error!("Failed to unsubscribe wallpaper: {error}");
                }
            }
            Command::Upload { zip } => {
                if !self.client.can_upload() {
                    self.emit(Update::UploadFailed("Upload is not available".into()));
                    return;
                }
                match self.client.upload_and_remove(&zip).await {
                    Ok(_) => self.emit(Update::UploadDone),
                    Err(error) => self.emit(Update::UploadFailed(error.to_string())),
                }
            }
            Command::Shutdown => {}
        }
    }

    /// `GalleryLoginViewModel.Authenticate`.
    async fn sign_in(self: &Arc<Self>, provider: AuthProvider) {
        if !self.setup.config.login_enabled {
            self.emit(Update::SignInFailed(
                "Signing in is not available in this build".into(),
            ));
            return;
        }
        if self.client.is_logged_in() {
            return;
        }
        let cancel = CancellationToken::new();
        *self.sign_in.lock().unwrap_or_else(PoisonError::into_inner) = Some(cancel.clone());
        let open = self.setup.open_browser.clone();
        let result = async {
            let code = self
                .client
                .request_code(provider, move |url| open(url), &cancel)
                .await?;
            self.client.authenticate(provider, &code).await
        }
        .await;
        self.sign_in
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take();
        match result {
            Err(GalleryError::Cancelled) => {}
            Err(error) => self.emit(Update::SignInFailed(error.to_string())),
            Ok(_) => {
                // Offer the missing subscriptions every time the user signs in.
                tokio::time::sleep(self.setup.restore_delay).await;
                if !self.client.is_logged_in() {
                    return;
                }
                let library = self.setup.library.clone();
                match missing_subscriptions(&self.client, move |id| library.contains(id)).await {
                    Ok(missing) if !missing.is_empty() => {
                        let urls: Vec<_> = missing
                            .iter()
                            .map(|dto| {
                                (
                                    dto.id.clone(),
                                    dto.preview.clone().or_else(|| dto.thumbnail.clone()),
                                )
                            })
                            .collect();
                        self.emit(Update::RestoreOffer(
                            missing
                                .iter()
                                .map(|dto| Tile::new(dto, false, false))
                                .collect(),
                        ));
                        self.pictures(&urls);
                    }
                    Ok(_) => {}
                    Err(error) => tracing::error!("cannot list the subscriptions: {error}"),
                }
            }
        }
    }

    async fn load(self: &Arc<Self>, reset: bool) {
        let mut pager = self.pager.lock().await;
        if !pager.has_more() {
            return;
        }
        let library = self.setup.library.clone();
        let result = pager
            .load_next(&self.client, move |id| {
                library.get(id).is_some_and(|held| held.ready)
            })
            .await;
        let (count, finished) = (pager.count(), !pager.has_more());
        drop(pager);
        match result {
            Ok(items) => {
                let urls: Vec<_> = items
                    .iter()
                    .map(|item| (item.dto.id.clone(), item.image_url().map(str::to_owned)))
                    .collect();
                let downloading = |id: &str| self.downloads.is_downloading(id);
                self.emit(Update::Collection {
                    reset,
                    tiles: items
                        .iter()
                        .map(|item| Tile::new(&item.dto, item.installed, downloading(&item.dto.id)))
                        .collect(),
                    count,
                    finished,
                });
                self.pictures(&urls);
            }
            Err(error) => self.emit(Update::CollectionFailed(error.to_string())),
        }
    }

    async fn subscriptions(self: &Arc<Self>) {
        let library = self.setup.library.clone();
        match self
            .client
            .subscription_items(move |id| {
                library.get(id).map(|held| (held.ready, held.downloading))
            })
            .await
        {
            Ok(items) => {
                let urls: Vec<_> = items
                    .iter()
                    .map(|item| {
                        (
                            item.dto.id.clone(),
                            item.dto
                                .preview
                                .clone()
                                .or_else(|| item.dto.thumbnail.clone()),
                        )
                    })
                    .collect();
                self.emit(Update::Subscriptions(
                    items
                        .iter()
                        .map(|item| Tile::new(&item.dto, item.installed, item.downloading))
                        .collect(),
                ));
                self.pictures(&urls);
            }
            Err(error) => tracing::error!("cannot list the subscriptions: {error}"),
        }
    }

    /// `LibraryViewModel.AddWallpaperGallery`.
    async fn download(self: &Arc<Self>, id: String, wallpaper_dir: PathBuf) {
        let dirs = InstallDirs {
            temp_dir: self.setup.temp_dir.clone(),
            wallpaper_dir,
        };
        let updates = self.updates.clone();
        let progress_id = id.clone();
        let result = self
            .downloads
            .install(&self.client, &id, &dirs, move |progress| {
                updates(Update::Download {
                    id: progress_id.clone(),
                    text: progress_text(&progress),
                    percent: progress.percent,
                });
            })
            .await;
        match result {
            Ok(installed) => self.emit(Update::Installed {
                id,
                folder: installed.folder,
            }),
            Err(error) => self.emit(Update::DownloadFailed {
                id,
                cancelled: matches!(error, GalleryError::Cancelled),
                error: error.to_string(),
            }),
        }
    }
}
