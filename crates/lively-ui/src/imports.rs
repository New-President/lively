//! Package imports are staged and validated before they become library entries.
use crate::{LibraryEntry, UiError};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

type Outcome<T> = Result<T, Box<dyn std::error::Error>>;

/// The error text of a `.zip` without `LivelyInfo.json`; the window translates it.
pub const NOT_A_PACKAGE: &str = "The ZIP is not a Lively wallpaper package";

/// The folder new items go into, refusing one that is reached through a link.
fn prepare_install_folder(folder: PathBuf) -> Outcome<PathBuf> {
    for ancestor in folder.ancestors() {
        if ancestor.exists() {
            lively_common::file_util::reject_link(ancestor)?;
        }
    }
    std::fs::create_dir_all(&folder)?;
    Ok(folder)
}

fn staging(wallpapers: &Path) -> std::io::Result<tempfile::TempDir> {
    tempfile::Builder::new()
        .prefix(".import-")
        .tempdir_in(wallpapers)
}

/// Give a finished staging folder its library name.
fn publish(staging: &Path, wallpapers: &Path) -> Outcome<PathBuf> {
    let name = staging
        .file_name()
        .ok_or("Staging folder has no name")?
        .to_string_lossy()
        .trim_start_matches('.')
        .to_owned();
    let destination = wallpapers.join(name);
    std::fs::rename(staging, &destination)?;
    Ok(destination)
}

pub fn import_package(
    package: &Path,
    library_root: &Path,
    paths: &lively_common::CommonPaths,
    culture: &str,
) -> Result<LibraryEntry, UiError> {
    let operation = || -> Outcome<LibraryEntry> {
        if !lively_common::archive::is_wallpaper_package(package)? {
            return Err(NOT_A_PACKAGE.into());
        }
        let wallpapers = prepare_install_folder(library_root.join("wallpapers"))?;
        let staging = staging(&wallpapers)?;
        lively_common::archive::extract(package, staging.path(), true)?;
        let info: lively_models::LivelyInfoModel =
            lively_common::JsonStorage::load(staging.path().join("LivelyInfo.json"))?;
        if info.is_absolute_path {
            return Err("Portable packages must use relative asset paths".into());
        }
        if !lively_common::factories::is_online(info.kind) {
            let main = lively_common::archive::safe_relative_path(
                info.file_name
                    .as_deref()
                    .ok_or("Package has no main file")?,
            )?;
            if !staging.path().join(main).is_file() {
                return Err("Package main file does not exist".into());
            }
        }
        for asset in [&info.thumbnail, &info.preview].into_iter().flatten() {
            lively_common::archive::safe_relative_path(asset)?;
        }
        let factory = lively_common::factories::WallpaperLibraryFactory {
            paths: paths.clone(),
        };
        // Validate metadata/path resolution before publishing the directory.
        factory.create_from_directory(staging.path())?;
        let destination = publish(staging.path(), &wallpapers)?;
        Ok(crate::library::entry(paths, &destination, culture).map_err(|e| e.0)?)
    };
    operation().map_err(|error| UiError(error.to_string()))
}

/// Video, GIF or picture: what can be added without a preview.
fn is_media(path: &Path) -> bool {
    use lively_models::WallpaperType;
    matches!(
        lively_common::file_util::file_type(path),
        WallpaperType::video | WallpaperType::gif | WallpaperType::picture
    )
}

/// Add a media file as upstream's bulk import does: copy it into a new item with
/// a shell thumbnail and the file name as its title.
pub fn import_media(
    source: &Path,
    library_root: &Path,
    paths: &lively_common::CommonPaths,
    culture: &str,
) -> Result<LibraryEntry, UiError> {
    let operation = || -> Outcome<LibraryEntry> {
        if !is_media(source) {
            return Err("Expected a local video, GIF or picture".into());
        }
        let temporary_items = prepare_install_folder(library_root.join("SaveData/wptmp"))?;
        let staging = staging(&temporary_items)?;
        let name = source.file_name().ok_or("File has no name")?;
        let copy = staging.path().join(name);
        std::fs::copy(source, &copy)?;
        let picture = crate::shell_image::load(&copy, 512, false).map_err(|e| e.0)?;
        let thumbnail = lively_common::file_util::next_available_filename(
            &staging.path().join("thumbnail.jpg"),
        );
        image::RgbaImage::from_raw(picture.width, picture.height, picture.rgba.to_vec())
            .map(image::DynamicImage::ImageRgba8)
            .ok_or("The thumbnail has the wrong size")?
            .to_rgb8()
            .save(&thumbnail)?;
        let text = |path: &std::ffi::OsStr| path.to_string_lossy().into_owned();
        let info = lively_models::LivelyInfoModel {
            title: source.file_stem().map(text),
            kind: lively_common::file_util::file_type(source),
            file_name: Some(text(name)),
            thumbnail: thumbnail.file_name().map(text),
            preview: Some(String::new()),
            contact: Some(String::new()),
            arguments: Some(String::new()),
            ..Default::default()
        };
        lively_common::JsonStorage::store(staging.path().join("LivelyInfo.json"), &info)?;
        let destination = publish(staging.path(), &temporary_items)?;
        Ok(crate::library::entry(paths, &destination, culture).map_err(|e| e.0)?)
    };
    operation().map_err(|error| UiError(error.to_string()))
}

/// What a finished bulk import added and what it could not.
#[derive(Debug, Default)]
pub struct Imported {
    pub entries: Vec<LibraryEntry>,
    /// File and reason.
    pub failed: Vec<(PathBuf, String)>,
}

/// Import packages and media files one after the other; other files are left
/// out. `report` gets the index, the count and the file about to be read.
/// `cancel` is honoured between files.
pub fn bulk(
    files: &[PathBuf],
    library_root: &Path,
    paths: &lively_common::CommonPaths,
    culture: &str,
    cancel: &AtomicBool,
    mut report: impl FnMut(usize, usize, &Path),
) -> Imported {
    let is_package = lively_common::file_util::is_package_extension;
    let wanted: Vec<_> = files
        .iter()
        .filter(|file| is_package(file) || is_media(file))
        .collect();
    let mut result = Imported::default();
    for (index, file) in wanted.iter().enumerate() {
        if cancel.load(Ordering::Relaxed) {
            break;
        }
        report(index, wanted.len(), file);
        let imported = if is_package(file) {
            import_package(file, library_root, paths, culture)
        } else {
            import_media(file, library_root, paths, culture)
        };
        match imported {
            Ok(entry) => result.entries.push(entry),
            Err(error) => result.failed.push(((*file).clone(), error.0)),
        }
    }
    result
}
