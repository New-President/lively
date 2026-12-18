//! Deterministic process fixture for close completion; never creates a desktop window.
use serde_json::{Value, json};
use std::{
    collections::BTreeMap,
    io::{self, BufRead, Write},
    time::Duration,
};
/// A never-shown window of a system class, kept alive and answering messages by a thread of its
/// own, because the core moves it from another process.
fn window() -> anyhow::Result<i64> {
    use windows::{
        Win32::{System::LibraryLoader::GetModuleHandleW, UI::WindowsAndMessaging::*},
        core::w,
    };
    let (sender, receiver) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        // SAFETY: creates a hidden STATIC window owned by this thread, which then pumps its
        // messages until the process ends.
        unsafe {
            let created = GetModuleHandleW(None).and_then(|module| {
                CreateWindowExW(
                    WINDOW_EX_STYLE::default(),
                    w!("STATIC"),
                    w!("Lively Rust test web player"),
                    WS_POPUP,
                    0,
                    0,
                    64,
                    64,
                    None,
                    None,
                    Some(module.into()),
                    None,
                )
            });
            let _ = sender.send(created.map(|window| window.0 as i64));
            let mut message = MSG::default();
            while GetMessageW(&mut message, None, 0, 0).as_bool() {
                let _ = TranslateMessage(&message);
                DispatchMessageW(&message);
            }
        }
    });
    Ok(receiver.recv()??)
}
fn main() -> anyhow::Result<()> {
    // The real player's way of saying that the WebView2 runtime is missing.
    if let Some(code) = std::env::var("LIVELY_FAKE_WEB_EXIT")
        .ok()
        .and_then(|code| code.parse().ok())
    {
        std::process::exit(code);
    }
    // PLAY-14: shared web host panic envelope (no wallpaper id), matching lively-player-web.
    if std::env::var_os("LIVELY_FAKE_WEB_PANIC").is_some() {
        std::panic::set_hook(Box::new(|info| {
            let mut out = io::stdout().lock();
            let _ = writeln!(
                out,
                "{}",
                json!({"msg":{"Type":1,"Category":1,"Message":format!("Unhandled error: {info}")}})
            );
            let _ = out.flush();
        }));
        panic!("forced shared web host panic");
    }
    // Tests that need to know how the core started the host set this to a file name.
    if let Some(path) = std::env::var_os("LIVELY_FAKE_WEB_ARGS") {
        let arguments: Vec<String> = std::env::args().skip(1).collect();
        std::fs::write(path, serde_json::to_string(&arguments)?)?;
    }
    let mut modes = BTreeMap::<String, String>::new();
    let mut out = io::stdout().lock();
    for line in io::stdin().lock().lines() {
        let line = line?;
        let value: Value = serde_json::from_str(&line)?;
        let id = value["id"].as_str().unwrap_or_default().to_owned();
        if value.get("create").is_some() {
            let mode = value
                .pointer("/create/wallpaper_url")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_owned();
            // Tests that need to know what the core asked for set this to a file name.
            if let Some(path) = std::env::var_os("LIVELY_FAKE_WEB_RECORD") {
                use std::fs::OpenOptions;
                writeln!(
                    OpenOptions::new().create(true).append(true).open(path)?,
                    "{line}"
                )?;
            }
            modes.insert(id.clone(), mode);
            // A preview waits for the player's window, so a test can ask for one.
            if std::env::var_os("LIVELY_FAKE_WEB_WINDOW").is_some() {
                writeln!(
                    out,
                    "{}",
                    json!({"id":id,"msg":{"Type":0,"Hwnd":window()?}})
                )?;
            }
            writeln!(out, "{}", json!({"id":id,"msg":{"Type":2,"Success":true}}))?;
        } else if value.pointer("/msg/Type").and_then(Value::as_i64) == Some(5) {
            let mode = modes.remove(&id).unwrap_or_default();
            if mode.contains("never") {
                continue;
            }
            if mode.contains("error") {
                writeln!(
                    out,
                    "{}",
                    json!({"id":id,"msg":{"Type":1,"Category":1,"Message":"fixture teardown failed"}})
                )?;
            } else {
                std::thread::sleep(Duration::from_millis(250));
                writeln!(out, "{}", json!({"id":id,"closed":true}))?;
            }
        }
        out.flush()?;
    }
    Ok(())
}
