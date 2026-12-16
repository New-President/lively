use lively_ipc::{desktop, display};
use lively_models::WallpaperArrangement;
use lively_ui::property_target::select_property_target;
use std::path::Path;

fn screen(index: i32) -> display::ScreenData {
    display::ScreenData {
        device_id: format!("monitor-{index}"),
        index,
        ..Default::default()
    }
}
fn running(index: i32) -> desktop::GetWallpapersResponse {
    desktop::GetWallpapersResponse {
        lively_info_path: "library/wallpapers/project".into(),
        property_copy_path: format!(
            "library/SaveData/wpdata/project/{index}/LivelyProperties.json"
        ),
        screen: Some(desktop::ScreenData {
            device_id: format!("monitor-{index}"),
            index,
            ..Default::default()
        }),
        ..Default::default()
    }
}
#[test]
fn stopped_wallpaper_uses_upstream_index_span_and_duplicate_paths() {
    for (arrangement, folder, message_display) in [
        (WallpaperArrangement::per, "2", "monitor-2"),
        (WallpaperArrangement::span, "span", ""),
        (WallpaperArrangement::duplicate, "duplicate", ""),
    ] {
        let target = select_property_target(
            Path::new("library/wallpapers/project"),
            Path::new("library"),
            &screen(2),
            arrangement,
            &[],
        )
        .unwrap();
        assert_eq!(
            target.copy_path,
            Path::new("library/SaveData/wpdata/project")
                .join(folder)
                .join("LivelyProperties.json")
        );
        assert_eq!(target.message_display, message_display);
    }
}
#[test]
fn one_running_copy_overrides_selected_monitor_and_path() {
    let target = select_property_target(
        Path::new("library/wallpapers/project"),
        Path::new("library"),
        &screen(2),
        WallpaperArrangement::per,
        &[running(1)],
    )
    .unwrap();
    assert_eq!(
        target.copy_path,
        Path::new("library/SaveData/wpdata/project/1/LivelyProperties.json")
    );
    assert_eq!(target.message_display, "monitor-1");
}
#[test]
fn multiple_running_copies_select_matching_screen_or_first() {
    let copies = [running(1), running(2)];
    for (selected, expected) in [(2, "monitor-2"), (3, "monitor-1")] {
        let target = select_property_target(
            Path::new("library/wallpapers/project"),
            Path::new("library"),
            &screen(selected),
            WallpaperArrangement::per,
            &copies,
        )
        .unwrap();
        assert_eq!(target.message_display, expected);
    }
    let target = select_property_target(
        Path::new("library/wallpapers/project"),
        Path::new("library"),
        &screen(2),
        WallpaperArrangement::duplicate,
        &copies,
    )
    .unwrap();
    assert_eq!(target.message_display, "");
    assert_eq!(target.copy_path, Path::new(&copies[0].property_copy_path));
}
#[test]
fn source_can_never_become_the_property_copy() {
    let temp = tempfile::tempdir().unwrap();
    let source = temp.path().join("LivelyProperties.json");
    let bytes = r#"{"x":{"type":"checkbox","value":false}}"#;
    std::fs::write(&source, bytes).unwrap();
    assert!(
        lively_ui::CustomiseViewModel::load_at(
            "wallpaper".into(),
            "display".into(),
            &source,
            &source
        )
        .is_err()
    );
    assert_eq!(std::fs::read_to_string(source).unwrap(), bytes);
}
