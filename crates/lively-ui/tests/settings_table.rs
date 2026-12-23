//! One table row per setting that has a control on the five pages: where it is,
//! which control, what it offers, its default, what an edit stores, and when it
//! is disabled. The expectations come from the upstream XAML and view models in
//! `src/Lively/Lively.UI.WinUI/Views/Pages/Settings` and
//! `src/Lively/Lively.UI.Shared/ViewModels/Settings`, not from the Rust code.
//! What a change does beside storing is checked in `settings_rpc.rs`.
use lively_models::SettingsModel;
use lively_ui::Resources;
use lively_ui::settings_controls::{
    Context, Control, IDLE_MINUTES, Kind, PAGES, controls, edit, missing_plugin,
};
use serde_json::{Value, json};

fn english() -> Resources {
    Resources::load(&lively_ui::resource_directory().unwrap(), "en-US").unwrap()
}

fn machine() -> Context {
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
        audio_devices: vec![("device-1".into(), "Speakers".into())],
        taskbar_supported: true,
        ..Default::default()
    }
}

fn find(settings: &SettingsModel, page: &str, key: &str) -> Control {
    let found: Vec<Control> = controls(settings, page, &english(), &machine())
        .into_iter()
        .filter(|row| row.key == key)
        .collect();
    assert_eq!(found.len(), 1, "{key} must be on {page} exactly once");
    found.into_iter().next().unwrap()
}

fn stored(settings: &SettingsModel, key: &str) -> Value {
    serde_json::to_value(settings).unwrap()[key].clone()
}

/// A choice entry: the label (a resource name when it has a dot, else literal)
/// and the value upstream stores for it.
type Option2 = (&'static str, Value);

struct Spec {
    /// The SET row(s) in docs/PARITY.md.
    rows: &'static str,
    key: &'static str,
    page: &'static str,
    kind: Kind,
    /// Upstream `x:Uid` resource of the label.
    label: &'static str,
    /// What a default settings file shows (bool, number or stored value).
    default: Value,
    /// For choices: every entry in order; empty otherwise.
    options: Vec<Option2>,
}

fn spec(
    rows: &'static str,
    key: &'static str,
    page: &'static str,
    kind: Kind,
    label: &'static str,
    default: Value,
) -> Spec {
    Spec {
        rows,
        key,
        page,
        kind,
        label,
        default,
        options: Vec::new(),
    }
}

fn with(mut spec: Spec, options: &[(&'static str, Value)]) -> Spec {
    spec.options = options.to_vec();
    spec
}

fn rule() -> Vec<Option2> {
    // Upstream shows a pause and a play icon: pause = 0, ignore = 1.
    vec![
        ("TextPerformancePause.Content", json!(0)),
        ("TextPerformanceNone.Content", json!(1)),
    ]
}

fn per_screen_or_all() -> Vec<Option2> {
    vec![
        ("DisplayPauseRulePerScreen.Content", json!(0)),
        ("DisplayPauseRuleAllScreen.Content", json!(1)),
    ]
}

fn table() -> Vec<Spec> {
    use Kind::{Check, Choice, Slider, Toggle};
    let mut rows = vec![
        // General
        spec(
            "SET-04",
            "Startup",
            "General",
            Toggle,
            "Startup.Header",
            json!(true),
        ),
        spec(
            "SET-42",
            "SysTrayIcon",
            "General",
            Toggle,
            "HideSysTray.Header",
            json!(true),
        ),
        // The switch is the opposite of upstream IsReducedMotion.
        spec(
            "SET-39",
            "UIMode",
            "General",
            Toggle,
            "UIMode.Header",
            json!(true),
        ),
        spec(
            "SET-49",
            "AudioVolumeGlobal",
            "General",
            Slider,
            "Audio.Header",
            json!(75),
        ),
        spec(
            "SET-50",
            "AudioOnlyOnDesktop",
            "General",
            Check,
            "AudioFocused.Content",
            json!(true),
        ),
        spec(
            "SET-41",
            "WallpaperDirMoveExistingWallpaperNewDir",
            "General",
            Check,
            "WallpaperDirMoveExisting.Content",
            json!(true),
        ),
        // Performance
        spec(
            "SET-12",
            "BatteryPause",
            "Performance",
            Choice,
            "BatteryPower.Header",
            json!(1),
        ),
        spec(
            "SET-14",
            "PowerSaveModePause",
            "Performance",
            Choice,
            "PowerSavingModePower.Header",
            json!(1),
        ),
        spec(
            "SET-13",
            "RemoteDesktopPause",
            "Performance",
            Choice,
            "RemoteDesktopPower.Header",
            json!(0),
        ),
        spec(
            "SET-85",
            "IsRestartAfterLockscreen",
            "Performance",
            Toggle,
            "RestartWallpaperAfterLockscreen.Header",
            json!(false),
        ),
        spec(
            "SET-11",
            "AppFullscreenPause",
            "Performance",
            Choice,
            "AppFullScreen.Header",
            json!(0),
        ),
        spec(
            "SET-10",
            "AppFocusPause",
            "Performance",
            Choice,
            "AppFocus.Header",
            json!(1),
        ),
        // Wallpaper
        spec(
            "SET-57",
            "DesktopAutoWallpaper",
            "Wallpaper",
            Toggle,
            "DesktopPicture.Header",
            json!(false),
        ),
        spec(
            "SET-51",
            "WallpaperScaling",
            "Wallpaper",
            Choice,
            "WallpaperFit.Header",
            json!(1),
        ),
        spec(
            "SET-27",
            "InputForward",
            "Wallpaper",
            Choice,
            "WallpaperInput.Header",
            json!(1),
        ),
        spec(
            "SET-28",
            "MouseInputMovAlways",
            "Wallpaper",
            Check,
            "MouseInteractOnDesktop.Content",
            json!(true),
        ),
        spec(
            "SET-31",
            "VideoPlayer",
            "Wallpaper",
            Choice,
            "VideoPlayer.Header",
            json!(5),
        ),
        spec(
            "SET-32",
            "VideoPlayerHwAccel",
            "Wallpaper",
            Toggle,
            "VideoHardwareDecode.Header",
            json!(true),
        ),
        spec(
            "SET-81",
            "VideoTargetColorSpaceMode",
            "Wallpaper",
            Toggle,
            "VideoLetWindowsManageColor.Header",
            json!(false),
        ),
        spec(
            "SET-35",
            "WebBrowser",
            "Wallpaper",
            Choice,
            "WebBrowser.Header",
            json!(1),
        ),
        spec(
            "SET-52",
            "CefDiskCache",
            "Wallpaper",
            Toggle,
            "WebBrowserDiskCache.Header",
            json!(false),
        ),
        spec(
            "SET-46",
            "WebDebugPort",
            "Wallpaper",
            Toggle,
            "BrowserDebuggingPort.Header",
            json!(false),
        ),
        // Screensaver
        spec(
            "SET-61",
            "ScreensaverIdleDelay",
            "Screensaver",
            Choice,
            "ScreensaverWaitTime.Header",
            json!(0),
        ),
        spec(
            "SET-64",
            "ScreensaverLockOnResume",
            "Screensaver",
            Toggle,
            "ScreensaverLockOnResume.Header",
            json!(false),
        ),
        spec(
            "SET-66",
            "ScreensaverFadeIn",
            "Screensaver",
            Toggle,
            "ScreensaverFadeIn.Header",
            json!(false),
        ),
        spec(
            "SET-65",
            "ScreensaverGlobalVolume",
            "Screensaver",
            Slider,
            "Audio.Header",
            json!(0),
        ),
        // System
        spec(
            "SET-58",
            "SystemTaskbarTheme",
            "System",
            Choice,
            "TaskbarTheme.Header",
            json!(0),
        ),
    ];
    let choices: Vec<(&str, Vec<Option2>)> = vec![
        ("BatteryPause", rule()),
        ("PowerSaveModePause", rule()),
        ("RemoteDesktopPause", rule()),
        ("AppFullscreenPause", rule()),
        ("AppFocusPause", rule()),
        (
            "WallpaperScaling",
            vec![
                ("WallpaperFitNone.Content", json!(0)),
                ("WallpaperFitFill.Content", json!(1)),
                ("WallpaperFitUniform.Content", json!(2)),
                ("WallpaperFitUniformToFill.Content", json!(3)),
            ],
        ),
        (
            "InputForward",
            vec![
                ("TextOff.Content", json!(0)),
                ("TextMouse.Content", json!(1)),
                ("TextKeyboard.Content", json!(2)),
            ],
        ),
        // Index 1, 3 and 4 are hidden upstream; the values are the enum's. Upstream's 5 is mpv.
        (
            "VideoPlayer",
            vec![
                ("Lively", json!(5)),
                ("wmf", json!(0)),
                ("libVlc", json!(2)),
                ("vlc", json!(6)),
            ],
        ),
        (
            "WebBrowser",
            vec![("CefSharp", json!(0)), ("WebView2", json!(1))],
        ),
        (
            "SystemTaskbarTheme",
            vec![
                ("TextOff.Content", json!(0)),
                ("TaskbarThemeClear.Content", json!(1)),
                ("TaskbarThemeBlur.Content", json!(2)),
                ("TaskbarThemeFluent.Content", json!(3)),
                ("TaskbarThemeWallpaper.Content", json!(5)),
                ("TaskbarThemeWallpaperFluent.Content", json!(6)),
            ],
        ),
    ];
    for (key, options) in choices {
        let at = rows.iter().position(|row| row.key == key).unwrap();
        rows[at].options = options;
    }
    rows.push(with(
        spec(
            "SET-15",
            "DisplayPauseSettings",
            "Performance",
            Choice,
            "DisplayPauseRule.Header",
            json!(0),
        ),
        &per_screen_or_all(),
    ));
    rows.push(with(
        spec(
            "SET-16",
            "ProcessMonitorAlgorithm",
            "Performance",
            Choice,
            "PauseAlgorithm.Header",
            json!(3),
        ),
        &[
            ("PauseAlgorithmTypeForegroundProcess.Content", json!(0)),
            ("PauseAlgorithmTypeAllProcess.Content", json!(1)),
            ("PauseAlgorithmTypeExclusiveMode.Content", json!(2)),
            ("Grid", json!(3)),
        ],
    ));
    rows.push(with(
        spec(
            "SET-83",
            "DisplayAudioOutput",
            "General",
            Choice,
            "DisplayAudioPauseRule.Header",
            json!(1),
        ),
        // DisplayAudioMode: selection = 0, all = 1.
        &per_screen_or_all(),
    ));
    rows
}

// SET rows with a control: place, control type, label, options and default.
#[test]
fn every_setting_has_its_upstream_control_and_default() {
    let resources = english();
    let defaults = SettingsModel::default();
    for spec in table() {
        let row = find(&defaults, spec.page, spec.key);
        let at = format!("{} {}", spec.rows, spec.key);
        assert_eq!(row.kind, spec.kind, "{at}: control type");
        assert_eq!(row.label, resources.get(spec.label), "{at}: label");
        if spec.key == "ScreensaverIdleDelay" {
            assert_eq!(json!(row.choices[row.index as usize].value), spec.default);
            continue;
        }
        match spec.kind {
            Kind::Toggle | Kind::Check => {
                assert_eq!(json!(row.checked), spec.default, "{at}: default");
            }
            Kind::Slider => assert_eq!(json!(row.number), spec.default, "{at}: default"),
            Kind::Choice => {
                assert_eq!(row.choices.len(), spec.options.len(), "{at}: option count");
                for (choice, (label, value)) in row.choices.iter().zip(&spec.options) {
                    let label = if label.contains('.') {
                        resources.get(label).to_owned()
                    } else {
                        (*label).to_owned()
                    };
                    assert_eq!(choice.label, label, "{at}: option label");
                    assert_eq!(&choice.value, value, "{at}: option value");
                }
                assert_eq!(
                    row.choices[row.index as usize].value, spec.default,
                    "{at}: default"
                );
            }
            _ => panic!("{at}: unexpected kind"),
        }
        // The default of the model itself is the upstream default.
        if !matches!(
            spec.key,
            "UIMode" | "VideoTargetColorSpaceMode" | "WebDebugPort"
        ) {
            assert_eq!(stored(&defaults, spec.key), spec.default, "{at}: model");
        }
    }
}

// Every option stores exactly its own value, and nothing else changes.
#[test]
fn choices_store_their_own_value_only() {
    let resources = english();
    let defaults = SettingsModel::default();
    let before = serde_json::to_value(&defaults).unwrap();
    // The idle delay list is built from minutes: see `idle_delay_stores_the_listed_minutes`.
    for spec in table()
        .into_iter()
        .filter(|s| s.kind == Kind::Choice && !s.options.is_empty())
    {
        let row = find(&defaults, spec.page, spec.key);
        let at = format!("{} {}", spec.rows, spec.key);
        for (index, (_, value)) in spec.options.iter().enumerate() {
            assert!(row.enabled, "{at}: enabled by default");
            let result = edit(
                &defaults,
                spec.key,
                &index.to_string(),
                &resources,
                &machine(),
            );
            let after =
                serde_json::to_value(result.unwrap_or_else(|e| panic!("{at}: {e:?}"))).unwrap();
            assert_eq!(
                &after[spec.key], value,
                "{at}: stored value of option {index}"
            );
            for (key, old) in before.as_object().unwrap() {
                if key != spec.key {
                    assert_eq!(&after[key], old, "{at}: {key} must not change");
                }
            }
        }
        // An index past the list is refused.
        assert!(
            edit(
                &defaults,
                spec.key,
                &spec.options.len().to_string(),
                &resources,
                &machine()
            )
            .is_err(),
            "{at}: index out of range"
        );
        assert!(
            edit(&defaults, spec.key, "x", &resources, &machine()).is_err(),
            "{at}: not a number"
        );
    }
}

// Switches and check boxes store a bool (or the enum upstream derives from it).
#[test]
fn switches_store_their_own_value_only() {
    let resources = english();
    let defaults = SettingsModel::default();
    let before = serde_json::to_value(&defaults).unwrap();
    for spec in table()
        .into_iter()
        .filter(|s| matches!(s.kind, Kind::Toggle | Kind::Check))
    {
        let at = format!("{} {}", spec.rows, spec.key);
        for on in [true, false] {
            let after = edit(&defaults, spec.key, &on.to_string(), &resources, &machine())
                .unwrap_or_else(|e| panic!("{at}: {e:?}"));
            let after = serde_json::to_value(after).unwrap();
            let expected = match spec.key {
                // IsReducedMotion = !switch; lite when off.
                "UIMode" => json!(i32::from(!on)),
                // source when on, target when off.
                "VideoTargetColorSpaceMode" => json!(i32::from(on)),
                // A port is kept or defaulted when on, empty when off.
                "WebDebugPort" => json!(if on { "9223" } else { "" }),
                _ => json!(on),
            };
            assert_eq!(after[spec.key], expected, "{at}: stored for {on}");
            for (key, old) in before.as_object().unwrap() {
                if key != spec.key {
                    assert_eq!(&after[key], old, "{at}: {key} must not change");
                }
            }
        }
        assert!(
            edit(&defaults, spec.key, "maybe", &resources, &machine()).is_err(),
            "{at}: not a bool"
        );
    }
}

// SET-49, SET-65: sliders cover 0 to 100 and refuse the rest.
#[test]
fn volume_sliders_cover_zero_to_one_hundred() {
    let resources = english();
    for key in ["AudioVolumeGlobal", "ScreensaverGlobalVolume"] {
        for (input, ok) in [
            ("0", true),
            ("100", true),
            ("-1", false),
            ("101", false),
            ("x", false),
        ] {
            let result = edit(
                &SettingsModel::default(),
                key,
                input,
                &resources,
                &machine(),
            );
            assert_eq!(result.is_ok(), ok, "{key} {input}");
            if let Ok(settings) = result {
                assert_eq!(stored(&settings, key), json!(input.parse::<i32>().unwrap()));
            }
        }
    }
}

// SET-61 (and SCR-01): the list is none, 1 to 120 minutes and each entry stores
// its minutes. Upstream stores the list *position* as the enum value, so "10"
// (position 5) becomes 5 minutes and a stored 10 is shown as "45".
#[test]
fn idle_delay_stores_the_listed_minutes() {
    let resources = english();
    let base = SettingsModel::default();
    let row = find(&base, "Screensaver", "ScreensaverIdleDelay");
    let minutes: Vec<i64> = row
        .choices
        .iter()
        .map(|c| c.value.as_i64().unwrap())
        .collect();
    assert_eq!(minutes, [0, 1, 2, 3, 5, 10, 15, 20, 25, 30, 45, 60, 120]);
    assert_eq!(
        IDLE_MINUTES.to_vec(),
        [0, 1, 2, 3, 5, 10, 15, 20, 25, 30, 45, 60, 120]
    );
    for (index, minutes) in minutes.iter().enumerate() {
        let label = if *minutes == 0 {
            resources.get("TextOff.Content").to_owned()
        } else {
            format!("{minutes} {}", resources.get("TextMinutes"))
        };
        assert_eq!(row.choices[index].label, label);
        let after = edit(
            &base,
            "ScreensaverIdleDelay",
            &index.to_string(),
            &resources,
            &machine(),
        )
        .unwrap();
        assert_eq!(stored(&after, "ScreensaverIdleDelay"), json!(minutes));
    }
    // A stored value shows its own entry.
    let mut settings = base.clone();
    settings.screensaver_idle_delay = serde_json::from_value(json!(10)).unwrap();
    let row = find(&settings, "Screensaver", "ScreensaverIdleDelay");
    assert_eq!(row.choices[row.index as usize].value, json!(10));
}

// SET-10: the focus rule is enabled only while fullscreen apps pause. SET-84:
// the output display only for per-display audio, and only with displays.
#[test]
fn enabled_state_follows_the_controlling_setting() {
    let resources = english();
    for (fullscreen, enabled) in [(0, true), (1, false)] {
        let settings = SettingsModel {
            app_fullscreen_pause: serde_json::from_value(json!(fullscreen)).unwrap(),
            ..Default::default()
        };
        let row = find(&settings, "Performance", "AppFocusPause");
        assert_eq!(
            row.enabled, enabled,
            "AppFocusPause with fullscreen {fullscreen}"
        );
        let result = edit(&settings, "AppFocusPause", "0", &resources, &machine());
        assert_eq!(result.is_ok(), enabled);
    }
    for (mode, enabled) in [(0, true), (1, false)] {
        let settings = SettingsModel {
            display_audio_output: serde_json::from_value(json!(mode)).unwrap(),
            ..Default::default()
        };
        let row = find(&settings, "General", "SelectedAudioOutputDisplay");
        assert_eq!(row.enabled, enabled, "output display with mode {mode}");
        // One entry per display, labelled "index: name".
        assert_eq!(row.kind, Kind::Choice);
        let labels: Vec<_> = row.choices.iter().map(|c| c.label.as_str()).collect();
        assert_eq!(labels, ["1: Display 1", "2: Display 2"]);
        let result = edit(
            &settings,
            "SelectedAudioOutputDisplay",
            "1",
            &resources,
            &machine(),
        );
        assert_eq!(result.is_ok(), enabled);
        if let Ok(settings) = result {
            assert_eq!(
                stored(&settings, "SelectedAudioOutputDisplay")["DeviceId"],
                json!("display-2")
            );
        }
    }
    // Without displays there is nothing to pick.
    let settings = SettingsModel {
        display_audio_output: serde_json::from_value(json!(0)).unwrap(),
        ..Default::default()
    };
    let none = Context::default();
    let rows = controls(&settings, "General", &resources, &none);
    let row = rows
        .iter()
        .find(|r| r.key == "SelectedAudioOutputDisplay")
        .unwrap();
    assert!(!row.enabled);
}

// SET-84: a saved display that is gone shows the primary one.
#[test]
fn missing_output_display_shows_the_primary_one() {
    let settings = SettingsModel {
        display_audio_output: serde_json::from_value(json!(0)).unwrap(),
        selected_audio_output_display: Some(
            serde_json::from_value(json!({"DeviceId": "unplugged", "DeviceName": "Gone"})).unwrap(),
        ),
        ..Default::default()
    };
    let row = find(&settings, "General", "SelectedAudioOutputDisplay");
    assert_eq!(
        row.choices[row.index as usize].value["DeviceId"],
        json!("display-1")
    );
}

// SET-03: the language list starts with the system default (empty) and every
// entry stores its code.
#[test]
fn language_choice_stores_the_code() {
    let resources = english();
    let base = SettingsModel::default();
    let row = find(&base, "General", "Language");
    assert_eq!(row.kind, Kind::Choice);
    assert_eq!(row.label, resources.get("Language.Header"));
    assert_eq!(row.choices[0].value, json!(""));
    assert_eq!(
        row.choices[0].label,
        resources.get("LanguageSettingsItemSystemDefault.Content")
    );
    assert_eq!(row.index, 0);
    assert_eq!(stored(&base, "Language"), json!(""));
    for (index, choice) in row.choices.iter().enumerate() {
        let after = edit(
            &base,
            "Language",
            &index.to_string(),
            &resources,
            &machine(),
        )
        .unwrap();
        let code = choice.value.as_str().unwrap();
        assert_eq!(stored(&after, "Language"), json!(code));
        if !code.is_empty() {
            let row = find(&after, "General", "Language");
            assert_eq!(row.choices[row.index as usize].value, json!(code));
        }
    }
}

// SET-55: system, light and dark; dark by default.
#[test]
fn application_theme_offers_system_light_dark() {
    let resources = english();
    let base = SettingsModel::default();
    let row = find(&base, "General", "ApplicationTheme");
    assert_eq!(row.kind, Kind::Choice);
    assert_eq!(row.label, resources.get("AppThemeColor.Header"));
    let labels: Vec<_> = row.choices.iter().map(|c| c.label.clone()).collect();
    assert_eq!(
        labels,
        [
            "AppThemeSystem.Content",
            "AppThemeLight.Content",
            "AppThemeDark.Content"
        ]
        .map(|key| resources.get(key).to_owned())
    );
    assert_eq!(row.choices[row.index as usize].value, json!(2));
    for value in 0..3 {
        let after = edit(
            &base,
            "ApplicationTheme",
            &value.to_string(),
            &resources,
            &machine(),
        )
        .unwrap();
        assert_eq!(stored(&after, "ApplicationTheme"), json!(value));
    }
}

// SET-40, SET-41: the library folder is a folder control showing the setting.
#[test]
fn library_folder_control_shows_the_folder() {
    let resources = english();
    let settings = SettingsModel {
        wallpaper_dir: Some("C:\\Library".into()),
        ..Default::default()
    };
    let row = find(&settings, "General", "WallpaperDir");
    assert_eq!(row.kind, Kind::Folder);
    assert_eq!(row.value, "C:\\Library");
    assert_eq!(row.label, resources.get("WallpaperDir.Header"));
    assert_eq!(row.action, resources.get("TextBrowse"));
    // The folder is not edited by value: moving needs the worker.
    assert!(
        edit(
            &settings,
            "WallpaperDir",
            "D:\\Other",
            &resources,
            &machine()
        )
        .is_err()
    );
}

// SET-58: the taskbar card exists only where the taskbar can be themed.
#[test]
fn taskbar_theme_needs_a_supported_system() {
    let base = SettingsModel::default();
    let mut context = machine();
    context.taskbar_supported = false;
    let rows = controls(&base, "System", &english(), &context);
    assert!(rows.iter().all(|row| row.key != "SystemTaskbarTheme"));
    assert!(
        edit(&base, "SystemTaskbarTheme", "1", &english(), &context).is_err(),
        "no control, no edit"
    );
}

// SET-33, SET-34: upstream's GIF player card is commented out of the XAML and
// the picture player has no control: neither may appear.
#[test]
fn gif_and_picture_players_have_no_control() {
    let settings = SettingsModel::default();
    for page in PAGES {
        for row in controls(&settings, page, &english(), &machine()) {
            assert!(
                !matches!(row.key.as_str(), "GifPlayer" | "PicturePlayer"),
                "{page}: {}",
                row.key
            );
        }
    }
    assert!(edit(&settings, "GifPlayer", "0", &english(), &machine()).is_err());
}

// SET-31, SET-35: a newly picked player that is not installed is named, so the
// caller refuses the save; the one already stored is not.
#[test]
fn a_missing_player_is_named_only_when_newly_picked() {
    let before = SettingsModel::default();
    let mut context = machine();
    context.missing_video_players = vec![6];
    let candidate = edit(&before, "VideoPlayer", "3", &english(), &context).unwrap();
    assert_eq!(stored(&candidate, "VideoPlayer"), json!(6));
    assert_eq!(
        missing_plugin(&before, &candidate, &context),
        Some("VideoPlayer")
    );
    assert_eq!(missing_plugin(&candidate, &candidate, &context), None);
    let mut context = machine();
    context.missing_web_browsers = vec![0];
    let candidate = edit(&before, "WebBrowser", "0", &english(), &context).unwrap();
    assert_eq!(
        missing_plugin(&before, &candidate, &context),
        Some("WebBrowser")
    );
}

// SET-27: the "icons are hidden" note shows only for mouse and keyboard.
#[test]
fn icons_hidden_note_follows_the_input_mode() {
    for (mode, note) in [(0, false), (1, false), (2, true)] {
        let settings = SettingsModel {
            input_forward: serde_json::from_value(json!(mode)).unwrap(),
            ..Default::default()
        };
        let rows = controls(&settings, "Wallpaper", &english(), &machine());
        let titles = rows
            .iter()
            .filter(|row| row.kind == Kind::Info && row.key.is_empty())
            .count();
        assert_eq!(titles == 1, note, "input mode {mode}");
    }
}

// SET-75, SET-76: the background list is default, dynamic, then the themes found.
#[test]
fn theme_background_lists_default_dynamic_then_themes() {
    let resources = english();
    let base = SettingsModel::default();
    let row = find(&base, "General", "ApplicationThemeBackground");
    assert_eq!(row.kind, Kind::Choice);
    assert_eq!(row.choices.len(), 2);
    assert_eq!(row.choices[0].value, json!(""));
    assert_eq!(row.choices[1].value, json!("dynamic"));
    assert_eq!(row.index, 0);
    assert_eq!(row.description, resources.get("DescriptionDefault.Text"));
    let after = edit(
        &base,
        "ApplicationThemeBackground",
        "1",
        &resources,
        &machine(),
    )
    .unwrap();
    // AppThemeBackground: default_mica 0, default_acrylic 1, dynamic 2, custom 3.
    assert_eq!(stored(&after, "ApplicationThemeBackground"), json!(2));
    assert_eq!(stored(&after, "ApplicationThemeBackgroundPath"), json!(""));
    let row = find(&after, "General", "ApplicationThemeBackground");
    assert_eq!(
        row.description,
        resources.get("DescriptionDynamicTheme.Text")
    );
}
