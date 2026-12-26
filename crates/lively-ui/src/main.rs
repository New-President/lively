// Without a console, so that Windows starts no conhost.exe beside the interface.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

slint::include_modules!();
#[cfg(all(test, windows))]
#[allow(dead_code)]
#[path = "../tests/common/mod.rs"]
mod common;
mod depth_download;
#[path = "ui_model.rs"]
mod ui_model;
mod window_depth;
mod window_events;
mod window_gallery;
mod window_library;
mod window_offers;
mod window_screensaver;

use lively_ui::core_commands::{CoreCommand, read_commands};
use lively_ui::worker::{Command, Queue, Reply, SettingsBundle, Worker};
use serde_json::{Value, json};
use slint::winit_030::WinitWindowAccessor;
use slint::{ComponentHandle, Model, ModelRc, VecModel};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard};

/// `AppTheme` value of `UIMode.normal`, the only mode with animated tiles.
const UI_MODE_NORMAL: i32 = 0;
const ARRANGEMENT_PER_SCREEN: i32 = 0;

#[derive(Default)]
struct State {
    gallery: window_gallery::GalleryState,
    offers: window_offers::OfferState,
    depth: window_depth::DepthState,
    settings: lively_models::SettingsModel,
    resources: Option<lively_ui::Resources>,
    context: lively_ui::settings_controls::Context,
    library: lively_ui::LibraryViewModel,
    library_root: Option<String>,
    displays: Vec<lively_ipc::display::ScreenData>,
    selected_display: usize,
    /// The display picked in the screensaver tab; `None`: the library's.
    screensaver_selected: Option<usize>,
    /// The library chooses a screensaver wallpaper (SCR-28).
    screensaver_picking: bool,
    columns: usize,
    ready: bool,
    /// Settings changes sent to the worker and not yet answered.
    saving: usize,
    closing: bool,
    customise: Option<lively_ui::CustomiseViewModel>,
    /// The next property reply opens the panel.
    opening_customise: bool,
    /// PROP-37: `--trayWidget` has already dispatched its initial Customise load.
    tray_widget_opened: bool,
    /// The last slider position of a drag, not sent yet.
    live: Option<(String, String)>,
    thumbnails: std::collections::BTreeMap<String, lively_ui::thumbnails::Thumbnail>,
    /// The pictures of the themes on the General page, by folder; `None` while it is read.
    theme_pictures: std::collections::BTreeMap<String, Option<lively_ui::thumbnails::Thumbnail>>,
    /// Positions of the tiles in view, and the wallpapers there.
    tiles_in_view: std::ops::Range<usize>,
    in_view: std::collections::HashSet<String>,
    hover: Option<String>,
    animation: Option<Animation>,
    /// Wallpaper waiting for the user to choose a display.
    pending: Option<String>,
    pickers: lively_ui::pickers::DialogQueue<PickerJob>,
    /// Tests answer the native dialogs themselves (UI-24).
    #[cfg(test)]
    picker_fake: Option<PickerFake>,
    /// Tests intercept external URL opens (UI-12) without launching a browser.
    #[cfg(test)]
    url_opener_fake: Option<UrlOpenerFake>,
    release_cancel: Option<tokio::sync::oneshot::Sender<()>>,
    /// The tip that points at the control panel was shown by this window (UI-10). A settings
    /// read that was under way when the flag was stored can bring the old value back, so the
    /// window also remembers by itself.
    control_panel_tip_shown: bool,
    /// The running wallpapers were read once: later changes bounce the control-panel button.
    running_read: bool,
    rules: lively_ipc::settings::AppRulesSettings,
    rules_ready: bool,
    rules_busy: bool,
    /// What the application picker adds to.
    app_target: AppTarget,
    apps: Vec<lively_ui::apps::App>,
    music: lively_ui::music_exclusion::Rules,
    running: Vec<lively_ipc::desktop::GetWallpapersResponse>,
    /// Language of the wallpaper texts in the library.
    culture: String,
    /// Changes that arrived while the window was minimized.
    stale_wallpapers: bool,
    stale_displays: bool,
    /// A program waiting for its command line.
    pending_program: Option<PathBuf>,
    /// An animated `.webp` waiting for conversion confirmation (LIB-22).
    pending_convert: Option<PathBuf>,
    converting: Option<(
        Arc<std::sync::atomic::AtomicBool>,
        std::thread::JoinHandle<()>,
    )>,
    dropped: Vec<PathBuf>,
    import: Option<(
        Arc<std::sync::atomic::AtomicBool>,
        std::thread::JoinHandle<()>,
    )>,
    /// True from "start-update" until the core answers it: the interface's own update
    /// run (UI-17), as upstream's `IsUpdateDownloading`. Not derived from the wire status.
    update_downloading: bool,
    /// Page to return to if the user chooses "Wait" on the close-during-download dialog.
    close_return_page: String,
    /// Page to return to when leaving the inner Customise page (UI-27).
    customise_return_page: String,
}

/// What a test answers a native dialog with.
#[cfg(test)]
type PickerFake = Arc<dyn Fn(&PickerRequest) -> Result<Picked, lively_ui::UiError> + Send + Sync>;

/// What a test records when the UI opens a web page (UI-12).
#[cfg(test)]
type UrlOpenerFake = Arc<dyn Fn(&str) -> Result<(), lively_ui::UiError> + Send + Sync>;

#[derive(Default, Clone, Copy, PartialEq, Eq)]
enum AppTarget {
    #[default]
    PauseRule,
    MusicExclusion,
}

impl AppTarget {
    fn page(self) -> &'static str {
        match self {
            Self::PauseRule => "App rules",
            Self::MusicExclusion => "App exclusion",
        }
    }
}

struct Animation {
    id: String,
    frames: Vec<lively_ui::thumbnails::Frame>,
    next: usize,
}

impl State {
    /// Whether the tip that points at the control panel was shown, now or on an earlier day.
    fn tip_shown(&self) -> bool {
        self.settings.control_panel_opened || self.control_panel_tip_shown
    }
    fn text(&self, key: &str) -> String {
        self.resources
            .as_ref()
            .map_or_else(String::new, |resources| resources.get(key).into())
    }
    fn library_root(&self) -> Option<String> {
        lively_ui::library::root(&self.settings)
    }
    fn metadata_culture(&self) -> String {
        lively_ui::localization::metadata_culture(
            self.settings.language.as_deref().unwrap_or_default(),
        )
    }
    fn selected_screen(&self) -> Option<lively_ipc::display::ScreenData> {
        self.displays.get(self.selected_display).cloned()
    }
    /// Whether any wallpaper, depth-model, or app-update download is currently active (UI-17, LIB-56).
    fn active_downloads(&self) -> bool {
        window_gallery::is_downloading(self)
            || window_offers::is_downloading(self)
            || window_depth::is_downloading(self)
            || self.update_downloading
    }
}

thread_local! {
    static LIVE_PREVIEW: std::cell::RefCell<Option<lively_ui::live_preview::LivePreview>> = const { std::cell::RefCell::new(None) };
    static CHANGELOG_VIEW: std::cell::RefCell<Option<lively_ui::changelog_webview::ChangelogWebView>> = const { std::cell::RefCell::new(None) };
    /// Left, top, width and height of the preview area, in logical pixels.
    static PREVIEW_AREA: std::cell::Cell<[f32; 4]> = const { std::cell::Cell::new([0.; 4]) };
    /// The releases that the Updates page has fetched last.
    #[cfg(windows)]
    static CHANGELOG_RELEASES: std::cell::RefCell<Option<Vec<lively_ui::changelog::Release>>> = const { std::cell::RefCell::new(None) };
    /// The same of the changelog on the Updates page.
    static CHANGELOG_AREA: std::cell::Cell<[f32; 4]> = const { std::cell::Cell::new([0.; 4]) };
    static ANIMATOR: slint::Timer = slint::Timer::default();
    static LIVE: slint::Timer = slint::Timer::default();
    static CLOSER: slint::Timer = slint::Timer::default();
}

/// What the callbacks share. Replies arrive on the event loop.
#[derive(Clone)]
struct App {
    state: Arc<Mutex<State>>,
    queue: Queue,
    pipe: String,
    /// An isolated data folder (tests); `None`: `LIVELY_DATA_DIR`, else the product's profile.
    data_root: Option<std::path::PathBuf>,
    window: slint::Weak<MainWindow>,
}

impl App {
    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().expect("window state")
    }

    fn send(&self, command: Command) {
        self.send_then(command, |_, _, _| {});
    }

    /// `then` runs after the reply was applied, with whether it succeeded.
    fn send_then(
        &self,
        command: Command,
        then: impl FnOnce(&App, &MainWindow, bool) + Send + 'static,
    ) {
        let creation = matches!(
            command,
            Command::Create { .. } | Command::AddUrl { .. } | Command::Edit { .. }
        );
        let app = self.clone();
        let sent = self.queue.send(command, move |result| {
            let window = app.window.clone();
            let _ = window.upgrade_in_event_loop(move |ui| {
                let succeeded = match result {
                    Ok(reply) => {
                        apply_reply(&app, &ui, reply);
                        true
                    }
                    Err(error) => {
                        if creation {
                            finish_preview(&ui);
                        }
                        ui.set_notification(error.0.into());
                        false
                    }
                };
                then(&app, &ui, succeeded);
            });
        });
        if let (Err(error), Some(ui)) = (sent, self.window.upgrade()) {
            ui.set_notification(error.0.into());
        }
    }

    /// Send a command that changes settings; the controls stay disabled until
    /// the core has answered.
    fn save(&self, command: Command) {
        {
            let mut state = self.state();
            if !state.ready {
                if let Some(ui) = self.window.upgrade() {
                    ui.set_notification(state.text("PleaseWait.Text").into());
                }
                return;
            }
            state.saving += 1;
        }
        if let Some(ui) = self.window.upgrade() {
            ui.set_settings_busy(true);
            ui.set_notification(Default::default());
        }
        self.send_then(command, |app, ui, succeeded| {
            let mut state = app.state();
            state.saving = state.saving.saturating_sub(1);
            ui.set_settings_busy(state.saving > 0);
            if !succeeded {
                // Put the controls back to what is stored.
                refresh_control_panel(ui, &state);
                refresh_settings(ui, &state, ui.get_page().as_str());
            }
        });
    }

    fn edit(&self, key: &str, input: impl Into<String>) {
        self.save(Command::EditSetting {
            key: key.into(),
            input: input.into(),
        });
    }

    fn open_url(&self, target: &str) -> Result<(), lively_ui::UiError> {
        #[cfg(test)]
        if let Some(fake) = self.state().url_opener_fake.clone() {
            return fake(target);
        }
        lively_ui::shell::open(target)
    }

    fn open_screensaver_settings(&self) -> Result<(), lively_ui::UiError> {
        #[cfg(test)]
        if let Some(fake) = self.state().url_opener_fake.clone() {
            return fake("screensaver:windows");
        }
        lively_ui::shell::screensaver_settings()
    }

    fn open_folder(&self, folder: &Path) -> Result<(), lively_ui::UiError> {
        #[cfg(test)]
        if let Some(fake) = self.state().url_opener_fake.clone() {
            return fake(&format!("folder:{}", folder.display()));
        }
        lively_ui::shell::open_folder(folder)
    }

    fn reveal(&self, target: &Path) -> Result<(), lively_ui::UiError> {
        #[cfg(test)]
        if let Some(fake) = self.state().url_opener_fake.clone() {
            return fake(&format!("reveal:{}", target.display()));
        }
        lively_ui::shell::reveal(target)
    }
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    #[cfg(windows)]
    lively_common::platform::system::refuse_foreign_dlls();
    #[cfg(windows)]
    lively_ui::warm_up::start();
    if let Ok(paths) = lively_ui::profile_paths(None) {
        lively_ui::install_panic_log(paths.log_dir_ui);
    }
    let args = lively_ui::StartArgs::parse(std::env::args().skip(1)).map_err(|e| e.0)?;
    let test_pipe = std::env::var("LIVELY_UI_TEST_PIPE");
    let pipe = test_pipe
        .clone()
        .unwrap_or(lively_ipc::default_pipe_name()?);
    // UI-21: without a core there is nothing to show, so no window is built either.
    if let Err(error) = require_core(&pipe) {
        eprintln!("{error}");
        // A test pipe is the test's own: a modal box would hold its process.
        if test_pipe.is_err() {
            lively_ui::shell::message_box("Rustly Wallpaper", window_events::NO_CORE);
        } else {
            eprintln!("{}", window_events::NO_CORE);
        }
        std::process::exit(1);
    }
    let window = MainWindow::new()?;
    window.set_running_as_admin(lively_ui::shell::is_elevated());
    #[cfg(windows)]
    own_title_bar(&window);
    if args.tray_widget {
        window.set_tray_widget(true);
        position_tray_widget(&window);
    } else {
        restore_window_bounds(&window, None);
    }
    if let Some(page) = args.start_page() {
        window.set_page(page.into());
    }
    let options = lively_ui::worker::WorkerOptions {
        read_ahead: true,
        ..Default::default()
    };
    let worker = Worker::spawn_with(pipe.clone(), options).map_err(|e| e.0)?;
    let app = App {
        state: Arc::new(Mutex::new(State {
            columns: 3,
            ..Default::default()
        })),
        queue: worker.queue().map_err(|e| e.0)?,
        pipe,
        data_root: None,
        window: window.as_weak(),
    };
    // The catalogue of the saved language replaces this once settings arrive.
    if let Ok(resources) = lively_ui::localization::load("") {
        window.set_text(ui_model::ui_text(&resources));
        window.set_nav_labels(ui_model::nav_labels(&resources));
    }
    connect(&window, &app);
    if let Some(page) = args.start_page() {
        window.invoke_navigate(page.into());
    }
    app.send(Command::SettingsUi);
    app.send(Command::Running);
    window_events::update_status(&app);
    let events = window_events::listen(&app).map_err(|e| e.0)?;
    let weak = window.as_weak();
    let stdin_app = app.clone();
    std::thread::Builder::new()
        .name("lively-ui-stdin".into())
        .spawn(move || {
            // Deliberately detached: stdin can remain blocked while the user
            // closes the window. Process teardown releases the OS read handle.
            if let Err(error) =
                follow_core_commands(&weak, Some(&stdin_app), std::io::stdin().lock())
            {
                eprintln!("UI command input: {error}");
            }
        })?;
    window.run()?;
    if !args.tray_widget {
        save_window_bounds(&window, app.data_root.as_deref());
    }
    stop_release(&app);
    window_library::finish_before_exit(&app);
    drop(events);
    drop(worker);
    Ok(())
}

/// UI-20: apply the core's lines (`WM SHOW`, `LM SHOWBUSY` and the others) on the event loop,
/// in order, until the stream ends or the event loop has closed.
fn follow_core_commands(
    window: &slint::Weak<MainWindow>,
    app: Option<&App>,
    input: impl std::io::BufRead,
) -> std::io::Result<()> {
    read_commands(input, |command| {
        if command == CoreCommand::ReloadSettings {
            if let Some(app) = app {
                app.send(Command::SettingsUi);
            }
            return window.upgrade_in_event_loop(|_| {}).is_ok();
        }
        window
            .upgrade_in_event_loop(move |ui| apply_core_command(&ui, command))
            .is_ok()
    })
}

/// The UI is only a window onto a running core (UI-21).
fn require_core(pipe: &str) -> Result<(), Box<dyn std::error::Error>> {
    lively_ipc::runtime()?.block_on(async {
        lively_ipc::connect(pipe, std::time::Duration::from_secs(3))
            .await
            .map(drop)
    })?;
    Ok(())
}

fn connect(window: &MainWindow, app: &App) {
    let handle = app.clone();
    window.on_resize_columns(move |columns| {
        handle.state().columns = columns.max(1) as usize;
        if let Some(ui) = handle.window.upgrade() {
            refresh_library(&ui, &handle.state());
            reload_thumbnails(&handle, &ui);
        }
    });
    let handle = app.clone();
    window.on_navigate(move |page| {
        if let Some(ui) = handle.window.upgrade() {
            stop_animation(&handle, &ui);
            let state = handle.state();
            if page == "Add wallpaper" {
                ui.set_url_text(state.settings.saved_url.clone().unwrap_or_default().into());
            }
            refresh_control_panel(&ui, &state);
            refresh_settings(&ui, &state, page.as_str());
            if ["Updates", "About"].contains(&page.as_str()) {
                refresh_updates(&ui, &state);
            }
            if page == "Updates" {
                sync_changelog_webview(&ui, &state, &handle);
            } else {
                close_changelog_webview();
            }
            drop(state);
            if page == "General" {
                load_theme_pictures(&handle);
            }
            if page == "Updates" {
                handle.send(Command::UpdateStatus);
            }
            window_screensaver::navigated(&handle, &ui, page.as_str());
            window_gallery::navigated(&handle, &ui, page.as_str());
        }
    });
    let handle = app.clone();
    window.on_search(move |query| {
        if let Some(ui) = handle.window.upgrade() {
            stop_animation(&handle, &ui);
            handle.state().library.query = query.into();
            refresh_library(&ui, &handle.state());
            reload_thumbnails(&handle, &ui);
        }
    });
    let handle = app.clone();
    window.on_set_filter(move |index| {
        if let Some(ui) = handle.window.upgrade() {
            stop_animation(&handle, &ui);
            let mut state = handle.state();
            // The first one is "all".
            state.library.category = (index as usize)
                .checked_sub(1)
                .and_then(|index| state.library.categories().into_keys().nth(index));
            refresh_library(&ui, &state);
            drop(state);
            reload_thumbnails(&handle, &ui);
        }
    });
    let handle = app.clone();
    window.on_set_sort(move |index| {
        if let Some(ui) = handle.window.upgrade() {
            stop_animation(&handle, &ui);
            let mut state = handle.state();
            state.library.sort = if index == 1 {
                lively_ui::SortOrder::Author
            } else {
                lively_ui::SortOrder::Title
            };
            ui.set_sort(index);
            refresh_library(&ui, &state);
            drop(state);
            reload_thumbnails(&handle, &ui);
        }
    });
    let handle = app.clone();
    window.on_search_settings(move |_| {
        if let Some(ui) = handle.window.upgrade() {
            refresh_settings(&ui, &handle.state(), ui.get_page().as_str());
            load_theme_pictures(&handle);
        }
    });
    let weak = window.as_weak();
    window.on_page_changed(move || {
        if weak.upgrade().is_some_and(|ui| ui.get_page() != "Updates") {
            close_changelog_webview();
        }
    });
    let weak = window.as_weak();
    window.on_changelog_area(move |left, top, width, height| {
        CHANGELOG_AREA.set([left, top, width, height]);
        if let Some(ui) = weak.upgrade() {
            place_changelog(&ui);
        }
    });
    // Segoe Fluent Icons came with Windows 11; its predecessor has the same code points.
    if lively_ui::title_bar::windows_build() < 22000 {
        window
            .global::<Look>()
            .set_icon_font("Segoe MDL2 Assets".into());
    }
    let handle = app.clone();
    window.on_thumbnail_range(move |start, count| {
        if let Some(ui) = handle.window.upgrade() {
            let start = start.max(0) as usize;
            handle.state().tiles_in_view = start..start + count.max(0) as usize;
            load_thumbnails(&handle, &ui, false);
        }
    });
    let handle = app.clone();
    window.on_tile_hover(move |id, hovered| {
        if let Some(ui) = handle.window.upgrade() {
            tile_hover(&handle, &ui, id.as_str(), hovered);
        }
    });
    let handle = app.clone();
    window.on_pick_wallpaper(move || launch_picker(&handle, PickerRequest::Wallpapers));
    let handle = app.clone();
    window.on_pick_property(move |name, kind| {
        launch_picker(
            &handle,
            PickerRequest::Property {
                name: name.into(),
                kind: match kind.as_str() {
                    "eyedropper" => PropertyPick::EyeDropper { dark: false },
                    _ => PropertyPick::Folder,
                },
            },
        );
    });
    let weak = window.as_weak();
    window.on_preview_viewport(move |left, top, width, height| {
        PREVIEW_AREA.set([left, top, width, height]);
        if let Some(ui) = weak.upgrade() {
            update_preview_surface(&ui);
        }
    });
    let handle = app.clone();
    window.on_preview_decision(move |accept| preview_decision(&handle, accept));
    let weak = window.as_weak();
    window.on_preview_edited(move || {
        if let Some(ui) = weak.upgrade() {
            limit_preview(&ui);
        }
    });
    let handle = app.clone();
    window.on_escape(move || escape(&handle));
    let handle = app.clone();
    window.on_rule_remove(move |index| {
        change_rules(&handle, |rules| {
            lively_ui::app_rules::remove(rules, index as usize)
        })
    });
    let handle = app.clone();
    window.on_music_remove(move |index| remove_music_rule(&handle, index));
    let handle = app.clone();
    window.on_edit(move |key, input| {
        if key == lively_ui::settings_controls::RELEASE_CHANNEL {
            ask_release(&handle, input.as_str());
        } else {
            handle.edit(&key, input.as_str());
        }
    });
    let handle = app.clone();
    window.on_activate(move |key| activate(&handle, &key));
    let handle = app.clone();
    window.on_select_display(move |index| select_display(&handle, index));
    let handle = app.clone();
    window.on_action(move |action, id| perform(&handle, &action, id.as_str()));
    let handle = app.clone();
    window.on_property_change(move |name, text| {
        // The final value replaces a pending drag position.
        handle.state().live = None;
        change_property(&handle, &name, &text);
    });
    let handle = app.clone();
    window.on_property_live(move |name, text| drag_property(&handle, name.into(), text.into()));
    let hex = window.global::<Hex>();
    hex.on_parse(|text| hex_color(&text).unwrap_or_default());
    hex.on_format(ui_model::hex);
    hex.on_channel(|text| color_channel(&text).map_or(-1, i32::from));
    let handle = app.clone();
    window.on_property_delete(move |name, file| {
        handle.send(Command::DeletePropertyFile {
            name: name.into(),
            file: file.into(),
        });
    });
    let handle = app.clone();
    window
        .window()
        .on_close_requested(move || close_requested(&handle));
    let handle = app.clone();
    window.on_import_cancel(move || window_library::cancel_import(&handle));
    window_events::watch(window, app);
}

fn apply_reply(app: &App, ui: &MainWindow, reply: Reply) {
    match reply {
        Reply::SettingsUi(bundle) => apply_bundle(app, ui, *bundle),
        Reply::Library { entries, warnings } => {
            stop_animation(app, ui);
            let mut state = app.state();
            state.library.entries = entries;
            ui.set_library_loaded(true);
            refresh_library(ui, &state);
            window_gallery::library_changed(ui, &state);
            drop(state);
            reload_thumbnails(app, ui);
            for warning in warnings {
                eprintln!("Library scan: {warning}");
            }
        }
        Reply::Displays(reply) => {
            let mut state = app.state();
            state.displays = reply.screens;
            refresh_displays(ui, &state);
            drop(state);
            window_screensaver::refresh(app);
        }
        Reply::Created(entry) => {
            let id = entry.id.clone();
            show_saved(app, ui, entry);
            // A new item goes straight to the desktop (LIB-30).
            let display = app.state().selected_screen().map(|screen| screen.device_id);
            if let Some(display) = display {
                set_wallpaper(app, id, display);
            }
        }
        Reply::Edited(entry) => show_saved(app, ui, entry),
        Reply::Running(running) => {
            let mut state = app.state();
            let changed = window_events::changed(&state, &running);
            state.running = running;
            state.running_read = true;
            window_events::show_running(ui, &state);
            drop(state);
            if changed && lively_ui::shell::animations_enabled() {
                ui.set_hops(ui.get_hops() + 1);
            }
            maybe_open_tray_widget_customise(app, ui);
            window_screensaver::refresh(app);
        }
        Reply::FolderSize { folder, bytes } => {
            if ui.get_selected_wallpaper() == folder.as_str() {
                ui.set_details_size(window_library::size_text(bytes).into());
            }
        }
        Reply::Deleted(id) => {
            let mut state = app.state();
            let gallery_id = state
                .library
                .entries
                .iter()
                .find(|entry| entry.id == id)
                .map(|entry| entry.gallery_id.clone())
                .unwrap_or_default();
            window_gallery::deleted(&mut state, &id, &gallery_id);
            state.library.entries.retain(|entry| entry.id != id);
            refresh_library(ui, &state);
            ui.set_page("Library".into());
            ui.set_notification(state.text("TextCompleted").into());
        }
        Reply::Customise(vm) => {
            let mut state = app.state();
            // A change answered after the user left must not bring the panel back.
            let shown = ui.get_page() == "Customise"
                && state
                    .customise
                    .as_ref()
                    .is_some_and(|open| open.wallpaper == vm.wallpaper);
            if !std::mem::take(&mut state.opening_customise) && !shown {
                return;
            }
            ui.set_property_error(Default::default());
            ui.set_property_empty(vm.controls.is_empty());
            if let Some(index) = state
                .displays
                .iter()
                .position(|display| display.device_id == vm.display)
            {
                state.selected_display = index;
                ui.set_display_index(index as i32);
            }
            refresh_controls(ui, &vm);
            let target = Path::new(&vm.wallpaper);
            let title = state
                .library
                .entries
                .iter()
                .find(|entry| {
                    Path::new(&entry.id) == target || entry.id.eq_ignore_ascii_case(&vm.wallpaper)
                })
                .map(|entry| lively_ui::customise_title(&entry.title))
                .unwrap_or_default();
            ui.set_customise_title(title.into());
            state.customise = Some(*vm);
            ui.set_settings(ModelRc::default());
            ui.set_page("Customise".into());
        }
        Reply::CustomiseFailed(error) => {
            let mut state = app.state();
            state.opening_customise = false;
            state.customise = None;
            ui.set_customise_title(Default::default());
            ui.set_controls(ModelRc::default());
            ui.set_property_empty(false);
            ui.set_property_error(error.into());
            ui.set_settings(ModelRc::default());
            ui.set_page("Customise".into());
        }
        Reply::Thumbnails { images, warnings } => {
            show_thumbnails(ui, &mut app.state(), images);
            if !warnings.is_empty() {
                ui.set_notification(warnings.join("\n").into());
            }
        }
        Reply::Animation { id, frames } => {
            let mut state = app.state();
            if state.hover.as_deref() == Some(id.as_str()) && !frames.is_empty() {
                state.animation = Some(Animation {
                    id,
                    frames,
                    next: 0,
                });
                drop(state);
                animate(app.clone());
            }
        }
        Reply::ScreensaverTab(tab) => window_screensaver::show(app, ui, *tab),
        Reply::WebView2Installed(installed) => {
            ui.set_webview_installing(false);
            if installed {
                // `--appUpdate true`: the window starts again and finds the runtime.
                app.send(Command::RestartUi {
                    arguments: "--appUpdate true".into(),
                });
            } else if let Err(error) = app.open_url(lively_ui::webview::DOWNLOAD_URL) {
                ui.set_notification(error.0.into());
            }
        }
        Reply::Cancelled => finish_preview(ui),
        Reply::Done => ui.set_notification(app.state().text("TextCompleted").into()),
        Reply::Settings(settings) => app.state().settings = *settings,
        Reply::Update(update) => {
            apply_update_reply(ui, &app.state(), &update);
            if ui.get_page() == "Updates" {
                let title = app.state().text("TitleUpdates");
                ui.set_notification(format!("{title} {}", update.version).into());
            }
        }
        Reply::Rules(rules) => {
            let mut state = app.state();
            state.rules = rules;
            state.rules_ready = true;
            refresh_rules(ui, &state);
        }
        Reply::Apps(apps) => {
            let mut state = app.state();
            state.apps = apps;
            ui.set_apps_busy(false);
            // As upstream, the first entry is preselected.
            ui.set_app_selected(if state.apps.is_empty() { -1 } else { 0 });
            refresh_apps(ui, &state);
        }
        Reply::App(picked) => {
            let mut state = app.state();
            state.apps.push(*picked);
            ui.set_app_selected(state.apps.len() as i32 - 1);
            refresh_apps(ui, &state);
        }
        Reply::MusicRules {
            rules,
            restart_needed,
        } => {
            let mut state = app.state();
            state.music = rules;
            state.context.music_restart_needed = restart_needed;
            ui.set_apps_busy(false);
            ui.set_music_restart_needed(restart_needed);
            refresh_music(ui, &state);
        }
    }
}

/// A new or edited item joins the grid.
fn show_saved(app: &App, ui: &MainWindow, entry: lively_ui::LibraryEntry) {
    finish_preview(ui);
    let title = entry.title.clone();
    let mut state = app.state();
    state.library.entries.retain(|old| old.id != entry.id);
    state.thumbnails.remove(&entry.id);
    state.library.entries.push(entry);
    refresh_library(ui, &state);
    let done = state.text("TextCompleted");
    drop(state);
    ui.set_page("Library".into());
    ui.set_settings(ModelRc::default());
    reload_thumbnails(app, ui);
    ui.set_notification(format!("{done} {title}").into());
}

/// Show the settings, texts and background the worker just read.
fn apply_bundle(app: &App, ui: &MainWindow, bundle: SettingsBundle) {
    let mut state = app.state();
    let previous_url = state.settings.saved_url.as_deref().unwrap_or_default();
    if ui.get_page() == "Add wallpaper" && ui.get_url_text() == previous_url {
        ui.set_url_text(
            bundle
                .settings
                .saved_url
                .as_deref()
                .unwrap_or_default()
                .into(),
        );
    }
    state.settings = *bundle.settings;
    // UI-36: turning animations off puts the card that is playing back to its still picture.
    let stop_clip = state.settings.ui_mode.0 != UI_MODE_NORMAL
        && (state.hover.is_some() || state.animation.is_some());
    state.context = bundle.context;
    state.ready = true;
    ui.set_music_restart_needed(state.context.music_restart_needed);
    state.displays = state.context.displays.clone();
    ui.set_theme(state.settings.application_theme.0);
    ui.set_text(ui_model::ui_text(&bundle.resources));
    ui.set_nav_labels(ui_model::nav_labels(&bundle.resources));
    state.resources = Some(bundle.resources);
    if state.context.core_initialized == Some(false) {
        ui.set_error_message(
            lively_ui::events::error_text(0, &state.text("LivelyExceptionWorkerWSetupFail")).into(),
        );
    }
    ui.set_has_background(bundle.background.is_some());
    ui.set_background_picture(
        bundle
            .background
            .as_ref()
            .map_or_else(slint::Image::default, |picture| picture.image()),
    );
    ui.set_update_banner(state.settings.is_updated_notify);
    ui.global::<Look>().set_motion(
        state.settings.ui_mode.0 == UI_MODE_NORMAL && lively_ui::shell::animations_enabled(),
    );
    if ui.get_page() != "Customise" {
        let saved = state
            .settings
            .selected_display
            .as_ref()
            .and_then(|display| display.device_id.clone());
        state.selected_display = state
            .displays
            .iter()
            .position(|d| Some(&d.device_id) == saved.as_ref())
            .or_else(|| state.displays.iter().position(|d| d.is_primary))
            .unwrap_or(0);
    }
    refresh_displays(ui, &state);
    refresh_control_panel(ui, &state);
    refresh_settings(ui, &state, ui.get_page().as_str());
    // A hint set when the change was sent stays on screen.
    if let Some(warning) = bundle.warning {
        ui.set_notification(warning.into());
    }
    // Titles follow the language too (LIB-07).
    let root = state.library_root();
    let culture = state.metadata_culture();
    let rescan = root != state.library_root || culture != state.culture;
    state.library_root.clone_from(&root);
    state.culture = culture;
    if rescan {
        state.thumbnails.clear();
    }
    window_events::show_running(ui, &state);
    drop(state);
    if stop_clip {
        stop_animation(app, ui);
    }
    window_screensaver::refresh(app);
    if ui.get_page() == "General" {
        load_theme_pictures(app);
    }
    window_gallery::start(app);
    maybe_open_tray_widget_customise(app, ui);
    if let (true, Some(root)) = (rescan, root) {
        app.send(Command::Library { root });
    }
}

/// PROP-37: when launched with `--trayWidget`, automatically open the standalone Customise
/// view for the primary display's running customisable wallpaper (falling back to the first
/// eligible running wallpaper).
fn maybe_open_tray_widget_customise(app: &App, ui: &MainWindow) {
    if !ui.get_tray_widget() {
        return;
    }
    let command = {
        let mut state = app.state();
        if !state.ready || state.tray_widget_opened || state.opening_customise {
            return;
        }
        let Some(library_root) = state.library_root() else {
            return;
        };
        if let Some((wallpaper, selected)) =
            lively_ui::property_target::select_tray_widget_target(&state.displays, &state.running)
        {
            if let Some(index) = state
                .displays
                .iter()
                .position(|d| d.device_id == selected.device_id)
            {
                state.selected_display = index;
                ui.set_display_index(index as i32);
            }
            ui.set_controls(ModelRc::default());
            ui.set_property_empty(false);
            state.tray_widget_opened = true;
            state.opening_customise = true;
            state.customise_return_page.clear();
            Some(Command::OpenProperties {
                wallpaper,
                library_root,
                selected,
                arrangement: state.settings.wallpaper_arrangement,
            })
        } else {
            ui.set_property_empty(true);
            None
        }
    };
    if let Some(command) = command {
        app.send(command);
    }
}

fn refresh_displays(ui: &MainWindow, state: &State) {
    ui.set_displays(ModelRc::new(VecModel::from(
        state
            .displays
            .iter()
            .map(|d| d.display_name.clone().into())
            .collect::<Vec<_>>(),
    )));
    ui.set_display_index(state.selected_display as i32);
    if ui.get_page() == "Choose display" {
        let displays: Vec<_> = state
            .displays
            .iter()
            .map(lively_ui::screensaver::monitor)
            .collect();
        let bounds: Vec<_> = displays.iter().map(|display| display.bounds).collect();
        let (positions, aspect) =
            lively_ui::screensaver::placements(lively_models::WallpaperArrangement::per, &bounds);
        let tiles: Vec<_> = displays
            .iter()
            .zip(positions)
            .map(|(display, position)| window_screensaver::display_tile(display, position))
            .collect();
        ui.set_chooser_tiles(ModelRc::new(VecModel::from(tiles)));
        ui.set_chooser_aspect(aspect);
    }
}

fn refresh_rules(ui: &MainWindow, state: &State) {
    ui.set_rules(ModelRc::new(VecModel::from(
        lively_ui::app_rules::listed(&state.rules)
            .into_iter()
            .map(Into::into)
            .collect::<Vec<slint::SharedString>>(),
    )));
    ui.set_rules_ready(state.rules_ready);
    ui.set_rules_busy(state.rules_busy);
}

fn change_rules(
    app: &App,
    change: impl FnOnce(
        &lively_ipc::settings::AppRulesSettings,
    ) -> Result<lively_ipc::settings::AppRulesSettings, &'static str>,
) {
    let command = {
        let state = app.state();
        if !state.rules_ready || state.rules_busy {
            return;
        }
        match change(&state.rules) {
            Ok(next) if next != state.rules => Some(Command::SaveRules(next)),
            Ok(_) => None,
            Err(key) => {
                if let Some(ui) = app.window.upgrade() {
                    ui.set_notification(state.text(key).into());
                }
                return;
            }
        }
    };
    if let Some(command) = command {
        request_rules(app, command, true);
    }
}

fn request_rules(app: &App, command: Command, saving: bool) {
    {
        let mut state = app.state();
        if state.rules_busy {
            return;
        }
        state.rules_busy = true;
        state.rules_ready = false;
        if let Some(ui) = app.window.upgrade() {
            refresh_rules(&ui, &state);
        }
    }
    let handle = app.clone();
    let result = app.queue.send(command, move |result| {
        let weak = handle.window.clone();
        let _ = weak.upgrade_in_event_loop(move |ui| {
            handle.state().rules_busy = false;
            match result {
                Ok(Reply::Rules(rules)) => {
                    apply_reply(&handle, &ui, Reply::Rules(rules));
                }
                Ok(_) => ui.set_notification(handle.state().text("TextError").into()),
                Err(error) => {
                    ui.set_notification(error.0.into());
                    // A failed save/readback can have committed. Reconcile through
                    // a fresh read, leaving editing disabled if that also fails.
                    if saving {
                        request_rules(&handle, Command::Rules, false);
                    }
                }
            }
            refresh_rules(&ui, &handle.state());
        });
    });
    if let Err(error) = result {
        let mut state = app.state();
        state.rules_busy = false;
        if let Some(ui) = app.window.upgrade() {
            refresh_rules(&ui, &state);
            ui.set_notification(error.0.into());
        }
    }
}

fn refresh_control_panel(ui: &MainWindow, state: &State) {
    let settings = &state.settings;
    ui.set_audio_volume(settings.audio_volume_global);
    ui.set_arrangement_index(settings.wallpaper_arrangement.0);
    ui.set_screensaver_type(settings.screensaver_type.0);
    ui.set_screensaver_arrangement(settings.screensaver_arragement.0);
    ui.set_pick_screen(!settings.remember_selected_screen);
}

fn refresh_settings(ui: &MainWindow, state: &State, page: &str) {
    ui.set_settings(
        state
            .resources
            .as_ref()
            .map_or_else(ModelRc::default, |resources| {
                ui_model::setting_rows(
                    &state.settings,
                    page,
                    &ui.get_settings_query(),
                    resources,
                    &state.context,
                    |folder| {
                        state
                            .theme_pictures
                            .get(folder)
                            .and_then(Option::as_ref)
                            .map_or_else(slint::Image::default, |picture| picture.image())
                    },
                )
            }),
    );
}

/// Read the pictures of the themes that were not read yet, for the tiles on the General page.
fn load_theme_pictures(app: &App) {
    let wanted: Vec<_> = {
        let mut state = app.state();
        let wanted: Vec<_> = state
            .context
            .themes
            .iter()
            .filter_map(|theme| {
                let folder = theme.directory.to_string_lossy().into_owned();
                let picture = theme.picture.as_ref()?.to_string_lossy().into_owned();
                (!state.theme_pictures.contains_key(&folder)).then_some((folder, picture))
            })
            .collect();
        for (folder, _) in &wanted {
            state.theme_pictures.insert(folder.clone(), None);
        }
        wanted
    };
    if wanted.is_empty() {
        return;
    }
    let handle = app.clone();
    let window = app.window.clone();
    // A picture that cannot be read leaves its tile with the icon.
    let _ = app.queue.send(Command::Thumbnails(wanted), move |result| {
        let _ = window.upgrade_in_event_loop(move |ui| {
            if let Ok(Reply::Thumbnails { images, .. }) = result {
                let mut state = handle.state();
                for (folder, image) in images {
                    state.theme_pictures.insert(folder, Some(image));
                }
                let page = ui.get_page();
                if lively_ui::settings_controls::PAGES.contains(&page.as_str()) {
                    refresh_settings(&ui, &state, &page);
                }
            }
        });
    });
}

fn refresh_apps(ui: &MainWindow, state: &State) {
    ui.set_running_apps(ModelRc::new(VecModel::from(
        state
            .apps
            .iter()
            .map(|app| AppRow {
                name: app.name.clone().into(),
                path: app.path.to_string_lossy().into_owned().into(),
                icon: app
                    .icon
                    .as_ref()
                    .map_or_else(slint::Image::default, |picture| picture.image()),
            })
            .collect::<Vec<_>>(),
    )));
}

fn refresh_music(ui: &MainWindow, state: &State) {
    ui.set_music_apps(ModelRc::new(VecModel::from(
        state
            .music
            .iter()
            .map(|rule| AppRow {
                name: rule.app_name.clone().unwrap_or_default().into(),
                path: rule.app_path.clone().unwrap_or_default().into(),
                icon: Default::default(),
            })
            .collect::<Vec<_>>(),
    )));
}

fn open_page(ui: &MainWindow, page: &str) {
    ui.set_settings(ModelRc::default());
    ui.set_page(page.into());
}

/// Show the application picker for `target`.
fn choose_application(app: &App, ui: &MainWindow, target: AppTarget) {
    {
        let mut state = app.state();
        state.app_target = target;
        state.apps.clear();
        refresh_apps(ui, &state);
    }
    ui.set_app_selected(-1);
    ui.set_apps_busy(true);
    open_page(ui, "Choose application");
    app.send_then(Command::RunningApps, |_, ui, succeeded| {
        if !succeeded {
            ui.set_apps_busy(false);
        }
    });
}

fn accept_application(app: &App, ui: &MainWindow) {
    let (target, picked) = {
        let state = app.state();
        let picked = usize::try_from(ui.get_app_selected())
            .ok()
            .and_then(|index| state.apps.get(index).cloned());
        (state.app_target, picked)
    };
    let Some(picked) = picked else {
        return;
    };
    open_page(ui, target.page());
    match target {
        AppTarget::PauseRule => change_rules(app, |rules| {
            lively_ui::app_rules::add_app(rules, &picked.path)
        }),
        AppTarget::MusicExclusion => app.send(Command::AddMusicRule(picked.path)),
    }
}

fn remove_music_rule(app: &App, index: i32) {
    let Ok(index) = usize::try_from(index) else {
        return;
    };
    let name = app
        .state()
        .music
        .get(index)
        .and_then(|rule| rule.app_name.clone());
    if let Some(name) = name {
        app.send(Command::RemoveMusicRule { index, name });
    }
}

/// The buttons of the settings cards and the link rows.
fn activate(app: &App, key: &str) {
    if window_gallery::activate(app, key) {
        return;
    }
    let Some(ui) = app.window.upgrade() else {
        return;
    };
    let opened = match key {
        "release:switch" => {
            switch_release(app, &ui);
            Ok(())
        }
        "release:cancel" => {
            cancel_release(app, &ui);
            Ok(())
        }
        "rules:open" | "rules:refresh" => {
            ui.set_page("App rules".into());
            ui.set_settings(ModelRc::default());
            request_rules(app, Command::Rules, false);
            Ok(())
        }
        // SCR-33: the button of the screensaver tab.
        "screensaver:settings" => {
            ui.set_page("Screensaver".into());
            ui.invoke_navigate("Screensaver".into());
            Ok(())
        }
        "rules:back" => {
            ui.set_page("Performance".into());
            ui.invoke_navigate("Performance".into());
            Ok(())
        }
        "music:open" => {
            open_page(&ui, "App exclusion");
            app.send(Command::MusicRules);
            Ok(())
        }
        "music:back" => {
            ui.set_page("Wallpaper".into());
            ui.invoke_navigate("Wallpaper".into());
            Ok(())
        }
        "apps:rules" => {
            choose_application(app, &ui, AppTarget::PauseRule);
            Ok(())
        }
        "apps:music" => {
            choose_application(app, &ui, AppTarget::MusicExclusion);
            Ok(())
        }
        "apps:browse" => {
            launch_picker(app, PickerRequest::Application);
            Ok(())
        }
        "apps:accept" => {
            accept_application(app, &ui);
            Ok(())
        }
        "apps:cancel" => {
            let page = app.state().app_target.page();
            open_page(&ui, page);
            Ok(())
        }
        "theme:open" => {
            launch_picker(app, PickerRequest::Theme);
            Ok(())
        }
        "theme:delete" => {
            app.save(Command::DeleteTheme);
            Ok(())
        }
        "screensaver:windows" => app.open_screensaver_settings(),
        "debug:show" => {
            app.send(Command::ShowDebugger);
            Ok(())
        }
        "debug:export" => {
            launch_picker(app, PickerRequest::Logs);
            Ok(())
        }
        "webview:install" => {
            if !ui.get_webview_installing() {
                ui.set_webview_installing(true);
                app.send_then(Command::InstallWebView2, |_, ui, succeeded| {
                    // A reply resets it itself; an error leaves the bar usable.
                    if !succeeded {
                        ui.set_webview_installing(false);
                    }
                });
            }
            Ok(())
        }
        "wallpapers:restart-music" => {
            app.save(Command::RestartMusicWallpapers);
            Ok(())
        }
        "wallpapers:restart-web" => {
            app.save(Command::RestartWebWallpapers);
            Ok(())
        }
        "WallpaperDir:change" => {
            if app.state().active_downloads() {
                Err(lively_ui::UiError(
                    "Wait for active downloads to finish before moving the wallpaper folder."
                        .into(),
                ))
            } else {
                launch_picker(app, PickerRequest::WallpaperDir);
                Ok(())
            }
        }
        _ => {
            let target = lively_ui::shell::open_target(key, &app.state().settings);
            target.map_or(Ok(()), |target| {
                if lively_ui::shell::opens_folder(key) {
                    app.open_folder(std::path::Path::new(&target))
                } else {
                    app.open_url(&target)
                }
            })
        }
    };
    if let Err(error) = opened {
        ui.set_notification(error.0.into());
    }
}

/// Another release channel was chosen. That installs another build, so ask first.
fn ask_release(app: &App, choice: &str) {
    let Some(ui) = app.window.upgrade() else {
        return;
    };
    let state = app.state();
    let current = if state.context.beta_build { "1" } else { "0" };
    if !state.ready || state.closing || state.context.packaged || choice == current {
        return;
    }
    let texts = lively_ui::settings_controls::other_release(&state.context);
    ui.set_release_text(state.text(&format!("{texts}.Description")).into());
    ui.set_release_question(state.text(&format!("{texts}.Header")).into());
    #[cfg(windows)]
    show_changelog(false);
}

/// The switch was refused, stopped or has failed: this build and its channel stay.
fn release_stays(ui: &MainWindow, state: &State) {
    ui.set_release_question("".into());
    ui.set_release_switching(false);
    refresh_settings(ui, state, ui.get_page().as_str());
    #[cfg(windows)]
    show_changelog(true);
}

/// Gives up a running switch; its answer then closes the dialog.
fn stop_release(app: &App) {
    if let Some(cancel) = app.state().release_cancel.take() {
        let _ = cancel.send(());
    }
}

fn cancel_release(app: &App, ui: &MainWindow) {
    stop_release(app);
    if !ui.get_release_switching() {
        release_stays(ui, &app.state());
    }
}

fn switch_release(app: &App, ui: &MainWindow) {
    let mut state = app.state();
    if !state.ready || state.closing || state.context.packaged || ui.get_release_switching() {
        return;
    }
    let beta = !state.context.beta_build;
    let (cancel, cancelled) = tokio::sync::oneshot::channel();
    state.release_cancel = Some(cancel);
    drop(state);
    ui.set_release_switching(true);
    let handle = app.clone();
    let sent = app.queue.send(
        Command::SwitchReleaseChannel { beta, cancelled },
        move |result| {
            let window = handle.window.clone();
            let _ = window.upgrade_in_event_loop(move |ui| {
                let mut state = handle.state();
                state.release_cancel = None;
                release_stays(&ui, &state);
                drop(state);
                if let Err(error) = result {
                    ui.set_notification(error.0.into());
                }
            });
        },
    );
    if let Err(error) = sent {
        let mut state = app.state();
        state.release_cancel = None;
        release_stays(ui, &state);
        drop(state);
        ui.set_notification(error.0.into());
    }
}

fn select_display(app: &App, index: i32) {
    let Ok(index) = usize::try_from(index) else {
        return;
    };
    let Some(ui) = app.window.upgrade() else {
        return;
    };
    let mut state = app.state();
    state.selected_display = index;
    let Some(selected) = state.selected_screen() else {
        return;
    };
    if ui.get_page() != "Customise" {
        drop(state);
        window_screensaver::mark_wallpaper_display(&ui, index);
        app.edit("SelectedDisplay", selected.device_id);
    } else if let (Some(vm), Some(library_root)) = (state.customise.as_ref(), state.library_root())
    {
        let command = Command::OpenProperties {
            wallpaper: vm.wallpaper.clone(),
            library_root,
            selected,
            arrangement: state.settings.wallpaper_arrangement,
        };
        drop(state);
        ui.set_controls(ModelRc::default());
        app.send(command);
    }
}

fn set_wallpaper(app: &App, wallpaper: String, display: String) {
    app.send_then(
        Command::SetWallpaper { wallpaper, display },
        move |app, ui, succeeded| {
            if !succeeded {
                return;
            }
            let state = app.state();
            // The dynamic theme follows the wallpaper.
            let dynamic = state.settings.application_theme_background
                == lively_models::AppThemeBackground::dynamic;
            drop(state);
            first_wallpaper_tip(app, ui);
            if dynamic {
                app.send(Command::SettingsUi);
            }
        },
    );
}

/// UI-10: the first time a wallpaper is set, point at the control panel, once for good. The flag
/// is kept in memory at once, so that the reply of this window and the core's change event
/// cannot both store it. The tip waits until the library is shown.
fn first_wallpaper_tip(app: &App, ui: &MainWindow) {
    {
        let mut state = app.state();
        if state.tip_shown() {
            return;
        }
        state.control_panel_tip_shown = true;
        state.settings.control_panel_opened = true;
    }
    app.edit("ControlPanelOpened", "true");
    ui.set_control_panel_tip(true);
}

fn perform(app: &App, action: &str, id: &str) {
    let Some(ui) = app.window.upgrade() else {
        return;
    };
    if window_depth::action(app, &ui, action) || window_depth::modal(&ui) {
        return;
    }
    if window_gallery::action(app, action, id)
        || window_offers::action(app, &ui, action, id)
        || window_screensaver::action(app, &ui, action, id)
    {
        return;
    }
    if window_library::item_action(app, &ui, action, id) {
        return;
    }
    let mut state = app.state();
    if !state.ready {
        ui.set_notification(state.text("PleaseWait.Text").into());
        return;
    }
    let display = state
        .selected_screen()
        .map(|d| d.device_id)
        .unwrap_or_default();
    let command = match action {
        "set" => {
            let choose = !state.settings.remember_selected_screen
                && state.settings.wallpaper_arrangement.0 == ARRANGEMENT_PER_SCREEN
                && state.displays.len() > 1;
            // Without a remembered display the primary one is used, unless several can be chosen
            // from (LibraryView.xaml.cs:63-70).
            let target = if state.settings.remember_selected_screen {
                Some(display)
            } else {
                state
                    .displays
                    .iter()
                    .find(|screen| screen.is_primary)
                    .map(|screen| screen.device_id.clone())
            };
            if choose {
                state.pending = Some(id.into());
                ui.set_page("Choose display".into());
                refresh_displays(&ui, &state);
            } else if let Some(display) = target {
                drop(state);
                set_wallpaper(app, id.into(), display);
            }
            return;
        }
        "set-on-display" => {
            if ui.get_page() != "Choose display" {
                return;
            }
            let chosen = id
                .parse::<usize>()
                .ok()
                .and_then(|index| state.displays.get(index))
                .map(|d| d.device_id.clone());
            if let (Some(wallpaper), Some(chosen)) = (state.pending.take(), chosen) {
                ui.set_page("Library".into());
                drop(state);
                set_wallpaper(app, wallpaper, chosen);
            }
            return;
        }
        "cancel-display" => {
            state.pending = None;
            ui.set_page("Library".into());
            return;
        }
        "url" => {
            let text = id.trim();
            if text.is_empty() {
                return;
            }
            // A pasted file path still imports the file.
            if Path::new(text).is_file() {
                drop(state);
                perform(app, "import", text);
                return;
            }
            drop(state);
            app.send_then(
                Command::AddUrl {
                    address: text.into(),
                },
                |app, _, _| {
                    app.send(Command::SettingsUi);
                },
            );
            return;
        }
        "create-wallpaper" => {
            drop(state);
            window_depth::choose(app, &ui, None);
            return;
        }
        "import" => {
            drop(state);
            if let Some(command) = window_library::import_one(app, &ui, Path::new(id)) {
                app.send(command);
            }
            return;
        }
        "convert-confirm" => {
            drop(state);
            window_library::confirm_convert(app, &ui);
            return;
        }
        "convert-cancel" => {
            drop(state);
            window_library::cancel_convert(app, &ui);
            return;
        }
        "close-download-wait" => {
            let previous = std::mem::take(&mut state.close_return_page);
            let target = if previous.is_empty() {
                "Library"
            } else {
                previous.as_str()
            };
            ui.set_page(target.into());
            return;
        }
        "close-download-cancel" => {
            state.close_return_page.clear();
            state.update_downloading = false;
            window_gallery::cancel_all(&mut state);
            window_offers::cancel_all(&mut state);
            window_depth::cancel_download(&mut state);
            state.closing = true;
            drop(state);
            let _ = ui.hide();
            return;
        }
        "add-program" => {
            let program = state.pending_program.take();
            ui.set_page("Library".into());
            program.map(|path| Command::Create {
                path: path.to_string_lossy().into_owned(),
                category: lively_models::WallpaperType::app.0,
                arguments: id.into(),
            })
        }
        "Edit" => Some(Command::Edit {
            wallpaper: id.into(),
        }),
        "Preview" => Some(Command::Preview {
            wallpaper: id.into(),
        }),
        "confirm-delete" => state.library_root().map(|library_root| Command::Delete {
            wallpaper: id.into(),
            library_root,
        }),
        "export" => {
            let title = state
                .library
                .entries
                .iter()
                .find(|entry| entry.id == id)
                .map(|entry| entry.title.clone())
                .unwrap_or_default();
            drop(state);
            launch_picker(
                app,
                PickerRequest::Export {
                    wallpaper: id.into(),
                    title,
                },
            );
            return;
        }
        "Customise" => match (state.selected_screen(), state.library_root()) {
            (Some(selected), Some(library_root)) => {
                ui.set_controls(ModelRc::default());
                state.opening_customise = true;
                state.customise_return_page = "Library".into();
                Some(Command::OpenProperties {
                    wallpaper: id.into(),
                    library_root,
                    selected,
                    arrangement: state.settings.wallpaper_arrangement,
                })
            }
            _ => {
                ui.set_notification(state.text("TextError").into());
                None
            }
        },
        "control-panel-customise" => match (state.selected_screen(), state.library_root()) {
            (Some(selected), Some(library_root)) => {
                let running = if state.settings.wallpaper_arrangement.0 == ARRANGEMENT_PER_SCREEN {
                    state
                        .running
                        .iter()
                        .find(|w| {
                            w.screen
                                .as_ref()
                                .is_some_and(|s| s.device_id == selected.device_id)
                        })
                        .or_else(|| state.running.first())
                } else {
                    state.running.first()
                };
                if let Some(raw) = running.map(|w| w.lively_info_path.clone()) {
                    let path = Path::new(&raw);
                    let wallpaper = if path
                        .file_name()
                        .is_some_and(|n| n.eq_ignore_ascii_case("LivelyInfo.json"))
                    {
                        path.parent().unwrap_or(path).to_string_lossy().into_owned()
                    } else {
                        raw
                    };
                    ui.set_controls(ModelRc::default());
                    state.opening_customise = true;
                    state.customise_return_page = "Control panel".into();
                    Some(Command::OpenProperties {
                        wallpaper,
                        library_root,
                        selected,
                        arrangement: state.settings.wallpaper_arrangement,
                    })
                } else {
                    None
                }
            }
            _ => None,
        },
        "customise-back" => {
            if ui.get_tray_widget() {
                let _ = ui.hide();
                return;
            }
            let page = if state.customise_return_page.is_empty() {
                "Library".to_owned()
            } else {
                state.customise_return_page.clone()
            };
            drop(state);
            ui.set_page(page.clone().into());
            ui.invoke_navigate(page.into());
            return;
        }
        "reset" => {
            // Fresh widgets, so that typed text is replaced by the default.
            ui.set_controls(ModelRc::default());
            state.customise.as_ref().map(|_| Command::ResetProperties)
        }
        "check-update" => Some(Command::CheckUpdate),
        "start-update" => {
            // PKG-10: Store builds open the Microsoft Store product page instead of downloading.
            if state.context.packaged {
                drop(state);
                if let Err(error) = app.open_url("ms-windows-store://pdp/?productid=9NTM2QC6QWS7") {
                    ui.set_notification(error.0.into());
                }
                return;
            }
            // UI-17, LIB-56: upstream's `IsUpdateDownloading` is the interface's own state,
            // set while the update runs and cleared when it finishes, fails or is cancelled.
            state.update_downloading = true;
            ui.set_update_downloading(true);
            drop(state);
            app.send_then(Command::StartUpdate, |app, ui, _| {
                app.state().update_downloading = false;
                ui.set_update_downloading(false);
            });
            return;
        }
        "whats-new" => {
            drop(state);
            ui.set_page("Updates".into());
            ui.invoke_navigate("Updates".into());
            return;
        }
        "stop" => Some(Command::CloseAll),
        _ => {
            ui.set_notification(state.text("ComingSoon.Text").into());
            None
        }
    };
    drop(state);
    if let Some(command) = command {
        app.send(command);
    }
}

/// Send a dragged slider to the wallpaper at most twenty times a second (PROP-21).
fn drag_property(app: &App, name: String, text: String) {
    app.state().live = Some((name, text));
    LIVE.with(|timer| {
        if timer.running() {
            return;
        }
        let app = app.clone();
        timer.start(
            slint::TimerMode::SingleShot,
            std::time::Duration::from_millis(50),
            move || {
                let pending = app.state().live.take();
                if let Some((name, text)) = pending {
                    change_property(&app, &name, &text);
                }
            },
        );
    });
}

fn change_property(app: &App, name: &str, text: &str) {
    let state = app.state();
    let Some(vm) = state.customise.as_ref() else {
        return;
    };
    let kind = serde_json::to_value(vm.controls.get(name)).unwrap_or_default();
    let value = if ["textbox", "color", "folderDropdown"]
        .contains(&kind["type"].as_str().unwrap_or_default())
    {
        json!(text)
    } else {
        serde_json::from_str(text).unwrap_or(Value::Null)
    };
    let command = Command::ChangeProperties {
        wallpaper: vm.wallpaper.clone(),
        display: vm.display.clone(),
        name: name.into(),
        value,
    };
    drop(state);
    app.send(command);
}

/// UI-54: format the Updates page version header with beta/Store suffixes.
fn refresh_updates(ui: &MainWindow, state: &State) {
    let base = state
        .settings
        .app_version
        .as_deref()
        .filter(|v| !v.is_empty())
        .unwrap_or(env!("CARGO_PKG_VERSION"));
    let mut version = format!("v{base}");
    if state.context.beta_build {
        version.push_str(" (b)");
    }
    if state.context.packaged {
        version.push_str(" (Store)");
    }
    ui.set_update_version_text(version.into());
    ui.set_update_downloading(state.update_downloading);
    if state.context.packaged {
        ui.set_update_can_install(true);
    }
}

/// UI-55: show what is new on the Updates page, in a WebView2 with upstream's restrictions
/// (context menu, browser accelerator keys, and DevTools disabled) whose links open in the
/// default browser. The releases that were fetched last are shown until the new ones arrive.
#[cfg(windows)]
fn sync_changelog_webview(ui: &MainWindow, state: &State, app: &App) {
    use lively_ui::changelog;
    let available = lively_ui::changelog_webview::runtime_available();
    ui.set_changelog_webview_missing(!available);
    if !available {
        tracing::info!("Updates page WebView2 runtime absent; showing fallback UI");
        return;
    }
    let owner = native_owner(ui);
    if owner == 0 {
        return;
    }
    let beta = state.context.beta_build;
    let html = CHANGELOG_RELEASES.with(|slot| {
        slot.borrow().as_ref().map_or_else(
            || changelog::empty_page(ui.get_dark()),
            |releases| changelog::releases_page(releases, beta, ui.get_dark()),
        )
    });
    let user_data_dir = lively_ui::profile_paths(app.data_root.as_deref())
        .map(|p| p.temp_dir.join("changelog-webview"))
        .unwrap_or_else(|_| std::env::temp_dir().join("lively-changelog-webview"));
    CHANGELOG_VIEW.with(|slot| {
        let mut guard = slot.borrow_mut();
        if let Some(view) = guard.as_ref() {
            let _ = view.show(&html);
            let _ = view.set_visible(true);
            return;
        }
        let opener_app = app.clone();
        let opener = move |uri: &str| {
            if let Ok(parsed) = lively_common::links::sanitize_url(uri) {
                let _ = opener_app.open_url(parsed.as_str());
            }
        };
        match lively_ui::changelog_webview::ChangelogWebView::create(
            owner,
            &user_data_dir,
            &html,
            lively_ui::webview::ChangelogWebViewConfig::upstream(),
            opener,
        ) {
            Ok(view) => *guard = Some(view),
            Err(error) => tracing::warn!("The list of changes cannot be shown: {}", error.0),
        }
    });
    place_changelog(ui);
    // Only the window test sets this.
    let url = cfg!(debug_assertions)
        .then(|| std::env::var("LIVELY_CHANGELOG_URL").ok())
        .flatten()
        .unwrap_or_else(|| changelog::RELEASES_URL.into());
    let message = state.text("TextError");
    let window = app.window.clone();
    std::thread::spawn(move || {
        let fetched = changelog::fetch(&url);
        let _ = window.upgrade_in_event_loop(move |ui| {
            let html = CHANGELOG_RELEASES.with(|slot| match fetched {
                Ok(releases) => {
                    let html = changelog::releases_page(&releases, beta, ui.get_dark());
                    *slot.borrow_mut() = Some(releases);
                    Some(html)
                }
                Err(error) => {
                    tracing::warn!("The list of changes was not fetched: {}", error.0);
                    let nothing = slot.borrow().is_none();
                    nothing.then(|| changelog::error_page(&message, ui.get_dark()))
                }
            });
            // The page may have been left meanwhile.
            CHANGELOG_VIEW.with(|slot| {
                if let (Some(view), Some(html)) = (slot.borrow().as_ref(), html) {
                    let _ = view.show(&html);
                }
            });
        });
    });
}

/// Lay the changelog over the area the page keeps free for it.
#[cfg(windows)]
fn place_changelog(ui: &MainWindow) {
    CHANGELOG_VIEW.with(|slot| {
        if let Some(view) = slot.borrow().as_ref() {
            let scale = ui.window().scale_factor();
            let [left, top, width, height] = CHANGELOG_AREA
                .get()
                .map(|value| (value * scale).round() as i32);
            let _ = view.set_bounds(left, top, width.max(1), height.max(1));
        }
    });
}

/// The changelog is a window of its own above the page, so it would cover a dialog.
#[cfg(windows)]
fn show_changelog(visible: bool) {
    CHANGELOG_VIEW.with(|slot| {
        if let Some(view) = slot.borrow().as_ref() {
            let _ = view.set_visible(visible);
        }
    });
}

#[cfg(windows)]
fn close_changelog_webview() {
    CHANGELOG_VIEW.with(|slot| {
        slot.borrow_mut().take();
    });
}

/// UI-54: apply an `UpdateResponse` from the core to the Updates badge and page.
fn apply_update_reply(ui: &MainWindow, state: &State, update: &lively_ipc::update::UpdateResponse) {
    let available = lively_ui::events::update_badge(update.status);
    ui.set_update_available(available);
    refresh_updates(ui, state);
    let status_text = match update.status {
        0 => state.text("TextUpdateUptodate"),
        1 => {
            let label = state.text("TitleUpdateAvailable");
            if update.version.is_empty() {
                label
            } else {
                format!("{label} ({})", update.version)
            }
        }
        4 => state.text("TextupdateCheckFail"),
        _ => state.text("TitleUpdates"),
    };
    ui.set_update_status_text(status_text.into());
    ui.set_update_can_install(available || state.context.packaged);
}

/// UI-02, THEME-14: draw the window's own title bar where Windows can colour it. Called
/// before the native window exists, so that it appears finished.
#[cfg(windows)]
fn own_title_bar(ui: &MainWindow) {
    use lively_ui::title_bar;
    let weak = ui.as_weak();
    // The interface learns the system's theme only with its window; ask Windows for the start.
    let dark = lively_common::platform::system::windows_theme() == lively_models::AppTheme::Dark;
    let colors = title_bar::Colors {
        dark,
        background: if dark { 0x1c_1c1c } else { 0xfa_fafa },
    };
    let backdrop = title_bar::prepare(colors, move |event| {
        let _ = weak.upgrade_in_event_loop(move |ui| match event {
            title_bar::Event::Backdrop(backdrop) => ui.set_backdrop(backdrop as i32),
            title_bar::Event::Buttons { hot, down } => {
                ui.set_caption_hot(hot);
                ui.set_caption_down(down);
            }
            title_bar::Event::Maximized(maximized) => ui.set_window_maximized(maximized),
        });
    });
    ui.set_backdrop(backdrop as i32);
    // THEME-02: the caption follows the theme, also when that is the system's.
    let weak = ui.as_weak();
    ui.on_colors_changed(move || {
        if let Some(ui) = weak.upgrade() {
            title_bar::set_colors(title_bar::Colors {
                dark: ui.get_dark(),
                background: ui.get_plain_background().as_argb_encoded() & 0xff_ffff,
            });
        }
    });
    let weak = ui.as_weak();
    ui.on_search_moved(move || {
        if let Some(ui) = weak.upgrade() {
            title_bar::set_search(ui.get_search_left(), ui.get_search_width());
        }
    });
    ui.invoke_search_moved();
    ui.on_caption(title_bar::press);
}

/// UI-03: restore saved main-window bounds from `<data_root>/ui_bounds.json`.
fn restore_window_bounds(ui: &MainWindow, data_root: Option<&Path>) {
    if let Ok(paths) = lively_ui::profile_paths(data_root)
        && let Some(bounds) = lively_ui::load_ui_bounds(&paths.app_data_dir)
    {
        ui.window()
            .set_position(slint::PhysicalPosition::new(bounds.x, bounds.y));
        ui.window().set_size(slint::PhysicalSize::new(
            bounds.width as u32,
            bounds.height as u32,
        ));
    }
}

/// PROP-37: compute physical outer bounds for `--trayWidget` (375 DIP wide, 75% work-area
/// height, anchored to the bottom-right corner of the primary work area).
fn tray_widget_bounds(work_area: lively_models::Rectangle, dpi: u32) -> lively_models::Rectangle {
    let scale = f64::from(dpi.max(96)) / 96.0;
    let width = (375.0 * scale).round() as i32;
    let height = (f64::from(work_area.height) * 0.75).round() as i32;
    let width = width.clamp(1, work_area.width.max(1));
    let height = height.clamp(1, work_area.height.max(1));
    let x = work_area.x + work_area.width - width;
    let y = work_area.y + work_area.height - height;
    lively_models::Rectangle::new(x, y, width, height)
}

/// PROP-37: size and position the `--trayWidget` window at the primary work area bottom-right.
#[cfg(windows)]
fn position_tray_widget(ui: &MainWindow) {
    use windows::Win32::Foundation::RECT;
    use windows::Win32::UI::HiDpi::{AdjustWindowRectExForDpi, GetDpiForSystem};
    use windows::Win32::UI::WindowsAndMessaging::{
        SPI_GETWORKAREA, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS, SystemParametersInfoW,
        WINDOW_EX_STYLE, WS_OVERLAPPEDWINDOW,
    };

    let mut work = RECT::default();
    // SAFETY: `work` is a valid out-pointer for SPI_GETWORKAREA; GetDpiForSystem has no preconditions.
    let (ok, dpi) = unsafe {
        let ok = SystemParametersInfoW(
            SPI_GETWORKAREA,
            0,
            Some((&mut work as *mut RECT).cast()),
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
        )
        .is_ok();
        let dpi = GetDpiForSystem();
        (ok, if dpi == 0 { 96 } else { dpi })
    };
    if !ok {
        return;
    }
    let work_area = lively_models::Rectangle::new(
        work.left,
        work.top,
        work.right - work.left,
        work.bottom - work.top,
    );
    let outer = tray_widget_bounds(work_area, dpi);
    let mut frame = RECT::default();
    // SAFETY: `frame` is a valid RECT; computes non-client border/titlebar overhead at `dpi`.
    let (frame_w, frame_h) = unsafe {
        if ui.get_backdrop() == 0
            && AdjustWindowRectExForDpi(
                &mut frame,
                WS_OVERLAPPEDWINDOW,
                false,
                WINDOW_EX_STYLE(0),
                dpi,
            )
            .is_ok()
        {
            (frame.right - frame.left, frame.bottom - frame.top)
        } else {
            (0, 0)
        }
    };
    let client_w = (outer.width - frame_w).max(200) as u32;
    let client_h = (outer.height - frame_h).max(200) as u32;
    ui.window()
        .set_size(slint::PhysicalSize::new(client_w, client_h));
    ui.window()
        .set_position(slint::PhysicalPosition::new(outer.x, outer.y));
}

#[cfg(not(windows))]
fn position_tray_widget(_ui: &MainWindow) {}

/// UI-03: save current main-window bounds into `<data_root>/ui_bounds.json`.
fn save_window_bounds(ui: &MainWindow, data_root: Option<&Path>) {
    if let Ok(paths) = lively_ui::profile_paths(data_root) {
        let pos = ui.window().position();
        let size = ui.window().size();
        let _ = lively_ui::save_ui_bounds(
            &paths.app_data_dir,
            lively_models::Rectangle::new(pos.x, pos.y, size.width as i32, size.height as i32),
        );
    }
}

/// `MainWindow.Window_Closed`: the first close explains the tray icon, and the
/// update notice is dismissed by closing.
fn close_requested(app: &App) -> slint::CloseRequestResponse {
    if let Some(ui) = app.window.upgrade() {
        // PROP-37: the standalone tray widget exits immediately on close without saving
        // full-shell window bounds or showing the first-run tray hint.
        if ui.get_tray_widget() {
            return slint::CloseRequestResponse::HideWindow;
        }
        if !ui.get_preview_session().is_empty() {
            // LIB-38: during capture the preview dialog cannot be cancelled or closed.
            if !ui.get_preview_pending() {
                ui.set_preview_close_after(true);
                preview_decision(app, false);
            }
            return slint::CloseRequestResponse::KeepWindowShown;
        }
    }
    // As upstream, a window with an open dialog does not close (UI-18).
    if app
        .window
        .upgrade()
        .is_some_and(|ui| ui.invoke_dialog_open())
    {
        return slint::CloseRequestResponse::KeepWindowShown;
    }
    if let Some(ui) = app.window.upgrade() {
        save_window_bounds(&ui, app.data_root.as_deref());
    }
    let mut state = app.state();
    if !state.ready || state.closing {
        return slint::CloseRequestResponse::HideWindow;
    }
    if state.active_downloads() {
        // UI-17, LIB-56: prompt before closing during an active wallpaper or update download.
        if let Some(ui) = app.window.upgrade() {
            state.close_return_page = ui.get_page().into();
            ui.set_page("Confirm close download".into());
        }
        return slint::CloseRequestResponse::KeepWindowShown;
    }
    if state.settings.is_first_run {
        state.closing = true;
        let hint = state.text("MinimizedTray.Text");
        drop(state);
        app.edit("IsFirstRun", "false");
        let window = app.window.clone();
        CLOSER.with(|timer| {
            timer.start(
                slint::TimerMode::SingleShot,
                std::time::Duration::from_secs(1),
                move || {
                    if let Some(ui) = window.upgrade() {
                        let _ = ui.hide();
                        ui.set_closing_notice("".into());
                    }
                },
            );
        });
        if let Some(ui) = app.window.upgrade() {
            ui.set_closing_notice(hint.into());
        }
        return slint::CloseRequestResponse::KeepWindowShown;
    }
    if state.settings.is_updated_notify {
        drop(state);
        // The worker finishes queued commands before the process exits.
        app.edit("IsUpdatedNotify", "false");
    }
    slint::CloseRequestResponse::HideWindow
}

/// The most pictures held at once; a 4K window shows about a hundred tiles.
const MOST_THUMBNAILS: usize = 160;

/// Read the pictures of the tiles in view again: the library or its order changed.
fn reload_thumbnails(app: &App, ui: &MainWindow) {
    load_thumbnails(app, ui, true);
}

/// Read the pictures of the tiles in view that are not there yet, or of `all` of them.
fn load_thumbnails(app: &App, ui: &MainWindow, all: bool) {
    let paths = {
        let mut state = app.state();
        let view = state.tiles_in_view.clone();
        state.in_view = ui
            .get_tiles()
            .iter()
            .flat_map(|row| row.ids.iter().collect::<Vec<_>>())
            .skip(view.start)
            .take(view.len().min(MOST_THUMBNAILS))
            .map(String::from)
            .collect();
        state
            .library
            .entries
            .iter()
            .filter(|entry| state.in_view.contains(&entry.id))
            .filter(|entry| all || !state.thumbnails.contains_key(&entry.id))
            .filter_map(|entry| Some((entry.id.clone(), entry.thumbnail.clone()?)))
            .collect::<Vec<_>>()
    };
    if !paths.is_empty() {
        app.send(Command::Thumbnails(paths));
    }
}

/// Upstream plays every visible preview; this UI plays the one under the
/// pointer, which keeps the software renderer idle otherwise.
fn tile_hover(app: &App, ui: &MainWindow, id: &str, hovered: bool) {
    let mut state = app.state();
    if !hovered {
        if state.hover.as_deref() == Some(id) {
            drop(state);
            stop_animation(app, ui);
        }
        return;
    }
    if let Some(path) = hover_clip(&state, id) {
        state.hover = Some(id.into());
        drop(state);
        app.send(Command::Animation {
            id: id.into(),
            path,
        });
    }
}

/// The animated preview a hovered card plays. Reduced motion (`UIMode` lite)
/// keeps the still thumbnail, as upstream does for `ImagePath`.
fn hover_clip(state: &State, id: &str) -> Option<String> {
    if state.settings.ui_mode.0 != UI_MODE_NORMAL {
        return None;
    }
    state
        .library
        .entries
        .iter()
        .find(|entry| entry.id == id)
        .and_then(|entry| entry.preview.clone())
        .filter(|path| {
            Path::new(path)
                .extension()
                .is_some_and(|e| e.eq_ignore_ascii_case("gif"))
        })
}

fn animate(app: App) {
    let Some(ui) = app.window.upgrade() else {
        return;
    };
    let mut state = app.state();
    let Some(animation) = state.animation.as_mut() else {
        return;
    };
    let frame = animation.frames[animation.next].clone();
    animation.next = (animation.next + 1) % animation.frames.len();
    let more = animation.frames.len() > 1;
    set_tile_image(&ui, &animation.id, frame.image.image());
    drop(state);
    if more {
        ANIMATOR.with(|timer| {
            timer.start(slint::TimerMode::SingleShot, frame.delay, move || {
                animate(app.clone());
            });
        });
    }
}

fn stop_animation(app: &App, ui: &MainWindow) {
    ANIMATOR.with(slint::Timer::stop);
    let mut state = app.state();
    state.hover = None;
    if let Some(animation) = state.animation.take() {
        let still = state
            .thumbnails
            .get(&animation.id)
            .map_or_else(slint::Image::default, |picture| picture.image());
        set_tile_image(ui, &animation.id, still);
    }
}

fn set_tile_image(ui: &MainWindow, id: &str, image: slint::Image) {
    for row in ui.get_tiles().iter() {
        if let Some(index) = row.ids.iter().position(|other| other == id) {
            row.images.set_row_data(index, image);
            return;
        }
    }
}

fn update_preview_surface(ui: &MainWindow) {
    LIVE_PREVIEW.with(|surface| {
        if let Some(surface) = surface.borrow().as_ref() {
            let scale = ui.window().scale_factor();
            let [left, top, width, height] = PREVIEW_AREA
                .get()
                .map(|value| (value * scale).round() as i32);
            if let Err(error) = surface.bounds(left, top, width, height) {
                ui.set_notification(error.0.into());
            }
        }
    });
}

fn finish_preview(ui: &MainWindow) {
    LIVE_PREVIEW.with(|surface| {
        surface.borrow_mut().take();
    });
    if !ui.get_preview_session().is_empty() {
        let owner = native_owner(ui);
        if owner != 0 {
            let _ = lively_ui::live_preview::set_taskbar_progress_indeterminate(owner, false);
            let _ = lively_ui::live_preview::set_window_topmost(owner, false);
        }
        ui.set_preview_session(Default::default());
        ui.set_preview_pending(false);
        ui.set_page("Library".into());
        if ui.get_preview_close_after() {
            let _ = ui.hide();
        }
        ui.set_preview_close_after(false);
    }
}

/// Cut over-long metadata while it is typed (UI-66).
fn limit_preview(ui: &MainWindow) {
    use lively_ui::preview::{LIMITS, limited};
    let title = ui.get_preview_title();
    if title.chars().count() > LIMITS[0] {
        ui.set_preview_title(limited(&title, LIMITS[0]).into());
    }
    let author = ui.get_preview_author();
    if author.chars().count() > LIMITS[1] {
        ui.set_preview_author(limited(&author, LIMITS[1]).into());
    }
    let description = ui.get_preview_description();
    if description.chars().count() > LIMITS[2] {
        ui.set_preview_description(limited(&description, LIMITS[2]).into());
    }
}

/// Escape on a dialog page.
fn escape(app: &App) {
    let Some(ui) = app.window.upgrade() else {
        return;
    };
    if window_depth::modal(&ui) {
        window_depth::cancel(app, &ui);
        return;
    }
    if ui.get_page() == "Convert wallpaper" {
        window_library::cancel_convert(app, &ui);
        return;
    }
    if ui.get_page() == "Confirm close download" {
        ui.invoke_action("close-download-wait".into(), "".into());
        return;
    }
    if ui.get_page() == "Choose display" {
        ui.invoke_action("cancel-display".into(), "".into());
        return;
    }
    if !ui.get_preview_session().is_empty() {
        preview_decision(app, false);
    } else if ui.get_page() == "Choose application" {
        ui.invoke_activate("apps:cancel".into());
    } else if ui.get_page() == "Customise" {
        ui.invoke_action("customise-back".into(), "".into());
    } else {
        app.state().pending_program = None;
        ui.set_page("Library".into());
        ui.invoke_navigate("Library".into());
    }
}

fn preview_decision(app: &App, accept: bool) {
    let Some(ui) = app.window.upgrade() else {
        return;
    };
    if ui.get_preview_session().is_empty() || ui.get_preview_pending() {
        return;
    }
    if accept && !ui.get_preview_source_folder().is_empty() && !ui.get_preview_project_confirmed() {
        return;
    }
    let session = ui.get_preview_session();
    let decision = lively_ui::preview::Decision {
        session: session.to_string(),
        accept,
        project_confirmed: ui.get_preview_project_confirmed(),
        title: ui.get_preview_title().to_string(),
        author: ui.get_preview_author().to_string(),
        description: ui.get_preview_description().to_string(),
        website: ui.get_preview_website().to_string(),
    };
    ui.set_preview_pending(true);
    let owner = native_owner(&ui);
    if owner != 0 {
        let _ = lively_ui::live_preview::set_taskbar_progress_indeterminate(owner, true);
    }
    let weak = ui.as_weak();
    let result = lively_ui::preview::decide(app.pipe.clone(), decision, move |result| {
        let _ = weak.upgrade_in_event_loop(move |ui| {
            if ui.get_preview_session() != session {
                return;
            }
            if let Err(error) = result {
                let owner = native_owner(&ui);
                if owner != 0 {
                    let _ =
                        lively_ui::live_preview::set_taskbar_progress_indeterminate(owner, false);
                }
                ui.set_preview_pending(false);
                ui.set_preview_close_after(false);
                ui.set_notification(error.0.into());
            }
            // ACK only confirms the decision. The core's terminal message or
            // final Create/Edit response closes the preview after cleanup.
        });
    });
    if let Err(error) = result {
        if owner != 0 {
            let _ = lively_ui::live_preview::set_taskbar_progress_indeterminate(owner, false);
        }
        ui.set_preview_pending(false);
        ui.set_preview_close_after(false);
        ui.set_notification(error.0.into());
    }
}

fn apply_core_command(ui: &MainWindow, command: CoreCommand) {
    if window_depth::modal(ui)
        && matches!(command, CoreCommand::ControlPanel | CoreCommand::Updates)
    {
        return;
    }
    match command {
        CoreCommand::LibraryPreview(preview) => {
            if !ui.get_preview_session().is_empty() && ui.get_preview_session() != preview.session {
                return;
            }
            ui.set_preview_session(preview.session.into());
            ui.set_preview_title(preview.title.into());
            ui.set_preview_author(preview.author.into());
            ui.set_preview_description(preview.description.into());
            ui.set_preview_website(preview.website.into());
            ui.set_preview_source_folder(preview.source_folder.unwrap_or_default().into());
            ui.set_preview_source_tree(ModelRc::new(VecModel::from(
                preview
                    .source_tree
                    .into_iter()
                    .map(Into::into)
                    .collect::<Vec<slint::SharedString>>(),
            )));
            ui.set_preview_project_confirmed(false);
            ui.set_preview_pending(false);
            ui.set_preview_close_after(false);
            ui.set_settings(ModelRc::default());
            ui.set_notification(Default::default());
            ui.set_page("Library preview".into());
            let owner_before = native_owner(ui);
            let ui_visible = ui.window().is_visible();
            let ui_rect = if ui_visible {
                let pos = ui.window().position();
                let size = ui.window().size();
                Some(lively_models::Rectangle::new(
                    pos.x,
                    pos.y,
                    size.width as i32,
                    size.height as i32,
                ))
            } else {
                None
            };
            if let Some(work_area) = lively_ui::live_preview::work_area_for_window(owner_before) {
                let size = ui.window().size();
                let placed = lively_ui::live_preview::center_rect(
                    size.width as i32,
                    size.height as i32,
                    ui_rect,
                    work_area,
                );
                ui.window()
                    .set_position(slint::PhysicalPosition::new(placed.x, placed.y));
            }
            let _ = ui.show();
            let owner = native_owner(ui);
            if owner != 0 {
                let _ = lively_ui::live_preview::set_window_topmost(owner, true);
                match lively_ui::live_preview::LivePreview::attach(owner, preview.hwnd) {
                    Ok(surface) => {
                        LIVE_PREVIEW.with(|slot| {
                            *slot.borrow_mut() = Some(surface);
                        });
                        update_preview_surface(ui);
                    }
                    Err(error) => ui.set_notification(error.0.into()),
                }
            }
        }
        CoreCommand::LibraryPreviewClosed(closed) => {
            if ui.get_preview_session() == closed.session {
                finish_preview(ui);
                if !closed.success && !closed.error.is_empty() {
                    ui.set_notification(closed.error.into());
                }
            }
        }
        CoreCommand::Show => {
            if let Err(error) = ui.show() {
                ui.set_notification(format!("Unable to show window: {error}").into());
            }
            ui.window().set_minimized(false);
            ui.window()
                .with_winit_window(|window| window.focus_window());
        }
        CoreCommand::Rect {
            x,
            y,
            width,
            height,
        } => {
            #[cfg(windows)]
            if move_with_frame(ui, x, y, width, height) {
                return;
            }
            ui.window().set_position(slint::PhysicalPosition::new(x, y));
            ui.window()
                .set_size(slint::PhysicalSize::new(width, height));
        }
        CoreCommand::Busy(busy) => ui.set_core_busy(busy),
        CoreCommand::ControlPanel | CoreCommand::Updates => {
            // Leaving an open preview would orphan the core's session.
            if !ui.get_preview_session().is_empty() {
                return;
            }
            let page = if command == CoreCommand::ControlPanel {
                "Control panel"
            } else {
                "Updates"
            };
            ui.set_settings(ModelRc::default());
            ui.set_page(page.into());
            ui.invoke_navigate(page.into());
        }
        CoreCommand::ReloadSettings => {}
    }
}

enum PickerRequest {
    Application,
    Wallpapers,
    DepthPicture,
    Property { name: String, kind: PropertyPick },
    Theme,
    WallpaperDir,
    Logs,
    Export { wallpaper: String, title: String },
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum PropertyPick {
    EyeDropper { dark: bool },
    Folder,
}

enum Picked {
    Application(PathBuf),
    Wallpapers(Vec<PathBuf>),
    DepthPicture(PathBuf),
    Color(String, String),
    Folder(String, Vec<PathBuf>),
    Command(Command),
    Cancelled,
}

struct PickerJob {
    request: PickerRequest,
    filter: String,
    identity: Option<(String, String)>,
}

fn file_name_from(title: &str) -> String {
    let name: String = title
        .chars()
        .map(|c| {
            if c.is_control() || r#"<>:"/\|?*"#.contains(c) {
                '_'
            } else {
                c
            }
        })
        .collect();
    let name = name.trim_matches([' ', '.']);
    if name.is_empty() {
        "wallpaper.zip".into()
    } else {
        format!("{name}.zip")
    }
}

/// Native dialogs block, so each runs on its own short-lived thread.
fn launch_picker(app: &App, request: PickerRequest) {
    let Some(ui) = app.window.upgrade() else {
        return;
    };
    let (filter, identity) = {
        let state = app.state();
        match &request {
            PickerRequest::Property { name, .. } => {
                let Some(vm) = &state.customise else {
                    return;
                };
                let value = serde_json::to_value(vm.controls.get(name)).unwrap_or_default();
                (
                    value["filter"].as_str().unwrap_or("*").to_owned(),
                    Some((vm.wallpaper.clone(), vm.display.clone())),
                )
            }
            PickerRequest::Application => ("*.exe".into(), None),
            PickerRequest::Theme => ("*.jpg|*.jpeg|*.png|*.gif".into(), None),
            _ => Default::default(),
        }
    };
    let job = app.state().pickers.request(PickerJob {
        request,
        filter,
        identity,
    });
    if let Some(job) = job {
        start_picker(app, &ui, job);
    }
}

fn next_picker(app: &App, ui: &MainWindow) {
    let next = app.state().pickers.complete();
    if let Some(job) = next {
        start_picker(app, ui, job);
    }
}

fn start_picker(app: &App, ui: &MainWindow, job: PickerJob) {
    let PickerJob {
        mut request,
        filter,
        identity,
    } = job;
    if let PickerRequest::Property {
        kind: PropertyPick::EyeDropper { dark },
        ..
    } = &mut request
    {
        *dark = ui.get_dark();
    }
    let owner = native_owner(ui);
    let handle = app.clone();
    #[cfg(test)]
    let fake = app.state().picker_fake.clone();
    let spawned = std::thread::Builder::new()
        .name("lively-ui-picker".into())
        .spawn(move || {
            use lively_ui::pickers;
            let picked = match request {
                #[cfg(test)]
                _ if fake.is_some() => (fake.as_ref().unwrap())(&request),
                PickerRequest::Application => {
                    pickers::files(owner, false, &filter).and_then(|paths| {
                        let Some(path) = paths.into_iter().next() else {
                            return Ok(Picked::Cancelled);
                        };
                        if !path.is_file()
                            || !path
                                .extension()
                                .is_some_and(|ext| ext.eq_ignore_ascii_case("exe"))
                        {
                            return Err(lively_ui::UiError("Expected an executable file".into()));
                        }
                        Ok(Picked::Application(path))
                    })
                }
                PickerRequest::Wallpapers => {
                    pickers::files_with_filters(owner, true, pickers::WALLPAPER_FILTERS)
                        .map(Picked::Wallpapers)
                }
                PickerRequest::DepthPicture => {
                    pickers::files_with_filters(owner, false, &[pickers::PICTURE_FILTER]).map(
                        |files| {
                            files
                                .into_iter()
                                .next()
                                .map_or(Picked::Cancelled, Picked::DepthPicture)
                        },
                    )
                }
                PickerRequest::Property {
                    name,
                    kind: PropertyPick::EyeDropper { dark },
                } => lively_ui::eyedropper::pick(dark).map(|color| {
                    color.map_or(Picked::Cancelled, |color| Picked::Color(name, color.hex()))
                }),
                PickerRequest::Property {
                    name,
                    kind: PropertyPick::Folder,
                } => pickers::files(owner, true, &filter).map(|paths| Picked::Folder(name, paths)),
                PickerRequest::Theme => pickers::files(owner, false, &filter).map(|paths| {
                    paths
                        .into_iter()
                        .next()
                        .map_or(Picked::Cancelled, |picture| {
                            Picked::Command(Command::AddTheme { picture })
                        })
                }),
                PickerRequest::WallpaperDir => pickers::folder(owner).map(|folder| {
                    folder.map_or(Picked::Cancelled, |chosen| {
                        Picked::Command(Command::MoveWallpaperDir { chosen })
                    })
                }),
                PickerRequest::Logs => {
                    pickers::save(owner, &lively_ui::shell::log_file_name(), "zip").map(|file| {
                        file.map_or(Picked::Cancelled, |destination| {
                            Picked::Command(Command::ExportLogs { destination })
                        })
                    })
                }
                PickerRequest::Export { wallpaper, title } => {
                    pickers::save(owner, &file_name_from(&title), "zip").map(|file| {
                        file.map_or(Picked::Cancelled, |destination| {
                            Picked::Command(Command::Export {
                                wallpaper,
                                destination: destination.to_string_lossy().into_owned(),
                            })
                        })
                    })
                }
            };
            let window = handle.window.clone();
            let _ = window.upgrade_in_event_loop(move |ui| {
                let state = handle.state();
                if let Some((wallpaper, display)) = identity
                    && !state
                        .customise
                        .as_ref()
                        .is_some_and(|vm| vm.wallpaper == wallpaper && vm.display == display)
                {
                    // The customisation changed while the dialog was open.
                    ui.set_notification(state.text("TextError").into());
                    drop(state);
                    next_picker(&handle, &ui);
                    return;
                }
                drop(state);
                match picked {
                    Ok(Picked::Application(path)) => handle.send(Command::AppFromPath(path)),
                    Ok(Picked::Wallpapers(paths)) => {
                        window_library::import_files(&handle, &ui, paths);
                    }
                    Ok(Picked::DepthPicture(path)) if ui.get_page() == "Create wallpaper" => {
                        window_depth::open(&handle, &ui, path);
                    }
                    Ok(Picked::Color(name, value)) => {
                        ui.invoke_property_change(name.into(), value.into());
                    }
                    Ok(Picked::Folder(name, sources)) if !sources.is_empty() => {
                        handle.send(Command::ImportPropertyFiles { name, sources });
                    }
                    Ok(Picked::Command(command @ Command::AddTheme { .. })) => {
                        handle.save(command);
                    }
                    Ok(Picked::Command(command @ Command::MoveWallpaperDir { .. })) => {
                        if handle.state().active_downloads() {
                            ui.set_notification(
                                "Wait for active downloads to finish before moving the wallpaper folder."
                                    .into(),
                            );
                        } else {
                            handle.save(command);
                        }
                    }
                    Ok(Picked::Command(Command::Export {
                        wallpaper,
                        destination,
                    })) => {
                        let dest = destination.clone();
                        handle.send_then(
                            Command::Export {
                                wallpaper,
                                destination,
                            },
                            move |app, ui, succeeded| {
                                if succeeded && let Err(error) = app.reveal(Path::new(&dest)) {
                                    ui.set_notification(error.0.into());
                                }
                            },
                        );
                    }
                    Ok(Picked::Command(command)) => handle.send(command),
                    Ok(_) => {}
                    Err(error) => ui.set_notification(error.0.into()),
                }
                next_picker(&handle, &ui);
            });
        });
    if let Err(error) = spawned {
        ui.set_notification(error.to_string().into());
        next_picker(app, ui);
    }
}

/// The core remembers the window with its frame, and Slint's size is without it: with
/// Windows' own title bar the window would grow each time it is opened.
#[cfg(windows)]
fn move_with_frame(ui: &MainWindow, x: i32, y: i32, width: u32, height: u32) -> bool {
    use windows::Win32::{Foundation::HWND, UI::WindowsAndMessaging::*};
    let window = native_owner(ui);
    // SAFETY: plain numbers for a window of this thread.
    window != 0
        && unsafe {
            SetWindowPos(
                HWND(window as *mut _),
                None,
                x,
                y,
                width as i32,
                height as i32,
                SWP_NOZORDER | SWP_NOACTIVATE,
            )
        }
        .is_ok()
}

fn native_owner(ui: &MainWindow) -> isize {
    use slint::winit_030::winit::raw_window_handle::{HasWindowHandle, RawWindowHandle};
    ui.window()
        .with_winit_window(
            |window| match window.window_handle().map(|handle| handle.as_raw()) {
                Ok(RawWindowHandle::Win32(handle)) => handle.hwnd.get(),
                _ => 0,
            },
        )
        .unwrap_or(0)
}

fn refresh_library(ui: &MainWindow, state: &State) {
    let placeholders = window_gallery::placeholders(state);
    let mut entries: Vec<&lively_ui::LibraryEntry> = placeholders.iter().collect();
    entries.extend(state.library.filtered());
    refresh_filters(ui, state);
    let kind = |entry: &lively_ui::LibraryEntry| match &state.resources {
        Some(resources) if !entry.id.starts_with("gallery:") => {
            resources.get(lively_ui::Category::of(entry.kind).resource())
        }
        _ => "",
    };
    let texts = |entries: &[&lively_ui::LibraryEntry],
                 text: &dyn Fn(&lively_ui::LibraryEntry) -> slint::SharedString| {
        ModelRc::new(VecModel::from(
            entries.iter().map(|entry| text(entry)).collect::<Vec<_>>(),
        ))
    };
    ui.set_tiles(ModelRc::new(VecModel::from(
        entries
            .chunks(state.columns.max(1))
            .map(|entries| TileRow {
                notes: texts(entries, &|e| match &e.offer {
                    Some(offer) => {
                        let size = window_library::size_text(offer.size);
                        format!("{size} · {}", lively_ui::note(e)).into()
                    }
                    None => lively_ui::note(e).into(),
                }),
                kinds: texts(entries, &|e| kind(e).into()),
                screens: texts(entries, &|e| window_events::screens(state, &e.id).into()),
                images: ModelRc::new(VecModel::from(
                    entries
                        .iter()
                        .map(|entry| {
                            window_gallery::tile_image(state, &entry.id)
                                .map_or_else(slint::Image::default, |picture| picture.image())
                        })
                        .collect::<Vec<_>>(),
                )),
                progress: ModelRc::new(VecModel::from(
                    entries
                        .iter()
                        .map(|e| {
                            window_offers::progress(state, &e.id)
                                .unwrap_or_else(|| window_gallery::progress(state, &e.id))
                                .into()
                        })
                        .collect::<Vec<_>>(),
                )),
                customisable: ModelRc::new(VecModel::from(
                    entries.iter().map(|e| e.customisable).collect::<Vec<_>>(),
                )),
                offered: ModelRc::new(VecModel::from(
                    entries
                        .iter()
                        .map(|e| e.offer.is_some())
                        .collect::<Vec<_>>(),
                )),
                subscribed: ModelRc::new(VecModel::from(
                    entries
                        .iter()
                        .map(|e| !e.gallery_id.is_empty())
                        .collect::<Vec<_>>(),
                )),
                active: ModelRc::new(VecModel::from(
                    entries
                        .iter()
                        .map(|e| window_events::is_active(state, &e.id))
                        .collect::<Vec<_>>(),
                )),
                titles: ModelRc::new(VecModel::from(
                    entries
                        .iter()
                        .map(|e| e.title.clone().into())
                        .collect::<Vec<_>>(),
                )),
                ids: ModelRc::new(VecModel::from(
                    entries
                        .iter()
                        .map(|e| e.id.clone().into())
                        .collect::<Vec<_>>(),
                )),
            })
            .collect::<Vec<_>>(),
    )));
}

/// Update only one tile's progress text in place instead of rebuilding the entire library list.
/// Returns `false` when the tile is not currently present in the rendered rows.
fn update_tile_progress(ui: &MainWindow, id: &str, text: &str) -> bool {
    let rows = ui.get_tiles();
    for row_index in 0..rows.row_count() {
        let Some(row) = rows.row_data(row_index) else {
            continue;
        };
        for col_index in 0..row.ids.row_count() {
            if row
                .ids
                .row_data(col_index)
                .is_some_and(|tile_id| tile_id.as_str() == id)
            {
                row.progress.set_row_data(col_index, text.into());
                return true;
            }
        }
    }
    false
}

/// The kinds of wallpaper to choose from, with "all" first. One kind alone is no choice.
fn refresh_filters(ui: &MainWindow, state: &State) {
    let found = state.library.categories();
    let mut rows = Vec::new();
    if found.len() > 1 {
        rows.push(FilterRow {
            label: state.text("TextAll.Text").into(),
            count: state.library.entries.len() as i32,
        });
        rows.extend(found.iter().map(|(category, count)| FilterRow {
            label: state.text(category.resource()).into(),
            count: *count as i32,
        }));
    }
    let chosen = state
        .library
        .category
        .and_then(|category| found.keys().position(|other| *other == category))
        .map_or(0, |index| index as i32 + 1);
    ui.set_filter(chosen);
    // The chips keep the keyboard's place while nothing about them changes.
    if !ui.get_filters().iter().eq(rows.iter().cloned()) {
        ui.set_filters(ModelRc::new(VecModel::from(rows)));
    }
}

/// Put new pictures on their tiles and drop those that scrolled away. A tile whose picture stays
/// is not touched: setting it would draw it again.
fn show_thumbnails(
    ui: &MainWindow,
    state: &mut State,
    images: Vec<(String, lively_ui::thumbnails::Thumbnail)>,
) {
    let mut thumbnails = state.thumbnails.clone();
    thumbnails.extend(images);
    thumbnails.retain(|id, _| state.in_view.contains(id));
    for row in ui.get_tiles().iter() {
        for (index, id) in row.ids.iter().enumerate() {
            let before = state.thumbnails.get(id.as_str());
            let now = thumbnails.get(id.as_str());
            let unchanged = match (before, now) {
                (Some(before), Some(now)) => before.is_same(now),
                (before, now) => before.is_none() && now.is_none(),
            };
            if !unchanged {
                let image = now.map_or_else(slint::Image::default, |picture| picture.image());
                row.images.set_row_data(index, image);
            }
        }
    }
    state.thumbnails = thumbnails;
}

/// `#RRGGBB`, or `#AARRGGBB` with the alpha ignored; pink when unreadable.
fn swatch(value: &str) -> slint::Color {
    hex_color(value).unwrap_or(slint::Color::from_rgb_u8(0xff, 0xc0, 0xcb))
}

fn hex_color(value: &str) -> Option<slint::Color> {
    let digits = value.trim().strip_prefix('#')?;
    if !matches!(digits.len(), 6 | 8) || !digits.bytes().all(|digit| digit.is_ascii_hexdigit()) {
        return None;
    }
    let number = u32::from_str_radix(digits, 16).ok()?;
    Some(slint::Color::from_argb_encoded(0xff00_0000 | number))
}

fn color_channel(value: &str) -> Option<u8> {
    let digits = value.trim();
    if digits.is_empty() || !digits.bytes().all(|digit| digit.is_ascii_digit()) {
        return None;
    }
    Some(digits.parse::<u8>().unwrap_or(u8::MAX))
}

fn refresh_controls(ui: &MainWindow, vm: &lively_ui::CustomiseViewModel) {
    let rows = vm
        .controls
        .iter()
        .map(|(name, control)| {
            let v = serde_json::to_value(control).unwrap_or_default();
            // Texts follow the language; values are the stored ones.
            let shown = vm
                .shown
                .get(name)
                .and_then(|control| serde_json::to_value(control).ok())
                .unwrap_or_else(|| v.clone());
            let kind = v["type"].as_str().unwrap_or("unknown");
            let value = if ["label", "button"].contains(&kind) {
                &shown["value"]
            } else {
                &v["value"]
            };
            let folder_items = vm.folder_items.get(name);
            let folder_index = folder_items
                .and_then(|items| {
                    items
                        .iter()
                        .position(|item| Some(item.as_str()) == v["value"].as_str())
                })
                .map_or(-1, |index| index as i32);
            PropertyRow {
                name: name.into(),
                label: shown["text"].as_str().unwrap_or(name).into(),
                kind: kind.into(),
                value: value.as_str().unwrap_or_default().into(),
                help: shown["help"].as_str().unwrap_or_default().into(),
                preview: vm
                    .folder_previews
                    .get(name)
                    .map_or_else(slint::Image::default, |picture| picture.image()),
                checked: v["value"].as_bool().unwrap_or(false),
                number: v["value"].as_f64().unwrap_or_default() as f32,
                minimum: v["min"].as_f64().unwrap_or_default() as f32,
                maximum: v["max"].as_f64().unwrap_or(100.) as f32,
                step: v["step"].as_f64().unwrap_or(1.) as f32,
                swatch: swatch(v["value"].as_str().unwrap_or_default()),
                items: ModelRc::new(VecModel::from(
                    folder_items
                        .cloned()
                        .unwrap_or_else(|| {
                            shown["items"]
                                .as_array()
                                .into_iter()
                                .flatten()
                                .filter_map(Value::as_str)
                                .map(str::to_string)
                                .collect::<Vec<_>>()
                        })
                        .into_iter()
                        .map(Into::into)
                        .collect::<Vec<_>>(),
                )),
                index: if folder_items.is_some() {
                    folder_index
                } else {
                    v["value"].as_i64().unwrap_or_default() as i32
                },
            }
        })
        .collect::<Vec<_>>();
    let shown = ui.get_controls();
    let same_panel = shown.row_count() == rows.len()
        && shown
            .iter()
            .zip(&rows)
            .all(|(a, b)| a.name == b.name && a.kind == b.kind);
    if same_panel {
        for (index, row) in rows.into_iter().enumerate() {
            shown.set_row_data(index, row);
        }
    } else {
        ui.set_controls(ModelRc::new(VecModel::from(rows)));
    }
}

#[cfg(test)]
mod command_integration {
    use super::*;
    use slint::platform::{
        EventLoopProxy, Platform, WindowAdapter,
        software_renderer::{MinimalSoftwareWindow, RepaintBufferType},
    };
    use std::{io::Write, process::Stdio, rc::Rc, sync::mpsc};

    enum Event {
        Invoke(Box<dyn FnOnce() + Send>),
        Quit,
    }
    struct Proxy(mpsc::Sender<Event>);
    impl EventLoopProxy for Proxy {
        fn quit_event_loop(&self) -> Result<(), slint::EventLoopError> {
            self.0
                .send(Event::Quit)
                .map_err(|_| slint::EventLoopError::EventLoopTerminated)
        }
        fn invoke_from_event_loop(
            &self,
            event: Box<dyn FnOnce() + Send>,
        ) -> Result<(), slint::EventLoopError> {
            self.0
                .send(Event::Invoke(event))
                .map_err(|_| slint::EventLoopError::EventLoopTerminated)
        }
    }
    struct Headless {
        window: Rc<MinimalSoftwareWindow>,
        sender: mpsc::Sender<Event>,
        receiver: mpsc::Receiver<Event>,
    }
    impl Platform for Headless {
        fn create_window_adapter(&self) -> Result<Rc<dyn WindowAdapter>, slint::PlatformError> {
            Ok(self.window.clone())
        }
        fn duration_since_start(&self) -> std::time::Duration {
            static START: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();
            look::TIME
                .get()
                .unwrap_or_else(|| START.get_or_init(std::time::Instant::now).elapsed())
        }
        fn new_event_loop_proxy(&self) -> Option<Box<dyn EventLoopProxy>> {
            Some(Box::new(Proxy(self.sender.clone())))
        }
        fn run_event_loop(&self) -> Result<(), slint::PlatformError> {
            while let Ok(Event::Invoke(event)) = self
                .receiver
                .recv_timeout(std::time::Duration::from_secs(5))
            {
                event();
            }
            Ok(())
        }
    }

    // PROP-07
    #[test]
    fn colour_swatches_and_export_names() {
        let rgb = |r, g, b| slint::Color::from_rgb_u8(r, g, b);
        assert_eq!(swatch("#102030"), rgb(0x10, 0x20, 0x30));
        assert_eq!(swatch("#80102030"), rgb(0x10, 0x20, 0x30));
        for unreadable in ["", "red", "#12345", "102030"] {
            assert_eq!(swatch(unreadable), rgb(0xff, 0xc0, 0xcb), "{unreadable}");
        }
        assert_eq!(file_name_from("A: b/c?"), "A_ b_c_.zip");
        assert_eq!(file_name_from(" .. "), "wallpaper.zip");
    }

    #[test]
    fn redirected_stream_applies_each_action_on_slint_event_loop() {
        if std::env::var_os("LIVELY_UI_STDIN_PROBE").is_none() {
            let mut child = std::process::Command::new(std::env::current_exe().unwrap())
                .args(["--exact", "command_integration::redirected_stream_applies_each_action_on_slint_event_loop"])
                .env("LIVELY_UI_STDIN_PROBE", "1")
                .stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped())
                .spawn().unwrap();
            child.stdin.take().unwrap().write_all(b"WM RECT -1920 40 1000 680\nWM SHOW\nLM SHOWBUSY\nLM HIDEBUSY\nLM SHOWCUSTOMISEPANEL\nLM SHOWAPPUPDATEPAGE\n").unwrap();
            let result = child.wait_with_output().unwrap();
            assert!(
                result.status.success(),
                "{}{}",
                String::from_utf8_lossy(&result.stdout),
                String::from_utf8_lossy(&result.stderr)
            );
            return;
        }
        let (sender, receiver) = mpsc::channel();
        let adapter = MinimalSoftwareWindow::new(RepaintBufferType::NewBuffer);
        slint::platform::set_platform(Box::new(Headless {
            window: adapter,
            sender,
            receiver,
        }))
        .unwrap();
        let window = MainWindow::new().unwrap();
        let weak = window.as_weak();
        let (done_tx, done_rx) = mpsc::channel();
        let reader = std::thread::spawn(move || {
            read_commands(std::io::stdin().lock(), |command| {
                let done_tx = done_tx.clone();
                weak.upgrade_in_event_loop(move |ui| {
                    apply_core_command(&ui, command.clone());
                    match command {
                        CoreCommand::Show => assert!(ui.window().is_visible()),
                        CoreCommand::Busy(busy) => assert_eq!(ui.get_core_busy(), busy),
                        CoreCommand::ControlPanel => assert_eq!(ui.get_page(), "Control panel"),
                        CoreCommand::Updates => {
                            assert_eq!(ui.get_page(), "Updates");
                            done_tx.send(()).unwrap();
                            slint::quit_event_loop().unwrap();
                        }
                        CoreCommand::LibraryPreview(_)
                        | CoreCommand::LibraryPreviewClosed(_)
                        | CoreCommand::ReloadSettings => {}
                        CoreCommand::Rect { width, height, .. } => {
                            assert_eq!(ui.window().size(), slint::PhysicalSize::new(width, height))
                        }
                    }
                })
                .is_ok()
            })
            .unwrap();
        });
        slint::run_event_loop().unwrap();
        reader.join().unwrap();
        done_rx
            .recv_timeout(std::time::Duration::from_secs(1))
            .expect("all commands reached the event loop");
    }

    /// A connected window on a fake core, with a hand-driven event loop.
    #[cfg(windows)]
    struct Harness {
        events: mpsc::Receiver<Event>,
        rig: crate::common::Rig,
        window: MainWindow,
        app: App,
        software: Rc<MinimalSoftwareWindow>,
    }

    #[cfg(windows)]
    impl Harness {
        fn new(edit: impl FnOnce(&mut lively_models::SettingsModel)) -> Self {
            let (sender, events) = mpsc::channel();
            let (_unused, receiver) = mpsc::channel();
            let software = MinimalSoftwareWindow::new(RepaintBufferType::NewBuffer);
            slint::platform::set_platform(Box::new(Headless {
                window: software.clone(),
                sender,
                receiver,
            }))
            .unwrap();
            let rig = crate::common::Rig::new(edit);
            let window = MainWindow::new().unwrap();
            let app = App {
                state: Arc::new(Mutex::new(State {
                    columns: 3,
                    ..Default::default()
                })),
                queue: rig.worker.queue().unwrap(),
                pipe: rig.pipe.clone(),
                data_root: Some(rig.data.path().to_path_buf()),
                window: window.as_weak(),
            };
            connect(&window, &app);
            Self {
                events,
                rig,
                window,
                app,
                software,
            }
        }

        /// The colour of the window's top left corner, drawn by the software renderer.
        fn corner(&self) -> slint::Rgb8Pixel {
            let (width, height) = (240u32, 160u32);
            self.software
                .set_size(slint::PhysicalSize::new(width, height));
            self.window.show().unwrap();
            slint::platform::update_timers_and_animations();
            self.window.window().request_redraw();
            let mut pixels = vec![slint::Rgb8Pixel::default(); (width * height) as usize];
            self.software.draw_if_needed(|renderer| {
                renderer.render(&mut pixels, width as usize);
            });
            pixels[3 * width as usize + 3]
        }

        /// Drive a real tile hit-test and Slint callback on the software window.
        fn click(&self, x: f32, y: f32) {
            self.software.set_size(slint::PhysicalSize::new(875, 875));
            self.window.show().unwrap();
            slint::platform::update_timers_and_animations();
            self.window.window().request_redraw();
            self.software.draw_if_needed(|renderer| {
                let mut pixels = vec![slint::Rgb8Pixel::default(); 875 * 875];
                renderer.render(&mut pixels, 875);
            });
            let position = slint::LogicalPosition::new(x, y);
            self.window
                .window()
                .dispatch_event(slint::platform::WindowEvent::PointerMoved { position });
            self.window
                .window()
                .dispatch_event(slint::platform::WindowEvent::PointerPressed {
                    position,
                    button: slint::platform::PointerEventButton::Left,
                });
            self.window
                .window()
                .dispatch_event(slint::platform::WindowEvent::PointerReleased {
                    position,
                    button: slint::platform::PointerEventButton::Left,
                });
        }

        /// Run the event loop until `done`.
        fn until(&self, what: &str, done: impl Fn() -> bool) {
            let deadline = std::time::Instant::now() + std::time::Duration::from_secs(30);
            while !done() {
                if let Ok(Event::Invoke(event)) = self
                    .events
                    .recv_timeout(std::time::Duration::from_millis(10))
                {
                    event();
                }
                slint::platform::update_timers_and_animations();
                assert!(std::time::Instant::now() < deadline, "timed out: {what}");
            }
        }
    }

    /// Run one test in its own process: the Slint platform is per process.
    #[cfg(windows)]
    fn in_own_process(name: &str) -> bool {
        if std::env::var("LIVELY_UI_WINDOW_PROBE").as_deref() == Ok(name) {
            lively_common::platform::system::refuse_foreign_dlls();
            return true;
        }
        let result = std::process::Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                &format!("command_integration::{name}"),
                "--include-ignored",
            ])
            .env("LIVELY_UI_WINDOW_PROBE", name)
            .output()
            .unwrap();
        assert!(
            result.status.success(),
            "{}{}",
            String::from_utf8_lossy(&result.stdout),
            String::from_utf8_lossy(&result.stderr)
        );
        false
    }

    /// Run one test in its own process on the OS main thread (`--test-threads=1`) so the real
    /// Slint winit backend can create native Win32 HWNDs.
    #[cfg(windows)]
    fn in_own_main_thread(name: &str) -> bool {
        if std::env::var("LIVELY_UI_WINDOW_PROBE").as_deref() == Ok(name) {
            lively_common::platform::system::refuse_foreign_dlls();
            return true;
        }
        let result = std::process::Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                &format!("command_integration::{name}"),
                "--include-ignored",
                "--test-threads=1",
            ])
            .env("LIVELY_UI_WINDOW_PROBE", name)
            .output()
            .unwrap();
        assert!(
            result.status.success(),
            "{}{}",
            String::from_utf8_lossy(&result.stdout),
            String::from_utf8_lossy(&result.stderr)
        );
        false
    }

    #[allow(dead_code)]
    #[path = "../../tests/file_server/mod.rs"]
    mod file_server;
    #[path = "../window_look_tests.rs"]
    mod look;
    #[path = "../../tests/mock_gallery/mod.rs"]
    mod mock_gallery;
    #[path = "../window_page_tests.rs"]
    mod pages;

    // SET-39: reduced motion keeps cards still; normal mode plays the preview.
    #[test]
    fn reduced_motion_keeps_library_cards_still() {
        let mut state = State::default();
        state.library.entries = vec![
            lively_ui::LibraryEntry {
                id: "a".into(),
                preview: Some("a.GIF".into()),
                ..Default::default()
            },
            lively_ui::LibraryEntry {
                id: "b".into(),
                preview: Some("b.webp".into()),
                ..Default::default()
            },
            lively_ui::LibraryEntry {
                id: "c".into(),
                ..Default::default()
            },
        ];
        for (mode, clip) in [(0, Some("a.GIF")), (1, None), (2, None)] {
            state.settings.ui_mode = lively_models::LivelyGUIState(mode);
            assert_eq!(hover_clip(&state, "a").as_deref(), clip, "mode {mode}");
        }
        state.settings.ui_mode = lively_models::LivelyGUIState(0);
        assert_eq!(hover_clip(&state, "b"), None, "only GIF clips animate");
        assert_eq!(hover_clip(&state, "c"), None, "no clip");
        assert_eq!(hover_clip(&state, "gone"), None, "unknown card");
    }

    fn free_port() -> u16 {
        std::net::TcpListener::bind("127.0.0.1:0")
            .unwrap()
            .local_addr()
            .unwrap()
            .port()
    }

    /// GAL-01 and GAL-06 in the window: a release configuration shows "Coming soon" and offers
    /// no sign-in, yet a stored session is restored at start.
    #[cfg(windows)]
    #[test]
    fn gallery_page_without_login_says_coming_soon() {
        if !in_own_process("gallery_page_without_login_says_coming_soon") {
            return;
        }
        let runtime = tokio::runtime::Runtime::new().unwrap();
        let server = runtime.block_on(mock_gallery::MockServer::start(
            mock_gallery::gallery_server(|r| mock_gallery::search_page(&r.target)),
        ));
        let harness = Harness::new(|_| {});
        let Harness {
            rig, window, app, ..
        } = &harness;
        let opened = Arc::new(Mutex::new(0usize));
        {
            let counter = opened.clone();
            let mut state = app.state();
            state.gallery.config = Some(lively_gallery::GalleryConfig {
                base_url: server.url.clone(),
                callback_port: free_port(),
                login_enabled: false,
                ..lively_gallery::GalleryConfig::upstream()
            });
            state.gallery.open_browser = Some(Arc::new(move |_| *counter.lock().unwrap() += 1));
        }
        window.set_page("Gallery".into());
        window.invoke_navigate("Gallery".into());
        app.send(Command::SettingsUi);
        harness.until("settings", || app.state().ready);
        assert!(!window.get_gallery_login_enabled());
        assert!(!window.get_gallery_signed_in());
        // Pressing the (hidden) sign-in key changes nothing and opens no browser.
        window.invoke_activate("gallery:sign-in:google".into());
        harness.until("refused", || !window.get_gallery_error().is_empty());
        assert!(!window.get_gallery_busy());
        assert_eq!(*opened.lock().unwrap(), 0);
        assert!(server.requests().is_empty());
        let _ = rig;
    }

    // GAL-06 (the stored session at start), GAL-14 (the placeholder tile) and GAL-15.
    #[cfg(windows)]
    #[test]
    fn a_running_gallery_download_holds_a_tile_until_it_is_cancelled() {
        use lively_gallery::TokenStore;
        if !in_own_process("a_running_gallery_download_holds_a_tile_until_it_is_cancelled") {
            return;
        }
        let runtime = tokio::runtime::Runtime::new().unwrap();
        let archive = mock_gallery::zip_of(&[("LivelyInfo.json", mock_gallery::INFO)]);
        let server = runtime.block_on(mock_gallery::MockServer::start(
            mock_gallery::gallery_server(move |r| {
                r.target
                    .ends_with("/download")
                    .then(|| mock_gallery::Response::ok(archive.clone()).stall_after(20))
            }),
        ));
        let harness = Harness::new(|_| {});
        let Harness {
            rig, window, app, ..
        } = &harness;
        let paths = lively_ui::profile_paths(Some(rig.data.path())).unwrap();
        lively_gallery::FileTokenStore::new(&paths.tokens_path)
            .set(lively_gallery::TokensModel {
                access_token: Some("good".into()),
                refresh_token: Some("refresh".into()),
                provider: Some("GITHUB".into()),
                expiration: "2999-01-01T00:00:00Z".into(),
            })
            .unwrap();
        app.state().gallery.config = Some(lively_gallery::GalleryConfig {
            base_url: server.url.clone(),
            login_enabled: false,
            ..lively_gallery::GalleryConfig::upstream()
        });
        window.set_page("Gallery".into());
        app.send(Command::SettingsUi);
        harness.until("session restored at start", || {
            window.get_gallery_signed_in()
        });
        assert_eq!(
            server.log().first().map(String::as_str),
            Some("GET /api/users/@me")
        );
        assert!(
            !window.get_share_upload_enabled(),
            "release build: signed in, no upload"
        );
        window.set_page("Library".into());
        window.invoke_activate("gallery:download:w1".into());
        let placeholder = || {
            window.get_tiles().iter().find_map(|row| {
                row.ids
                    .iter()
                    .position(|id| id == "gallery:w1")
                    .map(|index| row.progress.row_data(index).unwrap().to_string())
            })
        };
        harness.until("placeholder", || placeholder().is_some());
        assert!(
            placeholder().unwrap().ends_with(" MB"),
            "{:?}",
            placeholder()
        );
        apply_core_command(window, CoreCommand::Busy(true));
        harness.click(150., 240.);
        assert!(
            !window_gallery::selected(&app.state(), "gallery:w1"),
            "the busy overlay blocks tile clicks"
        );
        apply_core_command(window, CoreCommand::Busy(false));
        harness.click(150., 240.);
        assert!(
            window_gallery::selected(&app.state(), "gallery:w1"),
            "clicking the downloading tile selects it"
        );
        assert!(window.get_tiles().iter().any(|row| {
            row.ids
                .iter()
                .enumerate()
                .any(|(index, id)| id == "gallery:w1" && row.active.row_data(index).unwrap())
        }));
        window.invoke_action("gallery-cancel".into(), "gallery:w1".into());
        harness.until("placeholder removed", || placeholder().is_none());
        assert!(!window_gallery::selected(&app.state(), "gallery:w1"));
        let wallpapers = rig.data.path().join("Library").join("wallpapers");
        assert_eq!(std::fs::read_dir(&wallpapers).map_or(0, Iterator::count), 0);
        assert!(
            !window
                .get_tiles()
                .iter()
                .any(|row| row.ids.iter().any(|id| id.starts_with("gallery:")))
        );
    }

    // GAL-06, GAL-09, GAL-10, GAL-11, GAL-12, GAL-14, GAL-17, GAL-18, GAL-19
    #[cfg(windows)]
    #[test]
    fn gallery_page_follows_the_gallery() {
        use lively_gallery::TokenStore;
        if !in_own_process("gallery_page_follows_the_gallery") {
            return;
        }
        let runtime = tokio::runtime::Runtime::new().unwrap();
        let server = runtime.block_on(mock_gallery::MockServer::start(
            mock_gallery::gallery_server(|r| mock_gallery::search_page(&r.target)),
        ));
        let harness = Harness::new(|_| {});
        let Harness {
            rig, window, app, ..
        } = &harness;
        let port = free_port();
        {
            let mut state = app.state();
            state.gallery.config = Some(lively_gallery::GalleryConfig {
                base_url: server.url.clone(),
                callback_port: port,
                login_enabled: true,
                ..lively_gallery::GalleryConfig::upstream()
            });
            state.gallery.restore_delay = Some(std::time::Duration::from_millis(50));
            state.gallery.open_browser = Some(Arc::new(move |_| {
                std::thread::spawn(move || {
                    use std::io::{Read, Write};
                    let mut stream = std::net::TcpStream::connect(("127.0.0.1", port)).unwrap();
                    write!(
                        stream,
                        "GET /signin-oidc?code=abc HTTP/1.1\r\nHost: x\r\nConnection: close\r\n\r\n"
                    )
                    .unwrap();
                    let _ = stream.read_to_string(&mut String::new());
                });
            }));
        }
        let library = rig.data.path().join("Library").join("wallpapers");
        std::fs::create_dir_all(&library).unwrap();
        window.set_page("Gallery".into());
        window.invoke_navigate("Gallery".into());
        app.send(Command::SettingsUi);
        harness.until("settings", || app.state().ready);

        // Sign-in is offered; the user signs in, is greeted by name, and the
        // missing subscriptions are offered, all selected (GAL-09, GAL-11).
        assert!(window.get_gallery_login_enabled() && !window.get_gallery_signed_in());
        window.invoke_activate("gallery:sign-in:google".into());
        assert!(window.get_gallery_busy());
        harness.until("greeting", || window.get_gallery_message().ends_with("Ann"));
        assert!(!window.get_gallery_signed_in(), "the greeting shows first");
        harness.until("collection", || window.get_gallery_signed_in());
        harness.until("restore offer", || window.get_gallery_restore_open());
        let restore = window.get_gallery_restore();
        assert_eq!(restore.row_count(), 3);
        assert!(restore.iter().all(|row| row.selected));
        window.invoke_activate("gallery:restore-none".into());
        assert!(window.get_gallery_restore().iter().all(|row| !row.selected));
        window.invoke_activate("gallery:restore-toggle:1".into());
        let selected: Vec<_> = window
            .get_gallery_restore()
            .iter()
            .filter(|row| row.selected)
            .map(|row| row.id.to_string())
            .collect();
        assert_eq!(selected, ["w2"]);

        // The collection: ten per page, more on request, an end note at the end (GAL-12).
        harness.until("first page", || window.get_gallery_rows().row_count() == 10);
        harness.until("pictures", || {
            window
                .get_gallery_rows()
                .iter()
                .all(|row| row.image.size().width > 0)
        });
        window.invoke_activate("gallery:more".into());
        harness.until("second page", || {
            window.get_gallery_rows().row_count() == 13
        });
        assert_eq!(window.get_gallery_count_text(), "13");
        window.invoke_activate("gallery:more".into());
        harness.until("end", || window.get_gallery_end());
        assert_eq!(window.get_gallery_rows().row_count(), 13);

        // Restore downloads the chosen one into the library (GAL-14).
        window.invoke_activate("gallery:restore-confirm".into());
        assert!(!window.get_gallery_restore_open());
        window.invoke_action("set".into(), "gallery:w2".into());
        assert!(window_gallery::selected(&app.state(), "gallery:w2"));
        assert!(
            rig.core()
                .log
                .iter()
                .all(|line| !line.starts_with("set gallery:"))
        );
        harness.until("installed", || {
            app.state()
                .library
                .entries
                .iter()
                .any(|entry| entry.gallery_id == "w2")
        });
        let folder = app
            .state()
            .library
            .entries
            .iter()
            .find(|entry| entry.gallery_id == "w2")
            .unwrap()
            .id
            .clone();
        assert!(std::path::Path::new(&folder).starts_with(&library));
        harness.until("selected download applied", || {
            rig.core()
                .log
                .iter()
                .any(|line| line == &format!("set {folder} on display-1"))
        });
        assert!(!window_gallery::selected(&app.state(), "gallery:w2"));
        // The subscriptions page lists it as installed, the others first (GAL-17).
        window.invoke_activate("gallery:view:manage".into());
        harness.until("subscriptions", || {
            let rows: Vec<_> = window
                .get_gallery_subscriptions()
                .iter()
                .map(|row| (row.id.to_string(), row.installed))
                .collect();
            rows == [
                ("w1".into(), false),
                ("w3".into(), false),
                ("w2".into(), true),
            ]
        });
        let deletes = || {
            server
                .log()
                .iter()
                .filter(|l| l.starts_with("DELETE"))
                .count()
        };
        // Deleting from the subscriptions page keeps the subscription (GAL-18).
        window.invoke_activate("gallery:delete:w2".into());
        harness.until("deleted", || {
            !app.state()
                .library
                .entries
                .iter()
                .any(|entry| entry.gallery_id == "w2")
        });
        std::thread::sleep(std::time::Duration::from_millis(300));
        assert_eq!(deletes(), 0);
        // Deleting from the library unsubscribes.
        window.invoke_activate("gallery:download:w2".into());
        window.invoke_action("set".into(), "gallery:w2".into());
        window.invoke_action("set".into(), "another-choice".into());
        assert!(!window_gallery::selected(&app.state(), "gallery:w2"));
        harness.until("installed again", || {
            app.state()
                .library
                .entries
                .iter()
                .any(|entry| entry.gallery_id == "w2")
        });
        assert_eq!(
            rig.core()
                .log
                .iter()
                .filter(|line| line.starts_with("set ") && line.contains("wallpapers"))
                .count(),
            1,
            "a download selected earlier must not replace the user's later choice"
        );
        let folder = app
            .state()
            .library
            .entries
            .iter()
            .find(|entry| entry.gallery_id == "w2")
            .unwrap()
            .id
            .clone();
        // The share page uploads while signed in with login enabled (GAL-20).
        assert!(window.get_share_upload_enabled());
        window.invoke_action("upload".into(), folder.clone().into());
        harness.until("uploaded", || {
            server.log().iter().any(|l| l == "POST /api/gallery")
        });
        harness.until("export removed", || {
            lively_ui::profile_paths(Some(rig.data.path()))
                .map(|paths| {
                    !paths
                        .temp_dir
                        .join(format!("upload-{}.zip", std::process::id()))
                        .exists()
                })
                .unwrap()
        });
        window.invoke_action("confirm-delete".into(), folder.into());
        harness.until("unsubscribed", || deletes() == 1);
        assert!(
            server
                .log()
                .contains(&"DELETE /api/users/@me/wallpapers/w2".to_owned())
        );

        // The account: confirmation first, then sign-out (GAL-19).
        // The delete went back to the library; the user returns to the gallery.
        window.set_page("Gallery".into());
        window.invoke_navigate("Gallery".into());
        window.invoke_activate("gallery:view:profile".into());
        window.invoke_activate("gallery:delete-account".into());
        assert!(window.get_gallery_confirm_delete());
        window.invoke_activate("gallery:delete-account-cancelled".into());
        assert!(!window.get_gallery_confirm_delete());
        window.invoke_activate("gallery:sign-out".into());
        harness.until("signed out", || !window.get_gallery_signed_in());
        assert!(server.log().contains(&"GET /api/auth/logout".to_owned()));
        assert!(
            lively_gallery::FileTokenStore::new(
                &lively_ui::profile_paths(Some(rig.data.path()))
                    .unwrap()
                    .tokens_path
            )
            .get()
            .is_none_or(|tokens| tokens.access_token.is_none()),
            "the tokens are forgotten"
        );
    }

    #[cfg(windows)]
    fn depth_harness() -> Harness {
        let h = Harness::new(|settings| {
            settings.app_version = Some("9.8.7.6".into());
            settings.control_panel_opened = true;
        });
        h.app.send(Command::SettingsUi);
        h.until("settings", || h.app.state().ready);
        h
    }

    #[cfg(windows)]
    fn open_depth(h: &Harness) -> PathBuf {
        let path = h.rig.data.path().join("Landscape.png");
        image::RgbImage::from_pixel(40, 20, image::Rgb([230, 40, 10]))
            .save(&path)
            .unwrap();
        window_depth::open(&h.app, &h.window, path.clone());
        h.until("input preview", || !h.window.get_depth_busy());
        assert_eq!(h.window.get_page(), "Depth wallpaper");
        assert_eq!(h.window.get_depth_picture().size().width, 40);
        path
    }

    #[cfg(windows)]
    fn model_package() -> Vec<u8> {
        let mut archive = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
        for (name, body) in [
            ("model.onnx", "fixture marker, not ONNX"),
            ("Templates/0/index.html", "<p>Depth</p>"),
            (
                "Templates/0/LivelyInfo.json",
                r#"{"Type":1,"FileName":"index.html","Thumbnail":"thumbnail.jpg"}"#,
            ),
        ] {
            archive
                .start_file(name, zip::write::SimpleFileOptions::default())
                .unwrap();
            archive.write_all(body.as_bytes()).unwrap();
        }
        archive.finish().unwrap().into_inner()
    }

    #[cfg(windows)]
    fn model_server(
        h: &Harness,
        stall: bool,
    ) -> (tokio::runtime::Runtime, mock_gallery::MockServer) {
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(1)
            .enable_all()
            .build()
            .unwrap();
        let package = model_package();
        let server = runtime.block_on(mock_gallery::MockServer::start(move |request| {
            use mock_gallery::Response;
            match request.target.as_str() {
                "/api/releases" => Response::ok(serde_json::json!([{"assets":[
                    {"name":"midas_small.zip","browser_download_url":format!("http://{}/model",request.host)}
                ]}]).to_string()),
                "/model" if stall => Response::ok(package.clone()).stall_after(32),
                "/model" => Response::ok(package.clone()),
                _ => Response::new(503, "Unavailable"),
            }
        }));
        h.app.state().depth.releases = Some(format!("{}releases", server.url));
        (runtime, server)
    }

    #[cfg(windows)]
    #[test]
    fn depth_download_installs_loopback_asset_and_reports_progress() {
        if !in_own_process("depth_download_installs_loopback_asset_and_reports_progress") {
            return;
        }
        let h = depth_harness();
        let (_runtime, server) = model_server(&h, false);
        open_depth(&h);
        assert!(!h.window.get_depth_installed());
        assert!(server.log().is_empty());
        h.window.invoke_action("depth-download".into(), "".into());
        h.until("installed", || h.window.get_depth_installed());
        assert_eq!(server.log(), ["GET /api/releases", "GET /model"]);
        assert_eq!(h.window.get_depth_progress(), 1.);
        let paths = lively_ui::profile_paths(Some(h.rig.data.path())).unwrap();
        assert!(paths.midas_dir.join("Templates/0/index.html").is_file());
        assert!(paths.midas_dir.join("model.onnx").is_file());
        assert_eq!(std::fs::read_dir(paths.temp_dir).unwrap().count(), 0);
    }

    #[cfg(windows)]
    #[test]
    fn depth_download_cancels_stalled_body_and_shows_http_error_with_wiki() {
        if !in_own_process("depth_download_cancels_stalled_body_and_shows_http_error_with_wiki") {
            return;
        }
        let h = depth_harness();
        let (_runtime, server) = model_server(&h, true);
        open_depth(&h);
        h.window.invoke_action("depth-download".into(), "".into());
        h.until("partial progress", || h.window.get_depth_progress() > 0.);
        h.window.invoke_action("depth-cancel".into(), "".into());
        let start = std::time::Instant::now();
        h.until("cancelled transfer", || !h.window.get_depth_busy());
        assert!(start.elapsed() < std::time::Duration::from_secs(5));
        assert!(!h.window.get_depth_installed());
        assert!(h.window.get_depth_error().is_empty());
        let paths = lively_ui::profile_paths(Some(h.rig.data.path())).unwrap();
        assert!(!paths.midas_dir.join("model.onnx").exists());
        assert_eq!(std::fs::read_dir(paths.temp_dir).unwrap().count(), 0);

        h.app.state().depth.releases = Some(format!("{}error", server.url));
        h.window.invoke_action("depth-download".into(), "".into());
        h.until("request error", || !h.window.get_depth_error().is_empty());
        assert!(h.window.get_depth_error().contains("503"));
        assert_eq!(
            h.window.get_depth_wiki(),
            "https://github.com/rocksdanister/lively/wiki/machine-learning"
        );
    }

    #[cfg(windows)]
    fn fake_depth(_: &Path) -> Result<Box<dyn lively_ml::DepthEstimator>, lively_ml::MlError> {
        struct Fake;
        impl lively_ml::DepthEstimator for Fake {
            fn estimate(
                &mut self,
                source: &image::RgbImage,
            ) -> Result<lively_ml::DepthMap, lively_ml::MlError> {
                assert_eq!(source.dimensions(), (40, 20));
                lively_ml::DepthMap::from_raw(vec![0., 1.], 2, 1, source.dimensions())
            }
        }
        Ok(Box::new(Fake))
    }

    #[cfg(windows)]
    fn install_depth_fixture(h: &Harness) {
        let paths = lively_ui::profile_paths(Some(h.rig.data.path())).unwrap();
        let package = h.rig.data.path().join("fake-model.zip");
        std::fs::write(&package, model_package()).unwrap();
        lively_ml::ModelStore::new(paths.midas_dir)
            .install(&package)
            .unwrap();
        h.app.state().depth.estimator = Some(fake_depth);
    }

    #[cfg(windows)]
    #[test]
    fn depth_wallpaper_receives_localized_description_and_core_version() {
        if !in_own_process("depth_wallpaper_receives_localized_description_and_core_version") {
            return;
        }
        let h = depth_harness();
        install_depth_fixture(&h);
        open_depth(&h);
        h.window.invoke_action("depth-run".into(), "".into());
        h.until("added", || {
            h.app
                .state()
                .library
                .entries
                .iter()
                .any(|item| item.title == "Landscape")
        });
        let folder = h.app.state().library.entries[0].id.clone();
        let path = Path::new(&folder);
        let metadata: Value =
            serde_json::from_slice(&std::fs::read(path.join("LivelyInfo.json")).unwrap()).unwrap();
        assert_eq!(metadata["Title"], "Landscape");
        assert_eq!(metadata["Desc"], "AI generated depth wallpaper");
        assert_eq!(metadata["AppVersion"], "9.8.7.6");
        assert_eq!(
            image::image_dimensions(path.join("thumbnail.jpg")).unwrap(),
            (480, 270)
        );
        assert!(path.join("index.html").is_file());
    }

    #[cfg(windows)]
    #[test]
    fn depth_dialog_previews_before_adding_and_applying() {
        if !in_own_process("depth_dialog_previews_before_adding_and_applying") {
            return;
        }
        let h = depth_harness();
        install_depth_fixture(&h);
        open_depth(&h);
        let input = h.window.get_depth_picture().to_rgba8().unwrap();
        assert_eq!(input.as_slice()[0].r, 230);
        assert_eq!(input.as_slice()[0].g, 40);
        h.window.invoke_action("depth-run".into(), "".into());
        assert!(h.window.get_depth_busy());
        h.window.invoke_escape();
        assert_eq!(h.window.get_page(), "Depth wallpaper");
        h.until("depth preview", || {
            h.window.get_depth_status() == "Completed!"
        });
        let depth = h.window.get_depth_picture().to_rgba8().unwrap();
        assert_ne!(depth.as_slice(), input.as_slice());
        assert_eq!(depth.as_slice()[0].r, depth.as_slice()[0].g);
        assert!(h.window.get_depth_busy());
        assert!(h.app.state().library.entries.is_empty());
        assert_eq!(
            std::fs::read_dir(h.rig.data.path().join("Library/wallpapers"))
                .unwrap()
                .count(),
            0
        );
        assert!(!h.rig.core().log.iter().any(|line| line.starts_with("set ")));
        h.until("applied", || {
            h.rig.core().log.iter().any(|line| line.starts_with("set "))
        });
        let item = h.app.state().library.entries[0].id.clone();
        assert!(
            h.rig
                .core()
                .log
                .iter()
                .any(|line| line.starts_with(&format!("set {item} on ")))
        );
        assert_eq!(h.window.get_page(), "Library");
    }

    #[cfg(windows)]
    #[test]
    fn depth_dialog_reports_an_unusable_model_without_publishing() {
        if !in_own_process("depth_dialog_reports_an_unusable_model_without_publishing") {
            return;
        }
        let h = depth_harness();
        install_depth_fixture(&h);
        // The fixture's model is no ONNX file, so the real loader refuses it.
        h.app.state().depth.estimator = None;
        open_depth(&h);
        assert!(h.window.get_depth_error().is_empty());
        h.window.invoke_action("depth-run".into(), "".into());
        h.until("model error", || {
            h.window.get_depth_error().contains("depth model: ")
        });
        assert!(!h.window.get_depth_busy());
        assert_eq!(h.window.get_page(), "Depth wallpaper");
        assert!(h.app.state().library.entries.is_empty());
        assert!(!h.rig.data.path().join("Library/wallpapers").exists());
    }

    #[cfg(windows)]
    #[test]
    fn dropped_paths_without_an_extension_are_ignored() {
        if !in_own_process("dropped_paths_without_an_extension_are_ignored") {
            return;
        }
        let h = Harness::new(|_| {});
        for name in ["notes", "notes."] {
            window_library::dropped(&h.app, h.rig.data.path().join(name));
            assert!(h.app.state().dropped.is_empty(), "queued {name}");
        }
    }

    #[cfg(windows)]
    #[test]
    fn a_zip_without_root_metadata_shows_the_localized_refusal() {
        if !in_own_process("a_zip_without_root_metadata_shows_the_localized_refusal") {
            return;
        }
        let h = Harness::new(|_| {});
        h.app.send(Command::SettingsUi);
        h.until("settings", || h.app.state().ready);
        let folder = h.rig.data.path().join("archive");
        crate::common::wallpaper(&folder.join("nested"), "Nested");
        let package = h.rig.data.path().join("plain.zip");
        lively_common::archive::create_from_folders(&package, &[folder]).unwrap();
        h.window
            .invoke_action("import".into(), package.to_str().unwrap().into());
        h.until("ZIP refusal", || !h.window.get_notification().is_empty());
        assert_eq!(h.window.get_notification(), "Not Lively wallpaper file");
        assert!(h.app.state().library.entries.is_empty());
    }

    #[cfg(windows)]
    #[test]
    fn still_webp_uses_the_picture_import() {
        if !in_own_process("still_webp_uses_the_picture_import") {
            return;
        }
        let h = Harness::new(|_| {});
        h.app.send(Command::SettingsUi);
        h.until("settings", || h.app.state().ready);
        let picture = h.rig.data.path().join("still.webp");
        crate::common::picture(&picture);
        h.window
            .invoke_action("import".into(), picture.to_str().unwrap().into());
        assert_eq!(h.window.get_page(), "Create wallpaper");
        h.window.invoke_action("picture-open".into(), "".into());
        h.until("create requested", || {
            h.rig
                .core()
                .log
                .iter()
                .any(|line| line.starts_with("create "))
        });
        let expected = format!(
            "create {} {}",
            lively_models::WallpaperType::picture.0,
            picture.display()
        );
        let log = h.rig.take_log();
        assert!(log.contains(&expected), "{log:?}");
    }

    #[cfg(windows)]
    #[test]
    // LIB-22: animated `.webp` prompts for confirmation; cancelling skips conversion and create,
    // confirming converts off-thread to `.mp4` and creates a video wallpaper.
    fn animated_webp_asks_confirmation_then_converts_to_mp4() {
        if !in_own_process("animated_webp_asks_confirmation_then_converts_to_mp4") {
            return;
        }
        let make_animated_webp = |width: u32, height: u32| -> Vec<u8> {
            let solid_vp8l = |rgba: [u8; 4]| -> Vec<u8> {
                let mut bits = Vec::<u8>::new();
                let mut acc = 0u64;
                let mut nbits = 0u32;
                let mut push = |val: u32, count: u32| {
                    acc |= u64::from(val) << nbits;
                    nbits += count;
                    while nbits >= 8 {
                        bits.push((acc & 0xff) as u8);
                        acc >>= 8;
                        nbits -= 8;
                    }
                };
                push(0, 1);
                push(0, 1);
                push(0, 1);
                for ch in [rgba[1], rgba[0], rgba[2], rgba[3]] {
                    push(1, 1);
                    push(0, 1);
                    push(1, 1);
                    push(u32::from(ch), 8);
                }
                push(1, 1);
                push(0, 1);
                push(0, 1);
                push(0, 1);
                if nbits > 0 {
                    bits.push((acc & 0xff) as u8);
                }
                let mut out = Vec::with_capacity(5 + bits.len());
                out.push(0x2f);
                let header = (width - 1) | ((height - 1) << 14) | (1u32 << 28);
                out.extend_from_slice(&header.to_le_bytes());
                out.extend_from_slice(&bits);
                out
            };
            let push_chunk = |buf: &mut Vec<u8>, fourcc: &[u8; 4], payload: &[u8]| {
                buf.extend_from_slice(fourcc);
                buf.extend_from_slice(&(payload.len() as u32).to_le_bytes());
                buf.extend_from_slice(payload);
                if payload.len() & 1 != 0 {
                    buf.push(0);
                }
            };
            let mut body = Vec::new();
            let (wm1, hm1) = (width - 1, height - 1);
            push_chunk(
                &mut body,
                b"VP8X",
                &[
                    0x12,
                    0,
                    0,
                    0,
                    wm1 as u8,
                    (wm1 >> 8) as u8,
                    (wm1 >> 16) as u8,
                    hm1 as u8,
                    (hm1 >> 8) as u8,
                    (hm1 >> 16) as u8,
                ],
            );
            push_chunk(&mut body, b"ANIM", &[0, 0, 0, 255, 0, 0]);
            for rgba in [[220, 30, 30, 255], [30, 220, 40, 255]] {
                let mut anmf = Vec::new();
                anmf.extend_from_slice(&[0, 0, 0, 0, 0, 0]);
                anmf.extend_from_slice(&[wm1 as u8, (wm1 >> 8) as u8, (wm1 >> 16) as u8]);
                anmf.extend_from_slice(&[hm1 as u8, (hm1 >> 8) as u8, (hm1 >> 16) as u8]);
                anmf.extend_from_slice(&[120, 0, 0]);
                anmf.push(0);
                push_chunk(&mut anmf, b"VP8L", &solid_vp8l(rgba));
                push_chunk(&mut body, b"ANMF", &anmf);
            }
            let mut out = Vec::with_capacity(12 + body.len());
            out.extend_from_slice(b"RIFF");
            out.extend_from_slice(&((4 + body.len()) as u32).to_le_bytes());
            out.extend_from_slice(b"WEBP");
            out.extend_from_slice(&body);
            out
        };

        let h = Harness::new(|_| {});
        h.app.send(Command::SettingsUi);
        h.until("settings", || h.app.state().ready);
        let animated = h.rig.data.path().join("motion.webp");
        std::fs::write(&animated, make_animated_webp(64, 48)).unwrap();

        // 1. Cancel declines conversion and sends no create RPC.
        h.window
            .invoke_action("import".into(), animated.to_str().unwrap().into());
        assert_eq!(h.window.get_page(), "Convert wallpaper");
        assert!(h.window.invoke_dialog_open());
        h.window.invoke_action("convert-cancel".into(), "".into());
        assert_eq!(h.window.get_page(), "Library");
        assert!(
            !h.rig
                .core()
                .log
                .iter()
                .any(|line| line.starts_with("create "))
        );

        // 2. Confirm converts to `.mp4` off-thread and submits a `video` create RPC.
        h.window
            .invoke_action("import".into(), animated.to_str().unwrap().into());
        assert_eq!(h.window.get_page(), "Convert wallpaper");
        h.window.invoke_action("convert-confirm".into(), "".into());
        h.until("converted mp4 create requested", || {
            h.rig
                .core()
                .log
                .iter()
                .any(|line| line.starts_with("create "))
        });
        let log = h.rig.take_log();
        let create_line = log
            .iter()
            .find(|line| line.starts_with("create "))
            .expect("create line");
        let prefix = format!("create {} ", lively_models::WallpaperType::video.0);
        let mp4_path = create_line
            .strip_prefix(&prefix)
            .expect("animated webp must create a video wallpaper");
        assert!(
            mp4_path.ends_with(".mp4") && Path::new(mp4_path).is_file(),
            "converted mp4 missing: {create_line}"
        );
        assert_eq!(h.window.get_page(), "Library");
    }

    #[cfg(windows)]
    #[test]
    fn single_picture_offers_depth_or_normal_import() {
        if !in_own_process("single_picture_offers_depth_or_normal_import") {
            return;
        }
        let h = depth_harness();
        h.window.set_page("Add wallpaper".into());
        h.window.invoke_action("create-wallpaper".into(), "".into());
        assert_eq!(h.window.get_page(), "Create wallpaper");
        assert!(!h.window.get_picture_selected());
        h.window.invoke_escape();
        let picture = h.rig.data.path().join("Picture.png");
        crate::common::picture(&picture);
        window_library::dropped(&h.app, picture.clone());
        h.until("picture drop dispatched", || {
            h.window.get_page() == "Create wallpaper"
                || h.rig
                    .core()
                    .log
                    .iter()
                    .any(|line| line.starts_with("create "))
        });
        assert_eq!(h.window.get_page(), "Create wallpaper");
        h.window.invoke_action("picture-depth".into(), "".into());
        h.until("input preview", || !h.window.get_depth_busy());
        assert_eq!(h.window.get_page(), "Depth wallpaper");
        h.window.invoke_escape();
        window_library::import_files(&h.app, &h.window, vec![picture.clone()]);
        assert_eq!(h.window.get_page(), "Create wallpaper");
        assert!(h.window.get_picture_selected());
        assert!(
            !h.rig
                .core()
                .log
                .iter()
                .any(|line| line.starts_with("create "))
        );
        h.window.invoke_action("picture-open".into(), "".into());
        h.until("ordinary import", || {
            h.rig
                .core()
                .log
                .iter()
                .any(|line| line.ends_with(picture.to_str().unwrap()))
        });
    }

    #[cfg(windows)]
    #[test]
    fn gallery_id_marks_only_the_subscribed_tile() {
        if !in_own_process("gallery_id_marks_only_the_subscribed_tile") {
            return;
        }
        let h = Harness::new(|_| {});
        let library = h.rig.data.path().join("Library/wallpapers");
        crate::common::wallpaper(&library.join("first"), "Local");
        let cloud = library.join("second");
        crate::common::wallpaper(&cloud, "Subscription");
        std::fs::write(
            cloud.join("LivelyInfo.json"),
            r#"{"Title":"Subscription","Type":1,"FileName":"index.html","Id":"cloud-14"}"#,
        )
        .unwrap();
        h.app.send(Command::SettingsUi);
        h.until("tiles", || {
            h.window
                .get_tiles()
                .row_data(0)
                .is_some_and(|row| row.titles.row_count() == 2)
        });
        let row = h.window.get_tiles().row_data(0).unwrap();
        assert_eq!(row.titles.row_data(0).unwrap(), "Local");
        assert!(!row.subscribed.row_data(0).unwrap());
        assert_eq!(row.titles.row_data(1).unwrap(), "Subscription");
        assert!(row.subscribed.row_data(1).unwrap());
    }

    #[cfg(windows)]
    #[test]
    fn add_url_prefills_saved_address_on_each_open() {
        if !in_own_process("add_url_prefills_saved_address_on_each_open") {
            return;
        }
        let h = Harness::new(|settings| {
            settings.saved_url = Some("https://example.test/saved".into());
            settings.control_panel_opened = true;
        });
        h.window.set_page("Add wallpaper".into());
        h.window.invoke_navigate("Add wallpaper".into());
        h.app.send(Command::SettingsUi);
        h.until("settings", || h.app.state().ready);
        assert_eq!(h.window.get_url_text(), "https://example.test/saved");
        h.window.set_url_text("example.test/new".into());
        h.window
            .invoke_action("url".into(), h.window.get_url_text());
        h.until("saved address read back", || {
            h.app.state().settings.saved_url.as_deref() == Some("https://example.test/new")
        });
        h.window.set_url_text("unsaved draft".into());
        h.window.set_page("Add wallpaper".into());
        h.window.invoke_navigate("Add wallpaper".into());
        assert_eq!(h.window.get_url_text(), "https://example.test/new");
    }

    #[cfg(windows)]
    #[test]
    fn gallery_window_creates_cache_under_its_profile_identity() {
        if !in_own_process("gallery_window_creates_cache_under_its_profile_identity") {
            return;
        }
        let harness = Harness::new(|_| {});
        let profile = lively_common::Profile::resolve(Some(harness.rig.data.path())).unwrap();
        let cache = harness
            .rig
            .data
            .path()
            .join("temp")
            .join(profile.identity.application_name())
            .join("gallery");
        harness.app.state().gallery.config = Some(lively_gallery::GalleryConfig {
            base_url: "http://127.0.0.1:1/".into(),
            login_enabled: false,
            ..lively_gallery::GalleryConfig::upstream()
        });
        window_gallery::navigated(&harness.app, &harness.window, "Gallery");
        assert!(cache.is_dir());
        assert!(!profile.paths().temp_dir.join("gallery").exists());
    }

    // PROP-35: the delete callback of a folder control's file list removes the file it names. A
    // file that is not selected leaves the selection alone; the selected one is replaced by the
    // next file, then the previous one, then none.
    #[cfg(windows)]
    #[test]
    fn deleting_a_folder_file_from_the_panel_moves_the_selection() {
        if !in_own_process("deleting_a_folder_file_from_the_panel_moves_the_selection") {
            return;
        }
        let h = depth_harness();
        let folder = h.rig.data.path().join("Library/wallpapers/project");
        let images = folder.join("images");
        std::fs::create_dir_all(&images).unwrap();
        std::fs::write(
            folder.join("LivelyInfo.json"),
            json!({"Title": "Project", "Type": 1, "FileName": "index.html"}).to_string(),
        )
        .unwrap();
        std::fs::write(folder.join("index.html"), "<p>x</p>").unwrap();
        std::fs::write(
            folder.join("LivelyProperties.json"),
            json!({"image": {"type": "folderDropdown", "text": "Picture", "help": "",
                "folder": "images", "filter": "*.png", "value": "b.png"}})
            .to_string(),
        )
        .unwrap();
        for name in ["a", "b", "c", "d"] {
            image::RgbImage::from_pixel(48, 48, image::Rgb([20, 200, 20]))
                .save(images.join(format!("{name}.png")))
                .unwrap();
        }
        h.window
            .invoke_action("Customise".into(), folder.to_string_lossy().as_ref().into());
        h.until("panel", || {
            h.window.get_page() == "Customise" && h.window.get_controls().row_count() == 1
        });
        let row = || h.window.get_controls().row_data(0).unwrap();
        assert_eq!(row().value, "b.png");
        assert_eq!(row().index, 1);
        assert!(
            row().preview.size().width > 0,
            "the selected file has a preview"
        );
        // The last file is not selected: it goes, the selection and its picture stay.
        h.window
            .invoke_property_delete("image".into(), "d.png".into());
        h.until("unselected file deleted", || row().items.row_count() == 3);
        assert!(!images.join("d.png").exists());
        assert_eq!(row().value, "b.png");
        assert_eq!(row().index, 1);
        assert!(row().preview.size().width > 0);
        for (deleted, expected, remaining, index) in [
            ("b.png", "c.png", 2, 1),
            ("c.png", "a.png", 1, 0),
            ("a.png", "", 0, -1),
        ] {
            h.window
                .invoke_property_delete("image".into(), deleted.into());
            h.until("selection moved", || row().value == expected);
            assert_eq!(std::fs::read_dir(&images).unwrap().count(), remaining);
            assert_eq!(row().items.row_count(), remaining);
            assert_eq!(row().index, index);
        }
        // Nothing is left, so no preview of a deleted file stays.
        assert_eq!(row().preview.size().width, 0);
    }

    // SET-38, SET-71: a library click applies to the display chosen in the control panel when
    // "remember the selected screen" is on, in every arrangement; with it off, the primary display
    // gets it unless several displays can be chosen from, in which case the user is asked.
    #[cfg(windows)]
    #[test]
    fn a_library_click_applies_to_the_remembered_display_or_asks() {
        if !in_own_process("a_library_click_applies_to_the_remembered_display_or_asks") {
            return;
        }
        let h = Harness::new(|settings| {
            settings.remember_selected_screen = true;
            settings.control_panel_opened = true;
        });
        let wall = h.rig.data.path().join("Library/wallpapers/one");
        crate::common::wallpaper(&wall, "One");
        h.app.send(Command::SettingsUi);
        h.until("library and settings", || {
            h.app.state().ready && h.tile_titles() == ["One"]
        });
        let id = h
            .window
            .get_tiles()
            .row_data(0)
            .unwrap()
            .ids
            .row_data(0)
            .unwrap()
            .to_string();
        let sets = || {
            h.rig
                .core()
                .log
                .iter()
                .filter(|line| line.starts_with("set "))
                .cloned()
                .collect::<Vec<_>>()
        };
        let edit = |key: &str, input: &str| {
            h.window.invoke_edit(key.into(), input.into());
            h.until(key, || !h.window.get_settings_busy());
        };
        h.window.set_page("Library".into());

        // Remembered display 1: no question, the wallpaper goes there (SET-71).
        assert!(h.app.state().settings.remember_selected_screen);
        h.window.invoke_action("set".into(), id.clone().into());
        h.until("set on display 1", || sets().len() == 1);
        assert_eq!(sets(), [format!("set {id} on display-1")]);
        assert_eq!(h.window.get_page(), "Library");

        // Display 2 is selected and stored (SET-38); the next click goes there.
        h.window.invoke_select_display(1);
        h.until("selected display saved", || {
            h.rig
                .stored()
                .selected_display
                .is_some_and(|display| display.device_id.as_deref() == Some("display-2"))
        });
        h.until("saved", || !h.window.get_settings_busy());
        h.window.invoke_action("set".into(), id.clone().into());
        h.until("set on display 2", || sets().len() == 2);
        assert_eq!(sets()[1], format!("set {id} on display-2"));
        assert_eq!(h.window.get_page(), "Library");

        let active = || {
            h.window
                .get_tiles()
                .row_data(0)
                .unwrap()
                .active
                .row_data(0)
                .unwrap()
        };
        h.rig.core().running = vec![crate::common::running(&id, 0, "display-1")];
        h.app.send(Command::Running);
        h.until("first display running", || {
            !h.app.state().running.is_empty()
        });
        assert!(!active());
        h.rig.core().running = vec![crate::common::running(&id, 0, "display-2")];
        h.app.send(Command::Running);
        h.until("remembered display marked", active);
        h.rig.core().running.clear();
        h.app.send(Command::Running);
        h.until("running cleared", || h.app.state().running.is_empty());

        // Remembering off with two displays: the user is asked, nothing is set yet.
        edit("RememberSelectedScreen", "false");
        assert!(!h.rig.stored().remember_selected_screen);
        // UI-30: the control panel's "ask which screen" is the inverse of the setting.
        assert!(h.window.get_pick_screen());
        h.window.invoke_action("set".into(), id.clone().into());
        assert_eq!(h.window.get_page(), "Choose display");
        assert_eq!(sets().len(), 2);
        let map = h.window.get_chooser_tiles();
        assert_eq!(map.row_count(), 2);
        let first = map.row_data(0).unwrap();
        let second = map.row_data(1).unwrap();
        assert_eq!((first.label.as_str(), second.label.as_str()), ("1", "2"));
        assert_eq!((first.x, second.x, first.w, second.w), (0.0, 0.5, 0.5, 0.5));
        h.window.invoke_action("cancel-display".into(), "".into());
        assert!(h.app.state().pending.is_none());
        assert_eq!(h.window.get_page(), "Library");
        assert_eq!(sets().len(), 2);
        h.window.invoke_action("set".into(), id.clone().into());
        h.window.invoke_action("set-on-display".into(), "0".into());
        h.until("set on the chosen display", || sets().len() == 3);
        assert_eq!(sets()[2], format!("set {id} on display-1"));
        assert_eq!(h.window.get_page(), "Library");

        // Span: there is nothing to choose, and the primary display is used although display 2
        // is selected.
        edit("WallpaperArrangement", "1");
        h.window.invoke_action("set".into(), id.clone().into());
        h.until("set on the primary display", || sets().len() == 4);
        assert_eq!(sets()[3], format!("set {id} on display-1"));
        assert_eq!(h.window.get_page(), "Library");

        // Remembering on again: the selected display, also in span.
        edit("RememberSelectedScreen", "true");
        assert!(h.rig.stored().remember_selected_screen);
        assert!(!h.window.get_pick_screen());
        h.window.invoke_action("set".into(), id.clone().into());
        h.until("set on display 2 again", || sets().len() == 5);
        assert_eq!(sets()[4], format!("set {id} on display-2"));

        edit("WallpaperArrangement", "0");
        edit("RememberSelectedScreen", "false");
        h.rig.core().display_count = Some(1);
        h.app.send(Command::SettingsUi);
        h.until("single display", || {
            h.window.get_displays().row_count() == 1
        });
        h.window.invoke_action("set".into(), id.clone().into());
        h.until("single display applied", || sets().len() == 6);
        assert_eq!(sets()[5], format!("set {id} on display-1"));
        assert_eq!(h.window.get_page(), "Library");
    }

    // THEME-02, THEME-03, SET-75, SET-76: the window is drawn with the palette of
    // `ApplicationTheme` at once, and over the picture of the chosen background kind. The pixel is
    // the window's own corner, drawn by the software renderer.
    #[cfg(windows)]
    #[test]
    fn the_palette_and_the_background_follow_the_settings() {
        if !in_own_process("the_palette_and_the_background_follow_the_settings") {
            return;
        }
        let h = Harness::new(|settings| settings.control_panel_opened = true);
        h.app.send(Command::SettingsUi);
        h.until("settings", || h.app.state().ready);
        let brightness =
            |pixel: slint::Rgb8Pixel| u32::from(pixel.r) + u32::from(pixel.g) + u32::from(pixel.b);
        let edit = |key: &str, input: &str| {
            h.window.invoke_edit(key.into(), input.into());
            h.until(key, || !h.window.get_settings_busy());
        };

        // Dark and Light are applied without restarting (THEME-02, THEME-03).
        edit("ApplicationTheme", "2");
        assert_eq!(h.window.get_theme(), 2);
        let dark = h.corner();
        assert!(brightness(dark) < 200, "{dark:?}");
        edit("ApplicationTheme", "1");
        assert_eq!(h.window.get_theme(), 1);
        let light = h.corner();
        assert!(brightness(light) > 600, "{light:?}");

        // The default background draws no picture (SET-76).
        assert!(!h.window.get_has_background());

        // A picture theme is drawn behind the page, tinted by the picture, and stays chosen when
        // the settings are read again, as a restarted window does (SET-75).
        let source = h.rig.data.path().join("source/sky.png");
        crate::common::picture(&source);
        h.app.send(Command::AddTheme { picture: source });
        h.until("picture theme", || h.window.get_has_background());
        let tinted = h.corner();
        assert!(
            tinted.b > tinted.r + 10 && brightness(tinted) < brightness(light),
            "{tinted:?} over {light:?}"
        );
        let folder = h.rig.stored().application_theme_background_path.unwrap();
        h.app.send(Command::SettingsUi);
        h.until("read again", || h.window.get_has_background());
        assert_eq!(
            h.rig.stored().application_theme_background,
            lively_models::AppThemeBackground::custom
        );
        assert_eq!(
            h.rig.stored().application_theme_background_path.as_deref(),
            Some(folder.as_str())
        );

        // Dynamic follows the primary display's wallpaper: nothing running, nothing drawn; with a
        // wallpaper running, its screenshot is.
        edit("ApplicationThemeBackground", "1");
        h.until("dynamic without wallpaper", || {
            !h.window.get_has_background()
        });
        let wall = h.rig.data.path().join("Library/wallpapers/plain");
        crate::common::wallpaper(&wall, "Plain");
        h.rig.core().running = vec![crate::common::running(
            &wall.to_string_lossy(),
            1,
            "display-1",
        )];
        h.app.send(Command::SettingsUi);
        h.until("dynamic with wallpaper", || h.window.get_has_background());
        assert!(h.corner().b > h.corner().r + 10);

        // Back to the default: the picture goes.
        edit("ApplicationThemeBackground", "0");
        h.until("default", || !h.window.get_has_background());
        assert_eq!(h.corner(), light);
    }

    // DESK-09: the actual settings read carries the core's desktop-layer state to the banner.
    #[cfg(windows)]
    #[test]
    fn an_uninitialized_core_shows_the_workerw_error() {
        if !in_own_process("an_uninitialized_core_shows_the_workerw_error") {
            return;
        }
        let h = Harness::new(|_| {});
        h.rig.core().initialized = false;
        h.app.send(Command::SettingsUi);
        h.until("WorkerW error", || !h.window.get_error_message().is_empty());
        assert_eq!(h.app.state().context.core_initialized, Some(false));
        assert_eq!(
            h.window.get_error_message(),
            lively_ui::events::error_text(
                0,
                &h.app.state().text("LivelyExceptionWorkerWSetupFail")
            )
        );
        assert!(h.window.get_error_message().ends_with("WorkerWException"));
    }

    // UI-53: UI action -> real pipe RPC with a fake updater; cancellation releases
    // the worker queue and hides the modal, and Store mode refuses the action.
    #[cfg(windows)]
    #[test]
    fn release_switch_progress_can_complete_fail_or_be_cancelled() {
        if !in_own_process("release_switch_progress_can_complete_fail_or_be_cancelled") {
            return;
        }
        let h = Harness::new(|_| {});
        h.app.send(Command::SettingsUi);
        h.until("settings", || h.app.state().ready);
        h.window.set_page("Updates".into());
        h.window.invoke_navigate("Updates".into());
        let requests = || {
            h.rig
                .core()
                .log
                .iter()
                .filter(|line| line.starts_with("switch-channel"))
                .cloned()
                .collect::<Vec<_>>()
        };

        // Another choice asks first; Cancel puts the list back.
        let channel = || h.window.get_settings().row_data(0).unwrap();
        assert_eq!(
            (channel().key.as_str(), channel().index),
            ("ReleaseChannel", 0)
        );
        h.window.invoke_edit("ReleaseChannel".into(), "0".into());
        assert_eq!(h.window.get_release_question(), "", "nothing to switch");
        h.window.invoke_edit("ReleaseChannel".into(), "1".into());
        assert_eq!(h.window.get_release_question(), "Join the Beta release");
        assert!(!h.window.get_release_text().is_empty());
        assert!(h.window.invoke_dialog_open());
        h.window.invoke_activate("release:cancel".into());
        assert!(!h.window.invoke_dialog_open());
        assert_eq!(channel().index, 0);
        assert!(requests().is_empty());

        h.app.state().context.beta_build = false;
        h.window.invoke_edit("ReleaseChannel".into(), "1".into());
        h.window.invoke_activate("release:switch".into());
        assert!(h.window.get_release_switching());
        assert!(h.window.invoke_dialog_open());
        h.window.invoke_activate("release:switch".into());
        h.until("beta switch", || !h.window.get_release_switching());
        assert_eq!(requests(), ["switch-channel 1"]);

        h.app.state().context.beta_build = true;
        h.rig.core().switch_pending = true;
        h.window.invoke_activate("release:switch".into());
        h.until("pending stable switch", || requests().len() == 2);
        h.window.invoke_activate("release:cancel".into());
        h.until("switch cancelled", || !h.window.get_release_switching());
        assert_eq!(requests(), ["switch-channel 1", "switch-channel 0"]);
        h.app.send_then(Command::Displays, |_, ui, succeeded| {
            assert!(succeeded);
            ui.set_notification("queue released".into());
        });
        h.until("worker responsive", || {
            h.window.get_notification() == "queue released"
        });

        h.rig.core().switch_pending = false;
        h.rig.core().switch_fails = true;
        h.window.invoke_activate("release:switch".into());
        h.until("switch failure", || !h.window.get_release_switching());
        assert!(h.window.get_notification().contains("fake update failure"));
        assert!(!h.window.invoke_dialog_open());

        h.app.state().context.packaged = true;
        h.window.invoke_edit("ReleaseChannel".into(), "0".into());
        assert_eq!(h.window.get_release_question(), "");
        h.window.invoke_activate("release:switch".into());
        assert!(!h.window.get_release_switching());
        assert_eq!(requests().len(), 3);
        h.app.state().context.packaged = false;
        h.app.state().closing = true;
        h.window.invoke_activate("release:switch".into());
        assert!(!h.window.get_release_switching());
        assert_eq!(requests().len(), 3);
    }

    // LIB-40: production action -> edit RPC -> metadata read -> updated library tile.
    #[cfg(windows)]
    #[test]
    fn an_edit_reply_refreshes_the_library_title() {
        if !in_own_process("an_edit_reply_refreshes_the_library_title") {
            return;
        }
        let h = Harness::new(|settings| settings.control_panel_opened = true);
        let folder = h.rig.data.path().join("Library/wallpapers/editable");
        crate::common::wallpaper(&folder, "Before edit");
        h.app.send(Command::SettingsUi);
        h.until("original tile", || {
            h.window
                .get_tiles()
                .iter()
                .any(|row| row.titles.iter().any(|title| title == "Before edit"))
        });
        h.rig.core().edit_title = Some("After edit".into());
        // The id the tile carries is what the menu's Edit sends.
        let id = h.app.state().library.entries[0].id.clone();
        h.window.invoke_action("Edit".into(), id.clone().into());
        h.until("edited tile", || {
            h.window
                .get_tiles()
                .iter()
                .any(|row| row.titles.iter().any(|title| title == "After edit"))
        });
        assert_eq!(h.window.get_page(), "Library");
        assert!(h.window.get_notification().ends_with("After edit"));
        // The old tile is replaced, not kept beside the new one.
        assert_eq!(h.tile_titles(), ["After edit"]);
        assert_eq!(h.app.state().library.entries.len(), 1);
        assert_eq!(h.app.state().library.entries[0].id, id);
        assert!(h.rig.core().log.contains(&format!("edit {id}")));
        assert!(Path::new(&id).ends_with(Path::new("wallpapers/editable")));
    }

    // RPC-21: production stream listener -> event-loop dispatch -> real RPC refreshes.
    #[cfg(windows)]
    #[test]
    fn change_streams_refresh_wallpapers_displays_and_updates() {
        if !in_own_process("change_streams_refresh_wallpapers_displays_and_updates") {
            return;
        }
        let h = Harness::new(|settings| settings.control_panel_opened = true);
        h.app.send(Command::SettingsUi);
        h.until("initial state", || h.app.state().ready);
        let _events = window_events::listen(&h.app).unwrap();
        h.until("all subscriptions", || {
            !h.rig.core().update_events.is_empty()
        });
        assert_eq!(h.window.get_wallpaper_count(), 0);
        assert!(!h.window.get_update_available());
        {
            let mut core = h.rig.core();
            core.running = vec![crate::common::running("new-wallpaper", 0, "display-1")];
            core.display_suffix = " (changed)".into();
            core.update_status = Some(lively_ui::events::UPDATE_AVAILABLE);
            core.wallpapers_changed();
            core.displays_changed();
            core.update_checked();
        }
        h.until("all three changed states", || {
            h.window.get_wallpaper_count() == 1
                && h.window.get_displays().row_data(0).as_deref()
                    == Some("Test display 1 (changed)")
                && h.window.get_update_available()
        });
        {
            let mut core = h.rig.core();
            core.running.clear();
            core.display_suffix = " (again)".into();
            core.update_status = Some(0);
            core.wallpapers_changed();
            core.displays_changed();
            core.update_checked();
        }
        h.until("later stream records", || {
            h.window.get_wallpaper_count() == 0
                && h.window.get_displays().row_data(0).as_deref() == Some("Test display 1 (again)")
                && !h.window.get_update_available()
        });
    }

    // PROP-02, 06, 08, 09, 10, 12, 13: what the customise panel shows for each kind of control, for
    // an unsupported control type, and for a file without controls.
    #[cfg(windows)]
    #[test]
    fn the_customise_panel_shows_each_control_error_and_empty_state() {
        if !in_own_process("the_customise_panel_shows_each_control_error_and_empty_state") {
            return;
        }
        let h = depth_harness();
        let make = |name: &str, controls: Value| {
            let folder = h.rig.data.path().join("Library/wallpapers").join(name);
            crate::common::wallpaper(&folder, name);
            std::fs::write(folder.join("LivelyProperties.json"), controls.to_string()).unwrap();
            folder.to_string_lossy().into_owned()
        };
        let open = |folder: &str| {
            h.window.set_page("Library".into());
            h.window.invoke_action("Customise".into(), folder.into());
            h.until("panel", || {
                h.window.get_page() == "Customise" && !h.app.state().opening_customise
            });
        };

        let opened_urls: Arc<Mutex<Vec<String>>> = Arc::new(Mutex::new(Vec::new()));
        {
            let opened = opened_urls.clone();
            h.app.state().url_opener_fake = Some(Arc::new(move |url| {
                opened.lock().unwrap().push(url.to_owned());
                Ok(())
            }));
        }

        // PROP-12: the type is unknown, so no control is shown; the upstream text and wiki link are.
        open(&make(
            "bad",
            json!({"a": {"type": "foo", "text": "A"}, "b": {"type": "checkbox", "value": true}}),
        ));
        assert_eq!(
            h.window.get_property_error(),
            "Control type 'foo' is not supported."
        );
        assert_eq!(h.window.get_controls().row_count(), 0);
        assert!(!h.window.get_property_empty());
        h.window.invoke_activate(
            "link:https://github.com/rocksdanister/lively/wiki/Common-Problems".into(),
        );
        assert_eq!(
            opened_urls.lock().unwrap().last().map(String::as_str),
            Some("https://github.com/rocksdanister/lively/wiki/Common-Problems")
        );

        // PROP-13: a file without controls says so and links to the interaction guide.
        open(&make("none", json!({})));
        assert_eq!(h.window.get_property_error(), "");
        assert!(h.window.get_property_empty());
        assert_eq!(h.window.get_controls().row_count(), 0);
        h.window.invoke_activate(
            "link:https://github.com/rocksdanister/lively/wiki/Web-Guide-IV-:-Interaction".into(),
        );
        assert_eq!(
            opened_urls.lock().unwrap().last().map(String::as_str),
            Some("https://github.com/rocksdanister/lively/wiki/Web-Guide-IV-:-Interaction")
        );

        // PROP-02, PROP-08: every control kind exposes its help tooltip, and textbox saves long
        // wrapping text.
        let kinds_folder = make(
            "kinds",
            json!({
                "a_label": {"type": "label", "text": "Section", "help": "About the section", "value": "Look and feel"},
                "b_check": {"type": "checkbox", "text": "Enabled", "help": "Turns it on", "value": true},
                "c_text": {"type": "textbox", "text": "Message", "help": "Shown on top", "value": "long text that wraps"},
                "d_button": {"type": "button", "text": "Reset heading", "help": "Runs reset", "value": "Do it"},
                "e_slider": {"type": "slider", "text": "Speed", "help": "Adjusts speed", "min": 0, "max": 10, "step": 1, "value": 4},
                "f_drop": {"type": "dropdown", "text": "Mode", "help": "Pick mode", "items": ["a", "b"], "value": 0},
                "g_scaler": {"type": "scalerDropdown", "text": "Fit", "help": "Pick scaling", "items": ["x", "y"], "value": 1},
                "h_color": {"type": "color", "text": "Tint", "help": "Pick colour", "value": "#112233"},
                "i_folder": {"type": "folderDropdown", "text": "Media", "help": "Pick asset", "folder": "assets", "filter": "*.*", "value": ""}
            }),
        );
        open(&kinds_folder);
        assert!(!h.window.get_property_empty());
        assert_eq!(h.window.get_property_error(), "");
        let rows = h.window.get_controls().iter().collect::<Vec<_>>();
        let shown = rows
            .iter()
            .map(|row| {
                (
                    row.kind.to_string(),
                    row.label.to_string(),
                    row.value.to_string(),
                    row.help.to_string(),
                )
            })
            .collect::<Vec<_>>();
        assert_eq!(
            shown,
            [
                // A label shows its value as the heading, and sends nothing.
                ("label", "Section", "Look and feel", "About the section"),
                // A checkbox shows its text beside the box.
                ("checkbox", "Enabled", "", "Turns it on"),
                // A text box holds the stored string; the window wraps it.
                ("textbox", "Message", "long text that wraps", "Shown on top"),
                // A button shows its text as the heading and its value as the caption.
                ("button", "Reset heading", "Do it", "Runs reset"),
                ("slider", "Speed", "", "Adjusts speed"),
                ("dropdown", "Mode", "", "Pick mode"),
                ("scalerDropdown", "Fit", "", "Pick scaling"),
                ("color", "Tint", "#112233", "Pick colour"),
                ("folderDropdown", "Media", "", "Pick asset"),
            ]
            .map(|(a, b, c, d)| (
                a.to_string(),
                b.to_string(),
                c.to_string(),
                d.to_string()
            ))
        );
        assert!(rows[1].checked);
        assert_eq!(rows[4].number, 4.0);

        // PROP-08: enter long multi-line text into the wrapping textbox and verify it persists.
        let long_text = "First line of a long wrapping wallpaper message that spans well beyond a single narrow field.\nSecond line preserved verbatim.";
        h.window
            .invoke_property_change("c_text".into(), long_text.into());
        let saved_props = h
            .rig
            .data
            .path()
            .join("Library/SaveData/wpdata/kinds/1/LivelyProperties.json");
        h.until("textbox saved", || {
            std::fs::read_to_string(&saved_props)
                .ok()
                .and_then(|s| serde_json::from_str::<Value>(&s).ok())
                .is_some_and(|v| v["c_text"]["value"].as_str() == Some(long_text))
        });
        open(&kinds_folder);
        assert_eq!(
            h.window.get_controls().row_data(2).unwrap().value,
            long_text
        );
    }

    /// `false` until `wait` has passed since the first call, then `true`.
    fn false_after(wait: std::time::Duration) -> bool {
        thread_local! {
            static FIRST: std::cell::Cell<Option<std::time::Instant>> = const { std::cell::Cell::new(None) };
        }
        FIRST.with(|first| {
            let start = first.get().unwrap_or_else(std::time::Instant::now);
            first.set(Some(start));
            start.elapsed() >= wait
        })
    }

    // UI-13, LIB-33: several files import with a progress bar named after the file and its place
    // in the list, and its Cancel button stops the import after the current file, leaving no
    // half-finished item.
    #[cfg(windows)]
    #[test]
    fn importing_many_files_shows_progress_and_can_be_cancelled() {
        if !in_own_process("importing_many_files_shows_progress_and_can_be_cancelled") {
            return;
        }
        let h = depth_harness();
        let packages = |count: usize, prefix: &str| {
            (0..count)
                .map(|index| {
                    let project = h.rig.data.path().join(format!("{prefix}-src-{index}"));
                    std::fs::create_dir_all(&project).unwrap();
                    std::fs::write(project.join("index.html"), "<p>x</p>").unwrap();
                    std::fs::write(
                        project.join("LivelyInfo.json"),
                        json!({"Title": format!("{prefix} {index}"), "FileName": "index.html", "Type": 1})
                            .to_string(),
                    )
                    .unwrap();
                    let package = h.rig.data.path().join(format!("{prefix}-{index:02}.zip"));
                    lively_common::archive::create_from_folders(&package, &[project]).unwrap();
                    package
                })
                .collect::<Vec<_>>()
        };
        let wallpapers = h.rig.data.path().join("Library/wallpapers");
        let folders = || {
            std::fs::read_dir(&wallpapers)
                .map(|entries| entries.filter_map(Result::ok).collect::<Vec<_>>())
                .unwrap_or_default()
        };

        // Three files: the bar is shown with a Cancel button, names the file and its number.
        window_library::start_import(&h.app, &h.window, packages(3, "full"));
        assert!(h.window.get_import_active() && h.window.get_import_cancellable());
        let labels = std::cell::RefCell::new(std::collections::BTreeSet::new());
        h.until("first import", || {
            let label = h.window.get_import_label().to_string();
            if !label.is_empty() {
                labels.borrow_mut().insert(label);
            }
            !h.window.get_import_active()
        });
        assert_eq!(
            labels
                .borrow()
                .iter()
                .map(String::as_str)
                .collect::<Vec<_>>(),
            ["0%", "100%", "33%", "66%"]
        );
        assert_eq!(folders().len(), 3);

        // Cancelled at once: fewer items arrive, and every folder is a whole item.
        window_library::start_import(&h.app, &h.window, packages(40, "many"));
        assert!(h.window.get_import_active());
        h.window.invoke_import_cancel();
        h.until("cancelled import", || !h.window.get_import_active());
        let imported = folders().len() - 3;
        assert!(imported < 40, "cancel stopped the import after {imported}");
        for folder in folders() {
            assert!(
                folder.path().join("LivelyInfo.json").is_file(),
                "{:?} is a half item",
                folder.path()
            );
        }
        // The next import is accepted again.
        window_library::start_import(&h.app, &h.window, packages(2, "again"));
        h.until("import after cancel", || !h.window.get_import_active());
        assert_eq!(folders().len(), 3 + imported + 2);
    }

    // LIB-54, SET-41: after the library folder is changed the open window rescans: the library
    // shows the items of the new folder (the moved copies, or none when they were not moved).
    #[cfg(windows)]
    #[test]
    fn changing_the_library_folder_rescans_the_open_window() {
        if !in_own_process("changing_the_library_folder_rescans_the_open_window") {
            return;
        }
        let h = Harness::new(|_| {});
        let old = h.rig.data.path().join("Library");
        crate::common::wallpaper(&old.join("wallpapers").join("one"), "One");
        h.app.send(Command::SettingsUi);
        let ids = || -> Vec<String> {
            h.window
                .get_tiles()
                .iter()
                .flat_map(|row| row.ids.iter().collect::<Vec<_>>())
                .map(|id| id.to_string())
                .collect()
        };
        h.until("library", || ids().len() == 1);
        assert!(Path::new(&ids()[0]).starts_with(&old));

        // With the move: the copy of the item is what the window lists.
        let moved = h.rig.data.path().join("Moved");
        h.app.save(Command::MoveWallpaperDir {
            chosen: moved.clone(),
        });
        h.until("moved library", || {
            ids()
                .first()
                .is_some_and(|id| Path::new(id).starts_with(&moved))
        });
        assert_eq!(ids().len(), 1);
        assert!(!old.join("wallpapers").exists());

        // Without it: the new folder holds nothing, and the window shows nothing.
        let mut settings = h.rig.stored();
        settings.wallpaper_dir_move_existing_wallpaper_new_dir = false;
        h.app.send(Command::SaveSettings(Box::new(settings)));
        h.until("setting stored", || {
            !h.rig.stored().wallpaper_dir_move_existing_wallpaper_new_dir
        });
        let fresh = h.rig.data.path().join("Fresh");
        h.app.save(Command::MoveWallpaperDir {
            chosen: fresh.clone(),
        });
        h.until("empty library", || ids().is_empty());
        assert!(fresh.join("wallpapers").is_dir());
        assert!(moved.join("wallpapers/one/LivelyInfo.json").is_file());
    }

    // UI-10: the first wallpaper, set by the core's own hand (tray, command line), points at the
    // control panel; the flag is stored, and the next one stays quiet.
    #[cfg(windows)]
    #[test]
    fn the_first_wallpaper_points_at_the_control_panel_once() {
        if !in_own_process("the_first_wallpaper_points_at_the_control_panel_once") {
            return;
        }
        let h = Harness::new(|_| {});
        assert!(!h.rig.stored().control_panel_opened);
        h.app.send(Command::SettingsUi);
        h.until("settings", || h.app.state().ready);
        let _events = window_events::listen(&h.app).unwrap();
        h.until("subscriptions", || !h.rig.core().update_events.is_empty());
        // A change that leaves nothing running (a wallpaper closed) is no first wallpaper.
        h.rig.core().wallpapers_changed();
        h.until("empty change read", || {
            false_after(std::time::Duration::from_millis(300))
        });
        assert!(!h.rig.stored().control_panel_opened);
        assert!(!h.window.get_control_panel_tip());

        h.rig.core().running = vec![crate::common::running("wall", 0, "display-1")];
        h.rig.core().wallpapers_changed();
        h.until("flag stored", || h.rig.stored().control_panel_opened);
        assert!(h.window.get_control_panel_tip());

        h.window.set_control_panel_tip(false);
        h.rig.core().running = vec![
            crate::common::running("wall", 0, "display-1"),
            crate::common::running("wall", 0, "display-2"),
        ];
        h.rig.core().wallpapers_changed();
        h.until("second change read", || h.window.get_wallpaper_count() == 2);
        h.pump(std::time::Duration::from_millis(200));
        assert!(!h.window.get_control_panel_tip());
    }

    // UI-15: after an update the tip stays until the window is closed; its button opens the
    // update page; closing clears the flag in the core, so the tip does not return.
    #[cfg(windows)]
    #[test]
    fn the_update_tip_stays_until_the_window_closes() {
        if !in_own_process("the_update_tip_stays_until_the_window_closes") {
            return;
        }
        let h = Harness::new(|settings| {
            settings.is_updated_notify = true;
            settings.is_first_run = false;
        });
        h.app.send(Command::SettingsUi);
        h.until("tip", || h.window.get_update_banner());
        h.window.set_page("Library".into());
        h.window.invoke_action("whats-new".into(), "".into());
        assert_eq!(h.window.get_page(), "Updates");
        assert!(h.window.get_update_banner(), "the tip stays while open");
        assert!(h.rig.stored().is_updated_notify);
        h.window.show().unwrap();
        h.window
            .window()
            .dispatch_event(slint::platform::WindowEvent::CloseRequested);
        h.until("flag cleared", || !h.rig.stored().is_updated_notify);
        h.until("window hidden", || !h.window.window().is_visible());
        // Opened again, the same window shows no tip.
        h.app.send(Command::SettingsUi);
        h.until("settings read again", || !h.window.get_settings_busy());
        assert!(!h.window.get_update_banner());
    }

    // UI-31: the display picked in the control panel is stored, and a reload shows it again.
    #[cfg(windows)]
    #[test]
    fn the_selected_display_survives_a_reload() {
        if !in_own_process("the_selected_display_survives_a_reload") {
            return;
        }
        let h = Harness::new(|_| {});
        h.app.send(Command::SettingsUi);
        h.until("settings", || h.app.state().ready);
        assert_eq!(h.window.get_display_index(), 0);
        h.window.invoke_select_display(1);
        h.until("stored", || {
            h.rig
                .stored()
                .selected_display
                .is_some_and(|display| display.device_id.as_deref() == Some("display-2"))
        });
        h.until("saved", || !h.window.get_settings_busy());
        // Start over: nothing but the stored setting says which display was picked.
        h.window.set_display_index(0);
        h.app.state().selected_display = 0;
        h.app.send(Command::SettingsUi);
        h.until("reloaded", || h.window.get_display_index() == 1);
        assert_eq!(
            h.app.state().selected_screen().unwrap().device_id,
            "display-2"
        );
    }

    // UI-21: without a running core the UI is refused with upstream's text and does not start.
    #[cfg(windows)]
    #[test]
    fn starting_without_a_core_is_refused_with_the_upstream_text() {
        let rig = crate::common::Rig::new(|_| {});
        assert!(require_core(&rig.pipe).is_ok());
        let missing = format!(
            r"\\.\pipe\Grpc_LIVELY-RS:test:no-core-{}",
            std::process::id()
        );
        let started = std::time::Instant::now();
        assert!(require_core(&missing).is_err());
        assert!(started.elapsed() < std::time::Duration::from_secs(10));
        assert_eq!(
            window_events::NO_CORE,
            "Wallpaper core is not running, run Lively.exe first before opening UI."
        );
    }

    // PROP-05, 21, 22, 24, 25: the panel's callbacks turn what the controls report into the
    // messages the wallpaper receives, as they are made: a drag is sent live (at most every 50 ms,
    // the latest position), a text box on every edit, the others when changed, a button every press.
    #[cfg(windows)]
    #[test]
    fn the_panel_sends_each_change_as_it_is_made() {
        if !in_own_process("the_panel_sends_each_change_as_it_is_made") {
            return;
        }
        let h = depth_harness();
        let folder = h.rig.data.path().join("Library/wallpapers/kinds");
        crate::common::wallpaper(&folder, "Kinds");
        std::fs::write(
            folder.join("LivelyProperties.json"),
            json!({
                "on": {"type": "checkbox", "text": "On", "value": false},
                "speed": {"type": "slider", "text": "Speed", "min": 0, "max": 10, "step": 1, "value": 3},
                "title": {"type": "textbox", "text": "Title", "value": "ab"},
                "mode": {"type": "dropdown", "text": "Mode", "items": ["a", "b", "c"], "value": 0},
                "fit": {"type": "scalerDropdown", "text": "Fit", "items": ["x", "y", "z"], "value": 0},
                "tint": {"type": "color", "text": "Tint", "value": "#ff0000"},
                "go": {"type": "button", "text": "Run", "value": "Start"}
            })
            .to_string(),
        )
        .unwrap();
        h.window
            .invoke_action("Customise".into(), folder.to_string_lossy().as_ref().into());
        h.until("panel", || {
            h.window.get_page() == "Customise" && h.window.get_controls().row_count() == 7
        });
        let messages = || {
            h.rig
                .core()
                .messages
                .iter()
                .map(|(_, text)| serde_json::from_str::<Value>(text).unwrap())
                .collect::<Vec<_>>()
        };
        assert!(messages().is_empty());
        let change = |name: &str, text: &str, expected: usize| {
            h.window.invoke_property_change(name.into(), text.into());
            h.until(name, || messages().len() == expected);
            messages().pop().unwrap()
        };
        assert_eq!(
            change("on", "true", 1),
            json!({"Type": 18, "Name": "on", "Value": true})
        );
        assert_eq!(
            change("mode", "2", 2),
            json!({"Type": 14, "Name": "mode", "Value": 2})
        );
        assert_eq!(
            change("fit", "1", 3),
            json!({"Type": 19, "Name": "fit", "Value": 1})
        );
        assert_eq!(
            change("tint", "#00ff00", 4),
            json!({"Type": 17, "Name": "tint", "Value": "#00ff00"})
        );
        // Every edit of a text box goes out, not the last one only.
        assert_eq!(
            change("title", "abc", 5),
            json!({"Type": 13, "Name": "title", "Value": "abc"})
        );
        assert_eq!(
            change("title", "abcd", 6),
            json!({"Type": 13, "Name": "title", "Value": "abcd"})
        );
        // A button every time it is pressed, with no value.
        for sent in [7, 8] {
            assert_eq!(
                change("go", "null", sent),
                json!({"Type": 16, "Name": "go", "IsDefault": false})
            );
        }

        // Dragging a slider: three positions in a row become one message with the latest, sent
        // while the drag goes on; the final position follows when it is released.
        for position in ["4", "5", "6"] {
            h.window
                .invoke_property_live("speed".into(), position.into());
        }
        assert_eq!(
            messages().len(),
            8,
            "nothing is sent before the interval ends"
        );
        h.until("live position", || messages().len() == 9);
        assert_eq!(
            messages()[8],
            json!({"Type": 12, "Name": "speed", "Value": 6, "Step": 1.0})
        );
        assert_eq!(
            change("speed", "7", 10),
            json!({"Type": 12, "Name": "speed", "Value": 7, "Step": 1.0})
        );
        // Nothing is left pending after the release.
        h.until("quiet", || {
            false_after(std::time::Duration::from_millis(150))
        });
        assert_eq!(messages().len(), 10);
    }

    // UI-05, UI-09, UI-11, UI-12, UI-13, UI-18, THEME-19, LIB-15, LIB-16,
    // LIB-18, LIB-19, LIB-23, LIB-30, LIB-32, LIB-43, LIB-47, LIB-48
    #[test]
    fn library_menu_events_and_drops() {
        if !in_own_process("library_menu_events_and_drops") {
            return;
        }
        let harness = Harness::new(|_| {});
        let Harness {
            rig, window, app, ..
        } = &harness;
        let library = rig.data.path().join("Library");
        let wall = library.join("wallpapers").join("one");
        crate::common::wallpaper(&wall, "One");
        let id = wall.to_string_lossy().into_owned();
        rig.core().update_status = Some(lively_ui::events::UPDATE_AVAILABLE);
        app.send(Command::SettingsUi);
        let tiles = || window.get_tiles().iter().collect::<Vec<_>>();
        harness.until("library", || tiles().len() == 1);
        let _events = window_events::listen(app).unwrap();
        harness.until("subscriptions", || !rig.core().update_events.is_empty());
        let active = || tiles()[0].active.row_data(0).unwrap();
        assert!(!active());

        // What runs is marked and counted when the core says it changed.
        rig.core().running = vec![crate::common::running(&id, 0, "display-1")];
        rig.core().wallpapers_changed();
        harness.until("running", || window.get_wallpaper_count() == 1);
        assert!(active());
        rig.core().update_checked();
        harness.until("update badge", || window.get_update_available());
        rig.core().wallpaper_failed(2, "player exited");
        harness.until("error bar", || !window.get_error_message().is_empty());
        assert_eq!(
            window.get_error_message(),
            "player exited\n\nException:\nWallpaperPluginException"
        );
        rig.core().wallpaper_failed(8, "no runtime");
        harness.until("runtime bar", || window.get_webview_missing());

        // About, with the size of the installed folder.
        window.invoke_action("Details".into(), id.clone().into());
        assert_eq!(window.get_page(), "Details");
        assert_eq!(window.get_details_kind(), "Website");
        harness.until("size", || !window.get_details_size().is_empty());
        assert!(window.get_details_size().ends_with(" bytes"));
        // An open dialog keeps the window open.
        window.show().unwrap();
        window
            .window()
            .dispatch_event(slint::platform::WindowEvent::CloseRequested);
        assert!(window.window().is_visible());

        // A program asks for its command line first.
        let program = rig.data.path().join("tool.exe");
        std::fs::write(&program, "x").unwrap();
        window.set_page("Library".into());
        window.invoke_action(
            "import".into(),
            program.to_string_lossy().into_owned().into(),
        );
        assert_eq!(window.get_page(), "Launch options");
        rig.take_log();
        window.invoke_action("add-program".into(), "--fast".into());
        harness.until("created and applied", || {
            rig.core().log.iter().any(|line| line.starts_with("set "))
        });
        harness.until("first hint", || {
            rig.stored().control_panel_opened && !window.get_settings_busy()
        });
        // The tip was shown when the earlier change of running wallpapers arrived; the reply of
        // the set is what is left to wait for, and it ends in its own "Completed".
        let completed = app.state().text("TextCompleted");
        harness.until("the set reply", || window.get_notification() == completed);
        let log = rig.take_log();
        assert_eq!(
            log[0],
            format!("create 0 {}", program.to_string_lossy()),
            "{log:?}"
        );
        assert!(
            log.iter()
                .any(|line| line.ends_with("created on display-1"))
        );

        // Unsupported files are named.
        window.invoke_action("import".into(), r"C:\nowhere\notes.txt".into());
        assert_eq!(
            window.get_notification(),
            "File format not supported (.txt)"
        );

        // Several dropped files are added as they are; one without an
        // extension is ignored, and a plain zip is refused.
        let picture = rig.data.path().join("photo.png");
        crate::common::picture(&picture);
        let plain = rig.data.path().join("plain.zip");
        let text = rig.data.path().join("loose");
        std::fs::write(&text, "x").unwrap();
        let other = rig.data.path().join("other");
        std::fs::create_dir_all(&other).unwrap();
        std::fs::write(other.join("a.txt"), "a").unwrap();
        lively_common::archive::create_from_folders(&plain, &[other]).unwrap();
        let project = rig.data.path().join("project");
        crate::common::wallpaper(&project, "Packaged");
        let package = rig.data.path().join("packaged.zip");
        lively_common::archive::create_from_folders(&package, std::slice::from_ref(&project))
            .unwrap();
        let page = project.join("index.html");
        window.set_page("Library".into());
        window.set_notification("".into());
        for file in [&picture, &plain, &text, &package, &page] {
            window_library::dropped(app, file.clone());
        }
        harness.until("bulk import", || {
            !window.get_import_active() && !window.get_notification().is_empty()
        });
        assert_eq!(
            window.get_notification(),
            "plain.zip: Not Lively wallpaper file"
        );
        {
            let state = app.state();
            let entries = &state.library.entries;
            let mut titles: Vec<_> = entries.iter().map(|entry| entry.title.as_str()).collect();
            titles.sort_unstable();
            assert_eq!(titles, ["Created", "One", "Packaged", "photo"]);
            let packaged = entries
                .iter()
                .find(|entry| entry.title == "Packaged")
                .unwrap();
            assert!(Path::new(&packaged.id).starts_with(library.join("wallpapers")));
            let media = entries.iter().find(|entry| entry.title == "photo").unwrap();
            assert!(Path::new(&media.id).starts_with(library.join("SaveData/wptmp")));
            assert!(!media.external);
            assert_eq!(
                std::fs::read(&media.file).unwrap(),
                std::fs::read(&picture).unwrap()
            );
            assert!(image::open(media.thumbnail.as_deref().unwrap()).is_ok());
        }
        assert!(
            rig.take_log()
                .iter()
                .all(|line| !line.starts_with("set ") && !line.starts_with("create "))
        );

        // Delete asks first, then closes the wallpaper and removes the folder.
        let saved_properties = library.join("SaveData/wpdata/one/1/LivelyProperties.json");
        std::fs::create_dir_all(saved_properties.parent().unwrap()).unwrap();
        std::fs::write(&saved_properties, "{}").unwrap();
        window.invoke_action("Delete".into(), id.clone().into());
        assert_eq!(window.get_page(), "Confirm delete");
        assert!(!window.get_delete_external());
        window
            .window()
            .dispatch_event(slint::platform::WindowEvent::CloseRequested);
        assert!(window.window().is_visible());
        assert_eq!(window.get_page(), "Confirm delete");
        assert!(wall.is_dir());
        assert!(saved_properties.is_file());
        assert!(!rig.core().log.iter().any(|line| line.starts_with("close ")));
        window.invoke_action("confirm-delete".into(), id.clone().into());
        harness.until("deleted", || {
            !wall.exists() && window.get_page() == "Library"
        });
        assert!(rig.take_log().contains(&format!("close {id}")));
        assert!(!library.join("SaveData/wpdata/one").exists());

        rig.core().disconnect();
        harness.until("core gone", || {
            window.get_notification() == window_events::NO_CORE
        });
    }

    #[cfg(windows)]
    #[test]
    fn deleting_an_external_item_preserves_the_original_project() {
        if !in_own_process("deleting_an_external_item_preserves_the_original_project") {
            return;
        }
        let h = Harness::new(|_| {});
        let original = h.rig.data.path().join("project");
        let file = original.join("index.html");
        std::fs::create_dir(&original).unwrap();
        std::fs::write(&file, "original project").unwrap();
        let item = h
            .rig
            .data
            .path()
            .join("Library")
            .join("wallpapers")
            .join("link");
        std::fs::create_dir_all(&item).unwrap();
        std::fs::write(
            item.join("LivelyInfo.json"),
            serde_json::json!({"Title":"External", "Type":1, "FileName": file,
                "IsAbsolutePath": true})
            .to_string(),
        )
        .unwrap();
        h.app.send(Command::SettingsUi);
        h.until("external item", || h.app.state().library.entries.len() == 1);
        let id = item.to_str().unwrap();
        h.window.invoke_action("Delete".into(), id.into());
        assert!(h.window.get_delete_external());
        assert_eq!(h.window.get_page(), "Confirm delete");
        h.window.invoke_action("confirm-delete".into(), id.into());
        h.until("delete replied", || h.window.get_page() == "Library");
        assert!(!item.exists());
        assert_eq!(std::fs::read_to_string(file).unwrap(), "original project");
    }

    /// The screensaver tab on the real event loop: choosing a library item for
    /// a display, replacing, removing, cancelling and following the core.
    // SCR-26, SCR-27, SCR-28, SCR-29, SCR-31, SCR-32
    #[cfg(windows)]
    #[test]
    fn screensaver_tab_follows_the_core() {
        if !in_own_process("screensaver_tab_follows_the_core") {
            return;
        }
        let harness = Harness::new(|settings| {
            settings.screensaver_type = lively_models::ScreensaverType::different;
        });
        let Harness {
            rig, window, app, ..
        } = &harness;
        let library = rig.data.path().join("Library").join("wallpapers");
        let item = |name: &str| {
            let folder = library.join(name);
            crate::common::wallpaper(&folder, name);
            crate::common::picture(&folder.join("t.png"));
            std::fs::write(
                folder.join("LivelyInfo.json"),
                serde_json::json!({"Title": name, "Type": 1, "FileName": "index.html", "Thumbnail": "t.png"}).to_string(),
            )
            .unwrap();
            folder.to_string_lossy().into_owned()
        };
        let (one, two) = (item("one"), item("two"));
        app.send(Command::SettingsUi);
        harness.until("library", || window.get_tiles().iter().count() > 0);
        let layout_file = rig.data.path().join("ScreenSaverLayout.json");
        let tile = |index: usize| window.get_screensaver_tiles().row_data(index).unwrap();
        let shown = || window.get_screensaver_tiles().row_count();

        // SCR-33: the tab's settings button opens the Screensaver settings page.
        window.set_page("Control panel".into());
        window.invoke_activate("screensaver:settings".into());
        assert_eq!(window.get_page(), "Screensaver");
        window.set_page("Control panel".into());
        window.invoke_navigate("Control panel".into());
        harness.until("two displays", || shown() == 2);
        assert!(
            window.get_screensaver_selectable(),
            "per screen picks a display"
        );
        assert!(!window.get_screensaver_can_remove());
        assert!(tile(0).selected && !tile(1).selected);
        assert!(!layout_file.exists(), "showing the tab writes nothing");

        // The second display is the target.
        window.invoke_action("screensaver-select".into(), "1".into());
        harness.until("second display selected", || tile(1).selected);
        assert!(!tile(0).selected);

        // Add opens the library in choosing mode; a click chooses (SCR-28, UI-14, UI-28).
        window.invoke_action("screensaver-add".into(), "".into());
        assert_eq!(window.get_page(), "Library");
        assert!(window.get_screensaver_picking());
        // UI-14: normal library actions are suppressed while picking a screensaver.
        for suppressed in [
            "Details",
            "Preview",
            "Customise",
            "Show",
            "Share",
            "Delete",
            "Edit",
        ] {
            window.invoke_action(suppressed.into(), one.clone().into());
            assert_eq!(
                window.get_page(),
                "Library",
                "{suppressed} must stay suppressed during screensaver picking"
            );
            assert!(window.get_screensaver_picking());
        }
        window.invoke_action("set".into(), one.clone().into());
        assert_eq!(window.get_page(), "Control panel");
        assert!(!window.get_screensaver_picking());
        harness.until("picture of display 2", || tile(1).has_picture);
        assert!(!tile(0).has_picture);
        assert!(window.get_screensaver_can_remove());
        assert!(
            rig.core().log.iter().all(|line| !line.starts_with("set ")),
            "choosing does not set a wallpaper: {:?}",
            rig.core().log
        );
        let stored = lively_ui::screensaver::load(&layout_file).unwrap();
        assert_eq!(stored.len(), 1);
        assert_eq!(
            stored[0].wallpapers.as_ref().unwrap()[0]
                .lively_info_path
                .as_deref(),
            Some(one.as_str())
        );

        // Replace, not append.
        window.invoke_action("screensaver-add".into(), "".into());
        window.invoke_action("set".into(), two.clone().into());
        harness.until("replaced", || {
            lively_ui::screensaver::load(&layout_file).is_ok_and(|layouts| {
                layouts[0].wallpapers.as_ref().is_some_and(|saved| {
                    saved.len() == 1 && saved[0].lively_info_path.as_deref() == Some(two.as_str())
                })
            })
        });

        // Cancelling leaves the layout alone.
        window.invoke_action("screensaver-add".into(), "".into());
        assert!(window.get_screensaver_picking());
        window.invoke_action("screensaver-cancel".into(), "".into());
        assert!(!window.get_screensaver_picking());
        assert_eq!(window.get_page(), "Control panel");
        // Leaving the library by another page also ends the mode.
        window.invoke_action("screensaver-add".into(), "".into());
        window.set_page("General".into());
        window.invoke_navigate("General".into());
        assert!(!window.get_screensaver_picking());
        window.set_page("Control panel".into());
        window.invoke_navigate("Control panel".into());

        // The first display has no choice, so there is nothing to remove there.
        window.invoke_action("screensaver-select".into(), "0".into());
        harness.until("first display selected", || tile(0).selected);
        harness.until("remove disabled", || !window.get_screensaver_can_remove());

        // Remove (SCR-29).
        window.invoke_action("screensaver-select".into(), "1".into());
        harness.until("remove enabled", || window.get_screensaver_can_remove());
        window.invoke_action("screensaver-remove".into(), "".into());
        harness.until("removed", || {
            !tile(1).has_picture && !window.get_screensaver_can_remove()
        });
        assert!(
            lively_ui::screensaver::load(&layout_file).unwrap()[0]
                .wallpapers
                .as_ref()
                .unwrap()
                .is_empty()
        );

        // A saved folder that is gone is left out without an error (SCR-31).
        window.invoke_action("screensaver-add".into(), "".into());
        window.invoke_action("set".into(), one.clone().into());
        harness.until("chosen again", || tile(1).has_picture);
        std::fs::remove_dir_all(&one).unwrap();
        app.send(Command::SettingsUi);
        harness.until("left out", || !tile(1).has_picture);
        assert!(
            window.get_notification().is_empty(),
            "{}",
            window.get_notification()
        );

        // Span and duplicate show sample screens; "same" follows what runs (SCR-27, SCR-32).
        window.invoke_edit("ScreensaverArragement".into(), "1".into());
        harness.until("span", || {
            window.get_screensaver_aspect() < 3.0 && !window.get_screensaver_selectable()
        });
        assert!(tile(0).selected && tile(1).selected);
        window.invoke_edit("ScreensaverType".into(), "0".into());
        harness.until("same type", || window.get_screensaver_type() == 0);
        window.invoke_edit("WallpaperArrangement".into(), "0".into());
        let _events = window_events::listen(app).unwrap();
        harness.until("subscriptions", || {
            let core = rig.core();
            !core.wallpaper_events.is_empty() && !core.display_events.is_empty()
        });
        let mut running = crate::common::running(&two, 0, "display-1");
        running.thumbnail_path = format!("{two}/t.png");
        rig.core().running = vec![running];
        rig.core().wallpapers_changed();
        harness.until("running wallpaper shown", || tile(0).has_picture);
        assert!(!tile(1).has_picture);
        rig.core().running.clear();
        rig.core().wallpapers_changed();
        harness.until("running wallpaper gone", || !tile(0).has_picture);

        // Display list change refreshes screensaver tiles via CoreEvent::Displays (SCR-32).
        let mut running3 = crate::common::running(&two, 0, "display-3");
        running3.thumbnail_path = format!("{two}/t.png");
        {
            let mut core = rig.core();
            core.display_count = Some(3);
            core.running = vec![running3];
            core.displays_changed();
        }
        harness.until("three screensaver tiles", || {
            window.get_screensaver_tiles().row_count() == 3 && tile(2).has_picture
        });
        assert!(!tile(0).has_picture);
        assert!(!tile(1).has_picture);
    }

    /// The callbacks, the worker and the window together, against a fake core.
    // SET-03, SET-08, SET-09, SET-71, SET-73, L10N-04
    #[cfg(windows)]
    #[test]
    fn window_follows_the_core() {
        const NAME: &str = "command_integration::window_follows_the_core";
        // The Slint platform is per process, so this runs in its own.
        if std::env::var_os("LIVELY_UI_WINDOW_PROBE").is_none() {
            let result = std::process::Command::new(std::env::current_exe().unwrap())
                .args(["--exact", NAME])
                .env("LIVELY_UI_WINDOW_PROBE", "1")
                .output()
                .unwrap();
            assert!(
                result.status.success(),
                "{}{}",
                String::from_utf8_lossy(&result.stdout),
                String::from_utf8_lossy(&result.stderr)
            );
            return;
        }
        let (sender, events) = mpsc::channel();
        let (_unused, receiver) = mpsc::channel();
        slint::platform::set_platform(Box::new(Headless {
            window: MinimalSoftwareWindow::new(RepaintBufferType::NewBuffer),
            sender,
            receiver,
        }))
        .unwrap();
        let rig = crate::common::Rig::new(|settings| {
            settings.remember_selected_screen = false;
            settings.is_first_run = true;
        });
        let window = MainWindow::new().unwrap();
        let app = App {
            state: Arc::new(Mutex::new(State {
                columns: 3,
                ..Default::default()
            })),
            queue: rig.worker.queue().unwrap(),
            pipe: rig.pipe.clone(),
            data_root: Some(rig.data.path().to_path_buf()),
            window: window.as_weak(),
        };
        connect(&window, &app);
        let until = |what: &str, done: &dyn Fn() -> bool| {
            let deadline = std::time::Instant::now() + std::time::Duration::from_secs(30);
            while !done() {
                if let Ok(Event::Invoke(event)) =
                    events.recv_timeout(std::time::Duration::from_millis(10))
                {
                    event();
                }
                slint::platform::update_timers_and_animations();
                assert!(std::time::Instant::now() < deadline, "timed out: {what}");
            }
        };
        window.set_page("General".into());
        app.send(Command::SettingsUi);
        until("settings", &|| window.get_settings().row_count() > 0);

        let language = window
            .get_settings()
            .iter()
            .find(|row| row.key == "Language")
            .unwrap();
        for (choice, general, search, label) in [
            ("日本語", "一般", "検索", "言語"),
            ("English", "General", "Search", "Language"),
        ] {
            let index = language
                .items
                .iter()
                .position(|name| name == choice)
                .unwrap();
            window.invoke_edit("Language".into(), index.to_string().into());
            assert!(window.get_settings_busy());
            until(choice, &|| !window.get_settings_busy());
            assert_eq!(window.get_page(), "General");
            assert_eq!(window.get_nav_labels().row_data(2).unwrap(), general);
            assert_eq!(window.get_text().search, search);
            let current = window
                .get_settings()
                .iter()
                .find(|row| row.key == "Language")
                .unwrap();
            assert_eq!(current.label, label);
        }
        let german = language
            .items
            .iter()
            .position(|name| name.contains("Deutsch"))
            .unwrap();
        window.invoke_edit("Language".into(), german.to_string().into());
        assert!(window.get_settings_busy());
        until("German texts", &|| !window.get_settings_busy());
        assert_eq!(window.get_nav_labels().row_data(2).unwrap(), "Allgemein");
        assert_eq!(window.get_text().cancel, "Abbrechen");

        // Rules display only acknowledged core state; rejected edits reconcile.
        // UI-41..43
        let pick = |target: &str, name: &str| {
            window.invoke_activate(target.into());
            assert_eq!(window.get_page(), "Choose application");
            until("running apps", &|| !window.get_apps_busy());
            // The listed programs depend on the PC, so choose a known one.
            app.state().apps = vec![lively_ui::apps::App {
                name: name.into(),
                path: rig.data.path().join(format!("{name}.exe")),
                icon: None,
            }];
            window.set_app_selected(0);
            window.invoke_activate("apps:accept".into());
        };
        let listed = || {
            window
                .get_rules()
                .iter()
                .map(|name| name.to_string())
                .collect::<Vec<_>>()
        };
        window.invoke_activate("rules:open".into());
        until("rules loaded", &|| window.get_rules_ready());
        pick("apps:rules", "Game");
        assert_eq!(window.get_page(), "App rules");
        assert!(window.get_rules_busy());
        until("rule saved", &|| window.get_rules_ready());
        assert_eq!(listed(), ["Game"]);
        assert_eq!(rig.core().rules.app_rules[0].rule, 0);
        // A second rule for the same app changes nothing.
        pick("apps:rules", "game");
        assert_eq!(listed(), ["Game"]);
        rig.core().reject_rules = true;
        window.invoke_rule_remove(0);
        until("rule failure readback", &|| window.get_rules_ready());
        assert_eq!(listed(), ["Game"]);
        assert!(window.get_notification().contains("rule save rejected"));
        rig.core().reject_rules = false;
        window.invoke_rule_remove(0);
        until("rule removed", &|| window.get_rules_ready());
        assert!(listed().is_empty());

        // UI-49
        window.invoke_activate("music:open".into());
        pick("apps:music", "player");
        assert_eq!(window.get_page(), "App exclusion");
        until("music rule", &|| window.get_music_apps().row_count() == 1);
        assert!(window.get_music_restart_needed());
        let stored =
            std::fs::read_to_string(rig.data.path().join("MusicAppExclusionRules.json")).unwrap();
        assert!(stored.contains("player.exe"));
        window.invoke_music_remove(0);
        until("music rule removed", &|| {
            window.get_music_apps().row_count() == 0
        });
        window.invoke_activate("wallpapers:restart-music".into());
        until("music restarted", &|| {
            !window.get_music_restart_needed() && !window.get_settings_busy()
        });
        window.set_page("General".into());
        // Import preview (LIB-27, LIB-39, UI-66, LIB-24).
        let project = rig.data.path().join("project");
        crate::common::wallpaper(&project, "Project");
        std::fs::create_dir_all(project.join("assets")).unwrap();
        std::fs::write(project.join("assets/a.png"), "a").unwrap();
        let offer = |session: &str| {
            let message = json!({
                "session": session, "folder": rig.data.path().join("new"), "title": "Sea",
                "hwnd": 1, "source_folder": project,
            });
            let line = format!("WM LIBRARY_PREVIEW {message}");
            apply_core_command(&window, CoreCommand::parse(&line).unwrap());
        };
        let closed = |session: &str, success: bool| {
            let message = json!({"session": session, "success": success, "error": ""});
            let line = format!("WM LIBRARY_PREVIEW_CLOSED {message}");
            apply_core_command(&window, CoreCommand::parse(&line).unwrap());
        };
        let escape = || {
            window
                .window()
                .dispatch_event(slint::platform::WindowEvent::KeyPressed {
                    text: slint::platform::Key::Escape.into(),
                });
        };
        window.show().unwrap();
        offer("s1");
        slint::platform::update_timers_and_animations();
        assert_eq!(window.get_page(), "Library preview");
        assert_eq!(window.get_preview_title(), "Sea");
        let tree: Vec<_> = window.get_preview_source_tree().iter().collect();
        assert_eq!(
            tree,
            ["assets\\", "      a.png", "index.html", "LivelyInfo.json"]
        );
        // A tray request must not leave the open preview behind.
        apply_core_command(&window, CoreCommand::ControlPanel);
        assert_eq!(window.get_page(), "Library preview");
        window.set_preview_title("é".repeat(150).into());
        window.set_preview_author("あ".repeat(150).into());
        window.set_preview_description("文".repeat(5100).into());
        window.invoke_preview_edited();
        assert_eq!(window.get_preview_title().chars().count(), 100);
        assert_eq!(window.get_preview_author().chars().count(), 100);
        assert_eq!(window.get_preview_description().chars().count(), 5000);
        // The project folder has to be confirmed first.
        window.invoke_preview_decision(true);
        assert!(!window.get_preview_pending() && rig.core().decisions.is_empty());
        window.set_preview_project_confirmed(true);
        rig.core().reject_decision = Some("preview is not ready".into());
        window.invoke_preview_decision(true);
        until("refused decision", &|| !window.get_preview_pending());
        assert!(window.get_notification().contains("preview is not ready"));
        assert_eq!(window.get_preview_session(), "s1");
        rig.core().reject_decision = None;
        rig.core().ignore_decisions = true;
        window.set_notification("".into());
        window.invoke_preview_decision(true);
        until("unanswered decision", &|| !window.get_preview_pending());
        assert!(window.get_notification().contains("timed out"));
        assert_eq!(window.get_preview_session(), "s1");
        rig.core().ignore_decisions = false;
        rig.core().decisions.clear();
        escape();
        until("cancel sent", &|| !rig.core().decisions.is_empty());
        let decision = rig.core().decisions[0].clone();
        assert_eq!(decision[0], "library-preview");
        assert!(decision[1].contains("\"action\":\"cancel\""));
        closed("s1", false);
        assert_eq!(window.get_preview_session(), "");
        assert_eq!(window.get_page(), "Library");
        // Closing the window cancels, and it closes once the core has answered.
        offer("s2");
        rig.core().decisions.clear();
        window
            .window()
            .dispatch_event(slint::platform::WindowEvent::CloseRequested);
        assert!(window.window().is_visible());
        until("cancel on close", &|| !rig.core().decisions.is_empty());
        closed("s2", false);
        assert!(!window.window().is_visible());
        window.set_notification("".into());
        window.set_page("General".into());

        // With screen picking on, a click asks which display.
        window.invoke_action("set".into(), "wall".into());
        assert_eq!(window.get_page(), "Choose display");
        window.invoke_action("set-on-display".into(), "1".into());
        until("first wallpaper", &|| rig.stored().control_panel_opened);
        assert!(rig.core().log.contains(&"set wall on display-2".into()));
        until("idle", &|| !window.get_settings_busy());
        let german = lively_ui::localization::load("de-DE").unwrap();
        assert!(window.get_control_panel_tip());
        assert_eq!(
            window.get_text().control_panel_tip,
            german.get("ControlPanel.Subtitle")
        );

        // The first close explains the tray icon and then hides the window.
        window.show().unwrap();
        window
            .window()
            .dispatch_event(slint::platform::WindowEvent::CloseRequested);
        assert!(window.window().is_visible());
        assert_eq!(
            window.get_closing_notice(),
            german.get("MinimizedTray.Text")
        );
        until("first run cleared", &|| !rig.stored().is_first_run);
        until("window hidden", &|| !window.window().is_visible());

        // The update notice is shown until the window is closed.
        app.state().closing = false;
        app.edit("IsUpdatedNotify", "true");
        until("update notice", &|| window.get_update_banner());
        window.show().unwrap();
        window
            .window()
            .dispatch_event(slint::platform::WindowEvent::CloseRequested);
        assert!(!window.window().is_visible());
        until("notice cleared", &|| !rig.stored().is_updated_notify);

        // Typing in a property box must not replace the box (it would lose focus).
        let property = |value: &str| {
            lively_ui::CustomiseViewModel::new(
                "w".into(),
                "d".into(),
                serde_json::from_value(
                    json!({ "name": { "type": "textbox", "text": "Name", "value": value } }),
                )
                .unwrap(),
            )
        };
        refresh_controls(&window, &property("a"));
        let shown = window.get_controls();
        refresh_controls(&window, &property("ab"));
        assert!(shown == window.get_controls());
        assert_eq!(shown.row_data(0).unwrap().value, "ab");
    }

    // UI-01, UI-17, LIB-56, UI-26, UI-45, UI-47: window size limits (875x875 / min 700x700),
    // 35-char customise title truncation, close confirmation during active downloads (Wait vs Yes),
    // keyboard hidden-icons notice, and web-settings restart-required bar.
    #[cfg(windows)]
    #[test]
    fn window_limits_customise_title_download_close_and_web_restart() {
        if !in_own_process("window_limits_customise_title_download_close_and_web_restart") {
            return;
        }
        let h = Harness::new(|settings| {
            settings.is_first_run = false;
            settings.control_panel_opened = true;
        });
        let long_title = "1234567890123456789012345678901234567890-overflow";
        let folder = h.rig.data.path().join("Library/wallpapers/long-item");
        crate::common::wallpaper(&folder, long_title);
        std::fs::write(
            folder.join("LivelyProperties.json"),
            json!({"on": {"type": "checkbox", "text": "On", "value": true}}).to_string(),
        )
        .unwrap();

        h.app.send(Command::SettingsUi);
        h.until("library loaded", || {
            h.app.state().ready && h.app.state().library.entries.len() == 1
        });

        // UI-01: 875x875 default, 700x700 minimum.
        let limits: Vec<i32> = h.window.invoke_window_limits().iter().collect();
        assert_eq!(limits, [875, 875, 700, 700]);

        // UI-26: Customise dialog title is truncated to 35 chars + "...".
        h.window
            .invoke_action("Customise".into(), folder.to_string_lossy().as_ref().into());
        h.until("customise open", || {
            h.window.get_page() == "Customise" && !h.app.state().opening_customise
        });
        assert_eq!(
            h.window.invoke_current_title(),
            "12345678901234567890123456789012345..."
        );
        assert_eq!(lively_ui::customise_title("Short title"), "Short title");

        // UI-45 & UI-47: Wallpaper page notices and web restart-required card.
        h.rig.core().running = vec![crate::common::running(
            &folder.to_string_lossy(),
            1,
            "display-1",
        )];
        h.window.set_page("Wallpaper".into());
        h.window.invoke_navigate("Wallpaper".into());
        let has_key = |key: &str| h.window.get_settings().iter().any(|row| row.key == key);
        let icons_notice = h.app.state().text("IconsHidden.Message");
        let has_icons_notice = || {
            h.window
                .get_settings()
                .iter()
                .any(|row| row.description == icons_notice)
        };
        assert!(!has_icons_notice());
        assert!(!has_key("wallpapers:restart-web"));

        h.window.invoke_edit("InputForward".into(), "2".into());
        h.until("keyboard input saved", || !h.window.get_settings_busy());
        assert!(has_icons_notice());
        h.window.invoke_edit("InputForward".into(), "0".into());
        h.until("off input saved", || !h.window.get_settings_busy());
        assert!(!has_icons_notice());

        h.rig.take_log();
        h.window.invoke_edit("CefDiskCache".into(), "true".into());
        h.until("disk cache saved", || !h.window.get_settings_busy());
        assert!(has_key("wallpapers:restart-web"));
        h.window.invoke_activate("wallpapers:restart-web".into());
        h.until("web restarted", || !h.window.get_settings_busy());
        assert!(!has_key("wallpapers:restart-web"));
        let log = h.rig.take_log();
        assert!(log.contains(&"close category 1".to_owned()), "{log:?}");
        assert!(
            log.iter().any(|l| l.starts_with("set ")),
            "expected restarted web wallpaper: {log:?}"
        );

        // UI-17 & LIB-56: closing during an active download asks to Wait or Cancel.
        h.window.set_page("Library".into());
        h.window.show().unwrap();
        h.app.state().update_downloading = true;
        h.window
            .window()
            .dispatch_event(slint::platform::WindowEvent::CloseRequested);
        assert!(h.window.window().is_visible());
        assert_eq!(h.window.get_page(), "Confirm close download");
        assert!(h.window.invoke_dialog_open());
        // Wait keeps the window open and download running.
        h.window
            .invoke_action("close-download-wait".into(), "".into());
        assert_eq!(h.window.get_page(), "Library");
        assert!(h.app.state().update_downloading);
        assert!(h.window.window().is_visible());
        // Close again and confirm cancellation -> cancels downloads and hides window.
        h.window
            .window()
            .dispatch_event(slint::platform::WindowEvent::CloseRequested);
        assert_eq!(h.window.get_page(), "Confirm close download");
        h.window
            .invoke_action("close-download-cancel".into(), "".into());
        assert!(!h.app.state().update_downloading);
        assert!(!h.window.window().is_visible());
    }

    // UI-17, LIB-56: only the interface's own update run asks before closing. The wire status
    // 2 is `invalid` (an installed build newer than the online one), not "downloading".
    #[cfg(windows)]
    #[test]
    fn closing_asks_only_while_the_update_runs() {
        if !in_own_process("closing_asks_only_while_the_update_runs") {
            return;
        }
        // The first close would explain the tray icon instead.
        let h = Harness::new(|settings| settings.is_first_run = false);
        h.rig.core().update_status = Some(2);
        h.app.send(Command::SettingsUi);
        h.until("settings", || h.app.state().ready);
        h.window.set_page("Library".into());
        h.window.show().unwrap();
        let close = || {
            h.window
                .window()
                .dispatch_event(slint::platform::WindowEvent::CloseRequested)
        };

        // (1) Status 2 (invalid) and no update run: the window closes without a question.
        let seen = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let flag = seen.clone();
        h.app.send_then(Command::UpdateStatus, move |_, _, ok| {
            assert!(ok);
            flag.store(true, std::sync::atomic::Ordering::SeqCst);
        });
        h.until("status applied", || {
            seen.load(std::sync::atomic::Ordering::SeqCst)
        });
        assert!(!h.app.state().update_downloading);
        close();
        assert_ne!(h.window.get_page(), "Confirm close download");
        assert!(!h.window.window().is_visible());

        // (2) While the update runs the close is held and the question is shown.
        h.rig.core().start_update_hold = true;
        h.window.set_page("Library".into());
        h.window.show().unwrap();
        h.window.invoke_action("start-update".into(), "".into());
        assert!(h.app.state().update_downloading);
        h.until("update started", || {
            h.rig.core().log.contains(&"start-update".to_owned())
        });
        assert!(h.app.state().update_downloading);
        close();
        assert_eq!(h.window.get_page(), "Confirm close download");
        assert!(h.window.window().is_visible());

        // (3) Once the core has answered, the next close hides the window as usual.
        h.window
            .invoke_action("close-download-wait".into(), "".into());
        assert_eq!(h.window.get_page(), "Library");
        h.rig.core().start_update_hold = false;
        h.until("update finished", || !h.app.state().update_downloading);
        close();
        assert_ne!(h.window.get_page(), "Confirm close download");
        assert!(!h.window.window().is_visible());
    }

    // ---- Interface rows proven through the window on the fake core -------------------------

    /// Bytes the test hands to the listener one chunk at a time, like the core writing to a pipe.
    struct Feed {
        chunks: mpsc::Receiver<Vec<u8>>,
        pending: std::collections::VecDeque<u8>,
    }

    impl std::io::Read for Feed {
        fn read(&mut self, out: &mut [u8]) -> std::io::Result<usize> {
            if self.pending.is_empty() {
                match self.chunks.recv() {
                    Ok(chunk) => self.pending.extend(chunk),
                    Err(_) => return Ok(0),
                }
            }
            let count = out.len().min(self.pending.len());
            for (slot, byte) in out.iter_mut().zip(self.pending.drain(..count)) {
                *slot = byte;
            }
            Ok(count)
        }
    }

    #[cfg(windows)]
    impl Harness {
        /// Run the event loop for `wait`, to see that something does not happen.
        fn pump(&self, wait: std::time::Duration) {
            let end = std::time::Instant::now() + wait;
            while std::time::Instant::now() < end {
                if let Ok(Event::Invoke(event)) = self
                    .events
                    .recv_timeout(std::time::Duration::from_millis(10))
                {
                    event();
                }
                slint::platform::update_timers_and_animations();
            }
        }

        fn tile_titles(&self) -> Vec<String> {
            self.window
                .get_tiles()
                .iter()
                .flat_map(|row| {
                    row.titles
                        .iter()
                        .map(|title| title.to_string())
                        .collect::<Vec<_>>()
                })
                .collect()
        }
    }

    // UI-20: each line the core writes to the window's input (`WM SHOW`, `LM SHOWBUSY`,
    // `LM HIDEBUSY`, `LM SHOWCUSTOMISEPANEL`, `LM SHOWAPPUPDATEPAGE`, and the saved rectangle)
    // reaches the window in order through the listener `main` starts; a line it does not know is
    // skipped; the end of the input only ends the listener, not the window.
    #[cfg(windows)]
    #[test]
    fn core_lines_drive_the_window_one_by_one() {
        if !in_own_process("core_lines_drive_the_window_one_by_one") {
            return;
        }
        let h = Harness::new(|settings| settings.control_panel_opened = true);
        h.app.send(Command::SettingsUi);
        h.until("settings", || h.app.state().ready);
        let (feed, chunks) = mpsc::channel::<Vec<u8>>();
        let weak = h.window.as_weak();
        let reader = std::thread::spawn(move || {
            let input = Feed {
                chunks,
                pending: Default::default(),
            };
            follow_core_commands(&weak, None, std::io::BufReader::new(input))
        });
        let send = |line: &str| feed.send(line.as_bytes().to_vec()).unwrap();

        assert!(!h.window.get_core_busy());
        send("LM SHOWBUSY\n");
        h.until("busy shown", || h.window.get_core_busy());
        send("lm hidebusy\r\n");
        h.until("busy hidden", || !h.window.get_core_busy());

        h.window.set_page("Library".into());
        send("LM SHOWCUSTOMISEPANEL\n");
        h.until("control panel", || h.window.get_page() == "Control panel");
        send("LM UNKNOWN\nWM SHOW extra\n");
        send("LM SHOWAPPUPDATEPAGE\n");
        h.until("update page", || h.window.get_page() == "Updates");

        h.window.show().unwrap();
        h.window.hide().unwrap();
        assert!(!h.window.window().is_visible());
        send("WM SHOW\n");
        h.until("shown", || h.window.window().is_visible());

        send("WM RECT 5 6 900 700\n");
        h.until("rectangle", || {
            h.window.window().size() == slint::PhysicalSize::new(900, 700)
        });

        // The window stays when the input ends.
        drop(feed);
        reader.join().unwrap().unwrap();
        assert!(h.window.window().is_visible());
    }

    // UI-24: of several native dialogs asked for at once only one is open; the others wait and
    // open in the order they were asked, whether the one before was answered, cancelled or failed.
    #[cfg(windows)]
    #[test]
    fn native_dialog_requests_wait_in_order() {
        if !in_own_process("native_dialog_requests_wait_in_order") {
            return;
        }
        let h = Harness::new(|settings| settings.control_panel_opened = true);
        h.app.send(Command::SettingsUi);
        h.until("settings", || h.app.state().ready);
        let started = Arc::new(Mutex::new(Vec::<&'static str>::new()));
        let (release, gate) = mpsc::channel::<()>();
        let gate = Mutex::new(gate);
        let log = started.clone();
        h.app.state().picker_fake = Some(Arc::new(move |request| {
            let name = match request {
                PickerRequest::Application => "application",
                PickerRequest::Theme => "theme",
                PickerRequest::Logs => "logs",
                PickerRequest::WallpaperDir => "folder",
                _ => "other",
            };
            // Noted before waiting: a second dialog opened at the same time would show here.
            log.lock().unwrap().push(name);
            let opened = gate.lock().unwrap();
            opened
                .recv_timeout(std::time::Duration::from_secs(20))
                .unwrap();
            match name {
                "theme" => Err(lively_ui::UiError("theme dialog failed".into())),
                _ => Ok(Picked::Cancelled),
            }
        }));
        let seen = || started.lock().unwrap().clone();

        launch_picker(&h.app, PickerRequest::Application);
        launch_picker(&h.app, PickerRequest::Theme);
        launch_picker(&h.app, PickerRequest::Logs);
        launch_picker(&h.app, PickerRequest::WallpaperDir);
        h.until("first dialog", || !seen().is_empty());
        h.pump(std::time::Duration::from_millis(300));
        assert_eq!(seen(), ["application"], "only one dialog is open");

        release.send(()).unwrap();
        h.until("second dialog", || seen().len() == 2);
        h.pump(std::time::Duration::from_millis(200));
        assert_eq!(seen(), ["application", "theme"]);

        // A dialog that fails reports it and still hands over.
        release.send(()).unwrap();
        h.until("third dialog", || seen().len() == 3);
        assert_eq!(h.window.get_notification(), "theme dialog failed");
        h.pump(std::time::Duration::from_millis(200));
        assert_eq!(seen(), ["application", "theme", "logs"]);

        release.send(()).unwrap();
        h.until("fourth dialog", || seen().len() == 4);
        assert_eq!(seen(), ["application", "theme", "logs", "folder"]);

        // With nothing waiting, the next request opens at once.
        release.send(()).unwrap();
        h.until("queue idle", || {
            h.pump(std::time::Duration::from_millis(50));
            h.app
                .state()
                .pickers
                .request(PickerJob {
                    request: PickerRequest::Logs,
                    filter: String::new(),
                    identity: None,
                })
                .is_some()
        });
    }

    // UI-36: turning UI animations off stores `UIMode` lite, puts the card that is playing back
    // to its picture and keeps hovered cards still; turning them on plays them again.
    #[cfg(windows)]
    #[test]
    fn ui_animations_off_means_lite_and_still_cards() {
        if !in_own_process("ui_animations_off_means_lite_and_still_cards") {
            return;
        }
        let h = Harness::new(|settings| settings.control_panel_opened = true);
        let folder = h.rig.data.path().join("Library/wallpapers/moving");
        crate::common::wallpaper(&folder, "Moving");
        {
            let mut info: serde_json::Value =
                serde_json::from_slice(&std::fs::read(folder.join("LivelyInfo.json")).unwrap())
                    .unwrap();
            info["Preview"] = "preview.gif".into();
            std::fs::write(folder.join("LivelyInfo.json"), info.to_string()).unwrap();
            let file = std::fs::File::create(folder.join("preview.gif")).unwrap();
            let mut encoder = image::codecs::gif::GifEncoder::new(file);
            for shade in [0u8, 255] {
                encoder
                    .encode_frame(image::Frame::from_parts(
                        image::RgbaImage::from_pixel(16, 16, image::Rgba([shade, 0, 0, 255])),
                        0,
                        0,
                        image::Delay::from_numer_denom_ms(50, 1),
                    ))
                    .unwrap();
            }
        }
        h.app.send(Command::SettingsUi);
        h.until("tile", || h.tile_titles() == ["Moving"]);
        // The id a tile carries, which is how the window knows a card.
        let id = h.app.state().library.entries[0].id.clone();
        let playing = || h.app.state().animation.is_some();
        let hover = |on: bool| h.window.invoke_tile_hover(id.clone().into(), on);

        // Animations on (the default): the hovered card plays, and stops when the pointer leaves.
        hover(true);
        h.until("plays", playing);
        hover(false);
        assert!(!playing());
        hover(true);
        h.until("plays again", playing);

        // Off while it plays: stored as lite, and the card is still again.
        h.window.invoke_edit("UIMode".into(), "false".into());
        h.until("lite saved", || {
            !h.window.get_settings_busy() && h.rig.stored().ui_mode.0 == 1
        });
        assert!(!playing(), "the playing card stops");
        assert!(h.app.state().hover.is_none());
        hover(true);
        h.pump(std::time::Duration::from_millis(300));
        assert!(!playing(), "a hovered card stays still in lite mode");
        assert!(h.app.state().hover.is_none());

        // On again: stored as normal, and cards play.
        h.window.invoke_edit("UIMode".into(), "true".into());
        h.until("normal saved", || {
            !h.window.get_settings_busy() && h.rig.stored().ui_mode.0 == 0
        });
        hover(true);
        h.until("plays after turning on", playing);
    }

    // UI-39: on the Performance page the "other app focused" rule is greyed out, and refuses a
    // change, while the fullscreen rule is set to ignore, and works again when it pauses.
    #[cfg(windows)]
    #[test]
    fn the_focus_rule_is_disabled_while_fullscreen_is_ignored() {
        if !in_own_process("the_focus_rule_is_disabled_while_fullscreen_is_ignored") {
            return;
        }
        let h = Harness::new(|settings| settings.control_panel_opened = true);
        h.app.send(Command::SettingsUi);
        h.until("settings", || h.app.state().ready);
        h.window.set_page("Performance".into());
        let focus_enabled = || {
            h.window
                .get_settings()
                .iter()
                .find(|row| row.key == "AppFocusPause")
                .map(|row| row.enabled)
        };
        let choose = |key: &str, index: &str| {
            h.window.invoke_edit(key.into(), index.into());
            h.until(key, || !h.window.get_settings_busy());
        };
        // Pause is the first choice, ignore the second.
        choose("AppFullscreenPause", "0");
        assert_eq!(focus_enabled(), Some(true));
        choose("AppFullscreenPause", "1");
        assert_eq!(
            h.rig.stored().app_fullscreen_pause,
            lively_models::AppRules::ignore
        );
        assert_eq!(focus_enabled(), Some(false));

        let before = h.rig.stored().app_focus_pause;
        choose("AppFocusPause", "1");
        assert!(h.window.get_notification().contains("disabled"));
        assert_eq!(h.rig.stored().app_focus_pause, before);

        choose("AppFullscreenPause", "0");
        assert_eq!(focus_enabled(), Some(true));
        choose("AppFocusPause", "1");
        assert_eq!(
            h.rig.stored().app_focus_pause,
            lively_models::AppRules::ignore
        );
    }

    // THEME-09: choosing a theme in the list stores the background kind and, for a picture theme,
    // its folder, and the window background changes at once.
    #[cfg(windows)]
    #[test]
    fn choosing_a_theme_saves_it_and_changes_the_background_at_once() {
        if !in_own_process("choosing_a_theme_saves_it_and_changes_the_background_at_once") {
            return;
        }
        let h = Harness::new(|settings| settings.control_panel_opened = true);
        h.app.send(Command::SettingsUi);
        h.until("settings", || h.app.state().ready);
        h.window.set_page("General".into());
        let picture = |name: &str, rgb: [u8; 3]| {
            let path = h.rig.data.path().join("source").join(name);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            image::RgbImage::from_pixel(4, 4, image::Rgb(rgb))
                .save(&path)
                .unwrap();
            path
        };
        let mut folders = Vec::new();
        for (name, rgb) in [("red.png", [200, 30, 30]), ("blue.png", [30, 30, 200])] {
            let before = h.rig.stored().application_theme_background_path;
            h.app.send(Command::AddTheme {
                picture: picture(name, rgb),
            });
            h.until(name, || {
                h.window.get_has_background()
                    && h.rig.stored().application_theme_background_path != before
            });
            h.until("saved", || !h.window.get_settings_busy());
            folders.push(h.rig.stored().application_theme_background_path.unwrap());
        }
        let (red, blue) = (folders[0].clone(), folders[1].clone());
        let combo = || {
            h.window
                .get_settings()
                .iter()
                .find(|row| row.key == "ApplicationThemeBackground")
                .map(|row| row.index)
                .unwrap()
        };
        // The list is "Default, Dynamic" and then the themes found.
        let choose = |folder: &str| {
            let index = 2 + h
                .app
                .state()
                .context
                .themes
                .iter()
                .position(|theme| theme.directory.to_string_lossy() == folder)
                .unwrap();
            h.window.invoke_edit(
                "ApplicationThemeBackground".into(),
                index.to_string().into(),
            );
            h.until("theme saved", || !h.window.get_settings_busy());
            index as i32
        };

        let index = choose(&red);
        let stored = h.rig.stored();
        assert_eq!(
            stored.application_theme_background,
            lively_models::AppThemeBackground::custom
        );
        assert_eq!(
            stored.application_theme_background_path.as_deref(),
            Some(red.as_str())
        );
        assert!(h.window.get_has_background());
        assert_eq!(combo(), index);
        let shown = h.corner();
        assert!(
            shown.r > shown.b + 10,
            "red picture behind the page: {shown:?}"
        );

        let index = choose(&blue);
        assert_eq!(
            h.rig.stored().application_theme_background_path.as_deref(),
            Some(blue.as_str())
        );
        assert_eq!(combo(), index);
        let shown = h.corner();
        assert!(
            shown.b > shown.r + 10,
            "blue picture behind the page: {shown:?}"
        );

        // Dynamic and Default carry no folder.
        h.window
            .invoke_edit("ApplicationThemeBackground".into(), "1".into());
        h.until("dynamic saved", || !h.window.get_settings_busy());
        let stored = h.rig.stored();
        assert_eq!(
            stored.application_theme_background,
            lively_models::AppThemeBackground::dynamic
        );
        assert_eq!(
            stored.application_theme_background_path.as_deref(),
            Some("")
        );
        h.window
            .invoke_edit("ApplicationThemeBackground".into(), "0".into());
        h.until("default saved", || !h.window.get_settings_busy());
        let stored = h.rig.stored();
        assert_eq!(
            stored.application_theme_background,
            lively_models::AppThemeBackground::default_mica
        );
        assert_eq!(
            stored.application_theme_background_path.as_deref(),
            Some("")
        );
        assert!(!h.window.get_has_background());

        // A restart finds the choice again.
        let index = choose(&red);
        h.app.send(Command::SettingsUi);
        h.until("read again", || !h.window.get_settings_busy());
        assert_eq!(combo(), index);
        assert!(h.window.get_has_background());
    }

    // UI-10: the first wallpaper set from the library points at the control panel and stores
    // that it did; the second one only says it is done.
    #[cfg(windows)]
    #[test]
    fn a_first_wallpaper_from_the_library_points_at_the_control_panel_once() {
        if !in_own_process("a_first_wallpaper_from_the_library_points_at_the_control_panel_once") {
            return;
        }
        let h = Harness::new(|_| {});
        assert!(!h.rig.stored().control_panel_opened);
        h.app.send(Command::SettingsUi);
        h.until("settings", || h.app.state().ready);
        let done = h.app.state().text("TextCompleted");

        set_wallpaper(&h.app, "wall".into(), "display-1".into());
        h.until("flag stored", || h.rig.stored().control_panel_opened);
        h.until("tip shown", || {
            !h.window.get_settings_busy() && h.window.get_control_panel_tip()
        });

        h.window.set_control_panel_tip(false);
        h.window.set_notification("".into());
        set_wallpaper(&h.app, "wall".into(), "display-1".into());
        h.until("second set answered", || {
            h.window.get_notification() == done
        });
        h.pump(std::time::Duration::from_millis(200));
        assert_eq!(h.window.get_notification(), done);
        assert!(!h.window.get_control_panel_tip());
        assert_eq!(
            h.rig
                .core()
                .log
                .iter()
                .filter(|line| line.starts_with("set wall"))
                .count(),
            2
        );
    }

    // UI-10: once the flag is stored (an earlier day, another window) no tip comes, whether the
    // wallpaper is set from the library or by the core's own hand.
    #[cfg(windows)]
    #[test]
    fn a_stored_flag_keeps_the_control_panel_tip_away() {
        if !in_own_process("a_stored_flag_keeps_the_control_panel_tip_away") {
            return;
        }
        let h = Harness::new(|settings| settings.control_panel_opened = true);
        h.app.send(Command::SettingsUi);
        h.until("settings", || h.app.state().ready);
        let done = h.app.state().text("TextCompleted");
        set_wallpaper(&h.app, "wall".into(), "display-1".into());
        h.until("set answered", || h.window.get_notification() == done);

        h.window.set_notification("".into());
        let _events = window_events::listen(&h.app).unwrap();
        h.until("subscriptions", || !h.rig.core().update_events.is_empty());
        h.rig.core().running = vec![crate::common::running("wall", 0, "display-1")];
        h.rig.core().wallpapers_changed();
        h.until("change read", || h.window.get_wallpaper_count() == 1);
        h.pump(std::time::Duration::from_millis(200));
        assert!(!h.window.get_control_panel_tip());
    }

    // UI-11, UI-12: a wallpaper error from the core fills the error bar with the message and the
    // exception type of its category; a missing WebView2 runtime opens its own bar instead, and
    // the bar's install button downloads and runs the setup, then restarts the window.
    #[cfg(windows)]
    #[test]
    fn the_error_bar_and_the_runtime_bar_follow_the_core() {
        if !in_own_process("the_error_bar_and_the_runtime_bar_follow_the_core") {
            return;
        }
        let h = Harness::new(|settings| settings.control_panel_opened = true);
        h.app.send(Command::SettingsUi);
        h.until("settings", || h.app.state().ready);
        let _events = window_events::listen(&h.app).unwrap();
        h.until("subscriptions", || !h.rig.core().update_events.is_empty());
        assert_eq!(h.window.get_error_message(), "");
        assert!(!h.window.get_webview_missing());

        // The exception types of upstream's `GetException`; any other category is plain.
        let mut last = String::new();
        for (category, name) in [
            (0, "WorkerWException"),
            (1, "WallpaperNotFoundException"),
            (2, "WallpaperPluginException"),
            (3, "WallpaperPluginNotFoundException"),
            (4, "WallpaperPluginMediaCodecException"),
            (5, "WallpaperNotAllowedException"),
            (6, "ScreenNotFoundException"),
            (7, "Exception"),
            (9, "WallpaperFileException"),
            (42, "Exception"),
        ] {
            let message = format!("failure {category}");
            last = format!("{message}\n\nException:\n{name}");
            h.rig.core().wallpaper_failed(category, &message);
            h.until(name, || h.window.get_error_message() == last.as_str());
            assert!(!h.window.get_webview_missing());
        }

        // A missing runtime is no error bar.
        h.rig.core().wallpaper_failed(8, "no runtime");
        h.until("runtime bar", || h.window.get_webview_missing());
        assert_eq!(h.window.get_error_message(), last.as_str());
        assert!(!h.window.get_webview_installing());

        // Download: runs once however often it is pressed, then asks the core to restart the window.
        h.window.invoke_activate("webview:install".into());
        assert!(h.window.get_webview_installing());
        h.window.invoke_activate("webview:install".into());
        h.until("restarted", || {
            h.rig
                .core()
                .log
                .contains(&"restart-ui --appUpdate true".to_owned())
        });
        assert!(!h.window.get_webview_installing());
        assert_eq!(
            h.rig.setup.lock().unwrap().calls,
            [
                "download https://go.microsoft.com/fwlink/p/?LinkId=2124703",
                "run /silent /install"
            ]
        );

        // UI-12 failure path: when the installer fails, the download page opens via the seam
        // without restarting the UI; if opening the page fails too, the error is shown.
        let opened: Arc<Mutex<Vec<String>>> = Default::default();
        let opener_error: Arc<Mutex<Option<String>>> = Default::default();
        let opened_sink = opened.clone();
        let error_source = opener_error.clone();
        h.app.state().url_opener_fake = Some(Arc::new(move |url| {
            opened_sink.lock().unwrap().push(url.to_owned());
            if let Some(msg) = error_source.lock().unwrap().clone() {
                Err(lively_ui::UiError(msg))
            } else {
                Ok(())
            }
        }));
        let restarts_before = h
            .rig
            .core()
            .log
            .iter()
            .filter(|line| line.starts_with("restart-ui"))
            .count();
        h.rig.setup.lock().unwrap().fail = true;
        h.window.invoke_activate("webview:install".into());
        h.until("download page opened", || {
            !opened.lock().unwrap().is_empty()
        });
        assert!(!h.window.get_webview_installing());
        assert_eq!(
            opened.lock().unwrap().as_slice(),
            [lively_ui::webview::DOWNLOAD_URL]
        );
        assert_eq!(
            h.rig
                .core()
                .log
                .iter()
                .filter(|line| line.starts_with("restart-ui"))
                .count(),
            restarts_before
        );

        *opener_error.lock().unwrap() = Some("browser unavailable".into());
        h.window.invoke_activate("webview:install".into());
        h.until("opener error shown", || {
            h.window.get_notification() == "browser unavailable"
        });
        assert!(!h.window.get_webview_installing());
        assert_eq!(opened.lock().unwrap().len(), 2);
    }

    // LIB-40 (real core + real Slint UI): invoking Edit from MainWindow through the real core
    // closes the playing wallpaper, opens the staged preview session, publishes the edited title
    // on acceptance, and refreshes the library tile without restarting the UI.
    #[cfg(windows)]
    #[test]
    #[ignore = "starts real Lively.exe, lively-watchdog.exe, and lively-core examples (fake_media, preview_ui)"]
    fn real_core_edit_closes_playing_wallpaper_and_refreshes_tile() {
        if !in_own_process("real_core_edit_closes_playing_wallpaper_and_refreshes_tile") {
            return;
        }
        let core_exe = std::env::var_os("LIVELY_CORE_EXE")
            .map(PathBuf::from)
            .unwrap_or_else(|| {
                let mut dir = std::env::current_exe().unwrap();
                while dir.pop() {
                    let candidate = dir.join("Lively.exe");
                    if candidate.is_file() {
                        return candidate;
                    }
                }
                PathBuf::from("Lively.exe")
            });
        assert!(
            core_exe.is_file(),
            "build lively-core first or set LIVELY_CORE_EXE (missing {})",
            core_exe.display()
        );
        let debug_dir = core_exe.parent().unwrap();
        let fake_media = debug_dir.join("examples/fake_media.exe");
        let preview_ui = debug_dir.join("examples/preview_ui.exe");
        let watchdog = std::env::var_os("LIVELY_WATCHDOG")
            .map(PathBuf::from)
            .unwrap_or_else(|| debug_dir.join("lively-watchdog.exe"));
        assert!(fake_media.is_file(), "missing {}", fake_media.display());
        assert!(preview_ui.is_file(), "missing {}", preview_ui.display());
        assert!(watchdog.is_file(), "missing {}", watchdog.display());

        let temp = tempfile::tempdir().unwrap();
        let library = temp.path().join("Library");
        let folder = library.join("wallpapers/editable-real");
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(folder.join("video.mp4"), "fixture media").unwrap();
        lively_common::JsonStorage::store(
            folder.join("LivelyInfo.json"),
            &serde_json::json!({
                "Title": "Before real edit",
                "Type": 7,
                "FileName": "video.mp4"
            }),
        )
        .unwrap();
        let settings = lively_models::SettingsModel {
            wallpaper_dir: Some(library.to_string_lossy().into_owned()),
            is_first_run: false,
            control_panel_opened: true,
            video_player: lively_models::LivelyMediaPlayer::wmf,
            gif_capture: false,
            ..Default::default()
        };
        lively_common::JsonStorage::store(temp.path().join("Settings.json"), &settings).unwrap();
        let displays_file = temp.path().join("displays.json");
        lively_common::JsonStorage::store(
            &displays_file,
            &vec![lively_models::DisplayMonitor {
                device_id: Some("virtual-1".into()),
                device_name: Some("virtual-1".into()),
                display_name: Some("virtual-1".into()),
                index: 1,
                is_primary: true,
                bounds: lively_models::Rectangle::new(0, 0, 640, 480),
                working_area: lively_models::Rectangle::new(0, 0, 640, 480),
                ..Default::default()
            }],
        )
        .unwrap();
        let record = temp.path().join("preview-dialog.jsonl");
        let pipe = format!(r"\\.\pipe\LivelyRust.UiLib40.{}", std::process::id());
        struct OwnedChild(std::process::Child);
        impl Drop for OwnedChild {
            fn drop(&mut self) {
                let _ = self.0.kill();
                let _ = self.0.wait();
            }
        }
        let mut core_cmd = std::process::Command::new(&core_exe);
        core_cmd
            .args(["--no-desktop", "--data-dir"])
            .arg(temp.path())
            .args(["--ipc-pipe", &pipe, "--virtual-displays"])
            .arg(&displays_file)
            .env("LIVELY_MEDIA_PLAYER", &fake_media)
            .env("LIVELY_UI", &preview_ui)
            .env("LIVELY_WATCHDOG", &watchdog)
            .env("LIVELY_PREVIEW_RECORD", &record);
        let mut core = OwnedChild(core_cmd.spawn().unwrap());

        let rt = lively_ipc::runtime().unwrap();
        let channel = rt
            .block_on(lively_ipc::connect(
                &pipe,
                std::time::Duration::from_secs(20),
            ))
            .unwrap();
        let mut desktop = lively_ipc::WinDesktopCoreClient::new(channel.clone());
        let mut commands = lively_ipc::CommandsClient::new(channel);
        #[allow(deprecated)]
        rt.block_on(
            desktop.set_wallpaper(lively_ipc::desktop::SetWallpaperRequest {
                lively_info_path: folder.to_string_lossy().into_owned(),
                monitor_id: "virtual-1".into(),
                ..Default::default()
            }),
        )
        .unwrap();

        let (sender, events) = mpsc::channel();
        let (_unused, receiver) = mpsc::channel();
        let software = MinimalSoftwareWindow::new(RepaintBufferType::NewBuffer);
        slint::platform::set_platform(Box::new(Headless {
            window: software,
            sender,
            receiver,
        }))
        .unwrap();
        let worker = Worker::spawn_with(
            pipe.clone(),
            lively_ui::worker::WorkerOptions {
                data_root: Some(temp.path().to_path_buf()),
                ..Default::default()
            },
        )
        .unwrap();
        let window = MainWindow::new().unwrap();
        let app = App {
            state: Arc::new(Mutex::new(State {
                columns: 3,
                ..Default::default()
            })),
            queue: worker.queue().unwrap(),
            pipe,
            data_root: Some(temp.path().to_path_buf()),
            window: window.as_weak(),
        };
        connect(&window, &app);
        let until = |what: &str, done: &dyn Fn() -> bool| {
            let deadline = std::time::Instant::now() + std::time::Duration::from_secs(30);
            while !done() {
                if let Ok(Event::Invoke(event)) =
                    events.recv_timeout(std::time::Duration::from_millis(10))
                {
                    event();
                }
                slint::platform::update_timers_and_animations();
                assert!(std::time::Instant::now() < deadline, "timed out: {what}");
            }
        };
        app.send(Command::SettingsUi);
        until("initial library tile", &|| {
            app.state().library.entries.len() == 1
                && app.state().library.entries[0].title == "Before real edit"
        });
        let id = app.state().library.entries[0].id.clone();

        // Trigger the real UI Edit menu action against the real core.
        window.invoke_action("Edit".into(), id.clone().into());

        // Wait for the real core to emit WM LIBRARY_PREVIEW and confirm the playing wallpaper closed.
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(30);
        let session: serde_json::Value = loop {
            if let Ok(Event::Invoke(event)) =
                events.recv_timeout(std::time::Duration::from_millis(10))
            {
                event();
            }
            if let Ok(text) = std::fs::read_to_string(&record)
                && let Some(line) = text
                    .lines()
                    .find_map(|l| l.strip_prefix("WM LIBRARY_PREVIEW "))
            {
                break serde_json::from_str(line).unwrap();
            }
            assert!(
                std::time::Instant::now() < deadline,
                "real core never opened preview dialog"
            );
        };
        let running = rt.block_on(async {
            let mut stream = desktop.get_wallpapers(()).await.unwrap().into_inner();
            let mut count = 0;
            while stream.message().await.unwrap().is_some() {
                count += 1;
            }
            count
        });
        assert_eq!(running, 0, "real core must close playing wallpaper on Edit");

        // Accept the edit through the core's real automation RPC.
        let payload = serde_json::json!({
            "session": session["session"],
            "action": "accept",
            "title": "After real edit",
            "author": "Author",
            "description": "Updated description",
            "website": "https://example.org/"
        })
        .to_string();
        rt.block_on(
            commands.automation_command(lively_ipc::commands::AutomationCommandRequest {
                args: vec!["library-preview".into(), payload],
            }),
        )
        .unwrap();

        // Real UI receives Reply::Edited and updates the Slint tile live.
        until("refreshed library tile", &|| {
            window
                .get_tiles()
                .iter()
                .any(|row| row.titles.iter().any(|t| t == "After real edit"))
        });
        assert_eq!(app.state().library.entries.len(), 1);
        assert_eq!(app.state().library.entries[0].title, "After real edit");
        let saved: serde_json::Value =
            lively_common::JsonStorage::load(folder.join("LivelyInfo.json")).unwrap();
        assert_eq!(saved["Title"], "After real edit");

        drop(worker);
        rt.block_on(commands.shut_down(())).unwrap();
        drop(desktop);
        drop(commands);
        drop(rt);
        assert!(core.0.wait().unwrap().success());
    }

    // LIB-40 (interface half): an edit the user closes, or that fails, leaves the tile as it was
    // and does not block the next edit; a successful one shows the new title (and is covered by
    // `an_edit_reply_refreshes_the_library_title` and the project-folder confirmation of the
    // preview in `window_follows_the_core`).
    #[cfg(windows)]
    #[test]
    fn a_cancelled_or_failed_edit_leaves_the_tile_as_it_was() {
        if !in_own_process("a_cancelled_or_failed_edit_leaves_the_tile_as_it_was") {
            return;
        }
        let h = Harness::new(|settings| settings.control_panel_opened = true);
        let folder = h.rig.data.path().join("Library/wallpapers/kept");
        crate::common::wallpaper(&folder, "Kept");
        h.app.send(Command::SettingsUi);
        h.until("tile", || h.tile_titles() == ["Kept"]);
        // The id a tile carries, which is what the menu's Edit sends.
        let id = h.app.state().library.entries[0].id.clone();
        let edits = || {
            h.rig
                .core()
                .log
                .iter()
                .filter(|line| line.starts_with("edit "))
                .count()
        };

        // The user closed the core's dialog: nothing changes, nothing is reported.
        h.rig.core().edit_cancelled = true;
        h.window.invoke_action("Edit".into(), id.clone().into());
        h.until("cancelled edit answered", || edits() == 1);
        h.pump(std::time::Duration::from_millis(300));
        assert_eq!(h.tile_titles(), ["Kept"]);
        assert_eq!(h.window.get_notification(), "");
        assert_eq!(h.window.get_page(), "Library");

        // The core failed: its message is shown, and the tile is as before.
        h.rig.core().edit_cancelled = false;
        h.rig.core().edit_error = Some("the folder is read-only".into());
        h.window.invoke_action("Edit".into(), id.clone().into());
        h.until("failure shown", || {
            h.window
                .get_notification()
                .contains("the folder is read-only")
        });
        assert_eq!(h.tile_titles(), ["Kept"]);
        assert_eq!(h.window.get_page(), "Library");

        // The next edit still goes through.
        h.rig.core().edit_error = None;
        h.rig.core().edit_title = Some("Renamed".into());
        h.window.invoke_action("Edit".into(), id.into());
        h.until("renamed", || h.tile_titles() == ["Renamed"]);
        assert_eq!(edits(), 3);
    }

    // SET-08 (interface half): on the first run the first close keeps the window open for one
    // second with the tray-icon explanation, stores that the first run is over, and then hides;
    // later closes hide at once.
    #[cfg(windows)]
    #[test]
    fn the_first_close_explains_the_tray_icon_and_ends_the_first_run() {
        if !in_own_process("the_first_close_explains_the_tray_icon_and_ends_the_first_run") {
            return;
        }
        let h = Harness::new(|settings| {
            settings.is_first_run = true;
            settings.control_panel_opened = true;
        });
        h.app.send(Command::SettingsUi);
        h.until("settings", || h.app.state().ready);
        assert!(h.rig.stored().is_first_run);
        let hint = h.app.state().text("MinimizedTray.Text");
        assert!(!hint.is_empty());
        h.window.show().unwrap();
        let close = || {
            h.window
                .window()
                .dispatch_event(slint::platform::WindowEvent::CloseRequested)
        };

        let started = std::time::Instant::now();
        close();
        assert!(
            h.window.window().is_visible(),
            "the first close keeps the window"
        );
        assert_eq!(h.window.get_closing_notice(), hint);
        h.until("first run stored", || !h.rig.stored().is_first_run);
        h.until("hidden", || !h.window.window().is_visible());
        assert!(
            started.elapsed() >= std::time::Duration::from_millis(900),
            "the explanation stays for one second, not {:?}",
            started.elapsed()
        );

        // The next close needs no explanation.
        h.window.show().unwrap();
        h.window.set_notification("".into());
        close();
        assert!(!h.window.window().is_visible());
        assert_eq!(h.window.get_notification(), "");
    }

    // UI-23: unhandled UI panics are recorded in the profile's UI log folder and included in log export.
    #[test]
    fn unhandled_ui_panic_writes_to_ui_log_and_is_exported() {
        const ENV_DIR: &str = "LIVELY_UI_PANIC_TEST_DIR";
        if let Some(dir) = std::env::var_os(ENV_DIR) {
            let paths = lively_ui::profile_paths(Some(Path::new(&dir))).unwrap();
            lively_ui::install_panic_log(paths.log_dir_ui);
            panic!("ui23-deliberate-test-panic");
        }
        let temp = tempfile::tempdir().unwrap();
        let output = std::process::Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "command_integration::unhandled_ui_panic_writes_to_ui_log_and_is_exported",
            ])
            .env(ENV_DIR, temp.path())
            .output()
            .unwrap();
        assert!(
            !output.status.success(),
            "child must exit non-zero on panic"
        );

        let paths = lively_ui::profile_paths(Some(temp.path())).unwrap();
        let panic_log = paths.log_dir_ui.join("lively_ui_panic.txt");
        assert!(
            panic_log.is_file(),
            "UI panic log missing: {}",
            panic_log.display()
        );
        let text = std::fs::read_to_string(&panic_log).unwrap();
        assert!(text.contains("ui23-deliberate-test-panic"), "{text}");

        let archive = temp.path().join("ui-logs.zip");
        lively_common::logging::extract_log_files(&paths, &archive).unwrap();
        let extracted = temp.path().join("extracted");
        lively_common::archive::extract(&archive, &extracted, false).unwrap();
        let archived = std::fs::read_to_string(extracted.join("UI/lively_ui_panic.txt"))
            .expect("exported archive missing UI/lively_ui_panic.txt");
        assert_eq!(archived, text);
    }

    // UI-58, THEME-13, L10N-09, GAL-21: external links on Help and Settings > General launch their
    // exact target URIs, and the Share dialog shows Export enabled while Upload and Copy Link are
    // disabled in release builds.
    #[cfg(windows)]
    #[test]
    fn help_settings_links_and_share_dialog_controls() {
        if !in_own_process("help_settings_links_and_share_dialog_controls") {
            return;
        }
        let h = Harness::new(|_| {});
        let folder = h.rig.data.path().join("Library/wallpapers/share_me");
        crate::common::wallpaper(&folder, "Share Me");
        h.app.send(Command::SettingsUi);
        h.app.send(Command::Library {
            root: h.rig.data.path().join("Library").to_string_lossy().into(),
        });
        let opened: Arc<Mutex<Vec<String>>> = Arc::new(Mutex::new(Vec::new()));
        {
            let opened = opened.clone();
            h.app.state().url_opener_fake = Some(Arc::new(move |url| {
                opened.lock().unwrap().push(url.to_owned());
                Ok(())
            }));
        }

        // THEME-13 & L10N-09: General settings page exposes Windows accent colours and translation
        // help rows and launches their exact URIs.
        h.window.set_page("General".into());
        h.window.invoke_navigate("General".into());
        h.until("general rows", || h.window.get_settings().row_count() > 0);
        let keys: Vec<String> = h
            .window
            .get_settings()
            .iter()
            .map(|r| r.key.to_string())
            .collect();
        assert!(
            keys.iter().any(|k| k == "theme:colors"),
            "missing theme:colors row in General settings: {keys:?}"
        );
        let translate_key = "link:https://rocksdanister.github.io/lively/translation";
        assert!(
            keys.iter().any(|k| k == translate_key),
            "missing translation help link in General settings: {keys:?}"
        );
        h.window.invoke_activate("theme:colors".into());
        h.window.invoke_activate(translate_key.into());

        // UI-58: Help page links to website, docs, community/issues, source code and issue tracker.
        h.window.set_page("Help".into());
        h.window.invoke_navigate("Help".into());
        assert!(
            !include_str!("../ui/main.slint")
                .contains("https://github.com/New-President/Rustly/discussions"),
            "Help page must not link to disabled GitHub Discussions URL"
        );
        let help_urls = [
            "https://github.com/New-President/Rustly",
            "https://github.com/New-President/Rustly#readme",
            "https://github.com/New-President/Rustly/issues",
            "https://github.com/New-President/Rustly",
            "https://github.com/New-President/Rustly/issues",
        ];
        for url in help_urls {
            assert!(
                include_str!("../ui/main.slint").contains(&format!("\"link:{url}\"")),
                "no link to {url}"
            );
            h.window.invoke_activate(format!("link:{url}").into());
        }

        let mut expected = vec![
            "ms-settings:colors".to_owned(),
            "https://rocksdanister.github.io/lively/translation".to_owned(),
        ];
        expected.extend(help_urls.iter().map(|u| (*u).to_owned()));
        assert_eq!(*opened.lock().unwrap(), expected);

        // GAL-21: Share dialog shows the item with Export enabled and Upload & Copy Link disabled.
        h.window.set_page("Library".into());
        h.window.invoke_navigate("Library".into());
        h.until("tile loaded", || h.window.get_tiles().row_count() > 0);
        let tile_id = h
            .window
            .get_tiles()
            .row_data(0)
            .unwrap()
            .ids
            .row_data(0)
            .unwrap();
        h.window.invoke_action("Share".into(), tile_id);
        assert_eq!(h.window.get_page(), "Share");
        assert_eq!(h.window.get_selected_title(), "Share Me");
        assert!(!h.window.get_share_upload_enabled());
    }

    // UI-04, UI-06, UI-07, UI-08, UI-27, UI-29, UI-33, UI-57: main navigation, hidden account
    // controls, library search, Control Panel layout + Customise/Back + Close, DisplaySelector
    // geometry across Per/Span/Duplicate, and About page links.
    #[cfg(windows)]
    #[test]
    fn navigation_search_about_and_control_panel_flows() {
        if !in_own_process("navigation_search_about_and_control_panel_flows") {
            return;
        }
        let h = depth_harness();
        let alpha = h.rig.data.path().join("Library/wallpapers/alpha");
        let beta = h.rig.data.path().join("Library/wallpapers/beta");
        crate::common::wallpaper(&alpha, "Alpha Wave");
        crate::common::wallpaper(&beta, "Beta Storm");
        std::fs::write(
            alpha.join("LivelyProperties.json"),
            json!({"on": {"type": "checkbox", "text": "On", "value": true}}).to_string(),
        )
        .unwrap();
        h.rig.core().running = vec![crate::common::running(
            &alpha.to_string_lossy(),
            1,
            "display-1",
        )];
        h.app.send(Command::Running);
        h.app.send(Command::Library {
            root: h.rig.data.path().join("Library").to_string_lossy().into(),
        });
        h.until("two tiles loaded", || {
            !h.app.state().displays.is_empty()
                && h.window
                    .get_tiles()
                    .iter()
                    .map(|r| r.titles.row_count())
                    .sum::<usize>()
                    == 2
        });

        let opened: Arc<Mutex<Vec<String>>> = Arc::new(Mutex::new(Vec::new()));
        {
            let opened = opened.clone();
            h.app.state().url_opener_fake = Some(Arc::new(move |url| {
                opened.lock().unwrap().push(url.to_owned());
                Ok(())
            }));
        }

        // UI-07: account and sign-in buttons remain hidden.
        assert!(!h.window.get_gallery_login_enabled());
        assert!(!h.window.get_gallery_signed_in());
        let nav_labels: Vec<String> = h
            .window
            .get_nav_labels()
            .iter()
            .map(|s| s.to_string())
            .collect();
        assert!(
            nav_labels
                .iter()
                .all(|l| !l.to_ascii_lowercase().contains("account")
                    && !l.to_ascii_lowercase().contains("sign in")),
            "unexpected account/sign-in nav item: {nav_labels:?}"
        );

        // UI-04 & UI-06: traverse Library, Gallery, Updates, Add wallpaper, Control panel,
        // Settings (General, Performance, Wallpaper, Screensaver, System), About, Help, and Back.
        for page in [
            "Library",
            "Gallery",
            "Updates",
            "Add wallpaper",
            "Control panel",
            "General",
            "Performance",
            "Wallpaper",
            "Screensaver",
            "System",
            "About",
            "Help",
            "Library",
        ] {
            h.window.set_page(page.into());
            h.window.invoke_navigate(page.into());
            assert_eq!(h.window.get_page(), page);
            assert!(
                !h.window.invoke_current_title().is_empty(),
                "empty title on {page}"
            );
            if lively_ui::settings_controls::PAGES.contains(&page) {
                assert!(
                    h.window.get_settings().row_count() > 0,
                    "no setting rows on {page}"
                );
            }
        }

        // UI-08: Library search filters tiles and shows a non-empty search placeholder.
        assert!(!h.window.get_text().search.is_empty());
        h.window.invoke_search("Alpha".into());
        let titles = || -> Vec<String> {
            h.window
                .get_tiles()
                .iter()
                .flat_map(|r| r.titles.iter().map(|t| t.to_string()).collect::<Vec<_>>())
                .collect()
        };
        assert_eq!(titles(), vec!["Alpha Wave".to_owned()]);
        h.window.invoke_search("".into());
        assert_eq!(titles().len(), 2);

        // UI-27, UI-29, UI-33: Control Panel layout switching (Per Display / Span / Duplicate),
        // DisplaySelector geometry, Customise + Back, and Close wallpapers.
        h.window.set_page("Control panel".into());
        h.window.invoke_navigate("Control panel".into());
        h.until("running wallpaper loaded", || {
            !h.app.state().running.is_empty()
        });
        for (idx, expected_selectable) in [(0, true), (1, false), (2, false)] {
            h.window
                .invoke_edit("WallpaperArrangement".into(), idx.to_string().into());
            h.until("arrangement updated", || {
                h.window.get_arrangement_index() == idx
                    && h.window.get_screensaver_selectable() == expected_selectable
            });
            assert_eq!(h.rig.stored().wallpaper_arrangement.0, idx);
        }
        // Verify DisplaySelector placement geometry for Per, Span (joined), and Duplicate (overlapped).
        let two = [
            lively_models::Rectangle::new(0, 0, 1920, 1080),
            lively_models::Rectangle::new(1920, 0, 1920, 1080),
        ];
        let (per, _) =
            lively_ui::screensaver::placements(lively_models::WallpaperArrangement::per, &two);
        let (span, _) =
            lively_ui::screensaver::placements(lively_models::WallpaperArrangement::span, &two);
        let (dup, _) = lively_ui::screensaver::placements(
            lively_models::WallpaperArrangement::duplicate,
            &two,
        );
        assert!(per[0].x + per[0].width <= per[1].x + 0.001);
        assert!(span[0].y == span[1].y && span[1].x < span[0].x + span[0].width);
        assert!(dup[1].x > dup[0].x && dup[1].y > dup[0].y);

        // Return to Per Display, open inner Customise from Control Panel, then Back to Control Panel.
        h.window
            .invoke_edit("WallpaperArrangement".into(), "0".into());
        h.until("per display restored", || {
            h.window.get_arrangement_index() == 0
        });
        let mut active = crate::common::running(&alpha.to_string_lossy(), 1, "display-1");
        active.property_copy_path = h
            .rig
            .data
            .path()
            .join("Library/SaveData/wpdata/alpha/1/LivelyProperties.json")
            .to_string_lossy()
            .into_owned();
        h.rig.core().running = vec![active];
        h.app.send(Command::Running);
        h.until("running restored", || !h.app.state().running.is_empty());
        h.window
            .invoke_action("control-panel-customise".into(), "".into());
        h.until("customise opened from control panel", || {
            h.window.get_page() == "Customise" && h.window.get_controls().row_count() == 1
        });
        h.window.invoke_action("customise-back".into(), "".into());
        assert_eq!(h.window.get_page(), "Control panel");

        // Close wallpapers button emits CloseAll RPC.
        h.rig.core().log.clear();
        h.window.invoke_action("stop".into(), "".into());
        h.until("close all sent", || {
            h.rig.core().log.iter().any(|line| line == "close all")
        });

        // UI-57: About page exposes description and website, attribution, licence & privacy links.
        h.window.set_page("About".into());
        h.window.invoke_navigate("About".into());
        assert!(!h.window.get_text().about.is_empty());
        let about_urls = [
            "https://livelywallpaper.net",
            "https://livelywallpaper.net/attribution/",
            "https://github.com/New-President/Rustly/blob/lively-rs/LICENSE",
            "https://github.com/New-President/Rustly/blob/lively-rs/PRIVACY.md",
        ];
        for url in about_urls {
            h.window.invoke_activate(format!("link:{url}").into());
        }
        assert_eq!(
            *opened.lock().unwrap(),
            about_urls
                .iter()
                .map(|u| (*u).to_owned())
                .collect::<Vec<_>>()
        );
    }

    // UI-34, UI-35, UI-40, UI-44, UI-50, TASK-03, SET-58: settings pages persist changes, expose
    // disabled display-map opacity state, Performance wiki link, Wallpaper music exclusion,
    // Screensaver idle wait + Windows screensaver launcher, and System taskbar modes + issue link.
    #[cfg(windows)]
    #[test]
    fn settings_pages_persistence_links_and_taskbar_modes() {
        if !in_own_process("settings_pages_persistence_links_and_taskbar_modes") {
            return;
        }
        let h = Harness::new(|_| {});
        h.app.send(Command::SettingsUi);
        h.until("ready", || h.app.state().ready);

        let opened: Arc<Mutex<Vec<String>>> = Arc::new(Mutex::new(Vec::new()));
        {
            let opened = opened.clone();
            h.app.state().url_opener_fake = Some(Arc::new(move |url| {
                opened.lock().unwrap().push(url.to_owned());
                Ok(())
            }));
        }

        // UI-34 & UI-35: General page controls, disabled audio display state (0.25 opacity), and persistence.
        h.window.set_page("General".into());
        h.window.invoke_navigate("General".into());
        h.until("general rows", || h.window.get_settings().row_count() > 0);
        let row_keys = || -> Vec<String> {
            h.window
                .get_settings()
                .iter()
                .map(|r| r.key.to_string())
                .collect()
        };
        for expected in [
            "Startup",
            "SysTrayIcon",
            "UIMode",
            "ApplicationTheme",
            "Language",
            "AudioVolumeGlobal",
            "DisplayAudioOutput",
            "SelectedAudioOutputDisplay",
            "WallpaperDir",
        ] {
            assert!(
                row_keys().iter().any(|k| k == expected),
                "General missing {expected}"
            );
        }
        h.window
            .invoke_edit("DisplayAudioOutput".into(), "1".into());
        h.until("audio display disabled", || {
            h.window
                .get_settings()
                .iter()
                .find(|r| r.key == "SelectedAudioOutputDisplay")
                .is_some_and(|r| !r.enabled)
        });
        h.window
            .invoke_edit("DisplayAudioOutput".into(), "0".into());
        h.until("audio display enabled", || {
            h.window
                .get_settings()
                .iter()
                .find(|r| r.key == "SelectedAudioOutputDisplay")
                .is_some_and(|r| r.enabled)
        });
        h.window
            .invoke_edit("AudioVolumeGlobal".into(), "42".into());
        h.until("volume saved", || h.rig.stored().audio_volume_global == 42);

        // UI-40: Performance page controls and wiki link.
        h.window.set_page("Performance".into());
        h.window.invoke_navigate("Performance".into());
        for expected in [
            "BatteryPause",
            "PowerSaveModePause",
            "RemoteDesktopPause",
            "IsRestartAfterLockscreen",
            "DisplayPauseSettings",
            "ProcessMonitorAlgorithm",
            "link:https://github.com/rocksdanister/lively/wiki/Performance",
        ] {
            assert!(
                row_keys().iter().any(|k| k == expected),
                "Performance missing {expected}"
            );
        }
        h.window
            .invoke_edit("IsRestartAfterLockscreen".into(), "true".into());
        h.until("lockscreen restart saved", || {
            h.rig.stored().is_restart_after_lockscreen
        });
        h.window.invoke_activate(
            "link:https://github.com/rocksdanister/lively/wiki/Performance".into(),
        );

        // UI-44: Wallpaper page controls and music exclusion navigation.
        h.window.set_page("Wallpaper".into());
        h.window.invoke_navigate("Wallpaper".into());
        for expected in [
            "DesktopAutoWallpaper",
            "WallpaperScaling",
            "InputForward",
            "VideoPlayer",
            "VideoPlayerHwAccel",
            "VideoTargetColorSpaceMode",
            "WebBrowser",
            "VisualizerAudioDeviceId",
            "music:open",
        ] {
            assert!(
                row_keys().iter().any(|k| k == expected),
                "Wallpaper missing {expected}"
            );
        }
        h.window
            .invoke_edit("DesktopAutoWallpaper".into(), "true".into());
        h.until("desktop picture saved", || {
            h.rig.stored().desktop_auto_wallpaper
        });
        h.window.invoke_activate("music:open".into());
        assert_eq!(h.window.get_page(), "App exclusion");

        // UI-50: Screensaver page idle choices (13 values), toggles, volume, and Windows launcher.
        h.window.set_page("Screensaver".into());
        h.window.invoke_navigate("Screensaver".into());
        let idle = h
            .window
            .get_settings()
            .iter()
            .find(|r| r.key == "ScreensaverIdleDelay")
            .expect("missing ScreensaverIdleDelay");
        assert_eq!(idle.items.row_count(), 13);
        h.window
            .invoke_edit("ScreensaverLockOnResume".into(), "true".into());
        h.until("lock on resume saved", || {
            h.rig.stored().screensaver_lock_on_resume
        });
        h.window.invoke_activate("screensaver:windows".into());

        // TASK-03 & SET-58: System taskbar section on mocked Windows 10 (taskbar_supported = true).
        h.app.state().context.taskbar_supported = true;
        h.window.set_page("System".into());
        h.window.invoke_navigate("System".into());
        let taskbar = h
            .window
            .get_settings()
            .iter()
            .find(|r| r.key == "SystemTaskbarTheme")
            .expect("missing SystemTaskbarTheme on mocked Windows 10");
        assert_eq!(taskbar.index, 0, "default taskbar theme is None (0)");
        assert_eq!(taskbar.items.row_count(), 6);
        let issue_key = "link:https://github.com/rocksdanister/lively/issues/1569";
        assert!(
            row_keys().iter().any(|k| k == issue_key),
            "missing taskbar on-hold issue link"
        );
        h.window
            .invoke_edit("SystemTaskbarTheme".into(), "3".into());
        h.until("taskbar theme saved", || {
            h.rig.stored().system_taskbar_theme.0 == 3
        });
        h.window.invoke_activate(issue_key.into());

        assert_eq!(
            *opened.lock().unwrap(),
            vec![
                "https://github.com/rocksdanister/lively/wiki/Performance".to_owned(),
                "screensaver:windows".to_owned(),
                "https://github.com/rocksdanister/lively/issues/1569".to_owned(),
            ]
        );
    }

    // SET-75, THEME-01, THEME-09, THEME-12, THEME-19: theme mode persistence, custom picture
    // themes, Explorer open-folder vs hidden built-in actions, and live dynamic wallpaper events.
    #[test]
    fn theme_persistence_menu_actions_and_dynamic_events() {
        if !in_own_process("theme_persistence_menu_actions_and_dynamic_events") {
            return;
        }
        let h = depth_harness();
        let opened: Arc<Mutex<Vec<String>>> = Arc::new(Mutex::new(Vec::new()));
        let sink = opened.clone();
        h.app.state().url_opener_fake = Some(Arc::new(move |target| {
            sink.lock().unwrap().push(target.to_owned());
            Ok(())
        }));

        // THEME-01: System (0), Light (1), Dark (2) persist as ApplicationTheme and reselect.
        h.window.set_page("General".into());
        h.window.invoke_navigate("General".into());
        for (value, expected) in [
            ("2", lively_models::AppTheme::Dark),
            ("1", lively_models::AppTheme::Light),
            ("0", lively_models::AppTheme::Auto),
        ] {
            h.window
                .invoke_edit("ApplicationTheme".into(), value.into());
            h.until("theme mode saved", || {
                h.rig.stored().application_theme == expected && !h.window.get_settings_busy()
            });
            h.app.send(Command::SettingsUi);
            h.until("theme mode reloaded", || !h.window.get_settings_busy());
            let row = h
                .window
                .get_settings()
                .iter()
                .find(|r| r.key == "ApplicationTheme")
                .expect("missing ApplicationTheme");
            assert_eq!(row.index, value.parse::<i32>().unwrap());
        }

        // Built-in Default hides theme:show and theme:delete (THEME-12).
        let has_key = |key: &str| h.window.get_settings().iter().any(|r| r.key == key);
        assert!(!has_key("theme:show"));
        assert!(!has_key("theme:delete"));

        // SET-75 & THEME-09: add custom picture theme, verify persisted path + immediate background.
        let source = h.rig.data.path().join("source/theme.png");
        crate::common::picture(&source);
        h.app.send(Command::AddTheme { picture: source });
        h.until("custom theme added", || {
            h.window.get_has_background() && !h.window.get_settings_busy()
        });
        let theme_folder = h
            .rig
            .stored()
            .application_theme_background_path
            .clone()
            .expect("missing ApplicationThemeBackgroundPath");
        assert_eq!(
            h.rig.stored().application_theme_background,
            lively_models::AppThemeBackground::custom
        );

        // Reload SettingsUi (simulating restart): custom folder stays selected.
        h.app.send(Command::SettingsUi);
        h.until("custom theme reloaded", || !h.window.get_settings_busy());
        assert_eq!(
            h.rig.stored().application_theme_background_path.as_deref(),
            Some(theme_folder.as_str())
        );
        assert!(has_key("theme:show"));
        assert!(has_key("theme:delete"));

        // THEME-12: activating theme:show invokes Explorer open-folder for the user theme.
        h.window.invoke_activate("theme:show".into());
        assert_eq!(
            *opened.lock().unwrap(),
            vec![format!("folder:{theme_folder}")]
        );

        // THEME-19: Dynamic hides theme:show/theme:delete, clears background when idle, and
        // updates live when CoreEvent::Wallpapers arrives.
        h.window
            .invoke_edit("ApplicationThemeBackground".into(), "1".into());
        h.until("dynamic saved", || {
            h.rig.stored().application_theme_background
                == lively_models::AppThemeBackground::dynamic
                && !h.window.get_settings_busy()
        });
        assert!(!has_key("theme:show"));
        assert!(!has_key("theme:delete"));
        assert!(!h.window.get_has_background());

        let wall = h.rig.data.path().join("Library/wallpapers/dyn");
        crate::common::wallpaper(&wall, "Dyn");
        h.rig.core().running = vec![crate::common::running(
            &wall.to_string_lossy(),
            1,
            "display-1",
        )];
        window_events::apply(&h.app, &h.window, lively_ui::events::CoreEvent::Wallpapers);
        h.until("dynamic updates on wallpaper event", || {
            h.window.get_has_background()
        });

        // Re-reading SettingsUi on launch keeps the dynamic background applied.
        h.app.send(Command::SettingsUi);
        h.until("dynamic stays on reload", || {
            h.window.get_has_background() && !h.window.get_settings_busy()
        });
    }

    // LIB-12, LIB-15, LIB-17, LIB-20, LIB-23, LIB-30, LIB-41, LIB-44, LIB-46, LIB-47, LIB-53:
    // tile menu states, remember-screen rules, Show on disk, About details, ZIP export reveal,
    // Add Wallpaper entry points, and >10 MiB ZIP progress bar.
    #[test]
    fn library_tile_menu_show_about_export_and_import_flows() {
        if !in_own_process("library_tile_menu_show_about_export_and_import_flows") {
            return;
        }
        let h = depth_harness();
        let opened: Arc<Mutex<Vec<String>>> = Arc::new(Mutex::new(Vec::new()));
        let sink = opened.clone();
        h.app.state().url_opener_fake = Some(Arc::new(move |target| {
            sink.lock().unwrap().push(target.to_owned());
            Ok(())
        }));

        // Prepare 3 items: installed customisable file-based, external non-customisable URL, and
        // a downloading gallery tile.
        let lib_root = h.rig.data.path().join("Library");
        let file_wall = lib_root.join("wallpapers").join("file-wall");
        crate::common::wallpaper(&file_wall, "File Wall");
        std::fs::write(file_wall.join("LivelyProperties.json"), "{}").unwrap();
        let file_id = file_wall.to_string_lossy().into_owned();

        let ext_wall = lib_root.join("SaveData").join("wptmp").join("url-wall");
        std::fs::create_dir_all(&ext_wall).unwrap();
        std::fs::write(
            ext_wall.join("LivelyInfo.json"),
            r#"{"Title":"Url Wall","Desc":"Stream desc","Author":"Alice","Contact":"https://example.com","Type":3,"FileName":"https://example.com/live","IsAbsolutePath":true}"#,
        )
        .unwrap();
        h.app.send(Command::Library {
            root: lib_root.to_string_lossy().into_owned(),
        });
        h.until("two library items loaded", || {
            h.app.state().library.entries.len() == 2
        });
        let url_id = h
            .app
            .state()
            .library
            .entries
            .iter()
            .find(|e| e.title == "Url Wall")
            .unwrap()
            .id
            .clone();

        // LIB-41: customisable vs non-customisable vs downloading tile states.
        {
            let mut state = h.app.state();
            state.gallery.downloading.insert("dl-1".into());
            state
                .gallery
                .titles
                .insert("dl-1".into(), "Downloading".into());
            state
                .gallery
                .progress
                .insert("dl-1".into(), ("4/10 MB".into(), 40));
            refresh_library(&h.window, &state);
        }
        let all_tiles: Vec<(String, bool, String)> = h
            .window
            .get_tiles()
            .iter()
            .flat_map(|row| {
                (0..row.ids.row_count()).map(move |i| {
                    (
                        row.ids.row_data(i).unwrap().to_string(),
                        row.customisable.row_data(i).unwrap(),
                        row.progress.row_data(i).unwrap().to_string(),
                    )
                })
            })
            .collect();
        assert!(
            all_tiles
                .iter()
                .any(|(id, c, p)| id == &file_id && *c && p.is_empty())
        );
        assert!(
            all_tiles
                .iter()
                .any(|(id, c, p)| id == &url_id && !*c && p.is_empty())
        );
        assert!(
            all_tiles
                .iter()
                .any(|(id, _, p)| id == "gallery:dl-1" && p == "4/10 MB")
        );
        {
            let mut state = h.app.state();
            state.gallery.downloading.clear();
            state.gallery.progress.clear();
            refresh_library(&h.window, &state);
        }

        // LIB-44: Set as wallpaper with RememberSelectedScreen off vs on (two displays).
        h.window
            .invoke_edit("RememberSelectedScreen".into(), "false".into());
        h.until("remember off", || {
            !h.rig.stored().remember_selected_screen && !h.window.get_settings_busy()
        });
        h.window.set_page("Library".into());
        h.window.invoke_action("set".into(), file_id.clone().into());
        assert_eq!(h.window.get_page(), "Choose display");
        h.window.invoke_action("cancel-display".into(), "".into());

        h.window
            .invoke_edit("RememberSelectedScreen".into(), "true".into());
        h.until("remember on", || {
            h.rig.stored().remember_selected_screen && !h.window.get_settings_busy()
        });
        h.window.invoke_select_display(1);
        h.until("display-2 selected", || {
            h.rig
                .stored()
                .selected_display
                .is_some_and(|d| d.device_id.as_deref() == Some("display-2"))
        });
        h.rig.take_log();
        h.window.set_page("Library".into());
        h.window.invoke_action("set".into(), file_id.clone().into());
        h.until("applied to remembered display", || {
            h.rig
                .core()
                .log
                .iter()
                .any(|line| line.ends_with(" on display-2"))
        });

        // LIB-46: Show on disk selects the local file for file-based items, and opens the item
        // folder for URL/stream items.
        opened.lock().unwrap().clear();
        h.window
            .invoke_action("Show".into(), file_id.clone().into());
        h.window.invoke_action("Show".into(), url_id.clone().into());
        assert_eq!(
            *opened.lock().unwrap(),
            vec![
                format!("reveal:{}", file_wall.join("index.html").display()),
                format!("reveal:{url_id}"),
            ]
        );

        // LIB-47: About shows metadata + folder size for installed, and omits size for external.
        h.window
            .invoke_action("Details".into(), file_id.clone().into());
        assert_eq!(h.window.get_page(), "Details");
        assert_eq!(h.window.get_selected_title(), "File Wall");
        h.until("installed size shown", || {
            !h.window.get_details_size().is_empty()
        });
        h.window
            .invoke_action("Details".into(), url_id.clone().into());
        assert_eq!(h.window.get_selected_title(), "Url Wall");
        assert_eq!(h.window.get_details_description(), "Stream desc");
        assert_eq!(h.window.get_details_author(), "Alice");
        assert_eq!(h.window.get_details_website(), "https://example.com/");
        assert!(h.window.get_details_size().is_empty());

        // LIB-53: Export writes a valid ZIP and reveals it in Explorer.
        let export_zip = h.rig.data.path().join("exported.zip");
        let export_path = export_zip.clone();
        h.app.state().picker_fake = Some(Arc::new(move |req| match req {
            PickerRequest::Export { wallpaper, .. } => Ok(Picked::Command(Command::Export {
                wallpaper: wallpaper.clone(),
                destination: export_path.to_string_lossy().into_owned(),
            })),
            _ => Ok(Picked::Cancelled),
        }));
        opened.lock().unwrap().clear();
        h.window
            .invoke_action("export".into(), file_id.clone().into());
        h.until("export revealed", || {
            opened
                .lock()
                .unwrap()
                .iter()
                .any(|t| t == &format!("reveal:{}", export_zip.display()))
        });
        assert!(export_zip.is_file());
        let mut archive = zip::ZipArchive::new(std::fs::File::open(&export_zip).unwrap()).unwrap();
        assert!(archive.by_name("LivelyInfo.json").is_ok());
        h.app.state().picker_fake = None;

        // LIB-12 & LIB-30: file picker filters present, Create button opens Create wallpaper,
        // and AddUrl applies to the selected display.
        assert!(lively_ui::pickers::WALLPAPER_FILTERS.len() >= 5);
        h.window.set_page("Add wallpaper".into());
        h.window.invoke_action("create-wallpaper".into(), "".into());
        assert_eq!(h.window.get_page(), "Create wallpaper");

        h.rig.take_log();
        h.window.set_page("Add wallpaper".into());
        h.window
            .invoke_action("url".into(), "https://example.org/demo".into());
        h.until("url added", || {
            h.rig
                .core()
                .log
                .iter()
                .any(|line| line.ends_with(" on display-2"))
        });

        // LIB-20: importing a >10 MiB valid wallpaper ZIP shows progress bar with file name.
        let big_src = h.rig.data.path().join("big-src");
        crate::common::wallpaper(&big_src, "Big Zip");
        std::fs::write(big_src.join("payload.bin"), vec![0u8; 11 * 1024 * 1024]).unwrap();
        let big_zip = h.rig.data.path().join("big-wallpaper.zip");
        {
            let file = std::fs::File::create(&big_zip).unwrap();
            let mut zip = zip::ZipWriter::new(file);
            let opts = zip::write::SimpleFileOptions::default()
                .compression_method(zip::CompressionMethod::Stored);
            for name in ["LivelyInfo.json", "index.html", "payload.bin"] {
                zip.start_file(name, opts).unwrap();
                std::io::Write::write_all(&mut zip, &std::fs::read(big_src.join(name)).unwrap())
                    .unwrap();
            }
            zip.finish().unwrap();
        }
        assert!(std::fs::metadata(&big_zip).unwrap().len() > 10 * 1024 * 1024);
        h.window.set_page("Library".into());
        h.window.set_notification("".into());
        h.window.invoke_action(
            "import".into(),
            big_zip.to_string_lossy().into_owned().into(),
        );
        let saw_label = std::cell::Cell::new(false);
        h.until("big zip imported", || {
            if h.window.get_import_label() == "big-wallpaper.zip" {
                saw_label.set(true);
            }
            !h.window.get_import_active()
                && h.app
                    .state()
                    .library
                    .entries
                    .iter()
                    .any(|e| e.title == "Big Zip")
        });
        assert!(
            saw_label.get(),
            "expected import bar to show big-wallpaper.zip"
        );
    }

    // PKG-10, UI-54, UI-51, UI-48, UI-42, UI-43: Updates page suffixes/states/download progress,
    // Store update redirect, System > Debug RPC, visualizer audio device list, and app picker.
    #[cfg(windows)]
    #[test]
    fn updates_store_link_debug_audio_devices_and_app_picker() {
        if !in_own_process("updates_store_link_debug_audio_devices_and_app_picker") {
            return;
        }
        let h = Harness::new(|settings| {
            settings.app_version = Some("2.2.1.0".into());
            settings.control_panel_opened = true;
        });
        h.app.send(Command::SettingsUi);
        h.until("settings", || h.app.state().ready);

        // UI-54: version suffix formatting (standard, beta "(b)", Store "(Store)").
        h.window.set_page("Updates".into());
        h.window.invoke_navigate("Updates".into());
        assert_eq!(h.window.get_update_version_text(), "v2.2.1.0");

        h.app.state().context.beta_build = true;
        refresh_updates(&h.window, &h.app.state());
        assert_eq!(h.window.get_update_version_text(), "v2.2.1.0 (b)");

        h.app.state().context.beta_build = false;
        h.app.state().context.packaged = true;
        refresh_updates(&h.window, &h.app.state());
        assert_eq!(h.window.get_update_version_text(), "v2.2.1.0 (Store)");
        assert!(h.window.get_update_can_install());

        // PKG-10: packaged Store build launches Store URI instead of calling StartUpdate.
        let opened = Arc::new(Mutex::new(Vec::<String>::new()));
        let sink = opened.clone();
        h.app.state().url_opener_fake = Some(Arc::new(move |url| {
            sink.lock().unwrap().push(url.to_owned());
            Ok(())
        }));
        h.window.invoke_action("start-update".into(), "".into());
        assert_eq!(
            opened.lock().unwrap().as_slice(),
            ["ms-windows-store://pdp/?productid=9NTM2QC6QWS7"]
        );
        assert!(!h.rig.core().log.iter().any(|l| l == "start-update"));

        // UI-54: non-packaged states (uptodate, available, error), Check and Install + progress.
        h.app.state().context.packaged = false;
        apply_update_reply(
            &h.window,
            &h.app.state(),
            &lively_ipc::update::UpdateResponse {
                status: 0,
                version: "2.2.1.0".into(),
                ..Default::default()
            },
        );
        assert!(!h.window.get_update_available());
        assert!(!h.window.get_update_can_install());
        assert_eq!(
            h.window.get_update_status_text(),
            h.app.state().text("TextUpdateUptodate")
        );

        apply_update_reply(
            &h.window,
            &h.app.state(),
            &lively_ipc::update::UpdateResponse {
                status: 1,
                version: "2.3.0.0".into(),
                ..Default::default()
            },
        );
        assert!(h.window.get_update_available());
        assert!(h.window.get_update_can_install());
        assert!(h.window.get_update_status_text().contains("2.3.0.0"));

        apply_update_reply(
            &h.window,
            &h.app.state(),
            &lively_ipc::update::UpdateResponse {
                status: 4,
                ..Default::default()
            },
        );
        assert!(!h.window.get_update_available());
        assert_eq!(
            h.window.get_update_status_text(),
            h.app.state().text("TextupdateCheckFail")
        );

        h.window.invoke_action("check-update".into(), "".into());
        h.until("check-update sent", || {
            h.rig.core().log.iter().any(|l| l == "check-update")
        });
        h.rig.core().start_update_hold = true;
        h.window.invoke_action("start-update".into(), "".into());
        assert!(h.window.get_update_downloading());
        assert!(h.app.state().update_downloading);
        h.rig.core().start_update_hold = false;
        h.until("update finished", || !h.window.get_update_downloading());
        assert!(h.rig.core().log.iter().any(|l| l == "start-update"));

        // UI-51: System > Debug sends ShowDebugger RPC to core.
        h.window.set_page("System".into());
        h.window.invoke_navigate("System".into());
        h.window.invoke_activate("debug:show".into());
        h.until("show_debugger sent", || {
            h.rig.core().log.iter().any(|l| l == "show_debugger")
        });

        // UI-48: visualizer audio device list shows Default (<active>) first, then outputs.
        {
            let mut state = h.app.state();
            state.context.default_audio_device = Some("Studio DAC".into());
            state.context.audio_devices = vec![
                ("dev-1".into(), "Studio DAC".into()),
                ("dev-2".into(), "HDMI Audio".into()),
            ];
        }
        h.window.set_page("Wallpaper".into());
        h.window.invoke_navigate("Wallpaper".into());
        let audio_row = h
            .window
            .get_settings()
            .iter()
            .find(|r| r.key == "VisualizerAudioDeviceId")
            .expect("VisualizerAudioDeviceId row");
        let choices: Vec<String> = audio_row.items.iter().map(|s| s.to_string()).collect();
        assert_eq!(
            choices,
            ["Default [Studio DAC]", "Studio DAC", "HDMI Audio"]
        );

        // UI-42 & UI-43: app picker lists sorted running non-UWP apps and browses for an exe.
        h.window.invoke_activate("rules:open".into());
        h.until("rules loaded", || h.app.state().rules_ready);
        h.window.invoke_activate("apps:rules".into());
        assert_eq!(h.window.get_page(), "Choose application");
        h.until("apps loaded", || !h.window.get_apps_busy());
        let names: Vec<String> = h
            .app
            .state()
            .apps
            .iter()
            .map(|a| a.name.to_lowercase())
            .collect();
        let mut sorted = names.clone();
        sorted.sort();
        assert_eq!(names, sorted, "app picker entries must be sorted by name");

        let exe_path = PathBuf::from(r"C:\Windows\System32\notepad.exe");
        assert!(exe_path.is_file());
        let picked_exe = exe_path.clone();
        h.app.state().picker_fake = Some(Arc::new(move |req| match req {
            PickerRequest::Application => Ok(Picked::Application(picked_exe.clone())),
            _ => Ok(Picked::Cancelled),
        }));
        h.window.invoke_activate("apps:browse".into());
        h.until("browsed exe added", || {
            h.app.state().apps.iter().any(|a| {
                a.path
                    .to_string_lossy()
                    .eq_ignore_ascii_case(r"C:\Windows\System32\notepad.exe")
            })
        });
        let selected = h.window.get_app_selected() as usize;
        assert!(
            h.app.state().apps[selected]
                .path
                .to_string_lossy()
                .eq_ignore_ascii_case(r"C:\Windows\System32\notepad.exe")
        );
        h.window.invoke_activate("apps:accept".into());
        h.until("rule saved", || {
            h.app
                .state()
                .rules
                .app_rules
                .iter()
                .any(|r| r.app_name.eq_ignore_ascii_case("notepad"))
        });
    }

    // LIB-38, UI-68, PROP-31: capture lock in import preview, dialog titles/buttons,
    // and folderDropdown PNG + video shell thumbnail cache under temp\folderDropdown\<folder>.
    #[cfg(windows)]
    #[test]
    fn preview_capture_lock_dialogs_and_folder_dropdown_cache() {
        if !in_own_process("preview_capture_lock_dialogs_and_folder_dropdown_cache") {
            return;
        }
        let h = Harness::new(|settings| {
            settings.control_panel_opened = true;
            settings.is_first_run = true;
        });
        h.app.send(Command::SettingsUi);
        h.until("settings", || h.app.state().ready);

        // LIB-38: while capture is pending, Esc, Close, and Cancel are all locked out.
        h.window.show().unwrap();
        let msg = json!({
            "session": "lock-1",
            "folder": h.rig.data.path().join("new-lock"),
            "title": "Clip",
            "hwnd": 1
        });
        apply_core_command(
            &h.window,
            CoreCommand::parse(&format!("WM LIBRARY_PREVIEW {msg}")).unwrap(),
        );
        assert_eq!(h.window.get_page(), "Library preview");
        h.rig.core().ignore_decisions = true;
        h.rig.core().decisions.clear();
        h.window.invoke_preview_decision(true);
        assert!(h.window.get_preview_pending());
        // Attempt cancel, Escape, and window close while capture is active.
        h.window.invoke_preview_decision(false);
        h.window
            .window()
            .dispatch_event(slint::platform::WindowEvent::KeyPressed {
                text: slint::platform::Key::Escape.into(),
            });
        h.window
            .window()
            .dispatch_event(slint::platform::WindowEvent::CloseRequested);
        assert!(h.window.get_preview_pending());
        assert!(h.window.window().is_visible());
        assert_eq!(h.window.get_page(), "Library preview");
        assert!(
            h.rig
                .core()
                .decisions
                .iter()
                .all(|d| !d[1].contains("\"action\":\"cancel\"")),
            "cancel must be blocked during active capture"
        );
        // Core finishes capture and closes preview.
        h.rig.core().ignore_decisions = false;
        let closed = json!({"session": "lock-1", "success": true, "error": ""});
        apply_core_command(
            &h.window,
            CoreCommand::parse(&format!("WM LIBRARY_PREVIEW_CLOSED {closed}")).unwrap(),
        );
        assert!(!h.window.get_preview_pending());
        assert_eq!(h.window.get_preview_session(), "");
        assert_eq!(h.window.get_page(), "Library");

        // UI-68: upstream dialog titles and buttons across error, confirm, input, wait & tray help.
        let text = h.window.get_text();
        assert!(!text.close.is_empty());
        assert!(!text.cancel.is_empty());
        assert!(!text.save.is_empty());
        assert!(!text.delete.is_empty());
        assert!(!text.please_wait.is_empty());
        assert!(!text.project_confirm.is_empty());
        h.window.set_error_message("Boom".into());
        assert_eq!(h.window.get_error_message(), "Boom");
        h.window.set_error_message("".into());
        for (page, expected_title) in [
            ("Confirm delete", text.delete_title.as_str()),
            ("Launch options", text.launch_options.as_str()),
            ("Confirm close download", text.download_in_progress.as_str()),
            ("Library preview", text.edit_metadata.as_str()),
        ] {
            h.window.set_page(page.into());
            assert_eq!(h.window.get_page(), page);
            assert!(h.window.invoke_dialog_open());
            assert!(!expected_title.is_empty());
        }
        h.window.set_page("Library".into());
        h.window.set_release_switching(true);
        assert!(h.window.invoke_dialog_open());
        h.window.set_release_switching(false);

        // PROP-31: folderDropdown lists PNG + video; PNG decodes directly, and video shell
        // thumbnails cache under temp\folderDropdown\<wallpaper>-<hash>\<file>.png so two
        // different wallpapers on per-display folder "1" with the same filename never collide.
        let temp_dir = lively_ui::profile_paths(Some(h.rig.data.path()))
            .unwrap()
            .temp_dir;
        let wp1_dir = h
            .rig
            .data
            .path()
            .join("Library")
            .join("wallpapers")
            .join("wp-prop31-a");
        let wp1_media = wp1_dir.join("media");
        std::fs::create_dir_all(&wp1_media).unwrap();
        crate::common::wallpaper(&wp1_dir, "FolderWPA");
        let png_path = wp1_media.join("pic.png");
        image::RgbImage::from_pixel(32, 32, image::Rgb([10, 120, 220]))
            .save(&png_path)
            .unwrap();
        let mp4_path_a = wp1_media.join("clip.mp4");
        std::fs::write(&mp4_path_a, b"not-a-real-mp4-wallpaper-a").unwrap();
        let props_src_a = wp1_dir.join("LivelyProperties.json");
        std::fs::write(
            &props_src_a,
            serde_json::to_string(&json!({
                "asset": {
                    "type": "folderDropdown",
                    "text": "Asset",
                    "help": "",
                    "folder": "media",
                    "filter": "*.*",
                    "value": "pic.png"
                }
            }))
            .unwrap(),
        )
        .unwrap();
        let copy_path_a = h
            .rig
            .data
            .path()
            .join("SaveData")
            .join("wpdata")
            .join("wp-prop31-a")
            .join("1")
            .join("LivelyProperties.json");
        std::fs::create_dir_all(copy_path_a.parent().unwrap()).unwrap();
        let mut vm_a = lively_ui::CustomiseViewModel::load_at(
            wp1_dir.to_string_lossy().into_owned(),
            "display-1".into(),
            &props_src_a,
            &copy_path_a,
        )
        .unwrap();
        vm_a.refresh_folder_items().unwrap();
        assert_eq!(
            vm_a.folder_items.get("asset").unwrap(),
            &vec!["clip.mp4".to_owned(), "pic.png".to_owned()]
        );
        vm_a.refresh_previews_in(Some(&temp_dir));
        let pic_thumb = vm_a
            .folder_previews
            .get("asset")
            .expect("PNG decoded directly");
        assert_eq!((pic_thumb.width, pic_thumb.height), (32, 32));

        // Switch selection to clip.mp4 on wallpaper A (display 1).
        if let Some(lively_models::ControlModel::FolderDropdownModel(folder)) =
            vm_a.controls.get_mut("asset")
        {
            folder.value = Some("clip.mp4".into());
        }
        vm_a.refresh_previews_in(Some(&temp_dir));
        let cached_a = lively_ui::folder_dropdown_cache_path(
            &temp_dir,
            &wp1_dir.to_string_lossy(),
            &mp4_path_a,
        )
        .unwrap();
        assert!(
            vm_a.folder_previews.contains_key("asset"),
            "video shell thumbnail loaded for wallpaper A"
        );
        assert!(
            cached_a.is_file(),
            "video shell thumbnail cached at {}",
            cached_a.display()
        );

        // Second wallpaper also on per-display folder "1" with the same filename "clip.mp4".
        let wp2_dir = h
            .rig
            .data
            .path()
            .join("Library")
            .join("wallpapers")
            .join("wp-prop31-b");
        let wp2_media = wp2_dir.join("media");
        std::fs::create_dir_all(&wp2_media).unwrap();
        crate::common::wallpaper(&wp2_dir, "FolderWPB");
        let mp4_path_b = wp2_media.join("clip.mp4");
        std::fs::write(&mp4_path_b, b"not-a-real-mp4-wallpaper-b").unwrap();
        let props_src_b = wp2_dir.join("LivelyProperties.json");
        std::fs::write(
            &props_src_b,
            serde_json::to_string(&json!({
                "asset": {
                    "type": "folderDropdown",
                    "text": "Asset",
                    "help": "",
                    "folder": "media",
                    "filter": "*.*",
                    "value": "clip.mp4"
                }
            }))
            .unwrap(),
        )
        .unwrap();
        let copy_path_b = h
            .rig
            .data
            .path()
            .join("SaveData")
            .join("wpdata")
            .join("wp-prop31-b")
            .join("1")
            .join("LivelyProperties.json");
        std::fs::create_dir_all(copy_path_b.parent().unwrap()).unwrap();
        let mut vm_b = lively_ui::CustomiseViewModel::load_at(
            wp2_dir.to_string_lossy().into_owned(),
            "display-1".into(),
            &props_src_b,
            &copy_path_b,
        )
        .unwrap();
        vm_b.refresh_folder_items().unwrap();
        vm_b.refresh_previews_in(Some(&temp_dir));
        let cached_b = lively_ui::folder_dropdown_cache_path(
            &temp_dir,
            &wp2_dir.to_string_lossy(),
            &mp4_path_b,
        )
        .unwrap();
        assert_ne!(
            cached_a, cached_b,
            "two wallpapers on display 1 with clip.mp4 must not share a cache key"
        );
        assert!(
            cached_b.is_file(),
            "video shell thumbnail cached at {}",
            cached_b.display()
        );
        // Seed wallpaper A's cache with a sentinel red image and verify wallpaper B still returns its own.
        image::RgbaImage::from_pixel(16, 16, image::Rgba([255, 0, 0, 255]))
            .save(&cached_a)
            .unwrap();
        image::RgbaImage::from_pixel(16, 16, image::Rgba([0, 0, 255, 255]))
            .save(&cached_b)
            .unwrap();
        vm_a.refresh_previews_in(Some(&temp_dir));
        vm_b.refresh_previews_in(Some(&temp_dir));
        assert_eq!(
            &vm_a.folder_previews["asset"].to_rgba()[(0, 0)].0[..3],
            &[255, 0, 0]
        );
        assert_eq!(
            &vm_b.folder_previews["asset"].to_rgba()[(0, 0)].0[..3],
            &[0, 0, 255]
        );

        // PROP-31: removing and re-adding a video at the exact same path invalidates the
        // stale cached thumbnail and loads the replacement preview.
        std::fs::remove_file(&mp4_path_a).unwrap();
        std::fs::write(&mp4_path_a, b"replacement-video-content-at-same-path").unwrap();
        vm_a.refresh_previews_in(Some(&temp_dir));
        let replaced = vm_a
            .folder_previews
            .get("asset")
            .expect("replacement video preview loaded");
        assert_ne!(
            &replaced.to_rgba()[(0, 0)].0[..3],
            &[255, 0, 0],
            "stale cached sentinel thumbnail must be invalidated when source changes"
        );
        // Also verify explicit invalidation removes the cache file on delete.
        lively_ui::invalidate_folder_dropdown_cache(
            Some(&temp_dir),
            &wp1_dir.to_string_lossy(),
            &mp4_path_a,
        );
        assert!(
            !cached_a.exists(),
            "explicit cache invalidation must remove the cached thumbnail file"
        );
    }

    // GAL-10: Gallery sign-in against loopback endpoint returning access_denied shows error dialog.
    #[cfg(windows)]
    #[test]
    fn gallery_sign_in_access_denied_shows_error_dialog() {
        if !in_own_process("gallery_sign_in_access_denied_shows_error_dialog") {
            return;
        }
        let runtime = tokio::runtime::Runtime::new().unwrap();
        let server = runtime.block_on(mock_gallery::MockServer::start(
            mock_gallery::gallery_server(|r| mock_gallery::search_page(&r.target)),
        ));
        let h = Harness::new(|_| {});
        let port = free_port();
        {
            let mut state = h.app.state();
            state.gallery.config = Some(lively_gallery::GalleryConfig {
                base_url: server.url.clone(),
                callback_port: port,
                login_enabled: true,
                ..lively_gallery::GalleryConfig::upstream()
            });
            state.gallery.open_browser = Some(Arc::new(move |_| {
                std::thread::spawn(move || {
                    use std::io::{Read, Write};
                    let mut stream = std::net::TcpStream::connect(("127.0.0.1", port)).unwrap();
                    write!(
                        stream,
                        "GET /signin-oidc?error=access_denied HTTP/1.1\r\nHost: x\r\nConnection: close\r\n\r\n"
                    )
                    .unwrap();
                    let _ = stream.read_to_string(&mut String::new());
                });
            }));
        }
        h.window.set_page("Gallery".into());
        h.window.invoke_navigate("Gallery".into());
        h.app.send(Command::SettingsUi);
        h.until("settings", || h.app.state().ready);

        h.window.invoke_activate("gallery:sign-in:google".into());
        h.until("error dialog shown", || {
            !h.window.get_error_message().is_empty()
        });
        assert!(!h.window.get_gallery_signed_in());
        assert!(!h.window.get_gallery_busy());
        assert!(!h.window.get_text().close.is_empty());
        assert!(
            h.window
                .get_error_message()
                .to_lowercase()
                .contains("access_denied")
                || !h.window.get_gallery_error().is_empty()
        );
        h.window.set_error_message("".into());
        assert!(h.window.get_error_message().is_empty());
    }

    // UI-03: move and resize a real MainWindow, close through close_requested, and restore bounds on relaunch.
    #[cfg(windows)]
    #[test]
    fn ui03_window_bounds_persist_and_restore_through_main_window() {
        if !in_own_main_thread("ui03_window_bounds_persist_and_restore_through_main_window") {
            return;
        }
        let rig = crate::common::Rig::new(|_| {});
        let window = MainWindow::new().unwrap();
        let app = App {
            state: Arc::new(Mutex::new(State {
                columns: 3,
                ready: true,
                ..Default::default()
            })),
            queue: rig.worker.queue().unwrap(),
            pipe: rig.pipe.clone(),
            data_root: Some(rig.data.path().to_path_buf()),
            window: window.as_weak(),
        };
        connect(&window, &app);
        let target_pos = slint::PhysicalPosition::new(160, 110);
        let target_size = slint::PhysicalSize::new(1024, 768);
        window.window().set_position(target_pos);
        window.window().set_size(target_size);
        window.show().unwrap();

        let weak = window.as_weak();
        let app_clone = app.clone();
        let failure: Arc<Mutex<Option<String>>> = Arc::new(Mutex::new(None));
        let fail_clone = failure.clone();
        slint::Timer::single_shot(std::time::Duration::from_millis(80), move || {
            let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                let ui = weak.upgrade().unwrap();
                ui.window().set_position(target_pos);
                ui.window().set_size(target_size);
                let _ = close_requested(&app_clone);
                let _ = ui.hide();

                let saved = lively_ui::load_ui_bounds(app_clone.data_root.as_deref().unwrap())
                    .expect("ui_bounds.json must be saved on close_requested");
                assert_eq!(saved.x, target_pos.x);
                assert_eq!(saved.y, target_pos.y);
                assert_eq!(saved.width, target_size.width as i32);
                assert_eq!(saved.height, target_size.height as i32);

                let reopened = MainWindow::new().unwrap();
                restore_window_bounds(&reopened, app_clone.data_root.as_deref());
                reopened.show().unwrap();
                assert_eq!(reopened.window().position(), target_pos);
                assert_eq!(reopened.window().size(), target_size);
                let _ = reopened.hide();
            }));
            if let Err(err) = result {
                let msg = err
                    .downcast_ref::<String>()
                    .cloned()
                    .or_else(|| err.downcast_ref::<&str>().map(|s| (*s).to_owned()))
                    .unwrap_or_else(|| "panic in ui03".into());
                *fail_clone.lock().unwrap() = Some(msg);
            }
            let _ = slint::quit_event_loop();
        });
        slint::run_event_loop().unwrap();
        if let Some(msg) = failure.lock().unwrap().take() {
            panic!("{msg}");
        }
    }

    // UI-55: navigate to Updates through MainWindow, verify embedded WebView2 loads loopback
    // changelog with theme query params, disables context menu/accelerators/DevTools, blocks
    // non-user popups, and tears down when navigating away.
    #[cfg(windows)]
    #[test]
    fn ui55_updates_page_loads_embedded_changelog_and_routes_links() {
        if !in_own_main_thread("ui55_updates_page_loads_embedded_changelog_and_routes_links") {
            return;
        }
        if !lively_ui::changelog_webview::runtime_available() {
            return;
        }
        use std::io::{Read, Write};
        use std::net::TcpListener;
        use std::sync::atomic::{AtomicBool, Ordering};
        use std::time::{Duration, Instant};

        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        listener.set_nonblocking(true).unwrap();
        let port = listener.local_addr().unwrap().port();
        let requests = Arc::new(Mutex::new(Vec::<String>::new()));
        let req_clone = requests.clone();
        let stop = Arc::new(AtomicBool::new(false));
        let stop_clone = stop.clone();
        let server = std::thread::spawn(move || {
            let body = r#"[{"tag_name":"v9.8.7","published_at":"2026-12-26T00:00:00Z","body_html":"<p>news</p>"}]"#;
            while !stop_clone.load(Ordering::Relaxed) {
                match listener.accept() {
                    Ok((mut stream, _)) => {
                        // It inherits the listener's mode, and the browser also opens
                        // connections in advance that carry no request.
                        stream.set_nonblocking(false).unwrap();
                        let _ = stream.set_read_timeout(Some(Duration::from_millis(500)));
                        let mut buf = [0u8; 4096];
                        let Ok(read @ 1..) = stream.read(&mut buf) else {
                            continue;
                        };
                        let request = String::from_utf8_lossy(&buf[..read]);
                        if let Some(first) = request.lines().next() {
                            req_clone.lock().unwrap().push(first.to_owned());
                        }
                        let resp = format!(
                            "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                            body.len(),
                            body
                        );
                        let _ = stream.write_all(resp.as_bytes());
                    }
                    Err(ref e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                        std::thread::sleep(Duration::from_millis(10));
                    }
                    Err(_) => break,
                }
            }
        });

        let base_url = format!("http://127.0.0.1:{port}/changelog");
        // SAFETY: isolated single-threaded subprocess before UI navigation; no other thread reads this var.
        unsafe {
            std::env::set_var("LIVELY_CHANGELOG_URL", &base_url);
        }

        let rig = crate::common::Rig::new(|s| {
            s.application_theme = lively_models::AppTheme::Light;
        });
        let window = MainWindow::new().unwrap();
        let opened = Arc::new(Mutex::new(Vec::<String>::new()));
        let opened_clone = opened.clone();
        let app = App {
            state: Arc::new(Mutex::new(State {
                columns: 3,
                settings: lively_models::SettingsModel {
                    application_theme: lively_models::AppTheme::Light,
                    ..Default::default()
                },
                url_opener_fake: Some(Arc::new(move |u| {
                    opened_clone.lock().unwrap().push(u.to_owned());
                    Ok(())
                })),
                ..Default::default()
            })),
            queue: rig.worker.queue().unwrap(),
            pipe: rig.pipe.clone(),
            data_root: Some(rig.data.path().to_path_buf()),
            window: window.as_weak(),
        };
        connect(&window, &app);
        window.show().unwrap();

        let weak = window.as_weak();
        let app_clone = app.clone();
        let reqs = requests.clone();
        let opened_check = opened.clone();
        let failure: Arc<Mutex<Option<String>>> = Arc::new(Mutex::new(None));
        let fail_clone = failure.clone();
        let phase = Rc::new(std::cell::Cell::new(0u8));
        let started = Instant::now();
        let timer = slint::Timer::default();
        timer.start(
            slint::TimerMode::Repeated,
            Duration::from_millis(50),
            move || {
                let fail = |msg: String| {
                    *fail_clone.lock().unwrap() = Some(msg);
                    let _ = slint::quit_event_loop();
                };
                // The first start of the browser on a busy PC can take more than 10 seconds.
                if started.elapsed() > Duration::from_secs(60) {
                    fail(format!(
                        "timed out in phase {}; web view: {}; requests={:?}",
                        phase.get(),
                        CHANGELOG_VIEW.with(|slot| slot.borrow().is_some()),
                        reqs.lock().unwrap()
                    ));
                    return;
                }
                let Some(ui) = weak.upgrade() else {
                    fail("MainWindow dropped".into());
                    return;
                };
                match phase.get() {
                    0 => {
                        if native_owner(&ui) == 0 {
                            return;
                        }
                        ui.invoke_navigate("Updates".into());
                        phase.set(1);
                    }
                    1 => {
                        if CHANGELOG_RELEASES.with(|slot| slot.borrow().is_none()) {
                            return;
                        }
                        let snap = CHANGELOG_VIEW.with(|slot| {
                            slot.borrow()
                                .as_ref()
                                .and_then(|v| v.settings_snapshot().ok())
                        });
                        let Some(snap) = snap else {
                            fail("embedded changelog WebView2 missing on Updates page".into());
                            return;
                        };
                        if snap.context_menu_enabled
                            || snap.accelerator_keys_enabled
                            || snap.dev_tools_enabled
                        {
                            fail(format!("unexpected WebView2 settings: {snap:?}"));
                            return;
                        }
                        app_clone.state().settings.application_theme =
                            lively_models::AppTheme::Dark;
                        ui.invoke_navigate("Updates".into());
                        phase.set(2);
                    }
                    2 => {
                        let requests = reqs.lock().unwrap().clone();
                        if requests.len() < 2 {
                            return;
                        }
                        let version = CHANGELOG_RELEASES
                            .with(|slot| slot.borrow().as_ref().unwrap()[0].tag_name.clone());
                        if version != "v9.8.7"
                            || requests.iter().any(|r| r != "GET /changelog HTTP/1.1")
                        {
                            fail(format!("{version} from {requests:?}"));
                            return;
                        }
                        if !opened_check.lock().unwrap().is_empty() {
                            fail(format!(
                                "non-user window.open invoked opener: {:?}",
                                opened_check.lock().unwrap()
                            ));
                            return;
                        }
                        ui.invoke_navigate("Library".into());
                        let closed = CHANGELOG_VIEW.with(|slot| slot.borrow().is_none());
                        if !closed {
                            fail("leaving Updates did not close embedded changelog".into());
                            return;
                        }
                        let _ = ui.hide();
                        let _ = slint::quit_event_loop();
                    }
                    _ => {}
                }
            },
        );
        slint::run_event_loop().unwrap();
        drop(timer);
        stop.store(true, Ordering::Relaxed);
        let _ = server.join();
        if let Some(msg) = failure.lock().unwrap().take() {
            panic!("{msg}");
        }
    }

    // UI-67: start import preview through CoreCommand::LibraryPreview with UI visible and hidden;
    // verify centering, topmost toggle, and taskbar progress clearing on completion, cancel, and error.
    #[cfg(windows)]
    #[test]
    fn ui67_import_preview_centers_topmost_and_taskbar_progress_clears() {
        if !in_own_main_thread("ui67_import_preview_centers_topmost_and_taskbar_progress_clears") {
            return;
        }
        use lively_ui::preview::{Closed as LibraryPreviewClosed, Preview as LibraryPreview};
        let rig = crate::common::Rig::new(|_| {});
        let window = MainWindow::new().unwrap();
        let app = App {
            state: Arc::new(Mutex::new(State {
                columns: 3,
                ..Default::default()
            })),
            queue: rig.worker.queue().unwrap(),
            pipe: rig.pipe.clone(),
            data_root: Some(rig.data.path().to_path_buf()),
            window: window.as_weak(),
        };
        connect(&window, &app);
        window
            .window()
            .set_position(slint::PhysicalPosition::new(180, 140));
        window.window().set_size(slint::PhysicalSize::new(900, 720));
        window.show().unwrap();

        let weak = window.as_weak();
        let app_clone = app.clone();
        let failure: Arc<Mutex<Option<String>>> = Arc::new(Mutex::new(None));
        let fail_clone = failure.clone();
        let phase = Rc::new(std::cell::Cell::new(0u8));
        let started = std::time::Instant::now();
        let timer = slint::Timer::default();
        timer.start(
            slint::TimerMode::Repeated,
            std::time::Duration::from_millis(50),
            move || {
                let fail = |msg: String| {
                    *fail_clone.lock().unwrap() = Some(msg);
                    let _ = slint::quit_event_loop();
                };
                if started.elapsed() > std::time::Duration::from_secs(10) {
                    fail(format!("timed out in ui67 phase {}", phase.get()));
                    return;
                }
                let Some(ui) = weak.upgrade() else {
                    fail("MainWindow dropped".into());
                    return;
                };
                let owner = native_owner(&ui);
                if owner == 0 {
                    return;
                }
                match phase.get() {
                    0 => {
                        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                            assert!(!lively_ui::live_preview::is_window_topmost(owner));
                            let work_area =
                                lively_ui::live_preview::work_area_for_window(owner).unwrap();
                            let prev_pos = ui.window().position();
                            let prev_size = ui.window().size();
                            let expected_visible = lively_ui::live_preview::center_rect(
                                prev_size.width as i32,
                                prev_size.height as i32,
                                Some(lively_models::Rectangle::new(
                                    prev_pos.x,
                                    prev_pos.y,
                                    prev_size.width as i32,
                                    prev_size.height as i32,
                                )),
                                work_area,
                            );
                            apply_core_command(
                                &ui,
                                CoreCommand::LibraryPreview(LibraryPreview {
                                    session: "s-visible".into(),
                                    hwnd: 0,
                                    title: "Import Clip".into(),
                                    author: String::new(),
                                    description: String::new(),
                                    website: String::new(),
                                    folder: String::new(),
                                    gif_capture: false,
                                    source_folder: None,
                                    source_tree: Vec::new(),
                                }),
                            );
                            assert_eq!(ui.get_page(), "Library preview");
                            assert!(lively_ui::live_preview::is_window_topmost(owner));
                            assert_eq!(
                                ui.window().position(),
                                slint::PhysicalPosition::new(
                                    expected_visible.x,
                                    expected_visible.y,
                                )
                            );

                            preview_decision(&app_clone, true);
                            assert!(ui.get_preview_pending());
                            apply_core_command(
                                &ui,
                                CoreCommand::LibraryPreviewClosed(LibraryPreviewClosed {
                                    session: "s-visible".into(),
                                    success: true,
                                    error: String::new(),
                                }),
                            );
                            assert!(ui.get_preview_session().is_empty());
                            assert!(!ui.get_preview_pending());
                            assert!(!lively_ui::live_preview::is_window_topmost(owner));

                            ui.hide().unwrap();
                            let work_area =
                                lively_ui::live_preview::work_area_for_window(owner).unwrap();
                            let size = ui.window().size();
                            let expected = lively_ui::live_preview::center_rect(
                                size.width as i32,
                                size.height as i32,
                                None,
                                work_area,
                            );
                            apply_core_command(
                                &ui,
                                CoreCommand::LibraryPreview(LibraryPreview {
                                    session: "s-hidden".into(),
                                    hwnd: 0,
                                    title: "Hidden Import".into(),
                                    author: String::new(),
                                    description: String::new(),
                                    website: String::new(),
                                    folder: String::new(),
                                    gif_capture: false,
                                    source_folder: None,
                                    source_tree: Vec::new(),
                                }),
                            );
                            assert!(lively_ui::live_preview::is_window_topmost(owner));
                            let placed = ui.window().position();
                            assert!(
                                (placed.x - expected.x).abs() <= 40
                                    && (placed.y - expected.y).abs() <= 40,
                                "expected hidden preview near ({}, {}), got ({}, {})",
                                expected.x,
                                expected.y,
                                placed.x,
                                placed.y
                            );
                            preview_decision(&app_clone, false);
                            assert!(ui.get_preview_pending());
                            apply_core_command(
                                &ui,
                                CoreCommand::LibraryPreviewClosed(LibraryPreviewClosed {
                                    session: "s-hidden".into(),
                                    success: false,
                                    error: String::new(),
                                }),
                            );
                            assert!(!ui.get_preview_pending());
                            assert!(!lively_ui::live_preview::is_window_topmost(owner));

                            let bad_app = App {
                                pipe: format!("lively-nonexistent-pipe-{}", std::process::id()),
                                ..app_clone.clone()
                            };
                            apply_core_command(
                                &ui,
                                CoreCommand::LibraryPreview(LibraryPreview {
                                    session: "s-fail".into(),
                                    hwnd: 0,
                                    title: "Fail Import".into(),
                                    author: String::new(),
                                    description: String::new(),
                                    website: String::new(),
                                    folder: String::new(),
                                    gif_capture: false,
                                    source_folder: None,
                                    source_tree: Vec::new(),
                                }),
                            );
                            preview_decision(&bad_app, true);
                        }));
                        if let Err(err) = result {
                            let msg = err
                                .downcast_ref::<String>()
                                .cloned()
                                .or_else(|| err.downcast_ref::<&str>().map(|s| (*s).to_owned()))
                                .unwrap_or_else(|| "panic in ui67".into());
                            fail(msg);
                            return;
                        }
                        phase.set(1);
                    }
                    1 => {
                        if ui.get_preview_pending() {
                            return;
                        }
                        if ui.get_notification().is_empty() {
                            fail("expected error notification on failed preview decision".into());
                            return;
                        }
                        finish_preview(&ui);
                        if lively_ui::live_preview::is_window_topmost(owner) {
                            fail("topmost not cleared after finish_preview".into());
                            return;
                        }
                        let _ = ui.hide();
                        let _ = slint::quit_event_loop();
                    }
                    _ => {}
                }
            },
        );
        slint::run_event_loop().unwrap();
        drop(timer);
        if let Some(msg) = failure.lock().unwrap().take() {
            panic!("{msg}");
        }
    }

    #[test]
    fn prop37_tray_widget_bounds_scales_and_anchors_bottom_right() {
        let work_100 = lively_models::Rectangle::new(0, 0, 1920, 1040);
        let b100 = tray_widget_bounds(work_100, 96);
        assert_eq!(b100.width, 375);
        assert_eq!(b100.height, 780);
        assert_eq!(b100.x, 1920 - 375);
        assert_eq!(b100.y, 1040 - 780);

        let work_150 = lively_models::Rectangle::new(40, 20, 2560, 1400);
        let b150 = tray_widget_bounds(work_150, 144);
        assert_eq!(b150.width, 563);
        assert_eq!(b150.height, 1050);
        assert_eq!(b150.x, 40 + 2560 - 563);
        assert_eq!(b150.y, 20 + 1400 - 1050);

        let tiny = lively_models::Rectangle::new(0, 0, 300, 200);
        let clamped = tray_widget_bounds(tiny, 96);
        assert_eq!(clamped.width, 300);
        assert_eq!(clamped.height, 150);
        assert_eq!(clamped.x, 0);
        assert_eq!(clamped.y, 50);
    }

    #[cfg(windows)]
    #[test]
    fn wallpaper_dir_change_blocked_while_downloads_active() {
        if !in_own_process("wallpaper_dir_change_blocked_while_downloads_active") {
            return;
        }
        let h = Harness::new(|settings| settings.is_first_run = false);
        h.app.send(Command::SettingsUi);
        h.until("settings", || h.app.state().ready);

        h.app.state().update_downloading = true;
        h.window.invoke_activate("WallpaperDir:change".into());
        assert!(
            h.window
                .get_notification()
                .as_str()
                .contains("active downloads"),
            "expected active download notification, got {:?}",
            h.window.get_notification()
        );
    }

    #[cfg(windows)]
    #[test]
    fn close_with_active_download_prompts_before_first_run_and_updated_notify() {
        if !in_own_process("close_with_active_download_prompts_before_first_run_and_updated_notify")
        {
            return;
        }
        let h = Harness::new(|settings| {
            settings.is_first_run = true;
            settings.is_updated_notify = true;
        });
        h.app.send(Command::SettingsUi);
        h.until("settings", || h.app.state().ready);
        h.window.set_page("Library".into());
        h.window.show().unwrap();
        h.app.state().update_downloading = true;

        // With is_first_run = true and active download, closing must prompt first.
        h.window
            .window()
            .dispatch_event(slint::platform::WindowEvent::CloseRequested);
        assert!(h.window.window().is_visible());
        assert_eq!(h.window.get_page(), "Confirm close download");
        assert!(!h.app.state().closing);
        assert!(h.app.state().settings.is_first_run);

        // Return to Library, clear is_first_run, keep is_updated_notify = true: must still prompt.
        h.window
            .invoke_action("close-download-wait".into(), "".into());
        assert_eq!(h.window.get_page(), "Library");
        h.app.state().settings.is_first_run = false;
        h.window
            .window()
            .dispatch_event(slint::platform::WindowEvent::CloseRequested);
        assert!(h.window.window().is_visible());
        assert_eq!(h.window.get_page(), "Confirm close download");
        assert!(h.app.state().settings.is_updated_notify);
    }

    #[cfg(windows)]
    #[test]
    fn update_tile_progress_updates_single_tile_in_place() {
        if !in_own_process("update_tile_progress_updates_single_tile_in_place") {
            return;
        }
        let h = Harness::new(|settings| settings.is_first_run = false);
        let root = h.rig.data.path().join("Library").join("wallpapers");
        crate::common::wallpaper(&root.join("alpha"), "Alpha");
        crate::common::wallpaper(&root.join("beta"), "Beta");
        h.app.send(Command::SettingsUi);
        h.until("settings", || h.app.state().ready);
        h.app.send(Command::Library {
            root: h
                .rig
                .data
                .path()
                .join("Library")
                .to_string_lossy()
                .into_owned(),
        });
        h.until("tiles loaded", || h.window.get_tiles().row_count() > 0);

        let rows = h.window.get_tiles();
        let row0 = rows.row_data(0).unwrap();
        assert!(row0.ids.row_count() >= 2);
        let first_id: String = row0.ids.row_data(0).unwrap().into();
        let second_id: String = row0.ids.row_data(1).unwrap().into();

        assert!(update_tile_progress(&h.window, &second_id, "4.2/10 MB"));
        assert_eq!(row0.progress.row_data(0).unwrap().as_str(), "");
        assert_eq!(row0.progress.row_data(1).unwrap().as_str(), "4.2/10 MB");
        assert!(!update_tile_progress(&h.window, "missing-id", "1/2 MB"));
        assert_eq!(row0.ids.row_data(0).unwrap().as_str(), first_id);
    }
}
