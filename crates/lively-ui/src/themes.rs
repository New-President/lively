//! Window background themes: `AppThemeViewModel.cs`, `AppThemeFactory.cs` and
//! `MainViewModel.SetAppTheme`.
use crate::UiError;
use lively_models::{AppThemeBackground, SettingsModel, ThemeModel, ThemeType};
use std::path::{Path, PathBuf};

const METADATA: &str = "theme.json";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Theme {
    pub directory: PathBuf,
    pub name: String,
    pub description: String,
    /// The picture to draw; `None` for shader themes, which have no background.
    pub picture: Option<PathBuf>,
}

fn error(e: impl std::fmt::Display) -> UiError {
    UiError(e.to_string())
}

pub fn load(directory: &Path) -> Result<Theme, UiError> {
    let model: ThemeModel =
        lively_common::JsonStorage::load(directory.join(METADATA)).map_err(error)?;
    let picture = match (&model.file, model.kind) {
        (Some(file), ThemeType::picture) => {
            Some(directory.join(lively_common::archive::safe_relative_path(file).map_err(error)?))
        }
        _ => None,
    };
    Ok(Theme {
        directory: directory.to_path_buf(),
        name: model.name.unwrap_or_default(),
        description: model.description.unwrap_or_default(),
        picture,
    })
}

/// User themes, oldest folder first. Unreadable folders are skipped.
pub fn list(themes: &Path) -> Vec<Theme> {
    let Ok(entries) = std::fs::read_dir(themes) else {
        return Vec::new();
    };
    let mut folders: Vec<_> = entries
        .filter_map(Result::ok)
        .filter_map(|entry| {
            let metadata = entry.metadata().ok()?;
            metadata
                .is_dir()
                .then(|| (metadata.modified().ok(), entry.path()))
        })
        .collect();
    folders.sort();
    folders
        .into_iter()
        .filter_map(|(_, path)| load(&path).ok())
        .collect()
}

/// Copy a picture into a new theme folder and describe it in `theme.json`.
pub fn create(themes: &Path, picture: &Path) -> Result<Theme, UiError> {
    let extension = picture
        .extension()
        .unwrap_or_default()
        .to_string_lossy()
        .to_ascii_lowercase();
    if !["jpg", "jpeg", "png", "gif"].contains(&extension.as_str()) {
        return Err(UiError("Theme pictures must be JPEG, PNG or GIF".into()));
    }
    let name = picture
        .file_name()
        .ok_or_else(|| UiError("Picture has no file name".into()))?;
    let text = name.to_string_lossy().into_owned();
    std::fs::create_dir_all(themes).map_err(error)?;
    // Removed again by Drop unless every step succeeds.
    let folder = tempfile::Builder::new()
        .prefix("")
        .rand_bytes(11)
        .tempdir_in(themes)
        .map_err(error)?;
    lively_common::file_util::copy_new(picture, &folder.path().join(name)).map_err(error)?;
    let model = ThemeModel {
        name: Some(text.clone()),
        description: Some(String::new()),
        file: Some(text.clone()),
        preview: Some(text),
        kind: ThemeType::picture,
        ..Default::default()
    };
    lively_common::JsonStorage::store(folder.path().join(METADATA), &model).map_err(error)?;
    load(&folder.keep())
}

/// Remove one user theme. Only a direct child of the theme folder qualifies.
pub fn delete(themes: &Path, directory: &Path) -> Result<(), UiError> {
    if directory.parent() != Some(themes) || !directory.join(METADATA).is_file() {
        return Err(UiError("Not a user theme folder".into()));
    }
    lively_common::file_util::reject_link(directory).map_err(error)?;
    std::fs::remove_dir_all(directory).map_err(error)
}

/// Index in the list "Default, Dynamic, user themes".
pub fn selected(settings: &SettingsModel, themes: &[Theme]) -> usize {
    match settings.application_theme_background {
        AppThemeBackground::dynamic => 1,
        AppThemeBackground::custom => themes
            .iter()
            .position(|theme| {
                Some(theme.directory.to_string_lossy().as_ref())
                    == settings.application_theme_background_path.as_deref()
            })
            .map_or(0, |index| index + 2),
        _ => 0,
    }
}

pub fn select(settings: &mut SettingsModel, index: usize, themes: &[Theme]) {
    let (kind, path) = match index.checked_sub(2).and_then(|i| themes.get(i)) {
        Some(theme) => (
            AppThemeBackground::custom,
            theme.directory.to_string_lossy().into_owned(),
        ),
        None if index == 1 => (AppThemeBackground::dynamic, String::new()),
        None => (AppThemeBackground::default_mica, String::new()),
    };
    settings.application_theme_background = kind;
    settings.application_theme_background_path = Some(path);
}

/// Where the dynamic background comes from for the primary display's wallpaper.
#[derive(Debug, PartialEq, Eq)]
pub enum Dynamic {
    Picture(Option<PathBuf>),
    /// No `lively_theme` folder: a screenshot, cached under the wallpaper's name.
    Screenshot(PathBuf),
}

pub fn dynamic(wallpaper: &Path, cache: &Path) -> Dynamic {
    let own = wallpaper.join("lively_theme");
    if own.is_dir() {
        return Dynamic::Picture(load(&own).ok().and_then(|theme| theme.picture));
    }
    let mut name = wallpaper.file_name().unwrap_or_default().to_owned();
    name.push(".jpg");
    let file = cache.join(name);
    if file.is_file() {
        Dynamic::Picture(Some(file))
    } else {
        Dynamic::Screenshot(file)
    }
}
