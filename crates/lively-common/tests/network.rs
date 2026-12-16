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
    let address = format!("http://{}/slow-json", listener.local_addr().unwrap());
    let worker = std::thread::spawn(move || {
        let (mut socket, _) = listener.accept().unwrap();
        read_request(&mut socket);
        socket
            .write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\nConnection: close\r\n\r\n{")
            .unwrap();
        std::thread::sleep(Duration::from_millis(150));
        let _ = socket.write_all(b"}");
    });
    let service = HttpDownloadService::with_timeouts(HttpTimeouts {
        connect: Duration::from_secs(1),
        read: Duration::from_secs(1),
        total: Duration::from_millis(30),
    });
    let result: lively_common::Result<serde_json::Value> = service.get_json(&address);
    assert!(result.is_err());
    worker.join().unwrap();
}
