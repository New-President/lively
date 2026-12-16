//! Upstream command grammar is owned by lively-cli; this module applies commands, following
//! `Commandline/CommandHandler.cs`.
use crate::state::State;
use lively_cli::{Arrangement, Command, Seek, WallpaperTarget};
use lively_common::{constants, factories::WallpaperLibraryFactory};
use lively_models::WallpaperArrangement;
use lively_shell::{native::system, tray};
use serde_json::{Value, json};
use std::path::{Path, PathBuf};

/// The device id of `--monitor`, or the primary display without one. An index that names no
/// display gives nothing, which upstream treats as "do nothing".
fn display(state: &State, index: Option<i32>) -> Option<String> {
    let displays = &state.wallpapers.as_ref()?.displays;
    match index {
        Some(index) => displays.iter().find(|d| d.index == index),
        None => displays
            .iter()
            .find(|d| d.is_primary)
            .or_else(|| displays.first()),
    }
    .and_then(|d| d.device_id.clone())
}

fn engine(state: &mut State) -> anyhow::Result<&mut crate::wallpapers::Wallpapers> {
    state
        .wallpapers
        .as_mut()
        .ok_or_else(|| anyhow::anyhow!("wallpaper engine stopped"))
}

fn set(state: &mut State, folder: &Path, monitor: &str) -> anyhow::Result<()> {
    let wallpapers = state
        .wallpapers
        .as_mut()
        .ok_or_else(|| anyhow::anyhow!("wallpaper engine stopped"))?;
    wallpapers.set(
        &state.paths,
        &state.settings,
        folder,
        monitor,
        state.no_desktop,
    )
}

fn library(state: &State) -> anyhow::Result<PathBuf> {
    state
        .settings
        .wallpaper_dir
        .as_deref()
        .map(PathBuf::from)
        .ok_or_else(|| anyhow::anyhow!("library path missing"))
}

/// Windows paths compare without case and with either separator.
fn same_folder(left: &str, right: &str) -> bool {
    let normal = |path: &str| path.replace('/', "\\").to_lowercase();
    normal(left) == normal(right)
}

/// One wallpaper for each display from a shuffled library: not the one already there and not
/// one used for an earlier display, as far as the library allows.
fn pick_random(candidates: &[PathBuf], current: &[Option<String>]) -> Vec<PathBuf> {
    let mut used: Vec<&PathBuf> = Vec::new();
    for current in current {
        let unused = |candidate: &&PathBuf| !used.contains(candidate);
        let differs = |candidate: &&PathBuf| {
            current
                .as_deref()
                .is_none_or(|c| !same_folder(&candidate.to_string_lossy(), c))
        };
        let Some(choice) = candidates
            .iter()
            .find(|c| unused(c) && differs(c))
            .or_else(|| candidates.iter().find(unused))
            .or_else(|| candidates.first())
        else {
            break;
        };
        used.push(choice);
    }
    used.into_iter().cloned().collect()
}

fn set_random(state: &mut State, monitor: Option<i32>) -> anyhow::Result<()> {
    let library = library(state)?;
    let per = state.settings.wallpaper_arrangement == WallpaperArrangement::per;
    let chosen_display = monitor.and_then(|index| display(state, Some(index)));
    let wallpapers = engine(state)?;
    let targets: Vec<String> = if !per {
        wallpapers
            .displays
            .iter()
            .find(|d| d.is_primary)
            .or_else(|| wallpapers.displays.first())
            .and_then(|d| d.device_id.clone())
            .into_iter()
            .collect()
    } else if let Some(display) = chosen_display {
        vec![display]
    } else {
        wallpapers
            .displays
            .iter()
            .filter_map(|d| d.device_id.clone())
            .collect()
    };
    let current: Vec<Option<String>> = targets
        .iter()
        .map(|target| {
            wallpapers
                .running
                .values()
                // Span and duplicate show one wallpaper, whatever the display.
                .find(|r| !per || r.display.device_id.as_deref() == Some(target))
                .and_then(|r| r.model.lively_info_folder_path.clone())
        })
        .collect();
    let candidates = tray::random_wallpapers(
        &library,
        targets.len() * 2,
        tray::library_wallpaper(state.paths.clone()),
        tray::random_below(),
    );
    for (folder, monitor) in pick_random(&candidates, &current).iter().zip(&targets) {
        set(state, folder, monitor)?;
    }
    Ok(())
}

/// A file or a wallpaper folder. Files are looked up in the library and imported if new.
fn set_path(state: &mut State, path: &str, monitor: Option<i32>) -> anyhow::Result<()> {
    let Some(monitor) = display(state, monitor) else {
        return Ok(());
    };
    let library = library(state)?;
    let path = std::path::absolute(path)?;
    if path.is_dir() {
        // Canonical only for the check: the engine keeps the path as callers know it.
        anyhow::ensure!(
            path.canonicalize()?.starts_with(library.canonicalize()?),
            "wallpaper folder is outside the library"
        );
        return set(state, &path, &monitor);
    }
    anyhow::ensure!(path.is_file(), "wallpaper not found: {}", path.display());
    let factory = WallpaperLibraryFactory {
        paths: state.paths.clone(),
    };
    let wanted = path.to_string_lossy();
    let known = tray::random_wallpapers(
        &library,
        1,
        |folder| {
            factory
                .create_from_directory(folder)
                .ok()
                .and_then(|model| model.file_path)
                .filter(|file| same_folder(file, &wanted))
                .map(|_| folder.to_path_buf())
        },
        tray::random_below(),
    );
    if let Some(folder) = known.first() {
        return set(state, folder, &monitor);
    }
    let unique = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)?
        .as_nanos();
    let destination = library
        .join(constants::WALLPAPER_INSTALL_TEMP_DIR)
        .join(format!("{unique:x}-{:x}", std::process::id()));
    factory.create_media_wallpaper_package(&path, &destination, true)?;
    set(state, &destination, &monitor)
}

fn customise(
    state: &mut State,
    monitor: Option<i32>,
    assignment: (&str, &str),
) -> anyhow::Result<()> {
    let (name, value) = assignment;
    let per = state.settings.wallpaper_arrangement == WallpaperArrangement::per;
    let Some(monitor) = display(state, monitor) else {
        return Ok(());
    };
    let engine = engine(state)?;
    // Nothing happens if no wallpaper runs there.
    let Some(selected) = engine
        .running
        .values()
        .find(|r| r.display.device_id.as_deref() == Some(&monitor))
    else {
        return Ok(());
    };
    let folder = selected.model.lively_info_folder_path.clone();
    let property = selected.property.clone();
    let original = selected.model.lively_property_path.clone();
    let target = if per { monitor.as_str() } else { "" };
    let folder_filter = folder.as_deref().unwrap_or_default();

    if name.eq_ignore_ascii_case("lively_default_settings_reload") {
        let Some(original) = original.filter(|path| Path::new(path).is_file()) else {
            return Ok(());
        };
        std::fs::copy(original, &property)?;
        return engine.message(
            target,
            folder_filter,
            json!({"Type":16,"Name":"lively_default_settings_reload","IsDefault":true}),
        );
    }
    if !Path::new(&property).is_file() {
        return Ok(());
    }
    let properties: Value = lively_common::JsonStorage::load(&property)?;
    // Upstream ignores a property the file does not have.
    let Some(control) = properties.get(name) else {
        tracing::warn!(name, "unknown wallpaper property");
        return Ok(());
    };
    let Some((message_type, value)) = property_value(control, value)? else {
        return Ok(());
    };
    engine.message(
        target,
        folder_filter,
        json!({"Type":message_type,"Name":name,"Value":value}),
    )
}

/// The message for `value` given to this control, per the control's type.
fn property_value(control: &Value, value: &str) -> anyhow::Result<Option<(i64, Value)>> {
    let kind = control["type"]
        .as_str()
        .unwrap_or_default()
        .to_ascii_lowercase();
    Ok(Some(match kind.as_str() {
        "textbox" => (13, json!(value)),
        "color" => (17, json!(value)),
        "checkbox" => (18, json!(value == "true")),
        "button" => (16, json!(true)),
        "slider" => {
            let current = control["value"].as_f64().unwrap_or_default();
            let next = match lively_cli::relative_step(value) {
                Some(step) => current + step,
                None => value.parse::<f64>()?,
            };
            let min = control["min"].as_f64().unwrap_or(0.);
            let max = control["max"].as_f64().unwrap_or(100.);
            anyhow::ensure!(
                min <= max && !next.is_nan(),
                "invalid slider range or value"
            );
            (12, json!(next.clamp(min, max)))
        }
        "dropdown" => {
            let count = control["items"]
                .as_array()
                .map(Vec::len)
                .unwrap_or_default();
            anyhow::ensure!(count > 0, "dropdown has no items");
            let current = control["value"].as_i64().unwrap_or_default();
            let next = match lively_cli::relative_step(value) {
                Some(step) => current.saturating_add(step as i64),
                None => value.parse::<i64>()?,
            };
            (14, json!(next.clamp(0, count as i64 - 1)))
        }
        "folderdropdown" => {
            let folder = control["folder"].as_str().unwrap_or_default();
            (15, json!(Path::new(folder).join(value).to_string_lossy()))
        }
        _ => return Ok(None),
    }))
}

/// Whether this first command line asks for the screensaver alone.
pub fn exclusive_screensaver(args: &[String]) -> bool {
    let show_exclusive = match lively_cli::parse(args) {
        Ok(Command::ScreenSaver(options)) => options.show_exclusive,
        _ => None,
    };
    let packaged = lively_shell::native::system::packaged();
    lively_shell::startup::exclusive_screensaver_mode(show_exclusive, packaged)
}

/// Apply one command line. Returns whether the core should quit.
pub fn execute(state: &mut State, args: &[String]) -> anyhow::Result<bool> {
    // Upstream ignores every command in exclusive screensaver mode.
    if state.exclusive_screensaver {
        return Ok(false);
    }
    let command = match lively_cli::parse(args) {
        Ok(command) => command,
        Err(error) => {
            // Upstream logs what it cannot parse and carries on.
            tracing::warn!(?error, ?args, "unknown command line");
            return Ok(false);
        }
    };
    match command {
        Command::App(options) => {
            if let Some(show) = options.show_app {
                let runner = state
                    .runner
                    .as_mut()
                    .ok_or_else(|| anyhow::anyhow!("UI runner unavailable"))?;
                if show {
                    runner.show(&[])?;
                } else {
                    runner.close()?;
                }
            }
            if let Some(change) = options.volume_change() {
                state.settings.audio_volume_global =
                    change.apply(state.settings.audio_volume_global);
                let volume = state.settings.audio_volume_global;
                engine(state)?.message("", "", json!({"Type":9,"Volume":volume}))?;
            }
            if let Some(play) = options.play {
                state.manual_pause = !play;
                engine(state)?.message("", "", json!({"Type":if play {8} else {7}}))?;
            }
            if let Some(startup) = options.startup
                && !state.private_profile
            {
                system::apply_windows_startup(
                    crate::state::RUN_VALUE,
                    startup,
                    &std::env::current_exe()?,
                )?;
            }
            if let Some(show) = options.show_icons
                && !state.private_profile
            {
                lively_common::platform::desktop::set_desktop_icon_visibility(show)?;
            }
            if let Some(arrangement) = options.arrangement() {
                engine(state)?.close_all()?;
                state.layouts.clear();
                state.save_layouts()?;
                state.settings.wallpaper_arrangement = match arrangement {
                    Arrangement::Per => WallpaperArrangement::per,
                    Arrangement::Span => WallpaperArrangement::span,
                    Arrangement::Duplicate => WallpaperArrangement::duplicate,
                };
                state.save_settings()?;
            }
            Ok(options.quit_requested())
        }
        Command::SetWallpaper(options) => {
            match options.target() {
                WallpaperTarget::Reload => {
                    // An unknown monitor index restarts everything.
                    let only = options.monitor.and_then(|i| display(state, Some(i)));
                    let mut targets: Vec<_> = engine(state)?
                        .running
                        .values()
                        .filter(|r| only.is_none() || r.display.device_id == only)
                        .filter_map(|r| {
                            r.model
                                .lively_info_folder_path
                                .clone()
                                .map(|f| (f, r.display.device_id.clone().unwrap_or_default()))
                        })
                        .collect();
                    if state.settings.wallpaper_arrangement != WallpaperArrangement::per {
                        targets.truncate(1);
                    }
                    for (folder, monitor) in targets {
                        set(state, Path::new(&folder), &monitor)?;
                    }
                }
                WallpaperTarget::Random => set_random(state, options.monitor)?,
                WallpaperTarget::Path(path) => set_path(state, path, options.monitor)?,
            }
            Ok(false)
        }
        Command::CloseWallpaper(options) => {
            let all = options.monitor == -1
                || state.settings.wallpaper_arrangement != WallpaperArrangement::per;
            if all {
                engine(state)?.request_close(|_| true)?;
            } else if let Some(monitor) = display(state, Some(options.monitor)) {
                engine(state)?.request_close(|s| s.device_id == Some(&monitor))?;
            }
            state.sync_layouts()?;
            Ok(false)
        }
        Command::SeekWallpaper(options) => {
            let (Some(monitor), Some(seek)) = (display(state, options.monitor), options.seek())
            else {
                return Ok(false);
            };
            let per = state.settings.wallpaper_arrangement == WallpaperArrangement::per;
            let engine = engine(state)?;
            let Some(folder) = engine
                .running
                .values()
                .find(|r| r.display.device_id.as_deref() == Some(&monitor))
                .map(|r| r.model.lively_info_folder_path.clone())
            else {
                return Ok(false);
            };
            let ids: Vec<String> = engine
                .running
                .iter()
                .filter(|(_, r)| {
                    if per {
                        r.display.device_id.as_deref() == Some(&monitor)
                    } else {
                        r.model.lively_info_folder_path == folder
                    }
                })
                .map(|(id, _)| id.clone())
                .collect();
            let (position, relative) = match seek {
                Seek::Absolute(value) => (value, false),
                Seek::Relative(value) => (value, true),
            };
            engine.seek(&ids, position, relative)?;
            Ok(false)
        }
        Command::Screenshot(options) => {
            let Some(monitor) = display(state, options.monitor) else {
                return Ok(false);
            };
            let path = std::path::absolute(options.output_path())?;
            let engine = engine(state)?;
            let Some(id) = engine
                .running
                .iter()
                .find(|(_, r)| r.display.device_id.as_deref() == Some(&monitor))
                .map(|(id, _)| id.clone())
            else {
                return Ok(false);
            };
            engine.screenshot(&id, &path.to_string_lossy())?;
            // The reply waits for the player's answer.
            let name = path
                .file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .into_owned();
            state.pending_screenshot = Some((id, name));
            Ok(false)
        }
        Command::CustomiseWallpaper(options) => {
            if let Some(assignment) = options.assignment() {
                customise(state, options.monitor, assignment)?;
            }
            Ok(false)
        }
        Command::ScreenSaver(options) => {
            if let Some(show) = options.show_request() {
                state.with_screensaver(|screensaver, state| {
                    if show {
                        let fade = options
                            .fade_in
                            .unwrap_or(state.settings.screensaver_fade_in);
                        screensaver.start(state, fade)
                    } else {
                        screensaver.request_stop(state)
                    }
                })?;
            }
            if options.configure == Some(true)
                && let Some(runner) = state.runner.as_mut()
            {
                runner.show(&[])?;
            }
            if let Some(preview) = options.preview {
                let parent = windows::Win32::Foundation::HWND(preview as isize as *mut _);
                state.with_screensaver(|screensaver, state| {
                    screensaver.show_preview(state, parent)
                })?;
            }
            Ok(false)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn paths(names: &[&str]) -> Vec<PathBuf> {
        names.iter().map(PathBuf::from).collect()
    }

    #[test]
    // CLI: setwp --file random avoids the current wallpaper and repeats across displays.
    fn random_choice_avoids_current_and_used() {
        let library = paths(&[r"C:\l\a", r"C:\l\b", r"C:\l\c"]);
        let current = [Some("c:/l/A".to_owned()), None, None, None];
        assert_eq!(
            pick_random(&library, &current),
            paths(&[r"C:\l\b", r"C:\l\a", r"C:\l\c", r"C:\l\a"])
        );
        let only = paths(&[r"C:\l\a"]);
        assert_eq!(pick_random(&only, &[Some(r"C:\l\a".to_owned())]), only);
        assert!(pick_random(&[], &[None]).is_empty());
    }

    #[test]
    // CLI: setprop values follow the control type.
    fn property_values_follow_the_control() {
        let value = |control: Value, text: &str| property_value(&control, text).unwrap();
        let slider = json!({"type":"slider","value":5,"min":0,"max":10});
        assert_eq!(value(slider.clone(), "++2"), Some((12, json!(7.0))));
        assert_eq!(value(slider.clone(), "--20"), Some((12, json!(0.0))));
        assert_eq!(value(slider, "25"), Some((12, json!(10.0))));
        let dropdown = json!({"type":"Dropdown","value":1,"items":["a","b","c"]});
        assert_eq!(value(dropdown, "++5"), Some((14, json!(2))));
        let folder = json!({"type":"folderDropdown","folder":"images"});
        assert_eq!(value(folder, "a.jpg"), Some((15, json!(r"images\a.jpg"))));
        assert_eq!(
            value(json!({"type":"checkbox"}), "True"),
            Some((18, json!(false)))
        );
        assert_eq!(value(json!({"type":"label"}), "x"), None);
    }
}
