//! Settings pages against a fake core: what is saved, read back and done.
#![cfg(windows)]
mod common;

use common::{Rig, picture, running, wallpaper};
use lively_models::{AppThemeBackground, SettingsModel};
use lively_ui::settings_controls::{self, Kind};
use lively_ui::worker::{Command, Reply};
use serde_json::{Value, json};
use std::path::{Path, PathBuf};

fn fields(settings: &SettingsModel) -> serde_json::Map<String, Value> {
    serde_json::to_value(settings)
        .unwrap()
        .as_object()
        .unwrap()
        .clone()
}

/// Names of the settings that differ.
fn changed(a: &SettingsModel, b: &SettingsModel) -> Vec<String> {
    let (a, b) = (fields(a), fields(b));
    a.iter()
        .filter(|(key, value)| b.get(*key) != Some(value))
        .map(|(key, _)| key.clone())
        .collect()
}

fn text(path: &Path) -> String {
    path.to_string_lossy().into_owned()
}

#[test]
fn audio_display_choice_survives_switching_to_all_displays() {
    use lively_models::DisplayAudioMode;

    let rig = Rig::new(|settings| settings.display_audio_output = DisplayAudioMode::all);
    let picker = |bundle: lively_ui::worker::SettingsBundle| {
        settings_controls::controls(
            &bundle.settings,
            "General",
            &bundle.resources,
            &bundle.context,
        )
        .into_iter()
        .find(|row| row.key == "SelectedAudioOutputDisplay")
        .unwrap()
    };
    assert!(!picker(rig.bundle(Command::SettingsUi)).enabled);
    assert!(picker(rig.edit("DisplayAudioOutput", "0")).enabled);
    let display = picker(rig.edit("SelectedAudioOutputDisplay", "1"));
    assert_eq!(
        display.choices[display.index as usize].value["DeviceId"],
        "display-2"
    );
    assert_eq!(
        fields(&rig.stored())["SelectedAudioOutputDisplay"]["DeviceId"],
        "display-2"
    );
    assert!(!picker(rig.edit("DisplayAudioOutput", "1")).enabled);
    assert_eq!(rig.stored().display_audio_output, DisplayAudioMode::all);
    let reopened = picker(rig.edit("DisplayAudioOutput", "0"));
    assert!(reopened.enabled);
    assert_eq!(
        reopened.choices[reopened.index as usize].value["DeviceId"],
        "display-2"
    );
}

// SET-03, SET-04, SET-27, SET-28, SET-31, SET-32, SET-35, SET-41, SET-42,
// SET-49, SET-50, SET-51, SET-52, SET-55, SET-57, SET-58, SET-61, SET-64,
// SET-65, SET-66, SET-76, SET-81, SET-82, SET-83, SET-84, SET-85: every control
// of the five pages changes exactly its own setting in the core and reads back.
#[test]
fn every_page_control_saves_and_reads_back() {
    let prepare = |settings: &mut SettingsModel| {
        // Enables the output display picker.
        settings.display_audio_output = lively_models::DisplayAudioMode::selection;
    };
    let rig = Rig::new(prepare);
    let base = rig.core().settings.clone();
    let first = rig.bundle(Command::SettingsUi);
    let mut edited = Vec::new();
    for page in settings_controls::PAGES {
        for row in
            settings_controls::controls(&first.settings, page, &first.resources, &first.context)
        {
            // Installs another build instead of saving a value; the window asks first.
            if row.key == settings_controls::RELEASE_CHANNEL {
                continue;
            }
            let input = match row.kind {
                Kind::Toggle | Kind::Check => (!row.checked).to_string(),
                Kind::Choice => ((row.index as usize + 1) % row.choices.len()).to_string(),
                Kind::Slider => (row.number.clamp(0, 99) + 1).to_string(),
                _ => continue,
            };
            rig.core().settings = base.clone();
            rig.core().log.clear();
            let before = rig.stored();
            let bundle = rig.edit(&row.key, &input);
            let after = rig.stored();
            assert_eq!(bundle.warning, None, "{}", row.key);
            assert!(
                rig.take_log().contains(&"set_settings".into()),
                "{} was not saved",
                row.key
            );
            let mut expected = vec![row.key.clone()];
            if row.key == "ApplicationThemeBackground" {
                expected.push("ApplicationThemeBackgroundPath".into());
            }
            let mut actual = changed(&before, &after);
            actual.sort();
            expected.sort();
            // The theme path may already equal the value the choice writes.
            assert!(
                actual == expected || actual == vec![row.key.clone()],
                "{}: changed {actual:?}",
                row.key
            );
            assert_eq!(changed(&after, &bundle.settings), Vec::<String>::new());
            edited.push(row.key);
        }
    }
    for key in [
        "Startup",
        "SysTrayIcon",
        "UIMode",
        "ApplicationTheme",
        "ApplicationThemeBackground",
        "Language",
        "AudioVolumeGlobal",
        "DisplayAudioOutput",
        "SelectedAudioOutputDisplay",
        "AudioOnlyOnDesktop",
        "WallpaperDirMoveExistingWallpaperNewDir",
        "AppFullscreenPause",
        "AppFocusPause",
        "BatteryPause",
        "PowerSaveModePause",
        "RemoteDesktopPause",
        "IsRestartAfterLockscreen",
        "DisplayPauseSettings",
        "ProcessMonitorAlgorithm",
        "DesktopAutoWallpaper",
        "WallpaperScaling",
        "InputForward",
        "MouseInputMovAlways",
        "VideoPlayer",
        "VideoPlayerHwAccel",
        "VideoTargetColorSpaceMode",
        "WebBrowser",
        "CefDiskCache",
        "WebDebugPort",
        "VisualizerAudioDeviceId",
        "ScreensaverIdleDelay",
        "ScreensaverLockOnResume",
        "ScreensaverFadeIn",
        "ScreensaverGlobalVolume",
        "SystemTaskbarTheme",
    ] {
        assert!(edited.iter().any(|k| k == key), "no control for {key}");
    }
}

// SET-20, SET-38, SET-59, SET-60, SET-71, SET-09, SET-73, SET-08: settings
// changed outside the five pages.
#[test]
fn window_settings_save_and_read_back() {
    let rig = Rig::new(|_| {});
    for (key, input, expected) in [
        ("ScreensaverType", "1", json!(1)),
        ("ScreensaverArragement", "2", json!(2)),
        ("RememberSelectedScreen", "false", json!(false)),
        ("ControlPanelOpened", "true", json!(true)),
        ("IsUpdatedNotify", "true", json!(true)),
        ("IsFirstRun", "false", json!(false)),
        ("WallpaperArrangement", "1", json!(1)),
    ] {
        let bundle = rig.edit(key, input);
        assert_eq!(fields(&rig.stored())[key], expected, "{key}");
        assert_eq!(fields(&bundle.settings)[key], expected, "{key}");
    }
    rig.edit("SelectedDisplay", "display-2");
    let selected = rig.stored().selected_display.unwrap();
    assert_eq!(selected.device_id.as_deref(), Some("display-2"));
}

// SET-04: a refusal by the core is shown and nothing else happens.
#[test]
fn rejected_save_has_no_effects() {
    let rig = Rig::new(|_| {});
    rig.core().running = vec![running("video", 7, "display-1")];
    rig.core().reject_settings = Some("startup integration is not connected yet".into());
    for (key, value) in [("WallpaperScaling", json!(2)), ("InputForward", json!(2))] {
        let row_value = value.clone();
        let bundle = rig.bundle(Command::SettingsUi);
        let index = settings_controls::controls(
            &bundle.settings,
            "Wallpaper",
            &bundle.resources,
            &bundle.context,
        )
        .into_iter()
        .find(|row| row.key == key)
        .unwrap()
        .choices
        .iter()
        .position(|choice| choice.value == row_value)
        .unwrap();
        let error = rig
            .send(Command::EditSetting {
                key: key.into(),
                input: index.to_string(),
            })
            .unwrap_err();
        assert_eq!(error.0, "startup integration is not connected yet");
        assert_eq!(rig.take_log(), ["set_settings rejected"]);
    }
    assert!(rig.icons.lock().unwrap().is_empty());
}

// SET-51, SET-31: WallpaperRestart closes the listed categories after saving
// and sets each remembered wallpaper again on its display.
#[test]
fn setting_change_restarts_listed_wallpapers() {
    let rig = Rig::new(|_| {});
    rig.core().running = vec![
        running("video", 7, "display-1"),
        running("web", 1, "display-2"),
        running("gif", 8, "display-2"),
    ];
    rig.choose("WallpaperScaling", json!(2));
    assert_eq!(
        rig.take_log(),
        [
            "set_settings",
            "close category 7",
            "close category 11",
            "close category 10",
            "close category 8",
            "set video on display-1",
            "set gif on display-2",
        ]
    );
    rig.choose("WebBrowser", json!(0));
    assert_eq!(
        rig.take_log(),
        [
            "set_settings",
            "close category 1",
            "close category 2",
            "close category 3",
            "close category 10",
            "set web on display-2",
        ]
    );
    // A setting without a restart leaves the wallpapers alone.
    rig.edit("AudioVolumeGlobal", "10");
    assert_eq!(rig.take_log(), ["set_settings"]);
}

#[test]
fn span_and_duplicate_restart_one_wallpaper() {
    for arrangement in [1, 2] {
        let rig = Rig::new(|settings| {
            settings.wallpaper_arrangement = lively_models::WallpaperArrangement(arrangement);
        });
        rig.core().running = vec![
            running("first", 7, "display-1"),
            running("second", 7, "display-2"),
        ];
        rig.edit("VideoPlayerHwAccel", "false");
        let sets: Vec<_> = rig
            .take_log()
            .into_iter()
            .filter(|entry| entry.starts_with("set "))
            .collect();
        assert_eq!(sets, ["set first on display-1"]);
    }
}

// SET-20: changing the layout closes everything and sets one wallpaper.
#[test]
fn arrangement_change_rearranges_wallpapers() {
    let rig = Rig::new(|_| {});
    rig.core().running = vec![
        running("first", 7, "display-2"),
        running("second", 1, "display-1"),
    ];
    rig.edit("WallpaperArrangement", "2");
    assert_eq!(
        rig.take_log(),
        ["set_settings", "close all", "set second on display-1"]
    );
}

// SET-27: icons are hidden entering mouse+keyboard and shown leaving it.
#[test]
fn input_mode_drives_desktop_icons() {
    let rig = Rig::new(|_| {});
    let calls = || rig.icons.lock().unwrap().clone();
    rig.choose("InputForward", json!(2));
    assert_eq!(calls(), [false]);
    rig.choose("InputForward", json!(2));
    assert_eq!(calls(), [false]);
    rig.choose("InputForward", json!(0));
    assert_eq!(calls(), [false, true]);
    rig.choose("InputForward", json!(1));
    assert_eq!(calls(), [false, true]);
}

// SET-03, L10N-04: the next reply carries the new catalogue.
#[test]
fn language_change_reloads_texts() {
    let rig = Rig::new(|_| {});
    let english = rig.bundle(Command::SettingsUi);
    let german = rig.choose("Language", json!("de-DE"));
    assert_eq!(rig.stored().language.as_deref(), Some("de-DE"));
    let title = |bundle: &lively_ui::worker::SettingsBundle| {
        bundle.resources.get("TitleGeneral").to_owned()
    };
    assert_eq!(title(&english), "General");
    assert_eq!(title(&german), "Allgemein");
    let first_label = |bundle: &lively_ui::worker::SettingsBundle| {
        settings_controls::controls(
            &bundle.settings,
            "Screensaver",
            &bundle.resources,
            &bundle.context,
        )[1]
        .label
        .clone()
    };
    assert_ne!(first_label(&english), first_label(&german));
}

// L10N-06: a malformed language code in the saved settings is ignored and the texts in use
// stay, as upstream's SetCulture returns without changing the language; an unsupported but
// well-formed one such as xx-XX falls back to English. Driven through the worker that answers
// every settings read.
#[test]
fn invalid_saved_language_keeps_the_texts_in_use() {
    let title = |bundle: &lively_ui::worker::SettingsBundle| {
        bundle.resources.get("TitleGeneral").to_owned()
    };
    let rig = Rig::new(|_| {});
    assert_eq!(title(&rig.bundle(Command::SettingsUi)), "General");
    rig.choose("Language", json!("de-DE"));
    assert_eq!(title(&rig.bundle(Command::SettingsUi)), "Allgemein");
    // Malformed: German stays.
    rig.core().settings.language = "not a culture".into();
    assert_eq!(title(&rig.bundle(Command::SettingsUi)), "Allgemein");
    // An edit made while the stored code is malformed is validated against the same texts.
    assert_eq!(title(&rig.edit("WallpaperArrangement", "0")), "Allgemein");
    // Well-formed but unsupported: English.
    rig.core().settings.language = "xx-XX".into();
    assert_eq!(title(&rig.bundle(Command::SettingsUi)), "General");
    // Back to a supported language.
    rig.core().settings.language = "fr-FR".into();
    let french = lively_ui::Resources::load("fr-FR").unwrap();
    assert_eq!(
        title(&rig.bundle(Command::SettingsUi)),
        french.get("TitleGeneral")
    );

    // Before any language was applied, a malformed code leaves the system's language.
    let fresh = Rig::new(|settings| settings.language = Some("not a culture".into()));
    let preferred = lively_ui::localization::preferred_ui_languages().unwrap();
    let system =
        lively_ui::Resources::load(&lively_ui::localization::resolve_culture("", &preferred))
            .unwrap();
    assert_eq!(
        title(&fresh.bundle(Command::SettingsUi)),
        system.get("TitleGeneral")
    );
}

// L10N-06: a malformed language never makes the wallpaper metadata texts fail.
#[test]
fn invalid_saved_language_does_not_fail_metadata_texts() {
    use lively_ui::localization::metadata_culture;
    let culture = metadata_culture("not a culture");
    assert!(!culture.is_empty());
    let temp = tempfile::tempdir().unwrap();
    let file = temp.path().join("LivelyInfo.loc.json");
    std::fs::write(&file, r#"{"Languages":{"de":{"Title":"Titel"}}}"#).unwrap();
    // The file is readable: a supported code finds its texts, the malformed one finds none.
    assert!(
        lively_common::localization::load_localized_info(&file, "de-DE")
            .unwrap()
            .is_some()
    );
    assert!(
        lively_common::localization::load_localized_info(&file, &culture)
            .unwrap()
            .is_none()
    );
    let rig = Rig::new(|settings| settings.language = Some("not a culture".into()));
    match rig
        .send(Command::AddUrl {
            address: "example.com/page".into(),
        })
        .unwrap()
    {
        Reply::Created(entry) => assert_eq!(entry.title, "Created"),
        other => panic!("{other:?}"),
    }
}

// SET-21, SET-43, LIB-31: the address is remembered and typed by the upstream rule.
#[test]
fn added_address_is_saved_and_typed() {
    let rig = Rig::new(|_| {});
    let create = |address: &str| {
        match rig
            .send(Command::AddUrl {
                address: address.into(),
            })
            .unwrap()
        {
            Reply::Created(entry) => assert_eq!(entry.title, "Created"),
            other => panic!("{other:?}"),
        }
        rig.take_log()
    };
    let log = create("example.com/page");
    let saved = rig.stored().saved_url.unwrap();
    assert_eq!(saved, "https://example.com/page");
    assert_eq!(log, ["set_settings".into(), format!("create 3 {saved}")]);
    assert!(rig.stored().auto_detect_online_streams);
    for detect in [true, false] {
        rig.core().settings.auto_detect_online_streams = detect;
        for (address, stream) in [
            ("https://www.youtube.com/watch?v=aqz-KE-bpKQ", true),
            ("https://youtu.be/aqz-KE-bpKQ", true),
            ("https://www.youtube.com/watch?v=short", false),
            ("https://www.youtube.com/@channel", false),
            ("https://www.bilibili.com/video/BV1234567890", true),
            ("https://www.bilibili.com/anime", false),
            ("https://example.test/video/BV1234567890", false),
        ] {
            let category = if detect && stream { 10 } else { 3 };
            assert_eq!(create(address)[1], format!("create {category} {address}"));
        }
    }
}

// Dependency on the core: creating wallpapers may be unimplemented.
#[test]
fn unimplemented_create_is_reported() {
    let rig = Rig::new(|_| {});
    rig.core().create_unimplemented = true;
    let error = rig
        .send(Command::AddUrl {
            address: "https://example.com".into(),
        })
        .unwrap_err();
    assert_eq!(error.0, "requires staged preview acceptance");
}

// SET-31, SET-35: a player that is not installed is refused, not saved.
#[test]
fn missing_player_is_not_saved() {
    let rig = Rig::new(|_| {});
    let empty = rig.data.path().join("core");
    std::fs::create_dir_all(&empty).unwrap();
    rig.core().base_directory = text(&empty);
    let before = rig.stored();
    let bundle = rig.choose("VideoPlayer", json!(6));
    assert_eq!(bundle.context.plugin_missing, Some("VideoPlayer"));
    assert_eq!(rig.stored().video_player, before.video_player);
    assert!(rig.take_log().is_empty());
}

#[test]
fn debugger_and_log_export() {
    let rig = Rig::new(|_| {});
    rig.send(Command::ShowDebugger).unwrap();
    assert_eq!(rig.take_log(), ["show_debugger"]);
    let logs = rig.data.path().join("logs");
    std::fs::create_dir_all(&logs).unwrap();
    std::fs::write(logs.join("core.txt"), "line").unwrap();
    let filename = lively_ui::shell::log_file_name();
    let stamp = filename
        .strip_prefix("lively_log_")
        .and_then(|name| name.strip_suffix(".zip"))
        .unwrap();
    let (date, time) = stamp.split_once('_').unwrap();
    assert_eq!((date.len(), time.len()), (8, 6));
    assert!(
        date.bytes()
            .chain(time.bytes())
            .all(|byte| byte.is_ascii_digit())
    );
    let destination = rig.data.path().join(filename);
    rig.send(Command::ExportLogs {
        destination: destination.clone(),
    })
    .unwrap();
    let extracted = rig.data.path().join("exported");
    lively_common::archive::extract(&destination, &extracted, false).unwrap();
    assert_eq!(
        std::fs::read_to_string(extracted.join("logs/core.txt")).unwrap(),
        "line"
    );
}

/// A library with one wallpaper and its saved properties.
fn fill_library(root: &Path) {
    wallpaper(&root.join("wallpapers/one"), "One");
    std::fs::create_dir_all(root.join("SaveData/wptmp/temp")).unwrap();
    std::fs::write(root.join("SaveData/wptmp/temp/t.txt"), "t").unwrap();
    std::fs::create_dir_all(root.join("SaveData/wpdata/one")).unwrap();
    std::fs::write(root.join("SaveData/wpdata/one/LivelyProperties.json"), "{}").unwrap();
    std::fs::write(root.join("unrelated.txt"), "keep").unwrap();
}

// SET-40, SET-41
#[test]
fn wallpaper_folder_moves_with_the_library() {
    let rig = Rig::new(|_| {});
    let old = PathBuf::from(rig.stored().wallpaper_dir.unwrap());
    fill_library(&old);
    let new = rig.data.path().join("Moved");
    let bundle = rig.bundle(Command::MoveWallpaperDir {
        chosen: new.clone(),
    });
    assert_eq!(bundle.warning, None);
    assert_eq!(rig.stored().wallpaper_dir, Some(text(&new)));
    assert!(new.join("wallpapers/one/LivelyInfo.json").is_file());
    assert!(
        new.join("SaveData/wpdata/one/LivelyProperties.json")
            .is_file()
    );
    // LIB-54: the temporary items travel too, and the old folders go; the root and the
    // files in it stay.
    assert!(new.join("SaveData/wptmp/temp/t.txt").is_file());
    for part in ["wallpapers", "SaveData/wptmp", "SaveData/wpdata"] {
        assert!(!old.join(part).exists(), "{part} of the old folder");
    }
    assert!(old.join("unrelated.txt").is_file());
    assert_eq!(rig.take_log(), ["close all", "set_settings"]);
}

// SET-41
#[test]
fn wallpaper_folder_can_change_without_moving() {
    let rig = Rig::new(|settings| {
        settings.wallpaper_dir_move_existing_wallpaper_new_dir = false;
    });
    let old = PathBuf::from(rig.stored().wallpaper_dir.unwrap());
    fill_library(&old);
    let new = rig.data.path().join("Fresh");
    rig.bundle(Command::MoveWallpaperDir {
        chosen: new.clone(),
    });
    assert_eq!(rig.stored().wallpaper_dir, Some(text(&new)));
    assert!(old.join("wallpapers/one/LivelyInfo.json").is_file());
    assert!(!new.join("wallpapers/one").exists());
    // LIB-54: the three folders exist and are empty, nothing of the old library is deleted.
    for part in ["wallpapers", "SaveData/wptmp", "SaveData/wpdata"] {
        assert!(new.join(part).is_dir(), "{part} was not created");
        assert_eq!(
            std::fs::read_dir(new.join(part)).unwrap().count(),
            0,
            "{part}"
        );
        assert!(old.join(part).is_dir(), "{part} of the old folder");
    }
    assert!(old.join("SaveData/wptmp/temp/t.txt").is_file());
    assert_eq!(rig.take_log(), ["close all", "set_settings"]);
}

// SET-40: a move that fails leaves the old folder in use and intact.
#[test]
fn failed_wallpaper_move_keeps_the_old_folder() {
    let rig = Rig::new(|_| {});
    let old = PathBuf::from(rig.stored().wallpaper_dir.unwrap());
    fill_library(&old);
    let intact = || {
        old.join("wallpapers/one/LivelyInfo.json").is_file()
            && old
                .join("SaveData/wpdata/one/LivelyProperties.json")
                .is_file()
    };

    // The copy fails after the wallpapers were already copied.
    let partial = rig.data.path().join("Partial");
    std::fs::create_dir_all(partial.join("SaveData/wpdata/one")).unwrap();
    rig.send(Command::MoveWallpaperDir {
        chosen: partial.clone(),
    })
    .unwrap_err();
    assert!(intact());
    assert!(!partial.join("wallpapers").exists(), "partial copy remains");
    assert!(partial.join("SaveData/wpdata/one").is_dir(), "not ours");
    assert_eq!(rig.stored().wallpaper_dir, Some(text(&old)));
    assert!(rig.take_log().is_empty());

    // The core refuses the new path after the copy.
    rig.core().reject_settings = Some("refused".into());
    let refused = rig.data.path().join("Refused");
    let error = rig
        .send(Command::MoveWallpaperDir {
            chosen: refused.clone(),
        })
        .unwrap_err();
    assert_eq!(error.0, "refused");
    assert!(intact());
    assert!(!refused.exists());
    assert_eq!(rig.stored().wallpaper_dir, Some(text(&old)));

    // A folder inside the library is refused outright.
    rig.send(Command::MoveWallpaperDir {
        chosen: old.join("wallpapers/one/inside"),
    })
    .unwrap_err();
    assert!(intact());
}

// THEME-09, THEME-10, THEME-11, THEME-14, THEME-15, SET-75, SET-76
#[test]
fn picture_theme_is_added_shown_and_deleted() {
    let rig = Rig::new(|_| {});
    assert!(rig.bundle(Command::SettingsUi).background.is_none());
    let source = rig.data.path().join("source/sky.png");
    picture(&source);
    let added = rig.bundle(Command::AddTheme { picture: source });
    assert!(added.background.is_some());
    let stored = rig.stored();
    assert_eq!(
        stored.application_theme_background,
        AppThemeBackground::custom
    );
    let folder = PathBuf::from(stored.application_theme_background_path.unwrap());
    assert!(folder.starts_with(rig.data.path()));
    assert!(folder.join("theme.json").is_file() && folder.join("sky.png").is_file());
    assert_eq!(added.context.themes.len(), 1);

    let removed = rig.bundle(Command::DeleteTheme);
    assert!(removed.background.is_none() && removed.context.themes.is_empty());
    assert!(!folder.exists());
    assert_eq!(
        rig.stored().application_theme_background,
        AppThemeBackground::default_mica
    );
    rig.send(Command::DeleteTheme).unwrap_err();
}

#[test]
fn legacy_acrylic_background_loads_as_the_default_choice() {
    let rig = Rig::new(|settings| {
        settings.application_theme_background = AppThemeBackground::default_acrylic;
    });
    let loaded = rig.bundle(Command::SettingsUi);
    assert_eq!(
        loaded.settings.application_theme_background,
        AppThemeBackground::default_acrylic
    );
    assert!(loaded.background.is_none());
    let picker = settings_controls::controls(
        &loaded.settings,
        "General",
        &loaded.resources,
        &loaded.context,
    )
    .into_iter()
    .find(|row| row.key == "ApplicationThemeBackground")
    .unwrap();
    assert_eq!(picker.index, 0);
    assert_eq!(picker.choices[0].value, "");
}

// THEME-16, THEME-17, THEME-18
#[test]
fn dynamic_theme_follows_the_primary_wallpaper() {
    let rig = Rig::new(|settings| {
        settings.application_theme_background = AppThemeBackground::dynamic;
    });
    assert!(rig.bundle(Command::SettingsUi).background.is_none());

    let folder = rig.data.path().join("Library/wallpapers/plain");
    wallpaper(&folder, "Plain");
    rig.core().running = vec![running(&text(&folder), 1, "display-1")];
    rig.take_log();
    assert!(rig.bundle(Command::SettingsUi).background.is_some());
    assert_eq!(rig.take_log(), ["screenshot display-1"]);
    let cached = rig
        .data
        .path()
        .join("temp/Lively Wallpaper Rust/themes/plain.jpg");
    assert!(
        cached.is_file(),
        "the screenshot cache stays in the test folder"
    );
    // The second time the cached screenshot is used.
    assert!(rig.bundle(Command::SettingsUi).background.is_some());
    assert!(rig.take_log().is_empty());

    let themed = rig.data.path().join("Library/wallpapers/themed");
    wallpaper(&themed, "Themed");
    picture(&themed.join("lively_theme/back.png"));
    std::fs::write(
        themed.join("lively_theme/theme.json"),
        json!({ "Name": "Own", "File": "back.png", "Type": 0 }).to_string(),
    )
    .unwrap();
    rig.core().running = vec![running(&text(&themed), 1, "display-1")];
    assert!(rig.bundle(Command::SettingsUi).background.is_some());
    assert!(rig.take_log().is_empty());

    // Nothing on the primary display: no picture.
    rig.core().running = vec![running(&text(&themed), 1, "display-2")];
    assert!(rig.bundle(Command::SettingsUi).background.is_none());
}

// UI-47: changing `CefDiskCache` or `WebDebugPort` surfaces the restart-required action,
// and pressing it restarts running web wallpapers and clears the flag.
#[test]
fn web_setting_change_requires_and_performs_web_wallpaper_restart() {
    let rig = Rig::new(|_| {});
    rig.core().running = vec![
        running("web-one", 1, "display-1"),
        running("video-two", 7, "display-2"),
    ];
    let initial = rig.bundle(Command::SettingsUi);
    assert!(!initial.context.web_restart_needed);

    let after_cache = rig.edit("CefDiskCache", "true");
    assert!(after_cache.context.web_restart_needed);
    let rows = settings_controls::controls(
        &after_cache.settings,
        "Wallpaper",
        &after_cache.resources,
        &after_cache.context,
    );
    assert!(rows.iter().any(|row| row.key == "wallpapers:restart-web"));
    rig.take_log();

    let restarted = rig.bundle(Command::RestartWebWallpapers);
    assert!(!restarted.context.web_restart_needed);
    assert_eq!(
        rig.take_log(),
        [
            "close category 1",
            "close category 2",
            "close category 3",
            "close category 10",
            "set web-one on display-1",
        ]
    );

    let after_debug = rig.edit("WebDebugPort", "true");
    assert!(after_debug.context.web_restart_needed);
}

// SCR-32: Control Panel Screensaver tab refreshes display tiles when running wallpapers
// and the display list change against the core.
#[test]
fn screensaver_tab_refreshes_on_wallpaper_and_display_changes() {
    use lively_models::{ScreensaverType, WallpaperArrangement};
    use lively_ui::screensaver as saver;

    let rig = Rig::new(|settings| {
        settings.screensaver_type = ScreensaverType::wallpaper;
        settings.wallpaper_arrangement = WallpaperArrangement::per;
    });
    let thumb_a = rig.data.path().join("thumbs/a.png");
    let thumb_b = rig.data.path().join("thumbs/b.png");
    picture(&thumb_a);
    picture(&thumb_b);

    let fetch_tab = |rig: &Rig| -> lively_ui::worker::ScreensaverTab {
        let bundle = rig.bundle(Command::SettingsUi);
        let running_list = match rig.send(Command::Running).unwrap() {
            Reply::Running(list) => list,
            other => panic!("expected running list, got {other:?}"),
        };
        let running: Vec<saver::Running> = running_list
            .iter()
            .filter_map(|w| {
                Some(saver::Running {
                    device_id: w.screen.as_ref()?.device_id.clone(),
                    pictures: saver::Pictures {
                        preview: Some(w.preview_path.clone()),
                        thumbnail: Some(w.thumbnail_path.clone()),
                    },
                })
            })
            .collect();
        let displays: Vec<_> = bundle.context.displays.iter().map(saver::monitor).collect();
        let req = saver::Request {
            action: saver::Action::Show,
            kind: bundle.settings.screensaver_type,
            wallpaper_arrangement: bundle.settings.wallpaper_arrangement,
            screensaver_arrangement: bundle.settings.screensaver_arragement,
            displays,
            selected: 0,
            running,
        };
        match rig.send(Command::ScreensaverTab(Box::new(req))).unwrap() {
            Reply::ScreensaverTab(tab) => *tab,
            other => panic!("expected screensaver tab, got {other:?}"),
        }
    };

    // Initial state: 2 displays, no running wallpapers -> both tiles empty.
    let initial = fetch_tab(&rig);
    assert_eq!(initial.tiles.len(), 2);
    assert!(initial.tiles.iter().all(|(_, pic)| pic.is_none()));

    // Running wallpaper added on display-1 -> tile 0 updates with decoded thumbnail.
    let mut wp1 = running("wp1", 1, "display-1");
    wp1.thumbnail_path = text(&thumb_a);
    rig.core().running = vec![wp1];
    rig.core().wallpapers_changed();
    let after_wp = fetch_tab(&rig);
    assert_eq!(after_wp.tiles.len(), 2);
    assert!(after_wp.tiles[0].1.is_some());
    assert!(after_wp.tiles[1].1.is_none());

    // Display list grows to 3 and display-3 gets a running wallpaper -> 3 tiles with previews on 1 & 3.
    let mut wp3 = running("wp3", 1, "display-3");
    wp3.thumbnail_path = text(&thumb_b);
    {
        let mut core = rig.core();
        core.display_count = Some(3);
        core.running.push(wp3);
        core.displays_changed();
        core.wallpapers_changed();
    }
    let after_disp = fetch_tab(&rig);
    assert_eq!(after_disp.tiles.len(), 3);
    assert!(after_disp.tiles[0].1.is_some());
    assert!(after_disp.tiles[1].1.is_none());
    assert!(after_disp.tiles[2].1.is_some());
}
