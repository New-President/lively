use lively_common::{
    CommonPaths, archive, factories, file_util, links, localization, network::*, properties,
    storage::JsonStorage, window::*,
};
use lively_models::*;
use serde_json::{Value, json};
use std::{
    fs,
    io::{Read, Write},
    path::Path,
    sync::atomic::{AtomicBool, Ordering},
};
fn zip_bytes(entries: &[(&str, &[u8])]) -> Vec<u8> {
    let mut z = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    for (name, bytes) in entries {
        z.start_file(*name, zip::write::SimpleFileOptions::default())
            .unwrap();
        z.write_all(bytes).unwrap();
    }
    z.finish().unwrap().into_inner()
}
#[test]
// PARITY: FIRST-22 FIRST-24 (model/utility portion; consumers have separate integration tests).
fn storage_atomic_overwrite_bom_unknown_and_failure() {
    let tmp = tempfile::tempdir().unwrap();
    let file = tmp.path().join("Settings.json");
    fs::write(&file, b"\xef\xbb\xbf{\"STARTUP\":false,\"Future\":5}").unwrap();
    let data: SettingsModel = JsonStorage::load(&file).unwrap();
    assert!(!data.startup);
    JsonStorage::store(&file, &data).unwrap();
    let saved: Value = JsonStorage::load(&file).unwrap();
    assert_eq!(saved["Future"], 5);
    struct Broken;
    impl serde::Serialize for Broken {
        fn serialize<S: serde::Serializer>(&self, _: S) -> Result<S::Ok, S::Error> {
            Err(serde::ser::Error::custom(
                "intentional serialization failure",
            ))
        }
    }
    let before = fs::read(&file).unwrap();
    assert!(JsonStorage::store(&file, &Broken).is_err());
    assert_eq!(fs::read(&file).unwrap(), before);
    assert_eq!(fs::read_dir(tmp.path()).unwrap().count(), 1);
}
#[test]
fn zip_slip_preflight_rejects_windows_and_unix_paths() {
    for path in [
        "../outside",
        "dir/../../outside",
        "/absolute",
        "C:/outside",
        "C:relative",
        "..\\outside",
        "\\\\server\\share",
        "safe:stream",
        "NUL.txt",
        "COM1",
        "dir./bad",
        "dir /bad",
    ] {
        let tmp = tempfile::tempdir().unwrap();
        let bytes = zip_bytes(&[("valid.txt", b"valid"), (path, b"attack")]);
        let output = tmp.path().join("out");
        assert!(
            archive::extract_reader(std::io::Cursor::new(bytes), &output, false).is_err(),
            "{path}"
        );
        assert!(!output.exists(), "preflight wrote output for {path}");
    }
}
#[test]
fn zip_symlink_is_rejected() {
    let tmp = tempfile::tempdir().unwrap();
    let mut z = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    z.add_symlink(
        "link",
        "../escape",
        zip::write::SimpleFileOptions::default(),
    )
    .unwrap();
    let bytes = z.finish().unwrap().into_inner();
    assert!(archive::extract_reader(std::io::Cursor::new(bytes), tmp.path(), false).is_err());
}
#[test]
// PARITY: FIRST-02 FIRST-03 LIB-50 (model/utility portion; consumers have separate integration tests).
fn archive_roundtrip_and_numeric_bundles() {
    let tmp = tempfile::tempdir().unwrap();
    let source = tmp.path().join("source");
    fs::create_dir_all(source.join("nested")).unwrap();
    fs::write(source.join("LivelyInfo.json"), b"{}").unwrap();
    fs::write(source.join("nested/a.txt"), b"hello").unwrap();
    let zip = tmp.path().join("wallpaper.zip");
    archive::create_from_folders(&zip, std::slice::from_ref(&source)).unwrap();
    assert!(archive::is_wallpaper_package(&zip).unwrap());
    let dest = tmp.path().join("dest");
    archive::extract(&zip, &dest, true).unwrap();
    assert_eq!(fs::read(dest.join("nested/a.txt")).unwrap(), b"hello");
    let bundles = tmp.path().join("bundles");
    fs::create_dir(&bundles).unwrap();
    for n in [10, 1, 2] {
        let value = n.to_string();
        let marker = format!("bundle-{n}.txt");
        fs::write(
            bundles.join(format!("{n}.zip")),
            zip_bytes(&[("value.txt", value.as_bytes()), (&marker, value.as_bytes())]),
        )
        .unwrap();
    }
    let out = tmp.path().join("assets");
    assert_eq!(
        archive::extract_asset_bundle(0, &bundles, &out).unwrap(),
        10
    );
    assert_eq!(fs::read_to_string(out.join("value.txt")).unwrap(), "10");
    assert_eq!(fs::read_to_string(out.join("bundle-2.txt")).unwrap(), "2");
}
#[test]
// PARITY: WEB-04 LIB-13 LIB-31 (model/utility portion; consumers have separate integration tests).
fn link_and_web_parsing_cases() {
    // LIB-31: the links that become stream items.
    for (address, stream) in [
        ("https://www.youtube.com/watch?v=dQw4w9WgXcQ", true),
        ("https://youtu.be/dQw4w9WgXcQ", true),
        ("https://www.bilibili.com/video/BV1GJ411x7h7", true),
        ("https://bilibili.com/video/BV1GJ411x7h7", false),
        ("https://www.bilibili.com/anime", false),
        ("https://www.youtube.com/@channel", false),
        ("https://example.org/watch?v=dQw4w9WgXcQ", false),
    ] {
        assert_eq!(
            links::is_supported_video_stream(address),
            stream,
            "{address}"
        );
    }
    assert_eq!(
        links::sanitize_url("example.org/path").unwrap().as_str(),
        "https://example.org/path"
    );
    assert!(links::sanitize_url("").is_err());
    assert_eq!(
        links::last_segment_url("https://www.example.org/"),
        "example.org"
    );
    for u in [
        "https://www.youtube.com/watch?v=dQw4w9WgXcQ",
        "youtu.be/dQw4w9WgXcQ",
        "https://youtube.com/v/dQw4w9WgXcQ",
        "https://youtube.com/watch/dQw4w9WgXcQ",
        "https://youtube.com/?u=%2Fwatch%3Fv%3DdQw4w9WgXcQ",
    ] {
        assert_eq!(links::youtube_id(u).as_deref(), Some("dQw4w9WgXcQ"), "{u}")
    }
    for u in [
        "https://evil.youtube.com/watch?v=dQw4w9WgXcQ",
        "https://youtube.com.evil.org/watch?v=dQw4w9WgXcQ",
        "https://youtube.com/watch?v=short",
        "https://youtube.com/embed/dQw4w9WgXcQ",
    ] {
        assert!(links::youtube_id(u).is_none(), "{u}")
    }
    assert_eq!(
        links::shadertoy_id("https://shadertoy.com/view/abc123").as_deref(),
        Some("abc123")
    );
    assert!(links::shadertoy_id("https://evil.org/shadertoy.com/view/x").is_none());
    assert_eq!(links::content_type("").0, WebContentType::none);
    assert_eq!(
        links::content_type("https://example.org").0,
        WebContentType::generic
    );
    assert_eq!(
        links::stable_host_name(Path::new("C:/fixture/index.html")),
        links::stable_host_name(Path::new("C:/fixture/other.html"))
    );
    assert_eq!(links::stable_host_name(Path::new("C:/fixture/a")).len(), 16);
}
#[test]
// PARITY: PROP-14 PROP-15 PROP-16 JS-06 PROP-10 (model/utility portion; consumers have separate integration tests).
fn localization_keeps_user_values_and_property_order() {
    let mut props:LivelyProperties=serde_json::from_value(json!({"quality":{"type":"dropdown","value":1,"items":["Low","High"]},"caption":{"type":"textbox","value":"user text"},"label":{"type":"label","value":"old"}})).unwrap();
    let loc:LocalizationFile=serde_json::from_value(json!({"Languages":{"fr":{"quality":{"text":"Qualité","items":["Bas"]},"caption":{"value":"must not overwrite"},"label":{"value":"Nouveau"}}}})).unwrap();
    properties::localize_controls(&mut props, &loc, "fr-CA");
    let saved = serde_json::to_value(&props).unwrap();
    assert_eq!(saved["quality"]["items"], json!(["Bas", "High"]));
    assert_eq!(saved["quality"]["value"], 1);
    assert_eq!(saved["caption"]["value"], "user text");
    assert_eq!(saved["label"]["value"], "Nouveau");
    let tmp = tempfile::tempdir().unwrap();
    let mut calls = Vec::new();
    properties::apply_properties(&props, tmp.path(), |key, value| {
        calls.push((key.to_owned(), value));
        Ok(())
    })
    .unwrap();
    assert_eq!(
        calls,
        vec![
            ("quality".into(), json!(1)),
            ("caption".into(), json!("user text"))
        ]
    );
    assert_eq!(localization::LANGUAGES.len(), 47);
}
#[test]
// PARITY: LIB-04 LIB-05 (model/utility portion; consumers have separate integration tests).
fn library_factory_uses_injected_paths_and_relative_metadata() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    let paths = CommonPaths::new(root.join("app"), root.join("temp"));
    let factory = factories::WallpaperLibraryFactory { paths };
    let folder = root.join("wallpaper");
    fs::create_dir(&folder).unwrap();
    fs::write(folder.join("index.html"), b"<html/>").unwrap();
    fs::write(folder.join("thumb.jpg"), b"fixture").unwrap();
    let info = LivelyInfoModel {
        title: Some("  ".into()),
        file_name: Some("index.html".into()),
        thumbnail: Some("thumb.jpg".into()),
        ..Default::default()
    };
    JsonStorage::store(folder.join("LivelyInfo.json"), &info).unwrap();
    let model = factory.create_from_directory(&folder).unwrap();
    assert_eq!(model.title.as_deref(), Some("---"));
    assert_eq!(
        model.file_path.as_deref(),
        folder.join("index.html").to_str()
    );
    assert_eq!(
        model.image_path.as_deref(),
        folder.join("thumb.jpg").to_str()
    );
    assert!(model.lively_property_path.is_none());
    assert_eq!(
        file_util::file_type(Path::new("a.MP4")),
        WallpaperType::video
    );
    assert_eq!(file_util::safe_filename("a:b?c"), "a_b_c");
    assert_eq!(file_util::size_suffix(1024, 1), "1.0 KB");
    // LIB-04: a URL or stream item keeps its address and ignores the folder's
    // property file; a stream, being media, gets the default media properties.
    fs::write(folder.join("LivelyProperties.json"), b"{}").unwrap();
    let media = factory.paths.temp_video_dir.join("LivelyProperties.json");
    for (kind, properties) in [
        (WallpaperType::url, None),
        (WallpaperType::videostream, media.to_str()),
    ] {
        let info = LivelyInfoModel {
            kind,
            file_name: Some("https://example.org/a".into()),
            ..Default::default()
        };
        JsonStorage::store(folder.join("LivelyInfo.json"), &info).unwrap();
        let model = factory.create_from_directory(&folder).unwrap();
        assert_eq!(model.file_path.as_deref(), Some("https://example.org/a"));
        assert_eq!(model.lively_property_path.as_deref(), properties);
    }
}
fn serve(status: &str, body: &'static [u8]) -> (String, std::thread::JoinHandle<()>) {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}/file", listener.local_addr().unwrap());
    let status = status.to_owned();
    let thread = std::thread::spawn(move || {
        let (mut socket, _) = listener.accept().unwrap();
        let mut request = [0; 4096];
        let _ = socket.read(&mut request).unwrap();
        write!(
            socket,
            "HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
            body.len()
        )
        .unwrap();
        let _ = socket.write_all(body);
    });
    (url, thread)
}
#[test]
// PARITY: UPD-09 (model/utility portion; consumers have separate integration tests).
fn downloads_success_http_error_and_cancellation() {
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("file");
    let service = HttpDownloadService::default();
    let cancel = AtomicBool::new(false);
    let (url, server) = serve("200 OK", b"downloaded");
    let mut progress = Vec::new();
    service
        .download_file(&url, &path, &cancel, |a, b| progress.push((a, b)))
        .unwrap();
    server.join().unwrap();
    assert_eq!(fs::read(&path).unwrap(), b"downloaded");
    assert_eq!(progress.last(), Some(&(10, Some(10))));
    let (url, server) = serve("500 Failed", b"failure");
    assert!(
        service
            .download_file(&url, &path, &cancel, |_, _| {})
            .is_err()
    );
    server.join().unwrap();
    assert_eq!(fs::read(&path).unwrap(), b"downloaded");
    let (url, server) = serve("200 OK", b"new content");
    assert!(
        service
            .download_file(&url, &path, &cancel, |_, _| cancel
                .store(true, Ordering::Relaxed))
            .is_err()
    );
    server.join().unwrap();
    assert_eq!(fs::read(&path).unwrap(), b"downloaded");
    assert_eq!(fs::read_dir(tmp.path()).unwrap().count(), 1);
}
#[test]
// PARITY: UPD-04 (model/utility portion; consumers have separate integration tests).
fn updater_release_comparison_and_retry_deadline() {
    let mut updater =
        GithubUpdaterService::new(HttpDownloadService::default(), Version([2, 2, 1, 0]), "x64");
    let release = Release {
        tag_name: "v2.2.2.0".into(),
        body: Some("fixes".into()),
        assets: vec![ReleaseAsset {
            name: "lively_setup_x86_full_v2220.exe".into(),
            browser_download_url: "https://example.org/setup.exe".into(),
            ..Default::default()
        }],
        ..Default::default()
    };
    assert_eq!(
        updater.accept_release(release).unwrap(),
        AppUpdateStatus::available
    );
    assert_eq!(updater.last_check_version, Version([2, 2, 2, 0]));
    assert!(
        updater
            .last_check_file_name
            .as_ref()
            .unwrap()
            .contains("x86")
    );
    updater.start();
    let now = std::time::SystemTime::now();
    updater.last_check_time = Some(now);
    assert!(!updater.check_due(now));
    assert!(updater.check_due(now + std::time::Duration::from_secs(12 * 3600)));
    updater.stop();
    assert!(!updater.check_due(now + std::time::Duration::from_secs(24 * 3600)));
}
#[test]
// PARITY: INP-06 INP-07 PAUSE-21 (model/utility portion; consumers have separate integration tests).
fn input_signed_coordinates_and_exclusions() {
    assert_eq!(mouse_lparam(-1, -2) as u32, 0xfffeffff);
    assert_eq!(
        mouse_local(-1900, 10, Rectangle::new(-1920, 0, 1920, 1080)),
        (20, 10)
    );
    // Scan code in bits 16-23, extended bit 24; release also sets bits 30 and 31.
    assert_eq!(keyboard_lparam(30, true) as u32, 0x011e0001);
    assert_eq!(keyboard_lparam(30, false) as u32, 0xc11e0001);
    assert!(is_excluded_desktop_class("workerw"));
    assert!(!is_excluded_desktop_class("ordinary"));
}
#[cfg(windows)]
#[test]
// PARITY: GAL-05 (model/utility portion; consumers have separate integration tests).
fn dpapi_roundtrip_and_dotnet_base64_container() {
    use lively_common::platform::encrypt;
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("Tokens.dat");
    let value = json!({"access_token":"synthetic-token","null":null});
    encrypt::store(&path, &value).unwrap();
    let container: Value = JsonStorage::load(&path).unwrap();
    assert!(container.is_string());
    let decoded: Value = encrypt::load(&path).unwrap();
    assert_eq!(decoded, value);
    assert!(encrypt::unprotect(b"not a DPAPI blob").is_err());
}
#[test]
fn rolling_logs_flush_and_remain_in_temp_root() {
    let tmp = tempfile::tempdir().unwrap();
    let (dispatch, guard) =
        lively_common::logging::rolling_dispatch(tmp.path(), "fixture").unwrap();
    tracing::dispatcher::with_default(&dispatch, || tracing::info!("fixture log entry"));
    drop(dispatch);
    drop(guard);
    let files = file_util::files(tmp.path(), false).unwrap();
    assert_eq!(files.len(), 1);
    assert!(
        fs::read_to_string(&files[0])
            .unwrap()
            .contains("fixture log entry")
    );
}
#[cfg(windows)]
#[test]
// PARITY: GAL-05 (model/utility portion; consumers have separate integration tests).
fn dpapi_interoperates_with_dotnet_protected_data() {
    use lively_common::platform::encrypt;
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("rust.dat");
    let value = json!({"token":"fixture"});
    encrypt::store(&path, &value).unwrap();
    let script = r#"Add-Type -AssemblyName System.Security
$root = $env:LIVELY_DPAPI_FIXTURE_ROOT
$entropy = [Text.Encoding]::UTF8.GetBytes('LIVELY:DESKTOPWALLPAPERSYSTEM')
$encoded = Get-Content -LiteralPath (Join-Path $root 'rust.dat') -Raw | ConvertFrom-Json
$plain = [Security.Cryptography.ProtectedData]::Unprotect([Convert]::FromBase64String($encoded), $entropy, [Security.Cryptography.DataProtectionScope]::CurrentUser)
[IO.File]::WriteAllBytes((Join-Path $root 'decoded.json'), $plain)
$data = [Text.Encoding]::UTF8.GetBytes('{"token":"dotnet-fixture"}')
$blob = [Security.Cryptography.ProtectedData]::Protect($data, $entropy, [Security.Cryptography.DataProtectionScope]::CurrentUser)
[IO.File]::WriteAllText((Join-Path $root 'dotnet.dat'), ('"' + [Convert]::ToBase64String($blob) + '"'))
"#;
    let output = std::process::Command::new("powershell.exe")
        .args(["-NoProfile", "-NonInteractive", "-Command", script])
        .env("LIVELY_DPAPI_FIXTURE_ROOT", tmp.path())
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let decoded: Value = JsonStorage::load(tmp.path().join("decoded.json")).unwrap();
    assert_eq!(decoded, value);
    let decoded: Value = encrypt::load(&tmp.path().join("dotnet.dat")).unwrap();
    assert_eq!(decoded, json!({"token":"dotnet-fixture"}));
}

#[cfg(windows)]
#[test]
fn checksum_sha256_known_vector() {
    let tmp = tempfile::tempdir().unwrap();
    let file = tmp.path().join("abc");
    fs::write(&file, b"abc").unwrap();
    assert_eq!(
        file_util::checksum_sha256(&file).unwrap(),
        "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
    );
}

#[cfg(windows)]
#[test]
#[ignore = "requires an interactive Explorer desktop; never changes the user's desktop"]
// PARITY: DESK-02 PAUSE-20 (model/utility portion; consumers have separate integration tests).
fn interactive_window_discovery() {
    let mut coverage = lively_common::platform::WindowCoverage::default();
    coverage.refresh().unwrap();
    assert!(coverage.snapshots.len() <= coverage.handles.len());
    assert!(lively_common::platform::desktop::desktop_shell_view().is_ok());
}

// PARITY: FIRST-23 RPC-01 (every injected app-data path and the named pipe constant).
#[test]
fn upstream_paths_are_exact() {
    let root = Path::new("fixture-root");
    let paths = CommonPaths::new(root, "fixture-temp");
    for (actual, relative) in [
        (&paths.log_dir, "logs"),
        (&paths.log_dir_ui, "UI"),
        (&paths.temp_dir, "temp"),
        (&paths.temp_cef_dir, "Cef"),
        (&paths.temp_webview2_dir, "WebView2"),
        (&paths.temp_video_dir, "Mpv"),
        (&paths.app_rules_path, "AppRules.json"),
        (&paths.wallpaper_layout_path, "WallpaperLayout.json"),
        (&paths.screensaver_layout_path, "ScreenSaverLayout.json"),
        (&paths.user_settings_path, "Settings.json"),
        (
            &paths.music_app_exclusion_rules_path,
            "MusicAppExclusionRules.json",
        ),
        (&paths.weather_settings_path, "WeatherSettings.json"),
        (&paths.theme_dir, "Themes"),
        (&paths.tokens_path, "Tokens.dat"),
        (&paths.screenshot_dir, "Screenshots"),
        (&paths.ml_dir, "ML"),
        (&paths.midas_dir, "ML/Midas"),
    ] {
        assert_eq!(actual, &root.join(relative));
    }
    assert_eq!(
        paths.theme_cache_dir,
        Path::new("fixture-temp").join("Lively Wallpaper/themes")
    );
    assert_eq!(
        paths.cef_root_cache_dir,
        Path::new("fixture-temp").join("Lively Wallpaper/CEF")
    );
    assert_eq!(
        lively_common::constants::grpc_pipe_name("fixture"),
        "Grpc_LIVELY:DESKTOPWALLPAPERSYSTEMfixture"
    );
}
// PARITY: TYPE-02 TYPE-03 TYPE-04 LIB-10 LIB-11.
#[test]
fn all_upstream_file_extensions() {
    for (extensions, kind) in [
        (
            "wmv avi flv m4v mkv mov mp4 mp4v mpeg4 mpg webm ogm ogv ogx",
            WallpaperType::video,
        ),
        (
            "jpg jpeg png bmp tif tiff webp jfif",
            WallpaperType::picture,
        ),
        ("gif", WallpaperType::gif),
        ("html", WallpaperType::web),
        ("exe", WallpaperType::app),
    ] {
        for extension in extensions.split_whitespace() {
            for extension in [extension.to_owned(), extension.to_uppercase()] {
                assert_eq!(
                    file_util::file_type(Path::new(&format!("fixture.{extension}"))),
                    kind
                );
            }
        }
    }
    assert_eq!(
        file_util::file_type(Path::new("unknown.xyz")),
        WallpaperType(-1)
    );
}
// PARITY: PLAY-11 LIB-03 LIB-04 LIB-05 LIB-06 LIB-02.
#[test]
fn library_path_modes_and_default_media_properties() {
    let tmp = tempfile::tempdir().unwrap();
    let paths = CommonPaths::new(tmp.path().join("app"), tmp.path().join("temp"));
    let default_properties = paths.temp_video_dir.join("LivelyProperties.json");
    let factory = factories::WallpaperLibraryFactory { paths };
    let folder = tmp.path().join("library");
    fs::create_dir(&folder).unwrap();
    assert!(factory.get_metadata(&folder).is_err());
    fs::write(folder.join("LivelyInfo.json"), b"").unwrap();
    assert!(factory.get_metadata(&folder).is_err());
    let mut info = LivelyInfoModel {
        kind: WallpaperType::video,
        file_name: Some("movie.mp4".into()),
        id: Some("gallery-id".into()),
        ..Default::default()
    };
    JsonStorage::store(folder.join("LivelyInfo.json"), &info).unwrap();
    let model = factory.create_from_directory(&folder).unwrap();
    assert_eq!(
        model.lively_property_path.as_deref(),
        default_properties.to_str()
    );
    assert!(model.is_subscribed);
    assert!(model.image_path.is_none());
    let external = tmp.path().join("external");
    fs::create_dir(&external).unwrap();
    fs::write(external.join("LivelyProperties.json"), b"{}").unwrap();
    fs::write(folder.join("preview.gif"), b"preview").unwrap();
    fs::write(folder.join("thumb.jpg"), b"thumbnail").unwrap();
    info.kind = WallpaperType::web;
    info.is_absolute_path = true;
    info.file_name = Some(external.join("index.html").to_string_lossy().into_owned());
    info.preview = Some(r"C:\old\preview.gif".into());
    info.thumbnail = Some("thumb.jpg".into());
    JsonStorage::store(folder.join("LivelyInfo.json"), &info).unwrap();
    let model = factory.create_from_directory(&folder).unwrap();
    assert_eq!(model.file_path, info.file_name);
    assert_eq!(
        model.preview_clip_path.as_deref(),
        folder.join("preview.gif").to_str()
    );
    assert_eq!(model.image_path, model.preview_clip_path);
    assert_eq!(
        model.lively_property_path.as_deref(),
        external.join("LivelyProperties.json").to_str()
    );
    info.kind = WallpaperType::url;
    info.is_absolute_path = false;
    info.file_name = Some("https://example.org/wallpaper".into());
    JsonStorage::store(folder.join("LivelyInfo.json"), &info).unwrap();
    let model = factory.create_from_directory(&folder).unwrap();
    assert_eq!(model.file_path, info.file_name);
    assert!(model.lively_property_path.is_none());
}
// PARITY: APPR-04.
#[test]
fn application_rules_use_executable_basename() {
    let rule = factories::ApplicationsRulesFactory::pause_rule(
        Path::new(r"C:\Games\My Game.exe"),
        AppRules::pause,
    );
    assert_eq!(rule.app_name.as_deref(), Some("My Game"));
    assert_eq!(rule.rule, AppRules::pause);
    let rule = factories::ApplicationsRulesFactory::music_exclusion_rule(Path::new(
        r"C:\Music\Player.exe",
    ));
    assert_eq!(rule.app_name.as_deref(), Some("Player"));
    assert_eq!(rule.app_path.as_deref(), Some(r"C:\Music\Player.exe"));
}
// PARITY: JS-03 JS-06 (listener payload generation).
#[test]
fn folder_dropdown_resolves_only_existing_relative_files() {
    let tmp = tempfile::tempdir().unwrap();
    fs::create_dir(tmp.path().join("images")).unwrap();
    fs::write(tmp.path().join("images/pic.jpg"), b"image").unwrap();
    let controls:LivelyProperties=serde_json::from_value(json!({"image":{"type":"folderDropdown","folder":"images","value":"pic.jpg"},"missing":{"type":"folderDropdown","folder":"images","value":"missing.jpg"},"none":{"type":"folderDropdown","folder":"images","value":null},"button":{"type":"button"},"label":{"type":"label"}})).unwrap();
    let mut values = Vec::new();
    properties::apply_properties(&controls, tmp.path(), |name, value| {
        values.push((name.to_owned(), value));
        Ok(())
    })
    .unwrap();
    assert_eq!(
        values,
        vec![
            (
                "image".into(),
                json!(Path::new("images").join("pic.jpg").to_string_lossy())
            ),
            ("missing".into(), Value::Null),
            ("none".into(), Value::Null)
        ]
    );
}
// PARITY: WEB-32 UI-52 (archive utility; the UI selects the export filename).
#[test]
fn exported_logs_include_web_host_log() {
    let tmp = tempfile::tempdir().unwrap();
    let paths = CommonPaths::new(tmp.path().join("app"), tmp.path().join("temp"));
    fs::create_dir_all(&paths.temp_cef_dir).unwrap();
    fs::write(paths.temp_cef_dir.join("logfile.txt"), b"CEF fixture").unwrap();
    JsonStorage::store(&paths.user_settings_path, &json!({"fixture":true})).unwrap();
    let destination = tmp.path().join("logs.zip");
    lively_common::logging::extract_log_files(&paths, &destination).unwrap();
    let mut zip = zip::ZipArchive::new(fs::File::open(destination).unwrap()).unwrap();
    assert!(zip.by_name("Cef/logfile.txt").is_ok());
    assert!(zip.by_name("Settings.json").is_ok());
}
#[cfg(windows)]
// PARITY: LIB-34 (JPEG encoding; Shell provider integration is environment-dependent).
#[test]
fn thumbnails_save_jpeg_with_requested_dimensions() {
    use lively_common::platform::thumbnail::Thumbnail;
    let tmp = tempfile::tempdir().unwrap();
    let thumbnail = Thumbnail {
        width: 512,
        height: 512,
        bgra: [10, 20, 30, 255].repeat(512 * 512),
    };
    let path = tmp.path().join("thumbnail.jpg");
    thumbnail.save_jpeg(&path).unwrap();
    let jpeg = fs::read(path).unwrap();
    assert_eq!(&jpeg[..2], b"\xff\xd8");
    let marker = jpeg.windows(2).position(|w| w == b"\xff\xc0").unwrap();
    assert_eq!(
        u16::from_be_bytes([jpeg[marker + 5], jpeg[marker + 6]]),
        512
    );
    assert_eq!(
        u16::from_be_bytes([jpeg[marker + 7], jpeg[marker + 8]]),
        512
    );
}

// PARITY: THEME-04.
#[test]
fn windows_theme_preference_defaults() {
    assert_eq!(
        lively_common::theme::from_registry(Ok(None)),
        AppTheme::Light
    );
    assert_eq!(
        lively_common::theme::from_registry(Ok(Some(1))),
        AppTheme::Light
    );
    assert_eq!(
        lively_common::theme::from_registry(Ok(Some(0))),
        AppTheme::Dark
    );
    assert_eq!(lively_common::theme::from_registry(Err(())), AppTheme::Dark);
}
// PARITY: PROP-14 PROP-15 PROP-16 PROP-17 LIB-07 (exact, neutral and absent translations).
#[test]
fn localization_fallback_and_corrupt_files() {
    let tmp = tempfile::tempdir().unwrap();
    let loc:LocalizationFile=serde_json::from_value(json!({"Languages":{"zh":{"label":{"value":"base","text":"  ","help":null}},"zh-CN":{"label":{"value":"exact"}}}})).unwrap();
    let mut controls:LivelyProperties=serde_json::from_value(json!({"label":{"type":"label","value":"original","text":"original text","help":"original help"}})).unwrap();
    properties::localize_controls(&mut controls, &loc, "zh-CN");
    assert_eq!(
        serde_json::to_value(&controls).unwrap()["label"]["value"],
        "exact"
    );
    properties::localize_controls(&mut controls, &loc, "zh-TW");
    let saved = serde_json::to_value(&controls).unwrap();
    assert_eq!(saved["label"]["value"], "base");
    assert_eq!(saved["label"]["text"], "original text");
    assert_eq!(saved["label"]["help"], "original help");
    let before = controls.clone();
    properties::localize_controls(&mut controls, &loc, "xx-XX");
    assert_eq!(controls, before);
    let missing = tmp.path().join("missing.json");
    properties::localize_controls_from_file(&mut controls, &missing, "zh");
    fs::write(&missing, b"{").unwrap();
    properties::localize_controls_from_file(&mut controls, &missing, "zh");
    assert_eq!(controls, before);
    let info: LivelyInfoLocalizationFile = serde_json::from_value(
        json!({"Languages":{"zh":{"Title":"base title"},"zh-CN":{"Title":"exact title"}}}),
    )
    .unwrap();
    assert_eq!(
        localization::localized_info(&info, "zh-CN")
            .unwrap()
            .title
            .as_deref(),
        Some("exact title")
    );
    assert_eq!(
        localization::localized_info(&info, "zh-TW")
            .unwrap()
            .title
            .as_deref(),
        Some("base title")
    );
    assert!(localization::localized_info(&info, "xx").is_none());
}
#[cfg(windows)]
// PARITY: PKG-04 (unpackaged process path resolution).
#[test]
fn unpackaged_paths_keep_their_spelling() {
    use lively_common::platform::system;
    assert!(system::package_full_name().unwrap().is_none());
    let tmp = tempfile::tempdir().unwrap();
    let file = tmp.path().join("fixture");
    fs::write(&file, b"fixture").unwrap();
    assert_eq!(system::validate_and_resolve_path(&file).unwrap(), file);
    assert!(system::validate_and_resolve_path(&tmp.path().join("absent")).is_err());
}
// PARITY: PAUSE-17 PAUSE-21.
#[test]
fn single_window_coverage_and_exclusion_list() {
    let screen = Rectangle::new(0, 0, 1000, 1000);
    assert!(is_display_covered_by_any_window(
        &[WindowSnapshot {
            bounds: Rectangle::new(0, 0, 950, 1000),
            maximized: false
        }],
        screen,
        0.95
    ));
    assert!(!is_display_covered_by_any_window(
        &[WindowSnapshot {
            bounds: Rectangle::new(0, 0, 949, 1000),
            maximized: false
        }],
        screen,
        0.95
    ));
    assert!(is_display_covered_by_any_window(
        &[WindowSnapshot {
            bounds: Rectangle::default(),
            maximized: true
        }],
        screen,
        0.95
    ));
    let expected = [
        "WorkerW",
        "Progman",
        "Windows.UI.Core.CoreWindow",
        "MultitaskingViewFrame",
        "XamlExplorerHostIslandWindow",
        "WindowsDashboard",
        "Shell_TrayWnd",
        "Shell_SecondaryTrayWnd",
        "NotifyIconOverflowWindow",
        "RainmeterMeterWindow",
        "_cls_desk_",
    ];
    assert_eq!(DESKTOP_CLASS_EXCLUSIONS, expected);
    for class in expected {
        assert!(is_excluded_desktop_class(&class.to_uppercase()));
    }
}

// PARITY: PAUSE-20 (the same pure predicate used by Win32 enumeration).
#[test]
fn visible_window_filter() {
    let valid = WindowAttributes {
        visible: true,
        titled: true,
        top_level: true,
        has_rectangle: true,
        ..Default::default()
    };
    assert!(is_visible_window(valid));
    for candidate in [
        WindowAttributes {
            visible: false,
            ..valid
        },
        WindowAttributes {
            titled: false,
            ..valid
        },
        WindowAttributes {
            top_level: false,
            ..valid
        },
        WindowAttributes {
            has_rectangle: false,
            ..valid
        },
        WindowAttributes {
            cloaked: true,
            ..valid
        },
        WindowAttributes {
            layered: true,
            ..valid
        },
        WindowAttributes {
            transparent: true,
            ..valid
        },
        WindowAttributes {
            minimized: true,
            ..valid
        },
        WindowAttributes {
            tool_window: true,
            ..valid
        },
        WindowAttributes {
            no_activate: true,
            ..valid
        },
    ] {
        assert!(!is_visible_window(candidate), "{candidate:?}");
    }
    assert!(is_visible_window(WindowAttributes {
        no_activate: true,
        app_window: true,
        ..valid
    }));
}

// PARITY: LIB-37 (all copy strategies and atomic metadata update).
#[test]
fn converting_absolute_packages_copies_media_projects_and_keeps_urls() {
    let tmp = tempfile::tempdir().unwrap();
    let factory = factories::WallpaperLibraryFactory {
        paths: CommonPaths::new(tmp.path().join("app"), tmp.path().join("temp")),
    };
    let source = tmp.path().join("source");
    fs::create_dir_all(source.join("nested")).unwrap();
    fs::write(source.join("movie.mp4"), b"video").unwrap();
    fs::write(source.join("index.html"), b"html").unwrap();
    fs::write(source.join("nested/asset"), b"asset").unwrap();
    for (name, kind, main) in [
        ("media", WallpaperType::video, "movie.mp4"),
        ("project", WallpaperType::web, "index.html"),
    ] {
        let destination = tmp.path().join(name);
        fs::create_dir(&destination).unwrap();
        let mut info = LivelyInfoModel {
            kind,
            file_name: Some(source.join(main).to_string_lossy().into_owned()),
            is_absolute_path: true,
            ..Default::default()
        };
        info.extra.insert("Future".into(), json!(true));
        factory
            .convert_absolute_to_relative(&mut info, &destination)
            .unwrap();
        assert!(!info.is_absolute_path);
        assert_eq!(info.file_name.as_deref(), Some(main));
        assert!(destination.join(main).is_file());
        if kind == WallpaperType::web {
            assert_eq!(
                fs::read(destination.join("nested/asset")).unwrap(),
                b"asset"
            );
        }
        let saved: LivelyInfoModel =
            JsonStorage::load(destination.join("LivelyInfo.json")).unwrap();
        assert_eq!(saved, info);
        assert_eq!(saved.extra["Future"], true);
    }
    let destination = tmp.path().join("online");
    let mut info = LivelyInfoModel {
        kind: WallpaperType::url,
        file_name: Some("https://example.org".into()),
        is_absolute_path: true,
        ..Default::default()
    };
    factory
        .convert_absolute_to_relative(&mut info, &destination)
        .unwrap();
    assert!(!info.is_absolute_path);
    assert_eq!(info.file_name.as_deref(), Some("https://example.org"));
    assert_eq!(fs::read_dir(destination).unwrap().count(), 1);
}
// PARITY: PROP-36 (the repository's default media property asset; no installed user data).
#[test]
fn shipped_media_controls_match_upstream_defaults() {
    let properties: LivelyProperties = lively_models::from_slice(include_bytes!(
        "../../../src/Lively/Lively/Assets/Plugins/Mpv/LivelyProperties.json"
    ))
    .unwrap();
    let saved = serde_json::to_value(properties).unwrap();
    for name in ["saturation", "hue", "brightness", "contrast", "gamma"] {
        assert_eq!(saved[name]["min"], -100.);
        assert_eq!(saved[name]["max"], 100.);
        assert_eq!(saved[name]["value"], 0.);
    }
    assert_eq!(saved["speed"]["min"], 0.25);
    assert_eq!(saved["speed"]["max"], 5.);
    assert_eq!(saved["speed"]["value"], 1.);
    assert_eq!(saved["speed"]["step"], 0.01);
    assert_eq!(saved["scaler"]["value"], 3);
    assert_eq!(saved["mute"]["value"], false);
    // PROP-36: exactly these eight, in this order.
    assert_eq!(
        saved.as_object().unwrap().keys().collect::<Vec<_>>(),
        [
            "saturation",
            "hue",
            "brightness",
            "contrast",
            "gamma",
            "speed",
            "scaler",
            "mute"
        ]
    );
    assert_eq!(
        saved["scaler"]["items"],
        json!(["None", "Fill", "Uniform", "Uniform Fill"])
    );
}

// PARITY: WEB-02 (the exact upstream SHA-1 directory-host contract).
#[cfg(windows)]
#[test]
fn stable_host_name_has_fixed_upstream_hash() {
    assert_eq!(
        links::stable_host_name(Path::new(r"C:\fixture\index.html")),
        "23ee994ce04a4003"
    );
}

// PARITY: INP-08. The numbers are upstream's WallpaperType order.
#[test]
fn device_input_is_allowed_per_wallpaper_type() {
    let allowed: Vec<i32> = (0..12)
        .filter(|n| {
            lively_common::factories::is_device_input_allowed(lively_models::WallpaperType(*n))
        })
        .collect();
    // All but video (7), gif (8), videostream (10) and picture (11).
    assert_eq!(allowed, [0, 1, 2, 3, 4, 5, 6, 9]);
}

fn library(tmp: &Path) -> factories::WallpaperLibraryFactory {
    factories::WallpaperLibraryFactory {
        paths: CommonPaths::new(tmp.join("app"), tmp.join("temp")),
    }
}
fn zip_names(path: &Path) -> Vec<String> {
    let zip = zip::ZipArchive::new(fs::File::open(path).unwrap()).unwrap();
    let mut names: Vec<String> = zip.file_names().map(str::to_owned).collect();
    names.sort();
    names
}
// PARITY: LIB-02.
#[test]
fn metadata_errors_say_missing_or_corrupt() {
    let tmp = tempfile::tempdir().unwrap();
    let factory = library(tmp.path());
    let message = |folder: &Path| factory.get_metadata(folder).unwrap_err().to_string();
    assert!(message(tmp.path()).contains("LivelyInfo.json not found"));
    for content in ["", "null", "{\"Title\":"] {
        fs::write(tmp.path().join("LivelyInfo.json"), content).unwrap();
        assert!(
            message(tmp.path()).contains("Corrupted wallpaper metadata"),
            "{content:?}: {}",
            message(tmp.path())
        );
    }
}
// PARITY: LIB-05 LIB-06.
#[test]
fn tile_shows_the_preview_else_the_thumbnail_and_flags_subscriptions() {
    for (preview, thumbnail) in [(false, false), (false, true), (true, false), (true, true)] {
        let tmp = tempfile::tempdir().unwrap();
        let folder = tmp.path().join("item");
        fs::create_dir(&folder).unwrap();
        if preview {
            fs::write(folder.join("preview.gif"), b"p").unwrap();
        }
        if thumbnail {
            fs::write(folder.join("thumb.jpg"), b"t").unwrap();
        }
        let info = LivelyInfoModel {
            file_name: Some("index.html".into()),
            preview: Some("preview.gif".into()),
            thumbnail: Some("thumb.jpg".into()),
            id: Some(String::new()),
            ..Default::default()
        };
        JsonStorage::store(folder.join("LivelyInfo.json"), &info).unwrap();
        let model = library(tmp.path()).create_from_directory(&folder).unwrap();
        let path = |name: &str| folder.join(name).to_string_lossy().into_owned();
        assert_eq!(
            model.preview_clip_path,
            preview.then(|| path("preview.gif"))
        );
        assert_eq!(model.thumbnail_path, thumbnail.then(|| path("thumb.jpg")));
        let tile = if preview {
            Some(path("preview.gif"))
        } else {
            thumbnail.then(|| path("thumb.jpg"))
        };
        assert_eq!(model.image_path, tile);
        assert!(!model.is_subscribed, "an empty Id is not a subscription");
    }
}
// PARITY: LIB-18.
#[test]
fn truncated_package_is_refused_without_output() {
    let tmp = tempfile::tempdir().unwrap();
    let bytes = zip_bytes(&[("LivelyInfo.json", b"{}"), ("a.txt", &[7; 4000])]);
    let good = tmp.path().join("good.zip");
    let cut = tmp.path().join("cut.zip");
    fs::write(&good, &bytes).unwrap();
    fs::write(&cut, &bytes[..bytes.len() / 2]).unwrap();
    archive::extract(&good, &tmp.path().join("good"), true).unwrap();
    assert!(tmp.path().join("good/a.txt").is_file());
    assert!(archive::extract(&cut, &tmp.path().join("cut"), true).is_err());
    assert!(!tmp.path().join("cut").exists());
}
// PARITY: LIB-50 LIB-51 LIB-52.
#[test]
fn export_packages_each_kind_of_item_and_imports_again() {
    let tmp = tempfile::tempdir().unwrap();
    let factory = library(tmp.path());
    let folder = |name: &str| {
        let path = tmp.path().join(name);
        fs::create_dir_all(&path).unwrap();
        path
    };
    let item = |name: &str, info: LivelyInfoModel| {
        let path = folder(name);
        JsonStorage::store(path.join("LivelyInfo.json"), &info).unwrap();
        fs::write(path.join("thumb.jpg"), b"thumbnail").unwrap();
        factory.create_from_directory(&path).unwrap()
    };
    let import = |zip: &Path, name: &str| {
        let path = tmp.path().join(name);
        archive::extract(zip, &path, true).unwrap();
        factory.create_from_directory(&path).unwrap()
    };
    let info = |kind, file: &str, absolute: bool| LivelyInfoModel {
        kind,
        file_name: Some(file.into()),
        is_absolute_path: absolute,
        thumbnail: Some("thumb.jpg".into()),
        preview: Some(r"C:\gone\preview.gif".into()),
        title: Some("title".into()),
        ..Default::default()
    };

    // An installed item is its whole folder, and `.zip` is added.
    let installed = folder("installed/web");
    fs::create_dir_all(installed.join("js")).unwrap();
    fs::write(installed.join("js/a.js"), b"a").unwrap();
    fs::write(installed.join("index.html"), b"<html>").unwrap();
    let model = item(
        "installed/web",
        info(WallpaperType::web, "index.html", false),
    );
    let zip = factory
        .export(&model, &tmp.path().join("parallax.js"))
        .unwrap();
    assert_eq!(zip, tmp.path().join("parallax.js.zip"));
    assert_eq!(
        zip_names(&zip),
        ["LivelyInfo.json", "index.html", "js/a.js", "thumb.jpg"]
    );
    assert!(
        import(&zip, "in-web")
            .file_path
            .unwrap()
            .ends_with("index.html")
    );

    // A link carries metadata and pictures only.
    let model = item(
        "url",
        info(WallpaperType::url, "https://example.org/", false),
    );
    fs::write(tmp.path().join("url/unrelated.bin"), b"no").unwrap();
    let zip = factory.export(&model, &tmp.path().join("url.zip")).unwrap();
    assert_eq!(zip_names(&zip), ["LivelyInfo.json", "thumb.jpg"]);
    let back = import(&zip, "in-url");
    assert_eq!(back.file_path.as_deref(), Some("https://example.org/"));
    assert!(back.thumbnail_path.is_some());

    // An external media file is packed alone, with relative metadata.
    let external = folder("external");
    fs::write(external.join("movie.mp4"), b"movie").unwrap();
    fs::write(external.join("private.txt"), b"no").unwrap();
    let movie = external.join("movie.mp4").to_string_lossy().into_owned();
    let model = item("media", info(WallpaperType::video, &movie, true));
    let zip = factory
        .export(&model, &tmp.path().join("media.zip"))
        .unwrap();
    assert_eq!(
        zip_names(&zip),
        ["LivelyInfo.json", "movie.mp4", "thumb.jpg"]
    );
    let back = import(&zip, "in-media").lively_info.unwrap();
    assert!(!back.is_absolute_path);
    assert_eq!(back.file_name.as_deref(), Some("movie.mp4"));
    assert_eq!(back.preview, None);

    // An external project is packed with its whole folder.
    let project = folder("project");
    fs::create_dir_all(project.join("data")).unwrap();
    fs::write(project.join("data/x"), b"x").unwrap();
    fs::write(project.join("game.exe"), b"exe").unwrap();
    let exe = project.join("game.exe").to_string_lossy().into_owned();
    let model = item("app", info(WallpaperType::app, &exe, true));
    let zip = factory.export(&model, &tmp.path().join("app.zip")).unwrap();
    assert_eq!(
        zip_names(&zip),
        ["LivelyInfo.json", "data/x", "game.exe", "thumb.jpg"]
    );
    assert!(
        import(&zip, "in-app")
            .file_path
            .unwrap()
            .ends_with("game.exe")
    );
}
// PARITY: LIB-32 LIB-34.
#[cfg(windows)]
#[test]
fn media_package_has_a_shell_thumbnail_and_a_copy_of_the_file() {
    use lively_common::platform::thumbnail::Thumbnail;
    let tmp = tempfile::tempdir().unwrap();
    let source = tmp.path().join("photo.bmp");
    Thumbnail {
        width: 1024,
        height: 768,
        bgra: [10, 20, 200, 255].repeat(1024 * 768),
    }
    .save_bmp(&source)
    .unwrap();
    let destination = tmp.path().join("item");
    let info = library(tmp.path())
        .create_media_wallpaper_package(&source, &destination, true)
        .unwrap();
    assert_eq!(info.kind, WallpaperType::picture);
    assert_eq!(info.title.as_deref(), Some("photo"));
    assert!(!info.is_absolute_path);
    assert_eq!(info.file_name.as_deref(), Some("photo.bmp"));
    assert!(destination.join("photo.bmp").is_file() && source.is_file());
    let thumbnail = info.thumbnail.unwrap();
    assert!(thumbnail.ends_with(".jpg"), "{thumbnail}");
    let jpeg = fs::read(destination.join(thumbnail)).unwrap();
    let marker = jpeg.windows(2).position(|w| w == b"\xff\xc0").unwrap();
    let side = |at: usize| u16::from_be_bytes([jpeg[marker + at], jpeg[marker + at + 1]]);
    // Fitted into 512x512: (height, width).
    assert_eq!((side(5), side(7)), (384, 512));
}
// PARITY: LIB-03 (an absolute-path item keeps its stored file path; preview and thumbnail are
// found by file name inside the item folder, whatever directory the metadata recorded).
#[test]
fn lib03_absolute_path_thumbnail_is_taken_by_name_from_the_item_folder() {
    let tmp = tempfile::tempdir().unwrap();
    let paths = CommonPaths::new(tmp.path().join("app"), tmp.path().join("temp"));
    let factory = factories::WallpaperLibraryFactory { paths };
    let folder = tmp.path().join("item");
    fs::create_dir(&folder).unwrap();
    fs::write(folder.join("thumb.jpg"), b"thumbnail").unwrap();
    // Not in the item folder: only the file name of a recorded path counts.
    let elsewhere = tmp.path().join("elsewhere");
    fs::create_dir(&elsewhere).unwrap();
    fs::write(elsewhere.join("thumb.jpg"), b"other").unwrap();
    let info = LivelyInfoModel {
        kind: WallpaperType::web,
        is_absolute_path: true,
        file_name: Some(elsewhere.join("index.html").to_string_lossy().into_owned()),
        thumbnail: Some(r"C:\old\machine\Library\wallpapers\abc\thumb.jpg".into()),
        preview: Some(r"C:\old\machine\Library\wallpapers\abc\preview.gif".into()),
        ..Default::default()
    };
    JsonStorage::store(folder.join("LivelyInfo.json"), &info).unwrap();
    let model = factory.create_from_directory(&folder).unwrap();
    assert_eq!(model.file_path, info.file_name);
    assert_eq!(
        model.thumbnail_path.as_deref(),
        folder.join("thumb.jpg").to_str()
    );
    assert_eq!(model.image_path, model.thumbnail_path);
    assert!(
        model.preview_clip_path.is_none(),
        "no preview file in the item folder"
    );
    // Without the file in the item folder there is no thumbnail, even though the recorded
    // absolute directory name matches a file elsewhere.
    fs::remove_file(folder.join("thumb.jpg")).unwrap();
    let model = factory.create_from_directory(&folder).unwrap();
    assert!(model.thumbnail_path.is_none());
    assert!(model.image_path.is_none());
}
// PARITY: LIB-04 (relative items resolve inside the item folder; a stream has no folder
// properties and uses the default media properties).
#[test]
fn lib04_relative_item_uses_its_own_properties_and_videostream_the_default_media() {
    let tmp = tempfile::tempdir().unwrap();
    let paths = CommonPaths::new(tmp.path().join("app"), tmp.path().join("temp"));
    let defaults = paths.temp_video_dir.join("LivelyProperties.json");
    let factory = factories::WallpaperLibraryFactory { paths };
    let folder = tmp.path().join("item");
    fs::create_dir(&folder).unwrap();
    fs::write(folder.join("index.html"), b"<html/>").unwrap();
    let own = folder.join("LivelyProperties.json");
    fs::write(&own, b"{}").unwrap();
    let mut info = LivelyInfoModel {
        kind: WallpaperType::web,
        file_name: Some("index.html".into()),
        ..Default::default()
    };
    JsonStorage::store(folder.join("LivelyInfo.json"), &info).unwrap();
    let model = factory.create_from_directory(&folder).unwrap();
    assert_eq!(
        model.file_path.as_deref(),
        folder.join("index.html").to_str()
    );
    assert_eq!(model.lively_property_path.as_deref(), own.to_str());
    // A local video with its own file keeps it; the default is only the fallback.
    info.kind = WallpaperType::video;
    info.file_name = Some("movie.mp4".into());
    JsonStorage::store(folder.join("LivelyInfo.json"), &info).unwrap();
    let model = factory.create_from_directory(&folder).unwrap();
    assert_eq!(model.lively_property_path.as_deref(), own.to_str());
    fs::remove_file(&own).unwrap();
    let model = factory.create_from_directory(&folder).unwrap();
    assert_eq!(model.lively_property_path.as_deref(), defaults.to_str());
    // A stream is an online item: its address is kept, the folder's file is never consulted
    // and the default media properties apply.
    fs::write(&own, b"{}").unwrap();
    info.kind = WallpaperType::videostream;
    info.file_name = Some("https://example.org/live.m3u8".into());
    JsonStorage::store(folder.join("LivelyInfo.json"), &info).unwrap();
    let model = factory.create_from_directory(&folder).unwrap();
    assert_eq!(
        model.file_path.as_deref(),
        Some("https://example.org/live.m3u8")
    );
    assert_eq!(model.lively_property_path.as_deref(), defaults.to_str());
}
// PARITY: PROP-15 (`text` and `help` are each replaced only by a non-blank string).
#[test]
fn prop15_text_and_help_are_replaced_only_when_not_blank() {
    let load = || -> LivelyProperties {
        serde_json::from_value(json!({
            "box": {"type": "textbox", "value": "v", "text": "old text", "help": "old help"}
        }))
        .unwrap()
    };
    let localize = |text: Value, help: Value| {
        let mut properties = load();
        let loc: LocalizationFile = serde_json::from_value(
            json!({"Languages": {"de": {"box": {"text": text, "help": help}}}}),
        )
        .unwrap();
        properties::localize_controls(&mut properties, &loc, "de");
        let saved = serde_json::to_value(&properties).unwrap();
        (
            saved["box"]["text"].clone(),
            saved["box"]["help"].clone(),
            saved["box"]["value"].clone(),
        )
    };
    // Both non-blank: both replaced; the user's value is untouched.
    assert_eq!(
        localize(json!("neu"), json!("Hilfe")),
        (json!("neu"), json!("Hilfe"), json!("v"))
    );
    // Blank, whitespace-only and absent entries keep the original, each field on its own.
    assert_eq!(
        localize(json!(""), json!("")),
        (json!("old text"), json!("old help"), json!("v"))
    );
    assert_eq!(
        localize(json!("   "), json!("\t")),
        (json!("old text"), json!("old help"), json!("v"))
    );
    assert_eq!(
        localize(Value::Null, Value::Null),
        (json!("old text"), json!("old help"), json!("v"))
    );
    assert_eq!(
        localize(json!("neu"), json!(" ")),
        (json!("neu"), json!("old help"), json!("v"))
    );
    assert_eq!(
        localize(json!(""), json!("Hilfe")),
        (json!("old text"), json!("Hilfe"), json!("v"))
    );
}
// PARITY: PROP-16 (a button's caption is its `value`; replaced only when not blank).
#[test]
fn prop16_button_caption_is_replaced_only_when_not_blank() {
    let localize = |caption: Value| {
        let mut properties: LivelyProperties = serde_json::from_value(json!({
            "go": {"type": "button", "value": "Run", "text": "old text"}
        }))
        .unwrap();
        let loc: LocalizationFile = serde_json::from_value(
            json!({"Languages": {"de": {"go": {"value": caption, "text": "neu"}}}}),
        )
        .unwrap();
        properties::localize_controls(&mut properties, &loc, "de");
        let saved = serde_json::to_value(&properties).unwrap();
        (saved["go"]["value"].clone(), saved["go"]["text"].clone())
    };
    assert_eq!(localize(json!("Starten")), (json!("Starten"), json!("neu")));
    for blank in [json!(""), json!("  "), Value::Null] {
        assert_eq!(localize(blank), (json!("Run"), json!("neu")));
    }
}
