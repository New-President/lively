//! Plays the picture of a video. One thread decodes a picture, sleeps until it is due and draws it
//! in the size of the window, so between two pictures nothing runs and the desktop compositor only
//! has to copy it.

use super::clock::{self, Handle, SharedClock, wait};
use super::colour::Colour;
use super::device;
use super::filter::{Detail, Filter, Output, describe, read};
use super::foreign::Foreign;
use super::media::{Media, Picture, Pictures, Pixels, SECOND, Stream, Timeline};
use super::preview::{self, Decoded};
use super::view::{Placed, View};
use super::windows::Native;
use crate::picture::Bitmap;
use crate::window::{Event, Queue, VideoEvent, give_back_memory};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::mpsc::{Receiver, Sender, TryRecvError, channel};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use windows::Win32::Foundation::{E_ABORT, E_POINTER};
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Graphics::Dxgi::Common::*;
use windows::Win32::Graphics::Dxgi::*;
use windows::core::{HRESULT, Interface, Result};

/// A picture this late means that the PC slept or stood still, so the clock starts again.
const LOST: i64 = SECOND / 2;
/// After a pause of this length the graphics card and everything on it are given back.
const REST: Duration = Duration::from_secs(10);
/// After as many pictures everything has loaded that is only needed to start.
const STEADY: u32 = 100;
/// No card needs this long for a picture, but nothing may wait for ever.
const DRAWN: Duration = Duration::from_secs(1);
/// The video has subtitles, which are left to mpv.
pub const SUBTITLES: HRESULT = HRESULT(0xA004_0001_u32 as i32);

/// What can load while the window is made.
pub struct Early {
    /// The file, opened by FFmpeg for its first picture.
    file: Receiver<Result<Foreign>>,
    card: Receiver<Result<ID3D11Device>>,
    /// Set when the card is there.
    wake: Arc<Handle>,
}

impl Early {
    pub fn load(path: &str) -> Result<Self> {
        let path = path.to_owned();
        let (opened, file) = channel();
        let (sender, card) = channel();
        let wake = Arc::new(Handle::event()?);
        let set = wake.clone();
        std::thread::spawn(move || {
            // One after the other: Windows loads one library at a time, and the first picture
            // only needs FFmpeg's.
            let _ = opened.send(Foreign::open(&path, None));
            let _ = sender.send(device(true));
            set.set();
        });
        Ok(Self { file, card, wake })
    }
}

/// What to open, and how.
pub struct Source<'a> {
    pub path: &'a str,
    /// The graphics card may decode.
    pub hardware: bool,
    /// Refuse a video with subtitles.
    pub subtitles_by_mpv: bool,
}

/// One output window's size, HDR target, and whether it is actively presenting.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Target {
    pub window: (i32, i32),
    pub output: Output,
    pub active: bool,
}

/// What the pictures look like, and where they are in each output window.
#[derive(Debug, Clone, PartialEq)]
pub struct Look {
    pub colour: Colour,
    pub detail: Detail,
    pub view: View,
    pub targets: Vec<Target>,
}

enum Command {
    /// The clock has changed.
    Wake,
    Seek {
        share: f64,
        relative: bool,
    },
    /// Go on where another copy is that was not paused for this long.
    Follow(Duration),
    Look(Look),
    Screenshot(Sender<Result<Bitmap>>),
}

/// What the window's thread has to know of the picture.
#[derive(Clone)]
pub struct Shown {
    pub timeline: Arc<Timeline>,
    /// One entry per output window; `None` while the video rests.
    pub chains: Vec<Option<IDXGISwapChain1>>,
}
// SAFETY: a swap chain can be shown from any thread; its device is protected.
unsafe impl Send for Shown {}

/// Ends its thread when it is dropped.
pub struct Video {
    commands: Option<Sender<Command>>,
    wake: Arc<Handle>,
    pub clock: SharedClock,
    shown: Arc<Mutex<Option<Shown>>>,
    still: Still,
    counts: Arc<[AtomicU32; 2]>,
}

impl Drop for Video {
    fn drop(&mut self) {
        self.commands = None;
        self.wake.set();
    }
}

impl Video {
    /// Open a file or an address. `Event::Video` tells when its first picture is there.
    /// An address is not opened twice, so that waits for the card and takes nothing early.
    pub fn new(
        queue: Queue,
        source: &Source<'_>,
        look: Look,
        early: Option<Early>,
    ) -> Result<Self> {
        let (commands, receiver) = channel();
        let (wake, coming, file) = match early {
            Some(early) => (early.wake, Some(early.card), Some(early.file)),
            None => (Arc::new(Handle::event()?), None, None),
        };
        let shown = Arc::new(Mutex::new(None));
        let still = Arc::new(Mutex::new(None));
        let counts = Arc::new([AtomicU32::new(0), AtomicU32::new(0)]);
        let clock = SharedClock::new();
        let path = source.path.to_owned();
        let events = queue.clone();
        let mut player = Player {
            queue,
            commands: receiver,
            wake: wake.clone(),
            timer: Handle::timer()?,
            clock: clock.clone(),
            shown: shown.clone(),
            still: still.clone(),
            counts: counts.clone(),
            look,
            card: None,
            coming,
            reader: None,
            first: None,
            hardware: source.hardware,
            subtitles_by_mpv: source.subtitles_by_mpv,
            base: 0,
            last: 0,
            following: None,
        };
        std::thread::Builder::new()
            .name("video".into())
            .spawn(move || {
                clock::hurry();
                if let Err(error) = player.open(&path, file).and_then(|file| player.run(&file)) {
                    events.push(Event::Video(VideoEvent::Failed(error.code().0)));
                }
            })
            .map_err(|_| E_POINTER)?;
        Ok(Self {
            commands: Some(commands),
            wake,
            clock,
            shown,
            still,
            counts,
        })
    }

    fn send(&self, command: Command) {
        if let Some(commands) = &self.commands {
            let _ = commands.send(command);
            self.wake.set();
        }
    }

    /// Nothing before the first picture.
    pub fn shown(&self) -> Option<Shown> {
        self.shown.lock().unwrap().clone()
    }

    /// The picture to show without the graphics card, one per output window.
    pub fn still(&self) -> Option<Vec<Option<Bitmap>>> {
        self.still.lock().unwrap().take()
    }

    pub fn pause(&self) {
        self.clock.pause(true);
        self.send(Command::Wake);
    }

    /// Play again. `behind`: how long another copy went on meanwhile.
    pub fn resume(&self, behind: Duration) {
        self.clock.pause(false);
        self.send(if behind.is_zero() {
            Command::Wake
        } else {
            Command::Follow(behind)
        });
    }

    pub fn speed(&self, speed: f64) {
        self.clock.speed(speed);
        self.send(Command::Wake);
    }

    pub fn seek(&self, share: f64, relative: bool) {
        self.send(Command::Seek { share, relative });
    }

    pub fn look(&self, look: Look) {
        self.send(Command::Look(look));
    }

    /// The picture that is on the screen, in the size of the video.
    pub fn picture(&self) -> Result<Bitmap> {
        let (reply, answer) = channel();
        self.send(Command::Screenshot(reply));
        answer.recv().map_err(|_| E_ABORT)?
    }

    /// Pictures shown, and pictures left out because they came too late.
    pub fn counts(&self) -> [u32; 2] {
        [0, 1].map(|i| self.counts[i].load(Ordering::Relaxed))
    }
}

/// What the compositor gets the pictures through.
struct Chain {
    chain: IDXGISwapChain1,
    output: Output,
    size: (i32, i32),
    /// The window's thread knows it.
    known: bool,
}

/// The graphics card, and what lies on it.
struct Card {
    device: ID3D11Device,
    context: ID3D11DeviceContext,
    filter: Option<Filter>,
    /// One swap chain per unique `(size, output)` across all duplicate windows.
    chains: Vec<Chain>,
    /// How many pictures it has shown.
    shown: u32,
}

type Reader = Box<dyn Pictures>;
type Still = Arc<Mutex<Option<Vec<Option<Bitmap>>>>>;

struct Player {
    queue: Queue,
    commands: Receiver<Command>,
    wake: Arc<Handle>,
    timer: Handle,
    clock: SharedClock,
    shown: Arc<Mutex<Option<Shown>>>,
    still: Still,
    counts: Arc<[AtomicU32; 2]>,
    look: Look,
    /// Missing while the video rests, as is the reader.
    card: Option<Card>,
    /// The graphics card, whose driver can need tenths of a second.
    coming: Option<Receiver<Result<ID3D11Device>>>,
    reader: Option<Reader>,
    /// The bytes and rows of the first picture in the memory of the reader, until the card is here.
    first: Option<(usize, usize)>,
    /// The graphics card may decode.
    hardware: bool,
    subtitles_by_mpv: bool,
    /// Where the current round starts on the endless line.
    base: i64,
    /// The time of the picture on the screen. The clock can be past the next one already.
    last: i64,
    /// Since when the other copies go on from the place this one has yet to reach.
    following: Option<Instant>,
}

/// Why the thread goes on.
enum Next {
    Close,
    Seek(i64),
    Nothing,
}

impl Player {
    fn card(&mut self) -> Result<&mut Card> {
        self.card.as_mut().ok_or(E_POINTER.into())
    }

    /// FFmpeg reads the file, or Windows where its library is missing.
    fn open(
        &mut self,
        path: &str,
        early: Option<Receiver<Result<Foreign>>>,
    ) -> Result<Arc<Timeline>> {
        if self.coming.is_none() {
            self.card = Some(Card::new(device(true)?)?);
        }
        let decoder = self.card.as_ref().and_then(Card::decoder);
        let decoder = decoder.filter(|_| self.hardware);
        let open = |media: Box<dyn Media>| {
            let timeline = Timeline::new(media);
            let reader = timeline.pictures()?;
            Ok((timeline, reader))
        };
        let (timeline, reader) = early
            .and_then(|file| file.recv().ok())
            .unwrap_or_else(|| Foreign::open(path, decoder))
            .and_then(|media| open(Box::new(media)))
            .or_else(|error| {
                Native::open(path, decoder)
                    .and_then(|media| open(Box::new(media)))
                    // The first error tells more, unless it is about the library.
                    .map_err(|other| if Foreign::is_there() { error } else { other })
            })?;
        if self.subtitles_by_mpv && timeline.kind().subtitles {
            return Err(SUBTITLES.into());
        }
        self.reader = Some(reader);
        Ok(timeline)
    }

    /// Show the first picture without the card, and let it stand until the card has come.
    /// Returns where to go on then.
    fn preview(&mut self, timeline: &Arc<Timeline>, mut target: i64) -> Result<Next> {
        // What goes wrong here goes wrong with the card as well, or does not matter.
        let mut stills = Vec::new();
        if let Ok(picture) = self.decode(timeline)
            && let Pixels::Memory { stride, rows } = picture.pixels
        {
            self.first = Some((stride, rows));
            let stream = timeline.kind();
            let mut rendered: Vec<((i32, i32), Option<Bitmap>)> = Vec::new();
            for target in &self.look.targets {
                let window = (target.window.0.max(1), target.window.1.max(1));
                let bitmap = if let Some((_, existing)) =
                    rendered.iter().find(|(size, _)| *size == window)
                {
                    existing.clone()
                } else {
                    let placed = self.look.view.place(stream.size, stream.shape(), window);
                    let computed = placed.and_then(|at| self.calculate(stream, &at, window));
                    rendered.push((window, computed.clone()));
                    computed
                };
                stills.push(bitmap);
            }
        }
        if self.take_card(timeline)? {
            return Ok(Next::Seek(target));
        }
        if stills.iter().any(Option::is_some) {
            *self.still.lock().unwrap() = Some(stills);
            self.queue.push(Event::Video(VideoEvent::First));
        }
        while !self.take_card(timeline)? {
            wait(&[&self.wake], None);
            match self.listen(timeline)? {
                Next::Close => return Ok(Next::Close),
                Next::Seek(place) => target = place,
                Next::Nothing => {}
            }
        }
        Ok(Next::Seek(target))
    }

    fn calculate(&self, stream: &Stream, placed: &Placed, window: (i32, i32)) -> Option<Bitmap> {
        let (stride, rows) = self.first?;
        let memory = self.reader.as_ref()?.memory();
        let decoded = Decoded {
            memory,
            stride,
            rows,
        };
        let look = (&self.look.colour, &self.look.detail);
        preview::calculate(stream, decoded, look, placed, window)
    }

    /// Whether the card has come, which everything goes through from now on.
    fn take_card(&mut self, timeline: &Timeline) -> Result<bool> {
        let Some(device) = self
            .coming
            .as_ref()
            .and_then(|coming| coming.try_recv().ok())
        else {
            return Ok(false);
        };
        (self.coming, self.first) = (None, None);
        let card = Card::new(device?)?;
        timeline.device(card.decoder().filter(|_| self.hardware))?;
        (self.card, self.reader) = (Some(card), Some(timeline.pictures()?));
        Ok(true)
    }

    fn run(&mut self, timeline: &Arc<Timeline>) -> Result<()> {
        let mut next: Option<Picture> = None;
        // What was set while the file was opened belongs to the first picture as well.
        let mut target = match self.listen(timeline)? {
            Next::Close => return Ok(()),
            Next::Seek(target) => target,
            Next::Nothing => 0,
        };
        if self.coming.is_some() {
            match self.preview(timeline, target)? {
                Next::Seek(place) => target = place,
                _ => return Ok(()),
            }
        }
        self.go(timeline, 0)?;
        if target != 0 || self.following.is_some() {
            self.go(timeline, target)?;
        }
        loop {
            match self.listen(timeline)? {
                Next::Close => return Ok(()),
                Next::Seek(target) => {
                    next = None;
                    self.go(timeline, target)?;
                    continue;
                }
                Next::Nothing => {}
            }
            let clock = self.clock.get();
            if clock.stands() {
                let limit = self.reader.is_some().then_some(REST);
                if !wait(&[&self.wake], limit) {
                    next = None;
                    self.rest(timeline)?;
                }
                continue;
            }
            if self.reader.is_none() {
                self.go(timeline, timeline.local(clock.now()))?;
                continue;
            }
            let picture = match next.take() {
                Some(picture) => picture,
                None => self.decode(timeline)?,
            };
            let late = clock.now() - picture.start;
            if late < 0 {
                self.timer.after((-late as f64 / clock.speed) as i64);
                wait(&[&self.wake, &self.timer], None);
                next = Some(picture);
                continue;
            }
            if late > LOST {
                self.clock.set(picture.start);
            } else if late > picture.duration {
                self.counts[1].fetch_add(1, Ordering::Relaxed);
                continue;
            }
            self.show(timeline, &picture)?;
        }
    }

    fn listen(&mut self, timeline: &Arc<Timeline>) -> Result<Next> {
        let mut seek = None;
        loop {
            let command = match self.commands.try_recv() {
                Ok(command) => command,
                Err(TryRecvError::Empty) => return Ok(seek.map_or(Next::Nothing, Next::Seek)),
                Err(TryRecvError::Disconnected) => return Ok(Next::Close),
            };
            let place = |clock: &SharedClock| timeline.local(clock.get().now());
            if let Command::Look(ref look) = command {
                if *look == self.look {
                    continue;
                }
                let prev_look = self.look.clone();
                let newly_inactive: Vec<bool> = prev_look
                    .targets
                    .iter()
                    .zip(&look.targets)
                    .map(|(old, new)| old.active && !new.active && old.output == Output::Normal)
                    .collect();
                if newly_inactive.iter().any(|&v| v)
                    && let Some(card) = self.card.as_ref()
                    && let Ok(all_stills) = card.still(&prev_look)
                {
                    let frozen: Vec<Option<Bitmap>> = all_stills
                        .into_iter()
                        .zip(newly_inactive)
                        .map(|(bmp, freeze)| if freeze { bmp } else { None })
                        .collect();
                    *self.still.lock().unwrap() = Some(frozen);
                }
                self.look = look.clone();
                if self.shown.lock().unwrap().is_none() {
                    continue;
                }
            }
            if let Command::Screenshot(reply) = &command
                && let stream = timeline.kind()
                && let Some(picture) = self.calculate(stream, &Placed::WHOLE, stream.size)
            {
                let _ = reply.send(Ok(picture));
                continue;
            }
            let holds = self.card.as_ref().is_some_and(Card::holds);
            if !holds && matches!(command, Command::Look(_) | Command::Screenshot(_)) {
                // These need a picture, which may have been given back.
                self.go(timeline, timeline.local(self.last))?;
            }
            let kind = timeline.kind();
            match command {
                Command::Wake => {}
                Command::Seek { share, relative } => {
                    // Only the last place counts.
                    let from = match (relative, seek) {
                        (false, _) => 0,
                        (true, Some(target)) => target,
                        (true, None) => place(&self.clock),
                    };
                    let length = timeline.period()?;
                    let target = from + (share * length as f64).round() as i64;
                    seek = Some(target.clamp(0, length - 1));
                    // The core sends all copies to the start at the same moment.
                    let start = share == 0.0 && !relative;
                    self.following = start.then(Instant::now);
                }
                Command::Follow(behind) => {
                    let from = seek.unwrap_or_else(|| place(&self.clock));
                    let target = from + self.clock.get().length(behind);
                    seek = Some(target.rem_euclid(timeline.period()?));
                    self.following = Some(Instant::now());
                }
                Command::Look(look) => {
                    self.card()?.refresh(kind, &look)?;
                    self.tell(timeline)?;
                }
                Command::Screenshot(reply) => {
                    let look = self.look.clone();
                    let _ = reply.send(self.card()?.bitmap(kind, &look));
                }
            }
        }
    }

    /// The next picture, with its time on the endless line.
    fn decode(&mut self, timeline: &Timeline) -> Result<Picture> {
        let pictures = self.reader.as_mut().ok_or(E_POINTER)?;
        let mut rewound = false;
        loop {
            if let Some(mut picture) = pictures.next()? {
                timeline.started(picture.start);
                let local = picture.start - timeline.origin();
                // Pictures before the first key frame need one that is not there.
                if local < 0 {
                    continue;
                }
                timeline.reached(local + picture.duration);
                picture.start = self.base + local;
                return Ok(picture);
            }
            if rewound {
                // Nothing in the whole file.
                return Err(E_ABORT.into());
            }
            rewound = true;
            timeline.ended();
            if timeline.kind().hdr.is_some() {
                self.queue.push(Event::Video(VideoEvent::Round));
            }
            self.base += timeline.period()?;
            pictures.seek(0)?;
        }
    }

    /// Show the picture at a position of the file and let the clock go on from there.
    fn go(&mut self, timeline: &Arc<Timeline>, target: i64) -> Result<()> {
        let first = !self.clock.get().started;
        if self.card.is_none() {
            let card = Card::new(device(true)?)?;
            timeline.device(card.decoder().filter(|_| self.hardware))?;
            self.card = Some(card);
            self.still.lock().unwrap().take();
        }
        if self.reader.is_none() {
            self.reader = Some(timeline.pictures()?);
        }
        let mut target = target;
        if !first && let Some(since) = &mut self.following {
            // The card may have taken a while to come back.
            let passed = std::mem::replace(since, Instant::now()).elapsed();
            let clock = self.clock.get();
            if !clock.stands() {
                target = timeline.local(target + clock.length(passed));
            }
        }
        self.base = 0;
        if !first && let Some(reader) = &mut self.reader {
            reader.seek(if target == 0 {
                0
            } else {
                target + timeline.origin()
            })?;
        }
        let picture = loop {
            let picture = self.decode(timeline)?;
            if picture.start + picture.duration > target {
                break picture;
            }
        };
        self.show(timeline, &picture)?;
        self.clock.set(picture.start);
        if !first && let Some(since) = self.following.take() {
            // Pictures that are late now are left out.
            self.clock.catch_up(since.elapsed());
        }
        self.queue.push(Event::Video(if first {
            VideoEvent::Started
        } else {
            VideoEvent::Sought
        }));
        Ok(())
    }

    /// Leave a copy of the picture and give back everything else.
    fn rest(&mut self, timeline: &Timeline) -> Result<()> {
        self.reader = None;
        // A copy would lose the brightness only a screen in HDR mode shows.
        if self
            .look
            .targets
            .iter()
            .all(|target| target.output == Output::Normal)
        {
            let pictures = self.card.as_ref().ok_or(E_POINTER)?.still(&self.look)?;
            *self.still.lock().unwrap() = Some(pictures);
            if let Some(shown) = self.shown.lock().unwrap().as_mut() {
                shown.chains = vec![None; self.look.targets.len()];
            }
            self.card = None;
            timeline.device(None)?;
        }
        self.queue.push(Event::Video(VideoEvent::Rests));
        Ok(())
    }

    fn show(&mut self, timeline: &Arc<Timeline>, picture: &Picture) -> Result<()> {
        self.counts[0].fetch_add(1, Ordering::Relaxed);
        self.last = picture.start;
        let memory = self
            .reader
            .as_ref()
            .map_or(&[][..], |reader| reader.memory());
        let card = self.card.as_mut().ok_or(E_POINTER)?;
        card.show(timeline.kind(), picture, memory, &self.look)?;
        self.tell(timeline)
    }

    /// Tell the window's thread of any new or reassigned swap chain.
    fn tell(&mut self, timeline: &Arc<Timeline>) -> Result<()> {
        let targets = self.look.targets.clone();
        let card = self.card.as_mut().ok_or(E_POINTER)?;
        let mut any_new = false;
        for chain in &mut card.chains {
            if !std::mem::replace(&mut chain.known, true) {
                any_new = true;
            }
        }
        let mapped: Vec<Option<IDXGISwapChain1>> = targets
            .iter()
            .map(|target| {
                if !target.active {
                    return None;
                }
                let size = (target.window.0.max(1), target.window.1.max(1));
                card.chains
                    .iter()
                    .find(|chain| chain.size == size && chain.output == target.output)
                    .map(|chain| chain.chain.clone())
            })
            .collect();
        let changed = any_new
            || self
                .shown
                .lock()
                .unwrap()
                .as_ref()
                .is_none_or(|shown| shown.chains != mapped);
        if changed {
            if any_new {
                // The window would be black until the picture is drawn.
                let drawn = Handle::event()?;
                drawn.set_by(&card.device)?;
                wait(&[&drawn], Some(DRAWN));
            }
            let timeline = timeline.clone();
            let old = self.shown.lock().unwrap().replace(Shown {
                timeline,
                chains: mapped,
            });
            if old.is_some() {
                self.queue.push(Event::Video(VideoEvent::Changed));
            }
        }
        Ok(())
    }
}

impl Card {
    fn new(device: ID3D11Device) -> Result<Self> {
        Ok(Self {
            // SAFETY: a live device.
            context: unsafe { device.GetImmediateContext()? },
            device,
            filter: None,
            chains: Vec::new(),
            shown: 0,
        })
    }

    /// For decoders, if the card has any. Without them the pictures come in memory.
    fn decoder(&self) -> Option<&ID3D11Device> {
        let has_any = self.device.cast::<ID3D11VideoDevice>().is_ok();
        has_any.then_some(&self.device)
    }

    /// The picture on the screen as a normal screen shows it.
    fn bitmap(&mut self, stream: &Stream, look: &Look) -> Result<Bitmap> {
        self.filter()?.bitmap(stream, &look.colour, &look.detail)
    }

    /// What each window shows.
    fn still(&self, look: &Look) -> Result<Vec<Option<Bitmap>>> {
        let mut by_chain: Vec<((i32, i32), Output, Bitmap)> = Vec::new();
        for chain in &self.chains {
            // SAFETY: the last buffer is the one that is on the screen, and is only read.
            let front: ID3D11Texture2D = unsafe { chain.chain.GetBuffer(1)? };
            let shape = describe(chain.size, DXGI_FORMAT_B8G8R8A8_UNORM, D3D11_BIND_FLAG(0));
            let bitmap = read(&self.context, &front, shape)?;
            by_chain.push((chain.size, chain.output, bitmap));
        }
        Ok(look
            .targets
            .iter()
            .map(|target| {
                let size = (target.window.0.max(1), target.window.1.max(1));
                by_chain
                    .iter()
                    .find(|(s, o, _)| *s == size && *o == target.output)
                    .map(|(_, _, bitmap)| bitmap.clone())
            })
            .collect())
    }

    fn holds(&self) -> bool {
        self.filter.as_ref().is_some_and(Filter::holds)
    }

    fn filter(&mut self) -> Result<&mut Filter> {
        if self.filter.is_none() {
            self.filter = Some(Filter::new(&self.device)?);
        }
        self.filter.as_mut().ok_or(E_POINTER.into())
    }

    fn show(
        &mut self,
        stream: &Stream,
        picture: &Picture,
        memory: &[u8],
        look: &Look,
    ) -> Result<()> {
        self.filter()?.hold(stream, &picture.pixels, memory)?;
        self.refresh(stream, look)?;
        self.shown = self.shown.saturating_add(1);
        if self.shown == STEADY {
            give_back_memory();
        }
        Ok(())
    }

    /// Draw the held picture into one swap chain per unique active `(size, output)`.
    fn refresh(&mut self, stream: &Stream, look: &Look) -> Result<()> {
        let mut needed: Vec<((i32, i32), Output)> = Vec::new();
        for target in &look.targets {
            if !target.active {
                continue;
            }
            let key = (
                (target.window.0.max(1), target.window.1.max(1)),
                target.output,
            );
            if !needed.contains(&key) {
                needed.push(key);
            }
        }
        self.chains
            .retain(|chain| needed.contains(&(chain.size, chain.output)));
        for (size, output) in needed {
            if !self
                .chains
                .iter()
                .any(|chain| chain.size == size && chain.output == output)
            {
                self.chains.push(Chain {
                    chain: swap_chain(&self.device, size, output)?,
                    output,
                    size,
                    known: false,
                });
            }
        }
        if self.filter.is_none() {
            self.filter = Some(Filter::new(&self.device)?);
        }
        let filter = self.filter.as_mut().ok_or(E_POINTER)?;
        for chain in &self.chains {
            let placed = look
                .view
                .place(stream.size, stream.shape(), chain.size)
                .unwrap_or(Placed::WHOLE);
            // SAFETY: a live swap chain.
            let target: ID3D11Texture2D = unsafe { chain.chain.GetBuffer(0)? };
            filter.place((placed, stream.size, chain.size), stream.format)?;
            filter.draw(&target, stream, &look.colour, &look.detail, chain.output)?;
            // SAFETY: a live swap chain.
            unsafe { chain.chain.Present(0, DXGI_PRESENT(0)).ok()? };
        }
        Ok(())
    }
}

fn swap_chain(device: &ID3D11Device, size: (i32, i32), output: Output) -> Result<IDXGISwapChain1> {
    let shape = DXGI_SWAP_CHAIN_DESC1 {
        Width: size.0 as u32,
        Height: size.1 as u32,
        Format: match output {
            Output::Normal => DXGI_FORMAT_B8G8R8A8_UNORM,
            Output::High(_) => DXGI_FORMAT_R10G10B10A2_UNORM,
        },
        SampleDesc: DXGI_SAMPLE_DESC {
            Count: 1,
            Quality: 0,
        },
        BufferUsage: DXGI_USAGE_RENDER_TARGET_OUTPUT,
        BufferCount: 2,
        Scaling: DXGI_SCALING_STRETCH,
        SwapEffect: DXGI_SWAP_EFFECT_FLIP_SEQUENTIAL,
        AlphaMode: DXGI_ALPHA_MODE_IGNORE,
        ..Default::default()
    };
    // SAFETY: plain object creation from a description that lives through the calls.
    unsafe {
        let adapter = device.cast::<IDXGIDevice>()?.GetAdapter()?;
        let factory: IDXGIFactory2 = adapter.GetParent()?;
        let chain = factory.CreateSwapChainForComposition(device, &shape, None)?;
        if output != Output::Normal {
            chain
                .cast::<IDXGISwapChain3>()?
                .SetColorSpace1(DXGI_COLOR_SPACE_RGB_FULL_G2084_NONE_P2020)?;
        }
        Ok(chain)
    }
}
