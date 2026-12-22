//! The volume of another program in the Windows volume mixer. Windows keeps one per audio
//! session, and a program opens those when it likes: often after its window, and again when
//! the default output changes.
use crate::audio::device_id_string;
use std::sync::Arc;
use windows::{
    Win32::{Media::Audio::*, System::Com::*},
    core::{GUID, Interface, PCWSTR, Ref, Result, implement},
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
            sessions => sessions.insert(Sessions::watch(self.pid, self.changed.clone())?),
        };
        sessions.set(self.pid, level)
    }
}

/// The sessions on the default output.
struct Sessions {
    // Fields drop in this order: everything of COM goes before COM itself.
    output: Option<Output>,
    created: IAudioSessionNotification,
    enumerator: IMMDeviceEnumerator,
    moved: IMMNotificationClient,
    _com: Com,
}

impl Sessions {
    fn watch(pid: u32, changed: Changed) -> Result<Self> {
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
            created: Created { pid, changed }.into(),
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
                manager.RegisterSessionNotification(&self.created)?;
                self.output = Some(Output {
                    id,
                    manager,
                    created: self.created.clone(),
                });
            }
            let Some(output) = self.output.as_ref() else {
                return Ok(());
            };
            // Windows reports new sessions only after they have been counted once.
            let sessions = output.manager.GetSessionEnumerator()?;
            for index in 0..sessions.GetCount()? {
                let session: IAudioSessionControl2 = sessions.GetSession(index)?.cast()?;
                if session.GetProcessId() == Ok(pid) {
                    session
                        .cast::<ISimpleAudioVolume>()?
                        .SetMasterVolume(level, &GUID::zeroed())?;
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

#[implement(IAudioSessionNotification)]
struct Created {
    pid: u32,
    changed: Changed,
}

impl IAudioSessionNotification_Impl for Created_Impl {
    fn OnSessionCreated(&self, session: Ref<'_, IAudioSessionControl>) -> Result<()> {
        // SAFETY: Windows lends a live session for this call.
        let pid = unsafe {
            session
                .ok()?
                .cast::<IAudioSessionControl2>()?
                .GetProcessId()?
        };
        if pid == self.pid {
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
