//! `Lively.Utility.Commandline/Program.cs`: check the arguments, then hand them
//! unchanged to the running core. Never starts the core.

use std::{io::Write, time::Duration};

use lively_ipc::{CommandsClient, commands::AutomationCommandRequest};

/// The command was delivered, or help or the version was shown.
pub const EXIT_OK: u8 = 0;
/// The arguments were not accepted; nothing was sent.
pub const EXIT_USAGE: u8 = 1;
/// The core is not running; nothing was done.
pub const EXIT_NOT_RUNNING: u8 = 2;
/// The core is running but did not take the command.
pub const EXIT_IPC: u8 = 3;

/// Upstream's message, word for word.
pub const NOT_RUNNING_WARNING: &str = "\nWARNING: Lively core is currently not running!";

const CONNECT_TIMEOUT: Duration = Duration::from_secs(5);
const REQUEST_TIMEOUT: Duration = Duration::from_secs(10);

/// Whether a core is listening on `pipe`. Does not connect or wait for it.
pub fn core_running(pipe: &str) -> bool {
    use windows::{
        Win32::{Foundation::ERROR_FILE_NOT_FOUND, System::Pipes::WaitNamedPipeW},
        core::HSTRING,
    };
    let name = HSTRING::from(pipe);
    // SAFETY: `name` is a terminated string that outlives the call.
    let available = unsafe { WaitNamedPipeW(&name, 1) };
    // Any failure but "no such pipe" (all instances busy) means a server exists.
    available.as_bool()
        || std::io::Error::last_os_error().raw_os_error() != Some(ERROR_FILE_NOT_FOUND.0 as i32)
}

/// Send `args` to the core as one `AutomationCommand`.
pub fn send(pipe: &str, args: Vec<String>) -> Result<(), Box<dyn std::error::Error>> {
    lively_ipc::runtime()?.block_on(async {
        let channel = lively_ipc::connect(pipe, CONNECT_TIMEOUT).await?;
        let mut client = CommandsClient::new(channel);
        tokio::time::timeout(
            REQUEST_TIMEOUT,
            client.automation_command(AutomationCommandRequest { args }),
        )
        .await??;
        Ok(())
    })
}

/// The whole of `Livelycu`: returns one of the `EXIT_` codes.
///
/// As upstream does, render local diagnostics first and still forward the
/// original words when the core is running; the core owns command handling.
pub fn run(args: Vec<String>, pipe: &str, out: &mut dyn Write, err: &mut dyn Write) -> u8 {
    // A closed output stream must not stop the command from being delivered.
    let rejected = match crate::parse(&args) {
        Ok(_) => None,
        Err(rejection) => {
            let _ = err.write_all(
                rejection
                    .render("Livelycu", env!("CARGO_PKG_VERSION"))
                    .as_bytes(),
            );
            Some(match rejection {
                crate::Rejection::Invalid { .. } => EXIT_USAGE,
                crate::Rejection::Help(_) | crate::Rejection::Version => EXIT_OK,
            })
        }
    };
    if !core_running(pipe) {
        let _ = writeln!(out, "{NOT_RUNNING_WARNING}");
        return rejected.unwrap_or(EXIT_NOT_RUNNING);
    }
    match send(pipe, args) {
        Ok(()) => rejected.unwrap_or(EXIT_OK),
        Err(error) => {
            let _ = writeln!(err, "Failed to communicate with Core: {error}");
            EXIT_IPC
        }
    }
}
