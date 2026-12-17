//! Physical-pixel monitor geometry and message-driven display refresh.
use lively_models::{DisplayIdentificationMode, DisplayMonitor, IntPtr, Rectangle};
use sha2::{Digest, Sha256};
use windows::{
    Win32::{
        Foundation::*,
        Graphics::Gdi::*,
        UI::{HiDpi::*, WindowsAndMessaging::*},
    },
    core::{BOOL, PCWSTR},
};
pub fn same_display(
    a: &DisplayMonitor,
    b: &DisplayMonitor,
    mode: DisplayIdentificationMode,
) -> bool {
    if mode == DisplayIdentificationMode::deviceName {
        a.device_name == b.device_name
    } else if mode == DisplayIdentificationMode::screenLayout {
        a.bounds == b.bounds
    } else {
        a.device_id == b.device_id
    }
}
pub fn fallback_id(bounds: Rectangle, remote: bool) -> String {
    let digest = Sha256::digest(
        format!(
            "{}-{}-{}-{}",
            bounds.x, bounds.y, bounds.width, bounds.height
        )
        .as_bytes(),
    );
    format!(
        "\\\\?\\DISPLAY#{}DISPLAY#{digest:x}",
        if remote { "REMOTE" } else { "LOCAL" }
    )
}
fn rect(r: RECT) -> Rectangle {
    Rectangle::new(r.left, r.top, r.right - r.left, r.bottom - r.top)
}
fn string(s: &[u16]) -> String {
    String::from_utf16_lossy(&s[..s.iter().position(|x| *x == 0).unwrap_or(s.len())])
}
#[derive(Clone, Debug)]
pub struct Display {
    pub monitor: DisplayMonitor,
    pub dpi: (u32, u32),
}
/// The first monitor device that is attached to the desktop and is not a
/// mirroring driver, as `DisplayManager.GetDisplayDevice` selects it.
fn attached_device(mut devices: impl Iterator<Item = DISPLAY_DEVICEW>) -> Option<DISPLAY_DEVICEW> {
    devices.find(|d| {
        d.StateFlags.contains(DISPLAY_DEVICE_ATTACHED_TO_DESKTOP)
            && !d.StateFlags.contains(DISPLAY_DEVICE_MIRRORING_DRIVER)
    })
}
unsafe extern "system" fn collect(handle: HMONITOR, _: HDC, _: *mut RECT, data: LPARAM) -> BOOL {
    // SAFETY: enumerate passes an exclusive live Vec for the synchronous callback.
    let monitors = unsafe { &mut *(data.0 as *mut Vec<HMONITOR>) };
    monitors.push(handle);
    BOOL(1)
}

fn query_monitor(handle: HMONITOR) -> windows::core::Result<Display> {
    let mut info = MONITORINFOEXW::default();
    info.monitorInfo.cbSize = std::mem::size_of::<MONITORINFOEXW>() as u32;
    // SAFETY: info begins with MONITORINFO and has the advertised size.
    unsafe { GetMonitorInfoW(handle, &mut info.monitorInfo) }.ok()?;
    let device = attached_device((0..).map_while(|index| {
        let mut device = DISPLAY_DEVICEW {
            cb: std::mem::size_of::<DISPLAY_DEVICEW>() as u32,
            ..Default::default()
        };
        // SAFETY: device has the required size and info.szDevice is NUL terminated.
        unsafe {
            EnumDisplayDevicesW(
                PCWSTR(info.szDevice.as_ptr()),
                index,
                &mut device,
                EDD_GET_DEVICE_INTERFACE_NAME,
            )
        }
        .as_bool()
        .then_some(device)
    }));
    let bounds = rect(info.monitorInfo.rcMonitor);
    // SAFETY: Read-only system metric query.
    let remote = unsafe { GetSystemMetrics(SM_REMOTESESSION) != 0 };
    let id = device.map_or_else(String::new, |d| string(&d.DeviceID));
    let monitor = DisplayMonitor {
        bounds,
        working_area: rect(info.monitorInfo.rcWork),
        device_name: Some(string(&info.szDevice)),
        device_id: Some(if id.trim().is_empty() {
            fallback_id(bounds, remote)
        } else {
            id
        }),
        display_name: Some(device.map_or_else(|| "Display".into(), |d| string(&d.DeviceString))),
        h_monitor: IntPtr {
            value: handle.0 as i64,
            ..Default::default()
        },
        is_primary: info.monitorInfo.dwFlags & 1 != 0,
        ..Default::default()
    };
    let (mut x, mut y) = (0, 0);
    // SAFETY: The enumerated monitor is valid and output pointers are writable.
    let dpi = unsafe { GetDpiForMonitor(handle, MDT_EFFECTIVE_DPI, &mut x, &mut y) };
    Ok(Display {
        monitor,
        dpi: dpi.map_or((96, 96), |()| (x, y)),
    })
}

fn indexed_displays(
    monitors: impl IntoIterator<Item = HMONITOR>,
    mut query: impl FnMut(HMONITOR) -> windows::core::Result<Display>,
) -> windows::core::Result<Vec<Display>> {
    monitors
        .into_iter()
        .enumerate()
        .map(|(index, handle)| {
            let mut display = query(handle)?;
            display.monitor.index = index as i32 + 1;
            Ok(display)
        })
        .collect()
}

pub fn enumerate() -> windows::core::Result<Vec<Display>> {
    let mut monitors = Vec::<HMONITOR>::new();
    // SAFETY: monitors lives through the synchronous enumeration and is not aliased.
    unsafe {
        EnumDisplayMonitors(
            None,
            None,
            Some(collect),
            LPARAM(&mut monitors as *mut _ as isize),
        )
        .ok()?;
    }
    indexed_displays(monitors, query_monitor)
}
pub fn virtual_bounds(displays: &[DisplayMonitor]) -> Option<Rectangle> {
    let first = displays.first()?.bounds;
    let (mut left, mut top, mut right, mut bottom) =
        (first.x, first.y, first.right(), first.bottom());
    for d in displays {
        left = left.min(d.bounds.x);
        top = top.min(d.bounds.y);
        right = right.max(d.bounds.right());
        bottom = bottom.max(d.bounds.bottom());
    }
    Some(Rectangle::new(
        left,
        top,
        i32::try_from(right - i64::from(left)).ok()?,
        i32::try_from(bottom - i64::from(top)).ok()?,
    ))
}
#[derive(Default)]
pub struct DisplayManager {
    pub displays: Vec<Display>,
}
impl DisplayManager {
    pub fn refresh(&mut self) -> windows::core::Result<bool> {
        self.refresh_from(enumerate)
    }

    fn refresh_from(
        &mut self,
        enumerate: impl FnOnce() -> windows::core::Result<Vec<Display>>,
    ) -> windows::core::Result<bool> {
        let next = enumerate()?;
        let changed = self.displays.len() != next.len()
            || self
                .displays
                .iter()
                .zip(&next)
                .any(|(a, b)| a.monitor != b.monitor || a.dpi != b.dpi);
        self.displays = next;
        Ok(changed)
    }
    /// Called by the core's message window. Includes work-area and DPI changes.
    pub fn on_message(&mut self, message: u32) -> windows::core::Result<bool> {
        if matches!(message, WM_DISPLAYCHANGE | WM_SETTINGCHANGE | WM_DPICHANGED) {
            self.refresh()
        } else {
            Ok(false)
        }
    }
}

#[cfg(test)]
mod device_tests {
    use super::*;
    #[test]
    // DISP-03: the id comes from the first attached, non-mirroring device.
    fn skips_detached_and_mirroring_devices() {
        let device = |flags, id: u16| {
            let mut d = DISPLAY_DEVICEW {
                StateFlags: flags,
                ..Default::default()
            };
            d.DeviceID[0] = id;
            d
        };
        let devices = [
            device(Default::default(), b'a'.into()),
            device(
                DISPLAY_DEVICE_ATTACHED_TO_DESKTOP | DISPLAY_DEVICE_MIRRORING_DRIVER,
                b'b'.into(),
            ),
            device(DISPLAY_DEVICE_ATTACHED_TO_DESKTOP, b'c'.into()),
            device(DISPLAY_DEVICE_ATTACHED_TO_DESKTOP, b'd'.into()),
        ];
        let id = attached_device(devices.into_iter()).map(|d| string(&d.DeviceID));
        assert_eq!(id.as_deref(), Some("c"));
        assert!(attached_device(std::iter::once(devices[0])).is_none());
    }

    #[test]
    // DISP-01: the display list is rebuilt from the system on WM_DISPLAYCHANGE
    // (read-only enumeration) and by no unrelated message.
    fn a_display_change_message_refreshes_the_list() {
        use windows::Win32::UI::WindowsAndMessaging::{WM_DISPLAYCHANGE, WM_NULL, WM_SIZE};
        let mut manager = DisplayManager::default();
        for message in [WM_NULL, WM_SIZE] {
            assert!(!manager.on_message(message).unwrap());
            assert!(manager.displays.is_empty());
        }
        assert!(manager.on_message(WM_DISPLAYCHANGE).unwrap());
        assert!(!manager.displays.is_empty());
        // Nothing changed, so the next notification reports no change.
        assert!(!manager.on_message(WM_DISPLAYCHANGE).unwrap());
    }

    #[test]
    fn refresh_keeps_enumeration_order_and_previous_displays_on_query_error() {
        let mut manager = DisplayManager::default();
        let mut second = 0_u8;
        let mut first = 0_u8;
        let handles = [
            HMONITOR(std::ptr::from_mut(&mut second).cast()),
            HMONITOR(std::ptr::from_mut(&mut first).cast()),
        ];
        let query = |handle: HMONITOR| {
            Ok(Display {
                monitor: DisplayMonitor {
                    h_monitor: IntPtr {
                        value: handle.0 as i64,
                        ..Default::default()
                    },
                    ..Default::default()
                },
                dpi: (96, 96),
            })
        };
        assert!(
            manager
                .refresh_from(|| indexed_displays(handles, query))
                .unwrap()
        );
        let identities = |manager: &DisplayManager| {
            manager
                .displays
                .iter()
                .map(|d| (d.monitor.index, d.monitor.h_monitor.value))
                .collect::<Vec<_>>()
        };
        let expected = [(1, handles[0].0 as i64), (2, handles[1].0 as i64)];
        assert_eq!(identities(&manager), expected);
        assert!(
            !manager
                .refresh_from(|| indexed_displays(handles, query))
                .unwrap()
        );
        let result = manager.refresh_from(|| {
            indexed_displays(handles, |handle| {
                if handle == handles[1] {
                    return Err(windows::core::Error::from(E_FAIL));
                }
                query(handle)
            })
        });
        assert_eq!(result.unwrap_err().code(), E_FAIL);
        assert_eq!(identities(&manager), expected);
    }
}
