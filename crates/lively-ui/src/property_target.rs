//! Upstream CustomiseWallpaperViewModel.CreatePropertyCopy selection rules.
use crate::UiError;
use lively_ipc::{desktop::GetWallpapersResponse, display::ScreenData};
use lively_models::WallpaperArrangement;
use std::path::{Path, PathBuf};

#[derive(Debug, PartialEq, Eq)]
pub struct PropertyTarget {
    pub copy_path: PathBuf,
    /// Empty means broadcast to all copies of this wallpaper (span/duplicate).
    pub message_display: String,
}

pub fn select_property_target(
    wallpaper: &Path,
    library_root: &Path,
    selected: &ScreenData,
    arrangement: WallpaperArrangement,
    running: &[GetWallpapersResponse],
) -> Result<PropertyTarget, UiError> {
    if ![
        WallpaperArrangement::per,
        WallpaperArrangement::span,
        WallpaperArrangement::duplicate,
    ]
    .contains(&arrangement)
    {
        return Err(UiError("Unsupported wallpaper arrangement".into()));
    }
    let matching: Vec<_> = running
        .iter()
        .filter(|item| Path::new(&item.lively_info_path) == wallpaper)
        .collect();
    if let Some(item) = matching
        .iter()
        .find(|item| {
            arrangement == WallpaperArrangement::per
                && item
                    .screen
                    .as_ref()
                    .is_some_and(|screen| screen.device_id == selected.device_id)
        })
        .or_else(|| matching.first())
    {
        if item.property_copy_path.is_empty() {
            return Err(UiError(
                "Running wallpaper does not expose a property copy".into(),
            ));
        }
        return Ok(PropertyTarget {
            copy_path: PathBuf::from(&item.property_copy_path),
            message_display: if arrangement == WallpaperArrangement::per {
                item.screen
                    .as_ref()
                    .ok_or_else(|| UiError("Running wallpaper has no display".into()))?
                    .device_id
                    .clone()
            } else {
                String::new()
            },
        });
    }
    let name = wallpaper
        .file_name()
        .ok_or_else(|| UiError("Wallpaper folder has no name".into()))?;
    let identity = if arrangement == WallpaperArrangement::per {
        if selected.device_id.is_empty() {
            return Err(UiError("Select a display before customizing".into()));
        }
        selected.index.to_string()
    } else if arrangement == WallpaperArrangement::span {
        "span".into()
    } else {
        "duplicate".into()
    };
    Ok(PropertyTarget {
        copy_path: library_root
            .join("SaveData/wpdata")
            .join(name)
            .join(identity)
            .join("LivelyProperties.json"),
        message_display: if arrangement == WallpaperArrangement::per {
            selected.device_id.clone()
        } else {
            String::new()
        },
    })
}
