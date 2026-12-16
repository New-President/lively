use std::{
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    thread::{self, JoinHandle, ThreadId},
    time::{Duration, Instant},
};

type Producer<T> = Box<dyn FnMut() -> Result<T, String> + Send>;
type Factory<T> = dyn Fn() -> Result<Producer<T>, String> + Send + Sync;
type CallbackFn<T> = dyn Fn(&T) + Send + Sync;
struct Callback<T> {
    run: Box<CallbackFn<T>>,
    active: AtomicBool,
    gate: Mutex<()>,
    owner: Mutex<Option<ThreadId>>,
}
impl<T> Callback<T> {
    fn new(run: impl Fn(&T) + Send + Sync + 'static) -> Self {
        Self {
            run: Box::new(run),
            active: AtomicBool::new(true),
            gate: Mutex::new(()),
            owner: Mutex::new(None),
        }
    }
    fn invoke(&self, value: &T) {
        let _guard = self.gate.lock().unwrap();
        if !self.active.load(Ordering::Acquire) {
            return;
        }
        *self.owner.lock().unwrap() = Some(thread::current().id());
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| (self.run)(value)));
        *self.owner.lock().unwrap() = None;
        if result.is_err() {
            self.active.store(false, Ordering::Release);
        }
    }
    fn stop(&self) {
        self.active.store(false, Ordering::Release);
        if *self.owner.lock().unwrap() == Some(thread::current().id()) {
            return;
        }
        let _guard = self.gate.lock().unwrap();
    }
}
enum Delivery<T> {
    Receiver(mpsc::Sender<T>),
    Callback(Arc<Callback<T>>),
}
impl<T: Clone> Delivery<T> {
    fn send(&self, value: &T) {
        match self {
            Self::Receiver(tx) => {
                let _ = tx.send(value.clone());
            }
            Self::Callback(cb) => cb.invoke(value),
        }
    }
}
type Sink<T> = (u64, Arc<Delivery<T>>);
type Worker = Option<(mpsc::Sender<()>, JoinHandle<()>)>;
/// Drops unsubscribe and wait for any callback in progress. A self-unsubscribing
/// callback may finish its current invocation, but cannot be invoked again.
/// Callbacks execute synchronously on the producer worker and must return quickly.
/// Unwind panics disable that callback and are caught so other sinks continue.
/// With panic=abort (workspace release profile), a panic terminates the process.
pub struct CallbackSubscription<T> {
    slot: Arc<Callback<T>>,
    remove: Option<Box<dyn FnOnce() + Send + Sync>>,
}
impl<T> Drop for CallbackSubscription<T> {
    fn drop(&mut self) {
        self.slot.stop();
        if let Some(remove) = self.remove.take() {
            remove();
        }
    }
}
struct State<T> {
    next: u64,
    sinks: Arc<Vec<Sink<Result<T, String>>>>,
    worker: Worker,
    paused: bool,
}
/// One sampler worker, created on first subscription and joined on last removal.
pub struct Source<T> {
    state: Arc<Mutex<State<T>>>,
    factory: Arc<Factory<T>>,
    interval: Duration,
}
pub struct Subscription<T> {
    pub receiver: mpsc::Receiver<Result<T, String>>,
    id: u64,
    source: Source<T>,
}
impl<T> Clone for Source<T> {
    fn clone(&self) -> Self {
        Self {
            state: self.state.clone(),
            factory: self.factory.clone(),
            interval: self.interval,
        }
    }
}
impl<T: Clone + Send + 'static> Source<T> {
    pub fn new(
        interval: Duration,
        factory: impl Fn() -> Result<Producer<T>, String> + Send + Sync + 'static,
    ) -> Self {
        assert!(!interval.is_zero());
        Self {
            state: Arc::new(Mutex::new(State {
                next: 0,
                sinks: Arc::new(vec![]),
                worker: None,
                paused: false,
            })),
            factory: Arc::new(factory),
            interval,
        }
    }
    fn insert(&self, sink: Delivery<Result<T, String>>) -> u64 {
        let mut s = self.state.lock().unwrap();
        let id = s.next;
        s.next += 1;
        Arc::make_mut(&mut s.sinks).push((id, Arc::new(sink)));
        if !s.paused {
            self.start(&mut s);
        }
        id
    }
    pub fn subscribe(&self) -> Subscription<T> {
        let (tx, receiver) = mpsc::channel();
        let id = self.insert(Delivery::Receiver(tx));
        Subscription {
            receiver,
            id,
            source: self.clone(),
        }
    }
    /// See CallbackSubscription for execution, drop and panic guarantees.
    pub fn subscribe_with(
        &self,
        callback: impl Fn(&Result<T, String>) + Send + Sync + 'static,
    ) -> CallbackSubscription<Result<T, String>> {
        let slot = Arc::new(Callback::new(callback));
        let id = self.insert(Delivery::Callback(slot.clone()));
        let state = self.state.clone();
        CallbackSubscription {
            slot,
            remove: Some(Box::new(move || remove_polled(&state, id))),
        }
    }
    fn start(&self, s: &mut State<T>) {
        if s.worker.is_some() || s.sinks.is_empty() {
            return;
        }
        let (tx, rx) = mpsc::channel();
        let weak = Arc::downgrade(&self.state);
        let factory = self.factory.clone();
        let interval = self.interval;
        s.worker = Some((
            tx,
            thread::spawn(move || {
                let emit = |value: &Result<T, String>| {
                    if let Some(s) = weak.upgrade() {
                        let sinks = s.lock().unwrap().sinks.clone();
                        for (_, sink) in sinks.iter() {
                            sink.send(value);
                        }
                    }
                };
                let mut producer = match factory() {
                    Ok(p) => p,
                    Err(e) => {
                        emit(&Err(e));
                        return;
                    }
                };
                let mut deadline = Instant::now() + interval;
                while rx.recv_timeout(deadline.saturating_duration_since(Instant::now()))
                    == Err(mpsc::RecvTimeoutError::Timeout)
                {
                    emit(&producer());
                    deadline += interval;
                    while deadline <= Instant::now() {
                        deadline += interval;
                    }
                }
            }),
        ));
    }
    pub fn pause(&self) {
        let w = {
            let mut s = self.state.lock().unwrap();
            s.paused = true;
            s.worker.take()
        };
        join(w);
    }
    pub fn resume(&self) {
        let mut s = self.state.lock().unwrap();
        s.paused = false;
        self.start(&mut s);
    }
    pub fn stop(&self) {
        self.pause();
    }
}
fn remove_polled<T>(state: &Arc<Mutex<State<T>>>, id: u64) {
    let w = {
        let mut s = state.lock().unwrap();
        Arc::make_mut(&mut s.sinks).retain(|(i, _)| *i != id);
        if s.sinks.is_empty() {
            s.worker.take()
        } else {
            None
        }
    };
    join(w);
}
impl<T> Drop for Subscription<T> {
    fn drop(&mut self) {
        remove_polled(&self.source.state, self.id);
    }
}
fn join(w: Worker) {
    if let Some((tx, worker)) = w {
        let _ = tx.send(());
        if worker.thread().id() != thread::current().id() {
            let _ = worker.join();
        }
    }
}

/// Event-driven source with the same demand and callback lifetime guarantees.
pub struct EventSource<T> {
    state: Arc<Mutex<EventState<T>>>,
    run: Arc<EventRun<T>>,
}
type EventRun<T> = dyn Fn(StopSignal, Box<dyn Fn(T) + Send>) + Send + Sync;
struct EventState<T> {
    next: u64,
    sinks: Arc<Vec<Sink<T>>>,
    paused: bool,
    worker: Worker,
}
pub struct EventSubscription<T> {
    pub receiver: mpsc::Receiver<T>,
    id: u64,
    source: EventSource<T>,
}
impl<T> Clone for EventSource<T> {
    fn clone(&self) -> Self {
        Self {
            state: self.state.clone(),
            run: self.run.clone(),
        }
    }
}
impl<T: Clone + Send + 'static> EventSource<T> {
    pub fn new(run: impl Fn(StopSignal, Box<dyn Fn(T) + Send>) + Send + Sync + 'static) -> Self {
        Self {
            state: Arc::new(Mutex::new(EventState {
                next: 0,
                sinks: Arc::new(vec![]),
                paused: false,
                worker: None,
            })),
            run: Arc::new(run),
        }
    }
    fn insert(&self, sink: Delivery<T>) -> u64 {
        let mut s = self.state.lock().unwrap();
        let id = s.next;
        s.next += 1;
        Arc::make_mut(&mut s.sinks).push((id, Arc::new(sink)));
        if !s.paused {
            self.start(&mut s);
        }
        id
    }
    pub fn subscribe(&self) -> EventSubscription<T> {
        let (tx, receiver) = mpsc::channel();
        let id = self.insert(Delivery::Receiver(tx));
        EventSubscription {
            receiver,
            id,
            source: self.clone(),
        }
    }
    /// Invokes callback on the producer worker, borrowing the event without cloning.
    /// Audio frames incur no allocation or copy per callback subscriber.
    pub fn subscribe_with(
        &self,
        callback: impl Fn(&T) + Send + Sync + 'static,
    ) -> CallbackSubscription<T> {
        let slot = Arc::new(Callback::new(callback));
        let id = self.insert(Delivery::Callback(slot.clone()));
        let state = self.state.clone();
        CallbackSubscription {
            slot,
            remove: Some(Box::new(move || remove_event(&state, id))),
        }
    }
    fn start(&self, s: &mut EventState<T>) {
        if s.worker.is_some() || s.sinks.is_empty() {
            return;
        }
        let (tx, rx) = mpsc::channel();
        let signal = StopSignal {
            receiver: rx,
            sender: tx.clone(),
        };
        let weak = Arc::downgrade(&self.state);
        let run = self.run.clone();
        s.worker = Some((
            tx,
            thread::spawn(move || {
                run(
                    signal,
                    Box::new(move |value| {
                        if let Some(s) = weak.upgrade() {
                            let sinks = s.lock().unwrap().sinks.clone();
                            for (_, sink) in sinks.iter() {
                                sink.send(&value);
                            }
                        }
                    }),
                )
            }),
        ));
    }
    pub fn pause(&self) {
        let w = {
            let mut s = self.state.lock().unwrap();
            s.paused = true;
            s.worker.take()
        };
        join(w);
    }
    pub fn resume(&self) {
        let mut s = self.state.lock().unwrap();
        s.paused = false;
        self.start(&mut s);
    }
    pub fn stop(&self) {
        self.pause();
    }
}
fn remove_event<T>(state: &Arc<Mutex<EventState<T>>>, id: u64) {
    let w = {
        let mut s = state.lock().unwrap();
        Arc::make_mut(&mut s.sinks).retain(|(i, _)| *i != id);
        if s.sinks.is_empty() {
            s.worker.take()
        } else {
            None
        }
    };
    join(w);
}
impl<T> Drop for EventSubscription<T> {
    fn drop(&mut self) {
        remove_event(&self.source.state, self.id);
    }
}
/// Stop handle passed only to event drivers.
pub struct StopSignal {
    receiver: mpsc::Receiver<()>,
    sender: mpsc::Sender<()>,
}
pub(crate) struct StopBridge {
    sender: mpsc::Sender<()>,
    finished: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}
impl StopBridge {
    pub(crate) fn new(stop: StopSignal, callback: impl FnOnce() + Send + 'static) -> Self {
        let finished = Arc::new(AtomicBool::new(false));
        let flag = finished.clone();
        let thread = thread::spawn(move || {
            let _ = stop.receiver.recv();
            flag.store(true, Ordering::Release);
            callback();
        });
        Self {
            sender: stop.sender,
            finished,
            thread: Some(thread),
        }
    }
    pub(crate) fn finished(&self) -> bool {
        self.finished.load(Ordering::Acquire)
    }
}
impl Drop for StopBridge {
    fn drop(&mut self) {
        let _ = self.sender.send(());
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn lifecycle() {
        let s = Source::new(Duration::from_millis(2), || Ok(Box::new(|| Ok(42))));
        assert!(s.state.lock().unwrap().worker.is_none());
        let a = s.subscribe();
        let b = s.subscribe();
        assert_eq!(
            a.receiver
                .recv_timeout(Duration::from_secs(2))
                .unwrap()
                .unwrap(),
            42
        );
        drop(a);
        s.pause();
        assert!(s.state.lock().unwrap().worker.is_none());
        s.resume();
        drop(b);
        assert!(s.state.lock().unwrap().worker.is_none());
    }
    #[test]
    fn initialization_and_resources_follow_demand() {
        use std::sync::atomic::AtomicUsize;
        struct Resource(Arc<AtomicUsize>);
        impl Drop for Resource {
            fn drop(&mut self) {
                self.0.fetch_sub(1, Ordering::SeqCst);
            }
        }
        let live = Arc::new(AtomicUsize::new(0));
        let starts = Arc::new(AtomicUsize::new(0));
        let resources = live.clone();
        let initializations = starts.clone();
        let s = Source::new(Duration::from_millis(2), move || {
            assert_eq!(resources.fetch_add(1, Ordering::SeqCst), 0);
            let resource = Resource(resources.clone());
            let generation = initializations.fetch_add(1, Ordering::SeqCst) + 1;
            Ok(Box::new(move || {
                let _keep_alive = &resource;
                Ok(generation)
            }))
        });
        s.resume();
        assert_eq!(starts.load(Ordering::SeqCst), 0);
        let a = s.subscribe();
        assert_eq!(
            a.receiver.recv_timeout(Duration::from_secs(2)).unwrap(),
            Ok(1)
        );
        let b = s.subscribe();
        assert_eq!(
            b.receiver.recv_timeout(Duration::from_secs(2)).unwrap(),
            Ok(1)
        );
        drop(a);
        assert_eq!(live.load(Ordering::SeqCst), 1);
        assert_eq!(starts.load(Ordering::SeqCst), 1);
        s.pause();
        assert_eq!(live.load(Ordering::SeqCst), 0);
        // Discard samples already queued before pause; resume creates a new
        // native-resource generation instead of retaining inactive resources.
        while b.receiver.try_recv().is_ok() {}
        s.resume();
        assert_eq!(
            b.receiver.recv_timeout(Duration::from_secs(2)).unwrap(),
            Ok(2)
        );
        drop(b);
        assert_eq!(live.load(Ordering::SeqCst), 0);
        s.resume();
        assert_eq!(starts.load(Ordering::SeqCst), 2);
        assert_eq!(live.load(Ordering::SeqCst), 0);
    }
    #[test]
    fn event_cleanup_and_pause() {
        let live = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let count = live.clone();
        let s = EventSource::new(move |stop, emit| {
            count.fetch_add(1, Ordering::SeqCst);
            emit(7);
            let _ = stop.receiver.recv();
            count.fetch_sub(1, Ordering::SeqCst);
        });
        assert_eq!(live.load(Ordering::SeqCst), 0);
        let a = s.subscribe();
        assert_eq!(a.receiver.recv_timeout(Duration::from_secs(2)).unwrap(), 7);
        s.pause();
        assert_eq!(live.load(Ordering::SeqCst), 0);
        s.resume();
        assert_eq!(a.receiver.recv_timeout(Duration::from_secs(2)).unwrap(), 7);
        drop(a);
        assert_eq!(live.load(Ordering::SeqCst), 0);
    }
    #[test]
    fn callback_thread_panic_and_unsubscribe() {
        let s = Source::new(Duration::from_millis(2), || Ok(Box::new(|| Ok(42))));
        let bad = s.subscribe_with(|_| panic!("intentional subscriber panic"));
        let (tx, rx) = mpsc::channel();
        let good = s.subscribe_with(move |value| {
            tx.send((thread::current().id(), value.clone())).unwrap();
        });
        let (id, value) = rx.recv_timeout(Duration::from_secs(2)).unwrap();
        assert_ne!(id, thread::current().id());
        assert_eq!(value, Ok(42));
        drop(bad);
        drop(good);
        assert!(s.state.lock().unwrap().worker.is_none());
    }
    #[test]
    fn callback_can_drop_itself() {
        let s = Source::new(Duration::from_millis(10), || Ok(Box::new(|| Ok(1))));
        let holder = Arc::new(Mutex::new(None));
        let h = holder.clone();
        let (tx, rx) = mpsc::channel();
        let mut guard = holder.lock().unwrap();
        let sub = s.subscribe_with(move |_| {
            let sub = h.lock().unwrap().take();
            drop(sub);
            tx.send(()).unwrap();
        });
        *guard = Some(sub);
        drop(guard);
        rx.recv_timeout(Duration::from_secs(2)).unwrap();
        assert!(s.state.lock().unwrap().worker.is_none());
    }
    #[test]
    fn drop_waits_for_callback() {
        let s = Source::new(Duration::from_millis(2), || Ok(Box::new(|| Ok(1))));
        let (tx, rx) = mpsc::channel();
        let (go, wait) = mpsc::channel();
        let wait = Mutex::new(wait);
        let sub = s.subscribe_with(move |_| {
            tx.send(()).unwrap();
            wait.lock().unwrap().recv().unwrap();
        });
        rx.recv_timeout(Duration::from_secs(2)).unwrap();
        let (done, finished) = mpsc::channel();
        let slot = sub.slot.clone();
        let thread = thread::spawn(move || {
            drop(sub);
            done.send(()).unwrap();
        });
        // The dropping thread may not run within a fixed sleep under load.
        // Wait until it has disabled future invocations before releasing this
        // one, otherwise the callback can start a second blocking invocation.
        let deadline = Instant::now() + Duration::from_secs(2);
        while slot.active.load(Ordering::Acquire) {
            assert!(Instant::now() < deadline);
            thread::yield_now();
        }
        assert_eq!(finished.try_recv(), Err(mpsc::TryRecvError::Empty));
        go.send(()).unwrap();
        finished.recv_timeout(Duration::from_secs(2)).unwrap();
        thread.join().unwrap();
    }
    #[test]
    fn event_callback_borrows_and_survives_panic() {
        let s = EventSource::new(move |stop, emit| {
            emit([2.; 128]);
            let _ = stop.receiver.recv();
        });
        let (tx, rx) = mpsc::channel();
        let sub = s.subscribe_with(move |frame| {
            tx.send((thread::current().id(), frame[127])).unwrap();
        });
        let (id, value) = rx.recv_timeout(Duration::from_secs(2)).unwrap();
        assert_ne!(id, thread::current().id());
        assert_eq!(value, 2.);
        s.pause();
        s.resume();
        assert_eq!(rx.recv_timeout(Duration::from_secs(2)).unwrap().1, 2.);
        drop(sub);
        assert!(s.state.lock().unwrap().worker.is_none());
    }
}
