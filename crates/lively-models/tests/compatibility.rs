use lively_models::*;
use serde::{Serialize, de::DeserializeOwned};
use serde_json::{Value, json};
fn golden<T: DeserializeOwned + Serialize>(input: &[u8]) {
    let before: Value = from_slice(input).unwrap();
    let model: T = from_slice(input).unwrap();
    assert_eq!(before, serde_json::to_value(model).unwrap());
}
#[test]
// PARITY: FIRST-22 FIRST-24 FIRST-26 PROP-01 PROP-02 PROP-03 PROP-04 PROP-05 PROP-06 PROP-08 PROP-09 PROP-11 (model/utility portion; consumers have separate integration tests).
fn realistic_golden_files() {
    golden::<SettingsModel>(include_bytes!("fixtures/settings.json"));
    golden::<LivelyInfoModel>(include_bytes!("fixtures/info.json"));
    golden::<LivelyProperties>(include_bytes!("fixtures/properties.json"));
}
#[test]
// PARITY: SET-05 SET-06 SET-07 SET-17 SET-18 SET-19 SET-22 SET-25 SET-26 SET-29 SET-30 SET-37 SET-45 SET-48 SET-53 SET-54 SET-56 SET-60 SET-62 SET-63 SET-70 SET-74 (model/utility portion; consumers have separate integration tests).
fn constructor_defaults_every_field() {
    let mut expected: Value =
        from_slice(include_bytes!("fixtures/settings-defaults.json")).unwrap();
    expected["WallpaperDir"] = json!(
        std::path::Path::new("fixture-local")
            .join("Lively Wallpaper")
            .join("Library")
            .to_string_lossy()
    );
    expected["AppVersion"] = json!("fixture-version");
    let actual = serde_json::to_value(SettingsModel::for_environment(
        "fixture-version",
        "fixture-local",
    ))
    .unwrap();
    assert_eq!(actual.as_object().unwrap().len(), 86);
    for (name, value) in expected.as_object().unwrap() {
        assert_eq!(&actual[name], value, "{name}");
    }
}
#[test]
// PARITY: FIRST-24 (model/utility portion; consumers have separate integration tests).
fn bom_case_missing_unknown_and_enum_values() {
    let settings: SettingsModel = from_slice(b"\xef\xbb\xbf{\"STARTUP\":false,\"appfocuspause\":917,\"fUTURE\":null,\"selecteddisplay\":{\"bounds\":\"1920, 0, 1920, 1080\",\"hmonitor\":{\"VALUE\":131227}}}").unwrap();
    assert!(!settings.startup);
    assert_eq!(settings.app_focus_pause.0, 917);
    assert_eq!(settings.process_timer_interval, 500);
    let saved = serde_json::to_value(settings).unwrap();
    assert!(saved["fUTURE"].is_null());
    assert_eq!(saved["SelectedDisplay"]["Bounds"], "1920, 0, 1920, 1080");
    assert_eq!(saved["SelectedDisplay"]["HMonitor"]["value"], 131227);
    assert!(!saved.as_object().unwrap().contains_key("STARTUP"));
}
#[test]
// PARITY: IPC-01 IPC-02 IPC-04 IPC-05 IPC-06 IPC-07 IPC-08 IPC-09 IPC-10 IPC-11 IPC-12 JS-07 JS-08 (model/utility portion; consumers have separate integration tests).
fn every_ipc_message_round_trips_and_keeps_discriminator() {
    for tag in 0..20 {
        let input = json!({"Type":tag,"Extension":{"nested":true}});
        let message: IpcMessage = serde_json::from_value(input).unwrap();
        assert!(!matches!(message, IpcMessage::Unknown(_)), "tag {tag}");
        let saved = serde_json::to_value(&message).unwrap();
        assert_eq!(saved["Type"], tag);
        assert_eq!(saved["Extension"], json!({"nested":true}));
        assert_eq!(message, serde_json::from_value(saved).unwrap());
    }
    golden::<IpcMessage>(br#"{"Type":999,"payload":"future"}"#);
}
#[test]
// PARITY: PROP-01 PROP-03 (model/utility portion; consumers have separate integration tests).
fn property_order_defaults_and_case() {
    let input = include_bytes!("fixtures/properties.json");
    let controls: LivelyProperties = from_slice(input).unwrap();
    let saved = serde_json::to_value(controls).unwrap();
    let original: Value = from_slice(input).unwrap();
    assert_eq!(
        saved.as_object().unwrap().keys().collect::<Vec<_>>(),
        original.as_object().unwrap().keys().collect::<Vec<_>>()
    );
    let slider: ControlModel = serde_json::from_value(json!({"TYPE":"SLIDER"})).unwrap();
    assert!(matches!(
        slider,
        ControlModel::SliderModel(SliderModel { step: 1.0, .. })
    ));
}
#[test]
// PARITY: PROP-01. The type name is read whatever its case.
fn every_control_type_selects_its_control() {
    use ControlModel as C;
    let is = |name: &str, wanted: fn(&ControlModel) -> bool| {
        let control: ControlModel = serde_json::from_value(json!({ "type": name })).unwrap();
        assert!(wanted(&control), "{name}: {control:?}");
    };
    is("button", |c| matches!(c, C::ButtonModel(_)));
    is("checkbox", |c| matches!(c, C::CheckboxModel(_)));
    is("color", |c| matches!(c, C::ColorPickerModel(_)));
    is("dropdown", |c| matches!(c, C::DropdownModel(_)));
    is("folderDropdown", |c| matches!(c, C::FolderDropdownModel(_)));
    is("FolderDropdown", |c| matches!(c, C::FolderDropdownModel(_)));
    is("label", |c| matches!(c, C::LabelModel(_)));
    is("scalerDropdown", |c| matches!(c, C::ScalerDropdownModel(_)));
    is("slider", |c| matches!(c, C::SliderModel(_)));
    is("textbox", |c| matches!(c, C::TextboxModel(_)));
    is("foo", |c| matches!(c, C::Unknown(_)));
}
#[test]
// PARITY: FIRST-25 SCR-30 (model/utility portion; consumers have separate integration tests).
fn layout_and_localization_contracts() {
    golden::<WallpaperLayoutModel>(
        br#"{"LivelyScreen":null,"LivelyInfoPath":"wallpapers/test","future":null}"#,
    );
    golden::<ScreenSaverLayoutModel>(br#"{"Layout":2,"Wallpapers":null}"#);
    golden::<LocalizationFile>(br#"{"Languages":{"en":{"speed":{"text":"Speed","value":null,"help":null,"items":null,"future":7}}},"future":true}"#);
    golden::<ApplicationRulesModel>(br#"{"AppName":"game","Rule":0}"#);
    golden::<AppMusicExclusionRuleModel>(br#"{"AppName":"player","AppPath":"player.exe"}"#);
}

// FIRST-25: source-based fixtures, not a capture from an installed upstream app.
// WallpaperLayoutModel.cs names the monitor LivelyScreen for pre-1.9 compatibility;
// DisplayMonitor.cs and ApplicationRulesModel.cs define the remaining saved fields.
// The app consumes these same models via State::open_profile -> JsonStorage::load.
#[test]
fn upstream_layout_file_keeps_monitors_paths_and_unknown_fields() {
    let bytes = include_bytes!("fixtures/layout-source-contract.json");
    golden::<Vec<WallpaperLayoutModel>>(bytes);
    let mut layouts: Vec<WallpaperLayoutModel> = from_slice(bytes).unwrap();
    assert_eq!(layouts.len(), 3);
    let primary = layouts[0].display.as_ref().unwrap();
    assert_eq!(
        primary.device_id.as_deref(),
        Some(r"\\?\DISPLAY#FIXTURE#PRIMARY")
    );
    assert_eq!(primary.device_name.as_deref(), Some(r"\\.\DISPLAY1"));
    assert_eq!(primary.display_name.as_deref(), Some("Fixture primary"));
    assert!(primary.is_primary);
    assert_eq!(primary.index, 1);
    assert_eq!(primary.bounds, Rectangle::new(0, 0, 1920, 1080));
    assert_eq!(primary.working_area, Rectangle::new(0, 0, 1920, 1040));
    assert_eq!(primary.h_monitor.value, 65537);
    assert!(!primary.is_stale);
    assert_eq!(
        layouts[0].lively_info_path.as_deref(),
        Some(r"C:\Wallpaper library\shader")
    );
    let secondary = layouts[1].display.as_ref().unwrap();
    assert_eq!(secondary.bounds, Rectangle::new(-1280, -200, 1280, 1024));
    assert_eq!(secondary.index, 2);
    assert!(!secondary.is_primary);
    assert!(secondary.is_stale);
    assert_eq!(
        layouts[1].lively_info_path.as_deref(),
        Some(r"Library\wallpapers\fixture")
    );
    assert!(layouts[2].display.is_none());
    assert!(layouts[2].lively_info_path.is_none());

    // Editing a known value must keep extensions at both layout and monitor levels.
    layouts[0].lively_info_path = Some(r"D:\Wallpapers\edited".into());
    let mut expected: Value = from_slice(bytes).unwrap();
    expected[0]["LivelyInfoPath"] = json!(r"D:\Wallpapers\edited");
    assert_eq!(serde_json::to_value(layouts).unwrap(), expected);
}

#[test]
fn upstream_app_rules_file_keeps_names_rules_and_unknown_fields() {
    let bytes = include_bytes!("fixtures/app-rules-source-contract.json");
    golden::<Vec<ApplicationRulesModel>>(bytes);
    let mut rules: Vec<ApplicationRulesModel> = from_slice(bytes).unwrap();
    assert_eq!(rules.len(), 5);
    for (index, (name, rule)) in [
        (Some("fixture-game"), AppRules::pause),
        (Some("fixture-player.exe"), AppRules::ignore),
        (Some("应用程序"), AppRules::kill),
        (None, AppRules::pause),
        (Some("future-app"), AppRules(917)),
    ]
    .into_iter()
    .enumerate()
    {
        assert_eq!(rules[index].app_name.as_deref(), name);
        assert_eq!(rules[index].rule, rule);
    }
    rules[0].rule = AppRules::ignore;
    let mut expected: Value = from_slice(bytes).unwrap();
    expected[0]["Rule"] = json!(1);
    assert_eq!(serde_json::to_value(rules).unwrap(), expected);

    // Upstream's JsonStorage writes UTF-8 files; accept a BOM as well as empty lists.
    let mut bom = b"\xef\xbb\xbf".to_vec();
    bom.extend_from_slice(bytes);
    golden::<Vec<ApplicationRulesModel>>(&bom);
    golden::<Vec<ApplicationRulesModel>>(b"[]");
    golden::<Vec<WallpaperLayoutModel>>(b"[]");
}

#[test]
fn assembly_defaults_are_dotnet_versions() {
    let version = default_app_version();
    assert_eq!(version.split('.').count(), 4);
    assert!(version.split('.').all(|part| part.parse::<u32>().is_ok()));
    assert_eq!(
        SettingsModel::default().app_version.as_ref(),
        Some(&version)
    );
    assert_eq!(
        LivelyInfoModel::default().app_version.as_ref(),
        Some(&version)
    );
    assert_eq!(ThemeModel::default().app_version.as_ref(), Some(&version));
}

// PARITY: TYPE-01 SCR-01 (the complete numeric enum contracts).
#[test]
fn wallpaper_and_screensaver_enum_numbers() {
    let types = [
        WallpaperType::app,
        WallpaperType::web,
        WallpaperType::webaudio,
        WallpaperType::url,
        WallpaperType::bizhawk,
        WallpaperType::unity,
        WallpaperType::godot,
        WallpaperType::video,
        WallpaperType::gif,
        WallpaperType::unityaudio,
        WallpaperType::videostream,
        WallpaperType::picture,
    ];
    for (number, value) in types.iter().enumerate() {
        assert_eq!(serde_json::to_value(value).unwrap(), json!(number));
    }
    let delays = [
        ScreensaverIdleTime::none,
        ScreensaverIdleTime::min1,
        ScreensaverIdleTime::min2,
        ScreensaverIdleTime::min3,
        ScreensaverIdleTime::min5,
        ScreensaverIdleTime::min10,
        ScreensaverIdleTime::min15,
        ScreensaverIdleTime::min20,
        ScreensaverIdleTime::min25,
        ScreensaverIdleTime::min30,
        ScreensaverIdleTime::min45,
        ScreensaverIdleTime::min60,
        ScreensaverIdleTime::min120,
    ];
    for (value, number) in delays
        .iter()
        .zip([0, 1, 2, 3, 5, 10, 15, 20, 25, 30, 45, 60, 120])
    {
        assert_eq!(value.0, number);
    }
}
// PARITY: THEME-07 DISP-03 FIRST-26 (data and identity contracts).
#[test]
fn theme_and_display_identity_contracts() {
    golden::<ThemeModel>(br##"{"AppVersion":"2.2.1.0","Name":"Fixture","Description":"Theme fixture","Contact":null,"License":"CC0","File":"background.jpg","Preview":"preview.jpg","AccentColor":"#336699","Type":0,"Tags":["blue"],"future":null}"##);
    let a = DisplayMonitor {
        device_id: Some("monitor-id".into()),
        ..Default::default()
    };
    let b = DisplayMonitor {
        device_id: Some("monitor-id".into()),
        bounds: Rectangle::new(1920, 0, 1920, 1080),
        ..Default::default()
    };
    assert!(a.same_device(&b));
    assert!(!a.same_device(&DisplayMonitor {
        device_id: Some("other".into()),
        ..Default::default()
    }));
    let mut info: LivelyInfoModel = from_slice(include_bytes!("fixtures/info.json")).unwrap();
    info.is_absolute_path = true;
    info.file_name = Some(r"C:\fixture\index.html".into());
    let saved = serde_json::to_value(&info).unwrap();
    assert_eq!(saved["FileName"], r"C:\fixture\index.html");
    assert_eq!(saved["FutureInfo"], "kept");
}

fn lower_case_keys(value: &Value) -> Value {
    match value {
        Value::Object(map) => map
            .iter()
            .map(|(key, value)| (key.to_lowercase(), lower_case_keys(value)))
            .collect(),
        Value::Array(items) => items.iter().map(lower_case_keys).collect(),
        other => other.clone(),
    }
}

/// Every field upstream sends must be a known field here. Unknown fields are kept
/// with their spelling, so lower-cased input only comes back in upstream's spelling
/// when the model really knows the field.
// PARITY: IPC-01 IPC-05 IPC-07 IPC-08 IPC-09 IPC-10 IPC-11 IPC-12.
#[test]
fn messages_written_by_upstream_have_no_unknown_fields() {
    let text = include_str!("fixtures/ipc-upstream-2.2.1.0.jsonl");
    let mut tags = Vec::new();
    for line in text.lines() {
        let mut expected: Value = serde_json::from_str(line).unwrap();
        // Upstream labels its hardware message cmd_reload; we send the right type.
        if expected["Info"].get("NameCpu").is_some() {
            assert_eq!(expected["Type"], 4);
            expected["Type"] = json!(10);
        }
        let message: IpcMessage = serde_json::from_value(lower_case_keys(&expected)).unwrap();
        let written = serde_json::to_string(&message).unwrap();
        assert!(written.starts_with("{\"Type\":"), "{written}");
        assert!(!written.contains('\n'));
        assert_eq!(serde_json::from_str::<Value>(&written).unwrap(), expected);
        tags.push(expected["Type"].as_i64().unwrap());
    }
    tags.sort_unstable();
    assert_eq!(tags, (0..20).collect::<Vec<_>>());
}

// PARITY: IPC-03 (the players and the core ignore `Unknown`).
#[test]
fn an_unknown_message_type_is_unknown_not_an_error() {
    let message: IpcMessage = serde_json::from_value(json!({"Type":99,"Value":1})).unwrap();
    assert!(matches!(message, IpcMessage::Unknown(_)));
}
#[test]
fn default_wallpaper_dir_is_the_rust_product_folder_never_upstream() {
    let default = SettingsModel::default();
    let dir = std::path::PathBuf::from(default.wallpaper_dir.unwrap());
    let library = dir.parent().unwrap().file_name().unwrap();
    assert_eq!(library, lively_models::RUST_DATA_FOLDER);
    assert_eq!(dir.file_name().unwrap(), "Library");
    assert_ne!(
        lively_models::RUST_DATA_FOLDER,
        lively_models::UPSTREAM_DATA_FOLDER
    );
    let rust =
        SettingsModel::for_data_folder("v", "fixture-local", lively_models::RUST_DATA_FOLDER);
    assert_eq!(
        std::path::Path::new(rust.wallpaper_dir.as_deref().unwrap()),
        std::path::Path::new("fixture-local")
            .join("Lively Wallpaper Rust")
            .join("Library")
    );
    // The legacy fixture mapping is unchanged.
    let legacy = SettingsModel::for_environment("v", "fixture-local");
    assert_eq!(
        std::path::Path::new(legacy.wallpaper_dir.as_deref().unwrap()),
        std::path::Path::new("fixture-local")
            .join("Lively Wallpaper")
            .join("Library")
    );
}

// PARITY: JS-07 JS-08 (IpcMessage deserialization and JSON serialization of HardwareUsageEventArgs
// and NowPlayingEventArgs as produced by C# JsonConvert.SerializeObject and received by web player).
#[test]
fn js07_and_js08_ipc_payloads_match_csharp_serialization() {
    // JS-07: HardwareUsageEventArgs exact C# keys, types and null handling.
    let hw_json = br#"{
        "Type": 10,
        "Info": {
            "NameCpu": "Fixture CPU",
            "NameGpu": "Fixture GPU",
            "NameNetCard": null,
            "CurrentCpu": 12.5,
            "CurrentGpu3D": 34.25,
            "CurrentRamAvail": 8192.0,
            "CurrentNetDown": 1024.5,
            "CurrentNetUp": 512.75,
            "TotalRam": 16384
        }
    }"#;
    let hw_expected: Value = from_slice(hw_json).unwrap();
    let hw_msg: IpcMessage = from_slice(hw_json).unwrap();
    let IpcMessage::LivelySystemInformation(ref sys_info) = hw_msg else {
        panic!("expected LivelySystemInformation, got {hw_msg:?}");
    };
    assert_eq!(sys_info.kind, MessageType::lsp_perfcntr);
    assert!(sys_info.extra.is_empty());
    let hw = sys_info.info.as_ref().unwrap();
    assert!(hw.extra.is_empty());
    assert_eq!(hw.name_cpu.as_deref(), Some("Fixture CPU"));
    assert_eq!(hw.name_gpu.as_deref(), Some("Fixture GPU"));
    assert_eq!(hw.name_net_card, None);
    assert_eq!(hw.current_cpu, 12.5);
    assert_eq!(hw.current_gpu3_d, 34.25);
    assert_eq!(hw.current_ram_avail, 8192.0);
    assert_eq!(hw.current_net_down, 1024.5);
    assert_eq!(hw.current_net_up, 512.75);
    assert_eq!(hw.total_ram, 16384);

    let hw_roundtrip = serde_json::to_value(&hw_msg).unwrap();
    assert_eq!(hw_roundtrip, hw_expected);
    assert_eq!(
        hw_roundtrip["Info"]
            .as_object()
            .unwrap()
            .keys()
            .map(String::as_str)
            .collect::<Vec<_>>(),
        [
            "NameCpu",
            "NameGpu",
            "NameNetCard",
            "CurrentCpu",
            "CurrentGpu3D",
            "CurrentRamAvail",
            "CurrentNetDown",
            "CurrentNetUp",
            "TotalRam"
        ]
    );
    assert!(hw_roundtrip["Info"]["NameNetCard"].is_null());
    assert!(hw_roundtrip["Info"]["TotalRam"].is_i64());

    // JS-08: NowPlayingEventArgs with base64 thumbnail, Genres array, null fields, and Info: null.
    let np_json = br#"{
        "Type": 11,
        "Info": {
            "AlbumArtist": "Fixture Album Artist",
            "AlbumTitle": "Fixture Album",
            "AlbumTrackCount": 12,
            "Artist": "Fixture Artist",
            "Genres": ["Ambient", "Electronic"],
            "PlaybackType": "Audio",
            "Subtitle": null,
            "Thumbnail": "iVBORw0KGgo=",
            "Title": "Fixture Song",
            "TrackNumber": 3
        }
    }"#;
    let np_expected: Value = from_slice(np_json).unwrap();
    let np_msg: IpcMessage = from_slice(np_json).unwrap();
    let IpcMessage::LivelySystemNowPlaying(ref np_wrap) = np_msg else {
        panic!("expected LivelySystemNowPlaying, got {np_msg:?}");
    };
    assert_eq!(np_wrap.kind, MessageType::lsp_nowplaying);
    assert!(np_wrap.extra.is_empty());
    let np = np_wrap.info.as_ref().unwrap();
    assert!(np.extra.is_empty());
    assert_eq!(np.album_artist.as_deref(), Some("Fixture Album Artist"));
    assert_eq!(np.album_title.as_deref(), Some("Fixture Album"));
    assert_eq!(np.album_track_count, 12);
    assert_eq!(np.artist.as_deref(), Some("Fixture Artist"));
    assert_eq!(
        np.genres.as_deref(),
        Some(&["Ambient".to_string(), "Electronic".to_string()][..])
    );
    assert_eq!(np.playback_type.as_deref(), Some("Audio"));
    assert_eq!(np.subtitle, None);
    assert_eq!(np.thumbnail.as_deref(), Some("iVBORw0KGgo="));
    assert_eq!(np.title.as_deref(), Some("Fixture Song"));
    assert_eq!(np.track_number, 3);

    let np_roundtrip = serde_json::to_value(&np_msg).unwrap();
    assert_eq!(np_roundtrip, np_expected);
    assert_eq!(
        np_roundtrip["Info"]
            .as_object()
            .unwrap()
            .keys()
            .map(String::as_str)
            .collect::<Vec<_>>(),
        [
            "AlbumArtist",
            "AlbumTitle",
            "AlbumTrackCount",
            "Artist",
            "Genres",
            "PlaybackType",
            "Subtitle",
            "Thumbnail",
            "Title",
            "TrackNumber"
        ]
    );
    assert!(
        !np_roundtrip["Info"]
            .as_object()
            .unwrap()
            .contains_key("Colors")
    );
    assert!(np_roundtrip["Info"]["Subtitle"].is_null());

    // JS-08: no active media session -> Info is literal null.
    let np_null_json = br#"{"Type":11,"Info":null}"#;
    let np_null_msg: IpcMessage = from_slice(np_null_json).unwrap();
    assert!(matches!(
        np_null_msg,
        IpcMessage::LivelySystemNowPlaying(LivelySystemNowPlaying { info: None, .. })
    ));
    let np_null_val = serde_json::to_value(&np_null_msg).unwrap();
    assert_eq!(np_null_val["Info"], Value::Null);
    assert_eq!(np_null_val["Info"].to_string(), "null");
}
