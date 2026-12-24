//! One file behind a link, the way GitHub serves those of a release: the link leads to another
//! address, and that one answers requests for parts.
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::{Arc, Mutex, mpsc};

pub struct FileServer {
    /// The link.
    pub url: String,
    asked: Arc<Mutex<Vec<String>>>,
}

#[derive(Default)]
pub struct Options {
    /// Always send the whole file.
    pub whole: bool,
    /// Break this many connections in the middle of a part.
    pub broken: usize,
    /// Hold each part's second half until something arrives or the sender is gone.
    pub hold: Option<mpsc::Receiver<()>>,
}

impl FileServer {
    pub fn start(file: Vec<u8>, options: Options) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        let asked = Arc::new(Mutex::new(Vec::new()));
        let (record, base, file) = (asked.clone(), url.clone(), Arc::new(file));
        let broken = Arc::new(Mutex::new(options.broken));
        let hold = options.hold.map(|hold| Arc::new(Mutex::new(hold)));
        std::thread::spawn(move || {
            for socket in listener.incoming() {
                let (record, base, file) = (record.clone(), base.clone(), file.clone());
                let (broken, hold) = (broken.clone(), hold.clone());
                std::thread::spawn(move || {
                    let mut socket = socket.unwrap();
                    while let Some((path, range)) = request(&mut socket) {
                        record.lock().unwrap().push(format!("{path} {range}"));
                        if path == "/link" {
                            let head = format!(
                                "HTTP/1.1 302 Found\r\nLocation: {base}/file\r\nContent-Length: 0\r\n\r\n"
                            );
                            socket.write_all(head.as_bytes()).unwrap();
                            continue;
                        }
                        let (from, to) = range.split_once('-').unwrap();
                        let mut part = from.parse().unwrap()..to.parse::<usize>().unwrap() + 1;
                        let mut status = "206 Partial Content";
                        if options.whole {
                            (part, status) = (0..file.len(), "200 OK");
                        }
                        let part = &file[part];
                        let head = format!(
                            "HTTP/1.1 {status}\r\nContent-Length: {}\r\n\r\n",
                            part.len()
                        );
                        let (first, second) = part.split_at(part.len() / 2);
                        let _ = socket.write_all(head.as_bytes());
                        let _ = socket.write_all(first);
                        if let Some(hold) = &hold {
                            let _ = hold.lock().unwrap().recv();
                        }
                        {
                            let mut broken = broken.lock().unwrap();
                            if *broken > 0 {
                                *broken -= 1;
                                return;
                            }
                        }
                        let _ = socket.write_all(second);
                    }
                });
            }
        });
        Self {
            url: format!("{url}/link"),
            asked,
        }
    }

    /// Each request so far: its path and the bytes it asked for.
    pub fn asked(&self) -> Vec<String> {
        self.asked.lock().unwrap().clone()
    }
}

/// The path and the range of the next request on this connection.
fn request(socket: &mut TcpStream) -> Option<(String, String)> {
    let mut head = Vec::new();
    while !head.ends_with(b"\r\n\r\n") {
        let mut byte = [0];
        socket.read_exact(&mut byte).ok()?;
        head.push(byte[0]);
    }
    let head = String::from_utf8(head).unwrap();
    let path = head.split(' ').nth(1).unwrap().to_owned();
    let range = head
        .lines()
        .find_map(|line| line.strip_prefix("range: bytes="))
        .unwrap()
        .to_owned();
    Some((path, range))
}

/// `length` bytes that no compression makes smaller.
pub fn noise(length: usize) -> Vec<u8> {
    let mut state = 0x9E37_79B9_u32;
    (0..length)
        .map(|_| {
            state ^= state << 13;
            state ^= state >> 17;
            state ^= state << 5;
            state as u8
        })
        .collect()
}

/// A wallpaper as it is published: a file with its folder. Returns the file and its SHA-256.
pub fn wallpaper(folder: &str, length: usize) -> (Vec<u8>, String) {
    let temp = tempfile::tempdir().unwrap();
    let source = temp.path().join("source");
    std::fs::create_dir_all(source.join(folder)).unwrap();
    let info = r#"{"Title":"Rain","Type":1,"FileName":"index.html"}"#;
    std::fs::write(source.join(folder).join("LivelyInfo.json"), info).unwrap();
    std::fs::write(source.join(folder).join("index.html"), "<p>").unwrap();
    std::fs::write(source.join(folder).join("noise.bin"), noise(length)).unwrap();
    let zip = temp.path().join("rain.zip");
    lively_common::archive::create_from_folders(&zip, &[source]).unwrap();
    let sum = lively_common::file_util::checksum_sha256(&zip).unwrap();
    (std::fs::read(zip).unwrap(), sum)
}
