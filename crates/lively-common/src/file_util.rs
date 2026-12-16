//! Filesystem helpers. Recursive operations reject symbolic links/reparse points.
use crate::{Error, Result};
use lively_models::WallpaperType;
use std::{
    fs,
    io::Write,
    path::{Path, PathBuf},
};
/// Replace Windows-invalid filename characters with underscores.
pub fn safe_filename(name: &str) -> String {
    name.chars()
        .map(|c| {
            if c < ' ' || "<>:\"/\\|?*".contains(c) {
                '_'
            } else {
                c
            }
        })
        .collect()
}
/// Find `name (n).ext`; the caller must still use create_new to reserve it.
pub fn next_available_filename(path: &Path) -> PathBuf {
    if !path.exists() {
        return path.into();
    }
    let stem = path.file_stem().unwrap_or_default().to_string_lossy();
    let ext = path
        .extension()
        .map(|s| format!(".{}", s.to_string_lossy()))
        .unwrap_or_default();
    for n in 1u64.. {
        let p = path.with_file_name(format!("{stem} ({n}){ext}"));
        if !p.exists() {
            return p;
        }
    }
    unreachable!()
}
/// Reject filesystem links (including Windows junctions) before following a path.
pub fn reject_link(path: &Path) -> Result<()> {
    let m = fs::symlink_metadata(path)?;
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        if m.file_attributes() & 0x400 != 0 {
            return Err(Error::InvalidInput(format!(
                "reparse point: {}",
                path.display()
            )));
        }
    }
    if m.file_type().is_symlink() {
        return Err(Error::InvalidInput(format!(
            "symbolic link: {}",
            path.display()
        )));
    }
    Ok(())
}
/// Enumerate files in stable order, without following links.
pub fn files(directory: &Path, recursive: bool) -> Result<Vec<PathBuf>> {
    reject_link(directory)?;
    let mut result = Vec::new();
    for item in fs::read_dir(directory)? {
        let p = item?.path();
        reject_link(&p)?;
        if p.is_dir() {
            if recursive {
                result.extend(files(&p, true)?);
            }
        } else {
            result.push(p)
        }
    }
    result.sort();
    Ok(result)
}
/// Match upstream's pipe-separated file glob patterns.
pub fn matching_files(directory: &Path, patterns: &str, recursive: bool) -> Result<Vec<PathBuf>> {
    let patterns: Vec<_> = patterns
        .split('|')
        .map(glob::Pattern::new)
        .collect::<std::result::Result<_, _>>()
        .map_err(|e| Error::InvalidInput(e.to_string()))?;
    Ok(files(directory, recursive)?
        .into_iter()
        .filter(|p| {
            patterns
                .iter()
                .any(|pat| pat.matches_path(p.file_name().map(Path::new).unwrap_or(p)))
        })
        .collect())
}
/// Copy without overwriting, rejecting a destination nested beneath the source.
pub fn directory_copy(source: &Path, destination: &Path, recursive: bool) -> Result<()> {
    let source = source.canonicalize()?;
    let absolute = std::path::absolute(destination)?;
    if absolute.starts_with(&source) {
        return Err(Error::InvalidInput("destination lies inside source".into()));
    }
    reject_link(&source)?;
    fs::create_dir_all(destination)?;
    reject_link(destination)?;
    for item in fs::read_dir(&source)? {
        let item = item?;
        let src = item.path();
        reject_link(&src)?;
        let dst = destination.join(item.file_name());
        if src.is_dir() {
            if recursive {
                directory_copy(&src, &dst, true)?;
            }
        } else {
            copy_new(&src, &dst)?;
        }
    }
    Ok(())
}
/// Stream a file into a newly created destination.
pub fn copy_new(source: &Path, destination: &Path) -> Result<u64> {
    let mut input = fs::File::open(source)?;
    let mut out = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(destination)?;
    let n = std::io::copy(&mut input, &mut out)?;
    out.flush()?;
    Ok(n)
}
/// Sum regular file sizes recursively without following filesystem links.
pub fn directory_size(path: &Path) -> Result<u64> {
    files(path, true)?
        .iter()
        .try_fold(0u64, |n, p| Ok(n.saturating_add(fs::metadata(p)?.len())))
}
/// Return false if a file is missing or cannot be inspected.
pub fn is_file_greater(path: &Path, bytes: u64) -> bool {
    fs::metadata(path).is_ok_and(|m| m.len() > bytes)
}
/// Format a binary file size using upstream's 1000 rounding cutoff.
pub fn size_suffix(value: i64, places: usize) -> String {
    let units = ["bytes", "KB", "MB", "GB", "TB", "PB", "EB"];
    let mut n = value.unsigned_abs() as f64;
    let mut i = 0;
    let power = 10f64.powi(places.min(15) as i32);
    while i < units.len() - 1 && (n * power).round() / power >= 1000. {
        n /= 1024.;
        i += 1;
    }
    format!(
        "{}{n:.places$} {}",
        if value < 0 { "-" } else { "" },
        units[i]
    )
}
/// Determine wallpaper type by extension (first matching upstream format).
pub fn file_type(path: &Path) -> WallpaperType {
    let ext = path
        .extension()
        .unwrap_or_default()
        .to_string_lossy()
        .to_ascii_lowercase();
    match ext.as_str() {
        "wmv" | "avi" | "flv" | "m4v" | "mkv" | "mov" | "mp4" | "mp4v" | "mpeg4" | "mpg"
        | "webm" | "ogm" | "ogv" | "ogx" => WallpaperType::video,
        "jpg" | "jpeg" | "png" | "bmp" | "tif" | "tiff" | "webp" | "jfif" => WallpaperType::picture,
        "gif" => WallpaperType::gif,
        "html" => WallpaperType::web,
        "exe" => WallpaperType::app,
        _ => WallpaperType(-1),
    }
}
/// Recognize the ZIP extension, ignoring ASCII case.
pub fn is_package_extension(path: &Path) -> bool {
    path.extension()
        .is_some_and(|s| s.eq_ignore_ascii_case("zip"))
}

/// Remove a directory's contents after validating that neither it nor its descendants are links.
/// The caller supplies the explicit directory; no application-data root is inferred.
pub fn empty_directory(directory: &Path) -> Result<()> {
    reject_link(directory)?;
    // Preflight the entire tree before removing anything.
    let _ = files(directory, true)?;
    for entry in fs::read_dir(directory)? {
        let path = entry?.path();
        if path.is_dir() {
            fs::remove_dir_all(path)?;
        } else {
            fs::remove_file(path)?;
        }
    }
    Ok(())
}
/// Delete an explicit directory, retrying once after a caller-selected delay.
/// Sleeps are synchronous; call from a worker thread when used by a UI.
pub fn delete_directory_with_retry(
    directory: &Path,
    initial_delay: std::time::Duration,
    retry_delay: std::time::Duration,
) -> Result<()> {
    if !directory.exists() {
        return Ok(());
    }
    reject_link(directory)?;
    let _ = files(directory, true)?;
    std::thread::sleep(initial_delay);
    match fs::remove_dir_all(directory) {
        Ok(()) => Ok(()),
        Err(_) => {
            std::thread::sleep(retry_delay);
            fs::remove_dir_all(directory)?;
            Ok(())
        }
    }
}

/// SHA-256 checksum, using Windows' built-in CNG implementation.
#[cfg(windows)]
/// Compute a lowercase SHA-256 checksum of a file.
pub fn checksum_sha256(path: &Path) -> Result<String> {
    crate::platform::system::checksum_sha256(path)
}
