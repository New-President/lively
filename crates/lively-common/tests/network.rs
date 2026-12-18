use lively_common::network::*;
use std::{
    io::{Read, Write},
    net::TcpListener,
    path::Path,
    sync::atomic::AtomicBool,
    time::Duration,
};
fn server(responses: Vec<String>) -> (String, std::thread::JoinHandle<()>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = format!("http://{}", listener.local_addr().unwrap());
    let worker = std::thread::spawn(move || {
        for response in responses {
            let (mut socket, _) = listener.accept().unwrap();
            read_request(&mut socket);
            socket.write_all(response.as_bytes()).unwrap();
        }
    });
    (address, worker)
}
fn response(status: &str, headers: &str, body: &str) -> String {
    format!(
        "HTTP/1.1 {status}\r\n{headers}Content-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    )
}
#[test]
// PARITY: UPD-09 ML-01 (model/utility portion; consumers have separate integration tests).
fn downloads_follow_cross_host_redirects() {
    let (target, target_worker) = server(vec![response("200 OK", "", "fixture download")]);
    let target = target.replace("127.0.0.1", "localhost");
    let (source, source_worker) = server(vec![response(
        "302 Found",
        &format!("Location: {target}/asset\r\n"),
        "",
    )]);
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("download");
    HttpDownloadService::default()
        .download_file(
            &format!("{source}/release"),
            &path,
            &AtomicBool::new(false),
            |_, _| {},
        )
        .unwrap();
    source_worker.join().unwrap();
    target_worker.join().unwrap();
    assert_eq!(std::fs::read_to_string(path).unwrap(), "fixture download");
}
#[test]
fn json_follows_relative_redirects() {
    let (address, worker) = server(vec![
        response("307 Temporary Redirect", "Location: /next\r\n", ""),
        response(
            "200 OK",
            "Content-Type: application/json\r\n",
            r#"{"redirected":true}"#,
        ),
    ]);
    let value: serde_json::Value = HttpDownloadService::default()
        .get_json(&format!("{address}/start"))
        .unwrap();
    worker.join().unwrap();
    assert_eq!(value["redirected"], true);
}
#[test]
fn unsafe_redirect_policy_and_redirect_limit() {
    let secure = url::Url::parse("https://release.example/asset").unwrap();
    assert!(redirect_target(&secure, "http://127.0.0.1/payload").is_err());
    assert!(redirect_target(&secure, "https://cdn.example/asset").is_ok());
    assert!(redirect_target(&secure, "/relative").is_ok());
    assert!(redirect_target(&secure, "file:///C:/payload").is_err());
    assert!(redirect_target(&secure, "https://user:password@cdn.example/a").is_err());
    let (address, worker) = server(
        (0..11)
            .map(|_| response("302 Found", "Location: /loop\r\n", ""))
            .collect(),
    );
    let result: lively_common::Result<serde_json::Value> =
        HttpDownloadService::default().get_json(&format!("{address}/loop"));
    assert!(result.unwrap_err().to_string().contains("redirect limit"));
    worker.join().unwrap();
    let (address, worker) = server(vec![response(
        "302 Found",
        "Location: file:///C:/payload\r\n",
        "",
    )]);
    let result: lively_common::Result<serde_json::Value> =
        HttpDownloadService::default().get_json(&address);
    assert!(result.unwrap_err().to_string().contains("unsafe redirect"));
    worker.join().unwrap();
}
#[test]
// PARITY: UPD-09 (model/utility portion; consumers have separate integration tests).
fn stalled_response_body_obeys_read_timeout_and_preserves_old_file() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = format!("http://{}/stall", listener.local_addr().unwrap());
    let worker = std::thread::spawn(move || {
        let (mut socket, _) = listener.accept().unwrap();
        read_request(&mut socket);
        socket
            .write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 100\r\nConnection: close\r\n\r\nx")
            .unwrap();
        std::thread::sleep(Duration::from_millis(500));
    });
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("download");
    std::fs::write(&path, b"old contents").unwrap();
    let service = HttpDownloadService::with_timeouts(HttpTimeouts {
        connect: Duration::from_secs(1),
        read: Duration::from_millis(50),
        total: Duration::from_secs(3),
    });
    let start = std::time::Instant::now();
    let error = service
        .download_file(&address, &path, &AtomicBool::new(false), |_, _| {})
        .unwrap_err();
    let elapsed = start.elapsed();
    worker.join().unwrap();
    assert!(
        elapsed < Duration::from_secs(3),
        "timeout took {elapsed:?}: {error}"
    );
    assert_eq!(std::fs::read(&path).unwrap(), b"old contents");
    assert_eq!(std::fs::read_dir(directory.path()).unwrap().count(), 1);
}
#[test]
#[ignore = "real HTTPS request; run explicitly to verify NativeTls and Windows certificate roots"]
fn native_tls_https_get() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("example.html");
    HttpDownloadService::default()
        .download_file(
            "https://example.com/",
            Path::new(&path),
            &AtomicBool::new(false),
            |_, _| {},
        )
        .unwrap();
    let html = std::fs::read_to_string(path).unwrap();
    assert!(html.contains("Example Domain"));
}

fn read_request(socket: &mut std::net::TcpStream) {
    let mut header = Vec::new();
    let mut buffer = [0u8; 512];
    while !header.windows(4).any(|part| part == b"\r\n\r\n") {
        let count = socket.read(&mut buffer).unwrap();
        assert!(count > 0, "request ended before headers");
        header.extend_from_slice(&buffer[..count]);
        assert!(header.len() < 8192, "oversized test request");
    }
}

#[test]
// PARITY: UPD-09 ML-01 (model/utility portion; consumers have separate integration tests).
fn steady_download_outlives_json_total_deadline() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = format!("http://{}/steady", listener.local_addr().unwrap());
    let worker = std::thread::spawn(move || {
        let (mut socket, _) = listener.accept().unwrap();
        read_request(&mut socket);
        socket
            .write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 5\r\nConnection: close\r\n\r\n")
            .unwrap();
        for byte in b"hello" {
            socket.write_all(&[*byte]).unwrap();
            socket.flush().unwrap();
            std::thread::sleep(Duration::from_millis(40));
        }
    });
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("steady");
    let timeouts = HttpTimeouts {
        connect: Duration::from_secs(1),
        read: Duration::from_millis(300),
        total: Duration::from_millis(30),
    };
    let start = std::time::Instant::now();
    HttpDownloadService::with_timeouts(timeouts)
        .download_file(&address, &path, &AtomicBool::new(false), |_, _| {})
        .unwrap();
    let elapsed = start.elapsed();
    worker.join().unwrap();
    assert!(elapsed > timeouts.total);
    assert_eq!(std::fs::read(path).unwrap(), b"hello");
}
#[test]
fn json_total_deadline_is_enforced() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    listener.set_nonblocking(true).unwrap();
    let address = format!("http://{}/slow-json", listener.local_addr().unwrap());
    let worker = std::thread::spawn(move || {
        let deadline = std::time::Instant::now() + Duration::from_secs(3);
        let mut socket = loop {
            match listener.accept() {
                Ok((socket, _)) => break socket,
                Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                    assert!(
                        std::time::Instant::now() < deadline,
                        "client never connected"
                    );
                    std::thread::sleep(Duration::from_millis(5));
                }
                Err(error) => panic!("accept: {error}"),
            }
        };
        socket.set_nonblocking(false).unwrap();
        socket
            .set_read_timeout(Some(Duration::from_secs(2)))
            .unwrap();
        read_request(&mut socket);
        socket
            .write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\nConnection: close\r\n\r\n{")
            .unwrap();
        std::thread::sleep(Duration::from_millis(1500));
        let _ = socket.write_all(b"}");
    });
    let service = HttpDownloadService::with_timeouts(HttpTimeouts {
        connect: Duration::from_secs(1),
        read: Duration::from_secs(5),
        total: Duration::from_millis(750),
    });
    let result: lively_common::Result<serde_json::Value> = service.get_json(&address);
    worker.join().unwrap();
    let error = result.unwrap_err();
    assert!(
        matches!(&error, lively_common::Error::Io(error)
        if matches!(
            error.get_ref().and_then(|cause| cause.downcast_ref::<ureq::Error>()),
            Some(ureq::Error::Timeout(ureq::Timeout::Global))
        )),
        "expected the JSON body deadline, got {error}",
    );
}
#[test]
// PARITY: UPD-03 (fake GitHub releases JSON parsed through HttpDownloadService::get_json + installer_asset).
fn github_releases_json_parses_upstream_feed_and_selects_installer_asset() {
    let feed = serde_json::json!([
        {
            "tag_name": "v2.2.2.0",
            "draft": false,
            "prerelease": false,
            "body": "Release notes",
            "assets": [
                {
                    "name": "lively_setup_x86_full_v2220.exe",
                    "browser_download_url": concat!("https", "://fixture.invalid/lively_setup_x86_full_v2220.exe"),
                    "digest": "sha256:aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"
                },
                {
                    "name": "lively_setup_arm64_full_v2220.exe",
                    "browser_download_url": concat!("https", "://fixture.invalid/lively_setup_arm64_full_v2220.exe")
                }
            ]
        },
        {
            "tag_name": "v2.2.1.0",
            "draft": false,
            "prerelease": false,
            "body": "Older",
            "assets": []
        }
    ])
    .to_string();
    let (address, worker) = server(vec![response(
        "200 OK",
        "Content-Type: application/json\r\n",
        &feed,
    )]);
    let releases: Vec<Release> = HttpDownloadService::default()
        .get_json(&format!("{address}/repos/fixture/lively/releases"))
        .unwrap();
    worker.join().unwrap();
    assert_eq!(releases.len(), 2);
    assert_eq!(releases[0].tag_name, "v2.2.2.0");
    assert_eq!(releases[0].body.as_deref(), Some("Release notes"));
    assert_eq!(releases[0].extra["draft"], false);
    assert_eq!(releases[0].extra["prerelease"], false);
    let x64 = installer_asset(&releases[0], "x64").unwrap();
    assert_eq!(x64.name, "lively_setup_x86_full_v2220.exe");
    assert!(x64.extra["digest"].as_str().unwrap().starts_with("sha256:"));
    let arm64 = installer_asset(&releases[0], "arm64").unwrap();
    assert_eq!(arm64.name, "lively_setup_arm64_full_v2220.exe");
}
#[test]
// PARITY: UPD-09 (aborting mid-download, truncated stream, or HTTP error leaves no partial or temp file).
fn aborted_and_truncated_downloads_leave_no_partial_file() {
    use std::sync::atomic::Ordering;

    // 1. Multi-chunk stream aborted mid-download into a fresh path.
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = format!("http://{}/abort", listener.local_addr().unwrap());
    let worker = std::thread::spawn(move || {
        let (mut socket, _) = listener.accept().unwrap();
        read_request(&mut socket);
        let chunk = vec![b'A'; 16 * 1024];
        let total = chunk.len() * 4;
        let _ = write!(
            socket,
            "HTTP/1.1 200 OK\r\nContent-Length: {total}\r\nConnection: close\r\n\r\n"
        );
        for _ in 0..4 {
            if socket.write_all(&chunk).is_err() {
                break;
            }
            let _ = socket.flush();
            std::thread::sleep(Duration::from_millis(20));
        }
    });
    let dir = tempfile::tempdir().unwrap();
    let dest = dir.path().join("setup.exe");
    let cancel = AtomicBool::new(false);
    let mut chunks_seen = 0u32;
    let err = HttpDownloadService::default()
        .download_file(&address, &dest, &cancel, |written, total| {
            assert_eq!(total, Some(64 * 1024));
            if written > 0 {
                chunks_seen += 1;
                cancel.store(true, Ordering::Relaxed);
            }
        })
        .unwrap_err();
    worker.join().unwrap();
    assert!(matches!(err, lively_common::Error::Cancelled), "{err:?}");
    assert_eq!(chunks_seen, 1);
    assert!(!dest.exists());
    assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 0);

    // 2. Truncated stream (server closes socket early with Content-Length mismatch).
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = format!("http://{}/truncated", listener.local_addr().unwrap());
    let worker = std::thread::spawn(move || {
        let (mut socket, _) = listener.accept().unwrap();
        read_request(&mut socket);
        let _ = socket.write_all(
            b"HTTP/1.1 200 OK\r\nContent-Length: 4096\r\nConnection: close\r\n\r\npartial-body",
        );
    });
    let err = HttpDownloadService::default()
        .download_file(&address, &dest, &AtomicBool::new(false), |_, _| {})
        .unwrap_err();
    worker.join().unwrap();
    assert!(
        matches!(
            err,
            lively_common::Error::Io(_) | lively_common::Error::Http(_)
        ),
        "{err:?}"
    );
    assert!(!dest.exists());
    assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 0);

    // 3. HTTP error response into a fresh path.
    let (address, worker) = server(vec![response("404 Not Found", "", "missing")]);
    let err = HttpDownloadService::default()
        .download_file(&address, &dest, &AtomicBool::new(false), |_, _| {})
        .unwrap_err();
    worker.join().unwrap();
    assert!(matches!(err, lively_common::Error::Http(_)), "{err:?}");
    assert!(!dest.exists());
    assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 0);
}
