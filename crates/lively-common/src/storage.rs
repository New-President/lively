//! JSON loading with BOM support and same-directory atomic replacement.
use crate::Result;
use serde::{Serialize, de::DeserializeOwned};
use std::{io::Write, path::Path};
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
        temp.persist(path).map_err(|e| e.error)?;
        Ok(())
    }
}
