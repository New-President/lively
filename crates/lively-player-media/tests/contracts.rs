#![cfg(windows)]

use lively_models::{
    AppTheme, IpcMessage, TargetColorspaceHintMode, WallpaperScaler, WallpaperType,
};
use lively_player_media::{args, geometry, ipc, launch, mpv, vlc};
use serde_json::{Value, json};
use std::path::Path;

fn strings(items: &[&str]) -> Vec<String> {
    items.iter().map(|s| (*s).to_owned()).collect()
}

#[test]
fn player_launch_arguments_round_trip_spaces_unicode_and_hardware_setting() {
    let media = r"C:\test folder\壁紙 #100%.mp4";
    for scaler in [
        WallpaperScaler::none,
        WallpaperScaler::fill,
        WallpaperScaler::uniform,
        WallpaperScaler::uniformFill,
    ] {
        let args::Player::Wmf(parsed) =
            args::parse(launch::wmf_player_args(media, 0, scaler)).unwrap()
        else {
            panic!("wrong player")
        };
        assert_eq!(
            (parsed.path.as_str(), parsed.volume, parsed.stretch),
            (media, 0, scaler.0)
        );
    }
    for hardware in [false, true] {
        let property = Path::new(r"C:\test folder\LivelyProperties.json");
        let mode = if hardware {
            TargetColorspaceHintMode::source
        } else {
            TargetColorspaceHintMode::target
        };
        for property in [None, Some(property)] {
            let scaler = WallpaperScaler::uniform;
            let mut input =
                launch::native_player_args(media, property, scaler, hardware, !hardware, mode);
            if hardware {
                input.push(launch::SUBTITLES_BY_MPV.into());
            }
            let args::Player::Native(parsed) = args::parse(input).unwrap() else {
                panic!("wrong player")
            };
            assert_eq!((parsed.path.as_str(), parsed.volume), (media, 0));
            assert_eq!(parsed.stretch, scaler.0);
            assert_eq!(parsed.subtitles_by_mpv, hardware);
            assert_eq!(parsed.windowed, !hardware);
            assert_eq!(parsed.colour_space, mode);
            assert_eq!(parsed.hardware_decoding, hardware);
            assert_eq!(parsed.property.as_deref(), property);
        }
        let library = Path::new(r"C:\plugins\Vlc");
        let input = launch::LibVlcLaunch {
            path: media,
            property_path: Some(property),
            hardware_decoding: hardware,
            theme: AppTheme::Dark,
            width: 1920,
            height: 1080,
            libvlc_dir: Some(library),
        };
        let args::Player::Vlc(parsed) = args::parse(launch::libvlc_player_args(&input)).unwrap()
        else {
            panic!("wrong player")
        };
        assert_eq!(parsed.path, media);
        assert_eq!(parsed.volume, 0);
        assert_eq!(parsed.hardware_decoding, hardware);
        assert_eq!(parsed.property.as_deref(), Some(property));
        assert_eq!(parsed.geometry, Some((1920, 1080)));
        assert_eq!(parsed.libvlc_dir.as_deref(), Some(library));
        assert_eq!(parsed.theme, AppTheme::Dark);
    }
}

#[test]
fn player_argument_defaults_flags_and_failures() {
    let args::Player::Wmf(wmf) =
        args::parse(strings(&["--path=x", "--player=wmf", "--verbose-log"])).unwrap()
    else {
        panic!("wrong player")
    };
    assert_eq!((wmf.stretch, wmf.volume, wmf.verbose_log), (0, 100, true));
    let args::Player::Vlc(vlc) = args::parse(strings(&[
        "--player",
        "vlc",
        "--wallpaper-path",
        "x",
        "--wallpaper-geometry",
        "bad",
    ]))
    .unwrap() else {
        panic!("wrong player")
    };
    assert!(vlc.hardware_decoding);
    assert_eq!((vlc.volume, vlc.geometry), (100, None));
    for bad in [
        vec![],
        strings(&["--player=other"]),
        strings(&["--player=wmf"]),
        strings(&["--player=wmf", "--path"]),
        strings(&["--player=wmf", "--path=x", "--volume=no"]),
        strings(&[
            "--player=vlc",
            "--wallpaper-path=x",
            "--wallpaper-hardware-decoding=invalid",
        ]),
        strings(&["--player=wmf", "--path=x", "--unexpected"]),
    ] {
        assert!(args::parse(bad.clone()).is_err(), "accepted {bad:?}");
    }
}

#[test]
fn external_vlc_arguments_match_upstream() {
    for (scaler, expected) in [
        (WallpaperScaler::none, "--no-autoscale"),
        (WallpaperScaler::fill, "--aspect-ratio=1920:1080"),
        (WallpaperScaler::uniform, "--autoscale"),
        (WallpaperScaler::uniformFill, "--crop=1920:1080"),
    ] {
        for hardware in [true, false] {
            assert_eq!(
                launch::vlc_exe_args("movie.mp4", scaler, 1920, 1080, hardware),
                strings(&[
                    "--loop",
                    "--no-osd",
                    expected,
                    "--qt-minimal-view",
                    "--no-qt-system-tray",
                    "--no-qt-video-autoresize",
                    "--no-disable-screensaver",
                    "--video-x=-9999",
                    "--video-y=0",
                    if hardware {
                        "--avcodec-hw=any"
                    } else {
                        "--avcodec-hw=none"
                    },
                    "movie.mp4"
                ])
            );
        }
    }
}

#[test]
fn mpv_arguments_match_upstream_and_preserve_preview_gif_color_space_settings() {
    let mut options = mpv::MpvOptions::new("mpv.exe", "movie.mp4", WallpaperType::video);
    assert_eq!(
        mpv::build_args(&options, "unique-pipe").unwrap(),
        strings(&[
            "--volume=0",
            "--msg-level=all=info",
            "--loop-file",
            "--keep-open",
            "--media-controls=no",
            "--geometry=-9999:0",
            "--force-window=yes",
            "--no-window-dragging",
            "--cursor-autohide=no",
            "--window-minimized=yes",
            "--stop-screensaver=no",
            "--input-default-bindings=no",
            "--no-border",
            "--input-cursor=no",
            "--no-osc",
            "--input-ipc-server=unique-pipe",
            "--hwdec=auto-safe",
            "--target-colorspace-hint-mode=target",
            "--no-config",
            "movie.mp4"
        ])
    );
    options.windowed = true;
    options.hardware_decoding = false;
    options.wallpaper_type = WallpaperType::gif;
    options.config_dir = Some(Path::new("portable config").to_owned());
    for (mode, expected) in [
        (TargetColorspaceHintMode::source, "source"),
        (TargetColorspaceHintMode::sourceDynamic, "source-dynamic"),
    ] {
        options.color_space = mode;
        let arguments = mpv::build_args(&options, "p").unwrap();
        for expected in [
            "--border=yes".to_owned(),
            "--hwdec=no".into(),
            "--scale=nearest".into(),
            "--config-dir=portable config".into(),
            format!("--target-colorspace-hint-mode={expected}"),
        ] {
            assert!(arguments.contains(&expected), "missing {expected}");
        }
        assert!(!arguments.contains(&"--no-border".into()));
        assert_eq!(arguments.last().unwrap(), "movie.mp4");
    }
    options.color_space = TargetColorspaceHintMode(999);
    assert!(mpv::build_args(&options, "p").is_err());
}

#[test]
fn mpv_portable_config_resolution_uses_first_existing_directory() {
    let directory = tempfile::tempdir().unwrap();
    let candidates = [
        directory.path().join("bundled"),
        directory.path().join("userdata"),
    ];
    assert_eq!(mpv::resolve_config_dir(&candidates), None);
    std::fs::create_dir(&candidates[1]).unwrap();
    assert_eq!(
        mpv::resolve_config_dir(&candidates),
        Some(candidates[1].clone())
    );
    std::fs::create_dir(&candidates[0]).unwrap();
    assert_eq!(
        mpv::resolve_config_dir(&candidates),
        Some(candidates[0].clone())
    );
}

#[test]
// MPV-07: the two candidate folders, in upstream's order (VideoMpvPlayer.cs:544).
fn mpv_config_candidates_are_the_bundled_then_the_app_data_folder() {
    let paths = lively_common::CommonPaths::new("data root", "temp root");
    let candidates = mpv::config_dir_candidates(Path::new("install root"), &paths);
    assert_eq!(
        candidates[0],
        Path::new("install root")
            .join("plugins")
            .join("mpv")
            .join("portable_config")
    );
    assert_eq!(
        candidates[1],
        Path::new("data root").join("Mpv").join("portable_config")
    );
}

#[test]
fn mpv_commands_keep_protocol_types_and_clear_crop_when_scaler_changes() {
    use mpv::*;
    assert_eq!(
        pause(true),
        vec![json!("set_property"), json!("pause"), json!(true)]
    );
    assert_eq!(
        volume(35),
        vec![json!("set_property"), json!("volume"), json!(35)]
    );
    assert_eq!(mute(true)[2], json!("no"));
    assert_eq!(mute(false)[2], json!("1"));
    assert_eq!(
        seek(50.0, PlaybackPosType::AbsolutePercent)[2],
        json!("absolute-percent")
    );
    assert_eq!(
        seek(-5.0, PlaybackPosType::RelativePercent)[2],
        json!("relative-percent")
    );
    // The wire text is what Json.NET writes for a float, not the widened double.
    assert_eq!(
        line(&seek(12.3, PlaybackPosType::AbsolutePercent), None),
        "{\"command\":[\"seek\",12.3,\"absolute-percent\"]}\n"
    );
    assert_eq!(slider_value(2.5, 1.0), Some(json!(2)));
    assert_eq!(slider_value(3.5, 1.0), Some(json!(4)));
    assert_eq!(slider_value(1.25, 0.01), Some(json!(1.25)));
    assert_eq!(slider_value(f64::INFINITY, 1.0), None);
    for mode in [
        WallpaperScaler::none,
        WallpaperScaler::fill,
        WallpaperScaler::uniform,
    ] {
        assert_eq!(scaler(mode)[0], set_property("panscan", "0.0"));
    }
    assert_eq!(
        scaler(WallpaperScaler::uniformFill).last().unwrap(),
        &set_property("panscan", "1.0")
    );
    let slider = IpcMessage::LivelySlider(lively_models::LivelySlider {
        name: Some("speed".into()),
        value: 1.25,
        step: 0.01,
        ..Default::default()
    });
    assert_eq!(
        translate_message(&slider),
        Translation::Commands(vec![set_property("speed", 1.25)])
    );
    let reset = IpcMessage::LivelyButton(lively_models::LivelyButton {
        is_default: true,
        ..Default::default()
    });
    assert_eq!(translate_message(&reset), Translation::Restore);
    let line: Value = serde_json::from_str(&line(&pause(false), Some(42))).unwrap();
    assert_eq!(line["request_id"], 42);
    assert_eq!(line["command"][2], false);
}

#[test]
fn mpv_saved_properties_ignore_unknown_controls_and_apply_later_values_in_order() {
    let controls: lively_models::LivelyProperties = serde_json::from_value(json!({
        "future": {"type": "future-control", "value": "preserved"},
        "brightness": {"type": "slider", "value": 2.5, "step": 1},
        "speed": {"type": "slider", "value": 1.25, "step": 0.01},
        "mute": {"type": "checkbox", "value": true},
        "scaler": {"type": "scalerDropdown", "value": 1}
    }))
    .unwrap();
    let commands = mpv::property_commands(&controls, Path::new("unused")).unwrap();
    assert_eq!(
        &commands[..3],
        &[
            mpv::set_property("brightness", 2),
            mpv::set_property("speed", 1.25),
            mpv::set_property("mute", true)
        ]
    );
    assert_eq!(&commands[3..], mpv::scaler(WallpaperScaler::fill));
    assert_eq!(
        serde_json::to_value(controls).unwrap()["future"]["value"],
        "preserved"
    );
}

#[test]
fn libvlc_property_mapping_has_upstream_pivots_clamping_and_scalers() {
    use vlc::properties::{Action, action, scale};
    for (input, saturation, brightness, hue) in [
        (-200, 0.0, 0.0, -180.0),
        (-50, 0.5, 0.5, -90.0),
        (0, 1.0, 1.0, 0.0),
        (50, 2.0, 1.5, 90.0),
        (200, 3.0, 2.0, 180.0),
    ] {
        assert_eq!(
            action("Saturation", &json!(input)),
            Ok(Action::Saturation(saturation))
        );
        assert_eq!(
            action("brightness", &json!(input)),
            Ok(Action::Brightness(brightness))
        );
        assert_eq!(
            action("contrast", &json!(input)),
            Ok(Action::Contrast(brightness))
        );
        assert_eq!(action("hue", &json!(input)), Ok(Action::Hue(hue)));
    }
    assert_eq!(action("speed", &json!(1.25)), Ok(Action::Speed(1.25)));
    assert_eq!(action("mute", &json!(true)), Ok(Action::Mute(true)));
    assert_eq!(
        action("gamma", &json!(5)),
        Ok(Action::Unknown("gamma".into()))
    );
    assert!(action("mute", &json!("true")).is_err());
    assert!(action("scaler", &json!(1.5)).is_err());
    let fill = scale(WallpaperScaler::fill, (1920, 1080)).unwrap();
    assert_eq!(
        (fill.factor, fill.aspect_ratio.as_deref(), fill.crop),
        (0.0, Some("1920:1080"), None)
    );
    let crop = scale(WallpaperScaler::uniformFill, (1920, 1080)).unwrap();
    assert_eq!(
        (crop.factor, crop.aspect_ratio, crop.crop.as_deref()),
        (0.0, None, Some("1920:1080"))
    );
    assert_eq!(scale(WallpaperScaler::none, (1, 1)).unwrap().factor, 1.0);
    assert!(scale(WallpaperScaler(99), (1, 1)).is_none());
}

#[test]
fn picture_layout_centres_crops_and_letterboxes_in_both_orientations() {
    use geometry::{Area, Layout, layout};
    assert_eq!(
        layout(WallpaperScaler::none, (320, 240), (640, 360)),
        Some(Layout {
            source: Area {
                x: 0,
                y: 0,
                width: 320,
                height: 240
            },
            target: Area {
                x: 160,
                y: 60,
                width: 320,
                height: 240
            }
        })
    );
    let uniform = layout(WallpaperScaler::uniform, (320, 240), (640, 360)).unwrap();
    assert_eq!(
        uniform.target,
        Area {
            x: 80,
            y: 0,
            width: 480,
            height: 360
        }
    );
    let crop = layout(WallpaperScaler::uniformFill, (320, 240), (640, 360)).unwrap();
    assert_eq!(
        crop.source,
        Area {
            x: 0,
            y: 30,
            width: 320,
            height: 180
        }
    );
    let tall = layout(WallpaperScaler::uniformFill, (640, 360), (320, 240)).unwrap();
    assert_eq!(
        tall.source,
        Area {
            x: 80,
            y: 0,
            width: 480,
            height: 360
        }
    );
    assert!(layout(WallpaperScaler::fill, (0, 240), (640, 360)).is_none());
    assert!(layout(WallpaperScaler::uniform, (320, 240), (-1, 0)).is_none());
}

#[test]
fn ipc_handles_bom_crlf_malformed_input_eof_and_output_wire_fields() {
    let original = ipc::hwnd(123456);
    let mut bytes = Vec::new();
    ipc::write_message(&mut bytes, &original);
    assert_eq!(
        ipc::parse_line(&format!(
            "\u{feff}{}\r\n",
            String::from_utf8(bytes.clone()).unwrap().trim_end()
        )),
        ipc::Input::Message(Box::new(original.clone()))
    );
    let wire: Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(wire["Hwnd"], 123456);
    let mut found = Vec::new();
    ipc::read_messages(std::io::Cursor::new(b"not json\n\nignored\n"), |input| {
        found.push(input);
        true
    });
    assert!(matches!(
        &found[..],
        [ipc::Input::Invalid(_), ipc::Input::Closed]
    ));
    let mut eof = Vec::new();
    ipc::read_messages(std::io::Cursor::new(bytes), |input| {
        eof.push(input);
        true
    });
    assert_eq!(
        eof,
        vec![ipc::Input::Message(Box::new(original)), ipc::Input::Closed]
    );
    assert!(matches!(
        mpv::MpvError::from_exit_code(Some(1)),
        mpv::MpvError::Plugin
    ));
    assert!(matches!(
        mpv::MpvError::from_exit_code(Some(2)),
        mpv::MpvError::File
    ));
    assert!(matches!(
        mpv::MpvError::from_exit_code(Some(3)),
        mpv::MpvError::File
    ));
}

#[test]
fn panic_reaches_the_core_as_an_error_console_message() {
    // The test runs itself again as the player that panics.
    const CHILD: &str = "LIVELY_TEST_PANIC_CHILD";
    if std::env::var_os(CHILD).is_some() {
        ipc::report_panics();
        panic!("forced by the test");
    }
    let output = std::process::Command::new(std::env::current_exe().unwrap())
        .args([
            "--exact",
            "panic_reaches_the_core_as_an_error_console_message",
            "--nocapture",
        ])
        .env(CHILD, "1")
        .output()
        .unwrap();
    assert!(!output.status.success());
    let text = String::from_utf8_lossy(&output.stdout);
    let report = text
        .lines()
        .filter_map(|line| line.find('{').map(|at| &line[at..]))
        .find_map(
            |line| match serde_json::from_str::<IpcMessage>(line).ok()? {
                IpcMessage::LivelyMessageConsole(m) => Some(m),
                _ => None,
            },
        )
        .unwrap_or_else(|| panic!("no report in {text}"));
    assert_eq!(report.category, lively_models::ConsoleMessageType::error);
    let message = report.message.unwrap();
    assert!(
        message.starts_with("Unhandled error:") && message.contains("forced by the test"),
        "{message}"
    );
}

/// `Plugins/Mpv/LivelyProperties.json`, the controls of every video, GIF and
/// picture wallpaper.
#[test]
fn shipped_media_controls_reach_both_players() {
    let controls: lively_models::LivelyProperties =
        serde_json::from_str(include_str!("fixtures/media-LivelyProperties.json")).unwrap();
    let commands = mpv::property_commands(&controls, Path::new("unused")).unwrap();
    let mut expected: Vec<_> = ["saturation", "hue", "brightness", "contrast", "gamma"]
        .into_iter()
        .map(|name| mpv::set_property(name, 0))
        .collect();
    expected.push(mpv::set_property("speed", 1.0));
    expected.extend(mpv::scaler(WallpaperScaler::uniformFill));
    expected.push(mpv::set_property("mute", false));
    assert_eq!(commands, expected);

    let mut actions = Vec::new();
    lively_common::properties::apply_properties(&controls, Path::new("unused"), |key, value| {
        actions.push(vlc::properties::action(key, &value).unwrap());
        Ok(())
    })
    .unwrap();
    use vlc::properties::Action;
    assert_eq!(
        actions,
        [
            Action::Saturation(1.0),
            Action::Hue(0.0),
            Action::Brightness(1.0),
            Action::Contrast(1.0),
            // Upstream's libVLC player has no gamma either.
            Action::Unknown("gamma".into()),
            Action::Speed(1.0),
            Action::Scaler(WallpaperScaler::uniformFill),
            Action::Mute(false),
        ]
    );
}
