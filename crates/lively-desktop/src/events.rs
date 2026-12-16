//! Explorer hooks forward scalar messages to the core; callbacks never rebuild.
use std::{cell::RefCell, collections::HashMap, marker::PhantomData, rc::Rc};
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
        let pid = lively_common::platform::window_pid(worker);
        if pid == 0 {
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
                0,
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
pub fn taskbar_created_message() -> windows::core::Result<u32> {
    // SAFETY: Static NUL-terminated string registers the Explorer broadcast identifier.
    let message = unsafe { RegisterWindowMessageW(windows::core::w!("TaskbarCreated")) };
    if message == 0 {
        Err(windows::core::Error::from_thread())
    } else {
        Ok(message)
    }
}
