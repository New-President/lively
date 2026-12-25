//! Deterministic Slint software rendering. No native window or desktop access.
//! Usage: `screenshots <directory> [language]`.
slint::include_modules!();
#[allow(dead_code)] // The window binary uses the rest.
#[path = "../src/ui_model.rs"]
mod ui_model;

use slint::{
    ComponentHandle, ModelRc, VecModel,
    platform::{
        Platform, WindowAdapter,
        software_renderer::{MinimalSoftwareWindow, RepaintBufferType},
    },
};
use std::{cell::RefCell, rc::Rc};

struct Headless(Rc<RefCell<Option<Rc<MinimalSoftwareWindow>>>>);
impl Platform for Headless {
    fn create_window_adapter(&self) -> Result<Rc<dyn WindowAdapter>, slint::PlatformError> {
        let window = MinimalSoftwareWindow::new(RepaintBufferType::NewBuffer);
        *self.0.borrow_mut() = Some(window.clone());
        Ok(window)
    }
}

fn model<T: Clone + 'static>(items: Vec<T>) -> ModelRc<T> {
    ModelRc::new(VecModel::from(items))
}

/// Twelve wallpapers, `columns` to a row.
fn tiles(columns: usize) -> ModelRc<TileRow> {
    let shades = [
        [[24, 48, 110], [235, 150, 90]],
        [[10, 60, 60], [120, 200, 150]],
        [[70, 30, 100], [230, 120, 160]],
        [[30, 30, 40], [130, 150, 180]],
        [[110, 40, 30], [250, 190, 100]],
    ];
    let items: Vec<usize> = (0..12).collect();
    let rows = items.chunks(columns).map(|row| {
        fn cells<T: Clone + 'static>(row: &[usize], cell: impl Fn(usize) -> T) -> ModelRc<T> {
            model(row.iter().map(|index| cell(*index)).collect())
        }
        TileRow {
            images: cells(row, |i| {
                let [from, to] = shades[i % shades.len()];
                gradient(from, to)
            }),
            titles: cells(row, |i| format!("Wallpaper {}", i + 1).into()),
            notes: cells(row, |i| {
                [
                    "A calm landscape that follows the time of day",
                    "Wallpaper author",
                    "",
                ][i % 3]
                    .into()
            }),
            kinds: cells(row, |i| ["Video", "Website", "Picture"][i % 3].into()),
            screens: cells(row, |i| ["1", "2"].get(i).copied().unwrap_or("").into()),
            ids: cells(row, |i| i.to_string().into()),
            progress: cells(row, |_| Default::default()),
            customisable: cells(row, |i| i % 3 != 1),
            offered: cells(row, |i| i > 9),
            subscribed: cells(row, |i| i == 1),
            active: cells(row, |i| i == 0),
        }
    });
    model(rows.collect())
}

/// A picture fixture with hard edges to show the effect of the production blur.
fn theme_picture() -> Result<slint::Image, Box<dyn std::error::Error>> {
    let mut file = tempfile::NamedTempFile::new()?;
    let image = image::RgbImage::from_fn(960, 540, |x, y| {
        let warm = (x + y * 2) / 120 % 2 == 0;
        image::Rgb(if warm { [224, 124, 54] } else { [27, 63, 126] })
    });
    image.write_to(file.as_file_mut(), image::ImageFormat::Png)?;
    let picture = lively_ui::thumbnails::backdrop(file.path()).map_err(|error| error.0)?;
    Ok(picture.image())
}

/// What a display shows: a diagonal blend of two colours.
fn gradient(from: [u8; 3], to: [u8; 3]) -> slint::Image {
    let mut pixels = slint::SharedPixelBuffer::<slint::Rgba8Pixel>::new(320, 180);
    for (index, pixel) in pixels
        .make_mut_bytes()
        .as_chunks_mut::<4>()
        .0
        .iter_mut()
        .enumerate()
    {
        let t = ((index % 320) + (index / 320)) as f32 / 500.;
        let mix = |a: u8, b: u8| (f32::from(a) + (f32::from(b) - f32::from(a)) * t) as u8;
        pixel.copy_from_slice(&[
            mix(from[0], to[0]),
            mix(from[1], to[1]),
            mix(from[2], to[2]),
            255,
        ]);
    }
    slint::Image::from_rgba8(pixels)
}

/// Two side by side displays; only the first has a wallpaper.
fn display_tiles(arrangement: lively_models::WallpaperArrangement) -> ModelRc<DisplayTile> {
    use lively_models::Rectangle;
    let bounds = [
        Rectangle::new(0, 0, 1920, 1080),
        Rectangle::new(1920, 0, 2560, 1440),
    ];
    let (placements, _) = lively_ui::screensaver::placements(arrangement, &bounds);
    model(
        placements
            .iter()
            .enumerate()
            .map(|(index, place)| DisplayTile {
                x: place.x,
                y: place.y,
                w: place.width,
                h: place.height,
                label: format!("{}", index + 1).into(),
                has_picture: index == 0,
                picture: if index == 0 {
                    gradient([20, 60, 140], [230, 150, 60])
                } else {
                    Default::default()
                },
                selected: lively_ui::screensaver::is_selected(arrangement, index, 0),
                tooltip: format!("Display {}", index + 1).into(),
                primary: index == 0,
            })
            .collect(),
    )
}

fn icon(shade: u8) -> slint::Image {
    let mut pixels = slint::SharedPixelBuffer::<slint::Rgba8Pixel>::new(32, 32);
    for pixel in pixels.make_mut_bytes().as_chunks_mut::<4>().0 {
        pixel.copy_from_slice(&[60 + shade * 70, 120, 200 - shade * 60, 255]);
    }
    slint::Image::from_rgba8(pixels)
}

fn program(name: &str, path: &str, image: Option<slint::Image>) -> AppRow {
    AppRow {
        name: name.into(),
        path: path.into(),
        icon: image.unwrap_or_default(),
    }
}

fn properties() -> ModelRc<PropertyRow> {
    let row = |name: &str, label: &str, kind: &str| PropertyRow {
        name: name.into(),
        label: label.into(),
        kind: kind.into(),
        ..Default::default()
    };
    model(vec![
        PropertyRow {
            help: "How fast the animation runs.".into(),
            number: 1.,
            minimum: 0.25,
            maximum: 5.,
            step: 0.25,
            ..row("speed", "Playback speed", "slider")
        },
        row("mute", "Mute audio", "checkbox"),
        PropertyRow {
            items: model(vec!["Low".into(), "Medium".into(), "High".into()]),
            index: 2,
            ..row("quality", "Quality", "dropdown")
        },
        PropertyRow {
            value: "Welcome to Lively".into(),
            ..row("name", "Display text", "textbox")
        },
        PropertyRow {
            value: "#60CDFF".into(),
            swatch: slint::Color::from_rgb_u8(0x60, 0xcd, 0xff),
            ..row("accent", "Accent colour", "color")
        },
        PropertyRow {
            value: "mountains.jpg".into(),
            items: model(vec!["mountains.jpg".into(), "forest.jpg".into()]),
            ..row("file", "Background image", "folderDropdown")
        },
        PropertyRow {
            value: "Restart animation".into(),
            ..row("reset", "Animation", "button")
        },
    ])
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let active = Rc::new(RefCell::new(None));
    slint::platform::set_platform(Box::new(Headless(active.clone())))?;
    let output = std::env::args().nth(1).ok_or("pass screenshot directory")?;
    std::fs::create_dir_all(&output)?;
    let locale = std::env::args().nth(2).unwrap_or_else(|| "en-US".into());
    let resources = lively_ui::Resources::load(&locale).map_err(|e| e.0)?;

    let settings = lively_models::SettingsModel {
        wallpaper_dir: Some(r"C:\Users\Example\AppData\Local\Lively Wallpaper\Library".into()),
        input_forward: lively_models::InputForwardMode::mousekeyboard,
        ..Default::default()
    };
    let screen = |index: i32| lively_ipc::display::ScreenData {
        device_id: format!("display-{index}"),
        display_name: format!("Display {index}"),
        index,
        is_primary: index == 1,
        ..Default::default()
    };
    let context = lively_ui::settings_controls::Context {
        // Shown here although Windows 11 22H2 and later hide the card.
        taskbar_supported: true,
        displays: vec![screen(1), screen(2)],
        audio_devices: vec![("speakers".into(), "Speakers (Test Audio Device)".into())],
        default_audio_device: Some("Speakers (Test Audio Device)".into()),
        music_restart_needed: true,
        themes: ["sunset", "forest"]
            .map(|name| lively_ui::themes::Theme {
                directory: name.into(),
                name: name.into(),
                description: String::new(),
                picture: None,
            })
            .to_vec(),
        ..Default::default()
    };

    // Window size per page: settings pages are tall enough to show every card.
    let pages = [
        ("Library", 875, 760, ""),
        ("General", 875, 1320, ""),
        ("Performance", 875, 1000, ""),
        ("Wallpaper", 875, 1360, ""),
        ("Screensaver", 875, 900, ""),
        ("System", 875, 760, ""),
        ("Add wallpaper", 875, 760, ""),
        ("Control panel", 875, 760, ""),
        // The screensaver tab in custom mode, per screen and span.
        ("Control panel", 875, 1000, "-screensaver"),
        ("Control panel", 875, 1000, "-screensaver-span"),
        ("Library", 875, 760, "-selecting"),
        ("Choose display", 875, 760, ""),
        ("Customise", 875, 760, ""),
        ("App rules", 875, 760, ""),
        ("App exclusion", 875, 760, ""),
        ("Choose application", 875, 760, ""),
        ("App exclusion", 700, 700, "-small"),
        ("Choose application", 700, 700, "-small"),
        ("Library preview", 875, 760, ""),
        ("App rules", 700, 700, "-small"),
        ("Library preview", 700, 700, "-small"),
        ("Details", 875, 760, ""),
        ("Details", 700, 700, "-small"),
        ("Launch options", 875, 760, ""),
        // The error, runtime and import bars over the grid.
        ("Library", 875, 760, "-bars"),
        ("Library", 700, 700, "-bars-small"),
        ("Library", 700, 700, "-small"),
        ("Confirm delete", 875, 760, ""),
        ("Confirm delete", 700, 700, "-external"),
        ("Updates", 875, 760, ""),
        ("Gallery", 875, 760, ""),
        ("About", 875, 760, ""),
        ("Help", 875, 760, ""),
        ("Share", 875, 760, ""),
        // The minimum window size.
        ("Wallpaper", 700, 700, "-small"),
        ("Control panel", 700, 700, "-small"),
        ("Control panel", 700, 700, "-screensaver-small"),
        // The first-time tip, and the open colour picker.
        ("Library", 875, 760, "-tip"),
        ("Customise", 875, 900, "-color"),
        // Windows' own title bar, before Windows 11.
        ("Library", 875, 760, "-native"),
        ("Library", 875, 760, "-empty"),
        // What just happened.
        ("Library", 875, 760, "-message"),
        ("General", 875, 760, "-message"),
        // The first close.
        ("Library", 1100, 760, "-closing"),
        ("Library", 700, 700, "-closing-small"),
        ("Library", 875, 760, "-search"),
        ("Library", 875, 760, "-drop"),
        ("Library", 1600, 900, "-wide"),
        ("General", 875, 760, "-search"),
        ("Create wallpaper", 875, 760, ""),
        ("Depth wallpaper", 875, 760, ""),
        ("Customise", 375, 580, "-tray"),
        // A picture theme behind a busy and a sparse page.
        ("General", 875, 760, "-theme"),
        ("Library", 875, 760, "-theme"),
    ];
    let theme_picture = theme_picture()?;
    for (theme, name) in [(1, "light"), (2, "dark")] {
        for (page, width, height, suffix) in pages {
            // Every capture starts with a fresh component and renderer.
            let window = MainWindow::new()?;
            let adapter = active
                .borrow()
                .as_ref()
                .ok_or("missing software window")?
                .clone();
            adapter.set_size(slint::PhysicalSize::new(width, height));
            window.set_text(ui_model::ui_text(&resources));
            window.set_nav_labels(ui_model::nav_labels(&resources));
            window.global::<Hex>().on_format(ui_model::hex);
            window.set_control_panel_tip(suffix == "-tip");
            window.set_wallpaper_tiles(display_tiles(lively_models::WallpaperArrangement::per));
            window.set_wallpaper_aspect(4480. / 1440.);
            window.set_wallpaper_selectable(true);
            window.set_displays(model(vec!["Display 1".into(), "Display 2".into()]));
            if suffix != "-empty" {
                window.set_tiles(tiles((width as usize - 28) / 232));
                window.set_filters(model(
                    [("All", 12), ("Video", 4), ("Website", 4), ("Picture", 4)]
                        .map(|(label, count)| FilterRow {
                            label: label.into(),
                            count,
                        })
                        .to_vec(),
                ));
            }
            window.set_library_loaded(true);
            window.set_dropping(suffix == "-drop");
            window.set_tray_widget(suffix == "-tray");
            window.set_picture_selected(true);
            window.set_depth_installed(true);
            window.set_depth_picture(gradient([20, 60, 140], [230, 150, 60]));
            window.set_window_maximized(suffix == "-wide");
            window.set_update_version_text("v2.2.1".into());
            window.set_update_status_text("Update available (v2.3.0)".into());
            window.set_update_can_install(true);
            window.set_audio_volume(60);
            window.set_controls(properties());
            window.set_rules(model(vec![
                "notepad".into(),
                "Application with a much longer executable name".into(),
                "game".into(),
            ]));
            window.set_music_apps(model(vec![
                program("player", r"C:\Program Files\Player\player.exe", None),
                program(
                    "browser",
                    r"C:\Program Files\A folder with a much longer name than usual\Browser\Application\browser.exe",
                    None,
                ),
            ]));
            window.set_music_restart_needed(true);
            window.set_running_apps(model(vec![
                program("notepad", r"C:\Windows\System32\notepad.exe", Some(icon(0))),
                program("game", r"D:\Games\Game\game.exe", Some(icon(1))),
                program(
                    "player",
                    r"C:\Program Files\Player\player.exe",
                    Some(icon(2)),
                ),
            ]));
            window.set_app_selected(1);
            window.set_rules_ready(true);
            if page == "Library preview" {
                window.set_preview_session("screenshot-fixture-only".into());
                window.set_preview_title("Interactive landscape".into());
                window.set_preview_author("Wallpaper author".into());
                window.set_preview_description("A live wallpaper with editable metadata.\nThe player window is owned by the core.".into());
                window.set_preview_website("https://example.com/wallpaper".into());
                window.set_preview_source_folder(r"C:\Users\Example\Projects\Landscape".into());
            }
            if suffix.starts_with("-screensaver") {
                window.set_panel_tab(1);
                let span = suffix.contains("span");
                let arrangement = if span {
                    lively_models::WallpaperArrangement::span
                } else {
                    lively_models::WallpaperArrangement::per
                };
                window.set_screensaver_type(1);
                window.set_screensaver_arrangement(arrangement.0);
                window.set_screensaver_tiles(display_tiles(arrangement));
                window.set_screensaver_aspect(if span { 2880. / 1080. } else { 4480. / 1440. });
                window.set_screensaver_selectable(!span);
                window.set_screensaver_can_remove(true);
            }
            window.set_screensaver_picking(suffix == "-selecting");
            window.set_theme(theme);
            if suffix != "-native" {
                window.set_backdrop(1);
            }
            if suffix == "-theme" {
                window.set_has_background(true);
                window.set_background_picture(theme_picture.clone());
            }
            window.set_page(page.into());
            window.set_selected_title("Wallpaper 1".into());
            window.set_update_banner(page == "Updates");
            window.set_wallpaper_count(2);
            window.set_update_available(true);
            window.set_details_description(
                "A calm landscape that follows the time of day, with rain and drifting clouds."
                    .into(),
            );
            window.set_details_kind("Website".into());
            window.set_details_author("Wallpaper author".into());
            window.set_details_website("https://example.com/wallpaper".into());
            window.set_details_size("12.40 MB".into());
            window.set_delete_external(suffix == "-external");
            if suffix == "-message" {
                window.set_notification(resources.get("TextCompleted").into());
            }
            if suffix.starts_with("-closing") {
                window.set_closing_notice(resources.get("MinimizedTray.Text").into());
            }
            if suffix.starts_with("-bars") {
                window.set_error_message(
                    "The wallpaper player could not be started.\n\nException:\nWallpaperPluginException"
                        .into(),
                );
                window.set_webview_missing(true);
                window.set_import_active(true);
                window.set_import_cancellable(true);
                window.set_import_label("a-long-wallpaper-package-name.zip (2/5)".into());
                window.set_import_fraction(0.4);
            }
            if suffix == "-search" {
                let query = if page == "Library" { "land" } else { "pause" };
                window.set_library_query(query.into());
                window.set_settings_query(query.into());
            }
            window.set_settings(ui_model::setting_rows(
                &settings,
                page,
                &window.get_settings_query(),
                &resources,
                &context,
                |folder| match folder {
                    "sunset" => gradient([200, 60, 90], [250, 190, 90]),
                    "forest" => gradient([10, 60, 40], [120, 190, 110]),
                    _ => Default::default(),
                },
            ));
            window.show()?;
            slint::platform::update_timers_and_animations();
            if suffix == "-color" {
                // The only picker button of the page; found by its colour.
                let mut pixels = vec![slint::Rgb8Pixel::default(); (width * height) as usize];
                adapter.draw_if_needed(|renderer| {
                    renderer.render(&mut pixels, width as usize);
                });
                let swatch = slint::Rgb8Pixel::new(0x60, 0xcd, 0xff);
                let found = pixels.iter().rposition(|pixel| *pixel == swatch);
                let index = found.ok_or("no colour button")? as u32;
                let position = slint::LogicalPosition::new(
                    (index % width) as f32 - 4.,
                    (index / width) as f32 - 4.,
                );
                let button = slint::platform::PointerEventButton::Left;
                for event in [
                    slint::platform::WindowEvent::PointerPressed { position, button },
                    slint::platform::WindowEvent::PointerReleased { position, button },
                ] {
                    window.window().dispatch_event(event);
                }
            }
            let pixels = window.window().take_snapshot()?;
            let background = window.get_plain_background();
            let flatten = |channel: u8, background: u8, alpha: u8| {
                let alpha = u16::from(alpha);
                ((u16::from(channel) * alpha + u16::from(background) * (255 - alpha)) / 255) as u8
            };
            let bytes: Vec<u8> = pixels
                .as_slice()
                .iter()
                .flat_map(|pixel| {
                    [
                        flatten(pixel.r, background.red(), pixel.a),
                        flatten(pixel.g, background.green(), pixel.a),
                        flatten(pixel.b, background.blue(), pixel.a),
                    ]
                })
                .collect();
            let path = std::path::Path::new(&output).join(format!(
                "{}{suffix}-{name}.png",
                page.to_lowercase().replace(' ', "-")
            ));
            let file = std::fs::File::create(path)?;
            let mut encoder = png::Encoder::new(file, width, height);
            encoder.set_color(png::ColorType::Rgb);
            encoder.set_depth(png::BitDepth::Eight);
            let mut writer = encoder.write_header()?;
            writer.write_image_data(&bytes)?;
            window.hide()?;
        }
    }
    Ok(())
}
