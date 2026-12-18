//! Complete staged lifecycle over a real named pipe, with owned ordinary player windows.
#![cfg(windows)]
mod support;
use lively_ipc::desktop::*;
use serde_json::{Value, json};
use std::{
    path::Path,
    time::{Duration, Instant},
};
use support::harness::{Core, Data, example};

async fn dialog(record: &Path, index: usize) -> Value {
    let deadline = Instant::now() + Duration::from_secs(30);
    loop {
        if let Ok(text) = std::fs::read_to_string(record)
            && let Some(line) = text
                .lines()
                .filter_map(|l| l.strip_prefix("WM LIBRARY_PREVIEW "))
                .nth(index)
        {
            return serde_json::from_str(line).unwrap();
        }
        assert!(Instant::now() < deadline, "preview dialog did not arrive");
        tokio::time::sleep(Duration::from_millis(25)).await;
    }
}
async fn decision(core: &mut Core, session: &Value, action: &str) {
    core.command(&["library-preview", &json!({"session":session["session"],"action":action,"title":"Accepted title","author":"Author","description":"Description","website":"https://example.org/"}).to_string()]).await.unwrap();
}

#[test]
#[ignore = "starts owned fixture processes; build lively-core examples and lively-watchdog first"]
// RPC-22, LIB-40: a successful real-core edit closes the playing instance, preserves
// metadata until acceptance, saves the title, and brackets the dialog with busy commands.
fn successful_edit_publishes_title_and_brackets_busy_commands() {
    let data = Data::new(1, |s| {
        s.video_player = lively_models::LivelyMediaPlayer::wmf;
        s.gif_capture = false;
    });
    let (folder, media) = data.wallpaper("edit", 7, "video.mp4");
    let folder = std::path::PathBuf::from(folder);
    std::fs::write(media, "fixture media").unwrap();
    let mut original: Value =
        lively_common::JsonStorage::load(folder.join("LivelyInfo.json")).unwrap();
    original["Title"] = json!("Original title");
    original["FutureMetadata"] = json!({"keep": 42});
    lively_common::JsonStorage::store(folder.join("LivelyInfo.json"), &original).unwrap();
    let record = data.temp.path().join("edit-commands.jsonl");
    let fake = example("fake_media");
    let ui = example("preview_ui");
    lively_ipc::runtime().unwrap().block_on(async {
        let mut core = Core::start(
            &data,
            "AcceptedEdit",
            &[
                ("LIVELY_MEDIA_PLAYER", &fake),
                ("LIVELY_UI", &ui),
                ("LIVELY_PREVIEW_RECORD", &record),
            ],
        )
        .await;
        core.set(folder.to_str().unwrap(), 1).await.unwrap();
        core.wait_running(1).await;
        let mut desktop = core.desktop.clone();
        let request = EditWallpaperRequest {
            lively_info_path: folder.to_string_lossy().into_owned(),
        };
        let mut edit = tokio::spawn(async move { desktop.edit_wallpaper(request).await });
        let session = dialog(&record, 0).await;
        assert!(
            core.running().await.is_empty(),
            "editing must close the running instance"
        );
        let before: Value =
            lively_common::JsonStorage::load(folder.join("LivelyInfo.json")).unwrap();
        assert_eq!(before, original, "edit was published before acceptance");
        assert!(
            tokio::time::timeout(Duration::from_millis(100), &mut edit)
                .await
                .is_err()
        );
        let opening = std::fs::read_to_string(&record).unwrap();
        let commands: Vec<_> = opening.lines().collect();
        let show = commands
            .iter()
            .position(|line| *line == "LM SHOWBUSY")
            .unwrap();
        let preview = commands
            .iter()
            .position(|line| line.starts_with("WM LIBRARY_PREVIEW "))
            .unwrap();
        assert!(show < preview && !commands.contains(&"LM HIDEBUSY"));
        decision(&mut core, &session, "accept").await;
        let edited = tokio::time::timeout(Duration::from_secs(30), edit)
            .await
            .unwrap()
            .unwrap()
            .unwrap()
            .into_inner();
        assert!(edited.is_success, "{:?}", edited.error);
        let saved: Value =
            lively_common::JsonStorage::load(folder.join("LivelyInfo.json")).unwrap();
        assert_eq!(saved["Title"], "Accepted title");
        assert_eq!(saved["FutureMetadata"], original["FutureMetadata"]);
        let deadline = Instant::now() + Duration::from_secs(10);
        let closing = loop {
            let text = std::fs::read_to_string(&record).unwrap();
            if text
                .lines()
                .any(|line| line.starts_with("WM LIBRARY_PREVIEW_CLOSED "))
            {
                break text;
            }
            assert!(Instant::now() < deadline, "edit did not hide busy overlay");
            tokio::time::sleep(Duration::from_millis(25)).await;
        };
        let commands: Vec<_> = closing.lines().collect();
        let closed = commands
            .iter()
            .position(|line| line.starts_with("WM LIBRARY_PREVIEW_CLOSED "))
            .unwrap();
        let hide = commands
            .iter()
            .position(|line| *line == "LM HIDEBUSY")
            .unwrap();
        assert!(preview < hide && hide < closed, "{closing}");
        assert_eq!(
            commands
                .iter()
                .filter(|line| **line == "LM HIDEBUSY")
                .count(),
            1
        );
        core.wait_players("fake_media.exe", 0).await;
        core.shut_down().await;
    });
}

#[test]
#[ignore = "uses a built Rust WMF/WIC media player and owned preview windows"]
fn actual_wmf_picture_acceptance_preserves_rendered_pixels() {
    let data = Data::new(1, |s| {
        s.picture_player = lively_models::LivelyPicturePlayer::wmf;
        s.gif_capture = true;
    });
    let record = data.temp.path().join("dialog.jsonl");
    let source = data.temp.path().join("green.png");
    image::RgbImage::from_pixel(80, 60, image::Rgb([0, 220, 20]))
        .save(&source)
        .unwrap();
    let player = std::env::var_os("LIVELY_PREVIEW_MEDIA")
        .or_else(|| std::env::var_os("LIVELY_MEDIA_PLAYER"))
        .filter(|p| !p.is_empty())
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| {
            let core = std::path::Path::new(env!("CARGO_BIN_EXE_Lively"));
            ["Lively_Player_Media.exe", "Lively.Player.Media.exe"]
                .into_iter()
                .map(|name| core.with_file_name(name))
                .find(|path| path.is_file())
                .unwrap_or_else(|| {
                    std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                        .join("../../target-lively-player-media/debug/Lively_Player_Media.exe")
                })
        });
    assert!(player.is_file(), "build lively-player-media first");
    let ui = example("preview_ui");
    lively_ipc::runtime().unwrap().block_on(async {
        let mut core = Core::start(
            &data,
            "PreviewRealWmf",
            &[
                ("LIVELY_MEDIA_PLAYER", &player),
                ("LIVELY_UI", &ui),
                ("LIVELY_PREVIEW_RECORD", &record),
            ],
        )
        .await;
        let mut desktop = core.desktop.clone();
        let create = tokio::spawn(async move {
            desktop
                .create_wallpaper(CreateWallpaperRequest {
                    file_path: source.to_string_lossy().into_owned(),
                    category: 11,
                    ..Default::default()
                })
                .await
        });
        let session = dialog(&record, 0).await;
        assert_eq!(session["gif_capture"], false, "pictures do not record GIFs");
        assert!(session["hwnd"].as_i64().unwrap() != 0);
        decision(&mut core, &session, "accept").await;
        let created = tokio::time::timeout(Duration::from_secs(30), create)
            .await
            .unwrap()
            .unwrap()
            .unwrap()
            .into_inner();
        assert!(created.is_success, "{:?}", created.error);
        let folder = std::path::PathBuf::from(created.lively_info_path);
        let info: Value = lively_common::JsonStorage::load(folder.join("LivelyInfo.json")).unwrap();
        let image = image::open(folder.join(info["Thumbnail"].as_str().unwrap()))
            .unwrap()
            .to_rgb8();
        let center = image.get_pixel(image.width() / 2, image.height() / 2).0;
        assert!(
            center[1] > 180 && center[0] < 40 && center[2] < 60,
            "captured center {center:?}"
        );
        core.shut_down().await;
    });
}

#[test]
#[ignore = "starts owned fixture processes; build lively-core examples and lively-watchdog first"]
fn create_accept_cancel_and_edit_are_pending_until_final_publication() {
    let data = Data::new(1, |s| {
        s.video_player = lively_models::LivelyMediaPlayer::wmf;
        s.gif_capture = false;
    });
    let record = data.temp.path().join("dialog.jsonl");
    let media = data.temp.path().join("import.mp4");
    std::fs::write(&media, "fixture media").unwrap();
    let fake = example("fake_media");
    let ui = example("preview_ui");
    lively_ipc::runtime().unwrap().block_on(async {
        let mut core = Core::start(
            &data,
            "Preview",
            &[
                ("LIVELY_MEDIA_PLAYER", &fake),
                ("LIVELY_UI", &ui),
                ("LIVELY_PREVIEW_RECORD", &record),
            ],
        )
        .await;
        let mut desktop = core.desktop.clone();
        let path = media.to_string_lossy().into_owned();
        let mut create = tokio::spawn(async move {
            desktop
                .create_wallpaper(CreateWallpaperRequest {
                    file_path: path,
                    category: 7,
                    ..Default::default()
                })
                .await
        });
        let session = dialog(&record, 0).await;
        assert!(!Path::new(session["folder"].as_str().unwrap()).exists());
        assert!(
            tokio::time::timeout(Duration::from_millis(100), &mut create)
                .await
                .is_err(),
            "create answered before a decision"
        );
        // The main loop remains available while the original call waits.
        tokio::time::timeout(Duration::from_secs(2), core.desktop.get_core_stats(()))
            .await
            .unwrap()
            .unwrap();
        let error = core
            .desktop
            .create_wallpaper(CreateWallpaperRequest {
                file_path: media.to_string_lossy().into_owned(),
                category: 7,
                ..Default::default()
            })
            .await
            .unwrap_err();
        assert_eq!(error.code(), tonic::Code::ResourceExhausted);
        decision(&mut core, &session, "accept").await;
        let created = tokio::time::timeout(Duration::from_secs(30), create)
            .await
            .unwrap()
            .unwrap()
            .unwrap()
            .into_inner();
        assert!(created.is_success, "{:?}", created.error);
        let folder = std::path::PathBuf::from(&created.lively_info_path);
        let saved: Value =
            lively_common::JsonStorage::load(folder.join("LivelyInfo.json")).unwrap();
        assert_eq!(saved["Title"], "Accepted title");
        assert_eq!(saved["Author"], "Author");
        assert_eq!(saved["Desc"], "Description");
        assert_eq!(saved["Contact"], "https://example.org/");
        let thumbnail = saved["Thumbnail"].as_str().unwrap();
        assert!(
            thumbnail.starts_with("preview-") && thumbnail.ends_with(".jpg"),
            "{thumbnail}"
        );
        assert_eq!(
            image::ImageReader::open(folder.join(thumbnail))
                .unwrap()
                .with_guessed_format()
                .unwrap()
                .format(),
            Some(image::ImageFormat::Jpeg)
        );
        assert!(image::open(folder.join(saved["Thumbnail"].as_str().unwrap())).is_ok());
        assert_eq!(
            std::fs::read(folder.join("import.mp4")).unwrap(),
            b"fixture media"
        );
        let original = std::fs::read(folder.join("LivelyInfo.json")).unwrap();
        core.set(folder.to_str().unwrap(), 1).await.unwrap();
        core.wait_running(1).await;

        let mut desktop = core.desktop.clone();
        let edit_folder = folder.to_string_lossy().into_owned();
        let edit = tokio::spawn(async move {
            desktop
                .edit_wallpaper(EditWallpaperRequest {
                    lively_info_path: edit_folder,
                })
                .await
        });
        let session = dialog(&record, 1).await;
        decision(&mut core, &session, "cancel").await;
        let edited = tokio::time::timeout(Duration::from_secs(20), edit)
            .await
            .unwrap()
            .unwrap()
            .unwrap()
            .into_inner();
        assert!(!edited.is_success);
        assert!(edited.error.is_none());
        assert_eq!(
            std::fs::read(folder.join("LivelyInfo.json")).unwrap(),
            original
        );
        // Upstream EditWallpaper closes the old instance and does not restore it on Cancel.
        assert!(core.running().await.is_empty());

        let mut desktop = core.desktop.clone();
        let edit_folder = folder.to_string_lossy().into_owned();
        let edit = tokio::spawn(async move {
            desktop
                .edit_wallpaper(EditWallpaperRequest {
                    lively_info_path: edit_folder,
                })
                .await
        });
        let session = dialog(&record, 2).await;
        std::fs::write(
            folder.join("LivelyInfo.json"),
            format!("{}\n", String::from_utf8(original).unwrap()),
        )
        .unwrap();
        let changed = std::fs::read(folder.join("LivelyInfo.json")).unwrap();
        decision(&mut core, &session, "accept").await;
        let edited = tokio::time::timeout(Duration::from_secs(30), edit)
            .await
            .unwrap()
            .unwrap()
            .unwrap()
            .into_inner();
        assert!(!edited.is_success);
        assert!(edited.error.unwrap().error_msg.contains("changed"));
        assert_eq!(
            std::fs::read(folder.join("LivelyInfo.json")).unwrap(),
            changed
        );

        let mut desktop = core.desktop.clone();
        let path = media.to_string_lossy().into_owned();
        let create = tokio::spawn(async move {
            desktop
                .create_wallpaper(CreateWallpaperRequest {
                    file_path: path,
                    category: 7,
                    ..Default::default()
                })
                .await
        });
        let session = dialog(&record, 3).await;
        let destination = std::path::PathBuf::from(session["folder"].as_str().unwrap());
        create.abort();
        let _ = create.await;
        let deadline = Instant::now() + Duration::from_secs(10);
        loop {
            if std::fs::read_to_string(&record)
                .unwrap_or_default()
                .lines()
                .filter(|l| l.starts_with("WM LIBRARY_PREVIEW_CLOSED "))
                .count()
                == 4
            {
                break;
            }
            assert!(
                Instant::now() < deadline,
                "cancelled RPC did not close its dialog"
            );
            tokio::time::sleep(Duration::from_millis(25)).await;
        }
        assert!(!destination.exists());
        let work = destination.parent().unwrap().join(".lively-preview-work");
        assert!(!work.exists(), "staging left behind");
        // RPC-22: the UI is told to show its busy overlay when a session begins (again when
        // the UI has only just started) and to hide it when the session has ended: one hide
        // for each of the four sessions, each after a show, and the last line is a hide.
        let busy: Vec<String> = std::fs::read_to_string(&record)
            .unwrap()
            .lines()
            .filter(|l| l.starts_with("LM "))
            .map(str::to_owned)
            .collect();
        assert_eq!(
            busy.first().map(String::as_str),
            Some("LM SHOWBUSY"),
            "{busy:?}"
        );
        assert_eq!(
            busy.last().map(String::as_str),
            Some("LM HIDEBUSY"),
            "{busy:?}"
        );
        assert_eq!(
            busy.iter().filter(|l| *l == "LM HIDEBUSY").count(),
            4,
            "{busy:?}"
        );
        assert!(
            busy.windows(2)
                .all(|pair| pair != ["LM HIDEBUSY", "LM HIDEBUSY"]),
            "{busy:?}"
        );
        core.shut_down().await;
    });
}

#[test]
#[ignore = "starts owned fixture processes; build lively-core examples and lively-watchdog first"]
fn accepted_preview_records_sixty_gif_frames() {
    use image::AnimationDecoder;
    let data = Data::new(1, |s| {
        s.video_player = lively_models::LivelyMediaPlayer::wmf;
        s.gif_capture = true;
    });
    let record = data.temp.path().join("dialog.jsonl");
    let media = data.temp.path().join("gif.mp4");
    std::fs::write(&media, "fixture media").unwrap();
    let fake = example("fake_media");
    let ui = example("preview_ui");
    lively_ipc::runtime().unwrap().block_on(async {
        let mut core = Core::start(
            &data,
            "PreviewGif",
            &[
                ("LIVELY_MEDIA_PLAYER", &fake),
                ("LIVELY_UI", &ui),
                ("LIVELY_PREVIEW_RECORD", &record),
            ],
        )
        .await;
        let mut desktop = core.desktop.clone();
        let path = media.to_string_lossy().into_owned();
        let create = tokio::spawn(async move {
            desktop
                .create_wallpaper(CreateWallpaperRequest {
                    file_path: path,
                    category: 7,
                    ..Default::default()
                })
                .await
        });
        let session = dialog(&record, 0).await;
        assert_eq!(session["gif_capture"], true);
        decision(&mut core, &session, "accept").await;
        tokio::time::timeout(Duration::from_secs(2), core.desktop.get_core_stats(()))
            .await
            .unwrap()
            .unwrap();
        let created = tokio::time::timeout(Duration::from_secs(120), create)
            .await
            .unwrap()
            .unwrap()
            .unwrap()
            .into_inner();
        assert!(created.is_success, "{:?}", created.error);
        let folder = std::path::PathBuf::from(created.lively_info_path);
        let info: Value = lively_common::JsonStorage::load(folder.join("LivelyInfo.json")).unwrap();
        let gif = std::fs::File::open(folder.join(info["Preview"].as_str().unwrap())).unwrap();
        let decoder = image::codecs::gif::GifDecoder::new(std::io::BufReader::new(gif)).unwrap();
        assert_eq!(decoder.into_frames().collect_frames().unwrap().len(), 60);
        core.shut_down().await;
    });
}

#[derive(Clone, Copy, PartialEq)]
enum Ending {
    UiExit,
    CaptureFailure,
    Timeout,
    Shutdown,
}

/// Every way a preview can end without an accept leaves the library as it was.
fn ends_without_publication(ending: Ending) {
    let data = Data::new(1, |s| {
        s.video_player = lively_models::LivelyMediaPlayer::wmf;
        s.gif_capture = false;
    });
    let record = data.temp.path().join("dialog.jsonl");
    let media = data.temp.path().join("import.mp4");
    std::fs::write(&media, "fixture media").unwrap();
    // What a killed core would have left.
    let wptmp = data.temp.path().join("Library/SaveData/wptmp");
    std::fs::create_dir_all(wptmp.join(".lively-preview-work/old/item")).unwrap();
    let fake = example("fake_media");
    let ui = example("preview_ui");
    let label = format!("PreviewEnd{}", ending as u8);
    let mut environment: Vec<(&str, &Path)> = vec![
        ("LIVELY_MEDIA_PLAYER", &fake),
        ("LIVELY_UI", &ui),
        ("LIVELY_PREVIEW_RECORD", &record),
    ];
    match ending {
        Ending::UiExit => environment.push(("LIVELY_PREVIEW_UI_EXITS", Path::new("1"))),
        Ending::Timeout => environment.push(("LIVELY_PREVIEW_TIMEOUT_MS", Path::new("1500"))),
        _ => {}
    }
    lively_ipc::runtime().unwrap().block_on(async {
        let core = Core::start(&data, &label, &environment).await;
        assert!(!wptmp.join(".lively-preview-work").exists());
        let mut desktop = core.desktop.clone();
        let path = media.to_string_lossy().into_owned();
        let create = tokio::spawn(async move {
            desktop
                .create_wallpaper(CreateWallpaperRequest {
                    file_path: path,
                    category: 7,
                    ..Default::default()
                })
                .await
        });
        let session = dialog(&record, 0).await;
        let destination = std::path::PathBuf::from(session["folder"].as_str().unwrap());
        assert!(wptmp.join(".lively-preview-work").is_dir());
        let mut core = Some(core);
        match ending {
            Ending::CaptureFailure => {
                std::fs::write(data.temp.path().join("import.mp4.lose-window"), "").unwrap();
                let window = session["hwnd"].as_i64().unwrap() as isize;
                let deadline = Instant::now() + Duration::from_secs(10);
                // SAFETY: a query on a handle value; it is allowed to be dead.
                while unsafe {
                    windows::Win32::UI::WindowsAndMessaging::IsWindow(Some(
                        windows::Win32::Foundation::HWND(window as *mut _),
                    ))
                }
                .as_bool()
                {
                    assert!(Instant::now() < deadline, "fixture kept its window");
                    tokio::time::sleep(Duration::from_millis(25)).await;
                }
                decision(core.as_mut().unwrap(), &session, "accept").await;
            }
            Ending::Shutdown => core.take().unwrap().shut_down().await,
            Ending::UiExit | Ending::Timeout => {}
        }
        let answer = tokio::time::timeout(Duration::from_secs(30), create)
            .await
            .expect("create was not answered")
            .unwrap();
        match ending {
            Ending::Shutdown => assert!(answer.is_err(), "{answer:?}"),
            _ => {
                let answer = answer.unwrap().into_inner();
                assert!(!answer.is_success);
                let error = answer.error.map(|e| e.error_msg);
                match ending {
                    Ending::UiExit => assert_eq!(error, None),
                    Ending::Timeout => {
                        assert!(error.unwrap().contains("timed out"));
                    }
                    _ => assert!(error.unwrap().contains("screenshot")),
                }
            }
        }
        assert!(!destination.exists());
        assert!(!wptmp.join(".lively-preview-work").exists());
        if let Some(mut core) = core {
            assert!(core.running().await.is_empty());
            core.wait_players("fake_media.exe", 0).await;
            core.shut_down().await;
        }
    });
}

#[test]
#[ignore = "starts owned fixture processes; build lively-core examples and lively-watchdog first"]
fn ui_exit_cancels_and_cleans_up() {
    ends_without_publication(Ending::UiExit);
}

#[test]
#[ignore = "starts owned fixture processes; build lively-core examples and lively-watchdog first"]
fn capture_failure_publishes_nothing() {
    ends_without_publication(Ending::CaptureFailure);
}

#[test]
#[ignore = "starts owned fixture processes; build lively-core examples and lively-watchdog first"]
fn unanswered_preview_times_out_and_cleans_up() {
    ends_without_publication(Ending::Timeout);
}

#[test]
#[ignore = "starts owned fixture processes; build lively-core examples and lively-watchdog first"]
fn core_shutdown_removes_the_open_preview() {
    ends_without_publication(Ending::Shutdown);
}

#[test]
#[ignore = "starts owned fixture processes; build lively-core examples and lively-watchdog first"]
// LIB-28: a wallpaper with customisable properties makes its own copy of them while the preview
// plays; cancelling leaves neither the new folder nor that copy behind.
fn cancelling_a_web_preview_removes_the_folder_and_its_property_copies() {
    const WEB: i32 = 1;
    let data = Data::new(1, |_| {});
    let record = data.temp.path().join("dialog.jsonl");
    let project = data.temp.path().join("project");
    std::fs::create_dir(&project).unwrap();
    std::fs::write(project.join("index.html"), "<html></html>").unwrap();
    std::fs::write(
        project.join("LivelyProperties.json"),
        r#"{"speed":{"type":"slider","text":"Speed","value":1,"min":0,"max":2,"step":1}}"#,
    )
    .unwrap();
    let fake = example("fake_web");
    let ui = example("preview_ui");
    let wptmp = data.temp.path().join("Library/SaveData/wptmp");
    let copies = |root: &Path| {
        let mut found = Vec::new();
        let mut pending = vec![root.to_path_buf()];
        while let Some(folder) = pending.pop() {
            for entry in std::fs::read_dir(&folder).into_iter().flatten().flatten() {
                let path = entry.path();
                if path.is_dir() {
                    pending.push(path);
                } else if path
                    .file_name()
                    .is_some_and(|n| n == "LivelyProperties.json")
                    && path.components().any(|c| c.as_os_str() == "wpdata")
                {
                    found.push(path);
                }
            }
        }
        found
    };
    lively_ipc::runtime().unwrap().block_on(async {
        let mut core = Core::start(
            &data,
            "PreviewCopies",
            &[
                ("LIVELY_WEB_PLAYER", &fake),
                ("LIVELY_FAKE_WEB_WINDOW", Path::new("1")),
                ("LIVELY_UI", &ui),
                ("LIVELY_PREVIEW_RECORD", &record),
            ],
        )
        .await;
        let mut desktop = core.desktop.clone();
        let path = project.join("index.html").to_string_lossy().into_owned();
        let mut create = tokio::spawn(async move {
            desktop
                .create_wallpaper(CreateWallpaperRequest {
                    file_path: path,
                    category: WEB,
                    ..Default::default()
                })
                .await
        });
        let session = tokio::select! {
            session = dialog(&record, 0) => session,
            ended = &mut create => panic!("create ended before the dialog: {ended:?}"),
        };
        let destination = std::path::PathBuf::from(session["folder"].as_str().unwrap());
        // The player has started, so its own copy of the properties exists in the staging area.
        let deadline = Instant::now() + Duration::from_secs(20);
        while copies(&wptmp).is_empty() {
            assert!(Instant::now() < deadline, "no property copy was made");
            tokio::time::sleep(Duration::from_millis(25)).await;
        }
        decision(&mut core, &session, "cancel").await;
        let answer = tokio::time::timeout(Duration::from_secs(30), create)
            .await
            .expect("create was not answered")
            .unwrap()
            .unwrap()
            .into_inner();
        assert!(!answer.is_success);
        assert!(!destination.exists());
        assert!(!wptmp.join(".lively-preview-work").exists());
        assert!(
            copies(&data.temp.path().join("Library")).is_empty(),
            "a property copy was left"
        );
        core.wait_players("fake_web.exe", 0).await;
        core.shut_down().await;
    });
}
