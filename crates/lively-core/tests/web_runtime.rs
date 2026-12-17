//! WEB-25: a web player that leaves with "file not found" means the WebView2 runtime is missing.
#![cfg(windows)]
use lively_core::player_host::WebHost;
use serde_json::{Value, json};
use std::{cell::RefCell, rc::Rc, time::Duration};

#[test]
// WEB-25: exit code 2 before anything loaded gives the wallpaper up at once, with upstream's
// category, instead of restarting a player that cannot start.
fn missing_runtime_is_reported_and_not_retried() {
    let fixture = std::path::Path::new(env!("CARGO_BIN_EXE_Lively"))
        .with_file_name("examples")
        .join("fake_web.exe");
    assert!(fixture.is_file(), "build the fake_web example first");
    // SAFETY: the only test of this binary; set before the host starts any process.
    unsafe { std::env::set_var("LIVELY_FAKE_WEB_EXIT", "2") };
    let events = Rc::new(RefCell::new(Vec::<Value>::new()));
    let seen = events.clone();
    let (commands, receiver) = tokio::sync::mpsc::unbounded_channel();
    let host = WebHost::new(fixture, receiver, Duration::from_secs(20), move |event| {
        seen.borrow_mut().push(event)
    });
    commands
        .send(json!({"id":"1","create":{"wallpaper_url":"x"}}))
        .unwrap();
    let started = std::time::Instant::now();
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    runtime.block_on(async {
        let watch = events.clone();
        let stop = async move {
            while !watch.borrow().iter().any(|e| e["gave_up"] == true) {
                tokio::time::sleep(Duration::from_millis(20)).await;
                assert!(
                    started.elapsed() < Duration::from_secs(15),
                    "not given up: {:?}",
                    watch.borrow()
                );
            }
            drop(commands);
        };
        let (result, ()) = tokio::join!(host.run(), stop);
        result.unwrap();
    });
    // No restart wait of one second was needed.
    assert!(started.elapsed() < Duration::from_secs(8));
    let events = events.borrow();
    let error = events
        .iter()
        .find(|e| e["id"] == "1" && e.pointer("/msg/Type") == Some(&json!(1)))
        .expect("an error for the wallpaper");
    let message = error
        .pointer("/msg/Message")
        .and_then(Value::as_str)
        .unwrap();
    assert_eq!(message, "WebView2NotFound: WebView2 not found");
    assert_eq!(lively_core::plugins::error_category(message), 8);
    assert_eq!(events.iter().filter(|e| e["gave_up"] == true).count(), 1);
}
