//! Plays the picture of a video. One thread decodes a picture, sleeps until it is due and hands it
//! to the desktop compositor as the graphics card decoded it, so between two pictures nothing runs.
//! The compositor makes its colours and places it; only what it cannot do is drawn first.

use super::clock::{self, Handle, SharedClock, wait};
use super::colour::{BT601, BT2020, Colour};
use super::device;
use super::filter::{Detail, Filter, Output, copy, describe, read, texture};
use super::foreign::Foreign;
use super::media::{Format, Media, Picture, Pictures, Pixels, SECOND, Stream, Timeline};
use super::windows::Native;
use crate::picture::Bitmap;
use crate::window::{Event, Queue, VideoEvent};
use std::mem::ManuallyDrop;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::mpsc::{Receiver, Sender, TryRecvError, channel};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use windows::Win32::Foundation::{E_ABORT, E_POINTER};
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Graphics::DirectComposition::DCompositionCreateSurfaceHandle;
use windows::Win32::Graphics::Dxgi::Common::*;
use windows::Win32::Graphics::Dxgi::*;
use windows::core::{HRESULT, Interface, Owned, Result};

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

/// What the pictures look like, apart from their place.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Look {
    pub colour: Colour,
    pub detail: Detail,
    pub output: Output,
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
    /// It takes them as they were decoded.
    decoded: bool,
    output: Output,
    /// The window's thread knows it.
    known: bool,
}

/// The graphics card, and what lies on it.
struct Card {
    device: ID3D11Device,
    context: ID3D11DeviceContext,
    filter: Option<Filter>,
    chain: Option<Chain>,
    /// The compositor or the graphics card cannot take pictures as they were decoded.
    draws: bool,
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
        let card = Card::new()?;
        let decoder = card.decoder().filter(|_| self.hardware);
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
        (self.card, self.reader) = (Some(card), Some(reader));
        Ok(timeline)
    }

    fn run(&mut self, timeline: &Arc<Timeline>) -> Result<()> {
        let mut next: Option<Picture> = None;
        self.go(timeline, 0)?;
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
            if self.card.is_none() && matches!(command, Command::Look(_) | Command::Screenshot(_)) {
                // These need the picture that was given back.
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
                Command::Look(look) if look == self.look => {}
                Command::Look(look) => {
                    self.card()?.hold(kind)?;
                    self.look = look;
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
            let card = Card::new()?;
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
            let look = self.look;
            let picture = self.card()?.still(timeline.kind(), &look)?;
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
    fn new() -> Result<Self> {
        let device = device(true)?;
        Ok(Self {
            // SAFETY: a live device.
            context: unsafe { device.GetImmediateContext()? },
            device,
            filter: None,
            chain: None,
            draws: false,
        })
    }

    /// For decoders, if the card has any. Without them the pictures come in memory.
    fn decoder(&self) -> Option<&ID3D11Device> {
        let has_any = self.device.cast::<ID3D11VideoDevice>().is_ok();
        has_any.then_some(&self.device)
    }

    /// The picture on the screen as a normal screen shows it.
    fn bitmap(&mut self, stream: &Stream, look: &Look) -> Result<Bitmap> {
        self.hold(stream)?;
        self.filter()?.bitmap(stream, &look.colour, &look.detail)
    }

    /// The picture on the screen, with exactly the colours the compositor gave it if the graphics
    /// driver can make them.
    fn still(&mut self, stream: &Stream, look: &Look) -> Result<Bitmap> {
        let decoded = self.chain.as_ref().filter(|chain| chain.decoded);
        if let Some(Ok(picture)) = decoded.map(|chain| self.converted(stream, chain)) {
            return Ok(picture);
        }
        self.bitmap(stream, look)
    }

    /// The compositor lets the graphics driver make the colours of a decoded picture, so its hard
    /// edges differ from those that are drawn.
    fn converted(&self, stream: &Stream, chain: &Chain) -> Result<Bitmap> {
        let (width, height) = (stream.size.0 as u32, stream.size.1 as u32);
        let shape = D3D11_VIDEO_PROCESSOR_CONTENT_DESC {
            InputFrameFormat: D3D11_VIDEO_FRAME_FORMAT_PROGRESSIVE,
            InputWidth: width,
            InputHeight: height,
            OutputWidth: width,
            OutputHeight: height,
            Usage: D3D11_VIDEO_USAGE_PLAYBACK_NORMAL,
            ..Default::default()
        };
        let input = D3D11_VIDEO_PROCESSOR_INPUT_VIEW_DESC {
            ViewDimension: D3D11_VPIV_DIMENSION_TEXTURE2D,
            ..Default::default()
        };
        let output = D3D11_VIDEO_PROCESSOR_OUTPUT_VIEW_DESC {
            ViewDimension: D3D11_VPOV_DIMENSION_TEXTURE2D,
            ..Default::default()
        };
        // SAFETY: live objects of one device and descriptions that live through the calls. The
        // last buffer is the one on the screen, and is only read.
        unsafe {
            let device: ID3D11VideoDevice = self.device.cast()?;
            let context: ID3D11VideoContext1 = self.context.cast()?;
            let ways = device.CreateVideoProcessorEnumerator(&shape)?;
            let processor = device.CreateVideoProcessor(&ways, 0)?;
            let front: ID3D11Texture2D = chain.chain.GetBuffer(1)?;
            let bind = D3D11_BIND_RENDER_TARGET;
            let drawn = describe(stream.size, DXGI_FORMAT_B8G8R8A8_UNORM, bind);
            let target = texture(&self.device, &drawn)?;
            let (mut from, mut to) = (None, None);
            device.CreateVideoProcessorInputView(&front, &ways, &input, Some(&mut from))?;
            device.CreateVideoProcessorOutputView(&target, &ways, &output, Some(&mut to))?;
            let to = to.ok_or(E_POINTER)?;
            context.VideoProcessorSetStreamColorSpace1(&processor, 0, decoded_space(stream));
            context.VideoProcessorSetOutputColorSpace1(
                &processor,
                DXGI_COLOR_SPACE_RGB_FULL_G22_NONE_P709,
            );
            context.VideoProcessorSetStreamAutoProcessingMode(&processor, 0, false);
            let mut part = D3D11_VIDEO_PROCESSOR_STREAM {
                Enable: true.into(),
                pInputSurface: ManuallyDrop::new(from),
                ..Default::default()
            };
            let done = context.VideoProcessorBlt(&processor, &to, 0, std::slice::from_ref(&part));
            ManuallyDrop::drop(&mut part.pInputSurface);
            done?;
            read(&self.context, &target, drawn)
        }
    }

    fn filter(&mut self) -> Result<&mut Filter> {
        if self.filter.is_none() {
            self.filter = Some(Filter::new(&self.device)?);
        }
        self.filter.as_mut().ok_or(E_POINTER.into())
    }

    /// Whether the compositor can show a picture as it was decoded.
    fn is_plain(&self, stream: &Stream, look: &Look) -> bool {
        look.colour.is_default()
            && look.detail.is_plain()
            && stream.hdr.is_none()
            && !stream.wide
            && !self.draws
    }

    fn show(
        &mut self,
        stream: &Stream,
        picture: &Picture,
        memory: &[u8],
        look: &Look,
    ) -> Result<()> {
        if self.is_plain(stream, look)
            && let Pixels::Texture(texture, index, _) = &picture.pixels
        {
            if let Ok(target) = self.target(stream, true, look.output) {
                self.filter = None;
                copy(&self.context, &target, texture, *index, stream.size);
                return self.present();
            }
            self.draws = true;
        }
        self.filter()?.hold(stream, &picture.pixels, memory)?;
        self.refresh(stream, look)
    }

    /// Draw the held picture.
    fn refresh(&mut self, stream: &Stream, look: &Look) -> Result<()> {
        let target = self.target(stream, false, look.output)?;
        self.filter()?
            .draw(&target, stream, &look.colour, &look.detail, look.output)?;
        self.present()
    }

    /// Make sure that the picture on the screen is held.
    fn hold(&mut self, stream: &Stream) -> Result<()> {
        if self.filter.as_ref().is_some_and(Filter::holds) {
            return Ok(());
        }
        let chain = &self.chain.as_ref().ok_or(E_POINTER)?.chain;
        // SAFETY: the last buffer is the one that is on the screen, and is only read.
        let front: ID3D11Texture2D = unsafe { chain.GetBuffer(1)? };
        self.filter()?
            .hold(stream, &Pixels::Texture(front, 0, None), &[])
    }

    /// The texture for the next picture, as it was decoded or drawn.
    fn target(
        &mut self,
        stream: &Stream,
        decoded: bool,
        output: Output,
    ) -> Result<ID3D11Texture2D> {
        if !self
            .chain
            .as_ref()
            .is_some_and(|chain| chain.decoded == decoded && chain.output == output)
        {
            self.chain = Some(Chain {
                chain: swap_chain(&self.device, stream, decoded, output)?,
                decoded,
                output,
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

/// How to read the colours of a decoded picture.
fn decoded_space(stream: &Stream) -> DXGI_COLOR_SPACE_TYPE {
    match (stream.format, stream.luma, stream.full_range) {
        (Format::Bgra, ..) => DXGI_COLOR_SPACE_RGB_FULL_G22_NONE_P709,
        (_, BT601, false) => DXGI_COLOR_SPACE_YCBCR_STUDIO_G22_LEFT_P601,
        (_, BT601, true) => DXGI_COLOR_SPACE_YCBCR_FULL_G22_LEFT_P601,
        (_, BT2020, false) => DXGI_COLOR_SPACE_YCBCR_STUDIO_G22_LEFT_P2020,
        (_, BT2020, true) => DXGI_COLOR_SPACE_YCBCR_FULL_G22_LEFT_P2020,
        (_, _, false) => DXGI_COLOR_SPACE_YCBCR_STUDIO_G22_LEFT_P709,
        (_, _, true) => DXGI_COLOR_SPACE_YCBCR_FULL_G22_LEFT_P709,
    }
}

/// A swap chain of the size of the picture. The compositor converts what was decoded.
fn swap_chain(
    device: &ID3D11Device,
    stream: &Stream,
    decoded: bool,
    output: Output,
) -> Result<IDXGISwapChain1> {
    let format = match (decoded, stream.format, output) {
        (true, Format::Nv12, _) => DXGI_FORMAT_NV12,
        (true, Format::P010, _) => DXGI_FORMAT_P010,
        (false, _, Output::High(_)) => DXGI_FORMAT_R10G10B10A2_UNORM,
        _ => DXGI_FORMAT_B8G8R8A8_UNORM,
    };
    let space = match format {
        _ if decoded => decoded_space(stream),
        DXGI_FORMAT_R10G10B10A2_UNORM => DXGI_COLOR_SPACE_RGB_FULL_G2084_NONE_P2020,
        _ => DXGI_COLOR_SPACE_RGB_FULL_G22_NONE_P709,
    };
    let shape = DXGI_SWAP_CHAIN_DESC1 {
        Width: stream.size.0 as u32,
        Height: stream.size.1 as u32,
        Format: format,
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
    // SAFETY: plain object creation from a description that lives through the calls. The handle
    // is owned and closed here; the swap chain keeps its own.
    unsafe {
        let adapter = device.cast::<IDXGIDevice>()?.GetAdapter()?;
        let chain = if decoded && stream.format != Format::Bgra {
            const ALL_ACCESS: u32 = 3; // COMPOSITIONOBJECT_ALL_ACCESS
            let handle = Owned::new(DCompositionCreateSurfaceHandle(ALL_ACCESS, None)?);
            adapter
                .GetParent::<IDXGIFactoryMedia>()?
                .CreateSwapChainForCompositionSurfaceHandle(
                    device,
                    Some(*handle),
                    &DXGI_SWAP_CHAIN_DESC1 {
                        Flags: DXGI_SWAP_CHAIN_FLAG_YUV_VIDEO.0 as u32,
                        ..shape
                    },
                    None,
                )?
        } else {
            adapter
                .GetParent::<IDXGIFactory2>()?
                .CreateSwapChainForComposition(device, &shape, None)?
        };
        if format != DXGI_FORMAT_B8G8R8A8_UNORM {
            chain.cast::<IDXGISwapChain3>()?.SetColorSpace1(space)?;
        }
        Ok(chain)
    }
}
