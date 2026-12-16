//! Where the model lives and how its package is installed.

use std::fs::{self, File};
use std::path::{Path, PathBuf};

use zip::ZipArchive;

use crate::MlError;

/// The release asset upstream downloads.
pub const MODEL_ASSET: &str = "midas_small.zip";

/// GitHub API list of the model releases, newest first.
pub const RELEASES_URL: &str =
    "https://api.github.com/repos/rocksdanister/lively-ml-models/releases";

const MODEL_FILE: &str = "model.onnx";

/// The download address of the model package, from the answer of
/// [`RELEASES_URL`]: the asset of the first release whose name contains
/// [`MODEL_ASSET`].
///
/// Fetching it is left to the application's downloader.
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

    /// Extracts a downloaded model package.
    ///
    /// The model itself is put in place last and in one step, so an
    /// interrupted install does not count as installed.
    pub fn install(&self, package: &Path) -> Result<(), MlError> {
        let package_error = |e: zip::result::ZipError| MlError::Package(e.to_string());
        let mut archive = ZipArchive::new(File::open(package)?).map_err(package_error)?;
        fs::create_dir_all(&self.dir)?;
        let staged = self.dir.join("model.onnx.part");
        let mut has_model = false;
        for i in 0..archive.len() {
            let mut entry = archive.by_index(i).map_err(package_error)?;
            let relative = entry.enclosed_name().ok_or_else(|| {
                MlError::Package(format!("unsafe path in archive: {}", entry.name()))
            })?;
            if entry.is_dir() {
                continue;
            }
            let target = if relative == Path::new(MODEL_FILE) {
                has_model = true;
                staged.clone()
            } else {
                self.dir.join(relative)
            };
            if let Some(parent) = target.parent() {
                fs::create_dir_all(parent)?;
            }
            std::io::copy(&mut entry, &mut File::create(&target)?)?;
        }
        if !has_model {
            return Err(MlError::Package(format!("no {MODEL_FILE} inside")));
        }
        fs::rename(staged, self.model_path())?;
        Ok(())
    }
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
