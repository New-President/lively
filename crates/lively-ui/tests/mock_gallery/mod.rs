#![allow(dead_code, reason = "each test binary uses a part of the mock server")]
//! A minimal HTTP server on the loopback address: the gallery's stand-in.
//! Nothing here leaves the machine.

use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

#[derive(Debug, Clone)]
pub struct Request {
    pub method: String,
    pub target: String,
    pub host: String,
    pub body: Vec<u8>,
}

pub struct Response {
    pub status: u16,
    pub body: Vec<u8>,
    pub delay: Duration,
    /// Send this many bytes, then keep the connection open without the rest.
    pub stall_after: Option<usize>,
}

impl Response {
    pub fn new(status: u16, body: impl Into<Vec<u8>>) -> Self {
        Self {
            status,
            body: body.into(),
            delay: Duration::ZERO,
            stall_after: None,
        }
    }
    pub fn ok(body: impl Into<Vec<u8>>) -> Self {
        Self::new(200, body)
    }
    pub fn json(data: &str) -> Self {
        Self::ok(format!(r#"{{"success":true,"data":{data}}}"#))
    }
    pub fn stall_after(mut self, bytes: usize) -> Self {
        self.stall_after = Some(bytes);
        self
    }
}

pub struct MockServer {
    pub url: String,
    requests: Arc<Mutex<Vec<Request>>>,
}

impl MockServer {
    pub async fn start(handler: impl Fn(&Request) -> Response + Send + Sync + 'static) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}/api/", listener.local_addr().unwrap());
        let requests = Arc::new(Mutex::new(Vec::new()));
        let handler = Arc::new(handler);
        let log = requests.clone();
        tokio::spawn(async move {
            while let Ok((mut stream, _)) = listener.accept().await {
                let (handler, log) = (handler.clone(), log.clone());
                tokio::spawn(async move {
                    let Some(request) = read_request(&mut stream).await else {
                        return;
                    };
                    log.lock().unwrap().push(request.clone());
                    let response = handler(&request);
                    tokio::time::sleep(response.delay).await;
                    let head = format!(
                        "HTTP/1.1 {} X\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                        response.status,
                        response.body.len()
                    );
                    let sent = response.stall_after.unwrap_or(response.body.len());
                    if stream.write_all(head.as_bytes()).await.is_err()
                        || stream.write_all(&response.body[..sent]).await.is_err()
                        || stream.flush().await.is_err()
                    {
                        return;
                    }
                    if response.stall_after.is_some() {
                        tokio::time::sleep(Duration::from_secs(60)).await;
                    }
                    let _ = stream.shutdown().await;
                });
            }
        });
        Self { url, requests }
    }

    pub fn requests(&self) -> Vec<Request> {
        self.requests.lock().unwrap().clone()
    }

    /// `"METHOD path"` of every request so far.
    pub fn log(&self) -> Vec<String> {
        self.requests()
            .iter()
            .map(|r| format!("{} {}", r.method, r.target))
            .collect()
    }

    pub fn count(&self, prefix: &str) -> usize {
        self.log().iter().filter(|l| l.starts_with(prefix)).count()
    }
}

async fn read_request(stream: &mut tokio::net::TcpStream) -> Option<Request> {
    let mut data = Vec::new();
    let mut buffer = [0u8; 4096];
    let head_end = loop {
        if let Some(i) = data.windows(4).position(|w| w == b"\r\n\r\n") {
            break i + 4;
        }
        let read = stream.read(&mut buffer).await.ok()?;
        if read == 0 {
            return None;
        }
        data.extend_from_slice(&buffer[..read]);
    };
    let head = String::from_utf8_lossy(&data[..head_end]).into_owned();
    let mut lines = head.lines();
    let mut first = lines.next()?.split(' ');
    let (method, target) = (first.next()?.to_string(), first.next()?.to_string());
    let headers: Vec<(String, String)> = lines
        .filter_map(|l| l.split_once(':'))
        .map(|(k, v)| (k.to_ascii_lowercase(), v.trim().to_owned()))
        .collect();
    let header = |name: &str| {
        headers
            .iter()
            .find(|(k, _)| k == name)
            .map(|(_, v)| v.clone())
    };
    let length: usize = header("content-length")
        .and_then(|v| v.parse().ok())
        .unwrap_or(0);
    let host = header("host").unwrap_or_default();
    let mut body = data.split_off(head_end);
    while body.len() < length {
        let read = stream.read(&mut buffer).await.ok()?;
        if read == 0 {
            return None;
        }
        body.extend_from_slice(&buffer[..read]);
    }
    Some(Request {
        method,
        target,
        host,
        body,
    })
}

pub fn zip_of(entries: &[(&str, &[u8])]) -> Vec<u8> {
    use std::io::Write;
    let mut writer = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    for (name, bytes) in entries {
        writer
            .start_file(
                *name,
                zip::write::SimpleFileOptions::default()
                    .compression_method(zip::CompressionMethod::Stored),
            )
            .unwrap();
        writer.write_all(bytes).unwrap();
    }
    writer.finish().unwrap().into_inner()
}

pub const ME: &str = r#"{"id":"u1","displayName":"Ann","avatarUrl":"AVATAR"}"#;
pub const INFO: &[u8] =
    br#"{"AppVersion":"2.0.0.0","Title":"Rain","Type":1,"FileName":"rain.mp4","Id":"stale"}"#;

pub fn picture() -> Vec<u8> {
    let mut data = Vec::new();
    let mut encoder = png::Encoder::new(&mut data, 2, 2);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    encoder
        .write_header()
        .unwrap()
        .write_image_data(&[255; 16])
        .unwrap();
    data
}

/// A server that knows the gallery's routes.
pub fn gallery_server(
    extra: impl Fn(&Request) -> Option<Response> + Send + Sync + 'static,
) -> impl Fn(&Request) -> Response + Send + Sync {
    let archive = zip_of(&[("LivelyInfo.json", INFO), ("rain.mp4", b"video")]);
    move |r| {
        if let Some(response) = extra(r) {
            return response;
        }
        let path = r.target.split('?').next().unwrap();
        match (r.method.as_str(), path) {
            (_, "/api/users/@me") if r.method == "GET" => {
                Response::json(&ME.replace("AVATAR", &format!("http://{}/avatar.png", r.host)))
            }
            ("GET", p)
                if p.ends_with("/thumbnail") || p.ends_with("/preview") || p.ends_with(".png") =>
            {
                Response::ok(picture())
            }
            ("GET", p) if p.ends_with("/download") => Response::ok(archive.clone()),
            ("GET", "/api/users/@me/wallpapers") => Response::json(
                r#"[{"id":"w1","title":"a"},{"id":"w2","title":"b"},{"id":"w3","title":"c"}]"#,
            ),
            ("POST", "/api/auth/google-token") => Response::json(
                r#"{"accessToken":"new","refreshToken":"refresh-2","provider":null,"expiration":"2999-02-01T00:00:00Z"}"#,
            ),
            _ => Response::ok(r#"{"success":true}"#),
        }
    }
}

pub fn search_page(target: &str) -> Option<Response> {
    let page: usize = target
        .split("page=")
        .nth(1)?
        .split('&')
        .next()?
        .parse()
        .ok()?;
    if page == 3 {
        return Some(Response::new(500, ""));
    }
    let count = [10, 3, 0, 0][page];
    let items: Vec<String> = (0..count)
        .map(|i| {
            format!(
                r#"{{"id":"p{page}-{i}","title":"t{i}","isPreviewAvailable":{}}}"#,
                i == 0
            )
        })
        .collect();
    Some(Response::json(&format!(
        r#"{{"number":{page},"nextPageAvailable":false,"data":[{}]}}"#,
        items.join(",")
    )))
}
