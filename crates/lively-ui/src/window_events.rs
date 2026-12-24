// What the core and Windows tell the window. Included by the window binary.
use super::*;
use lively_ui::events::{CoreEvent, error_text};
use slint::winit_030::{EventResult, winit::event::WindowEvent};

/// Shown when no core answers, as upstream words it.
pub const NO_CORE: &str = "Wallpaper core is not running, run Lively.exe first before opening UI.";

/// Follow the core's change streams until the returned listener is dropped.
pub fn listen(app: &App) -> Result<lively_ui::events::Listener, lively_ui::UiError> {
    let handle = app.clone();
    lively_ui::events::listen(app.pipe.clone(), move |event| {
        let app = handle.clone();
        handle
            .window
            .upgrade_in_event_loop(move |ui| apply(&app, &ui, event))
            .is_ok()
    })
}

pub fn apply(app: &App, ui: &MainWindow, event: CoreEvent) {
    let minimized = ui.window().is_minimized();
    match event {
        // While minimized nothing is read or drawn; `restored` catches up.
        CoreEvent::Wallpapers if minimized => app.state().stale_wallpapers = true,
        CoreEvent::Displays if minimized => app.state().stale_displays = true,
        CoreEvent::Wallpapers => wallpapers_changed(app),
        CoreEvent::Displays => displays_changed(app),
        CoreEvent::Update => update_status(app),
        CoreEvent::Error { category: 8, .. } => ui.set_webview_missing(true),
        CoreEvent::Error { category, message } => {
            ui.set_error_message(error_text(category, &message).into());
        }
        CoreEvent::Disconnected => ui.set_notification(NO_CORE.into()),
    }
}

fn displays_changed(app: &App) {
    app.send_then(Command::SettingsUi, |app, ui, succeeded| {
        // A display event can arrive on its own, with a new wallpaper-to-display mapping.
        if succeeded && ui.get_page() == "Control panel" {
            app.send(Command::Running);
        }
    });
}

/// Read what runs now; a dynamic theme follows it (THEME-19).
fn wallpapers_changed(app: &App) {
    app.send_then(Command::Running, |app, ui, succeeded| {
        if !succeeded {
            return;
        }
        // A wallpaper set from the tray or the command line points at the control panel too.
        let running = !app.state().running.is_empty();
        if running {
            first_wallpaper_tip(app, ui);
        }
        let dynamic = app.state().settings.application_theme_background
            == lively_models::AppThemeBackground::dynamic;
        if dynamic {
            app.send(Command::SettingsUi);
        }
    });
}

/// The badge and status of the Updates page. A core that cannot say shows none.
pub fn update_status(app: &App) {
    let handle = app.clone();
    let window = app.window.clone();
    let _ = app.queue.send(Command::UpdateStatus, move |result| {
        if let Ok(Reply::Update(update)) = result {
            let _ = window.upgrade_in_event_loop(move |ui| {
                apply_update_reply(&ui, &handle.state(), &update);
            });
        }
    });
}

fn restored(app: &App) {
    let (wallpapers, displays) = {
        let mut state = app.state();
        (
            std::mem::take(&mut state.stale_wallpapers),
            std::mem::take(&mut state.stale_displays),
        )
    };
    if displays {
        if wallpapers {
            app.send(Command::SettingsUi);
        } else {
            displays_changed(app);
        }
    }
    if wallpapers {
        wallpapers_changed(app);
    }
}

/// Dropped files, and no timers while minimized.
pub fn watch(window: &MainWindow, app: &App) {
    let handle = app.clone();
    window.window().on_winit_window_event(move |window, event| {
        if let (WindowEvent::Focused(active), Some(ui)) = (event, handle.window.upgrade()) {
            ui.set_window_active(*active);
        }
        if let Some(ui) = handle.window.upgrade() {
            match event {
                // Says that the library takes the files, while they are held over it.
                WindowEvent::HoveredFile(_) => ui.set_dropping(window_library::takes_files(&ui)),
                WindowEvent::HoveredFileCancelled | WindowEvent::DroppedFile(_) => {
                    ui.set_dropping(false);
                }
                _ => {}
            }
        }
        match event {
            WindowEvent::DroppedFile(file) => window_library::dropped(&handle, file.clone()),
            WindowEvent::Resized(size) if size.width == 0 || size.height == 0 => {
                if let Some(ui) = handle.window.upgrade() {
                    stop_animation(&handle, &ui);
                }
            }
            WindowEvent::Resized(_) | WindowEvent::Focused(true) if !window.is_minimized() => {
                restored(&handle);
            }
            _ => {}
        }
        EventResult::Propagate
    });
}

/// Whether the active wallpapers changed, for the control-panel button's hop (UI-09).
/// Matches upstream: bounces on every change (start, replace, close) except in duplicate mode
/// with two or more wallpapers, and not on the initial read or in the lite interface.
pub fn changed(state: &State, running: &[lively_ipc::desktop::GetWallpapersResponse]) -> bool {
    let same = |a: &lively_ipc::desktop::GetWallpapersResponse,
                b: &lively_ipc::desktop::GetWallpapersResponse| {
        a.lively_info_path == b.lively_info_path
            && a.screen.as_ref().map(|screen| &screen.device_id)
                == b.screen.as_ref().map(|screen| &screen.device_id)
    };
    let differs = running.len() != state.running.len()
        || running
            .iter()
            .any(|new| !state.running.iter().any(|old| same(old, new)))
        || state
            .running
            .iter()
            .any(|old| !running.iter().any(|new| same(old, new)));
    state.running_read
        && state.settings.ui_mode.0 == UI_MODE_NORMAL
        && !(state.settings.wallpaper_arrangement == lively_models::WallpaperArrangement::duplicate
            && running.len() >= 2)
        && differs
}

/// The control-panel badge and the marked tiles (UI-09, LIB-43).
pub fn show_running(ui: &MainWindow, state: &State) {
    let displays: std::collections::BTreeSet<_> = state
        .running
        .iter()
        .filter_map(|wallpaper| wallpaper.screen.as_ref())
        .map(|screen| screen.device_id.as_str())
        .collect();
    ui.set_wallpaper_count(displays.len() as i32);
    for row in ui.get_tiles().iter() {
        for (index, id) in row.ids.iter().enumerate() {
            row.active.set_row_data(index, is_active(state, &id));
            row.screens.set_row_data(index, screens(state, &id).into());
        }
    }
}

/// The numbers of the displays `id` runs on, as "1, 2"; empty when it does not run.
pub fn screens(state: &State, id: &str) -> String {
    let numbers: std::collections::BTreeSet<_> = state
        .running
        .iter()
        .filter(|wallpaper| wallpaper.lively_info_path.eq_ignore_ascii_case(id))
        .filter_map(|wallpaper| wallpaper.screen.as_ref())
        .map(|screen| screen.index)
        .collect();
    let numbers: Vec<_> = numbers.iter().map(i32::to_string).collect();
    numbers.join(", ")
}

/// Whether the grid marks `id`: it runs on the display library clicks go to.
pub fn is_active(state: &State, id: &str) -> bool {
    use lively_models::WallpaperArrangement as Arrangement;
    if id.starts_with("gallery:") {
        return window_gallery::selected(state, id);
    }
    if lively_ui::offers::folder_name(id).is_some() {
        return window_offers::chosen(state, id);
    }
    if !state.settings.remember_selected_screen {
        return false;
    }
    let same = |wallpaper: &lively_ipc::desktop::GetWallpapersResponse| {
        wallpaper.lively_info_path.eq_ignore_ascii_case(id)
    };
    if state.settings.wallpaper_arrangement == Arrangement::span {
        return state.running.first().is_some_and(same);
    }
    let selected = state.selected_screen().map(|screen| screen.device_id);
    state.running.iter().any(|wallpaper| {
        same(wallpaper)
            && wallpaper.screen.as_ref().map(|screen| &screen.device_id) == selected.as_ref()
    })
}
