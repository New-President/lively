//! Creating a depth wallpaper folder, with a stand-in for the model.

use std::fs;
use std::path::{Path, PathBuf};

use image::{ImageDecoder, ImageReader, Rgb, RgbImage};
use lively_ml::{DepthEstimator, DepthMap, DepthWallpaper, MlError, create_depth_wallpaper};

/// Depth rising from left to right on a 4x2 grid.
struct Ramp {
    seen: Option<(u32, u32)>,
}

impl DepthEstimator for Ramp {
    fn estimate(&mut self, image: &RgbImage) -> Result<DepthMap, MlError> {
        self.seen = Some(image.dimensions());
        let depth = vec![0.0, 1.0, 2.0, 3.0, 0.0, 1.0, 2.0, 3.0];
        DepthMap::from_raw(depth, 4, 2, image.dimensions())
    }
}

struct Fixture {
    dir: tempfile::TempDir,
    template: PathBuf,
}

impl Fixture {
    fn new(info: &str) -> Self {
        let dir = tempfile::tempdir().unwrap();
        let template = dir.path().join("template");
        fs::create_dir_all(template.join("js")).unwrap();
        fs::write(template.join("index.html"), "<html>").unwrap();
        fs::write(template.join("js/script.js"), "// s").unwrap();
        fs::write(template.join("LivelyInfo.json"), info).unwrap();
        Self { dir, template }
    }

    fn picture(&self, name: &str, width: u32, height: u32) -> PathBuf {
        let path = self.dir.path().join(name);
        RgbImage::from_pixel(width, height, Rgb([200, 100, 50]))
            .save(&path)
            .unwrap();
        path
    }

    fn create(&self, estimator: &mut Ramp, picture: &Path) -> (Result<(), MlError>, PathBuf) {
        let destination = self.dir.path().join("out");
        let result = create_depth_wallpaper(
            estimator,
            DepthWallpaper {
                image: picture,
                template_dir: &self.template,
                destination: &destination,
                description: "AI generated depth wallpaper",
                app_version: "3.0.0",
            },
        );
        (result, destination)
    }
}

const INFO: &str = "\u{feff}{\"title\":\"old\",\"Desc\":null,\"Type\":1,\"FileName\":\"index.html\",\"Extra\":[1]}";

fn size(path: &Path) -> (u32, u32) {
    image::image_dimensions(path).unwrap()
}

#[test]
fn writes_the_files_the_template_expects() {
    let fixture = Fixture::new(INFO);
    let picture = fixture.picture("Holiday.png", 600, 200);
    let mut ramp = Ramp { seen: None };
    let (result, out) = fixture.create(&mut ramp, &picture);
    result.unwrap();

    assert_eq!(ramp.seen, Some((600, 200)));
    assert_eq!(
        fs::read_to_string(out.join("index.html")).unwrap(),
        "<html>"
    );
    assert_eq!(
        fs::read_to_string(out.join("js/script.js")).unwrap(),
        "// s"
    );
    assert_eq!(size(&out.join("media/image.jpg")), (600, 200));
    assert_eq!(size(&out.join("media/depth.jpg")), (600, 200));
    assert_eq!(size(&out.join("thumbnail.jpg")), (480, 270));

    let depth = image::open(out.join("media/depth.jpg"))
        .unwrap()
        .into_luma8();
    assert!(depth.get_pixel(5, 100).0[0] < 10);
    assert!(depth.get_pixel(594, 100).0[0] > 245);
    let copy = image::open(out.join("media/image.jpg"))
        .unwrap()
        .into_rgb8();
    let pixel = copy.get_pixel(300, 100).0;
    assert!(
        pixel
            .iter()
            .zip([200u8, 100, 50])
            .all(|(a, b)| a.abs_diff(b) <= 3)
    );

    let info: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(out.join("LivelyInfo.json")).unwrap()).unwrap();
    assert_eq!(info["title"], "Holiday");
    assert_eq!(info.get("Title"), None);
    assert_eq!(info["Desc"], "AI generated depth wallpaper");
    assert_eq!(info["AppVersion"], "3.0.0");
    assert_eq!(info["Type"], 1);
    assert_eq!(info["Extra"][0], 1);
}

#[test]
fn thumbnail_fills_the_frame_with_a_centred_crop() {
    let fixture = Fixture::new(INFO);
    let picture = fixture.dir.path().join("panorama.png");
    // A 960x270 source has to lose 240 pixels from each end at 480x270.
    RgbImage::from_fn(960, 270, |x, _| {
        Rgb(match x {
            0..200 | 760.. => [220, 220, 220],
            200..400 => [45, 45, 45],
            400..560 => [135, 135, 135],
            _ => [90, 90, 90],
        })
    })
    .save(&picture)
    .unwrap();
    let (result, out) = fixture.create(&mut Ramp { seen: None }, &picture);
    result.unwrap();
    let thumbnail = image::open(out.join("thumbnail.jpg")).unwrap().into_rgb8();
    assert_eq!(thumbnail.dimensions(), (480, 270));
    for (x, expected) in [(8, 45), (240, 135), (471, 90)] {
        assert!(thumbnail.get_pixel(x, 135).0[0].abs_diff(expected) <= 3);
    }
}

#[test]
fn large_pictures_are_fitted_into_3840() {
    let fixture = Fixture::new(INFO);
    let picture = fixture.picture("wide.png", 4000, 1000);
    let mut ramp = Ramp { seen: None };
    let (result, out) = fixture.create(&mut ramp, &picture);
    result.unwrap();
    // The model sees the original, the wallpaper gets the smaller copy.
    assert_eq!(ramp.seen, Some((4000, 1000)));
    assert_eq!(size(&out.join("media/image.jpg")), (3840, 960));
    assert_eq!(size(&out.join("media/depth.jpg")), (3840, 960));
}

/// A JPEG with an EXIF block asking for a quarter turn.
fn rotated_jpeg(path: &Path, width: u32, height: u32) {
    let mut jpeg = Vec::new();
    RgbImage::from_pixel(width, height, Rgb([9, 9, 9]))
        .write_to(
            &mut std::io::Cursor::new(&mut jpeg),
            image::ImageFormat::Jpeg,
        )
        .unwrap();
    let mut exif = b"Exif\0\0II*\0\x08\0\0\0\x01\0".to_vec();
    // Tag 0x0112 (orientation), SHORT, one value: 6.
    exif.extend_from_slice(b"\x12\x01\x03\0\x01\0\0\0\x06\0\0\0\0\0\0\0");
    let mut out = jpeg[..2].to_vec();
    out.extend_from_slice(&[0xFF, 0xE1]);
    out.extend_from_slice(&(exif.len() as u16 + 2).to_be_bytes());
    out.extend_from_slice(&exif);
    out.extend_from_slice(&jpeg[2..]);
    fs::write(path, out).unwrap();
}

#[test]
fn photos_are_turned_upright() {
    let fixture = Fixture::new(INFO);
    let picture = fixture.dir.path().join("phone.jpg");
    rotated_jpeg(&picture, 64, 32);
    let mut ramp = Ramp { seen: None };
    let (result, out) = fixture.create(&mut ramp, &picture);
    result.unwrap();
    assert_eq!(ramp.seen, Some((32, 64)));
    assert_eq!(size(&out.join("media/image.jpg")), (32, 64));
}

#[test]
fn wallpaper_images_drop_source_exif_metadata() {
    let fixture = Fixture::new(INFO);
    let picture = fixture.dir.path().join("metadata.jpg");
    rotated_jpeg(&picture, 64, 32);
    let exif = |path: &Path| {
        ImageReader::open(path)
            .unwrap()
            .into_decoder()
            .unwrap()
            .exif_metadata()
            .unwrap()
    };
    assert!(exif(&picture).is_some());

    let (result, out) = fixture.create(&mut Ramp { seen: None }, &picture);
    result.unwrap();
    assert!(exif(&out.join("media/image.jpg")).is_none());
    assert!(exif(&out.join("thumbnail.jpg")).is_none());
}

#[test]
fn a_failure_removes_the_unfinished_folder() {
    let fixture = Fixture::new("not json");
    let picture = fixture.picture("a.png", 8, 8);
    let (result, out) = fixture.create(&mut Ramp { seen: None }, &picture);
    assert!(
        matches!(result, Err(MlError::Template(message)) if message.starts_with("bad LivelyInfo.json:"))
    );
    assert!(!out.exists());
}

#[test]
fn an_existing_folder_is_left_alone() {
    let fixture = Fixture::new(INFO);
    let picture = fixture.picture("a.png", 8, 8);
    let out = fixture.dir.path().join("out");
    fs::create_dir(&out).unwrap();
    fs::write(out.join("keep.txt"), "mine").unwrap();
    let (result, _) = fixture.create(&mut Ramp { seen: None }, &picture);
    assert!(result.is_err());
    assert_eq!(fs::read_to_string(out.join("keep.txt")).unwrap(), "mine");
}

/// A grey TIFF file with one JPEG strip, as scanners write them.
fn tiff_with_jpeg(jpeg: &[u8], width: u32, height: u32) -> Vec<u8> {
    const LONG: u16 = 4;
    let entries = [
        (256_u16, width),
        (257, height),
        (258, 8), // bits
        (259, 7), // JPEG
        (262, 1), // black is zero
        (273, 8 + 2 + 9 * 12 + 4),
        (277, 1),
        (278, height),
        (279, jpeg.len() as u32),
    ];
    let mut file = b"II*\0\x08\0\0\0".to_vec();
    file.extend((entries.len() as u16).to_le_bytes());
    for (tag, value) in entries {
        file.extend(tag.to_le_bytes());
        file.extend(LONG.to_le_bytes());
        file.extend(1_u32.to_le_bytes());
        file.extend(value.to_le_bytes());
    }
    file.extend([0; 4]);
    file.extend(jpeg);
    file
}

#[test]
fn reads_jpeg_files_and_jpeg_inside_tiff_files() {
    let dir = tempfile::tempdir().unwrap();
    let (jpeg, tiff) = (dir.path().join("photo.jpg"), dir.path().join("photo.tif"));
    let ramp = image::GrayImage::from_fn(48, 32, |x, y| image::Luma([(x * 4 + y) as u8]));
    ramp.save(&jpeg).unwrap();
    let data = fs::read(&jpeg).unwrap();
    fs::write(&tiff, tiff_with_jpeg(&data, 48, 32)).unwrap();
    let read = |path: &Path| {
        let read = lively_ml::read_picture(path, image::Limits::no_limits());
        read.unwrap_or_else(|error| panic!("{}: {error}", path.display()))
            .0
            .into_luma8()
    };
    let picture = read(&jpeg);
    let close = |(a, b): (&u8, &u8)| a.abs_diff(*b) < 12;
    assert!(picture.iter().zip(ramp.iter()).all(close));
    assert_eq!(read(&tiff), picture);
}
