#![cfg(windows)]

use lively_player_media::mpv::{IpcClient, MpvError, pause, volume};
use serde_json::{Value, json};
use std::io::{BufRead, BufReader, Write};
use std::os::windows::io::FromRawHandle;
use std::time::Duration;
use windows::Win32::Foundation::ERROR_PIPE_CONNECTED;
use windows::Win32::Storage::FileSystem::PIPE_ACCESS_DUPLEX;
use windows::Win32::System::Pipes::{
    ConnectNamedPipe, CreateNamedPipeW, PIPE_READMODE_BYTE, PIPE_REJECT_REMOTE_CLIENTS,
    PIPE_TYPE_BYTE, PIPE_WAIT,
};
use windows::core::HSTRING;

#[test]
fn ipc_round_trips_fragmented_replies_ignores_events_and_reports_error_timeout_disconnect() {
    let name = format!("lively-rs-media-test-{}", std::process::id());
    // SAFETY: A local-only test pipe. File below owns and closes its handle.
    let pipe = unsafe {
        CreateNamedPipeW(
            &HSTRING::from(format!(r"\\.\pipe\{name}")),
            PIPE_ACCESS_DUPLEX,
            PIPE_TYPE_BYTE | PIPE_READMODE_BYTE | PIPE_WAIT | PIPE_REJECT_REMOTE_CLIENTS,
            1,
            4096,
            4096,
            0,
            None,
        )
    };
    assert!(!pipe.is_invalid());
    // SAFETY: Takes ownership of the valid pipe handle, exactly once.
    let mut file = unsafe { std::fs::File::from_raw_handle(pipe.0) };
    let pipe_value = pipe.0 as isize;
    let server = std::thread::spawn(move || {
        let pipe = windows::Win32::Foundation::HANDLE(pipe_value as _);
        // SAFETY: A live server pipe; no overlapped operation is used.
        if let Err(e) = unsafe { ConnectNamedPipe(pipe, None) } {
            assert_eq!(e.code(), ERROR_PIPE_CONNECTED.to_hresult());
        }
        let mut reader = BufReader::new(file.try_clone().unwrap());
        let mut commands = Vec::new();
        loop {
            let mut line = String::new();
            if reader.read_line(&mut line).unwrap() == 0 {
                break;
            }
            let request: Value = serde_json::from_str(&line).unwrap();
            commands.push(request["command"].clone());
            let Some(id) = request.get("request_id") else {
                continue;
            };
            let command = request["command"][0].as_str().unwrap();
            if command == "disconnect" {
                break;
            }
            if command == "timeout" {
                continue;
            }
            let reply = if command == "failure" {
                json!({"request_id": id, "error": "property unavailable"})
            } else {
                json!({"request_id": id, "error": "success", "data": 123})
            };
            let data = format!("{{\"event\":\"tick\"}}\n{reply}\n");
            // A read boundary is not a JSON line boundary.
            for part in data.as_bytes().chunks(7) {
                file.write_all(part).unwrap();
            }
            file.flush().unwrap();
        }
        commands
    });
    let client = IpcClient::connect(&name).unwrap();
    client.send_all(&[pause(true), volume(20)]).unwrap();
    assert_eq!(
        client
            .request(
                &[json!("get_property"), json!("pid")],
                Duration::from_secs(2)
            )
            .unwrap(),
        123
    );
    assert!(
        matches!(client.request(&[json!("failure")], Duration::from_secs(2)), Err(MpvError::Command(e)) if e == "property unavailable")
    );
    assert!(matches!(
        client.request(&[json!("timeout")], Duration::from_millis(50)),
        Err(MpvError::Timeout)
    ));
    assert!(matches!(
        client.request(&[json!("disconnect")], Duration::from_secs(2)),
        Err(MpvError::Exited(None))
    ));
    drop(client);
    let commands = server.join().unwrap();
    assert_eq!(&commands[..2], &[json!(pause(true)), json!(volume(20))]);
    assert_eq!(commands.len(), 6);
}
