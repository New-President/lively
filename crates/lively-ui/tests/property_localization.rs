//! PROP-14..17 at the panel: the texts follow the UI language, the values and
//! the stored copy do not.
#![cfg(windows)]
#![allow(dead_code)] // The shared rig offers more than this file needs.
mod common;
use common::Rig;
use lively_models::{ControlModel, WallpaperArrangement};
use lively_ui::worker::{Command, Reply};
use std::path::Path;

fn item(root: &Path, properties: serde_json::Value, loc: Option<&str>) -> String {
    let folder = root.join("wallpapers").join("project");
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(
        folder.join("LivelyInfo.json"),
        serde_json::json!({"Title": "Project", "Type": 1, "FileName": "index.html"}).to_string(),
    )
    .unwrap();
    std::fs::write(folder.join("index.html"), "<p>x</p>").unwrap();
    std::fs::write(folder.join("LivelyProperties.json"), properties.to_string()).unwrap();
    if let Some(loc) = loc {
        std::fs::write(folder.join("LivelyProperties.loc.json"), loc).unwrap();
    }
    folder.to_string_lossy().into_owned()
}

fn properties() -> serde_json::Value {
    serde_json::json!({
        "heading": {"type": "label", "text": "Heading", "value": "Look and feel", "help": ""},
        "speed": {"type": "slider", "text": "Speed", "help": "How fast", "min": 0, "max": 10, "value": 3, "step": 1},
        "quality": {"type": "dropdown", "text": "Quality", "help": "", "items": ["Low", "Medium", "High"], "value": 1},
        "reset": {"type": "button", "text": "Animation", "value": "Restart", "help": ""},
        "mute": {"type": "checkbox", "text": "Mute", "help": "", "value": true}
    })
}

const LOC: &str = r#"{
  "Languages": {
    "de": {
      "heading": {"value": "Aussehen"},
      "speed": {"text": "Tempo", "help": "Wie schnell"},
      "quality": {"text": "Qualität", "items": ["Niedrig", "Mittel"]},
      "reset": {"text": "  ", "value": "Neustart"},
      "mute": {"text": "Stumm", "help": ""}
    },
    "zh-CN": {
      "speed": {"text": "速度"}
    }
  }
}"#;

fn open(rig: &Rig, wallpaper: &str, root: &Path) -> lively_ui::CustomiseViewModel {
    let screen = lively_ipc::display::ScreenData {
        device_id: "display-1".into(),
        index: 1,
        is_primary: true,
        ..Default::default()
    };
    match rig
        .send(Command::OpenProperties {
            wallpaper: wallpaper.into(),
            library_root: root.to_string_lossy().into_owned(),
            selected: screen,
            arrangement: WallpaperArrangement::per,
        })
        .unwrap()
    {
        Reply::Customise(vm) => *vm,
        other => panic!("expected the panel, got {other:?}"),
    }
}

fn text(vm: &lively_ui::CustomiseViewModel, name: &str) -> (String, String) {
    let value = serde_json::to_value(&vm.shown[name]).unwrap();
    (
        value["text"].as_str().unwrap_or_default().to_owned(),
        value["help"].as_str().unwrap_or_default().to_owned(),
    )
}

#[test]
fn texts_use_the_ui_language_with_the_base_language_as_fallback() {
    // PROP-14, PROP-15, PROP-16
    let root = tempfile::tempdir().unwrap();
    let wallpaper = item(root.path(), properties(), Some(LOC));
    // "de-DE" has no exact entry: the base language "de" applies.
    let rig = Rig::new(|settings| settings.language = Some("de-DE".into()));
    let vm = open(&rig, &wallpaper, root.path());
    assert_eq!(text(&vm, "speed"), ("Tempo".into(), "Wie schnell".into()));
    // A blank text keeps the original; a blank help keeps the original.
    assert_eq!(text(&vm, "reset").0, "Animation");
    assert_eq!(text(&vm, "mute"), ("Stumm".into(), String::new()));
    assert_eq!(text(&vm, "quality").0, "Qualität");
    let ControlModel::LabelModel(label) = &vm.shown["heading"] else {
        panic!("not a label")
    };
    assert_eq!(label.value.as_deref(), Some("Aussehen"));
    let ControlModel::ButtonModel(button) = &vm.shown["reset"] else {
        panic!("not a button")
    };
    assert_eq!(button.value.as_deref(), Some("Neustart"));
    // Items are replaced position by position up to the shorter list.
    let ControlModel::DropdownModel(quality) = &vm.shown["quality"] else {
        panic!("not a dropdown")
    };
    assert_eq!(
        quality.items.as_deref(),
        Some(&["Niedrig".to_owned(), "Mittel".to_owned(), "High".to_owned()][..])
    );
    // What is stored and sent stays untranslated, values included.
    let ControlModel::DropdownModel(stored) = &vm.controls["quality"] else {
        panic!("not a dropdown")
    };
    assert_eq!(stored.items.as_deref().unwrap()[0], "Low");
    assert_eq!(stored.value, 1);
    let copy = std::fs::read_to_string(
        root.path()
            .join("SaveData/wpdata/project/1/LivelyProperties.json"),
    )
    .unwrap();
    assert!(
        !copy.contains("Tempo") && !copy.contains("Niedrig"),
        "{copy}"
    );
}

#[test]
fn an_exact_code_wins_and_an_unknown_language_changes_nothing() {
    // PROP-14
    let root = tempfile::tempdir().unwrap();
    let wallpaper = item(root.path(), properties(), Some(LOC));
    let rig = Rig::new(|settings| settings.language = Some("zh-CN".into()));
    let vm = open(&rig, &wallpaper, root.path());
    assert_eq!(text(&vm, "speed").0, "速度");
    assert_eq!(text(&vm, "speed").1, "How fast", "no translated help");
    let rig = Rig::new(|settings| settings.language = Some("fr-FR".into()));
    let vm = open(&rig, &wallpaper, root.path());
    assert_eq!(text(&vm, "speed"), ("Speed".into(), "How fast".into()));
}

#[test]
fn a_missing_or_unreadable_translation_file_is_ignored() {
    // PROP-17
    let root = tempfile::tempdir().unwrap();
    let rig = Rig::new(|settings| settings.language = Some("de-DE".into()));
    let none = item(root.path(), properties(), None);
    let vm = open(&rig, &none, root.path());
    assert_eq!(text(&vm, "speed").0, "Speed");
    let other = tempfile::tempdir().unwrap();
    let broken = item(other.path(), properties(), Some("{ not json"));
    let vm = open(&rig, &broken, other.path());
    assert_eq!(text(&vm, "speed").0, "Speed");
    assert_eq!(vm.controls.len(), 5, "the panel still opens");
}

#[test]
fn a_media_wallpaper_uses_the_default_controls_translations() {
    // PROP-14, PROP-36: video, gif and picture share the data folder's controls.
    let root = tempfile::tempdir().unwrap();
    let rig = Rig::new(|settings| settings.language = Some("de-DE".into()));
    let defaults = rig.data.path().join("Mpv");
    std::fs::create_dir_all(&defaults).unwrap();
    std::fs::write(
        defaults.join("LivelyProperties.json"),
        serde_json::json!({"gamma": {"type": "slider", "text": "Gamma", "help": "", "min": -100, "max": 100, "value": 0, "step": 1}}).to_string(),
    )
    .unwrap();
    std::fs::write(
        defaults.join("LivelyProperties.loc.json"),
        r#"{"Languages": {"de": {"gamma": {"text": "Gamma-Wert"}}}}"#,
    )
    .unwrap();
    let folder = root.path().join("wallpapers").join("clip");
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(folder.join("clip.mp4"), "x").unwrap();
    std::fs::write(
        folder.join("LivelyInfo.json"),
        serde_json::json!({"Title": "Clip", "Type": 7, "FileName": "clip.mp4"}).to_string(),
    )
    .unwrap();
    let vm = open(&rig, &folder.to_string_lossy(), root.path());
    assert_eq!(text(&vm, "gamma").0, "Gamma-Wert");
    assert_eq!(text(&vm, "gamma").1, "");
}
