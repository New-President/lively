//! The sound of a video, in an engine of its own. It exists only while it can be heard. It joins
//! the picture where that is by then, and is kept in step with it.

use super::engine::{Origin, create};
use super::source::{Endless, SECOND, SOUND, Timeline};
use super::ticker::Ticker;
use crate::window::Queue;
use std::sync::Arc;
use std::time::{Duration, Instant};
use windows::Win32::Media::MediaFoundation::IMFMediaEngineEx;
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

pub struct Sound {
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

/// What the player has to do after an event.
pub enum Next {
    Nothing,
    /// It is in step. This is its delay, for the next start.
    Settled(Duration),
    /// Prepare the sound again, further ahead or with a better estimate of its delay.
    Again {
        attempt: u32,
        delay: Duration,
    },
}

fn ticks(time: Duration) -> i64 {
    (time.as_nanos() / 100) as i64
}

impl Sound {
    /// `position` is where the picture is now.
    pub fn new(
        queue: Queue,
        timeline: &Arc<Timeline>,
        position: i64,
        speed: f64,
        volume: i32,
        attempt: u32,
        delay: Duration,
    ) -> Result<Self> {
        let lead = (ticks(LEAD * (attempt + 1)) as f64 * speed) as i64;
        let target = (position + lead).rem_euclid(timeline.period()?);
        let endless = Endless::new(timeline.clone(), SOUND, target)?;
        let engine = create(&Origin::Endless(&endless), queue, true, None, false)?;
        // SAFETY: live engine and scalar values.
        unsafe {
            engine.SetDefaultPlaybackRate(speed)?;
            engine.SetPlaybackRate(speed)?;
        }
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
    pub fn ready(&mut self, picture: i64, ticker: &mut Ticker) -> Result<Next> {
        if self.stage != Stage::Loading {
            return Ok(Next::Nothing);
        }
        let ahead = self.ahead(self.target, picture)? as f64 / self.speed;
        let wait = ahead - ticks(self.delay) as f64;
        if wait < 0.0 && self.attempt < ATTEMPTS {
            return Ok(Next::Again {
                attempt: self.attempt + 1,
                delay: self.delay,
            });
        }
        self.stage = Stage::Ready;
        ticker.at(Instant::now() + Duration::from_secs_f64(wait.max(0.0) / SECOND as f64));
        Ok(Next::Nothing)
    }

    /// The time asked for has come.
    pub fn tick(&mut self, picture: i64, ticker: &mut Ticker) -> Result<Next> {
        if self.stage == Stage::Ready {
            self.stage = Stage::Playing;
            ticker.at(Instant::now() + SETTLE);
            // SAFETY: live engine.
            unsafe { self.engine.Play()? };
            return Ok(Next::Nothing);
        }
        let ahead = self.offset(picture)?;
        let step = (ticks(IN_STEP) as f64 * self.speed) as i64;
        let late = (-ahead) as f64 / self.speed / SECOND as f64;
        let delay = Duration::from_secs_f64((self.delay.as_secs_f64() + late).clamp(0.0, 1.0));
        if ahead.abs() > step && self.attempt < ATTEMPTS {
            return Ok(Next::Again {
                attempt: self.attempt + 1,
                delay,
            });
        }
        if ahead.abs() > ticks(DRIFT) {
            self.endless.shift(ahead);
        }
        self.attempt = 0;
        ticker.at(Instant::now() + CHECK);
        // The first look comes right after the start; the later ones see the drift of the clocks.
        let first = !std::mem::replace(&mut self.settled, true);
        Ok(if first {
            Next::Settled(delay)
        } else {
            Next::Nothing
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
