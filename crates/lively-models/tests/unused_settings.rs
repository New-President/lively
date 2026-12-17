use lively_models::{SettingsModel, from_slice};
use serde_json::{Map, Value, json};

fn unused_settings() -> [(&'static str, &'static str, Value, Value); 21] {
    [
        ("SET-05", "GenerateTile", json!(true), json!(false)),
        ("SET-06", "LivelyZipGenerate", json!(false), json!(true)),
        ("SET-07", "WaterMarkTile", json!(true), json!(false)),
        ("SET-17", "LiveTile", json!(false), json!(true)),
        ("SET-18", "ScalerVideo", json!(1), json!(2)),
        ("SET-19", "ScalerGif", json!(1), json!(3)),
        ("SET-22", "IgnoreUpdateTag", json!(null), json!("v2.2.1.0")),
        ("SET-25", "SafeShutdown", json!(true), json!(false)),
        ("SET-26", "IsRestart", json!(false), json!(true)),
        ("SET-29", "TileSize", json!(1), json!(2)),
        ("SET-30", "DisplayIdentification", json!(1), json!(2)),
        ("SET-37", "MultiFileAutoImport", json!(true), json!(false)),
        ("SET-45", "ExtractStreamMetaData", json!(true), json!(false)),
        ("SET-48", "StreamQuality", json!(5), json!(3)),
        ("SET-53", "DebugMenu", json!(false), json!(true)),
        ("SET-54", "IsBetaOptIn", json!(false), json!(true)),
        (
            "SET-56",
            "LockScreenAutoWallpaper",
            json!(false),
            json!(true),
        ),
        (
            "SET-62",
            "ScreensaverOledWarning",
            json!(false),
            json!(true),
        ),
        (
            "SET-63",
            "ScreensaverEmptyScreenShowBlack",
            json!(true),
            json!(false),
        ),
        ("SET-70", "KeepAwakeUI", json!(false), json!(true)),
        (
            "SET-74",
            "IsScreensaverPluginNotify",
            json!(true),
            json!(false),
        ),
    ]
}

fn save_object(settings: &SettingsModel) -> Map<String, Value> {
    let text = serde_json::to_string(settings).expect("serialize SettingsModel");
    match serde_json::from_str::<Value>(&text).expect("parse serialized SettingsModel") {
        Value::Object(map) => map,
        other => panic!("expected JSON object, got {other}"),
    }
}

fn require_key<'a>(map: &'a Map<String, Value>, row: &str, name: &str) -> &'a Value {
    let Some(value) = map.get(name) else {
        panic!("{row} ({name}): missing key");
    };
    value
}

#[test]
fn unused_settings_match_upstream_names_and_defaults() {
    let saved = save_object(&SettingsModel::default());
    for (row, name, default, non_default) in unused_settings() {
        assert_ne!(
            non_default, default,
            "{row} ({name}): non-default equals default"
        );
        let actual = require_key(&saved, row, name);
        assert_eq!(actual, &default, "{row} ({name}): default value mismatch");
    }
}

#[test]
fn unused_settings_round_trip_non_default_values() {
    let baseline = save_object(&SettingsModel::default());
    for (row, name, default, non_default) in unused_settings() {
        assert_ne!(
            non_default, default,
            "{row} ({name}): non-default equals default"
        );

        let mut input_map = Map::new();
        input_map.insert(name.to_owned(), non_default.clone());
        let input = serde_json::to_string(&Value::Object(input_map)).expect("serialize input");

        let loaded: SettingsModel = match from_slice(input.as_bytes()) {
            Ok(settings) => settings,
            Err(err) => panic!("{row} ({name}): failed to load {input}: {err}"),
        };
        assert!(
            loaded.extra.is_empty(),
            "{row} ({name}): extra: {:?}",
            loaded.extra
        );

        let saved = save_object(&loaded);
        let actual = require_key(&saved, row, name);
        assert_eq!(actual, &non_default, "{row} ({name}): round-trip mismatch");
        assert_eq!(
            saved.len(),
            baseline.len(),
            "{row} ({name}): key count changed"
        );

        for (other_key, baseline_value) in &baseline {
            if other_key == name {
                continue;
            }
            let Some(saved_value) = saved.get(other_key) else {
                panic!("{row} ({name}): {other_key} missing after save");
            };
            assert_eq!(
                saved_value, baseline_value,
                "{row} ({name}): {other_key} changed"
            );
        }
    }
}
