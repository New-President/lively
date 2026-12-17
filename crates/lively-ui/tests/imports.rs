use lively_ui::imports::import_package;
use std::path::PathBuf;

fn package(root: &std::path::Path, main: &str) -> PathBuf {
    let project = root.join("project");
    std::fs::create_dir(&project).unwrap();
    std::fs::write(
        project.join("index.html"),
        "<!doctype html><title>Test</title>",
    )
    .unwrap();
    std::fs::write(project.join("LivelyInfo.json"), serde_json::json!({"Title":"Imported test","FileName":main,"Type":1,"IsAbsolutePath":false}).to_string()).unwrap();
    let package = root.join("wallpaper.zip");
    lively_common::archive::create_from_folders(&package, &[project]).unwrap();
    package
}
/// Folders of an isolated profile: cache and defaults stay inside `root`.
fn paths(root: &std::path::Path) -> lively_common::CommonPaths {
    lively_ui::profile_paths(Some(&root.join("profile"))).unwrap()
}
#[test]
fn valid_package_is_committed_to_explicit_library_and_can_be_imported_twice() {
    let temp = tempfile::tempdir().unwrap();
    let package = package(temp.path(), "index.html");
    let library = temp.path().join("library");
    let first = import_package(&package, &library, &paths(temp.path()), "en-US").unwrap();
    let second = import_package(&package, &library, &paths(temp.path()), "en-US").unwrap();
    assert_ne!(first.id, second.id);
    assert_eq!(first.title, "Imported test");
    assert!(std::path::Path::new(&first.id).starts_with(library.join("wallpapers")));
    assert!(std::path::Path::new(&first.id).join("index.html").is_file());
}
#[test]
fn invalid_metadata_leaves_no_partial_entry_or_existing_file_change() {
    let temp = tempfile::tempdir().unwrap();
    let package = package(temp.path(), "../outside.html");
    let library = temp.path().join("library");
    std::fs::create_dir_all(library.join("wallpapers/existing")).unwrap();
    std::fs::write(library.join("wallpapers/existing/keep.txt"), "keep").unwrap();
    assert!(import_package(&package, &library, &paths(temp.path()), "en-US").is_err());
    assert_eq!(
        std::fs::read_dir(library.join("wallpapers"))
            .unwrap()
            .count(),
        1
    );
    assert_eq!(
        std::fs::read_to_string(library.join("wallpapers/existing/keep.txt")).unwrap(),
        "keep"
    );
}

#[test]
fn bulk_publishes_good_zip_and_cleans_up_after_an_extraction_failure() {
    use std::io::Write;
    use std::sync::atomic::AtomicBool;

    let temp = tempfile::tempdir().unwrap();
    let good = package(temp.path(), "index.html");
    let corrupt = temp.path().join("corrupt.zip");
    let mut writer = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    let stored =
        zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
    writer.start_file("LivelyInfo.json", stored).unwrap();
    writer
        .write_all(br#"{"Title":"Corrupt","FileName":"index.html","Type":1}"#)
        .unwrap();
    let payload = b"contents whose checksum will disagree";
    writer.start_file("index.html", stored).unwrap();
    writer.write_all(payload).unwrap();
    let mut bytes = writer.finish().unwrap().into_inner();
    let offset = bytes
        .windows(payload.len())
        .position(|w| w == payload)
        .unwrap();
    bytes[offset] ^= 1;
    std::fs::write(&corrupt, bytes).unwrap();
    assert!(lively_common::archive::is_wallpaper_package(&corrupt).unwrap());

    let library = temp.path().join("library");
    let imported = lively_ui::imports::bulk(
        &[corrupt.clone(), good],
        &library,
        &paths(temp.path()),
        "en-US",
        &AtomicBool::new(false),
        |_, _, _| {},
    );
    assert_eq!(imported.failed.len(), 1);
    assert_eq!(imported.failed[0].0, corrupt);
    assert_eq!(imported.entries.len(), 1);
    let entry = &imported.entries[0];
    let folder = std::path::Path::new(&entry.id);
    assert_eq!(folder.parent(), Some(library.join("wallpapers").as_path()));
    assert_eq!(entry.title, "Imported test");
    assert!(folder.join("index.html").is_file());
    assert_eq!(
        std::fs::read_dir(folder.parent().unwrap()).unwrap().count(),
        1
    );
}
