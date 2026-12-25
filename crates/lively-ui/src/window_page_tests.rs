//! The parts of the window that upstream does not have or that work better here (LOOK-01
//! to LOOK-16), used with real clicks and keys. Included by the tests of the window binary.
use super::*;
use slint::platform::{Key, PointerEventButton, WindowEvent};

/// The middle of the buttons at the right of the top bar, for a window of 875 pixels.
const TOP: f32 = 74.;
const ADD: f32 = 690.;
const PANEL: f32 = 755.;
const VOLUME: f32 = 799.;
const SETTINGS: f32 = 843.;
/// The first row of tiles below the filters.
const TILES: f32 = 161.;

const VIDEO: i32 = 7;
const WEB: i32 = 1;
const PICTURE: i32 = 11;

/// A library folder with one item; returns its id.
fn item(h: &Harness, title: &str, author: &str, kind: i32) -> String {
    let folder = h
        .rig
        .data
        .path()
        .join("Library")
        .join("wallpapers")
        .join(title);
    crate::common::wallpaper(&folder, title);
    std::fs::write(
        folder.join("LivelyInfo.json"),
        json!({
            "Title": title, "Author": author, "Type": kind, "FileName": "index.html",
            "Desc": format!("\n About {title} \nmore"),
        })
        .to_string(),
    )
    .unwrap();
    folder.to_string_lossy().into_owned()
}

/// A window that shows its library: Alps (video), Bay (website), Cave (video) and Dune (picture).
fn with_library(edit: impl FnOnce(&mut lively_models::SettingsModel)) -> (Harness, Vec<String>) {
    let h = Harness::new(|settings| {
        settings.control_panel_opened = true;
        edit(settings);
    });
    let ids = vec![
        item(&h, "Alps", "Zoe", VIDEO),
        item(&h, "Bay", "Yan", WEB),
        item(&h, "Cave", "Ana", VIDEO),
        item(&h, "Dune", "Ben", PICTURE),
    ];
    h.app.send(Command::SettingsUi);
    h.until("library", || titles(&h).len() == 4);
    (h, ids)
}

fn titles(h: &Harness) -> Vec<String> {
    let rows = h.window.get_tiles();
    rows.iter()
        .flat_map(|row| row.titles.iter().map(String::from).collect::<Vec<_>>())
        .collect()
}

fn with_key(h: &Harness, held: Key, key: &str) {
    let text = slint::SharedString::from(held);
    let window = h.window.window();
    window.dispatch_event(WindowEvent::KeyPressed { text: text.clone() });
    h.press(key);
    window.dispatch_event(WindowEvent::KeyReleased { text });
}

/// The upper and lower edge of the open dialog, 560 wide in the middle of a light window.
fn sheet(h: &Harness) -> (f32, f32) {
    h.window.set_theme(1);
    h.draw();
    let page = h.draw();
    let light = |y: &usize| page.at(437 - 280 + 4, *y)[0] > 0xe8;
    let top = (60..875).find(light).expect("the dialog");
    let bottom = (60..875).rev().find(light).unwrap();
    (top as f32, bottom as f32)
}

fn type_text(h: &Harness, text: &str) {
    for key in text.chars() {
        h.press(key);
    }
}

// LOOK-01: the library can be narrowed to one kind of wallpaper, says how many there are of each,
// and can be ordered by author.
#[cfg(windows)]
#[test]
fn the_library_is_filtered_and_ordered() {
    if !in_own_process("pages::the_library_is_filtered_and_ordered") {
        return;
    }
    let (h, _) = with_library(|_| {});
    let filters: Vec<_> = h
        .window
        .get_filters()
        .iter()
        .map(|row| (row.label.to_string(), row.count))
        .collect();
    let expected = [("All", 4), ("Video", 2), ("Website", 1), ("Picture", 1)];
    assert_eq!(filters, expected.map(|(name, count)| (name.into(), count)));
    let first = h.window.get_tiles().row_data(0).unwrap();
    assert_eq!(first.kinds.row_data(1).unwrap(), "Website");
    assert_eq!(first.notes.row_data(1).unwrap(), "About Bay");

    h.click(120., 133.);
    assert_eq!(
        (h.window.get_filter(), titles(&h)),
        (1, ["Alps", "Cave"].map(Into::into).to_vec())
    );
    h.click(50., 133.);
    assert_eq!(h.window.get_filter(), 0);

    // The menu of the order button at the right.
    h.click(830., 133.);
    h.click(800., 208.);
    assert_eq!(titles(&h), ["Cave", "Dune", "Bay", "Alps"]);
    h.click(830., 133.);
    h.click(800., 172.);
    assert_eq!(titles(&h), ["Alps", "Bay", "Cave", "Dune"]);

    // Once the last item of the chosen kind is gone, there is something to see again.
    h.window.invoke_set_filter(3);
    assert_eq!(titles(&h), ["Dune"]);
    let left = h.app.state().library.entries.clone();
    let left: Vec<_> = left.into_iter().filter(|e| e.kind != PICTURE).collect();
    apply_reply(
        &h.app,
        &h.window,
        Reply::Library {
            entries: left,
            warnings: Vec::new(),
        },
    );
    assert_eq!((h.window.get_filter(), titles(&h).len()), (0, 3));
}

// LOOK-02: Ctrl+F goes to the search box in the title bar; Escape and its button empty it.
#[cfg(windows)]
#[test]
fn the_search_box_is_one_key_away() {
    if !in_own_process("pages::the_search_box_is_one_key_away") {
        return;
    }
    let (h, _) = with_library(|_| {});
    h.draw();
    with_key(&h, Key::Control, "f");
    h.draw();
    type_text(&h, "ba");
    assert_eq!(titles(&h), ["Bay"]);
    h.press(Key::Escape);
    assert_eq!(titles(&h).len(), 4);
    type_text(&h, "nothing");
    assert!(titles(&h).is_empty());
    // The cross at the end of the box.
    h.click(437. + 180. - 16., 24.);
    assert_eq!(titles(&h).len(), 4);
    assert_eq!(h.window.get_library_query(), "");
}

// LOOK-03: the arrow keys walk through the tiles, Enter applies one, Delete asks before it goes.
#[cfg(windows)]
#[test]
fn the_tiles_follow_the_keyboard() {
    if !in_own_process("pages::the_tiles_follow_the_keyboard") {
        return;
    }
    let (h, ids) = with_library(|_| {});
    h.draw();
    // The tile with the ring of the keyboard, by its lower edge, 208 below the upper one.
    let ringed = || {
        let page = h.draw();
        (0..4usize).find(|tile| {
            let (x, y) = (
                20 + tile % 3 * 282 + 135,
                TILES as usize + tile / 3 * 220 + 205,
            );
            (y..y + 4).any(|y| page.at(x, y).iter().all(|part| *part < 0x40))
        })
    };
    h.window.set_theme(1);
    assert_eq!(ringed(), None);
    let mut steps = 0;
    while ringed() != Some(0) {
        assert!(steps < 20, "Tab does not reach the tiles");
        steps += 1;
        h.press(Key::Tab);
    }
    h.press(Key::RightArrow);
    assert_eq!(ringed(), Some(1));
    h.press(Key::Return);
    h.until("applied", || {
        h.rig.core().log.iter().any(|line| line.starts_with("set "))
    });
    let applied = h
        .rig
        .core()
        .log
        .iter()
        .any(|line| *line == format!("set {} on display-1", ids[1]));
    assert!(applied, "{:?}", h.rig.core().log);
    h.press(Key::DownArrow);
    assert_eq!(ringed(), Some(3), "the last row is shorter");
    h.press(Key::UpArrow);
    assert_eq!(ringed(), Some(0));
    h.press(Key::Delete);
    assert_eq!(h.window.get_page(), "Confirm delete");
    assert_eq!(h.window.get_selected_title(), "Alps");
    // Kept after all: the tile has the keys again.
    h.press(Key::Escape);
    assert_eq!(h.window.get_page(), "Library");
    assert_eq!(ringed(), Some(0));
}

// LOOK-04: every tile has a visible button for its menu, and names the displays it runs on.
#[cfg(windows)]
#[test]
fn a_tile_shows_its_menu_and_its_displays() {
    if !in_own_process("pages::a_tile_shows_its_menu_and_its_displays") {
        return;
    }
    let (h, ids) = with_library(|_| {});
    let running = |display: &str, index| {
        let mut wallpaper = crate::common::running(&ids[0], 0, display);
        wallpaper.screen.as_mut().unwrap().index = index;
        wallpaper
    };
    h.rig.core().running = vec![running("display-2", 2), running("display-1", 1)];
    h.app.send(Command::Running);
    let screens = |tile| {
        h.window
            .get_tiles()
            .row_data(0)
            .unwrap()
            .screens
            .row_data(tile)
            .unwrap()
    };
    h.until("shown", || screens(0) == "1, 2");
    assert_eq!(screens(1), "");

    // The "..." of the first tile; the tile below the menu is not pressed with it.
    let (x, y) = (20. + 270. - 22., TILES + 152. + 28.);
    h.click(x, y);
    // "About" is the seventh entry.
    let about = h.window.get_text().about_wallpaper;
    assert!(!about.is_empty());
    for _ in 0..7 {
        h.press(Key::DownArrow);
    }
    h.press(Key::Return);
    assert_eq!(h.window.get_page(), "Details");
    assert_eq!(h.window.get_selected_title(), "Alps");
    assert!(
        h.rig
            .core()
            .log
            .iter()
            .all(|line| !line.starts_with("set "))
    );
}

// LOOK-05: the volume of all wallpapers is in the top bar; mute gives back what was there.
#[cfg(windows)]
#[test]
fn the_volume_is_in_the_top_bar() {
    if !in_own_process("pages::the_volume_is_in_the_top_bar") {
        return;
    }
    let (h, _) = with_library(|settings| settings.audio_volume_global = 60);
    assert_eq!(h.window.get_audio_volume(), 60);
    let stored = |volume| {
        h.until("stored", || h.rig.stored().audio_volume_global == volume);
        h.until("shown", || {
            h.window.get_audio_volume() == volume && !h.window.get_settings_busy()
        });
    };
    h.click(VOLUME, TOP);
    // The flyout ends at the right edge of the button and begins six pixels below it.
    let mute = (VOLUME + 20. - 280. + 10. + 18., TOP + 20. + 6. + 28.);
    h.click(mute.0, mute.1);
    stored(0);
    h.click(mute.0, mute.1);
    stored(60);
    // A press on the slider's middle.
    h.click(mute.0 + 18. + 8. + 95., mute.1);
    h.until("dragged", || {
        (35..=65).contains(&h.rig.stored().audio_volume_global)
            && h.rig.stored().audio_volume_global != 60
    });
}

// LOOK-06: the settings are one press away, with all their sections in one list, and the dot tells
// of an update.
#[cfg(windows)]
#[test]
fn the_settings_are_one_list() {
    if !in_own_process("pages::the_settings_are_one_list") {
        return;
    }
    let (h, _) = with_library(|_| {});
    h.window.set_theme(1);
    let without = h.draw();
    h.window.set_update_available(true);
    let with = h.draw();
    let dot = (0..875 * 875).find(|i| with.at(i % 875, i / 875) != without.at(i % 875, i / 875));
    let (x, y) = dot.map(|i| (i % 875, i / 875)).expect("the dot");
    assert!((843..863).contains(&x) && (54..74).contains(&y), "{x}, {y}");

    h.click(SETTINGS, TOP);
    assert_eq!(h.window.get_page(), "General");
    assert!(h.window.get_settings().row_count() > 10);
    // Forty pixels each with two between; a line parts the last three.
    let pages = [
        "General",
        "Performance",
        "Wallpaper",
        "Screensaver",
        "System",
    ];
    for (index, page) in pages.iter().enumerate() {
        h.click(100., 113. + 20. + index as f32 * 42.);
        assert_eq!(h.window.get_page(), *page);
        assert!(h.window.get_settings().row_count() > 3, "{page}");
    }
    for (index, page) in ["Updates", "About", "Help"].iter().enumerate() {
        h.click(100., 113. + 20. + 5. * 42. + 15. + index as f32 * 42.);
        assert_eq!(h.window.get_page(), *page);
    }
    h.click(55., TOP);
    assert_eq!(h.window.get_page(), "Library");
    h.click(145., TOP);
    assert_eq!(h.window.get_page(), "Gallery");
}

// UI-53: the release channel is a list on the Updates page. A click on the other entry asks first;
// Escape and Cancel leave everything as it was.
#[cfg(windows)]
#[test]
fn the_release_channel_is_chosen_from_a_list() {
    if !in_own_process("pages::the_release_channel_is_chosen_from_a_list") {
        return;
    }
    let h = Harness::new(|_| {});
    h.app.send(Command::SettingsUi);
    h.until("settings", || h.app.state().ready);
    h.window.set_theme(1);
    h.click(SETTINGS, TOP);
    h.click(100., 113. + 20. + 5. * 42. + 15.);
    assert_eq!(h.window.get_page(), "Updates");
    for leave in ["Escape", "Cancel"] {
        let page = h.draw();
        // The list opens over the box, with entries 40 pixels high and a shadow below them.
        h.click(740., 200.);
        let open = h.draw();
        let [_, top, _, bottom] = page.changed_on_page(&open).expect("the list");
        assert!(bottom - top > 80, "{top} to {bottom}");
        h.click(740., 252.);
        assert_eq!(h.window.get_release_question(), "Join the Beta release");
        h.draw();
        if leave == "Escape" {
            h.press(Key::Escape);
        } else {
            h.window.invoke_activate("release:cancel".into());
        }
        assert_eq!(h.window.get_release_question(), "", "{leave}");
        assert_eq!(h.window.get_settings().row_data(0).unwrap().index, 0);
    }
    assert!(
        h.rig
            .core()
            .log
            .iter()
            .all(|line| !line.starts_with("switch-channel"))
    );
}

// LOOK-15: in a wide window the cards of the settings reach the right edge.
#[cfg(windows)]
#[test]
fn settings_use_the_whole_width() {
    if !in_own_process("pages::settings_use_the_whole_width") {
        return;
    }
    let h = Harness::new(|_| {});
    h.app.send(Command::SettingsUi);
    h.until("settings", || h.app.state().ready);
    h.window.set_theme(1);
    let (width, height) = (1920usize, 1000usize);
    for page in ["General", "System", "Updates", "About", "Help"] {
        h.window.set_page(page.into());
        h.window.invoke_navigate(page.into());
        h.software
            .set_size(slint::PhysicalSize::new(width as u32, height as u32));
        h.window.show().unwrap();
        let mut pixels = vec![slint::Rgb8Pixel::default(); width * height];
        for _ in 0..2 {
            slint::platform::update_timers_and_animations();
            h.window.window().request_redraw();
            h.software.draw_if_needed(|renderer| {
                renderer.render(&mut pixels, width);
            });
        }
        // The last column of the cards, and the free one beside them.
        let differ =
            |x: usize| (160..320).any(|y| pixels[y * width + x] != pixels[990 * width + 230]);
        assert!(differ(width - 30), "{page}: the cards end too early");
        assert!(!differ(width - 10), "{page}: no margin");
    }
}

// LOOK-16: a setting and the ones that refine it are one card, without a gap between them.
#[cfg(windows)]
#[test]
fn a_setting_and_its_details_share_a_card() {
    if !in_own_process("pages::a_setting_and_its_details_share_a_card") {
        return;
    }
    let h = Harness::new(|_| {});
    h.window.set_theme(1);
    h.window.set_page("Performance".into());
    let draw = |nested: &[bool]| {
        let row = |nested| SettingRow {
            kind: 6,
            label: "Title".into(),
            enabled: true,
            nested,
            ..Default::default()
        };
        let rows: Vec<_> = nested.iter().copied().map(row).collect();
        h.window
            .set_settings(slint::ModelRc::new(slint::VecModel::from(rows)));
        let page = h.draw();
        // Below the title, beside the texts; and the outline at the left.
        let count = |x: usize| {
            let free = page.at(x, 860);
            (165..860)
                .filter(|&y| page.at(x, y) != free && page.at(x, y - 1) == free)
                .count()
        };
        (count(800), count(240))
    };
    assert_eq!(draw(&[false, false, false]), (3, 3));
    assert_eq!(draw(&[false, true, true]), (1, 1));
    assert_eq!(draw(&[false, true, false]), (2, 2));
}

// LOOK-07: the search box of the settings looks through all their pages, and a card found there
// works as on its own page.
#[cfg(windows)]
#[test]
fn the_settings_search_covers_every_page() {
    if !in_own_process("pages::the_settings_search_covers_every_page") {
        return;
    }
    let (h, _) = with_library(|_| {});
    h.click(SETTINGS, TOP);
    with_key(&h, Key::Control, "f");
    h.draw();
    type_text(&h, "volume");
    let rows: Vec<_> = h.window.get_settings().iter().collect();
    let shown: Vec<_> = rows
        .iter()
        .map(|row| (row.kind, row.key.as_str(), row.label.as_str()))
        .collect();
    assert_eq!(
        shown,
        [
            (7, "", "General"),
            (2, "AudioVolumeGlobal", "Volume"),
            (7, "", "Screensaver"),
            (2, "ScreensaverGlobalVolume", "Volume"),
        ]
    );
    h.window
        .invoke_edit("ScreensaverGlobalVolume".into(), "30".into());
    h.until("stored", || h.rig.stored().screensaver_global_volume == 30);
    h.until("still found", || {
        let rows = h.window.get_settings();
        rows.row_count() == 4 && rows.row_data(3).unwrap().number == 30
    });
    // A section ends the search.
    h.click(100., 113. + 20. + 42.);
    assert_eq!(
        (
            h.window.get_page().as_str(),
            h.window.get_settings_query().as_str()
        ),
        ("Performance", "")
    );
    assert!(h.window.get_settings().row_count() > 8);
}

// LOOK-08: the themes are chosen by their pictures; the last tile adds one.
#[cfg(windows)]
#[test]
fn themes_are_pictures() {
    if !in_own_process("pages::themes_are_pictures") {
        return;
    }
    let h = Harness::new(|_| {});
    let folder = lively_ui::profile_paths(Some(h.rig.data.path()))
        .unwrap()
        .theme_dir;
    let picture = h.rig.data.path().join("red.png");
    image::RgbImage::from_pixel(320, 180, image::Rgb([200, 20, 20]))
        .save(&picture)
        .unwrap();
    let theme = lively_ui::themes::create(Path::new(&folder), &picture).unwrap();
    h.window.set_page("General".into());
    h.app.send(Command::SettingsUi);
    let row = || {
        let rows = h.window.get_settings();
        rows.iter()
            .find(|row| row.key == "ApplicationThemeBackground")
    };
    h.until("picture", || {
        row().is_some_and(|row| {
            row.pictures
                .iter()
                .nth(2)
                .is_some_and(|picture| picture.size().width > 0)
        })
    });
    let shown = row().unwrap();
    assert_eq!(
        (shown.kind, shown.index, shown.items.row_count()),
        (8, 0, 3)
    );
    let names = h.window.get_settings();
    assert!(
        names.iter().all(|row| row.key != "theme:open"),
        "the last tile does that"
    );

    // Find the tile by its colour, as a person does.
    let page = h.draw();
    let red = (0..875 * 875).filter(|i| {
        let [r, g, b] = page.at(i % 875, i / 875);
        r > 190 && g < 40 && b < 40
    });
    let red: Vec<_> = red.collect();
    let middle = red[red.len() / 2];
    h.click((middle % 875) as f32, (middle / 875) as f32);
    let chosen = theme.directory.to_string_lossy().into_owned();
    h.until("stored", || {
        h.rig.stored().application_theme_background_path.as_deref() == Some(&chosen)
    });

    let asked = Rc::new(std::cell::Cell::new(0));
    let count = asked.clone();
    h.window
        .on_activate(move |key| count.set(count.get() + i32::from(key == "theme:open")));
    h.until("saved", || !h.window.get_settings_busy());
    h.click((middle % 875) as f32 + 130., (middle / 875) as f32);
    assert_eq!(asked.get(), 1);
}

// L10N-08: a card grows with its text. Some languages describe a setting in several lines.
#[cfg(windows)]
#[test]
fn a_long_description_fits_its_card() {
    if !in_own_process("pages::a_long_description_fits_its_card") {
        return;
    }
    let h = Harness::new(|_| {});
    h.app.send(Command::SettingsUi);
    h.until("settings", || h.app.state().ready);
    h.window.set_theme(1);
    h.window.set_page("Performance".into());
    let draw = |lines: usize, nested: bool| {
        let row = SettingRow {
            kind: 5,
            label: "Title".into(),
            description: vec!["Line"; lines].join("\n").into(),
            enabled: true,
            nested,
            ..Default::default()
        };
        h.window
            .set_settings(slint::ModelRc::new(slint::VecModel::from(vec![row])));
        h.draw()
    };
    for nested in [false, true] {
        let short = draw(1, nested);
        let below = short.at(700, 860);
        assert_ne!(short.at(700, 180), below, "the card");
        // Longer than the window, where a page gives each card no more than its minimum.
        let long = draw(60, nested);
        assert!((840..860).any(|y| (225..300).any(|x| long.at(x, y)[0] < 0xa0)));
        assert_ne!(long.at(700, 860), below, "the card ends before its text");
    }
}

// LOOK-09: dialogs lie over the library, which stays visible and out of reach. The cross and
// Escape close them.
#[cfg(windows)]
#[test]
fn dialogs_are_sheets_over_the_library() {
    if !in_own_process("pages::dialogs_are_sheets_over_the_library") {
        return;
    }
    let (h, ids) = with_library(|_| {});
    h.window.set_theme(1);
    let library = h.draw();
    h.click(ADD, TOP);
    assert_eq!(h.window.get_page(), "Add wallpaper");
    let dimmed = h.draw();
    let shade = |picture: &look::Picture| picture.at(5, 870).map(u32::from).iter().sum::<u32>();
    assert!(shade(&dimmed) < shade(&library));
    // The tile and the top bar below the sheet do not react.
    h.click(60., TILES + 60.);
    h.click(SETTINGS, TOP);
    assert_eq!(h.window.get_page(), "Add wallpaper");
    assert!(
        h.rig
            .core()
            .log
            .iter()
            .all(|line| !line.starts_with("set "))
    );
    h.press(Key::Escape);
    assert_eq!(h.window.get_page(), "Library");

    // The cross: 560 wide in the middle, at the top right of the sheet.
    for page in ["Add wallpaper", "Control panel", "Details"] {
        if page == "Details" {
            h.window.invoke_action(page.into(), ids[0].as_str().into());
        } else {
            h.window.set_page(page.into());
        }
        let (top, _) = sheet(&h);
        h.click(437. + 280. - 30., top + 28.);
        assert_eq!(h.window.get_page(), "Library", "{page}");
    }
}

// UI-27, LOOK-10: the control panel has its two tabs, sets the arrangement with one press, and
// comes back from the customise page and from picking a screensaver to the tab it was left at.
#[cfg(windows)]
#[test]
fn the_control_panel_opens_over_the_library() {
    if !in_own_process("pages::the_control_panel_opens_over_the_library") {
        return;
    }
    let (h, ids) = with_library(|_| {});
    let folder = h.rig.data.path().join("Library/SaveData/wpdata/Alps/1");
    std::fs::create_dir_all(&folder).unwrap();
    let properties =
        r#"{"speed":{"type":"slider","text":"Speed","value":3,"min":0,"max":9,"step":1}}"#;
    for folder in [&folder, &PathBuf::from(&ids[0])] {
        std::fs::write(folder.join("LivelyProperties.json"), properties).unwrap();
    }
    let mut active = crate::common::running(&ids[0], 1, "display-1");
    let copy = folder.join("LivelyProperties.json");
    active.property_copy_path = copy.to_string_lossy().into_owned();
    h.rig.core().running = vec![active];
    h.app.send(Command::Running);
    h.until("running", || !h.app.state().running.is_empty());

    let place = || (h.window.get_page().to_string(), h.window.get_panel_tab());
    let at = |page: &str, tab| (page.to_owned(), tab);
    h.click(PANEL, TOP);
    assert_eq!(place(), at("Control panel", 0));

    // "Span" is the second of three.
    let (_, bottom) = sheet(&h);
    h.click(285., bottom - 85.);
    h.until("stored", || {
        h.rig.stored().wallpaper_arrangement == lively_models::WallpaperArrangement::span
    });
    h.until("shown", || {
        h.window.get_arrangement_index() == 1 && !h.window.get_settings_busy()
    });
    let (_, bottom) = sheet(&h);
    h.click(228., bottom - 85.);
    h.until("back", || {
        h.window.get_arrangement_index() == 0 && !h.window.get_settings_busy()
    });

    // Customise, and back with Escape.
    let (_, bottom) = sheet(&h);
    h.click(365., bottom - 190.);
    h.until("customise", || h.window.get_page() == "Customise");
    h.press(Key::Escape);
    assert_eq!(place(), at("Control panel", 0));

    let (top, _) = sheet(&h);
    h.click(308., top + 75.);
    assert_eq!(place(), at("Control panel", 1));
    // Choosing a screensaver leaves for the library and comes back to its own tab.
    h.window.invoke_edit("ScreensaverType".into(), "1".into());
    h.until("custom", || h.window.get_screensaver_type() == 1);
    h.window.invoke_action("screensaver-add".into(), "".into());
    assert!(h.window.get_screensaver_picking() && h.window.get_page() == "Library");
    h.window
        .invoke_action("screensaver-cancel".into(), "".into());
    assert_eq!(place(), at("Control panel", 1));
    let (top, _) = sheet(&h);
    h.click(220., top + 75.);
    assert_eq!(place(), at("Control panel", 0));
}

// LOOK-11: a message goes by itself after a while, waits while the pointer is on it, and shows
// again when it is said again.
#[cfg(windows)]
#[test]
fn messages_go_by_themselves() {
    if !in_own_process("pages::messages_go_by_themselves") {
        return;
    }
    use std::time::Duration;
    look::TIME.set(Some(Duration::from_secs(1)));
    let advance = |seconds| {
        look::TIME.set(Some(
            look::TIME.get().unwrap() + Duration::from_secs(seconds),
        ));
        slint::platform::update_timers_and_animations();
    };
    let h = Harness::new(|_| {});
    h.draw();
    for _ in 0..2 {
        h.window.set_notification("Completed!".into());
        h.draw();
        advance(7);
        assert_eq!(h.window.get_notification(), "Completed!");
        advance(2);
        assert_eq!(h.window.get_notification(), "");
        h.draw();
    }
    h.window.set_notification("Completed!".into());
    h.draw();
    // In the bottom right corner, beside its cross.
    let on = slint::LogicalPosition::new(875. - 20. - 80., 875. - 20. - 22.);
    let window = h.window.window();
    window.dispatch_event(WindowEvent::PointerMoved { position: on });
    h.draw();
    advance(30);
    assert_eq!(h.window.get_notification(), "Completed!");
    window.dispatch_event(WindowEvent::PointerExited);
    h.draw();
    advance(9);
    assert_eq!(h.window.get_notification(), "");
    // The cross at its right end closes it.
    h.window.set_notification("Completed!".into());
    h.draw();
    let position = slint::LogicalPosition::new(875. - 20. - 22., 875. - 20. - 22.);
    let button = slint::platform::PointerEventButton::Left;
    let window = h.window.window();
    window.dispatch_event(WindowEvent::PointerMoved { position });
    window.dispatch_event(WindowEvent::PointerPressed { position, button });
    window.dispatch_event(WindowEvent::PointerReleased { position, button });
    assert_eq!(h.window.get_notification(), "");
}

// LOOK-12: files held over the library are answered with where they will go.
#[cfg(windows)]
#[test]
fn dropped_files_are_expected() {
    if !in_own_process("pages::dropped_files_are_expected") {
        return;
    }
    let (h, _) = with_library(|_| {});
    let library = h.draw();
    h.window.set_dropping(true);
    let held = h.draw();
    assert_ne!(held.at(150, 240), library.at(150, 240));
    for (page, takes) in [
        ("Library", true),
        ("Add wallpaper", true),
        ("General", false),
        ("Gallery", false),
    ] {
        h.window.set_page(page.into());
        assert_eq!(window_library::takes_files(&h.window), takes, "{page}");
    }
}

// LOOK-13: an empty library offers what to do; a search without a result says so and nothing else.
#[cfg(windows)]
#[test]
fn an_empty_library_offers_a_start() {
    if !in_own_process("pages::an_empty_library_offers_a_start") {
        return;
    }
    let h = Harness::new(|settings| settings.control_panel_opened = true);
    h.draw();
    assert!(!h.window.get_library_loaded());
    h.app.send(Command::SettingsUi);
    h.until("read", || h.window.get_library_loaded());
    h.window.set_theme(1);
    // The accent button in the middle of the page.
    let page = h.draw();
    let accent = page.at(690 - 25, 60);
    let button: Vec<_> = (300..875usize)
        .filter(|y| page.at(437 - 40, *y) == accent)
        .collect();
    assert!(button.len() > 20, "{accent:?}");
    h.click(437. - 40., button[button.len() / 2] as f32);
    assert_eq!(h.window.get_page(), "Add wallpaper");
}

// LOOK-14: in the smallest window, 700 wide, every button of the top bar stays inside, in the
// languages with the longest words too.
#[cfg(windows)]
#[test]
fn the_top_bar_fits_the_smallest_window() {
    if !in_own_process("pages::the_top_bar_fits_the_smallest_window") {
        return;
    }
    let (h, _) = with_library(|_| {});
    let limits = h.window.invoke_window_limits();
    assert_eq!(limits.iter().collect::<Vec<_>>(), [875, 875, 700, 700]);
    // German and Greek are among the longest texts.
    for language in ["de-DE", "el-GR", "ru-RU"] {
        let resources = lively_ui::Resources::load(language).unwrap();
        h.window.set_text(ui_model::ui_text(&resources));
        h.window.set_nav_labels(ui_model::nav_labels(&resources));
        h.software.set_size(slint::PhysicalSize::new(700, 700));
        h.window.show().unwrap();
        slint::platform::update_timers_and_animations();
        let position = slint::LogicalPosition::new(700. - 12. - 20., TOP);
        let button = PointerEventButton::Left;
        let window = h.window.window();
        h.window.set_page("Library".into());
        h.software.draw_if_needed(|renderer| {
            renderer.render(&mut vec![slint::Rgb8Pixel::default(); 700 * 700], 700);
        });
        window.dispatch_event(WindowEvent::PointerPressed { position, button });
        window.dispatch_event(WindowEvent::PointerReleased { position, button });
        assert_eq!(h.window.get_page(), "General", "{language}");
    }
}

// LOOK-14: in the smallest window no text makes a page of the settings wider than the window.
#[cfg(windows)]
#[test]
fn the_settings_fit_the_smallest_window_in_every_language() {
    if !in_own_process("pages::the_settings_fit_the_smallest_window_in_every_language") {
        return;
    }
    let h = Harness::new(|_| {});
    h.app.send(Command::SettingsUi);
    h.until("settings", || h.app.state().ready);
    h.window.set_theme(1);
    // All cards of a page are equally wide, so the first ones are enough.
    let (width, height) = (700usize, 420usize);
    let mut pixels = vec![slint::Rgb8Pixel::default(); width * height];
    let mut wide = Vec::new();
    for (_, language) in lively_common::localization::LANGUAGES {
        let resources = lively_ui::Resources::load(language).unwrap();
        h.window.set_text(ui_model::ui_text(&resources));
        h.window.set_nav_labels(ui_model::nav_labels(&resources));
        h.app.state().resources = Some(resources);
        let pages = lively_ui::settings_controls::PAGES;
        for page in pages.into_iter().chain(["About", "Help"]) {
            h.window.set_page(page.into());
            refresh_settings(&h.window, &h.app.state(), page);
            h.software
                .set_size(slint::PhysicalSize::new(width as u32, height as u32));
            h.window.show().unwrap();
            slint::platform::update_timers_and_animations();
            h.window.window().request_redraw();
            h.software.draw_if_needed(|renderer| {
                renderer.render(&mut pixels, width);
            });
            // The cards end 20 pixels before the edge; the scroll bar is further to the right.
            let at = |x: usize, y: usize| pixels[y * width + x];
            assert!((113..height).any(|y| at(660, y) != at(686, y)), "{page}");
            if (113..height).any(|y| at(686, y) != at(686, 112)) {
                wide.push(format!("{language} {page}"));
            }
        }
    }
    assert!(wide.is_empty(), "wider than the window: {wide:?}");
}

// UI-02: Windows never draws its own caption buttons; the page's follow the pointer, and a press
// asks the window for what the button says. Works the same while the window is maximised.
#[cfg(windows)]
#[test]
fn the_caption_buttons_are_the_windows_own() {
    if !in_own_main_thread("pages::the_caption_buttons_are_the_windows_own") {
        return;
    }
    use windows::Win32::{
        Foundation::{LPARAM, WPARAM},
        UI::WindowsAndMessaging::*,
    };
    look::with_real_window(|window, native| {
        if window.get_backdrop() == 0 {
            return;
        }
        // SAFETY: queries and messages without pointers, for this thread's own window.
        let send = |message, hit: u32| unsafe {
            SendMessageW(native, message, Some(WPARAM(hit as usize)), Some(LPARAM(0)))
        };
        // SAFETY: as above.
        let style = || unsafe { GetWindowLongPtrW(native, GWL_STYLE) } as u32;
        assert_eq!(style() & WS_SYSMENU.0, 0);
        assert_eq!(
            style() & WS_MAXIMIZEBOX.0,
            WS_MAXIMIZEBOX.0,
            "snap layouts need it"
        );
        // The next command the window got, taken away before it acts.
        let asked = |message| {
            let mut found = MSG::default();
            // SAFETY: `found` is writable and the filter names one message of this window.
            let any =
                unsafe { PeekMessageW(&mut found, Some(native), message, message, PM_REMOVE) };
            any.as_bool().then_some(found.wParam.0 as u32)
        };
        let press = |hit| {
            send(WM_NCMOUSEMOVE, hit);
            send(WM_NCLBUTTONDOWN, hit);
            send(WM_NCLBUTTONUP, hit);
        };
        for maximised in [false, true] {
            // SAFETY: only the bit of the style; the window itself does not move.
            unsafe {
                let bit = if maximised { WS_MAXIMIZE.0 } else { 0 };
                SetWindowLongPtrW(native, GWL_STYLE, (style() & !WS_MAXIMIZE.0 | bit) as isize);
            }
            press(HTMINBUTTON);
            assert_eq!(asked(WM_SYSCOMMAND), Some(SC_MINIMIZE));
            press(HTMAXBUTTON);
            let wanted = if maximised { SC_RESTORE } else { SC_MAXIMIZE };
            assert_eq!(asked(WM_SYSCOMMAND), Some(wanted));
            press(HTCLOSE);
            assert_eq!(asked(WM_CLOSE), Some(0));
        }
        // SAFETY: as above.
        unsafe { SetWindowLongPtrW(native, GWL_STYLE, (style() & !WS_MAXIMIZE.0) as isize) };
        // Letting go somewhere else does nothing.
        send(WM_NCLBUTTONDOWN, HTCLOSE);
        send(WM_NCMOUSEMOVE, HTMINBUTTON);
        send(WM_NCLBUTTONUP, HTMINBUTTON);
        assert_eq!((asked(WM_SYSCOMMAND), asked(WM_CLOSE)), (None, None));
        // A screen reader presses the same buttons.
        window.invoke_caption(3);
        assert_eq!(asked(WM_CLOSE), Some(0));
        // The search box is not for dragging.
        window.invoke_search_moved();
        let scale = window.window().scale_factor();
        let mut outer = windows::Win32::Foundation::RECT::default();
        // SAFETY: the rectangle is writable.
        unsafe { GetWindowRect(native, &mut outer) }.unwrap();
        let hit = |x: f32| {
            let (x, y) = (
                outer.left + (x * scale) as i32,
                outer.top + (24. * scale) as i32,
            );
            let point = (y as u16 as isize) << 16 | x as u16 as isize;
            // SAFETY: a hit test carries no pointers.
            unsafe { SendMessageW(native, WM_NCHITTEST, None, Some(LPARAM(point))) }.0 as u32
        };
        let (left, width) = (window.get_search_left(), window.get_search_width());
        assert!(width >= 220.);
        assert_eq!(hit(left + width / 2.), HTCLIENT);
        assert_eq!(hit(left - 10.), HTCAPTION);
        assert_eq!(hit(left + width + 10.), HTCAPTION);
    });
}

/// The pictures on the tiles, by the address of their pixels; 0 for a tile without one.
fn pictures(h: &Harness) -> Vec<usize> {
    let address = |image: slint::Image| {
        image
            .to_rgb8()
            .map_or(0, |pixels| pixels.as_bytes().as_ptr() as usize)
    };
    let rows = h.window.get_tiles();
    rows.iter()
        .flat_map(|row| row.images.iter().map(address).collect::<Vec<_>>())
        .collect()
}

// Only tiles in view have pictures, however many fit into the window, and scrolling leaves the
// pictures alone that stay in view.
#[cfg(windows)]
#[test]
fn tiles_get_their_pictures_once() {
    if !in_own_process("pages::tiles_get_their_pictures_once") {
        return;
    }
    let h = Harness::new(|settings| settings.control_panel_opened = true);
    for index in 0..200 {
        let folder = item(&h, &format!("Item {index:03}"), "Ann", WEB);
        let folder = Path::new(&folder);
        image::RgbImage::from_pixel(32, 18, image::Rgb([index as u8, 90, 200]))
            .save(folder.join("t.png"))
            .unwrap();
        let info = json!({ "Title": format!("Item {index:03}"), "Type": WEB,
            "FileName": "index.html", "Thumbnail": "t.png" });
        std::fs::write(folder.join("LivelyInfo.json"), info.to_string()).unwrap();
    }
    let paint = |width: u32, height: u32| {
        h.software.set_size(slint::PhysicalSize::new(width, height));
        h.window.show().unwrap();
        slint::platform::update_timers_and_animations();
        h.window.window().request_redraw();
        h.software.draw_if_needed(|renderer| {
            let mut pixels = vec![slint::Rgb8Pixel::default(); (width * height) as usize];
            renderer.render(&mut pixels, width as usize);
        });
    };
    let scroll = |delta_y: f32| {
        let position = slint::LogicalPosition::new(400., 500.);
        let event = WindowEvent::PointerScrolled {
            position,
            delta_x: 0.,
            delta_y,
        };
        h.window.window().dispatch_event(event);
    };
    paint(875, 875);
    h.app.send(Command::SettingsUi);
    h.until("library", || titles(&h).len() == 200);
    h.until("pictures", || {
        paint(875, 875);
        pictures(&h)[..12].iter().all(|picture| *picture != 0)
    });
    let before = pictures(&h);
    assert_eq!(before[100], 0, "far below the window");

    // One row further: its pictures come, the others stay the same.
    scroll(-250.);
    h.until("next row", || {
        paint(875, 875);
        pictures(&h)[..18].iter().filter(|p| **p != 0).count() >= 15
    });
    let after = pictures(&h);
    assert_eq!(after[3..12], before[3..12]);

    // The end of the library: what scrolled away is let go.
    scroll(-100_000.);
    h.until("last row", || {
        paint(875, 875);
        let pictures = pictures(&h);
        pictures[199] != 0 && pictures[0] == 0
    });

    // A large window shows far more tiles.
    scroll(100_000.);
    h.until("large window", || {
        paint(2400, 1400);
        let shown = pictures(&h);
        shown.len() == 200 && shown[..60].iter().all(|picture| *picture != 0)
    });
}

// FIRST-02: the built-in wallpapers that are not in the package are tiles with a download button
// behind the others. A click on the tile itself also puts the wallpaper on the desktop.
#[cfg(windows)]
#[test]
fn an_offered_wallpaper_is_downloaded_by_its_button_or_a_click() {
    use super::file_server::{FileServer, Options, wallpaper};
    if !in_own_process("pages::an_offered_wallpaper_is_downloaded_by_its_button_or_a_click") {
        return;
    }
    let (release, hold) = mpsc::channel();
    let (file, sha256) = wallpaper("rain", 300_000);
    let size = file.len();
    let options = Options {
        hold: Some(hold),
        ..Default::default()
    };
    let server = FileServer::start(file, options);
    let application = tempfile::tempdir().unwrap();
    let bundle = application.path().join("bundle/wallpapers");
    std::fs::create_dir_all(&bundle).unwrap();
    let listed = |folder: &str, title: &str, version: i32| {
        std::fs::write(
            bundle.join(format!("{folder}.jpg")),
            super::mock_gallery::picture(),
        )
        .unwrap();
        json!({
            "folder": folder, "version": version, "title": title, "author": "Ana",
            "description": "Wet", "website": "", "type": WEB, "url": server.url,
            "size": size, "sha256": sha256,
        })
    };
    let list = json!({ "wallpapers": [
        listed("rain", "Amber rain", 1), listed("other", "Other", 2), listed("old", "Old", 0),
    ]});
    std::fs::write(bundle.join("download.json"), list.to_string()).unwrap();

    let h = Harness::new(|settings| {
        settings.control_panel_opened = true;
        settings.wallpaper_bundle_version = 0;
    });
    h.rig.core().base_directory = application.path().to_string_lossy().into_owned();
    item(&h, "Bay", "Yan", VIDEO);
    h.app.send(Command::SettingsUi);
    h.until("library", || titles(&h).len() == 3);
    assert_eq!(
        titles(&h),
        ["Bay", "Amber rain", "Other"],
        "offers come last"
    );
    let row = || h.window.get_tiles().row_data(0).unwrap();
    assert_eq!(
        row().offered.iter().collect::<Vec<_>>(),
        [false, true, true]
    );
    let note = format!("{} · Wet", window_library::size_text(size as u64));
    assert_eq!(row().notes.row_data(1).unwrap(), note);
    assert_eq!(row().kinds.row_data(1).unwrap(), "Website");

    // The button only downloads.
    h.click(516., 341.);
    h.until("progress", || {
        row().progress.row_data(1).unwrap().ends_with("/0.29 MB")
    });
    h.until("picture", || {
        row().images.row_data(1).unwrap().size().width > 0
    });
    assert!(!row().active.row_data(1).unwrap());
    assert!(
        h.app.state().active_downloads(),
        "closing the window asks first"
    );
    let quiet = h.rig.core().log.len();
    drop(release);
    let installed = h.rig.data.path().join("Library/wallpapers/rain/index.html");
    h.until("installed", || titles(&h) == ["Bay", "Rain", "Other"]);
    assert!(installed.is_file());
    assert!(!row().offered.row_data(1).unwrap());
    assert!(!h.app.state().active_downloads());
    assert!(
        !h.rig.core().log[quiet..]
            .iter()
            .any(|line| line.starts_with("set "))
    );

    // Asked for again after it was deleted; now a click on the tile.
    std::fs::remove_dir_all(installed.parent().unwrap()).unwrap();
    h.window.invoke_action("set".into(), "offer:none".into());
    h.app.send(Command::Library {
        root: h.app.state().library_root().unwrap(),
    });
    h.until("offered again", || titles(&h)[1] == "Amber rain");
    h.click(430., 240.);
    h.until("on the desktop", || {
        let set = format!("set {}", installed.parent().unwrap().display()).replace('/', "\\");
        let log = h.rig.core().log.clone();
        log.iter()
            .any(|line| line.replace('/', "\\").starts_with(&set))
    });

    // One that is not wanted.
    h.window
        .invoke_action("Delete".into(), "offer:other".into());
    assert_eq!(h.window.get_page(), "Confirm delete");
    h.window
        .invoke_action("confirm-delete".into(), "offer:other".into());
    h.until("gone", || !titles(&h).contains(&"Other".into()));
    h.app.send(Command::Library {
        root: h.app.state().library_root().unwrap(),
    });
    h.until("read again", || titles(&h) == ["Bay", "Rain"]);
}
