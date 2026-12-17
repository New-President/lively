//! PROP-35 at the panel: deleting the selected file of a folder control, as
//! `FolderDropdown.xaml.cs` `Delete_Button_Click` does.
#![cfg(windows)]
#![allow(dead_code)] // The shared rig offers more than this file needs.
mod common;
use common::Rig;
use lively_models::{ControlModel, WallpaperArrangement};
use lively_ui::worker::{Command, Reply};
use std::path::{Path, PathBuf};

/// A wallpaper whose folder control lists three pictures, `b.png` selected. Each picture is a
/// different solid colour, so that a preview says which file it shows.
fn wallpaper(root: &Path) -> PathBuf {
    let folder = root.join("wallpapers").join("project");
    let images = folder.join("images");
    std::fs::create_dir_all(&images).unwrap();
    std::fs::write(
        folder.join("LivelyInfo.json"),
        serde_json::json!({"Title": "Project", "Type": 1, "FileName": "index.html"}).to_string(),
    )
    .unwrap();
    std::fs::write(folder.join("index.html"), "<p>x</p>").unwrap();
    std::fs::write(
        folder.join("LivelyProperties.json"),
        serde_json::json!({
            "image": {"type": "folderDropdown", "text": "Picture", "help": "", "folder": "images",
                "filter": "*.png", "value": "b.png"}
        })
        .to_string(),
    )
    .unwrap();
    for (name, colour) in [
        ("a", [230, 20, 20]),
        ("b", [20, 230, 20]),
        ("c", [20, 20, 230]),
    ] {
        image::RgbImage::from_pixel(48, 48, image::Rgb(colour))
            .save(images.join(format!("{name}.png")))
            .unwrap();
    }
    folder
}

fn open(rig: &Rig, folder: &Path, root: &Path) -> lively_ui::CustomiseViewModel {
    let screen = lively_ipc::display::ScreenData {
        device_id: "display-1".into(),
        index: 1,
        is_primary: true,
        ..Default::default()
    };
    match rig
        .send(Command::OpenProperties {
            wallpaper: folder.to_string_lossy().into_owned(),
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

fn delete(rig: &Rig) -> Result<lively_ui::CustomiseViewModel, lively_ui::UiError> {
    match rig.send(Command::DeletePropertyFile {
        name: "image".into(),
    })? {
        Reply::Customise(vm) => Ok(*vm),
        other => panic!("expected the panel, got {other:?}"),
    }
}

fn selected(vm: &lively_ui::CustomiseViewModel) -> Option<String> {
    let ControlModel::FolderDropdownModel(control) = &vm.controls["image"] else {
        panic!("not a folder control")
    };
    control.value.clone()
}

/// Which of the three colours a preview shows: 0 red, 1 green, 2 blue.
fn colour(vm: &lively_ui::CustomiseViewModel) -> Option<usize> {
    let picture = vm.folder_previews.get("image")?;
    let pixel = &picture.rgba[(picture.rgba.len() / 8) * 4..][..3];
    (0..3).max_by_key(|channel| pixel[*channel])
}

fn stored_selection(root: &Path) -> serde_json::Value {
    let copy =
        std::fs::read_to_string(root.join("SaveData/wpdata/project/1/LivelyProperties.json"))
            .unwrap();
    serde_json::from_str::<serde_json::Value>(&copy).unwrap()["image"]["value"].clone()
}

#[test]
// PROP-35: deleting the selected file selects the next one (the previous one when it was the
// last), a lone file leaves no selection; the file leaves the disk, the choice is stored, the
// player is told before the file goes, and the preview is the new selection's, never the
// deleted file's.
fn deleting_the_selected_file_selects_next_then_previous_then_nothing() {
    let root = tempfile::tempdir().unwrap();
    let folder = wallpaper(root.path());
    let images = folder.join("images");
    let rig = Rig::new(|_| {});
    let vm = open(&rig, &folder, root.path());
    assert_eq!(vm.folder_items["image"], ["a.png", "b.png", "c.png"]);
    assert_eq!(selected(&vm).as_deref(), Some("b.png"));
    assert_eq!(colour(&vm), Some(1), "the preview shows b.png");
    rig.take_log();

    // The middle file: the next one is selected.
    let vm = delete(&rig).unwrap();
    assert_eq!(selected(&vm).as_deref(), Some("c.png"));
    assert_eq!(vm.folder_items["image"], ["a.png", "c.png"]);
    assert!(!images.join("b.png").exists());
    assert!(images.join("a.png").is_file() && images.join("c.png").is_file());
    assert_eq!(
        colour(&vm),
        Some(2),
        "the preview shows c.png, not the deleted b.png"
    );
    assert_eq!(stored_selection(root.path()), "c.png");
    let log = rig.take_log();
    assert_eq!(log.len(), 1, "{log:?}");
    assert!(
        log[0].starts_with("message ") && log[0].contains(r#"images\\c.png"#),
        "{log:?}"
    );

    // The last file: the previous one is selected.
    let vm = delete(&rig).unwrap();
    assert_eq!(selected(&vm).as_deref(), Some("a.png"));
    assert_eq!(vm.folder_items["image"], ["a.png"]);
    assert!(!images.join("c.png").exists());
    assert_eq!(
        colour(&vm),
        Some(0),
        "the preview shows a.png, not the deleted c.png"
    );
    assert_eq!(stored_selection(root.path()), "a.png");
    assert!(rig.take_log()[0].contains(r#"images\\a.png"#));

    // The only file: nothing is left to select, and no preview of the deleted file stays.
    let vm = delete(&rig).unwrap();
    assert_eq!(selected(&vm), None);
    assert!(vm.folder_items["image"].is_empty());
    assert!(!images.join("a.png").exists());
    assert!(images.read_dir().unwrap().next().is_none());
    assert!(
        vm.folder_previews.is_empty(),
        "{:?}",
        vm.folder_previews.keys()
    );
    assert!(stored_selection(root.path()).is_null());
    assert!(
        rig.take_log().is_empty(),
        "no file is selected, so none is sent"
    );

    // Nothing selected: nothing to delete.
    assert!(delete(&rig).is_err());
}
