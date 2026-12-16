use lively_ui::thumbnails::ThumbnailCache;
use std::sync::Arc;

#[test]
fn previews_are_resized_reused_and_evicted_within_budget() {
    let temp = tempfile::tempdir().unwrap();
    let mut cache = ThumbnailCache::new(320 * 180 * 4);
    for index in 0..3 {
        let path = temp.path().join(format!("{index}.png"));
        image::RgbaImage::from_pixel(640, 360, image::Rgba([index, 20, 40, 255]))
            .save(&path)
            .unwrap();
        let thumbnail = cache.load(&path).unwrap();
        assert_eq!((thumbnail.width, thumbnail.height), (320, 180));
        assert!(Arc::ptr_eq(
            &thumbnail.rgba,
            &cache.load(&path).unwrap().rgba
        ));
        assert!(cache.bytes_used() <= 320 * 180 * 4);
        assert_eq!(thumbnail.rgba[0], index);
    }
    let first = cache.load(&temp.path().join("0.png")).unwrap();
    assert_eq!(first.rgba[0], 0);
    assert!(cache.bytes_used() <= 320 * 180 * 4);
}
#[test]
fn changed_files_invalidate_cache_and_bad_images_report_errors() {
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("image.png");
    image::RgbaImage::from_pixel(1, 1, image::Rgba([0, 0, 0, 255]))
        .save(&path)
        .unwrap();
    let mut cache = ThumbnailCache::default();
    assert_eq!(cache.load(&path).unwrap().width, 1);
    image::RgbaImage::from_pixel(4, 4, image::Rgba([1, 2, 3, 255]))
        .save(&path)
        .unwrap();
    assert_eq!(cache.load(&path).unwrap().width, 4);
    std::fs::write(&path, b"broken image").unwrap();
    assert!(cache.load(&path).is_err());
    assert_eq!(cache.bytes_used(), 0);
}
