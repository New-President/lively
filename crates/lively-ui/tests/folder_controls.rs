use lively_ui::CustomiseViewModel;
use serde_json::json;

#[test]
fn folder_control_lists_filtered_files_and_imports_without_overwriting() {
    let temp = tempfile::tempdir().unwrap();
    let wallpaper = temp.path().join("wallpaper");
    std::fs::create_dir_all(wallpaper.join("images")).unwrap();
    std::fs::write(wallpaper.join("images/a.png"), "original").unwrap();
    std::fs::write(wallpaper.join("images/hidden.txt"), "ignore").unwrap();
    let source = temp.path().join("a.png");
    std::fs::write(&source, "imported").unwrap();
    let controls = serde_json::from_value(json!({"image":{"type":"folderDropdown","folder":"images","filter":"*.png|*.jpg","value":"a.png"}})).unwrap();
    let mut vm = CustomiseViewModel::new(
        wallpaper.to_string_lossy().into_owned(),
        "monitor".into(),
        controls,
    );
    vm.refresh_folder_items().unwrap();
    assert_eq!(vm.folder_items["image"], ["a.png"]);
    assert_eq!(
        vm.import_folder_files("image", &[source]).unwrap(),
        Some("a (1).png".into())
    );
    assert_eq!(
        std::fs::read_to_string(wallpaper.join("images/a.png")).unwrap(),
        "original"
    );
    assert_eq!(
        std::fs::read_to_string(wallpaper.join("images/a (1).png")).unwrap(),
        "imported"
    );
    assert_eq!(vm.folder_items["image"], ["a (1).png", "a.png"]);
}
#[test]
fn unsafe_control_folder_is_rejected_before_copy() {
    let temp = tempfile::tempdir().unwrap();
    let controls = serde_json::from_value(
        json!({"image":{"type":"folderDropdown","folder":"../outside","filter":"*","value":null}}),
    )
    .unwrap();
    let mut vm = CustomiseViewModel::new(
        temp.path().join("wallpaper").to_string_lossy().into_owned(),
        "monitor".into(),
        controls,
    );
    assert!(vm.refresh_folder_items().is_err());
    assert!(vm.import_folder_files("image", &[]).is_err());
    assert!(!temp.path().join("outside").exists());
}

#[test]
// PROP-30, PROP-32, PROP-34, PROP-35: missing control folder is created, missing saved value
// falls back to first file, adding multiple files selects last only when unset, and deleting
// middle/last entries selects next or previous.
fn folder_control_missing_selection_multi_add_and_delete_next_previous() {
    let temp = tempfile::tempdir().unwrap();
    let wallpaper = temp.path().join("wallpaper");
    std::fs::create_dir_all(&wallpaper).unwrap();

    // PROP-30: missing folder is created on refresh.
    let controls = serde_json::from_value(json!({
        "image": {
            "type": "folderDropdown",
            "folder": "assets",
            "filter": "*.png|*.jpg",
            "value": null
        }
    }))
    .unwrap();
    let mut vm = CustomiseViewModel::new(
        wallpaper.to_string_lossy().into_owned(),
        "monitor".into(),
        controls,
    );
    vm.refresh_folder_items().unwrap();
    assert!(wallpaper.join("assets").is_dir());
    assert!(vm.folder_items["image"].is_empty());

    // PROP-34: adding several files with nothing selected selects the last added file.
    let s1 = temp.path().join("alpha.png");
    let s2 = temp.path().join("beta.jpg");
    let s3 = temp.path().join("gamma.png");
    std::fs::write(&s1, "1").unwrap();
    std::fs::write(&s2, "2").unwrap();
    std::fs::write(&s3, "3").unwrap();
    assert_eq!(
        vm.import_folder_files("image", &[s1.clone(), s2.clone()])
            .unwrap(),
        Some("beta.jpg".into())
    );

    // Simulate selection stored as "alpha.png"; adding multiple files keeps the current selection,
    // whereas adding a single file selects it.
    let controls = serde_json::from_value(json!({
        "image": {
            "type": "folderDropdown",
            "folder": "assets",
            "filter": "*.png|*.jpg",
            "value": "alpha.png"
        }
    }))
    .unwrap();
    let mut vm = CustomiseViewModel::new(
        wallpaper.to_string_lossy().into_owned(),
        "monitor".into(),
        controls,
    );
    vm.refresh_folder_items().unwrap();
    let s4 = temp.path().join("delta.png");
    std::fs::write(&s4, "4").unwrap();
    assert_eq!(
        vm.import_folder_files("image", &[s3, s4]).unwrap(),
        Some("alpha.png".into())
    );
    let s5 = temp.path().join("epsilon.png");
    std::fs::write(&s5, "5").unwrap();
    assert_eq!(
        vm.import_folder_files("image", &[s5]).unwrap(),
        Some("epsilon.png".into())
    );

    // PROP-32: a saved file that no longer exists falls back to the first file in the folder.
    let missing_controls = serde_json::from_value(json!({
        "image": {
            "type": "folderDropdown",
            "folder": "assets",
            "filter": "*.png|*.jpg",
            "value": "deleted.png"
        }
    }))
    .unwrap();
    let mut missing_vm = CustomiseViewModel::new(
        wallpaper.to_string_lossy().into_owned(),
        "monitor".into(),
        missing_controls,
    );
    missing_vm.refresh_folder_items().unwrap();
    assert_eq!(
        missing_vm.missing_selections(),
        vec![("image".into(), "alpha.png".into())]
    );

    // PROP-35: deleting a middle entry selects the next; deleting the last selects the previous.
    let middle_controls = serde_json::from_value(json!({
        "image": {
            "type": "folderDropdown",
            "folder": "assets",
            "filter": "*.png|*.jpg",
            "value": "beta.jpg"
        }
    }))
    .unwrap();
    let mut middle_vm = CustomiseViewModel::new(
        wallpaper.to_string_lossy().into_owned(),
        "monitor".into(),
        middle_controls,
    );
    middle_vm.refresh_folder_items().unwrap();
    let (path, next) = middle_vm.selected_file("image").unwrap();
    assert_eq!(path, wallpaper.join("assets/beta.jpg"));
    assert_eq!(next, Some("delta.png".into()));

    let last_controls = serde_json::from_value(json!({
        "image": {
            "type": "folderDropdown",
            "folder": "assets",
            "filter": "*.png|*.jpg",
            "value": "gamma.png"
        }
    }))
    .unwrap();
    let mut last_vm = CustomiseViewModel::new(
        wallpaper.to_string_lossy().into_owned(),
        "monitor".into(),
        last_controls,
    );
    last_vm.refresh_folder_items().unwrap();
    let (path, prev) = last_vm.selected_file("image").unwrap();
    assert_eq!(path, wallpaper.join("assets/gamma.png"));
    assert_eq!(prev, Some("epsilon.png".into()));
}
