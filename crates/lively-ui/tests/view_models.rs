use lively_models::*;
use lively_ui::*;
use serde_json::{Value, json};
#[derive(Default)]
struct Fake {
    settings: SettingsModel,
    messages: Vec<Value>,
    fail: bool,
}
impl CoreConnection for Fake {
    fn settings(&mut self) -> Result<SettingsModel, UiError> {
        Ok(self.settings.clone())
    }
    fn save_settings(&mut self, value: &SettingsModel) -> Result<(), UiError> {
        if self.fail {
            return Err(UiError("offline".into()));
        }
        self.settings = value.clone();
        Ok(())
    }
    fn property(&mut self, _: &str, _: &str, message: Value) -> Result<(), UiError> {
        self.messages.push(message);
        Ok(())
    }
}
#[test]
fn every_settings_field_roundtrips_through_core() {
    let mut vm = SettingsViewModel::load(Fake::default()).unwrap();
    let defaults = serde_json::to_value(&vm.settings).unwrap();
    for (key, value) in defaults.as_object().unwrap() {
        let candidate = match value {
            Value::Bool(v) => json!(!v),
            Value::Number(v) => {
                if let Some(n) = v.as_i64() {
                    json!(n + 1)
                } else {
                    json!(v.as_f64().unwrap() + 0.1)
                }
            }
            Value::String(_) => json!("test"),
            Value::Null => {
                if key == "SelectedDisplay" || key == "SelectedAudioOutputDisplay" {
                    serde_json::to_value(DisplayMonitor::default()).unwrap()
                } else {
                    json!("test")
                }
            }
            _ => value.clone(),
        };
        vm.edit(key, candidate.clone()).unwrap();
        assert_eq!(
            serde_json::to_value(vm.core.settings().unwrap()).unwrap()[key],
            candidate,
            "{key}"
        );
    }
}
#[test]
fn settings_failure_does_not_change_local_state() {
    let mut vm = SettingsViewModel::load(Fake::default()).unwrap();
    let old = vm.settings.clone();
    vm.core.fail = true;
    assert!(vm.edit("Startup", json!(false)).is_err());
    assert_eq!(vm.settings, old);
    assert!(vm.edit("bogus", json!(1)).is_err());
}
#[test]
fn all_interactive_property_types_emit_wire_messages() {
    for (kind, value, tag) in [
        ("slider", json!(4), 12),
        ("textbox", json!("x"), 13),
        ("dropdown", json!(0), 14),
        ("folderDropdown", json!("a.png"), 15),
        ("button", Value::Null, 16),
        ("color", json!("#ffffff"), 17),
        ("checkbox", json!(true), 18),
        ("scalerDropdown", json!(0), 19),
    ] {
        let controls=serde_json::from_value(json!({"test":{"type":kind,"min":0,"max":10,"step":0.5,"items":["a","b"],"value": match kind {"slider"=>json!(0),"dropdown"|"scalerDropdown"=>json!(1),"checkbox"=>json!(false),_=>Value::Null}}})).unwrap();
        let mut vm = CustomiseViewModel::new("wall".into(), "display".into(), controls);
        let mut core = Fake::default();
        vm.change(&mut core, "test", value.clone()).unwrap();
        let message = &core.messages[0];
        assert_eq!(message["Type"], tag);
        assert_eq!(message["Name"], "test");
        if tag != 16 {
            assert_eq!(message["Value"], value);
        }
        if tag == 12 {
            assert_eq!(message["Step"], 0.5);
        }
    }
}
#[test]
fn labels_and_invalid_slider_rejected() {
    let controls = serde_json::from_value(
        json!({"label":{"type":"label"},"slider":{"type":"slider","min":0,"max":10,"value":2}}),
    )
    .unwrap();
    let mut vm = CustomiseViewModel::new("w".into(), "d".into(), controls);
    let mut core = Fake::default();
    assert!(vm.change(&mut core, "label", json!("x")).is_err());
    assert!(vm.change(&mut core, "slider", json!(11)).is_err());
    assert!(core.messages.is_empty());
    vm.change(&mut core, "slider", json!(3)).unwrap();
    vm.reset(&mut core).unwrap();
    assert_eq!(
        serde_json::to_value(&vm.controls).unwrap()["slider"]["value"],
        2.0
    );
}
#[test]
// LIB-08, LIB-09: title sorting and case insensitive title/description/tag filtering.
fn search_and_sort() {
    let mut vm = LibraryViewModel {
        entries: vec![
            LibraryEntry {
                thumbnail: None,
                preview: None,
                id: "1".into(),
                title: "Zebra".into(),
                author: "Alice".into(),
                description: "Alice in wonderland".into(),
                tags: vec!["forest".into()],
                ..Default::default()
            },
            LibraryEntry {
                thumbnail: None,
                preview: None,
                id: "2".into(),
                title: "Ocean".into(),
                author: "Bob".into(),
                description: "Ocean waves".into(),
                tags: vec!["blue".into()],
                ..Default::default()
            },
        ],
        ..Default::default()
    };
    assert_eq!(vm.filtered()[0].title, "Ocean");
    vm.sort = SortOrder::Author;
    assert_eq!(vm.filtered()[0].title, "Zebra");
    vm.query = "ALICE".into();
    assert_eq!(vm.filtered().len(), 1);
    vm.query = "FOREST".into();
    assert_eq!(vm.filtered().len(), 1);
    vm.query = "Zebra Alice".into();
    assert!(vm.filtered().is_empty());
    vm.query = "absent".into();
    assert!(vm.filtered().is_empty());
}
#[test]
// L10N-03: unsupported culture falls back to English, missing key stays visible.
fn all_cultures_load_and_fallback() {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("resources");
    let english = Resources::load("en-US").unwrap();
    assert_eq!(english.get("Startup.Header"), "Start with Windows");
    assert_eq!(english.get("Language.Header"), "Language");
    let text = std::fs::read_to_string(path.join("en-US.json")).unwrap();
    let keys: std::collections::BTreeMap<String, String> = serde_json::from_str(&text).unwrap();
    assert!(!keys.is_empty());
    let mut count = 0;
    for entry in std::fs::read_dir(&path).unwrap() {
        let entry = entry.unwrap();
        let code = entry
            .path()
            .file_stem()
            .unwrap()
            .to_str()
            .unwrap()
            .to_owned();
        let resource = Resources::load(&code).unwrap();
        let text = std::fs::read_to_string(entry.path()).unwrap();
        let texts: std::collections::BTreeMap<String, String> =
            serde_json::from_str(&text).unwrap();
        for (key, english) in &keys {
            let text = texts.get(key).filter(|text| !text.is_empty());
            assert_eq!(resource.get(key), text.unwrap_or(english), "{code}");
        }
        count += 1;
    }
    assert_eq!(count, 47);
    let missing = Resources::load("xx-XX").unwrap();
    for key in keys.keys() {
        assert_eq!(missing.get(key), english.get(key));
    }
    assert_eq!(missing.get("unknown-key"), "unknown-key");
    assert!(Resources::load("../bad").is_err());
}
#[test]
fn start_arguments() {
    assert!(StartArgs::parse(["--appUpdate".into()]).unwrap().app_update);
    assert!(
        !StartArgs::parse(["--trayWidget".into(), "false".into()])
            .unwrap()
            .tray_widget
    );
    assert!(StartArgs::parse(["--unknown".into()]).is_err());
}
#[test]
fn notifications_cover_all_core_categories() {
    for category in 0..10 {
        let n = Notification::core(category, "detail".into());
        assert_eq!(n.category, category);
        assert_eq!(n.detail, "detail");
        assert!(!n.title.is_empty());
    }
    assert_eq!(
        Notification::core(99, "unknown".into()).title,
        "Something went wrong"
    );
}
#[test]
fn worker_refuses_invalid_pipe() {
    assert!(lively_ui::worker::Worker::spawn("not-a-local-pipe".into()).is_err());
}
#[test]
fn displays_have_independent_property_copies() {
    let properties =
        serde_json::from_value(json!({"x":{"type":"checkbox","value":false}})).unwrap();
    let mut displays = DisplayProperties::default();
    if let ControlModel::CheckboxModel(control) =
        displays.select("one", &properties).get_mut("x").unwrap()
    {
        control.value = true;
    }
    let other = serde_json::to_value(displays.select("two", &properties)).unwrap();
    assert_eq!(other["x"]["value"], false);
    assert_eq!(
        serde_json::to_value(displays.select("one", &properties)).unwrap()["x"]["value"],
        true
    );
}
#[test]
fn wire_adapter_preserves_fields_not_in_settings_model() {
    use lively_ui::worker::settings_wire;
    let previous = lively_ipc::settings::SettingsDataModel {
        test_build: true,
        selected_display: Some(Default::default()),
        ..Default::default()
    };
    let model = SettingsModel::default();
    let wire = settings_wire::to_wire(&model, &previous);
    assert!(wire.test_build);
    assert_eq!(wire.selected_display, previous.selected_display);
    let back = settings_wire::from_wire(&wire);
    assert_eq!(back.startup, model.startup);
    assert_eq!(back.screensaver_arragement, model.screensaver_arragement);
    assert_eq!(back.audio_volume_global, model.audio_volume_global);
}
#[test]
// PROP-23: an unchanged value emits no message; button presses remain events.
fn unchanged_properties_do_not_send() {
    let controls = serde_json::from_value(json!({"x":{"type":"checkbox","value":false}})).unwrap();
    let mut vm = CustomiseViewModel::new("wall".into(), "display".into(), controls);
    let mut core = Fake::default();
    vm.change(&mut core, "x", json!(false)).unwrap();
    assert!(core.messages.is_empty());
    vm.change(&mut core, "x", json!(true)).unwrap();
    vm.change(&mut core, "x", json!(true)).unwrap();
    assert_eq!(core.messages.len(), 1);
}
#[test]
// PROP-19, PROP-26, PROP-27 (copy persistence and reset only, not the display selection UI).
fn property_copies_persist_without_touching_source() {
    let temp = tempfile::tempdir().unwrap();
    let original = temp.path().join("original.json");
    let bytes = r#"{"x":{"type":"checkbox","value":false,"future":42}}"#;
    std::fs::write(&original, bytes).unwrap();
    let mut vm = CustomiseViewModel::load_at(
        "wallpaper".into(),
        "screen-one".into(),
        &original,
        &temp.path().join("copies/wallpaper/1/LivelyProperties.json"),
    )
    .unwrap();
    let mut core = Fake::default();
    vm.change(&mut core, "x", json!(true)).unwrap();
    assert_eq!(std::fs::read_to_string(&original).unwrap(), bytes);
    let mut reloaded = CustomiseViewModel::load_at(
        "wallpaper".into(),
        "screen-one".into(),
        &original,
        &temp.path().join("copies/wallpaper/1/LivelyProperties.json"),
    )
    .unwrap();
    assert_eq!(
        serde_json::to_value(&reloaded.controls).unwrap()["x"]["value"],
        true
    );
    assert_eq!(
        serde_json::to_value(&reloaded.controls).unwrap()["x"]["future"],
        42
    );
    reloaded.reset(&mut core).unwrap();
    assert_eq!(
        core.messages.last().unwrap()["Name"],
        "lively_default_settings_reload"
    );
    assert_eq!(core.messages.last().unwrap()["IsDefault"], true);
    let reset = CustomiseViewModel::load_at(
        "wallpaper".into(),
        "screen-one".into(),
        &original,
        &temp.path().join("copies/wallpaper/1/LivelyProperties.json"),
    )
    .unwrap();
    assert_eq!(
        serde_json::to_value(reset.controls).unwrap()["x"]["value"],
        false
    );
}
#[test]
// SET-61: the wire enum is a selection index; Settings.json stores minutes.
fn screensaver_idle_wire_roundtrips_minutes() {
    for minutes in [0, 1, 2, 3, 5, 10, 15, 20, 25, 30, 45, 60, 120] {
        let model = SettingsModel {
            screensaver_idle_delay: ScreensaverIdleTime(minutes),
            ..Default::default()
        };
        let wire = lively_ui::worker::settings_wire::to_wire(&model, &Default::default());
        let back = lively_ui::worker::settings_wire::from_wire(&wire);
        assert_eq!(back.screensaver_idle_delay.0, minutes);
    }
    let model = SettingsModel {
        screensaver_idle_delay: ScreensaverIdleTime::min5,
        ..Default::default()
    };
    assert_eq!(
        lively_ui::worker::settings_wire::to_wire(&model, &Default::default())
            .screensaver_idle_wait,
        4
    );
}
#[test]
// L10N-03 (missing-key fallback portion).
fn active_language_uses_english_for_a_missing_key() {
    let texts = |texts: &[(&str, &str)]| {
        let owned = texts
            .iter()
            .map(|(key, text)| (key.to_string(), text.to_string()));
        owned.collect()
    };
    let resources = Resources::new(
        "ja-JP",
        texts(&[("present", "English"), ("missing", "Fallback")]),
        texts(&[("present", "日本語")]),
    );
    assert_eq!(resources.get("present"), "日本語");
    assert_eq!(resources.get("missing"), "Fallback");
}
#[test]
fn worker_shutdown_closes_even_with_a_retained_queue() {
    let worker = lively_ui::worker::Worker::spawn(format!(
        r"\\.\pipe\Grpc_LIVELY-RS:test:shutdown:{}",
        std::process::id()
    ))
    .unwrap();
    let queue = worker.queue().unwrap();
    drop(worker);
    assert!(
        queue
            .send(lively_ui::worker::Command::Settings, |_| panic!(
                "stopped worker cannot receive a request"
            ))
            .is_err()
    );
}

#[test]
// SET-84: the audio output display has its own wire field, both ways.
fn audio_output_display_has_its_own_wire_field() {
    use lively_ipc::settings::{GetScreensResponse, SettingsDataModel};
    use lively_ui::worker::settings_wire;
    let screen = |id: &str, index| GetScreensResponse {
        device_id: id.into(),
        index,
        bounds: Some(Default::default()),
        working_area: Some(Default::default()),
        ..Default::default()
    };
    let wire = SettingsDataModel {
        selected_display: Some(screen("library", 1)),
        selected_audio_output_display: Some(screen("audio", 2)),
        ..Default::default()
    };
    let model = settings_wire::from_wire(&wire);
    let id = |d: &Option<lively_models::DisplayMonitor>| d.as_ref().unwrap().device_id.clone();
    assert_eq!(id(&model.selected_display).as_deref(), Some("library"));
    assert_eq!(
        id(&model.selected_audio_output_display).as_deref(),
        Some("audio")
    );
    let back = settings_wire::to_wire(&model, &SettingsDataModel::default());
    assert_eq!(back.selected_display, wire.selected_display);
    assert_eq!(
        back.selected_audio_output_display,
        wire.selected_audio_output_display
    );
}

// LIB-08
#[cfg(windows)]
#[test]
fn library_orders_display_titles_using_linguistic_comparison() {
    let vm = lively_ui::LibraryViewModel {
        entries: ["Piano", "Pêche", "Apple"]
            .into_iter()
            .map(|title| lively_ui::LibraryEntry {
                title: title.into(),
                ..Default::default()
            })
            .collect(),
        ..Default::default()
    };
    let titles: Vec<_> = vm
        .filtered()
        .into_iter()
        .map(|entry| entry.title.as_str())
        .collect();
    assert_eq!(titles, ["Apple", "Pêche", "Piano"]);
}

// LIB-09
#[test]
fn library_search_matches_fields_and_ignores_blank_queries() {
    let mut vm = lively_ui::LibraryViewModel {
        entries: vec![
            lively_ui::LibraryEntry {
                title: "Sea".into(),
                description: "WAVES".into(),
                tags: vec!["CoAsT".into()],
                ..Default::default()
            },
            lively_ui::LibraryEntry {
                title: "Sky".into(),
                ..Default::default()
            },
        ],
        ..Default::default()
    };
    for query in ["eA", "wAV", "cOa"] {
        vm.query = query.into();
        assert_eq!(
            vm.filtered()
                .iter()
                .map(|entry| entry.title.as_str())
                .collect::<Vec<_>>(),
            ["Sea"],
            "{query}"
        );
    }
    vm.query = "SeaWaves".into();
    assert!(vm.filtered().is_empty());
    vm.query = "  ".into();
    assert_eq!(vm.filtered().len(), 2);
}

// UI-22, PROP-37: `--appUpdate` opens the update page, `--trayWidget` opens the standalone
// Customise view and wins when both are given (App.xaml.cs:88-119); no flag leaves the library.
#[test]
fn start_flags_choose_the_first_page() {
    let page = |args: &[&str]| {
        StartArgs::parse(args.iter().map(|arg| arg.to_string()))
            .unwrap()
            .start_page()
    };
    assert_eq!(page(&[]), None);
    assert_eq!(page(&["--appUpdate"]), Some("Updates"));
    assert_eq!(page(&["--trayWidget"]), Some("Customise"));
    assert_eq!(page(&["--appUpdate", "--trayWidget"]), Some("Customise"));
    assert_eq!(page(&["--appUpdate", "false"]), None);
}
