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
    /// The last slider position of a drag, not sent yet.
    live: Option<(String, String)>,
    thumbnails: std::collections::BTreeMap<String, lively_ui::thumbnails::Thumbnail>,
    thumbnail_generation: u64,
    hover: Option<String>,
    animation: Option<Animation>,
    /// Wallpaper waiting for the user to choose a display.
    pending: Option<String>,
    picker_open: bool,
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
    dropped: Vec<PathBuf>,
    import: Option<(
        Arc<std::sync::atomic::AtomicBool>,
        std::thread::JoinHandle<()>,
    )>,
}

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
    fn text(&self, key: &str) -> String {
        self.resources
            .as_ref()
            .map_or_else(String::new, |resources| resources.get(key).into())
    }
    fn library_root(&self) -> Option<String> {
        std::env::var("LIVELY_UI_TEST_LIBRARY")
            .ok()
            .or_else(|| self.settings.wallpaper_dir.clone())
            .filter(|root| !root.is_empty())
    }
    fn metadata_culture(&self) -> String {
        lively_ui::localization::metadata_culture(
            self.settings.language.as_deref().unwrap_or_default(),
        )
    }
    fn selected_screen(&self) -> Option<lively_ipc::display::ScreenData> {
        self.displays.get(self.selected_display).cloned()
    }
}

thread_local! {
    static LIVE_PREVIEW: std::cell::RefCell<Option<lively_ui::live_preview::LivePreview>> = const { std::cell::RefCell::new(None) };
    /// Left, top, width and height of the preview area, in logical pixels.
    static PREVIEW_AREA: std::cell::Cell<[f32; 4]> = const { std::cell::Cell::new([0.; 4]) };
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
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args = lively_ui::StartArgs::parse(std::env::args().skip(1)).map_err(|e| e.0)?;
    let window = MainWindow::new()?;
    if args.app_update {
        window.set_page("Updates".into());
    } else if args.tray_widget {
        window.set_page("Control panel".into());
    }
    let pipe = std::env::var("LIVELY_UI_TEST_PIPE").unwrap_or(lively_ipc::default_pipe_name()?);
    if let Err(error) = require_core(&pipe) {
        eprintln!("{error}");
        lively_ui::shell::message_box("Lively Wallpaper", window_events::NO_CORE);
        std::process::exit(1);
    }
    let worker = Worker::spawn(pipe.clone()).map_err(|e| e.0)?;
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
    app.send(Command::SettingsUi);
    app.send(Command::Running);
    window_events::update_status(&app);
    let events = window_events::listen(&app).map_err(|e| e.0)?;
    let weak = window.as_weak();
    std::thread::Builder::new()
        .name("lively-ui-stdin".into())
        .spawn(move || {
            // Deliberately detached: stdin can remain blocked while the user
            // closes the window. Process teardown releases the OS read handle.
            if let Err(error) = read_commands(std::io::stdin().lock(), |command| {
                weak.upgrade_in_event_loop(move |ui| apply_core_command(&ui, command))
                    .is_ok()
            }) {
                eprintln!("UI command input: {error}");
            }
        })?;
    window.run()?;
    window_library::finish_before_exit(&app);
    drop(events);
    drop(worker);
    Ok(())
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
            ui.invoke_thumbnail_range(0, columns.max(1) * 4);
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
            drop(state);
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
            ui.invoke_thumbnail_range(0, 18);
        }
    });
    let handle = app.clone();
    window.on_thumbnail_range(move |start, count| load_thumbnails(&handle, start, count));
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
                    "color" => PropertyPick::Color,
                    "eyedropper" => PropertyPick::EyeDropper,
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
    window.on_edit(move |key, input| handle.edit(&key, input.as_str()));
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
    let handle = app.clone();
    window.on_property_delete(move |name| {
        handle.send(Command::DeletePropertyFile { name: name.into() });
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
            refresh_library(ui, &state);
            window_gallery::library_changed(ui, &state);
            drop(state);
            ui.invoke_thumbnail_range(0, 18);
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
            state.running = running;
            window_events::show_running(ui, &state);
            drop(state);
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
            state.customise = Some(*vm);
            ui.set_settings(ModelRc::default());
            ui.set_page("Customise".into());
        }
        Reply::CustomiseFailed(error) => {
            let mut state = app.state();
            state.opening_customise = false;
            state.customise = None;
            ui.set_controls(ModelRc::default());
            ui.set_property_empty(false);
            ui.set_property_error(error.into());
            ui.set_settings(ModelRc::default());
            ui.set_page("Customise".into());
        }
        Reply::Thumbnails { images, warnings } => {
            let mut state = app.state();
            state.thumbnails.extend(images);
            refresh_thumbnail_images(ui, &state);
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
        Reply::Cancelled => finish_preview(ui),
        Reply::Done => ui.set_notification(app.state().text("TextCompleted").into()),
        Reply::Settings(settings) => app.state().settings = *settings,
        Reply::Update(update) => {
            ui.set_update_available(update.status == window_events::UPDATE_AVAILABLE);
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
    ui.invoke_thumbnail_range(0, 18);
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
    state.context = bundle.context;
    state.ready = true;
    ui.set_music_restart_needed(state.context.music_restart_needed);
    state.displays = state.context.displays.clone();
    ui.set_theme(state.settings.application_theme.0);
    ui.set_text(ui_model::ui_text(&bundle.resources));
    ui.set_nav_labels(ui_model::nav_labels(&bundle.resources));
    state.resources = Some(bundle.resources);
    ui.set_has_background(bundle.background.is_some());
    ui.set_background_picture(
        bundle
            .background
            .as_ref()
            .map_or_else(slint::Image::default, ui_model::image),
    );
    ui.set_update_banner(state.settings.is_updated_notify);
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
    window_screensaver::refresh(app);
    window_gallery::start(app);
    if let (true, Some(root)) = (rescan, root) {
        app.send(Command::Library { root });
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
                ui_model::setting_rows(&state.settings, page, resources, &state.context)
            }),
    );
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
                    .map_or_else(slint::Image::default, ui_model::image),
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
        AppTarget::PauseRule => {
            change_rules(app, |rules| lively_ui::app_rules::add(rules, &picked.name))
        }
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
        "theme:colors" => lively_ui::shell::open("ms-settings:colors"),
        "theme:open" => {
            launch_picker(app, PickerRequest::Theme);
            Ok(())
        }
        "theme:show" => lively_ui::shell::open(
            app.state()
                .settings
                .application_theme_background_path
                .as_deref()
                .unwrap_or_default(),
        ),
        "theme:delete" => {
            app.save(Command::DeleteTheme);
            Ok(())
        }
        "screensaver:windows" => lively_ui::shell::screensaver_settings(),
        "debug:show" => {
            app.send(Command::ShowDebugger);
            Ok(())
        }
        "debug:export" => {
            launch_picker(app, PickerRequest::Logs);
            Ok(())
        }
        "wallpapers:restart-music" => {
            app.save(Command::RestartMusicWallpapers);
            Ok(())
        }
        "WallpaperDir:change" => {
            launch_picker(app, PickerRequest::WallpaperDir);
            Ok(())
        }
        "WallpaperDir:open" => lively_ui::shell::open(
            app.state()
                .settings
                .wallpaper_dir
                .as_deref()
                .unwrap_or_default(),
        ),
        _ => match key.strip_prefix("link:") {
            Some(url) => lively_ui::shell::open(url),
            None => Ok(()),
        },
    };
    if let Err(error) = opened {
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
        |app, ui, succeeded| {
            if !succeeded {
                return;
            }
            let state = app.state();
            // The dynamic theme follows the wallpaper.
            let dynamic = state.settings.application_theme_background
                == lively_models::AppThemeBackground::dynamic;
            let first = !state.settings.control_panel_opened;
            let hint = state.text("ControlPanel.Subtitle");
            drop(state);
            if first {
                app.edit("ControlPanelOpened", "true");
                ui.set_notification(hint.into());
            } else if dynamic {
                app.send(Command::SettingsUi);
            }
        },
    );
}

fn perform(app: &App, action: &str, id: &str) {
    let Some(ui) = app.window.upgrade() else {
        return;
    };
    if window_depth::action(app, &ui, action) || window_depth::modal(&ui) {
        return;
    }
    if window_screensaver::action(app, &ui, action, id) || window_gallery::action(app, action, id) {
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
            if choose {
                state.pending = Some(id.into());
                ui.set_page("Choose display".into());
            } else {
                drop(state);
                set_wallpaper(app, id.into(), display);
            }
            return;
        }
        "set-on-display" => {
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
        "reset" => {
            // Fresh widgets, so that typed text is replaced by the default.
            ui.set_controls(ModelRc::default());
            state.customise.as_ref().map(|_| Command::ResetProperties)
        }
        "check-update" => Some(Command::CheckUpdate),
        "start-update" => Some(Command::StartUpdate),
        "whats-new" => {
            ui.set_page("Updates".into());
            ui.set_settings(ModelRc::default());
            None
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

/// `MainWindow.Window_Closed`: the first close explains the tray icon, and the
/// update notice is dismissed by closing.
fn close_requested(app: &App) -> slint::CloseRequestResponse {
    if let Some(ui) = app.window.upgrade()
        && !ui.get_preview_session().is_empty()
    {
        ui.set_preview_close_after(true);
        preview_decision(app, false);
        return slint::CloseRequestResponse::KeepWindowShown;
    }
    // As upstream, a window with an open dialog does not close (UI-18).
    if app
        .window
        .upgrade()
        .is_some_and(|ui| ui.invoke_dialog_open())
    {
        return slint::CloseRequestResponse::KeepWindowShown;
    }
    let mut state = app.state();
    if !state.ready || state.closing {
        return slint::CloseRequestResponse::HideWindow;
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
                std::time::Duration::from_secs(4),
                move || {
                    if let Some(ui) = window.upgrade() {
                        let _ = ui.hide();
                    }
                },
            );
        });
        if let Some(ui) = app.window.upgrade() {
            ui.set_notification(hint.into());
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

fn load_thumbnails(app: &App, start: i32, count: i32) {
    let (paths, generation) = {
        let mut state = app.state();
        let paths = state
            .library
            .filtered()
            .into_iter()
            .skip(start.max(0) as usize)
            .take(count.clamp(0, 24) as usize)
            .filter_map(|entry| {
                entry
                    .thumbnail
                    .as_ref()
                    .map(|path| (entry.id.clone(), path.clone()))
            })
            .collect::<Vec<_>>();
        if paths.is_empty() {
            return;
        }
        state.thumbnail_generation += 1;
        (paths, state.thumbnail_generation)
    };
    let handle = app.clone();
    let sent = app.queue.send(Command::Thumbnails(paths), move |result| {
        let window = handle.window.clone();
        let _ = window.upgrade_in_event_loop(move |ui| {
            if let Ok(Reply::Thumbnails { images, warnings }) = result {
                let mut state = handle.state();
                // A newer scroll position replaced this request.
                if state.thumbnail_generation != generation {
                    return;
                }
                state.thumbnails = images.into_iter().collect();
                refresh_thumbnail_images(&ui, &state);
                if !warnings.is_empty() {
                    ui.set_notification(warnings.join("\n").into());
                }
            }
        });
    });
    if let (Err(error), Some(ui)) = (sent, app.window.upgrade()) {
        ui.set_notification(error.0.into());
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
    set_tile_image(&ui, &animation.id, ui_model::image(&frame.image));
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
            .map_or_else(slint::Image::default, ui_model::image);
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
    if !ui.get_preview_session().is_empty() {
        preview_decision(app, false);
    } else if ui.get_page() == "Choose application" {
        ui.invoke_activate("apps:cancel".into());
    } else {
        ui.set_page("Library".into());
        ui.invoke_navigate("Library".into());
    }
}

fn preview_decision(app: &App, accept: bool) {
    let Some(ui) = app.window.upgrade() else {
        return;
    };
    if ui.get_preview_session().is_empty() || (accept && ui.get_preview_pending()) {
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
    let weak = ui.as_weak();
    let result = lively_ui::preview::decide(app.pipe.clone(), decision, move |result| {
        let _ = weak.upgrade_in_event_loop(move |ui| {
            if ui.get_preview_session() != session {
                return;
            }
            if let Err(error) = result {
                ui.set_preview_pending(false);
                ui.set_preview_close_after(false);
                ui.set_notification(error.0.into());
            }
            // ACK only confirms the decision. The core's terminal message or
            // final Create/Edit response closes the preview after cleanup.
        });
    });
    if let Err(error) = result {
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
            let _ = ui.show();
            let owner = native_owner(ui);
            if owner != 0 {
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
        }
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
    Color,
    EyeDropper,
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
    let (initial, filter, identity) = {
        let mut state = app.state();
        if state.picker_open {
            return;
        }
        let (initial, filter, identity) = match &request {
            PickerRequest::Property { name, .. } => {
                let Some(vm) = &state.customise else {
                    return;
                };
                let value = serde_json::to_value(vm.controls.get(name)).unwrap_or_default();
                (
                    value["value"].as_str().unwrap_or_default().to_owned(),
                    value["filter"].as_str().unwrap_or("*").to_owned(),
                    Some((vm.wallpaper.clone(), vm.display.clone())),
                )
            }
            PickerRequest::Application => (String::new(), "*.exe".into(), None),
            PickerRequest::Theme => (String::new(), "*.jpg|*.jpeg|*.png|*.gif".into(), None),
            _ => Default::default(),
        };
        state.picker_open = true;
        (initial, filter, identity)
    };
    let owner = native_owner(&ui);
    let dark = ui.get_theme() == 2;
    let handle = app.clone();
    let spawned = std::thread::Builder::new()
        .name("lively-ui-picker".into())
        .spawn(move || {
            use lively_ui::pickers;
            let picked = match request {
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
                    kind: PropertyPick::Color,
                } => pickers::color(owner, &initial).map(|value| {
                    value.map_or(Picked::Cancelled, |value| Picked::Color(name, value))
                }),
                PickerRequest::Property {
                    name,
                    kind: PropertyPick::EyeDropper,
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
                let mut state = handle.state();
                state.picker_open = false;
                if let Some((wallpaper, display)) = identity
                    && !state
                        .customise
                        .as_ref()
                        .is_some_and(|vm| vm.wallpaper == wallpaper && vm.display == display)
                {
                    // The customisation changed while the dialog was open.
                    ui.set_notification(state.text("TextError").into());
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
                    Ok(Picked::Command(
                        command @ (Command::AddTheme { .. } | Command::MoveWallpaperDir { .. }),
                    )) => handle.save(command),
                    Ok(Picked::Command(command)) => handle.send(command),
                    Ok(_) => {}
                    Err(error) => ui.set_notification(error.0.into()),
                }
            });
        });
    if let Err(error) = spawned {
        app.state().picker_open = false;
        ui.set_notification(error.to_string().into());
    }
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
    ui.set_tiles(ModelRc::new(VecModel::from(
        entries
            .chunks(state.columns.max(1))
            .map(|entries| TileRow {
                images: ModelRc::new(VecModel::from(
                    entries
                        .iter()
                        .map(|entry| {
                            window_gallery::tile_image(state, &entry.id)
                                .map_or_else(slint::Image::default, ui_model::image)
                        })
                        .collect::<Vec<_>>(),
                )),
                progress: ModelRc::new(VecModel::from(
                    entries
                        .iter()
                        .map(|e| window_gallery::progress(state, &e.id).into())
                        .collect::<Vec<_>>(),
                )),
                customisable: ModelRc::new(VecModel::from(
                    entries.iter().map(|e| e.customisable).collect::<Vec<_>>(),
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

fn refresh_thumbnail_images(ui: &MainWindow, state: &State) {
    for row in ui.get_tiles().iter() {
        for (index, id) in row.ids.iter().enumerate() {
            let image = state
                .thumbnails
                .get(id.as_str())
                .map_or_else(slint::Image::default, ui_model::image);
            row.images.set_row_data(index, image);
        }
    }
}

/// `#RRGGBB`, or `#AARRGGBB` with the alpha ignored; pink when unreadable.
fn swatch(value: &str) -> slint::Color {
    let digits = value.strip_prefix('#').unwrap_or_default();
    let rgb = match (digits.len(), u32::from_str_radix(digits, 16)) {
        (6 | 8, Ok(number)) => number & 0x00ff_ffff,
        _ => 0x00ff_c0cb,
    };
    slint::Color::from_argb_encoded(0xff00_0000 | rgb)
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
                    .map_or_else(slint::Image::default, ui_model::image),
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
                        CoreCommand::LibraryPreview(_) | CoreCommand::LibraryPreviewClosed(_) => {}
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
    }

    #[cfg(windows)]
    impl Harness {
        fn new(edit: impl FnOnce(&mut lively_models::SettingsModel)) -> Self {
            let (sender, events) = mpsc::channel();
            let (_unused, receiver) = mpsc::channel();
            slint::platform::set_platform(Box::new(Headless {
                window: MinimalSoftwareWindow::new(RepaintBufferType::NewBuffer),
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
            }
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
            return true;
        }
        let result = std::process::Command::new(std::env::current_exe().unwrap())
            .args(["--exact", &format!("command_integration::{name}")])
            .env("LIVELY_UI_WINDOW_PROBE", name)
            .env_remove("LIVELY_UI_TEST_LIBRARY")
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

    #[path = "../../tests/mock_gallery/mod.rs"]
    mod mock_gallery;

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
        window.invoke_action("gallery-cancel".into(), "gallery:w1".into());
        harness.until("placeholder removed", || placeholder().is_none());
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
        harness.until("installed again", || {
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
    fn depth_dialog_reports_a_missing_runtime_without_publishing() {
        if !in_own_process("depth_dialog_reports_a_missing_runtime_without_publishing") {
            return;
        }
        let h = depth_harness();
        install_depth_fixture(&h);
        h.app.state().depth.estimator = Some(|model| {
            window_depth::load_estimator_from(
                model,
                &model.with_file_name("absent-onnxruntime.dll"),
            )
        });
        open_depth(&h);
        assert!(h.window.get_depth_error().is_empty());
        h.window.invoke_action("depth-run".into(), "".into());
        h.until("runtime error", || {
            h.window
                .get_depth_error()
                .contains("ONNX Runtime not found")
        });
        assert!(!h.window.get_depth_busy());
        assert_eq!(h.window.get_page(), "Depth wallpaper");
        assert!(h.app.state().library.entries.is_empty());
        assert!(!h.rig.data.path().join("Library/wallpapers").exists());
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

    // PROP-35: the Delete button of a folder control removes the selected file, and the panel
    // shows the next file, then the previous one, then none.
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
        for name in ["a", "b", "c"] {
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
        for (expected, remaining, index) in [("c.png", 2, 1), ("a.png", 1, 0), ("", 0, -1)] {
            h.window.invoke_property_delete("image".into());
            h.until("selection moved", || row().value == expected);
            assert_eq!(std::fs::read_dir(&images).unwrap().count(), remaining);
            assert_eq!(row().items.row_count(), remaining);
            assert_eq!(row().index, index);
        }
        // Nothing is left, so no preview of a deleted file stays.
        assert_eq!(row().preview.size().width, 0);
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
        rig.core().update_status = Some(window_events::UPDATE_AVAILABLE);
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
        window.set_page("Library".into());
        window.set_notification("".into());
        for file in [&picture, &plain, &text] {
            window_library::dropped(app, file.clone());
        }
        harness.until("bulk import", || {
            !window.get_import_active() && !window.get_notification().is_empty()
        });
        assert_eq!(
            window.get_notification(),
            "plain.zip: Not Lively wallpaper file"
        );
        let titles: Vec<String> = app
            .state()
            .library
            .entries
            .iter()
            .map(|entry| entry.title.clone())
            .collect();
        assert!(titles.contains(&"photo".to_owned()), "{titles:?}");
        assert!(rig.take_log().iter().all(|line| !line.starts_with("set ")));

        // Delete asks first, then closes the wallpaper and removes the folder.
        window.invoke_action("Delete".into(), id.clone().into());
        assert_eq!(window.get_page(), "Confirm delete");
        assert!(!window.get_delete_external());
        assert!(wall.is_dir());
        window.invoke_action("confirm-delete".into(), id.clone().into());
        harness.until("deleted", || {
            !wall.exists() && window.get_page() == "Library"
        });
        assert!(rig.take_log().contains(&format!("close {id}")));

        rig.core().disconnect();
        harness.until("core gone", || {
            window.get_notification() == window_events::NO_CORE
        });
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

        // Add opens the library in choosing mode; a click chooses (SCR-28).
        window.invoke_action("screensaver-add".into(), "".into());
        assert_eq!(window.get_page(), "Library");
        assert!(window.get_screensaver_picking());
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
        harness.until("subscriptions", || !rig.core().wallpaper_events.is_empty());
        let mut running = crate::common::running(&two, 0, "display-1");
        running.thumbnail_path = format!("{two}/t.png");
        rig.core().running = vec![running];
        rig.core().wallpapers_changed();
        harness.until("running wallpaper shown", || tile(0).has_picture);
        assert!(!tile(1).has_picture);
        rig.core().running.clear();
        rig.core().wallpapers_changed();
        harness.until("running wallpaper gone", || !tile(0).has_picture);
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
                .env_remove("LIVELY_UI_TEST_LIBRARY")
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
        window.invoke_preview_edited();
        assert_eq!(window.get_preview_title().chars().count(), 100);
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
        assert_eq!(
            window.get_notification(),
            german.get("ControlPanel.Subtitle")
        );

        // The first close explains the tray icon and then hides the window.
        window.show().unwrap();
        window
            .window()
            .dispatch_event(slint::platform::WindowEvent::CloseRequested);
        assert!(window.window().is_visible());
        until("first run cleared", &|| !rig.stored().is_first_run);
        until("idle", &|| !window.get_settings_busy());
        assert_eq!(window.get_notification(), german.get("MinimizedTray.Text"));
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
}
