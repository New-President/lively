//! How the window looks and feels: title bar, display map, colour picker, badge, tip and the
//! picture behind the page. Included by the tests of the window binary.
use super::*;

thread_local! {
    pub(super) static TIME: std::cell::Cell<Option<std::time::Duration>> = const { std::cell::Cell::new(None) };
}

const WIDTH: usize = 875;
/// The accent colour of the light palette without a system accent colour.
const ACCENT: [u8; 3] = [0x00, 0x5f, 0xb8];

/// The window's picture, for reading single pixels.
pub(super) struct Picture(Vec<slint::Rgb8Pixel>);
impl Picture {
    pub(super) fn at(&self, x: usize, y: usize) -> [u8; 3] {
        let pixel = self.0[y * WIDTH + x];
        [pixel.r, pixel.g, pixel.b]
    }
    fn area_of(&self, color: [u8; 3]) -> Option<[usize; 4]> {
        bounds((0..self.0.len()).filter(|i| self.at(i % WIDTH, i / WIDTH) == color))
    }

    pub(super) fn changed_on_page(&self, other: &Self) -> Option<[usize; 4]> {
        bounds((0..self.0.len()).filter(|&i| i % WIDTH > 224 && self.0[i] != other.0[i]))
    }
}

fn bounds(indices: impl Iterator<Item = usize>) -> Option<[usize; 4]> {
    indices.fold(None, |area, i| {
        let (x, y) = (i % WIDTH, i / WIDTH);
        let [left, top, right, bottom] = area.unwrap_or([x, y, x, y]);
        Some([left.min(x), top.min(y), right.max(x), bottom.max(y)])
    })
}

impl Harness {
    pub(super) fn draw(&self) -> Picture {
        self.draw_frames(2)
    }

    pub(super) fn draw_frames(&self, frames: usize) -> Picture {
        self.software
            .set_size(slint::PhysicalSize::new(WIDTH as u32, WIDTH as u32));
        self.window.show().unwrap();
        // The second frame has the results of the `changed` callbacks of the first.
        let mut pixels = vec![slint::Rgb8Pixel::default(); WIDTH * WIDTH];
        for _ in 0..frames {
            slint::platform::update_timers_and_animations();
            self.window.window().request_redraw();
            self.software.draw_if_needed(|renderer| {
                renderer.render(&mut pixels, WIDTH);
            });
        }
        Picture(pixels)
    }

    pub(super) fn press(&self, key: impl Into<slint::SharedString>) {
        let text = key.into();
        let window = self.window.window();
        window.dispatch_event(slint::platform::WindowEvent::KeyPressed { text: text.clone() });
        window.dispatch_event(slint::platform::WindowEvent::KeyReleased { text });
    }
}

fn brightness([red, green, blue]: [u8; 3]) -> u32 {
    u32::from(red) + u32::from(green) + u32::from(blue)
}

/// WCAG contrast between two colours.
fn contrast(a: [f64; 3], b: [f64; 3]) -> f64 {
    let light = |color: [f64; 3]| {
        let [r, g, b] = color.map(|value| {
            let value = value / 255.0;
            if value <= 0.04045 {
                value / 12.92
            } else {
                ((value + 0.055) / 1.055).powf(2.4)
            }
        });
        0.2126 * r + 0.7152 * g + 0.0722 * b
    };
    let (a, b) = (light(a), light(b));
    (a.max(b) + 0.05) / (a.min(b) + 0.05)
}

// UI-02, THEME-14: from Windows 11 on the title bar is part of the page: opaque without Mica and
// under a picture, see-through on Mica, with the three caption buttons at its right end.
#[cfg(windows)]
#[test]
fn the_strip_of_the_title_bar_stays_free() {
    if !in_own_process("look::the_strip_of_the_title_bar_stays_free") {
        return;
    }
    let h = Harness::new(|_| {});
    let nothing = [0, 0, 0];
    for theme in [1, 2] {
        h.window.set_theme(theme);
        h.window.set_has_background(false);
        h.window.set_backdrop(0);
        let page = h.draw().at(3, 3);
        assert_eq!(brightness(page) > 600, theme == 1);
        assert_eq!(h.window.get_dark(), theme == 2);

        // The marks of the caption buttons, 46 wide each; nothing else is right of the search box.
        let marks = |picture: &Picture, empty: [u8; 3]| -> Vec<usize> {
            let marked = |x: usize| (16..32).any(|y| picture.at(x, y) != empty);
            (0..3)
                .filter(|cell| (0..46).any(|x| marked(WIDTH - 138 + cell * 46 + x)))
                .collect()
        };
        h.window.set_backdrop(1);
        let own = h.draw();
        assert_eq!((own.at(700, 24), own.at(500, 60)), (page, page));
        assert_eq!(marks(&own, page), [0, 1, 2]);

        h.window.set_has_background(true);
        let picture = slint::SharedPixelBuffer::clone_from_slice(&[200u8, 40, 40, 255], 1, 1);
        h.window
            .set_background_picture(slint::Image::from_rgba8(picture));
        let picture = h.draw();
        assert_ne!(picture.at(700, 24), page);
        assert_eq!(picture.at(700, 24), picture.at(3, 60));

        h.window.set_has_background(false);
        h.window.set_backdrop(2);
        let mica = h.draw();
        assert_eq!((mica.at(700, 24), mica.at(3, 60)), (nothing, nothing));
        let surface = h.window.window().take_snapshot().unwrap();
        assert_eq!(surface.as_slice()[24 * WIDTH + 700].a, 0);
        assert_eq!(surface.as_slice()[60 * WIDTH + 3].a, 0);
        h.window.set_backdrop(0);
        assert!(
            marks(&h.draw(), page).is_empty(),
            "Windows 10 draws its own"
        );
    }
}

// UI-32: the wallpaper tab shows the displays where they are. A press or a key picks one, which
// is stored; the tooltip names the display, and the primary one is marked.
#[cfg(windows)]
#[test]
fn the_wallpaper_tab_picks_a_display_on_its_map() {
    if !in_own_process("look::the_wallpaper_tab_picks_a_display_on_its_map") {
        return;
    }
    let h = Harness::new(|settings| settings.control_panel_opened = true);
    h.app.send(Command::SettingsUi);
    h.until("settings", || h.app.state().ready);
    h.window.set_page("Control panel".into());
    h.window.invoke_navigate("Control panel".into());
    let tiles = || h.window.get_wallpaper_tiles();
    h.until("map", || tiles().row_count() == 2);
    let tile = |index| tiles().row_data(index).unwrap();
    let chosen = || (tile(0).selected, tile(1).selected);
    assert_eq!((tile(0).x, tile(1).x), (0.0, 0.5));
    assert_eq!((tile(0).primary, tile(1).primary), (true, false));
    assert!(
        tile(1).tooltip.ends_with("\ndisplay-2"),
        "{}",
        tile(1).tooltip
    );
    assert!(h.window.get_wallpaper_selectable());
    assert_eq!(chosen(), (true, false));

    let stored = |id: &str| {
        h.until(id, || {
            let display = h.rig.stored().selected_display;
            display.is_some_and(|display| display.device_id.as_deref() == Some(id))
        });
        h.until("saved", || !h.window.get_settings_busy());
    };
    // Measure only the selected monitor outline, independently of the accent buttons.
    h.window.set_theme(1);
    let selected = h.draw();
    let mut unselected = tile(0);
    unselected.selected = false;
    tiles().set_row_data(0, unselected);
    let [left, top, right, bottom] = selected
        .changed_on_page(&h.draw())
        .expect("display outline");
    window_screensaver::mark_wallpaper_display(&h.window, 0);
    h.click(
        (right + (right - left) / 2) as f32,
        ((top + bottom) / 2) as f32,
    );
    assert_eq!(chosen(), (false, true), "marked before the answer");
    stored("display-2");
    assert_eq!(chosen(), (false, true));

    // The pressed tile has the focus and keeps it; Shift+Tab goes to the other one.
    let window = h.window.window();
    let shift = slint::SharedString::from(slint::platform::Key::Shift);
    window.dispatch_event(slint::platform::WindowEvent::KeyPressed {
        text: shift.clone(),
    });
    h.press(slint::platform::Key::Backtab);
    window.dispatch_event(slint::platform::WindowEvent::KeyReleased { text: shift });
    h.press(" ");
    assert_eq!(chosen(), (true, false));
    stored("display-1");

    // Span is one picture over all displays: nothing to pick.
    h.window
        .invoke_edit("WallpaperArrangement".into(), "1".into());
    h.until("span", || !h.window.get_wallpaper_selectable());
    assert_eq!(chosen(), (true, true));
}

// PROP-28: the picker opens at the button, changes the wallpaper while the colour is chosen and
// stores the final one. No native dialog is involved.
#[cfg(windows)]
#[test]
fn the_color_picker_changes_the_wallpaper_live() {
    if !in_own_process("look::the_color_picker_changes_the_wallpaper_live") {
        return;
    }
    let h = Harness::new(|_| {});
    h.app.send(Command::SettingsUi);
    h.until("settings", || h.app.state().ready);
    h.window.set_theme(1);
    let select_all = || {
        let window = h.window.window();
        let control = slint::SharedString::from(slint::platform::Key::Control);
        window.dispatch_event(slint::platform::WindowEvent::KeyPressed {
            text: control.clone(),
        });
        h.press("a");
        window.dispatch_event(slint::platform::WindowEvent::KeyReleased { text: control });
    };
    let type_text = |text: &str| {
        for key in text.chars() {
            h.press(key);
        }
    };
    let popup_origin = |swatch_left: usize| {
        let popup = h.draw();
        // The green band is unique to the hue track. Recover the popup's origin from it.
        let [_, track_top, _, _] = bounds((0..popup.0.len()).filter(|&i| {
            let [r, g, b] = popup.at(i % WIDTH, i / WIDTH);
            r < 32 && g > 240 && b < 32
        }))
        .expect("green in the hue track");
        (
            swatch_left as f32 - 6.0 + 14.0,
            track_top as f32 - 2.0 - 12.0 - 160.0,
        )
    };

    // Real wallpaper path: typing in an RGB box reaches the wallpaper through Customise.
    let folder = h.rig.data.path().join("Library/wallpapers/picker");
    crate::common::wallpaper(&folder, "Picker");
    std::fs::write(
        folder.join("LivelyProperties.json"),
        json!({
            "tint": {"type": "color", "text": "Tint", "value": "#123456"}
        })
        .to_string(),
    )
    .unwrap();
    h.window
        .invoke_action("Customise".into(), folder.to_string_lossy().as_ref().into());
    h.until("panel", || {
        h.window.get_page() == "Customise" && h.window.get_controls().row_count() == 1
    });
    let [left, top, right, bottom] = h.draw().area_of([0x12, 0x34, 0x56]).expect("the swatch");
    h.click(((left + right) / 2) as f32, ((top + bottom) / 2) as f32);
    let (x, y) = popup_origin(left);
    let rgb_y = y + 160.0 + 12.0 + 16.0 + 12.0 + 32.0 + 12.0 + 16.0;
    h.click(x + 30.0, rgb_y);
    select_all();
    type_text("300");
    h.press(slint::platform::Key::Return);
    h.until("wallpaper message", || {
        h.rig.core().messages.iter().any(|(_, text)| {
            serde_json::from_str::<Value>(text).ok()
                == Some(json!({"Type": 17, "Name": "tint", "Value": "#FF3456"}))
        })
    });
    h.until("swatch updated", || {
        h.window
            .get_controls()
            .row_data(0)
            .is_some_and(|row| row.value == "#FF3456")
    });
    h.press(slint::platform::Key::Escape);

    let color = |value: &str| PropertyRow {
        name: "tint".into(),
        label: "Tint".into(),
        kind: "color".into(),
        value: value.into(),
        swatch: swatch(value),
        ..Default::default()
    };
    let rows = Rc::new(VecModel::from(vec![color("#123456")]));
    h.window.set_controls(ModelRc::from(rows.clone()));
    let calls = Rc::new(std::cell::RefCell::new(Vec::new()));
    let (live, done) = (calls.clone(), calls.clone());
    h.window
        .on_property_live(move |name, hex| live.borrow_mut().push(("live", name, hex)));
    h.window
        .on_property_change(move |name, hex| done.borrow_mut().push(("done", name, hex)));
    let last = |kind: &str| {
        let calls = calls.borrow();
        let call = calls.last().expect("a change");
        assert_eq!((call.0, call.1.as_str()), (kind, "tint"));
        call.2.to_string()
    };

    let [left, top, right, bottom] = h.draw().area_of([0x12, 0x34, 0x56]).expect("the swatch");
    h.click(((left + right) / 2) as f32, ((top + bottom) / 2) as f32);
    assert!(calls.borrow().is_empty(), "opening changes nothing");

    // The field has the focus and starts at the stored colour.
    h.press(slint::platform::Key::UpArrow);
    assert_eq!(calls.borrow().len(), 2);
    let brighter = last("done");
    assert!(
        brighter.as_str() > "#123456" && brighter.as_str() < "#163e66",
        "{brighter}"
    );
    // The button follows the value of the wallpaper without closing the picker.
    rows.set_row_data(0, color(&brighter));

    // A press at the field's top right corner is the pure colour, at its bottom black.
    let blue = |hex: &str| u32::from_str_radix(&hex[5..], 16).unwrap();
    let (x, y) = popup_origin(left);
    let hex_y = y + 160.0 + 12.0 + 16.0 + 12.0 + 16.0;
    let rgb_y = y + 160.0 + 12.0 + 16.0 + 12.0 + 32.0 + 12.0 + 16.0;
    let (red_x, green_x, blue_x) = (x + 30.0, x + 118.0, x + 206.0);
    h.click(x + 254.0, y + 2.0);
    let pure = last("done");
    assert!(pure.starts_with("#0") && blue(&pure) > 0xf8, "{pure}");
    h.click(x + 254.0, y + 158.0);
    assert!(blue(&last("done")) < 4);
    // Black has no hue of its own, yet going up again finds the old one.
    h.click(x + 254.0, y + 2.0);
    assert_eq!(last("done"), pure);
    // The hue slider: its left end is red.
    h.click(x + 4.0, y + 160.0 + 12.0 + 8.0);
    let red = last("done");
    let rgb = u32::from_str_radix(&red[1..], 16).unwrap().to_be_bytes();
    assert!(rgb[1] > 248 && rgb[2] < 4 && rgb[3] < 4, "{red}");

    // Typing a value: only complete ones count.
    h.click(x + 150.0, hex_y);
    let before = calls.borrow().len();
    select_all();
    type_text("#a0b0c");
    assert_eq!(calls.borrow().len(), before);
    h.press("0");
    assert_eq!(last("live"), "#A0B0C0");
    h.press(slint::platform::Key::Return);
    assert_eq!(last("done"), "#A0B0C0");

    // RGB boxes: 300 clamps to 255, other channels keep their exact values, leaving focus commits
    // `done` and normalises the box back to 255, and the hex box follows.
    h.click(red_x, rgb_y);
    select_all();
    type_text("300");
    assert_eq!(last("live"), "#FFB0C0");
    h.click(green_x, rgb_y);
    h.draw();
    assert_eq!(last("done"), "#FFB0C0");
    // Deleting the last digit of the normalised Red box ("255" -> "25") confirms it returned to 255.
    h.click(red_x, rgb_y);
    h.press(slint::platform::Key::End);
    h.press(slint::platform::Key::Backspace);
    assert_eq!(last("live"), "#19B0C0");
    h.press(slint::platform::Key::Return);
    assert_eq!(last("done"), "#19B0C0");
    // The hex box followed the RGB edit: replacing its last hex digit yields "#19B0C5".
    h.click(x + 150.0, hex_y);
    h.press(slint::platform::Key::End);
    h.press(slint::platform::Key::Backspace);
    h.press("5");
    assert_eq!(last("live"), "#19B0C5");
    h.press(slint::platform::Key::Return);
    assert_eq!(last("done"), "#19B0C5");

    // Letters and empty text change nothing and restore the current value on focus loss.
    h.click(green_x, rgb_y);
    let before = calls.borrow().len();
    select_all();
    h.press(slint::platform::Key::Backspace);
    assert_eq!(calls.borrow().len(), before);
    type_text("abc");
    assert_eq!(calls.borrow().len(), before);
    h.click(blue_x, rgb_y);
    h.draw();
    assert_eq!(calls.borrow().len(), before);
    // Green was restored to 176 ("176" -> Backspace -> "17" = 0x11).
    h.click(green_x, rgb_y);
    h.press(slint::platform::Key::End);
    h.press(slint::platform::Key::Backspace);
    assert_eq!(last("live"), "#1911C5");
    h.press(slint::platform::Key::Return);
    assert_eq!(last("done"), "#1911C5");

    // A stale reply for step 1 arriving after step 2 is ignored; once step 2 catches up, a
    // foreign colour is taken over and updates the three boxes.
    h.click(x + 128.0, y + 80.0);
    h.press(slint::platform::Key::UpArrow);
    let step1 = last("done");
    h.press(slint::platform::Key::UpArrow);
    let step2 = last("done");
    assert_ne!(step1, step2);
    rows.set_row_data(0, color(&step1));
    h.draw();
    h.click(x + 150.0, hex_y);
    h.press(slint::platform::Key::Return);
    assert_eq!(last("done"), step2);
    rows.set_row_data(0, color(&step2));
    h.draw();
    rows.set_row_data(0, color("#010203"));
    h.draw();
    h.click(blue_x, rgb_y);
    h.press(slint::platform::Key::End);
    h.press("4");
    assert_eq!(last("live"), "#010222");
    h.press(slint::platform::Key::Return);
    assert_eq!(last("done"), "#010222");

    // Escape closes the picker; the arrow keys do not reach it any more.
    h.press(slint::platform::Key::Escape);
    let before = calls.borrow().len();
    h.press(slint::platform::Key::UpArrow);
    assert_eq!(calls.borrow().len(), before);
}

#[test]
fn only_complete_hex_colors_are_read() {
    assert_eq!(
        hex_color(" #A0b0C0 "),
        Some(slint::Color::from_rgb_u8(0xa0, 0xb0, 0xc0))
    );
    for text in ["", "#", "#12345", "123456", "#12345g", "#+12345"] {
        assert_eq!(hex_color(text), None, "{text}");
    }
    assert_eq!(color_channel("0"), Some(0));
    assert_eq!(color_channel(" 42 "), Some(42));
    assert_eq!(color_channel("255"), Some(255));
    assert_eq!(color_channel("300"), Some(255));
    assert_eq!(color_channel("99999999999999999999"), Some(255));
    for text in ["", " ", "abc", "12a", "-1", "+1", "1.5"] {
        assert_eq!(color_channel(text), None, "{text}");
    }
}

fn badge_area(picture: &Picture) -> Option<[usize; 4]> {
    bounds((0..picture.0.len()).filter(|&i| {
        let (x, y) = (i % WIDTH, i / WIDTH);
        x > 730 && y < 100 && picture.at(x, y) == ACCENT
    }))
}

// UI-09: the badge counts the displays with a wallpaper. The button hops on every active
// wallpaper change (opening, replacing, closing), not on the initial read and not in duplicate
// mode with two or more wallpapers.
#[cfg(windows)]
#[test]
fn the_control_panel_button_hops_when_wallpapers_change() {
    if !in_own_process("look::the_control_panel_button_hops_when_wallpapers_change") {
        return;
    }
    use lively_models::{LivelyGUIState as Mode, WallpaperArrangement as Arrangement};
    use std::time::Duration;
    TIME.set(Some(Duration::from_secs(1)));
    let advance = |ms| TIME.set(Some(TIME.get().unwrap() + Duration::from_millis(ms)));
    let h = Harness::new(|settings| settings.control_panel_opened = true);
    h.app.send(Command::SettingsUi);
    h.until("settings", || h.app.state().ready);
    let apply_running = |list: &[(&str, &str)], via_event: bool| {
        h.rig.core().running = list
            .iter()
            .map(|(path, display)| crate::common::running(path, 0, display))
            .collect();
        if via_event {
            window_events::apply(&h.app, &h.window, lively_ui::events::CoreEvent::Wallpapers);
        } else {
            h.app.send(Command::Running);
        }
        let expected: Vec<_> = list.iter().map(|(path, _)| (*path).to_owned()).collect();
        h.until("running read", || {
            let state = h.app.state();
            let shown = state.running.iter().map(|w| w.lively_info_path.clone());
            state.running_read && shown.eq(expected.iter().cloned())
        });
        h.window.get_hops()
    };
    let one = i32::from(lively_ui::shell::animations_enabled());
    assert_eq!(
        apply_running(&[("a", "display-1")], false),
        0,
        "it ran before the window"
    );
    assert_eq!(h.window.get_wallpaper_count(), 1);
    assert_eq!(
        apply_running(&[("a", "display-1"), ("b", "display-2")], true),
        one,
        "opened"
    );
    assert_eq!(h.window.get_wallpaper_count(), 2);
    assert_eq!(
        apply_running(&[("b", "display-2")], true),
        2 * one,
        "one closed"
    );
    assert_eq!(h.window.get_wallpaper_count(), 1);
    assert_eq!(
        apply_running(&[("c", "display-2")], true),
        3 * one,
        "replaced"
    );
    assert_eq!(apply_running(&[], true), 4 * one, "last closed");
    assert_eq!(h.window.get_wallpaper_count(), 0);

    // Duplicate mode: 2 or more active wallpapers do not bounce; fewer than 2 do.
    h.rig.core().settings.wallpaper_arrangement = Arrangement::duplicate.0;
    h.app.send(Command::SettingsUi);
    h.until("duplicate mode", || {
        h.app.state().settings.wallpaper_arrangement == Arrangement::duplicate
    });
    assert_eq!(
        apply_running(&[("a", "display-1"), ("a", "display-2")], true),
        4 * one,
        "duplicate mode with 2 wallpapers does not bounce"
    );
    assert_eq!(h.window.get_wallpaper_count(), 2);
    assert_eq!(
        apply_running(&[("b", "display-1"), ("b", "display-2")], true),
        4 * one,
        "replacing in duplicate mode with 2 wallpapers does not bounce"
    );
    assert_eq!(
        apply_running(&[], true),
        5 * one,
        "closing all in duplicate mode (< 2) bounces"
    );
    assert_eq!(
        apply_running(&[("a", "display-1")], true),
        6 * one,
        "single wallpaper in duplicate mode (< 2) bounces"
    );

    // The hop ends: after it the window has nothing left to draw.
    h.window.set_theme(1);
    let top = |picture: &Picture| badge_area(picture).map(|[_, y, ..]| y);
    h.draw();
    advance(1_000);
    let still = top(&h.draw()).expect("the badge");
    h.window.set_hops(h.window.get_hops() + 1);
    h.draw();
    advance(350);
    let moving = top(&h.draw_frames(1)).unwrap();
    assert!(moving < still, "badge y: {moving}, at rest: {still}");
    assert!(h.window.window().has_active_animations());
    advance(175);
    let returning = top(&h.draw()).unwrap();
    assert!(
        moving < returning && returning < still,
        "badge y: {returning}, at rest: {still}"
    );
    advance(700);
    assert_eq!(top(&h.draw()), Some(still));
    assert!(!h.window.window().has_active_animations());

    let state = |arrangement, mode, prev: &[(&str, &str)]| State {
        running_read: true,
        running: prev
            .iter()
            .map(|(path, display)| crate::common::running(path, 0, display))
            .collect(),
        settings: lively_models::SettingsModel {
            wallpaper_arrangement: arrangement,
            ui_mode: mode,
            ..Default::default()
        },
        ..Default::default()
    };
    let both = [
        crate::common::running("a", 0, "display-1"),
        crate::common::running("a", 0, "display-2"),
    ];
    let single = [crate::common::running("a", 0, "display-1")];
    let changed = window_events::changed;
    assert!(changed(&state(Arrangement::span, Mode::normal, &[]), &both));
    assert!(changed(
        &state(Arrangement::per, Mode::normal, &[("a", "display-1")]),
        &[]
    ));
    assert!(!changed(
        &state(Arrangement::per, Mode::normal, &[("a", "display-1")]),
        &single
    ));
    assert!(!changed(
        &state(Arrangement::duplicate, Mode::normal, &[]),
        &both
    ));
    assert!(changed(
        &state(
            Arrangement::duplicate,
            Mode::normal,
            &[("a", "display-1"), ("a", "display-2")]
        ),
        &[]
    ));
    assert!(!changed(&state(Arrangement::per, Mode::lite, &[]), &both));
}

// UI-10: the tip points at the button, waits for the library page, and goes with its own button
// or with the control panel.
#[cfg(windows)]
#[test]
fn the_first_time_tip_hangs_below_the_control_panel_button() {
    if !in_own_process("look::the_first_time_tip_hangs_below_the_control_panel_button") {
        return;
    }
    let h = Harness::new(|_| {});
    h.app.send(Command::SettingsUi);
    h.until("settings", || h.app.state().ready);
    h.window.set_theme(1);
    h.window.set_wallpaper_count(1);
    h.window.set_page("About".into());
    let plain = h.draw();
    h.window.set_control_panel_tip(true);
    assert!(h.draw().0 == plain.0, "other pages do not show it");
    h.window.set_page("Library".into());
    let with = h.draw();
    h.window.set_control_panel_tip(false);
    let without = h.draw();
    let [left, top, right, _] = with.changed_on_page(&without).expect("the tip is visible");
    assert!((250..=320).contains(&(right - left)), "{left} to {right}");

    // Its close button is at the top right.
    h.window.set_control_panel_tip(true);
    h.click(right as f32 - 24.0, top as f32 + 8.0 + 24.0);
    assert!(!h.window.get_control_panel_tip());

    // The control panel button above the beak opens the page and ends the tip.
    h.window.set_control_panel_tip(true);
    let [left, top, right, bottom] = badge_area(&without).expect("the badge");
    h.click(((left + right) / 2) as f32, ((top + bottom) / 2) as f32);
    assert_eq!(h.window.get_page(), "Control panel");
    assert!(!h.window.get_control_panel_tip());
}

// PROP-29: the card at the pointer is as dark as the window itself.
#[cfg(windows)]
#[test]
fn the_eyedropper_follows_the_theme() {
    if !in_own_process("look::the_eyedropper_follows_the_theme") {
        return;
    }
    let h = Harness::new(|_| {});
    let (sender, picks) = mpsc::channel();
    let sender = Mutex::new(sender);
    h.app.state().picker_fake = Some(Arc::new(move |request: &PickerRequest| {
        if let PickerRequest::Property {
            kind: PropertyPick::EyeDropper { dark },
            ..
        } = request
        {
            sender.lock().unwrap().send(*dark).unwrap();
        }
        Ok(Picked::Cancelled)
    }));
    h.app.state().customise = Some(lively_ui::CustomiseViewModel::new(
        "wall".into(),
        "display-1".into(),
        Default::default(),
    ));
    for theme in [2, 1, 0] {
        h.window.set_theme(theme);
        h.draw();
        h.window
            .invoke_pick_property("tint".into(), "eyedropper".into());
        let dark = picks.recv_timeout(std::time::Duration::from_secs(10));
        assert_eq!(dark, Ok(h.window.get_dark()));
        if theme != 0 {
            assert_eq!(dark, Ok(theme == 2));
        }
        h.pump(std::time::Duration::from_millis(100));
    }
}

// THEME-15: the picture is blurred and small, and even the dimmest text stays readable over the
// hardest picture in both themes.
#[cfg(windows)]
#[test]
fn text_is_readable_over_the_blurred_picture() {
    if !in_own_process("look::text_is_readable_over_the_blurred_picture") {
        return;
    }
    let folder = tempfile::tempdir().unwrap();
    let file = folder.path().join("stripes.png");
    let picture = image::RgbImage::from_fn(1920, 1080, |x, _| {
        image::Rgb([if x / 960 == 0 { 0 } else { 255 }; 3])
    });
    picture.save(&file).unwrap();
    let blurred = lively_ui::thumbnails::backdrop(&file).unwrap();
    assert_eq!((blurred.width, blurred.height), (640, 360));

    let h = Harness::new(|_| {});
    h.window.set_page("About".into());
    h.window.set_has_background(true);
    h.window.set_background_picture(blurred.image());
    for (theme, text) in [(1, 0.0), (2, 255.0)] {
        h.window.set_theme(theme);
        let picture = h.draw();
        // Free places at the bottom of the window, over black and over white.
        for (x, y) in [(5, 860), (869, 860)] {
            let ground = picture.at(x, y).map(f64::from);
            // A note: Slint's text colour (90 % black or white) at 75 %.
            let strength = if theme == 1 { 0.9 * 0.75 } else { 0.75 };
            let note = ground.map(|value| text * strength + value * (1.0 - strength));
            let ratio = contrast(note, ground);
            assert!(ratio >= 4.5, "{ratio} over {ground:?}");
        }
        let shade = |x| brightness(picture.at(x, 860));
        assert!(shade(869) > shade(5) + 120, "the picture shows through");
        // Blurred: no hard edge is left in the middle.
        let steps = (300..600).map(|x| shade(x + 1).abs_diff(shade(x)));
        assert!(steps.max().unwrap() < 24);
    }
}

/// Run `check` on a real window that is far outside every screen and never active.
#[cfg(windows)]
pub(super) fn with_real_window(
    check: impl FnOnce(&MainWindow, windows::Win32::Foundation::HWND) + 'static,
) {
    use slint::winit_030::winit::{dpi::PhysicalPosition, platform::windows::*};
    slint::BackendSelector::new()
        .with_winit_window_attributes_hook(|attributes| {
            attributes
                .with_active(false)
                .with_skip_taskbar(true)
                .with_position(PhysicalPosition::new(FAR, FAR))
        })
        .select()
        .unwrap();
    let window = MainWindow::new().unwrap();
    own_title_bar(&window);
    window
        .window()
        .set_position(slint::PhysicalPosition::new(FAR, FAR));
    window.window().set_size(slint::PhysicalSize::new(940, 760));
    window.show().unwrap();
    let weak = window.as_weak();
    let result = Rc::new(std::cell::RefCell::new(None));
    let slot = result.clone();
    slint::Timer::single_shot(std::time::Duration::from_millis(100), move || {
        *slot.borrow_mut() = Some(std::panic::catch_unwind(std::panic::AssertUnwindSafe(
            || {
                let window = weak.upgrade().unwrap();
                let native = windows::Win32::Foundation::HWND(native_owner(&window) as *mut _);
                check(&window, native);
            },
        )));
        slint::quit_event_loop().unwrap();
    });
    window.run().unwrap();
    let checked = result.borrow_mut().take().expect("native check ran");
    if let Err(panic) = checked {
        std::panic::resume_unwind(panic);
    }
}
#[cfg(windows)]
const FAR: i32 = -16_000;

// UI-02, THEME-02, THEME-14: the page reaches the top of the window, Windows still answers for
// its own caption buttons, sizes stay what was asked for, and the frame is as dark as the page.
#[cfg(windows)]
#[test]
fn the_real_window_has_its_own_title_bar() {
    if !in_own_main_thread("look::the_real_window_has_its_own_title_bar") {
        return;
    }
    use windows::Win32::{
        Foundation::{LPARAM, POINT, RECT, WPARAM},
        Graphics::{Dwm::*, Gdi::ClientToScreen},
        UI::{
            Input::{GetRegisteredRawInputDevices, RAWINPUTDEVICE},
            WindowsAndMessaging::*,
        },
    };
    with_real_window(|window, native| {
        let build = lively_ui::title_bar::windows_build();
        assert_eq!(window.get_backdrop() == 0, build < 22000);
        // SAFETY: a read-only query; this test window must never take focus.
        assert_ne!(unsafe { GetForegroundWindow() }, native);
        // The title bar, the taskbar and Alt+Tab show the app's icon, not a blank program's.
        for kind in [ICON_SMALL, ICON_BIG] {
            // SAFETY: a query on this thread's own window.
            let icon = unsafe {
                SendMessageW(
                    native,
                    WM_GETICON,
                    Some(WPARAM(kind as usize)),
                    Some(LPARAM(0)),
                )
            };
            assert_ne!(icon.0, 0, "icon {kind}");
        }
        // PROP-29: raw input would keep keys from the eye-dropper's hook.
        let mut raw = 0;
        // SAFETY: without a buffer this only counts the registered devices.
        unsafe { GetRegisteredRawInputDevices(None, &mut raw, size_of::<RAWINPUTDEVICE>() as u32) };
        assert_eq!(raw, 0);
        if window.get_backdrop() == 2 {
            let mut backdrop = DWM_SYSTEMBACKDROP_TYPE::default();
            // SAFETY: DWM writes the attribute into the local enumeration.
            unsafe {
                DwmGetWindowAttribute(
                    native,
                    DWMWA_SYSTEMBACKDROP_TYPE,
                    (&raw mut backdrop).cast(),
                    size_of::<DWM_SYSTEMBACKDROP_TYPE>() as u32,
                )
            }
            .unwrap();
            assert_eq!(backdrop, DWMSBT_MAINWINDOW);
        }
        let rects = || {
            let (mut outer, mut client) = (RECT::default(), RECT::default());
            // SAFETY: both rectangles are writable and the window is this thread's.
            unsafe {
                GetWindowRect(native, &mut outer).unwrap();
                GetClientRect(native, &mut client).unwrap();
            }
            (outer, client)
        };
        let dark_frame = || {
            let mut dark = 0i32;
            // SAFETY: the attribute is a BOOL written into `dark`.
            unsafe {
                DwmGetWindowAttribute(
                    native,
                    DWMWA_USE_IMMERSIVE_DARK_MODE,
                    (&raw mut dark).cast(),
                    4,
                )
            }
            .unwrap();
            dark != 0
        };
        // The theme of the settings, and the system's again.
        let system =
            lively_common::platform::system::windows_theme() == lively_models::AppTheme::Dark;
        for (theme, dark) in [(2, true), (1, false), (0, system)] {
            window.set_theme(theme);
            slint::platform::update_timers_and_animations();
            assert_eq!((window.get_dark(), dark_frame()), (dark, dark), "{theme}");
        }
        for (width, height) in [(940, 760), (1024, 768), (1024, 768)] {
            window
                .window()
                .set_size(slint::PhysicalSize::new(width, height));
            let (_, client) = rects();
            assert_eq!((client.right, client.bottom), (width as i32, height as i32));
        }
        if build < 22000 {
            return;
        }
        let hit = |x: i32, y: i32| {
            let (outer, _) = rects();
            let point = ((outer.top + y) as u16 as isize) << 16 | (outer.left + x) as u16 as isize;
            // SAFETY: a hit test carries no pointers.
            unsafe { SendMessageW(native, WM_NCHITTEST, None, Some(LPARAM(point))) }.0 as u32
        };
        let (outer, client) = rects();
        let width = outer.right - outer.left;
        let scale = window.window().scale_factor();
        let scaled = |value: f32| (value * scale).round() as i32;
        assert!(outer.bottom - outer.top - client.bottom < scaled(16.0));
        // Three buttons of 46 at the right edge, which are the page's own.
        let edge = (outer.right - outer.left - client.right) / 2;
        let middle = scaled(24.0);
        let hits: Vec<_> = [115.0, 69.0, 23.0]
            .map(|from_right| hit(width - edge - scaled(from_right), middle))
            .into();
        // HTMAXBUTTON is what makes Windows 11 offer its snap layouts.
        assert_eq!(hits, [HTMINBUTTON, HTMAXBUTTON, HTCLOSE]);
        assert_eq!(hit(edge + scaled(120.0), middle), HTCAPTION);
        assert_eq!(hit(scaled(8.0) + scaled(20.0), middle), HTSYSMENU);
        assert_eq!(hit(width / 2, 1), HTTOP);
        assert_eq!(hit(width / 2, scaled(70.0)), HTCLIENT);
        assert_eq!(hit(2, scaled(200.0)), HTLEFT);
        assert_eq!(hit(width - 2, scaled(200.0)), HTRIGHT);
        assert_eq!(hit(width / 2, outer.bottom - outer.top - 2), HTBOTTOM);

        // Maximized, the page starts below the border that lies outside the screen.
        // SAFETY: plain style bits and a frame update of this thread's window; `area` is
        // writable during the message.
        unsafe {
            let style = GetWindowLongPtrW(native, GWL_STYLE);
            SetWindowLongPtrW(native, GWL_STYLE, style | WS_MAXIMIZE.0 as isize);
            let mut area = NCCALCSIZE_PARAMS::default();
            area.rgrc[0] = outer;
            SendMessageW(
                native,
                WM_NCCALCSIZE,
                Some(WPARAM(1)),
                Some(LPARAM((&raw mut area) as isize)),
            );
            let top = area.rgrc[0].top - outer.top;
            assert_eq!(top, area.rgrc[0].left - outer.left);
            assert!(top > 0);
            let mut origin = POINT::default();
            assert!(ClientToScreen(native, &mut origin).as_bool());
            let (_, client) = rects();
            let hit_client = |x, y| {
                let point = ((origin.y + y) as u16 as isize) << 16 | (origin.x + x) as u16 as isize;
                SendMessageW(native, WM_NCHITTEST, None, Some(LPARAM(point))).0 as u32
            };
            for y in [-top, 0, scaled(48.0) - 1] {
                assert_eq!(hit_client(client.right - scaled(115.0), y), HTMINBUTTON);
                assert_eq!(hit_client(client.right - scaled(69.0), y), HTMAXBUTTON);
                assert_eq!(hit_client(client.right + top - 1, y), HTCLOSE);
            }
            assert_eq!(hit_client(client.right - 1, scaled(48.0)), HTCLIENT);
            SetWindowLongPtrW(native, GWL_STYLE, style);
        }
    });
}

// UI-03: with Windows' own title bar too (Windows 10), a window that is closed and opened again
// has the size and place it had.
#[cfg(windows)]
#[test]
fn a_window_with_the_systems_frame_keeps_its_size() {
    if !in_own_main_thread("look::a_window_with_the_systems_frame_keeps_its_size") {
        return;
    }
    use slint::winit_030::winit::platform::windows::*;
    use windows::Win32::{
        Foundation::{HWND, RECT},
        UI::WindowsAndMessaging::{GetClientRect, GetWindowRect},
    };
    slint::BackendSelector::new()
        .with_winit_window_attributes_hook(|attributes| {
            attributes.with_active(false).with_skip_taskbar(true)
        })
        .select()
        .unwrap();
    let data = tempfile::tempdir().unwrap();
    let folder = lively_ui::profile_paths(Some(data.path())).unwrap();
    lively_ui::save_ui_bounds(
        &folder.app_data_dir,
        lively_models::Rectangle::new(FAR, FAR, 1104, 720),
    )
    .unwrap();
    for round in 0..3 {
        // Without `own_title_bar` the frame stays the system's.
        let window = MainWindow::new().unwrap();
        restore_window_bounds(&window, Some(data.path()));
        window.show().unwrap();
        let weak = window.as_weak();
        let seen = Rc::new(std::cell::Cell::new(None));
        let slot = seen.clone();
        slint::Timer::single_shot(std::time::Duration::from_millis(200), move || {
            let window = weak.upgrade().unwrap();
            let native = HWND(native_owner(&window) as *mut _);
            let (mut client, mut outer) = (RECT::default(), RECT::default());
            // SAFETY: both rectangles are writable and the window is this thread's.
            unsafe {
                GetClientRect(native, &mut client).unwrap();
                GetWindowRect(native, &mut outer).unwrap();
            }
            slot.set(Some((client.right, client.bottom, outer.left, outer.top)));
            // The core sends the outer rectangle it saw at the last closing.
            apply_core_command(
                &window,
                CoreCommand::Rect {
                    x: outer.left,
                    y: outer.top,
                    width: (outer.right - outer.left) as u32,
                    height: (outer.bottom - outer.top) as u32,
                },
            );
            let mut again = RECT::default();
            // SAFETY: as above.
            unsafe { GetWindowRect(native, &mut again) }.unwrap();
            assert_eq!(again, outer);
            window.hide().unwrap();
            slint::quit_event_loop().unwrap();
        });
        window.run().unwrap();
        assert_eq!(seen.get(), Some((1104, 720, FAR, FAR)), "opened {round}");
        save_window_bounds(&window, Some(data.path()));
        let saved = lively_ui::load_ui_bounds(&folder.app_data_dir).unwrap();
        assert_eq!(
            (saved.width, saved.height, saved.x, saved.y),
            (1104, 720, FAR, FAR),
            "saved {round}"
        );
    }
}
