//! The library folder: what the tiles, the context menu and About show, and
//! deleting an item.
use crate::{LibraryEntry, UiError};
use lively_common::{
    CommonPaths, factories::WallpaperLibraryFactory, file_util::Listing, localization,
};
use std::path::{Path, PathBuf};

fn factory(paths: &CommonPaths) -> WallpaperLibraryFactory {
    WallpaperLibraryFactory {
        paths: paths.clone(),
    }
}

/// One item, with title, description and author in `culture` when the
/// wallpaper ships a translation. The stored file is not changed.
pub fn entry(paths: &CommonPaths, folder: &Path, culture: &str) -> Result<LibraryEntry, UiError> {
    let fail = |error: lively_common::Error| UiError(error.to_string());
    let files = Listing::new(folder);
    let model = factory(paths)
        .create_from_listing(folder, &files)
        .map_err(fail)?;
    let info = model.lively_info.clone().unwrap_or_default();
    let translations = folder.join("LivelyInfo.loc.json");
    let translated = if files.is_file(&translations) {
        localization::load_localized_info(&translations, culture)
            .map_err(fail)?
            .unwrap_or_default()
    } else {
        Default::default()
    };
    let pick = |translated: Option<String>, stored: Option<String>| {
        translated.or(stored).unwrap_or_default()
    };
    Ok(LibraryEntry {
        id: folder.to_string_lossy().into_owned(),
        title: pick(translated.title, model.title),
        author: pick(translated.author, model.author),
        description: pick(translated.desc, model.desc),
        tags: info.tags.unwrap_or_default(),
        thumbnail: model.thumbnail_path,
        preview: model.preview_clip_path,
        kind: info.kind.0,
        website: info.contact.unwrap_or_default(),
        file: model.file_path.unwrap_or_default(),
        customisable: model.lively_property_path.is_some(),
        external: info.is_absolute_path,
        gallery_id: info.id.unwrap_or_default(),
        offer: None,
    })
}

/// The two folders upstream reads below `base`, or `base` itself when it holds
/// neither.
pub fn sources(base: &Path) -> Vec<PathBuf> {
    let sources = vec![base.join("wallpapers"), base.join("SaveData/wptmp")];
    if sources.iter().any(|path| path.exists()) {
        sources
    } else {
        vec![base.to_path_buf()]
    }
}

/// The folder of the library, or `None` while the settings name none.
pub fn root(settings: &lively_models::SettingsModel) -> Option<String> {
    std::env::var("LIVELY_UI_TEST_LIBRARY")
        .ok()
        .or_else(|| settings.wallpaper_dir.clone())
        .filter(|root| !root.is_empty())
}

/// Every readable item, and what was skipped with the reason.
pub fn scan(
    base: &Path,
    paths: &CommonPaths,
    culture: &str,
) -> Result<(Vec<LibraryEntry>, Vec<String>), UiError> {
    let mut entries = Vec::new();
    let mut skipped = Vec::new();
    for source in sources(base).iter().filter(|source| source.exists()) {
        let folders = match std::fs::read_dir(source) {
            Ok(folders) => folders,
            Err(error) => {
                skipped.push(format!("{}: {error}", source.display()));
                continue;
            }
        };
        for folder in folders {
            let folder = match folder {
                Ok(folder) => folder,
                Err(error) => {
                    skipped.push(format!("{}: {error}", source.display()));
                    continue;
                }
            };
            let kind = folder.file_type();
            let folder = folder.path();
            // Only a link must be followed to know what it is.
            if !kind.is_ok_and(|kind| kind.is_dir() || kind.is_symlink() && folder.is_dir()) {
                continue;
            }
            match entry(paths, &folder, culture) {
                Ok(item) => entries.push(item),
                Err(error) => skipped.push(format!("{}: {}", folder.display(), error.0)),
            }
        }
    }
    Ok((entries, skipped))
}

/// Bytes used by the files below `folder`; links are not followed.
pub fn folder_size(folder: &Path) -> u64 {
    let Ok(entries) = std::fs::read_dir(folder) else {
        return 0;
    };
    entries
        .filter_map(Result::ok)
        .map(|entry| match entry.metadata() {
            Ok(meta) if meta.is_dir() => folder_size(&entry.path()),
            Ok(meta) if meta.is_file() => meta.len(),
            _ => 0,
        })
        .sum()
}

/// `folder` must be an item of the library at `base`: a real folder directly in
/// `wallpapers` or `SaveData/wptmp` that has a `LivelyInfo.json`.
pub fn item_folder(base: &Path, folder: &Path) -> Result<PathBuf, UiError> {
    let fail = |error: std::io::Error| UiError(error.to_string());
    lively_common::file_util::reject_link(folder).map_err(|e| UiError(e.to_string()))?;
    let target = std::fs::canonicalize(folder).map_err(fail)?;
    let inside = sources(base).iter().any(|source| {
        std::fs::canonicalize(source).is_ok_and(|source| target.parent() == Some(source.as_path()))
    });
    if !inside || !target.join("LivelyInfo.json").is_file() {
        return Err(UiError("The wallpaper is outside the library".into()));
    }
    Ok(target)
}

/// Remove an item and its saved properties. The files of an external item stay
/// where they are. A player that just closed can still hold a file, so the
/// removal is retried.
pub fn delete(base: &Path, folder: &Path) -> Result<(), UiError> {
    let target = item_folder(base, folder)?;
    let name = target
        .file_name()
        .ok_or_else(|| UiError("The wallpaper folder has no name".into()))?
        .to_owned();
    remove_directory(&target, 250)?;
    let properties = base.join("SaveData/wpdata").join(name);
    if properties.is_dir()
        && let Err(error) = remove_directory(&properties, 100)
    {
        eprintln!("Could not remove saved wallpaper properties: {}", error.0);
    }
    Ok(())
}

fn remove_directory(path: &Path, retry_delay_ms: u64) -> Result<(), UiError> {
    let mut attempt = 0;
    while let Err(error) = std::fs::remove_dir_all(path) {
        if error.kind() == std::io::ErrorKind::NotFound && !path.exists() {
            return Ok(());
        }
        attempt += 1;
        if attempt == 4 {
            return Err(UiError(error.to_string()));
        }
        std::thread::sleep(std::time::Duration::from_millis(retry_delay_ms * attempt));
    }
    Ok(())
}

/// What "Open file location" selects: the wallpaper file, or the item folder
/// for links and streams.
pub fn reveal_target(entry: &LibraryEntry) -> PathBuf {
    if Path::new(&entry.file).is_file() {
        PathBuf::from(&entry.file)
    } else {
        PathBuf::from(&entry.id)
    }
}
