//! Read initial lock state once; follow WM_WTSSESSION_CHANGE thereafter.
use windows::{
    Win32::{
        Foundation::{HANDLE, HWND},
        System::{Power::*, RemoteDesktop::*, SystemServices::GUID_POWER_SAVING_STATUS},
        UI::WindowsAndMessaging::DEVICE_NOTIFY_WINDOW_HANDLE,
    },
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
/// Has Windows send `WM_POWERBROADCAST` when the battery saver goes on or off. The change
/// between battery and mains reaches every top-level window without this.
pub struct PowerNotifications(HPOWERNOTIFY);
impl PowerNotifications {
    pub fn register(window: HWND) -> windows::core::Result<Self> {
        // SAFETY: the core's borrowed message window receives them until this guard drops.
        unsafe {
            RegisterPowerSettingNotification(
                HANDLE(window.0),
                &GUID_POWER_SAVING_STATUS,
                DEVICE_NOTIFY_WINDOW_HANDLE,
            )
        }
        .map(Self)
    }
}
impl Drop for PowerNotifications {
    fn drop(&mut self) {
        // SAFETY: balances this guard's registration.
        unsafe {
            let _ = UnregisterPowerSettingNotification(self.0);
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
#[cfg(test)]
mod tests {
    use super::*;
    use crate::playback::Snapshot;

    #[test]
    // PAUSE-04, PAUSE-05: notifications set and clear lock and remote state, other
    // reasons change nothing, and the start-up query of the session flags works.
    fn session_changes_follow_the_notification_reason() {
        let mut state = Snapshot::default();
        for (reason, locked, remote) in [
            (7, true, false),
            (1, true, false),
            (8, false, false),
            (3, false, true),
            (5, false, true),
            (4, false, false),
            (9, false, false),
        ] {
            apply_change(&mut state, reason);
            assert_eq!((state.locked, state.remote), (locked, remote), "{reason}");
        }
        // The state of the running session is read once at start (a lock screen already
        // showing is flagged by the session, not by a window name).
        is_locked().expect("session flags are readable");
    }
}
