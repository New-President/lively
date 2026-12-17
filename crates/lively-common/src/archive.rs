//! ZIP creation and extraction with Windows-aware zip-slip protection.
use crate::{
    Error, Result,
    file_util::{files, reject_link},
};
use std::{
    fs,
    io::{Read, Seek, Write},
    path::{Path, PathBuf},
};
use zip::{CompressionMethod, ZipArchive, ZipWriter, write::SimpleFileOptions};
/// Explicit list of files relative to a source directory.
pub struct FileData {
    pub parent_directory: PathBuf,
    pub files: Vec<PathBuf>,
}
/// Validate an archive path on both Windows and Unix, including ADS/device names.
pub fn safe_relative_path(name: &str) -> Result<PathBuf> {
    let name = name.replace('\\', "/");
    if name.starts_with('/') || name.contains(':') || name.contains('\0') {
        return Err(Error::InvalidInput(format!("unsafe zip path: {name}")));
    }
    let mut result = PathBuf::new();
    for part in name.split('/') {
        if part.is_empty() {
            continue;
        }
        let base = part.split('.').next().unwrap_or("").to_ascii_uppercase();
        if part == "."
            || part == ".."
            || part.ends_with(['.', ' '])
            || part.chars().any(|c| c < ' ' || "<>\"|?*".contains(c))
            || matches!(base.as_str(), "CON" | "PRN" | "AUX" | "NUL")
            || ["COM", "LPT"].iter().any(|prefix| {
                base.strip_prefix(prefix).is_some_and(|n| {
                    matches!(n, "1" | "2" | "3" | "4" | "5" | "6" | "7" | "8" | "9")
                })
            })
        {
            return Err(Error::InvalidInput(format!("unsafe zip component: {part}")));
        }
        result.push(part);
    }
    if result.as_os_str().is_empty() {
        return Err(Error::InvalidInput("empty zip name".into()));
    }
    Ok(result)
}
/// Inspect only the archive root for case-insensitive LivelyInfo.json.
pub fn is_wallpaper_package(path: &Path) -> Result<bool> {
    let z = ZipArchive::new(fs::File::open(path)?)?;
    Ok(z.file_names()
        .any(|n| n.eq_ignore_ascii_case("LivelyInfo.json")))
}
/// Extract with preflight validation; never traverse existing links or create symlinks.
pub fn extract(path: &Path, destination: &Path, require_lively: bool) -> Result<()> {
    extract_reader(fs::File::open(path)?, destination, require_lively)
}
/// Extract a seekable ZIP stream using the same preflight checks as extract.
pub fn extract_reader<R: Read + Seek>(
    input: R,
    destination: &Path,
    require_lively: bool,
) -> Result<()> {
    let mut z = ZipArchive::new(input)?;
    if require_lively
        && !z
            .file_names()
            .any(|n| n.eq_ignore_ascii_case("LivelyInfo.json"))
    {
        return Err(Error::WallpaperFile("LivelyInfo.json not found".into()));
    }
    // Validate every entry before creating any output.
    for i in 0..z.len() {
        let f = z.by_index(i)?;
        safe_relative_path(f.name())?;
        if f.unix_mode().is_some_and(|m| m & 0o170000 == 0o120000) {
            return Err(Error::InvalidInput("zip symlink".into()));
        }
    }
    let absolute = std::path::absolute(destination)?;
    let mut ancestor = Some(absolute.as_path());
    while let Some(p) = ancestor {
        if p.exists() {
            reject_link(p)?;
        }
        ancestor = p.parent();
    }
    let created = !destination.exists();
    fs::create_dir_all(destination)?;
    let mut extract_entries = || -> Result<()> {
        for i in 0..z.len() {
            let mut f = z.by_index(i)?;
            let relative = safe_relative_path(f.name())?;
            let mut target = destination.to_path_buf();
            for component in relative.iter() {
                target.push(component);
                if target.exists() {
                    reject_link(&target)?;
                }
            }
            if f.is_dir() {
                fs::create_dir_all(target)?;
                continue;
            }
            if let Some(parent) = target.parent() {
                fs::create_dir_all(parent)?;
            }
            // Atomic replacement also prevents opening an existing target through a hard link.
            let mut temp = tempfile::NamedTempFile::new_in(target.parent().unwrap_or(destination))?;
            std::io::copy(&mut f, &mut temp)?;
            temp.as_file().sync_all()?;
            temp.persist(target).map_err(|e| e.error)?;
        }
        Ok(())
    };
    let result = extract_entries();
    if result.is_err() && created {
        let _ = fs::remove_dir_all(destination);
    }
    result
}
/// Create a package with relative names; files outside their root are rejected.
pub fn create(path: &Path, groups: &[FileData]) -> Result<()> {
    let parent = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    fs::create_dir_all(parent)?;
    let mut temporary = tempfile::NamedTempFile::new_in(parent)?;
    {
        let mut writer = ZipWriter::new(&mut temporary);
        let options = SimpleFileOptions::default()
            .compression_method(CompressionMethod::Deflated)
            .compression_level(Some(9));
        for group in groups {
            for file in &group.files {
                reject_link(file)?;
                let relative = file
                    .strip_prefix(&group.parent_directory)
                    .map_err(|e| Error::InvalidInput(e.to_string()))?;
                let name = relative.to_string_lossy().replace('\\', "/");
                safe_relative_path(&name)?;
                writer.start_file(name, options)?;
                std::io::copy(&mut fs::File::open(file)?, &mut writer)?;
            }
        }
        writer.finish()?.flush()?;
    }
    temporary.as_file().sync_all()?;
    temporary.persist(path).map_err(|e| e.error)?;
    Ok(())
}
/// Archive the contents of each supplied folder, preserving relative subdirectories.
pub fn create_from_folders(path: &Path, folders: &[PathBuf]) -> Result<()> {
    let groups = folders
        .iter()
        .map(|p| {
            Ok(FileData {
                parent_directory: p.clone(),
                files: files(p, true)?,
            })
        })
        .collect::<Result<Vec<_>>>()?;
    create(path, &groups)
}
/// Extract numbered bundles in numerical order, returning the last successful version.
/// Unlike upstream, errors are reported and `10.zip` cannot skip `2.zip`.
pub fn extract_asset_bundle(current: i32, source: &Path, destination: &Path) -> Result<i32> {
    let mut bundles: Vec<_> = fs::read_dir(source)?
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.extension().is_some_and(|s| s.eq_ignore_ascii_case("zip")))
        .filter_map(|p| p.file_stem()?.to_str()?.parse::<i32>().ok().map(|v| (v, p)))
        .collect();
    bundles.sort_by_key(|(v, _)| *v);
    let mut last = current;
    for (version, path) in bundles {
        if version > last {
            extract(&path, destination, false)?;
            last = version;
        }
    }
    Ok(last)
}
