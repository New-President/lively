//! The built-in wallpapers that are downloaded when they are asked for.
mod file_server;
use file_server::{FileServer, Options, wallpaper};
use lively_common::CommonPaths;
use lively_ui::offers::{self, Downloads, Event, Offer};
use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::time::Duration;
use tokio_util::sync::CancellationToken;

fn downloads() -> Downloads {
    Downloads::start(offers::client().https_only(false).no_proxy()).unwrap()
}

struct Library {
    folder: tempfile::TempDir,
    cancel: CancellationToken,
}

impl Library {
    fn new() -> Self {
        Self {
            folder: tempfile::tempdir().unwrap(),
            cancel: CancellationToken::new(),
        }
    }
    fn fetch(&self, downloads: &Downloads, offer: &Offer) -> mpsc::Receiver<Event> {
        let (sender, events) = mpsc::channel();
        downloads.fetch(
            offer.clone(),
            "rain",
            self.folder.path(),
            self.cancel.clone(),
            move |event| {
                let _ = sender.send(event);
            },
        );
        events
    }
    /// Everything in the library folder.
    fn files(&self) -> Vec<PathBuf> {
        fn collect(folder: &Path, files: &mut Vec<PathBuf>) {
            for entry in std::fs::read_dir(folder).unwrap() {
                let path = entry.unwrap().path();
                files.push(path.clone());
                if path.is_dir() {
                    collect(&path, files);
                }
            }
        }
        let mut files = Vec::new();
        collect(self.folder.path(), &mut files);
        files
    }
}

/// The last event, and the progress before it.
fn finish(events: &mpsc::Receiver<Event>) -> (Event, Vec<u64>) {
    let mut progress = Vec::new();
    loop {
        match events.recv_timeout(Duration::from_secs(30)).unwrap() {
            Event::Progress(bytes) => progress.push(bytes),
            last => return (last, progress),
        }
    }
}

fn published(length: usize, options: Options) -> (FileServer, Offer) {
    let (file, sha256) = wallpaper("rain", length);
    let size = file.len() as u64;
    let server = FileServer::start(file, options);
    let url = server.url.clone();
    (server, Offer { url, size, sha256 })
}

// FIRST-02: who has a wallpaper, had it with upstream or does not want it is not offered it.
#[test]
fn only_what_is_missing_is_offered() {
    let temp = tempfile::tempdir().unwrap();
    let paths = CommonPaths::new(temp.path().join("data"), temp.path().join("temp"));
    let library = temp.path().join("Library");
    let application = temp.path().join("app");
    let bundle = application.join("bundle/wallpapers");
    let list = |installed| {
        offers::list(&application, &library, &paths, installed).map(|entries| {
            entries
                .into_iter()
                .map(|entry| entry.id)
                .collect::<Vec<_>>()
        })
    };
    assert_eq!(list(0).unwrap(), [""; 0], "everything is in the package");

    std::fs::create_dir_all(&bundle).unwrap();
    std::fs::create_dir_all(&paths.app_data_dir).unwrap();
    let wallpaper = |folder: &str, version: i32| {
        serde_json::json!({
            "folder": folder, "version": version, "title": "Rain", "author": "Ana",
            "description": "Wet", "website": "https://example.org", "type": 1,
            "url": "https://example.org/rain.zip", "size": 12, "sha256": "00",
        })
    };
    let text = serde_json::json!({
        "wallpapers": [wallpaper("a", 1), wallpaper("b", 1), wallpaper("c", 3)]
    });
    std::fs::write(bundle.join("download.json"), text.to_string()).unwrap();
    assert_eq!(list(-1).unwrap(), ["offer:a", "offer:b", "offer:c"]);
    assert_eq!(list(2).unwrap(), ["offer:c"], "upstream brought the others");
    std::fs::create_dir_all(library.join("wallpapers/a")).unwrap();
    assert_eq!(list(0).unwrap(), ["offer:b", "offer:c"]);
    offers::hide(&paths, "c").unwrap();
    offers::hide(&paths, "x").unwrap();
    assert_eq!(list(0).unwrap(), ["offer:b"]);

    let entry = offers::list(&application, &library, &paths, 0)
        .unwrap()
        .remove(0);
    assert_eq!(
        (entry.title.as_str(), entry.author.as_str(), entry.kind),
        ("Rain", "Ana", 1)
    );
    assert_eq!(
        entry.thumbnail.as_deref().map(Path::new),
        Some(bundle.join("b.jpg").as_path())
    );
    assert_eq!(entry.offer.unwrap().size, 12);

    std::fs::write(bundle.join("download.json"), "{").unwrap();
    assert!(list(0).unwrap_err().0.contains("download.json"));
}

#[test]
fn a_wallpaper_comes_in_parts_over_several_connections() {
    let (server, offer) = published(3_000_000, Options::default());
    let library = Library::new();
    let downloads = downloads();
    let (last, _) = finish(&library.fetch(&downloads, &offer));
    let Event::Installed(folder) = last else {
        panic!("{last:?}");
    };
    assert_eq!(
        folder,
        library.folder.path().join("wallpapers").join("rain")
    );
    assert_eq!(
        std::fs::read(folder.join("noise.bin")).unwrap(),
        file_server::noise(3_000_000)
    );
    assert_eq!(library.files().len(), 5, "no temporary file is left");
    let asked = server.asked();
    let (link, file): (Vec<_>, Vec<_>) = asked.iter().partition(|line| line.starts_with("/link"));
    assert_eq!((link.len(), file.len()), (1, 16), "{asked:?}");
    let mut parts: Vec<(u64, u64)> = file
        .iter()
        .map(|line| line.trim_start_matches("/file ").split_once('-').unwrap())
        .map(|(from, to)| (from.parse().unwrap(), to.parse().unwrap()))
        .collect();
    parts.sort_unstable();
    assert_eq!((parts[0].0, parts[15].1), (0, offer.size - 1));
    assert!(parts.windows(2).all(|two| two[0].1 + 1 == two[1].0));

    // One that is there may have been changed by the user.
    std::fs::write(folder.join("index.html"), "mine").unwrap();
    let (last, _) = finish(&library.fetch(&downloads, &offer));
    assert!(matches!(last, Event::Installed(_)), "{last:?}");
    assert_eq!(std::fs::read(folder.join("index.html")).unwrap(), b"mine");
}

#[test]
fn the_address_is_looked_up_before_the_click() {
    let (server, offer) = published(3_000_000, Options::default());
    let library = Library::new();
    let downloads = downloads();
    downloads.prepare(&offer);
    let deadline = std::time::Instant::now() + Duration::from_secs(20);
    while server.asked().len() < 2 + 16 {
        assert!(std::time::Instant::now() < deadline, "{:?}", server.asked());
        std::thread::sleep(Duration::from_millis(5));
    }
    // Let the answer arrive.
    std::thread::sleep(Duration::from_millis(200));
    downloads.prepare(&offer);
    let (last, _) = finish(&library.fetch(&downloads, &offer));
    assert!(matches!(last, Event::Installed(_)), "{last:?}");
    let asked = server.asked();
    assert_eq!(asked.len(), 2 + 16 + 16, "{asked:?}");
    assert_eq!(asked[0], "/link 0-0");
    assert!(asked[1..18].iter().all(|line| line == "/file 0-0"));
    assert!(asked[18..].iter().all(|line| line.starts_with("/file")));
}

#[test]
fn a_download_survives_a_poor_connection_and_a_simple_server() {
    let library = Library::new();
    let broken = Options {
        broken: 2,
        ..Default::default()
    };
    let (server, offer) = published(1_000_000, broken);
    let (last, _) = finish(&library.fetch(&downloads(), &offer));
    assert!(matches!(last, Event::Installed(_)), "{last:?}");
    let parts = (offer.size / (64 * 1024)) as usize;
    assert_eq!(server.asked().len(), 1 + parts + 2, "{:?}", server.asked());

    let library = Library::new();
    let whole = Options {
        whole: true,
        ..Default::default()
    };
    let (server, offer) = published(1_000_000, whole);
    let (last, _) = finish(&library.fetch(&downloads(), &offer));
    assert!(matches!(last, Event::Installed(_)), "{last:?}");
    assert_eq!(server.asked().len(), 2);
}

#[test]
fn a_failed_or_cancelled_download_leaves_nothing() {
    let library = Library::new();
    let (_server, mut offer) = published(100_000, Options::default());
    offer.sha256 = "0".repeat(64);
    let (last, _) = finish(&library.fetch(&downloads(), &offer));
    let Event::Failed(error) = last else {
        panic!("{last:?}");
    };
    assert!(error.0.contains("not the expected file"), "{}", error.0);
    assert!(library.files().is_empty());

    // Nobody answers there.
    let closed = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    offer.url = format!("http://{}/link", closed.local_addr().unwrap());
    drop(closed);
    let (last, _) = finish(&library.fetch(&downloads(), &offer));
    assert!(matches!(last, Event::Failed(_)), "{last:?}");

    let (_release, hold) = mpsc::channel();
    let slow = Options {
        hold: Some(hold),
        ..Default::default()
    };
    let (_server, offer) = published(1_000_000, slow);
    let downloads = downloads();
    let events = library.fetch(&downloads, &offer);
    // Half of the first part at least.
    while !matches!(
        events.recv_timeout(Duration::from_secs(30)).unwrap(),
        Event::Progress(bytes) if bytes > 0
    ) {}
    library.cancel.cancel();
    let (last, _) = finish(&events);
    assert!(matches!(last, Event::Cancelled), "{last:?}");
    assert!(library.files().is_empty());
}
