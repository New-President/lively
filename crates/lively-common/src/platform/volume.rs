//! Per-process volume controls. Every COM interface releases itself through Drop.
use crate::{Error, Result};
use windows::{
    Win32::{
        Media::Audio::*,
        System::Com::{CLSCTX_ALL, CoCreateInstance},
    },
    core::{GUID, Interface},
};
fn volume_object(pid: u32) -> Result<Option<ISimpleAudioVolume>> {
    // SAFETY: The caller holds a COM apartment scope; returned interfaces are reference counted.
    unsafe {
        let devices: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
        let speakers = devices.GetDefaultAudioEndpoint(eRender, eMultimedia)?;
        let manager: IAudioSessionManager2 = speakers.Activate(CLSCTX_ALL, None)?;
        let sessions = manager.GetSessionEnumerator()?;
        for index in 0..sessions.GetCount()? {
            let session = sessions.GetSession(index)?;
            let control: IAudioSessionControl2 = session.cast()?;
            if control.GetProcessId()? == pid {
                return Ok(Some(control.cast()?));
            }
        }
    }
    Ok(None)
}
/// Read a process audio-session volume in the range 0..100.
pub fn application_volume(pid: u32) -> Result<Option<f32>> {
    let _com = super::ComScope::enter()?;
    let Some(v) = volume_object(pid)? else {
        return Ok(None);
    };
    // SAFETY: v is a live COM volume interface on this initialized thread.
    Ok(Some(unsafe { v.GetMasterVolume()? } * 100.))
}
/// Read the mute state of a process audio session.
pub fn application_mute(pid: u32) -> Result<Option<bool>> {
    let _com = super::ComScope::enter()?;
    let Some(v) = volume_object(pid)? else {
        return Ok(None);
    };
    // SAFETY: v is a live COM volume interface on this initialized thread.
    Ok(Some(unsafe { v.GetMute()?.as_bool() }))
}
/// Set a process audio-session volume; false means no matching session.
pub fn set_application_volume(pid: u32, level: f32) -> Result<bool> {
    if !(0.0..=100.0).contains(&level) {
        return Err(Error::InvalidInput("volume outside 0..100".into()));
    }
    let _com = super::ComScope::enter()?;
    let Some(v) = volume_object(pid)? else {
        return Ok(false);
    };
    // SAFETY: v is live and level is normalized; GUID::zeroed is valid event context.
    unsafe {
        v.SetMasterVolume(level / 100., &GUID::zeroed())?;
    }
    Ok(true)
}
/// Set a process audio-session mute state; false means no matching session.
pub fn set_application_mute(pid: u32, mute: bool) -> Result<bool> {
    let _com = super::ComScope::enter()?;
    let Some(v) = volume_object(pid)? else {
        return Ok(false);
    };
    // SAFETY: v is live on this initialized thread; event context lives for the call.
    unsafe {
        v.SetMute(mute, &GUID::zeroed())?;
    }
    Ok(true)
}
