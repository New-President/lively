//! The control panel's screensaver tab: which wallpaper each display shows as a
//! screensaver (SCR-26..33). Pure decisions and the `ScreenSaverLayout.json` file;
//! the window and the worker call these.
//!
//! Upstream: `Lively.UI.Shared/ViewModels/ControlPanel/ScreensaverLayoutViewModel.cs`
//! and `Lively.UI.WinUI/UserControls/DisplaySelector.xaml.cs`.
use crate::UiError;
use lively_models::{
    DisplayMonitor, Rectangle, ScreenSaverLayoutModel, ScreensaverType, WallpaperArrangement,
    WallpaperLayoutModel,
};
use std::path::Path;

/// One entry per arrangement, so that each keeps its own choices (SCR-30).
pub type Layouts = Vec<ScreenSaverLayoutModel>;

/// Read `ScreenSaverLayout.json`. No file is an empty layout; a file that cannot
/// be read is an error, so that the next save does not replace it.
pub fn load(path: &Path) -> Result<Layouts, UiError> {
    if !path.is_file() {
        return Ok(Layouts::new());
    }
    lively_common::JsonStorage::load(path)
        .map_err(|error| UiError(format!("{}: {error}", path.display())))
}

pub fn store(path: &Path, layouts: &Layouts) -> Result<(), UiError> {
    lively_common::JsonStorage::store(path, layouts).map_err(|error| UiError(error.to_string()))
}

/// Adding is possible only in "different" (SCR-26).
pub fn can_add(kind: ScreensaverType) -> bool {
    kind == ScreensaverType::different
}

/// What the tab and its display picture show: the screensaver's own arrangement
/// in "different", the wallpaper's in "same" (SCR-27).
pub fn effective_arrangement(
    kind: ScreensaverType,
    wallpaper: WallpaperArrangement,
    screensaver: WallpaperArrangement,
) -> WallpaperArrangement {
    if kind == ScreensaverType::wallpaper {
        wallpaper
    } else {
        screensaver
    }
}

fn same_display(entry: &WallpaperLayoutModel, display: &DisplayMonitor) -> bool {
    entry
        .display
        .as_ref()
        .is_some_and(|saved| saved.same_device(display))
}

fn layout_of(
    layouts: &Layouts,
    arrangement: WallpaperArrangement,
) -> Option<&ScreenSaverLayoutModel> {
    layouts.iter().find(|layout| layout.layout == arrangement)
}

/// The saved wallpaper of `display` (per) or of the whole arrangement.
pub fn entry<'a>(
    layouts: &'a Layouts,
    arrangement: WallpaperArrangement,
    display: &DisplayMonitor,
) -> Option<&'a WallpaperLayoutModel> {
    let wallpapers = layout_of(layouts, arrangement)?.wallpapers.as_ref()?;
    if arrangement == WallpaperArrangement::per {
        wallpapers.iter().find(|entry| same_display(entry, display))
    } else {
        wallpapers.first()
    }
}

/// Remove is enabled only when the selection has a screensaver wallpaper in
/// "different" (SCR-29).
pub fn can_remove(
    layouts: &Layouts,
    kind: ScreensaverType,
    arrangement: WallpaperArrangement,
    selected: &DisplayMonitor,
) -> bool {
    if !can_add(kind) {
        return false;
    }
    if arrangement == WallpaperArrangement::per {
        entry(layouts, arrangement, selected).is_some()
    } else {
        layouts.iter().any(|layout| layout.layout == arrangement)
    }
}

/// Choose `folder` for the selected display (per) or the whole arrangement,
/// replacing an existing choice (SCR-28). Span and duplicate belong to the
/// primary display.
pub fn add(
    layouts: &mut Layouts,
    arrangement: WallpaperArrangement,
    selected: &DisplayMonitor,
    primary: &DisplayMonitor,
    folder: &str,
) {
    let per = arrangement == WallpaperArrangement::per;
    let display = if per { selected } else { primary };
    let chosen = || WallpaperLayoutModel {
        display: Some(display.clone()),
        lively_info_path: Some(folder.to_owned()),
        ..Default::default()
    };
    let Some(layout) = layouts
        .iter_mut()
        .find(|layout| layout.layout == arrangement)
    else {
        layouts.push(ScreenSaverLayoutModel {
            layout: arrangement,
            wallpapers: Some(vec![chosen()]),
            ..Default::default()
        });
        return;
    };
    let wallpapers = layout.wallpapers.get_or_insert_with(Vec::new);
    let existing = if per {
        wallpapers
            .iter_mut()
            .find(|entry| same_display(entry, display))
    } else {
        wallpapers.first_mut()
    };
    match existing {
        Some(entry) => entry.lively_info_path = Some(folder.to_owned()),
        None => wallpapers.push(chosen()),
    }
}

/// Delete the choice of the selected display (per) or of the arrangement (SCR-29).
pub fn remove(layouts: &mut Layouts, arrangement: WallpaperArrangement, selected: &DisplayMonitor) {
    if arrangement == WallpaperArrangement::per {
        for layout in layouts
            .iter_mut()
            .filter(|layout| layout.layout == arrangement)
        {
            if let Some(wallpapers) = layout.wallpapers.as_mut() {
                wallpapers.retain(|entry| !same_display(entry, selected));
            }
        }
    } else {
        layouts.retain(|layout| layout.layout != arrangement);
    }
}

/// What a library folder offers as a picture.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Pictures {
    /// The animated preview, when the item has one.
    pub preview: Option<String>,
    pub thumbnail: Option<String>,
}

impl Pictures {
    /// The preview clip, else the thumbnail (upstream's choice for both modes).
    pub fn best(&self) -> Option<&str> {
        self.preview
            .as_deref()
            .filter(|path| !path.is_empty())
            .or(self.thumbnail.as_deref().filter(|path| !path.is_empty()))
    }
}

/// A running wallpaper, as far as the "same" mode needs it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Running {
    pub device_id: String,
    pub pictures: Pictures,
}

/// One display of the tab with the picture it shows.
#[derive(Debug, Clone, PartialEq)]
pub struct Tile {
    pub display: DisplayMonitor,
    /// Path of the picture; `None`: the display shows nothing.
    pub picture: Option<String>,
}

/// The tiles of the tab. In "same" they follow the running wallpapers by the
/// wallpaper arrangement. In "different" they follow the saved layout, and a
/// saved wallpaper that can no longer be loaded is dropped from `layouts`
/// without an error and without saving (SCR-31, SCR-32). `load` reads the
/// pictures of a library folder.
pub fn tiles(
    layouts: &mut Layouts,
    kind: ScreensaverType,
    wallpaper_arrangement: WallpaperArrangement,
    screensaver_arrangement: WallpaperArrangement,
    displays: &[DisplayMonitor],
    running: &[Running],
    mut load: impl FnMut(&str) -> Result<Pictures, UiError>,
) -> Vec<Tile> {
    displays
        .iter()
        .map(|display| {
            let picture = if kind == ScreensaverType::wallpaper {
                let wallpaper = if wallpaper_arrangement == WallpaperArrangement::per {
                    running
                        .iter()
                        .find(|wallpaper| Some(&wallpaper.device_id) == display.device_id.as_ref())
                } else {
                    running.first()
                };
                wallpaper.and_then(|wallpaper| wallpaper.pictures.best().map(str::to_owned))
            } else {
                let folder = entry(layouts, screensaver_arrangement, display)
                    .and_then(|saved| saved.lively_info_path.clone());
                match folder.map(|folder| (load(&folder), folder)) {
                    Some((Ok(pictures), _)) => pictures.best().map(str::to_owned),
                    Some((Err(_), _)) => {
                        forget(layouts, screensaver_arrangement, display);
                        None
                    }
                    None => None,
                }
            };
            Tile {
                display: display.clone(),
                picture,
            }
        })
        .collect()
}

/// The in-memory removal of a wallpaper that failed to load.
fn forget(layouts: &mut Layouts, arrangement: WallpaperArrangement, display: &DisplayMonitor) {
    remove(layouts, arrangement, display);
}

/// A display rectangle as fractions of the picture's bounding box, so that the
/// window can scale it to any size.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Placement {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

/// Where each display is drawn, and the width / height of the whole picture
/// (`DisplaySelector.UpdateCanvas`). Per screen follows the real positions; span
/// shows half overlapping sample screens side by side, duplicate shows them
/// stacked diagonally. One display is always drawn as it is.
pub fn placements(
    arrangement: WallpaperArrangement,
    bounds: &[Rectangle],
) -> (Vec<Placement>, f32) {
    if bounds.is_empty() {
        return (Vec::new(), 1.0);
    }
    const SAMPLE_WIDTH: i32 = 1920;
    const SAMPLE_HEIGHT: i32 = 1080;
    let arrangement = if bounds.len() > 1 {
        arrangement
    } else {
        WallpaperArrangement::per
    };
    let rectangles: Vec<Rectangle> = (0..bounds.len() as i32)
        .map(|index| match arrangement {
            WallpaperArrangement::span => {
                Rectangle::new(SAMPLE_WIDTH / 2 * index, 0, SAMPLE_WIDTH, SAMPLE_HEIGHT)
            }
            WallpaperArrangement::duplicate => {
                Rectangle::new(150 * index, 150 * index, SAMPLE_WIDTH, SAMPLE_HEIGHT)
            }
            _ => bounds[index as usize],
        })
        .collect();
    let left = rectangles.iter().map(|r| r.x).min().unwrap_or(0);
    let top = rectangles.iter().map(|r| r.y).min().unwrap_or(0);
    let right = rectangles.iter().map(|r| r.x + r.width).max().unwrap_or(1);
    let bottom = rectangles.iter().map(|r| r.y + r.height).max().unwrap_or(1);
    let width = (right - left).max(1) as f32;
    let height = (bottom - top).max(1) as f32;
    let placements = rectangles
        .iter()
        .map(|r| Placement {
            x: (r.x - left) as f32 / width,
            y: (r.y - top) as f32 / height,
            width: r.width as f32 / width,
            height: r.height as f32 / height,
        })
        .collect();
    (placements, width / height)
}

/// Whether the tile of `index` is drawn selected: all of them unless the
/// arrangement is per screen (`UpdateDisplaySelection`).
pub fn is_selected(arrangement: WallpaperArrangement, index: usize, selected: usize) -> bool {
    arrangement != WallpaperArrangement::per || index == selected
}

/// What the user did in the tab.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Action {
    /// Read and show the layout.
    Show,
    /// Choose the library folder for the selection (SCR-28).
    Add(String),
    /// Delete the selection's choice (SCR-29).
    Remove,
}

#[derive(Debug, Clone)]
pub struct Request {
    pub action: Action,
    pub kind: ScreensaverType,
    pub wallpaper_arrangement: WallpaperArrangement,
    pub screensaver_arrangement: WallpaperArrangement,
    pub displays: Vec<DisplayMonitor>,
    /// Index into `displays`.
    pub selected: usize,
    pub running: Vec<Running>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct View {
    pub tiles: Vec<Tile>,
    /// The wallpaper tab: what runs on each display now.
    pub wallpapers: Vec<Tile>,
    /// Whether the Remove button is enabled.
    pub can_remove: bool,
    /// The layout file could not be read; the tab shows it as empty and refuses
    /// to change it.
    pub warning: Option<String>,
}

/// Run `request` against the layout file of `paths` and describe the tab. A
/// change is stored before it is shown. A wallpaper that cannot be loaded is
/// left out of the view and stays in the file (SCR-31).
pub fn apply(paths: &lively_common::CommonPaths, request: &Request) -> Result<View, UiError> {
    let file = &paths.screensaver_layout_path;
    let (mut layouts, warning) = match load(file) {
        Ok(layouts) => (layouts, None),
        Err(error) if request.action == Action::Show => (Layouts::new(), Some(error.0)),
        Err(error) => return Err(error),
    };
    let selected = request.displays.get(request.selected);
    let primary = request
        .displays
        .iter()
        .find(|display| display.is_primary)
        .or(request.displays.first());
    let arrangement = request.screensaver_arrangement;
    match (&request.action, selected, primary) {
        (Action::Add(folder), Some(selected), Some(primary)) => {
            if !can_add(request.kind) {
                return Err(UiError(
                    "A screensaver wallpaper can only be chosen in custom mode".into(),
                ));
            }
            add(&mut layouts, arrangement, selected, primary, folder);
            store(file, &layouts)?;
        }
        (Action::Remove, Some(selected), _)
            if can_remove(&layouts, request.kind, arrangement, selected) =>
        {
            remove(&mut layouts, arrangement, selected);
            store(file, &layouts)?;
        }
        _ => {}
    }
    let factory = lively_common::factories::WallpaperLibraryFactory {
        paths: paths.clone(),
    };
    let wallpapers = tiles(
        &mut layouts,
        ScreensaverType::wallpaper,
        request.wallpaper_arrangement,
        arrangement,
        &request.displays,
        &request.running,
        |_| Ok(Pictures::default()),
    );
    // Dropped entries are not stored: reading the folders again is not a change.
    let tiles = tiles(
        &mut layouts,
        request.kind,
        request.wallpaper_arrangement,
        arrangement,
        &request.displays,
        &request.running,
        |folder| {
            factory
                .create_from_directory(Path::new(folder))
                .map(|model| Pictures {
                    preview: model.preview_clip_path,
                    thumbnail: model.thumbnail_path,
                })
                .map_err(|error| UiError(error.to_string()))
        },
    );
    let can_remove =
        selected.is_some_and(|selected| can_remove(&layouts, request.kind, arrangement, selected));
    Ok(View {
        tiles,
        wallpapers,
        can_remove,
        warning,
    })
}

/// A display as the core reports it, in the form `ScreenSaverLayout.json` stores.
pub fn monitor(screen: &lively_ipc::display::ScreenData) -> DisplayMonitor {
    let rectangle = |rectangle: &Option<lively_ipc::display::Rectangle>| {
        rectangle
            .as_ref()
            .map(|r| Rectangle::new(r.x, r.y, r.width, r.height))
            .unwrap_or_default()
    };
    DisplayMonitor {
        device_id: Some(screen.device_id.clone()),
        device_name: Some(screen.device_name.clone()),
        display_name: Some(screen.display_name.clone()),
        index: screen.index,
        is_primary: screen.is_primary,
        h_monitor: lively_models::IntPtr {
            value: i64::from(screen.h_monitor),
            ..Default::default()
        },
        bounds: rectangle(&screen.bounds),
        working_area: rectangle(&screen.working_area),
        ..Default::default()
    }
}
