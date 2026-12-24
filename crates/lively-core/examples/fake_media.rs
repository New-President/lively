//! Stands in for Lively.Player.Media.exe. The media file name chooses how it misbehaves, and
//! every received command is appended to `<media file>.log` as `<pid> <json>`.
#[cfg(windows)]
fn main() -> anyhow::Result<()> {
    use serde_json::{Value, json};
    use std::{
        io::{BufRead, Write},
        time::Duration,
    };
    use windows::{
        Win32::{System::LibraryLoader::GetModuleHandleW, UI::WindowsAndMessaging::*},
        core::w,
    };

    let args: Vec<String> = std::env::args().collect();
    let media = args
        .iter()
        .position(|a| a == "--path" || a == "--wallpaper-path")
        .and_then(|i| args.get(i + 1))
        .ok_or_else(|| anyhow::anyhow!("--path missing"))?
        .clone();
    let mode = std::path::Path::new(&media)
        .file_stem()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned();
    // SAFETY: a never-shown window of a system class, owned by this thread until the process ends.
    let window = unsafe {
        CreateWindowExW(
            WINDOW_EX_STYLE::default(),
            w!("STATIC"),
            w!("Lively Rust test player"),
            WS_POPUP,
            0,
            0,
            64,
            64,
            None,
            None,
            Some(GetModuleHandleW(None)?.into()),
            None,
        )?
    };
    let handle = window.0 as i64;
    let refuses = mode == "load-fail"
        || (mode == "subtitles" && args.iter().any(|arg| arg == "--subtitles-by-mpv"));
    // A program wallpaper is found by its visible window; "visible" plays that program.
    if mode == "visible" {
        // SAFETY: shows this thread's own window without taking the focus.
        let _ = unsafe { ShowWindow(window, SW_SHOWNOACTIVATE) };
    }
    std::fs::write(format!("{media}.args"), args[1..].join("\n"))?;
    // A test creates `<media file>.lose-window` to take the window away from a live player.
    let trigger = format!("{media}.lose-window");
    std::thread::spawn(move || {
        while !std::path::Path::new(&trigger).exists() {
            std::thread::sleep(Duration::from_millis(50));
        }
        // SAFETY: a scalar message to this process's own window, which closes itself.
        let _ = unsafe {
            PostMessageW(
                Some(windows::Win32::Foundation::HWND(handle as *mut _)),
                WM_CLOSE,
                Default::default(),
                Default::default(),
            )
        };
    });
    std::thread::spawn(move || {
        let say = |value: Value| {
            let mut out = std::io::stdout().lock();
            let _ = writeln!(out, "{value}");
            let _ = out.flush();
        };
        // Never shows a window, or leaves before it could.
        if mode == "silent" {
            std::thread::sleep(Duration::from_secs(120));
            std::process::exit(0);
        }
        if mode == "exit-87" {
            std::process::exit(87);
        }
        if mode == "exit-at-once" {
            std::process::exit(4);
        }
        if mode == "panic" {
            std::panic::set_hook(Box::new(|info| {
                let mut out = std::io::stdout().lock();
                let _ = writeln!(
                    out,
                    "{}",
                    json!({"Type":1,"Category":1,"Message":format!("Unhandled error: {info}")})
                );
                let _ = out.flush();
            }));
            panic!("forced media player panic");
        }
        say(json!({"Type":0,"Hwnd":handle}));
        if mode == "chatty" {
            say(json!({"Type":1,"Category":0,"Message":"chatty says hello"}));
        }
        if mode == "held-load" {
            let release = format!("{media}.release");
            let deadline = std::time::Instant::now() + Duration::from_secs(15);
            while !std::path::Path::new(&release).is_file() {
                if std::time::Instant::now() >= deadline {
                    std::process::exit(4);
                }
                std::thread::sleep(Duration::from_millis(10));
            }
        }
        say(json!({"Type":2,"Success":!refuses}));
        if mode == "crash-loop" {
            std::thread::sleep(Duration::from_millis(200));
            std::process::exit(3);
        }
        for line in std::io::stdin().lock().lines() {
            let Ok(line) = line else { break };
            if let Ok(mut log) = std::fs::OpenOptions::new()
                .create(true)
                .append(true)
                .open(format!("{media}.log"))
            {
                // One write per line: two instances append to the same file.
                let entry = format!("{} {line}\n", std::process::id());
                let _ = log.write_all(entry.as_bytes());
            }
            let Ok(command) = serde_json::from_str::<Value>(&line) else {
                continue;
            };
            if command["Type"].as_i64() == Some(5) {
                match mode.as_str() {
                    // An access violation, as a native media library would report it.
                    "crash-on-close" => std::process::exit(0xC000_0005_u32 as i32),
                    "hang-on-close" => {}
                    _ => std::process::exit(0),
                }
            }
        }
        if mode != "hang-on-close" {
            std::process::exit(0);
        }
    });
    let mut message = MSG::default();
    // SAFETY: the standard message loop for the window created on this thread.
    unsafe {
        while GetMessageW(&mut message, None, 0, 0).as_bool() {
            let _ = TranslateMessage(&message);
            DispatchMessageW(&message);
        }
    }
    Ok(())
}
#[cfg(not(windows))]
fn main() {}
