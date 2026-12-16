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

fn tiles() -> ModelRc<TileRow> {
    model(
        (0..4)
            .map(|row| TileRow {
                images: model(
                    (0..3)
                        .map(|column| {
                            let mut pixels =
                                slint::SharedPixelBuffer::<slint::Rgba8Pixel>::new(320, 180);
                            for (index, pixel) in pixels
                                .make_mut_bytes()
                                .as_chunks_mut::<4>()
                                .0
                                .iter_mut()
                                .enumerate()
                            {
                                let x = (index % 320 * 255 / 320) as u8;
                                let y = (index / 320) as u8;
                                pixel.copy_from_slice(&[
                                    40 + column * 35,
                                    70 + y / 2,
                                    110 + x / 3,
                                    255,
                                ]);
                            }
                            slint::Image::from_rgba8(pixels)
                        })
                        .collect(),
                ),
                titles: model(
                    (0..3)
                        .map(|i| format!("Wallpaper {}", row * 3 + i + 1).into())
                        .collect(),
                ),
                ids: model(vec!["test".into(); 3]),
            })
            .collect(),
    )
}

/// Black and white stripes, the hardest background to read over.
fn contrasting_picture() -> slint::Image {
    let mut pixels = slint::SharedPixelBuffer::<slint::Rgba8Pixel>::new(320, 180);
    for (index, pixel) in pixels
        .make_mut_bytes()
        .as_chunks_mut::<4>()
        .0
        .iter_mut()
        .enumerate()
    {
        let shade = if (index % 320 + index / 320) / 24 % 2 == 0 {
            0
        } else {
            255
        };
        pixel.copy_from_slice(&[shade, shade, shade, 255]);
    }
    slint::Image::from_rgba8(pixels)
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
    let resources =
        lively_ui::Resources::load(&lively_ui::resource_directory().map_err(|e| e.0)?, &locale)
            .map_err(|e| e.0)?;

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
        ..Default::default()
    };

    // Window size per page: settings pages are tall enough to show every card.
    let pages = [
        ("Library", 1000, 760, ""),
        ("General", 1000, 1520, ""),
        ("Performance", 1000, 1000, ""),
        ("Wallpaper", 1000, 1360, ""),
        ("Screensaver", 1000, 900, ""),
        ("System", 1000, 760, ""),
        ("Add wallpaper", 1000, 760, ""),
        ("Control panel", 1000, 760, ""),
        ("Choose display", 1000, 760, ""),
        ("Customise", 1000, 760, ""),
        ("App rules", 1000, 760, ""),
        ("App exclusion", 1000, 760, ""),
        ("Choose application", 1000, 760, ""),
        ("App exclusion", 760, 480, "-small"),
        ("Choose application", 760, 480, "-small"),
        ("Library preview", 1000, 760, ""),
        ("App rules", 760, 480, "-small"),
        ("Library preview", 760, 480, "-small"),
        ("Wallpaper actions", 1000, 760, ""),
        ("Confirm delete", 1000, 760, ""),
        ("Updates", 1000, 760, ""),
        ("Gallery", 1000, 760, ""),
        ("About", 1000, 760, ""),
        ("Help", 1000, 760, ""),
        ("Share", 1000, 760, ""),
        // The minimum window size.
        ("Wallpaper", 760, 480, "-small"),
        ("Control panel", 760, 480, "-small"),
        // A picture theme behind a busy and a sparse page.
        ("General", 1000, 760, "-theme"),
        ("Library", 1000, 760, "-theme"),
    ];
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
            window.set_displays(model(vec!["Display 1".into(), "Display 2".into()]));
            window.set_tiles(tiles());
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
            window.set_theme(theme);
            if suffix == "-theme" {
                window.set_has_background(true);
                window.set_background_picture(contrasting_picture());
            }
            window.set_page(page.into());
            window.set_selected_title("Wallpaper 1".into());
            window.set_update_banner(page == "Updates");
            window.set_settings(ui_model::setting_rows(
                &settings, page, &resources, &context,
            ));
            window.show()?;
            slint::platform::update_timers_and_animations();
            window.window().request_redraw();
            let mut pixels = vec![slint::Rgb8Pixel::default(); (width * height) as usize];
            adapter.draw_if_needed(|renderer| {
                renderer.render(&mut pixels, width as usize);
            });
            let path = std::path::Path::new(&output).join(format!(
                "{}{suffix}-{name}.png",
                page.to_lowercase().replace(' ', "-")
            ));
            let file = std::fs::File::create(path)?;
            let mut encoder = png::Encoder::new(file, width, height);
            encoder.set_color(png::ColorType::Rgb);
            encoder.set_depth(png::BitDepth::Eight);
            let mut writer = encoder.write_header()?;
            let bytes: Vec<u8> = pixels.iter().flat_map(|p| [p.r, p.g, p.b]).collect();
            writer.write_image_data(&bytes)?;
            window.hide()?;
        }
    }
    Ok(())
}
