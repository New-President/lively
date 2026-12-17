use std::fs;
use std::io::{BufRead, BufReader, Cursor, Write};
use std::net::{TcpListener, TcpStream};
use std::thread;
use std::time::Duration;

use lively_ml::{MlError, ModelStore};
use zip::write::SimpleFileOptions;

fn archive(entries: &[(&str, &[u8])]) -> Vec<u8> {
    let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
    for (name, bytes) in entries {
        zip.start_file(
            *name,
            SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored),
        )
        .unwrap();
        zip.write_all(bytes).unwrap();
    }
    zip.finish().unwrap().into_inner()
}

fn get_local(
    address: std::net::SocketAddr,
    url: &str,
) -> Result<(BufReader<TcpStream>, Option<u64>), MlError> {
    // The test transport can only connect to the fixture's loopback listener.
    let path = url.strip_prefix(&format!("http://{address}")).unwrap();
    let mut stream = TcpStream::connect_timeout(&address, Duration::from_secs(3))?;
    stream.set_read_timeout(Some(Duration::from_secs(3)))?;
    write!(stream, "GET {path} HTTP/1.0\r\nHost: {address}\r\n\r\n")?;
    let mut response = BufReader::new(stream);
    let mut status = String::new();
    response.read_line(&mut status)?;
    if !status.starts_with("HTTP/1.0 200 ") {
        return Err(MlError::Package(status));
    }
    let mut length = String::new();
    response.read_line(&mut length)?;
    let length = length.strip_prefix("Content-Length: ").unwrap().trim();
    let mut separator = String::new();
    response.read_line(&mut separator)?;
    assert_eq!(separator, "\r\n");
    Ok((response, Some(length.parse().unwrap())))
}

#[test]
fn missing_model_downloads_latest_asset_with_progress_and_safe_extraction() {
    let root = tempfile::tempdir().unwrap();
    let store = ModelStore::new(root.path().join("ML/Midas"));
    assert!(!store.is_installed());
    let package = root.path().join("download.zip");
    let weights = [42; 12_000];
    let zip = archive(&[
        ("model.onnx", &weights),
        ("Templates/0/LivelyInfo.json", b"{}"),
    ]);
    let bytes_total = zip.len() as u64;
    let unsafe_zip = archive(&[("../outside.txt", b"escape"), ("model.onnx", b"model")]);

    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap();
    let base = format!("http://{address}");
    let release = format!(
        r#"[{{"assets":[
            {{"name":"other.zip","browser_download_url":"{base}/other.zip"}},
            {{"name":"prefix-MiDaS_Small.zip","browser_download_url":"{base}/current.zip"}},
            {{"name":"midas_small.zip","browser_download_url":"{base}/second-match.zip"}}
        ]}},{{"assets":[
            {{"name":"midas_small.zip","browser_download_url":"{base}/old.zip"}}
        ]}}]"#,
    );
    let unsafe_release = format!(
        r#"[{{"assets":[{{"name":"midas_small.zip","browser_download_url":"{base}/unsafe.zip"}}]}}]"#,
    );
    let server = thread::spawn(move || {
        let mut requests = Vec::new();
        for stream in listener.incoming().take(4) {
            let mut stream = stream.unwrap();
            stream
                .set_read_timeout(Some(Duration::from_secs(3)))
                .unwrap();
            let mut request = String::new();
            let mut reader = BufReader::new(&stream);
            reader.read_line(&mut request).unwrap();
            let mut header = String::new();
            while reader.read_line(&mut header).unwrap() != 0 && header != "\r\n" {
                header.clear();
            }
            let path = request.split_whitespace().nth(1).unwrap().to_owned();
            let (status, body) = match path.as_str() {
                "/releases" => ("200 OK", release.as_bytes()),
                "/current.zip" => ("200 OK", zip.as_slice()),
                "/unsafe-releases" => ("200 OK", unsafe_release.as_bytes()),
                "/unsafe.zip" => ("200 OK", unsafe_zip.as_slice()),
                _ => ("404 Not Found", b"".as_slice()),
            };
            requests.push(path);
            write!(
                stream,
                "HTTP/1.0 {status}\r\nContent-Length: {}\r\n\r\n",
                body.len()
            )
            .unwrap();
            stream.write_all(body).unwrap();
        }
        requests
    });

    let mut progress = Vec::new();
    store
        .download_if_missing(
            &format!("{base}/releases"),
            &package,
            |url| get_local(address, url),
            |downloaded, total| progress.push((downloaded, total)),
        )
        .unwrap();
    assert!(progress.len() > 1);
    assert!(progress[0].0 > 0 && progress[0].0 < bytes_total);
    assert!(progress.windows(2).all(|p| p[0].0 < p[1].0));
    assert!(
        progress
            .iter()
            .all(|&(_, total)| total == Some(bytes_total))
    );
    assert_eq!(progress.last(), Some(&(bytes_total, Some(bytes_total))));
    assert!(store.is_installed());
    assert_eq!(
        fs::read(root.path().join("ML/Midas/model.onnx")).unwrap(),
        weights
    );
    assert_eq!(
        fs::read(store.template_dir().join("LivelyInfo.json")).unwrap(),
        b"{}"
    );
    assert!(!package.exists());

    store
        .download_if_missing::<Cursor<Vec<u8>>>(
            &format!("{base}/releases"),
            &package,
            |_| panic!("an installed model needs no request"),
            |_, _| panic!("an installed model needs no progress"),
        )
        .unwrap();

    let unsafe_store = ModelStore::new(root.path().join("unsafe/ML/Midas"));
    let result = unsafe_store.download_if_missing(
        &format!("{base}/unsafe-releases"),
        &package,
        |url| get_local(address, url),
        |_, _| {},
    );
    assert!(matches!(result, Err(MlError::Package(message)) if message.contains("unsafe path")));
    assert!(!unsafe_store.is_installed());
    assert!(!root.path().join("unsafe/ML/outside.txt").exists());
    assert!(!package.exists());
    assert_eq!(
        server.join().unwrap(),
        [
            "/releases",
            "/current.zip",
            "/unsafe-releases",
            "/unsafe.zip"
        ]
    );
}
