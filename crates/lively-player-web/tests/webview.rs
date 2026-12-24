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
