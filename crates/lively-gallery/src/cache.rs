//! `Lively.UI.WinUI/Services/DiskCacheService.cs`: gallery pictures kept for
//! 12 hours in a folder of the temp directory.

use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use lively_common::identity::Profile;

use crate::GalleryError;

/// How long a cached file counts as fresh.
pub const CACHE_DURATION: Duration = Duration::from_secs(12 * 60 * 60);

/// A folder of downloaded files, named by a hash of their address.
#[derive(Debug, Clone)]
pub struct DiskCache {
    dir: PathBuf,
    duration: Duration,
    http: reqwest::Client,
}

impl DiskCache {
    /// The gallery folder in the selected product's temp cache.
    pub fn profile_dir(profile: &Profile) -> PathBuf {
        profile
            .temp_root
            .join(profile.identity.application_name())
            .join("gallery")
    }

    /// Creates the folder and removes what has expired, as upstream's
    /// constructor does.
    pub fn new(dir: impl Into<PathBuf>) -> Result<Self, GalleryError> {
        Self::with_duration(dir, CACHE_DURATION)
    }

    pub fn with_duration(
        dir: impl Into<PathBuf>,
        duration: Duration,
    ) -> Result<Self, GalleryError> {
        let cache = Self {
            dir: dir.into(),
            duration,
            http: reqwest::Client::builder().build()?,
        };
        std::fs::create_dir_all(&cache.dir)?;
        cache.remove_expired();
        Ok(cache)
    }

    pub fn dir(&self) -> &Path {
        &self.dir
    }

    /// The path `url` is cached at; the file may not exist.
    pub fn path_for(&self, url: &str) -> PathBuf {
        self.dir.join(file_name(url))
    }

    /// The cached file for `url`, downloading it first when it is missing or
    /// older than the cache duration. Fresh files are not fetched again.
    pub async fn get_file(&self, url: &str) -> Result<PathBuf, GalleryError> {
        let path = self.path_for(url);
        if is_out_of_date(&path, self.duration) {
            let bytes = self
                .http
                .get(url)
                .send()
                .await?
                .error_for_status()?
                .bytes()
                .await?;
            // Never leave half a picture where a later call would trust it.
            let mut part = path.as_os_str().to_owned();
            part.push(".part");
            std::fs::write(&part, &bytes)?;
            if let Err(error) = std::fs::rename(&part, &path) {
                let _ = std::fs::remove_file(&part);
                return Err(error.into());
            }
        }
        Ok(path)
    }

    /// Deletes every file that is out of date. Files that cannot be deleted
    /// stay.
    pub fn remove_expired(&self) {
        let Ok(entries) = std::fs::read_dir(&self.dir) else {
            return;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_file() && is_out_of_date(&path, self.duration) {
                let _ = std::fs::remove_file(path);
            }
        }
    }
}

/// `IsFileOutOfDate`: missing, or last accessed longer ago than `duration`.
fn is_out_of_date(path: &Path, duration: Duration) -> bool {
    let Ok(metadata) = std::fs::metadata(path) else {
        return true;
    };
    let Ok(accessed) = metadata.accessed() else {
        return true;
    };
    // A time in the future is not old.
    SystemTime::now()
        .duration_since(accessed)
        .is_ok_and(|age| age > duration)
}

/// `CreateHash64` of the Windows Community Toolkit's cache, as a decimal string.
fn file_name(url: &str) -> String {
    let bytes = url.as_bytes();
    let mut value = bytes.len() as u64;
    for (n, byte) in bytes.iter().enumerate() {
        value = value.wrapping_add(u64::from(*byte) << ((n * 5) % 56));
    }
    value.to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_match_the_toolkit_hash() {
        // 3 + (0x61 << 0) + (0x62 << 5) + (0x63 << 10)
        assert_eq!(
            file_name("abc"),
            (3 + 0x61 + (0x62 << 5) + (0x63 << 10)).to_string()
        );
        assert_eq!(file_name(""), "0");
        // The shift wraps at 56 bits instead of overflowing.
        assert!(file_name(&"x".repeat(100)).parse::<u64>().is_ok());
    }
}
