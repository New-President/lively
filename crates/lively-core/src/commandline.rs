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
pub(crate) fn same_folder(left: &str, right: &str) -> bool {
    let normal = |path: &str| {
        let mut s = path.replace('/', "\\").to_lowercase();
        while s.len() > 3 && s.ends_with('\\') {
            s.pop();
        }
        s
    };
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
    execute_with_startup(state, args, |state, enabled| {
        system::apply_windows_startup(state.run_value(), enabled, &std::env::current_exe()?)?;
        Ok(())
    })
}

fn execute_with_startup(
    state: &mut State,
    args: &[String],
    register_startup: impl FnOnce(&State, bool) -> anyhow::Result<()>,
) -> anyhow::Result<bool> {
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
                register_startup(state, startup)?;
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
                    if !targets.is_empty() {
                        let display =
                            if state.settings.wallpaper_arrangement == WallpaperArrangement::per {
                                only.as_deref()
                            } else {
                                None
                            };
                        engine(state)?.request_close(|subject| {
                            display.is_none_or(|id| subject.device_id == Some(id))
                        })?;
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
                        let fade = resolve_screensaver_fade(
                            options.fade_in,
                            state.settings.screensaver_fade_in,
                        );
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

fn resolve_screensaver_fade(override_flag: Option<bool>, setting: bool) -> bool {
    override_flag.unwrap_or(setting)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn startup_verb_passes_true_and_false_to_registration() {
        let root = tempfile::tempdir().unwrap();
        let mut state = State::open(root.path(), true).unwrap();
        let args = |enabled: &str| vec!["app".into(), "--startup".into(), enabled.into()];
        execute_with_startup(&mut state, &args("true"), |_, _| {
            panic!("a private profile must skip the registration")
        })
        .unwrap();

        // Exercise the normal-profile decision with an in-memory registration callback.
        state.private_profile = false;
        let mut values = Vec::new();
        for input in ["true", "false"] {
            assert!(
                !execute_with_startup(&mut state, &args(input), |_, enabled| {
                    values.push(enabled);
                    Ok(())
                })
                .unwrap()
            );
        }
        assert_eq!(values, [true, false]);
    }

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
        // CLI-33: a plain index, and a relative one that runs below the first item.
        let dropdown = json!({"type":"dropdown","value":1,"items":["a","b","c"]});
        assert_eq!(value(dropdown.clone(), "2"), Some((14, json!(2))));
        assert_eq!(value(dropdown.clone(), "9"), Some((14, json!(2))));
        assert_eq!(value(dropdown, "--5"), Some((14, json!(0))));
        // CLI-34: only the exact text `true` checks the box.
        for (text, checked) in [
            ("true", true),
            ("True", false),
            ("1", false),
            ("false", false),
        ] {
            assert_eq!(
                value(json!({"type":"checkbox"}), text),
                Some((18, json!(checked))),
                "{text}"
            );
        }
        // CLI-36: text and colour are taken as written; a button needs no value.
        assert_eq!(
            value(json!({"type":"textbox"}), "two words"),
            Some((13, json!("two words")))
        );
        assert_eq!(
            value(json!({"type":"color"}), "#ff0000"),
            Some((17, json!("#ff0000")))
        );
        assert_eq!(value(json!({"type":"button"}), ""), Some((16, json!(true))));
        assert_eq!(value(json!({"type":"label"}), "x"), None);
    }

    /// A private core state with web wallpapers, which only send messages: no process starts.
    struct Fixture {
        _temp: tempfile::TempDir,
        state: State,
        sent: tokio::sync::mpsc::UnboundedReceiver<Value>,
        library: PathBuf,
    }

    impl Fixture {
        fn new(arrangement: WallpaperArrangement) -> Self {
            let temp = tempfile::tempdir().unwrap();
            let mut state = State::open(temp.path(), true).unwrap();
            state.settings.wallpaper_arrangement = arrangement;
            state.settings.audio_volume_global = 40;
            let library = PathBuf::from(state.settings.wallpaper_dir.clone().unwrap());
            let display = |index: i32| lively_models::DisplayMonitor {
                device_id: Some(format!("d{index}")),
                index,
                is_primary: index == 1,
                bounds: lively_models::Rectangle::new((index - 1) * 100, 0, 100, 100),
                ..Default::default()
            };
            let (sender, sent) = tokio::sync::mpsc::unbounded_channel();
            state.wallpapers = Some(crate::wallpapers::Wallpapers::new(
                vec![display(1), display(2)],
                Box::new(crate::wallpapers::WindowLayer),
                sender,
            ));
            Self {
                _temp: temp,
                state,
                sent,
                library,
            }
        }

        /// A web wallpaper folder with one property of every kind the tests change.
        fn wallpaper(&self, root: &Path, name: &str) -> String {
            let folder = root.join(name);
            std::fs::create_dir_all(&folder).unwrap();
            std::fs::write(folder.join("index.html"), "x").unwrap();
            std::fs::write(
                folder.join("LivelyInfo.json"),
                json!({"Type":1,"FileName":"index.html"}).to_string(),
            )
            .unwrap();
            std::fs::write(
                folder.join("LivelyProperties.json"),
                json!({"speed":{"type":"slider","value":1,"min":0,"max":10}}).to_string(),
            )
            .unwrap();
            folder.to_string_lossy().into_owned()
        }

        fn installed(&self, name: &str) -> String {
            self.wallpaper(&self.library.join(constants::WALLPAPER_INSTALL_DIR), name)
        }

        fn run(&mut self, line: &[&str]) -> anyhow::Result<bool> {
            let args: Vec<String> = line.iter().map(|&a| a.to_owned()).collect();
            execute(&mut self.state, &args)
        }

        /// What runs: display id and folder name.
        fn running(&self) -> Vec<(String, String)> {
            let mut running: Vec<_> = self
                .state
                .wallpapers
                .as_ref()
                .unwrap()
                .running
                .values()
                .map(|r| {
                    let folder = r.model.lively_info_folder_path.clone().unwrap_or_default();
                    (
                        r.display.device_id.clone().unwrap_or_default(),
                        folder.rsplit(['\\', '/']).next().unwrap().to_owned(),
                    )
                })
                .collect();
            running.sort();
            running
        }

        fn messages(&mut self) -> Vec<Value> {
            std::iter::from_fn(|| self.sent.try_recv().ok()).collect()
        }
    }

    fn on(display: &str, name: &str) -> (String, String) {
        (display.into(), name.into())
    }

    #[test]
    // CLI-06, CLI-07: a line that does not parse, or any line in exclusive mode, does nothing.
    fn unknown_and_ignored_lines() {
        let mut core = Fixture::new(WallpaperArrangement::per);
        assert!(!core.run(&["frobnicate", "--now"]).unwrap());
        core.state.exclusive_screensaver = true;
        assert!(!core.run(&["app", "--shutdown", "true"]).unwrap());
        core.run(&["--volume", "10"]).unwrap();
        assert_eq!(core.state.settings.audio_volume_global, 40);
    }

    #[test]
    // CLI-10, CLI-11, CLI-12, CLI-14, CLI-15: volume, play policy, shutdown and restart.
    fn application_options() {
        let mut core = Fixture::new(WallpaperArrangement::per);
        for (value, expected) in [("150", 100), ("-5", 95), ("+30", 100), ("0", 0), ("+7", 7)] {
            assert!(!core.run(&["--volume", value]).unwrap());
            assert_eq!(core.state.settings.audio_volume_global, expected, "{value}");
        }
        core.run(&["--play", "false"]).unwrap();
        assert!(core.state.manual_pause);
        core.run(&["--play", "true"]).unwrap();
        assert!(!core.state.manual_pause);
        assert!(!core.run(&["app", "--restart"]).unwrap());
        assert!(core.run(&["app", "--shutdown", "true"]).unwrap());
    }

    #[test]
    // CLI-16: each layout closes the wallpapers and is saved; an unknown one means per.
    fn layout_changes() {
        let mut core = Fixture::new(WallpaperArrangement::per);
        let folder = core.installed("a");
        for (value, expected) in [
            ("span", WallpaperArrangement::span),
            ("duplicate", WallpaperArrangement::duplicate),
            ("per", WallpaperArrangement::per),
            ("diagonal", WallpaperArrangement::per),
        ] {
            core.run(&["setwp", "--file", &folder]).unwrap();
            core.run(&["--layout", value]).unwrap();
            assert!(core.running().is_empty());
            let saved: lively_models::SettingsModel =
                lively_common::JsonStorage::load(&core.state.paths.user_settings_path).unwrap();
            assert_eq!(saved.wallpaper_arrangement, expected, "{value}");
        }
    }

    #[test]
    // CLI-17, CLI-18, CLI-23, CLI-24: the display index, reload, and which paths may be set.
    fn set_wallpaper_targets() {
        let mut core = Fixture::new(WallpaperArrangement::per);
        let a = core.installed("a");
        let b = core.installed("b");
        core.run(&["setwp", "--file", &a]).unwrap();
        core.run(&["setwp", "--file", &b, "--monitor", "2"])
            .unwrap();
        assert_eq!(core.running(), [on("d1", "a"), on("d2", "b")]);
        core.run(&["setwp", "--file", &a, "--monitor", "9"])
            .unwrap();
        assert_eq!(core.running(), [on("d1", "a"), on("d2", "b")]);

        core.messages();
        core.run(&["setwp", "--file", "reload", "--monitor", "2"])
            .unwrap();
        let created = core
            .messages()
            .into_iter()
            .filter(|m| m.get("create").is_some())
            .count();
        assert_eq!(created, 1);
        assert_eq!(core.running(), [on("d1", "a"), on("d2", "b")]);

        // A folder beside the library whose name starts like it is still outside.
        let root = core.library.parent().unwrap().to_path_buf();
        let outside = core.wallpaper(&root.join("LibraryElsewhere"), "c");
        assert!(core.run(&["setwp", "--file", &outside]).is_err());
        // A library item's own file is found by path, whatever its case.
        let file = Path::new(&b).join("INDEX.HTML");
        core.run(&["setwp", "--file", &file.to_string_lossy()])
            .unwrap();
        assert_eq!(core.running(), [on("d1", "b"), on("d2", "b")]);
    }

    #[test]
    // CLI-26, CLI-27: one display, or all of them with -1 or in span and duplicate.
    fn close_targets() {
        for (arrangement, monitor, left) in [
            (WallpaperArrangement::per, "2", 1),
            (WallpaperArrangement::per, "-1", 0),
            (WallpaperArrangement::duplicate, "2", 0),
            (WallpaperArrangement::span, "1", 0),
        ] {
            let mut core = Fixture::new(arrangement);
            let a = core.installed("a");
            core.run(&["setwp", "--file", &a]).unwrap();
            if arrangement == WallpaperArrangement::per {
                core.run(&["setwp", "--file", &a, "--monitor", "2"])
                    .unwrap();
            }
            core.run(&["closewp", "--monitor", monitor]).unwrap();
            assert_eq!(core.running().len(), left, "{arrangement:?} {monitor}");
        }
    }

    #[test]
    // CLI-19..22, CLI-30..32, CLI-35, CLI-37: random choice from both library folders,
    // seeking and property changes by display and layout.
    fn random_seek_and_properties() {
        let mut core = Fixture::new(WallpaperArrangement::per);
        let a = core.installed("a");
        core.wallpaper(
            &core.library.join(constants::WALLPAPER_INSTALL_TEMP_DIR),
            "temp",
        );
        core.run(&["setwp", "--file", &a]).unwrap();
        core.run(&["setwp", "--file", &a, "--monitor", "2"])
            .unwrap();
        core.run(&["setwp", "--file", "random", "--monitor", "1"])
            .unwrap();
        assert_eq!(core.running(), [on("d1", "temp"), on("d2", "a")]);
        core.run(&["setwp", "--file", "random"]).unwrap();
        assert_eq!(core.running(), [on("d1", "a"), on("d2", "temp")]);

        core.messages();
        core.run(&["setprop", "--property", "speed=++3", "--monitor", "2"])
            .unwrap();
        let sent = core.messages();
        assert_eq!(sent.len(), 1, "{sent:?}");
        assert_eq!(sent[0]["msg"]["Value"], 4.0);
        let copy = core
            .library
            .join("SaveData/wpdata/temp/2/LivelyProperties.json");
        let saved: Value = lively_common::JsonStorage::load(&copy).unwrap();
        assert_eq!(saved["speed"]["value"], 4.0);
        // Names are case sensitive.
        core.run(&["setprop", "--property", "Speed=9", "--monitor", "2"])
            .unwrap();
        assert!(core.messages().is_empty());
        core.run(&[
            "setprop",
            "--property",
            "lively_default_settings_reload=1",
            "--monitor",
            "2",
        ])
        .unwrap();
        let saved: Value = lively_common::JsonStorage::load(&copy).unwrap();
        assert_eq!(saved["speed"]["value"], 1);

        core.messages();
        // A web page can only be replayed, which is a seek to the start.
        core.run(&["seekwp", "--value", "0"]).unwrap();
        assert_eq!(core.messages().len(), 1);
        core.run(&["seekwp", "--value", "+5"]).unwrap();
        assert!(core.messages().is_empty());

        let mut all = Fixture::new(WallpaperArrangement::duplicate);
        let a = all.installed("a");
        all.run(&["setwp", "--file", &a]).unwrap();
        all.messages();
        all.run(&["seekwp", "--value", "0"]).unwrap();
        assert_eq!(all.messages().len(), 2);
        all.run(&["setprop", "--property", "speed=2"]).unwrap();
        assert_eq!(all.messages().len(), 2);
        all.run(&["setwp", "--file", "random"]).unwrap();
        // The only wallpaper there is stays.
        assert_eq!(all.running(), [on("d1", "a"), on("d2", "a")]);
    }

    fn display(index: i32, width: i32) -> lively_models::DisplayMonitor {
        lively_models::DisplayMonitor {
            device_id: Some(format!("d{index}")),
            index,
            is_primary: index == 1,
            bounds: lively_models::Rectangle::new((index - 1) * width, 0, width, 100),
            ..Default::default()
        }
    }

    /// What a `WM_DISPLAYCHANGE` does with the wallpapers.
    fn displays(core: &mut Fixture, next: &[i32], width: i32) {
        let next = next.iter().map(|&i| display(i, width)).collect();
        let errors = core.state.wallpapers.as_mut().unwrap().update_displays(
            next,
            &core.state.layouts,
            &core.state.paths,
            &core.state.settings,
            || Ok(()),
        );
        assert!(errors.is_empty(), "{errors:?}");
        core.state.sync_layouts().unwrap();
    }

    fn saved(core: &Fixture) -> Vec<String> {
        let layouts: Vec<lively_models::WallpaperLayoutModel> =
            lively_common::JsonStorage::load(&core.state.paths.wallpaper_layout_path).unwrap();
        let mut saved: Vec<_> = layouts
            .iter()
            .map(|layout| {
                format!(
                    "{} {}",
                    layout
                        .display
                        .as_ref()
                        .unwrap()
                        .device_id
                        .as_deref()
                        .unwrap(),
                    layout
                        .lively_info_path
                        .as_deref()
                        .unwrap()
                        .rsplit(['\\', '/'])
                        .next()
                        .unwrap()
                )
            })
            .collect();
        saved.sort();
        saved
    }

    #[test]
    // DISP-09, DISP-10, DISP-13: the layout file follows what runs and keeps the entry of a
    // display that is away, which gets its wallpaper back.
    fn saved_layout_follows_the_displays() {
        let mut core = Fixture::new(WallpaperArrangement::per);
        let a = core.installed("a");
        let b = core.installed("b");
        core.run(&["setwp", "--file", &a]).unwrap();
        core.run(&["setwp", "--file", &b, "--monitor", "2"])
            .unwrap();
        core.state.sync_layouts().unwrap();
        assert_eq!(saved(&core), ["d1 a", "d2 b"]);

        displays(&mut core, &[1], 100);
        assert_eq!(core.running(), [on("d1", "a")]);
        core.run(&["setwp", "--file", &b]).unwrap();
        core.state.sync_layouts().unwrap();
        assert_eq!(saved(&core), ["d1 b", "d2 b"]);

        displays(&mut core, &[1, 2], 100);
        assert_eq!(core.running(), [on("d1", "b"), on("d2", "b")]);
    }

    #[test]
    // DISP-14, DISP-15: duplicate copies follow the displays; span stays one wallpaper.
    fn duplicate_and_span_follow_the_displays() {
        let mut core = Fixture::new(WallpaperArrangement::duplicate);
        let a = core.installed("a");
        core.run(&["setwp", "--file", &a]).unwrap();
        displays(&mut core, &[1], 100);
        assert_eq!(core.running(), [on("d1", "a")]);
        displays(&mut core, &[1, 2, 3], 100);
        assert_eq!(
            core.running(),
            [on("d1", "a"), on("d2", "a"), on("d3", "a")]
        );

        let mut core = Fixture::new(WallpaperArrangement::span);
        let a = core.installed("a");
        core.run(&["setwp", "--file", &a]).unwrap();
        for (next, width) in [(&[1][..], 100), (&[1, 2], 150)] {
            displays(&mut core, next, width);
            assert_eq!(core.running().len(), 1);
        }
    }

    #[test]
    // DISP-17, DISP-18, DISP-19, START-17: what a start restores from the saved layout.
    fn restore_by_arrangement() {
        for (arrangement, expected) in [
            (WallpaperArrangement::per, vec![on("d2", "b")]),
            (WallpaperArrangement::span, vec![on("d1", "a")]),
            (
                WallpaperArrangement::duplicate,
                vec![on("d1", "a"), on("d2", "a")],
            ),
        ] {
            let mut core = Fixture::new(arrangement);
            let a = core.installed("a");
            let b = core.installed("b");
            let entry = |index, folder: &String| lively_models::WallpaperLayoutModel {
                display: Some(display(index, 100)),
                lively_info_path: Some(folder.clone()),
                ..Default::default()
            };
            // Per display: the first entry's display is not connected.
            let layouts = if arrangement == WallpaperArrangement::per {
                vec![entry(7, &a), entry(2, &b)]
            } else {
                vec![entry(1, &a), entry(2, &b)]
            };
            let errors = core.state.wallpapers.as_mut().unwrap().restore(
                &layouts,
                &core.state.paths,
                &core.state.settings,
                true,
            );
            assert!(errors.is_empty(), "{errors:?}");
            assert_eq!(core.running(), expected, "{arrangement:?}");
        }
    }

    #[test]
    // CLI-39: `screensaver --fadeIn` overrides `ScreensaverFadeIn` for that start (both true and false).
    fn screensaver_fade_flag_overrides_setting() {
        assert!(!resolve_screensaver_fade(None, false));
        assert!(resolve_screensaver_fade(None, true));
        assert!(resolve_screensaver_fade(Some(true), false));
        assert!(!resolve_screensaver_fade(Some(false), true));

        let parse = |args: &[&str]| match lively_cli::parse(args).unwrap() {
            lively_cli::Command::ScreenSaver(opts) => opts.fade_in,
            other => panic!("unexpected command: {other:?}"),
        };
        assert_eq!(parse(&["screensaver", "--show", "true"]), None);
        assert_eq!(
            parse(&["screensaver", "--show", "true", "--fadeIn", "true"]),
            Some(true)
        );
        assert_eq!(
            parse(&["screensaver", "--show", "true", "--fadeIn", "false"]),
            Some(false)
        );
    }
}
