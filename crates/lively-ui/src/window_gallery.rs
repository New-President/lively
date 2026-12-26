// The gallery page of the window (GAL-01, 06, 09..12, 14..19). Included by the
// window binary. The logic is `lively_ui::gallery`; this file turns its updates
// into what the page shows and the page's actions into its commands.
use super::*;
use lively_gallery::AuthProvider;
use lively_ui::gallery as g;
use std::collections::{HashMap, HashSet};

#[derive(Default)]
pub struct GalleryState {
    handle: Option<g::Gallery>,
    library: g::LibraryView,
    /// Tests point the gallery at a mock server.
    pub config: Option<lively_gallery::GalleryConfig>,
    pub open_browser: Option<g::OpenBrowser>,
    pub restore_delay: Option<std::time::Duration>,
    view: String,
    signed_in: bool,
    name: String,
    message: String,
    busy: bool,
    interactive: bool,
    error: String,
    rows: Vec<g::Tile>,
    subscriptions: Vec<g::Tile>,
    restore: Vec<(g::Tile, bool)>,
    restore_open: bool,
    count: usize,
    finished: bool,
    loading: bool,
    confirm_delete: bool,
    pictures: HashMap<String, lively_ui::thumbnails::Thumbnail>,
    pub(super) progress: HashMap<String, (String, u8)>,
    pub(super) downloading: HashSet<String>,
    selected_download: Option<String>,
    pub(super) titles: HashMap<String, String>,
    last_library_refresh: Option<std::time::Instant>,
    /// Library folders that were deleted from the subscriptions page: those are not unsubscribed.
    keep_subscription: HashSet<String>,
}

fn config(state: &State) -> lively_gallery::GalleryConfig {
    state
        .gallery
        .config
        .clone()
        .unwrap_or_else(lively_gallery::GalleryConfig::upstream)
}

/// Start the actor when it is needed. False when it cannot be started.
fn ensure(app: &App) -> bool {
    let mut state = app.state();
    if state.gallery.handle.is_some() {
        return true;
    }
    let Ok(profile) = lively_common::Profile::resolve(app.data_root.as_deref()) else {
        return false;
    };
    let paths = profile.paths();
    let setup = g::Setup {
        config: config(&state),
        tokens_path: paths.tokens_path.clone(),
        cache_dir: lively_gallery::DiskCache::profile_dir(&profile),
        temp_dir: paths.temp_dir.clone(),
        restore_delay: state
            .gallery
            .restore_delay
            .unwrap_or(lively_gallery::RESTORE_DELAY),
        open_browser: state.gallery.open_browser.clone().unwrap_or_else(|| {
            Arc::new(|url: &str| {
                let _ = lively_ui::shell::open(url);
            })
        }),
        library: state.gallery.library.clone(),
    };
    let shared = Mutex::new(app.clone());
    let updates = Arc::new(move |update: g::Update| {
        let app = shared.lock().expect("gallery callback").clone();
        let window = app.window.clone();
        let _ = window.upgrade_in_event_loop(move |ui| apply(&app, &ui, update));
    });
    match g::Gallery::start(setup, updates) {
        Ok(handle) => {
            state.gallery.handle = Some(handle);
            true
        }
        Err(error) => {
            tracing::error!("cannot start the gallery: {error}");
            false
        }
    }
}

fn send(state: &State, command: g::Command) {
    if let Some(handle) = &state.gallery.handle {
        handle.send(command);
    }
}

/// At start: a stored session is restored quietly (GAL-06). Nothing starts when
/// there are no stored tokens.
pub fn start(app: &App) {
    if app.state().gallery.handle.is_some() {
        return;
    }
    let Ok(paths) = lively_ui::profile_paths(app.data_root.as_deref()) else {
        return;
    };
    if paths.tokens_path.is_file() && ensure(app) {
        send(&app.state(), g::Command::Start);
    }
}

/// The page was opened.
pub fn navigated(app: &App, ui: &MainWindow, page: &str) {
    if page != "Gallery" {
        return;
    }
    if app.state().gallery.handle.is_none() && !ensure(app) {
        render(ui, &app.state());
        return;
    }
    let mut state = app.state();
    if state.gallery.signed_in && state.gallery.rows.is_empty() && !state.gallery.loading {
        state.gallery.loading = true;
        send(&state, g::Command::ResetCollection);
    }
    render(ui, &state);
}

/// The library changed: the gallery needs to know what is installed.
pub fn library_changed(ui: &MainWindow, state: &State) {
    let held = state
        .library
        .entries
        .iter()
        .filter(|entry| !entry.gallery_id.is_empty())
        .map(|entry| {
            (
                entry.gallery_id.clone(),
                g::Held {
                    ready: true,
                    downloading: state.gallery.downloading.contains(&entry.gallery_id),
                },
            )
        });
    let placeholders = state.gallery.downloading.iter().map(|id| {
        (
            id.clone(),
            g::Held {
                ready: false,
                downloading: true,
            },
        )
    });
    state.gallery.library.set(held.chain(placeholders).fold(
        HashMap::new(),
        |mut all: HashMap<String, g::Held>, (id, held)| {
            all.entry(id).or_insert(held);
            all
        },
    ));
    if ui.get_page() == "Gallery" {
        render(ui, state);
    }
}

/// A library item was deleted. Deleting from the library also unsubscribes it;
/// deleting from the subscriptions page does not (GAL-18).
pub fn deleted(state: &mut State, folder: &str, gallery_id: &str) {
    let keep = state.gallery.keep_subscription.remove(folder);
    if !gallery_id.is_empty() {
        send(
            state,
            g::Command::Deleted {
                id: gallery_id.into(),
                from_library: !keep,
            },
        );
    }
}

fn picture(app: &App, id: &str, path: &Path) {
    let key = format!("gallery:{id}");
    let id = id.to_owned();
    let handle = app.clone();
    let _ = app.queue.send(
        Command::Thumbnails(vec![(key, path.to_string_lossy().into_owned())]),
        move |result| {
            if let Ok(Reply::Thumbnails { images, .. }) = result {
                let window = handle.window.clone();
                let _ = window.upgrade_in_event_loop(move |ui| {
                    let mut state = handle.state();
                    if let Some((_, image)) = images.into_iter().next() {
                        state.gallery.pictures.insert(id, image);
                    }
                    if ui.get_page() == "Gallery" {
                        render(&ui, &state);
                    }
                });
            }
        },
    );
}

fn apply(app: &App, ui: &MainWindow, update: g::Update) {
    let mut state = app.state();
    let placeholders_changed = matches!(
        update,
        g::Update::Download { .. } | g::Update::DownloadFailed { .. } | g::Update::Installed { .. }
    );
    // Only the progress text is throttled; the end of a download always shows.
    let progress_only = matches!(update, g::Update::Download { .. });
    let mut progress_tile: Option<(String, String)> = None;
    match update {
        g::Update::Session(g::Session::SignedIn { name }) => {
            let welcome = state.text("GalleryWelcomeMessage.Text");
            let gallery = &mut state.gallery;
            gallery.name = name.clone();
            gallery.message = format!("{welcome} {name}");
            gallery.busy = false;
            gallery.error.clear();
            if gallery.interactive {
                // The greeting shows for two seconds before the collection (GalleryView).
                gallery.interactive = false;
                let handle = app.clone();
                slint::Timer::single_shot(std::time::Duration::from_secs(2), move || {
                    let Some(ui) = handle.window.upgrade() else {
                        return;
                    };
                    let mut state = handle.state();
                    state.gallery.signed_in = true;
                    state.gallery.view = "collection".into();
                    state.gallery.loading = true;
                    send(&state, g::Command::ResetCollection);
                    send(&state, g::Command::Subscriptions);
                    render(&ui, &state);
                });
            } else {
                gallery.signed_in = true;
                gallery.view = "collection".into();
                gallery.loading = true;
                send(&state, g::Command::ResetCollection);
                send(&state, g::Command::Subscriptions);
            }
        }
        g::Update::Session(g::Session::SignedOut) => {
            let message = state.text("GalleryPleaseLogin.Text");
            let gallery = &mut state.gallery;
            gallery.signed_in = false;
            gallery.name.clear();
            gallery.message = message;
            gallery.busy = false;
            gallery.rows.clear();
            gallery.subscriptions.clear();
            gallery.restore.clear();
            gallery.restore_open = false;
            gallery.confirm_delete = false;
            gallery.finished = false;
            gallery.loading = false;
            gallery.pictures.remove("");
            gallery.view.clear();
        }
        g::Update::SignInFailed(text) => {
            state.gallery.busy = false;
            state.gallery.interactive = false;
            state.gallery.error = text.clone();
            ui.set_error_message(text.into());
        }
        g::Update::Collection {
            reset,
            tiles,
            count,
            finished,
        } => {
            let gallery = &mut state.gallery;
            if reset {
                gallery.rows.clear();
            }
            gallery.rows.extend(tiles);
            gallery.count = count;
            gallery.finished = finished;
            gallery.loading = false;
            gallery.error.clear();
        }
        g::Update::CollectionFailed(text) => {
            state.gallery.loading = false;
            state.gallery.error = text;
        }
        g::Update::Picture { id, path } => {
            drop(state);
            picture(app, &id, &path);
            return;
        }
        g::Update::Subscriptions(tiles) => state.gallery.subscriptions = tiles,
        g::Update::SubscriptionsChanged => {
            if state.gallery.signed_in {
                send(&state, g::Command::Subscriptions);
            }
        }
        g::Update::RestoreOffer(tiles) => {
            state.gallery.restore = tiles.into_iter().map(|tile| (tile, true)).collect();
            state.gallery.restore_open = !state.gallery.restore.is_empty();
        }
        g::Update::Download { id, text, percent } => {
            progress_tile = Some((format!("gallery:{id}"), text.clone()));
            state.gallery.progress.insert(id, (text, percent));
        }
        g::Update::Installed { id, folder } => {
            state.gallery.downloading.remove(&id);
            state.gallery.progress.remove(&id);
            let selected = state.gallery.selected_download.as_deref() == Some(&id);
            if selected {
                state.gallery.selected_download = None;
            }
            if let Some(root) = state.library_root() {
                drop(state);
                app.send(Command::Library { root });
                state = app.state();
            }
            if selected {
                drop(state);
                perform(app, "set", &folder.to_string_lossy());
                state = app.state();
            }
        }
        g::Update::DownloadFailed {
            id,
            cancelled,
            error,
        } => {
            state.gallery.downloading.remove(&id);
            state.gallery.progress.remove(&id);
            if state.gallery.selected_download.as_deref() == Some(&id) {
                state.gallery.selected_download = None;
            }
            if !cancelled {
                state.gallery.error = error;
            }
        }
        g::Update::AccountDeleteFailed(error) => {
            tracing::error!("cannot delete the gallery account: {error}");
            state.gallery.error = state.text("GalleryAccountDeleteFail.Text");
            state.gallery.confirm_delete = false;
        }
        g::Update::UploadDone => ui.set_notification(state.text("TextCompleted").into()),
        g::Update::UploadFailed(error) => ui.set_notification(error.into()),
    }
    if progress_only {
        if !ui.window().is_minimized() {
            if ui.get_page() == "Gallery" {
                render(ui, &state);
            } else if ui.get_page() == "Library" {
                if let Some((tile_id, text)) = progress_tile
                    && update_tile_progress(ui, &tile_id, &text)
                {
                    return;
                }
                refresh_placeholders(ui, &mut state, false);
            }
        }
        return;
    }
    ui.set_share_upload_enabled(upload_enabled(&state));
    library_changed(ui, &state);
    render(ui, &state);
    if placeholders_changed {
        refresh_placeholders(ui, &mut state, true);
    }
}

/// The library's placeholder tiles changed. Progress is throttled, and nothing is
/// drawn while another page or the minimized window is shown.
fn refresh_placeholders(ui: &MainWindow, state: &mut State, force: bool) {
    if ui.get_page() != "Library" || ui.window().is_minimized() {
        return;
    }
    let now = std::time::Instant::now();
    if !force
        && state
            .gallery
            .last_library_refresh
            .is_some_and(|last| now.duration_since(last) < std::time::Duration::from_millis(250))
    {
        return;
    }
    state.gallery.last_library_refresh = Some(now);
    refresh_library(ui, state);
}

/// The library tile's own actions.
pub fn action(app: &App, action: &str, id: &str) -> bool {
    if action == "set" {
        let mut state = app.state();
        state.gallery.selected_download = id
            .strip_prefix("gallery:")
            .filter(|id| state.gallery.downloading.contains(*id))
            .map(str::to_owned);
        if state.gallery.selected_download.is_some() {
            if let Some(ui) = app.window.upgrade() {
                refresh_library(&ui, &state);
            }
            return true;
        }
    }
    if action == "upload" {
        upload(app, id);
        return true;
    }
    match id.strip_prefix("gallery:") {
        Some(id) if action == "gallery-cancel" => {
            send(&app.state(), g::Command::CancelDownload { id: id.into() });
            true
        }
        _ => false,
    }
}

pub fn selected(state: &State, tile_id: &str) -> bool {
    tile_id.strip_prefix("gallery:") == state.gallery.selected_download.as_deref()
        && state.gallery.selected_download.is_some()
}

fn row(state: &State, tile: &g::Tile, selected: bool) -> GalleryRow {
    let held = state.gallery.library.get(&tile.id);
    let downloading = state.gallery.downloading.contains(&tile.id);
    let (text, percent) = state
        .gallery
        .progress
        .get(&tile.id)
        .cloned()
        .unwrap_or_else(|| (lively_gallery::IDLE_PROGRESS_TEXT.into(), 0));
    GalleryRow {
        id: tile.id.clone().into(),
        title: tile.title.clone().into(),
        description: if tile.description.is_empty() {
            tile.author.clone().into()
        } else {
            tile.description.clone().into()
        },
        image: state
            .gallery
            .pictures
            .get(&tile.id)
            .map_or_else(slint::Image::default, |picture| picture.image()),
        installed: held.is_some_and(|held| held.ready) && !downloading,
        downloading,
        progress_text: text.into(),
        progress: f32::from(percent) / 100.0,
        selected,
    }
}

fn rows(state: &State, tiles: &[g::Tile]) -> ModelRc<GalleryRow> {
    ModelRc::new(VecModel::from(
        tiles
            .iter()
            .map(|tile| row(state, tile, false))
            .collect::<Vec<_>>(),
    ))
}

/// Draw the page. Nothing is drawn while another page or a minimized window is shown.
pub fn render(ui: &MainWindow, state: &State) {
    if ui.get_page() != "Gallery" || ui.window().is_minimized() {
        return;
    }
    let gallery = &state.gallery;
    ui.set_gallery_login_enabled(config(state).login_enabled);
    ui.set_gallery_signed_in(gallery.signed_in);
    ui.set_gallery_busy(gallery.busy);
    ui.set_gallery_message(if gallery.message.is_empty() {
        state.text("GalleryPleaseLogin.Text").into()
    } else {
        gallery.message.clone().into()
    });
    ui.set_gallery_name(gallery.name.clone().into());
    ui.set_gallery_avatar(
        gallery
            .pictures
            .get("")
            .map_or_else(slint::Image::default, |picture| picture.image()),
    );
    ui.set_gallery_view(
        if gallery.view.is_empty() {
            "collection"
        } else {
            &gallery.view
        }
        .into(),
    );
    ui.set_gallery_rows(rows(state, &gallery.rows));
    ui.set_gallery_subscriptions(rows(state, &gallery.subscriptions));
    ui.set_gallery_count_text(gallery.count.to_string().into());
    ui.set_gallery_end(gallery.finished);
    ui.set_gallery_error(gallery.error.clone().into());
    ui.set_gallery_confirm_delete(gallery.confirm_delete);
    ui.set_gallery_restore_open(gallery.restore_open);
    ui.set_gallery_restore(ModelRc::new(VecModel::from(
        gallery
            .restore
            .iter()
            .map(|(tile, selected)| row(state, tile, *selected))
            .collect::<Vec<_>>(),
    )));
}

/// The page's own keys. False when `key` is not a gallery action.
pub fn activate(app: &App, key: &str) -> bool {
    let Some(rest) = key.strip_prefix("gallery:") else {
        return false;
    };
    let (action, argument) = rest.split_once(':').unwrap_or((rest, ""));
    let Some(ui) = app.window.upgrade() else {
        return true;
    };
    if matches!(action, "sign-in") && !ensure(app) {
        return true;
    }
    let mut state = app.state();
    state.gallery.error.clear();
    match action {
        "view" => {
            state.gallery.view = argument.into();
            match argument {
                "manage" => send(&state, g::Command::Subscriptions),
                "collection" if state.gallery.rows.is_empty() && !state.gallery.loading => {
                    state.gallery.loading = true;
                    send(&state, g::Command::ResetCollection);
                }
                _ => {}
            }
        }
        "sign-in" => {
            let provider = if argument == "github" {
                AuthProvider::Github
            } else {
                AuthProvider::Google
            };
            state.gallery.busy = true;
            state.gallery.interactive = true;
            send(&state, g::Command::SignIn(provider));
        }
        "cancel-sign-in" => {
            state.gallery.busy = false;
            state.gallery.interactive = false;
            send(&state, g::Command::CancelSignIn);
        }
        "more" => {
            if !state.gallery.loading && !state.gallery.finished && state.gallery.signed_in {
                state.gallery.loading = true;
                send(&state, g::Command::LoadNext);
            }
        }
        "download" => download(&mut state, argument),
        "cancel" | "cancel-library" => send(
            &state,
            g::Command::CancelDownload {
                id: argument.into(),
            },
        ),
        "delete" | "unsubscribe" => {
            let entry = state
                .library
                .entries
                .iter()
                .find(|entry| entry.gallery_id == argument)
                .map(|entry| entry.id.clone());
            match (entry, state.library_root()) {
                (Some(folder), Some(library_root)) => {
                    // Deleting here keeps the subscription; "unsubscribe" removes it too.
                    if action == "delete" {
                        state.gallery.keep_subscription.insert(folder.clone());
                    }
                    drop(state);
                    app.send(Command::Delete {
                        wallpaper: folder,
                        library_root,
                    });
                    return true;
                }
                _ if action == "unsubscribe" => send(
                    &state,
                    g::Command::Unsubscribe {
                        id: argument.into(),
                    },
                ),
                _ => {}
            }
        }
        "restore-all" | "restore-none" => {
            let all = action == "restore-all";
            for item in &mut state.gallery.restore {
                item.1 = all;
            }
        }
        "restore-toggle" => {
            if let Some(item) = argument
                .parse::<usize>()
                .ok()
                .and_then(|index| state.gallery.restore.get_mut(index))
            {
                item.1 = !item.1;
            }
        }
        "restore-confirm" => {
            let chosen: Vec<String> = state
                .gallery
                .restore
                .iter()
                .filter(|(_, selected)| *selected)
                .map(|(tile, _)| tile.id.clone())
                .collect();
            state.gallery.restore_open = false;
            state.gallery.restore.clear();
            for id in chosen {
                download(&mut state, &id);
            }
        }
        "restore-later" => {
            state.gallery.restore_open = false;
            state.gallery.restore.clear();
        }
        "sign-out" => send(&state, g::Command::SignOut),
        "delete-account" => state.gallery.confirm_delete = true,
        "delete-account-cancelled" => state.gallery.confirm_delete = false,
        "delete-account-confirmed" => {
            state.gallery.confirm_delete = false;
            send(&state, g::Command::DeleteAccount);
        }
        _ => {}
    }
    library_changed(&ui, &state);
    render(&ui, &state);
    refresh_placeholders(&ui, &mut state, true);
    true
}

/// The library tiles that stand in for the running downloads (`AddWallpaperGallery`
/// inserts a placeholder at the top).
pub fn placeholders(state: &State) -> Vec<lively_ui::LibraryEntry> {
    let mut ids: Vec<&String> = state.gallery.downloading.iter().collect();
    ids.sort();
    ids.into_iter()
        .map(|id| lively_ui::LibraryEntry {
            id: format!("gallery:{id}"),
            title: state.gallery.titles.get(id).cloned().unwrap_or_default(),
            gallery_id: id.clone(),
            ..Default::default()
        })
        .collect()
}

/// "3.5/12 MB" for a placeholder tile, empty for a real item.
pub fn progress(state: &State, tile_id: &str) -> String {
    tile_id
        .strip_prefix("gallery:")
        .and_then(|id| state.gallery.progress.get(id))
        .map(|(text, _)| text.clone())
        .unwrap_or_default()
}

/// The picture of a library tile: the item's own, or the gallery's for a placeholder.
pub fn tile_image<'a>(
    state: &'a State,
    tile_id: &str,
) -> Option<&'a lively_ui::thumbnails::Thumbnail> {
    match tile_id.strip_prefix("gallery:") {
        Some(id) => state.gallery.pictures.get(id),
        None => state.thumbnails.get(tile_id),
    }
}

/// May the share page upload? Debug builds, and only while signed in.
fn upload_enabled(state: &State) -> bool {
    state.gallery.signed_in && config(state).login_enabled
}

/// `ShareWallpaperViewModel`: export to a temporary zip, then post it. The gallery
/// deletes the zip afterwards.
fn upload(app: &App, wallpaper: &str) {
    let (Some(ui), Ok(paths)) = (
        app.window.upgrade(),
        lively_ui::profile_paths(app.data_root.as_deref()),
    ) else {
        return;
    };
    if !upload_enabled(&app.state()) {
        return;
    }
    let zip = paths
        .temp_dir
        .join(format!("upload-{}.zip", std::process::id()));
    let _ = ui;
    app.send_then(
        Command::Export {
            wallpaper: wallpaper.into(),
            destination: zip.to_string_lossy().into_owned(),
        },
        move |app, _, done| {
            if done {
                send(&app.state(), g::Command::Upload { zip });
            }
        },
    );
}

pub fn is_downloading(state: &State) -> bool {
    !state.gallery.downloading.is_empty()
}

pub fn cancel_all(state: &mut State) {
    if state.gallery.downloading.is_empty() {
        return;
    }
    send(state, g::Command::CancelAllDownloads);
    state.gallery.downloading.clear();
    state.gallery.progress.clear();
    state.gallery.selected_download = None;
}

fn download(state: &mut State, id: &str) {
    if id.is_empty() || state.gallery.downloading.contains(id) {
        return;
    }
    let Some(root) = state.library_root().filter(|_| state.ready) else {
        return;
    };
    let title = state
        .gallery
        .rows
        .iter()
        .chain(&state.gallery.subscriptions)
        .chain(state.gallery.restore.iter().map(|(tile, _)| tile))
        .find(|tile| tile.id == id)
        .map(|tile| tile.title.clone())
        .unwrap_or_default();
    state.gallery.titles.insert(id.into(), title);
    state.gallery.downloading.insert(id.into());
    state
        .gallery
        .progress
        .insert(id.into(), (lively_gallery::IDLE_PROGRESS_TEXT.into(), 0));
    send(
        state,
        g::Command::Download {
            id: id.into(),
            wallpaper_dir: PathBuf::from(root),
        },
    );
}
