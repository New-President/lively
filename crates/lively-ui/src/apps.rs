//! The application picker (`FindMoreAppsViewModel`): running programs that show
//! a window, sorted by name, with their icons. Runs on the worker.
use crate::{UiError, thumbnails};
use lively_common::factories::ApplicationsFactory;
use std::path::{Path, PathBuf};

const ICON: u32 = 32;

#[derive(Debug, Clone)]
pub struct App {
    pub name: String,
    pub path: PathBuf,
    /// `None` when Windows has no icon for the file.
    pub icon: Option<thumbnails::Thumbnail>,
}

/// One entry per program file, ordered by name without regard to case.
pub fn order(mut apps: Vec<App>) -> Vec<App> {
    apps.sort_by_cached_key(|app| {
        (
            app.name.to_lowercase(),
            app.path.to_string_lossy().to_lowercase(),
        )
    });
    apps.dedup_by(|a, b| {
        a.path
            .to_string_lossy()
            .eq_ignore_ascii_case(&b.path.to_string_lossy())
    });
    apps
}

/// The entry of one program file.
pub fn from_path(path: &Path) -> Result<App, UiError> {
    let name = path
        .file_stem()
        .and_then(|name| name.to_str())
        .filter(|name| !name.is_empty())
        .ok_or_else(|| UiError("Invalid executable name".into()))?
        .to_owned();
    Ok(App {
        name,
        path: path.to_path_buf(),
        icon: icon(path),
    })
}

#[cfg(windows)]
fn icon(path: &Path) -> Option<thumbnails::Thumbnail> {
    use lively_common::platform::thumbnail::get_thumbnail;
    // A missing icon leaves the entry usable.
    let icon = get_thumbnail(
        path,
        ICON as i32,
        ICON as i32,
        windows::Win32::UI::Shell::SIIGBF_ICONONLY,
    )
    .ok()?;
    Some(thumbnails::Thumbnail {
        width: u32::try_from(icon.width).ok()?,
        height: u32::try_from(icon.height).ok()?,
        rgba: straight_alpha(&icon.bgra).into(),
    })
}

/// The shell returns premultiplied BGRA.
#[cfg(windows)]
fn straight_alpha(bgra: &[u8]) -> Vec<u8> {
    let mut rgba = Vec::with_capacity(bgra.len());
    for &[b, g, r, a] in bgra.as_chunks::<4>().0 {
        let straight = |c: u8| match a {
            0 => 0,
            _ => (u32::from(c) * 255 / u32::from(a)).min(255) as u8,
        };
        rgba.extend([straight(r), straight(g), straight(b), a]);
    }
    rgba
}

#[cfg(not(windows))]
fn icon(_: &Path) -> Option<thumbnails::Thumbnail> {
    None
}
/// Programs with a visible top-level window, without Store (UWP) apps, whose
/// windows belong to a shared frame host.
#[cfg(windows)]
pub fn running() -> Result<Vec<App>, UiError> {
    use lively_common::platform;
    let mut windows = Vec::new();
    platform::visible_top_level_windows(&mut windows).map_err(|e| UiError(e.to_string()))?;
    let own = std::process::id();
    let mut seen = std::collections::BTreeSet::new();
    let mut apps = Vec::new();
    for window in windows {
        let pid = platform::window_pid(window);
        if pid == own || platform::is_uwp_app(window) || !seen.insert(pid) {
            continue;
        }
        // Protected processes cannot be asked for their path; upstream skips them.
        let Ok(app) = ApplicationsFactory::create_app_from_window(window) else {
            continue;
        };
        if let Some(path) = app.app_path
            && let Ok(app) = from_path(Path::new(&path))
        {
            apps.push(app);
        }
    }
    Ok(order(apps))
}

#[cfg(not(windows))]
pub fn running() -> Result<Vec<App>, UiError> {
    Ok(Vec::new())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn app(name: &str, path: &str) -> App {
        App {
            name: name.into(),
            path: path.into(),
            icon: None,
        }
    }

    // UI-42
    #[test]
    fn apps_are_listed_once_each_by_name() {
        let ordered = order(vec![
            app("zed", r"C:\zed.exe"),
            app("Alpha", r"C:\b\alpha.exe"),
            app("alpha", r"C:\a\alpha.exe"),
            app("Zed", r"c:\ZED.exe"),
        ]);
        let listed: Vec<_> = ordered
            .iter()
            .map(|app| app.path.to_string_lossy().into_owned())
            .collect();
        assert_eq!(
            listed,
            [r"C:\a\alpha.exe", r"C:\b\alpha.exe", r"C:\zed.exe"]
        );
    }

    // UI-42: read-only queries of this PC.
    #[cfg(windows)]
    #[test]
    fn a_program_file_gets_its_stem_and_shell_icon() {
        let system = std::env::var_os("SystemRoot").unwrap();
        let notepad = Path::new(&system).join("System32").join("notepad.exe");
        let app = from_path(&notepad).unwrap();
        assert_eq!(app.name, "notepad");
        let icon = app.icon.expect("notepad has an icon");
        assert!(
            icon.rgba
                .as_chunks::<4>()
                .0
                .iter()
                .any(|pixel| pixel[3] != 0)
        );
        for app in running().unwrap() {
            assert!(!app.name.is_empty() && app.path.is_absolute());
        }
        assert_eq!(straight_alpha(&[10, 20, 30, 128]), [59, 39, 19, 128]);
    }
}
