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

    /// Two side by side displays and a web wallpaper per display; each wallpaper's input
    /// window is its own message window, so the test can see where a key was delivered.
    fn two_displays(
        arrangement: WallpaperArrangement,
    ) -> (tempfile::TempDir, [MessageWindow; 2], Wallpapers) {
        let root = tempfile::tempdir().unwrap();
        let paths = lively_common::CommonPaths::new(root.path(), root.path());
        let settings = SettingsModel {
            wallpaper_dir: Some(root.path().join("Library").to_string_lossy().into_owned()),
            wallpaper_arrangement: arrangement,
            ..Default::default()
        };
        lively_common::JsonStorage::store(
            root.path().join("LivelyInfo.json"),
            &json!({"Type":1, "FileName":"index.html"}),
        )
        .unwrap();
        std::fs::write(root.path().join("index.html"), "<html></html>").unwrap();
        let receivers = [
            MessageWindow::create(false).unwrap(),
            MessageWindow::create(false).unwrap(),
        ];
        let (sender, _commands) = tokio::sync::mpsc::unbounded_channel();
        let display = |index: i32, x: i32| DisplayMonitor {
            device_id: Some(format!("virtual-{index}")),
            is_primary: index == 1,
            index,
            bounds: Rectangle::new(x, 0, 320, 240),
            ..Default::default()
        };
        let mut wallpapers = Wallpapers::new(
            vec![display(1, 0), display(2, 320)],
            Box::new(HiddenLayer),
            sender,
        );
        // Per display: one by one. Duplicate and span: one request fills every display or all.
        let monitors: &[&str] = if arrangement == WallpaperArrangement::per {
            &["virtual-1", "virtual-2"]
        } else {
            &["virtual-1"]
        };
        for monitor in monitors {
            wallpapers
                .set(&paths, &settings, root.path(), monitor, true)
                .unwrap();
        }
        let running = wallpapers.running.len();
        assert_eq!(
            running,
            if arrangement == WallpaperArrangement::span {
                1
            } else {
                2
            }
        );
        for (index, receiver) in receivers.iter().enumerate().take(running) {
            let id = (index + 1).to_string();
            for message in [
                json!({"Type":0,"Hwnd":receiver.handle().0 as usize}),
                json!({"Type":2}),
            ] {
                wallpapers
                    .event(json!({"id":id,"msg":message}), arrangement)
                    .unwrap();
            }
        }
        (root, receivers, wallpapers)
    }

    /// The `wParam` and `lParam` of one posted message of `event`, if there is one.
    fn received_with(window: HWND, event: u32) -> Option<(usize, isize)> {
        let mut message = MSG::default();
        // SAFETY: reads only this test's own window queue into writable storage.
        unsafe { PeekMessageW(&mut message, Some(window), event, event, PM_REMOVE).as_bool() }
            .then_some((message.wParam.0, message.lParam.0))
    }

    #[test]
    // INP-06: a page is told once that it has the keyboard, again when keys move to it from
    // another page, and not after a press, which focuses the page itself. The click that brings
    // the desktop to the front arrives as a release only.
    fn pages_get_the_focus_before_the_first_key() {
        let progman = HWND(std::ptr::dangling_mut());
        let settings = SettingsModel {
            input_forward: InputForwardMode::mousekeyboard,
            ..Default::default()
        };
        let (_root, receivers, wallpapers) = two_displays(WallpaperArrangement::per);
        let mut input = Input::new(receivers[0].handle());
        input.desktop_windows[0] = progman;
        let key = RawEvent::Keyboard {
            message: WM_KEYDOWN,
            key: 65,
            scan_code: 30,
            flags: 0,
        };
        let mouse = |x, buttons| RawEvent::Mouse { x, y: 50, buttons };
        // SAFETY: a read-only query of the button setting.
        let swapped = unsafe { GetSystemMetrics(SM_SWAPBUTTON) } != 0;
        let (press, release) = if swapped { (4, 8) } else { (1, 2) };
        for (event, x, focused) in [
            (mouse(50, release), 50, [false, false]),
            (key, 50, [true, false]),
            (key, 50, [false, false]),
            (key, 400, [false, true]),
            (key, 50, [true, false]),
            (mouse(400, press), 400, [false, false]),
            (key, 400, [false, false]),
        ] {
            let point = POINT { x, y: 50 };
            input
                .route(event, point, progman, &settings, &wallpapers)
                .unwrap();
            for (receiver, focused) in receivers.iter().zip(focused) {
                let got = received_with(receiver.handle(), WM_SETFOCUS).is_some();
                assert_eq!(got, focused, "cursor {x}");
            }
        }
    }

    #[test]
    // INP-06: a key goes, with its scan code and state in `lParam`, to the wallpaper on the
    // cursor's display, to the spanning wallpaper wherever the cursor is, and to none off the
    // desktop.
    fn keys_reach_the_wallpaper_on_the_cursors_display_or_all_when_spanning() {
        let progman = HWND(std::ptr::dangling_mut());
        let settings = |arrangement| SettingsModel {
            input_forward: InputForwardMode::mousekeyboard,
            wallpaper_arrangement: arrangement,
            ..Default::default()
        };
        let key = |message, flags| RawEvent::Keyboard {
            message,
            key: 65,
            scan_code: 30,
            flags,
        };
        for (arrangement, cursor_x, delivered) in [
            (WallpaperArrangement::per, 400, [false, true]),
            (WallpaperArrangement::per, 50, [true, false]),
            (WallpaperArrangement::duplicate, 400, [false, true]),
            // The one spanning wallpaper lives on the primary display, yet gets keys typed over the second.
            (WallpaperArrangement::span, 400, [true, false]),
            (WallpaperArrangement::span, 50, [true, false]),
        ] {
            let (_root, receivers, wallpapers) = two_displays(arrangement);
            let mut input = Input::new(receivers[0].handle());
            input.desktop_windows[0] = progman;
            let point = POINT { x: cursor_x, y: 50 };
            for (message, flags, bits) in [
                (WM_KEYDOWN, 0, 0x001e0001_u32),
                (WM_KEYUP, 1, 0xc01e0001),
                (WM_KEYDOWN, 2, 0x011e0001),
                (WM_KEYUP, 3, 0xc11e0001),
            ] {
                input
                    .route(
                        key(message, flags),
                        point,
                        progman,
                        &settings(arrangement),
                        &wallpapers,
                    )
                    .unwrap();
                for (receiver, delivered) in receivers.iter().zip(delivered) {
                    let got = received_with(receiver.handle(), message);
                    assert_eq!(
                        got.is_some(),
                        delivered,
                        "{arrangement:?}, cursor {cursor_x}, message {message:#x}"
                    );
                    if let Some((key, lparam)) = got {
                        assert_eq!((key, lparam as u32), (65, bits));
                    }
                }
            }
            // Away from the desktop nothing is delivered, whatever the arrangement.
            input
                .route(
                    key(WM_KEYDOWN, 0),
                    point,
                    HWND(3 as *mut _),
                    &settings(arrangement),
                    &wallpapers,
                )
                .unwrap();
            assert!(
                receivers
                    .iter()
                    .all(|r| received_with(r.handle(), WM_KEYDOWN).is_none())
            );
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
