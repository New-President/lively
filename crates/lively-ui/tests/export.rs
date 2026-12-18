//! LIB-50, LIB-51, LIB-52: the export action of the library through the worker, then import of
//! the zip into a clean library.
#![cfg(windows)]
#![allow(dead_code)] // The shared rig offers more than this file needs.
mod common;
use common::Rig;
use lively_ui::worker::{Command, Reply};
use std::path::{Path, PathBuf};

fn entries(zip: &Path) -> Vec<String> {
    let mut archive = zip::ZipArchive::new(std::fs::File::open(zip).unwrap()).unwrap();
    let mut names: Vec<_> = (0..archive.len())
        .map(|i| archive.by_index(i).unwrap().name().replace('\\', "/"))
        .collect();
    names.sort();
    names
}

fn export(rig: &Rig, folder: &Path, destination: &Path) -> Result<(), lively_ui::UiError> {
    match rig.send(Command::Export {
        wallpaper: folder.to_string_lossy().into_owned(),
        destination: destination.to_string_lossy().into_owned(),
    })? {
        Reply::Done => Ok(()),
        other => panic!("expected done, got {other:?}"),
    }
}

/// A library item folder with the given metadata and a thumbnail and preview next to it.
fn item(root: &Path, name: &str, info: serde_json::Value) -> PathBuf {
    let folder = root.join("Library").join("wallpapers").join(name);
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(folder.join("LivelyInfo.json"), info.to_string()).unwrap();
    std::fs::write(folder.join("thumb.jpg"), "thumbnail").unwrap();
    std::fs::write(folder.join("preview.gif"), "preview").unwrap();
    folder
}

fn import(root: &Path, zip: &Path, library: &str) -> lively_ui::LibraryEntry {
    let library = root.join(library);
    let paths = lively_ui::profile_paths(Some(&root.join("profile"))).unwrap();
    lively_ui::imports::import_package(zip, &library, &paths, "en-US").unwrap()
}

#[test]
// LIB-50: `.zip` is added when missing; an installed item is its whole folder, and what the zip
// holds comes back on import.
fn an_installed_item_exports_as_its_folder_and_imports_again() {
    let rig = Rig::new(|_| {});
    let root = rig.data.path().to_path_buf();
    let folder = item(
        &root,
        "site",
        serde_json::json!({"Title": "Site", "Type": 1, "FileName": "index.html",
            "Thumbnail": "thumb.jpg", "Preview": "preview.gif"}),
    );
    std::fs::write(folder.join("index.html"), "<p>x</p>").unwrap();
    std::fs::create_dir_all(folder.join("assets")).unwrap();
    std::fs::write(folder.join("assets/a.png"), "a").unwrap();
    let out = root.join("out");
    std::fs::create_dir_all(&out).unwrap();
    // The name of the dialog has no extension.
    export(&rig, &folder, &out.join("Site")).unwrap();
    let zip = out.join("Site.zip");
    assert!(zip.is_file(), "no .zip was added");
    assert_eq!(
        entries(&zip),
        [
            "LivelyInfo.json",
            "assets/a.png",
            "index.html",
            "preview.gif",
            "thumb.jpg"
        ]
    );
    // Upstream only appends when the extension is not `.zip`; one given is kept.
    export(&rig, &folder, &out.join("Other.zip")).unwrap();
    assert!(out.join("Other.zip").is_file() && !out.join("Other.zip.zip").exists());
    let entry = import(&root, &zip, "clean");
    assert_eq!(entry.title, "Site");
    let imported = Path::new(&entry.id);
    assert!(imported.starts_with(root.join("clean").join("wallpapers")));
    assert_eq!(std::fs::read(imported.join("assets/a.png")).unwrap(), b"a");
    assert_eq!(
        std::fs::read(imported.join("index.html")).unwrap(),
        b"<p>x</p>"
    );
}

#[test]
// LIB-51: a link item has no file; the zip holds its metadata, thumbnail and preview, with names
// in place of the paths of this machine.
fn a_link_exports_only_metadata_and_pictures() {
    let rig = Rig::new(|_| {});
    let root = rig.data.path().to_path_buf();
    let folder = item(
        &root,
        "link",
        serde_json::json!({"Title": "Link", "Type": 3, "FileName": "https://example.com/page",
            "Thumbnail": "thumb.jpg", "Preview": "preview.gif"}),
    );
    // A file next to the metadata that is not one of the three stays out of the zip.
    std::fs::write(folder.join("unrelated.txt"), "x").unwrap();
    let out = root.join("out.zip");
    export(&rig, &folder, &out).unwrap();
    assert_eq!(
        entries(&out),
        ["LivelyInfo.json", "preview.gif", "thumb.jpg"]
    );
    let entry = import(&root, &out, "clean");
    let info: serde_json::Value = serde_json::from_str(
        &std::fs::read_to_string(Path::new(&entry.id).join("LivelyInfo.json")).unwrap(),
    )
    .unwrap();
    assert_eq!(info["FileName"], "https://example.com/page");
    assert_eq!(info["Thumbnail"], "thumb.jpg");
    assert_eq!(info["IsAbsolutePath"], false);
}

#[test]
// LIB-52: an external media file is packaged alone, with relative metadata.
fn an_external_media_file_is_packaged_alone() {
    let rig = Rig::new(|_| {});
    let root = rig.data.path().to_path_buf();
    // The video lives outside the library, with a neighbour that must not travel with it.
    let media = root.join("Videos");
    std::fs::create_dir_all(&media).unwrap();
    std::fs::write(media.join("clip.mp4"), "video").unwrap();
    std::fs::write(media.join("other.mp4"), "other").unwrap();
    let folder = item(
        &root,
        "clip",
        serde_json::json!({"Title": "Clip", "Type": 7, "IsAbsolutePath": true,
            "FileName": media.join("clip.mp4"), "Thumbnail": "thumb.jpg", "Preview": "preview.gif"}),
    );
    let out = root.join("clip.zip");
    export(&rig, &folder, &out).unwrap();
    assert_eq!(
        entries(&out),
        ["LivelyInfo.json", "clip.mp4", "preview.gif", "thumb.jpg"]
    );
    let entry = import(&root, &out, "clean");
    let imported = Path::new(&entry.id);
    assert_eq!(std::fs::read(imported.join("clip.mp4")).unwrap(), b"video");
    let info: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(imported.join("LivelyInfo.json")).unwrap())
            .unwrap();
    assert_eq!(info["IsAbsolutePath"], false);
    assert_eq!(info["FileName"], "clip.mp4");
    // Nothing of this machine is left in the metadata.
    assert!(!info.to_string().contains("Videos"));
}

#[test]
// LIB-52: an external project is packaged with the whole folder of its main file, its own
// metadata replaced by the relative one.
fn an_external_project_is_packaged_with_its_folder() {
    let rig = Rig::new(|_| {});
    let root = rig.data.path().to_path_buf();
    let project = root.join("Projects").join("game");
    std::fs::create_dir_all(project.join("sub")).unwrap();
    std::fs::write(project.join("index.html"), "<p>game</p>").unwrap();
    std::fs::write(project.join("sub/data.json"), "{}").unwrap();
    // A stale metadata file of the project must not win over the packaged one.
    std::fs::write(project.join("LivelyInfo.json"), "{\"Title\":\"stale\"}").unwrap();
    let folder = item(
        &root,
        "game",
        serde_json::json!({"Title": "Game", "Type": 1, "IsAbsolutePath": true,
            "FileName": project.join("index.html"), "Thumbnail": "thumb.jpg"}),
    );
    let out = root.join("game.zip");
    export(&rig, &folder, &out).unwrap();
    assert_eq!(
        entries(&out),
        [
            "LivelyInfo.json",
            "index.html",
            "sub/data.json",
            "thumb.jpg"
        ]
    );
    let entry = import(&root, &out, "clean");
    assert_eq!(entry.title, "Game");
    let imported = Path::new(&entry.id);
    assert_eq!(
        std::fs::read(imported.join("sub/data.json")).unwrap(),
        b"{}"
    );
    assert_eq!(
        std::fs::read(imported.join("index.html")).unwrap(),
        b"<p>game</p>"
    );
}

#[test]
// A missing media file is an error, not an empty zip.
fn a_missing_media_file_fails_the_export() {
    let rig = Rig::new(|_| {});
    let root = rig.data.path().to_path_buf();
    let folder = item(
        &root,
        "gone",
        serde_json::json!({"Title": "Gone", "Type": 7, "IsAbsolutePath": true,
            "FileName": root.join("nowhere.mp4")}),
    );
    let out = root.join("gone.zip");
    assert!(export(&rig, &folder, &out).is_err());
    assert!(!out.exists());
}
