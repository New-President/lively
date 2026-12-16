//! Package imports are staged and validated before they become library entries.
use crate::{LibraryEntry, UiError};
use std::path::Path;

pub fn import_package(
    package: &Path,
    library_root: &Path,
    culture: &str,
) -> Result<LibraryEntry, UiError> {
    let operation = || -> Result<LibraryEntry, Box<dyn std::error::Error>> {
        if !lively_common::archive::is_wallpaper_package(package)? {
            return Err("The ZIP is not a Lively wallpaper package".into());
        }
        let wallpapers = library_root.join("wallpapers");
        for ancestor in wallpapers.ancestors() {
            if ancestor.exists() {
                lively_common::file_util::reject_link(ancestor)?;
            }
        }
        std::fs::create_dir_all(&wallpapers)?;
        let staging = tempfile::Builder::new()
            .prefix(".import-")
            .tempdir_in(&wallpapers)?;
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
            paths: lively_common::CommonPaths::new(library_root, std::env::temp_dir()),
        };
        // Validate metadata/path resolution before publishing the directory.
        factory.create_from_directory(staging.path())?;
        let name = staging
            .path()
            .file_name()
            .ok_or("Staging folder has no name")?
            .to_string_lossy()
            .trim_start_matches('.')
            .to_owned();
        let destination = wallpapers.join(name);
        std::fs::rename(staging.path(), &destination)?;
        Ok(crate::library::entry(library_root, &destination, culture).map_err(|e| e.0)?)
    };
    operation().map_err(|error| UiError(error.to_string()))
}
