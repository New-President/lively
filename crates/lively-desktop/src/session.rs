//! Read initial lock state once; follow WM_WTSSESSION_CHANGE thereafter.
use windows::{
    Win32::{Foundation::HWND, System::RemoteDesktop::*},
    core::PWSTR,
};
struct SessionBuffer(PWSTR);
impl Drop for SessionBuffer {
    fn drop(&mut self) {
        // SAFETY: WTSQuerySessionInformationW allocated this buffer; freed exactly once.
        unsafe {
            WTSFreeMemory(self.0.0.cast());
        }
    }
}
pub fn is_locked() -> windows::core::Result<bool> {
    let mut pointer = PWSTR::null();
    let mut size = 0;
    // SAFETY: Both outputs are valid and current-session query requires no privileged access.
    unsafe {
        WTSQuerySessionInformationW(
            None,
            WTS_CURRENT_SESSION,
            WTSSessionInfoEx,
            &mut pointer,
            &mut size,
        )?;
    }
    let buffer = SessionBuffer(pointer);
    if size < (std::mem::size_of::<WTSINFOEXW>() as u32) || pointer.is_null() {
        return Err(windows::core::Error::from_hresult(windows::core::HRESULT(
            0x8007000du32 as i32,
        )));
    }
    // SAFETY: The returned buffer has been checked for the full structure size.
    let info = unsafe { &*buffer.0.0.cast::<WTSINFOEXW>() };
    if info.Level != 1 {
        return Err(windows::core::Error::from_hresult(windows::core::HRESULT(
            0x8007000du32 as i32,
        )));
    }
    // SAFETY: Level 1 selects this union member; flags follow Windows 8+ semantics.
    Ok(unsafe { info.Data.WTSInfoExLevel1.SessionFlags } == WTS_SESSIONSTATE_LOCK as i32)
}
pub struct SessionNotifications(HWND);
impl SessionNotifications {
    pub fn register(window: HWND) -> windows::core::Result<Self> {
        // SAFETY: The core's borrowed message window receives notifications until this guard drops.
        unsafe {
            WTSRegisterSessionNotification(window, NOTIFY_FOR_THIS_SESSION)?;
        }
        Ok(Self(window))
    }
}
impl Drop for SessionNotifications {
    fn drop(&mut self) {
        // SAFETY: Balances this guard's registration without destroying the borrowed window.
        unsafe {
            let _ = WTSUnRegisterSessionNotification(self.0);
        }
    }
}
/// wParam from WM_WTSSESSION_CHANGE. Unknown values leave state unchanged.
pub fn apply_change(state: &mut crate::playback::Snapshot, reason: usize) {
    match reason {
        3 => state.remote = true,
        4 => state.remote = false,
        7 => state.locked = true,
        8 => state.locked = false,
        _ => {}
    }
}
