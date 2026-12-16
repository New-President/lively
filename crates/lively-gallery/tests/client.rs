//! The client against a local mock server. Nothing here leaves the machine.

mod common;

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use common::{MockServer, Request, Response};
use lively_gallery::{
    AuthProvider, GalleryClient, GalleryConfig, GalleryError, GalleryEvent, MemoryTokenStore,
    SearchQueryBuilder, TokenStore, TokensModel, WallpaperType, api_errors,
};
use tokio_util::sync::CancellationToken;

fn tokens(access: &str) -> TokensModel {
    TokensModel {
        access_token: Some(access.into()),
        refresh_token: Some("refresh-1".into()),
        provider: Some("GITHUB".into()),
        expiration: "2999-01-01T00:00:00Z".into(),
    }
}

const NEW_TOKENS: &str = r#"{"success":true,"data":{"accessToken":"new","refreshToken":"refresh-2","provider":null,"expiration":"2999-02-01T00:00:00Z"}}"#;
const ME: &str =
    r#"{"success":true,"data":{"id":"u1","displayName":"Ann","avatarUrl":"http://a/x.png"}}"#;

fn client(server: &MockServer, access: Option<&str>) -> (GalleryClient, Arc<MemoryTokenStore>) {
    let store = Arc::new(MemoryTokenStore::new());
    if let Some(access) = access {
        store.set(tokens(access)).unwrap();
    }
    let config = GalleryConfig {
        base_url: server.url.clone(),
        ..GalleryConfig::upstream()
    };
    (GalleryClient::new(config, store.clone()).unwrap(), store)
}

fn ok(data: &str) -> Response {
    Response::ok(format!(r#"{{"success":true,"data":{data}}}"#))
}

fn bearer(request: &Request) -> &str {
    request.authorization.as_deref().unwrap_or("")
}

#[tokio::test]
async fn search_sends_the_query_and_fills_links() {
    let server = MockServer::start(|_| {
        ok(r#"{"number":2,"nextPageAvailable":true,"data":[
            {"id":"w1","title":"One","isPreviewAvailable":true,"type":1,"tags":["a"]},
            {"id":"w2","title":"Two","isPreviewAvailable":false,"type":"video"}]}"#)
    })
    .await;
    let (client, _) = client(&server, Some("good"));
    let query = SearchQueryBuilder::new()
        .page(2)
        .with_search_query("a b&c")
        .build();
    let page = client.search_wallpapers(&query).await.unwrap();

    let request = &server.requests()[0];
    assert_eq!(request.method, "GET");
    assert_eq!(
        request.target,
        "/api/gallery/search?sortBy=Trending&page=2&perPage=25&query=a%20b%26c"
    );
    assert_eq!(bearer(request), "Bearer good");
    assert!(page.next_page_available);
    assert_eq!(page.number, 2);
    assert_eq!(page.data[0].kind, WallpaperType::Web);
    assert_eq!(
        page.data[0].preview.as_deref(),
        Some(format!("{}gallery/w1/preview", server.url).as_str())
    );
    assert_eq!(page.data[1].preview, None);
    assert_eq!(
        page.data[1].thumbnail.as_deref(),
        Some(format!("{}gallery/w2/thumbnail", server.url).as_str())
    );
}

#[tokio::test]
async fn every_endpoint_uses_the_upstream_method_and_path() {
    let server = MockServer::start(|r| match r.target.as_str() {
        "/api/users/@me/wallpapers" => ok(r#"[{"id":"w1"}]"#),
        "/api/gallery/w1" => ok(r#"{"id":"w1","isPreviewAvailable":true}"#),
        "/api/users/@me" if r.method == "GET" => Response::ok(ME),
        "/api/health" => Response::ok(
            r#"{"name":"api","status":"Healthy","duration":"00:00:00.01","info":[{"key":"db","status":"Healthy"}]}"#,
        ),
        _ => Response::ok(r#"{"success":true}"#),
    })
    .await;
    let (client, _) = client(&server, Some("good"));
    assert_eq!(client.get_me().await.unwrap().unwrap().display_name, "Ann");
    assert_eq!(client.get_wallpaper_subscriptions().await.unwrap().len(), 1);
    assert!(
        client
            .get_wallpaper_info("w1")
            .await
            .unwrap()
            .preview
            .is_some()
    );
    assert!(client.subscribe_to_wallpaper("w1").await.unwrap());
    assert!(client.unsubscribe_from_wallpaper("w1").await.unwrap());
    let health = client.backend_health().await.unwrap().unwrap();
    assert_eq!(health.info[0].key.as_deref(), Some("db"));
    client.delete_account().await.unwrap();

    let seen: Vec<String> = server
        .requests()
        .iter()
        .map(|r| format!("{} {}", r.method, r.target))
        .collect();
    assert_eq!(
        seen,
        [
            "GET /api/users/@me",
            "GET /api/users/@me/wallpapers",
            "GET /api/gallery/w1",
            "PUT /api/users/@me/wallpapers/w1",
            "DELETE /api/users/@me/wallpapers/w1",
            "GET /api/health",
            "DELETE /api/users/@me",
        ]
    );
    // Health is anonymous, and deleting the account forgets the tokens.
    assert_eq!(server.requests()[5].authorization, None);
    assert_eq!(client.tokens(), Some(TokensModel::default()));
}

#[tokio::test]
async fn no_token_means_no_request() {
    let server = MockServer::start(|_| Response::ok(ME)).await;
    let (client, _) = client(&server, None);
    let error = client.initialize().await.unwrap_err();
    assert!(matches!(error, GalleryError::NotLoggedIn), "{error}");
    assert!(!client.is_logged_in());
    assert!(server.requests().is_empty());
}

#[tokio::test]
async fn initialize_restores_the_session() {
    let server = MockServer::start(|_| Response::ok(ME)).await;
    let (client, _) = client(&server, Some("good"));
    let mut events = client.subscribe_events();
    client.initialize().await.unwrap();
    assert!(client.is_logged_in());
    assert_eq!(events.try_recv().unwrap(), GalleryEvent::LoggedIn);
}

/// Accepts only the token handed out by `auth/refresh`.
fn expiring(request: &Request, refresh: Response) -> Response {
    if request.target == "/api/auth/refresh" {
        refresh.delayed(Duration::from_millis(150))
    } else if bearer(request) == "Bearer new" {
        Response::ok(ME)
    } else {
        Response::new(401, "")
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn concurrent_401s_refresh_once() {
    let server = MockServer::start(|r| expiring(r, Response::ok(NEW_TOKENS))).await;
    let (client, store) = client(&server, Some("old"));
    let calls: Vec<_> = (0..8)
        .map(|_| {
            let client = client.clone();
            tokio::spawn(async move { client.get_me().await })
        })
        .collect();
    for call in calls {
        assert_eq!(call.await.unwrap().unwrap().unwrap().id, "u1");
    }
    assert_eq!(server.count("/api/auth/refresh"), 1);
    let stored = store.get().unwrap();
    assert_eq!(stored.access_token.as_deref(), Some("new"));
    assert_eq!(stored.refresh_token.as_deref(), Some("refresh-2"));
    // The provider is not part of the answer and is kept.
    assert_eq!(stored.provider.as_deref(), Some("GITHUB"));

    let refresh = server
        .requests()
        .into_iter()
        .find(|r| r.target == "/api/auth/refresh")
        .unwrap();
    assert_eq!(refresh.method, "POST");
    assert_eq!(refresh.authorization, None);
    assert!(refresh.content_type.starts_with("application/json"));
    assert_eq!(
        refresh.body_text(),
        r#"{"AccessToken":"old","RefreshToken":"refresh-1","Provider":"GITHUB","Expiration":"2999-01-01T00:00:00Z"}"#
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_failed_refresh_is_shared_and_retried_later() {
    let server = MockServer::start(|r| {
        expiring(
            r,
            Response::new(
                400,
                r#"{"success":false,"errors":["REFRESH_TOKENS_DOESNT_MATCH"]}"#,
            ),
        )
    })
    .await;
    let (client, store) = client(&server, Some("old"));
    let calls: Vec<_> = (0..6)
        .map(|_| {
            let client = client.clone();
            tokio::spawn(async move { client.get_me().await })
        })
        .collect();
    for call in calls {
        let error = call.await.unwrap().unwrap_err();
        assert!(
            error.has_api_error(api_errors::REFRESH_TOKENS_DOESNT_MATCH),
            "{error}"
        );
    }
    assert_eq!(server.count("/api/auth/refresh"), 1);
    assert_eq!(store.get().unwrap(), tokens("old"));

    // A later request is allowed to try again.
    assert!(client.get_me().await.is_err());
    assert_eq!(server.count("/api/auth/refresh"), 2);
}

#[tokio::test]
async fn a_second_401_means_expired() {
    let server = MockServer::start(|r| {
        if r.target == "/api/auth/refresh" {
            Response::ok(NEW_TOKENS)
        } else {
            Response::new(401, "")
        }
    })
    .await;
    let (client, _) = client(&server, Some("old"));
    let error = client.get_me().await.unwrap_err();
    assert!(matches!(error, GalleryError::TokensExpired), "{error}");
    assert_eq!(server.count("/api/users/@me"), 2);
    assert_eq!(server.count("/api/auth/refresh"), 1);
}

#[tokio::test]
async fn errors_are_mapped() {
    let server = MockServer::start(|r| match r.target.as_str() {
        "/api/gallery/missing" => Response::new(404, r#"{"success":false,"errors":["NOT_FOUND"]}"#),
        "/api/gallery/broken" => Response::new(500, "<html>oops</html>"),
        "/api/gallery/garbled" => Response::ok("not json"),
        "/api/gallery/empty" => Response::ok(r#"{"success":true,"data":null}"#),
        "/api/users/@me" => Response::new(503, ""),
        _ => Response::new(404, ""),
    })
    .await;
    let (client, store) = client(&server, Some("good"));
    let info = |id: &'static str| client.get_wallpaper_info(id);
    assert!(
        info("missing")
            .await
            .unwrap_err()
            .has_api_error(api_errors::NOT_FOUND)
    );
    assert!(matches!(
        info("broken").await.unwrap_err(),
        GalleryError::Status(500)
    ));
    assert!(matches!(
        info("garbled").await.unwrap_err(),
        GalleryError::Decode { status: 200, .. }
    ));
    assert!(matches!(
        info("empty").await.unwrap_err(),
        GalleryError::MissingData(200)
    ));
    // Upstream took an empty error answer for success.
    assert!(matches!(
        client.delete_account().await.unwrap_err(),
        GalleryError::Status(503)
    ));
    assert_eq!(store.get(), Some(tokens("good")));
    assert_eq!(client.backend_health().await.unwrap(), None);
}

#[tokio::test]
async fn already_subscribed_still_raises_the_event() {
    let server = MockServer::start(|_| {
        Response::new(
            400,
            r#"{"success":false,"errors":["ALREADY_SUBSCRIBED_TO_WALLPAPER"]}"#,
        )
    })
    .await;
    let (client, _) = client(&server, Some("good"));
    let mut events = client.subscribe_events();
    let error = client.subscribe_to_wallpaper("w9").await.unwrap_err();
    assert!(error.has_api_error(api_errors::ALREADY_SUBSCRIBED_TO_WALLPAPER));
    assert_eq!(
        events.try_recv().unwrap(),
        GalleryEvent::WallpaperSubscribed("w9".into())
    );
}

#[tokio::test]
async fn logout_clears_tokens_but_not_when_the_server_is_down() {
    let server = MockServer::start(|_| Response::new(500, "")).await;
    let (failing, store) = client(&server, Some("good"));
    assert!(failing.logout().await.is_err());
    assert_eq!(store.get(), Some(tokens("good")));

    let server = MockServer::start(|_| Response::ok(r#"{"success":true}"#)).await;
    let (working, store) = client(&server, Some("good"));
    let mut events = working.subscribe_events();
    assert!(working.logout().await.unwrap());
    assert_eq!(store.get(), Some(TokensModel::default()));
    assert_eq!(events.try_recv().unwrap(), GalleryEvent::LoggedOut);
    assert_eq!(server.requests()[0].target, "/api/auth/logout");
}

#[tokio::test]
async fn upload_sends_the_zip_form_and_survives_a_refresh() {
    let server = MockServer::start(|r| {
        if r.target == "/api/auth/refresh" {
            Response::ok(NEW_TOKENS)
        } else if bearer(r) == "Bearer new" {
            ok(r#"{"id":"w5","title":"Mine"}"#)
        } else {
            Response::new(401, "")
        }
    })
    .await;
    let (client, _) = client(&server, Some("old"));
    let dir = tempfile::tempdir().unwrap();
    let zip = dir.path().join("x.zip");
    std::fs::write(&zip, b"PK-archive-bytes").unwrap();
    assert_eq!(client.upload_wallpaper(&zip).await.unwrap().id, "w5");

    let uploads: Vec<Request> = server
        .requests()
        .into_iter()
        .filter(|r| r.target == "/api/gallery")
        .collect();
    assert_eq!(uploads.len(), 2);
    for upload in uploads {
        assert_eq!(upload.method, "POST");
        assert!(upload.content_type.starts_with("multipart/form-data"));
        let body = upload.body_text();
        assert!(
            body.contains(r#"name="zip"; filename="lively.zip""#),
            "{body}"
        );
        assert!(body.contains("application/zip"));
        assert!(body.contains("PK-archive-bytes"));
    }
}

fn payload() -> Vec<u8> {
    (0..300_000u32).map(|i| (i % 251) as u8).collect()
}

#[tokio::test]
async fn download_reports_progress() {
    for sized in [true, false] {
        let server = MockServer::start(move |_| {
            let response = Response::ok(payload());
            if sized {
                response
            } else {
                response.without_length()
            }
        })
        .await;
        let (client, _) = client(&server, Some("good"));
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("w.zip");
        let mut seen = Vec::new();
        client
            .download_wallpaper("w1", &file, &CancellationToken::new(), |p| seen.push(p))
            .await
            .unwrap();
        assert_eq!(server.requests()[0].target, "/api/gallery/w1/download");
        assert_eq!(std::fs::read(&file).unwrap(), payload());
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 1);

        let total = sized.then_some(300_000);
        assert_eq!(
            (seen[0].percent, seen[0].downloaded, seen[0].total),
            (0, 0, total)
        );
        let last = seen.last().unwrap();
        assert_eq!(
            (last.percent, last.downloaded, last.total),
            (100, 300_000, Some(300_000))
        );
        assert!(seen.windows(2).all(|w| w[0].downloaded <= w[1].downloaded));
    }
}

#[tokio::test]
async fn cancelled_download_leaves_no_file() {
    let server = MockServer::start(|_| Response::ok(payload()).stall_after(10_000)).await;
    let (client, _) = client(&server, Some("good"));
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("w.zip");
    let cancel = CancellationToken::new();
    let result = client
        .download_wallpaper("w1", &file, &cancel, |p| {
            if p.downloaded > 0 {
                cancel.cancel();
            }
        })
        .await;
    assert!(matches!(result, Err(GalleryError::Cancelled)));
    assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 0);
}

#[tokio::test]
async fn failed_download_keeps_the_old_file() {
    let server =
        MockServer::start(|_| Response::new(404, r#"{"success":false,"errors":["NOT_FOUND"]}"#))
            .await;
    let (client, _) = client(&server, Some("good"));
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("w.zip");
    std::fs::write(&file, b"previous").unwrap();
    let error = client
        .download_wallpaper("w1", &file, &CancellationToken::new(), |_| {})
        .await
        .unwrap_err();
    assert!(error.has_api_error(api_errors::NOT_FOUND));
    assert_eq!(std::fs::read(&file).unwrap(), b"previous");
}

fn free_port() -> u16 {
    std::net::TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port()
}

async fn browser_get(port: u16, target: &str) -> String {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let mut stream = tokio::net::TcpStream::connect(("127.0.0.1", port))
        .await
        .unwrap();
    let request = format!("GET {target} HTTP/1.1\r\nHost: 127.0.0.1\r\n\r\n");
    stream.write_all(request.as_bytes()).await.unwrap();
    let mut answer = String::new();
    stream.read_to_string(&mut answer).await.unwrap();
    answer
}

#[tokio::test]
async fn sign_in_through_the_browser_redirect() {
    let server = MockServer::start(|r| {
        if r.target.starts_with("/api/auth/google-token") {
            Response::ok(NEW_TOKENS)
        } else {
            Response::ok(ME)
        }
    })
    .await;
    let port = free_port();
    let store = Arc::new(MemoryTokenStore::new());
    let config = GalleryConfig {
        base_url: server.url.trim_end_matches('/').into(),
        callback_port: port,
        github_auth_url: "http://example.invalid/authorize".into(),
        ..GalleryConfig::upstream()
    };
    let client = GalleryClient::new(config, store.clone()).unwrap();

    let (opened, url) = tokio::sync::oneshot::channel();
    let browser = tokio::spawn(async move {
        let url: String = url.await.unwrap();
        // A spare connection that sends nothing must not block the callback.
        let spare = tokio::net::TcpStream::connect(("127.0.0.1", port))
            .await
            .unwrap();
        assert!(
            browser_get(port, "/favicon.ico")
                .await
                .starts_with("HTTP/1.1 404")
        );
        let page = browser_get(port, "/signin-oidc-github?code=ab%2Fcd").await;
        assert!(page.ends_with("Authenticated. You can close this window now"));
        drop(spare);
        url
    });
    let code = client
        .request_code(
            AuthProvider::Github,
            |url| opened.send(url.to_string()).unwrap(),
            &CancellationToken::new(),
        )
        .await
        .unwrap();
    assert_eq!(code, "ab/cd");
    assert_eq!(browser.await.unwrap(), "http://example.invalid/authorize");

    let mut events = client.subscribe_events();
    client
        .authenticate(AuthProvider::Github, &code)
        .await
        .unwrap();
    assert_eq!(events.try_recv().unwrap(), GalleryEvent::LoggedIn);
    assert!(client.is_logged_in());
    assert_eq!(
        server.requests()[0].target,
        "/api/auth/google-token?code=ab%2Fcd&provider=GITHUB"
    );
    assert_eq!(server.requests()[0].authorization, None);
    assert_eq!(store.get().unwrap().provider.as_deref(), Some("GITHUB"));
}

#[tokio::test]
async fn a_new_sign_in_replaces_the_waiting_one() {
    let server = MockServer::start(|_| Response::ok(ME)).await;
    let config = GalleryConfig {
        base_url: server.url.clone(),
        callback_port: free_port(),
        ..GalleryConfig::upstream()
    };
    let client = GalleryClient::new(config, Arc::new(MemoryTokenStore::new())).unwrap();
    let opened = Arc::new(AtomicUsize::new(0));
    let wait = |provider, cancel: CancellationToken| {
        let client = client.clone();
        let opened = opened.clone();
        tokio::spawn(async move {
            client
                .request_code(
                    provider,
                    |_| {
                        opened.fetch_add(1, Ordering::SeqCst);
                    },
                    &cancel,
                )
                .await
        })
    };
    let first = wait(AuthProvider::Google, CancellationToken::new());
    while opened.load(Ordering::SeqCst) < 1 {
        tokio::task::yield_now().await;
    }
    let cancel = CancellationToken::new();
    let second = wait(AuthProvider::Github, cancel.clone());
    assert!(matches!(first.await.unwrap(), Err(GalleryError::Cancelled)));
    while opened.load(Ordering::SeqCst) < 2 {
        tokio::task::yield_now().await;
    }
    cancel.cancel();
    assert!(matches!(
        second.await.unwrap(),
        Err(GalleryError::Cancelled)
    ));
}
