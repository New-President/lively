//! Pure-Rust stand-in for `mpv.exe` so core-to-mpv IPC, screenshot capture, and crash-recovery
//! integration tests run without an external `mpv.exe` binary.
#[cfg(windows)]
fn main() -> anyhow::Result<()> {
    use lively_player_media::window::HostWindow;
    use serde_json::{Value, json};
    use std::io::{BufRead, BufReader, Write};
    use std::os::windows::io::FromRawHandle;
    use windows::Win32::Foundation::{ERROR_PIPE_CONNECTED, HANDLE};
    use windows::Win32::Storage::FileSystem::PIPE_ACCESS_DUPLEX;
    use windows::Win32::System::Pipes::{
        ConnectNamedPipe, CreateNamedPipeW, PIPE_READMODE_BYTE, PIPE_REJECT_REMOTE_CLIENTS,
        PIPE_TYPE_BYTE, PIPE_WAIT,
    };
    use windows::core::HSTRING;

    let args: Vec<String> = std::env::args().collect();
    let pipe_name = args
        .iter()
        .find_map(|arg| arg.strip_prefix("--input-ipc-server="))
        .ok_or_else(|| anyhow::anyhow!("--input-ipc-server missing"))?
        .to_owned();
    let media_path = args
        .iter()
        .skip(1)
        .rfind(|arg| !arg.starts_with("--"))
        .cloned();
    let log_path = media_path.as_deref().map(|path| format!("{path}.mpv.log"));

    // SAFETY: local-only duplex named pipe whose handle is owned by `file` below.
    let pipe = unsafe {
        CreateNamedPipeW(
            &HSTRING::from(format!(r"\\.\pipe\{pipe_name}")),
            PIPE_ACCESS_DUPLEX,
            PIPE_TYPE_BYTE | PIPE_READMODE_BYTE | PIPE_WAIT | PIPE_REJECT_REMOTE_CLIENTS,
            1,
            4096,
            4096,
            0,
            None,
        )
    };
    anyhow::ensure!(
        !pipe.is_invalid(),
        "CreateNamedPipeW failed for {pipe_name}"
    );
    let raw = pipe.0 as isize;
    // SAFETY: takes sole ownership of the valid named-pipe handle above.
    let mut file = unsafe { std::fs::File::from_raw_handle(pipe.0) };

    std::thread::spawn(move || {
        // SAFETY: synchronous connect on the owned named-pipe handle.
        if let Err(error) = unsafe { ConnectNamedPipe(HANDLE(raw as _), None) }
            && error.code() != ERROR_PIPE_CONNECTED.to_hresult()
        {
            std::process::exit(8);
        }
        let Ok(cloned) = file.try_clone() else {
            std::process::exit(9);
        };
        let mut reader = BufReader::new(cloned);
        loop {
            let mut line = String::new();
            if !matches!(reader.read_line(&mut line), Ok(n) if n > 0) {
                std::process::exit(9);
            }
            let Ok(request) = serde_json::from_str::<Value>(&line) else {
                continue;
            };
            let command = &request["command"];
            if let Some(path) = &log_path
                && let Ok(mut log) = std::fs::OpenOptions::new()
                    .create(true)
                    .append(true)
                    .open(path)
            {
                let _ = writeln!(log, "{} {command}", std::process::id());
            }
            let name = command[0].as_str().unwrap_or_default();
            if name == "quit" {
                std::process::exit(0);
            }
            if name == "screenshot-to-file"
                && let Some(dest) = command[1].as_str()
            {
                let _ = image::RgbImage::from_pixel(64, 48, image::Rgb([0, 255, 0])).save(dest);
            }
            if let Some(id) = request.get("request_id") {
                let reply = json!({"request_id": id, "error": "success", "data": 1});
                let _ = writeln!(file, "{reply}");
                let _ = file.flush();
            }
        }
    });

    // Keep an ordinary top-level window alive until `quit` or process termination.
    let window = HostWindow::new("fake mpv", (320, 240), [0, 255, 0])?;
    window.show();
    window.run(|_| true);
    Ok(())
}

#[cfg(not(windows))]
fn main() {}
