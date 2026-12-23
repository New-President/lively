//! Wakes the player at a given time.

use crate::window::{Event, Queue};
use std::sync::mpsc::{RecvTimeoutError, Sender, channel};
use std::time::{Duration, Instant};

/// A sleeping thread keeps time much better than a wait with a time limit.
const PRECISE: Duration = Duration::from_millis(20);

/// Sends `Event::Tick` at a given time.
pub struct Ticker {
    sender: Sender<(Instant, u64)>,
    number: u64,
}

impl Ticker {
    pub fn new(queue: Queue) -> Self {
        let (sender, receiver) = channel::<(Instant, u64)>();
        std::thread::spawn(move || {
            let mut next = receiver.recv().ok();
            while let Some((due, number)) = next {
                let left = due.saturating_duration_since(Instant::now());
                match receiver.recv_timeout(left.saturating_sub(PRECISE)) {
                    Ok(newer) => {
                        next = Some(newer);
                        continue;
                    }
                    Err(RecvTimeoutError::Disconnected) => return,
                    Err(RecvTimeoutError::Timeout) => {}
                }
                std::thread::sleep(due.saturating_duration_since(Instant::now()));
                queue.push(Event::Tick(number));
                next = receiver.recv().ok();
            }
        });
        Self { sender, number: 0 }
    }

    /// Ask for a tick; an earlier request no longer counts.
    pub fn at(&mut self, due: Instant) {
        self.number += 1;
        let _ = self.sender.send((due, self.number));
    }

    pub fn cancel(&mut self) {
        self.number += 1;
    }

    pub fn is_current(&self, number: u64) -> bool {
        self.number == number
    }
}
