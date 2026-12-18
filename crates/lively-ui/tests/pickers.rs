use lively_ui::pickers::decode_file_selection;
use std::path::PathBuf;

#[test]
fn queued_picker_requests_start_in_order_after_completion_or_cancel() {
    let mut queue = lively_ui::pickers::DialogQueue::default();
    assert_eq!(queue.request("first"), Some("first"));
    assert_eq!(queue.request("second"), None);
    assert_eq!(queue.request("third"), None);
    // Both a result and cancellation complete a request through the same path.
    assert_eq!(queue.complete(), Some("second"));
    assert_eq!(queue.request("fourth"), None);
    assert_eq!(queue.complete(), Some("third"));
    assert_eq!(queue.complete(), Some("fourth"));
    assert_eq!(queue.complete(), None);
    assert_eq!(
        queue.request("after cancellation"),
        Some("after cancellation")
    );
    assert_eq!(queue.complete(), None);
}

#[test]
fn native_picker_decodes_single_multiple_and_cancelled_results() {
    let wide = |value: &str| value.encode_utf16().collect::<Vec<_>>();
    assert_eq!(
        decode_file_selection(&wide("C:\\Wallpapers\\snow 雪.mp4\0\0")),
        vec![PathBuf::from("C:\\Wallpapers\\snow 雪.mp4")]
    );
    assert_eq!(
        decode_file_selection(&wide("C:\\Wallpapers\0first.mp4\0second.png\0\0")),
        vec![
            PathBuf::from("C:\\Wallpapers").join("first.mp4"),
            PathBuf::from("C:\\Wallpapers").join("second.png")
        ]
    );
    assert!(decode_file_selection(&[0; 20]).is_empty());
}

// LIB-12
#[test]
fn wallpaper_picker_filters_cover_upstream_file_types() {
    use lively_ui::pickers::{WALLPAPER_FILTERS, file_filter_buffer};
    let raw = String::from_utf16(&file_filter_buffer(WALLPAPER_FILTERS)).unwrap();
    assert!(raw.ends_with("\0\0"));
    let fields: Vec<_> = raw.trim_end_matches('\0').split('\0').collect();
    assert_eq!(fields.len(), 14);
    assert_eq!(&fields[..2], ["All files", "*.*"]);
    for (label, patterns, examples) in [
        ("Video", fields[3], ["*.avi", "*.ogx"]),
        ("Pictures", fields[5], ["*.tiff", "*.jfif"]),
        ("GIF", fields[7], ["*.gif", "*.gif"]),
        ("HTML", fields[9], ["*.html", "*.html"]),
        ("Applications", fields[11], ["*.exe", "*.exe"]),
        ("Lively Wallpaper", fields[13], ["*.zip", "*.zip"]),
    ] {
        assert!(fields.iter().step_by(2).any(|field| *field == label));
        for pattern in examples {
            assert!(
                patterns.split(';').any(|item| item == pattern),
                "{label} missing {pattern}"
            );
        }
    }
}
