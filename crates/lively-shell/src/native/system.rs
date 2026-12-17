//! Registry Run value, message box, restart registration, Windows version and
//! theme, the MSIX startup task and the startup system record.
use std::{io, mem::size_of, path::Path};

use lively_models::AppTheme;
use windows::{
    ApplicationModel::{StartupTask, StartupTaskState},
    Win32::{
        Devices::DeviceAndDriverInstallation::*,
        Foundation::*,
        Globalization::{GetUserDefaultUILanguage, LCIDToLocaleName},
        System::{Recovery::*, Registry::*, SystemInformation::OSVERSIONINFOW},
        UI::WindowsAndMessaging::{MB_ICONERROR, MB_OK, MB_SETFOREGROUND, MessageBoxW},
    },
    core::{HSTRING, PCWSTR},
};

use super::{io_error, wide};
use crate::{
    logging::SystemRecord,
    startup::{
        MessageBox, PackagedStartup, PackagedState, StartupRegistration, register_packaged_startup,
        register_startup,
    },
};

const RUN_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";

struct Key(HKEY);

impl Drop for Key {
    fn drop(&mut self) {
        // SAFETY: opened by this module and closed only here.
        unsafe {
            let _ = RegCloseKey(self.0);
        }
    }
}

/// A key below `HKCU` holding startup values. Construction writes nothing.
pub struct RunKey {
    path: String,
}

impl RunKey {
    /// The real Run key. Never use it in tests.
    pub fn current_user_run() -> Self {
        Self::at(RUN_KEY)
    }

    pub fn at(path: &str) -> Self {
        Self { path: path.into() }
    }
}

impl StartupRegistration for RunKey {
    fn set_run_value(&mut self, name: &str, value: Option<&str>) -> io::Result<()> {
        let path = wide(&self.path);
        let name = wide(name);
        let mut handle = HKEY::default();
        let Some(value) = value else {
            // SAFETY: terminated strings and a writable handle.
            let opened = unsafe {
                RegOpenKeyExW(
                    HKEY_CURRENT_USER,
                    PCWSTR(path.as_ptr()),
                    Some(0),
                    KEY_SET_VALUE,
                    &mut handle,
                )
            };
            if opened == ERROR_FILE_NOT_FOUND {
                return Ok(());
            }
            opened.ok().map_err(io_error)?;
            let key = Key(handle);
            // SAFETY: the key is open and the name terminated.
            let deleted = unsafe { RegDeleteValueW(key.0, PCWSTR(name.as_ptr())) };
            return if deleted == ERROR_FILE_NOT_FOUND {
                Ok(())
            } else {
                deleted.ok().map_err(io_error)
            };
        };
        let bytes: Vec<u8> = wide(value).into_iter().flat_map(u16::to_le_bytes).collect();
        // SAFETY: terminated strings; the handle is writable and owned by `Key`;
        // the data is a terminated UTF-16 string.
        unsafe {
            RegCreateKeyExW(
                HKEY_CURRENT_USER,
                PCWSTR(path.as_ptr()),
                Some(0),
                None,
                REG_OPTION_NON_VOLATILE,
                KEY_SET_VALUE,
                None,
                &mut handle,
                None,
            )
            .ok()
            .map_err(io_error)?;
            let key = Key(handle);
            RegSetValueExW(key.0, PCWSTR(name.as_ptr()), Some(0), REG_SZ, Some(&bytes))
                .ok()
                .map_err(io_error)
        }
    }
}

/// The `AppStartup` task declared in the MSIX manifest.
pub struct WinStartupTask(StartupTask);

impl WinStartupTask {
    /// Fails in an unpackaged process.
    pub fn open() -> io::Result<Self> {
        StartupTask::GetAsync(&HSTRING::from("AppStartup"))
            .and_then(|operation| operation.join())
            .map(Self)
            .map_err(io_error)
    }
}

fn packaged_state(state: StartupTaskState) -> PackagedState {
    match state {
        StartupTaskState::Enabled => PackagedState::Enabled,
        StartupTaskState::EnabledByPolicy => PackagedState::EnabledByPolicy,
        StartupTaskState::DisabledByUser => PackagedState::DisabledByUser,
        StartupTaskState::DisabledByPolicy => PackagedState::DisabledByPolicy,
        _ => PackagedState::Disabled,
    }
}

impl PackagedStartup for WinStartupTask {
    fn state(&mut self) -> io::Result<PackagedState> {
        self.0.State().map(packaged_state).map_err(io_error)
    }
    fn request_enable(&mut self) -> io::Result<PackagedState> {
        self.0
            .RequestEnableAsync()
            .and_then(|operation| operation.join())
            .map(packaged_state)
            .map_err(io_error)
    }
    fn disable(&mut self) -> io::Result<()> {
        self.0.Disable().map_err(io_error)
    }
}

/// Re-apply "start with Windows" for the running build (`TrySetStartup`).
/// Writes the real Run key or startup task. `name` is normally
/// [`crate::startup::RUN_VALUE_NAME`]; a packaged build ignores it.
pub fn apply_windows_startup(name: &str, enabled: bool, executable: &Path) -> io::Result<()> {
    if packaged() {
        register_packaged_startup(&mut WinStartupTask::open()?, enabled).map(|_| ())
    } else {
        register_startup(&mut RunKey::current_user_run(), name, enabled, executable)
    }
}

/// Whether this process has an MSIX package identity.
pub fn packaged() -> bool {
    matches!(
        lively_common::platform::system::package_full_name(),
        Ok(Some(_))
    )
}

/// A real, modal error box. Never call it in tests.
pub struct ErrorBox;

impl MessageBox for ErrorBox {
    fn error(&mut self, title: &str, message: &str) {
        let title = wide(title);
        let message = wide(message);
        // SAFETY: terminated strings and no owner window.
        unsafe {
            MessageBoxW(
                None,
                PCWSTR(message.as_ptr()),
                PCWSTR(title.as_ptr()),
                MB_OK | MB_ICONERROR | MB_SETFOREGROUND,
            );
        }
    }
}

/// Ask Restart Manager to start this program again after an update.
pub fn register_restart(flags: u32) -> io::Result<()> {
    // SAFETY: a null command line restarts without arguments.
    unsafe { RegisterApplicationRestart(None, REGISTER_APPLICATION_RESTART_FLAGS(flags)) }
        .map_err(io_error)
}

/// The Windows light or dark app preference.
pub fn windows_theme() -> AppTheme {
    lively_common::platform::system::windows_theme()
}

fn machine_string(key: &str, value: &str) -> Option<String> {
    let key = wide(key);
    let value = wide(value);
    let mut buffer = [0u16; 256];
    let mut size = size_of_val(&buffer) as u32;
    // SAFETY: terminated names and a buffer of `size` bytes.
    unsafe {
        RegGetValueW(
            HKEY_LOCAL_MACHINE,
            PCWSTR(key.as_ptr()),
            PCWSTR(value.as_ptr()),
            RRF_RT_REG_SZ,
            None,
            Some(buffer.as_mut_ptr().cast()),
            Some(&mut size),
        )
        .ok()
        .ok()?;
    }
    Some(from_wide(&buffer))
}

fn from_wide(text: &[u16]) -> String {
    let length = text.iter().position(|&c| c == 0).unwrap_or(text.len());
    String::from_utf16_lossy(&text[..length]).trim().to_owned()
}

const CURRENT_VERSION: &str = r"SOFTWARE\Microsoft\Windows NT\CurrentVersion";

#[link(name = "ntdll")]
unsafe extern "system" {
    fn RtlGetVersion(information: *mut OSVERSIONINFOW) -> i32;
}

/// `(major, minor, build, update revision)`, unaffected by app manifests.
pub fn windows_version() -> (u32, u32, u32, u32) {
    let mut information = OSVERSIONINFOW {
        dwOSVersionInfoSize: size_of::<OSVERSIONINFOW>() as u32,
        ..Default::default()
    };
    // SAFETY: the structure is writable and its size is set; the call cannot fail.
    unsafe { RtlGetVersion(&mut information) };
    let key = wide(CURRENT_VERSION);
    let value = wide("UBR");
    let mut revision = 0u32;
    let mut size = size_of::<u32>() as u32;
    // SAFETY: a DWORD output of `size` bytes. A missing value leaves zero.
    unsafe {
        let _ = RegGetValueW(
            HKEY_LOCAL_MACHINE,
            PCWSTR(key.as_ptr()),
            PCWSTR(value.as_ptr()),
            RRF_RT_REG_DWORD,
            None,
            Some((&raw mut revision).cast()),
            Some(&mut size),
        );
    }
    (
        information.dwMajorVersion,
        information.dwMinorVersion,
        information.dwBuildNumber,
        revision,
    )
}

fn ui_culture() -> String {
    let mut buffer = [0u16; 85];
    // SAFETY: the buffer is LOCALE_NAME_MAX_LENGTH units.
    unsafe {
        let language = u32::from(GetUserDefaultUILanguage());
        LCIDToLocaleName(language, Some(&mut buffer), 0);
    }
    from_wide(&buffer)
}

fn operating_system() -> String {
    let (major, minor, build, _) = windows_version();
    let mut name =
        machine_string(CURRENT_VERSION, "ProductName").unwrap_or_else(|| "Windows".into());
    // The registry still says Windows 10 on Windows 11.
    if build >= 22000 {
        name = name.replacen("Windows 10", "Windows 11", 1);
    }
    format!("Microsoft {name} {major}.{minor}.{build}")
}

struct Devices(HDEVINFO);

impl Drop for Devices {
    fn drop(&mut self) {
        // SAFETY: owned device information set.
        unsafe {
            let _ = SetupDiDestroyDeviceInfoList(self.0);
        }
    }
}

fn device_text(
    devices: &Devices,
    device: &SP_DEVINFO_DATA,
    property: SETUP_DI_REGISTRY_PROPERTY,
) -> Option<String> {
    let mut bytes = [0u8; 512];
    // SAFETY: the set and element are live; the buffer length is passed along.
    unsafe {
        SetupDiGetDeviceRegistryPropertyW(
            devices.0,
            device,
            property,
            None,
            Some(&mut bytes),
            None,
        )
        .ok()?;
    }
    let text: Vec<u16> = bytes
        .as_chunks::<2>()
        .0
        .iter()
        .map(|&pair| u16::from_le_bytes(pair))
        .collect();
    Some(from_wide(&text))
}

/// Names of the present display adapters, as `Win32_VideoController` lists them.
fn graphics_adapters() -> Vec<String> {
    let mut names = Vec::new();
    // SAFETY: a static class GUID; the returned set is owned by `Devices`.
    let devices = unsafe {
        SetupDiGetClassDevsW(
            Some(&GUID_DEVCLASS_DISPLAY),
            PCWSTR::null(),
            None,
            DIGCF_PRESENT,
        )
    };
    let devices = match devices {
        Ok(handle) => Devices(handle),
        Err(error) => return vec![error.to_string()],
    };
    for index in 0.. {
        let mut device = SP_DEVINFO_DATA {
            cbSize: size_of::<SP_DEVINFO_DATA>() as u32,
            ..Default::default()
        };
        // SAFETY: writable element with its size set.
        if unsafe { SetupDiEnumDeviceInfo(devices.0, index, &mut device) }.is_err() {
            break;
        }
        if let Some(name) = device_text(&devices, &device, SPDRP_FRIENDLYNAME)
            .or_else(|| device_text(&devices, &device, SPDRP_DEVICEDESC))
        {
            names.push(name);
        }
    }
    names
}

/// Everything upstream writes first into each log. `version` is the app's.
pub fn system_record(version: &str) -> SystemRecord {
    SystemRecord {
        version: version.into(),
        arch: if cfg!(target_pointer_width = "64") {
            "x64"
        } else {
            "x86"
        }
        .into(),
        packaged: packaged(),
        culture: ui_culture(),
        os: operating_system(),
        cpus: machine_string(
            r"HARDWARE\DESCRIPTION\System\CentralProcessor\0",
            "ProcessorNameString",
        )
        .into_iter()
        .collect(),
        gpus: graphics_adapters(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A private key that is deleted again, never the Run key.
    struct TestKey(String);

    impl TestKey {
        fn new() -> Self {
            let random = std::hash::BuildHasher::hash_one(
                &std::hash::RandomState::new(),
                std::process::id(),
            );
            Self(format!(r"Software\LivelyRsTest-{random:016x}"))
        }

        fn read(&self, name: &str) -> Option<String> {
            let path = wide(&self.0);
            let name = wide(name);
            let mut buffer = [0u16; 512];
            let mut size = size_of_val(&buffer) as u32;
            // SAFETY: terminated names and a buffer of `size` bytes.
            unsafe {
                RegGetValueW(
                    HKEY_CURRENT_USER,
                    PCWSTR(path.as_ptr()),
                    PCWSTR(name.as_ptr()),
                    RRF_RT_REG_SZ,
                    None,
                    Some(buffer.as_mut_ptr().cast()),
                    Some(&mut size),
                )
                .ok()
                .ok()?;
            }
            Some(from_wide(&buffer))
        }
    }

    impl Drop for TestKey {
        fn drop(&mut self) {
            let path = wide(&self.0);
            // SAFETY: deletes only the key this test created.
            unsafe {
                let _ = RegDeleteTreeW(HKEY_CURRENT_USER, PCWSTR(path.as_ptr()));
            }
        }
    }

    #[test]
    fn run_value_is_written_and_removed_in_a_private_key() {
        let test = TestKey::new();
        let mut key = RunKey::at(&test.0);
        // Removing before the key exists is not an error.
        key.set_run_value("Lively", None).unwrap();
        let exe = Path::new(r"C:\Program Files\Lively\Lively.exe");
        register_startup(&mut key, "Lively", true, exe).unwrap();
        assert_eq!(
            test.read("Lively").as_deref(),
            Some(r#""C:\Program Files\Lively\Lively.exe""#)
        );
        register_startup(&mut key, "Lively", false, exe).unwrap();
        assert_eq!(test.read("Lively"), None);
        key.set_run_value("Lively", None).unwrap();
    }

    /// TASK-01 depends on the update revision, which no manifest can hide: compare
    /// with what the Windows command interpreter prints for the same machine.
    #[test]
    fn the_windows_version_includes_the_update_revision() {
        let output = std::process::Command::new("cmd")
            .args(["/C", "ver"])
            .output()
            .unwrap();
        let text = String::from_utf8_lossy(&output.stdout).into_owned();
        let version = text
            .split("Version ")
            .nth(1)
            .and_then(|rest| rest.split(']').next())
            .unwrap_or_else(|| panic!("no version in {text:?}"));
        let numbers: Vec<u32> = version
            .split('.')
            .map(|n| n.trim().parse().unwrap())
            .collect();
        assert_eq!(
            [numbers[0], numbers[1], numbers[2], numbers[3]],
            {
                let (major, minor, build, revision) = windows_version();
                [major, minor, build, revision]
            },
            "{text:?}"
        );
    }

    #[test]
    fn the_startup_task_needs_a_package() {
        assert!(!packaged());
        assert!(WinStartupTask::open().is_err());
    }

    #[test]
    fn system_record_is_filled_in() {
        let record = system_record("3.0.0");
        assert!(windows_version().2 >= 17763);
        assert!(!record.packaged);
        assert!(record.culture.contains('-'), "{}", record.culture);
        assert!(record.os.starts_with("Microsoft Windows"), "{}", record.os);
        assert!(!record.cpus.is_empty());
        assert!(!record.gpus.is_empty());
        assert!(record.gpus.iter().all(|name| !name.is_empty()));
        assert!(record.to_string().contains("Lively v3.0.0 x64"));
    }
}
