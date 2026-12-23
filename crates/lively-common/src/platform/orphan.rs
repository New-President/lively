//! What a player does when the core is gone without having closed it. The player cleans up
//! itself, so no other process has to wait for a crash.
use std::{
    os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle},
    sync::{
        OnceLock,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};
use windows::Win32::{
    Foundation::{HANDLE, WAIT_OBJECT_0},
    System::Threading::*,
    UI::WindowsAndMessaging::*,
};

/// The core's process id, followed by `,desktop` if the wallpapers are on the desktop.
pub const VARIABLE: &str = "LIVELY_CORE";
/// How long an orderly end may take before the process is ended.
const GRACE: Duration = Duration::from_secs(3);
/// Its pipes close shortly before Windows reports a process as ended.
const LAG_MS: u32 = 1000;

struct Core {
    process: OwnedHandle,
    desktop: bool,
}
static CORE: OnceLock<Core> = OnceLock::new();
static INPUT_ENDED: AtomicBool = AtomicBool::new(false);

/// The value of [`VARIABLE`] for a player of this process.
pub fn value(desktop: bool) -> String {
    let id = std::process::id();
    if desktop {
        format!("{id},desktop")
    } else {
        id.to_string()
    }
}

fn parse(value: &str) -> Option<(u32, bool)> {
    let (id, desktop) = match value.split_once(',') {
        Some((id, "desktop")) => (id, true),
        Some(_) => return None,
        None => (value, false),
    };
    Some((id.parse().ok().filter(|id| *id > 0)?, desktop))
}

unsafe extern "system" fn core_ended(_: *mut core::ffi::c_void, _: bool) {
    std::thread::sleep(GRACE);
    // SAFETY: ends this process, whose main thread did not manage to.
    unsafe {
        let _ = TerminateProcess(GetCurrentProcess(), 1);
    }
}

/// Call once at the start of a player. If the core ends, the player has a few seconds to end in
/// order, even if its main thread hangs. Windows waits, so this needs no thread.
pub fn follow_core() -> windows::core::Result<()> {
    let Some((id, desktop)) = std::env::var(VARIABLE).ok().as_deref().and_then(parse) else {
        return Ok(()); // started by hand
    };
    // SAFETY: the new handle is owned below; the callback takes no context.
    unsafe {
        let process = OpenProcess(PROCESS_SYNCHRONIZE, false, id)?;
        let process = OwnedHandle::from_raw_handle(process.0);
        let mut wait = HANDLE::default();
        RegisterWaitForSingleObject(
            &mut wait,
            HANDLE(process.as_raw_handle()),
            Some(core_ended),
            None,
            INFINITE,
            WT_EXECUTEONLYONCE | WT_EXECUTELONGFUNCTION,
        )?;
        let _ = CORE.set(Core { process, desktop });
    }
    Ok(())
}

/// The core's end of the pipe closed while a wallpaper was still wanted.
pub fn input_ended() {
    INPUT_ENDED.store(true, Ordering::Relaxed);
}

/// Call last, when the wallpaper windows are gone. After a crash of the core this repaints the
/// desktop, where the last picture of a wallpaper could otherwise stay.
pub fn finish() {
    if !INPUT_ENDED.load(Ordering::Relaxed) {
        return;
    }
    let Some(core) = CORE.get().filter(|core| core.desktop) else {
        return;
    };
    // SAFETY: the static owns the process handle.
    if unsafe { WaitForSingleObject(HANDLE(core.process.as_raw_handle()), LAG_MS) } == WAIT_OBJECT_0
    {
        refresh_desktop();
    }
}

/// Have Explorer paint the user's own desktop picture again.
pub fn refresh_desktop() {
    // SAFETY: no picture is given, which reloads the saved one, as upstream does.
    unsafe {
        let _ = SystemParametersInfoW(SPI_SETDESKWALLPAPER, 0, None, SPIF_UPDATEINIFILE);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_variable_carries_the_core_and_the_desktop() {
        let id = std::process::id();
        assert_eq!(parse(&value(true)), Some((id, true)));
        assert_eq!(parse(&value(false)), Some((id, false)));
        for wrong in ["", "0", "x", "7,", "7,other", ",desktop", "-1"] {
            assert_eq!(parse(wrong), None, "{wrong}");
        }
    }

    /// The child half of the test below: a player whose main thread hangs.
    #[test]
    #[ignore = "started by a_player_that_hangs_ends_after_the_core"]
    fn hanging_player() {
        follow_core().unwrap();
        println!("following");
        std::thread::sleep(Duration::from_secs(60));
    }

    #[test]
    fn a_player_that_hangs_ends_after_the_core() {
        use std::{
            io::{BufRead, BufReader},
            process::{Command, Stdio},
            time::Instant,
        };
        let mut core = Command::new("cmd.exe")
            .args(["/d", "/c", "pause"])
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .spawn()
            .unwrap();
        let mut player = Command::new(std::env::current_exe().unwrap())
            .args(["--ignored", "--exact", "--nocapture"])
            .arg("platform::orphan::tests::hanging_player")
            .env(VARIABLE, core.id().to_string())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let lines = BufReader::new(player.stdout.take().unwrap()).lines();
        assert!(
            lines
                .map_while(std::io::Result::ok)
                .any(|line| line.contains("following"))
        );
        std::thread::sleep(Duration::from_millis(300));
        assert!(player.try_wait().unwrap().is_none(), "the core still runs");
        core.kill().unwrap();
        core.wait().unwrap();
        let began = Instant::now();
        let status = player.wait().unwrap();
        assert_eq!(status.code(), Some(1));
        let took = began.elapsed();
        assert!(took >= GRACE - Duration::from_millis(500), "{took:?}");
        assert!(took < GRACE * 5, "{took:?}");
    }
}
