use std::{fs, io::Read, path::Path};

use lively_common::{CommonPaths, JsonStorage, factories::WallpaperLibraryFactory};
use lively_models::{ApplicationRulesModel, WallpaperLayoutModel};
use serde_json::Value;

#[test]
#[ignore = "set LIVELY_UPSTREAM_DATA_SAMPLES to a directory containing captured WallpaperLayout.json and AppRules.json"]
fn captured_upstream_layout_and_app_rules_round_trip() {
    let samples = std::env::var_os("LIVELY_UPSTREAM_DATA_SAMPLES").unwrap();
    let samples = Path::new(&samples);
    let scratch = tempfile::tempdir().unwrap();
    let layout = samples.join("WallpaperLayout.json");
    let rules = samples.join("AppRules.json");
    let layout_out = scratch.path().join("WallpaperLayout.json");
    let rules_out = scratch.path().join("AppRules.json");

    let layouts: Vec<WallpaperLayoutModel> = JsonStorage::load(&layout).unwrap();
    assert!(!layouts.is_empty(), "capture a layout with wallpapers set");
    let app_rules: Vec<ApplicationRulesModel> = JsonStorage::load(&rules).unwrap();
    JsonStorage::store(&layout_out, &layouts).unwrap();
    JsonStorage::store(&rules_out, &app_rules).unwrap();

    for (original, saved) in [(layout, layout_out), (rules, rules_out)] {
        let expected: Value = JsonStorage::load(original).unwrap();
        let actual: Value = JsonStorage::load(saved).unwrap();
        assert_eq!(actual, expected);
    }
    println!(
        "Round-tripped {} layouts and {} app rules",
        layouts.len(),
        app_rules.len()
    );
}

#[test]
#[ignore = "set LIVELY_UPSTREAM_WALLPAPER_BUNDLES to upstream's Bundle/wallpapers directory"]
fn bundled_upstream_wallpaper_metadata_round_trips() {
    let bundles = std::env::var_os("LIVELY_UPSTREAM_WALLPAPER_BUNDLES").unwrap();
    let scratch = tempfile::tempdir().unwrap();
    let folder = scratch.path();
    let factory = WallpaperLibraryFactory {
        paths: CommonPaths::new(folder.join("app"), folder.join("temp")),
    };
    let metadata = folder.join("LivelyInfo.json");
    let mut checked = 0;

    for entry in fs::read_dir(bundles).unwrap() {
        let path = entry.unwrap().path();
        if path.extension().and_then(|ext| ext.to_str()) != Some("zip") {
            continue;
        }
        let mut archive = zip::ZipArchive::new(fs::File::open(path).unwrap()).unwrap();
        for index in 0..archive.len() {
            let mut entry = archive.by_index(index).unwrap();
            if entry.name().rsplit('/').next() != Some("LivelyInfo.json") {
                continue;
            }
            let mut bytes = Vec::new();
            entry.read_to_end(&mut bytes).unwrap();
            let mut expected: Value = lively_models::from_slice(&bytes).unwrap();
            let file = expected["FileName"].as_str().unwrap();
            let resolved = folder.join(file);

            // Also cover the BOM that a saved user copy may carry.
            if !bytes.starts_with(b"\xef\xbb\xbf") {
                bytes.splice(..0, [0xef, 0xbb, 0xbf]);
            }
            fs::write(&metadata, bytes).unwrap();
            let item = factory.create_from_directory(folder).unwrap();
            assert_eq!(
                item.file_path.as_deref(),
                resolved.to_str(),
                "{}",
                entry.name()
            );
            JsonStorage::store(&metadata, &item.lively_info.unwrap()).unwrap();

            // Upstream's serializer writes the default values of properties absent from older bundles.
            let fields = expected.as_object_mut().unwrap();
            for (name, default) in [
                ("Arguments", Value::Null),
                ("IsAbsolutePath", Value::Bool(false)),
                ("Id", Value::Null),
                ("Tags", Value::Null),
                ("Version", Value::from(0)),
            ] {
                fields.entry(name).or_insert(default);
            }
            let actual: Value = JsonStorage::load(&metadata).unwrap();
            assert_eq!(actual, expected, "{}", entry.name());
            checked += 1;
        }
    }

    assert!(checked > 0, "no bundled LivelyInfo.json files found");
    println!("Round-tripped {checked} bundled wallpapers");
}

/// The listing of a folder answers as Windows does when it is asked about each path.
#[test]
fn a_listing_finds_the_same_files_as_windows() {
    let data = tempfile::tempdir().unwrap();
    let folder = data.path();
    std::fs::create_dir(folder.join("sub")).unwrap();
    std::fs::write(folder.join("sub/clip.gif"), "x").unwrap();
    std::fs::write(folder.join("Thumbnail.JPG"), "x").unwrap();
    std::fs::write(folder.join("Vorschau \u{fc}.gif"), "x").unwrap();
    let files = lively_common::file_util::Listing::new(folder);
    let names = [
        "Thumbnail.JPG",
        "thumbnail.jpg",
        "THUMBN~1.JPG",
        "thumbnail.jpg.",
        "thumbnail.jpg ",
        "Vorschau \u{fc}.gif",
        "vorschau \u{dc}.gif",
        "sub",
        "sub/clip.gif",
        "sub\\none.gif",
        "none.gif",
        "",
    ];
    for name in names {
        let path = folder.join(name);
        assert_eq!(files.is_file(&path), path.is_file(), "{name:?}");
    }
    assert!(files.is_file(&folder.join("thumbnail.jpg")));
    let elsewhere = tempfile::NamedTempFile::new().unwrap();
    assert!(files.is_file(elsewhere.path()));
    let missing = lively_common::file_util::Listing::new(&folder.join("missing"));
    assert!(!missing.is_file(&folder.join("missing/a")));
}
