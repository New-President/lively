//! Hand-encoded protobuf wire-format tests derived directly from upstream `.proto` files in
//! `src/Lively/Lively.Grpc.Common/Proto/{commands,settings,update}.proto` (RPC-05, RPC-07, RPC-20).
use lively_ipc::{commands, settings, update};
use prost::Message;

fn push_varint(out: &mut Vec<u8>, mut value: u64) {
    while value >= 0x80 {
        out.push((value as u8 & 0x7f) | 0x80);
        value >>= 7;
    }
    out.push(value as u8);
}

fn push_tag(out: &mut Vec<u8>, field: u32, wire_type: u32) {
    push_varint(out, u64::from((field << 3) | wire_type));
}

fn push_i32(out: &mut Vec<u8>, field: u32, value: i32) {
    push_tag(out, field, 0);
    // Protobuf int32/enum sign-extends negative values to 64 bits.
    push_varint(out, value as i64 as u64);
}

fn push_bool(out: &mut Vec<u8>, field: u32, value: bool) {
    push_tag(out, field, 0);
    push_varint(out, u64::from(value));
}

fn push_bytes(out: &mut Vec<u8>, field: u32, bytes: &[u8]) {
    push_tag(out, field, 2);
    push_varint(out, bytes.len() as u64);
    out.extend_from_slice(bytes);
}

fn push_str(out: &mut Vec<u8>, field: u32, text: &str) {
    push_bytes(out, field, text.as_bytes());
}

fn assert_wire_roundtrip<T: Message + Default + PartialEq + std::fmt::Debug>(
    expected: &T,
    wire: &[u8],
) {
    assert_eq!(expected.encode_to_vec(), wire);
    assert_eq!(&T::decode(wire).unwrap(), expected);
}

// PARITY: RPC-05 (`src/Lively/Lively.Grpc.Common/Proto/commands.proto`).
#[test]
fn rpc05_screensaver_request_and_state_wire_format() {
    use commands::{ScreensaverRequest, ScreensaverState};

    let states = [
        (ScreensaverState::Start, 0, "start"),
        (ScreensaverState::Stop, 1, "stop"),
        (ScreensaverState::Preview, 2, "preview"),
        (ScreensaverState::Configure, 3, "configure"),
    ];
    for (variant, number, name) in states {
        assert_eq!(variant as i32, number);
        assert_eq!(ScreensaverState::try_from(number), Ok(variant));
        assert_eq!(variant.as_str_name(), name);
        assert_eq!(ScreensaverState::from_str_name(name), Some(variant));
    }
    assert!(ScreensaverState::try_from(4).is_err());

    // state=start(0) omitted, preview_hwnd=0 omitted, fade_in=true (field 3, wire 0 -> 0x18 0x01).
    assert_wire_roundtrip(
        &ScreensaverRequest {
            state: ScreensaverState::Start as i32,
            preview_hwnd: 0,
            fade_in: true,
        },
        &[0x18, 0x01],
    );

    // state=stop(1) (field 1 -> 0x08 0x01).
    assert_wire_roundtrip(
        &ScreensaverRequest {
            state: ScreensaverState::Stop as i32,
            preview_hwnd: 0,
            fade_in: false,
        },
        &[0x08, 0x01],
    );

    // state=preview(2), preview_hwnd=0x1234 (4660 = 0x24<<7 | 0x34 -> 0xb4 0x24).
    assert_wire_roundtrip(
        &ScreensaverRequest {
            state: ScreensaverState::Preview as i32,
            preview_hwnd: 0x1234,
            fade_in: false,
        },
        &[0x08, 0x02, 0x10, 0xb4, 0x24],
    );

    // state=preview(2), negative int32 preview_hwnd=-1 (10-byte two's-complement varint).
    assert_wire_roundtrip(
        &ScreensaverRequest {
            state: ScreensaverState::Preview as i32,
            preview_hwnd: -1,
            fade_in: false,
        },
        &[
            0x08, 0x02, 0x10, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0x01,
        ],
    );

    // state=configure(3), preview_hwnd=42 (0x2a), fade_in=true.
    assert_wire_roundtrip(
        &ScreensaverRequest {
            state: ScreensaverState::Configure as i32,
            preview_hwnd: 42,
            fade_in: true,
        },
        &[0x08, 0x03, 0x10, 0x2a, 0x18, 0x01],
    );
}

// PARITY: RPC-20 (`src/Lively/Lively.Grpc.Common/Proto/update.proto`).
#[test]
fn rpc20_update_messages_and_enums_wire_format() {
    use update::{
        GetLatestReleaseRequest, GetLatestReleaseResponse, ReleaseChannel,
        SwitchReleaseChannelRequest, UpdateResponse, UpdateStatus,
    };

    for (variant, number, name) in [
        (UpdateStatus::Uptodate, 0, "uptodate"),
        (UpdateStatus::Available, 1, "available"),
        (UpdateStatus::Invalid, 2, "invalid"),
        (UpdateStatus::Notchecked, 3, "notchecked"),
        (UpdateStatus::Error, 4, "error"),
    ] {
        assert_eq!(variant as i32, number);
        assert_eq!(UpdateStatus::try_from(number), Ok(variant));
        assert_eq!(variant.as_str_name(), name);
        assert_eq!(UpdateStatus::from_str_name(name), Some(variant));
    }
    assert!(UpdateStatus::try_from(5).is_err());

    for (variant, number, name) in [
        (ReleaseChannel::Stable, 0, "stable"),
        (ReleaseChannel::Beta, 1, "beta"),
    ] {
        assert_eq!(variant as i32, number);
        assert_eq!(ReleaseChannel::try_from(number), Ok(variant));
        assert_eq!(variant.as_str_name(), name);
        assert_eq!(ReleaseChannel::from_str_name(name), Some(variant));
    }
    assert!(ReleaseChannel::try_from(2).is_err());

    // UpdateResponse:
    //   1: status = available (1)       -> 0x08 0x01
    //   2: version = "v2.2"             -> 0x12 0x04 "v2.2"
    //   3: url = "dl"                   -> 0x1a 0x02 "dl"
    //   4: changelog = "fix"            -> 0x22 0x03 "fix"
    //   5: time = {seconds:1000, nanos:500}
    //        1000 = 0xe8 0x07, 500 = 0xf4 0x03
    //        submessage = [0x08, 0xe8, 0x07, 0x10, 0xf4, 0x03] (len 6)
    //                                   -> 0x2a 0x06 ...
    //   6: file_name = "s.exe"          -> 0x32 0x05 "s.exe"
    let update_bytes: &[u8] = &[
        0x08, 0x01, // field 1: status = available
        0x12, 0x04, b'v', b'2', b'.', b'2', // field 2: version
        0x1a, 0x02, b'd', b'l', // field 3: url
        0x22, 0x03, b'f', b'i', b'x', // field 4: changelog
        0x2a, 0x06, 0x08, 0xe8, 0x07, 0x10, 0xf4, 0x03, // field 5: time
        0x32, 0x05, b's', b'.', b'e', b'x', b'e', // field 6: file_name
    ];
    assert_wire_roundtrip(
        &UpdateResponse {
            status: UpdateStatus::Available as i32,
            version: "v2.2".into(),
            url: "dl".into(),
            changelog: "fix".into(),
            time: Some(prost_types::Timestamp {
                seconds: 1000,
                nanos: 500,
            }),
            file_name: "s.exe".into(),
        },
        update_bytes,
    );

    // GetLatestReleaseRequest: field 1 channel (stable=0 omitted, beta=1 -> 0x08 0x01).
    assert_wire_roundtrip(
        &GetLatestReleaseRequest {
            channel: ReleaseChannel::Stable as i32,
        },
        &[],
    );
    assert_wire_roundtrip(
        &GetLatestReleaseRequest {
            channel: ReleaseChannel::Beta as i32,
        },
        &[0x08, 0x01],
    );

    // GetLatestReleaseResponse: 1=version, 2=file_name, 3=url.
    let latest_bytes: &[u8] = &[
        0x0a, 0x03, b'3', b'.', b'0', // field 1: version
        0x12, 0x05, b'a', b'.', b'e', b'x', b'e', // field 2: file_name
        0x1a, 0x03, b'u', b'r', b'l', // field 3: url
    ];
    assert_wire_roundtrip(
        &GetLatestReleaseResponse {
            version: "3.0".into(),
            file_name: "a.exe".into(),
            url: "url".into(),
        },
        latest_bytes,
    );

    // SwitchReleaseChannelRequest: field 1 channel.
    assert_wire_roundtrip(
        &SwitchReleaseChannelRequest {
            channel: ReleaseChannel::Stable as i32,
        },
        &[],
    );
    assert_wire_roundtrip(
        &SwitchReleaseChannelRequest {
            channel: ReleaseChannel::Beta as i32,
        },
        &[0x08, 0x01],
    );
}

// PARITY: RPC-07 (`src/Lively/Lively.Grpc.Common/Proto/settings.proto` — all 19 enums).
#[test]
fn rpc07_every_settings_proto_enum_matches_upstream_numbers_and_names() {
    use settings::*;

    macro_rules! check_enum {
        ($ty:ty, [$(($variant:ident, $num:expr, $name:literal)),+ $(,)?], $oob:expr) => {{
            $(
                assert_eq!(<$ty>::$variant as i32, $num);
                assert_eq!(<$ty>::try_from($num), Ok(<$ty>::$variant));
                assert_eq!(<$ty>::$variant.as_str_name(), $name);
                assert_eq!(<$ty>::from_str_name($name), Some(<$ty>::$variant));
            )+
            assert!(<$ty>::try_from($oob).is_err());
        }};
    }

    check_enum!(
        AppRules,
        [
            (Pause, 0, "pause"),
            (Ignore, 1, "ignore"),
            (Kill, 2, "kill")
        ],
        3
    );
    check_enum!(
        DisplayPauseRule,
        [(Perdisplay, 0, "perdisplay"), (Alldisplay, 1, "alldisplay")],
        2
    );
    check_enum!(
        ProcessMonitorRule,
        [
            (Foreground, 0, "foreground"),
            (All, 1, "all"),
            (Gamemode, 2, "gamemode"),
            (Grid, 3, "grid")
        ],
        4
    );
    check_enum!(
        WallpaperScalerRule,
        [
            (None, 0, "none"),
            (Fill, 1, "fill"),
            (Uniform, 2, "uniform"),
            (Uniformfill, 3, "uniformfill"),
            (Autofit, 4, "autofit")
        ],
        5
    );
    check_enum!(
        WallpaperArrangementRule,
        [
            (Per, 0, "per"),
            (Span, 1, "span"),
            (Duplicate, 2, "duplicate")
        ],
        3
    );
    check_enum!(
        InputForwardMode,
        [
            (Off, 0, "off"),
            (Mouse, 1, "mouse"),
            (Mousekeyboard, 2, "mousekeyboard")
        ],
        3
    );
    check_enum!(
        MediaPlayer,
        [
            (Wmf, 0, "wmf"),
            (Libvlc, 1, "libvlc"),
            (LibvlcExt, 2, "libvlcExt"),
            (Libmpv, 3, "libmpv"),
            (LibmpvExt, 4, "libmpvExt"),
            (Mpv, 5, "mpv"),
            (Vlc, 6, "vlc"),
        ],
        7
    );
    check_enum!(
        GifPlayer,
        [
            (Win10img, 0, "win10img"),
            (LibmpvExt, 1, "libmpvExt_"),
            (Mpv, 2, "mpv_"),
            (LibvlcExt, 3, "_libvlcExt"),
        ],
        4
    );
    check_enum!(
        PicturePlayer,
        [
            (Picture, 0, "picture"),
            (WinApi, 1, "winApi"),
            (Mpv, 2, "mpv__"),
            (Wmf, 3, "wmf_")
        ],
        4
    );
    check_enum!(WebBrowser, [(Cef, 0, "cef"), (Webview2, 1, "webview2")], 2);
    check_enum!(
        GuiMode,
        [
            (Normal, 0, "normal"),
            (Lite, 1, "lite"),
            (Headless, 2, "headless")
        ],
        3
    );
    check_enum!(
        StreamQualitySuggestion,
        [
            (Lowest, 0, "lowest"),
            (Low, 1, "low"),
            (LowMedium, 2, "lowMedium"),
            (Medium, 3, "medium"),
            (MediumHigh, 4, "mediumHigh"),
            (High, 5, "high"),
            (Highest, 6, "highest"),
        ],
        7
    );
    check_enum!(
        AppTheme,
        [(Auto, 0, "auto"), (Light, 1, "light"), (Dark, 2, "dark")],
        3
    );
    check_enum!(
        AppThemeBackground,
        [
            (DefaultMica, 0, "defaultMica"),
            (DefaultAcrylic, 1, "defaultAcrylic"),
            (Dynamic, 2, "dynamic"),
            (Custom, 3, "custom")
        ],
        4
    );
    check_enum!(
        TaskbarTheme,
        [
            (None, 0, "none_"),
            (Clear, 1, "clear"),
            (Blur, 2, "blur"),
            (Fluent, 3, "fluent"),
            (Color, 4, "color"),
            (Wallpaper, 5, "wallpaper"),
            (Wallpaperfluent, 6, "wallpaperfluent"),
        ],
        7
    );
    check_enum!(
        ScreensaverIdleTime,
        [
            (Off, 0, "off_"),
            (Min1, 1, "min1"),
            (Min2, 2, "min2"),
            (Min3, 3, "min3"),
            (Min5, 4, "min5"),
            (Min10, 5, "min10"),
            (Min15, 6, "min15"),
            (Min20, 7, "min20"),
            (Min25, 8, "min25"),
            (Min30, 9, "min30"),
            (Min45, 10, "min45"),
            (Min60, 11, "min60"),
            (Min120, 12, "min120"),
        ],
        13
    );
    check_enum!(
        ScreensaverTypeRule,
        [(Wallpaper, 0, "wallpaper_"), (Different, 1, "different")],
        2
    );
    check_enum!(
        TargetColorSpaceMode,
        [
            (Target, 0, "target"),
            (Source, 1, "source"),
            (SourceDynamic, 2, "sourceDynamic")
        ],
        3
    );
    check_enum!(
        DisplayAudioMode,
        [(Selection, 0, "selection"), (All, 1, "all_")],
        2
    );
}

// PARITY: RPC-07 (`src/Lively/Lively.Grpc.Common/Proto/settings.proto` — all 74 SettingsDataModel fields, AppRulesSettings, GetScreensResponse, Rectangle).
#[test]
fn rpc07_settings_and_app_rules_all_fields_wire_format() {
    use settings::*;

    // AppRulesSettings with pause(0), ignore(1), kill(2) as literal bytes:
    //   item 0: 0x0a 0x04 "Game" (rule=0 omitted) -> 0x0a 0x06 ...
    //   item 1: 0x0a 0x04 "Edit", 0x10 0x01       -> 0x0a 0x08 ...
    //   item 2: 0x0a 0x04 "Kill", 0x10 0x02       -> 0x0a 0x08 ...
    let rules_wire: &[u8] = &[
        0x0a, 0x06, 0x0a, 0x04, b'G', b'a', b'm', b'e', // pause = 0
        0x0a, 0x08, 0x0a, 0x04, b'E', b'd', b'i', b't', 0x10, 0x01, // ignore = 1
        0x0a, 0x08, 0x0a, 0x04, b'K', b'i', b'l', b'l', 0x10, 0x02, // kill = 2
    ];
    let rules = AppRulesSettings {
        app_rules: vec![
            AppRulesDataModel {
                app_name: "Game".into(),
                rule: AppRules::Pause as i32,
            },
            AppRulesDataModel {
                app_name: "Edit".into(),
                rule: AppRules::Ignore as i32,
            },
            AppRulesDataModel {
                app_name: "Kill".into(),
                rule: AppRules::Kill as i32,
            },
        ],
    };
    assert_wire_roundtrip(&rules, rules_wire);

    // Rectangle with negative x=-1920, y=10, width=1920, height=1080.
    let mut rect_a_wire = Vec::new();
    push_i32(&mut rect_a_wire, 1, -1920);
    push_i32(&mut rect_a_wire, 2, 10);
    push_i32(&mut rect_a_wire, 3, 1920);
    push_i32(&mut rect_a_wire, 4, 1080);
    let rect_a = Rectangle {
        x: -1920,
        y: 10,
        width: 1920,
        height: 1080,
    };
    assert_wire_roundtrip(&rect_a, &rect_a_wire);

    let mut rect_b_wire = Vec::new();
    push_i32(&mut rect_b_wire, 1, -1920);
    push_i32(&mut rect_b_wire, 2, 10);
    push_i32(&mut rect_b_wire, 3, 1920);
    push_i32(&mut rect_b_wire, 4, 1040);
    let rect_b = Rectangle {
        x: -1920,
        y: 10,
        width: 1920,
        height: 1040,
    };
    assert_wire_roundtrip(&rect_b, &rect_b_wire);

    // GetScreensResponse fields 1..=8.
    let make_screen = |id: &str, idx: i32, primary: bool| -> (GetScreensResponse, Vec<u8>) {
        let mut w = Vec::new();
        push_str(&mut w, 1, id);
        push_str(&mut w, 2, r"\\.\DISPLAY1");
        push_str(&mut w, 3, "Panel");
        push_i32(&mut w, 4, 65537);
        push_i32(&mut w, 5, idx);
        if primary {
            push_bool(&mut w, 6, true);
        }
        push_bytes(&mut w, 7, &rect_a_wire);
        push_bytes(&mut w, 8, &rect_b_wire);
        let msg = GetScreensResponse {
            device_id: id.into(),
            device_name: r"\\.\DISPLAY1".into(),
            display_name: "Panel".into(),
            h_monitor: 65537,
            index: idx,
            is_primary: primary,
            bounds: Some(rect_a),
            working_area: Some(rect_b),
        };
        assert_wire_roundtrip(&msg, &w);
        (msg, w)
    };
    let (screen1, screen1_wire) = make_screen("DISP-1", 1, true);
    let (screen2, screen2_wire) = make_screen("DISP-2", 2, false);

    // Every single field 1..=74 of SettingsDataModel set to a non-default value, hand-encoded
    // from src/Lively/Lively.Grpc.Common/Proto/settings.proto in field-number order.
    let mut wire = Vec::new();
    push_str(&mut wire, 1, "2.2.1.0");
    push_str(&mut wire, 2, "de-DE");
    push_bool(&mut wire, 3, true);
    push_bool(&mut wire, 4, true);
    push_bool(&mut wire, 5, true);
    push_bool(&mut wire, 6, true);
    push_i32(&mut wire, 7, 1); // AppRules.ignore
    push_i32(&mut wire, 8, 2); // AppRules.kill
    push_i32(&mut wire, 9, 1); // AppRules.ignore
    push_i32(&mut wire, 10, 2); // AppRules.kill
    push_i32(&mut wire, 11, 1); // AppRules.ignore
    push_i32(&mut wire, 12, 1); // DisplayPauseRule.alldisplay
    push_bool(&mut wire, 13, true);
    push_i32(&mut wire, 14, 2); // WallpaperScalerRule.uniform
    push_i32(&mut wire, 15, 3); // WallpaperScalerRule.uniformfill
    push_i32(&mut wire, 16, 2); // WallpaperArrangementRule.duplicate
    push_str(&mut wire, 17, "saved-url");
    push_i32(&mut wire, 18, 250);
    push_i32(&mut wire, 19, 15000);
    push_bool(&mut wire, 20, true);
    push_bool(&mut wire, 21, true);
    push_i32(&mut wire, 22, 2); // InputForwardMode.mousekeyboard
    push_bool(&mut wire, 23, true);
    push_i32(&mut wire, 24, 2);
    push_i32(&mut wire, 25, 5); // MediaPlayer.mpv
    push_bool(&mut wire, 26, true);
    push_i32(&mut wire, 27, 2); // GifPlayer.mpv_
    push_i32(&mut wire, 28, 1); // WebBrowser.webview2
    push_bool(&mut wire, 29, true);
    push_bool(&mut wire, 30, true);
    push_bytes(&mut wire, 31, &screen1_wire);
    push_i32(&mut wire, 32, 1); // GuiMode.lite
    push_str(&mut wire, 33, r"C:\Lib");
    push_bool(&mut wire, 34, true);
    push_bool(&mut wire, 35, true);
    push_bool(&mut wire, 36, true);
    push_bool(&mut wire, 37, true);
    push_str(&mut wire, 38, "9222");
    push_i32(&mut wire, 39, 3);
    push_i32(&mut wire, 40, 5); // StreamQualitySuggestion.high
    push_i32(&mut wire, 41, 75);
    push_bool(&mut wire, 42, true);
    push_i32(&mut wire, 43, 4); // WallpaperScalerRule.autofit
    push_bool(&mut wire, 44, true);
    push_bool(&mut wire, 45, true);
    push_bool(&mut wire, 46, true);
    push_i32(&mut wire, 47, 2); // AppTheme.dark
    push_bool(&mut wire, 48, true);
    push_bool(&mut wire, 49, true);
    push_i32(&mut wire, 50, 6); // TaskbarTheme.wallpaperfluent
    push_i32(&mut wire, 51, 12); // ScreensaverIdleTime.min120
    push_bool(&mut wire, 52, true);
    push_bool(&mut wire, 53, true);
    push_bool(&mut wire, 54, true);
    push_i32(&mut wire, 55, 3); // ProcessMonitorRule.grid
    push_bool(&mut wire, 56, true);
    push_i32(&mut wire, 57, 3); // PicturePlayer.wmf_
    push_bool(&mut wire, 58, true);
    push_bool(&mut wire, 59, true);
    push_i32(&mut wire, 60, 3); // AppThemeBackground.custom
    push_str(&mut wire, 61, r"C:\Themes\a");
    push_i32(&mut wire, 62, 4);
    push_str(&mut wire, 63, "2.1.0.0");
    push_i32(&mut wire, 64, 1); // WallpaperArrangementRule.span
    push_i32(&mut wire, 65, 1); // ScreensaverTypeRule.different
    push_bool(&mut wire, 66, true);
    push_bool(&mut wire, 67, true);
    push_i32(&mut wire, 68, 40);
    push_bool(&mut wire, 69, true);
    push_i32(&mut wire, 70, 2); // TargetColorSpaceMode.sourceDynamic
    push_i32(&mut wire, 71, 1); // DisplayAudioMode.all_
    push_bytes(&mut wire, 72, &screen2_wire);
    push_str(&mut wire, 73, "audio-dev-1");
    push_bool(&mut wire, 74, true);

    let full = SettingsDataModel {
        app_version: "2.2.1.0".into(),
        language: "de-DE".into(),
        startup: true,
        lively_zip_generate: true,
        is_first_run: true,
        control_panel_opened: true,
        app_focus_pause: AppRules::Ignore as i32,
        app_fullscreen_pause: AppRules::Kill as i32,
        battery_pause: AppRules::Ignore as i32,
        remote_desktop_pause: AppRules::Kill as i32,
        power_save_mode_pause: AppRules::Ignore as i32,
        display_pause_settings: DisplayPauseRule::Alldisplay as i32,
        live_tile: true,
        scaler_video: WallpaperScalerRule::Uniform as i32,
        scaler_gif: WallpaperScalerRule::Uniformfill as i32,
        wallpaper_arrangement: WallpaperArrangementRule::Duplicate as i32,
        saved_url: "saved-url".into(),
        process_timer_interval: 250,
        wallpaper_wait_time: 15000,
        safe_shutdown: true,
        is_restart: true,
        input_forward: InputForwardMode::Mousekeyboard as i32,
        mouse_input_mov_always: true,
        tile_size: 2,
        video_player: MediaPlayer::Mpv as i32,
        video_player_hw_accel: true,
        gif_player: GifPlayer::Mpv as i32,
        web_browser: WebBrowser::Webview2 as i32,
        gif_capture: true,
        multi_file_auto_import: true,
        selected_display: Some(screen1),
        lively_gui_rendering: GuiMode::Lite as i32,
        wallpaper_dir: r"C:\Lib".into(),
        wallpaper_dir_move_existing_wallpaper_new_dir: true,
        sys_tray_icon: true,
        auto_detect_online_streams: true,
        extract_stream_meta_data: true,
        web_debug_port: "9222".into(),
        wallpaper_bundle_version: 3,
        stream_quality: StreamQualitySuggestion::High as i32,
        audio_volume_global: 75,
        audio_only_on_desktop: true,
        wallpaper_scaling: WallpaperScalerRule::Autofit as i32,
        cef_disk_cache: true,
        debug_menu: true,
        test_build: true,
        application_theme: AppTheme::Dark as i32,
        lock_screen_auto_wallpaper: true,
        desktop_auto_wallpaper: true,
        system_taskbar_theme: TaskbarTheme::Wallpaperfluent as i32,
        screensaver_idle_wait: ScreensaverIdleTime::Min120 as i32,
        screensaver_oled_warning: true,
        screensaver_empty_screen_show_black: true,
        screensaver_lock_on_resume: true,
        process_monitor_alogorithm: ProcessMonitorRule::Grid as i32,
        keep_awake_ui: true,
        picture_player: PicturePlayer::Wmf as i32,
        remember_selected_screen: true,
        updated: true,
        application_theme_background: AppThemeBackground::Custom as i32,
        application_theme_background_path: r"C:\Themes\a".into(),
        theme_bundle_version: 4,
        app_previous_version: "2.1.0.0".into(),
        screensaver_arrangement: WallpaperArrangementRule::Span as i32,
        screensaver_type: ScreensaverTypeRule::Different as i32,
        updated_notify: true,
        screensaver_plugin_notify: true,
        screensaver_volume_global: 40,
        screensaver_fade_in: true,
        video_target_color_space_mode: TargetColorSpaceMode::SourceDynamic as i32,
        display_audio_output: DisplayAudioMode::All as i32,
        selected_audio_output_display: Some(screen2),
        visualizer_audio_device_id: "audio-dev-1".into(),
        restart_after_lockscreen: true,
    };
    assert_wire_roundtrip(&full, &wire);
}
