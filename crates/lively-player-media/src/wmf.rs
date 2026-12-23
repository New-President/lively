//! The Media Foundation player (`Lively.Player.Wmf`).
//!
//! Video is rendered by MFPlay/EVR into an owned child window, so Rust does no
//! per-frame work. Pictures are decoded once and painted
//! with GDI; nothing runs until Windows asks for a repaint.

use crate::args::WmfArgs;
mod video;
use crate::window::{Event, HostWindow};
use crate::{ipc, launch, picture, window};
use lively_models::{ConsoleMessageType, IpcMessage, WallpaperScaler, WallpaperType};
use std::path::Path;
use video::run_video;
use windows::Win32::Media::MediaFoundation::*;
use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx};

/// Upstream's window background, shown around and before the picture.
pub(crate) const BACKGROUND: [u8; 3] = [0x2b, 0x2b, 0x2b];
const MF_VERSION_VALUE: u32 = (MF_SDK_VERSION << 16) | MF_API_VERSION;

pub(crate) fn console(category: ConsoleMessageType, text: impl Into<String>) {
    ipc::send_to_parent(&ipc::console(category, text));
}

/// `WallpaperScaler` from the `--stretch` number. Upstream casts it to WPF's
/// `Stretch`, which has the same first four values.
pub(crate) fn scaler_of(stretch: i32) -> WallpaperScaler {
    match stretch {
        0..=3 => WallpaperScaler(stretch),
        _ => WallpaperScaler::uniform,
    }
}

/// Run the player until the core closes it. Returns the exit code.
pub fn run(options: WmfArgs) -> i32 {
    window::set_dpi_aware();
    // SAFETY: Initialises COM for this thread, which lives as long as the process.
    if let Err(error) = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.ok() {
        console(
            ConsoleMessageType::error,
            format!("Initialization failed: {error}"),
        );
        return launch::EXIT_FAILURE;
    }
    let host = match HostWindow::new("MediaPlayer", window::screen_size(), BACKGROUND) {
        Ok(host) => host,
        Err(error) => {
            console(
                ConsoleMessageType::error,
                format!("Initialization failed: {error}"),
            );
            return launch::EXIT_FAILURE;
        }
    };
    host.show();
    ipc::send_to_parent(&ipc::hwnd(host.hwnd().0 as isize));
    host.queue().read_stdin();

    let is_picture =
        lively_common::file_util::file_type(Path::new(&options.path)) == WallpaperType::picture;
    if is_picture {
        run_picture(&host, &options);
    } else {
        run_video(&host, &options);
    }
    0
}

/// Messages every mode handles. Returns false when the player must exit.
pub(crate) fn common(event: &Event) -> bool {
    match event {
        Event::Close | Event::Input(ipc::Input::Closed) => false,
        Event::Input(ipc::Input::Message(message))
            if matches!(message.as_ref(), IpcMessage::LivelyCloseCmd(_)) =>
        {
            false
        }
        Event::Input(ipc::Input::Invalid(reason)) => {
            console(
                ConsoleMessageType::error,
                format!("Ipc action error: {reason}"),
            );
            true
        }
        _ => true,
    }
}

fn run_picture(host: &HostWindow, options: &WmfArgs) {
    let path = Path::new(&options.path);
    let scaler = scaler_of(options.stretch);
    let paint = |size: (i32, i32)| -> bool {
        match picture::render(path, scaler, size, BACKGROUND) {
            Ok(bitmap) => {
                host.set_painter(Box::new(move |dc, _, _| bitmap.draw(dc)));
                true
            }
            Err(error) => {
                report_load_error(path, &error.to_string());
                false
            }
        }
    };
    let mut size = host.size();
    if paint(size) {
        ipc::send_to_parent(&ipc::loaded(true));
    }
    host.run(|event| {
        if event == Event::Resized {
            let new_size = host.size();
            if new_size != size && new_size.0 > 0 && new_size.1 > 0 {
                size = new_size;
                paint(size);
            }
        }
        common(&event)
    });
}

/// A file that exists but cannot be decoded needs a codec; anything else is a
/// file problem.
pub(crate) fn report_load_error(path: &Path, detail: &str) {
    if path.is_file() {
        console(
            ConsoleMessageType::error,
            format!(
                "{}no installed codec can play this file ({detail})",
                launch::CODEC_ERROR_PREFIX
            ),
        );
    } else {
        console(
            ConsoleMessageType::error,
            format!("Media playback failure: cannot open the file ({detail})"),
        );
    }
    ipc::send_to_parent(&ipc::loaded(false));
}

pub(crate) struct MediaFoundation;

impl MediaFoundation {
    pub(crate) fn start() -> windows::core::Result<Self> {
        // SAFETY: Balanced by MFShutdown in Drop.
        unsafe { MFStartup(MF_VERSION_VALUE, MFSTARTUP_FULL)? };
        Ok(Self)
    }
}

impl Drop for MediaFoundation {
    fn drop(&mut self) {
        // SAFETY: Balances the successful MFStartup.
        unsafe {
            let _ = MFShutdown();
        }
    }
}
