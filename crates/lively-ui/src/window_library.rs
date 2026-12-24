// The library's context menu, the pages of one wallpaper, imports and dropped
// files. Included by the window binary.
use super::*;
use std::sync::atomic::{AtomicBool, Ordering};

/// A package larger than this shows the progress bar (LIB-20).
const PROGRESS_SIZE: u64 = 10 * 1024 * 1024;

thread_local! {
    /// Windows reports one event per dropped file; this collects them.
    static DROP: slint::Timer = slint::Timer::default();
}

/// Upstream's `WallpaperType` names; product names stay untranslated (L10N-07).
pub fn type_name(kind: i32, resources: &lively_ui::Resources) -> String {
    lively_ui::localization::wallpaper_type_label(kind, resources)
}

/// `FileUtil.SizeSuffix` with two decimals.
pub fn size_text(bytes: u64) -> String {
    const UNITS: [&str; 5] = ["bytes", "KB", "MB", "GB", "TB"];
    let mut size = bytes as f64;
    let mut unit = 0;
    while size >= 999.995 && unit + 1 < UNITS.len() {
        size /= 1024.;
        unit += 1;
    }
    format!("{size:.2} {}", UNITS[unit])
}

fn entry(state: &State, id: &str) -> Option<lively_ui::LibraryEntry> {
    state
        .library
        .entries
        .iter()
        .find(|entry| entry.id == id)
        .cloned()
}

/// The context menu actions about one item. `false`: not one of them.
pub fn item_action(app: &App, ui: &MainWindow, action: &str, id: &str) -> bool {
    if !["Details", "Show", "Delete", "Share"].contains(&action) {
        return false;
    }
    let Some(entry) = entry(&app.state(), id) else {
        return true;
    };
    if action == "Show" {
        let target = lively_ui::library::reveal_target(&entry);
        if let Err(error) = app.reveal(&target) {
            ui.set_notification(error.0.into());
        }
        return true;
    }
    ui.set_settings(ModelRc::default());
    ui.set_selected_wallpaper(entry.id.clone().into());
    ui.set_selected_title(entry.title.clone().into());
    match action {
        "Delete" => {
            // Neither has files of its own to delete.
            ui.set_delete_external(entry.external || entry.offer.is_some());
            ui.set_page("Confirm delete".into());
        }
        "Share" => ui.set_page("Share".into()),
        _ => show_details(app, ui, &entry),
    }
    true
}

fn show_details(app: &App, ui: &MainWindow, entry: &lively_ui::LibraryEntry) {
    let kind = app
        .state()
        .resources
        .as_ref()
        .map_or_else(String::new, |resources| type_name(entry.kind, resources));
    ui.set_details_description(entry.description.clone().into());
    ui.set_details_kind(kind.into());
    ui.set_details_author(entry.author.clone().into());
    ui.set_details_website(
        lively_common::links::sanitize_url(&entry.website)
            .map_or_else(|_| String::new(), |url| url.to_string())
            .into(),
    );
    let offered = entry.offer.as_ref().map(|offer| size_text(offer.size));
    ui.set_details_size(offered.unwrap_or_default().into());
    ui.set_page("Details".into());
    // Only installed items have their files in the folder.
    if !entry.external && entry.offer.is_none() {
        app.send(Command::FolderSize {
            folder: entry.id.clone(),
        });
    }
}

/// One file goes through the preview; several are added as they are (LIB-12).
pub fn import_files(app: &App, ui: &MainWindow, files: Vec<PathBuf>) {
    if let [file] = files.as_slice() {
        ui.invoke_action("import".into(), file.to_string_lossy().into_owned().into());
    } else if !files.is_empty() {
        start_import(app, ui, files);
    }
}

/// The "import" action for one file: the command to send, if one is due now.
pub fn import_one(app: &App, ui: &MainWindow, path: &Path) -> Option<Command> {
    if lively_common::media_convert::requires_conversion(path).is_some() {
        // LIB-22: animated `.webp` asks for confirmation before converting to `.mp4`.
        let mut state = app.state();
        if state.converting.is_some() {
            ui.set_notification(state.text("PleaseWait.Text").into());
            return None;
        }
        state.pending_convert = Some(path.to_path_buf());
        let name = path.file_name().unwrap_or_default().to_string_lossy();
        ui.set_settings(ModelRc::default());
        ui.set_selected_title(name.into_owned().into());
        ui.set_convert_busy(false);
        ui.set_page("Convert wallpaper".into());
        return None;
    }
    if lively_common::file_util::file_type(path) == lively_models::WallpaperType::picture {
        window_depth::choose(app, ui, Some(path.to_path_buf()));
        return None;
    }
    import_original(app, ui, path)
}

/// Convert the confirmed animated `.webp` off the UI thread and pass the resulting `.mp4` to Core (LIB-22).
pub fn confirm_convert(app: &App, ui: &MainWindow) {
    let (source, data_root) = {
        let mut state = app.state();
        if state.converting.is_some() {
            return;
        }
        let Some(source) = state.pending_convert.take() else {
            ui.set_page("Library".into());
            return;
        };
        (source, app.data_root.clone())
    };
    #[cfg(windows)]
    {
        let cancel = Arc::new(AtomicBool::new(false));
        let stop = cancel.clone();
        ui.set_convert_busy(true);
        ui.set_notification(Default::default());
        let handle = app.clone();
        let spawned = std::thread::Builder::new()
            .name("lively-ui-webp-convert".into())
            .spawn(move || {
                let window = handle.window.clone();
                let outcome = (|| -> Result<PathBuf, String> {
                    let paths = lively_ui::profile_paths(data_root.as_deref()).map_err(|e| e.0)?;
                    std::fs::create_dir_all(&paths.temp_dir).map_err(|e| e.to_string())?;
                    let stem = source
                        .file_stem()
                        .map(|s| s.to_string_lossy().into_owned())
                        .filter(|s| !s.is_empty())
                        .unwrap_or_else(|| "converted".into());
                    let out = lively_common::file_util::next_available_filename(
                        &paths.temp_dir.join(format!(
                            "{stem}{}",
                            lively_common::media_convert::CONVERTED_EXTENSION
                        )),
                    );
                    lively_common::media_convert::convert_animated_webp_to_mp4(
                        &source, &out, &stop,
                    )
                    .map_err(|e| e.to_string())?;
                    Ok(out)
                })();
                let cancelled = stop.load(Ordering::Relaxed);
                let _ = window.upgrade_in_event_loop(move |ui| {
                    handle.state().converting = None;
                    ui.set_convert_busy(false);
                    if ui.get_page() == "Convert wallpaper" {
                        ui.set_page("Library".into());
                    }
                    if cancelled {
                        return;
                    }
                    match outcome {
                        Ok(mp4) => {
                            if let Some(command) = import_original(&handle, &ui, &mp4) {
                                handle.send(command);
                            }
                        }
                        Err(error) => ui.set_notification(error.into()),
                    }
                });
            });
        match spawned {
            Ok(thread) => app.state().converting = Some((cancel, thread)),
            Err(error) => {
                ui.set_convert_busy(false);
                ui.set_page("Library".into());
                ui.set_notification(error.to_string().into());
            }
        }
    }
    #[cfg(not(windows))]
    {
        let _ = (source, data_root);
        ui.set_convert_busy(false);
        ui.set_page("Library".into());
        ui.set_notification("Animated WebP conversion requires Windows".into());
    }
}

pub fn cancel_convert(app: &App, ui: &MainWindow) {
    let mut state = app.state();
    state.pending_convert = None;
    if let Some((cancel, _)) = &state.converting {
        cancel.store(true, Ordering::Relaxed);
    }
    ui.set_convert_busy(false);
    if ui.get_page() == "Convert wallpaper" {
        ui.set_page("Library".into());
    }
}

pub fn import_original(app: &App, ui: &MainWindow, path: &Path) -> Option<Command> {
    if lively_common::file_util::is_package_extension(path) {
        start_import(app, ui, vec![path.to_path_buf()]);
        return None;
    }
    let category = lively_common::file_util::file_type(path).0;
    if category < 0 {
        let extension = path
            .extension()
            .map_or_else(String::new, |e| format!(" (.{})", e.to_string_lossy()));
        let message = app.state().text("TextUnsupportedFile");
        ui.set_notification(format!("{message}{extension}").into());
        None
    } else if category == lively_models::WallpaperType::app.0 {
        // Ask for the command line first (LIB-23).
        app.state().pending_program = Some(path.to_path_buf());
        let name = path.file_name().unwrap_or_default().to_string_lossy();
        ui.set_settings(ModelRc::default());
        ui.set_selected_title(name.into_owned().into());
        ui.set_launch_arguments(Default::default());
        ui.set_page("Launch options".into());
        None
    } else {
        Some(Command::Create {
            path: path.to_string_lossy().into_owned(),
            category,
            arguments: String::new(),
        })
    }
}

/// Copy packages and media into the library on their own thread.
pub fn start_import(app: &App, ui: &MainWindow, files: Vec<PathBuf>) {
    let mut state = app.state();
    if state.import.is_some() {
        ui.set_notification(state.text("PleaseWait.Text").into());
        return;
    }
    let Some(root) = state.library_root() else {
        ui.set_notification(state.text("TextError").into());
        return;
    };
    let culture = state.metadata_culture();
    let data_root = app.data_root.clone();
    let cancel = Arc::new(AtomicBool::new(false));
    let multiple = files.len() > 1;
    ui.set_import_active(multiple);
    ui.set_import_cancellable(multiple);
    ui.set_import_fraction(0.);
    ui.set_import_label(Default::default());
    if multiple {
        ui.set_import_label("0%".into());
    }
    ui.set_notification(Default::default());
    let handle = app.clone();
    let stop = cancel.clone();
    let spawned = std::thread::Builder::new()
        .name("lively-ui-import".into())
        .spawn(move || {
            let window = handle.window.clone();
            if let [file] = files.as_slice()
                && std::fs::metadata(file).is_ok_and(|meta| meta.len() > PROGRESS_SIZE)
            {
                let _ = window.upgrade_in_event_loop(|ui| ui.set_import_active(true));
            }
            let paths = match lively_ui::profile_paths(data_root.as_deref()) {
                Ok(paths) => paths,
                Err(error) => {
                    let failed = lively_ui::imports::Imported {
                        entries: Vec::new(),
                        failed: files
                            .iter()
                            .map(|file| (file.clone(), error.0.clone()))
                            .collect(),
                    };
                    let _ =
                        window.upgrade_in_event_loop(move |ui| finish_import(&handle, &ui, failed));
                    return;
                }
            };
            let result = lively_ui::imports::bulk(
                &files,
                Path::new(&root),
                &paths,
                &culture,
                &stop,
                |completed, total, file| {
                    let name = file.file_name().unwrap_or_default().to_string_lossy();
                    let label = if multiple {
                        format!("{}%", 100 * completed / total)
                    } else {
                        name.into_owned()
                    };
                    let fraction = (100 * completed / total) as f32 / 100.;
                    let _ = window.upgrade_in_event_loop(move |ui| {
                        ui.set_import_label(label.into());
                        ui.set_import_fraction(fraction);
                    });
                },
            );
            let _ = window.upgrade_in_event_loop(move |ui| finish_import(&handle, &ui, result));
        });
    match spawned {
        Ok(thread) => state.import = Some((cancel, thread)),
        Err(error) => {
            ui.set_import_active(false);
            ui.set_notification(error.to_string().into());
        }
    }
}

fn finish_import(app: &App, ui: &MainWindow, result: lively_ui::imports::Imported) {
    ui.set_import_active(false);
    let mut state = app.state();
    state.import = None;
    let added = !result.entries.is_empty();
    for entry in result.entries {
        state.library.entries.retain(|old| old.id != entry.id);
        state.library.entries.push(entry);
    }
    let failures = result
        .failed
        .iter()
        .map(|(file, reason)| {
            let reason = if reason == lively_ui::imports::NOT_A_PACKAGE {
                state.text("LivelyExceptionNotLivelyZip")
            } else {
                reason.clone()
            };
            if !ui.get_import_cancellable() {
                return reason;
            }
            let name = file.file_name().unwrap_or_default().to_string_lossy();
            format!("{name}: {reason}")
        })
        .collect::<Vec<_>>();
    refresh_library(ui, &state);
    let done = state.text("TextCompleted");
    drop(state);
    reload_thumbnails(app, ui);
    if !failures.is_empty() {
        ui.set_notification(failures.join("\n").into());
    } else if added {
        ui.set_notification(done.into());
    }
}

pub fn cancel_import(app: &App) {
    if let Some((cancel, _)) = &app.state().import {
        cancel.store(true, Ordering::Relaxed);
    }
}

/// Stop a running import or conversion so no half item stays behind.
pub fn finish_before_exit(app: &App) {
    let (import, converting) = {
        let mut state = app.state();
        (state.import.take(), state.converting.take())
    };
    if let Some((cancel, thread)) = import {
        cancel.store(true, Ordering::Relaxed);
        let _ = thread.join();
    }
    if let Some((cancel, thread)) = converting {
        cancel.store(true, Ordering::Relaxed);
        let _ = thread.join();
    }
}

/// Whether files dropped now would be imported.
pub fn takes_files(ui: &MainWindow) -> bool {
    ["Library", "Add wallpaper"].contains(&ui.get_page().as_str())
        && ui.get_preview_session().is_empty()
}

/// A file dropped on the window (LIB-15, LIB-16).
pub fn dropped(app: &App, file: PathBuf) {
    if file.extension().is_none_or(|ext| ext.is_empty()) {
        return;
    }
    app.state().dropped.push(file);
    let app = app.clone();
    DROP.with(|timer| {
        timer.start(
            slint::TimerMode::SingleShot,
            std::time::Duration::from_millis(100),
            move || {
                let files = std::mem::take(&mut app.state().dropped);
                let Some(ui) = app.window.upgrade() else {
                    return;
                };
                if takes_files(&ui) {
                    import_files(&app, &ui, files);
                }
            },
        );
    });
}
