//! Rolling tracing logs and portable diagnostics.
use crate::{
    CommonPaths, Result,
    archive::{self, FileData},
    file_util,
};
use serde::Serialize;
use std::path::Path;
use tracing_appender::non_blocking::WorkerGuard;
/// Build a daily rolling tracing dispatch. Retain the guard until shutdown to flush.
/// No global subscriber or directories are created until explicitly called.
pub fn rolling_dispatch(
    directory: &Path,
    prefix: &str,
) -> Result<(tracing::Dispatch, WorkerGuard)> {
    std::fs::create_dir_all(directory)?;
    let appender = tracing_appender::rolling::Builder::new()
        .rotation(tracing_appender::rolling::Rotation::DAILY)
        .filename_prefix(prefix)
        .max_log_files(7)
        .build(directory)
        .map_err(|e| crate::Error::Io(std::io::Error::other(e)))?;
    let (writer, guard) = tracing_appender::non_blocking(appender);
    let subscriber = tracing_subscriber::fmt()
        .with_ansi(false)
        .with_max_level(tracing::Level::DEBUG)
        .with_writer(writer)
        .finish();
    Ok((tracing::Dispatch::new(subscriber), guard))
}
/// Format serialized object properties for a diagnostic log.
pub fn property_list(value: &impl Serialize) -> Result<String> {
    let value = serde_json::to_value(value)?;
    Ok(match value.as_object() {
        Some(o) => o.iter().map(|(k, v)| format!("{k}: {v}\n")).collect(),
        None => value.to_string(),
    })
}
/// Format the calling thread's last OS error alongside context.
pub fn win32_error(message: &str) -> String {
    format!("{}, {message}", std::io::Error::last_os_error())
}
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
