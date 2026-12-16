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
