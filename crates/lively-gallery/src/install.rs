//! The download side of `LibraryViewModel.AddWallpaperGallery`: subscribe, download
//! to a temporary zip, unpack into the wallpaper directory, stamp the gallery
//! id into `LivelyInfo.json`, and clean up whatever the outcome.
//!
//! The library list, its placeholder tile and re-applying a selected wallpaper
//! belong to the UI and the core: show a placeholder when [`Downloads::install`]
//! is called, update it from the progress callback (see [`progress_text`]),
//! remove it when the future ends, and on `Ok` add [`Installed::folder`] to the
//! library.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};

use lively_models::LivelyInfoModel;
use tokio_util::sync::CancellationToken;

use crate::{DownloadProgress, GalleryClient, GalleryError};

/// What the progress text shows when nothing is downloading.
pub const IDLE_PROGRESS_TEXT: &str = "-/- MB";

/// Where downloads and installs go.
#[derive(Debug, Clone)]
pub struct InstallDirs {
    /// Holds the temporary `<id>.zip` (the core's `temp` directory).
    pub temp_dir: PathBuf,
    /// The configured wallpaper directory; wallpapers go to its `wallpapers` folder.
    pub wallpaper_dir: PathBuf,
}

/// A wallpaper that was unpacked into the library.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Installed {
    pub id: String,
    /// The new wallpaper folder, which contains `LivelyInfo.json`.
    pub folder: PathBuf,
}

/// `"{downloaded:0.##}/{total:0.##} MB"` of the progress callback.
pub fn progress_text(progress: &DownloadProgress) -> String {
    let mb = |bytes: u64| format_mb(bytes as f64 / (1024.0 * 1024.0));
    match progress.total {
        Some(total) => format!("{}/{} MB", mb(progress.downloaded), mb(total)),
        None => format!("{}/? MB", mb(progress.downloaded)),
    }
}

/// .NET's `0.##`: at most two decimals, none when whole.
fn format_mb(value: f64) -> String {
    let text = format!("{value:.2}");
    text.trim_end_matches('0').trim_end_matches('.').to_owned()
}

/// Running downloads, so that they can be cancelled by wallpaper id, and the lock
/// that lets only one archive be unpacked at a time.
#[derive(Default)]
pub struct Downloads {
    active: Mutex<HashMap<String, CancellationToken>>,
    unpack: tokio::sync::Mutex<()>,
}

/// Removes its id from the running downloads when the install ends.
struct Registration<'a> {
    downloads: &'a Downloads,
    id: String,
    token: CancellationToken,
}

impl Drop for Registration<'_> {
    fn drop(&mut self) {
        let mut active = self.downloads.lock_active();
        // `cancel` may have removed it already, and a later install of the
        // same id may have registered since.
        if active.get(&self.id).is_some_and(|t| *t == self.token) {
            active.remove(&self.id);
        }
    }
}

impl Downloads {
    pub fn new() -> Self {
        Self::default()
    }

    fn lock_active(&self) -> std::sync::MutexGuard<'_, HashMap<String, CancellationToken>> {
        self.active.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// `CancelDownload`: stops the download of `id`. False when none runs.
    /// The install future then ends with [`GalleryError::Cancelled`] and has
    /// removed its temporary files.
    pub fn cancel(&self, id: &str) -> bool {
        match self.lock_active().remove(id) {
            Some(token) => {
                token.cancel();
                true
            }
            None => false,
        }
    }

    /// `CancelAllDownloads`.
    pub fn cancel_all(&self) {
        for token in self.lock_active().values() {
            token.cancel();
        }
    }

    pub fn is_downloading(&self, id: &str) -> bool {
        self.lock_active().contains_key(id)
    }

    /// Ids of the downloads that are running now.
    pub fn downloading_ids(&self) -> Vec<String> {
        self.lock_active().keys().cloned().collect()
    }

    /// Subscribes to the wallpaper, downloads it and unpacks it into the library.
    ///
    /// A failed subscription is logged and the download goes on, as upstream.
    /// Whatever happens, the temporary zip is deleted, and a half-installed
    /// folder is removed. Cancelling ends the call with
    /// [`GalleryError::Cancelled`]; an archive that is not a Lively package
    /// ends it with [`GalleryError::NotWallpaperPackage`].
    pub async fn install(
        &self,
        client: &GalleryClient,
        id: &str,
        dirs: &InstallDirs,
        progress: impl FnMut(DownloadProgress),
    ) -> Result<Installed, GalleryError> {
        if id.is_empty() || id.contains(['/', '\\', ':', '.']) {
            return Err(GalleryError::Install(format!("bad wallpaper id {id:?}")));
        }
        let registration = {
            let mut active = self.lock_active();
            if active.contains_key(id) {
                return Err(GalleryError::AlreadyDownloading(id.into()));
            }
            let token = CancellationToken::new();
            active.insert(id.to_owned(), token.clone());
            Registration {
                downloads: self,
                id: id.to_owned(),
                token,
            }
        };

        if let Err(error) = client.subscribe_to_wallpaper(id).await {
            tracing::error!("Failed to subscribe wallpaper: {error}");
        }
        std::fs::create_dir_all(&dirs.temp_dir)?;
        let zip = dirs.temp_dir.join(format!("{id}.zip"));
        let result = async {
            client
                .download_wallpaper(id, &zip, &registration.token, progress)
                .await?;
            let _unpacking = self.unpack.lock().await;
            let (zip, wallpaper_dir, id) = (zip.clone(), dirs.wallpaper_dir.clone(), id.to_owned());
            tokio::task::spawn_blocking(move || unpack(&zip, &wallpaper_dir, &id))
                .await
                .map_err(|e| GalleryError::Install(e.to_string()))?
        }
        .await;
        if let Err(error) = std::fs::remove_file(&zip)
            && error.kind() != std::io::ErrorKind::NotFound
        {
            // The core empties its temp directory at the next start.
            tracing::warn!("cannot delete {}: {error}", zip.display());
        }
        match &result {
            Err(GalleryError::Cancelled) => tracing::info!("gallery wallpaper download cancelled"),
            Err(error) => tracing::error!("Failed to add gallery wallpaper: {error}"),
            Ok(_) => {}
        }
        drop(registration);
        result
    }
}

/// `AddWallpaperFileGallery`: unpack a Lively package and stamp `id` into it.
pub fn unpack(zip: &Path, wallpaper_dir: &Path, id: &str) -> Result<Installed, GalleryError> {
    let fail = |e: lively_common::Error| GalleryError::Install(e.to_string());
    // Only the archive root counts, and a file that is no archive at all is no package.
    if !lively_common::archive::is_wallpaper_package(zip).unwrap_or(false) {
        return Err(GalleryError::NotWallpaperPackage);
    }
    let folder = wallpaper_dir
        .join(lively_common::constants::WALLPAPER_INSTALL_DIR)
        .join(random_name());
    let result = (|| {
        lively_common::archive::extract(zip, &folder, false).map_err(fail)?;
        let info_path = folder.join("LivelyInfo.json");
        let mut info: LivelyInfoModel =
            lively_common::JsonStorage::load(&info_path).map_err(fail)?;
        info.id = Some(id.to_owned());
        lively_common::JsonStorage::store(&info_path, &info).map_err(fail)
    })();
    match result {
        Ok(()) => Ok(Installed {
            id: id.to_owned(),
            folder,
        }),
        Err(error) => {
            let _ = std::fs::remove_dir_all(&folder);
            Err(error)
        }
    }
}

/// Like `Path.GetRandomFileName`: eight letters or digits, a dot, three more.
fn random_name() -> String {
    use std::hash::{BuildHasher, Hasher, RandomState};
    static ALPHABET: &[u8; 36] = b"abcdefghijklmnopqrstuvwxyz0123456789";
    let mut hasher = RandomState::new().build_hasher();
    hasher.write_u128(
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_nanos()),
    );
    let mut bits = hasher.finish();
    let mut name = String::with_capacity(12);
    for i in 0..11 {
        if i == 8 {
            name.push('.');
        }
        name.push(ALPHABET[(bits % 36) as usize] as char);
        bits /= 36;
    }
    name
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn megabyte_text_follows_the_dotnet_format() {
        assert_eq!(format_mb(0.0), "0");
        assert_eq!(format_mb(5.0), "5");
        assert_eq!(format_mb(2.5), "2.5");
        assert_eq!(format_mb(0.285_999), "0.29");
        assert_eq!(format_mb(10.004), "10");
    }

    #[test]
    fn random_names_look_like_get_random_file_name() {
        let a = random_name();
        assert_eq!(a.len(), 12);
        assert_eq!(a.as_bytes()[8], b'.');
        assert_ne!(a, random_name());
    }
}
