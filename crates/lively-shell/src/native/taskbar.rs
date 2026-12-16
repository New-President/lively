//! The only code that changes the taskbar, and the probes for other taskbar tools.
use std::{io, mem::size_of};

use windows::{
    Win32::{
        Foundation::*,
        System::{Diagnostics::ToolHelp::*, LibraryLoader::*, Threading::*},
        UI::WindowsAndMessaging::*,
    },
    core::{HRESULT, PCWSTR, s, w},
};

use super::{io_error, wide};
use crate::taskbar::{Accent, ConflictProbe, TaskbarSystem};

/// `WINDOWCOMPOSITIONATTRIBDATA`.
#[repr(C)]
struct Composition {
    attribute: u32,
    data: *mut Accent,
    size: usize,
}

const WCA_ACCENT_POLICY: u32 = 19;

type SetAttribute = unsafe extern "system" fn(HWND, *mut Composition) -> i32;

/// Undocumented and in no import library, so it is looked up at run time.
fn set_attribute() -> io::Result<SetAttribute> {
    // SAFETY: user32 is loaded in every process with windows, and the export has
    // had this signature since Windows 7.
    unsafe {
        let user32 = GetModuleHandleW(w!("user32.dll")).map_err(io_error)?;
        let export = GetProcAddress(user32, s!("SetWindowCompositionAttribute"))
            .ok_or_else(|| io::Error::other("SetWindowCompositionAttribute is missing"))?;
        Ok(std::mem::transmute::<
            unsafe extern "system" fn() -> isize,
            SetAttribute,
        >(export))
    }
}

/// The primary and secondary taskbar windows, found anew on every call so an
/// Explorer restart needs no handling.
pub struct WinTaskbars {
    primary: Vec<u16>,
    secondary: Vec<u16>,
}

impl Default for WinTaskbars {
    fn default() -> Self {
        Self::with_classes("Shell_TrayWnd", "Shell_SecondaryTrayWnd")
    }
}

impl WinTaskbars {
    fn with_classes(primary: &str, secondary: &str) -> Self {
        Self {
            primary: wide(primary),
            secondary: wide(secondary),
        }
    }

    fn windows(&self) -> Vec<HWND> {
        let mut windows = Vec::new();
        // SAFETY: terminated class names; the handles are only borrowed.
        unsafe {
            if let Ok(window) = FindWindowW(PCWSTR(self.primary.as_ptr()), PCWSTR::null()) {
                windows.push(window);
            }
            let mut previous = None;
            while let Ok(window) = FindWindowExW(
                None,
                previous,
                PCWSTR(self.secondary.as_ptr()),
                PCWSTR::null(),
            ) {
                windows.push(window);
                previous = Some(window);
            }
        }
        windows
    }
}

/// A taskbar that vanished between enumeration and use is not an error.
fn still_there(window: HWND, error: io::Error) -> io::Result<()> {
    // SAFETY: IsWindow accepts any handle value.
    if unsafe { IsWindow(Some(window)) }.as_bool() {
        Err(error)
    } else {
        Ok(())
    }
}

impl TaskbarSystem for WinTaskbars {
    fn apply_all(&mut self, mut accent: Accent) -> io::Result<()> {
        let set = set_attribute()?;
        for window in self.windows() {
            let mut data = Composition {
                attribute: WCA_ACCENT_POLICY,
                data: &mut accent,
                size: size_of::<Accent>(),
            };
            // SAFETY: the same undocumented call and layout as upstream; both
            // structures live through this synchronous call.
            if unsafe { set(window, &mut data) } == 0 {
                still_there(window, io::Error::last_os_error())?;
            }
        }
        Ok(())
    }

    fn reset_all(&mut self) -> io::Result<()> {
        for window in self.windows() {
            // Posted, so that a hung Explorer cannot block the core.
            // SAFETY: a notification without pointers.
            let posted = unsafe {
                PostMessageW(Some(window), WM_DWMCOMPOSITIONCHANGED, WPARAM(0), LPARAM(0))
            };
            if let Err(error) = posted {
                still_there(window, io_error(error))?;
            }
        }
        Ok(())
    }
}

struct Handle(HANDLE);

impl Drop for Handle {
    fn drop(&mut self) {
        // SAFETY: an owned kernel handle.
        unsafe {
            let _ = CloseHandle(self.0);
        }
    }
}

/// Read-only detection of TranslucentTB and TaskbarX.
pub struct WinConflicts {
    mutex: String,
    process: String,
}

impl Default for WinConflicts {
    fn default() -> Self {
        Self {
            mutex: "344635E9-9AE4-4E60-B128-D53E25AB70A7".into(),
            process: "TaskbarX.exe".into(),
        }
    }
}

impl ConflictProbe for WinConflicts {
    fn translucent_tb_mutex(&self) -> io::Result<bool> {
        let name = wide(&self.mutex);
        // SAFETY: opens, never acquires; the handle is closed by `Handle`.
        match unsafe { OpenMutexW(SYNCHRONIZATION_SYNCHRONIZE, false, PCWSTR(name.as_ptr())) } {
            Ok(handle) => {
                drop(Handle(handle));
                Ok(true)
            }
            Err(error) if error.code() == HRESULT::from_win32(ERROR_FILE_NOT_FOUND.0) => Ok(false),
            Err(error) => Err(io_error(error)),
        }
    }

    fn taskbar_x_process(&self) -> io::Result<bool> {
        // SAFETY: the snapshot is owned by `Handle`; the entry size is set.
        unsafe {
            let snapshot =
                Handle(CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0).map_err(io_error)?);
            let mut entry = PROCESSENTRY32W {
                dwSize: size_of::<PROCESSENTRY32W>() as u32,
                ..Default::default()
            };
            let mut next = Process32FirstW(snapshot.0, &mut entry);
            while next.is_ok() {
                let length = entry
                    .szExeFile
                    .iter()
                    .position(|&c| c == 0)
                    .unwrap_or(entry.szExeFile.len());
                if String::from_utf16_lossy(&entry.szExeFile[..length])
                    .eq_ignore_ascii_case(&self.process)
                {
                    return Ok(true);
                }
                next = Process32NextW(snapshot.0, &mut entry);
            }
            match next {
                Err(error) if error.code() != HRESULT::from_win32(ERROR_NO_MORE_FILES.0) => {
                    Err(io_error(error))
                }
                _ => Ok(false),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A hidden window standing in for a taskbar.
    struct Stand(HWND);

    impl Stand {
        fn new(class: &[u16]) -> Self {
            unsafe extern "system" fn procedure(
                window: HWND,
                message: u32,
                wparam: WPARAM,
                lparam: LPARAM,
            ) -> LRESULT {
                // SAFETY: forwards the unchanged parameters.
                unsafe { DefWindowProcW(window, message, wparam, lparam) }
            }
            let descriptor = WNDCLASSW {
                lpfnWndProc: Some(procedure),
                lpszClassName: PCWSTR(class.as_ptr()),
                ..Default::default()
            };
            // SAFETY: the class name outlives registration; a second
            // registration of the same class fails harmlessly.
            unsafe {
                RegisterClassW(&descriptor);
                let window = CreateWindowExW(
                    WINDOW_EX_STYLE::default(),
                    PCWSTR(class.as_ptr()),
                    w!(""),
                    WINDOW_STYLE::default(),
                    0,
                    0,
                    0,
                    0,
                    None,
                    None,
                    None,
                    None,
                )
                .unwrap();
                Self(window)
            }
        }

        fn received_reset(&self) -> bool {
            let mut message = MSG::default();
            // SAFETY: writable message for this thread's own window.
            unsafe {
                PeekMessageW(
                    &mut message,
                    Some(self.0),
                    WM_DWMCOMPOSITIONCHANGED,
                    WM_DWMCOMPOSITIONCHANGED,
                    PM_REMOVE,
                )
            }
            .as_bool()
        }
    }

    impl Drop for Stand {
        fn drop(&mut self) {
            // SAFETY: created by this thread.
            unsafe {
                let _ = DestroyWindow(self.0);
            }
        }
    }

    #[test]
    fn primary_and_every_secondary_taskbar_are_addressed() {
        let primary = format!("LivelyRsTest.Primary{}", std::process::id());
        let secondary = format!("LivelyRsTest.Secondary{}", std::process::id());
        let stands = [
            Stand::new(&wide(&primary)),
            Stand::new(&wide(&secondary)),
            Stand::new(&wide(&secondary)),
        ];
        let mut taskbars = WinTaskbars::with_classes(&primary, &secondary);
        let found = taskbars.windows();
        assert_eq!(found.len(), 3);
        assert!(stands.iter().all(|stand| found.contains(&stand.0)));
        taskbars
            .apply_all(Accent {
                state: 2,
                gradient: 0x00FF_FFFF,
                ..Default::default()
            })
            .unwrap();
        taskbars.reset_all().unwrap();
        assert!(stands.iter().all(Stand::received_reset));
    }

    #[test]
    fn other_tools_are_detected_by_mutex_and_process() {
        let name = format!("LivelyRsTest-conflict-{}", std::process::id());
        let own = std::env::current_exe().unwrap();
        let probe = WinConflicts {
            mutex: name.clone(),
            process: own.file_name().unwrap().to_string_lossy().into_owned(),
        };
        assert!(!probe.translucent_tb_mutex().unwrap());
        let wide_name = wide(&name);
        // SAFETY: an unowned, uniquely named test mutex closed by `Handle`.
        let mutex =
            Handle(unsafe { CreateMutexW(None, false, PCWSTR(wide_name.as_ptr())) }.unwrap());
        assert!(probe.translucent_tb_mutex().unwrap());
        drop(mutex);
        assert!(!probe.translucent_tb_mutex().unwrap());
        assert!(probe.taskbar_x_process().unwrap());
        let absent = WinConflicts {
            process: format!("{name}.exe"),
            ..Default::default()
        };
        assert!(!absent.taskbar_x_process().unwrap());
    }
}
