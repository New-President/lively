//! The picture creation choice and the depth wallpaper dialog.
use super::*;
use lively_ml::{DepthEstimator, DepthWallpaper, MlError, ModelStore};
use lively_ui::thumbnails::{Thumbnail, decode};
use std::time::{Duration, Instant};
use tokio_util::sync::CancellationToken;

const WIKI: &str = "https://github.com/rocksdanister/lively/wiki/machine-learning";
type Estimator = fn(&Path) -> Result<Box<dyn DepthEstimator>, MlError>;

#[derive(Default)]
pub struct DepthState {
    picture: Option<PathBuf>,
    dialog: Option<Dialog>,
    download: Option<CancellationToken>,
    #[cfg(test)]
    pub estimator: Option<Estimator>,
    #[cfg(test)]
    pub releases: Option<String>,
}

struct Dialog {
    picture: PathBuf,
    store: ModelStore,
    paths: lively_common::CommonPaths,
}

pub fn choose(app: &App, ui: &MainWindow, picture: Option<PathBuf>) {
    app.state().depth.picture = picture;
    ui.set_picture_selected(app.state().depth.picture.is_some());
    ui.set_page("Create wallpaper".into());
}

pub fn open(app: &App, ui: &MainWindow, picture: PathBuf) {
    let paths = match lively_ui::profile_paths(app.data_root.as_deref()) {
        Ok(paths) => paths,
        Err(error) => {
            ui.set_notification(error.0.into());
            return;
        }
    };
    let store = ModelStore::new(paths.midas_dir.clone());
    ui.set_depth_installed(store.is_installed());
    ui.set_depth_busy(true);
    ui.set_depth_picture(slint::Image::default());
    ui.set_depth_status(Default::default());
    ui.set_depth_error(Default::default());
    ui.set_depth_progress(0.);
    ui.set_depth_download_text("--/-- MB".into());
    ui.set_depth_wiki(WIKI.into());
    app.state().depth.dialog = Some(Dialog {
        picture: picture.clone(),
        store,
        paths,
    });
    ui.set_page("Depth wallpaper".into());

    let weak = app.window.clone();
    let spawned = std::thread::Builder::new()
        .name("lively-ui-depth-preview".into())
        .spawn(move || {
            let result = decode(&picture, 768, 432);
            let _ = weak.upgrade_in_event_loop(move |ui| {
                ui.set_depth_busy(false);
                match result {
                    Ok(picture) => ui.set_depth_picture(ui_model::image(&picture)),
                    Err(error) => ui.set_depth_error(error.0.into()),
                }
            });
        });
    if let Err(error) = spawned {
        fail(app, ui, &error.to_string());
    }
}

pub fn action(app: &App, ui: &MainWindow, action: &str) -> bool {
    match action {
        "picture-open" if ui.get_page() == "Create wallpaper" => {
            let picture = app.state().depth.picture.take();
            ui.set_page("Library".into());
            if let Some(picture) = picture
                && let Some(command) = window_library::import_original(app, ui, &picture)
            {
                app.send(command);
            }
        }
        "picture-depth" if ui.get_page() == "Create wallpaper" => {
            let picture = app.state().depth.picture.take();
            if let Some(picture) = picture {
                open(app, ui, picture);
            } else {
                launch_picker(app, PickerRequest::DepthPicture);
            }
        }
        "depth-download" if ui.get_page() == "Depth wallpaper" => download(app, ui),
        "depth-run" if ui.get_page() == "Depth wallpaper" => run(app, ui),
        "depth-cancel" if modal(ui) => cancel(app, ui),
        _ => return false,
    }
    true
}

pub fn modal(ui: &MainWindow) -> bool {
    matches!(
        ui.get_page().as_str(),
        "Create wallpaper" | "Depth wallpaper"
    )
}

pub fn is_downloading(state: &State) -> bool {
    state.depth.download.is_some()
}

pub fn cancel_download(state: &mut State) {
    if let Some(cancel) = state.depth.download.take() {
        cancel.cancel();
    }
}

pub fn cancel(app: &App, ui: &MainWindow) {
    let mut state = app.state();
    if let Some(cancel) = &state.depth.download {
        cancel.cancel();
        ui.set_depth_download_text(state.text("PleaseWait.Text").into());
        ui.set_depth_downloading(false);
        // Wait for the worker to release the package before offering a retry.
    } else if !ui.get_depth_busy() || ui.get_page() == "Create wallpaper" {
        state.depth.dialog = None;
        state.depth.picture = None;
        ui.set_depth_picture(slint::Image::default());
        ui.set_page("Library".into());
    }
}

fn fail(app: &App, ui: &MainWindow, error: &str) {
    ui.set_depth_busy(false);
    ui.set_depth_status(Default::default());
    let label = app.state().text("TextError");
    ui.set_depth_error(format!("{label}: {error}").into());
}

fn download(app: &App, ui: &MainWindow) {
    if ui.get_depth_busy() || ui.get_depth_installed() {
        return;
    }
    let mut state = app.state();
    let Some(dialog) = &state.depth.dialog else {
        return;
    };
    let store = dialog.store.clone();
    let temporary = dialog.paths.temp_dir.clone();
    let cancel = CancellationToken::new();
    state.depth.download = Some(cancel.clone());
    let releases = lively_ml::RELEASES_URL.to_owned();
    let http = depth_download::client();
    #[cfg(test)]
    let (releases, http) = match state.depth.releases.clone() {
        Some(url) => (
            url,
            http.https_only(false)
                .no_proxy()
                .redirect(reqwest::redirect::Policy::none()),
        ),
        None => (releases, http),
    };
    drop(state);
    ui.set_depth_error(Default::default());
    ui.set_depth_busy(true);
    ui.set_depth_downloading(true);
    ui.set_depth_progress(0.);
    ui.set_depth_download_text("--/-- MB".into());

    let app = app.clone();
    let on_error = app.clone();
    let spawned = std::thread::Builder::new()
        .name("lively-ui-depth-download".into())
        .spawn(move || {
            let mut last = None;
            let progress = |bytes, total| {
                let now = Instant::now();
                if total != Some(bytes)
                    && last
                        .is_some_and(|time| now.duration_since(time) < Duration::from_millis(100))
                {
                    return;
                }
                last = Some(now);
                let _ = app.window.upgrade_in_event_loop(move |ui| {
                    if ui.get_depth_downloading() {
                        show_progress(&ui, bytes, total);
                    }
                });
            };
            let result = http
                .build()
                .map_err(|error| MlError::Io(std::io::Error::other(error)))
                .and_then(|http| {
                    depth_download::download(&store, &temporary, &releases, http, &cancel, progress)
                });
            let _ = app.window.clone().upgrade_in_event_loop(move |ui| {
                app.state().depth.download = None;
                ui.set_depth_busy(false);
                ui.set_depth_downloading(false);
                ui.set_depth_installed(store.is_installed());
                if let Err(error) = result
                    && !cancel.is_cancelled()
                {
                    fail(&app, &ui, &error.to_string());
                }
            });
        });
    if let Err(error) = spawned {
        on_error.state().depth.download = None;
        ui.set_depth_downloading(false);
        fail(&on_error, ui, &error.to_string());
    }
}

fn show_progress(ui: &MainWindow, bytes: u64, total: Option<u64>) {
    let mb = |bytes| format!("{:.1}", bytes as f64 / 1_048_576.);
    let downloaded = mb(bytes);
    let full = total.map_or_else(|| "--".into(), mb);
    ui.set_depth_download_text(format!("{downloaded}/{full} MB").into());
    if let Some(total) = total.filter(|&total| total != 0) {
        ui.set_depth_progress((bytes as f64 / total as f64).clamp(0., 1.) as f32);
    }
}

fn load_estimator(model: &Path) -> Result<Box<dyn DepthEstimator>, MlError> {
    if !model.is_file() {
        return Err(MlError::NotFound(model.into()));
    }
    load_estimator_from(model, &lively_ml::default_runtime_path()?)
}

pub(super) fn load_estimator_from(
    model: &Path,
    runtime: &Path,
) -> Result<Box<dyn DepthEstimator>, MlError> {
    lively_ml::load_runtime(runtime)?;
    Ok(Box::new(lively_ml::MiDaS::load(model)?))
}

struct Prepared {
    staging: tempfile::TempDir,
    destination: PathBuf,
    preview: Thumbnail,
}

fn run(app: &App, ui: &MainWindow) {
    if ui.get_depth_busy() || !ui.get_depth_installed() || ui.get_depth_picture().size().width == 0
    {
        return;
    }
    let state = app.state();
    let (Some(dialog), Some(library)) = (&state.depth.dialog, state.library_root()) else {
        return;
    };
    let picture = dialog.picture.clone();
    let store = dialog.store.clone();
    let paths = dialog.paths.clone();
    let culture = state.culture.clone();
    let description = state.text("DescriptionDepthWallpaperTemplate.Content");
    let version = state
        .settings
        .app_version
        .as_deref()
        .filter(|version| !version.is_empty())
        .map_or_else(lively_models::default_app_version, str::to_owned);
    let estimator: Estimator = load_estimator;
    #[cfg(test)]
    let estimator = state.depth.estimator.unwrap_or(estimator);
    ui.set_depth_status(state.text("DescriptionDepthApprox.Content").into());
    drop(state);
    ui.set_depth_error(Default::default());
    ui.set_depth_busy(true);

    let app = app.clone();
    let on_error = app.clone();
    let spawned = std::thread::Builder::new()
        .name("lively-ui-depth-estimate".into())
        .spawn(move || {
            let prepare = || {
                let mut estimator = estimator(&store.model_path()).map_err(|e| e.to_string())?;
                let library = Path::new(&library);
                let install = library.join(lively_common::constants::WALLPAPER_INSTALL_DIR);
                std::fs::create_dir_all(&install).map_err(|e| e.to_string())?;
                // Keep the unfinished item out of both scanned directories until preview has finished.
                let staging = tempfile::Builder::new()
                    .prefix("depth-")
                    .tempdir_in(library)
                    .map_err(|e| e.to_string())?;
                let destination =
                    install.join(staging.path().file_name().expect("named staging folder"));
                let generated = staging.path().join("wallpaper");
                lively_ml::create_depth_wallpaper(
                    estimator.as_mut(),
                    DepthWallpaper {
                        image: &picture,
                        template_dir: &store.template_dir(),
                        destination: &generated,
                        description: &description,
                        app_version: &version,
                    },
                )
                .map_err(|e| e.to_string())?;
                lively_ui::library::entry(&paths, &generated, &culture).map_err(|e| e.0)?;
                let preview =
                    decode(&generated.join("media/depth.jpg"), 768, 432).map_err(|e| e.0)?;
                Ok::<_, String>(Prepared {
                    staging,
                    destination,
                    preview,
                })
            };
            let result = prepare();
            let _ = app
                .window
                .clone()
                .upgrade_in_event_loop(move |ui| match result {
                    Err(error) => fail(&app, &ui, &error),
                    Ok(prepared) => {
                        ui.set_depth_picture(ui_model::image(&prepared.preview));
                        ui.set_depth_status(app.state().text("TextCompleted").into());
                        slint::Timer::single_shot(Duration::from_millis(1500), move || {
                            let Some(ui) = app.window.upgrade() else {
                                return;
                            };
                            let generated = prepared.staging.path().join("wallpaper");
                            let result = std::fs::rename(&generated, &prepared.destination)
                                .map_err(|e| e.to_string())
                                .and_then(|()| {
                                    lively_ui::library::entry(
                                        &paths,
                                        &prepared.destination,
                                        &culture,
                                    )
                                    .map_err(|error| {
                                        if let Err(rollback) =
                                            std::fs::rename(&prepared.destination, &generated)
                                        {
                                            tracing::warn!(
                                                "cannot roll back depth wallpaper: {rollback}"
                                            );
                                        }
                                        error.0
                                    })
                                });
                            match result {
                                Ok(entry) => {
                                    app.state().depth.dialog = None;
                                    ui.set_depth_busy(false);
                                    ui.set_depth_picture(slint::Image::default());
                                    apply_reply(&app, &ui, Reply::Created(entry));
                                }
                                Err(error) => fail(&app, &ui, &error),
                            }
                        });
                    }
                });
        });
    if let Err(error) = spawned {
        fail(&on_error, ui, &error.to_string());
    }
}
