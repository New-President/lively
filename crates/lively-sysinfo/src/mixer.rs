//! The volume of another program in the Windows volume mixer. Windows keeps one per audio
//! session, and a program opens those when it likes: often after its window, and again when
//! the default output changes.
use crate::audio::device_id_string;
use std::sync::{Arc, Mutex};
use windows::{
    Win32::{Media::Audio::*, System::Com::*},
    core::{AgileReference, GUID, Interface, PCWSTR, Ref, Result, implement},
};

type Changed = Arc<dyn Fn() + Send + Sync>;

/// Keeps the wanted volume until the program has a session for it.
pub struct ProgramVolume {
    pid: u32,
    wanted: Option<f32>,
    changed: Changed,
    sessions: Option<Sessions>,
}

impl ProgramVolume {
    /// `changed` runs on a thread of Windows, once a volume was set, whenever `apply` has
    /// something new to do.
    pub fn new(pid: u32, changed: impl Fn() + Send + Sync + 'static) -> Self {
        Self {
            pid,
            wanted: None,
            changed: Arc::new(changed),
            sessions: None,
        }
    }

    /// Set the volume (0 to 100) of the sessions the program has and of those it opens later.
    pub fn set(&mut self, volume: f32) -> Result<()> {
        self.wanted = Some((volume / 100.0).clamp(0.0, 1.0));
        self.apply()
    }

    /// Give the wanted volume to every session the program has now.
    pub fn apply(&mut self) -> Result<()> {
        let Some(level) = self.wanted else {
            return Ok(());
        };
        let sessions = match &mut self.sessions {
            Some(sessions) => sessions,
            sessions => sessions.insert(Sessions::watch(self.changed.clone())?),
        };
        sessions.set(self.pid, level)
    }
}

/// The sessions on the default output.
struct Sessions {
    // Fields drop in this order: everything of COM goes before COM itself.
    output: Option<Output>,
    changed: Changed,
    enumerator: IMMDeviceEnumerator,
    moved: IMMNotificationClient,
    _com: Com,
}

impl Sessions {
    fn watch(changed: Changed) -> Result<Self> {
        let com = Com::new()?;
        let moved: IMMNotificationClient = Moved(changed.clone()).into();
        // SAFETY: COM stays available while `com` lives; Drop ends the registration.
        let enumerator: IMMDeviceEnumerator = unsafe {
            let enumerator: IMMDeviceEnumerator =
                CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
            enumerator.RegisterEndpointNotificationCallback(&moved)?;
            enumerator
        };
        Ok(Self {
            output: None,
            changed,
            enumerator,
            moved,
            _com: com,
        })
    }

    fn set(&mut self, pid: u32, level: f32) -> Result<()> {
        // SAFETY: live interfaces; the event context is only read during the call.
        unsafe {
            let device = self
                .enumerator
                .GetDefaultAudioEndpoint(eRender, eMultimedia)
                .inspect_err(|_| self.output = None)?;
            let id = device_id_string(&device)?;
            if self.output.as_ref().is_none_or(|output| output.id != id) {
                self.output = None;
                let manager: IAudioSessionManager2 = device.Activate(CLSCTX_ALL, None)?;
                let opened = Arc::new(Mutex::new(Vec::new()));
                let created: IAudioSessionNotification = Created {
                    pid,
                    changed: self.changed.clone(),
                    opened: opened.clone(),
                }
                .into();
                manager.RegisterSessionNotification(&created)?;
                self.output = Some(Output {
                    id,
                    manager,
                    created,
                    opened,
                });
            }
            let Some(output) = self.output.as_ref() else {
                return Ok(());
            };
            // An enumerator can miss a session just reported by the callback.
            let mut opened = output.opened.lock().unwrap();
            let new = std::mem::take(&mut *opened);
            drop(opened);
            for volume in new {
                if let Ok(volume) = volume.resolve() {
                    let _ = volume.SetMasterVolume(level, &GUID::zeroed());
                }
            }
            // Windows reports new sessions only after they have been counted once.
            let sessions = output.manager.GetSessionEnumerator()?;
            for index in 0..sessions.GetCount()? {
                if let Ok(session) = sessions
                    .GetSession(index)
                    .and_then(|s| s.cast::<IAudioSessionControl2>())
                    && session.GetProcessId() == Ok(pid)
                    && let Ok(volume) = session.cast::<ISimpleAudioVolume>()
                {
                    let _ = volume.SetMasterVolume(level, &GUID::zeroed());
                }
            }
        }
        Ok(())
    }
}

impl Drop for Sessions {
    fn drop(&mut self) {
        // SAFETY: registered in `watch`; the interfaces live until the fields are dropped.
        unsafe {
            let _ = self
                .enumerator
                .UnregisterEndpointNotificationCallback(&self.moved);
        }
    }
}

struct Output {
    id: String,
    manager: IAudioSessionManager2,
    created: IAudioSessionNotification,
    opened: Opened,
}

impl Drop for Output {
    fn drop(&mut self) {
        // SAFETY: registered when this was made.
        unsafe {
            let _ = self.manager.UnregisterSessionNotification(&self.created);
        }
    }
}

/// Keeps COM's multithreaded apartment, which these notifications need, without a thread.
struct Com(CO_MTA_USAGE_COOKIE);

impl Com {
    fn new() -> Result<Self> {
        // SAFETY: paired by Drop.
        unsafe { CoIncrementMTAUsage().map(Self) }
    }
}

impl Drop for Com {
    fn drop(&mut self) {
        // SAFETY: the cookie of this guard's own reference.
        unsafe {
            let _ = CoDecrementMTAUsage(self.0);
        }
    }
}

type Opened = Arc<Mutex<Vec<AgileReference<ISimpleAudioVolume>>>>;

#[implement(IAudioSessionNotification)]
struct Created {
    pid: u32,
    changed: Changed,
    opened: Opened,
}

impl IAudioSessionNotification_Impl for Created_Impl {
    fn OnSessionCreated(&self, session: Ref<'_, IAudioSessionControl>) -> Result<()> {
        // SAFETY: Windows lends a live session for this call.
        let session = session.ok()?.cast::<IAudioSessionControl2>()?;
        // SAFETY: the owned session interface is live during this query.
        if unsafe { session.GetProcessId()? } == self.pid {
            if let Ok(volume) = session.cast::<ISimpleAudioVolume>()
                && let Ok(volume) = AgileReference::new(&volume)
            {
                self.opened.lock().unwrap().push(volume);
            }
            (self.changed)();
        }
        Ok(())
    }
}

#[implement(IMMNotificationClient)]
struct Moved(Changed);

impl IMMNotificationClient_Impl for Moved_Impl {
    fn OnDeviceStateChanged(&self, _: &PCWSTR, _: DEVICE_STATE) -> Result<()> {
        Ok(())
    }
    fn OnDeviceAdded(&self, _: &PCWSTR) -> Result<()> {
        Ok(())
    }
    fn OnDeviceRemoved(&self, _: &PCWSTR) -> Result<()> {
        Ok(())
    }
    fn OnDefaultDeviceChanged(&self, flow: EDataFlow, role: ERole, _: &PCWSTR) -> Result<()> {
        if flow == eRender && role == eMultimedia {
            (self.0)();
        }
        Ok(())
    }
    fn OnPropertyValueChanged(
        &self,
        _: &PCWSTR,
        _: &windows::Win32::Foundation::PROPERTYKEY,
    ) -> Result<()> {
        Ok(())
    }
}
