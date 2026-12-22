//! The end of the Windows session. The process may be killed as soon as the window procedures
//! have returned from `WM_ENDSESSION`, so the players are closed before that.
use std::{cell::RefCell, sync::mpsc, time::Duration};
use tokio::sync::watch;

/// How long `WM_ENDSESSION` waits for the players. After five seconds Windows calls a program
/// hung.
pub(crate) const CLOSE_GRACE: Duration = Duration::from_secs(1);
const CLOSE_TIMEOUT: Duration = Duration::from_secs(4);

#[derive(Clone, Copy, PartialEq, Eq)]
enum Phase {
    Running,
    /// Windows asked whether the session may end. It ends players in its own order now.
    Asked,
    Ended,
}

thread_local! {
    static SESSION: RefCell<Option<Session>> = const { RefCell::new(None) };
}

struct Session {
    phase: watch::Sender<Phase>,
    /// Disconnected once every `Watch` is gone.
    watched: mpsc::Receiver<()>,
}

/// Held by whatever runs players, until they are gone.
#[derive(Clone)]
pub struct Watch {
    phase: watch::Receiver<Phase>,
    _held: Option<mpsc::Sender<()>>,
}

impl Default for Watch {
    /// A session that never ends.
    fn default() -> Self {
        Self {
            phase: watch::channel(Phase::Running).1,
            _held: None,
        }
    }
}

impl Watch {
    /// Whether players are ending because the session is.
    pub fn ending(&self) -> bool {
        *self.phase.borrow() != Phase::Running
    }

    /// Resolves while the session goes on, also after an end that was called off.
    pub async fn running(&self) {
        let _ = self.phase.clone().wait_for(|p| *p == Phase::Running).await;
    }

    /// Resolves when the players have to go.
    pub async fn ended(&self) {
        let mut phase = self.phase.clone();
        if phase.wait_for(|p| *p == Phase::Ended).await.is_err() {
            std::future::pending::<()>().await;
        }
    }
}

/// Follow the session on this thread, which owns the window procedures.
pub fn follow() -> Watch {
    let (phase, receiver) = watch::channel(Phase::Running);
    let (held, watched) = mpsc::channel();
    SESSION.set(Some(Session { phase, watched }));
    Watch {
        phase: receiver,
        _held: Some(held),
    }
}

/// `WM_QUERYENDSESSION`.
pub fn asked() {
    set(Phase::Asked);
}

/// `WM_ENDSESSION`, when the session goes on after all.
pub fn called_off() {
    set(Phase::Running);
}

/// `WM_ENDSESSION`: returns when the players are gone or have taken too long.
pub fn end() {
    if !set(Phase::Ended) {
        return;
    }
    SESSION.with_borrow(|session| {
        if let Some(session) = session
            && session.watched.recv_timeout(CLOSE_TIMEOUT) == Err(mpsc::RecvTimeoutError::Timeout)
        {
            tracing::warn!("players are still closing at the end of the session");
        }
    });
}

pub fn has_ended() -> bool {
    SESSION.with_borrow(|session| {
        session
            .as_ref()
            .is_some_and(|session| *session.phase.borrow() == Phase::Ended)
    })
}

fn set(phase: Phase) -> bool {
    SESSION.with_borrow(|session| {
        session.as_ref().is_some_and(|session| {
            session.phase.send_if_modified(|current| {
                let changed = *current != phase && *current != Phase::Ended;
                if changed {
                    *current = phase;
                }
                changed
            })
        })
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    // START-14: the end of the session waits for whoever runs players, and for nobody else.
    fn the_end_waits_until_the_players_are_gone() {
        let watch = follow();
        asked();
        assert!(watch.ending());
        called_off();
        assert!(!watch.ending() && !has_ended());

        let (sender, closed) = mpsc::channel();
        let players = std::thread::spawn(move || {
            lively_ipc::runtime().unwrap().block_on(watch.ended());
            std::thread::sleep(Duration::from_millis(100));
            sender.send(()).unwrap();
            drop(watch);
        });
        end();
        assert!(closed.try_recv().is_ok(), "did not wait");
        players.join().unwrap();
        assert!(has_ended());
        // The second window procedure of the core finds everything done.
        end();
        called_off();
        assert!(has_ended());
    }
}
