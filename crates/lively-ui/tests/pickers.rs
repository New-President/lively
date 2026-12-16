use lively_ui::pickers::decode_file_selection;
use std::path::PathBuf;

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
