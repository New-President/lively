//! Portable diagnostics.
use crate::{
    CommonPaths, Result,
    archive::{self, FileData},
    file_util,
};
use std::path::Path;
/// Export known diagnostics from the injected root only.
pub fn extract_log_files(paths: &CommonPaths, destination: &Path) -> Result<()> {
    let mut files = Vec::new();
    for dir in [&paths.log_dir, &paths.log_dir_ui] {
        if dir.is_dir() {
            files.extend(file_util::files(dir, false)?);
        }
    }
    for p in [
        &paths.user_settings_path,
        &paths.wallpaper_layout_path,
        &paths.temp_cef_dir.join("logfile.txt"),
    ] {
        if p.is_file() {
            files.push(p.clone())
        }
    }
    archive::create(
        destination,
        &[FileData {
            parent_directory: paths.app_data_dir.clone(),
            files,
        }],
    )
}
