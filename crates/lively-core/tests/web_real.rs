//! End-to-end core tests against the REAL `lively-player-web` binary (not `fake_web`):
//! TYPE-05, TYPE-06, WEB-23, WEB-20, SET-52, and WEB-32.
#![cfg(windows)]
mod support;

use lively_common::identity::{Environment, Identity, Profile};
use lively_models::WallpaperArrangement;
use serde_json::{Value, json};
use std::{
    path::Path,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};
use support::harness::{Core, Data, web_player_executable};
use windows::{
    Win32::{Foundation::*, Media::Audio::*, System::Com::*, UI::WindowsAndMessaging::*},
    core::{BOOL, GUID},
};

const WEB: i32 = 1;
const WEBAUDIO: i32 = 2;

/// KSDATAFORMAT_SUBTYPE_IEEE_FLOAT = {00000003-0000-0010-8000-00aa00389b71}.
const IEEE_FLOAT_SUBTYPE: GUID = GUID::from_u128(0x0000_0003_0000_0010_8000_00aa_0038_9b71);

fn isolated_paths(root: &Path) -> lively_common::CommonPaths {
    Profile::resolve_with(Some(root), Identity::Rust, &Environment::current())
        .unwrap()
        .paths()
}

/// Top-level `LivelyRustWeb` window titles belonging to `pid`.
fn web_window_titles(pid: u32) -> Vec<String> {
    struct Search {
        pid: u32,
        titles: Vec<String>,
    }
    unsafe extern "system" fn visit(window: HWND, data: LPARAM) -> BOOL {
        // SAFETY: `data` points to `Search` on the caller's stack for this synchronous EnumWindows.
        unsafe {
            let search = &mut *(data.0 as *mut Search);
            let mut owner = 0;
            GetWindowThreadProcessId(window, Some(&mut owner));
            if owner != search.pid {
                return true.into();
            }
            let mut class = [0u16; 64];
            let class_len = GetClassNameW(window, &mut class) as usize;
            if String::from_utf16_lossy(&class[..class_len]) != "LivelyRustWeb" {
                return true.into();
            }
            let mut title = [0u16; 1024];
            let title_len = GetWindowTextW(window, &mut title) as usize;
            search
                .titles
                .push(String::from_utf16_lossy(&title[..title_len]));
        }
        true.into()
    }
    let mut search = Search {
        pid,
        titles: Vec::new(),
    };
    // SAFETY: `search` lives for the entire synchronous EnumWindows call.
    unsafe {
        let _ = EnumWindows(Some(visit), LPARAM(&mut search as *mut Search as isize));
    }
    search.titles
}

async fn wait_for_web_pid(core: &Core, player_path: &Path) -> u32 {
    let exe = player_path
        .file_name()
        .unwrap()
        .to_string_lossy()
        .into_owned();
    let players = core.wait_players(&exe, 1).await;
    let pid = players[0].pid();
    for p in players {
        p.release();
    }
    pid
}

/// Plays a quiet 1 kHz IEEE-float sine tone on the default render endpoint until `stop` is set
/// or `max_duration` elapses.
fn play_quiet_tone(
    frequency_hz: f64,
    amplitude: f32,
    max_duration: Duration,
    stop: Arc<AtomicBool>,
) {
    // SAFETY: initializes COM on this dedicated tone thread and cleans up all COM resources.
    unsafe {
        let com_ok = CoInitializeEx(None, COINIT_MULTITHREADED).is_ok();
        let run = || {
            let enumerator: IMMDeviceEnumerator =
                CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL).unwrap();
            let device = enumerator
                .GetDefaultAudioEndpoint(eRender, eMultimedia)
                .expect("default render endpoint required");
            let client: IAudioClient = device.Activate(CLSCTX_ALL, None).unwrap();
            let format = client.GetMixFormat().unwrap();
            let channels = (*format).nChannels as usize;
            let rate = (*format).nSamplesPerSec as f64;
            let bits = (*format).wBitsPerSample;
            let tag = (*format).wFormatTag;
            let ieee_float = if tag == 3 {
                true
            } else if tag == 65534 && (*format).cbSize >= 22 {
                let sub = (*format.cast::<WAVEFORMATEXTENSIBLE>()).SubFormat;
                sub == IEEE_FLOAT_SUBTYPE
            } else {
                false
            };
            let init = client.Initialize(AUDCLNT_SHAREMODE_SHARED, 0, 1_000_000, 0, format, None);
            CoTaskMemFree(Some(format.cast()));
            init.unwrap();
            assert!(bits == 32 && ieee_float && channels > 0);

            let buffer_frames = client.GetBufferSize().unwrap();
            let render: IAudioRenderClient = client.GetService().unwrap();
            let mut frame_index: u64 = 0;

            let write_frames = |count: u32, frame_index: &mut u64| {
                let ptr = render.GetBuffer(count).unwrap().cast::<f32>();
                for frame in 0..count as usize {
                    let sample = amplitude
                        * (std::f64::consts::TAU * frequency_hz * (*frame_index as f64) / rate)
                            .sin() as f32;
                    for ch in 0..channels {
                        *ptr.add(frame * channels + ch) = sample;
                    }
                    *frame_index += 1;
                }
                render.ReleaseBuffer(count, 0).unwrap();
            };

            write_frames(buffer_frames, &mut frame_index);
            client.Start().unwrap();
            let end = Instant::now() + max_duration;
            while Instant::now() < end && !stop.load(Ordering::Relaxed) {
                std::thread::sleep(Duration::from_millis(20));
                let padding = client.GetCurrentPadding().unwrap();
                let available = buffer_frames.saturating_sub(padding);
                if available > 0 {
                    write_frames(available, &mut frame_index);
                }
            }
            let _ = client.Stop();
        };
        run();
        if com_ok {
            CoUninitialize();
        }
    }
}

#[test]
#[ignore = "requires built LIVELY_WEB_PLAYER and WebView2 runtime"]
// TYPE-05: setting a local HTML wallpaper (Type 1) through core RPC loads the real page in
// `lively-player-web` and proves page execution via both document title and rendered screenshot.
fn type05_local_html_loads_in_real_web_player_and_reports_back() {
    let player = web_player_executable();
    let data = Data::new(1, |_| {});
    let (folder, file) = data.wallpaper("local-html", WEB, "index.html");
    std::fs::write(
        Path::new(&folder).join("token.json"),
        r#"{"marker":"type05-loaded-ok"}"#,
    )
    .unwrap();
    std::fs::write(
        file,
        r#"<!doctype html><html><body style="margin:0;background:rgb(200,20,20)"><script>
fetch('token.json').then(r=>r.json()).then(d=>{
  if (location.protocol==='https:' && location.hostname.endsWith('.localhost')) {
    document.body.style.background='rgb(18,210,96)';
    document.title='type05:'+d.marker;
  }
});
</script></body></html>"#,
    )
    .unwrap();

    lively_ipc::runtime().unwrap().block_on(async {
        let mut core = Core::start(&data, "WebRealType05", &[("LIVELY_WEB_PLAYER", &player)]).await;
        core.set(&folder, 1).await.unwrap();
        core.wait_running(1).await;

        let mut stream = core.desktop.get_wallpapers(()).await.unwrap().into_inner();
        let entry = stream.message().await.unwrap().expect("running wallpaper");
        assert_eq!(entry.category, WEB);
        assert!(stream.message().await.unwrap().is_none());

        let web_pid = wait_for_web_pid(&core, &player).await;
        let deadline = Instant::now() + Duration::from_secs(30);
        loop {
            if web_window_titles(web_pid)
                .iter()
                .any(|t| t == "type05:type05-loaded-ok")
            {
                break;
            }
            assert!(
                Instant::now() < deadline,
                "real web page did not report back via title: {:?}",
                web_window_titles(web_pid)
            );
            tokio::time::sleep(Duration::from_millis(50)).await;
        }

        let shot = data.temp.path().join("type05.png");
        let deadline = Instant::now() + Duration::from_secs(30);
        loop {
            if core.screenshot(1, &shot).await.is_ok()
                && let Ok(img) = image::open(&shot)
            {
                let px = img.to_rgb8().get_pixel(160, 120).0;
                if px[0] < 40 && px[1] > 180 && px[2] > 70 {
                    break;
                }
            }
            assert!(
                Instant::now() < deadline,
                "rendered page pixel never matched script output"
            );
            tokio::time::sleep(Duration::from_millis(100)).await;
        }

        core.shut_down().await;
    });
}

#[test]
#[ignore = "requires built LIVELY_WEB_PLAYER, WebView2 runtime, and a default audio output device"]
// TYPE-06, WEB-23: Type 2 (webaudio) and Type 1 with `--audio` both receive non-zero 128-bin
// `livelyAudioListener` spectra while a quiet 1 kHz tone plays; Type 1 without `--audio` gets none.
fn type06_and_web23_audio_spectrum_reaches_only_opted_in_wallpapers() {
    let player = web_player_executable();
    let data = Data::new(3, |_| {});

    let page_html = |tag: &str| {
        format!(
            r#"<!doctype html><html><body style="margin:0;background:rgb(0,0,220)"><script>
let calls=0, maxPeak=0, peakBin=-1, lenOk=true;
function publish(){{ document.title='{tag}:'+JSON.stringify({{calls,lenOk,maxPeak,peakBin}}); }}
publish();
function livelyAudioListener(a){{
  calls++;
  if(!Array.isArray(a) || a.length!==128) lenOk=false;
  let localPeak=0, localBin=0;
  for(let i=0;i<a.length;i++){{ if(a[i]>localPeak){{ localPeak=a[i]; localBin=i; }} }}
  if(localPeak>maxPeak){{ maxPeak=localPeak; peakBin=localBin; }}
  if(lenOk && maxPeak>0.01) document.body.style.background='rgb(0,220,0)';
  else document.body.style.background='rgb(220,0,0)';
  publish();
}}
</script></body></html>"#
        )
    };

    let mut folders = Vec::new();
    for (name, kind, arguments, tag) in [
        ("webaudio-type", WEBAUDIO, "", "type2"),
        ("web-audio-arg", WEB, "--audio", "flag"),
        ("web-plain", WEB, "", "plain"),
    ] {
        let (folder, file) = data.wallpaper(name, kind, "index.html");
        std::fs::write(
            Path::new(&folder).join("LivelyInfo.json"),
            json!({"Type": kind, "FileName": "index.html", "Arguments": arguments}).to_string(),
        )
        .unwrap();
        std::fs::write(file, page_html(tag)).unwrap();
        folders.push(folder);
    }

    let parse_tag = |titles: &[String], tag: &str| -> Option<Value> {
        let prefix = format!("{tag}:");
        titles
            .iter()
            .find_map(|t| t.strip_prefix(&prefix))
            .and_then(|json| serde_json::from_str::<Value>(json).ok())
    };

    lively_ipc::runtime().unwrap().block_on(async {
        let mut core = Core::start(&data, "WebRealAudio", &[("LIVELY_WEB_PLAYER", &player)]).await;
        for (idx, folder) in folders.iter().enumerate() {
            core.set(folder, idx as i32 + 1).await.unwrap();
        }
        core.wait_running(3).await;
        let web_pid = wait_for_web_pid(&core, &player).await;

        // Wait until all three pages have initialised their initial document titles (after DESK-20 reload).
        let ready_deadline = Instant::now() + Duration::from_secs(30);
        loop {
            let titles = web_window_titles(web_pid);
            if ["type2", "flag", "plain"]
                .iter()
                .all(|tag| parse_tag(&titles, tag).is_some())
            {
                break;
            }
            assert!(
                Instant::now() < ready_deadline,
                "pages never reported ready titles: {titles:?}"
            );
            tokio::time::sleep(Duration::from_millis(50)).await;
        }

        let stop = Arc::new(AtomicBool::new(false));
        let tone_stop = stop.clone();
        let tone = std::thread::spawn(move || {
            play_quiet_tone(1000.0, 0.02, Duration::from_secs(10), tone_stop);
        });

        let deadline = Instant::now() + Duration::from_secs(10);
        let (type2_state, flag_state) = loop {
            let titles = web_window_titles(web_pid);
            if let (Some(a), Some(b)) = (parse_tag(&titles, "type2"), parse_tag(&titles, "flag"))
                && a["lenOk"].as_bool() == Some(true)
                && b["lenOk"].as_bool() == Some(true)
                && a["maxPeak"].as_f64().unwrap_or(0.0) > 0.01
                && b["maxPeak"].as_f64().unwrap_or(0.0) > 0.01
            {
                break (a, b);
            }
            assert!(
                Instant::now() < deadline,
                "audio spectrum never arrived with non-zero peaks: {titles:?}"
            );
            tokio::time::sleep(Duration::from_millis(50)).await;
        };
        // Keep the tone running briefly so any erroneous delivery to the plain page would show up.
        tokio::time::sleep(Duration::from_millis(350)).await;
        stop.store(true, Ordering::Relaxed);
        tone.join().unwrap();

        let titles = web_window_titles(web_pid);
        let plain_state = parse_tag(&titles, "plain").expect("plain page title missing");
        assert!(
            type2_state["calls"].as_u64().unwrap_or(0) > 0
                && type2_state["maxPeak"].as_f64().unwrap_or(0.0) > 0.01,
            "webaudio (Type 2) did not get non-zero spectrum: {type2_state}"
        );
        assert!(
            flag_state["calls"].as_u64().unwrap_or(0) > 0
                && flag_state["maxPeak"].as_f64().unwrap_or(0.0) > 0.01,
            "web + --audio (Type 1) did not get non-zero spectrum: {flag_state}"
        );
        assert_eq!(
            plain_state["calls"].as_u64(),
            Some(0),
            "plain Type 1 wallpaper without --audio unexpectedly received spectrum: {plain_state}"
        );

        core.shut_down().await;
    });
}

#[test]
#[ignore = "requires built LIVELY_WEB_PLAYER and WebView2 runtime"]
// WEB-20, SET-52: with `CefDiskCache` on (via the `--persistent-web-profile` test seam), the real
// web player creates and keeps `PerScreen\Monitor_N`, `Span`, and `Duplicate` profiles; with it
// off, a temporary profile under `cache\CEF` is used and removed on shutdown.
fn web20_and_set52_real_player_creates_kept_and_temporary_profiles() {
    let player = web_player_executable();

    // 1. CefDiskCache ON: PerScreen\Monitor_1 and Monitor_2, then Span, then Duplicate.
    {
        let data = Data::new(2, |settings| {
            settings.cef_disk_cache = true;
            settings.wallpaper_arrangement = WallpaperArrangement::per;
        });
        let paths = isolated_paths(data.temp.path());
        let (folder, file) = data.wallpaper("profile-test", WEB, "index.html");
        std::fs::write(file, "<!doctype html><html><body>cache</body></html>").unwrap();

        let profile_root = paths.temp_webview2_dir.join("Lively.Player.WebView2");
        let mon1 = profile_root.join("PerScreen").join("Monitor_1");
        let mon2 = profile_root.join("PerScreen").join("Monitor_2");
        let span = profile_root.join("Span");
        let duplicate = profile_root.join("Duplicate");

        lively_ipc::runtime().unwrap().block_on(async {
            // Per-display
            let mut core = Core::start_with(
                &data,
                "WebProfilePer",
                &[("LIVELY_WEB_PLAYER", &player)],
                &["--persistent-web-profile"],
            )
            .await;
            core.set(&folder, 1).await.unwrap();
            core.set(&folder, 2).await.unwrap();
            core.wait_running(2).await;
            assert!(
                mon1.join("EBWebView").is_dir(),
                "Monitor_1 WebView2 profile missing: {}",
                mon1.display()
            );
            assert!(
                mon2.join("EBWebView").is_dir(),
                "Monitor_2 WebView2 profile missing: {}",
                mon2.display()
            );
            assert_eq!(
                std::fs::read_dir(&paths.cef_root_cache_dir)
                    .map(|it| it.count())
                    .unwrap_or(0),
                0,
                "CefDiskCache=true must not create a temporary profile"
            );
            core.shut_down().await;
            // Kept across shutdown (SET-52).
            assert!(mon1.join("EBWebView").is_dir());
            assert!(mon2.join("EBWebView").is_dir());

            // Span
            let mut settings: lively_models::SettingsModel =
                lively_common::JsonStorage::load(&paths.user_settings_path).unwrap();
            settings.wallpaper_arrangement = WallpaperArrangement::span;
            lively_common::JsonStorage::store(&paths.user_settings_path, &settings).unwrap();
            let mut core = Core::start_with(
                &data,
                "WebProfileSpan",
                &[("LIVELY_WEB_PLAYER", &player)],
                &["--persistent-web-profile"],
            )
            .await;
            core.set(&folder, 1).await.unwrap();
            core.wait_running(1).await;
            assert!(span.join("EBWebView").is_dir(), "Span profile missing");
            core.shut_down().await;
            assert!(span.join("EBWebView").is_dir());

            // Duplicate
            let mut settings: lively_models::SettingsModel =
                lively_common::JsonStorage::load(&paths.user_settings_path).unwrap();
            settings.wallpaper_arrangement = WallpaperArrangement::duplicate;
            lively_common::JsonStorage::store(&paths.user_settings_path, &settings).unwrap();
            let mut core = Core::start_with(
                &data,
                "WebProfileDup",
                &[("LIVELY_WEB_PLAYER", &player)],
                &["--persistent-web-profile"],
            )
            .await;
            core.set(&folder, 1).await.unwrap();
            core.wait_running(2).await;
            assert!(
                duplicate.join("EBWebView").is_dir(),
                "Duplicate profile missing"
            );
            core.shut_down().await;
            assert!(duplicate.join("EBWebView").is_dir());
        });
    }

    // 2. CefDiskCache OFF: temporary profile created under `cef_root_cache_dir` and removed on shutdown.
    {
        let data = Data::new(1, |settings| {
            settings.cef_disk_cache = false;
            settings.wallpaper_arrangement = WallpaperArrangement::per;
        });
        let paths = isolated_paths(data.temp.path());
        let (folder, file) = data.wallpaper("temp-profile-test", WEB, "index.html");
        std::fs::write(file, "<!doctype html><html><body>temp</body></html>").unwrap();

        let profile_root = paths.temp_webview2_dir.join("Lively.Player.WebView2");
        lively_ipc::runtime().unwrap().block_on(async {
            let mut core = Core::start_with(
                &data,
                "WebProfileTemp",
                &[("LIVELY_WEB_PLAYER", &player)],
                &["--persistent-web-profile"],
            )
            .await;
            core.set(&folder, 1).await.unwrap();
            core.wait_running(1).await;
            assert!(
                !profile_root.exists(),
                "CefDiskCache=false must not create persistent WebView2 profile dir"
            );
            let temp_entries: Vec<_> = std::fs::read_dir(&paths.cef_root_cache_dir)
                .unwrap()
                .filter_map(|e| e.ok().map(|e| e.path()))
                .collect();
            assert_eq!(
                temp_entries.len(),
                1,
                "expected one temporary profile dir in {:?}",
                paths.cef_root_cache_dir
            );
            assert!(
                temp_entries[0].join("EBWebView").is_dir(),
                "temporary profile missing EBWebView: {}",
                temp_entries[0].display()
            );
            core.shut_down().await;
            assert!(
                !temp_entries[0].exists(),
                "temporary profile was not removed on shutdown: {}",
                temp_entries[0].display()
            );
        });
    }
}

#[test]
#[ignore = "requires built LIVELY_WEB_PLAYER and WebView2 runtime"]
// WEB-32: the real web player empties `Cef\logfile.txt` on start, writes browser entries to it,
// and `lively_common::logging::extract_log_files` includes `Cef/logfile.txt` in the export archive.
fn web32_real_player_writes_browser_log_and_log_export_includes_it() {
    let player = web_player_executable();
    let data = Data::new(1, |_| {});
    let paths = isolated_paths(data.temp.path());
    let log_file = paths.temp_cef_dir.join("logfile.txt");
    std::fs::create_dir_all(&paths.temp_cef_dir).unwrap();
    std::fs::write(&log_file, "STALE-BROWSER-LOG-FROM-PREVIOUS-RUN\n").unwrap();

    let (folder, file) = data.wallpaper("log-test", WEB, "index.html");
    std::fs::write(
        file,
        r#"<!doctype html><html><body><script>
console.error('web32-browser-log-entry');
document.title='web32-done';
</script></body></html>"#,
    )
    .unwrap();

    lively_ipc::runtime().unwrap().block_on(async {
        let mut core = Core::start(&data, "WebRealLog", &[("LIVELY_WEB_PLAYER", &player)]).await;
        core.set(&folder, 1).await.unwrap();
        core.wait_running(1).await;

        let web_pid = wait_for_web_pid(&core, &player).await;
        let deadline = Instant::now() + Duration::from_secs(30);
        loop {
            if web_window_titles(web_pid).iter().any(|t| t == "web32-done") {
                break;
            }
            assert!(Instant::now() < deadline, "page never loaded");
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        core.shut_down().await;
    });

    assert!(log_file.is_file(), "Cef\\logfile.txt was not created");
    let content = std::fs::read_to_string(&log_file).unwrap();
    assert!(
        !content.contains("STALE-BROWSER-LOG-FROM-PREVIOUS-RUN"),
        "Cef\\logfile.txt was not emptied at start: {content}"
    );
    assert!(
        !content.trim().is_empty(),
        "Cef\\logfile.txt had no browser entries"
    );

    let archive = data.temp.path().join("exported-logs.zip");
    lively_common::logging::extract_log_files(&paths, &archive).unwrap();
    let extracted = data.temp.path().join("exported-logs");
    lively_common::archive::extract(&archive, &extracted, false).unwrap();
    let archived = std::fs::read_to_string(extracted.join("Cef/logfile.txt"))
        .expect("exported archive missing Cef/logfile.txt");
    assert_eq!(archived, content);
}

/// Minimal loopback HTTP server serving fixed path -> HTML responses on an ephemeral local port.
fn start_loopback_http(
    routes: Vec<(&'static str, &'static str)>,
) -> (
    std::net::SocketAddr,
    Arc<AtomicBool>,
    std::thread::JoinHandle<()>,
) {
    use std::io::{Read, Write};
    let bind = std::net::SocketAddr::from(([127, 0, 0, 1], 0));
    let listener = std::net::TcpListener::bind(bind).unwrap();
    let addr = listener.local_addr().unwrap();
    listener.set_nonblocking(true).unwrap();
    let stop = Arc::new(AtomicBool::new(false));
    let flag = stop.clone();
    let handle = std::thread::spawn(move || {
        while !flag.load(Ordering::Relaxed) {
            match listener.accept() {
                Ok((mut stream, _)) => {
                    // Winsock accepted sockets inherit nonblocking mode from the listener.
                    let _ = stream.set_nonblocking(false);
                    let _ = stream.set_read_timeout(Some(Duration::from_secs(2)));
                    let mut raw = Vec::new();
                    let mut buf = [0u8; 1024];
                    while !raw.windows(4).any(|w| w == b"\r\n\r\n") && raw.len() < 8192 {
                        match stream.read(&mut buf) {
                            Ok(0) | Err(_) => break,
                            Ok(n) => raw.extend_from_slice(&buf[..n]),
                        }
                    }
                    let req = String::from_utf8_lossy(&raw);
                    let target = req
                        .lines()
                        .next()
                        .and_then(|line| line.split_whitespace().nth(1))
                        .unwrap_or("/");
                    let body = routes
                        .iter()
                        .find(|(path, _)| *path == target)
                        .map(|(_, html)| *html)
                        .unwrap_or("<!doctype html><html><title>404</title></html>");
                    let resp = format!(
                        "HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                        body.len()
                    );
                    let _ = stream.write_all(resp.as_bytes());
                    let _ = stream.flush();
                    let _ = stream.shutdown(std::net::Shutdown::Write);
                }
                Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                    std::thread::sleep(Duration::from_millis(10));
                }
                Err(_) => break,
            }
        }
    });
    (addr, stop, handle)
}

#[test]
#[ignore = "requires built LIVELY_WEB_PLAYER and WebView2 runtime"]
// TYPE-07, WEB-12, SET-46: Type 3 (`url`) loads a direct loopback HTTP URL in the real web
// player, and setting `WebDebugPort` passes the debug flag so the player opens DevTools.
fn type07_web12_set46_url_wallpaper_and_debug_port_on_real_player() {
    let player = web_player_executable();
    let (addr, stop, server) = start_loopback_http(vec![(
        "/live",
        r#"<!doctype html><html><body style="margin:0;background:rgb(16,196,240)"><script>
document.title='type07:' + location.pathname;
</script></body></html>"#,
    )]);
    let url = format!("http://{addr}/live");
    let data = Data::new(1, |s| {
        s.web_debug_port = Some("9223".into());
    });
    let paths = isolated_paths(data.temp.path());
    let folder = data.temp.path().join("Library/wallpapers/url-item");
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(
        folder.join("LivelyInfo.json"),
        json!({"Title": "Direct URL", "Type": 3, "FileName": url}).to_string(),
    )
    .unwrap();
    let marker = Path::new("1");

    lively_ipc::runtime().unwrap().block_on(async {
        let mut core = Core::start(
            &data,
            "WebRealUrlDebug",
            &[
                ("LIVELY_WEB_PLAYER", &player),
                ("LIVELY_WEB_TEST_EXTERNAL_WINDOWS", marker),
            ],
        )
        .await;
        core.set(&folder.to_string_lossy(), 1).await.unwrap();
        core.wait_running(1).await;

        let web_pid = wait_for_web_pid(&core, &player).await;
        let deadline = Instant::now() + Duration::from_secs(30);
        loop {
            if web_window_titles(web_pid)
                .iter()
                .any(|t| t == "type07:/live")
            {
                break;
            }
            assert!(
                Instant::now() < deadline,
                "url wallpaper never loaded loopback page: {:?}",
                web_window_titles(web_pid)
            );
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        core.shut_down().await;
    });

    stop.store(true, Ordering::Relaxed);
    server.join().unwrap();

    // WEB-12, SET-46: core passed `WebDebugPort=9223`, causing the real player to request DevTools.
    let core_log = std::fs::read_dir(&paths.log_dir)
        .unwrap()
        .filter_map(|e| e.ok().map(|e| e.path()))
        .find_map(|p| std::fs::read_to_string(p).ok())
        .unwrap_or_default();
    assert!(
        core_log.contains("OpenDevToolsWindow"),
        "expected OpenDevToolsWindow trace in core log for WebDebugPort=9223:\n{core_log}"
    );
}

#[test]
#[ignore = "requires built LIVELY_WEB_PLAYER and WebView2 runtime"]
// WEB-31: when WebBrowser is set to cef (pop-ups in view), `window.open(...)` navigates the same
// wallpaper view to the destination page instead of opening an external browser window.
fn web31_popup_opens_in_same_view_under_cef_setting() {
    let player = web_player_executable();
    let (addr, stop, server) = start_loopback_http(vec![
        (
            "/opener",
            r#"<!doctype html><html><title>opener</title><script>
window.addEventListener('load', () => setTimeout(() => window.open('/popup-dest', '_blank'), 50));
</script></html>"#,
        ),
        (
            "/popup-dest",
            r#"<!doctype html><html><title>web31:popup-loaded-in-view</title><body>in-view</body></html>"#,
        ),
    ]);
    let url = format!("http://{addr}/opener");
    let data = Data::new(1, |_| {});
    let folder = data.temp.path().join("Library/wallpapers/popup-item");
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(
        folder.join("LivelyInfo.json"),
        json!({"Title": "Popup", "Type": 3, "FileName": url}).to_string(),
    )
    .unwrap();

    lively_ipc::runtime().unwrap().block_on(async {
        let mut core = Core::start(&data, "WebRealPopup", &[("LIVELY_WEB_PLAYER", &player)]).await;
        // Switch WebBrowser to `cef` (0) at runtime via RPC so `wallpaper_popups_in_view` is enabled.
        let mut settings_client = lively_ipc::UserSettingsClient::new(core.channel());
        let mut current = settings_client.get_settings(()).await.unwrap().into_inner();
        current.web_browser = 0; // LivelyWebBrowser::cef
        settings_client.set_settings(current).await.unwrap();

        core.set(&folder.to_string_lossy(), 1).await.unwrap();
        core.wait_running(1).await;

        let web_pid = wait_for_web_pid(&core, &player).await;
        let deadline = Instant::now() + Duration::from_secs(30);
        loop {
            if web_window_titles(web_pid)
                .iter()
                .any(|t| t == "web31:popup-loaded-in-view")
            {
                break;
            }
            assert!(
                Instant::now() < deadline,
                "popup did not load in the same wallpaper view: {:?}",
                web_window_titles(web_pid)
            );
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        core.shut_down().await;
    });

    stop.store(true, Ordering::Relaxed);
    server.join().unwrap();
}
