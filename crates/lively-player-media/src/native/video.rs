//! Plays the picture of a video. One thread decodes a picture, sleeps until it is due and draws it
//! in the size of the window, so between two pictures nothing runs and the desktop compositor only
//! has to copy it.

use super::clock::{self, Handle, SharedClock, wait};
use super::colour::Colour;
use super::device;
use super::filter::{Detail, Filter, Output, describe, read};
use super::foreign::Foreign;
use super::media::{Media, Picture, Pictures, SECOND, Stream, Timeline};
use super::view::{Placed, View};
use super::windows::Native;
use crate::picture::Bitmap;
use crate::window::{Event, Queue, VideoEvent};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::mpsc::{Receiver, Sender, TryRecvError, channel};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use windows::Win32::Foundation::{E_ABORT, E_POINTER};
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Graphics::Dxgi::Common::*;
use windows::Win32::Graphics::Dxgi::*;
use windows::core::{HRESULT, Interface, Result};

/// A picture this late means that the PC slept or stood still, so the clock starts again.
const LOST: i64 = SECOND / 2;
/// After a pause of this length the graphics card and everything on it are given back.
const REST: Duration = Duration::from_secs(10);
/// The video has subtitles, which are left to mpv.
pub const SUBTITLES: HRESULT = HRESULT(0xA004_0001_u32 as i32);

/// What to open, and how.
pub struct Source<'a> {
    pub path: &'a str,
    /// The graphics card may decode.
    pub hardware: bool,
    /// Refuse a video with subtitles.
    pub subtitles_by_mpv: bool,
}

/// What the pictures look like, and where they are in a window of this size.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Look {
    pub colour: Colour,
    pub detail: Detail,
    pub output: Output,
    pub view: View,
    pub window: (i32, i32),
}

enum Command {
    /// The clock has changed.
    Wake,
    Seek {
        share: f64,
        relative: bool,
    },
    Look(Look),
    Screenshot(Sender<Result<Bitmap>>),
}

/// What the window's thread has to know of the picture.
#[derive(Clone)]
pub struct Shown {
    pub timeline: Arc<Timeline>,
    /// Missing while the video rests.
    pub chain: Option<IDXGISwapChain1>,
}
// SAFETY: a swap chain can be shown from any thread; its device is protected.
unsafe impl Send for Shown {}

/// Ends its thread when it is dropped.
pub struct Video {
    commands: Option<Sender<Command>>,
    wake: Arc<Handle>,
    pub clock: SharedClock,
    shown: Arc<Mutex<Option<Shown>>>,
    still: Arc<Mutex<Option<Bitmap>>>,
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
    pub fn new(queue: Queue, source: &Source<'_>, look: Look) -> Result<Self> {
        let (commands, receiver) = channel();
        let wake = Arc::new(Handle::event()?);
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
            coming: None,
            reader: None,
            hardware: source.hardware,
            subtitles_by_mpv: source.subtitles_by_mpv,
            base: 0,
            last: 0,
        };
        std::thread::Builder::new()
            .name("video".into())
            .spawn(move || {
                clock::hurry();
                if let Err(error) = player.open(&path).and_then(|file| player.run(&file)) {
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

    /// The picture to show while the video rests.
    pub fn still(&self) -> Option<Bitmap> {
        self.still.lock().unwrap().take()
    }

    pub fn pause(&self, paused: bool) {
        self.clock.pause(paused);
        self.send(Command::Wake);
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
    chain: Option<Chain>,
}

type Reader = Box<dyn Pictures>;

struct Player {
    queue: Queue,
    commands: Receiver<Command>,
    wake: Arc<Handle>,
    timer: Handle,
    clock: SharedClock,
    shown: Arc<Mutex<Option<Shown>>>,
    still: Arc<Mutex<Option<Bitmap>>>,
    counts: Arc<[AtomicU32; 2]>,
    look: Look,
    /// Missing while the video rests, as is the reader.
    card: Option<Card>,
    /// The device without a graphics card, then the card, whose driver can need tenths of a second.
    coming: Option<Receiver<Result<ID3D11Device>>>,
    reader: Option<Reader>,
    /// The graphics card may decode.
    hardware: bool,
    subtitles_by_mpv: bool,
    /// Where the current round starts on the endless line.
    base: i64,
    /// The time of the picture on the screen. The clock can be past the next one already.
    last: i64,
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
    fn open(&mut self, path: &str) -> Result<Arc<Timeline>> {
        // An address is not opened twice, so that waits for the card.
        if path.contains("://") {
            self.card = Some(Card::new(device(true)?)?);
        } else {
            let (sender, coming) = channel();
            let wake = self.wake.clone();
            std::thread::spawn(move || {
                // One after the other, because the second would keep the first waiting.
                for video in [false, true] {
                    let _ = sender.send(device(video));
                    wake.set();
                }
            });
            self.coming = Some(coming);
        }
        let decoder = self.card.as_ref().and_then(Card::decoder);
        let decoder = decoder.filter(|_| self.hardware);
        let open = |media: Box<dyn Media>| {
            let timeline = Timeline::new(media);
            let reader = timeline.pictures()?;
            Ok((timeline, reader))
        };
        let (timeline, reader) = Foreign::open(path, decoder)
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

    /// Play without the card until its driver is loaded.
    fn begin(&mut self, timeline: &Arc<Timeline>) -> Result<()> {
        if let Some(coming) = &self.coming {
            let simple = coming.recv().map_err(|_| E_ABORT)?;
            if !self.take_card(timeline)? {
                self.card = Some(Card::new(simple?)?);
            }
        }
        Ok(())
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
        self.coming = None;
        let card = Card::new(device?)?;
        timeline.device(card.decoder().filter(|_| self.hardware))?;
        (self.card, self.reader) = (Some(card), Some(timeline.pictures()?));
        Ok(true)
    }

    /// Go on where the clock is, which does not stop for this.
    fn catch_up(&mut self, timeline: &Arc<Timeline>) -> Result<()> {
        let now = self.clock.get().now();
        let place = now - self.base;
        if place > SECOND
            && let Some(reader) = &mut self.reader
        {
            reader.seek(place + timeline.origin())?;
        }
        loop {
            let picture = self.decode(timeline)?;
            if picture.start + picture.duration > now {
                return self.show(timeline, &picture);
            }
        }
    }

    fn run(&mut self, timeline: &Arc<Timeline>) -> Result<()> {
        let mut next: Option<Picture> = None;
        // What was set while the file was opened belongs to the first picture as well.
        let next_place = self.listen(timeline)?;
        if matches!(next_place, Next::Close) {
            return Ok(());
        }
        self.begin(timeline)?;
        self.go(timeline, 0)?;
        if let Next::Seek(target) = next_place {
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
            if self.take_card(timeline)? {
                next = None;
                self.catch_up(timeline)?;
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
            if let Command::Look(look) = command {
                if look == self.look {
                    continue;
                }
                self.look = look;
                if self.shown.lock().unwrap().is_none() {
                    continue;
                }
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
                }
                Command::Look(look) => {
                    self.card()?.refresh(kind, &look)?;
                    self.tell(timeline)?;
                }
                Command::Screenshot(reply) => {
                    let look = self.look;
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
        let first = self.shown.lock().unwrap().is_none();
        if self.card.is_none() {
            let card = Card::new(device(true)?)?;
            timeline.device(card.decoder().filter(|_| self.hardware))?;
            self.card = Some(card);
            self.still.lock().unwrap().take();
        }
        if self.reader.is_none() {
            self.reader = Some(timeline.pictures()?);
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
        if self.look.output == Output::Normal {
            let picture = self.card()?.still()?;
            *self.still.lock().unwrap() = Some(picture);
            if let Some(shown) = self.shown.lock().unwrap().as_mut() {
                shown.chain = None;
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

    /// Tell the window's thread of a new swap chain.
    fn tell(&mut self, timeline: &Arc<Timeline>) -> Result<()> {
        let chain = self.card()?.chain.as_mut().ok_or(E_POINTER)?;
        if !std::mem::replace(&mut chain.known, true) {
            let chain = Some(chain.chain.clone());
            let timeline = timeline.clone();
            let old = self
                .shown
                .lock()
                .unwrap()
                .replace(Shown { timeline, chain });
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
            chain: None,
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

    /// What the window shows.
    fn still(&self) -> Result<Bitmap> {
        let chain = self.chain.as_ref().ok_or(E_POINTER)?;
        // SAFETY: the last buffer is the one that is on the screen, and is only read.
        let front: ID3D11Texture2D = unsafe { chain.chain.GetBuffer(1)? };
        let shape = describe(chain.size, DXGI_FORMAT_B8G8R8A8_UNORM, D3D11_BIND_FLAG(0));
        read(&self.context, &front, shape)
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
        self.refresh(stream, look)
    }

    /// Draw the held picture.
    fn refresh(&mut self, stream: &Stream, look: &Look) -> Result<()> {
        let window = (look.window.0.max(1), look.window.1.max(1));
        let placed = look.view.place(stream.size, stream.shape(), window);
        let target = self.target(window, look.output)?;
        let filter = self.filter()?;
        let placed = placed.unwrap_or(Placed::WHOLE);
        filter.place((placed, stream.size, window), stream.format)?;
        filter.draw(&target, stream, &look.colour, &look.detail, look.output)?;
        self.present()
    }

    /// The texture for the next picture.
    fn target(&mut self, size: (i32, i32), output: Output) -> Result<ID3D11Texture2D> {
        let fits = |chain: &Chain| (chain.size, chain.output) == (size, output);
        if !self.chain.as_ref().is_some_and(fits) {
            self.chain = Some(Chain {
                chain: swap_chain(&self.device, size, output)?,
                output,
                size,
                known: false,
            });
        }
        let chain = &self.chain.as_ref().ok_or(E_POINTER)?.chain;
        // SAFETY: a live swap chain.
        unsafe { chain.GetBuffer(0) }
    }

    fn present(&self) -> Result<()> {
        let chain = &self.chain.as_ref().ok_or(E_POINTER)?.chain;
        // SAFETY: a live swap chain.
        unsafe { chain.Present(0, DXGI_PRESENT(0)).ok() }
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
