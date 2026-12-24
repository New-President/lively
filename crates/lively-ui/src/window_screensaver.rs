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

/// The drawn display: where it is, its number, and its name, size and device as the tooltip.
pub fn display_tile(
    display: &lively_models::DisplayMonitor,
    place: saver::Placement,
) -> DisplayTile {
    DisplayTile {
        x: place.x,
        y: place.y,
        w: place.width,
        h: place.height,
        label: display.index.to_string().into(),
        tooltip: format!(
            "{} ({}x{})\n{}",
            display.display_name.as_deref().unwrap_or_default(),
            display.bounds.width,
            display.bounds.height,
            display.device_id.as_deref().unwrap_or_default()
        )
        .into(),
        primary: display.is_primary,
        ..Default::default()
    }
}

fn display_tiles(
    displays: &lively_ui::worker::DisplayPictures,
    arrangement: lively_models::WallpaperArrangement,
    chosen: usize,
) -> (Vec<DisplayTile>, f32) {
    let bounds: Vec<_> = displays.iter().map(|(display, _)| display.bounds).collect();
    let (placements, aspect) = saver::placements(arrangement, &bounds);
    let tiles = displays
        .iter()
        .zip(placements)
        .enumerate()
        .map(|(index, ((display, picture), place))| DisplayTile {
            has_picture: picture.is_some(),
            picture: picture
                .as_ref()
                .map_or_else(slint::Image::default, |picture| picture.image()),
            selected: saver::is_selected(arrangement, index, chosen),
            ..display_tile(display, place)
        })
        .collect();
    (tiles, aspect)
}

/// Change the drawn displays in place while their number stays: the focused one keeps the focus.
fn put_tiles(
    shown: &ModelRc<DisplayTile>,
    tiles: Vec<DisplayTile>,
    replace: impl FnOnce(ModelRc<DisplayTile>),
) {
    if shown.row_count() != tiles.len() {
        replace(ModelRc::new(VecModel::from(tiles)));
        return;
    }
    for (index, tile) in tiles.into_iter().enumerate() {
        shown.set_row_data(index, tile);
    }
}

/// Mark the display the user picked in the wallpaper tab at once; saving it follows.
pub fn mark_wallpaper_display(ui: &MainWindow, chosen: usize) {
    let tiles = ui.get_wallpaper_tiles();
    if !ui.get_wallpaper_selectable() || chosen >= tiles.row_count() {
        return;
    }
    for (index, mut tile) in tiles.iter().enumerate() {
        tile.selected = index == chosen;
        tiles.set_row_data(index, tile);
    }
}

/// Draw what the worker read.
pub fn show(app: &App, ui: &MainWindow, tab: lively_ui::worker::ScreensaverTab) {
    let state = app.state();
    let arrangement = saver::effective_arrangement(
        state.settings.screensaver_type,
        state.settings.wallpaper_arrangement,
        state.settings.screensaver_arragement,
    );
    let per = lively_models::WallpaperArrangement::per;
    let (tiles, aspect) = display_tiles(&tab.tiles, arrangement, selected(&state));
    ui.set_screensaver_selectable(arrangement == per && tiles.len() > 1);
    ui.set_screensaver_aspect(aspect);
    put_tiles(&ui.get_screensaver_tiles(), tiles, |model| {
        ui.set_screensaver_tiles(model)
    });
    // UI-32: the wallpaper tab follows the wallpaper arrangement and the library's display.
    let arrangement = state.settings.wallpaper_arrangement;
    let (tiles, aspect) = display_tiles(&tab.wallpapers, arrangement, state.selected_display);
    ui.set_wallpaper_selectable(arrangement == per && tiles.len() > 1);
    ui.set_wallpaper_aspect(aspect);
    put_tiles(&ui.get_wallpaper_tiles(), tiles, |model| {
        ui.set_wallpaper_tiles(model)
    });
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
        ui.set_panel_tab(1);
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
