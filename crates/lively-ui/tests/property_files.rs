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

fn delete(rig: &Rig, file: &str) -> Result<lively_ui::CustomiseViewModel, lively_ui::UiError> {
    match rig.send(Command::DeletePropertyFile {
        name: "image".into(),
        file: file.into(),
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
    let center = ((picture.height / 2) * picture.width + picture.width / 2) as usize * 4;
    let pixel = &picture.rgba[center..center + 3];
    (0..3).max_by_key(|channel| pixel[*channel])
}

fn stored_selection(root: &Path) -> serde_json::Value {
    let copy =
        std::fs::read_to_string(root.join("SaveData/wpdata/project/1/LivelyProperties.json"))
            .unwrap();
    serde_json::from_str::<serde_json::Value>(&copy).unwrap()["image"]["value"].clone()
}

#[test]
// PROP-26: a changed value is in the property copy, indented, by the time the panel closes.
// Upstream writes the copy once, when the dialog closes (`CustomiseWallpaperViewModel.OnClose`);
// this panel writes it at each change, so closing has nothing left to write. That differs only
// while the panel is open (a reader sees the change earlier, which is what the player reloads
// from); what a reader finds after the close is the same: the changed value in two-space
// indented JSON, and the wallpaper's own file untouched.
fn a_changed_value_is_in_the_indented_copy() {
    let root = tempfile::tempdir().unwrap();
    let folder = wallpaper(root.path());
    let rig = Rig::new(|_| {});
    let vm = open(&rig, &folder, root.path());
    let copy = root
        .path()
        .join("SaveData/wpdata/project/1/LivelyProperties.json");
    assert_eq!(selected(&vm).as_deref(), Some("b.png"));
    match rig
        .send(Command::ChangeProperties {
            wallpaper: vm.wallpaper.clone(),
            display: vm.display.clone(),
            name: "image".into(),
            value: serde_json::json!("c.png"),
        })
        .unwrap()
    {
        Reply::Customise(changed) => assert_eq!(selected(&changed).as_deref(), Some("c.png")),
        other => panic!("expected the panel, got {other:?}"),
    }
    // The panel is closed here: a new reader sees the file as it stands.
    let text = std::fs::read_to_string(&copy).unwrap();
    assert!(
        text.starts_with("{\n  \"image\": {\n    \""),
        "not indented: {text}"
    );
    let value: serde_json::Value = serde_json::from_str(&text).unwrap();
    assert_eq!(value["image"]["value"], "c.png");
    assert_eq!(value["image"]["type"], "folderDropdown");
    // The wallpaper's own file keeps the default.
    let original: serde_json::Value = serde_json::from_str(
        &std::fs::read_to_string(folder.join("LivelyProperties.json")).unwrap(),
    )
    .unwrap();
    assert_eq!(original["image"]["value"], "b.png");
    // Closing and opening the panel again: what the wallpaper's next reader gets is the change,
    // and the file keeps its indentation after nothing more was changed.
    let reopened = open(&rig, &folder, root.path());
    assert_eq!(selected(&reopened).as_deref(), Some("c.png"));
    assert_eq!(std::fs::read_to_string(&copy).unwrap(), text);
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
    let vm = delete(&rig, "b.png").unwrap();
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
    let vm = delete(&rig, "c.png").unwrap();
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
    let vm = delete(&rig, "a.png").unwrap();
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

    // Nothing is left to delete.
    assert!(delete(&rig, "a.png").is_err());
}

#[test]
// PROP-35: a file that is not selected can be deleted from the list too, as upstream's button on
// every row does. The selection, the stored copy, the preview and the player stay as they were
// (also when the deleted file has a neighbour that the selected-file rule would pick); a name
// outside the list is refused and nothing leaves the disk.
fn deleting_another_file_keeps_the_selection() {
    let root = tempfile::tempdir().unwrap();
    let folder = wallpaper(root.path());
    let images = folder.join("images");
    image::RgbImage::from_pixel(48, 48, image::Rgb([230, 230, 20]))
        .save(images.join("d.png"))
        .unwrap();
    let rig = Rig::new(|_| {});
    let vm = open(&rig, &folder, root.path());
    assert_eq!(
        vm.folder_items["image"],
        ["a.png", "b.png", "c.png", "d.png"]
    );
    assert_eq!(selected(&vm).as_deref(), Some("b.png"));
    rig.take_log();

    // The file after the selection: the selected-file rule would move to d.png.
    let vm = delete(&rig, "c.png").unwrap();
    assert_eq!(selected(&vm).as_deref(), Some("b.png"));
    assert_eq!(vm.folder_items["image"], ["a.png", "b.png", "d.png"]);
    assert!(!images.join("c.png").exists());
    assert!(images.join("b.png").is_file() && images.join("d.png").is_file());
    assert_eq!(colour(&vm), Some(1), "the preview still shows b.png");
    assert_eq!(stored_selection(root.path()), "b.png");
    assert!(
        rig.take_log().is_empty(),
        "the player keeps its file and is not told anything"
    );

    // The file before it, then the last one.
    for file in ["a.png", "d.png"] {
        let vm = delete(&rig, file).unwrap();
        assert_eq!(selected(&vm).as_deref(), Some("b.png"), "{file}");
        assert!(!images.join(file).exists());
        assert_eq!(colour(&vm), Some(1));
        assert_eq!(stored_selection(root.path()), "b.png");
        assert!(rig.take_log().is_empty());
    }
    assert_eq!(std::fs::read_dir(&images).unwrap().count(), 1);

    // Outside the list: refused, nothing is removed.
    std::fs::write(folder.join("keep.png"), "x").unwrap();
    for name in [r"..\keep.png", "../keep.png", "missing.png", ""] {
        assert!(delete(&rig, name).is_err(), "{name}");
    }
    assert!(folder.join("keep.png").is_file() && images.join("b.png").is_file());
}

#[test]
// PROP-33, PROP-34: adding files copies them into the control's folder; a name that is taken gets
// ` (n)` before the extension with the next free number, and nothing is overwritten. One added
// file becomes the selection, as the panel does after upstream's Add button.
fn adding_the_same_file_again_numbers_the_copy() {
    let root = tempfile::tempdir().unwrap();
    let folder = wallpaper(root.path());
    let images = folder.join("images");
    let rig = Rig::new(|_| {});
    open(&rig, &folder, root.path());
    let source = root.path().join("picked/a.png");
    std::fs::create_dir_all(source.parent().unwrap()).unwrap();
    std::fs::write(&source, "picked").unwrap();
    let add = |sources: &[&Path]| match rig
        .send(Command::ImportPropertyFiles {
            name: "image".into(),
            sources: sources.iter().map(|path| path.to_path_buf()).collect(),
        })
        .unwrap()
    {
        Reply::Customise(vm) => *vm,
        other => panic!("expected the panel, got {other:?}"),
    };

    // a.png is taken, so the first copy is "a (1).png", then "a (2).png", then "a (3).png".
    for (number, expected) in [(1, "a (1).png"), (2, "a (2).png"), (3, "a (3).png")] {
        let vm = add(&[&source]);
        assert_eq!(selected(&vm).as_deref(), Some(expected), "copy {number}");
        assert_eq!(
            std::fs::read_to_string(images.join(expected)).unwrap(),
            "picked"
        );
    }
    // The original a.png was never touched.
    assert_ne!(std::fs::read(images.join("a.png")).unwrap(), b"picked");
    assert_eq!(
        vm_files(&add(&[])),
        [
            "a (1).png",
            "a (2).png",
            "a (3).png",
            "a.png",
            "b.png",
            "c.png"
        ]
    );

    // Two files at once, one of them twice: each gets its own free name.
    let other = root.path().join("picked/z.png");
    std::fs::write(&other, "zed").unwrap();
    let vm = add(&[&other, &other]);
    assert_eq!(
        vm_files(&vm),
        [
            "a (1).png",
            "a (2).png",
            "a (3).png",
            "a.png",
            "b.png",
            "c.png",
            "z (1).png",
            "z.png"
        ]
    );
    assert_eq!(
        std::fs::read_to_string(images.join("z (1).png")).unwrap(),
        "zed"
    );

    // A file the control's filter does not accept is refused and copies nothing.
    let text = root.path().join("picked/notes.txt");
    std::fs::write(&text, "x").unwrap();
    assert!(
        rig.send(Command::ImportPropertyFiles {
            name: "image".into(),
            sources: vec![text],
        })
        .is_err()
    );
    assert!(!images.join("notes.txt").exists());
}

fn vm_files(vm: &lively_ui::CustomiseViewModel) -> Vec<String> {
    vm.folder_items["image"].clone()
}
