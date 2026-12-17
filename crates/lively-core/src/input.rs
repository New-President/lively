//! Demand-scoped raw input; a single posted flush coalesces bursts without an idle timer.
use lively_desktop::input::{InputContext, InputForwarder, RawEvent, RawInputRegistration};
use lively_models::{InputForwardMode, SettingsModel};
use windows::Win32::{Foundation::*, UI::WindowsAndMessaging::*};
pub const FLUSH: u32 = WM_APP + 3;
pub struct Input {
    window: HWND,
    desktop_windows: [HWND; 2],
    registration: Option<RawInputRegistration>,
    mode: InputForwardMode,
    forwarder: InputForwarder,
    pending: bool,
}
impl Input {
    pub fn new(window: HWND) -> Self {
        Self {
            window,
            desktop_windows: [HWND::default(); 2],
            registration: None,
            mode: InputForwardMode::off,
            forwarder: InputForwarder::default(),
            pending: false,
        }
    }
    pub fn refresh_desktop_windows(&mut self) {
        use lively_common::platform::desktop::{desktop_worker_w, progman};
        self.desktop_windows = [
            progman().unwrap_or_default(),
            desktop_worker_w().unwrap_or_default(),
        ];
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
        event: RawEvent,
        settings: &SettingsModel,
        wallpapers: &crate::wallpapers::Wallpapers,
    ) -> anyhow::Result<()> {
        let mut point = POINT::default();
        // SAFETY: point is writable and GetForegroundWindow is read-only.
        let foreground = unsafe {
            if matches!(event, RawEvent::Keyboard { .. }) {
                GetCursorPos(&mut point)?;
            }
            GetForegroundWindow()
        };
        self.route(event, point, foreground, settings, wallpapers)
    }

    fn route(
        &mut self,
        event: RawEvent,
        point: POINT,
        foreground: HWND,
        settings: &SettingsModel,
        wallpapers: &crate::wallpapers::Wallpapers,
    ) -> anyhow::Result<()> {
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
        let desktop = !foreground.is_invalid() && self.desktop_windows.contains(&foreground);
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

pub fn read_raw(message: &MSG) -> windows::core::Result<Option<RawEvent>> {
    let event = lively_desktop::input::decode(windows::Win32::UI::Input::HRAWINPUT(
        message.lParam.0 as *mut _,
    ));
    // SAFETY: the original scalar message is still on its owning thread; DefWindowProc
    // performs WM_INPUT cleanup even when decoding failed.
    unsafe {
        DefWindowProcW(
            message.hwnd,
            message.message,
            message.wParam,
            message.lParam,
        );
    }
    event
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{message_window::MessageWindow, wallpapers::Wallpapers};
    use lively_desktop::contract::*;
    use lively_models::{DisplayMonitor, Rectangle, WallpaperArrangement};
    use serde_json::json;

    struct HiddenLayer;

    impl DesktopLayer for HiddenLayer {
        fn attach(
            &mut self,
            _: WallpaperSurface,
            _: WallpaperArrangement,
        ) -> Result<(), LayerError> {
            Ok(())
        }

        fn detach(&mut self, _: WallpaperId) {}

        fn relayout(&mut self, _: WallpaperArrangement) -> Result<(), LayerError> {
            Ok(())
        }
    }

    fn input_target() -> (tempfile::TempDir, MessageWindow, Wallpapers) {
        let root = tempfile::tempdir().unwrap();
        let paths = lively_common::CommonPaths::new(root.path(), root.path());
        let settings = SettingsModel {
            wallpaper_dir: Some(root.path().join("Library").to_string_lossy().into_owned()),
            ..Default::default()
        };
        lively_common::JsonStorage::store(
            root.path().join("LivelyInfo.json"),
            &json!({"Type":1, "FileName":"index.html"}),
        )
        .unwrap();
        std::fs::write(root.path().join("index.html"), "<html></html>").unwrap();
        let receiver = MessageWindow::create(false).unwrap();
        let (sender, _commands) = tokio::sync::mpsc::unbounded_channel();
        let mut wallpapers = Wallpapers::new(
            vec![DisplayMonitor {
                device_id: Some("virtual-1".into()),
                is_primary: true,
                index: 1,
                bounds: Rectangle::new(0, 0, 320, 240),
                ..Default::default()
            }],
            Box::new(HiddenLayer),
            sender,
        );
        wallpapers
            .set(&paths, &settings, root.path(), "virtual-1", true)
            .unwrap();
        wallpapers
            .event(
                json!({"id":"1","msg":{"Type":0,"Hwnd":receiver.handle().0 as usize}}),
                settings.wallpaper_arrangement,
            )
            .unwrap();
        wallpapers
            .event(
                json!({"id":"1","msg":{"Type":2}}),
                settings.wallpaper_arrangement,
            )
            .unwrap();
        (root, receiver, wallpapers)
    }

    fn received(window: HWND, event: u32) -> bool {
        let mut message = MSG::default();
        // SAFETY: reads only this test's own window queue into writable storage.
        unsafe { PeekMessageW(&mut message, Some(window), event, event, PM_REMOVE).as_bool() }
    }

    #[test]
    fn background_mouse_movement_follows_the_setting() {
        let (_root, target, wallpapers) = input_target();
        let mut input = Input::new(target.handle());
        let progman = HWND(std::ptr::dangling_mut());
        let editor = HWND(3 as *mut _);
        input.desktop_windows[0] = progman;
        let point = POINT { x: 50, y: 50 };
        let event = RawEvent::Mouse {
            x: 50,
            y: 50,
            buttons: 0,
        };
        for (foreground, mode, move_always, expected) in [
            (editor, InputForwardMode::mouse, false, false),
            (editor, InputForwardMode::mouse, true, true),
            (progman, InputForwardMode::mouse, false, true),
            (editor, InputForwardMode::off, true, false),
        ] {
            let settings = SettingsModel {
                input_forward: mode,
                mouse_input_mov_always: move_always,
                ..Default::default()
            };
            input
                .route(event, point, foreground, &settings, &wallpapers)
                .unwrap();
            input.flush(&wallpapers).unwrap();
            assert_eq!(received(target.handle(), WM_MOUSEMOVE), expected);
        }
    }

    #[test]
    fn clicks_and_keys_only_reach_wallpapers_from_the_desktop() {
        let (_root, target, wallpapers) = input_target();
        let mut input = Input::new(target.handle());
        let progman = HWND(std::ptr::dangling_mut());
        let desktop_worker = HWND(2 as *mut _);
        let editor = HWND(3 as *mut _);
        input.desktop_windows = [progman, desktop_worker];
        let settings = SettingsModel {
            input_forward: InputForwardMode::mousekeyboard,
            mouse_input_mov_always: true,
            ..Default::default()
        };
        let point = POINT { x: 50, y: 50 };
        for (foreground, allowed) in [
            (editor, false),
            (HWND::default(), false),
            (progman, true),
            (desktop_worker, true),
        ] {
            for (event, message) in [
                (
                    RawEvent::Mouse {
                        x: 50,
                        y: 50,
                        buttons: 0x5,
                    },
                    WM_LBUTTONDOWN,
                ),
                (
                    RawEvent::Keyboard {
                        message: WM_KEYDOWN,
                        key: 65,
                        scan_code: 30,
                        flags: 0,
                    },
                    WM_KEYDOWN,
                ),
            ] {
                input
                    .route(event, point, foreground, &settings, &wallpapers)
                    .unwrap();
                assert_eq!(received(target.handle(), message), allowed);
            }
        }
    }
}
