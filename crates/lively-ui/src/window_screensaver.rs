// The control panel's screensaver tab: the display picture, add and remove, and
// choosing a library item (SCR-26..33). Included by the window binary.
use super::*;
use lively_ui::screensaver as saver;

/// The page that holds the tab.
const PAGE: &str = "Control panel";

fn running(state: &State) -> Vec<saver::Running> {
    state
        .running
        .iter()
        .filter_map(|wallpaper| {
            Some(saver::Running {
                device_id: wallpaper.screen.as_ref()?.device_id.clone(),
                pictures: saver::Pictures {
                    preview: Some(wallpaper.preview_path.clone()),
                    thumbnail: Some(wallpaper.thumbnail_path.clone()),
                },
            })
        })
        .collect()
}

/// The selected display of the tab: what the user clicked, else the display
/// of the library (upstream starts with `SelectedDisplay`).
fn selected(state: &State) -> usize {
    state
        .screensaver_selected
        .unwrap_or(state.selected_display)
        .min(state.displays.len().saturating_sub(1))
}

fn request(state: &State, action: saver::Action) -> saver::Request {
    saver::Request {
        action,
        kind: state.settings.screensaver_type,
        wallpaper_arrangement: state.settings.wallpaper_arrangement,
        screensaver_arrangement: state.settings.screensaver_arragement,
        displays: state.displays.iter().map(saver::monitor).collect(),
        selected: selected(state),
        running: running(state),
    }
}

/// Read the layout again and draw it. Nothing is read while another page or
/// the minimized window is shown, so the tab costs nothing then.
pub fn refresh(app: &App) {
    let Some(ui) = app.window.upgrade() else {
        return;
    };
    if ui.get_page() != PAGE || ui.window().is_minimized() {
        return;
    }
    send(app, saver::Action::Show);
}

fn send(app: &App, action: saver::Action) {
    let command = {
        let state = app.state();
        if !state.ready {
            return;
        }
        Command::ScreensaverTab(Box::new(request(&state, action)))
    };
    app.send(command);
}

/// Draw what the worker read.
pub fn show(app: &App, ui: &MainWindow, tab: lively_ui::worker::ScreensaverTab) {
    let state = app.state();
    let arrangement = saver::effective_arrangement(
        state.settings.screensaver_type,
        state.settings.wallpaper_arrangement,
        state.settings.screensaver_arragement,
    );
    let chosen = selected(&state);
    let bounds: Vec<_> = tab
        .tiles
        .iter()
        .map(|(display, _)| display.bounds)
        .collect();
    let (placements, aspect) = saver::placements(arrangement, &bounds);
    let tiles: Vec<DisplayTile> = tab
        .tiles
        .iter()
        .zip(placements)
        .enumerate()
        .map(|(index, ((display, picture), place))| DisplayTile {
            x: place.x,
            y: place.y,
            w: place.width,
            h: place.height,
            label: display.index.to_string().into(),
            has_picture: picture.is_some(),
            picture: picture
                .as_ref()
                .map_or_else(slint::Image::default, ui_model::image),
            selected: saver::is_selected(arrangement, index, chosen),
        })
        .collect();
    ui.set_screensaver_selectable(
        arrangement == lively_models::WallpaperArrangement::per && tiles.len() > 1,
    );
    ui.set_screensaver_aspect(aspect);
    ui.set_screensaver_tiles(ModelRc::new(VecModel::from(tiles)));
    ui.set_screensaver_can_remove(tab.can_remove);
    if !tab.warnings.is_empty() {
        ui.set_notification(tab.warnings.join("\n").into());
    }
}

/// The tab's buttons and the library's choosing mode. `true`: handled.
pub fn action(app: &App, ui: &MainWindow, action: &str, id: &str) -> bool {
    let picking = app.state().screensaver_picking;
    match action {
        "screensaver-select" => {
            if let Ok(index) = id.parse::<usize>() {
                let changed = {
                    let mut state = app.state();
                    let changed =
                        index < state.displays.len() && state.screensaver_selected != Some(index);
                    if changed {
                        state.screensaver_selected = Some(index);
                    }
                    changed
                };
                if changed {
                    send(app, saver::Action::Show);
                }
            }
        }
        "screensaver-add" => {
            let mut state = app.state();
            // No library, nothing to choose (upstream returns at once).
            if !saver::can_add(state.settings.screensaver_type) || state.library.entries.is_empty()
            {
                return true;
            }
            state.screensaver_picking = true;
            drop(state);
            ui.set_screensaver_picking(true);
            ui.set_page("Library".into());
        }
        "screensaver-remove" => send(app, saver::Action::Remove),
        "screensaver-cancel" => stop_picking(app, ui),
        // The library's own click chooses while the mode is on.
        "set" if picking => {
            stop_picking(app, ui);
            ui.set_page(PAGE.into());
            send(app, saver::Action::Add(id.to_owned()));
        }
        // UI-14: suppress normal library item actions while picking a screensaver.
        "Details" | "Preview" | "Customise" | "Show" | "Share" | "Delete" | "Edit" if picking => {}
        _ => return false,
    }
    true
}

/// Leave the choosing mode, going back to the tab.
pub fn stop_picking(app: &App, ui: &MainWindow) {
    app.state().screensaver_picking = false;
    ui.set_screensaver_picking(false);
    if ui.get_page() == "Library" {
        ui.set_page(PAGE.into());
        refresh(app);
    }
}

/// Another page than the library ends the choosing mode.
pub fn navigated(app: &App, ui: &MainWindow, page: &str) {
    if page != "Library" && app.state().screensaver_picking {
        app.state().screensaver_picking = false;
        ui.set_screensaver_picking(false);
    }
    if page == PAGE {
        refresh(app);
    }
}
