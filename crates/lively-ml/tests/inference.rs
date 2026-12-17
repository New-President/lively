//! Real inference on a model built here, byte by byte.
//!
//! The model takes [1, 3, height, width] and returns the mean of the three
//! channels as [1, height, width], so the expected depth is easy to compute.

use std::path::Path;

use image::{Rgb, RgbImage};
use lively_ml::{
    DepthEstimator, DepthWallpaper, MiDaS, MlError, create_depth_wallpaper, default_runtime_path,
    load_runtime,
};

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
#[ignore = "needs ONNX Runtime 1.17+: set ORT_DYLIB_PATH to onnxruntime.dll and run with --ignored"]
fn runs_a_non_square_model() {
    load_runtime(&default_runtime_path().unwrap()).unwrap();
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
#[ignore = "needs ONNX Runtime 1.17+: set ORT_DYLIB_PATH to onnxruntime.dll and run with --ignored"]
fn a_corrupt_onnx_model_returns_the_runtime_error_without_a_wallpaper() {
    load_runtime(&default_runtime_path().unwrap()).unwrap();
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
