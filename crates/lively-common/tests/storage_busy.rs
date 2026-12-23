//! Other programs (virus scanners, search indexers, a player that reads its settings) open files
//! for a moment. A save must not get lost because of that.
use lively_common::JsonStorage;
use std::sync::atomic::{AtomicBool, Ordering};

#[test]
fn a_file_that_others_read_is_still_saved() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("Settings.json");
    JsonStorage::store(&path, &0).unwrap();
    let done = AtomicBool::new(false);
    std::thread::scope(|scope| {
        for _ in 0..3 {
            scope.spawn(|| {
                while !done.load(Ordering::Relaxed) {
                    // What is there is always whole.
                    let text = std::fs::read_to_string(&path);
                    if let Ok(text) = text {
                        text.trim().parse::<i32>().unwrap();
                    }
                }
            });
        }
        let failed: Vec<_> = (1..=300)
            .filter_map(|number| JsonStorage::store(&path, &number).err())
            .map(|error| error.to_string())
            .collect();
        done.store(true, Ordering::Relaxed);
        assert!(failed.is_empty(), "{} lost: {}", failed.len(), failed[0]);
    });
    assert_eq!(JsonStorage::load::<i32>(&path).unwrap(), 300);
}

// A file that stays blocked is reported, and the old one stays.
#[cfg(windows)]
#[test]
fn a_blocked_file_is_reported() {
    use std::os::windows::fs::OpenOptionsExt;
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("Settings.json");
    JsonStorage::store(&path, &1).unwrap();
    let mut options = std::fs::OpenOptions::new();
    let held = options.read(true).share_mode(1).open(&path).unwrap();
    assert!(JsonStorage::store(&path, &2).is_err());
    drop(held);
    assert_eq!(JsonStorage::load::<i32>(&path).unwrap(), 1);
    assert_eq!(std::fs::read_dir(folder.path()).unwrap().count(), 1);
}
