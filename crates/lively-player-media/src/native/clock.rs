//! The time the picture is at, and what threads sleep on.

use super::media::SECOND;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use windows::Win32::Foundation::{CloseHandle, HANDLE, WAIT_OBJECT_0, WAIT_TIMEOUT};
use windows::Win32::Graphics::Direct3D11::ID3D11Device;
use windows::Win32::Graphics::Dxgi::IDXGIDevice2;
use windows::Win32::System::Performance::{QueryPerformanceCounter, QueryPerformanceFrequency};
use windows::Win32::System::Threading::*;
use windows::Win32::UI::WindowsAndMessaging::{
    MWMO_INPUTAVAILABLE, MsgWaitForMultipleObjectsEx, QS_ALLINPUT,
};
use windows::core::{Interface, PCWSTR, Result};

/// Now, in 100 ns as Windows' sound streams report it.
fn now() -> i64 {
    let (mut count, mut frequency) = (0, 0);
    // SAFETY: writable outputs. Neither call can fail on a supported Windows.
    unsafe {
        let _ = QueryPerformanceCounter(&mut count);
        let _ = QueryPerformanceFrequency(&mut frequency);
    }
    (i128::from(count) * i128::from(SECOND) / i128::from(frequency.max(1))) as i64
}

/// Time on a line that never ends: a file that starts over goes on with its next round.
#[derive(Debug, Clone, Copy)]
pub struct Clock {
    pub time: i64,
    /// When it was `time`, or nothing while it stands.
    since: Option<i64>,
    /// The first picture has been shown, so the clock may run.
    pub started: bool,
    paused: bool,
    pub speed: f64,
}

impl Clock {
    pub fn now(&self) -> i64 {
        self.at(now())
    }

    /// The time at a moment of the computer's counter.
    pub fn at(&self, moment: i64) -> i64 {
        let passed = |since| ((moment - since) as f64 * self.speed) as i64;
        self.time + self.since.map_or(0, passed)
    }

    /// How far it goes in a time.
    pub fn length(&self, passed: Duration) -> i64 {
        (passed.as_secs_f64() * SECOND as f64 * self.speed) as i64
    }

    pub fn stands(&self) -> bool {
        self.since.is_none()
    }
}

#[derive(Clone)]
pub struct SharedClock(Arc<Mutex<Clock>>);

impl SharedClock {
    /// Stands at 0.
    pub fn new() -> Self {
        Self(Arc::new(Mutex::new(Clock {
            time: 0,
            since: None,
            started: false,
            paused: false,
            speed: 1.0,
        })))
    }

    pub fn get(&self) -> Clock {
        *self.0.lock().unwrap()
    }

    /// A picture of this time is on the screen.
    pub fn set(&self, time: i64) {
        let mut clock = self.0.lock().unwrap();
        clock.time = time;
        clock.started = true;
        clock.since = (!clock.paused).then(now);
    }

    pub fn pause(&self, paused: bool) {
        let mut clock = self.0.lock().unwrap();
        clock.time = clock.now();
        clock.paused = paused;
        clock.since = (clock.started && !paused).then(now);
    }

    /// Bringing the picture took this long, and the time goes on as if it had not.
    pub fn catch_up(&self, passed: Duration) {
        let mut clock = self.0.lock().unwrap();
        if clock.since.is_some() {
            clock.time += clock.length(passed);
        }
    }

    pub fn speed(&self, speed: f64) {
        let mut clock = self.0.lock().unwrap();
        clock.time = clock.now();
        clock.since = clock.since.map(|_| now());
        clock.speed = speed;
    }
}

/// Have this thread run before most others when all processors are busy. It works for a few
/// thousandths of a second at a time, but late pictures are easy to see.
pub fn hurry() {
    // SAFETY: changes this thread only; if it fails, nothing is lost.
    unsafe {
        let _ = SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_ABOVE_NORMAL);
    }
}

/// An event or a timer.
pub struct Handle(HANDLE);
// SAFETY: these objects are made for use from any thread.
unsafe impl Send for Handle {}
// SAFETY: as above.
unsafe impl Sync for Handle {}

impl Drop for Handle {
    fn drop(&mut self) {
        // SAFETY: owned by this value.
        unsafe {
            let _ = CloseHandle(self.0);
        }
    }
}

impl Handle {
    /// Wakes one thread each time it is set.
    pub fn event() -> Result<Self> {
        // SAFETY: plain object creation.
        Ok(Self(unsafe { CreateEventW(None, false, false, None)? }))
    }

    pub fn set(&self) {
        // SAFETY: a live event.
        unsafe {
            let _ = SetEvent(self.0);
        }
    }

    /// Set it when a graphics card has done all it has been told until now.
    pub fn set_by(&self, device: &ID3D11Device) -> Result<()> {
        // SAFETY: a live event, which the system keeps for itself as long as it needs it.
        unsafe { device.cast::<IDXGIDevice2>()?.EnqueueSetEvent(self.0) }
    }

    /// Precise to half a millisecond, without making the whole computer tick faster.
    pub fn timer() -> Result<Self> {
        // SAFETY: plain object creation. The first flag needs Windows 10 1803.
        unsafe {
            let create =
                |flags| CreateWaitableTimerExW(None, PCWSTR::null(), flags, TIMER_ALL_ACCESS.0);
            Ok(Self(
                create(CREATE_WAITABLE_TIMER_HIGH_RESOLUTION).or_else(|_| create(0))?,
            ))
        }
    }

    /// Sleep until this is set or the thread's window has a message. Returns true if it was set.
    pub fn wait_or_message(&self) -> bool {
        // SAFETY: a live handle.
        unsafe {
            MsgWaitForMultipleObjectsEx(Some(&[self.0]), INFINITE, QS_ALLINPUT, MWMO_INPUTAVAILABLE)
                == WAIT_OBJECT_0
        }
    }

    /// Wake after this time, in 100 ns.
    pub fn after(&self, time: i64) {
        // SAFETY: a live timer; the time lives through the call.
        unsafe {
            let _ = SetWaitableTimer(self.0, &-time.max(1), 0, None, None, false);
        }
    }
}

/// Sleep until one of the handles is set. Returns false if the time was over first.
pub fn wait(handles: &[&Handle], limit: Option<Duration>) -> bool {
    let handles: Vec<_> = handles.iter().map(|handle| handle.0).collect();
    let limit = limit.map_or(INFINITE, |limit| limit.as_millis() as u32);
    // SAFETY: live handles.
    unsafe { WaitForMultipleObjects(&handles, false, limit) != WAIT_TIMEOUT }
}
