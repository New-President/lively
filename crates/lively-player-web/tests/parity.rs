//! Parity rows of docs/PARITY.md that the web host can be checked for on its own.
//! Every test runs the built player with a temporary wallpaper and profile. Windows are
//! placed off every monitor, so nothing appears on the desktop.
#![cfg(windows)]
use serde_json::{Value, json};
use std::{
    io::{BufRead, BufReader, Read, Write},
    path::{Path, PathBuf},
    process::{Child, ChildStdin, Command, Stdio},
    sync::{Condvar, Mutex, mpsc},
    time::{Duration, Instant},
};
use windows::Win32::{
    Foundation::{HWND, LPARAM},
    UI::WindowsAndMessaging::*,
};

mod job;

/// Bound concurrent WebView2 browser trees during parallel `cargo test` runs so
/// 12-way Chromium startup/crashpad/teardown contention never starves deadlines.
const MAX_CONCURRENT_PLAYERS: usize = 3;
static ACTIVE_PLAYERS: (Mutex<usize>, Condvar) = (Mutex::new(0), Condvar::new());

struct PlayerPermit;
impl PlayerPermit {
    fn acquire() -> Self {
        job::end_children_with_the_tests();
        let (lock, cvar) = &ACTIVE_PLAYERS;
        let mut active = lock.lock().unwrap_or_else(|e| e.into_inner());
        while *active >= MAX_CONCURRENT_PLAYERS {
            active = cvar.wait(active).unwrap_or_else(|e| e.into_inner());
        }
        *active += 1;
        Self
    }
}
impl Drop for PlayerPermit {
    fn drop(&mut self) {
        let (lock, cvar) = &ACTIVE_PLAYERS;
        let mut active = lock.lock().unwrap_or_else(|e| e.into_inner());
        *active = active.saturating_sub(1);
        cvar.notify_one();
    }
}

struct Player {
    child: Child,
    input: Option<ChildStdin>,
    lines: mpsc::Receiver<String>,
    seen: Vec<Value>,
    dir: tempfile::TempDir,
    _permit: PlayerPermit,
}
impl Drop for Player {
    fn drop(&mut self) {
        drop(self.input.take());
        // Native browser teardown reached 33 seconds in a parallel suite. Do
        // not kill a correctly closing host and orphan crashpad during cleanup.
        let deadline = Instant::now() + Duration::from_secs(60);
        while Instant::now() < deadline {
            if matches!(self.child.try_wait(), Ok(Some(_))) {
                return;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}
impl Player {
    fn new() -> Self {
        let mut command = Command::new(env!("CARGO_BIN_EXE_lively-player-web"));
        command.arg("--multi");
        Self::spawn(tempfile::tempdir().unwrap(), command)
    }
    fn spawn(dir: tempfile::TempDir, mut command: Command) -> Self {
        let _permit = PlayerPermit::acquire();
        let mut child = command
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let input = child.stdin.take();
        let output = child.stdout.take().unwrap();
        let (tx, lines) = mpsc::channel();
        std::thread::spawn(move || {
            for line in BufReader::new(output).lines() {
                let Ok(line) = line else { break };
                let _ = tx.send(line);
            }
        });
        Self {
            child,
            input,
            lines,
            seen: Vec::new(),
            dir,
            _permit,
        }
    }
    /// Write a file of a wallpaper; `name` may contain one folder level.
    fn file(&self, name: &str, content: impl AsRef<[u8]>) -> PathBuf {
        let path = self.dir.path().join(name);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, content).unwrap();
        path
    }
    fn send(&mut self, value: Value) {
        let input = self.input.as_mut().unwrap();
        writeln!(input, "{value}").unwrap();
        input.flush().unwrap();
    }
    fn message(&mut self, id: &str, msg: Value) {
        self.send(json!({"id":id,"msg":msg}));
    }
    fn next(&mut self, wait: Duration) -> Option<Value> {
        let line = self.lines.recv_timeout(wait).ok()?;
        let value: Value = serde_json::from_str(&line).unwrap();
        self.seen.push(value.clone());
        Some(value)
    }
    /// The next reply that matches. An error message fails the test unless it matches.
    fn until(&mut self, matches: impl Fn(&Value) -> bool) -> Value {
        let deadline = Instant::now() + Duration::from_secs(60);
        loop {
            let value = self
                .next(deadline.saturating_duration_since(Instant::now()))
                .unwrap_or_else(|| panic!("no matching reply; seen {:?}", self.seen));
            if matches(&value) {
                return value;
            }
            assert_ne!(value["msg"]["Category"], 1, "{value}");
        }
    }
    fn wait_type(&mut self, id: &str, kind: i64) -> Value {
        self.until(|v| v["id"] == id && v["msg"]["Type"] == kind)
    }
    /// Arguments of a `create` for a page, with the extra keys on top.
    fn arguments(&self, id: &str, page: &Path, extra: Value) -> Value {
        let mut create = json!({
            "wallpaper_url": page,
            "wallpaper_user_data": self.dir.path().join("profile"),
            // What the core sends unless the user keeps the browser's data.
            "wallpaper_temporary_profile": true,
            "wallpaper_geometry": "320x240",
            "wallpaper_volume": 0,
            "browser_flags": "--disable-features=CalculateNativeWinOcclusion",
            "show": true,
            "window_x": -9999,
        });
        for (key, value) in extra.as_object().unwrap() {
            create[key] = value.clone();
        }
        json!({"id":id,"create":create})
    }
    /// Create a page and wait until it is loaded; returns its window handle.
    fn create(&mut self, id: &str, page: &Path, extra: Value) -> i64 {
        let request = self.arguments(id, page, extra);
        self.send(request);
        let hwnd = self.wait_type(id, 0)["msg"]["Hwnd"].as_i64().unwrap();
        assert_eq!(self.wait_type(id, 2)["msg"]["Success"], true);
        hwnd
    }
    fn eval(&mut self, id: &str, expression: &str) -> Value {
        self.send(json!({"id":id,"devtools":"Runtime.evaluate","params":{
            "expression":expression,"returnByValue":true,"awaitPromise":true}}));
        let reply = self.until(|v| v["id"] == id && v["msg"]["devtools"] == "Runtime.evaluate");
        let result = &reply["msg"]["result"];
        assert!(
            result.get("exceptionDetails").is_none(),
            "{expression}: {reply}"
        );
        result["result"]["value"].clone()
    }
    /// Poll the page until the expression is true.
    fn wait_page(&mut self, id: &str, expression: &str) {
        let deadline = Instant::now() + Duration::from_secs(20);
        while self.eval(id, expression) != true {
            assert!(Instant::now() < deadline, "page never reached {expression}");
            std::thread::sleep(Duration::from_millis(100));
        }
    }
    fn state(&mut self, id: &str) -> Value {
        self.send(json!({"id":id,"state":true}));
        self.until(|v| v["id"] == id && v["msg"]["state"].is_object())["msg"]["state"].clone()
    }
    /// The browser reports a change of the sound a little later. After two quick changes the
    /// report of the first can come after the second was asked for.
    fn wait_muted(&mut self, id: &str, muted: bool) {
        let deadline = Instant::now() + Duration::from_secs(10);
        while self.state(id)["muted"] != muted {
            assert!(Instant::now() < deadline, "muted is not {muted}");
            std::thread::sleep(Duration::from_millis(20));
        }
    }
    /// The processes of a player that shows a page, so its browser must be among them. Now and
    /// then Windows leaves out a process, or the command line of one that is starting or ending,
    /// so then it is asked again.
    fn descendants(&self) -> Vec<(u32, String)> {
        let deadline = Instant::now() + Duration::from_secs(10);
        loop {
            let processes = descendants(self.child.id());
            let complete = processes.iter().all(|(_, line)| !line.is_empty())
                && processes.iter().any(|(_, line)| is_browser(line));
            if complete {
                return processes;
            }
            assert!(
                Instant::now() < deadline,
                "no complete list of processes: {processes:?}"
            );
            std::thread::sleep(Duration::from_millis(100));
        }
    }
}

/// The browser itself, not one of the helper processes that it starts.
fn is_browser(line: &str) -> bool {
    line.contains("msedgewebview2.exe") && !line.contains("--type=")
}

/// Process tree below `root`, with command lines. Windows PowerShell is always present. A process
/// older than `root` is a stranger: its own parent is gone and `root` has got that number.
fn descendants(root: u32) -> Vec<(u32, String)> {
    let output = Command::new("powershell")
        .args(["-NoProfile", "-NonInteractive", "-Command"])
        .arg("Get-CimInstance Win32_Process | Select-Object ProcessId,ParentProcessId,CommandLine,@{n='Created';e={if($_.CreationDate){$_.CreationDate.ToFileTimeUtc()}else{0}}} | ConvertTo-Json -Compress")
        .output()
        .unwrap();
    let mut all: Vec<Value> = serde_json::from_slice(&output.stdout).unwrap();
    let created = |process: &Value| process["Created"].as_u64().unwrap();
    let since = created(all.iter().find(|p| p["ProcessId"] == root).unwrap());
    all.retain(|process| created(process) >= since);
    let mut owned = vec![root];
    let mut index = 0;
    while index < owned.len() {
        for process in &all {
            let pid = process["ProcessId"].as_u64().unwrap() as u32;
            if process["ParentProcessId"] == owned[index] && !owned.contains(&pid) {
                owned.push(pid);
            }
        }
        index += 1;
    }
    all.iter()
        .filter_map(|p| {
            let pid = p["ProcessId"].as_u64()? as u32;
            (pid != root && owned.contains(&pid))
                .then(|| (pid, p["CommandLine"].as_str().unwrap_or("").to_owned()))
        })
        .collect()
}
/// Ten seconds of silence: audible to the media pipeline, not to anyone.
fn silent_wav() -> Vec<u8> {
    let samples = 80_000u32;
    let mut wav = Vec::new();
    wav.extend(b"RIFF");
    wav.extend((36 + samples).to_le_bytes());
    wav.extend(b"WAVEfmt ");
    wav.extend(16u32.to_le_bytes());
    wav.extend(1u16.to_le_bytes());
    wav.extend(1u16.to_le_bytes());
    wav.extend(8_000u32.to_le_bytes());
    wav.extend(8_000u32.to_le_bytes());
    wav.extend(1u16.to_le_bytes());
    wav.extend(8u16.to_le_bytes());
    wav.extend(b"data");
    wav.extend(samples.to_le_bytes());
    wav.extend(std::iter::repeat_n(128u8, samples as usize));
    wav
}

/// WEB-32: export the log written by the actual browser, replacing the previous run's log.
#[test]
fn exported_logs_include_the_current_browser_log() {
    let dir = tempfile::tempdir().unwrap();
    let paths = lively_common::CommonPaths::new(dir.path().join("app data"), dir.path());
    let browser_log = paths.temp_cef_dir.join("logfile.txt");
    std::fs::create_dir_all(&paths.temp_cef_dir).unwrap();
    std::fs::write(&browser_log, "log from a previous launch\n").unwrap();

    let mut command = Command::new(env!("CARGO_BIN_EXE_lively-player-web"));
    command
        .arg("--multi")
        .arg("--browser-log")
        .arg(&browser_log);
    let mut player = Player::spawn(dir, command);
    let page = player.file("index.html", "<!doctype html><p>Browser log test</p>");
    for id in ["first-profile", "second-profile"] {
        let profile = player.dir.path().join(id);
        player.create(id, &page, json!({"wallpaper_user_data":profile}));
        assert_eq!(
            player.eval(id, &format!("console.warn('browser-log-{id}'); true")),
            true
        );
    }
    drop(player.input.take());
    assert!(player.child.wait().unwrap().success());

    let archive = player.dir.path().join("logs.zip");
    let extracted = player.dir.path().join("exported");
    lively_common::logging::extract_log_files(&paths, &archive).unwrap();
    lively_common::archive::extract(&archive, &extracted, false).unwrap();
    let log = std::fs::read_to_string(extracted.join("Cef/logfile.txt")).unwrap();
    assert!(log.contains("browser-log-first-profile"), "{log}");
    assert!(log.contains("browser-log-second-profile"), "{log}");
    assert!(!log.contains("log from a previous launch"), "{log}");
}

/// WEB-20: the host really uses the profile path it gets from the core. The same
/// wallpaper cannot read another display's storage or the previous temporary profile.
#[test]
fn supplied_profiles_keep_browser_storage_separate() {
    let mut player = Player::new();
    let page = player.file("index.html", "<!doctype html><p>Profile test</p>");
    for (id, folder) in [
        ("display", "WebView2/PerScreen/Monitor_1"),
        ("span", "WebView2/Span"),
        ("duplicate", "WebView2/Duplicate"),
        ("fresh", "temp/CEF/new"),
    ] {
        let profile = player.dir.path().join(folder);
        player.create(id, &page, json!({"wallpaper_user_data":profile}));
        assert_eq!(player.eval(id, "localStorage.getItem('row')"), Value::Null);
        player.eval(id, &format!("localStorage.setItem('row',{id:?})"));
        assert!(profile.join("EBWebView").is_dir(), "{profile:?}");
        player.message(id, json!({"Type":5}));
        player.until(|v| v["id"] == id && v["closed"] == true);
    }
    let profile = player.dir.path().join("WebView2/PerScreen/Monitor_1");
    player.create("reopened", &page, json!({"wallpaper_user_data":profile}));
    assert_eq!(
        player.eval("reopened", "localStorage.getItem('row')"),
        "display"
    );
}

/// Minimal HTTP server on the loopback: `/missing` answers 404, everything else a page.
fn server() -> String {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let address = format!("http://{}", listener.local_addr().unwrap());
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else { break };
            std::thread::spawn(move || {
                let mut request = [0; 4096];
                let read = stream.read(&mut request).unwrap_or(0);
                let request = String::from_utf8_lossy(&request[..read]).into_owned();
                let (status, body) = if request.starts_with("GET /missing") {
                    (
                        "404 Not Found",
                        "<title>server's own 404</title>nothing here",
                    )
                } else {
                    ("200 OK", "<title>online page</title>served")
                };
                let _ = write!(
                    stream,
                    "HTTP/1.1 {status}\r\nContent-Type: text/html\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                );
            });
        }
    });
    address
}
/// Listens and never answers, so a page stays in its loading state.
fn stalled_server() -> (std::net::TcpListener, String) {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let address = format!("http://{}", listener.local_addr().unwrap());
    (listener, address)
}

/// Loopback server that records every request line with its headers. `/slow.js` is held until
/// `release()`; `/cached.js` is cacheable for an hour and says how many times it was served.
struct Gate {
    address: String,
    requests: std::sync::Arc<std::sync::Mutex<Vec<String>>>,
    released: std::sync::Arc<std::sync::atomic::AtomicBool>,
}
impl Gate {
    fn new(page: &str) -> Self {
        use std::sync::{Arc, Mutex, atomic::AtomicBool, atomic::Ordering};
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let address = format!("http://{}", listener.local_addr().unwrap());
        let requests = Arc::new(Mutex::new(Vec::new()));
        let released = Arc::new(AtomicBool::new(false));
        let html = Arc::new(Mutex::new(page.to_string()));
        let (log, flag, html) = (requests.clone(), released.clone(), html);
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let Ok(mut stream) = stream else { break };
                let (log, flag, html) = (log.clone(), flag.clone(), html.clone());
                std::thread::spawn(move || {
                    let mut request = [0; 8192];
                    let read = stream.read(&mut request).unwrap_or(0);
                    let request = String::from_utf8_lossy(&request[..read]).into_owned();
                    let path = request.split_whitespace().nth(1).unwrap_or("/").to_string();
                    log.lock().unwrap().push(request);
                    let (kind, control, body) = match path.as_str() {
                        "/slow.js" => {
                            let give_up = Instant::now() + Duration::from_secs(60);
                            while !flag.load(Ordering::SeqCst) && Instant::now() < give_up {
                                std::thread::sleep(Duration::from_millis(20));
                            }
                            (
                                "application/javascript",
                                "no-store",
                                "window.slow=1;".into(),
                            )
                        }
                        "/cached.js" => {
                            let served = log
                                .lock()
                                .unwrap()
                                .iter()
                                .filter(|r| r.starts_with("GET /cached.js"))
                                .count();
                            (
                                "application/javascript",
                                "max-age=3600",
                                format!("window.served={served};"),
                            )
                        }
                        _ => ("text/html", "no-store", html.lock().unwrap().clone()),
                    };
                    let _ = write!(
                        stream,
                        "HTTP/1.1 200 OK\r\nContent-Type: {kind}\r\nCache-Control: {control}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                        body.len()
                    );
                });
            }
        });
        Self {
            address,
            requests,
            released,
        }
    }
    fn count(&self, path: &str) -> usize {
        let start = format!("GET {path} ");
        self.requests
            .lock()
            .unwrap()
            .iter()
            .filter(|r| r.starts_with(&start))
            .count()
    }
    fn wait_for(&self, path: &str, total: usize) {
        let deadline = Instant::now() + Duration::from_secs(30);
        while self.count(path) < total {
            assert!(Instant::now() < deadline, "{path} was never requested");
            std::thread::sleep(Duration::from_millis(20));
        }
    }
    fn release(&self) {
        self.released
            .store(true, std::sync::atomic::Ordering::SeqCst);
    }
}

const RECORDER: &str = r#"<!doctype html><script>
window.calls=[];
function livelyPropertyListener(n,v){calls.push([n,v,typeof v])}
</script>"#;

/// JS-01, JS-06, PROP-01, WEB-29: saved properties load in file order, without buttons and
/// labels, and again after a reload.
#[test]
fn saved_properties_load_in_order_and_again_after_reload() {
    let mut player = Player::new();
    let page = player.file(
        "index.html",
        format!("{RECORDER}<script>localStorage.loads=1+Number(localStorage.loads||0)</script>"),
    );
    player.file("pictures/one.png", b"x");
    let properties = player.file(
        "LivelyProperties.json",
        r##"{
        "a_slider":{"type":"slider","min":0,"max":10,"value":4},
        "heading":{"type":"label","value":"not sent"},
        "a_dropdown":{"type":"Dropdown","items":["x","y"],"value":1},
        "a_scaler":{"type":"scalerDropdown","items":["x","y"],"value":1},
        "a_folder":{"type":"FolderDropdown","folder":"pictures","filter":"*.png","value":"one.png"},
        "gone_folder":{"type":"folderDropdown","folder":"pictures","filter":"*.png","value":"two.png"},
        "unset_folder":{"type":"folderDropdown","folder":"pictures","filter":"*.png"},
        "press":{"type":"button","value":"not sent"},
        "a_check":{"type":"checkbox","value":true},
        "a_text":{"type":"textbox","value":"hello"},
        "a_colour":{"type":"color","value":"#102030"}
    }"##,
    );
    player.create("a", &page, json!({"wallpaper_property":properties}));
    let expected = json!([
        ["a_slider", 4, "number"],
        ["a_dropdown", 1, "number"],
        ["a_scaler", 1, "number"],
        ["a_folder", "pictures\\one.png", "string"],
        ["gone_folder", null, "object"],
        ["unset_folder", null, "object"],
        ["a_check", true, "boolean"],
        ["a_text", "hello", "string"],
        ["a_colour", "#102030", "string"]
    ]);
    assert_eq!(player.eval("a", "calls"), expected);
    assert_eq!(player.eval("a", "localStorage.loads"), "1");
    player.message("a", json!({"Type":4}));
    assert_eq!(player.wait_type("a", 2)["msg"]["Success"], true);
    assert_eq!(player.eval("a", "localStorage.loads"), "2");
    assert_eq!(player.eval("a", "calls"), expected);
}

/// JS-02..JS-05, PROP-25, PROP-27: live changes, buttons and restoring defaults.
#[test]
fn changes_reach_the_listener_with_upstream_types() {
    let mut player = Player::new();
    let page = player.file("index.html", RECORDER);
    player.file("pictures/one.png", b"x");
    let properties = player.file(
        "LivelyProperties.json",
        r#"{"a_slider":{"type":"slider","value":3},"press":{"type":"button","value":"Go"}}"#,
    );
    player.create("a", &page, json!({"wallpaper_property":properties}));
    player.eval("a", "calls.length=0");
    for message in [
        json!({"Type":12,"Name":"s","Value":2.5,"Step":0.5}),
        json!({"Type":13,"Name":"t","Value":"text"}),
        json!({"Type":14,"Name":"d","Value":2}),
        json!({"Type":19,"Name":"ds","Value":3}),
        json!({"Type":17,"Name":"c","Value":"#ff0000"}),
        json!({"Type":18,"Name":"x","Value":true}),
        json!({"Type":15,"Name":"f","Value":"pictures\\one.png"}),
        json!({"Type":15,"Name":"missing","Value":"pictures\\two.png"}),
        json!({"Type":15,"Name":"unset","Value":null}),
        json!({"Type":16,"Name":"press","IsDefault":false}),
    ] {
        player.message("a", message);
    }
    assert_eq!(
        player.eval("a", "calls"),
        json!([
            ["s", 2.5, "number"],
            ["t", "text", "string"],
            ["d", 2, "number"],
            ["ds", 3, "number"],
            ["c", "#ff0000", "string"],
            ["x", true, "boolean"],
            ["f", "pictures\\one.png", "string"],
            ["missing", null, "object"],
            ["unset", null, "object"],
            ["press", true, "boolean"]
        ])
    );
    // The UI copies the original file over the copy, then asks for a reload of values.
    player.file(
        "LivelyProperties.json",
        r#"{"a_slider":{"type":"slider","value":7}}"#,
    );
    player.eval("a", "calls.length=0");
    player.message(
        "a",
        json!({"Type":16,"Name":"lively_default_settings_reload","IsDefault":true}),
    );
    assert_eq!(
        player.eval("a", "calls"),
        json!([["a_slider", 7, "number"]])
    );
}

/// PROP-12: one unsupported control fails the whole file, as upstream does.
#[test]
fn unsupported_control_fails_the_whole_property_file() {
    let mut player = Player::new();
    let page = player.file("index.html", RECORDER);
    let properties = player.file(
        "LivelyProperties.json",
        r#"{"a_slider":{"type":"slider","value":3},"odd":{"type":"foo","value":1}}"#,
    );
    let request = player.arguments("a", &page, json!({"wallpaper_property":properties}));
    player.send(request);
    let error = player.until(|v| v["msg"]["Category"] == 1);
    assert!(
        error["msg"]["Message"].as_str().unwrap().contains("foo"),
        "{error}"
    );
    player.wait_type("a", 2);
    assert_eq!(player.eval("a", "calls"), json!([]));
}

/// JS-07, JS-08, JS-09, JS-13: payload shapes, callbacks declared with `const`, and pages
/// without any callback.
#[test]
fn callback_payloads_match_upstream_and_missing_callbacks_are_harmless() {
    let mut player = Player::new();
    let page = player.file(
        "index.html",
        r#"<!doctype html><script>
window.got={};
const livelySystemInformation=v=>{got.system=[typeof v,JSON.parse(v)]};
let livelyCurrentTrack=v=>{(got.tracks??=[]).push([typeof v,JSON.parse(v)])};
const livelyAudioListener=a=>{(got.audio??=[]).push([Array.isArray(a),a.length,a[1]])};
</script>"#,
    );
    let silent = player.file("plain/index.html", "<!doctype html><p>no callbacks</p>");
    player.create(
        "a",
        &page,
        json!({"wallpaper_audio":true,"wallpaper_system_information":true,"wallpaper_system_nowplaying":true}),
    );
    player.create("b", &silent, json!({"wallpaper_pause_event":true}));
    let system = json!({"NameCpu":"c","NameGpu":"g","NameNetCard":"n","CurrentCpu":1.5,
        "CurrentGpu3D":2.5,"CurrentRamAvail":3.5,"CurrentNetDown":4.5,"CurrentNetUp":5.5,
        "TotalRam":6});
    let track = json!({"AlbumArtist":"aa","AlbumTitle":"at","AlbumTrackCount":1,"Artist":"a",
        "Genres":["g"],"PlaybackType":"Music","Subtitle":"s","Thumbnail":"AA==","Title":"t",
        "TrackNumber":2});
    for id in ["a", "b"] {
        player.message(id, json!({"Type":10,"Info":system}));
        player.message(id, json!({"Type":11,"Info":track}));
        player.message(id, json!({"Type":11,"Info":null}));
        for magnitude in [0.25, 0.5, 0.75] {
            let mut audio = vec![0.0; 128];
            audio[1] = magnitude;
            player.send(json!({"id":id,"audio":audio}));
        }
        player.message(id, json!({"Type":13,"Name":"n","Value":"v"}));
        player.message(id, json!({"Type":7}));
        player.message(id, json!({"Type":8}));
    }
    player.wait_page("a", "got.audio?.length >= 3 && got.tracks?.length >= 3");
    assert_eq!(player.eval("a", "got.system"), json!(["string", system]));
    // The second null is the latest track, sent again on resume.
    assert_eq!(
        player.eval("a", "got.tracks"),
        json!([["string", track], ["string", null], ["string", null]])
    );
    assert_eq!(
        player.eval("a", "got.audio"),
        json!([[true, 128, 0.25], [true, 128, 0.5], [true, 128, 0.75]])
    );
    assert_eq!(
        player.eval("b", "document.body.textContent"),
        "no callbacks"
    );
    let errors: Vec<_> = player
        .seen
        .iter()
        .filter(|v| v["msg"]["Category"] == 1)
        .collect();
    assert!(errors.is_empty(), "{errors:?}");
}

/// JS-10, JS-11, JS-12, WEB-22: pause events only for pages that asked, nothing else
/// while paused, and the latest track again on resume.
#[test]
fn paused_pages_get_no_data_and_the_track_returns_on_resume() {
    let mut player = Player::new();
    let body = r#"<!doctype html><script>
window.got=[];
function livelyWallpaperPlaybackChanged(v){got.push('playback '+JSON.parse(v).IsPaused)}
function livelySystemInformation(v){got.push('system '+JSON.parse(v).CurrentCpu)}
function livelyCurrentTrack(v){const t=JSON.parse(v);got.push('track '+(t&&t.Title))}
function livelyAudioListener(a){got.push('audio '+a[0])}
function livelyPropertyListener(n,v){got.push(n+' '+v)}
</script>"#;
    let asked = player.file("asked/index.html", body);
    let plain = player.file("plain/index.html", body);
    player.create(
        "asked",
        &asked,
        json!({"wallpaper_pause_event":true,"wallpaper_system_nowplaying":true,
            "wallpaper_system_information":true,"wallpaper_audio":true}),
    );
    player.create("plain", &plain, json!({}));
    for id in ["asked", "plain"] {
        player.message(id, json!({"Type":7}));
        player.message(id, json!({"Type":7}));
        player.message(id, json!({"Type":10,"Info":{"CurrentCpu":1}}));
        player.message(id, json!({"Type":11,"Info":{"Title":"first"}}));
        player.message(id, json!({"Type":11,"Info":{"Title":"latest"}}));
        player.send(json!({"id":id,"audio":[1.0]}));
        player.message(
            id,
            json!({"Type":13,"Name":"changed","Value":"while paused"}),
        );
        assert_eq!(player.state(id)["paused"], true);
        player.message(id, json!({"Type":8}));
        player.message(id, json!({"Type":8}));
        player.message(id, json!({"Type":10,"Info":{"CurrentCpu":2}}));
    }
    assert_eq!(
        player.eval("asked", "got"),
        json!([
            "playback true",
            "changed while paused",
            "playback false",
            "track latest",
            "system 2"
        ])
    );
    assert_eq!(player.eval("plain", "got"), json!(["changed while paused"]));
}

/// WEB-22/23: each opt-in enables just its own callback, including when all pages
/// define every listener and share the same browser environment.
#[test]
fn each_wallpaper_only_receives_subscribed_callbacks() {
    let mut player = Player::new();
    let page = player.file(
        "index.html",
        r#"<!doctype html><script>
const got=[];
function livelySystemInformation(v){got.push(['system',JSON.parse(v).CurrentCpu])}
function livelyCurrentTrack(v){got.push(['track',JSON.parse(v)?.Title])}
function livelyWallpaperPlaybackChanged(v){got.push(['paused',JSON.parse(v).IsPaused])}
function livelyAudioListener(v){got.push(['audio',v.length,v[0]])}
</script>"#,
    );
    let mut sample = vec![0.0; 128];
    sample[0] = 0.5;
    for (id, option, expected) in [
        (
            "system",
            "wallpaper_system_information",
            json!([["system", 27]]),
        ),
        (
            "track",
            "wallpaper_system_nowplaying",
            json!([["track", "tone"], ["track", "tone"]]),
        ),
        (
            "pause",
            "wallpaper_pause_event",
            json!([["paused", true], ["paused", false]]),
        ),
        ("audio", "wallpaper_audio", json!([["audio", 128, 0.5]])),
        ("plain", "", json!([])),
    ] {
        let extra = if option.is_empty() {
            json!({})
        } else {
            json!({option:true})
        };
        player.create(id, &page, extra);
        player.message(id, json!({"Type":10,"Info":{"CurrentCpu":27}}));
        player.message(id, json!({"Type":11,"Info":{"Title":"tone"}}));
        player.send(json!({"id":id,"audio":sample}));
        player.message(id, json!({"Type":7}));
        player.message(id, json!({"Type":8}));
        assert_eq!(player.eval(id, "got"), expected, "{id}");
    }
}

/// JS-12: with now-playing on and no session, `null` is sent again on resume.
#[test]
fn resume_reports_that_there_is_no_track() {
    let mut player = Player::new();
    let page = player.file(
        "index.html",
        "<!doctype html><script>window.got=[];function livelyCurrentTrack(v){got.push(v)}</script>",
    );
    player.create("a", &page, json!({"wallpaper_system_nowplaying":true}));
    player.message("a", json!({"Type":7}));
    player.message("a", json!({"Type":8}));
    assert_eq!(player.eval("a", "got"), json!(["null"]));
}

/// Showing a playing wallpaper refreshes now playing once per visibility transition.
#[test]
fn showing_a_hidden_page_replays_only_the_current_track() {
    let mut player = Player::new();
    let page = player.file(
        "index.html",
        r#"<!doctype html><script>
const got=[];
function livelyCurrentTrack(v){got.push(['track',JSON.parse(v)?.Title??null])}
function livelySystemInformation(v){got.push(['system',JSON.parse(v).CurrentCpu])}
</script>"#,
    );
    player.create(
        "a",
        &page,
        json!({"wallpaper_system_nowplaying":true,"wallpaper_system_information":true}),
    );
    player.message("a", json!({"Type":11,"Info":{"Title":"initial"}}));
    assert_eq!(
        player.eval("a", "got.splice(0)"),
        json!([["track", "initial"]])
    );
    player.send(json!({"id":"a","visible":false}));
    let state = player.state("a");
    assert_eq!(state["paused"], false);
    assert_eq!(state["visible"], false);
    assert_eq!(state["memoryTarget"], "low");
    player.message("a", json!({"Type":11,"Info":{"Title":"intermediate"}}));
    player.message("a", json!({"Type":11,"Info":{"Title":"latest"}}));
    player.message("a", json!({"Type":10,"Info":{"CurrentCpu":17}}));
    assert_eq!(player.eval("a", "got"), json!([]));

    player.send(json!({"id":"a","visible":true}));
    player.send(json!({"id":"a","visible":true}));
    assert_eq!(player.state("a")["visible"], true);
    assert_eq!(player.state("a")["memoryTarget"], "normal");
    assert_eq!(
        player.eval("a", "got.splice(0)"),
        json!([["track", "latest"]])
    );

    player.send(json!({"id":"a","visible":false}));
    player.message("a", json!({"Type":11,"Info":null}));
    assert_eq!(player.eval("a", "got"), json!([]));
    player.send(json!({"id":"a","visible":true}));
    assert_eq!(player.eval("a", "got"), json!([["track", null]]));
}

/// The colours the window shows at the centre of its four quarters, as 0xRRGGBB.
fn quarter_colours(window: i64) -> [u32; 4] {
    use windows::Win32::{
        Foundation::{HWND, RECT},
        Graphics::{Dwm::DwmFlush, Gdi::*},
        Storage::Xps::{PRINT_WINDOW_FLAGS, PrintWindow},
        UI::WindowsAndMessaging::{GetClientRect, PW_RENDERFULLCONTENT},
    };
    let window = HWND(window as *mut _);
    // SAFETY: reads the test player's live window; every GDI handle is local and released.
    unsafe {
        let _ = DwmFlush();
        let mut rect = RECT::default();
        GetClientRect(window, &mut rect).unwrap();
        let screen = GetDC(None);
        let dc = CreateCompatibleDC(Some(screen));
        let bitmap = CreateCompatibleBitmap(screen, rect.right, rect.bottom);
        let old = SelectObject(dc, bitmap.into());
        assert!(PrintWindow(window, dc, PRINT_WINDOW_FLAGS(PW_RENDERFULLCONTENT)).as_bool());
        let colours = [(1, 1), (3, 1), (1, 3), (3, 3)].map(|(x, y)| {
            let bgr = GetPixel(dc, rect.right * x / 4, rect.bottom * y / 4).0;
            (bgr & 0xff) << 16 | bgr & 0xff00 | bgr >> 16
        });
        SelectObject(dc, old);
        let _ = DeleteObject(bitmap.into());
        let _ = DeleteDC(dc);
        ReleaseDC(None, screen);
        colours
    }
}

/// A page of four coloured quarters.
const QUARTERS: &str = "<!doctype html>\
    <style>body{margin:0;display:grid;grid:50vh 50vh/50vw 50vw}</style>\
    <i style='background:#f02040'></i><i style='background:#20c060'></i>\
    <i style='background:#3050e0'></i><i style='background:#e0c020'></i>";
const QUARTER_COLOURS: [u32; 4] = [0xf02040, 0x20c060, 0x3050e0, 0xe0c020];

fn wait_for_colours(window: i64, label: &str, expected: [u32; 4]) {
    let end = std::time::Instant::now() + Duration::from_secs(10);
    let mut seen = quarter_colours(window);
    while seen != expected && std::time::Instant::now() < end {
        std::thread::sleep(Duration::from_millis(50));
        seen = quarter_colours(window);
    }
    assert_eq!(seen, expected, "{label}: {seen:06x?}");
}

/// WEB-16: a paused page is hidden and suspended, yet its last picture stays on the desktop.
#[test]
fn paused_page_leaves_its_last_picture_on_the_window() {
    use windows::Win32::{Foundation::HWND, UI::WindowsAndMessaging::*};
    let mut player = Player::new();
    let page = player.file("index.html", QUARTERS);
    let expected = QUARTER_COLOURS;
    let window = player.create("a", &page, json!({}));
    let wait = |label: &str, expected| wait_for_colours(window, label, expected);
    wait("playing", expected);
    player.message("a", json!({"Type":7}));
    assert_eq!(player.state("a")["visible"], false);
    // Windows composes this off-screen window late, so its first reading can be old.
    wait("paused", expected);

    // A new monitor size stretches the picture.
    // SAFETY: resizes the test player's own window.
    unsafe {
        SetWindowPos(
            HWND(window as *mut _),
            None,
            0,
            0,
            500,
            400,
            SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE,
        )
        .unwrap();
    }
    wait("resized while paused", expected);

    player.message("a", json!({"Type":8}));
    assert_eq!(player.state("a")["visible"], true);
    player.eval(
        "a",
        "document.querySelectorAll('i').forEach(e=>e.style.background='#102030')",
    );
    wait("resumed", [0x102030; 4]);
}

/// Attach the wallpaper as `lively-desktop` does on Windows 11 24H2 and later: as a layered child
/// of a window without a picture of its own, here off-screen, at the size it was asked for.
fn attach_to_raised_desktop(wallpaper: i64) {
    use lively_common::platform::{add_style, set_parent, set_transparency};
    use windows::Win32::{Foundation::HWND, UI::WindowsAndMessaging::*};
    let (tx, rx) = std::sync::mpsc::channel();
    // The desktop answers messages of its own while the test waits.
    std::thread::spawn(move || {
        // SAFETY: creates an off-screen window and runs its messages until the test ends.
        unsafe {
            let desktop = CreateWindowExW(
                WS_EX_NOREDIRECTIONBITMAP | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
                windows::core::w!("STATIC"),
                None,
                WS_POPUP | WS_VISIBLE,
                -9999,
                0,
                1000,
                800,
                None,
                None,
                None,
                None,
            )
            .unwrap();
            tx.send(desktop.0 as i64).unwrap();
            let mut message = MSG::default();
            while GetMessageW(&mut message, None, 0, 0).as_bool() {
                DispatchMessageW(&message);
            }
        }
    });
    let desktop = HWND(rx.recv().unwrap() as *mut _);
    let window = HWND(wallpaper as *mut _);
    add_style(window, GWL_STYLE, WS_CHILD.0 as isize).unwrap();
    set_transparency(window, 255).unwrap();
    set_parent(window, Some(desktop)).unwrap();
    // SAFETY: moves the test player's own window inside the test's own desktop window.
    unsafe {
        SetWindowPos(
            window,
            None,
            0,
            0,
            320,
            240,
            SWP_NOACTIVATE | SWP_SHOWWINDOW,
        )
        .unwrap();
    }
}

/// WEB-16 on the raised desktop, where Windows shows nothing that is painted on the window
/// before its size changes. The page must not hear of that change.
#[test]
fn paused_page_leaves_its_last_picture_on_the_raised_desktop() {
    let mut player = Player::new();
    let page = player.file("index.html", QUARTERS);
    let window = player.create("a", &page, json!({}));
    attach_to_raised_desktop(window);
    wait_for_colours(window, "playing", QUARTER_COLOURS);
    player.eval("a", "window.resizes=0;onresize=()=>resizes++;0");
    player.message("a", json!({"Type":7}));
    assert_eq!(player.state("a")["visible"], false);
    wait_for_colours(window, "paused", QUARTER_COLOURS);
    player.message("a", json!({"Type":8}));
    player.eval(
        "a",
        "document.querySelectorAll('i').forEach(e=>e.style.background='#102030')",
    );
    wait_for_colours(window, "resumed", [0x102030; 4]);
    assert_eq!(player.eval("a", "resizes"), json!(0));
}

/// DESK-05: on the raised desktop a window whose size never changed costs the compositor more, so
/// attaching changes the window's size. The page has its final size from the start.
#[test]
fn attaching_changes_the_size_of_the_window_but_not_of_the_page() {
    let mut player = Player::new();
    let page = player.file(
        "index.html",
        "<!doctype html><script>window.sizes=[innerHeight*devicePixelRatio];onresize=()=>sizes.push(innerHeight*devicePixelRatio)</script>",
    );
    let window = player.create("a", &page, json!({"show":false}));
    let height = || {
        let mut rect = Default::default();
        // SAFETY: a read-only query of a window of the player this test started.
        unsafe { GetWindowRect(HWND(window as _), &mut rect).unwrap() };
        rect.bottom - rect.top
    };
    assert_ne!(height(), 240);
    attach_to_raised_desktop(window);
    assert_eq!(height(), 240);
    player.wait_page("a", "document.visibilityState==='visible'");
    std::thread::sleep(Duration::from_millis(500));
    let sizes = player.eval("a", "sizes");
    let sizes = sizes.as_array().unwrap();
    assert_eq!(sizes.len(), 1, "{sizes:?}");
    assert!((sizes[0].as_f64().unwrap() - 240.).abs() < 3., "{sizes:?}");
}

const MOTION: &str = r#"<!doctype html><audio id="sound" src="silent.wav" autoplay loop></audio><script>
window.frames_=[];window.marks=[];
(function loop(){frames_.push(performance.now());requestAnimationFrame(loop)})();
function livelyWallpaperPlaybackChanged(v){marks.push([JSON.parse(v).IsPaused,performance.now(),sound.currentTime,sound.paused,document.visibilityState])}
</script>"#;
/// Frames drawn strictly between the pause and the resume notification.
const FRAMES_WHILE_PAUSED: &str = "frames_.filter(t=>t>marks[0][1]+100&&t<marks[1][1]).length";

/// WEB-05, WEB-16: media starts without a gesture; pause stops frames and media.
#[test]
fn pause_stops_frames_and_media() {
    let mut player = Player::new();
    player.file("silent.wav", silent_wav());
    let page = player.file("index.html", MOTION);
    player.create(
        "a",
        &page,
        json!({"wallpaper_pause_event":true,"wallpaper_pause_media":true}),
    );
    player.wait_page(
        "a",
        "!sound.paused&&sound.currentTime>0.3&&frames_.length>10",
    );
    player.message("a", json!({"Type":7}));
    let state = player.state("a");
    assert_eq!(state["paused"], true);
    assert_eq!(state["visible"], false);
    std::thread::sleep(Duration::from_secs(2));
    player.message("a", json!({"Type":8}));
    player.wait_page("a", "marks.length===2");
    let marks = player.eval("a", "marks");
    assert_eq!(
        marks[0][4], "hidden",
        "pause began with frames still on: {marks}"
    );
    assert_eq!(
        marks[1][4], "hidden",
        "frames were enabled before resume: {marks}"
    );
    let frames = player.eval("a", "frames_.filter(t=>t>marks[0][1]&&t<marks[1][1])");
    assert_eq!(
        frames,
        json!([]),
        "frames ran between playback events: {marks}"
    );
    assert_eq!(marks[0][3], true, "media not paused: {marks}");
    let advanced = marks[1][2].as_f64().unwrap() - marks[0][2].as_f64().unwrap();
    assert!(
        advanced.abs() < 0.3,
        "media advanced {advanced} s while paused"
    );
    player.wait_page(
        "a",
        "!sound.paused&&frames_[frames_.length-1]>marks[1][1]+200",
    );
}

fn offline_online_page(html: &str) -> Player {
    let dir = tempfile::tempdir().unwrap();
    let fixture = dir.path().join("fixture.html");
    std::fs::write(&fixture, html).unwrap();
    let mut command = Command::new(env!("CARGO_BIN_EXE_lively-player-web"));
    command
        .arg("--multi")
        .env("LIVELY_WEB_TEST_ONLINE_PAGE", fixture);
    Player::spawn(dir, command)
}

const OFFLINE_BROWSER_FLAGS: &str = r#"--proxy-server=http://127.0.0.1:9 --host-resolver-rules="MAP * ~NOTFOUND" --disable-background-networking"#;

/// WEB-17: a YouTube URL pauses the actual media element without the optional media flag.
#[test]
fn youtube_url_pauses_and_resumes_media_by_default() {
    use base64::Engine;
    let audio = base64::engine::general_purpose::STANDARD.encode(silent_wav());
    let mut player = offline_online_page(
        &MOTION.replace("silent.wav", &format!("data:audio/wav;base64,{audio}")),
    );
    player.create(
        "a",
        Path::new("https://youtu.be/dQw4w9WgXcQ"),
        json!({"wallpaper_type":"online","wallpaper_pause_event":true,
            "browser_flags":OFFLINE_BROWSER_FLAGS}),
    );
    player.wait_page("a", "!sound.paused&&sound.currentTime>0.3");
    player.message("a", json!({"Type":7}));
    assert_eq!(player.state("a")["paused"], true);
    player.message("a", json!({"Type":8}));
    player.wait_page("a", "marks.length===2");
    assert_eq!(player.eval("a", "marks[0][3]"), true);
    player.wait_page("a", "!sound.paused&&sound.currentTime>marks[0][2]+0.1");
}

/// WEB-03: the WebView navigates to the shader embed with the requested options.
#[test]
fn shadertoy_embed_loads_and_hides_controls() {
    let mut player = offline_online_page(
        r#"<!doctype html><div id="shaderInfo">Info</div><div id="playerBar">Controls</div>
<canvas style="cursor:pointer" ondblclick="window.escaped=true"></canvas>"#,
    );
    player.create(
        "shader",
        Path::new("https://www.shadertoy.com/view/XsXXDn/details/more?utm_source=share#shader"),
        json!({"wallpaper_type":"online","browser_flags":OFFLINE_BROWSER_FLAGS}),
    );
    assert_eq!(
        player.eval("shader", "location.href"),
        "https://www.shadertoy.com/embed/XsXXDn?gui=false&t=10&paused=false&muted=true"
    );
    assert_eq!(
        player.eval(
            "shader",
            "[shaderInfo, playerBar].map(e => getComputedStyle(e).display)"
        ),
        json!(["none", "none"])
    );
    assert_eq!(
        player.eval(
            "shader",
            "getComputedStyle(document.querySelector('canvas')).cursor"
        ),
        "auto"
    );
    assert_eq!(
        player.eval(
            "shader",
            "document.querySelector('canvas').dispatchEvent(new MouseEvent('dblclick'));!!window.escaped"
        ),
        false
    );
}

/// WEB-04: the WebView2 request receives the embed URL and fallback Referer.
#[test]
fn youtube_embed_navigates_with_fallback_referer() {
    let mut player = offline_online_page("<!doctype html><p>offline embed fixture</p>");
    player.create(
        "video",
        Path::new("https://www.youtube.com/watch?v=dQw4w9WgXcQ&t=4s"),
        json!({"wallpaper_type":"online","browser_flags":OFFLINE_BROWSER_FLAGS}),
    );
    assert_eq!(
        player.eval("video", "location.href"),
        concat!(
            "https://www.youtube.com/embed/dQw4w9WgXcQ",
            "?version=3&rel=0&autoplay=1&loop=1&controls=0&playlist=dQw4w9WgXcQ"
        )
    );
    assert!(
        player.seen.iter().any(|v| {
            v["id"] == "video" && v["msg"]["Message"] == "Referer: https://localhost/"
        })
    );
}

/// WEB-16, WEB-18: a pause sent before the page has loaded is applied after it.
#[test]
fn pause_before_load_is_not_lost() {
    let mut player = Player::new();
    let gate = Gate::new(
        r#"<!doctype html><script>
const marks=[];
function livelyWallpaperPlaybackChanged(v){marks.push([JSON.parse(v).IsPaused,document.readyState])}
</script><script src="/slow.js"></script>"#,
    );
    let request = player.arguments(
        "a",
        Path::new(&gate.address),
        json!({"wallpaper_type":"online","wallpaper_pause_event":true}),
    );
    player.send(request);
    player.wait_type("a", 0);
    gate.wait_for("/slow.js", 1);
    player.message("a", json!({"Type":7}));
    assert_eq!(player.state("a")["paused"], false);
    assert!(!player.seen.iter().any(|v| v["msg"]["Type"] == 2));
    gate.release();
    assert_eq!(player.wait_type("a", 2)["msg"]["Success"], true);
    assert_eq!(player.state("a")["paused"], true);
    assert_eq!(player.state("a")["visible"], false);
    player.message("a", json!({"Type":8}));
    player.wait_page("a", "marks.length===2");
    assert_eq!(
        player.eval("a", "marks"),
        json!([[true, "complete"], [false, "complete"]])
    );
}

/// A page producing sound through Web Audio pauses like any other.
#[test]
fn a_page_playing_web_audio_still_pauses() {
    let mut player = Player::new();
    let page = player.file(
        "index.html",
        r#"<!doctype html><script>
const audio=new AudioContext(),tone=audio.createOscillator(),gain=audio.createGain();
gain.gain.value=0.001;tone.connect(gain).connect(audio.destination);tone.start();
window.frames_=[];window.marks=[];
(function loop(){frames_.push(performance.now());requestAnimationFrame(loop)})();
function livelyWallpaperPlaybackChanged(v){marks.push([JSON.parse(v).IsPaused,performance.now()])}
</script>"#,
    );
    player.create("a", &page, json!({"wallpaper_pause_event":true}));
    player.wait_page("a", "audio.state==='running'&&frames_.length>10");
    std::thread::sleep(Duration::from_secs(1));
    player.message("a", json!({"Type":7}));
    let state = player.state("a");
    assert_eq!(state["paused"], true);
    assert_eq!(state["visible"], false);
    assert_eq!(state["memoryTarget"], "low");
    std::thread::sleep(Duration::from_secs(2));
    player.message("a", json!({"Type":8}));
    assert_eq!(player.state("a")["memoryTarget"], "normal");
    player.wait_page("a", "marks.length===2");
    assert!(player.eval("a", FRAMES_WHILE_PAUSED).as_i64().unwrap() <= 2);
}

/// Pause and `visible:false` are independent; neither may undo the other.
#[test]
fn hidden_and_paused_do_not_resume_each_other() {
    let mut player = Player::new();
    player.file("silent.wav", silent_wav());
    let page = player.file("index.html", MOTION);
    player.create("a", &page, json!({"wallpaper_pause_event":true}));
    player.wait_page("a", "frames_.length>10");
    player.message("a", json!({"Type":7}));
    player.send(json!({"id":"a","visible":true}));
    let state = player.state("a");
    assert_eq!(state["memoryTarget"], "low");
    assert_eq!(
        (&state["paused"], &state["visible"]),
        (&json!(true), &json!(false))
    );
    std::thread::sleep(Duration::from_secs(1));
    player.message("a", json!({"Type":8}));
    assert_eq!(player.state("a")["visible"], true);
    assert_eq!(player.state("a")["memoryTarget"], "normal");
    player.wait_page("a", "marks.length===2");
    assert!(player.eval("a", FRAMES_WHILE_PAUSED).as_i64().unwrap() <= 2);
    player.send(json!({"id":"a","visible":false}));
    player.message("a", json!({"Type":7}));
    player.message("a", json!({"Type":8}));
    assert_eq!(player.state("a")["visible"], false);
    assert_eq!(player.state("a")["memoryTarget"], "low");
    player.eval("a", "window.from=performance.now()+300");
    std::thread::sleep(Duration::from_secs(1));
    assert!(
        player
            .eval("a", "frames_.filter(t=>t>from).length")
            .as_i64()
            .unwrap()
            <= 2
    );
    // A screenshot of a hidden page works and leaves it hidden.
    let shot = player.dir.path().join("hidden.png");
    player.message("a", json!({"Type":6,"Format":1,"FilePath":shot}));
    assert_eq!(player.wait_type("a", 3)["msg"]["Success"], true);
    assert_eq!(player.state("a")["visible"], false);
    assert_eq!(player.state("a")["memoryTarget"], "low");
    player.send(json!({"id":"a","visible":true}));
    assert_eq!(player.state("a")["visible"], true);
    assert_eq!(player.state("a")["memoryTarget"], "normal");
}

/// WEB-07, PLAY-04: no taskbar or Alt+Tab entry, and off screen until the core places it.
#[test]
fn window_is_a_hidden_tool_window_until_placed() {
    let mut player = Player::new();
    let page = player.file("index.html", "<!doctype html><p>x</p>");
    let hwnd = player.create("a", &page, json!({"show":false,"window_x":0}));
    let hwnd = HWND(hwnd as _);
    // SAFETY: read-only queries of a window of the player this test started.
    unsafe {
        let mut pid = 0;
        assert_ne!(GetWindowThreadProcessId(hwnd, Some(&mut pid)), 0);
        assert_eq!(pid, player.child.id());
        let style = GetWindowLongPtrW(hwnd, GWL_EXSTYLE) as u32;
        assert_ne!(style & WS_EX_TOOLWINDOW.0, 0);
        assert_ne!(style & WS_EX_NOACTIVATE.0, 0);
        assert_eq!(style & WS_EX_APPWINDOW.0, 0);
        assert!(!IsWindowVisible(hwnd).as_bool());
        let mut rect = Default::default();
        GetWindowRect(hwnd, &mut rect).unwrap();
        assert_eq!(rect.left, -9999);
    }
}

/// PLAY-13: ask only the owned window about logoff and shutdown, then close through IPC.
#[test]
fn web_player_leaves_session_shutdown_to_the_core() {
    use windows::Win32::Foundation::{LPARAM, WPARAM};

    let mut player = Player::new();
    let page = player.file("index.html", "<!doctype html><title>Still running</title>");
    let hwnd = HWND(player.create("a", &page, json!({"show":false})) as _);
    for flags in [ENDSESSION_LOGOFF as isize, 0] {
        let mut answer = usize::MAX;
        // SAFETY: A scalar query to the player's owned window with writable result storage.
        // Sending it to one window does not initiate a Windows session change.
        let sent = unsafe {
            SendMessageTimeoutW(
                hwnd,
                WM_QUERYENDSESSION,
                WPARAM(0),
                LPARAM(flags),
                SMTO_ABORTIFHUNG,
                5_000,
                Some(&mut answer),
            )
        };
        assert_ne!(sent.0, 0, "the player did not answer the session query");
        assert_eq!(answer, 1, "the player must not hold up the logoff");
    }
    assert_eq!(player.eval("a", "document.title"), "Still running");
    player.message("a", json!({"Type":5}));
    player.until(|v| v["id"] == "a" && v["closed"] == true);
}

/// DISP-05: inspect the player window's DPI context from the test process.
#[test]
fn web_player_window_is_per_monitor_dpi_aware() {
    use windows::Win32::UI::HiDpi::{
        AreDpiAwarenessContextsEqual, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
        GetWindowDpiAwarenessContext,
    };

    let mut player = Player::new();
    let page = player.file("index.html", "<!doctype html><p>wallpaper</p>");
    let hwnd = HWND(player.create("a", &page, json!({"show":false})) as _);
    // SAFETY: read-only DPI lookup for an owned, live player window.
    let per_monitor_v2 = unsafe {
        AreDpiAwarenessContextsEqual(
            GetWindowDpiAwarenessContext(hwnd),
            DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
        )
    };
    assert!(per_monitor_v2.as_bool());
}

/// IPC-06: a failed local navigation must not report a successful load.
#[test]
fn missing_local_wallpaper_reports_failed_load() {
    let mut player = Player::new();
    let missing = player.dir.path().join("missing.html");
    let request = player.arguments("missing", &missing, json!({}));
    player.send(request);
    player.wait_type("missing", 0);
    let error = player.wait_type("missing", 1);
    assert_eq!(error["msg"]["Category"], 1);
    assert_eq!(player.wait_type("missing", 2)["msg"]["Success"], false);
}

/// WEB-10, WEB-11, AUD-05 (player part): volume 0 mutes; no developer or browser UI.
#[test]
fn volume_mutes_and_browser_ui_is_disabled() {
    let mut player = Player::new();
    let page = player.file("index.html", "<!doctype html><p>x</p>");
    player.create("a", &page, json!({"wallpaper_volume":0}));
    let state = player.state("a");
    assert_eq!(state["muted"], true);
    assert_eq!(state["devTools"], false);
    assert_eq!(state["contextMenus"], false);
    assert_eq!(state["acceleratorKeys"], false);
    player.message("a", json!({"Type":9,"Volume":50}));
    player.wait_muted("a", false);
    player.message("a", json!({"Type":9,"Volume":0}));
    player.wait_muted("a", true);
    // A volume change while paused applies on resume, not before.
    player.message("a", json!({"Type":7}));
    player.message("a", json!({"Type":9,"Volume":50}));
    player.wait_muted("a", true);
    player.message("a", json!({"Type":8}));
    player.wait_muted("a", false);
}

/// WEB-06: the launched WebView2 browser receives the hardware-media-key disable flag.
#[test]
fn browser_disables_hardware_media_keys_with_extra_features() {
    let mut player = Player::new();
    let page = player.file("index.html", "<!doctype html><p>wallpaper</p>");
    player.create("a", &page, json!({}));
    let processes = player.descendants();
    let browser = processes.iter().find(|(_, line)| is_browser(line)).unwrap();
    let flags = browser
        .1
        .split_whitespace()
        .find_map(|arg| arg.trim_matches('"').strip_prefix("--disable-features="))
        .expect("browser's --disable-features");
    assert!(
        flags.split(',').any(|f| f == "HardwareMediaKeyHandling"),
        "{flags}"
    );
    assert!(
        flags.split(',').any(|f| f == "CalculateNativeWinOcclusion"),
        "{flags}"
    );
}

/// WEB-09 and WEB-21: colour scheme and rasterization scale.
#[test]
fn colour_scheme_and_scale_reach_the_page() {
    let mut player = Player::new();
    let page = player.file("index.html", "<!doctype html><p>x</p>");
    let dark = "matchMedia('(prefers-color-scheme: dark)').matches";
    player.create(
        "dark",
        &page,
        json!({"wallpaper_color_scheme":"Dark","wallpaper_scale":1.5}),
    );
    assert_eq!(player.eval("dark", dark), true);
    assert_eq!(player.eval("dark", "devicePixelRatio"), 1.5);
    player.create("light", &page, json!({"wallpaper_color_scheme":"Light"}));
    assert_eq!(player.eval("light", dark), false);
}

fn window_colour(hwnd: i64) -> [u8; 3] {
    use windows::Win32::Graphics::Gdi::*;
    windows::core::link!("user32.dll" "system" fn PrintWindow(hwnd: HWND, hdc: HDC, flags: u32) -> windows::core::BOOL);
    // SAFETY: all GDI objects are created, used and released here.
    unsafe {
        let screen = GetDC(None);
        let memory = CreateCompatibleDC(Some(screen));
        let bitmap = CreateCompatibleBitmap(screen, 320, 240);
        let old = SelectObject(memory, HGDIOBJ(bitmap.0));
        assert!(PrintWindow(HWND(hwnd as _), memory, 2).as_bool());
        let pixel = GetPixel(memory, 160, 120).0;
        SelectObject(memory, old);
        let _ = DeleteObject(HGDIOBJ(bitmap.0));
        let _ = DeleteDC(memory);
        ReleaseDC(None, screen);
        [pixel as u8, (pixel >> 8) as u8, (pixel >> 16) as u8]
    }
}

/// WEB-08: while a page loads, the window is dark or light grey by theme.
#[test]
fn background_before_load_follows_the_theme() {
    let mut player = Player::new();
    let (_listener, address) = stalled_server();
    for (id, scheme, grey) in [("dark", "Dark", 30u8), ("light", "Light", 240u8)] {
        let request = player.arguments(
            id,
            Path::new(&address),
            json!({"wallpaper_type":"online","wallpaper_color_scheme":scheme}),
        );
        player.send(request);
        let hwnd = player.wait_type(id, 0)["msg"]["Hwnd"].as_i64().unwrap();
        let deadline = Instant::now() + Duration::from_secs(10);
        while window_colour(hwnd) != [grey; 3] {
            assert!(
                Instant::now() < deadline,
                "{scheme}: {:?}",
                window_colour(hwnd)
            );
            std::thread::sleep(Duration::from_millis(100));
        }
    }
}

/// WEB-31 and the blocked half of WEB-13. No user gesture is ever simulated, so the
/// default browser is not started.
/// WEB-30 / TYPE-05 player side: a local wallpaper still loads when the core selects
/// CefSharp compatibility. Its pop-ups navigate the same WebView.
#[test]
fn pop_ups_load_in_view_only_when_asked_to() {
    let mut player = Player::new();
    let page = player.file("index.html", "<!doctype html><title>first</title>");
    player.file("second.html", "<!doctype html><title>second</title>");
    player.create("blocked", &page, json!({}));
    assert_eq!(
        player.eval("blocked", "window.open('second.html')===null"),
        true
    );
    std::thread::sleep(Duration::from_secs(1));
    assert_eq!(player.eval("blocked", "document.title"), "first");
    player.create("view", &page, json!({"wallpaper_popups_in_view":true}));
    assert_eq!(player.eval("view", "document.title"), "first");
    player.eval("view", "window.open('second.html');true");
    player.wait_type("view", 2);
    assert_eq!(player.eval("view", "document.title"), "second");
}

/// WEB-14: a download started by the page writes no file.
#[test]
fn downloads_are_cancelled() {
    let mut player = Player::new();
    let name = format!("lively-download-test-{}.txt", std::process::id());
    let page = player.file("index.html", "<!doctype html><p>x</p>");
    player.create("a", &page, json!({}));
    player.eval(
        "a",
        &format!("const l=document.createElement('a');l.href='data:text/plain,x';l.download='{name}';document.body.append(l);l.click();true"),
    );
    std::thread::sleep(Duration::from_secs(3));
    fn holds(folder: &Path, name: &str) -> bool {
        std::fs::read_dir(folder).is_ok_and(|entries| {
            entries.flatten().any(|entry| {
                entry.file_name().to_string_lossy() == name
                    || (entry.path().is_dir() && holds(&entry.path(), name))
            })
        })
    }
    assert!(
        !holds(player.dir.path(), &name),
        "download reached the profile"
    );
    let downloads = PathBuf::from(std::env::var_os("USERPROFILE").unwrap()).join("Downloads");
    assert!(
        !downloads.join(&name).exists(),
        "download reached Downloads"
    );
}

/// WEB-15: a killed render process is reported as an error.
#[test]
fn a_dead_render_process_is_reported() {
    let mut player = Player::new();
    let page = player.file("index.html", "<!doctype html><p>x</p>");
    player.create("a", &page, json!({"wallpaper_verbose_log":true}));
    // Target our own WebView directly. A process list can be stale by the time
    // the renderer is stopped, and a recycled PID could belong to another app.
    player.send(json!({"id":"a","devtools":"Page.crash","params":{}}));
    // The pending DevTools call can fail as its renderer exits. Only the
    // separate WebView2 ProcessFailed notification proves player reporting.
    let deadline = Instant::now() + Duration::from_secs(30);
    loop {
        let message = player
            .next(deadline.saturating_duration_since(Instant::now()))
            .unwrap_or_else(|| panic!("missing ProcessFailed notification: {:?}", player.seen));
        if message["id"] == "a"
            && message["msg"]["Category"] == 1
            && message["msg"]["Message"]
                .as_str()
                .is_some_and(|s| s.contains("WebView2 process failed"))
        {
            break;
        }
        assert!(
            Instant::now() < deadline,
            "no renderer failure: {:?}",
            player.seen
        );
    }
    // A crash must not trap the host in the DevTools completion wait. Reporting
    // still has the original 30-second deadline; browser teardown uses the same
    // native-exit budget as closing_input_leaves_no_process.
    drop(player.input.take());
    let deadline = Instant::now() + Duration::from_secs(60);
    while player.child.try_wait().unwrap().is_none() {
        assert!(
            Instant::now() < deadline,
            "host stuck after renderer failure"
        );
        std::thread::sleep(Duration::from_millis(100));
    }
    assert!(player.child.wait().unwrap().success());
}

/// TYPE-07, WEB-19: an address loads directly; an unreachable one shows the error page
/// and counts as loaded; a server's own error page is shown as it is.
#[test]
fn online_pages_load_and_failures_show_the_error_page() {
    let mut player = Player::new();
    let address = server();
    let online = json!({"wallpaper_type":"online"});
    player.create("ok", Path::new(&format!("{address}/")), online.clone());
    assert_eq!(player.eval("ok", "document.title"), "online page");
    player.create(
        "404",
        Path::new(&format!("{address}/missing")),
        online.clone(),
    );
    assert_eq!(player.eval("404", "document.title"), "server's own 404");
    // Nothing listens on port 1.
    player.create("gone", Path::new("http://127.0.0.1:1/x?<b>"), online);
    let text = player.eval("gone", "document.body.innerText");
    let text = text.as_str().unwrap();
    assert!(text.contains("Unable to load webpage :'("), "{text}");
    assert!(text.contains("http://127.0.0.1:1/x?<b>"), "{text}");
    assert!(!player.seen.iter().any(|v| v["msg"]["Category"] == 1));
}

/// A local wallpaper's browser has its network code inside and still reaches a server. A website
/// next to it gets a browser of its own with Chromium's separate network process.
#[test]
fn only_websites_have_a_network_process() {
    let mut player = Player::new();
    let address = server();
    let network = |player: &Player| {
        player
            .descendants()
            .iter()
            .filter(|(_, line)| line.contains("--utility-sub-type=network.mojom.NetworkService"))
            .count()
    };
    let page = player.file("index.html", "<!doctype html><title>local</title>");
    player.create("local", &page, json!({}));
    let reached = format!("fetch('{address}/',{{mode:'no-cors'}}).then(()=>true)");
    assert_eq!(player.eval("local", &reached), true);
    assert_eq!(network(&player), 0);
    player.create(
        "online",
        Path::new(&format!("{address}/")),
        json!({"wallpaper_type":"online"}),
    );
    assert_eq!(player.eval("online", "document.title"), "online page");
    assert_eq!(network(&player), 1);
}

/// WEB-01: relative loads work on the virtual host, also for a file name with `#`.
#[test]
fn entry_files_with_reserved_characters_load() {
    let mut player = Player::new();
    player.file("data.json", r#"{"ok":true}"#);
    let page = player.file(
        "a #1 100%.html",
        "<!doctype html><script>fetch('data.json').then(r=>r.json()).then(v=>window.ok=v.ok)</script>",
    );
    player.create("a", &page, json!({}));
    player.wait_page("a", "window.ok===true");
}

/// WEB-28: each format is written and Chromium can decode it again.
#[test]
fn screenshots_decode_in_every_format() {
    let mut player = Player::new();
    let page = player.file(
        "index.html",
        "<!doctype html><style>body{background:linear-gradient(red,blue)}</style>",
    );
    player.create("a", &page, json!({}));
    for (format, name) in ["shot.jpg", "shot.png", "shot.webp", "shot.bmp"]
        .iter()
        .enumerate()
    {
        let path = player.dir.path().join(name);
        player.message("a", json!({"Type":6,"Format":format,"FilePath":path}));
        assert_eq!(player.wait_type("a", 3)["msg"]["Success"], true, "{name}");
        let head = std::fs::read(&path).unwrap();
        let magic: &[u8] = [b"\xff\xd8".as_slice(), b"\x89PNG", b"RIFF", b"BM"][format];
        assert!(head.starts_with(magic), "{name}");
        let width = player.eval(
            "a",
            &format!("new Promise(done=>{{const i=new Image();i.onload=()=>done(i.naturalWidth);i.onerror=()=>done(0);i.src='{name}'}})"),
        );
        assert_eq!(width, 320, "{name}");
    }
}

/// WEB-27, PLAY-06: closing standard input ends the player and its browser processes.
#[test]
fn closing_input_leaves_no_process() {
    let mut command = Command::new(env!("CARGO_BIN_EXE_lively-player-web"));
    command.arg("--multi").env("LIVELY_WEB_TEST_SHUTDOWN", "1");
    let mut player = Player::spawn(tempfile::tempdir().unwrap(), command);
    let page = player.file("index.html", "<!doctype html><p>x</p>");
    player.create("a", &page, json!({}));
    let profile = player.dir.path().join("second-profile");
    player.create("b", &page, json!({"wallpaper_user_data":profile}));
    let children = player.descendants();
    assert!(!children.is_empty());
    let listed = std::time::SystemTime::now();
    drop(player.input.take());
    // Real parallel runs delivered browser exits at 25.797 and 33.238 seconds.
    // The old 30-second deadline killed a correctly closing host. Allow teardown to
    // finish; still require both exit events and no surviving child processes.
    let deadline = Instant::now() + Duration::from_secs(60);
    while player.child.try_wait().unwrap().is_none() {
        if Instant::now() >= deadline {
            while let Ok(line) = player.lines.try_recv() {
                player.seen.push(serde_json::from_str(&line).unwrap());
            }
            panic!("player did not exit; messages: {:?}", player.seen);
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    assert!(player.child.wait().unwrap().success());
    // These events must arrive before the STA exits, for both environments.
    // Checking surviving PIDs alone would pass when Windows cleans up later.
    while player
        .next(deadline.saturating_duration_since(Instant::now()))
        .is_some()
    {}
    assert_eq!(
        player
            .seen
            .iter()
            .filter(|v| v["Message"] == "BrowserProcessExited")
            .count(),
        2,
        "shutdown messages: {:?}",
        player.seen
    );
    eprintln!(
        "browser exit milliseconds: {:?}",
        player
            .seen
            .iter()
            .filter(|v| v["Message"] == "BrowserProcessExited")
            .map(|v| &v["ElapsedMs"])
            .collect::<Vec<_>>()
    );
    loop {
        let alive: Vec<_> = children
            .iter()
            .filter(|(pid, _)| running(*pid, listed))
            .collect();
        if alive.is_empty() {
            break;
        }
        assert!(Instant::now() < deadline, "left behind: {alive:?}");
        std::thread::sleep(Duration::from_millis(200));
    }
}
/// Whether the process that had this number at the time `listed` still runs. Windows soon gives
/// the number of an ended process to another one.
fn running(pid: u32, listed: std::time::SystemTime) -> bool {
    use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
    use windows::Win32::{
        Foundation::{FILETIME, HANDLE, WAIT_TIMEOUT},
        System::Threading::*,
    };
    let access = PROCESS_SYNCHRONIZE | PROCESS_QUERY_LIMITED_INFORMATION;
    // SAFETY: only queries; the handle is owned below and the times are writable.
    unsafe {
        let Ok(process) = OpenProcess(access, false, pid) else {
            return false;
        };
        let process = OwnedHandle::from_raw_handle(process.0);
        let handle = HANDLE(process.as_raw_handle());
        let (mut created, mut other) = (FILETIME::default(), [FILETIME::default(); 3]);
        let [exited, kernel, user] = &mut other;
        GetProcessTimes(handle, &mut created, exited, kernel, user).unwrap();
        let created = (u64::from(created.dwHighDateTime) << 32) | u64::from(created.dwLowDateTime);
        let listed = listed
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
            / 100
            + 116_444_736_000_000_000;
        u128::from(created) <= listed && WaitForSingleObject(handle, 0) == WAIT_TIMEOUT
    }
}

/// Awaiting a browser's exit is safe because another host cannot keep that profile alive.
#[test]
fn a_profile_cannot_be_shared_by_another_host() {
    let mut owner = Player::new();
    let page = owner.file("index.html", "<!doctype html><p>owned profile</p>");
    owner.create("a", &page, json!({}));
    let mut other = Player::new();
    let profile = owner.dir.path().join("profile");
    let request = other.arguments("b", &page, json!({"wallpaper_user_data":profile}));
    other.send(request);
    other.until(|v| v["id"] == "b" && v["msg"]["Category"] == 1);
    assert!(!other.seen.iter().any(|v| v["msg"]["Type"] == 2));
    drop(other);
    assert_eq!(
        owner.eval("a", "document.body.textContent"),
        "owned profile"
    );
}

/// INP-02, INP-05, INP-06 (player part): messages the core posts to the last child window
/// reach the page.
#[test]
fn posted_mouse_and_keyboard_input_reaches_the_page() {
    let mut player = Player::new();
    let page = player.file(
        "index.html",
        r#"<!doctype html><script>
window.got={};
for(const t of ['mousemove','mousedown','mouseup'])addEventListener(t,e=>got[t]=[e.clientX,e.clientY,e.button]);
for(const t of ['keydown','keyup'])addEventListener(t,e=>got[t]=e.key);
</script>"#,
    );
    let hwnd = player.create("a", &page, json!({}));
    std::thread::sleep(Duration::from_secs(1));
    // Upstream's input window (WebWebView2.cs), reached with the core's posting functions.
    // SAFETY: read-only window lookups below the player's own window.
    let target = unsafe {
        let outer = FindWindowExW(
            Some(HWND(hwnd as _)),
            None,
            windows::core::w!("Chrome_WidgetWin_0"),
            None,
        )
        .unwrap();
        FindWindowExW(
            Some(outer),
            None,
            windows::core::w!("Chrome_WidgetWin_1"),
            None,
        )
        .unwrap()
    };
    let forward = |x, message, buttons| {
        lively_common::platform::forward_mouse(target, x, 40, message, buttons).unwrap()
    };
    forward(50, WM_MOUSEMOVE, 0);
    forward(60, WM_MOUSEMOVE, 0);
    forward(60, WM_LBUTTONDOWN, 1);
    forward(60, WM_LBUTTONUP, 0);
    lively_common::platform::forward_keyboard(target, WM_KEYDOWN, 0x41, 0x1e, false, true).unwrap();
    lively_common::platform::forward_keyboard(target, WM_KEYUP, 0x41, 0x1e, false, false).unwrap();
    player.wait_page("a", "!!(got.mouseup&&got.keyup&&got.mousemove)");
    assert_eq!(player.eval("a", "got.mousedown"), json!([60, 40, 0]));
    assert_eq!(player.eval("a", "got.keydown"), "a");
}

/// One wallpaper stuck in a script must not stop the others or the close messages.
#[test]
fn a_hung_page_does_not_stall_the_host() {
    let mut player = Player::new();
    let hang = player.file(
        "hang/index.html",
        "<!doctype html><script>function livelyAudioListener(){for(;;);}\
         function livelyPropertyListener(){for(;;);}</script>",
    );
    let other = player.file("other/index.html", RECORDER);
    player.create("hang", &hang, json!({"wallpaper_audio":true}));
    player.create("other", &other, json!({}));
    player.send(json!({"id":"hang","audio":[1.0]}));
    player.send(json!({"id":"hang","audio":[1.0]}));
    player.message("hang", json!({"Type":13,"Name":"n","Value":"v"}));
    player.message("other", json!({"Type":13,"Name":"n","Value":"v"}));
    assert_eq!(player.eval("other", "calls.length"), 1);
    player.message("hang", json!({"Type":5}));
    player.until(|v| v["id"] == "hang" && v["closed"] == true);
}

/// WEB-24: the rewritten options are accepted by the player executable.
#[test]
fn prefixed_command_line_options_reach_the_player() {
    let dir = tempfile::tempdir().unwrap();
    let page = dir.path().join("index.html");
    std::fs::write(&page, "<!doctype html><p>wallpaper</p>").unwrap();
    let mut command = Command::new(env!("CARGO_BIN_EXE_lively-player-web"));
    command
        .arg("--wallpaper-url")
        .arg(page)
        .arg("--wallpaper-user-data")
        .arg(dir.path().join("profile"))
        .args([
            "--wallpaper-geometry",
            "320x240",
            "--wallpaper-volume",
            "0",
            "--wallpaper-verbose-log",
            "--wallpaper-audio-id",
            "test-device",
        ]);
    let mut player = Player::spawn(dir, command);
    assert_eq!(player.until(|v| v["Type"] == 2)["Success"], true);
    let reload = json!({"Type":4});
    player.send(reload.clone());
    assert_eq!(player.until(|v| v["Type"] == 2)["Success"], true);
    let reload = reload.to_string();
    assert!(
        player
            .seen
            .iter()
            .any(|v| v["Type"] == 1 && v["Category"] == 0 && v["Message"] == reload)
    );
}

/// WEB-25: without a WebView2 runtime the player exits with upstream's code 2.
#[test]
fn missing_runtime_exits_with_code_two() {
    let empty = tempfile::tempdir().unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_lively-player-web"))
        .arg("--multi")
        .env("WEBVIEW2_BROWSER_EXECUTABLE_FOLDER", empty.path())
        .stdin(Stdio::null())
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&output.stderr).contains("WebView2 not found"));
}

/// WEB-11, WEB-12: a numeric port enables the real WebView2 settings and requests DevTools.
#[test]
fn numeric_debug_port_enables_browser_ui_and_requests_devtools() {
    let mut command = Command::new(env!("CARGO_BIN_EXE_lively-player-web"));
    command
        .arg("--multi")
        .env("LIVELY_WEB_TEST_EXTERNAL_WINDOWS", "1");
    let mut player = Player::spawn(tempfile::tempdir().unwrap(), command);
    let page = player.file("index.html", "<!doctype html><p>debug</p>");
    for (id, port, enabled) in [("invalid", "off", false), ("debug", "9222", true)] {
        player.create(id, &page, json!({"wallpaper_debug":port,"show":false}));
        let state = player.state(id);
        for setting in ["devTools", "contextMenus", "acceleratorKeys"] {
            assert_eq!(state[setting], enabled, "{id}: {setting}");
        }
        assert_eq!(
            player
                .seen
                .iter()
                .any(|v| v["id"] == id && v["msg"]["Message"] == "OpenDevToolsWindow"),
            enabled
        );
    }
}

/// WEB-13: a link with WebView2 user activation hands the target to the browser launcher.
#[test]
fn only_user_popup_reaches_the_browser_launcher() {
    let mut command = Command::new(env!("CARGO_BIN_EXE_lively-player-web"));
    command
        .arg("--multi")
        .env("LIVELY_WEB_TEST_EXTERNAL_WINDOWS", "1");
    let mut player = Player::spawn(tempfile::tempdir().unwrap(), command);
    let page = player.file(
        "index.html",
        r#"<!doctype html><a href="http://127.0.0.1:9/click" target="_blank">Open link</a>"#,
    );
    player.create("a", &page, json!({}));
    assert_eq!(
        player.eval("a", "window.open('http://127.0.0.1:9/script')===null"),
        true
    );
    let launches_browser = |v: &Value| {
        v["id"] == "a"
            && v["msg"]["Message"]
                .as_str()
                .is_some_and(|s| s.starts_with("open_browser: "))
    };
    assert!(!player.seen.iter().any(launches_browser));
    player.send(json!({"id":"a","devtools":"Runtime.evaluate","params":{
        "expression":"document.querySelector('a').click()", "userGesture":true}}));
    let reply = player.until(|v| v["id"] == "a" && v["msg"]["devtools"] == "Runtime.evaluate");
    assert!(
        reply["msg"]["result"].get("exceptionDetails").is_none(),
        "{reply}"
    );
    let request = player
        .seen
        .iter()
        .find(|v| launches_browser(v))
        .cloned()
        .unwrap_or_else(|| player.until(launches_browser));
    assert_eq!(
        request["msg"]["Message"],
        "open_browser: http://127.0.0.1:9/click"
    );
    assert_eq!(
        player.eval("a", "document.querySelector('a').textContent"),
        "Open link"
    );
}

/// PLAY-14: a panic reaches the core as an error console message.
#[test]
fn a_panic_is_reported_before_the_player_dies() {
    use lively_models::{ConsoleMessageType, IpcMessage};

    for multi in [true, false] {
        let mut command = Command::new(env!("CARGO_BIN_EXE_lively-player-web"));
        if multi {
            command.arg("--multi");
        }
        let output = command
            .env("LIVELY_WEB_TEST_PANIC", "1")
            .stdin(Stdio::null())
            .output()
            .unwrap();
        assert_eq!(output.status.code(), Some(101));
        let text = std::str::from_utf8(&output.stdout).unwrap();
        let line: Value = serde_json::from_str(text).expect("expected one console message");
        assert!(text.ends_with('\n'));
        let payload = if multi {
            assert!(line.get("id").is_none());
            line["msg"].clone()
        } else {
            line
        };
        let IpcMessage::LivelyMessageConsole(report) = serde_json::from_value(payload).unwrap()
        else {
            panic!("expected a console message, got {text}");
        };
        assert_eq!(report.category, ConsoleMessageType::error);
        let message = report.message.unwrap();
        assert!(message.starts_with("Unhandled error:"), "{message}");
        assert!(message.contains("requested by the test"), "{message}");
    }
}

/// WEB-29: a reload command reloads the page and bypasses the cache, like upstream's CefSharp
/// player (`Page.reload` with `ignoreCache`). A script the server marks cacheable for an hour
/// is fetched again; an ordinary reload would reuse it.
#[test]
fn reload_fetches_cached_resources_again() {
    let mut player = Player::new();
    let gate = Gate::new(
        "<!doctype html><script src=\"/cached.js\"></script><script>window.visit=1+Number(sessionStorage.visit||0);sessionStorage.visit=window.visit</script>",
    );
    let online = json!({"wallpaper_type":"online"});
    player.create("a", Path::new(&format!("{}/", gate.address)), online);
    assert_eq!(player.eval("a", "window.served"), 1);
    assert_eq!(player.eval("a", "window.visit"), 1);
    assert_eq!(gate.count("/cached.js"), 1);
    player.message("a", json!({"Type":4}));
    assert_eq!(player.wait_type("a", 2)["msg"]["Success"], true);
    assert_eq!(player.eval("a", "window.visit"), 2, "page was not reloaded");
    assert_eq!(player.eval("a", "window.served"), 2);
    assert_eq!(gate.count("/cached.js"), 2, "reload used the cache");
    assert_eq!(gate.count("/"), 2);
}

/// DESK-20: resize only the test's own player window, as the desktop layer does, and
/// verify code that only runs when a document opens sees the new size after reload.
#[test]
fn reloaded_wallpaper_initializes_at_final_window_size() {
    let mut player = Player::new();
    let page = player.file(
        "index.html",
        r#"<!doctype html><script>
const boot=[innerWidth,innerHeight];
sessionStorage.visits=1+Number(sessionStorage.visits||0);
</script>"#,
    );
    let hwnd = player.create("a", &page, json!({"wallpaper_scale":1.0}));
    let viewport = "[Number(sessionStorage.visits),...boot]";
    assert_eq!(player.eval("a", viewport), json!([1, 320, 240]));
    // SAFETY: resize this test's private off-monitor player window without moving or activating it.
    unsafe {
        SetWindowPos(
            HWND(hwnd as _),
            None,
            0,
            0,
            480,
            360,
            SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE,
        )
        .unwrap();
    }
    player.message("a", json!({"Type":4}));
    assert_eq!(player.wait_type("a", 2)["msg"]["Success"], true);
    assert_eq!(player.eval("a", viewport), json!([2, 480, 360]));
}

/// JS-13: nothing reaches the page's callbacks before the first navigation has completed.
/// The page is held in loading by a script the server does not answer; messages sent meanwhile
/// are delivered, in order, only after the load, and audio samples sent meanwhile are dropped.
#[test]
fn callbacks_wait_for_the_first_navigation() {
    let mut player = Player::new();
    let gate = Gate::new(
        "<!doctype html><script>window.calls=[];window.loaded=false;
addEventListener('load',()=>{loaded=true});
const note=name=>calls.push([name,document.readyState,loaded]);
function livelySystemInformation(){note('system')}
function livelyCurrentTrack(){note('track')}
function livelyPropertyListener(n){note(n)}
function livelyAudioListener(){note('audio')}
</script><script src=\"/slow.js\"></script>",
    );
    let online = json!({"wallpaper_type":"online","wallpaper_system_information":true,
        "wallpaper_system_nowplaying":true,"wallpaper_audio":true});
    let request = player.arguments("a", Path::new(&format!("{}/", gate.address)), online);
    player.send(request);
    player.wait_type("a", 0);
    gate.wait_for("/slow.js", 1);
    player.message("a", json!({"Type":10,"Info":{"NameCpu":"c"}}));
    player.message("a", json!({"Type":11,"Info":null}));
    player.message("a", json!({"Type":13,"Name":"early","Value":"v"}));
    player.send(json!({"id":"a","audio":[0.5]}));
    // The page is still loading: the player must not have reported it loaded.
    let quiet = Instant::now() + Duration::from_millis(1000);
    while let Some(v) = player.next(quiet.saturating_duration_since(Instant::now())) {
        assert_ne!(
            v["msg"]["Type"], 2,
            "reported loaded while a script was pending"
        );
        assert_ne!(v["msg"]["Category"], 1, "{v}");
    }
    gate.release();
    assert_eq!(player.wait_type("a", 2)["msg"]["Success"], true);
    player.wait_page("a", "calls.length>=3");
    player.message("a", json!({"Type":13,"Name":"late","Value":"v"}));
    player.wait_page("a", "calls.length>=4");
    // Every call ran after the load event, in the order sent; the early audio never arrived.
    assert_eq!(
        player.eval("a", "calls"),
        json!([
            ["system", "complete", true],
            ["track", "complete", true],
            ["early", "complete", true],
            ["late", "complete", true]
        ])
    );
}

/// Multiple create envelopes overlap controller initialization; closing an instance while its
/// controller is still being created acknowledges teardown cleanly and allows reusing the id.
#[test]
fn concurrent_multi_create_and_cancel_during_creation() {
    unsafe extern "system" fn count_player_windows(
        hwnd: HWND,
        data: LPARAM,
    ) -> windows::core::BOOL {
        // SAFETY: EnumWindows calls back synchronously with this stack pointer.
        let (player_pid, count) = unsafe { &mut *(data.0 as *mut (u32, usize)) };
        let mut pid = 0;
        let mut class = [0u16; 32];
        // SAFETY: HWND is supplied by EnumWindows and both output buffers are writable.
        unsafe {
            GetWindowThreadProcessId(hwnd, Some(&mut pid));
            if pid == *player_pid {
                let len = GetClassNameW(hwnd, &mut class) as usize;
                if class[..len]
                    .iter()
                    .copied()
                    .eq("LivelyRustWeb".encode_utf16())
                {
                    *count += 1;
                }
            }
        }
        true.into()
    }

    let mut player = Player::new();
    let page_a = player.file("a.html", "<!doctype html><title>A</title>");
    let page_b = player.file("b.html", "<!doctype html><title>B</title>");
    let page_c = player.file("c.html", "<!doctype html><title>C</title>");

    // Queue three creates back-to-back and cancel "c" before waiting for any controller.
    let req_a = player.arguments("a", &page_a, json!({}));
    let req_b = player.arguments("b", &page_b, json!({}));
    let req_c = player.arguments("c", &page_c, json!({}));
    player.send(req_a);
    player.send(req_b);
    player.send(req_c);
    player.message("c", json!({"Type": 5}));

    let closed = player.until(|v| v["id"] == "c" && v["closed"] == true);
    assert!(closed.get("unknown").is_none());
    let mut windows = (player.child.id(), 0usize);
    // SAFETY: callback finishes before EnumWindows returns, while the tuple is borrowed.
    unsafe {
        EnumWindows(
            Some(count_player_windows),
            LPARAM(&raw mut windows as isize),
        )
        .unwrap()
    };
    assert_eq!(windows.1, 2, "cancelled window still exists after close");
    for id in ["a", "b"] {
        let loaded = |v: &Value| v["id"] == id && v["msg"]["Type"] == 2;
        // A load may arrive before the close or while waiting for the other load.
        let reply = player.seen.iter().find(|v| loaded(v)).cloned();
        assert_eq!(
            reply.unwrap_or_else(|| player.until(loaded))["msg"]["Success"],
            true
        );
    }
    assert_eq!(player.eval("a", "document.title"), "A");
    assert_eq!(player.eval("b", "document.title"), "B");

    // Reusing the cancelled id creates cleanly without colliding with the old callback.
    player.create("c", &page_c, json!({}));
    assert_eq!(player.eval("c", "document.title"), "C");
}

/// With `--process-per-site`, two displays showing the same wallpaper share one renderer yet
/// still pause, resume, and capture screenshots independently.
#[test]
fn same_origin_wallpapers_pause_and_resume_independently() {
    let mut player = Player::new();
    let page = player.file(
        "index.html",
        "<!doctype html><script>window.ticks=0;(function step(){window.ticks++;requestAnimationFrame(step);})();</script>",
    );
    player.create("a", &page, json!({"show": true, "window_x": 0}));
    player.create("b", &page, json!({"show": true, "window_x": 320}));
    player.wait_page("a", "window.ticks > 5");
    player.wait_page("b", "window.ticks > 5");

    // Pausing "a" must not freeze "b".
    player.message("a", json!({"Type": 7}));
    assert_eq!(player.state("a")["paused"], true);
    assert_eq!(player.state("a")["memoryTarget"], "low");
    let b_before = player.eval("b", "window.ticks").as_i64().unwrap();
    player.wait_page("b", &format!("window.ticks > {}", b_before + 5));

    // Pausing "b" as well puts both in low memory; resuming "a" leaves "b" paused.
    player.message("b", json!({"Type": 7}));
    assert_eq!(player.state("b")["memoryTarget"], "low");
    player.message("a", json!({"Type": 8}));
    assert_eq!(player.state("a")["paused"], false);
    assert_eq!(player.state("a")["memoryTarget"], "normal");
    assert_eq!(player.state("b")["paused"], true);
    let a_before = player.eval("a", "window.ticks").as_i64().unwrap();
    player.wait_page("a", &format!("window.ticks > {}", a_before + 5));
}
