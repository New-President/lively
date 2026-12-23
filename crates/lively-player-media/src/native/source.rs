//! A media source that plays a file again and again on one time line that never ends, so the
//! media engine never sees the end, never seeks and never empties its decoder. The picture and the
//! sound each have a source of their own, so sound can start and stop without touching the picture.

use std::sync::atomic::{AtomicBool, AtomicI64, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock};
use windows::Win32::Foundation::{E_POINTER, S_OK};
use windows::Win32::Media::MediaFoundation::*;
use windows::Win32::System::Com::StructuredStorage::{
    PROPVARIANT, PropVariantToInt64, PropVariantToUInt32,
};
use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx, CoUninitialize};
use windows::Win32::System::Variant::VT_EMPTY;
use windows::core::{GUID, HRESULT, HSTRING, IUnknown, Interface, Ref, Result};
use windows_core::{ComObject, IUnknownImpl};

/// 100 nanosecond units in a second.
pub const SECOND: i64 = 10_000_000;
/// What the engine is told instead of the real length: 1000 years.
const FOREVER: i64 = 1000 * 365 * 24 * 3600 * SECOND;
/// Sound may last this much longer than the picture without making the loop longer.
const SOUND_TAIL: i64 = SECOND / 4;

/// Numbers of the streams in [`Media::kinds`].
pub const PICTURE: usize = 0;
pub const SOUND: usize = 1;

/// One stream of a file, read from its start to its end.
pub trait Track {
    /// The next sample with its time in the file, or nothing at the end.
    fn read(&mut self) -> Result<Option<IMFSample>>;
    /// Go to the last key frame at or before a time in the file.
    fn seek(&mut self, time: i64) -> Result<()>;
}

/// A file whose streams can be opened independently.
pub trait Media: Send + Sync {
    /// The type of each stream that is played: the picture first, then sound.
    fn kinds(&self) -> &[IMFMediaType];
    /// Length of the longest stream, or 0 if unknown.
    fn duration(&self) -> i64;
    /// Open stream `index` of `kinds` for reading.
    fn open(&self, index: usize) -> Result<Box<dyn Track>>;
}

fn is_video(kind: &IMFMediaType) -> bool {
    // SAFETY: a query on a live media type.
    unsafe { kind.GetGUID(&MF_MT_MAJOR_TYPE) }.is_ok_and(|major| major == MFMediaType_Video)
}

fn span(sample: &IMFSample) -> (i64, i64) {
    // SAFETY: queries on a live sample; a missing duration counts as none.
    unsafe {
        let start = sample.GetSampleTime().unwrap_or(0);
        (start, start + sample.GetSampleDuration().unwrap_or(0))
    }
}

/// One start of the source: where it lies on the two time lines.
struct Run {
    /// Time on the endless line to start from.
    time: i64,
    /// Position in the file to start from, if a seek asked for one.
    target: Option<i64>,
    /// The run before, to go on from where that one was.
    before: Option<Arc<Run>>,
    /// Position in the file that is played at `time`. Finding it can mean reading the file, which
    /// must not happen on the engine's threads, so the stream's own thread does that.
    local: OnceLock<i64>,
}

/// The file and the length of a round, the same for its picture and its sound.
pub struct Timeline {
    media: Box<dyn Media>,
    /// Reads the sound instead of `media`, once that has turned out not to be able to.
    other: OnceLock<Box<dyn Media>>,
    /// Time of the first picture in the file, which becomes 0.
    origin: OnceLock<i64>,
    /// End of the last picture, from the origin.
    end: OnceLock<i64>,
    period: OnceLock<i64>,
}

impl Timeline {
    pub fn new(media: Box<dyn Media>) -> Arc<Self> {
        Arc::new(Self {
            media,
            other: OnceLock::new(),
            origin: OnceLock::new(),
            end: OnceLock::new(),
            period: OnceLock::new(),
        })
    }

    pub fn has_sound(&self) -> bool {
        self.media.kinds().len() > SOUND
    }

    /// Read the sound with `media` from now on. Returns false if that is so already.
    pub fn replace_sound(&self, media: Box<dyn Media>) -> bool {
        media.kinds().len() > SOUND && self.other.set(media).is_ok()
    }

    fn media(&self, index: usize) -> &dyn Media {
        match self.other.get() {
            Some(other) if index == SOUND => other.as_ref(),
            _ => self.media.as_ref(),
        }
    }

    pub fn kind(&self, index: usize) -> &IMFMediaType {
        &self.media(index).kinds()[index]
    }

    fn origin(&self) -> Result<i64> {
        if let Some(origin) = self.origin.get() {
            return Ok(*origin);
        }
        let first = self.media.open(PICTURE)?.read()?;
        Ok(*self
            .origin
            .get_or_init(|| first.map_or(0, |sample| span(&sample).0)))
    }

    /// End of the picture. Sound can need it before the picture has been read to its end.
    fn end(&self) -> Result<i64> {
        if let Some(end) = self.end.get() {
            return Ok(*end);
        }
        let origin = self.origin()?;
        let mut track = self.media.open(PICTURE)?;
        track.seek((self.media.duration() - SECOND / 2).max(0))?;
        let mut end = 0;
        while let Some(sample) = track.read()? {
            end = end.max(span(&sample).1 - origin);
        }
        Ok(*self.end.get_or_init(|| end))
    }

    /// How long a round takes: as long as the picture, or the sound if that goes on well after it.
    fn period(&self) -> Result<i64> {
        if let Some(period) = self.period.get() {
            return Ok(*period);
        }
        let end = self.end()?;
        let longest = self.media.duration();
        let sound = self.has_sound() && longest - end > SOUND_TAIL;
        let period = if sound { longest } else { end };
        // A file without lengths still has to move forward.
        Ok(*self.period.get_or_init(|| period.max(SECOND / 100)))
    }
}

struct Shared {
    timeline: Arc<Timeline>,
    run: Mutex<Option<Arc<Run>>>,
    /// Where the next start goes in the file, or -1.
    target: AtomicI64,
    /// Time to add to the next round, to bring sound back in step.
    shift: AtomicI64,
    /// Sum of these since the last start.
    shifted: AtomicI64,
    index: usize,
}

impl Shared {
    fn local(&self, run: &Run) -> Result<i64> {
        if let Some(local) = run.local.get() {
            return Ok(*local);
        }
        let local = match (&run.target, &run.before) {
            // Pictures start from a key frame, whose time must not lie before 0.
            (Some(target), _) if self.index == PICTURE => (*target).min(run.time),
            // Finding the end can decode part of the picture. Resolve the sound's target
            // here on its stream thread, so unmuting does not block the window.
            (Some(target), _) => target.rem_euclid(self.timeline.period()?),
            (None, Some(before)) => {
                let base = before.time - self.local(before)?;
                (run.time - base).rem_euclid(self.timeline.period()?)
            }
            (None, None) if run.time > 0 => run.time.rem_euclid(self.timeline.period()?),
            (None, None) => 0,
        };
        Ok(*run.local.get_or_init(|| local))
    }
}

/// Moves samples of one stream to the endless line.
struct Loop {
    shared: Arc<Shared>,
    track: Option<Box<dyn Track>>,
    base: i64,
    /// Furthest end seen in this round.
    end: i64,
    /// Sound before this time of the endless line is left out.
    from: i64,
}

impl Loop {
    fn start(&mut self, run: Arc<Run>) -> Result<()> {
        let timeline = &self.shared.timeline;
        let mut track = match self.track.take() {
            Some(track) => track,
            None => timeline.media(self.shared.index).open(self.shared.index)?,
        };
        let local = self.shared.local(&run)?;
        track.seek(if local == 0 {
            0
        } else {
            local + timeline.origin()?
        })?;
        self.track = Some(track);
        self.base = run.time - local;
        self.from = run.time;
        self.shared.shifted.store(0, Ordering::Release);
        self.end = 0;
        Ok(())
    }

    fn next(&mut self) -> Result<Option<IMFSample>> {
        let Some(track) = self.track.as_mut() else {
            return Ok(None);
        };
        let timeline = &self.shared.timeline;
        let picture = self.shared.index == PICTURE;
        let origin = timeline.origin()?;
        let mut rewound = false;
        loop {
            let Some(sample) = track.read()? else {
                if rewound {
                    // Nothing in the whole file: this stream has no samples.
                    return Ok(None);
                }
                if picture && self.end > 0 {
                    let _ = timeline.end.set(self.end);
                }
                let shift = self.shared.shift.swap(0, Ordering::AcqRel);
                self.shared.shifted.fetch_add(shift, Ordering::AcqRel);
                self.base += timeline.period()? + shift;
                self.from = self.base;
                self.end = 0;
                track.seek(0)?;
                rewound = true;
                continue;
            };
            let (start, end) = span(&sample);
            let (start, end) = (start - origin, end - origin);
            if picture {
                // Pictures before the first key frame need one that is not there.
                if start < 0 {
                    continue;
                }
            } else if start + self.base < self.from || start >= timeline.period()? {
                // Sound outside the round would overlap the next one.
                continue;
            }
            self.end = self.end.max(end);
            let offset = self.base - origin;
            // SAFETY: the sample was just read and belongs to this stream only.
            unsafe {
                sample.SetSampleTime(start + self.base)?;
                if let Ok(decode) = sample.GetUINT64(&MFSampleExtension_DecodeTimestamp) {
                    sample.SetUINT64(
                        &MFSampleExtension_DecodeTimestamp,
                        (decode as i64 + offset) as u64,
                    )?;
                }
                if rewound {
                    sample.SetUINT32(&MFSampleExtension_Discontinuity, 1)?;
                }
            }
            return Ok(Some(sample));
        }
    }
}

enum Work {
    Start { run: Arc<Run>, event: MF_EVENT_TYPE },
    Request(Option<IUnknown>),
    Event(MF_EVENT_TYPE),
}

/// Lets Media Foundation objects, which all work from any thread, go to a stream's thread.
struct Shareable<T>(T);
// SAFETY: only used for free-threaded Media Foundation objects.
unsafe impl<T> Send for Shareable<T> {}

impl<T> Shareable<T> {
    fn get(self) -> T {
        self.0
    }
}

fn queue_event(queue: &IMFMediaEventQueue, event: MF_EVENT_TYPE, value: &PROPVARIANT) {
    // SAFETY: the value lives through the call. A closed queue has nobody who listens.
    unsafe {
        let _ = queue.QueueEventParamVar(event.0 as u32, &GUID::zeroed(), S_OK, value);
    }
}

fn queue_error(queue: &IMFMediaEventQueue, error: HRESULT) {
    // SAFETY: as above.
    unsafe {
        let _ = queue.QueueEventParamVar(
            MEError.0 as u32,
            &GUID::zeroed(),
            error,
            &PROPVARIANT::default(),
        );
    }
}

fn serve(work: Receiver<Shareable<Work>>, mut stream: Loop, events: Shareable<IMFMediaEventQueue>) {
    let events = events.get();
    // SAFETY: balanced below; everything made here is dropped before.
    let apartment = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.is_ok();
    while let Ok(work) = work.recv() {
        let result = match work.get() {
            Work::Start { run, event } => {
                let time = PROPVARIANT::from(run.time);
                let started = stream.start(run);
                if started.is_ok() {
                    queue_event(&events, event, &time);
                }
                started
            }
            Work::Event(event) => {
                queue_event(&events, event, &PROPVARIANT::default());
                Ok(())
            }
            Work::Request(token) => stream.next().and_then(|sample| {
                match sample {
                    // SAFETY: live objects; the token goes back with the sample it asked for.
                    Some(sample) => unsafe {
                        if let Some(token) = token {
                            sample.SetUnknown(&MFSampleExtension_Token, &token)?;
                        }
                        let _ = events.QueueEventParamUnk(
                            MEMediaSample.0 as u32,
                            &GUID::zeroed(),
                            S_OK,
                            &sample,
                        );
                    },
                    None => queue_event(&events, MEEndOfStream, &PROPVARIANT::default()),
                }
                Ok(())
            }),
        };
        if let Err(error) = result {
            queue_error(&events, error.code());
        }
    }
    drop(stream);
    drop(events);
    if apartment {
        // SAFETY: balances the successful initialisation of this thread.
        unsafe { CoUninitialize() };
    }
}

#[windows_core::implement(IMFMediaStream)]
struct Stream {
    descriptor: IMFStreamDescriptor,
    events: IMFMediaEventQueue,
    shared: Arc<Shared>,
    source: Mutex<Option<IMFMediaSource>>,
    work: Mutex<Option<Sender<Shareable<Work>>>>,
}

impl Stream {
    fn send(&self, work: Work) -> Result<()> {
        let mut sender = self.work.lock().unwrap();
        let sender = match sender.as_ref() {
            Some(sender) => sender,
            None => {
                let (send, receive) = channel();
                let stream = Loop {
                    shared: self.shared.clone(),
                    track: None,
                    base: 0,
                    end: 0,
                    from: 0,
                };
                let events = Shareable(self.events.clone());
                let stream = Shareable(stream);
                std::thread::Builder::new()
                    .name("media stream".into())
                    .spawn(move || serve(receive, stream.get(), events))
                    .map_err(|_| windows::core::Error::from(MF_E_UNEXPECTED))?;
                sender.insert(send)
            }
        };
        sender
            .send(Shareable(work))
            .map_err(|_| MF_E_SHUTDOWN.into())
    }

    fn shutdown(&self) {
        *self.work.lock().unwrap() = None;
        *self.source.lock().unwrap() = None;
        // SAFETY: the queue belongs to this stream.
        unsafe {
            let _ = self.events.Shutdown();
        }
    }
}

macro_rules! forward_events {
    ($type:ident) => {
        impl IMFMediaEventGenerator_Impl for $type {
            fn GetEvent(
                &self,
                flags: MEDIA_EVENT_GENERATOR_GET_EVENT_FLAGS,
            ) -> Result<IMFMediaEvent> {
                // SAFETY: forwards to the queue, which does its own checks.
                unsafe { self.events.GetEvent(flags.0) }
            }
            fn BeginGetEvent(
                &self,
                callback: Ref<IMFAsyncCallback>,
                state: Ref<IUnknown>,
            ) -> Result<()> {
                // SAFETY: as above.
                unsafe { self.events.BeginGetEvent(callback.as_ref(), state.as_ref()) }
            }
            fn EndGetEvent(&self, result: Ref<IMFAsyncResult>) -> Result<IMFMediaEvent> {
                // SAFETY: as above.
                unsafe { self.events.EndGetEvent(result.as_ref()) }
            }
            fn QueueEvent(
                &self,
                event: u32,
                extended: *const GUID,
                status: HRESULT,
                value: *const PROPVARIANT,
            ) -> Result<()> {
                // SAFETY: the pointers come from the caller and are only passed on.
                unsafe {
                    self.events
                        .QueueEventParamVar(event, extended, status, value)
                }
            }
        }
    };
}
forward_events!(Stream_Impl);
forward_events!(LoopSource_Impl);

impl IMFMediaStream_Impl for Stream_Impl {
    fn GetMediaSource(&self) -> Result<IMFMediaSource> {
        self.source
            .lock()
            .unwrap()
            .clone()
            .ok_or_else(|| MF_E_SHUTDOWN.into())
    }
    fn GetStreamDescriptor(&self) -> Result<IMFStreamDescriptor> {
        Ok(self.descriptor.clone())
    }
    fn RequestSample(&self, token: Ref<IUnknown>) -> Result<()> {
        if self.source.lock().unwrap().is_none() {
            return Err(MF_E_SHUTDOWN.into());
        }
        self.send(Work::Request(token.as_ref().cloned()))
    }
}

#[derive(Clone, Copy, PartialEq)]
enum State {
    Stopped,
    Started,
    Paused,
    Shut,
}

#[windows_core::implement(IMFMediaSource, IMFGetService, IMFRateSupport, IMFRateControl)]
struct LoopSource {
    events: IMFMediaEventQueue,
    shared: Arc<Shared>,
    presentation: IMFPresentationDescriptor,
    stream: ComObject<Stream>,
    state: Mutex<State>,
    /// The listener knows the stream already.
    known: AtomicBool,
    rate: Mutex<f32>,
}

impl LoopSource {
    fn running(&self) -> Result<MutexGuard<'_, State>> {
        let state = self.state.lock().unwrap();
        if *state == State::Shut {
            return Err(MF_E_SHUTDOWN.into());
        }
        Ok(state)
    }
}

impl IMFMediaSource_Impl for LoopSource_Impl {
    fn GetCharacteristics(&self) -> Result<u32> {
        drop(self.running()?);
        Ok((MFMEDIASOURCE_CAN_PAUSE.0 | MFMEDIASOURCE_CAN_SEEK.0) as u32)
    }

    fn CreatePresentationDescriptor(&self) -> Result<IMFPresentationDescriptor> {
        drop(self.running()?);
        // SAFETY: a live descriptor.
        unsafe { self.presentation.Clone() }
    }

    fn Start(
        &self,
        presentation: Ref<IMFPresentationDescriptor>,
        _format: *const GUID,
        position: *const PROPVARIANT,
    ) -> Result<()> {
        let presentation = presentation.ok()?;
        // SAFETY: the caller's variant is valid for the call.
        let position = unsafe { position.as_ref() }.ok_or(E_POINTER)?;
        // SAFETY: reads the tag, then a number the function converts itself.
        let time = unsafe {
            if position.vt() == VT_EMPTY {
                None
            } else {
                Some(PropVariantToInt64(position)?.max(0))
            }
        };
        let mut state = self.running()?;
        let selected = {
            let (mut on, mut descriptor) = Default::default();
            // SAFETY: writable outputs; the source has one stream.
            unsafe { presentation.GetStreamDescriptorByIndex(0, &mut on, &mut descriptor)? };
            on.as_bool()
        };
        let resumes = time.is_none() && *state == State::Paused;
        let seeks = time.is_some() && *state != State::Stopped;
        let work = if resumes {
            Work::Event(MEStreamStarted)
        } else {
            let target = self.shared.target.swap(-1, Ordering::AcqRel);
            let mut run = self.shared.run.lock().unwrap();
            let before = run.take().map(|run| match (run.local.get(), &run.before) {
                // Once a run knows its own place it does not need the one before.
                (Some(local), Some(_)) => Arc::new(Run {
                    time: run.time,
                    target: None,
                    before: None,
                    local: OnceLock::from(*local),
                }),
                _ => run,
            });
            let next = Arc::new(Run {
                time: time.unwrap_or(0),
                target: (target >= 0).then_some(target),
                before,
                local: OnceLock::new(),
            });
            *run = Some(next.clone());
            Work::Start {
                run: next,
                event: if seeks {
                    MEStreamSeeked
                } else {
                    MEStreamStarted
                },
            }
        };
        if selected {
            let event = if self.known.swap(true, Ordering::AcqRel) {
                MEUpdatedStream
            } else {
                MENewStream
            };
            let interface: IMFMediaStream = self.stream.to_interface();
            // SAFETY: the queue keeps its own reference to the stream.
            unsafe {
                self.events.QueueEventParamUnk(
                    event.0 as u32,
                    &GUID::zeroed(),
                    S_OK,
                    &interface,
                )?;
            }
        }
        *state = State::Started;
        let value = time.map_or_else(PROPVARIANT::default, PROPVARIANT::from);
        let event = if seeks {
            MESourceSeeked
        } else {
            MESourceStarted
        };
        queue_event(&self.events, event, &value);
        if selected {
            self.stream.send(work)?;
        }
        Ok(())
    }

    fn Stop(&self) -> Result<()> {
        *self.running()? = State::Stopped;
        self.stream.send(Work::Event(MEStreamStopped))?;
        queue_event(&self.events, MESourceStopped, &PROPVARIANT::default());
        Ok(())
    }

    fn Pause(&self) -> Result<()> {
        let mut state = self.running()?;
        if *state != State::Started {
            return Err(MF_E_INVALID_STATE_TRANSITION.into());
        }
        *state = State::Paused;
        self.stream.send(Work::Event(MEStreamPaused))?;
        queue_event(&self.events, MESourcePaused, &PROPVARIANT::default());
        Ok(())
    }

    fn Shutdown(&self) -> Result<()> {
        *self.running()? = State::Shut;
        self.stream.shutdown();
        // SAFETY: the queue belongs to this source.
        unsafe { self.events.Shutdown() }
    }
}

/// The slowest and fastest speed. The engine uses 0 to show one picture while it is paused.
const RATES: (f32, f32) = (0.0, 100.0);

/// The engine asks here whether the source can be read faster or slower. It always can: samples
/// are only sent when they are asked for.
impl IMFGetService_Impl for LoopSource_Impl {
    fn GetService(
        &self,
        service: *const GUID,
        interface: *const GUID,
        object: *mut *mut core::ffi::c_void,
    ) -> Result<()> {
        // SAFETY: the caller's pointers are valid for the call.
        unsafe {
            if service.as_ref() != Some(&MF_RATE_CONTROL_SERVICE) {
                return Err(MF_E_UNSUPPORTED_SERVICE.into());
            }
            let source: IMFMediaSource = self.to_interface();
            source.query(interface, object).ok()
        }
    }
}

impl IMFRateSupport_Impl for LoopSource_Impl {
    fn GetSlowestRate(
        &self,
        direction: MFRATE_DIRECTION,
        _thin: windows::core::BOOL,
    ) -> Result<f32> {
        if direction != MFRATE_FORWARD {
            return Err(MF_E_REVERSE_UNSUPPORTED.into());
        }
        Ok(RATES.0)
    }
    fn GetFastestRate(
        &self,
        direction: MFRATE_DIRECTION,
        _thin: windows::core::BOOL,
    ) -> Result<f32> {
        if direction != MFRATE_FORWARD {
            return Err(MF_E_REVERSE_UNSUPPORTED.into());
        }
        Ok(RATES.1)
    }
    fn IsRateSupported(
        &self,
        thin: windows::core::BOOL,
        rate: f32,
        nearest: *mut f32,
    ) -> Result<()> {
        let supported = rate.clamp(RATES.0, RATES.1);
        // SAFETY: an optional output of the caller.
        if let Some(nearest) = unsafe { nearest.as_mut() } {
            *nearest = supported;
        }
        if thin.as_bool() {
            Err(MF_E_THINNING_UNSUPPORTED.into())
        } else if supported == rate {
            Ok(())
        } else {
            Err(MF_E_UNSUPPORTED_RATE.into())
        }
    }
}

impl IMFRateControl_Impl for LoopSource_Impl {
    fn SetRate(&self, thin: windows::core::BOOL, rate: f32) -> Result<()> {
        self.IsRateSupported(thin, rate, std::ptr::null_mut())?;
        *self.rate.lock().unwrap() = rate;
        queue_event(&self.events, MESourceRateChanged, &PROPVARIANT::from(rate));
        Ok(())
    }
    fn GetRate(&self, thin: *mut windows::core::BOOL, rate: *mut f32) -> Result<()> {
        // SAFETY: optional outputs of the caller.
        unsafe {
            if let Some(thin) = thin.as_mut() {
                *thin = false.into();
            }
            if let Some(rate) = rate.as_mut() {
                *rate = *self.rate.lock().unwrap();
            }
        }
        Ok(())
    }
}

/// The endless form of one stream, and where it is.
pub struct Endless {
    source: IMFMediaSource,
    shared: Arc<Shared>,
}

impl Endless {
    /// `from` is where the first start goes in the file.
    pub fn new(timeline: Arc<Timeline>, index: usize, from: i64) -> Result<Self> {
        let kind = timeline.kind(index).clone();
        let shared = Arc::new(Shared {
            timeline,
            run: Mutex::new(None),
            target: AtomicI64::new(from),
            shift: AtomicI64::new(0),
            shifted: AtomicI64::new(0),
            index,
        });
        // SAFETY: plain object creation; the new objects keep what they are given.
        unsafe {
            let descriptor = MFCreateStreamDescriptor(0, &[Some(kind.clone())])?;
            descriptor
                .GetMediaTypeHandler()?
                .SetCurrentMediaType(&kind)?;
            let presentation = MFCreatePresentationDescriptor(Some(&[Some(descriptor.clone())]))?;
            presentation.SelectStream(0)?;
            presentation.SetUINT64(&MF_PD_DURATION, FOREVER as u64)?;
            let stream = ComObject::new(Stream {
                descriptor,
                events: MFCreateEventQueue()?,
                shared: shared.clone(),
                source: Mutex::new(None),
                work: Mutex::new(None),
            });
            let source = ComObject::new(LoopSource {
                events: MFCreateEventQueue()?,
                shared: shared.clone(),
                presentation,
                stream,
                state: Mutex::new(State::Stopped),
                known: AtomicBool::new(false),
                rate: Mutex::new(1.0),
            });
            let interface: IMFMediaSource = source.to_interface();
            *source.stream.source.lock().unwrap() = Some(interface.clone());
            Ok(Self {
                source: interface,
                shared,
            })
        }
    }

    pub fn source(&self) -> &IMFMediaSource {
        &self.source
    }

    /// End the threads. The engine normally has done so already.
    pub fn shutdown(&self) {
        // SAFETY: a live source; a second call only reports an error.
        unsafe {
            let _ = self.source.Shutdown();
        }
    }

    /// Length of one round, in 100 ns.
    pub fn length(&self) -> Result<i64> {
        self.shared.timeline.period()
    }

    /// Position in the file for a time of the engine in seconds.
    pub fn local(&self, time: f64) -> Result<i64> {
        let time = (time * SECOND as f64) as i64;
        let run = self.shared.run.lock().unwrap().clone();
        let base = match run {
            Some(run) => run.time - self.shared.local(&run)?,
            None => 0,
        };
        let base = base + self.shared.shifted.load(Ordering::Acquire);
        let position = time - base;
        // Until the first round is known, this is still the first pass through the file.
        // In particular, asking where to start sound must not open another picture decoder.
        Ok(match self.shared.timeline.period.get() {
            Some(period) => position.rem_euclid(*period),
            None => position.max(0),
        })
    }

    /// Make the next seek of the engine go to this position in the file.
    pub fn aim(&self, local: i64) {
        self.shared.target.store(local, Ordering::Release);
    }

    /// Move the next round, and all after it, by this much.
    pub fn shift(&self, time: i64) {
        self.shared.shift.store(time, Ordering::Release);
    }
}

/// A file that Media Foundation can take apart itself.
pub struct Native {
    path: HSTRING,
    kinds: Vec<IMFMediaType>,
    /// The stream number in the file of each kind.
    numbers: Vec<u32>,
    duration: i64,
    /// The format of decoded pictures, if they are to be decoded here, on the processor.
    decoded: Option<GUID>,
}
// SAFETY: media types are free-threaded and are not changed after `open`.
unsafe impl Send for Native {}
// SAFETY: as above.
unsafe impl Sync for Native {}

impl Native {
    /// With `decode` the picture comes decoded, which the processor does. Otherwise the engine
    /// decodes it on the graphics card.
    pub fn open(path: &str, decode: bool) -> Result<Self> {
        let path = HSTRING::from(path);
        let reader = reader(&path, decode)?;
        let (mut kinds, mut numbers) = (Vec::new(), Vec::new());
        // SAFETY: queries on a live reader; an unknown index ends the walk.
        let duration = unsafe {
            for video in [true, false] {
                for number in 0.. {
                    let Ok(kind) = reader.GetNativeMediaType(number, 0) else {
                        break;
                    };
                    let major = kind.GetGUID(&MF_MT_MAJOR_TYPE)?;
                    // The first stream of each sort, as mpv picks without a better hint.
                    if is_video(&kind) == video && (video || major == MFMediaType_Audio) {
                        kinds.push(kind);
                        numbers.push(number);
                        break;
                    }
                }
            }
            reader
                .GetPresentationAttribute(MF_SOURCE_READER_MEDIASOURCE.0 as u32, &MF_PD_DURATION)
                .and_then(|value| PropVariantToInt64(&value))
                .unwrap_or(0)
        };
        if kinds.first().is_none_or(|kind| !is_video(kind)) {
            return Err(MF_E_INVALIDMEDIATYPE.into());
        }
        let mut decoded = None;
        if decode {
            // A decoder offers the first only for more than 8 bits.
            let format = [MFVideoFormat_P010, MFVideoFormat_NV12]
                .into_iter()
                .find(|format| decode_to(&reader, numbers[PICTURE], format).is_ok())
                .ok_or(MF_E_INVALIDMEDIATYPE)?;
            let mut track = NativeTrack::new(&path, numbers[PICTURE], Some(format))?;
            // Only the first picture tells the real size of its memory.
            track.read()?;
            // SAFETY: a query on a live reader.
            kinds[PICTURE] = unsafe { track.reader.GetCurrentMediaType(track.number)? };
            decoded = Some(format);
        }
        Ok(Self {
            path,
            kinds,
            numbers,
            duration,
            decoded,
        })
    }
}

fn is_hdr(kind: &IMFMediaType) -> bool {
    // SAFETY: a query on a live media type.
    let transfer = unsafe { kind.GetUINT32(&MF_MT_TRANSFER_FUNCTION) }.unwrap_or(0) as i32;
    [MFVideoTransFunc_2084.0, MFVideoTransFunc_HLG.0].contains(&transfer)
}

fn decode_to(reader: &IMFSourceReader, number: u32, format: &GUID) -> Result<()> {
    // SAFETY: a live reader and a new media type.
    unsafe {
        let kind = MFCreateMediaType()?;
        kind.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)?;
        kind.SetGUID(&MF_MT_SUBTYPE, format)?;
        reader.SetStreamSelection(MF_SOURCE_READER_ALL_STREAMS.0 as u32, false)?;
        reader.SetStreamSelection(number, true)?;
        reader.SetCurrentMediaType(number, None, &kind)
    }
}

fn reader(path: &HSTRING, decode: bool) -> Result<IMFSourceReader> {
    // SAFETY: plain object creation. A byte stream keeps '#' and '%' in file names as they are.
    unsafe {
        let stream = MFCreateFile(
            MF_ACCESSMODE_READ,
            MF_OPENMODE_FAIL_IF_NOT_EXIST,
            MF_FILEFLAGS_NONE,
            path,
        )?;
        // The name tells the format where the content does not.
        if let Ok(attributes) = stream.cast::<IMFAttributes>() {
            attributes.SetString(&MF_BYTESTREAM_ORIGIN_NAME, path)?;
        }
        let mut attributes = None;
        MFCreateAttributes(&mut attributes, 1)?;
        let attributes = attributes.ok_or(E_POINTER)?;
        attributes.SetUINT32(&MF_READWRITE_DISABLE_CONVERTERS, u32::from(!decode))?;
        MFCreateSourceReaderFromByteStream(&stream, &attributes)
    }
}

impl Native {
    pub fn is_hdr(&self) -> bool {
        is_hdr(&self.kinds[PICTURE])
    }
}

impl Media for Native {
    fn kinds(&self) -> &[IMFMediaType] {
        &self.kinds
    }
    fn duration(&self) -> i64 {
        self.duration
    }
    fn open(&self, index: usize) -> Result<Box<dyn Track>> {
        let decoded = self.decoded.filter(|_| index == PICTURE);
        let track = NativeTrack::new(&self.path, self.numbers[index], decoded)?;
        Ok(Box::new(track))
    }
}

struct NativeTrack {
    path: HSTRING,
    reader: IMFSourceReader,
    number: u32,
    decoded: Option<GUID>,
    /// A WebM file without an index cannot, and its source never returns from a try.
    can_seek: bool,
    /// Something has been read, so the reader is no longer at the start.
    moved: bool,
    /// Samples before this are left out.
    from: i64,
}

impl NativeTrack {
    fn new(path: &HSTRING, number: u32, decoded: Option<GUID>) -> Result<Self> {
        let reader = reader(path, decoded.is_some())?;
        // SAFETY: a live reader and a stream number it reported.
        let abilities = unsafe {
            reader.SetStreamSelection(MF_SOURCE_READER_ALL_STREAMS.0 as u32, false)?;
            reader.SetStreamSelection(number, true)?;
            reader
                .GetPresentationAttribute(
                    MF_SOURCE_READER_MEDIASOURCE.0 as u32,
                    &MF_SOURCE_READER_MEDIASOURCE_CHARACTERISTICS,
                )
                .and_then(|value| PropVariantToUInt32(&value))
        };
        if let Some(format) = decoded {
            decode_to(&reader, number, &format)?;
        }
        let can_seek = abilities.is_ok_and(|a| a & MFMEDIASOURCE_CAN_SEEK.0 as u32 != 0);
        Ok(Self {
            path: path.clone(),
            reader,
            number,
            decoded,
            can_seek,
            moved: false,
            from: i64::MIN,
        })
    }

    fn start_over(&mut self) -> Result<()> {
        if self.moved {
            *self = Self::new(&self.path, self.number, self.decoded)?;
        }
        Ok(())
    }
}

impl Track for NativeTrack {
    fn read(&mut self) -> Result<Option<IMFSample>> {
        self.moved = true;
        loop {
            let (mut flags, mut sample) = (0, None);
            // SAFETY: writable outputs that live through the call.
            unsafe {
                self.reader.ReadSample(
                    self.number,
                    0,
                    None,
                    Some(&mut flags),
                    None,
                    Some(&mut sample),
                )?;
            }
            if sample.as_ref().is_some_and(|s| span(s).0 < self.from) {
                continue;
            }
            self.from = i64::MIN;
            if sample.is_some() || flags & MF_SOURCE_READERF_ENDOFSTREAM.0 as u32 != 0 {
                return Ok(sample);
            }
        }
    }

    fn seek(&mut self, time: i64) -> Result<()> {
        if self.can_seek {
            // SAFETY: the position is a valid 64 bit value in the default time format.
            return unsafe {
                self.reader
                    .SetCurrentPosition(&GUID::zeroed(), &PROPVARIANT::from(time))
            };
        }
        self.start_over()?;
        if time <= 0 {
            return Ok(());
        }
        let mut key = i64::MIN;
        while let Some(sample) = self.read()? {
            let start = span(&sample).0;
            if start > time {
                break;
            }
            // SAFETY: a query on a live sample.
            if unsafe { sample.GetUINT32(&MFSampleExtension_CleanPoint) }.is_ok_and(|c| c != 0) {
                key = start;
            }
        }
        self.start_over()?;
        self.from = key;
        Ok(())
    }
}

/// Gives the engine a source that was made here instead of one it finds itself.
#[windows_core::implement(IMFMediaEngineExtension)]
pub struct Extension(pub Mutex<Option<IMFMediaSource>>);

impl IMFMediaEngineExtension_Impl for Extension_Impl {
    fn CanPlayType(
        &self,
        _audio_only: windows::core::BOOL,
        _kind: &windows::core::BSTR,
    ) -> Result<MF_MEDIA_ENGINE_CANPLAY> {
        Ok(MF_MEDIA_ENGINE_CANPLAY_NOT_SUPPORTED)
    }

    fn BeginCreateObject(
        &self,
        _url: &windows::core::BSTR,
        _stream: Ref<IMFByteStream>,
        kind: MF_OBJECT_TYPE,
        cookie: windows::core::OutRef<IUnknown>,
        callback: Ref<IMFAsyncCallback>,
        state: Ref<IUnknown>,
    ) -> Result<()> {
        let _ = cookie.write(None);
        let source = self.0.lock().unwrap().clone();
        let Some(source) = source.filter(|_| kind == MF_OBJECT_MEDIASOURCE) else {
            return Err(MF_E_UNSUPPORTED_BYTESTREAM_TYPE.into());
        };
        // SAFETY: the result keeps what it is given; the engine's callback runs on a queue.
        unsafe {
            let result = MFCreateAsyncResult(
                &source.cast::<IUnknown>()?,
                callback.as_ref(),
                state.as_ref(),
            )?;
            result.SetStatus(S_OK)?;
            MFInvokeCallback(&result)
        }
    }

    fn CancelObjectCreation(&self, _cookie: Ref<IUnknown>) -> Result<()> {
        Ok(())
    }

    fn EndCreateObject(&self, result: Ref<IMFAsyncResult>) -> Result<IUnknown> {
        // SAFETY: the result made above, with its object.
        unsafe { result.ok()?.GetObject() }
    }
}
