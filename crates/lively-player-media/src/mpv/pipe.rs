//! A JSON IPC client on mpv's named pipe. One thread sleeps on the pipe and
//! hands replies to whoever asked; nothing polls.

use super::MpvError;
use super::commands::{self, Command};
use serde_json::Value;
use std::collections::HashMap;
use std::io;
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, mpsc};
use std::thread::JoinHandle;
use std::time::Duration;
use windows::Win32::Foundation::{
    ERROR_IO_PENDING, GENERIC_READ, GENERIC_WRITE, HANDLE, WAIT_OBJECT_0,
};
use windows::Win32::Storage::FileSystem::{
    CreateFileW, FILE_FLAG_OVERLAPPED, FILE_SHARE_MODE, OPEN_EXISTING, ReadFile, WriteFile,
};
use windows::Win32::System::IO::{
    CancelIoEx, GetOverlappedResult, GetOverlappedResultEx, OVERLAPPED,
};
use windows::Win32::System::Threading::{CreateEventW, INFINITE, SetEvent, WaitForMultipleObjects};
use windows::core::HSTRING;

const WRITE_TIMEOUT_MS: u32 = 5000;

fn raw(handle: &OwnedHandle) -> HANDLE {
    HANDLE(handle.as_raw_handle())
}

fn event() -> io::Result<OwnedHandle> {
    // SAFETY: A new unnamed manual-reset event, owned by the returned handle.
    let handle = unsafe { CreateEventW(None, true, false, None) }?;
    // SAFETY: `handle` is valid and owned by nothing else.
    Ok(unsafe { OwnedHandle::from_raw_handle(handle.0) })
}

fn pending(error: &windows::core::Error) -> bool {
    error.code() == ERROR_IO_PENDING.to_hresult()
}

struct Shared {
    pipe: OwnedHandle,
    stop: OwnedHandle,
    // None once the pipe is closed, so later requests fail at once.
    waiting: Mutex<Option<HashMap<u64, mpsc::Sender<Value>>>>,
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// Connection to a running mpv.
pub struct IpcClient {
    shared: Arc<Shared>,
    write: Mutex<OwnedHandle>,
    next_id: AtomicU64,
    reader: Option<JoinHandle<()>>,
}

impl IpcClient {
    /// Connect to `\\.\pipe\<name>`. Fails at once if the pipe does not exist.
    pub fn connect(name: &str) -> io::Result<Self> {
        let path = HSTRING::from(format!(r"\\.\pipe\{name}"));
        // SAFETY: The path is null terminated; the handle is owned below.
        let pipe = unsafe {
            CreateFileW(
                &path,
                (GENERIC_READ | GENERIC_WRITE).0,
                FILE_SHARE_MODE(0),
                None,
                OPEN_EXISTING,
                FILE_FLAG_OVERLAPPED,
                None,
            )
        }?;
        // SAFETY: A valid handle that nothing else owns.
        let pipe = unsafe { OwnedHandle::from_raw_handle(pipe.0) };
        let shared = Arc::new(Shared {
            pipe,
            stop: event()?,
            waiting: Mutex::new(Some(HashMap::new())),
        });
        let write_event = event()?;
        let read_event = event()?;
        let reader = {
            let shared = Arc::clone(&shared);
            std::thread::spawn(move || read_replies(&shared, &read_event))
        };
        Ok(Self {
            shared,
            write: Mutex::new(write_event),
            next_id: AtomicU64::new(1),
            reader: Some(reader),
        })
    }

    fn write(&self, data: &[u8]) -> io::Result<()> {
        let event = lock(&self.write);
        let pipe = raw(&self.shared.pipe);
        let mut rest = data;
        while !rest.is_empty() {
            let mut overlapped = OVERLAPPED {
                hEvent: raw(&event),
                ..Default::default()
            };
            let mut written = 0;
            // SAFETY: `rest`, `overlapped` and the event stay valid until the
            // operation has completed or been cancelled and drained below.
            unsafe {
                match WriteFile(pipe, Some(rest), None, Some(&mut overlapped)) {
                    Err(e) if !pending(&e) => return Err(e.into()),
                    _ => {}
                }
                if let Err(error) =
                    GetOverlappedResultEx(pipe, &overlapped, &mut written, WRITE_TIMEOUT_MS, false)
                {
                    let _ = CancelIoEx(pipe, Some(&overlapped));
                    let _ = GetOverlappedResult(pipe, &overlapped, &mut written, true);
                    return Err(error.into());
                }
            }
            if written == 0 {
                return Err(io::ErrorKind::WriteZero.into());
            }
            rest = &rest[written as usize..];
        }
        Ok(())
    }

    /// Send a command without waiting for its reply.
    pub fn send(&self, command: &[Value]) -> Result<(), MpvError> {
        self.write(commands::line(command, None).as_bytes())
            .map_err(MpvError::Io)
    }

    /// Send a command and wait for mpv's reply; returns its `data`.
    pub fn request(&self, command: &[Value], timeout: Duration) -> Result<Value, MpvError> {
        let id = self.next_id.fetch_add(1, Ordering::Relaxed);
        let (sender, receiver) = mpsc::channel();
        lock(&self.shared.waiting)
            .as_mut()
            .ok_or(MpvError::Exited(None))?
            .insert(id, sender);
        let reply = self
            .write(commands::line(command, Some(id)).as_bytes())
            .map_err(MpvError::Io)
            .and_then(|()| {
                receiver.recv_timeout(timeout).map_err(|e| match e {
                    mpsc::RecvTimeoutError::Timeout => MpvError::Timeout,
                    mpsc::RecvTimeoutError::Disconnected => MpvError::Exited(None),
                })
            });
        if let Some(waiting) = lock(&self.shared.waiting).as_mut() {
            waiting.remove(&id);
        }
        let mut reply = reply?;
        match reply.get("error").and_then(Value::as_str) {
            Some("success") => Ok(reply.get_mut("data").map(Value::take).unwrap_or_default()),
            error => Err(MpvError::Command(error.unwrap_or("no status").to_owned())),
        }
    }

    /// Send several commands in order.
    pub fn send_all(&self, commands: &[Command]) -> Result<(), MpvError> {
        commands.iter().try_for_each(|c| self.send(c))
    }
}

impl Drop for IpcClient {
    fn drop(&mut self) {
        // SAFETY: Signals this client's own stop event.
        unsafe {
            let _ = SetEvent(raw(&self.shared.stop));
        }
        if let Some(reader) = self.reader.take() {
            let _ = reader.join();
        }
    }
}

fn dispatch(shared: &Shared, line: &[u8]) {
    let Ok(reply) = serde_json::from_slice::<Value>(line) else {
        return;
    };
    // Events have no request_id; commands sent without one get 0.
    let Some(id) = reply.get("request_id").and_then(Value::as_u64) else {
        return;
    };
    if let Some(sender) = lock(&shared.waiting).as_mut().and_then(|w| w.remove(&id)) {
        let _ = sender.send(reply);
    }
}

fn read_replies(shared: &Shared, ready: &OwnedHandle) {
    let pipe = raw(&shared.pipe);
    let mut chunk = [0u8; 4096];
    let mut buffer = Vec::new();
    loop {
        let mut overlapped = OVERLAPPED {
            hEvent: raw(ready),
            ..Default::default()
        };
        let mut read = 0;
        // SAFETY: `chunk`, `overlapped` and the event outlive the operation,
        // which is always completed (or cancelled and drained) before the next
        // iteration or return.
        unsafe {
            match ReadFile(pipe, Some(&mut chunk), None, Some(&mut overlapped)) {
                Err(e) if !pending(&e) => break,
                _ => {}
            }
            let handles = [raw(ready), raw(&shared.stop)];
            if WaitForMultipleObjects(&handles, false, INFINITE) != WAIT_OBJECT_0 {
                let _ = CancelIoEx(pipe, Some(&overlapped));
                let _ = GetOverlappedResult(pipe, &overlapped, &mut read, true);
                break;
            }
            if GetOverlappedResult(pipe, &overlapped, &mut read, true).is_err() || read == 0 {
                break;
            }
        }
        buffer.extend_from_slice(&chunk[..read as usize]);
        while let Some(end) = buffer.iter().position(|&b| b == b'\n') {
            dispatch(shared, &buffer[..end]);
            buffer.drain(..=end);
        }
    }
    // Dropping the senders wakes every waiting request.
    lock(&shared.waiting).take();
}
