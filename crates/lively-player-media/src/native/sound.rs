//! The sound of a video, in an engine of its own. It exists only while it can be heard. It joins
//! the picture where that is by then, and is kept in step with it.

use super::engine::{Origin, create};
use super::source::{Endless, SECOND, SOUND, Timeline};
use crate::window::{Event, Queue, SoundAction};
use std::sync::{
    Arc,
    mpsc::{Receiver, Sender, channel},
};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};
use windows::Win32::Media::MediaFoundation::IMFMediaEngineEx;
use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx, CoUninitialize};
use windows::core::Result;

/// How far ahead of the picture the sound is prepared at first.
const LEAD: Duration = Duration::from_millis(400);
/// Nobody notices less than this.
const IN_STEP: Duration = Duration::from_millis(45);
/// The next round of the loop corrects from here on.
const DRIFT: Duration = Duration::from_millis(15);
/// Time from the start of the sound until its clock can be trusted.
const SETTLE: Duration = Duration::from_millis(500);
/// The clocks of the sound card and the computer drift apart by some milliseconds in a minute.
const CHECK: Duration = Duration::from_secs(60);
const ATTEMPTS: u32 = 4;

#[derive(PartialEq)]
enum Stage {
    Loading,
    Ready,
    Playing,
}

struct Sound {
    engine: IMFMediaEngineEx,
    endless: Endless,
    stage: Stage,
    /// Where it starts in the file.
    target: i64,
    speed: f64,
    attempt: u32,
    /// How long sound takes from the command to start until it does.
    delay: Duration,
    /// Its delay is known.
    settled: bool,
}

fn ticks(time: Duration) -> i64 {
    (time.as_nanos() / 100) as i64
}

impl Sound {
    /// `position` is where the picture is now.
    fn new(queue: Queue, generation: u64, start: Start) -> Result<Self> {
        let Start {
            timeline,
            position,
            speed,
            volume,
            attempt,
            delay,
        } = start;
        let lead = (ticks(LEAD * (attempt + 1)) as f64 * speed) as i64;
        let target = position + lead;
        let endless = Endless::new(timeline, SOUND, target)?;
        let engine = match create(
            &Origin::Endless(&endless),
            queue,
            Some(generation),
            None,
            false,
        ) {
            Ok(engine) => engine,
            Err(error) => {
                endless.shutdown();
                return Err(error);
            }
        };
        let sound = Self {
            engine,
            endless,
            stage: Stage::Loading,
            target,
            speed,
            attempt,
            delay,
            settled: false,
        };
        // SAFETY: live engine and scalar values. The guard shuts it down on failure.
        unsafe {
            sound.engine.SetDefaultPlaybackRate(speed)?;
            sound.engine.SetPlaybackRate(speed)?;
        }
        sound.volume(volume)?;
        Ok(sound)
    }

    pub fn volume(&self, volume: i32) -> Result<()> {
        // SAFETY: live engine and scalar value.
        unsafe {
            self.engine
                .SetVolume(f64::from(volume.clamp(0, 100)) / 100.0)
        }
    }

    /// How far the sound is ahead of a position, the short way round the loop.
    fn ahead(&self, sound: i64, picture: i64) -> Result<i64> {
        let period = self.endless.length()?;
        let ahead = (sound - picture).rem_euclid(period);
        Ok(if ahead > period / 2 {
            ahead - period
        } else {
            ahead
        })
    }

    /// The engine has enough to start.
    fn ready(&mut self, picture: i64) -> Result<SoundAction> {
        if self.stage != Stage::Loading {
            return Ok(SoundAction::Nothing);
        }
        let ahead = self.ahead(self.target, picture)? as f64 / self.speed;
        let wait = ahead - ticks(self.delay) as f64;
        if wait < 0.0 && self.attempt < ATTEMPTS {
            return Ok(SoundAction::Again {
                attempt: self.attempt + 1,
                delay: self.delay,
            });
        }
        self.stage = Stage::Ready;
        Ok(SoundAction::Schedule {
            at: Instant::now() + Duration::from_secs_f64(wait.max(0.0) / SECOND as f64),
            delay: None,
        })
    }

    /// The time asked for has come.
    fn tick(&mut self, picture: i64) -> Result<SoundAction> {
        if self.stage == Stage::Ready {
            self.stage = Stage::Playing;
            // SAFETY: live engine.
            unsafe { self.engine.Play()? };
            return Ok(SoundAction::Schedule {
                at: Instant::now() + SETTLE,
                delay: None,
            });
        }
        let ahead = self.offset(picture)?;
        let step = (ticks(IN_STEP) as f64 * self.speed) as i64;
        let late = (-ahead) as f64 / self.speed / SECOND as f64;
        let delay = Duration::from_secs_f64((self.delay.as_secs_f64() + late).clamp(0.0, 1.0));
        if ahead.abs() > step && self.attempt < ATTEMPTS {
            return Ok(SoundAction::Again {
                attempt: self.attempt + 1,
                delay,
            });
        }
        if ahead.abs() > ticks(DRIFT) {
            self.endless.shift(ahead);
        }
        self.attempt = 0;
        // The first look comes right after the start; the later ones see the drift of the clocks.
        let first = !std::mem::replace(&mut self.settled, true);
        Ok(SoundAction::Schedule {
            at: Instant::now() + CHECK,
            delay: first.then_some(delay),
        })
    }

    /// How far the sound is ahead of the picture, in 100 ns.
    pub fn offset(&self, picture: i64) -> Result<i64> {
        // SAFETY: a query on a live engine.
        let sound = self
            .endless
            .local(unsafe { self.engine.GetCurrentTime() })?;
        self.ahead(sound, picture)
    }
}

impl Drop for Sound {
    fn drop(&mut self) {
        // SAFETY: stops the engine and its callbacks.
        unsafe {
            let _ = self.engine.Shutdown();
        }
        self.endless.shutdown();
    }
}

pub(super) struct Start {
    pub timeline: Arc<Timeline>,
    pub position: i64,
    pub speed: f64,
    pub volume: i32,
    pub attempt: u32,
    pub delay: Duration,
}

enum Work {
    Start(Start),
    Stop,
    Volume(i32),
    Sync {
        picture: i64,
        ready: bool,
    },
    Offset {
        picture: i64,
        reply: Sender<Option<i64>>,
    },
}

/// Keeps Media Foundation audio setup, position checks and shutdown off the window thread.
pub(super) struct Worker {
    work: Option<Sender<(u64, Work)>>,
    thread: Option<JoinHandle<()>>,
    generation: u64,
    active: bool,
}

impl Worker {
    pub fn new(queue: Queue) -> Self {
        let (work, receiver) = channel();
        Self {
            work: Some(work),
            thread: Some(std::thread::spawn(move || serve(queue, receiver))),
            generation: 0,
            active: false,
        }
    }

    fn send(&self, work: Work) {
        if let Some(sender) = &self.work {
            let _ = sender.send((self.generation, work));
        }
    }

    pub fn active(&self) -> bool {
        self.active
    }

    pub fn current(&self, generation: u64) -> bool {
        self.active && self.generation == generation
    }

    pub fn start(&mut self, start: Start) {
        self.generation += 1;
        self.active = true;
        self.send(Work::Start(start));
    }

    pub fn stop(&mut self) {
        if self.active {
            self.active = false;
            self.send(Work::Stop);
        }
    }

    pub fn volume(&self, volume: i32) {
        self.send(Work::Volume(volume));
    }

    pub fn sync(&self, picture: i64, ready: bool) {
        self.send(Work::Sync { picture, ready });
    }

    /// Used only for the diagnostic at player shutdown.
    pub fn offset(&self, picture: i64) -> Option<i64> {
        let (reply, answer) = channel();
        self.send(Work::Offset { picture, reply });
        answer.recv().ok().flatten()
    }
}

impl Drop for Worker {
    fn drop(&mut self) {
        self.work.take();
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

fn serve(queue: Queue, work: Receiver<(u64, Work)>) {
    // SAFETY: the audio engine is created and destroyed in this apartment.
    let apartment = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.ok();
    let mut sound: Option<Sound> = None;
    while let Ok((generation, work)) = work.recv() {
        let next = match work {
            Work::Start(start) => {
                drop(sound.take());
                apartment
                    .clone()
                    .and_then(|()| Sound::new(queue.clone(), generation, start))
                    .map(|new| {
                        sound = Some(new);
                        SoundAction::Nothing
                    })
            }
            Work::Stop => {
                drop(sound.take());
                continue;
            }
            Work::Volume(volume) => sound.as_mut().map_or(Ok(SoundAction::Nothing), |sound| {
                sound.volume(volume).map(|()| SoundAction::Nothing)
            }),
            Work::Sync { picture, ready } => {
                sound.as_mut().map_or(Ok(SoundAction::Nothing), |sound| {
                    if ready {
                        sound.ready(picture)
                    } else {
                        sound.tick(picture)
                    }
                })
            }
            Work::Offset { picture, reply } => {
                let _ = reply.send(sound.as_ref().and_then(|sound| sound.offset(picture).ok()));
                continue;
            }
        };
        if !matches!(next, Ok(SoundAction::Nothing)) {
            queue.push(Event::SoundProgress {
                generation,
                next: next.map_err(|error| error.code().0),
            });
        }
    }
    drop(sound);
    if apartment.is_ok() {
        // SAFETY: balances this worker's successful initialization.
        unsafe { CoUninitialize() };
    }
}
