//! Control types, ranges, dependencies and texts of the settings pages.
use lively_models::{SettingsModel, ThemeModel, WallpaperType};
use lively_ui::localization::{
    NAV, TEXTS, resolve_culture, set_culture_with_preferred, text, wallpaper_type_label,
};
use lively_ui::settings_controls::{Context, Control, Kind, PAGES, controls, edit, missing_plugin};
use lively_ui::{Resources, themes, thumbnails};

fn resources(culture: &str) -> Resources {
    Resources::load(culture).unwrap()
}

fn context() -> Context {
    Context {
        displays: (1..=2)
            .map(|index| lively_ipc::display::ScreenData {
                device_id: format!("display-{index}"),
                display_name: format!("Display {index}"),
                index,
                is_primary: index == 1,
                ..Default::default()
            })
            .collect(),
        taskbar_supported: true,
        ..Default::default()
    }
}

fn row(settings: &SettingsModel, context: &Context, key: &str) -> Option<Control> {
    let resources = resources("en-US");
    PAGES
        .iter()
        .flat_map(|page| controls(settings, page, &resources, context))
        .find(|row| row.key == key)
}

#[test]
fn the_release_channel_is_on_the_updates_page_and_hidden_in_store() {
    let settings = SettingsModel::default();
    let mut machine = context();
    let english = resources("en-US");
    for (beta, about_the_other) in [
        (false, "Beta: Get early features"),
        (true, "Stable: Return to the regular"),
    ] {
        machine.beta_build = beta;
        let rows = controls(&settings, "Updates", &english, &machine);
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].label, "Release channel");
        assert_eq!(rows[0].index, i32::from(beta));
        let labels: Vec<_> = rows[0].choices.iter().map(|c| c.label.as_str()).collect();
        assert_eq!(labels, ["Stable", "Beta"]);
        assert!(rows[0].description.starts_with(about_the_other));
        // It installs another build and is never written to the settings.
        assert!(edit(&settings, "ReleaseChannel", "1", &english, &machine).is_err());
    }
    machine.packaged = true;
    assert!(row(&settings, &machine, "ReleaseChannel").is_none());
}

// L10N-01: every label, description and button resolves to upstream text.
#[test]
fn every_text_comes_from_the_language_files() {
    let english = resources("en-US");
    for (_, key) in NAV.iter().chain(TEXTS) {
        assert!(
            key.starts_with('=') || english.contains(key),
            "missing resource {key}"
        );
        assert!(!text(&english, key).is_empty());
    }
    // A label that is a resource key would show the key itself.
    for page in PAGES {
        for row in controls(&SettingsModel::default(), page, &english, &context()) {
            for shown in [&row.label, &row.description, &row.action] {
                assert!(!english.contains(shown), "raw key {shown} on {page}");
                assert!(
                    !["Header", "Content", "Text", "Message", "Description"]
                        .iter()
                        .any(|suffix| shown.ends_with(&format!(".{suffix}"))),
                    "unresolved {shown} on {page}"
                );
            }
        }
    }
}

// L10N-02, L10N-03: the OS language is used when none is set, and anything
// unsupported falls back to English.
#[test]
fn culture_selection_falls_back_to_english() {
    let preferred = vec!["de-DE".to_owned()];
    assert_eq!(resolve_culture("", &preferred), "de-DE");
    assert_eq!(resolve_culture("ja-JP", &preferred), "ja-JP");
    assert_eq!(resolve_culture("xx-XX", &preferred), "en-US");
    assert_eq!(resolve_culture("", &[]), "en-US");
}

// L10N-02, L10N-09
#[test]
fn language_list_and_translation_link() {
    let choices = row(&SettingsModel::default(), &context(), "Language")
        .unwrap()
        .choices;
    assert_eq!(choices[0].label, "Same as System");
    assert_eq!(choices[0].value, "");
    let listed: Vec<_> = choices[1..]
        .iter()
        .map(|choice| (choice.label.as_str(), choice.value.as_str().unwrap()))
        .collect();
    assert_eq!(listed, lively_common::localization::LANGUAGES.to_vec());
    let link = "link:https://rocksdanister.github.io/lively/translation";
    assert!(row(&SettingsModel::default(), &context(), link).is_some());
}

// SCR-01, SET-61: the idle choices and their order.
#[test]
fn idle_delay_choices() {
    let row = row(
        &SettingsModel::default(),
        &context(),
        "ScreensaverIdleDelay",
    )
    .unwrap();
    let minutes: Vec<_> = row
        .choices
        .iter()
        .map(|choice| choice.value.as_i64().unwrap())
        .collect();
    assert_eq!(minutes, [0, 1, 2, 3, 5, 10, 15, 20, 25, 30, 45, 60, 120]);
}

#[test]
fn sliders_accept_only_volume_range() {
    let settings = SettingsModel::default();
    let english = resources("en-US");
    for key in ["AudioVolumeGlobal", "ScreensaverGlobalVolume"] {
        assert_eq!(row(&settings, &context(), key).unwrap().kind, Kind::Slider);
        for bad in ["-1", "101", "1.5", ""] {
            assert!(edit(&settings, key, bad, &english, &context()).is_err());
        }
        for good in ["0", "100"] {
            assert!(edit(&settings, key, good, &english, &context()).is_ok());
        }
    }
}

#[test]
fn dependent_controls_are_disabled() {
    let english = resources("en-US");
    let mut settings = SettingsModel {
        app_fullscreen_pause: lively_models::AppRules::ignore,
        ..Default::default()
    };
    // AppFocus only matters while fullscreen apps pause.
    assert!(!row(&settings, &context(), "AppFocusPause").unwrap().enabled);
    assert!(edit(&settings, "AppFocusPause", "0", &english, &context()).is_err());
    settings.app_fullscreen_pause = lively_models::AppRules::pause;
    assert!(row(&settings, &context(), "AppFocusPause").unwrap().enabled);

    // The output display matters only for per-display audio.
    let output = |settings: &SettingsModel| {
        row(settings, &context(), "SelectedAudioOutputDisplay")
            .unwrap()
            .enabled
    };
    settings.display_audio_output = lively_models::DisplayAudioMode::all;
    assert!(!output(&settings));
    settings.display_audio_output = lively_models::DisplayAudioMode::selection;
    assert!(output(&settings));
}

#[test]
fn conditional_cards() {
    let mut settings = SettingsModel::default();
    let mut machine = context();
    let has = |settings: &SettingsModel, machine: &Context, key: &str| {
        row(settings, machine, key).is_some()
    };
    // SET-58: hidden where Windows does not support it.
    assert!(has(&settings, &machine, "SystemTaskbarTheme"));
    machine.taskbar_supported = false;
    assert!(!has(&settings, &machine, "SystemTaskbarTheme"));
    // THEME-11, THEME-12: folder and delete actions for user themes only.
    assert!(!has(&settings, &machine, "theme:delete"));
    machine.themes = vec![themes::Theme {
        directory: "C:/themes/one".into(),
        name: "One".into(),
        description: String::new(),
        picture: None,
    }];
    themes::select(&mut settings, 2, &machine.themes);
    assert!(has(&settings, &machine, "theme:delete"));
    assert!(has(&settings, &machine, "theme:show"));
    // THEME-13
    assert!(has(&settings, &machine, "theme:colors"));
    assert!(!has(&settings, &machine, "wallpapers:restart-music"));
    machine.music_restart_needed = true;
    assert!(has(&settings, &machine, "wallpapers:restart-music"));
}

// THEME-05, THEME-08
#[test]
fn theme_list_order_and_reselection() {
    let folder = tempfile::tempdir().unwrap();
    for (name, age) in [("newer", 10), ("older", 100)] {
        let theme = folder.path().join(name);
        std::fs::create_dir(&theme).unwrap();
        lively_common::JsonStorage::store(
            theme.join("theme.json"),
            &ThemeModel {
                name: Some(name.into()),
                ..Default::default()
            },
        )
        .unwrap();
        set_age(&theme, age);
    }
    // THEME-06: no theme.json, no entry.
    std::fs::create_dir(folder.path().join("broken")).unwrap();
    let list = themes::list(folder.path());
    let names: Vec<_> = list.iter().map(|theme| theme.name.as_str()).collect();
    assert_eq!(names, ["older", "newer"]);

    let machine = Context {
        themes: list,
        ..context()
    };
    let mut settings = SettingsModel::default();
    let choices = row(&settings, &machine, "ApplicationThemeBackground")
        .unwrap()
        .choices;
    let labels: Vec<_> = choices.iter().map(|choice| choice.label.as_str()).collect();
    assert_eq!(labels, ["Default", "Dynamic", "older", "newer"]);
    themes::select(&mut settings, 3, &machine.themes);
    assert_eq!(themes::selected(&settings, &machine.themes), 3);
    // The folder is gone: "Default".
    assert_eq!(themes::selected(&settings, &machine.themes[..1]), 0);
}

fn set_age(folder: &std::path::Path, seconds: u64) {
    use std::os::windows::fs::OpenOptionsExt;
    // FILE_FLAG_BACKUP_SEMANTICS opens a directory.
    let handle = std::fs::OpenOptions::new()
        .write(true)
        .custom_flags(0x0200_0000)
        .open(folder)
        .unwrap();
    handle
        .set_modified(std::time::SystemTime::now() - std::time::Duration::from_secs(seconds))
        .unwrap();
}

// THEME-10: only pictures, copied into their own folder.
#[test]
fn only_pictures_become_themes() {
    let folder = tempfile::tempdir().unwrap();
    let source = folder.path().join("notes.txt");
    std::fs::write(&source, "x").unwrap();
    let store = folder.path().join("themes");
    assert!(themes::create(&store, &source).is_err());
    assert!(themes::list(&store).is_empty());
    // A folder outside the theme store is never removed.
    assert!(themes::delete(&store, folder.path()).is_err());
    assert!(source.is_file());
}

// UI-46: the video player list offers Lively's own player, which stands in for mpv (5), wmf,
// libVlc and vlc; the deprecated libmpv, libmpv
// (external) and in-process libvlc values are not listed.
#[test]
fn deprecated_video_players_are_not_listed() {
    let control = row(&SettingsModel::default(), &context(), "VideoPlayer").unwrap();
    let values: Vec<_> = control.choices.iter().map(|c| c.value.clone()).collect();
    assert_eq!(
        values,
        [5, 0, 2, 6].map(serde_json::Value::from),
        "{:?}",
        control.choices.iter().map(|c| &c.label).collect::<Vec<_>>()
    );
}

// PKG-04: a folder to show goes through the path lookup first. Only the failing half can run
// here: showing an existing folder would start Explorer.
#[test]
fn a_folder_to_show_must_exist() {
    let temp = tempfile::tempdir().unwrap();
    assert_eq!(
        lively_ui::shell::resolve_path(temp.path()).unwrap(),
        temp.path()
    );
    let file = temp.path().join("a.txt");
    std::fs::write(&file, "x").unwrap();
    assert_eq!(lively_ui::shell::resolve_path(&file).unwrap(), file);
    let absent = temp.path().join("absent");
    assert!(lively_ui::shell::resolve_path(&absent).is_err());
    // Neither action starts Explorer for a path that is not there.
    let error = lively_ui::shell::open_folder(&absent).unwrap_err();
    assert!(error.0.contains("absent"), "{error:?}");
    assert!(lively_ui::shell::reveal(&absent).is_err());
    // The library folder and a theme's folder are shown this way; web pages are not.
    for key in ["WallpaperDir:open", "theme:show"] {
        assert!(lively_ui::shell::opens_folder(key), "{key}");
    }
    for key in ["theme:colors", "link:https://example.com", "debug:show"] {
        assert!(!lively_ui::shell::opens_folder(key), "{key}");
    }
}

// UI-37: the volume sliders run 0 to 100 and show a speaker that gains a wave per quarter.
#[test]
fn volume_glyph_follows_the_level() {
    use lively_ui::settings_controls::volume_glyph;
    let glyphs: Vec<_> = [0, 1, 25, 26, 50, 51, 75, 76, 100]
        .map(|volume| volume_glyph(volume) as u32)
        .into();
    assert_eq!(
        glyphs,
        [
            0xE74F, 0xE992, 0xE992, 0xE993, 0xE993, 0xE994, 0xE994, 0xE995, 0xE995
        ]
    );
    // The slider cannot leave its range.
    assert_eq!(volume_glyph(-5), volume_glyph(0));
    assert_eq!(volume_glyph(500), volume_glyph(100));
    // Both sliders carry the glyph of their stored level, and nothing else does.
    let settings = SettingsModel {
        audio_volume_global: 40,
        screensaver_global_volume: 80,
        ..Default::default()
    };
    let glyph = |key: &str| row(&settings, &context(), key).unwrap().glyph;
    assert_eq!(glyph("AudioVolumeGlobal"), "\u{E993}");
    assert_eq!(glyph("ScreensaverGlobalVolume"), "\u{E995}");
    assert_eq!(glyph("Language"), "");
    // While the slider is dragged the window follows with the same thresholds.
    let slint = std::fs::read_to_string(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("ui/settings.slint"),
    )
    .unwrap();
    let line = slint
        .lines()
        .find(|line| line.contains("slider.value == 0"))
        .expect("the live glyph");
    let marks = [
        "== 0", "E74F", "<= 25", "E992", "<= 50", "E993", "<= 75", "E994", "E995",
    ];
    let mut at = 0;
    for mark in marks {
        at += line[at..]
            .find(mark)
            .unwrap_or_else(|| panic!("{mark} in {line}"));
    }
}

#[test]
fn missing_plugin_only_on_a_new_pick() {
    let before = SettingsModel::default();
    let machine = Context {
        missing_video_players: vec![before.video_player.0, 6],
        ..context()
    };
    assert_eq!(missing_plugin(&before, &before, &machine), None);
    let mut after = before.clone();
    after.video_player = lively_models::LivelyMediaPlayer(6);
    assert_eq!(
        missing_plugin(&before, &after, &machine),
        Some("VideoPlayer")
    );
}

#[test]
fn preview_clip_frames_are_small_and_timed() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("preview.gif");
    {
        let file = std::fs::File::create(&path).unwrap();
        let mut encoder = image::codecs::gif::GifEncoder::new(file);
        for (shade, delay) in [(0, 200), (255, 0)] {
            let frame = image::RgbaImage::from_pixel(480, 270, image::Rgba([shade, 0, 0, 255]));
            encoder
                .encode_frame(image::Frame::from_parts(
                    frame,
                    0,
                    0,
                    image::Delay::from_numer_denom_ms(delay, 1),
                ))
                .unwrap();
        }
    }
    let frames = thumbnails::animation(&path).unwrap();
    assert_eq!(frames.len(), 2);
    assert_eq!((frames[0].image.width, frames[0].image.height), (240, 135));
    assert_eq!(frames[0].delay.as_millis(), 200);
    // A missing delay is not a busy loop.
    assert_eq!(frames[1].delay.as_millis(), 100);
}

// L10N-06: an invalid culture code is ignored by the culture setter.
#[test]
fn invalid_culture_code_is_ignored_by_setter() {
    let preferred = vec!["fr-FR".to_owned()];
    let mut current = Resources::load("ja-JP").unwrap();
    let japanese_library = current.get("TitleLibrary").to_owned();
    assert!(!set_culture_with_preferred(&mut current, "not a culture", &preferred).unwrap());
    assert_eq!(current.get("TitleLibrary"), japanese_library);
    assert!(set_culture_with_preferred(&mut current, "", &preferred).unwrap());
    let french = Resources::load("fr-FR").unwrap();
    assert_eq!(current.get("TitleLibrary"), french.get("TitleLibrary"));
}

// L10N-07: Unity, Godot, Bizhawk and Gif are never translated; all other types use translated names.
#[test]
fn wallpaper_type_labels_keep_product_names_untranslated() {
    let english = resources("en-US");
    let japanese = resources("ja-JP");
    for (kind, fixed) in [
        (WallpaperType::unity, "Unity"),
        (WallpaperType::unityaudio, "Unity"),
        (WallpaperType::godot, "Godot"),
        (WallpaperType::bizhawk, "Bizhawk"),
        (WallpaperType::gif, "Gif"),
    ] {
        assert_eq!(wallpaper_type_label(kind.0, &english), fixed);
        assert_eq!(wallpaper_type_label(kind.0, &japanese), fixed);
    }
    for (kind, key) in [
        (WallpaperType::app, "Application.Text"),
        (WallpaperType::web, "Website.Header"),
        (WallpaperType::url, "Website.Header"),
        (WallpaperType::webaudio, "AudioGroup.Text"),
        (WallpaperType::video, "TextVideo"),
        (WallpaperType::videostream, "TextWebStream"),
        (WallpaperType::picture, "TextPicture"),
        (WallpaperType(999), "TextError"),
    ] {
        assert_eq!(wallpaper_type_label(kind.0, &english), english.get(key));
        assert_eq!(wallpaper_type_label(kind.0, &japanese), japanese.get(key));
        assert_ne!(
            wallpaper_type_label(kind.0, &japanese),
            english.get(key),
            "expected Japanese translation for {key}"
        );
    }
}

// THEME-12, THEME-13, L10N-09, SET-40: what the buttons and links of the pages hand to Windows.
// The row's own key is what the window passes to the hand-off, so each target is found through
// the page's rows.
#[test]
fn buttons_and_links_hand_windows_the_upstream_target() {
    let mut settings = SettingsModel {
        wallpaper_dir: Some(r"D:\Library".into()),
        ..Default::default()
    };
    let mut machine = context();
    let target = |settings: &SettingsModel, machine: &Context, key: &str| {
        let row = row(settings, machine, key)?;
        lively_ui::shell::open_target(&row.key, settings)
    };
    // THEME-13: the link to the Windows accent colour settings.
    assert_eq!(
        target(&settings, &machine, "theme:colors").as_deref(),
        Some("ms-settings:colors")
    );
    // L10N-09: the translation help of the General page.
    assert_eq!(
        target(
            &settings,
            &machine,
            "link:https://rocksdanister.github.io/lively/translation"
        )
        .as_deref(),
        Some("https://rocksdanister.github.io/lively/translation")
    );
    // SET-40: the library folder.
    let folder = row(&settings, &machine, "WallpaperDir").unwrap();
    assert!(matches!(folder.kind, Kind::Folder));
    assert_eq!(
        lively_ui::shell::open_target(&format!("{}:open", folder.key), &settings).as_deref(),
        Some(r"D:\Library")
    );
    // THEME-12: a built-in entry has nothing to show; a user theme shows its own folder.
    assert!(row(&settings, &machine, "theme:show").is_none());
    assert_eq!(lively_ui::shell::open_target("theme:show", &settings), None);
    machine.themes = vec![themes::Theme {
        directory: "C:/themes/one".into(),
        name: "One".into(),
        description: String::new(),
        picture: None,
    }];
    themes::select(&mut settings, 2, &machine.themes);
    assert_eq!(
        target(&settings, &machine, "theme:show").as_deref(),
        Some(machine.themes[0].directory.to_str().unwrap())
    );
    // Keys that open nothing.
    for key in ["theme:open", "theme:delete", "debug:show", "unknown"] {
        assert_eq!(lively_ui::shell::open_target(key, &settings), None, "{key}");
    }
}
