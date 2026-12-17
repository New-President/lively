//! The gallery pages' logic against a mock server (GAL-01, 06, 09..12, 14, 15,
//! 17..20). The mock listens on the loopback address only; sign-in uses a private
//! callback port; every folder is temporary.
mod mock_gallery;

use lively_gallery::{AuthProvider, FileTokenStore, GalleryConfig, TokenStore, TokensModel};
use lively_ui::gallery::{Command, Gallery, Held, LibraryView, Session, Setup, Tile, Update};
use mock_gallery::{MockServer, Response, gallery_server, search_page, zip_of};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, mpsc};
use std::time::Duration;

const WAIT: Duration = Duration::from_secs(15);

struct Rig {
    gallery: Gallery,
    updates: mpsc::Receiver<Update>,
    library: LibraryView,
    root: tempfile::TempDir,
    opened: Arc<Mutex<Vec<String>>>,
}

fn free_port() -> u16 {
    std::net::TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port()
}

fn tokens() -> TokensModel {
    TokensModel {
        access_token: Some("good".into()),
        refresh_token: Some("refresh-1".into()),
        provider: Some("GITHUB".into()),
        expiration: "2999-01-01T00:00:00Z".into(),
    }
}

/// `browser`: what "the browser" does with the sign-in address.
fn rig(
    server: &MockServer,
    signed_in: bool,
    login_enabled: bool,
    browser: impl Fn(&str, u16) + Send + Sync + 'static,
) -> Rig {
    let root = tempfile::tempdir().unwrap();
    let tokens_path = root.path().join("Tokens.dat");
    if signed_in {
        FileTokenStore::new(&tokens_path).set(tokens()).unwrap();
    }
    let port = free_port();
    let opened = Arc::new(Mutex::new(Vec::new()));
    let log = opened.clone();
    let library = LibraryView::default();
    let setup = Setup {
        config: GalleryConfig {
            base_url: server.url.clone(),
            callback_port: port,
            login_enabled,
            ..GalleryConfig::upstream()
        },
        tokens_path,
        cache_dir: root.path().join("cache"),
        temp_dir: root.path().join("temp"),
        restore_delay: Duration::from_millis(50),
        open_browser: Arc::new(move |url| {
            log.lock().unwrap().push(url.to_owned());
            browser(url, port);
        }),
        library: library.clone(),
    };
    let (sender, updates) = mpsc::channel();
    let sender = Mutex::new(sender);
    let gallery = Gallery::start(
        setup,
        Arc::new(move |update| {
            let _ = sender.lock().unwrap().send(update);
        }),
    )
    .unwrap();
    Rig {
        gallery,
        updates,
        library,
        root,
        opened,
    }
}

impl Rig {
    /// The first update that `pick` accepts; others before it are skipped.
    fn wait<T>(&self, mut pick: impl FnMut(&Update) -> Option<T>) -> T {
        let deadline = std::time::Instant::now() + WAIT;
        loop {
            let left = deadline.saturating_duration_since(std::time::Instant::now());
            let update = self
                .updates
                .recv_timeout(left)
                .expect("the expected update did not arrive");
            if let Some(found) = pick(&update) {
                return found;
            }
        }
    }

    fn nothing_more(&self) {
        std::thread::sleep(Duration::from_millis(300));
        assert_eq!(self.updates.try_recv().ok(), None);
    }
}

fn signed_in_name(update: &Update) -> Option<String> {
    match update {
        Update::Session(Session::SignedIn { name }) => Some(name.clone()),
        _ => None,
    }
}

fn collection(update: &Update) -> Option<(bool, Vec<Tile>, usize, bool)> {
    match update {
        Update::Collection {
            reset,
            tiles,
            count,
            finished,
        } => Some((*reset, tiles.clone(), *count, *finished)),
        _ => None,
    }
}

fn no_browser(_: &str, _: u16) {}

/// What a browser does after the sign-in page: come back to the loopback address.
fn comes_back(path: &'static str) -> impl Fn(&str, u16) + Send + Sync {
    move |_, port| {
        std::thread::spawn(move || {
            use std::io::{Read, Write};
            let mut stream = std::net::TcpStream::connect(("127.0.0.1", port)).unwrap();
            write!(
                stream,
                "GET {path} HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n"
            )
            .unwrap();
            let mut answer = String::new();
            let _ = stream.read_to_string(&mut answer);
        });
    }
}

// GAL-06

#[tokio::test(flavor = "multi_thread")]
async fn a_stored_session_is_restored_at_start_and_the_avatar_cached() {
    let server = MockServer::start(gallery_server(|_| None)).await;
    let rig = rig(&server, true, true, no_browser);
    rig.gallery.send(Command::Start);
    assert_eq!(rig.wait(signed_in_name), "Ann");
    let avatar = rig.wait(|u| match u {
        Update::Picture { id, path } if id.is_empty() => Some(path.clone()),
        _ => None,
    });
    assert!(avatar.starts_with(rig.root.path().join("cache")) && avatar.is_file());
    assert_eq!(server.log(), ["GET /api/users/@me", "GET /avatar.png"]);
}

#[tokio::test(flavor = "multi_thread")]
async fn no_stored_session_means_no_request_and_no_message() {
    let server = MockServer::start(gallery_server(|_| None)).await;
    let rig = rig(&server, false, true, no_browser);
    rig.gallery.send(Command::Start);
    rig.nothing_more();
    assert!(server.requests().is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_refused_session_is_skipped_quietly() {
    let server = MockServer::start(|_| Response::new(401, "")).await;
    let rig = rig(&server, true, true, no_browser);
    rig.gallery.send(Command::Start);
    rig.nothing_more();
    assert!(server.count("GET /api/users/@me") >= 1);
}

// GAL-01

#[tokio::test(flavor = "multi_thread")]
async fn without_login_nothing_is_offered_and_sign_in_is_refused_without_a_request() {
    let server = MockServer::start(gallery_server(|_| None)).await;
    let rig = rig(&server, false, false, comes_back("/signin-oidc?code=x"));
    assert!(!rig.gallery.login_enabled());
    rig.gallery.send(Command::SignIn(AuthProvider::Google));
    let message = rig.wait(|u| match u {
        Update::SignInFailed(text) => Some(text.clone()),
        _ => None,
    });
    assert!(message.contains("not available"), "{message}");
    assert!(rig.opened.lock().unwrap().is_empty(), "no browser");
    assert!(server.requests().is_empty());
}

// GAL-09, GAL-10, GAL-11

#[tokio::test(flavor = "multi_thread")]
async fn signing_in_greets_by_name_and_offers_the_missing_subscriptions() {
    let server = MockServer::start(gallery_server(|_| None)).await;
    let rig = rig(&server, false, true, comes_back("/signin-oidc?code=abc"));
    rig.library.set([(
        "w1".to_owned(),
        Held {
            ready: true,
            downloading: false,
        },
    )]);
    rig.gallery.send(Command::SignIn(AuthProvider::Google));
    assert_eq!(rig.wait(signed_in_name), "Ann");
    let offer = rig.wait(|u| match u {
        Update::RestoreOffer(tiles) => Some(tiles.clone()),
        _ => None,
    });
    let ids: Vec<_> = offer.iter().map(|t| t.id.as_str()).collect();
    assert_eq!(ids, ["w2", "w3"], "w1 is in the library already");
    assert_eq!(rig.opened.lock().unwrap().len(), 1);
    assert!(
        server
            .log()
            .contains(&"POST /api/auth/google-token?code=abc&provider=GOOGLE".to_owned())
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn nothing_is_offered_when_every_subscription_is_in_the_library() {
    let server = MockServer::start(gallery_server(|_| None)).await;
    let rig = rig(&server, false, true, comes_back("/signin-oidc?code=abc"));
    let held = Held {
        ready: true,
        downloading: false,
    };
    rig.library
        .set(["w1", "w2", "w3"].map(|id| (id.to_owned(), held)));
    rig.gallery.send(Command::SignIn(AuthProvider::Google));
    rig.wait(signed_in_name);
    std::thread::sleep(Duration::from_millis(600));
    while let Ok(update) = rig.updates.try_recv() {
        assert!(!matches!(update, Update::RestoreOffer(_)), "{update:?}");
    }
    assert!(server.count("GET /api/users/@me/wallpapers") >= 1);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_sign_in_error_is_reported_and_no_session_starts() {
    let server = MockServer::start(gallery_server(|_| None)).await;
    let rig = rig(
        &server,
        false,
        true,
        comes_back("/signin-oidc?error=access_denied"),
    );
    rig.gallery.send(Command::SignIn(AuthProvider::Google));
    let message = rig.wait(|u| match u {
        Update::SignInFailed(text) => Some(text.clone()),
        _ => None,
    });
    assert!(!message.is_empty());
    assert_eq!(server.count("POST /api/auth"), 0);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_rejected_code_is_reported() {
    let server = MockServer::start(gallery_server(|r| {
        r.target.starts_with("/api/auth/google-token").then(|| {
            Response::new(
                400,
                r#"{"success":false,"errors":["INVALID_ACCESS_TOKEN"]}"#,
            )
        })
    }))
    .await;
    let rig = rig(&server, false, true, comes_back("/signin-oidc?code=bad"));
    rig.gallery.send(Command::SignIn(AuthProvider::Google));
    let message = rig.wait(|u| match u {
        Update::SignInFailed(text) => Some(text.clone()),
        _ => None,
    });
    assert!(message.contains("INVALID_ACCESS_TOKEN"), "{message}");
}

// GAL-12

#[tokio::test(flavor = "multi_thread")]
async fn the_collection_loads_newest_first_ten_at_a_time_until_a_page_is_empty() {
    let server = MockServer::start(gallery_server(|r| {
        r.target
            .contains("gallery/search")
            .then(|| search_page(&r.target))
            .flatten()
    }))
    .await;
    let rig = rig(&server, true, true, no_browser);
    rig.library.set([(
        "p0-3".to_owned(),
        Held {
            ready: true,
            downloading: false,
        },
    )]);
    rig.gallery.send(Command::ResetCollection);
    let (reset, tiles, count, finished) = rig.wait(collection);
    assert!(reset && !finished);
    assert_eq!((tiles.len(), count), (10, 10));
    assert!(tiles[3].installed && !tiles[4].installed);
    // The pictures of the first page arrive on their own, without blocking anything.
    for _ in 0..10 {
        rig.wait(|u| matches!(u, Update::Picture { .. }).then_some(()));
    }
    rig.gallery.send(Command::LoadNext);
    let (reset, tiles, count, finished) = rig.wait(collection);
    assert!(!reset && !finished);
    assert_eq!((tiles.len(), count), (3, 13));
    rig.gallery.send(Command::LoadNext);
    let (_, tiles, count, finished) = rig.wait(collection);
    assert!(tiles.is_empty() && finished, "the empty page ends the list");
    assert_eq!(count, 13);
    // At the end nothing more is requested.
    rig.gallery.send(Command::LoadNext);
    std::thread::sleep(Duration::from_millis(300));
    let searches: Vec<String> = server
        .log()
        .into_iter()
        .filter(|l| l.contains("gallery/search"))
        .collect();
    assert_eq!(
        searches,
        [
            "GET /api/gallery/search?sortBy=Newest&page=0&perPage=10",
            "GET /api/gallery/search?sortBy=Newest&page=1&perPage=10",
            "GET /api/gallery/search?sortBy=Newest&page=2&perPage=10",
        ]
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn a_failed_page_is_an_error_and_the_next_request_asks_for_the_next_page() {
    let server = MockServer::start(gallery_server(|r| {
        r.target
            .contains("page=0")
            .then(|| Response::new(500, ""))
            .or_else(|| search_page(&r.target))
    }))
    .await;
    let rig = rig(&server, true, true, no_browser);
    rig.gallery.send(Command::LoadNext);
    rig.wait(|u| matches!(u, Update::CollectionFailed(_)).then_some(()));
    rig.gallery.send(Command::LoadNext);
    let (_, tiles, count, _) = rig.wait(collection);
    assert_eq!((tiles.len(), count), (3, 3));
    assert!(server.log().iter().any(|l| l.contains("page=1")));
}

// GAL-14, GAL-15

fn files_in(dir: &Path) -> usize {
    std::fs::read_dir(dir).map_or(0, Iterator::count)
}

#[tokio::test(flavor = "multi_thread")]
async fn a_download_is_subscribed_unpacked_stamped_and_reported() {
    let server = MockServer::start(gallery_server(|_| None)).await;
    let rig = rig(&server, true, true, no_browser);
    rig.gallery.send(Command::Download {
        id: "w9".into(),
        wallpaper_dir: rig.root.path().join("lib"),
    });
    let (text, percent) = rig.wait(|u| match u {
        Update::Download { id, text, percent } if id == "w9" => Some((text.clone(), *percent)),
        _ => None,
    });
    assert!(text.ends_with(" MB"), "{text}");
    assert!(percent <= 100);
    let folder: PathBuf = rig.wait(|u| match u {
        Update::Installed { id, folder } if id == "w9" => Some(folder.clone()),
        _ => None,
    });
    let info = std::fs::read_to_string(folder.join("LivelyInfo.json")).unwrap();
    assert!(
        info.contains(r#""Id": "w9""#) || info.contains(r#""Id":"w9""#),
        "{info}"
    );
    assert!(folder.starts_with(rig.root.path().join("lib").join("wallpapers")));
    assert_eq!(files_in(&rig.root.path().join("temp")), 0, "no zip left");
    let log = server.log();
    let subscribe = log
        .iter()
        .position(|l| l == "PUT /api/users/@me/wallpapers/w9")
        .unwrap();
    let download = log
        .iter()
        .position(|l| l == "GET /api/gallery/w9/download")
        .unwrap();
    assert!(subscribe < download, "subscribe first: {log:?}");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_failed_subscription_does_not_stop_the_download() {
    let server = MockServer::start(gallery_server(|r| {
        (r.method == "PUT").then(|| Response::new(500, ""))
    }))
    .await;
    let rig = rig(&server, true, true, no_browser);
    rig.gallery.send(Command::Download {
        id: "w9".into(),
        wallpaper_dir: rig.root.path().join("lib"),
    });
    rig.wait(|u| matches!(u, Update::Installed { .. }).then_some(()));
}

#[tokio::test(flavor = "multi_thread")]
async fn cancelling_half_way_reports_it_and_leaves_nothing_behind() {
    let server = MockServer::start(gallery_server(|r| {
        r.target
            .ends_with("/download")
            .then(|| Response::ok(vec![7u8; 4096]).stall_after(100))
    }))
    .await;
    let rig = rig(&server, true, true, no_browser);
    rig.gallery.send(Command::Download {
        id: "w9".into(),
        wallpaper_dir: rig.root.path().join("lib"),
    });
    rig.wait(|u| matches!(u, Update::Download { .. }).then_some(()));
    rig.gallery
        .send(Command::CancelDownload { id: "w9".into() });
    let cancelled = rig.wait(|u| match u {
        Update::DownloadFailed { id, cancelled, .. } if id == "w9" => Some(*cancelled),
        _ => None,
    });
    assert!(cancelled);
    assert_eq!(files_in(&rig.root.path().join("temp")), 0);
    assert_eq!(files_in(&rig.root.path().join("lib").join("wallpapers")), 0);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_server_error_and_a_foreign_archive_are_failures_with_nothing_left() {
    let server = MockServer::start(gallery_server(|r| {
        r.target
            .contains("/w404/download")
            .then(|| Response::new(404, r#"{"success":false,"errors":["NOT_FOUND"]}"#))
            .or_else(|| {
                r.target
                    .contains("/wzip/download")
                    .then(|| Response::ok(zip_of(&[("readme.txt", b"hi".as_slice())])))
            })
    }))
    .await;
    let rig = rig(&server, true, true, no_browser);
    for id in ["w404", "wzip"] {
        rig.gallery.send(Command::Download {
            id: id.into(),
            wallpaper_dir: rig.root.path().join("lib"),
        });
        let (cancelled, error) = rig.wait(|u| match u {
            Update::DownloadFailed {
                id: failed,
                cancelled,
                error,
            } if failed == id => Some((*cancelled, error.clone())),
            _ => None,
        });
        assert!(!cancelled && !error.is_empty(), "{id}");
    }
    assert_eq!(files_in(&rig.root.path().join("temp")), 0);
    assert_eq!(files_in(&rig.root.path().join("lib").join("wallpapers")), 0);
}

// GAL-17

#[tokio::test(flavor = "multi_thread")]
async fn subscriptions_come_not_installed_first_with_their_state() {
    let server = MockServer::start(gallery_server(|_| None)).await;
    let rig = rig(&server, true, true, no_browser);
    rig.library.set([
        (
            "w1".to_owned(),
            Held {
                ready: true,
                downloading: false,
            },
        ),
        (
            "w3".to_owned(),
            Held {
                ready: false,
                downloading: true,
            },
        ),
    ]);
    rig.gallery.send(Command::Subscriptions);
    let tiles = rig.wait(|u| match u {
        Update::Subscriptions(tiles) => Some(tiles.clone()),
        _ => None,
    });
    let rows: Vec<_> = tiles
        .iter()
        .map(|t| (t.id.as_str(), t.installed, t.downloading))
        .collect();
    assert_eq!(
        rows,
        [
            ("w2", false, false),
            ("w3", false, true),
            ("w1", true, false)
        ]
    );
}

// GAL-18

#[tokio::test(flavor = "multi_thread")]
async fn deleting_from_the_library_unsubscribes_and_from_the_subscriptions_page_does_not() {
    let server = MockServer::start(gallery_server(|_| None)).await;
    let rig = rig(&server, true, true, no_browser);
    rig.gallery.send(Command::Start);
    rig.wait(signed_in_name);
    rig.gallery.send(Command::Deleted {
        id: "w1".into(),
        from_library: false,
    });
    rig.gallery.send(Command::Deleted {
        id: "w2".into(),
        from_library: true,
    });
    rig.gallery.send(Command::Unsubscribe { id: "w3".into() });
    // The unsubscribe events make the page read the list again.
    rig.wait(|u| matches!(u, Update::SubscriptionsChanged).then_some(()));
    rig.wait(|u| matches!(u, Update::SubscriptionsChanged).then_some(()));
    let deletes: Vec<_> = server
        .log()
        .into_iter()
        .filter(|l| l.starts_with("DELETE"))
        .collect();
    assert_eq!(
        deletes.iter().filter(|l| l.ends_with("/w2")).count(),
        1,
        "{deletes:?}"
    );
    assert!(deletes.iter().all(|l| !l.ends_with("/w1")), "{deletes:?}");
    assert!(deletes.iter().any(|l| l.ends_with("/w3")), "{deletes:?}");
}

// GAL-19

#[tokio::test(flavor = "multi_thread")]
async fn deleting_the_account_signs_out_and_a_refusal_keeps_the_session() {
    let refuse = Arc::new(std::sync::atomic::AtomicBool::new(true));
    let flag = refuse.clone();
    let server = MockServer::start(gallery_server(move |r| {
        (r.method == "DELETE" && r.target == "/api/users/@me").then(|| {
            if flag.load(std::sync::atomic::Ordering::SeqCst) {
                Response::new(500, "")
            } else {
                Response::ok(r#"{"success":true}"#)
            }
        })
    }))
    .await;
    let rig = rig(&server, true, true, no_browser);
    rig.gallery.send(Command::Start);
    rig.wait(signed_in_name);
    rig.gallery.send(Command::DeleteAccount);
    rig.wait(|u| matches!(u, Update::AccountDeleteFailed(_)).then_some(()));
    refuse.store(false, std::sync::atomic::Ordering::SeqCst);
    rig.gallery.send(Command::DeleteAccount);
    rig.wait(|u| matches!(u, Update::Session(Session::SignedOut)).then_some(()));
}

#[tokio::test(flavor = "multi_thread")]
async fn signing_out_ends_the_session() {
    let server = MockServer::start(gallery_server(|_| None)).await;
    let rig = rig(&server, true, true, no_browser);
    rig.gallery.send(Command::Start);
    rig.wait(signed_in_name);
    rig.gallery.send(Command::SignOut);
    rig.wait(|u| matches!(u, Update::Session(Session::SignedOut)).then_some(()));
    assert!(server.log().contains(&"GET /api/auth/logout".to_owned()));
}

// GAL-20

#[tokio::test(flavor = "multi_thread")]
async fn upload_needs_a_session_and_login_and_removes_the_export() {
    let server = MockServer::start(gallery_server(|r| {
        (r.method == "POST" && r.target == "/api/gallery")
            .then(|| Response::json(r#"{"id":"new","title":"t"}"#))
    }))
    .await;
    // Not signed in: refused without a request.
    let rig_out = rig(&server, false, true, no_browser);
    let zip = rig_out.root.path().join("export.zip");
    std::fs::write(&zip, b"zip").unwrap();
    assert!(!rig_out.gallery.can_upload());
    rig_out.gallery.send(Command::Upload { zip: zip.clone() });
    rig_out.wait(|u| matches!(u, Update::UploadFailed(_)).then_some(()));
    assert!(zip.exists(), "nothing was uploaded, the export stays");
    assert_eq!(server.count("POST"), 0);
    // Signed in with login enabled: uploaded and removed.
    let rig_in = rig(&server, true, true, no_browser);
    rig_in.gallery.send(Command::Start);
    rig_in.wait(signed_in_name);
    assert!(rig_in.gallery.can_upload());
    let zip = rig_in.root.path().join("export.zip");
    std::fs::write(&zip, b"zip").unwrap();
    rig_in.gallery.send(Command::Upload { zip: zip.clone() });
    rig_in.wait(|u| matches!(u, Update::UploadDone).then_some(()));
    assert!(!zip.exists(), "the export is deleted after the upload");
    assert_eq!(server.count("POST /api/gallery"), 1);
    // Release builds: signed in but login disabled.
    let rig_release = rig(&server, true, false, no_browser);
    rig_release.gallery.send(Command::Start);
    rig_release.wait(signed_in_name);
    assert!(!rig_release.gallery.can_upload());
}
