//! The customise panel's messages to the wallpaper, as `CustomiseWallpaperViewModel.cs` sends
//! them (PROP-05, 06, 08, 09, 10, 18, 20, 22, 24, 25), through the worker and the fake core.
#![cfg(windows)]
#![allow(dead_code)] // The shared rig offers more than this file needs.
mod common;
use common::Rig;
use lively_ipc::desktop;
use lively_models::WallpaperArrangement;
use lively_ui::worker::{Command, Reply};
use serde_json::{Value, json};
use std::path::{Path, PathBuf};

/// A web wallpaper with one control of every kind that sends something.
fn wallpaper(root: &Path) -> PathBuf {
    let folder = root.join("wallpapers").join("project");
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(
        folder.join("LivelyInfo.json"),
        json!({"Title": "Project", "Type": 1, "FileName": "index.html"}).to_string(),
    )
    .unwrap();
    std::fs::write(folder.join("index.html"), "<p>x</p>").unwrap();
    std::fs::write(
        folder.join("LivelyProperties.json"),
        json!({
            "heading": {"type": "label", "text": "Section", "value": "Look"},
            "on": {"type": "checkbox", "text": "Enabled", "help": "", "value": false},
            "speed": {"type": "slider", "text": "Speed", "min": 0, "max": 10, "step": 1, "value": 3},
            "title": {"type": "textbox", "text": "Title", "value": "abc"},
            "mode": {"type": "dropdown", "text": "Mode", "items": ["a", "b", "c"], "value": 0},
            "fit": {"type": "scalerDropdown", "text": "Fit", "items": ["none", "fill", "uniform"], "value": 1},
            "tint": {"type": "color", "text": "Tint", "value": "#ff0000"},
            "go": {"type": "button", "text": "Run", "value": "Start"}
        })
        .to_string(),
    )
    .unwrap();
    folder
}

fn screen(index: i32) -> lively_ipc::display::ScreenData {
    lively_ipc::display::ScreenData {
        device_id: format!("display-{index}"),
        index,
        is_primary: index == 1,
        ..Default::default()
    }
}

fn open(
    rig: &Rig,
    folder: &Path,
    root: &Path,
    index: i32,
    arrangement: WallpaperArrangement,
) -> lively_ui::CustomiseViewModel {
    match rig
        .send(Command::OpenProperties {
            wallpaper: folder.to_string_lossy().into_owned(),
            library_root: root.to_string_lossy().into_owned(),
            selected: screen(index),
            arrangement,
        })
        .unwrap()
    {
        Reply::Customise(vm) => *vm,
        other => panic!("expected the panel, got {other:?}"),
    }
}

fn change(
    rig: &Rig,
    vm: &lively_ui::CustomiseViewModel,
    name: &str,
    value: Value,
) -> Result<lively_ui::CustomiseViewModel, lively_ui::UiError> {
    match rig.send(Command::ChangeProperties {
        wallpaper: vm.wallpaper.clone(),
        display: vm.display.clone(),
        name: name.into(),
        value,
    })? {
        Reply::Customise(vm) => Ok(*vm),
        other => panic!("expected the panel, got {other:?}"),
    }
}

/// The messages since the last call, as JSON.
fn sent(rig: &Rig) -> Vec<(String, Value)> {
    std::mem::take(&mut rig.core().messages)
        .into_iter()
        .map(|(display, text)| (display, serde_json::from_str(&text).unwrap()))
        .collect()
}

fn copy(root: &Path, folder: &str) -> Value {
    let path = root.join("SaveData/wpdata/project").join(folder);
    serde_json::from_str(&std::fs::read_to_string(path.join("LivelyProperties.json")).unwrap())
        .unwrap()
}

#[test]
// PROP-05, 06, 08, 09, 10, 22, 24, 25: each control kind sends its own message type with its
// name and value when it changes, a textbox on every edit, a button every press with no value,
// and a label nothing; an unchanged value sends nothing; the stored copy follows.
fn each_control_kind_sends_its_message_when_changed() {
    let root = tempfile::tempdir().unwrap();
    let folder = wallpaper(root.path());
    let rig = Rig::new(|_| {});
    let mut vm = open(&rig, &folder, root.path(), 1, WallpaperArrangement::per);
    assert_eq!(vm.display, "display-1");
    assert!(sent(&rig).is_empty(), "opening the panel sends nothing");

    let steps = [
        ("on", json!(true), 18, json!({"Value": true})),
        // The slider message carries its step.
        ("speed", json!(7.0), 12, json!({"Value": 7.0, "Step": 1.0})),
        // A textbox sends every edit, not the final text only.
        ("title", json!("abcd"), 13, json!({"Value": "abcd"})),
        ("title", json!("abcde"), 13, json!({"Value": "abcde"})),
        ("mode", json!(2), 14, json!({"Value": 2})),
        // The scaler dropdown is its own message type, 19, not the plain dropdown's 14.
        ("fit", json!(2), 19, json!({"Value": 2})),
        ("tint", json!("#00ff00"), 17, json!({"Value": "#00ff00"})),
    ];
    for (name, value, kind, rest) in steps {
        vm = change(&rig, &vm, name, value).unwrap();
        let messages = sent(&rig);
        let mut expected = json!({"Type": kind, "Name": name});
        for (key, value) in rest.as_object().unwrap() {
            expected[key] = value.clone();
        }
        assert_eq!(messages, [("display-1".to_string(), expected)], "{name}");
    }
    // The values reached the stored copy of this display.
    let stored = copy(root.path(), "1");
    assert_eq!(stored["on"]["value"], true);
    assert_eq!(stored["speed"]["value"], 7.0);
    assert_eq!(stored["title"]["value"], "abcde");
    assert_eq!(stored["mode"]["value"], 2);
    assert_eq!(stored["fit"]["value"], 2);
    assert_eq!(stored["tint"]["value"], "#00ff00");

    // The same value again: nothing is sent.
    for (name, value) in [
        ("on", json!(true)),
        ("fit", json!(2)),
        ("title", json!("abcde")),
    ] {
        change(&rig, &vm, name, value).unwrap();
    }
    assert!(sent(&rig).is_empty());

    // A button sends its name on every press, and no value.
    for _ in 0..2 {
        vm = change(&rig, &vm, "go", Value::Null).unwrap();
        assert_eq!(
            sent(&rig),
            [(
                "display-1".to_string(),
                json!({"Type": 16, "Name": "go", "IsDefault": false})
            )]
        );
    }

    // A label is shown only: it cannot be changed and nothing is sent.
    assert!(change(&rig, &vm, "heading", json!("Other")).is_err());
    assert!(sent(&rig).is_empty());
    assert_eq!(copy(root.path(), "1")["heading"]["value"], "Look");
}

#[test]
// PROP-20: in per-display mode a change goes to the wallpaper on that display only; in span and
// duplicate mode the display is left empty, which is the core's "every instance".
fn changes_reach_one_display_or_every_instance() {
    for (arrangement, expected, folder) in [
        (WallpaperArrangement::per, "display-2", "2"),
        (WallpaperArrangement::span, "", "span"),
        (WallpaperArrangement::duplicate, "", "duplicate"),
    ] {
        let root = tempfile::tempdir().unwrap();
        let wallpaper_folder = wallpaper(root.path());
        let rig = Rig::new(|_| {});
        let vm = open(&rig, &wallpaper_folder, root.path(), 2, arrangement);
        change(&rig, &vm, "on", json!(true)).unwrap();
        let messages = sent(&rig);
        assert_eq!(messages.len(), 1);
        assert_eq!(messages[0].0, expected, "{arrangement:?}");
        assert_eq!(copy(root.path(), folder)["on"]["value"], true);
    }
}

#[test]
// PROP-18: the panel edits the property copy of the wallpaper that runs, on whichever display it
// runs, even when another display is selected; the copy of the selected display is not created.
fn the_running_copy_on_another_display_is_the_one_edited() {
    let root = tempfile::tempdir().unwrap();
    let folder = wallpaper(root.path());
    let running_copy = root
        .path()
        .join("running-copy")
        .join("LivelyProperties.json");
    let rig = Rig::new(|_| {});
    rig.core().running = vec![desktop::GetWallpapersResponse {
        lively_info_path: folder.to_string_lossy().into_owned(),
        property_copy_path: running_copy.to_string_lossy().into_owned(),
        screen: Some(desktop::ScreenData {
            device_id: "display-2".into(),
            index: 2,
            ..Default::default()
        }),
        ..Default::default()
    }];
    // Display 1 is selected; the wallpaper runs on display 2.
    let vm = open(&rig, &folder, root.path(), 1, WallpaperArrangement::per);
    assert_eq!(vm.display, "display-2");
    change(&rig, &vm, "on", json!(true)).unwrap();
    assert_eq!(sent(&rig)[0].0, "display-2");
    let stored: Value =
        serde_json::from_str(&std::fs::read_to_string(&running_copy).unwrap()).unwrap();
    assert_eq!(stored["on"]["value"], true);
    assert!(!root.path().join("SaveData/wpdata/project/1").exists());
    // The original file keeps its default.
    let source: Value = serde_json::from_str(
        &std::fs::read_to_string(folder.join("LivelyProperties.json")).unwrap(),
    )
    .unwrap();
    assert_eq!(source["on"]["value"], false);
}
