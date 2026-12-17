//! PLAY-08: a screenshot that the player never answers is a failure after five seconds, not a
//! hang. The stand-in web player ignores the command.
#![cfg(windows)]
use lively_core::player_host::WebHost;
use serde_json::{Value, json};
use std::{cell::RefCell, rc::Rc, time::Duration};

#[test]
fn an_unanswered_screenshot_times_out() {
    let fixture = std::path::Path::new(env!("CARGO_BIN_EXE_Lively"))
        .with_file_name("examples")
        .join("fake_web.exe");
    assert!(fixture.is_file(), "build the fake_web example first");
    let events = Rc::new(RefCell::new(Vec::<Value>::new()));
    let seen = events.clone();
    let (commands, receiver) = tokio::sync::mpsc::unbounded_channel();
    let host = WebHost::new(fixture, receiver, Duration::from_secs(20), move |event| {
        seen.borrow_mut().push(event)
    });
    commands
        .send(json!({"id":"1","create":{"wallpaper_url":"x"}}))
        .unwrap();
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    let started = std::time::Instant::now();
    let mut asked = None;
    runtime.block_on(async {
        let watch = events.clone();
        let stop = async {
            let reply = |events: &[Value]| {
                events
                    .iter()
                    .find(|e| e.pointer("/msg/Type") == Some(&json!(3)))
                    .cloned()
            };
            // Loaded first, then ask; the stand-in never answers.
            while !watch
                .borrow()
                .iter()
                .any(|e| e.pointer("/msg/Type") == Some(&json!(2)))
            {
                tokio::time::sleep(Duration::from_millis(20)).await;
                assert!(started.elapsed() < Duration::from_secs(15), "never loaded");
            }
            let at = std::time::Instant::now();
            commands
                .send(json!({"id":"1","msg":{"Type":6,"FilePath":"shot.jpg","Format":0,"Delay":0}}))
                .unwrap();
            let answer = loop {
                if let Some(answer) = reply(&watch.borrow()) {
                    break answer;
                }
                tokio::time::sleep(Duration::from_millis(20)).await;
                assert!(at.elapsed() < Duration::from_secs(12), "the call hangs");
            };
            asked = Some((at.elapsed(), answer));
            drop(commands);
        };
        let (result, ()) = tokio::join!(host.run(), stop);
        result.unwrap();
    });
    let (waited, answer) = asked.unwrap();
    assert_eq!(answer["msg"]["Success"], false);
    assert_eq!(answer["msg"]["FileName"], "shot.jpg");
    assert!(
        waited >= Duration::from_millis(4800) && waited < Duration::from_secs(8),
        "answered after {waited:?}"
    );
}
