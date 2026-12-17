//! What the gallery pages are built on: configuration, session restore, the
//! paged collection, downloads and installs, the restore dialog's list, the
//! subscriptions page, the account and upload. A mock server only; nothing
//! here leaves the machine.

mod common;

use std::io::Write;
use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, SystemTime};

use common::{MockServer, Response};
use lively_gallery::{
    DiskCache, Downloads, FileTokenStore, GalleryClient, GalleryConfig, GalleryError, GalleryEvent,
    GalleryPager, InstallDirs, MemoryTokenStore, RESTORE_DELAY, TokenStore, TokensModel,
    progress_text, restore_candidates,
};

const ME: &str =
    r#"{"success":true,"data":{"id":"u1","displayName":"Ann","avatarUrl":"http://a/x.png"}}"#;

fn tokens() -> TokensModel {
    TokensModel {
        access_token: Some("good".into()),
        refresh_token: Some("refresh-1".into()),
        provider: Some("GITHUB".into()),
        expiration: "2999-01-01T00:00:00Z".into(),
    }
}

fn client_with(server: &MockServer, signed_in: bool, login_enabled: bool) -> GalleryClient {
    let store = Arc::new(MemoryTokenStore::new());
    if signed_in {
        store.set(tokens()).unwrap();
    }
    let config = GalleryConfig {
        base_url: server.url.clone(),
        login_enabled,
        ..GalleryConfig::upstream()
    };
    GalleryClient::new(config, store).unwrap()
}

async fn signed_in(server: &MockServer) -> GalleryClient {
    let client = client_with(server, true, true);
    client.initialize().await.unwrap();
    client
}

fn ok(data: &str) -> Response {
    Response::ok(format!(r#"{{"success":true,"data":{data}}}"#))
}

// GAL-01, GAL-02

#[test]
fn upstream_configuration() {
    let config = GalleryConfig::upstream();
    assert_eq!(config.base_url, "http://api.livelywallpaper.net/api/");
    assert_eq!(config.callback_port, 43821);
    assert!(
        config
            .google_auth_url
            .contains("redirect_uri=http://127.0.0.1:43821/signin-oidc&")
    );
    assert!(
        config
            .github_auth_url
            .ends_with("redirect_uri=http://127.0.0.1:43821/signin-oidc-github&scope=user:email")
    );
    // Release builds show "Coming soon" instead of the sign-in buttons.
    assert_eq!(config.login_enabled, cfg!(debug_assertions));
}

#[tokio::test]
async fn requests_go_below_the_configured_base() {
    let server = MockServer::start(|_| Response::ok(ME)).await;
    let client = client_with(&server, true, true);
    client.get_me().await.unwrap();
    assert_eq!(server.requests()[0].target, "/api/users/@me");
    assert_eq!(client.config().base_url, server.url);
}

// GAL-05: the file the caller hands over

#[test]
fn tokens_live_in_tokens_dat_of_the_data_directory() {
    let dir = tempfile::tempdir().unwrap();
    let paths = lively_common::CommonPaths::new(dir.path(), dir.path().join("tmp"));
    assert_eq!(paths.tokens_path, dir.path().join("Tokens.dat"));
    let store = FileTokenStore::new(&paths.tokens_path);
    store.set(tokens()).unwrap();
    assert!(dir.path().join("Tokens.dat").is_file());
    // An existing file is reused by a new store, as after a restart.
    assert_eq!(
        FileTokenStore::new(&paths.tokens_path).get(),
        Some(tokens())
    );
}

// GAL-06

#[tokio::test]
async fn a_stored_session_is_restored_and_a_missing_or_expired_one_skipped() {
    let server = MockServer::start(|_| Response::ok(ME)).await;
    let client = client_with(&server, true, true);
    let mut events = client.subscribe_events();
    assert!(client.restore_session().await);
    assert_eq!(events.try_recv().unwrap(), GalleryEvent::LoggedIn);
    assert_eq!(client.current_user().unwrap().display_name, "Ann");

    let server = MockServer::start(|_| Response::ok(ME)).await;
    let client = client_with(&server, false, true);
    assert!(!client.restore_session().await);
    assert!(server.requests().is_empty(), "no token, no request");

    // The server refuses the token and the refresh.
    let server = MockServer::start(|_| Response::new(401, "")).await;
    let client = client_with(&server, true, true);
    let mut events = client.subscribe_events();
    assert!(!client.restore_session().await);
    assert!(!client.is_logged_in());
    assert!(events.try_recv().is_err());
}

// GAL-12

fn search_page(target: &str) -> Response {
    let page: u32 = target
        .split("page=")
        .nth(1)
        .and_then(|rest| rest.split('&').next())
        .unwrap()
        .parse()
        .unwrap();
    let count = [10, 3, 0][page as usize];
    let items: Vec<String> = (0..count)
        .map(|i| {
            format!(
                r#"{{"id":"p{page}-{i}","title":"t","isPreviewAvailable":{}}}"#,
                i == 0
            )
        })
        .collect();
    ok(&format!(
        r#"{{"number":{page},"nextPageAvailable":{},"data":[{}]}}"#,
        count == 10,
        items.join(",")
    ))
}

#[tokio::test]
async fn the_collection_loads_newest_first_ten_at_a_time_until_a_page_is_empty() {
    let server = MockServer::start(|r| search_page(&r.target)).await;
    let client = client_with(&server, true, true);
    let mut pager = GalleryPager::new();
    assert!(pager.has_more());

    let first = pager.load_next(&client, |id| id == "p0-3").await.unwrap();
    assert_eq!(first.len(), 10);
    assert_eq!(pager.count(), 10);
    assert!(first[3].installed && !first[4].installed);
    // Preview when there is one, else the thumbnail.
    assert!(
        first[0]
            .image_url()
            .unwrap()
            .ends_with("/gallery/p0-0/preview")
    );
    assert!(
        first[1]
            .image_url()
            .unwrap()
            .ends_with("/gallery/p0-1/thumbnail")
    );

    assert_eq!(pager.load_next(&client, |_| false).await.unwrap().len(), 3);
    assert_eq!(pager.count(), 13);
    assert!(pager.has_more());
    assert!(
        pager
            .load_next(&client, |_| false)
            .await
            .unwrap()
            .is_empty()
    );
    assert!(!pager.has_more());
    assert_eq!(pager.count(), 13);

    let targets: Vec<String> = server.requests().into_iter().map(|r| r.target).collect();
    assert_eq!(
        targets,
        [
            "/api/gallery/search?sortBy=Newest&page=0&perPage=10",
            "/api/gallery/search?sortBy=Newest&page=1&perPage=10",
            "/api/gallery/search?sortBy=Newest&page=2&perPage=10",
        ]
    );

    pager.reset();
    assert!(pager.has_more() && pager.count() == 0);
    pager.load_next(&client, |_| false).await.unwrap();
    assert!(server.requests().last().unwrap().target.contains("page=0&"));
}

#[tokio::test]
async fn a_failed_page_is_an_error_and_the_counter_moves_on() {
    let server = MockServer::start(|r| {
        if r.target.contains("page=0") {
            Response::new(500, "")
        } else {
            search_page(&r.target)
        }
    })
    .await;
    let client = client_with(&server, true, true);
    let mut pager = GalleryPager::new();
    assert!(pager.load_next(&client, |_| false).await.is_err());
    assert_eq!(pager.count(), 0);
    assert_eq!(pager.load_next(&client, |_| false).await.unwrap().len(), 3);
}

// GAL-13

fn set_accessed(path: &Path, ago: Duration) {
    let file = std::fs::File::options().write(true).open(path).unwrap();
    file.set_times(std::fs::FileTimes::new().set_accessed(SystemTime::now() - ago))
        .unwrap();
}

const HOUR: Duration = Duration::from_secs(3600);

#[tokio::test]
async fn pictures_are_cached_for_twelve_hours() {
    let server = MockServer::start(|_| Response::ok(b"PICTURE".to_vec())).await;
    let dir = tempfile::tempdir().unwrap();
    let cache_dir = dir.path().join("Lively Wallpaper").join("gallery");
    let cache = DiskCache::new(&cache_dir).unwrap();
    assert!(cache_dir.is_dir(), "the folder is created");
    let url = format!("{}gallery/w1/preview", server.url);

    let file = cache.get_file(&url).await.unwrap();
    assert_eq!(std::fs::read(&file).unwrap(), b"PICTURE");
    assert_eq!(file.parent().unwrap(), cache_dir);
    assert_eq!(cache.get_file(&url).await.unwrap(), file);
    assert_eq!(
        server.requests().len(),
        1,
        "a fresh file is not fetched again"
    );

    let one_minute = Duration::from_secs(60);
    set_accessed(&file, 12 * HOUR - one_minute);
    cache.get_file(&url).await.unwrap();
    assert_eq!(server.requests().len(), 1, "11h 59m old is still fresh");

    set_accessed(&file, 12 * HOUR + one_minute);
    cache.get_file(&url).await.unwrap();
    assert_eq!(server.requests().len(), 2, "12h 1m old is fetched again");
    assert_eq!(
        std::fs::read_dir(&cache_dir).unwrap().count(),
        1,
        "no .part left"
    );
}

#[test]
fn gallery_cache_uses_the_selected_profile() {
    use lively_common::identity::{Environment, Identity, Profile};

    let root = tempfile::tempdir().unwrap();
    let environment = Environment {
        local_app_data: Some(root.path().join("local").into_os_string()),
        temp: root.path().join("os-temp"),
        data_dir: None,
    };
    for (identity, folder) in [
        (Identity::Rust, "Lively Wallpaper Rust"),
        (Identity::Upstream, "Lively Wallpaper"),
    ] {
        let profile = Profile::resolve_with(None, identity, &environment).unwrap();
        let expected = environment.temp.join(folder).join("gallery");
        let cache = DiskCache::new(DiskCache::profile_dir(&profile)).unwrap();
        assert_eq!(cache.dir(), expected);
        assert!(expected.is_dir());

        let data = root.path().join("explicit");
        let profile = Profile::resolve_with(Some(&data), identity, &environment).unwrap();
        assert_eq!(
            DiskCache::profile_dir(&profile),
            data.join("temp").join(folder).join("gallery")
        );
    }
}

#[tokio::test]
async fn expired_pictures_are_swept_at_start_and_on_request() {
    let dir = tempfile::tempdir().unwrap();
    let (old, fresh) = (dir.path().join("old"), dir.path().join("fresh"));
    std::fs::write(&old, "x").unwrap();
    std::fs::write(&fresh, "x").unwrap();
    set_accessed(&old, 13 * HOUR);
    set_accessed(&fresh, HOUR);
    let cache = DiskCache::new(dir.path()).unwrap();
    assert!(!old.exists() && fresh.exists());

    set_accessed(&fresh, 24 * HOUR);
    cache.remove_expired();
    assert!(!fresh.exists());
}

#[tokio::test]
async fn a_failed_picture_download_is_an_error_and_caches_nothing() {
    let server = MockServer::start(|_| Response::new(404, "no")).await;
    let dir = tempfile::tempdir().unwrap();
    let cache = DiskCache::new(dir.path()).unwrap();
    assert!(cache.get_file(&format!("{}x", server.url)).await.is_err());
    assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 0);
}

// GAL-14, GAL-15, GAL-16

fn zip_of(entries: &[(&str, &[u8])]) -> Vec<u8> {
    let mut writer = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    for (name, data) in entries {
        writer
            .start_file(
                *name,
                zip::write::SimpleFileOptions::default()
                    .compression_method(zip::CompressionMethod::Stored),
            )
            .unwrap();
        writer.write_all(data).unwrap();
    }
    writer.finish().unwrap().into_inner()
}

const INFO: &[u8] = br#"{"AppVersion":"2.0.0.0","Title":"Rain","Type":1,"FileName":"rain.mp4","Id":"stale","FutureField":7}"#;

fn dirs(root: &Path) -> InstallDirs {
    InstallDirs {
        temp_dir: root.join("temp"),
        wallpaper_dir: root.join("lib"),
    }
}

fn file_count(dir: &Path) -> usize {
    std::fs::read_dir(dir).map_or(0, Iterator::count)
}

fn download_server(archive: Vec<u8>) -> impl Fn(&common::Request) -> Response + Send + Sync {
    move |r| {
        if r.target.ends_with("/download") {
            Response::ok(archive.clone())
        } else {
            Response::ok(r#"{"success":true}"#)
        }
    }
}

#[tokio::test]
async fn a_download_is_subscribed_unpacked_stamped_and_cleaned_up() {
    let archive = zip_of(&[("LivelyInfo.json", INFO), ("rain.mp4", &[7u8; 2_500_000])]);
    let server = MockServer::start(download_server(archive)).await;
    let client = signed_in(&server).await;
    let root = tempfile::tempdir().unwrap();
    let mut texts = Vec::new();
    let installed = Downloads::new()
        .install(&client, "w1", &dirs(root.path()), |p| {
            texts.push(progress_text(&p))
        })
        .await
        .unwrap();

    let targets: Vec<String> = server
        .requests()
        .iter()
        .skip(1) // initialize
        .map(|r| format!("{} {}", r.method, r.target))
        .collect();
    assert_eq!(
        targets,
        [
            "PUT /api/users/@me/wallpapers/w1",
            "GET /api/gallery/w1/download"
        ]
    );
    assert_eq!(installed.id, "w1");
    assert_eq!(
        installed.folder.parent().unwrap(),
        root.path().join("lib").join("wallpapers")
    );
    assert_eq!(file_count(&root.path().join("lib").join("wallpapers")), 1);
    assert_eq!(
        std::fs::read(installed.folder.join("rain.mp4"))
            .unwrap()
            .len(),
        2_500_000
    );
    let info: serde_json::Value =
        serde_json::from_slice(&std::fs::read(installed.folder.join("LivelyInfo.json")).unwrap())
            .unwrap();
    assert_eq!(info["Id"], "w1", "the gallery id replaces the packaged one");
    assert_eq!(info["Title"], "Rain");
    assert_eq!(info["FutureField"], 7, "unknown fields survive");
    assert_eq!(
        file_count(&root.path().join("temp")),
        0,
        "the temporary zip is deleted"
    );
    assert_eq!(texts.first().unwrap(), "0/2.38 MB");
    assert_eq!(texts.last().unwrap(), "2.38/2.38 MB");
}

#[tokio::test]
async fn a_failed_subscription_does_not_stop_the_download() {
    let archive = zip_of(&[("LivelyInfo.json", INFO)]);
    let server = MockServer::start(move |r| {
        if r.method == "PUT" {
            Response::new(500, "")
        } else if r.target.ends_with("/download") {
            Response::ok(archive.clone())
        } else {
            Response::ok(ME)
        }
    })
    .await;
    let client = signed_in(&server).await;
    let root = tempfile::tempdir().unwrap();
    Downloads::new()
        .install(&client, "w1", &dirs(root.path()), |_| {})
        .await
        .unwrap();
    assert_eq!(file_count(&root.path().join("lib").join("wallpapers")), 1);
}

#[tokio::test]
async fn cancelling_half_way_leaves_nothing_behind() {
    let archive = zip_of(&[("LivelyInfo.json", INFO), ("big.bin", &vec![1u8; 400_000])]);
    let server = MockServer::start(move |r| {
        if r.target.ends_with("/download") {
            Response::ok(archive.clone()).stall_after(20_000)
        } else {
            Response::ok(r#"{"success":true}"#)
        }
    })
    .await;
    let client = signed_in(&server).await;
    let root = tempfile::tempdir().unwrap();
    let downloads = Downloads::new();
    assert!(!downloads.cancel("w1"), "nothing to cancel yet");
    let mut cancelled_by_us = false;
    let result = downloads
        .install(&client, "w1", &dirs(root.path()), |p| {
            if p.downloaded > 0 && !cancelled_by_us {
                assert!(downloads.is_downloading("w1"));
                cancelled_by_us = downloads.cancel("w1");
            }
        })
        .await;
    assert!(cancelled_by_us);
    assert!(matches!(result, Err(GalleryError::Cancelled)), "{result:?}");
    assert!(!downloads.is_downloading("w1"));
    assert_eq!(
        file_count(&root.path().join("temp")),
        0,
        "no zip and no .part"
    );
    assert_eq!(file_count(&root.path().join("lib").join("wallpapers")), 0);
}

#[tokio::test]
async fn cancel_all_stops_every_download_and_one_id_runs_once() {
    let archive = zip_of(&[("LivelyInfo.json", INFO)]);
    let server = MockServer::start(move |r| {
        if r.target.ends_with("/download") {
            Response::ok(archive.clone()).stall_after(10)
        } else {
            Response::ok(r#"{"success":true}"#)
        }
    })
    .await;
    let client = signed_in(&server).await;
    let root = tempfile::tempdir().unwrap();
    let downloads = Downloads::new();
    let dirs = dirs(root.path());
    let (a, b, c) = tokio::join!(
        downloads.install(&client, "w1", &dirs, |_| {}),
        downloads.install(&client, "w2", &dirs, |_| {}),
        async {
            tokio::time::sleep(Duration::from_millis(400)).await;
            let again = downloads.install(&client, "w1", &dirs, |_| {}).await;
            let mut running = downloads.downloading_ids();
            running.sort();
            assert_eq!(running, ["w1", "w2"]);
            downloads.cancel_all();
            again
        }
    );
    assert!(matches!(c, Err(GalleryError::AlreadyDownloading(id)) if id == "w1"));
    assert!(matches!(a, Err(GalleryError::Cancelled)), "{a:?}");
    assert!(matches!(b, Err(GalleryError::Cancelled)), "{b:?}");
    assert!(downloads.downloading_ids().is_empty());
}

#[tokio::test]
async fn an_archive_that_is_not_a_lively_package_is_rejected() {
    for (name, bytes) in [
        ("plain zip", zip_of(&[("readme.txt", b"hi".as_slice())])),
        (
            "info in a subfolder",
            zip_of(&[("inner/LivelyInfo.json", INFO)]),
        ),
        ("not an archive", b"this is not a zip".to_vec()),
    ] {
        let server = MockServer::start(download_server(bytes)).await;
        let client = signed_in(&server).await;
        let root = tempfile::tempdir().unwrap();
        let result = Downloads::new()
            .install(&client, "w1", &dirs(root.path()), |_| {})
            .await;
        assert!(
            matches!(result, Err(GalleryError::NotWallpaperPackage)),
            "{name}: {result:?}"
        );
        assert_eq!(
            file_count(&root.path().join("lib").join("wallpapers")),
            0,
            "{name}"
        );
        assert_eq!(file_count(&root.path().join("temp")), 0, "{name}");
    }
}

#[tokio::test]
async fn a_package_with_broken_info_is_removed_again() {
    let archive = zip_of(&[("LivelyInfo.json", b"{ not json"), ("a.txt", b"a")]);
    let server = MockServer::start(download_server(archive)).await;
    let client = signed_in(&server).await;
    let root = tempfile::tempdir().unwrap();
    let result = Downloads::new()
        .install(&client, "w1", &dirs(root.path()), |_| {})
        .await;
    assert!(
        matches!(result, Err(GalleryError::Install(_))),
        "{result:?}"
    );
    assert_eq!(file_count(&root.path().join("lib").join("wallpapers")), 0);
    assert_eq!(file_count(&root.path().join("temp")), 0);
}

#[tokio::test]
async fn a_server_error_is_reported_and_leaves_nothing() {
    let server = MockServer::start(|r| {
        if r.target.ends_with("/download") {
            Response::new(404, r#"{"success":false,"errors":["NOT_FOUND"]}"#)
        } else {
            Response::ok(r#"{"success":true}"#)
        }
    })
    .await;
    let client = signed_in(&server).await;
    let root = tempfile::tempdir().unwrap();
    let result = Downloads::new()
        .install(&client, "w1", &dirs(root.path()), |_| {})
        .await;
    assert!(matches!(result, Err(GalleryError::Api(_))), "{result:?}");
    assert_eq!(file_count(&root.path().join("temp")), 0);
    assert!(
        Downloads::new()
            .install(&client, "../x", &dirs(root.path()), |_| {})
            .await
            .is_err()
    );
}

// GAL-11, GAL-17

const SUBSCRIPTIONS: &str =
    r#"[{"id":"w1","title":"a"},{"id":"w2","title":"b"},{"id":"w3","title":"c"}]"#;

fn subscription_server() -> impl Fn(&common::Request) -> Response + Send + Sync {
    |r| match r.target.as_str() {
        "/api/users/@me/wallpapers" => ok(SUBSCRIPTIONS),
        _ => Response::ok(ME),
    }
}

#[tokio::test]
async fn the_restore_dialog_lists_subscriptions_missing_from_the_library() {
    assert_eq!(RESTORE_DELAY, Duration::from_millis(3500));
    let server = MockServer::start(subscription_server()).await;
    let client = signed_in(&server).await;
    let started = std::time::Instant::now();
    let missing = restore_candidates(&client, Duration::from_millis(200), |id| id == "w2")
        .await
        .unwrap();
    assert!(started.elapsed() >= Duration::from_millis(200));
    let ids: Vec<&str> = missing.iter().map(|d| d.id.as_str()).collect();
    assert_eq!(ids, ["w1", "w3"]);
    assert!(
        restore_candidates(&client, Duration::ZERO, |_| true)
            .await
            .unwrap()
            .is_empty()
    );
}

#[tokio::test]
async fn nothing_is_offered_when_the_user_signed_out_meanwhile() {
    let server = MockServer::start(subscription_server()).await;
    let client = client_with(&server, true, true); // tokens, but never signed in
    let missing = restore_candidates(&client, Duration::ZERO, |_| false)
        .await
        .unwrap();
    assert!(missing.is_empty());
    assert!(server.requests().is_empty());
}

#[tokio::test]
async fn subscriptions_come_not_installed_first_with_their_state() {
    let server = MockServer::start(subscription_server()).await;
    let client = signed_in(&server).await;
    let items = client
        .subscription_items(|id| match id {
            "w1" => Some((true, false)),
            "w3" => Some((false, true)),
            _ => None,
        })
        .await
        .unwrap();
    let rows: Vec<(&str, bool, bool)> = items
        .iter()
        .map(|i| (i.dto.id.as_str(), i.installed, i.downloading))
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

#[tokio::test]
async fn deleting_from_the_library_unsubscribes_and_from_the_subscriptions_page_does_not() {
    let server = MockServer::start(|r| {
        if r.method == "DELETE" && r.target.ends_with("/fail") {
            Response::new(500, "")
        } else {
            Response::ok(ME)
        }
    })
    .await;
    let client = signed_in(&server).await;
    let deletes = || {
        server
            .requests()
            .iter()
            .filter(|r| r.method == "DELETE")
            .count()
    };

    assert!(!client.unsubscribe_deleted("w1", false).await);
    assert!(!client.unsubscribe_deleted("", true).await);
    assert_eq!(deletes(), 0);

    assert!(client.unsubscribe_deleted("w1", true).await);
    assert_eq!(deletes(), 1);
    assert_eq!(
        server.requests().last().unwrap().target,
        "/api/users/@me/wallpapers/w1"
    );

    // A failure is only logged.
    assert!(!client.unsubscribe_deleted("fail", true).await);
    assert_eq!(deletes(), 2);

    let signed_out = client_with(&server, true, true);
    assert!(!signed_out.unsubscribe_deleted("w1", true).await);
    assert_eq!(deletes(), 2, "not signed in, no request");
}

// GAL-19

#[tokio::test]
async fn deleting_the_account_signs_out_and_a_refusal_keeps_the_session() {
    let server = MockServer::start(|r| {
        if r.method == "DELETE" {
            Response::ok(r#"{"success":true}"#)
        } else {
            Response::ok(ME)
        }
    })
    .await;
    let client = signed_in(&server).await;
    let mut events = client.subscribe_events();
    let user = client.current_user().unwrap();
    assert_eq!(
        (user.display_name.as_str(), user.avatar_url.as_deref()),
        ("Ann", Some("http://a/x.png"))
    );
    client.delete_account().await.unwrap();
    assert!(client.current_user().is_none() && !client.is_logged_in());
    assert_eq!(events.try_recv().unwrap(), GalleryEvent::LoggedOut);

    let server = MockServer::start(|r| {
        if r.method == "DELETE" {
            Response::new(400, r#"{"success":false,"errors":["SOMETHING_WRONG"]}"#)
        } else {
            Response::ok(ME)
        }
    })
    .await;
    let client = signed_in(&server).await;
    let error = client.delete_account().await.unwrap_err();
    assert!(error.has_api_error("SOMETHING_WRONG"), "{error}");
    assert!(
        client.is_logged_in(),
        "the account page can show the error dialog"
    );
}

// GAL-20

#[tokio::test]
async fn upload_needs_a_debug_build_and_a_session_and_removes_the_export() {
    let server = MockServer::start(|r| {
        if r.method == "POST" {
            ok(r#"{"id":"new1","title":"Rain"}"#)
        } else {
            Response::ok(ME)
        }
    })
    .await;
    let signed_out = client_with(&server, true, true);
    assert!(!signed_out.can_upload());
    let release = client_with(&server, true, false);
    release.initialize().await.unwrap();
    assert!(
        !release.can_upload(),
        "the gallery is off in release builds"
    );
    let client = signed_in(&server).await;
    assert!(client.can_upload());

    let dir = tempfile::tempdir().unwrap();
    let export = dir.path().join("export.zip");
    std::fs::write(&export, zip_of(&[("LivelyInfo.json", INFO)])).unwrap();
    let dto = client.upload_and_remove(&export).await.unwrap();
    assert_eq!(dto.id, "new1");
    assert!(!export.exists());
    let post = server
        .requests()
        .into_iter()
        .find(|r| r.method == "POST")
        .unwrap();
    assert_eq!(post.target, "/api/gallery");
    assert!(post.content_type.starts_with("multipart/form-data"));
    assert!(
        post.body_text()
            .contains(r#"name="zip"; filename="lively.zip""#)
    );

    // A failed upload still removes the export.
    let failing = MockServer::start(|r| {
        if r.method == "POST" {
            Response::new(500, "")
        } else {
            Response::ok(ME)
        }
    })
    .await;
    let client = signed_in(&failing).await;
    std::fs::write(&export, b"zip").unwrap();
    assert!(client.upload_and_remove(&export).await.is_err());
    assert!(!export.exists());
}
