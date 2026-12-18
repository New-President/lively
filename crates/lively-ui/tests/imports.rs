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

// LIB-33: production bulk path continues after a broken package, reports completed
// percentages, and observes cancellation exactly between the third and fourth files.
#[test]
fn bulk_with_a_broken_file_cancels_halfway_and_reports_percentages() {
    use std::sync::atomic::{AtomicBool, Ordering};
    let temp = tempfile::tempdir().unwrap();
    let good = package(temp.path(), "index.html");
    let broken = temp.path().join("broken.zip");
    std::fs::write(&broken, "not a zip").unwrap();
    let ignored = temp.path().join("ignored.txt");
    let library = temp.path().join("library");
    let cancel = AtomicBool::new(false);
    let mut progress = Vec::new();
    let files = [
        good.clone(),
        ignored,
        broken.clone(),
        good.clone(),
        good.clone(),
        good.clone(),
        good.clone(),
    ];
    let result = lively_ui::imports::bulk(
        &files,
        &library,
        &paths(temp.path()),
        "en-US",
        &cancel,
        |completed, total, file| {
            assert_eq!(total, 6);
            progress.push((100 * completed / total, file.to_path_buf()));
            if completed == 3 {
                cancel.store(true, Ordering::Relaxed);
            }
        },
    );
    assert_eq!(
        progress,
        [(16, good.clone()), (33, broken.clone()), (50, good)]
    );
    assert_eq!(
        result.entries.len(),
        2,
        "a broken file does not stop later imports"
    );
    assert_eq!(result.failed.len(), 1);
    assert_eq!(result.failed[0].0, broken);
    let entries = std::fs::read_dir(library.join("wallpapers"))
        .unwrap()
        .map(Result::unwrap)
        .collect::<Vec<_>>();
    assert_eq!(
        entries.len(),
        2,
        "cancellation leaves only whole imported items"
    );
    for entry in entries {
        assert!(entry.path().join("LivelyInfo.json").is_file());
        assert!(entry.path().join("index.html").is_file());
    }
}

#[cfg(windows)]
#[test]
// LIB-22, LIB-32: bulk import filters to zips + local media, converts animated `.webp` to `.mp4`
// (imported as video), keeps still `.webp` as picture, ignores unsupported files, and leaves no
// leftover temporary conversion folders.
fn bulk_converts_animated_webp_and_keeps_still_webp_as_picture() {
    use std::sync::atomic::AtomicBool;

    let solid_vp8l = |width: u32, height: u32, rgba: [u8; 4]| -> Vec<u8> {
        let mut bits = Vec::<u8>::new();
        let mut acc = 0u64;
        let mut nbits = 0u32;
        let mut push = |val: u32, count: u32| {
            acc |= u64::from(val) << nbits;
            nbits += count;
            while nbits >= 8 {
                bits.push((acc & 0xff) as u8);
                acc >>= 8;
                nbits -= 8;
            }
        };
        push(0, 1);
        push(0, 1);
        push(0, 1);
        for ch in [rgba[1], rgba[0], rgba[2], rgba[3]] {
            push(1, 1);
            push(0, 1);
            push(1, 1);
            push(u32::from(ch), 8);
        }
        push(1, 1);
        push(0, 1);
        push(0, 1);
        push(0, 1);
        if nbits > 0 {
            bits.push((acc & 0xff) as u8);
        }
        let mut out = Vec::with_capacity(5 + bits.len());
        out.push(0x2f);
        let header = (width - 1) | ((height - 1) << 14) | (1u32 << 28);
        out.extend_from_slice(&header.to_le_bytes());
        out.extend_from_slice(&bits);
        out
    };
    let push_chunk = |buf: &mut Vec<u8>, fourcc: &[u8; 4], payload: &[u8]| {
        buf.extend_from_slice(fourcc);
        buf.extend_from_slice(&(payload.len() as u32).to_le_bytes());
        buf.extend_from_slice(payload);
        if payload.len() & 1 != 0 {
            buf.push(0);
        }
    };
    let make_still = |w: u32, h: u32| -> Vec<u8> {
        let mut body = Vec::new();
        push_chunk(&mut body, b"VP8L", &solid_vp8l(w, h, [20, 90, 210, 255]));
        let mut out = Vec::with_capacity(12 + body.len());
        out.extend_from_slice(b"RIFF");
        out.extend_from_slice(&((4 + body.len()) as u32).to_le_bytes());
        out.extend_from_slice(b"WEBP");
        out.extend_from_slice(&body);
        out
    };
    let make_anim = |w: u32, h: u32| -> Vec<u8> {
        let mut body = Vec::new();
        let (wm1, hm1) = (w - 1, h - 1);
        push_chunk(
            &mut body,
            b"VP8X",
            &[
                0x12,
                0,
                0,
                0,
                wm1 as u8,
                (wm1 >> 8) as u8,
                (wm1 >> 16) as u8,
                hm1 as u8,
                (hm1 >> 8) as u8,
                (hm1 >> 16) as u8,
            ],
        );
        push_chunk(&mut body, b"ANIM", &[0, 0, 0, 255, 0, 0]);
        for rgba in [[220, 30, 30, 255], [30, 220, 40, 255]] {
            let mut anmf = Vec::new();
            anmf.extend_from_slice(&[0, 0, 0, 0, 0, 0]);
            anmf.extend_from_slice(&[wm1 as u8, (wm1 >> 8) as u8, (wm1 >> 16) as u8]);
            anmf.extend_from_slice(&[hm1 as u8, (hm1 >> 8) as u8, (hm1 >> 16) as u8]);
            anmf.extend_from_slice(&[100, 0, 0]);
            anmf.push(0);
            push_chunk(&mut anmf, b"VP8L", &solid_vp8l(w, h, rgba));
            push_chunk(&mut body, b"ANMF", &anmf);
        }
        let mut out = Vec::with_capacity(12 + body.len());
        out.extend_from_slice(b"RIFF");
        out.extend_from_slice(&((4 + body.len()) as u32).to_le_bytes());
        out.extend_from_slice(b"WEBP");
        out.extend_from_slice(&body);
        out
    };

    let temp = tempfile::tempdir().unwrap();
    let zip_pkg = package(temp.path(), "index.html");
    let anim = temp.path().join("animated_clip.webp");
    std::fs::write(&anim, make_anim(64, 48)).unwrap();
    let still = temp.path().join("still_photo.webp");
    std::fs::write(&still, make_still(64, 48)).unwrap();
    let ignored_html = temp.path().join("page.html");
    std::fs::write(&ignored_html, "<html></html>").unwrap();
    let ignored_txt = temp.path().join("readme.txt");
    std::fs::write(&ignored_txt, "skip me").unwrap();

    let library = temp.path().join("library");
    let profile = paths(temp.path());
    let mut progress = Vec::new();
    let imported = lively_ui::imports::bulk(
        &[
            zip_pkg.clone(),
            anim.clone(),
            still.clone(),
            ignored_html,
            ignored_txt,
        ],
        &library,
        &profile,
        "en-US",
        &AtomicBool::new(false),
        |completed, total, file| progress.push((completed, total, file.to_path_buf())),
    );

    assert!(imported.failed.is_empty(), "{:?}", imported.failed);
    assert_eq!(imported.entries.len(), 3);
    assert_eq!(progress, vec![(1, 3, zip_pkg), (2, 3, anim), (3, 3, still)]);

    let anim_entry = imported
        .entries
        .iter()
        .find(|e| e.title == "animated_clip")
        .expect("converted animated webp entry");
    assert_eq!(anim_entry.kind, lively_models::WallpaperType::video.0);
    let anim_dir = std::path::Path::new(&anim_entry.id);
    assert!(anim_dir.join("animated_clip.mp4").is_file());
    assert!(anim_dir.join("thumbnail.jpg").is_file());

    let still_entry = imported
        .entries
        .iter()
        .find(|e| e.title == "still_photo")
        .expect("still webp entry");
    assert_eq!(still_entry.kind, lively_models::WallpaperType::picture.0);
    let still_dir = std::path::Path::new(&still_entry.id);
    assert!(still_dir.join("still_photo.webp").is_file());
    assert!(still_dir.join("thumbnail.jpg").is_file());

    // Temp conversion directory must be cleaned up.
    if profile.temp_dir.is_dir() {
        let leftovers: Vec<_> = std::fs::read_dir(&profile.temp_dir)
            .unwrap()
            .filter_map(|e| e.ok())
            .collect();
        assert!(leftovers.is_empty(), "temp leftovers: {leftovers:?}");
    }
}
