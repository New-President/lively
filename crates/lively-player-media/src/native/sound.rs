//! The sound of a video. Its thread and its stream exist only while it can be heard. Two seconds
//! are given to Windows in advance, so the thread wakes about once a second. The sound joins the
//! picture where that is by then, and is kept in step with it.

use super::clock::{Clock, Handle, SharedClock, wait};
use super::media::{SECOND, Samples, Timeline};
use super::stretch::Stretch;
use std::sync::Arc;
use std::sync::mpsc::{Receiver, Sender, TryRecvError, channel, sync_channel};
use std::time::Duration;
use windows::Win32::Foundation::E_POINTER;
use windows::Win32::Media::Audio::*;
use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx, CoUninitialize};
use windows::core::{IUnknown, Interface, Ref, Result, w};
use windows_core::implement;

/// How much is given to Windows at most, in 100 ns, and how long the thread sleeps meanwhile.
const BUFFER: i64 = 2 * SECOND;
const SLEEP: Duration = Duration::from_secs(1);
/// Time to prepare the start. It doubles if that was not enough.
const LEAD: i64 = SECOND / 20;
/// Nobody notices less than this.
const IN_STEP: i64 = SECOND * 45 / 1000;
/// The next round of the loop corrects from here on.
const DRIFT: i64 = SECOND * 15 / 1000;
/// Without a device that works, such as after the last one was unplugged.
const RETRY: Duration = Duration::from_secs(5);

enum Command {
    Volume(i32),
    Pause(bool),
    /// How far the sound is ahead of the picture, for the log.
    Ahead(Sender<Option<i64>>),
}

/// Ends its thread when it is dropped.
pub struct Sound {
    commands: Option<Sender<Command>>,
    wake: Arc<Handle>,
}

impl Sound {
    /// With a `delay` it comes later than the picture, in 100 ns.
    pub fn new(
        timeline: Arc<Timeline>,
        clock: SharedClock,
        volume: i32,
        delay: i64,
    ) -> Result<Self> {
        let (commands, receiver) = channel();
        let wake = Arc::new(Handle::event()?);
        let mut player = Player {
            timeline,
            clock,
            commands: receiver,
            wake: wake.clone(),
            volume,
            delay,
            paused: false,
        };
        std::thread::Builder::new()
            .name("sound".into())
            .spawn(move || {
                // SAFETY: balanced below; everything made on this thread is dropped before.
                let apartment = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.is_ok();
                player.run();
                if apartment {
                    // SAFETY: balances the successful initialisation.
                    unsafe { CoUninitialize() };
                }
            })
            .map_err(|_| E_POINTER)?;
        Ok(Self {
            commands: Some(commands),
            wake,
        })
    }

    fn send(&self, command: Command) {
        if let Some(commands) = &self.commands {
            let _ = commands.send(command);
            self.wake.set();
        }
    }

    pub fn volume(&self, volume: i32) {
        self.send(Command::Volume(volume));
    }

    pub fn pause(&self, paused: bool) {
        self.send(Command::Pause(paused));
    }

    pub fn ahead(&self) -> Option<i64> {
        let (reply, answer) = channel();
        self.send(Command::Ahead(reply));
        answer.recv().ok().flatten()
    }
}

impl Drop for Sound {
    fn drop(&mut self) {
        self.commands = None;
        self.wake.set();
    }
}

/// The gain mpv gives to a volume from 0 to 100.
fn gain(volume: i32) -> f32 {
    (volume.clamp(0, 100) as f32 / 100.0).powi(3)
}

struct Player {
    timeline: Arc<Timeline>,
    clock: SharedClock,
    commands: Receiver<Command>,
    wake: Arc<Handle>,
    volume: i32,
    delay: i64,
    paused: bool,
}

impl Player {
    /// The time that should be heard.
    fn clock(&self) -> Clock {
        let mut clock = self.clock.get();
        clock.time -= self.delay;
        clock
    }

    fn run(&mut self) {
        loop {
            let Ok(source) = self.timeline.sound() else {
                return;
            };
            if self.play(source).is_ok() {
                return;
            }
            // A device can come back.
            wait(&[&self.wake], Some(RETRY));
            if !self.listen(None) {
                return;
            }
        }
    }

    /// Take the commands. Returns false if the sound is no longer wanted.
    fn listen(&mut self, stream: Option<&Stream>) -> bool {
        loop {
            match self.commands.try_recv() {
                Ok(Command::Volume(volume)) => {
                    self.volume = volume;
                    if let Some(stream) = stream {
                        let _ = stream.set_volume(volume);
                    }
                }
                Ok(Command::Pause(paused)) => self.paused = paused,
                Ok(Command::Ahead(reply)) => {
                    let clock = self.clock();
                    let _ = reply.send(stream.and_then(|stream| stream.ahead(clock).ok()));
                }
                Err(TryRecvError::Empty) => return true,
                Err(TryRecvError::Disconnected) => return false,
            }
        }
    }

    fn play(&mut self, source: Box<dyn Samples>) -> Result<()> {
        let speed = self.clock().speed;
        let mut stream = Stream::new(Feed::new(source, self.timeline.clone()), speed)?;
        stream.set_volume(self.volume)?;
        let mut lead = LEAD;
        loop {
            let from = self.clock().now() + ((lead + stream.latency) as f64 * speed) as i64;
            stream.go(from)?;
            stream.fill()?;
            let early = from - self.clock().now();
            let left = (early as f64 / speed) as i64 - stream.latency;
            if left >= 0 {
                std::thread::sleep(Duration::from_nanos(left as u64 * 100));
                break;
            }
            lead *= 2;
            // SAFETY: a live client that has not started.
            unsafe { stream.client.Reset()? };
        }
        stream.start(true)?;
        let mut runs = true;
        loop {
            wait(&[&self.wake], runs.then_some(SLEEP));
            if !self.listen(Some(&stream)) {
                return Ok(());
            }
            if runs == self.paused {
                runs = !runs;
                stream.start(runs)?;
            }
            if runs {
                stream.fill()?;
                stream.keep_step(self.clock())?;
            }
        }
    }
}

/// Waits for the device. Windows moves the stream along when another device becomes the usual one.
#[implement(IActivateAudioInterfaceCompletionHandler)]
struct Activated(std::sync::mpsc::SyncSender<()>);

impl IActivateAudioInterfaceCompletionHandler_Impl for Activated_Impl {
    fn ActivateCompleted(&self, _: Ref<IActivateAudioInterfaceAsyncOperation>) -> Result<()> {
        let _ = self.0.send(());
        Ok(())
    }
}

fn client() -> Result<IAudioClient> {
    let (sender, done) = sync_channel(1);
    let handler: IActivateAudioInterfaceCompletionHandler = Activated(sender).into();
    // SAFETY: the name lives through the call, and the outputs are writable.
    unsafe {
        // `DEVINTERFACE_AUDIO_RENDER`: whatever device is the usual one.
        let name = w!("{E6327CAD-DCEC-4949-AE8A-991E976A79D2}");
        let operation = ActivateAudioInterfaceAsync(name, &IAudioClient::IID, None, &handler)?;
        done.recv().map_err(|_| E_POINTER)?;
        let (mut result, mut found): (_, Option<IUnknown>) = Default::default();
        operation.GetActivateResult(&mut result, &mut found)?;
        result.ok()?;
        found.ok_or(E_POINTER)?.cast()
    }
}

struct Stream {
    client: IAudioClient,
    render: IAudioRenderClient,
    volume: IAudioStreamVolume,
    position: IAudioClock,
    size: u32,
    /// Time from the start until the first sample is heard.
    latency: i64,
    feed: Feed,
    stretch: Option<Stretch>,
    speed: f64,
    /// Samples given to Windows, for each channel.
    written: u64,
    /// Samples up to this one were given before the last correction.
    corrected: u64,
    ready: Vec<f32>,
}

impl Drop for Stream {
    fn drop(&mut self) {
        // SAFETY: a live client.
        unsafe {
            let _ = self.client.Stop();
        }
    }
}

impl Stream {
    fn new(feed: Feed, speed: f64) -> Result<Self> {
        let client = client()?;
        let frame = feed.channels as u16 * 4;
        let format = WAVEFORMATEX {
            wFormatTag: 3, // WAVE_FORMAT_IEEE_FLOAT
            nChannels: feed.channels as u16,
            nSamplesPerSec: feed.rate,
            nAvgBytesPerSec: feed.rate * u32::from(frame),
            nBlockAlign: frame,
            wBitsPerSample: 32,
            cbSize: 0,
        };
        // SAFETY: the format lives through the call.
        unsafe {
            client.Initialize(
                AUDCLNT_SHAREMODE_SHARED,
                AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM | AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY,
                BUFFER,
                0,
                &format,
                None,
            )?;
            Ok(Self {
                render: client.GetService()?,
                volume: client.GetService()?,
                position: client.GetService()?,
                size: client.GetBufferSize()?,
                latency: client.GetStreamLatency()?,
                stretch: (speed != 1.0).then(|| Stretch::new(feed.rate, feed.channels, speed)),
                client,
                feed,
                speed,
                written: 0,
                corrected: 0,
                ready: Vec::new(),
            })
        }
    }

    fn set_volume(&self, volume: i32) -> Result<()> {
        // SAFETY: as many values as the stream has channels.
        unsafe {
            self.volume
                .SetAllVolumes(&vec![gain(volume); self.feed.channels])
        }
    }

    fn start(&self, runs: bool) -> Result<()> {
        // SAFETY: a live client.
        unsafe {
            if runs {
                self.client.Start()
            } else {
                self.client.Stop()
            }
        }
    }

    /// Begin at a time of the endless line.
    fn go(&mut self, time: i64) -> Result<()> {
        (self.written, self.corrected) = (0, 0);
        self.ready.clear();
        if let Some(stretch) = &mut self.stretch {
            stretch.clear();
        }
        self.feed.go(time)
    }

    /// Give Windows as much as it takes.
    fn fill(&mut self) -> Result<()> {
        let channels = self.feed.channels;
        // SAFETY: the buffer has room for the samples that were asked for.
        unsafe {
            let free = (self.size - self.client.GetCurrentPadding()?) as usize;
            if free == 0 {
                return Ok(());
            }
            while self.ready.len() < free * channels {
                match &mut self.stretch {
                    None => {
                        let missing = free - self.ready.len() / channels;
                        self.feed.read(missing, &mut self.ready)?;
                    }
                    Some(stretch) => {
                        let count = self.feed.rate as usize / 10;
                        self.feed.read(count, stretch.input())?;
                        stretch.output(&mut self.ready);
                    }
                }
            }
            let target = self.render.GetBuffer(free as u32)?.cast::<f32>();
            std::ptr::copy_nonoverlapping(self.ready.as_ptr(), target, free * channels);
            self.render.ReleaseBuffer(free as u32, 0)?;
            self.ready.drain(..free * channels);
            self.written += free as u64;
        }
        Ok(())
    }

    /// How far what is heard is ahead of the picture.
    fn ahead(&self, clock: Clock) -> Result<i64> {
        let (mut position, mut at) = (0, 0);
        // SAFETY: writable outputs.
        let played = unsafe {
            self.position.GetPosition(&mut position, Some(&mut at))?;
            position as f64 / self.position.GetFrequency()? as f64
        };
        let rate = f64::from(self.feed.rate);
        let waiting = self.written as f64 / rate - played
            + (self.ready.len() / self.feed.channels) as f64 / rate;
        let inside = self.stretch.as_ref().map_or(0.0, Stretch::waiting) / rate;
        let heard = self.feed.time() - ((waiting * self.speed + inside) * SECOND as f64) as i64;
        Ok(heard - clock.at(at as i64))
    }

    fn keep_step(&mut self, clock: Clock) -> Result<()> {
        // What was given before a correction must be heard first.
        let mut position = 0;
        // SAFETY: a writable output.
        let played = unsafe {
            self.position.GetPosition(&mut position, None)?;
            position as f64 / self.position.GetFrequency()? as f64 * f64::from(self.feed.rate)
        };
        if clock.stands() || played <= self.corrected as f64 {
            return Ok(());
        }
        let ahead = self.ahead(clock)?;
        self.feed.shift = if ahead.abs() > DRIFT { ahead } else { 0 };
        if ahead.abs() > (IN_STEP as f64 * self.speed) as i64 {
            self.feed.correct();
            self.corrected = self.written;
        }
        if std::mem::take(&mut self.feed.shifted) {
            self.corrected = self.written;
        }
        Ok(())
    }
}

/// The samples of the endless line, with silence where the file has none.
struct Feed {
    source: Box<dyn Samples>,
    timeline: Arc<Timeline>,
    rate: u32,
    channels: usize,
    /// Start of the round on the endless line.
    base: i64,
    /// The next sample of the round.
    at: i64,
    /// What was decoded, and the place of its first sample in the round.
    piece: Vec<f32>,
    start: i64,
    ended: bool,
    /// How far the sound is ahead, to be corrected at the end of the round.
    shift: i64,
    shifted: bool,
}

impl Feed {
    fn new(source: Box<dyn Samples>, timeline: Arc<Timeline>) -> Self {
        let (rate, channels) = source.format();
        Self {
            source,
            timeline,
            rate,
            channels,
            base: 0,
            at: 0,
            piece: Vec::new(),
            start: 0,
            ended: false,
            shift: 0,
            shifted: false,
        }
    }

    fn samples(&self, time: i64) -> i64 {
        (i128::from(time) * i128::from(self.rate) / i128::from(SECOND)) as i64
    }

    /// The time of the next sample on the endless line.
    fn time(&self) -> i64 {
        self.base + self.at * SECOND / i64::from(self.rate)
    }

    fn go(&mut self, time: i64) -> Result<()> {
        // Only a place that can lie in a later round needs the length of a round.
        let long = self.timeline.duration();
        let local = if time < long - SECOND {
            time.max(0)
        } else {
            time.rem_euclid(self.timeline.period()?)
        };
        self.base = time - local;
        self.at = self.samples(local);
        self.piece.clear();
        self.ended = false;
        // Decoders need some samples before the first right one.
        let origin = self.timeline.origin();
        self.source.seek((local + origin - SECOND / 10).max(0))
    }

    /// Skip or repeat as much as the sound is late or early.
    fn correct(&mut self) {
        let shift = std::mem::take(&mut self.shift);
        self.base -= shift;
        self.at += self.samples(-shift);
        self.base += shift;
        self.shifted = true;
    }

    fn read(&mut self, mut frames: usize, out: &mut Vec<f32>) -> Result<()> {
        let duration = self.samples(self.timeline.duration());
        while frames > 0 {
            let mut count = frames;
            // The length of the round matters only near its end.
            if self.ended || self.at + i64::from(self.rate) > duration {
                let period = self.samples(self.timeline.period()?);
                if self.at >= period {
                    self.base += self.timeline.period()?;
                    self.at = 0;
                    self.piece.clear();
                    self.ended = false;
                    self.source.seek(0)?;
                    if self.shift != 0 {
                        self.correct();
                    }
                    continue;
                }
                count = count.min((period - self.at) as usize);
            }
            if self.at < 0 {
                count = count.min(-self.at as usize);
                self.silence(count, out);
                frames -= count;
                continue;
            }
            if self.piece.is_empty() && !self.ended {
                match self.source.read(&mut self.piece)? {
                    Some(start) => {
                        self.start = self.samples(start - self.timeline.origin());
                        // Times in files are rounded.
                        if (self.start - self.at).abs() < i64::from(self.rate) / 500 {
                            self.start = self.at;
                        }
                    }
                    None => self.ended = true,
                }
                continue;
            }
            let held = (self.piece.len() / self.channels) as i64;
            let inside = self.at - self.start;
            if self.ended {
                self.silence(count, out);
            } else if inside < 0 {
                count = count.min(-inside as usize);
                self.silence(count, out);
            } else if inside >= held {
                self.piece.clear();
                continue;
            } else {
                count = count.min((held - inside) as usize);
                let from = inside as usize * self.channels;
                out.extend_from_slice(&self.piece[from..from + count * self.channels]);
                self.at += count as i64;
            }
            frames -= count;
        }
        Ok(())
    }

    fn silence(&mut self, count: usize, out: &mut Vec<f32>) {
        out.resize(out.len() + count * self.channels, 0.0);
        self.at += count as i64;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::native::media::{Media, Pictures, Stream as Kind};
    use windows::Win32::Graphics::Direct3D11::ID3D11Device;

    /// Counts up from 0 at 1000 samples a second, in pieces of 7, for a given time.
    struct Count {
        length: usize,
        at: usize,
    }
    impl Samples for Count {
        fn format(&self) -> (u32, usize) {
            (1000, 1)
        }
        fn read(&mut self, out: &mut Vec<f32>) -> Result<Option<i64>> {
            if self.at >= self.length {
                return Ok(None);
            }
            let start = self.at;
            self.at = (start + 7).min(self.length);
            out.extend((start..self.at).map(|v| v as f32));
            Ok(Some(start as i64 * SECOND / 1000))
        }
        fn seek(&mut self, time: i64) -> Result<()> {
            self.at = (time * 1000 / SECOND) as usize / 7 * 7;
            Ok(())
        }
    }

    struct File(Kind);
    impl Media for File {
        fn kind(&self) -> &Kind {
            &self.0
        }
        fn pictures(&self) -> Result<Box<dyn Pictures>> {
            unreachable!()
        }
        fn sound(&self) -> Result<Box<dyn Samples>> {
            unreachable!()
        }
        fn device(&self, _: Option<&ID3D11Device>) -> Result<()> {
            unreachable!()
        }
    }

    /// A file with 2 s of picture and this much sound.
    fn feed(sound: usize) -> Feed {
        let kind = Kind {
            duration: 2 * SECOND,
            ..Kind::default()
        };
        let timeline = Timeline::new(Box::new(File(kind)));
        timeline.started(0);
        timeline.reached(2 * SECOND);
        timeline.ended();
        let count = Count {
            length: sound,
            at: 0,
        };
        Feed::new(Box::new(count), timeline)
    }

    fn read(feed: &mut Feed, frames: usize) -> Vec<i64> {
        let mut out = Vec::new();
        feed.read(frames, &mut out).unwrap();
        out.iter().map(|v| *v as i64).collect()
    }

    #[test]
    fn the_sound_goes_round_with_the_picture() {
        // Shorter than the picture: silence until the next round. Longer: cut.
        for (length, before) in [(1500, 0), (2100, 1999)] {
            let mut feed = feed(length);
            feed.go(SECOND / 2 + 3 * SECOND / 1000).unwrap();
            let heard = read(&mut feed, 4000);
            assert_eq!(heard[..3], [503, 504, 505]);
            assert_eq!(heard[1495 + 1..1500], [before, 0, 1, 2][..4], "{length}");
            assert_eq!(heard[3497], 0);
            assert_eq!(heard[3498], 1);
            assert_eq!(feed.time(), 4 * SECOND + 503 * SECOND / 1000);
        }
    }

    #[test]
    fn a_correction_waits_for_the_next_round() {
        let mut feed = feed(2000);
        feed.go(SECOND * 19 / 10).unwrap();
        // 20 ms ahead: the next round begins with as much silence.
        feed.shift = SECOND / 50;
        let heard = read(&mut feed, 200);
        assert_eq!(heard[99], 1999);
        assert_eq!(heard[100..121], [0; 21]);
        assert_eq!(heard[121], 1);
        assert!(feed.shifted);
        // 20 ms late: it leaves as much out.
        feed.go(SECOND * 19 / 10).unwrap();
        feed.shift = -SECOND / 50;
        assert_eq!(read(&mut feed, 102)[99..], [1999, 20, 21]);
    }
}
