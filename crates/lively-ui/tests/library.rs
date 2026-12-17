//! The library folder on temporary data, and the worker against the fake core.
use lively_ui::library::{delete, folder_size, item_folder, reveal_target, scan};
use std::path::Path;

/// Folders of an isolated profile below `root`: the cache stays inside it.
fn isolated(root: &Path) -> lively_common::CommonPaths {
    lively_ui::profile_paths(Some(&root.join("profile"))).unwrap()
}

#[cfg(windows)]
#[allow(dead_code)]
mod common;

fn item(folder: &Path, info: serde_json::Value) {
    std::fs::create_dir_all(folder).unwrap();
    std::fs::write(folder.join("LivelyInfo.json"), info.to_string()).unwrap();
    std::fs::write(folder.join("index.html"), "<p>test</p>").unwrap();
}

fn web(title: &str) -> serde_json::Value {
    serde_json::json!({ "Title": title, "Type": 1, "FileName": "index.html" })
}

// LIB-01, LIB-06
#[test]
fn both_library_folders_are_read_and_bad_items_are_skipped() {
    let data = tempfile::tempdir().unwrap();
    let base = data.path();
    item(&base.join("wallpapers/a"), web("Installed"));
    let mut subscribed = web("Temporary");
    subscribed["Id"] = "gallery-7".into();
    item(&base.join("SaveData/wptmp/b"), subscribed);
    std::fs::create_dir_all(base.join("wallpapers/broken")).unwrap();
    std::fs::write(base.join("wallpapers/broken/LivelyInfo.json"), "{").unwrap();
    std::fs::create_dir_all(base.join("wallpapers/unrelated")).unwrap();
    let (entries, skipped) = scan(base, &isolated(data.path()), "en-US").unwrap();
    let mut found: Vec<_> = entries
        .iter()
        .map(|e| (e.title.as_str(), e.gallery_id.as_str()))
        .collect();
    found.sort_unstable();
    assert_eq!(found, [("Installed", ""), ("Temporary", "gallery-7")]);
    assert_eq!(skipped.len(), 2);
    assert!(skipped.iter().any(|reason| reason.contains("broken")));
    assert!(skipped.iter().any(|reason| reason.contains("unrelated")));
}

// LIB-07
#[test]
fn metadata_translations_follow_the_culture_without_changing_the_file() {
    let data = tempfile::tempdir().unwrap();
    let folder = data.path().join("wallpapers/a");
    let mut info = web("Sea");
    info["Desc"] = "Waves".into();
    info["Author"] = "Ann".into();
    item(&folder, info);
    std::fs::write(
        folder.join("LivelyInfo.loc.json"),
        serde_json::json!({ "Languages": {
            "de": { "Title": "Meer", "Desc": "Wellen" },
            "de-CH": { "Title": "Meer (CH)", "Desc": "" },
        }})
        .to_string(),
    )
    .unwrap();
    let title = |culture: &str| {
        let entry = scan(data.path(), &isolated(data.path()), culture)
            .unwrap()
            .0
            .remove(0);
        (entry.title, entry.description, entry.author)
    };
    let german = ("Meer".into(), "Wellen".into(), "Ann".into());
    assert_eq!(title("de-DE"), german);
    assert_eq!(
        title("de-CH"),
        ("Meer (CH)".into(), "".into(), "Ann".into())
    );
    assert_eq!(title("fr-FR"), ("Sea".into(), "Waves".into(), "Ann".into()));
    assert!(
        std::fs::read_to_string(folder.join("LivelyInfo.json"))
            .unwrap()
            .contains("Sea")
    );
}

// LIB-46, LIB-48, LIB-49
#[test]
fn delete_removes_the_item_and_its_properties_but_never_outside_files() {
    let data = tempfile::tempdir().unwrap();
    let base = data.path().join("Library");
    let folder = base.join("wallpapers/a");
    item(&folder, web("Sea"));
    let properties = base.join("SaveData/wpdata/a/1");
    std::fs::create_dir_all(&properties).unwrap();
    std::fs::write(properties.join("LivelyProperties.json"), "{}").unwrap();
    let video = data.path().join("video.mp4");
    std::fs::write(&video, [0u8; 2048]).unwrap();
    let external = base.join("wallpapers/b");
    std::fs::create_dir_all(&external).unwrap();
    std::fs::write(
        external.join("LivelyInfo.json"),
        serde_json::json!({ "Title": "Clip", "Type": 7, "FileName": video, "IsAbsolutePath": true })
            .to_string(),
    )
    .unwrap();

    let entries = scan(&base, &isolated(data.path()), "en-US").unwrap().0;
    let by = |title: &str| entries.iter().find(|e| e.title == title).unwrap();
    assert!(by("Clip").external && !by("Sea").external);
    assert_eq!(reveal_target(by("Clip")), video);
    assert_eq!(reveal_target(by("Sea")), folder.join("index.html"));
    let mut link = by("Sea").clone();
    link.file = "https://example.com".into();
    assert_eq!(reveal_target(&link), Path::new(&link.id));
    assert!(folder_size(&folder) > 10);

    // Only a direct item of this library.
    for outside in [base.clone(), base.join("wallpapers"), data.path().into()] {
        assert!(item_folder(&base, &outside).is_err(), "{outside:?}");
        assert!(delete(&base, &outside).is_err());
    }
    let elsewhere = data.path().join("elsewhere");
    item(&elsewhere, web("Elsewhere"));
    assert!(delete(&base, &elsewhere).is_err() && elsewhere.exists());

    delete(&base, &folder).unwrap();
    assert!(!folder.exists() && !base.join("SaveData/wpdata/a").exists());
    delete(&base, &external).unwrap();
    assert!(!external.exists() && video.is_file());
}

// LIB-24
#[test]
fn project_tree_lists_two_levels_only_for_folders_with_more_than_one_entry() {
    use lively_ui::preview::project_tree;
    let data = tempfile::tempdir().unwrap();
    std::fs::write(data.path().join("index.html"), "x").unwrap();
    assert!(project_tree(data.path()).is_empty());
    std::fs::create_dir_all(data.path().join("js/deep/deeper")).unwrap();
    assert_eq!(
        project_tree(data.path()),
        ["js\\", "      deep\\", "index.html"]
    );
    for index in 0..60 {
        std::fs::write(data.path().join(format!("{index:02}.txt")), "x").unwrap();
    }
    let lines = project_tree(data.path());
    assert_eq!(lines.len(), 41);
    assert_eq!(lines[40], "… +23");
}

// LIB-39: a cancelled preview is not an error and adds nothing.
#[cfg(windows)]
#[test]
fn a_cancelled_create_is_not_reported_as_success_or_failure() {
    use lively_ui::worker::{Command, Reply};
    let rig = common::Rig::new(|_| {});
    rig.core().create_cancelled = true;
    let reply = rig.send(Command::Create {
        path: "C:/nothing.mp4".into(),
        category: 7,
        arguments: String::new(),
    });
    assert!(matches!(reply, Ok(Reply::Cancelled)), "{reply:?}");
}
