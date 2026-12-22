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

/// SettingsSystemViewModel.IsTaskbarThemeSupported: Windows is older than
/// 10.0.22621.1343, as `(major, minor, build, update revision)`. The decision alone,
/// so a test can feed versions. It is `lively_shell::taskbar::supported`, which the
/// core applies, so the setting is offered exactly when the core honours it.
pub fn taskbar_theme_supported_in(version: (u32, u32, u32, u32)) -> bool {
    version < (10, 0, 22621, 1343)
}

/// `(major, minor, build, update revision)` as `lively_shell::native::system::
/// windows_version` reads it: `RtlGetVersion`, which no manifest changes, and the
/// UBR value of the CurrentVersion key. A missing UBR leaves the revision at zero,
/// as in the core.
#[cfg(windows)]
pub(crate) fn windows_version() -> (u32, u32, u32, u32) {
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
    #[link(name = "advapi32")]
    unsafe extern "system" {
        fn RegGetValueW(
            key: isize,
            sub_key: *const u16,
            value: *const u16,
            flags: u32,
            kind: *mut u32,
            data: *mut core::ffi::c_void,
            size: *mut u32,
        ) -> i32;
    }
    const HKEY_LOCAL_MACHINE: isize = 0x8000_0002_u32 as i32 as isize;
    const RRF_RT_REG_DWORD: u32 = 0x10;
    let wide = |text: &str| text.encode_utf16().chain([0]).collect::<Vec<u16>>();
    let mut version = Version {
        size: std::mem::size_of::<Version>() as u32,
        major: 0,
        minor: 0,
        build: 0,
        platform: 0,
        service: [0; 128],
    };
    // SAFETY: version is the documented, correctly sized OSVERSIONINFOW layout; the call
    // cannot fail.
    unsafe { RtlGetVersion(&mut version) };
    let key = wide(r"SOFTWARE\Microsoft\Windows NT\CurrentVersion");
    let value = wide("UBR");
    let mut revision = 0u32;
    let mut size = std::mem::size_of::<u32>() as u32;
    // SAFETY: both names are NUL terminated and `revision` is a DWORD output of `size`
    // bytes. A missing value leaves it zero.
    unsafe {
        RegGetValueW(
            HKEY_LOCAL_MACHINE,
            key.as_ptr(),
            value.as_ptr(),
            RRF_RT_REG_DWORD,
            std::ptr::null_mut(),
            (&raw mut revision).cast(),
            &mut size,
        );
    }
    (version.major, version.minor, version.build, revision)
}

pub fn taskbar_supported() -> bool {
    #[cfg(windows)]
    {
        taskbar_theme_supported_in(windows_version())
    }
    #[cfg(not(windows))]
    {
        false
    }
}

#[cfg(test)]
mod tests {
    use super::taskbar_theme_supported_in;

    /// The version the settings read has the update revision: compare it with what the Windows
    /// command interpreter prints for this machine, as the core's own test does.
    #[cfg(windows)]
    #[test]
    fn the_windows_version_read_includes_the_update_revision() {
        let output = std::process::Command::new("cmd")
            .args(["/C", "ver"])
            .output()
            .unwrap();
        let text = String::from_utf8_lossy(&output.stdout).into_owned();
        let printed: Vec<u32> = text
            .split("Version ")
            .nth(1)
            .and_then(|rest| rest.split(']').next())
            .unwrap_or_else(|| panic!("no version in {text:?}"))
            .split('.')
            .map(|number| number.trim().parse().unwrap())
            .collect();
        let (major, minor, build, revision) = super::windows_version();
        assert_eq!([major, minor, build, revision], printed[..4], "{text:?}");
    }

    #[test]
    fn taskbar_section_follows_the_upstream_version_comparison() {
        // TASK-02: older than 10.0.22621.1343, with the update revision (UBR) part of it.
        assert!(taskbar_theme_supported_in((10, 0, 22000, 0)));
        assert!(taskbar_theme_supported_in((10, 0, 22621, 0)));
        assert!(!taskbar_theme_supported_in((10, 0, 22621, 4000)));
        assert!(!taskbar_theme_supported_in((10, 0, 22622, 0)));
        assert!(!taskbar_theme_supported_in((10, 0, 26100, 0)));
        // Windows 10 builds are below the limit too, a later major is not.
        assert!(taskbar_theme_supported_in((10, 0, 19045, 0)));
        assert!(!taskbar_theme_supported_in((11, 0, 100, 0)));
        // The limit itself: the revision decides only within 22621.
        assert!(taskbar_theme_supported_in((10, 0, 22621, 1342)));
        assert!(!taskbar_theme_supported_in((10, 0, 22621, 1343)));
    }
}
