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

/// PROP-37: choose which running wallpaper the standalone `--trayWidget` Customise
/// window opens. Prefer the primary display's customisable running wallpaper; if the
/// primary display has none (or its wallpaper has no properties), fall back to the
/// first running eligible wallpaper on any display.
pub fn select_tray_widget_target(
    screens: &[ScreenData],
    running: &[GetWallpapersResponse],
) -> Option<(String, ScreenData)> {
    let normalize_folder = |raw: &str| -> String {
        let path = Path::new(raw);
        if path
            .file_name()
            .is_some_and(|n| n.eq_ignore_ascii_case("LivelyInfo.json"))
        {
            path.parent().unwrap_or(path).to_string_lossy().into_owned()
        } else {
            raw.to_owned()
        }
    };
    let is_eligible = |item: &&GetWallpapersResponse| -> bool {
        if item.lively_info_path.is_empty() {
            return false;
        }
        if !item.property_copy_path.is_empty() {
            return true;
        }
        let folder = normalize_folder(&item.lively_info_path);
        Path::new(&folder).join("LivelyProperties.json").is_file()
    };
    let primary_id = screens
        .iter()
        .find(|s| s.is_primary)
        .map(|s| s.device_id.as_str());
    let chosen = running
        .iter()
        .filter(is_eligible)
        .find(|item| {
            primary_id.is_some_and(|pid| item.screen.as_ref().is_some_and(|s| s.device_id == pid))
        })
        .or_else(|| running.iter().find(is_eligible))?;
    let screen = chosen
        .screen
        .as_ref()
        .and_then(|s| screens.iter().find(|d| d.device_id == s.device_id).cloned())
        .or_else(|| {
            chosen.screen.as_ref().map(|s| ScreenData {
                device_id: s.device_id.clone(),
                device_name: s.device_name.clone(),
                display_name: s.display_name.clone(),
                h_monitor: s.h_monitor,
                index: s.index,
                is_primary: s.is_primary,
                ..Default::default()
            })
        })
        .or_else(|| screens.iter().find(|s| s.is_primary).cloned())
        .or_else(|| screens.first().cloned())?;
    Some((normalize_folder(&chosen.lively_info_path), screen))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn screen(id: &str, index: i32, is_primary: bool) -> ScreenData {
        ScreenData {
            device_id: id.into(),
            index,
            is_primary,
            ..Default::default()
        }
    }

    fn running_wp(folder: &str, screen: &ScreenData, prop_copy: &str) -> GetWallpapersResponse {
        GetWallpapersResponse {
            lively_info_path: folder.into(),
            screen: Some(lively_ipc::desktop::ScreenData {
                device_id: screen.device_id.clone(),
                index: screen.index,
                is_primary: screen.is_primary,
                ..Default::default()
            }),
            property_copy_path: prop_copy.into(),
            ..Default::default()
        }
    }

    #[test]
    // PROP-37: primary-display customisable wallpaper wins over earlier secondary wallpaper;
    // when primary is ineligible, fall back to the first eligible running wallpaper.
    fn tray_widget_selects_primary_then_first_eligible_fallback() {
        let s1 = screen("disp-primary", 1, true);
        let s2 = screen("disp-secondary", 2, false);
        let screens = vec![s1.clone(), s2.clone()];

        // Secondary appears first in running list, but primary is eligible -> primary wins.
        let running = vec![
            running_wp(
                "C:\\wp\\sec",
                &s2,
                "C:\\wpdata\\sec\\2\\LivelyProperties.json",
            ),
            running_wp(
                "C:\\wp\\pri",
                &s1,
                "C:\\wpdata\\pri\\1\\LivelyProperties.json",
            ),
        ];
        let (folder, chosen_screen) = select_tray_widget_target(&screens, &running).unwrap();
        assert_eq!(folder, "C:\\wp\\pri");
        assert_eq!(chosen_screen.device_id, "disp-primary");

        // Primary has no properties, secondary is eligible -> falls back to secondary.
        let running_fallback = vec![
            running_wp("C:\\wp\\pri-plain", &s1, ""),
            running_wp(
                "C:\\wp\\sec-props",
                &s2,
                "C:\\wpdata\\sec\\2\\LivelyProperties.json",
            ),
        ];
        let (folder, chosen_screen) =
            select_tray_widget_target(&screens, &running_fallback).unwrap();
        assert_eq!(folder, "C:\\wp\\sec-props");
        assert_eq!(chosen_screen.device_id, "disp-secondary");

        // Neither is eligible -> None.
        let running_none = vec![
            running_wp("C:\\wp\\plain1", &s1, ""),
            running_wp("C:\\wp\\plain2", &s2, ""),
        ];
        assert!(select_tray_widget_target(&screens, &running_none).is_none());
    }
}
