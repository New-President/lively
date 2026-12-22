//! Input routing and bounded mouse-move storage. Button messages are never queued.
use crate::contract::WallpaperId;
use lively_models::{InputForwardMode, Rectangle, WallpaperArrangement};
use std::collections::BTreeMap;
use windows::Win32::{Foundation::HWND, UI::WindowsAndMessaging::WM_LBUTTONDOWN};
pub fn allowed(
    mode: InputForwardMode,
    desktop: bool,
    always: bool,
    keyboard: bool,
    movement: bool,
) -> bool {
    if keyboard {
        mode == InputForwardMode::mousekeyboard && desktop
    } else {
        mode != InputForwardMode::off && (desktop || (movement && always))
    }
}
pub fn map_position(
    x: i32,
    y: i32,
    display: Rectangle,
    virtual_screen: Rectangle,
    arrangement: WallpaperArrangement,
) -> (i32, i32) {
    lively_common::window::mouse_local(
        x,
        y,
        if arrangement == WallpaperArrangement::span {
            virtual_screen
        } else {
            display
        },
    )
}
#[derive(Default)]
pub struct MoveCoalescer {
    pending: BTreeMap<WallpaperId, Option<(i32, i32)>>,
}

/// Owns this process's mouse/keyboard raw-input registration. Construct only
/// while at least one active wallpaper accepts input; drop when the last leaves.
pub struct RawInputRegistration {
    keyboard: bool,
}
impl RawInputRegistration {
    pub fn register(
        target: windows::Win32::Foundation::HWND,
        mode: InputForwardMode,
    ) -> windows::core::Result<Option<Self>> {
        use windows::Win32::UI::Input::*;
        if mode == InputForwardMode::off {
            return Ok(None);
        }
        let keyboard = mode == InputForwardMode::mousekeyboard;
        let devices = [
            RAWINPUTDEVICE {
                usUsagePage: 1,
                usUsage: 2,
                dwFlags: RIDEV_EXINPUTSINK,
                hwndTarget: target,
            },
            RAWINPUTDEVICE {
                usUsagePage: 1,
                usUsage: 6,
                dwFlags: RIDEV_EXINPUTSINK,
                hwndTarget: target,
            },
        ];
        // SAFETY: devices is a valid bounded array and target belongs to the core message thread.
        unsafe {
            RegisterRawInputDevices(
                &devices[..if keyboard { 2 } else { 1 }],
                std::mem::size_of::<RAWINPUTDEVICE>() as u32,
            )?;
        }
        Ok(Some(Self { keyboard }))
    }
}
impl Drop for RawInputRegistration {
    fn drop(&mut self) {
        use windows::Win32::UI::Input::*;
        let devices = [
            RAWINPUTDEVICE {
                usUsagePage: 1,
                usUsage: 2,
                dwFlags: RIDEV_REMOVE,
                ..Default::default()
            },
            RAWINPUTDEVICE {
                usUsagePage: 1,
                usUsage: 6,
                dwFlags: RIDEV_REMOVE,
                ..Default::default()
            },
        ];
        // SAFETY: Removal requires null targets; this guard owns these registrations.
        unsafe {
            let _ = RegisterRawInputDevices(
                &devices[..if self.keyboard { 2 } else { 1 }],
                std::mem::size_of::<RAWINPUTDEVICE>() as u32,
            );
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub enum RawEvent {
    Mouse {
        x: i32,
        y: i32,
        buttons: u16,
    },
    Keyboard {
        message: u32,
        key: u16,
        scan_code: u16,
        flags: u16,
    },
}

#[derive(Default)]
pub struct InputForwarder {
    moves: MoveCoalescer,
    held: usize,
    /// The web page that takes keys. The pages share one browser, so only one has the focus.
    focused: Option<HWND>,
}
pub struct InputContext<'a> {
    pub mode: InputForwardMode,
    pub desktop: bool,
    pub movement_always: bool,
    pub arrangement: WallpaperArrangement,
    pub source_display: &'a lively_models::DisplayMonitor,
    pub virtual_bounds: Rectangle,
    pub surfaces: &'a [crate::contract::WallpaperSurface],
}
impl InputForwarder {
    pub fn event(
        &mut self,
        event: RawEvent,
        context: &InputContext<'_>,
    ) -> lively_common::Result<()> {
        let mut button_events = Vec::new();
        if let RawEvent::Mouse { buttons, .. } = event
            && buttons & 0x0f != 0
            && allowed(context.mode, context.desktop, false, false, false)
        {
            button_events = button_messages(
                buttons,
                lively_common::platform::mouse_buttons_swapped(),
                &mut self.held,
            );
        }
        for surface in context.surfaces {
            let Some(window) = surface.input else {
                continue;
            };
            if !lively_common::factories::is_device_input_allowed(surface.category) {
                continue;
            }
            if context.arrangement != WallpaperArrangement::span
                && !crate::display::same_display(
                    &surface.display,
                    context.source_display,
                    lively_models::DisplayIdentificationMode::deviceId,
                )
            {
                continue;
            }
            match event {
                RawEvent::Mouse { x, y, buttons } => {
                    let (x, y) = map_position(
                        x,
                        y,
                        context.source_display.bounds,
                        context.virtual_bounds,
                        context.arrangement,
                    );
                    if buttons == 0
                        && allowed(
                            context.mode,
                            context.desktop,
                            context.movement_always,
                            false,
                            true,
                        )
                    {
                        self.moves.push(surface.id, x, y);
                    }
                    if allowed(context.mode, context.desktop, false, false, false) {
                        let pressed = button_events
                            .iter()
                            .any(|(message, _)| *message == WM_LBUTTONDOWN);
                        if pressed && is_web_page(surface.category) {
                            self.focused = Some(window); // the press focuses the page
                        }
                        for &(message, state) in &button_events {
                            lively_common::platform::forward_mouse(window, x, y, message, state)?;
                        }
                    }
                }
                RawEvent::Keyboard {
                    message,
                    key,
                    scan_code,
                    flags,
                } => {
                    if allowed(context.mode, context.desktop, false, true, false) {
                        if is_web_page(surface.category) && self.focused != Some(window) {
                            lively_common::platform::forward_focus(window)?;
                            self.focused = Some(window);
                        }
                        lively_common::platform::forward_keyboard(
                            window,
                            message,
                            key as usize,
                            scan_code as u8,
                            flags & 2 != 0, // RI_KEY_E0
                            flags & 1 == 0,
                        )?;
                    }
                }
            }
        }
        Ok(())
    }
    pub fn frame(
        &mut self,
        surfaces: &[crate::contract::WallpaperSurface],
    ) -> lively_common::Result<()> {
        let mut result = Ok(());
        self.moves.pending.retain(|id, _| {
            surfaces.iter().any(|surface| {
                surface.id == *id
                    && surface.input.is_some()
                    && lively_common::factories::is_device_input_allowed(surface.category)
            })
        });
        let held = self.held;
        self.moves.frame(|id, x, y| {
            if let Some(window) = surfaces.iter().find(|s| s.id == id).and_then(|s| s.input)
                && let Err(e) = lively_common::platform::forward_mouse(
                    window,
                    x,
                    y,
                    windows::Win32::UI::WindowsAndMessaging::WM_MOUSEMOVE,
                    held,
                )
            {
                result = Err(e);
            }
        });
        result
    }
}

fn is_web_page(kind: lively_models::WallpaperType) -> bool {
    use lively_models::WallpaperType;
    [
        WallpaperType::web,
        WallpaperType::webaudio,
        WallpaperType::url,
    ]
    .contains(&kind)
}

/// Messages for one raw packet's button bits. Only the primary button is
/// forwarded, as a left click, as `WinDesktopCore.RawInput_MouseDownRaw` does:
/// the other button opens the desktop's own menu. Press and release in one
/// packet are both kept.
pub fn button_messages(flags: u16, swapped: bool, held: &mut usize) -> Vec<(u32, usize)> {
    use windows::Win32::UI::WindowsAndMessaging::*;
    // RI_MOUSE_LEFT_BUTTON_DOWN/UP are bits 0 and 1, RIGHT are bits 2 and 3.
    let (down, up) = if swapped { (4, 8) } else { (1, 2) };
    let mut events = Vec::new();
    if flags & down != 0 {
        *held = 1; // MK_LBUTTON
        events.push((WM_LBUTTONDOWN, *held));
    }
    if flags & up != 0 {
        *held = 0;
        events.push((WM_LBUTTONUP, *held));
    }
    events
}
/// Decode one WM_INPUT; each mouse button bit is retained, including combined packets.
pub fn decode(
    handle: windows::Win32::UI::Input::HRAWINPUT,
) -> windows::core::Result<Option<RawEvent>> {
    use windows::Win32::{
        Foundation::POINT,
        UI::{Input::*, WindowsAndMessaging::GetCursorPos},
    };
    let mut data = RAWINPUT::default();
    let mut size = std::mem::size_of::<RAWINPUT>() as u32;
    // SAFETY: data has proper RAWINPUT alignment and size; header size matches the native ABI.
    let received = unsafe {
        GetRawInputData(
            handle,
            RID_INPUT,
            Some((&mut data as *mut RAWINPUT).cast()),
            &mut size,
            std::mem::size_of::<RAWINPUTHEADER>() as u32,
        )
    };
    if received == u32::MAX {
        return Err(windows::core::Error::from_thread());
    }
    // SAFETY: Only the union variant selected by the validated native header is accessed.
    unsafe {
        match data.header.dwType {
            0 => {
                let mut point = POINT::default();
                GetCursorPos(&mut point)?;
                Ok(Some(RawEvent::Mouse {
                    x: point.x,
                    y: point.y,
                    buttons: data.data.mouse.Anonymous.Anonymous.usButtonFlags,
                }))
            }
            1 => {
                let k = data.data.keyboard;
                Ok(Some(RawEvent::Keyboard {
                    message: k.Message,
                    key: k.VKey,
                    scan_code: k.MakeCode,
                    flags: k.Flags,
                }))
            }
            _ => Ok(None),
        }
    }
}
impl MoveCoalescer {
    pub fn push(&mut self, id: WallpaperId, x: i32, y: i32) {
        self.pending.insert(id, Some((x, y)));
    }
    /// Call once per frame. A button carries its own coordinates and is delivered
    /// immediately; it must not force an extra movement flush within the frame.
    pub fn frame(&mut self, mut send: impl FnMut(WallpaperId, i32, i32)) {
        for (id, position) in &mut self.pending {
            if let Some((x, y)) = position.take() {
                send(*id, x, y)
            }
        }
    }
    pub fn remove(&mut self, id: WallpaperId) {
        self.pending.remove(&id);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::contract::WallpaperSurface;
    use lively_models::{DisplayMonitor, WallpaperType};
    use windows::Win32::Foundation::HWND;

    #[test]
    fn movement_routes_to_eligible_surfaces_and_wheel_queues_nothing() {
        let display = DisplayMonitor {
            device_id: Some("source".into()),
            bounds: Rectangle::new(-100, 0, 100, 100),
            ..Default::default()
        };
        let other = DisplayMonitor {
            device_id: Some("other".into()),
            ..Default::default()
        };
        let surface = |id, category, display, input| WallpaperSurface {
            id: WallpaperId(id),
            window: HWND::default(),
            input,
            category,
            display,
            pid: None,
        };
        let input = Some(HWND::default());
        let surfaces = [
            surface(1, WallpaperType::web, display.clone(), input),
            surface(2, WallpaperType::web, other, input),
            surface(3, WallpaperType::video, display.clone(), input),
            surface(4, WallpaperType::web, display.clone(), None),
        ];
        let mut context = InputContext {
            mode: InputForwardMode::mouse,
            desktop: false,
            movement_always: true,
            arrangement: WallpaperArrangement::per,
            source_display: &display,
            virtual_bounds: Rectangle::new(-200, 0, 200, 100),
            surfaces: &surfaces,
        };
        let mut forwarder = InputForwarder::default();
        let packet = |buttons| RawEvent::Mouse {
            x: -25,
            y: 25,
            buttons,
        };
        // This uses the event router and drains the queue without calling a native sender.
        forwarder.event(packet(0x0400), &context).unwrap();
        forwarder
            .moves
            .frame(|_, _, _| panic!("wheel enqueued movement"));
        forwarder.event(packet(0), &context).unwrap();
        let mut sent = Vec::new();
        forwarder.moves.frame(|id, x, y| sent.push((id, x, y)));
        assert_eq!(sent, [(WallpaperId(1), 75, 25)]);
        context.arrangement = WallpaperArrangement::span;
        forwarder.event(packet(0), &context).unwrap();
        sent.clear();
        forwarder.moves.frame(|id, x, y| sent.push((id, x, y)));
        assert_eq!(sent, [(WallpaperId(1), 175, 25), (WallpaperId(2), 175, 25)]);
    }
}
