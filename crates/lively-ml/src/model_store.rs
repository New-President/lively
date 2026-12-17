//! Where the model lives and how its package is installed.

use std::fs::{self, File, OpenOptions};
use std::io::{Read, Write};
use std::path::{Component, Path, PathBuf};

use zip::ZipArchive;

use crate::MlError;

/// The release asset upstream downloads.
pub const MODEL_ASSET: &str = "midas_small.zip";

/// GitHub API list of the model releases, newest first.
pub const RELEASES_URL: &str =
    "https://api.github.com/repos/rocksdanister/lively-ml-models/releases";

const MODEL_FILE: &str = "model.onnx";
const STAGED_MODEL: &str = "model.onnx.part";
const INSTALL_LOCK: &str = ".install.lock";

/// The download address of the model package, from the answer of
/// [`RELEASES_URL`]: the first asset in the latest release whose name contains
/// [`MODEL_ASSET`].
pub fn model_asset_url(releases_json: &[u8]) -> Result<String, MlError> {
    let releases: serde_json::Value = serde_json::from_slice(releases_json)
        .map_err(|e| MlError::Package(format!("release list: {e}")))?;
    releases
        .get(0)
        .and_then(|latest| latest.get("assets")?.as_array())
        .and_then(|assets| {
            assets.iter().find(|a| {
                a["name"]
                    .as_str()
                    .is_some_and(|n| n.to_ascii_lowercase().contains(MODEL_ASSET))
            })
        })
        .and_then(|asset| asset["browser_download_url"].as_str())
        .map(str::to_owned)
        .ok_or_else(|| MlError::Package(format!("the latest release has no {MODEL_ASSET}")))
}

/// The MiDaS folder; upstream uses
/// `%LOCALAPPDATA%\Lively Wallpaper\ML\Midas`.
#[derive(Debug, Clone)]
pub struct ModelStore {
    dir: PathBuf,
}

impl ModelStore {
    pub fn new(midas_dir: impl Into<PathBuf>) -> Self {
        Self {
            dir: midas_dir.into(),
        }
    }

    pub fn dir(&self) -> &Path {
        &self.dir
    }

    pub fn model_path(&self) -> PathBuf {
        self.dir.join(MODEL_FILE)
    }

    /// The wallpaper template, which comes with the model package.
    pub fn template_dir(&self) -> PathBuf {
        self.dir.join("Templates").join("0")
    }

    pub fn is_installed(&self) -> bool {
        self.model_path().is_file()
    }

    /// Installs the latest release if the model file is missing.
    ///
    /// `get` supplies a successful HTTP response body and its optional content
    /// length. The caller owns the HTTP client and should use a worker thread.
    /// `temp_package` must be a new path inside an existing temporary directory.
    /// Progress reports downloaded and total bytes after each write.
    pub fn download_if_missing<R: Read>(
        &self,
        releases_url: &str,
        temp_package: &Path,
        mut get: impl FnMut(&str) -> Result<(R, Option<u64>), MlError>,
        mut progress: impl FnMut(u64, Option<u64>),
    ) -> Result<(), MlError> {
        if self.is_installed() {
            return Ok(());
        }

        let (mut release, _) = get(releases_url)?;
        let mut json = Vec::new();
        release.read_to_end(&mut json)?;
        let url = model_asset_url(&json)?;
        let (mut body, total) = get(&url)?;

        let mut package = File::create_new(temp_package)?;
        let downloaded = (|| {
            let mut buffer = [0; 4096];
            let mut downloaded = 0;
            loop {
                let count = body.read(&mut buffer)?;
                if count == 0 {
                    break;
                }
                package.write_all(&buffer[..count])?;
                downloaded += count as u64;
                progress(downloaded, total);
            }
            if total.is_some_and(|length| downloaded != length) {
                return Err(MlError::Package("incomplete model download".into()));
            }
            Ok(())
        })();
        drop(package);
        let result = downloaded.and_then(|()| self.install_package(temp_package, true));
        if let Err(error) = fs::remove_file(temp_package) {
            tracing::warn!("cannot remove temporary model package: {error}");
        }
        result
    }

    /// Extracts a downloaded model package.
    ///
    /// The model itself is put in place last and in one step, so an
    /// interrupted install does not count as installed.
    pub fn install(&self, package: &Path) -> Result<(), MlError> {
        self.install_package(package, false)
    }

    fn install_package(&self, package: &Path, only_if_missing: bool) -> Result<(), MlError> {
        let package_error = |e: zip::result::ZipError| MlError::Package(e.to_string());
        let mut archive = ZipArchive::new(File::open(package)?).map_err(package_error)?;
        fs::create_dir_all(&self.dir)?;
        reject_redirect(&self.dir)?;
        let lock_path = self.dir.join(INSTALL_LOCK);
        reject_redirect(&lock_path)?;
        let lock = OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(false)
            .open(lock_path)?;
        lock.lock()?;
        if only_if_missing && self.is_installed() {
            return Ok(());
        }

        let staged = self.dir.join(STAGED_MODEL);
        let mut has_model = false;
        for i in 0..archive.len() {
            let mut entry = archive.by_index(i).map_err(package_error)?;
            let relative = entry
                .enclosed_name()
                .filter(|path| path.components().all(is_safe_component))
                .filter(|path| {
                    ![STAGED_MODEL, INSTALL_LOCK]
                        .iter()
                        .any(|name| path.as_os_str().eq_ignore_ascii_case(name))
                })
                .filter(|_| !entry.is_symlink())
                .ok_or_else(|| {
                    MlError::Package(format!("unsafe path in archive: {}", entry.name()))
                })?;
            if entry.is_dir() {
                continue;
            }
            let target = if relative.as_os_str().eq_ignore_ascii_case(MODEL_FILE) {
                has_model = true;
                staged.clone()
            } else {
                self.dir.join(relative)
            };
            // Existing directory junctions or symlinks can redirect even a relative ZIP path.
            for path in target.ancestors().take_while(|path| *path != self.dir) {
                reject_redirect(path)?;
            }
            if let Some(parent) = target.parent() {
                fs::create_dir_all(parent)?;
            }
            // Replace the file instead of writing through an existing hard link.
            if let Err(error) = fs::remove_file(&target)
                && error.kind() != std::io::ErrorKind::NotFound
            {
                return Err(error.into());
            }
            std::io::copy(&mut entry, &mut File::create_new(&target)?)?;
        }
        if !has_model {
            return Err(MlError::Package(format!("no {MODEL_FILE} inside")));
        }
        fs::rename(staged, self.model_path())?;
        Ok(())
    }
}

fn reject_redirect(path: &Path) -> Result<(), MlError> {
    let metadata = match fs::symlink_metadata(path) {
        Ok(metadata) => metadata,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(error) => return Err(error.into()),
    };
    let redirected = metadata.is_symlink();
    #[cfg(windows)]
    let redirected = {
        use std::os::windows::fs::MetadataExt;
        const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x400;
        redirected || metadata.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0
    };
    if redirected {
        return Err(MlError::Package(format!(
            "unsafe extraction target: {}",
            path.display()
        )));
    }
    Ok(())
}

fn is_safe_component(component: Component<'_>) -> bool {
    let Component::Normal(name) = component else {
        return false;
    };
    // Exclude NTFS stream names and Win32 aliases for names ending in a dot or space.
    let name = name.to_string_lossy();
    !name.contains([':', '\\']) && !name.ends_with(['.', ' '])
}

#[cfg(test)]
mod tests {
    use std::io::Write;

    use zip::write::SimpleFileOptions;

    use super::*;

    fn package(path: &Path, files: &[(&str, &str)]) {
        let mut zip = zip::ZipWriter::new(File::create(path).unwrap());
        for (name, content) in files {
            zip.start_file(*name, SimpleFileOptions::default()).unwrap();
            zip.write_all(content.as_bytes()).unwrap();
        }
        zip.finish().unwrap();
    }

    #[test]
    fn installs_model_and_template() {
        let dir = tempfile::tempdir().unwrap();
        let zip = dir.path().join("p.zip");
        package(
            &zip,
            &[
                ("model.onnx", "weights"),
                ("Templates/0/LivelyInfo.json", "{}"),
            ],
        );
        let store = ModelStore::new(dir.path().join("Midas"));
        assert!(!store.is_installed());
        store.install(&zip).unwrap();
        assert!(store.is_installed());
        assert_eq!(fs::read_to_string(store.model_path()).unwrap(), "weights");
        assert!(store.template_dir().join("LivelyInfo.json").is_file());
        assert!(!store.dir().join("model.onnx.part").exists());
    }

    #[test]
    fn a_path_leaving_the_folder_is_refused() {
        let dir = tempfile::tempdir().unwrap();
        let zip = dir.path().join("p.zip");
        package(&zip, &[("../escaped.txt", "x"), ("model.onnx", "w")]);
        let store = ModelStore::new(dir.path().join("Midas"));
        assert!(store.install(&zip).is_err());
        assert!(!dir.path().join("escaped.txt").exists());
        assert!(!store.is_installed());
    }

    #[test]
    fn a_package_without_a_model_is_not_installed() {
        let dir = tempfile::tempdir().unwrap();
        let zip = dir.path().join("p.zip");
        package(&zip, &[("readme.txt", "x")]);
        let store = ModelStore::new(dir.path().join("Midas"));
        assert!(store.install(&zip).is_err());
        assert!(!store.is_installed());
    }

    #[test]
    fn finds_the_asset_of_the_latest_release() {
        let json = br#"[
            {"assets":[
                {"name":"other.zip","browser_download_url":"https://x/other.zip"},
                {"name":"MiDaS_Small.zip","browser_download_url":"https://x/new.zip"}]},
            {"assets":[{"name":"midas_small.zip","browser_download_url":"https://x/old.zip"}]}]"#;
        assert_eq!(model_asset_url(json).unwrap(), "https://x/new.zip");
        assert!(model_asset_url(b"[]").is_err());
        assert!(model_asset_url(br#"{"message":"rate limited"}"#).is_err());
    }
}
