use serde_json::{Value, json};
use std::{
    io::{BufRead, BufReader, Write},
    process::{Command, Stdio},
    time::{Duration, Instant},
};

mod job;

#[test]
fn real_webview_property_system_audio_pause_screenshot() {
    let dir = tempfile::tempdir().unwrap();
    let html = dir.path().join("index.html");
    std::fs::write(&html,r#"<!doctype html><style>html,body{margin:0;background:red}</style><script>
fetch('fixture.json').then(r=>r.json()).then(v=>{if(v.ok)mark('fetch')});
const got=new Set();let pauseEvents=0,resumeEvents=0;function mark(s){got.add(s);if(got.size===5)document.documentElement.style.background='lime'}
function livelyPropertyListener(n,v){if(n==='injection'&&v===\"');throw new Error('injected');//\")mark('property');if(n==='deferred')document.documentElement.style.background='blue'}
function livelySystemInformation(v){if(JSON.parse(v)!==null)mark('system')}
function livelyAudioListener(v){if(v[1]===0.5)mark('audio')}
function livelyWallpaperPlaybackChanged(v){if(JSON.parse(v).IsPaused){++pauseEvents;mark('pause')}else ++resumeEvents}
</script>"#.replace("\\\"","\"")).unwrap();
    std::fs::write(dir.path().join("fixture.json"), r#"{"ok":true}"#).unwrap();
    let original = std::fs::read_to_string(&html).unwrap();
    let (before, rest) = original.split_once("<script>").unwrap();
    let (js, after) = rest.split_once("</script>").unwrap();
    std::fs::write(dir.path().join("events.js"), js).unwrap();
    std::fs::write(
        &html,
        format!("{before}<script src=\"events.js\"></script>{after}"),
    )
    .unwrap();
    job::end_children_with_the_tests();
    let mut child = Command::new(env!("CARGO_BIN_EXE_lively-player-web"))
        .arg("--multi")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::inherit())
        .spawn()
        .unwrap();
    struct Guard(std::process::Child);
    impl Drop for Guard {
        fn drop(&mut self) {
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }
    let mut input = child.stdin.take().unwrap();
    let output = child.stdout.take().unwrap();
    let mut child = Guard(child);
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        for line in BufReader::new(output).lines() {
            let Ok(line) = line else { break };
            let _ = tx.send(line);
        }
    });
    let send = |input: &mut std::process::ChildStdin, v: Value| {
        writeln!(input, "{v}").unwrap();
        input.flush().unwrap();
    };
    send(
        &mut input,
        json!({"id":"test","create":{"wallpaper_url":html,"wallpaper_user_data":dir.path().join("profile"),"wallpaper_geometry":"320x240","wallpaper_pause_event":true,"wallpaper_system_information":true,"wallpaper_audio":true,"show":true,"window_x":-9999}}),
    );
    loop {
        let line = rx
            .recv_timeout(Duration::from_secs(45))
            .expect("WebView2 did not load within 45 seconds");
        let v: Value = serde_json::from_str(&line).unwrap();
        assert_ne!(v["msg"]["Category"], 1, "{line}");
        if v["msg"]["Type"] == 2 {
            assert_eq!(v["msg"]["Success"], true);
            break;
        }
    }
    send(
        &mut input,
        json!({"id":"test","msg":{"Type":13,"Name":"injection","Value":"');throw new Error('injected');//"}}),
    );
    send(&mut input, json!({"id":"test","msg":{"Type":10,"Info":{}}}));
    send(&mut input, json!({"id":"test","audio":[0,0.5]}));
    // A paused page runs nothing, so it must have received everything before the pause.
    let deadline = Instant::now() + Duration::from_secs(30);
    let mut received = Value::Null;
    while received != 4 {
        assert!(Instant::now() < deadline, "page received only {received}");
        send(
            &mut input,
            json!({"id":"test","devtools":"Runtime.evaluate","params":{"expression":"new Promise(r=>setTimeout(()=>r(got.size),50))","awaitPromise":true,"returnByValue":true}}),
        );
        received = loop {
            let line = rx.recv_timeout(Duration::from_secs(15)).unwrap();
            let v: Value = serde_json::from_str(&line).unwrap();
            assert_ne!(v["msg"]["Category"], 1, "{line}");
            if v["msg"]["devtools"] == "Runtime.evaluate" {
                break v["msg"]["result"]["result"]["value"].clone();
            }
        };
    }
    send(&mut input, json!({"id":"test","msg":{"Type":7}}));
    let screenshot = dir.path().join("proof.png");
    let capture = |input: &mut std::process::ChildStdin, path: &std::path::Path, success| {
        send(
            input,
            json!({"id":"test","msg":{"Type":6,"Format":1,"FilePath":path}}),
        );
        loop {
            let line = rx.recv_timeout(Duration::from_secs(15)).unwrap();
            let v: Value = serde_json::from_str(&line).unwrap();
            assert_ne!(v["msg"]["Category"], 1, "{line}");
            if v["msg"]["Type"] == 3 {
                assert_eq!(v["id"], "test");
                assert_eq!(v["msg"]["Success"], success);
                break;
            }
        }
    };
    capture(&mut input, &screenshot, true);
    let img = image::open(&screenshot).unwrap().to_rgb8();
    assert_eq!(img.get_pixel(10, 10).0, [0, 255, 0]);
    send(
        &mut input,
        json!({"id":"test","msg":{"Type":13,"Name":"deferred","Value":"blue"}}),
    );
    capture(&mut input, &screenshot, true);
    assert_eq!(
        image::open(&screenshot)
            .unwrap()
            .to_rgb8()
            .get_pixel(10, 10)
            .0,
        [0, 255, 0],
        "paused screenshot must preserve logical pause and deferred properties"
    );
    capture(&mut input, &dir.path().join("missing/error.png"), false);
    let error: Value =
        serde_json::from_str(&rx.recv_timeout(Duration::from_secs(15)).unwrap()).unwrap();
    assert_eq!(error["msg"]["Category"], 1);
    send(&mut input, json!({"id":"test","msg":{"Type":8}}));
    std::thread::sleep(Duration::from_millis(500));
    capture(&mut input, &screenshot, true);
    assert_eq!(
        image::open(&screenshot)
            .unwrap()
            .to_rgb8()
            .get_pixel(10, 10)
            .0,
        [0, 0, 255],
        "resume must apply properties deferred across screenshots"
    );
    send(
        &mut input,
        json!({"id":"test","devtools":"Runtime.evaluate","params":{"expression":"({pauseEvents,resumeEvents})","returnByValue":true}}),
    );
    loop {
        let line = rx.recv_timeout(Duration::from_secs(15)).unwrap();
        let v: Value = serde_json::from_str(&line).unwrap();
        assert_ne!(v["msg"]["Category"], 1, "{line}");
        if v["msg"]["devtools"] == "Runtime.evaluate" {
            assert_eq!(
                v["msg"]["result"]["result"]["value"],
                json!({"pauseEvents":1,"resumeEvents":1}),
                "screenshots must not emit playback events"
            );
            break;
        }
    }
    drop(input);
    assert!(child.0.wait().unwrap().success());
}

#[test]
fn invalid_cli_uses_upstream_exit_code() {
    let status = Command::new(env!("CARGO_BIN_EXE_lively-player-web"))
        .arg("--not-a-player-option")
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .unwrap();
    assert_eq!(status.code(), Some(87));
}

#[test]
fn virtual_origin_storage_survives_restart() {
    let dir = tempfile::tempdir().unwrap();
    let html = dir.path().join("index.html");
    std::fs::write(&html, "<!doctype html><p>storage test</p>").unwrap();
    let origin = format!(
        "https://{}.localhost",
        lively_common::links::stable_host_name(&html)
    );
    for round in 0..2 {
        job::end_children_with_the_tests();
        let mut child = Command::new(env!("CARGO_BIN_EXE_lively-player-web"))
            .arg("--multi")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        struct Guard(std::process::Child);
        impl Drop for Guard {
            fn drop(&mut self) {
                let _ = self.0.kill();
                let _ = self.0.wait();
            }
        }
        let mut input = child.stdin.take().unwrap();
        let output = child.stdout.take().unwrap();
        let mut child = Guard(child);
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            for line in BufReader::new(output).lines() {
                let Ok(line) = line else { break };
                let _ = tx.send(line);
            }
        });
        writeln!(input,"{}",json!({"id":"test","create":{"wallpaper_url":html,"wallpaper_user_data":dir.path().join("profile")}})).unwrap();
        input.flush().unwrap();
        loop {
            let line = rx.recv_timeout(Duration::from_secs(45)).unwrap();
            let v: Value = serde_json::from_str(&line).unwrap();
            assert_ne!(v["msg"]["Category"], 1, "{line}");
            if v["msg"]["Type"] == 2 {
                assert_eq!(v["msg"]["Success"], true);
                break;
            }
        }
        let expression = if round == 0 {
            "localStorage.setItem('upgrade-test','persistent');[location.origin,localStorage.getItem('upgrade-test')]"
        } else {
            "[location.origin,localStorage.getItem('upgrade-test')]"
        };
        writeln!(input,"{}",json!({"id":"test","devtools":"Runtime.evaluate","params":{"expression":expression,"returnByValue":true}})).unwrap();
        input.flush().unwrap();
        loop {
            let line = rx.recv_timeout(Duration::from_secs(15)).unwrap();
            let v: Value = serde_json::from_str(&line).unwrap();
            assert_ne!(v["msg"]["Category"], 1, "{line}");
            if v["msg"]["devtools"] == "Runtime.evaluate" {
                assert_eq!(
                    v["msg"]["result"]["result"]["value"],
                    json!([origin, "persistent"])
                );
                break;
            }
        }
        drop(input);
        assert!(child.0.wait().unwrap().success());
        std::thread::sleep(Duration::from_millis(500));
    }
}

#[cfg(windows)]
fn capture_hwnd_native(hwnd_val: i64) -> (i32, i32, Vec<u8>) {
    use windows::Win32::{
        Foundation::{HWND, RECT},
        Graphics::{Dwm::DwmFlush, Gdi::*},
        System::LibraryLoader::{GetModuleHandleW, GetProcAddress},
        UI::WindowsAndMessaging::{GetClientRect, PW_RENDERFULLCONTENT},
    };

    let hwnd = HWND(hwnd_val as *mut _);
    // SAFETY: DwmFlush synchronizes DWM composition; GetClientRect and GDI handles are locally owned and released.
    unsafe {
        let _ = DwmFlush();
        let mut rect = RECT::default();
        assert!(
            GetClientRect(hwnd, &mut rect).is_ok(),
            "GetClientRect failed"
        );
        let w = rect.right - rect.left;
        let h = rect.bottom - rect.top;
        assert!(w > 0 && h > 0, "invalid client rect {w}x{h}");

        let user32 = GetModuleHandleW(windows::core::w!("user32.dll")).unwrap();
        let proc = GetProcAddress(user32, windows::core::s!("PrintWindow")).unwrap();
        let print_window: unsafe extern "system" fn(HWND, HDC, u32) -> windows::core::BOOL =
            std::mem::transmute(proc);

        let screen_dc = GetDC(None);
        assert!(!screen_dc.is_invalid(), "GetDC failed");
        let mem_dc = CreateCompatibleDC(Some(screen_dc));
        assert!(!mem_dc.is_invalid(), "CreateCompatibleDC failed");
        let bmp = CreateCompatibleBitmap(screen_dc, w, h);
        assert!(!bmp.is_invalid(), "CreateCompatibleBitmap failed");
        let old = SelectObject(mem_dc, HGDIOBJ(bmp.0));
        let ok = print_window(hwnd, mem_dc, PW_RENDERFULLCONTENT);
        assert!(ok.as_bool(), "PrintWindow(PW_RENDERFULLCONTENT) failed");

        let mut pixels = vec![0u8; (w as usize) * (h as usize) * 4];
        let mut info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: w,
                biHeight: -h,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        let rows = GetDIBits(
            mem_dc,
            bmp,
            0,
            h as u32,
            Some(pixels.as_mut_ptr().cast()),
            &mut info,
            DIB_RGB_COLORS,
        );
        assert_eq!(rows, h, "GetDIBits failed");
        SelectObject(mem_dc, old);
        let _ = DeleteObject(HGDIOBJ(bmp.0));
        let _ = DeleteDC(mem_dc);
        ReleaseDC(None, screen_dc);
        (w, h, pixels)
    }
}

#[cfg(windows)]
fn is_window_alive(hwnd_val: i64) -> bool {
    use windows::Win32::{Foundation::HWND, UI::WindowsAndMessaging::IsWindow};
    // SAFETY: read-only HWND validity check.
    unsafe { IsWindow(Some(HWND(hwnd_val as *mut _))).as_bool() }
}

#[cfg(windows)]
fn is_window_visible(hwnd_val: i64) -> bool {
    use windows::Win32::{Foundation::HWND, UI::WindowsAndMessaging::IsWindowVisible};
    // SAFETY: read-only HWND visibility check.
    unsafe { IsWindowVisible(HWND(hwnd_val as *mut _)).as_bool() }
}

#[cfg(windows)]
#[test]
fn real_webview_mirror_native_capture_resize_and_lifecycle() {
    use windows::Win32::{
        Foundation::HWND,
        UI::WindowsAndMessaging::{SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOZORDER, SetWindowPos},
    };
    let dir = tempfile::tempdir().unwrap();
    let html = dir.path().join("index.html");
    std::fs::write(
        &html,
        r#"<!doctype html><style>html,body{margin:0;width:100%;height:100%;overflow:hidden}#top,#bot{width:100%;height:50%}#top{background:rgb(255,0,0)}#bot{background:rgb(255,255,0)}</style><div id="top"></div><div id="bot"></div><script>
function livelyPropertyListener(n,v){
  if(n==='top')document.getElementById('top').style.background=v;
  if(n==='bot')document.getElementById('bot').style.background=v;
}
</script>"#,
    )
    .unwrap();
    job::end_children_with_the_tests();
    let mut child = Command::new(env!("CARGO_BIN_EXE_lively-player-web"))
        .arg("--multi")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::inherit())
        .spawn()
        .unwrap();
    struct Guard(std::process::Child);
    impl Drop for Guard {
        fn drop(&mut self) {
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }
    let mut input = child.stdin.take().unwrap();
    let output = child.stdout.take().unwrap();
    let mut child = Guard(child);
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        for line in BufReader::new(output).lines() {
            let Ok(line) = line else { break };
            let _ = tx.send(line);
        }
    });
    let send = |input: &mut std::process::ChildStdin, v: Value| {
        writeln!(input, "{v}").unwrap();
        input.flush().unwrap();
    };
    let wait_msg = |rx: &std::sync::mpsc::Receiver<String>, id: &str, kind: i64| -> Value {
        loop {
            let line = rx.recv_timeout(Duration::from_secs(45)).unwrap();
            let v: Value = serde_json::from_str(&line).unwrap();
            assert_ne!(v["msg"]["Category"], 1, "{line}");
            if v["id"] == id && v["msg"]["Type"] == kind {
                return v;
            }
        }
    };
    let wait_error = |rx: &std::sync::mpsc::Receiver<String>, id: &str| -> Value {
        loop {
            let line = rx.recv_timeout(Duration::from_secs(15)).unwrap();
            let v: Value = serde_json::from_str(&line).unwrap();
            if v["id"] == id && v["msg"]["Category"] == 1 {
                return v;
            }
        }
    };

    // Place both ordinary nonactivating HWND_BOTTOM windows inside Monitor 0 (0,0) behind active windows.
    send(
        &mut input,
        json!({"id":"src","create":{"wallpaper_url":html,"wallpaper_user_data":dir.path().join("profile"),"wallpaper_geometry":"200x150","show":true,"window_x":0}}),
    );
    let src_hwnd = wait_msg(&rx, "src", 0)["msg"]["Hwnd"].as_i64().unwrap();
    assert_eq!(wait_msg(&rx, "src", 2)["msg"]["Success"], true);

    // Invalid mirror requests must emit correlated errors without crashing the host.
    send(&mut input, json!({"id":"bad1","mirror":"missing"}));
    let _ = wait_error(&rx, "bad1");
    send(
        &mut input,
        json!({"id":"bad2","mirror":"src","x":-99999,"y":-99999,"width":200,"height":150,"show":true}),
    );
    let _ = wait_error(&rx, "bad2");

    // Valid explicit geometry mirror.
    send(
        &mut input,
        json!({"id":"dst","mirror":"src","x":220,"y":0,"width":200,"height":150,"show":true}),
    );
    let dst_hwnd_msg = wait_msg(&rx, "dst", 0);
    let dst_hwnd = dst_hwnd_msg["msg"]["Hwnd"].as_i64().unwrap();
    assert_eq!(dst_hwnd_msg["msg"]["Bounds"]["Width"], 200);
    assert_eq!(dst_hwnd_msg["msg"]["Bounds"]["Height"], 150);

    // Cannot mirror another mirror.
    send(
        &mut input,
        json!({"id":"bad3","mirror":"dst","x":440,"y":0,"width":200,"height":150,"show":true}),
    );
    let _ = wait_error(&rx, "bad3");

    // Poll until DWM composited source -> target shows non-uniform top=red, bot=yellow.
    let sample_rgb = |w: i32, _h: i32, bgra: &[u8], x: i32, y: i32| -> [u8; 3] {
        let idx = ((y as usize) * (w as usize) + (x as usize)) * 4;
        [bgra[idx + 2], bgra[idx + 1], bgra[idx]]
    };
    let close_enough = |a: [u8; 3], b: [u8; 3]| -> bool {
        a[0].abs_diff(b[0]) < 15 && a[1].abs_diff(b[1]) < 15 && a[2].abs_diff(b[2]) < 15
    };
    let wait_bands = |hwnd: i64, exp_top: [u8; 3], exp_bot: [u8; 3]| {
        let start = std::time::Instant::now();
        loop {
            let (w, h, px) = capture_hwnd_native(hwnd);
            let top = sample_rgb(w, h, &px, w / 2, h / 4);
            let bot = sample_rgb(w, h, &px, w / 2, (3 * h) / 4);
            if close_enough(top, exp_top) && close_enough(bot, exp_bot) {
                return (w, h, px);
            }
            if start.elapsed() > Duration::from_secs(10) {
                panic!(
                    "native capture of hwnd {hwnd} expected ({exp_top:?}, {exp_bot:?}), got ({top:?}, {bot:?})"
                );
            }
            std::thread::sleep(Duration::from_millis(100));
        }
    };

    wait_bands(src_hwnd, [255, 0, 0], [255, 255, 0]);
    wait_bands(dst_hwnd, [255, 0, 0], [255, 255, 0]);

    // Change source bands to top=lime, bot=cyan and verify target window natively updates to match source.
    send(
        &mut input,
        json!({"id":"src","msg":{"Type":13,"Name":"top","Value":"rgb(0,255,0)"}}),
    );
    send(
        &mut input,
        json!({"id":"src","msg":{"Type":13,"Name":"bot","Value":"rgb(0,255,255)"}}),
    );
    wait_bands(src_hwnd, [0, 255, 0], [0, 255, 255]);
    wait_bands(dst_hwnd, [0, 255, 0], [0, 255, 255]);

    // Resize destination window via SetWindowPos (WM_SIZE) and verify DWM thumbnail resizes and matches blue/magenta.
    // SAFETY: resizes the child process's owned nonactivating test window without activation.
    unsafe {
        SetWindowPos(
            HWND(dst_hwnd as *mut _),
            None,
            0,
            0,
            300,
            220,
            SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE,
        )
        .unwrap();
    }
    send(
        &mut input,
        json!({"id":"src","msg":{"Type":13,"Name":"top","Value":"rgb(0,0,255)"}}),
    );
    send(
        &mut input,
        json!({"id":"src","msg":{"Type":13,"Name":"bot","Value":"rgb(255,0,255)"}}),
    );
    let (rw, rh, px) = wait_bands(dst_hwnd, [0, 0, 255], [255, 0, 255]);
    assert_eq!((rw, rh), (300, 220));

    // Verify right-edge pixels after resize are also scaled cleanly (not stuck at 200x150).
    let top_corner = sample_rgb(rw, rh, &px, rw - 10, 20);
    let bot_corner = sample_rgb(rw, rh, &px, rw - 10, rh - 20);
    assert!(
        close_enough(top_corner, [0, 0, 255]),
        "resized mirror top-right corner was not blue: {top_corner:?}"
    );
    assert!(
        close_enough(bot_corner, [255, 0, 255]),
        "resized mirror bottom-right corner was not magenta: {bot_corner:?}"
    );

    // Verify Visible toggle on mirror and explicit close-mirror-before-source, then close-source-before-second-mirror.
    assert!(is_window_visible(dst_hwnd));
    send(&mut input, json!({"id":"dst","visible":false}));
    let deadline = std::time::Instant::now() + Duration::from_secs(5);
    while is_window_visible(dst_hwnd) && std::time::Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(25));
    }
    assert!(!is_window_visible(dst_hwnd), "mirror did not hide");
    send(&mut input, json!({"id":"dst","visible":true}));
    let deadline = std::time::Instant::now() + Duration::from_secs(5);
    while !is_window_visible(dst_hwnd) && std::time::Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(25));
    }
    assert!(is_window_visible(dst_hwnd), "mirror did not show");
    send(&mut input, json!({"id":"dst","msg":{"Type":5}}));
    let closed: Value =
        serde_json::from_str(&rx.recv_timeout(Duration::from_secs(10)).unwrap()).unwrap();
    assert_eq!(closed, json!({"id":"dst","closed":true}));
    assert!(
        !is_window_alive(dst_hwnd),
        "ack arrived before HWND destruction"
    );
    assert!(is_window_alive(src_hwnd), "unrelated source stopped");
    send(&mut input, json!({"id":"dst","msg":{"Type":5}}));
    let closed: Value =
        serde_json::from_str(&rx.recv_timeout(Duration::from_secs(10)).unwrap()).unwrap();
    assert_eq!(closed, json!({"id":"dst","closed":true,"unknown":true}));

    send(
        &mut input,
        json!({"id":"dst2","mirror":"src","x":220,"y":0,"width":160,"height":120,"show":true}),
    );
    let dst2_hwnd = wait_msg(&rx, "dst2", 0)["msg"]["Hwnd"].as_i64().unwrap();
    wait_bands(dst2_hwnd, [0, 0, 255], [255, 0, 255]);

    // Closing source before mirror must cleanly close and destroy dependent mirror HWND.
    send(&mut input, json!({"id":"src","msg":{"Type":5}}));
    for (id, hwnd) in [("dst2", dst2_hwnd), ("src", src_hwnd)] {
        let closed: Value =
            serde_json::from_str(&rx.recv_timeout(Duration::from_secs(10)).unwrap()).unwrap();
        assert_eq!(closed, json!({"id":id,"closed":true}));
        assert!(
            !is_window_alive(hwnd),
            "ack arrived before destruction: {id}"
        );
    }

    drop(input);
    assert!(child.0.wait().unwrap().success());
}

#[cfg(windows)]
#[test]
fn discovers_real_display_monitors_and_dpi() {
    let monitors = lively_player_web::host::discover_monitors().unwrap();
    assert!(!monitors.is_empty());
    assert!(monitors.iter().any(|m| m.is_primary));
    for m in &monitors {
        assert!(!m.device_name.is_empty());
        assert!(m.width > 0 && m.height > 0);
        assert!(m.dpi.0 >= 96 && m.dpi.1 >= 96);
    }
}
#[test]
fn real_webview_native_frame_scheduler_semantics() {
    let dir = tempfile::tempdir().unwrap();
    let html = r#"<!doctype html><script>
async function runSchedulerTest(){
 const check=(ok,msg)=>{if(!ok)throw Error(msg)};
 const wait=ms=>new Promise(r=>setTimeout(r,ms));
 const requests=()=>window.__livelyBenchNativeRequests;
 const errors=[];
 addEventListener('error',e=>{errors.push(e.error.message);e.preventDefault()});
 const ids=new Set();let calls=[],firstTime;
 let cancelled=requestAnimationFrame(()=>calls.push('cancelled'));ids.add(cancelled);cancelAnimationFrame(cancelled);
 check(requests()===0,'native request pending before timer');
 let nextTime;
 // A cold compositor can deliver its first frame after JavaScript timers have begun.
 // Advance on callback delivery, with the IPC timeout detecting a missing frame.
 await new Promise(resolve=>{
   let later;
   ids.add(requestAnimationFrame(t=>{
     firstTime=t;calls.push('first');cancelAnimationFrame(later);
     ids.add(requestAnimationFrame(u=>{nextTime=u;calls.push('next');resolve()}));
   }));
   ids.add(requestAnimationFrame(t=>{check(t===firstTime,'timestamps differ');calls.push('throw');throw Error('expected')}));
   later=requestAnimationFrame(()=>calls.push('cancelled-during'));ids.add(later);
   ids.add(requestAnimationFrame(t=>{
     check(t===firstTime,'timestamps differ after throw');
     check(t===document.timeline.currentTime,'timestamp was not native');calls.push('last');
   }));
 });
 check(calls.join(',')==='first,throw,last,next',JSON.stringify(calls));
 check(nextTime>firstTime,'queued during frame ran in same frame');
 check(errors.join(',')==='expected',JSON.stringify(errors));
 check(ids.size===6,'ids reused');
 check(requests()===2,'expected exactly two native frame requests, got '+requests());
 const idle=requests();await wait(250);check(requests()===idle,'idle native frames');
 const times=[];let start;
 await new Promise(resolve=>{
   let completed=0;
   function loop(t){
     start??=t;
     times.push(t);
     if(t-start<2200)requestAnimationFrame(loop);
     else if(++completed===4)resolve();
   }
   for(let i=0;i<4;++i)requestAnimationFrame(loop);
 });
 const count=requests()-idle;
 check(count>=18&&count<=26,'native cadence '+count);
 check(new Set(times).size===count&&times.length===4*count,'loops did not share native frame');
 check(window.__livelyBenchFrames===requests(),'instrumentation disagrees with native requests');
 return {ok:true,count,calls};
}
</script>"#;
    let path = dir.path().join("index.html");
    std::fs::write(&path, html).unwrap();
    job::end_children_with_the_tests();
    let mut child = Command::new(env!("CARGO_BIN_EXE_lively-player-web"))
        .arg("--multi")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    struct Guard(std::process::Child);
    impl Drop for Guard {
        fn drop(&mut self) {
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }
    let mut input = child.stdin.take().unwrap();
    let output = child.stdout.take().unwrap();
    let mut child = Guard(child);
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        for line in BufReader::new(output).lines() {
            let Ok(line) = line else { break };
            let _ = tx.send(line);
        }
    });
    writeln!(input,"{}",json!({"id":"test","create":{"wallpaper_url":path,"wallpaper_user_data":dir.path().join("profile"),"wallpaper_geometry":"320x240","show":true,
        // Off every monitor, and without native occlusion tracking: a window at the bottom of the
        // real desktop is covered by the user's windows and Chromium then stops delivering frames,
        // which would measure the desktop and not the scheduler (same setup as tests/parity.rs).
        "window_x":-9999,"browser_flags":"--disable-features=CalculateNativeWinOcclusion","fps":10,"measure_frames":true}})).unwrap();
    loop {
        let v: Value =
            serde_json::from_str(&rx.recv_timeout(Duration::from_secs(45)).unwrap()).unwrap();
        assert_ne!(v["msg"]["Category"], 1, "{v}");
        if v["msg"]["Type"] == 2 {
            assert_eq!(v["msg"]["Success"], true, "{v}");
            break;
        }
    }
    writeln!(input,"{}",json!({"id":"test","devtools":"Runtime.evaluate","params":{"expression":"runSchedulerTest()","returnByValue":true,"awaitPromise":true}})).unwrap();
    input.flush().unwrap();
    let deadline = Instant::now() + Duration::from_secs(30);
    let result = loop {
        let v: Value = serde_json::from_str(
            &rx.recv_timeout(deadline.saturating_duration_since(Instant::now()))
                .expect("scheduler did not deliver all callbacks"),
        )
        .unwrap();
        assert_ne!(v["msg"]["Category"], 1, "{v}");
        if v["msg"]["devtools"] == "Runtime.evaluate" {
            break v["msg"]["result"].clone();
        }
    };
    assert_eq!(result["result"]["value"]["ok"], true, "{result}");
    drop(input);
    assert!(child.0.wait().unwrap().success());
}
