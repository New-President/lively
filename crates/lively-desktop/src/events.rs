//! Window hooks that forward scalar messages to the core; callbacks never act themselves.
use std::{
    cell::{Cell, RefCell},
    collections::HashMap,
    marker::PhantomData,
    rc::Rc,
};
use windows::Win32::{
    Foundation::*,
    UI::{Accessibility::*, WindowsAndMessaging::*},
};
thread_local! {static WATCHES:RefCell<HashMap<usize,(HWND,HWND,u32)>>=RefCell::new(HashMap::new());}
unsafe extern "system" fn destroyed(
    hook: HWINEVENTHOOK,
    _: u32,
    window: HWND,
    object: i32,
    child: i32,
    _: u32,
    _: u32,
) {
    if object != OBJID_WINDOW.0 || child != 0 {
        return;
    }
    WATCHES.with(|w| {
        if let Some(&(worker, target, message)) = w.borrow().get(&(hook.0 as usize))
            && worker == window
        {
            // SAFETY: Notification contains scalar HWND identity only; target is a borrowed message window.
            unsafe {
                let _ = PostMessageW(Some(target), message, WPARAM(window.0 as usize), LPARAM(0));
            }
        }
    });
}
pub struct WorkerWatch {
    hook: HWINEVENTHOOK,
    _thread: PhantomData<Rc<()>>,
}
/// Register the replacement before releasing the previous hook. Kept generic so
/// fake window trees can exercise successive destruction/recreation cycles.
pub struct WorkerSubscription<T> {
    current: Option<(usize, T)>,
}
impl<T> Default for WorkerSubscription<T> {
    fn default() -> Self {
        Self { current: None }
    }
}
impl<T> WorkerSubscription<T> {
    pub fn bind<E>(
        &mut self,
        window: usize,
        register: impl FnOnce(usize) -> Result<T, E>,
    ) -> Result<(), E> {
        let next = register(window)?;
        self.current = Some((window, next));
        Ok(())
    }
    pub fn window(&self) -> Option<usize> {
        self.current.as_ref().map(|(window, _)| *window)
    }
}
impl WorkerWatch {
    /// Explicit Explorer hook. The target must pump messages on this thread.
    pub fn register(worker: HWND, target: HWND, message: u32) -> windows::core::Result<Self> {
        let mut pid = 0;
        // SAFETY: a read-only query that writes the process id into a local variable. The window
        // can only be destroyed by its own thread, so the rest of Explorer stays silent.
        let thread = unsafe { GetWindowThreadProcessId(worker, Some(&mut pid)) };
        if thread == 0 {
            return Err(windows::core::Error::from_thread());
        }
        // SAFETY: Out-of-context hook runs on the registering thread. The callback retains no pointers.
        let hook = unsafe {
            SetWinEventHook(
                EVENT_OBJECT_DESTROY,
                EVENT_OBJECT_DESTROY,
                None,
                Some(destroyed),
                pid,
                thread,
                WINEVENT_OUTOFCONTEXT,
            )
        };
        if hook.0.is_null() {
            return Err(windows::core::Error::from_thread());
        }
        WATCHES.with(|w| {
            w.borrow_mut()
                .insert(hook.0 as usize, (worker, target, message))
        });
        Ok(Self {
            hook,
            _thread: PhantomData,
        })
    }
}
impl Drop for WorkerWatch {
    fn drop(&mut self) {
        WATCHES.with(|w| w.borrow_mut().remove(&(self.hook.0 as usize)));
        // SAFETY: The non-Send guard unhooks its exclusively owned hook on the registering thread.
        unsafe {
            let _ = UnhookWinEvent(self.hook);
        }
    }
}

/// Events that say nothing about a window, such as a blinking caret, tell anyway after this
/// many, so that a program full of them cannot keep the thread busy.
const NOISE: u32 = 32;

/// Whom to tell about the next change, and the noise that may still be ignored.
#[derive(Clone, Copy)]
struct Listener {
    target: HWND,
    message: u32,
    noise: u32,
}
thread_local! {
    static LISTENER: Cell<Option<Listener>> = const { Cell::new(None) };
    static REPORTED_FRONT: Cell<Option<HWND>> = const { Cell::new(None) };
}

unsafe extern "system" fn changed(
    _: HWINEVENTHOOK,
    event: u32,
    window: HWND,
    object: i32,
    child: i32,
    _: u32,
    _: u32,
) {
    if event == EVENT_SYSTEM_FOREGROUND {
        REPORTED_FRONT.set(Some(window));
    }
    let Some(listener) = LISTENER.get() else {
        return; // already told
    };
    // SAFETY: a read-only query of any handle value.
    let top_level = || unsafe { GetAncestor(window, GA_ROOT) } == window;
    // A closed window can no longer be asked.
    let about_a_window = event == EVENT_SYSTEM_FOREGROUND
        || (object == OBJID_WINDOW.0
            && child == 0
            && (event == EVENT_OBJECT_DESTROY || top_level()));
    if !about_a_window && listener.noise > 0 {
        LISTENER.set(Some(Listener {
            noise: listener.noise - 1,
            ..listener
        }));
        return;
    }
    LISTENER.set(None);
    // SAFETY: a message without pointers to the core's own window.
    unsafe {
        let _ = PostMessageW(
            Some(listener.target),
            listener.message,
            WPARAM(0),
            LPARAM(0),
        );
    }
}

/// Which windows matter to whoever waits for a change.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Watched {
    /// Only which window is in front.
    Foreground,
    /// The window in front and the windows of its process.
    Process(u32),
    /// Every window.
    All,
}

/// First and last event of a hook, and the process it is limited to; 0 stands for all.
type Hook = (u32, u32, u32);
impl Watched {
    fn hooks(self) -> Vec<Hook> {
        let mut hooks = vec![(EVENT_SYSTEM_FOREGROUND, EVENT_SYSTEM_FOREGROUND, 0)];
        let process = match self {
            Self::Foreground => return hooks,
            Self::Process(id) => id,
            Self::All => 0,
        };
        // Minimising and maximising move the window, so they need no hook of their own.
        hooks.extend([
            (EVENT_OBJECT_DESTROY, EVENT_OBJECT_HIDE, process),
            (
                EVENT_OBJECT_LOCATIONCHANGE,
                EVENT_OBJECT_LOCATIONCHANGE,
                process,
            ),
            (EVENT_OBJECT_CLOAKED, EVENT_OBJECT_UNCLOAKED, process),
        ]);
        hooks
    }
}

/// Posts one message when a watched window moves, appears, hides or closes, or when another
/// window comes to the front, and then stays silent until it is registered again. One per
/// thread, which must pump messages.
pub struct WindowWatch {
    hooks: Vec<HWINEVENTHOOK>,
    _thread: PhantomData<Rc<()>>,
}
impl WindowWatch {
    pub fn register(target: HWND, message: u32, watched: Watched) -> windows::core::Result<Self> {
        Self::listen(target, message, &watched.hooks(), 0)
    }

    /// The last window that Windows reported to come to the front, once. It can still take a
    /// moment until it is there.
    pub fn take_reported_front() -> Option<HWND> {
        REPORTED_FRONT.take()
    }

    fn listen(
        target: HWND,
        message: u32,
        hooks: &[Hook],
        thread: u32,
    ) -> windows::core::Result<Self> {
        let mut watch = Self {
            hooks: Vec::with_capacity(hooks.len()),
            _thread: PhantomData,
        };
        for &(first, last, process) in hooks {
            // SAFETY: an out-of-context hook, called on this thread; the callback keeps no
            // pointers.
            let hook = unsafe {
                SetWinEventHook(
                    first,
                    last,
                    None,
                    Some(changed),
                    process,
                    thread,
                    WINEVENT_OUTOFCONTEXT,
                )
            };
            if hook.0.is_null() {
                return Err(windows::core::Error::from_thread());
            }
            watch.hooks.push(hook);
        }
        LISTENER.set(Some(Listener {
            target,
            message,
            noise: NOISE,
        }));
        Ok(watch)
    }
}
impl Drop for WindowWatch {
    fn drop(&mut self) {
        LISTENER.set(None);
        for hook in &self.hooks {
            // SAFETY: the non-Send guard removes its own hooks on the registering thread.
            unsafe {
                let _ = UnhookWinEvent(*hook);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{Duration, Instant};
    use windows::core::w;

    const CHANGED: u32 = WM_APP + 77;

    struct Window(HWND);
    impl Window {
        fn new(parent: Option<HWND>) -> Self {
            let style = if parent.is_some() { WS_CHILD } else { WS_POPUP };
            // SAFETY: a hidden window of a system class, destroyed by its guard.
            Self(
                unsafe {
                    CreateWindowExW(
                        WS_EX_NOACTIVATE,
                        w!("Static"),
                        w!("watched"),
                        style,
                        0,
                        0,
                        10,
                        10,
                        parent,
                        None,
                        None,
                        None,
                    )
                }
                .unwrap(),
            )
        }
        fn move_to(&self, x: i32) {
            // SAFETY: moves this test's own hidden window.
            unsafe { SetWindowPos(self.0, None, x, 0, 10, 10, SWP_NOACTIVATE | SWP_NOZORDER) }
                .unwrap();
        }
    }
    impl Drop for Window {
        fn drop(&mut self) {
            // SAFETY: destroys this guard's own window on its thread.
            unsafe {
                let _ = DestroyWindow(self.0);
            }
        }
    }

    fn told(within: Duration) -> usize {
        let end = Instant::now() + within;
        let mut count = 0;
        while Instant::now() < end {
            let mut msg = MSG::default();
            // SAFETY: reads this thread's own queue into a local message.
            while unsafe { PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE) }.as_bool() {
                count += usize::from(msg.message == CHANGED);
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        count
    }

    /// The real hooks, but only for this thread: other tests and the desktop have windows too.
    fn listen(target: &Window) -> WindowWatch {
        // SAFETY: a read-only query of this thread's own window.
        let thread = unsafe { GetWindowThreadProcessId(target.0, None) };
        let hooks = Watched::Process(std::process::id()).hooks();
        WindowWatch::listen(target.0, CHANGED, &hooks[1..], thread).unwrap()
    }

    #[test]
    fn the_first_change_of_a_window_is_told_once() {
        let target = Window::new(None);
        let window = Window::new(None);
        let child = Window::new(Some(window.0));
        let quiet = Duration::from_millis(150);
        let watch = listen(&target);
        assert_eq!(told(quiet), 0, "nothing happened");
        child.move_to(1);
        assert_eq!(told(quiet), 0, "a control inside a window does not matter");
        for x in 1..20 {
            window.move_to(x);
        }
        assert_eq!(told(quiet), 1, "told once for many changes");
        window.move_to(50);
        assert_eq!(told(quiet), 0, "silent until it is registered again");
        drop(watch);
        let watch = listen(&target);
        for x in 0..=NOISE as i32 {
            child.move_to(x + 2);
        }
        assert_eq!(told(quiet), 1, "a flood of small events counts as a change");
        drop(watch);
        window.move_to(60);
        assert_eq!(told(quiet), 0, "nobody listens");
        let _watch = listen(&target);
        drop(window);
        assert_eq!(told(quiet), 1, "a closed window is a change");
    }

    #[test]
    fn the_window_that_comes_to_the_front_is_kept_until_asked_for() {
        let report = |event, window: isize| {
            // SAFETY: the callback only posts to a listener, and this thread has none.
            unsafe {
                changed(
                    HWINEVENTHOOK::default(),
                    event,
                    HWND(window as _),
                    0,
                    0,
                    0,
                    0,
                )
            }
        };
        report(EVENT_OBJECT_LOCATIONCHANGE, 1);
        assert_eq!(WindowWatch::take_reported_front(), None);
        report(EVENT_SYSTEM_FOREGROUND, 2);
        report(EVENT_SYSTEM_FOREGROUND, 3);
        report(EVENT_OBJECT_LOCATIONCHANGE, 4);
        let last = WindowWatch::take_reported_front();
        assert_eq!(last, Some(HWND(3 as _)), "also after the message was sent");
        assert_eq!(WindowWatch::take_reported_front(), None);
    }

    #[test]
    fn the_hooks_cover_the_windows_that_matter() {
        let foreground = (EVENT_SYSTEM_FOREGROUND, EVENT_SYSTEM_FOREGROUND, 0);
        assert_eq!(Watched::Foreground.hooks(), [foreground]);
        for (watched, process) in [(Watched::Process(7), 7), (Watched::All, 0)] {
            let hooks = watched.hooks();
            assert_eq!(hooks[0], foreground, "any window may come to the front");
            for event in [
                EVENT_OBJECT_DESTROY,
                EVENT_OBJECT_SHOW,
                EVENT_OBJECT_HIDE,
                EVENT_OBJECT_LOCATIONCHANGE,
                EVENT_OBJECT_CLOAKED,
                EVENT_OBJECT_UNCLOAKED,
            ] {
                assert!(
                    hooks
                        .iter()
                        .any(|&(first, last, id)| (first..=last).contains(&event) && id == process),
                    "{event:#x}"
                );
            }
        }
        // Registered as the core does it, for every kind.
        let target = Window::new(None);
        for watched in [
            Watched::Foreground,
            Watched::Process(std::process::id()),
            Watched::All,
        ] {
            WindowWatch::register(target.0, CHANGED, watched).unwrap();
        }
    }
}
