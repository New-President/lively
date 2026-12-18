use lively_player_web::{message_script, script};
use serde_json::json;

#[test]
fn telemetry_still_uses_the_upstream_json_string_callback() {
    let root = std::path::Path::new(".");
    for (value, callback) in [
        (
            json!({"Type":10,"Info":{"CurrentCpu":13}}),
            "livelySystemInformation",
        ),
        (
            json!({"Type":11,"Info":{"Title":"track"}}),
            "livelyCurrentTrack",
        ),
        (json!({"Type":11,"Info":null}), "livelyCurrentTrack"),
    ] {
        let message: lively_models::IpcMessage = serde_json::from_value(value).unwrap();
        let wire = serde_json::to_value(&message).unwrap();
        assert_eq!(
            message_script(&message, root).unwrap(),
            Some(script(callback, &[json!(wire["Info"].to_string())]))
        );
    }
    for value in [
        json!({"Type":7}),
        json!({"Type":8}),
        json!({"Type":9,"Volume":50}),
    ] {
        let message = serde_json::from_value(value).unwrap();
        assert_eq!(message_script(&message, root).unwrap(), None);
    }
}
