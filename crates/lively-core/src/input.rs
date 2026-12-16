//! Demand-scoped raw input; a single posted flush coalesces bursts without an idle timer.
use lively_desktop::input::{InputContext, InputForwarder, RawEvent, RawInputRegistration};
use lively_models::{InputForwardMode, SettingsModel};
use windows::Win32::{Foundation::*, UI::WindowsAndMessaging::*};
pub const FLUSH: u32 = WM_APP + 3;
pub struct Input {
    window: HWND,
    registration: Option<RawInputRegistration>,
    mode: InputForwardMode,
    forwarder: InputForwarder,
    pending: bool,
}
impl Input {
    pub fn new(window: HWND) -> Self {
        Self {
            window,
            registration: None,
            mode: InputForwardMode::off,
            forwarder: InputForwarder::default(),
            pending: false,
        }
    }
    pub fn reconcile(&mut self, settings: &SettingsModel, active: bool) -> anyhow::Result<()> {
        let mode = if active {
            settings.input_forward
        } else {
            InputForwardMode::off
        };
        if mode != self.mode {
            self.registration = None;
            self.registration = RawInputRegistration::register(self.window, mode)?;
            self.mode = mode;
        }
        Ok(())
    }
    pub fn raw(
        &mut self,
        message: &MSG,
        settings: &SettingsModel,
        wallpapers: &crate::wallpapers::Wallpapers,
    ) -> anyhow::Result<()> {
        struct Cleanup(MSG);
        impl Drop for Cleanup {
            fn drop(&mut self) {
                // SAFETY: DefWindowProc performs WM_INPUT cleanup with the original scalar message on its owning thread.
                unsafe {
                    DefWindowProcW(self.0.hwnd, self.0.message, self.0.wParam, self.0.lParam);
                }
            }
        }
        let _cleanup = Cleanup(*message);
        let Some(event) = lively_desktop::input::decode(windows::Win32::UI::Input::HRAWINPUT(
            message.lParam.0 as *mut _,
        ))?
        else {
            return Ok(());
        };
        let mut point = POINT::default();
        // SAFETY: point is writable and GetForegroundWindow is read-only.
        let foreground = unsafe {
            GetCursorPos(&mut point)?;
            GetForegroundWindow()
        };
        let (x, y) = match event {
            RawEvent::Mouse { x, y, .. } => (x, y),
            _ => (point.x, point.y),
        };
        let display = wallpapers
            .displays
            .iter()
            .find(|d| {
                x >= d.bounds.x
                    && y >= d.bounds.y
                    && i64::from(x) < d.bounds.right()
                    && i64::from(y) < d.bounds.bottom()
            })
            .or_else(|| wallpapers.displays.iter().find(|d| d.is_primary))
            .ok_or_else(|| anyhow::anyhow!("input has no display"))?;
        let Some(bounds) = lively_desktop::display::virtual_bounds(&wallpapers.displays) else {
            return Ok(());
        };
        let surfaces = wallpapers.surfaces();
        let desktop = matches!(
            lively_common::platform::class_name(foreground).as_str(),
            "WorkerW" | "Progman"
        );
        self.forwarder.event(
            event,
            &InputContext {
                mode: settings.input_forward,
                desktop,
                movement_always: settings.mouse_input_mov_always,
                arrangement: settings.wallpaper_arrangement,
                source_display: display,
                virtual_bounds: bounds,
                surfaces: &surfaces,
            },
        )?;
        if !self.pending {
            // SAFETY: posts a pointer-free notification to this owned message window.
            unsafe {
                PostMessageW(Some(self.window), FLUSH, WPARAM(0), LPARAM(0))?;
            }
            self.pending = true;
        }
        Ok(())
    }
    pub fn flush(&mut self, wallpapers: &crate::wallpapers::Wallpapers) -> anyhow::Result<()> {
        self.pending = false;
        self.forwarder.frame(&wallpapers.surfaces())?;
        Ok(())
    }
}
