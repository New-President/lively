//! Asset setup scoped to the resolved profile root.
use lively_common::{CommonPaths, JsonStorage};
pub fn seed_player_defaults(paths: &CommonPaths, overwrite: bool) -> anyhow::Result<()> {
    let assets: [(&str, &[u8]); 2] = [
        (
            "LivelyProperties.json",
            include_bytes!("../../../src/Lively/Lively/Assets/Plugins/Mpv/LivelyProperties.json"),
        ),
        (
            "LivelyProperties.loc.json",
            include_bytes!(
                "../../../src/Lively/Lively/Assets/Plugins/Mpv/LivelyProperties.loc.json"
            ),
        ),
    ];
    for (name, bytes) in assets {
        let path = paths.temp_video_dir.join(name);
        if overwrite || !path.exists() {
            let data: serde_json::Value = lively_models::from_slice(bytes)?;
            JsonStorage::store(path, &data)?;
        }
    }
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    // FIRST-04: seed mpv defaults/localization inside profile, preserve existing defaults until update.
    fn default_properties_seed_profile_and_preserve_existing_until_update() {
        let root = tempfile::tempdir().unwrap();
        let paths = CommonPaths::new(root.path(), root.path());
        seed_player_defaults(&paths, false).unwrap();
        let path = paths.temp_video_dir.join("LivelyProperties.json");
        let mut value: serde_json::Value = JsonStorage::load(&path).unwrap();
        assert_eq!(value["saturation"]["tick"], 200);
        assert!(
            paths
                .temp_video_dir
                .join("LivelyProperties.loc.json")
                .is_file()
        );
        value["FutureControl"] = serde_json::json!({"type":"slider","value":33});
        JsonStorage::store(&path, &value).unwrap();
        seed_player_defaults(&paths, false).unwrap();
        let kept: serde_json::Value = JsonStorage::load(&path).unwrap();
        assert_eq!(kept["FutureControl"]["value"], 33);
        seed_player_defaults(&paths, true).unwrap();
        let updated: serde_json::Value = JsonStorage::load(path).unwrap();
        assert!(updated.get("FutureControl").is_none());
    }
}
