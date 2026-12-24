//! Gives memory back once the core has nothing to do again. What it needed for a command or a new
//! wallpaper is several times what it needs while it waits.
use std::{cell::Cell, time::Duration};

/// Longer than a command and what follows from it take.
const QUIET: Duration = Duration::from_secs(5);

thread_local! {
    static ASKED: Cell<bool> = const { Cell::new(false) };
}

/// The core has something to do. Call it on the IPC runtime.
pub(crate) fn used() {
    give_back_after(QUIET);
}

fn give_back_after(quiet: Duration) {
    if ASKED.replace(true) {
        return;
    }
    tokio::spawn(async move {
        tokio::time::sleep(quiet).await;
        ASKED.set(false);
        lively_player_media::window::give_back_memory();
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn memory_is_given_back_once_after_several_uses() {
        let runtime = lively_ipc::runtime().unwrap();
        runtime.block_on(async {
            let waiting = || {
                tokio::runtime::Handle::current()
                    .metrics()
                    .num_alive_tasks()
            };
            let quiet = Duration::from_millis(50);
            for _ in 0..2 {
                give_back_after(quiet);
                give_back_after(quiet);
                assert_eq!(waiting(), 1);
                while waiting() > 0 {
                    tokio::time::sleep(quiet).await;
                }
            }
        });
    }
}
