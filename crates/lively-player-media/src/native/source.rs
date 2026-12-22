//! A media source that plays a file again and again on one time line that never ends, so the
//! media engine never sees the end, never seeks and never empties its decoder. Each stream reads
//! the file on its own, without decoding it.

use std::sync::atomic::{AtomicI64, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex, OnceLock};
use windows::Win32::Foundation::{E_POINTER, S_OK};
use windows::Win32::Media::MediaFoundation::*;
use windows::Win32::System::Com::StructuredStorage::{PROPVARIANT, PropVariantToInt64};
use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx, CoUninitialize};
use windows::Win32::System::Variant::VT_EMPTY;
use windows::core::{GUID, HRESULT, IUnknown, Interface, Ref, Result};
use windows_core::{ComObject, IUnknownImpl};

/// 100 nanosecond units in a second.
pub const SECOND: i64 = 10_000_000;
/// What the engine is told instead of the real length: 1000 years.
const FOREVER: i64 = 1000 * 365 * 24 * 3600 * SECOND;
/// Sound may last this much longer than the picture without making the loop longer.
const SOUND_TAIL: i64 = SECOND / 4;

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

/// One start of the source: where it lies on the two time lines, and how long a round takes.
struct Run {
    /// Time on the endless line to start from.
    time: i64,
    /// Position in the file to start from, if a seek asked for one.
    target: Option<i64>,
    /// The run before, to go on from where that one was.
    before: Option<Arc<Run>>,
    /// Sound is played, so it may decide the length.
    sound: bool,
    /// Position in the file that is played at `time`. Finding it can mean reading the file, which
    /// must not happen on the engine's threads, so the first stream that needs it does that.
    local: OnceLock<i64>,
    period: OnceLock<i64>,
}

struct Shared {
    media: Arc<dyn Media>,
    /// Time of the first picture in the file, which becomes 0.
    origin: OnceLock<i64>,
    /// End of the last picture, from the origin.
    end: OnceLock<i64>,
    run: Mutex<Option<Arc<Run>>>,
    /// Where the next seek goes in the file, or -1.
    target: AtomicI64,
}

impl Shared {
    fn origin(&self) -> Result<i64> {
        if let Some(origin) = self.origin.get() {
            return Ok(*origin);
        }
        let first = self.media.open(0)?.read()?;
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
        let mut track = self.media.open(0)?;
        track.seek((self.media.duration() - SECOND / 2).max(0))?;
        let mut end = 0;
        while let Some(sample) = track.read()? {
            end = end.max(span(&sample).1 - origin);
        }
        Ok(*self.end.get_or_init(|| end))
    }

    fn local(&self, run: &Run) -> Result<i64> {
        if let Some(local) = run.local.get() {
            return Ok(*local);
        }
        let local = match (&run.target, &run.before) {
            (Some(target), _) => (*target).min(run.time),
            (None, Some(before)) => {
                let base = before.time - self.local(before)?;
                (run.time - base).rem_euclid(self.period(before)?)
            }
            (None, None) if run.time > 0 => {
                run.time.rem_euclid(self.media.duration().max(SECOND / 100))
            }
            (None, None) => 0,
        };
        Ok(*run.local.get_or_init(|| local))
    }

    fn period(&self, run: &Run) -> Result<i64> {
        if let Some(period) = run.period.get() {
            return Ok(*period);
        }
        let end = self.end()?;
        let longest = self.media.duration();
        let period = if run.sound && longest - end > SOUND_TAIL {
            longest
        } else {
            end
        };
        // A file without lengths still has to move forward.
        Ok(*run.period.get_or_init(|| period.max(SECOND / 100)))
    }
}

/// Moves samples of one stream to the endless line.
struct Loop {
    shared: Arc<Shared>,
    index: usize,
    track: Option<Box<dyn Track>>,
    run: Option<Arc<Run>>,
    base: i64,
    /// Furthest end seen in this round.
    end: i64,
}

impl Loop {
    fn start(&mut self, run: Arc<Run>) -> Result<()> {
        let mut track = match self.track.take() {
            Some(track) => track,
            None => self.shared.media.open(self.index)?,
        };
        let origin = self.shared.origin()?;
        let local = self.shared.local(&run)?;
        track.seek(if local == 0 { 0 } else { local + origin })?;
        self.track = Some(track);
        self.base = run.time - local;
        self.end = 0;
        self.run = Some(run);
        Ok(())
    }

    fn next(&mut self) -> Result<Option<IMFSample>> {
        let (Some(track), Some(run)) = (self.track.as_mut(), self.run.as_ref()) else {
            return Ok(None);
        };
        let origin = self.shared.origin()?;
        let mut rewound = false;
        loop {
            let sample = track.read()?;
            let Some(sample) = sample else {
                if rewound {
                    // Nothing in the whole file: this stream has no samples.
                    return Ok(None);
                }
                if self.index == 0 && self.end > 0 {
                    let _ = self.shared.end.set(self.end);
                }
                self.base += self.shared.period(run)?;
                self.end = 0;
                track.seek(0)?;
                rewound = true;
                continue;
            };
            let (start, end) = span(&sample);
            let (start, end) = (start - origin, end - origin);
            // Pictures before the first key frame need one that is not there. Sound that would
            // run past the end of the round is left out.
            if start < 0 && self.index == 0 {
                continue;
            }
            if self.index != 0 && start >= self.shared.period(run)? {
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
    index: usize,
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
                    index: self.index,
                    track: None,
                    run: None,
                    base: 0,
                    end: 0,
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
    streams: Vec<ComObject<Stream>>,
    /// The state, and which streams have been given to the listener and are selected.
    state: Mutex<(State, Vec<(bool, bool)>)>,
    rate: Mutex<f32>,
}

impl LoopSource {
    fn running(&self) -> Result<std::sync::MutexGuard<'_, (State, Vec<(bool, bool)>)>> {
        let state = self.state.lock().unwrap();
        if state.0 == State::Shut {
            return Err(MF_E_SHUTDOWN.into());
        }
        Ok(state)
    }

    fn announce(&self, state: &[(bool, bool)], event: MF_EVENT_TYPE) -> Result<()> {
        for (stream, _) in self.streams.iter().zip(state).filter(|(_, s)| s.1) {
            stream.send(Work::Event(event))?;
        }
        Ok(())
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
        let mut selected = vec![false; self.streams.len()];
        // SAFETY: queries on a live descriptor.
        unsafe {
            for at in 0..presentation.GetStreamDescriptorCount()? {
                let (mut on, mut descriptor) = Default::default();
                presentation.GetStreamDescriptorByIndex(at, &mut on, &mut descriptor)?;
                let index = descriptor.ok_or(E_POINTER)?.GetStreamIdentifier()? as usize;
                *selected.get_mut(index).ok_or(MF_E_INVALIDSTREAMNUMBER)? = on.as_bool();
            }
        }
        let resumes = time.is_none() && state.0 == State::Paused;
        let seeks = time.is_some() && state.0 != State::Stopped;
        let run = if resumes {
            None
        } else {
            let target = self.shared.target.swap(-1, Ordering::AcqRel);
            let mut run = self.shared.run.lock().unwrap();
            let before = run.take().map(|run| {
                // Once a run knows its own place it does not need the one before.
                match (run.local.get(), &run.before) {
                    (Some(local), Some(_)) => Arc::new(Run {
                        time: run.time,
                        target: None,
                        before: None,
                        sound: run.sound,
                        local: OnceLock::from(*local),
                        period: run.period.clone(),
                    }),
                    _ => run,
                }
            });
            let next = Arc::new(Run {
                time: time.unwrap_or(0),
                target: (target >= 0).then_some(target),
                before,
                sound: selected.iter().skip(1).any(|on| *on),
                local: OnceLock::new(),
                period: OnceLock::new(),
            });
            *run = Some(next.clone());
            Some(next)
        };
        for ((stream, on), known) in self.streams.iter().zip(&selected).zip(&mut state.1) {
            if *on {
                let event = if known.0 {
                    MEUpdatedStream
                } else {
                    MENewStream
                };
                let interface: IMFMediaStream = stream.to_interface();
                // SAFETY: the queue keeps its own reference to the stream.
                unsafe {
                    self.events.QueueEventParamUnk(
                        event.0 as u32,
                        &GUID::zeroed(),
                        S_OK,
                        &interface,
                    )?;
                }
                known.0 = true;
            }
            known.1 = *on;
        }
        state.0 = State::Started;
        let value = time.map_or_else(PROPVARIANT::default, PROPVARIANT::from);
        queue_event(
            &self.events,
            if seeks {
                MESourceSeeked
            } else {
                MESourceStarted
            },
            &value,
        );
        for (stream, _) in self.streams.iter().zip(&selected).filter(|(_, on)| **on) {
            stream.send(match &run {
                Some(run) => Work::Start {
                    run: run.clone(),
                    event: if seeks {
                        MEStreamSeeked
                    } else {
                        MEStreamStarted
                    },
                },
                None => Work::Event(MEStreamStarted),
            })?;
        }
        Ok(())
    }

    fn Stop(&self) -> Result<()> {
        let mut state = self.running()?;
        state.0 = State::Stopped;
        self.announce(&state.1, MEStreamStopped)?;
        queue_event(&self.events, MESourceStopped, &PROPVARIANT::default());
        Ok(())
    }

    fn Pause(&self) -> Result<()> {
        let mut state = self.running()?;
        if state.0 != State::Started {
            return Err(MF_E_INVALID_STATE_TRANSITION.into());
        }
        state.0 = State::Paused;
        self.announce(&state.1, MEStreamPaused)?;
        queue_event(&self.events, MESourcePaused, &PROPVARIANT::default());
        Ok(())
    }

    fn Shutdown(&self) -> Result<()> {
        self.running()?.0 = State::Shut;
        for stream in &self.streams {
            stream.shutdown();
        }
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

/// The endless form of a file, and where it is.
pub struct Endless {
    source: IMFMediaSource,
    shared: Arc<Shared>,
}

impl Endless {
    /// With `sound` false the engine starts without the sound stream.
    pub fn new(media: Arc<dyn Media>, sound: bool) -> Result<Self> {
        let shared = Arc::new(Shared {
            media: media.clone(),
            origin: OnceLock::new(),
            end: OnceLock::new(),
            run: Mutex::new(None),
            target: AtomicI64::new(-1),
        });
        let mut streams = Vec::new();
        let mut descriptors = Vec::new();
        // SAFETY: plain object creation; the new objects keep what they are given.
        unsafe {
            for (index, kind) in media.kinds().iter().enumerate() {
                let descriptor = MFCreateStreamDescriptor(index as u32, &[Some(kind.clone())])?;
                descriptor
                    .GetMediaTypeHandler()?
                    .SetCurrentMediaType(kind)?;
                descriptors.push(Some(descriptor.clone()));
                streams.push(ComObject::new(Stream {
                    index,
                    descriptor,
                    events: MFCreateEventQueue()?,
                    shared: shared.clone(),
                    source: Mutex::new(None),
                    work: Mutex::new(None),
                }));
            }
            let presentation = MFCreatePresentationDescriptor(Some(&descriptors))?;
            for index in 0..descriptors.len() {
                if index == 0 || sound {
                    presentation.SelectStream(index as u32)?;
                } else {
                    presentation.DeselectStream(index as u32)?;
                }
            }
            presentation.SetUINT64(&MF_PD_DURATION, FOREVER as u64)?;
            let state = Mutex::new((State::Stopped, vec![(false, false); streams.len()]));
            let source = ComObject::new(LoopSource {
                events: MFCreateEventQueue()?,
                shared: shared.clone(),
                presentation,
                streams,
                state,
                rate: Mutex::new(1.0),
            });
            let interface: IMFMediaSource = source.to_interface();
            for stream in &source.streams {
                *stream.source.lock().unwrap() = Some(interface.clone());
            }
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
    pub fn length(&self) -> i64 {
        let run = self.shared.run.lock().unwrap().clone();
        run.and_then(|run| self.shared.period(&run).ok())
            .unwrap_or_else(|| self.shared.media.duration())
    }

    /// Position in the file for a time of the engine.
    pub fn local(&self, time: i64) -> i64 {
        let length = self.length().max(1);
        let run = self.shared.run.lock().unwrap().clone();
        let base = run.map_or(0, |run| run.time - self.shared.local(&run).unwrap_or(0));
        (time - base).rem_euclid(length)
    }

    /// Make the next seek of the engine go to this position in the file.
    pub fn aim(&self, local: i64) {
        self.shared.target.store(local, Ordering::Release);
    }
}

/// A file that Media Foundation can take apart itself.
pub struct Native {
    path: windows::core::HSTRING,
    kinds: Vec<IMFMediaType>,
    /// The stream number in the file of each kind.
    numbers: Vec<u32>,
    duration: i64,
}
// SAFETY: media types are free-threaded and are not changed after `open`.
unsafe impl Send for Native {}
// SAFETY: as above.
unsafe impl Sync for Native {}

impl Native {
    pub fn open(path: &str) -> Result<Self> {
        let path = windows::core::HSTRING::from(path);
        let reader = reader(&path)?;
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
        Ok(Self {
            path,
            kinds,
            numbers,
            duration,
        })
    }
}

fn reader(path: &windows::core::HSTRING) -> Result<IMFSourceReader> {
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
        attributes.SetUINT32(&MF_READWRITE_DISABLE_CONVERTERS, 1)?;
        MFCreateSourceReaderFromByteStream(&stream, &attributes)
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
        let reader = reader(&self.path)?;
        let number = self.numbers[index];
        // SAFETY: a live reader and a stream number it reported.
        unsafe {
            reader.SetStreamSelection(MF_SOURCE_READER_ALL_STREAMS.0 as u32, false)?;
            reader.SetStreamSelection(number, true)?;
        }
        Ok(Box::new(NativeTrack { reader, number }))
    }
}

struct NativeTrack {
    reader: IMFSourceReader,
    number: u32,
}

impl Track for NativeTrack {
    fn read(&mut self) -> Result<Option<IMFSample>> {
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
            if sample.is_some() || flags & MF_SOURCE_READERF_ENDOFSTREAM.0 as u32 != 0 {
                return Ok(sample);
            }
        }
    }

    fn seek(&mut self, time: i64) -> Result<()> {
        // SAFETY: the position is a valid 64 bit value in the default time format.
        unsafe {
            self.reader
                .SetCurrentPosition(&GUID::zeroed(), &PROPVARIANT::from(time))
        }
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
