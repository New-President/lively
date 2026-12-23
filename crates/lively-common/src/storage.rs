//! JSON loading with BOM support and same-directory atomic replacement.
use crate::Result;
use serde::{Serialize, de::DeserializeOwned};
use std::{
    io::{ErrorKind, Write},
    path::Path,
    time::Duration,
};
/// Stateless JSON storage. Unknown fields are preserved by lively-models.
pub struct JsonStorage;
impl JsonStorage {
    /// Read a file into the requested data contract, preserving model extension fields.
    pub fn load<T: DeserializeOwned>(path: impl AsRef<Path>) -> Result<T> {
        Ok(lively_models::from_slice(&std::fs::read(path)?)?)
    }
    /// Sync a temporary file before atomically replacing the destination.
    /// On any error the old file remains intact; the temporary file is removed by Drop.
    pub fn store<T: Serialize>(path: impl AsRef<Path>, data: &T) -> Result<()> {
        let path = path.as_ref();
        let parent = path
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .unwrap_or(Path::new("."));
        std::fs::create_dir_all(parent)?;
        let mut temp = tempfile::NamedTempFile::new_in(parent)?;
        serde_json::to_writer_pretty(&mut temp, data)?;
        temp.write_all(b"\n")?;
        temp.as_file().sync_all()?;
        replace(temp, path)
    }
}

/// Put a finished temporary file in the place of `path`. Virus scanners, search indexers and our
/// own programs open files for a moment, which must not lose what is saved: `rename` replaces a
/// file that others read, and one that is blocked for longer is tried again for a second.
pub(crate) fn replace(temp: tempfile::NamedTempFile, path: &Path) -> Result<()> {
    let (file, from) = temp.keep().map_err(|e| e.error)?;
    drop(file);
    let mut pause = 10;
    loop {
        match std::fs::rename(&from, path) {
            Ok(()) => return Ok(()),
            Err(error) if error.kind() == ErrorKind::PermissionDenied && pause < 1000 => {
                std::thread::sleep(Duration::from_millis(pause));
                pause *= 2;
            }
            Err(error) => {
                let _ = std::fs::remove_file(&from);
                return Err(error.into());
            }
        }
    }
}
