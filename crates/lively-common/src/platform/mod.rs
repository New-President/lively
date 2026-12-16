//! Windows-specific adapters. Functions never run implicitly on crate load.
pub mod desktop;
pub mod encrypt;
#[path = "windows.rs"]
pub mod native_window;
pub mod system;
pub mod thumbnail;
pub mod volume;
pub use native_window::*;

/// COM apartment scope. It is deliberately confined to its creating thread.
pub(crate) struct ComScope {
    uninitialize: bool,
    _thread: std::marker::PhantomData<std::rc::Rc<()>>,
}
impl ComScope {
    pub(crate) fn enter() -> crate::Result<Self> {
        // SAFETY: Initializes only this thread; the guard balances successful calls on the same thread.
        let hr = unsafe {
            windows::Win32::System::Com::CoInitializeEx(
                None,
                windows::Win32::System::Com::COINIT_MULTITHREADED,
            )
        };
        if hr == windows::Win32::Foundation::RPC_E_CHANGED_MODE {
            return Ok(Self {
                uninitialize: false,
                _thread: std::marker::PhantomData,
            });
        }
        hr.ok()?;
        Ok(Self {
            uninitialize: true,
            _thread: std::marker::PhantomData,
        })
    }
}
impl Drop for ComScope {
    fn drop(&mut self) {
        if self.uninitialize {
            // SAFETY: The non-Send guard remains on its initializing thread and balances exactly one call.
            unsafe {
                windows::Win32::System::Com::CoUninitialize();
            }
        }
    }
}
