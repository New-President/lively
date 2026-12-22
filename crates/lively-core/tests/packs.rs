//! The built-in wallpapers that a real core downloads at its first start.
#![cfg(windows)]
mod support;
use std::{
    io::{Read, Write},
    time::{Duration, Instant},
};
use support::harness::{Core, Data, example};

#[test]
#[ignore = "starts owned fixture processes; build lively-core examples and lively-watchdog first"]
// FIRST-02, FIRST-03: the core starts without waiting for the download, tells its window about
// it, adds the wallpapers, and a window with older settings cannot undo that.
fn the_core_downloads_the_other_wallpapers_while_it_runs() {
    let data = Data::new(1, |settings| settings.is_first_run = true);
    let root = data.temp.path();
    let source = root.join("source");
    std::fs::create_dir_all(source.join("downloaded")).unwrap();
    std::fs::write(source.join("downloaded/LivelyInfo.json"), "{}").unwrap();
    let zip = root.join("1.zip");
    lively_common::archive::create_from_folders(&zip, &[source]).unwrap();
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let list = root.join("app/bundle/wallpapers");
    std::fs::create_dir_all(&list).unwrap();
    std::fs::write(
        list.join("download.json"),
        serde_json::json!({ "packs": [{
            "version": 1,
            "url": format!("http://{}/1.zip", listener.local_addr().unwrap()),
            "size": std::fs::metadata(&zip).unwrap().len(),
            "sha256": lively_common::file_util::checksum_sha256(&zip).unwrap(),
        }]})
        .to_string(),
    )
    .unwrap();
    let body = std::fs::read(&zip).unwrap();
    let (answer, answers) = std::sync::mpsc::channel::<()>();
    let server = std::thread::spawn(move || {
        let (mut socket, _) = listener.accept().unwrap();
        let _ = socket.read(&mut [0; 4096]).unwrap();
        // Only once the core has been seen working.
        answers.recv().unwrap();
        write!(
            socket,
            "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
            body.len()
        )
        .unwrap();
        socket.write_all(&body).unwrap();
    });
    let record = root.join("lines");
    let ui = example("preview_ui");
    let application = root.join("app");
    lively_ipc::runtime().unwrap().block_on(async {
        let core = Core::start(
            &data,
            "Packs",
            &[
                ("LIVELY_TEST_BUNDLE_DIR", &application),
                ("LIVELY_UI", &ui),
                ("LIVELY_PREVIEW_RECORD", &record),
            ],
        )
        .await;
        let mut settings = lively_ipc::UserSettingsClient::new(core.channel());
        let mut before = settings.get_settings(()).await.unwrap().into_inner();
        assert_eq!(before.wallpaper_bundle_version, -1);
        answer.send(()).unwrap();
        let deadline = Instant::now() + Duration::from_secs(20);
        let lines = loop {
            let lines = std::fs::read_to_string(&record).unwrap_or_default();
            if lines.contains("LM DOWNLOADEND") {
                break lines;
            }
            assert!(Instant::now() < deadline, "no end of the download: {lines}");
            tokio::time::sleep(Duration::from_millis(25)).await;
        };
        let expected = ["LM DOWNLOAD 100", "LM RELOADLIBRARY", "LM DOWNLOADEND"];
        let told: Vec<_> = lines.lines().filter(|l| expected.contains(l)).collect();
        assert_eq!(told, expected);
        let info = std::path::Path::new(&before.wallpaper_dir)
            .join("wallpapers/downloaded/LivelyInfo.json");
        assert!(info.is_file());
        before.is_first_run = false;
        settings.set_settings(before).await.unwrap();
        let after = settings.get_settings(()).await.unwrap().into_inner();
        assert_eq!(
            (after.wallpaper_bundle_version, after.is_first_run),
            (1, false)
        );
        core.shut_down().await;
    });
    server.join().unwrap();
}
