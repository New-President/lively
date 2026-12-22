//! Publishes a system media session for `scripts/sandbox-verify-gsmtc.ps1` (NP-01, NP-03, SCR-05).
//!
//! Reads commands from stdin and answers each on stdout after `READY`:
//! `TRACK <title>|<artist>|<png path>` answers `OK`, `QUIT` closes the session and answers `BYE`.
use std::{
    io::{self, BufRead, Write},
    sync::mpsc,
};
use windows::{
    Media::{MediaPlaybackStatus, MediaPlaybackType, SystemMediaTransportControls},
    Storage::Streams::{DataWriter, InMemoryRandomAccessStream, RandomAccessStreamReference},
    Win32::{
        Foundation::{LPARAM, WPARAM},
        System::{
            Com::{COINIT_APARTMENTTHREADED, CoInitializeEx},
            Threading::GetCurrentThreadId,
            WinRT::ISystemMediaTransportControlsInterop,
        },
        UI::WindowsAndMessaging::{
            CreateWindowExW, DispatchMessageW, GetMessageW, MSG, PostThreadMessageW, WM_APP,
            WS_OVERLAPPEDWINDOW,
        },
    },
    core::{HSTRING, Result, factory, w},
};

fn publish(controls: &SystemMediaTransportControls, track: &str) -> Result<()> {
    let mut parts = track.splitn(3, '|');
    let mut part = || parts.next().unwrap_or_default();
    let (title, artist, png) = (part(), part(), part());
    let updater = controls.DisplayUpdater()?;
    updater.ClearAll()?;
    updater.SetType(MediaPlaybackType::Music)?;
    let music = updater.MusicProperties()?;
    music.SetTitle(&HSTRING::from(title))?;
    music.SetArtist(&HSTRING::from(artist))?;
    let stream = InMemoryRandomAccessStream::new()?;
    let writer = DataWriter::CreateDataWriter(&stream)?;
    writer.WriteBytes(&std::fs::read(png)?)?;
    writer.StoreAsync()?.join()?;
    writer.DetachStream()?;
    stream.Seek(0)?;
    updater.SetThumbnail(&RandomAccessStreamReference::CreateFromStream(&stream)?)?;
    controls.SetIsEnabled(true)?;
    controls.SetPlaybackStatus(MediaPlaybackStatus::Playing)?;
    updater.Update()
}

fn answer(text: &str) -> Result<()> {
    let mut out = io::stdout().lock();
    writeln!(out, "{text}")?;
    Ok(out.flush()?)
}

fn main() -> Result<()> {
    // SAFETY: this thread's own apartment; it lives until the process ends.
    unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok()? };
    // SAFETY: a system window class and static strings; the window is never shown.
    let window = unsafe {
        CreateWindowExW(
            Default::default(),
            w!("STATIC"),
            w!("Lively test media session"),
            WS_OVERLAPPEDWINDOW,
            0,
            0,
            100,
            100,
            None,
            None,
            None,
            None,
        )?
    };
    let interop = factory::<SystemMediaTransportControls, ISystemMediaTransportControlsInterop>()?;
    // SAFETY: the window belongs to this thread and outlives the controls.
    let controls: SystemMediaTransportControls = unsafe { interop.GetForWindow(window)? };
    controls.SetIsPlayEnabled(true)?;
    controls.SetIsPauseEnabled(true)?;

    // SAFETY: returns a plain value.
    let main_thread = unsafe { GetCurrentThreadId() };
    let (sender, commands) = mpsc::channel();
    std::thread::spawn(move || {
        for line in io::stdin().lock().lines().map_while(io::Result::ok) {
            if sender.send(line).is_err() {
                break;
            }
            // SAFETY: wakes the message loop; the message carries no pointers.
            let _ = unsafe { PostThreadMessageW(main_thread, WM_APP, WPARAM(0), LPARAM(0)) };
        }
    });
    answer("READY")?;

    let mut message = MSG::default();
    // SAFETY: `message` is a live local and the loop runs on the window's thread.
    while unsafe { GetMessageW(&mut message, None, 0, 0) }.as_bool() {
        // SAFETY: the message was just filled in by `GetMessageW`.
        unsafe { DispatchMessageW(&message) };
        for command in commands.try_iter() {
            // Windows PowerShell starts a redirected stdin with a byte order mark.
            let command = command.trim_start_matches('\u{feff}');
            if let Some(track) = command.strip_prefix("TRACK ") {
                match publish(&controls, track) {
                    Ok(()) => answer("OK")?,
                    Err(error) => answer(&format!("ERR {error}"))?,
                }
            } else if command == "QUIT" {
                controls.SetPlaybackStatus(MediaPlaybackStatus::Closed)?;
                controls.SetIsEnabled(false)?;
                return answer("BYE");
            } else {
                answer("ERR unknown command")?;
            }
        }
    }
    Ok(())
}
