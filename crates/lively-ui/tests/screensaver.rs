//! SCR-26..32: the screensaver tab's decisions and its layout file.
use lively_models::{
    DisplayMonitor, Rectangle, ScreensaverType, WallpaperArrangement as Arrangement,
};
use lively_ui::UiError;
use lively_ui::screensaver::{
    self as saver, Layouts, Pictures, Running, add, can_add, can_remove, effective_arrangement,
    entry, placements, remove, tiles,
};

const PER: Arrangement = Arrangement::per;
const SPAN: Arrangement = Arrangement::span;
const DUPLICATE: Arrangement = Arrangement::duplicate;

fn display(id: &str, index: i32, bounds: Rectangle, primary: bool) -> DisplayMonitor {
    DisplayMonitor {
        device_id: Some(id.into()),
        index,
        is_primary: primary,
        bounds,
        ..Default::default()
    }
}

fn two() -> (DisplayMonitor, DisplayMonitor) {
    (
        display("A", 1, Rectangle::new(0, 0, 1920, 1080), true),
        display("B", 2, Rectangle::new(1920, 0, 1920, 1080), false),
    )
}

#[test]
fn adding_needs_the_different_type() {
    // SCR-26
    assert!(!can_add(ScreensaverType::wallpaper));
    assert!(can_add(ScreensaverType::different));
}

#[test]
fn the_shown_arrangement_is_the_wallpapers_unless_the_type_is_different() {
    // SCR-27
    for wallpaper in [PER, SPAN, DUPLICATE] {
        for screensaver in [PER, SPAN, DUPLICATE] {
            assert_eq!(
                effective_arrangement(ScreensaverType::wallpaper, wallpaper, screensaver),
                wallpaper
            );
            assert_eq!(
                effective_arrangement(ScreensaverType::different, wallpaper, screensaver),
                screensaver
            );
        }
    }
}

#[test]
fn add_picks_per_display_and_replaces_an_existing_choice() {
    // SCR-28
    let (a, b) = two();
    let mut layouts = Layouts::new();
    add(&mut layouts, PER, &b, &a, "C:/lib/one");
    add(&mut layouts, PER, &a, &a, "C:/lib/two");
    assert_eq!(layouts.len(), 1);
    assert_eq!(layouts[0].layout, PER);
    assert_eq!(layouts[0].wallpapers.as_ref().unwrap().len(), 2);
    add(&mut layouts, PER, &b, &a, "C:/lib/three");
    let wallpapers = layouts[0].wallpapers.as_ref().unwrap();
    assert_eq!(wallpapers.len(), 2, "replaced, not appended");
    assert_eq!(
        entry(&layouts, PER, &b)
            .unwrap()
            .lively_info_path
            .as_deref(),
        Some("C:/lib/three")
    );
    assert_eq!(
        entry(&layouts, PER, &a)
            .unwrap()
            .lively_info_path
            .as_deref(),
        Some("C:/lib/two")
    );
}

#[test]
fn span_and_duplicate_keep_one_entry_each_on_the_primary_display() {
    // SCR-28: one entry per arrangement, so each keeps its own choice.
    let (a, b) = two();
    let mut layouts = Layouts::new();
    add(&mut layouts, SPAN, &b, &a, "C:/lib/span");
    add(&mut layouts, DUPLICATE, &b, &a, "C:/lib/dup");
    add(&mut layouts, SPAN, &b, &a, "C:/lib/span2");
    assert_eq!(layouts.len(), 2);
    let span = entry(&layouts, SPAN, &b).unwrap();
    assert_eq!(span.lively_info_path.as_deref(), Some("C:/lib/span2"));
    assert!(span.display.as_ref().unwrap().same_device(&a));
    assert_eq!(
        entry(&layouts, DUPLICATE, &b)
            .unwrap()
            .lively_info_path
            .as_deref(),
        Some("C:/lib/dup")
    );
}

#[test]
fn an_empty_entry_of_the_same_arrangement_is_reused() {
    // Upstream appends a second entry of the same layout here; one is enough.
    let (a, b) = two();
    let mut layouts = Layouts::new();
    add(&mut layouts, SPAN, &a, &a, "C:/lib/x");
    layouts[0].wallpapers = Some(Vec::new());
    add(&mut layouts, SPAN, &b, &a, "C:/lib/y");
    assert_eq!(layouts.len(), 1);
    assert_eq!(layouts[0].wallpapers.as_ref().unwrap().len(), 1);
}

#[test]
fn remove_is_enabled_only_for_a_saved_choice_in_different() {
    // SCR-29
    let (a, b) = two();
    let mut layouts = Layouts::new();
    add(&mut layouts, PER, &a, &a, "C:/lib/one");
    assert!(can_remove(&layouts, ScreensaverType::different, PER, &a));
    assert!(!can_remove(&layouts, ScreensaverType::different, PER, &b));
    assert!(!can_remove(&layouts, ScreensaverType::wallpaper, PER, &a));
    assert!(!can_remove(&layouts, ScreensaverType::different, SPAN, &a));
    add(&mut layouts, DUPLICATE, &a, &a, "C:/lib/two");
    assert!(can_remove(
        &layouts,
        ScreensaverType::different,
        DUPLICATE,
        &b
    ));
}

#[test]
fn remove_deletes_one_display_or_the_whole_arrangement() {
    // SCR-29
    let (a, b) = two();
    let mut layouts = Layouts::new();
    add(&mut layouts, PER, &a, &a, "C:/lib/one");
    add(&mut layouts, PER, &b, &a, "C:/lib/two");
    add(&mut layouts, SPAN, &a, &a, "C:/lib/span");
    remove(&mut layouts, PER, &a);
    assert!(entry(&layouts, PER, &a).is_none());
    assert!(entry(&layouts, PER, &b).is_some());
    remove(&mut layouts, SPAN, &b);
    assert!(entry(&layouts, SPAN, &a).is_none());
    assert!(!can_remove(&layouts, ScreensaverType::different, SPAN, &a));
}

#[test]
fn the_layout_file_is_the_upstream_one_and_round_trips() {
    // SCR-30 with SCR-28: the folder, the display and unknown fields survive.
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("ScreenSaverLayout.json");
    let upstream = r#"[
  {
    "Layout": 0,
    "Wallpapers": [
      {
        "LivelyScreen": { "Bounds": "0, 0, 1920, 1080", "DeviceId": "A", "DeviceName": "\\\\.\\DISPLAY1", "DisplayName": "Generic", "HMonitor": { "value": 65537 }, "Index": 1, "IsPrimary": true, "WorkingArea": "0, 0, 1920, 1040", "isStale": false },
        "LivelyInfoPath": "C:\\Lively\\wallpapers\\abc",
        "FutureField": 7
      }
    ]
  }
]"#;
    std::fs::write(&path, upstream).unwrap();
    let mut layouts = saver::load(&path).unwrap();
    let (a, b) = two();
    assert_eq!(
        entry(&layouts, PER, &a)
            .unwrap()
            .lively_info_path
            .as_deref(),
        Some(r"C:\Lively\wallpapers\abc")
    );
    add(&mut layouts, PER, &b, &a, r"C:\Lively\wallpapers\def");
    saver::store(&path, &layouts).unwrap();
    let text = std::fs::read_to_string(&path).unwrap();
    assert!(text.contains("FutureField"), "{text}");
    let again = saver::load(&path).unwrap();
    assert_eq!(again.len(), 1);
    assert_eq!(again[0].wallpapers.as_ref().unwrap().len(), 2);
}

#[test]
fn a_missing_file_is_empty_and_a_broken_one_is_an_error() {
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("ScreenSaverLayout.json");
    assert!(saver::load(&path).unwrap().is_empty());
    std::fs::write(&path, "{ not json").unwrap();
    // Saving over it would lose what the user had.
    assert!(saver::load(&path).is_err());
}

fn pictures(preview: &str, thumbnail: &str) -> Pictures {
    Pictures {
        preview: (!preview.is_empty()).then(|| preview.into()),
        thumbnail: (!thumbnail.is_empty()).then(|| thumbnail.into()),
    }
}

#[test]
fn a_missing_saved_wallpaper_is_left_out_without_an_error_and_not_saved() {
    // SCR-31
    let (a, b) = two();
    let mut layouts = Layouts::new();
    add(&mut layouts, PER, &a, &a, "C:/lib/gone");
    add(&mut layouts, PER, &b, &a, "C:/lib/here");
    let shown = tiles(
        &mut layouts,
        ScreensaverType::different,
        PER,
        PER,
        &[a.clone(), b.clone()],
        &[],
        |folder| {
            if folder.ends_with("gone") {
                Err(UiError("missing".into()))
            } else {
                Ok(pictures("", "C:/lib/here/t.jpg"))
            }
        },
    );
    assert_eq!(shown[0].picture, None);
    assert_eq!(shown[1].picture.as_deref(), Some("C:/lib/here/t.jpg"));
    assert!(
        entry(&layouts, PER, &a).is_none(),
        "dropped from the preview"
    );
    assert!(entry(&layouts, PER, &b).is_some());
}

#[test]
fn a_missing_span_wallpaper_drops_the_whole_arrangement() {
    // SCR-31
    let (a, b) = two();
    let mut layouts = Layouts::new();
    add(&mut layouts, SPAN, &a, &a, "C:/lib/gone");
    let shown = tiles(
        &mut layouts,
        ScreensaverType::different,
        PER,
        SPAN,
        &[a.clone(), b.clone()],
        &[],
        |_| Err(UiError("missing".into())),
    );
    assert!(shown.iter().all(|tile| tile.picture.is_none()));
    assert!(layouts.is_empty());
}

#[test]
fn the_same_mode_shows_the_running_wallpapers_by_the_wallpaper_arrangement() {
    // SCR-32
    let (a, b) = two();
    let running = [
        Running {
            device_id: "B".into(),
            pictures: pictures("B/preview.gif", "B/thumb.jpg"),
        },
        Running {
            device_id: "A".into(),
            pictures: pictures("", "A/thumb.jpg"),
        },
    ];
    let mut layouts = Layouts::new();
    let per = tiles(
        &mut layouts,
        ScreensaverType::wallpaper,
        PER,
        PER,
        &[a.clone(), b.clone()],
        &running,
        |_| unreachable!("the same mode reads no library folder"),
    );
    assert_eq!(per[0].picture.as_deref(), Some("A/thumb.jpg"));
    assert_eq!(
        per[1].picture.as_deref(),
        Some("B/preview.gif"),
        "preview first"
    );
    for arrangement in [SPAN, DUPLICATE] {
        let shared = tiles(
            &mut layouts,
            ScreensaverType::wallpaper,
            arrangement,
            PER,
            &[a.clone(), b.clone()],
            &running,
            |_| unreachable!(),
        );
        assert!(
            shared
                .iter()
                .all(|tile| tile.picture.as_deref() == Some("B/preview.gif"))
        );
    }
    let none = tiles(
        &mut layouts,
        ScreensaverType::wallpaper,
        PER,
        PER,
        &[a],
        &[],
        |_| unreachable!(),
    );
    assert_eq!(none[0].picture, None);
}

#[test]
fn the_picture_of_the_displays_follows_the_arrangement() {
    // SCR-32: DisplaySelector geometry.
    let bounds = [
        Rectangle::new(0, 0, 1920, 1080),
        Rectangle::new(1920, 0, 1920, 1080),
    ];
    let (per, aspect) = placements(PER, &bounds);
    assert!((aspect - 3840.0 / 1080.0).abs() < 1e-4);
    assert_eq!((per[0].x, per[1].x), (0.0, 0.5));
    let (span, aspect) = placements(SPAN, &bounds);
    // Sample screens overlap by half: 1920 + 960 wide.
    assert!((aspect - 2880.0 / 1080.0).abs() < 1e-4);
    assert!((span[1].x - 960.0 / 2880.0).abs() < 1e-4);
    let (duplicate, aspect) = placements(DUPLICATE, &bounds);
    assert!((aspect - 2070.0 / 1230.0).abs() < 1e-4);
    assert!(duplicate[1].y > 0.0 && duplicate[1].x > 0.0);
    // One display is drawn as it is, whatever the arrangement.
    let (one, _) = placements(SPAN, &bounds[..1]);
    assert_eq!((one[0].x, one[0].width), (0.0, 1.0));
    // Negative positions are normalised.
    let (left, _) = placements(PER, &[Rectangle::new(-1920, 0, 1920, 1080), bounds[0]]);
    assert_eq!(left[0].x, 0.0);
    assert!(placements(PER, &[]).0.is_empty());
}

#[test]
fn every_tile_is_selected_unless_the_arrangement_is_per_screen() {
    assert!(saver::is_selected(SPAN, 0, 1));
    assert!(saver::is_selected(DUPLICATE, 1, 0));
    assert!(saver::is_selected(PER, 1, 1));
    assert!(!saver::is_selected(PER, 0, 1));
}

fn library_item(root: &std::path::Path, name: &str) -> String {
    let folder = root.join("wallpapers").join(name);
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(folder.join("index.html"), "<!doctype html><title>x</title>").unwrap();
    std::fs::write(folder.join("t.png"), b"not decoded here").unwrap();
    std::fs::write(
        folder.join("LivelyInfo.json"),
        serde_json::json!({"Title": name, "FileName": "index.html", "Thumbnail": "t.png", "Type": 1, "IsAbsolutePath": false}).to_string(),
    )
    .unwrap();
    folder.to_string_lossy().into_owned()
}

fn request(
    action: saver::Action,
    kind: ScreensaverType,
    arrangement: Arrangement,
    selected: usize,
) -> saver::Request {
    let (a, b) = two();
    saver::Request {
        action,
        kind,
        wallpaper_arrangement: PER,
        screensaver_arrangement: arrangement,
        displays: vec![a, b],
        selected,
        running: Vec::new(),
    }
}

#[test]
fn the_tab_adds_replaces_and_removes_through_a_temp_layout_file() {
    // SCR-28, SCR-29, SCR-32 with real files; no core, no desktop.
    let temp = tempfile::tempdir().unwrap();
    let paths = lively_ui::profile_paths(Some(&temp.path().join("profile"))).unwrap();
    let first = library_item(temp.path(), "first");
    let second = library_item(temp.path(), "second");
    let different = ScreensaverType::different;

    let view = saver::apply(&paths, &request(saver::Action::Show, different, PER, 0)).unwrap();
    assert!(view.tiles.iter().all(|tile| tile.picture.is_none()));
    assert!(!view.can_remove);
    assert!(
        !paths.screensaver_layout_path.exists(),
        "showing writes nothing"
    );

    let view = saver::apply(
        &paths,
        &request(saver::Action::Add(first.clone()), different, PER, 1),
    )
    .unwrap();
    assert_eq!(view.tiles[0].picture, None);
    assert!(
        view.tiles[1]
            .picture
            .as_deref()
            .unwrap()
            .ends_with("first\\t.png")
            || view.tiles[1]
                .picture
                .as_deref()
                .unwrap()
                .ends_with("first/t.png")
    );
    assert!(view.can_remove, "the selection (display 2) has a choice");
    let stored = saver::load(&paths.screensaver_layout_path).unwrap();
    assert_eq!(stored.len(), 1);

    // The other display has none, so nothing to remove there.
    let view = saver::apply(&paths, &request(saver::Action::Show, different, PER, 0)).unwrap();
    assert!(!view.can_remove);

    // Replace.
    let view = saver::apply(
        &paths,
        &request(saver::Action::Add(second.clone()), different, PER, 1),
    )
    .unwrap();
    assert!(view.tiles[1].picture.as_deref().unwrap().contains("second"));
    assert_eq!(
        saver::load(&paths.screensaver_layout_path).unwrap()[0]
            .wallpapers
            .as_ref()
            .unwrap()
            .len(),
        1
    );

    // The same type shows no saved choice and refuses to add.
    let same = saver::apply(
        &paths,
        &request(
            saver::Action::Add(first.clone()),
            ScreensaverType::wallpaper,
            PER,
            0,
        ),
    );
    assert!(same.is_err());

    // Remove.
    let view = saver::apply(&paths, &request(saver::Action::Remove, different, PER, 1)).unwrap();
    assert!(view.tiles.iter().all(|tile| tile.picture.is_none()));
    assert!(!view.can_remove);
    assert!(
        saver::load(&paths.screensaver_layout_path).unwrap()[0]
            .wallpapers
            .as_ref()
            .unwrap()
            .is_empty()
    );

    // A choice whose folder was deleted is left out and stays in the file.
    saver::apply(
        &paths,
        &request(saver::Action::Add(first.clone()), different, SPAN, 0),
    )
    .unwrap();
    std::fs::remove_dir_all(&first).unwrap();
    let view = saver::apply(&paths, &request(saver::Action::Show, different, SPAN, 0)).unwrap();
    assert!(view.tiles.iter().all(|tile| tile.picture.is_none()));
    assert!(!view.can_remove, "dropped from the view like upstream");
    assert!(
        saver::load(&paths.screensaver_layout_path)
            .unwrap()
            .iter()
            .any(|layout| layout.layout == SPAN)
    );
}

#[test]
fn a_broken_layout_file_is_shown_empty_and_never_overwritten() {
    let temp = tempfile::tempdir().unwrap();
    let paths = lively_ui::profile_paths(Some(&temp.path().join("profile"))).unwrap();
    std::fs::create_dir_all(paths.screensaver_layout_path.parent().unwrap()).unwrap();
    std::fs::write(&paths.screensaver_layout_path, "{ broken").unwrap();
    let item = library_item(temp.path(), "item");
    let different = ScreensaverType::different;
    let view = saver::apply(&paths, &request(saver::Action::Show, different, PER, 0)).unwrap();
    assert!(view.warning.is_some());
    assert!(
        saver::apply(
            &paths,
            &request(saver::Action::Add(item), different, PER, 0)
        )
        .is_err()
    );
    assert_eq!(
        std::fs::read_to_string(&paths.screensaver_layout_path).unwrap(),
        "{ broken"
    );
}
