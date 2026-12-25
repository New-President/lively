//! Real inference on a model built here, byte by byte.
//!
//! The model takes [1, 3, height, width] and returns the mean of the three
//! channels as [1, height, width], so the expected depth is easy to compute.

use std::path::Path;

use image::{Rgb, RgbImage};
use lively_ml::{DepthEstimator, DepthWallpaper, MiDaS, MlError, create_depth_wallpaper};

/// Protocol buffers, just enough of them for ONNX.
mod pb {
    pub fn varint(mut value: u64, out: &mut Vec<u8>) {
        while value >= 0x80 {
            out.push(value as u8 | 0x80);
            value >>= 7;
        }
        out.push(value as u8);
    }

    pub fn int(field: u32, value: u64) -> Vec<u8> {
        let mut out = Vec::new();
        varint(u64::from(field) << 3, &mut out);
        varint(value, &mut out);
        out
    }

    /// A string, bytes or nested message.
    pub fn bytes(field: u32, value: &[u8]) -> Vec<u8> {
        let mut out = Vec::new();
        varint(u64::from(field) << 3 | 2, &mut out);
        varint(value.len() as u64, &mut out);
        out.extend_from_slice(value);
        out
    }
}

/// `ValueInfoProto` for a float tensor.
fn value_info(name: &str, shape: &[u64]) -> Vec<u8> {
    let dims: Vec<u8> = shape
        .iter()
        .flat_map(|&d| pb::bytes(1, &pb::int(1, d)))
        .collect();
    let tensor = [pb::int(1, 1), pb::bytes(2, &dims)].concat();
    let kind = pb::bytes(1, &tensor);
    [pb::bytes(1, name.as_bytes()), pb::bytes(2, &kind)].concat()
}

fn mean_model(height: u64, width: u64) -> Vec<u8> {
    // AttributeProto: name, ints, type (7 = INTS).
    let axes = [pb::bytes(1, b"axes"), pb::int(8, 1), pb::int(20, 7)].concat();
    let keepdims = [pb::bytes(1, b"keepdims"), pb::int(3, 0), pb::int(20, 2)].concat();
    let node = [
        pb::bytes(1, b"image"),
        pb::bytes(2, b"depth"),
        pb::bytes(4, b"ReduceMean"),
        pb::bytes(5, &axes),
        pb::bytes(5, &keepdims),
    ]
    .concat();
    let graph = [
        pb::bytes(1, &node),
        pb::bytes(2, b"mean"),
        pb::bytes(11, &value_info("image", &[1, 3, height, width])),
        pb::bytes(12, &value_info("depth", &[1, height, width])),
    ]
    .concat();
    let opset = [pb::bytes(1, b""), pb::int(2, 13)].concat();
    [pb::int(1, 7), pb::bytes(7, &graph), pb::bytes(8, &opset)].concat()
}

#[test]
fn runs_a_non_square_model() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("mean.onnx");
    std::fs::write(&path, mean_model(2, 4)).unwrap();

    let mut model = MiDaS::load(&path).unwrap();
    assert_eq!(model.input_size(), (4, 2));
    assert_eq!(model.model_path(), Path::new(&path));

    // Already at model size, so no resampling: grey levels 0, 30, ... 210.
    let image = RgbImage::from_fn(4, 2, |x, y| {
        let level = ((y * 4 + x) * 30) as u8;
        Rgb([level, level, level])
    });
    let map = model.estimate(&image).unwrap();
    assert_eq!((map.width, map.height), (4, 2));
    assert_eq!((map.original_width, map.original_height), (4, 2));
    for (i, depth) in map.depth.iter().enumerate() {
        assert!((depth - i as f32 / 7.0).abs() < 1e-5, "{i}: {depth}");
    }

    // A second run on the same session, with another size and one colour.
    let flat = RgbImage::from_pixel(9, 5, Rgb([120, 60, 30]));
    let map = model.estimate(&flat).unwrap();
    assert_eq!((map.original_width, map.original_height), (9, 5));
    assert_eq!(map.depth, [0.0; 8]);
}

#[test]
#[ignore = r#"Windows x64, pwsh 7.4+; with $midas set to a fresh folder, fetch with `pwsh -File crates/lively-ml/tests/fetch-midas-reference.ps1 -Destination $midas`, then run `$env:LIVELY_ORIGINAL = <checkout of old-lively>; $env:LIVELY_MIDAS_MODEL = Join-Path $midas 'model.onnx'; cargo test -p lively-ml --locked --test inference midas_depth_matches_upstream -- --ignored --exact --test-threads=1`"#]
fn midas_depth_matches_upstream() {
    // The original runtime's files lie beside the model.
    let model_path = std::env::var_os("LIVELY_MIDAS_MODEL").unwrap();
    let model_path = Path::new(&model_path);
    let started = std::time::Instant::now();
    let mut model = MiDaS::load(model_path).unwrap();
    println!("load {:?}", started.elapsed());
    assert_eq!(model.input_size(), (256, 256));

    let reference = tempfile::tempdir().unwrap();
    let fixtures = [(256, 256), (640, 432), (192, 120), (120, 192)];
    for (width, height) in fixtures {
        RgbImage::from_fn(width, height, |x, y| {
            let u = (x * 256 / width) as i32;
            let v = (y * 256 / height) as i32;
            let color = if (u - 85).pow(2) + (v - 95).pow(2) < 40_i32.pow(2) {
                [190 + v / 8, 48 + u / 3, 35 + v / 4]
            } else if (125..218).contains(&u) && (65..168).contains(&v) {
                let light = 32 * ((u / 12 + v / 12) % 2);
                [22 + light, 140 + light, 181 + light]
            } else if v > 148 + u / 7 {
                [80 + v / 3, 30 + u / 3, 21 + v / 2]
            } else {
                [25 + u / 3, 82 + v / 2, 140 + u / 3]
            };
            Rgb(color.map(|value| value as u8))
        })
        .save(
            reference
                .path()
                .join(format!("fixture-{width}x{height}.png")),
        )
        .unwrap();
    }
    let upstream = std::process::Command::new("pwsh")
        .args(["-NoProfile", "-NonInteractive", "-File"])
        .arg(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/tests/midas-reference.ps1"
        ))
        .arg(model_path)
        .arg(model_path.parent().unwrap())
        .arg(reference.path())
        .output()
        .unwrap();
    assert!(
        upstream.status.success(),
        "{}",
        String::from_utf8_lossy(&upstream.stderr)
    );

    // The reference files are MiDaS.Run's normalised Depth arrays as little-endian floats.
    for (width, height) in fixtures {
        let fixture = format!("fixture-{width}x{height}");
        let image = image::open(reference.path().join(format!("{fixture}.png")))
            .unwrap()
            .into_rgb8();
        assert_eq!(image.dimensions(), (width, height));
        let started = std::time::Instant::now();
        let map = model.estimate(&image).unwrap();
        println!("{fixture}: {:?}", started.elapsed());
        assert_eq!((map.width, map.height), (256, 256));
        assert_eq!((map.original_width, map.original_height), (width, height));
        let expected =
            std::fs::read(reference.path().join(format!("{fixture}.upstream.f32"))).unwrap();
        assert_eq!(expected.len(), map.depth.len() * 4);
        let mut max_error = 0.0_f32;
        let mut sum_error = 0.0_f64;
        for (&bytes, actual) in expected.as_chunks::<4>().0.iter().zip(&map.depth) {
            let expected = f32::from_le_bytes(bytes);
            let error = (expected - actual).abs();
            assert!(error.is_finite());
            max_error = max_error.max(error);
            sum_error += f64::from(error);
        }
        let mean_error = sum_error / map.depth.len() as f64;
        println!("{fixture}: max error {max_error:e}, mean error {mean_error:e}");
        assert!(max_error <= 0.00001, "{fixture}: max error {max_error}");
        assert!(mean_error <= 0.000001, "{fixture}: mean error {mean_error}");
    }
}

#[test]
fn a_corrupt_onnx_model_returns_the_runtime_error_without_a_wallpaper() {
    let dir = tempfile::tempdir().unwrap();
    let model = dir.path().join("model.onnx");
    std::fs::write(&model, b"invalid ONNX protobuf").unwrap();
    let input = dir.path().join("source.png");
    RgbImage::from_pixel(8, 8, Rgb([0, 0, 0]))
        .save(&input)
        .unwrap();
    let template = dir.path().join("template");
    std::fs::create_dir(&template).unwrap();
    std::fs::write(template.join("LivelyInfo.json"), b"{}").unwrap();
    let destination = dir.path().join("wallpaper");

    let result = MiDaS::load(&model).and_then(|mut estimator| {
        create_depth_wallpaper(
            &mut estimator,
            DepthWallpaper {
                image: &input,
                template_dir: &template,
                destination: &destination,
                description: "AI generated depth wallpaper",
                app_version: "3.0.0",
            },
        )
    });
    assert!(matches!(result, Err(MlError::Runtime(message)) if !message.is_empty()));
    assert!(!destination.exists());
}

/// `Resize` as in the MiDaS file: operator set 10, twice the size, linear.
fn resize_10_model() -> Vec<u8> {
    let axes = [pb::bytes(1, b"axes"), pb::int(8, 1), pb::int(20, 7)].concat();
    let mean = [
        pb::bytes(1, b"image"),
        pb::bytes(2, b"grey"),
        pb::bytes(4, b"ReduceMean"),
        pb::bytes(5, &axes),
    ]
    .concat();
    let mode = [
        pb::bytes(1, b"mode"),
        pb::bytes(4, b"linear"),
        pb::int(20, 3),
    ]
    .concat();
    let resize = [
        pb::bytes(1, b"grey"),
        pb::bytes(1, b"scales"),
        pb::bytes(2, b"depth"),
        pb::bytes(4, b"Resize"),
        pb::bytes(5, &mode),
    ]
    .concat();
    // TensorProto: dims, data_type (1 = float), name, raw_data.
    let scales: Vec<u8> = [1f32, 1., 2., 2.]
        .iter()
        .flat_map(|scale| scale.to_le_bytes())
        .collect();
    let scales = [
        pb::int(1, 4),
        pb::int(2, 1),
        pb::bytes(8, b"scales"),
        pb::bytes(9, &scales),
    ]
    .concat();
    let graph = [
        pb::bytes(1, &mean),
        pb::bytes(1, &resize),
        pb::bytes(2, b"resize"),
        pb::bytes(5, &scales),
        pb::bytes(11, &value_info("image", &[1, 3, 1, 2])),
        pb::bytes(12, &value_info("depth", &[1, 1, 2, 4])),
    ]
    .concat();
    [
        pb::int(1, 5),
        pb::bytes(7, &graph),
        pb::bytes(8, &pb::int(2, 10)),
    ]
    .concat()
}

#[test]
fn an_old_resize_keeps_its_own_coordinate_rule() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("resize.onnx");
    std::fs::write(&path, resize_10_model()).unwrap();
    let image = RgbImage::from_fn(2, 1, |x, _| Rgb([x as u8 * 200; 3]));
    let map = MiDaS::load(&path).unwrap().estimate(&image).unwrap();
    assert_eq!((map.width, map.height), (4, 2));
    // Version 11's default rule would give 0, 0.25, 0.75, 1.
    for (depth, expected) in map.depth.iter().zip([0., 0.5, 1., 1., 0., 0.5, 1., 1.]) {
        assert!((depth - expected).abs() < 1e-6, "{:?}", map.depth);
    }
}
