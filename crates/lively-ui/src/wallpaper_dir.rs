//! Changing `WallpaperDir`: `SettingsGeneralViewModel.WallpaperDirectoryChange`.
//!
//! The old folder is never modified until the core has stored the new path, so a
//! copy that fails part way leaves the library exactly as it was.
use crate::UiError;
use std::path::{Path, PathBuf};

/// The parts of the library root that upstream carries to a new folder.
pub const PARTS: [&str; 3] = ["wallpapers", "SaveData/wptmp", "SaveData/wpdata"];

fn error(e: impl std::fmt::Display) -> UiError {
    UiError(e.to_string())
}

/// Windows paths compare without case; `canonicalize` also resolves `.`, `..`,
/// short names and junctions for the part that exists.
fn comparable(path: &Path) -> Result<PathBuf, UiError> {
    let absolute = std::path::absolute(path).map_err(error)?;
    let mut existing = absolute.as_path();
    let mut missing = Vec::new();
    while !existing.exists() {
        missing.push(existing.file_name().unwrap_or_default().to_owned());
        existing = existing
            .parent()
            .ok_or_else(|| UiError(format!("Invalid folder: {}", path.display())))?;
    }
    let mut result = existing.canonicalize().map_err(error)?;
    result.extend(missing.into_iter().rev());
    Ok(PathBuf::from(result.to_string_lossy().to_lowercase()))
}

/// The folder to move to, or `None` when it is already the library.
pub fn destination(current: &Path, chosen: &Path) -> Result<Option<PathBuf>, UiError> {
    if !chosen.is_absolute() {
        return Err(UiError("The wallpaper folder must be a full path".into()));
    }
    let mut chosen = chosen.to_path_buf();
    // Picking `wallpapers` itself means its parent, which also holds SaveData.
    if let Some(parent) = chosen.parent()
        && parent.join("wallpapers").is_dir()
        && parent.join("SaveData/wpdata").is_dir()
    {
        chosen = parent.to_path_buf();
    }
    let (old, new) = (comparable(current)?, comparable(&chosen)?);
    if old == new {
        return Ok(None);
    }
    // Upstream would copy a folder into itself here, or delete the new copy.
    let nested = PARTS.iter().any(|part| {
        let part = old.join(part.to_lowercase());
        new.starts_with(&part) || part.starts_with(&new)
    });
    if nested {
        return Err(UiError(
            "The new folder overlaps the current wallpaper folder".into(),
        ));
    }
    Ok(Some(chosen))
}

/// What a move created in the destination, so that a failure can be undone.
#[derive(Debug)]
pub struct Prepared {
    created: Vec<PathBuf>,
    pub moved: bool,
}

impl Prepared {
    /// Remove only what [`prepare`] itself created.
    pub fn undo(&self) {
        for path in self.created.iter().rev() {
            if path.is_dir() {
                let _ = std::fs::remove_dir_all(path);
            } else {
                let _ = std::fs::remove_file(path);
            }
        }
    }
}

/// Create the library folders in `destination` and, if asked, copy the library.
/// Existing files are never overwritten.
pub fn prepare(
    current: &Path,
    destination: &Path,
    move_existing: bool,
) -> Result<Prepared, UiError> {
    let mut prepared = Prepared {
        created: Vec::new(),
        moved: move_existing,
    };
    let result = (|| {
        for part in PARTS {
            let target = destination.join(part);
            // Remember the outermost folder that did not exist before.
            if let Some(first_new) = target
                .ancestors()
                .take_while(|path| !path.exists())
                .last()
                .map(Path::to_path_buf)
            {
                prepared.created.push(first_new);
            }
            std::fs::create_dir_all(&target).map_err(error)?;
        }
        if !move_existing {
            return Ok(());
        }
        for part in PARTS {
            let source = current.join(part);
            if !source.exists() {
                continue;
            }
            let target = destination.join(part);
            // A folder that was already there may hold someone's files: copy
            // entry by entry so the undo list names only new entries.
            for entry in std::fs::read_dir(&source).map_err(error)? {
                let entry = entry.map_err(error)?;
                let from = entry.path();
                let to = target.join(entry.file_name());
                lively_common::file_util::reject_link(&from).map_err(error)?;
                if to.exists() {
                    return Err(UiError(format!("Already exists: {}", to.display())));
                }
                if from.is_dir() {
                    prepared.created.push(to.clone());
                    lively_common::file_util::directory_copy(&from, &to, true).map_err(error)?;
                } else {
                    prepared.created.push(to.clone());
                    lively_common::file_util::copy_new(&from, &to).map_err(error)?;
                }
            }
        }
        Ok(())
    })();
    match result {
        Ok(()) => Ok(prepared),
        Err(failure) => {
            prepared.undo();
            Err(failure)
        }
    }
}

/// Delete the old copies after the new path is stored. The root itself stays:
/// it may hold files that are not Lively's. Returns what could not be removed.
pub fn remove_old(current: &Path) -> Vec<String> {
    PARTS
        .iter()
        .filter_map(|part| {
            let path = current.join(part);
            lively_common::file_util::delete_directory_with_retry(
                &path,
                std::time::Duration::from_millis(0),
                std::time::Duration::from_millis(1000),
            )
            .err()
            .map(|e| format!("{}: {e}", path.display()))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    // LIB-55: picking a folder sitting beside `wallpapers` and `SaveData` uses the parent;
    // picking the current folder itself returns None (just rescan).
    fn destination_resolves_parent_and_current_folder() {
        let root = tempfile::tempdir().unwrap();
        let current = root.path().join("Current");
        std::fs::create_dir_all(current.join("wallpapers")).unwrap();
        std::fs::create_dir_all(current.join("SaveData/wpdata")).unwrap();

        assert_eq!(destination(&current, &current).unwrap(), None);
        assert_eq!(
            destination(&current, &current.join("wallpapers")).unwrap(),
            None
        );

        let existing_lib = root.path().join("OtherLibrary");
        std::fs::create_dir_all(existing_lib.join("wallpapers")).unwrap();
        std::fs::create_dir_all(existing_lib.join("SaveData/wpdata")).unwrap();
        let sibling = existing_lib.join("wallpapers");
        assert_eq!(
            destination(&current, &sibling).unwrap(),
            Some(existing_lib.clone())
        );

        let brand_new = root.path().join("BrandNew");
        assert_eq!(destination(&current, &brand_new).unwrap(), Some(brand_new));
    }
}
