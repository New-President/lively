//! One JSON `IpcMessage` per line: stdin from the core, stdout to it.

use lively_models::{
    ConsoleMessageType, IpcMessage, LivelyMessageConsole, LivelyMessageHwnd,
    LivelyMessageScreenshot, LivelyMessageWallpaperLoaded,
};
use std::io::{BufRead, Write};

/// What arrived from the core.
#[derive(Debug, Clone, PartialEq)]
pub enum Input {
    /// A decoded message.
    Message(Box<IpcMessage>),
    /// A line that is not a message, with the reason.
    Invalid(String),
    /// End of input, or an empty line: the player must exit.
    Closed,
}

/// Decode one line.
pub fn parse_line(line: &str) -> Input {
    let line = line
        .trim_start_matches('\u{feff}')
        .trim_end_matches(['\r', '\n']);
    if line.is_empty() {
        return Input::Closed;
    }
    match serde_json::from_str::<IpcMessage>(line) {
        Ok(message) => Input::Message(Box::new(message)),
        Err(error) => Input::Invalid(error.to_string()),
    }
}

/// Read messages until the input closes, passing each to `handle`. A false
/// return from `handle` stops reading.
pub fn read_messages(mut input: impl BufRead, mut handle: impl FnMut(Input) -> bool) {
    let mut bytes = Vec::new();
    loop {
        bytes.clear();
        let item = match input.read_until(b'\n', &mut bytes) {
            Ok(0) | Err(_) => Input::Closed,
            Ok(_) => parse_line(&String::from_utf8_lossy(&bytes)),
        };
        let closed = item == Input::Closed;
        if !handle(item) || closed {
            return;
        }
    }
}

/// Write one message as a line. A broken pipe is ignored: the core is gone.
pub fn write_message(mut output: impl Write, message: &IpcMessage) {
    if let Ok(mut line) = serde_json::to_vec(message) {
        line.push(b'\n');
        let _ = output.write_all(&line).and_then(|()| output.flush());
    }
}

/// Send a message to the core on stdout.
pub fn send_to_parent(message: &IpcMessage) {
    write_message(std::io::stdout().lock(), message);
}

/// Report a panic to the core as an error message before the player dies, as
/// upstream's unhandled exception handlers do.
pub fn report_panics() {
    std::panic::set_hook(Box::new(|info| {
        send_to_parent(&console(
            ConsoleMessageType::error,
            format!("Unhandled error: {info}"),
        ));
    }));
}

/// A `msg_console` message.
pub fn console(category: ConsoleMessageType, text: impl Into<String>) -> IpcMessage {
    IpcMessage::LivelyMessageConsole(LivelyMessageConsole {
        category,
        message: Some(text.into()),
        ..Default::default()
    })
}

/// A `msg_hwnd` message.
pub fn hwnd(handle: isize) -> IpcMessage {
    IpcMessage::LivelyMessageHwnd(LivelyMessageHwnd {
        hwnd: handle as i64,
        ..Default::default()
    })
}

/// A `msg_wploaded` message.
pub fn loaded(success: bool) -> IpcMessage {
    IpcMessage::LivelyMessageWallpaperLoaded(LivelyMessageWallpaperLoaded {
        success,
        ..Default::default()
    })
}

/// A `msg_screenshot` message.
pub fn screenshot(file_name: String, success: bool) -> IpcMessage {
    IpcMessage::LivelyMessageScreenshot(LivelyMessageScreenshot {
        file_name: Some(file_name),
        success,
        ..Default::default()
    })
}
