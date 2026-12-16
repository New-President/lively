//! Read-only native environment discovery, called only on the settings worker.
use crate::UiError;

/// Active playback devices (id, name) and the default device's name.
pub type AudioDevices = (Vec<(String, String)>, Option<String>);

#[cfg(windows)]
pub fn audio_devices() -> Result<AudioDevices, UiError> {
    use windows::{
        Win32::{
            Devices::FunctionDiscovery::PKEY_Device_FriendlyName,
            Media::Audio::*,
            System::Com::{StructuredStorage::*, *},
        },
        core::PWSTR,
    };
    struct Apartment;
    impl Drop for Apartment {
        fn drop(&mut self) {
            // SAFETY: balances CoInitializeEx on the thread that initialized it.
            unsafe { CoUninitialize() }
        }
    }
    struct Text(PWSTR);
    impl Drop for Text {
        fn drop(&mut self) {
            // SAFETY: strings returned by COM come from the task allocator.
            unsafe { CoTaskMemFree(Some(self.0.0.cast())) }
        }
    }
    // SAFETY: all COM interfaces and the balanced apartment remain on this worker.
    let result = unsafe {
        CoInitializeEx(None, COINIT_MULTITHREADED)
            .ok()
            .and_then(|()| {
                let _apartment = Apartment;
                let enumerator: IMMDeviceEnumerator =
                    CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
                let devices = enumerator.EnumAudioEndpoints(eRender, DEVICE_STATE_ACTIVE)?;
                let name_of = |device: &IMMDevice| -> windows::core::Result<(String, String)> {
                    let id = Text(device.GetId()?);
                    let store = device.OpenPropertyStore(STGM_READ)?;
                    let mut property = store.GetValue(&PKEY_Device_FriendlyName)?;
                    let text = PropVariantToStringAlloc(&property);
                    let clear = PropVariantClear(&mut property);
                    let name = Text(text?);
                    clear?;
                    Ok((id.0.to_string()?, name.0.to_string()?))
                };
                let mut result = Vec::new();
                for index in 0..devices.GetCount()? {
                    result.push(name_of(&devices.Item(index)?)?);
                }
                // A PC without any output device has no default either.
                let default = enumerator
                    .GetDefaultAudioEndpoint(eRender, eMultimedia)
                    .ok()
                    .and_then(|device| name_of(&device).ok())
                    .map(|(_, name)| name);
                Ok((result, default))
            })
    };
    result.map_err(|e| UiError(e.to_string()))
}
#[cfg(not(windows))]
pub fn audio_devices() -> Result<AudioDevices, UiError> {
    Ok(Default::default())
}

pub fn taskbar_supported() -> bool {
    #[cfg(windows)]
    {
        #[repr(C)]
        struct Version {
            size: u32,
            major: u32,
            minor: u32,
            build: u32,
            platform: u32,
            service: [u16; 128],
        }
        #[link(name = "ntdll")]
        unsafe extern "system" {
            fn RtlGetVersion(version: *mut Version) -> i32;
        }
        let mut version = Version {
            size: std::mem::size_of::<Version>() as u32,
            major: 0,
            minor: 0,
            build: 0,
            platform: 0,
            service: [0; 128],
        };
        // SAFETY: version is the documented, correctly sized OSVERSIONINFOW layout.
        if unsafe { RtlGetVersion(&mut version) } < 0 {
            return false;
        }
        // The upstream feature is hidden from Windows 11 22H2 onwards. The exact
        // 22621.1343 revision needs UBR; conservatively hide on the entire build.
        (version.major, version.minor, version.build) < (10, 0, 22621)
    }
    #[cfg(not(windows))]
    {
        false
    }
}
