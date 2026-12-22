//! INP-02, INP-05, INP-06: the core's input target reaches a real page. The page is shown in an
//! ordinary window; input is posted to that window's own message queue, so the real cursor and
//! keyboard focus are never touched.
#![cfg(windows)]
use lively_core::{player_host::WebHost, wallpapers::Wallpapers};
use lively_desktop::contract::*;
use lively_models::{DisplayMonitor, Rectangle, SettingsModel, WallpaperArrangement};
use std::{cell::RefCell, collections::VecDeque, rc::Rc, time::Duration};
use windows::Win32::UI::WindowsAndMessaging::*;

struct Nowhere;
impl DesktopLayer for Nowhere {
    fn attach(&mut self, _: WallpaperSurface, _: WallpaperArrangement) -> Result<(), LayerError> {
        Ok(())
    }
    fn detach(&mut self, _: WallpaperId) {}
    fn relayout(&mut self, _: WallpaperArrangement) -> Result<(), LayerError> {
        Ok(())
    }
}

fn title(window: windows::Win32::Foundation::HWND) -> String {
    let mut text = [0u16; 512];
    // SAFETY: a writable buffer of the stated length.
    let length = unsafe { GetWindowTextW(window, &mut text) };
    String::from_utf16_lossy(&text[..length.max(0) as usize])
}

#[test]
#[ignore = "needs the web player (LIVELY_WEB_PLAYER or target-lively-player-web/debug) and WebView2; opens an ordinary window"]
// INP-02: the target is Chrome_WidgetWin_1 below Chrome_WidgetWin_0, resolved once; mouse and
// keyboard messages posted to it arrive in the page.
fn input_reaches_the_page_through_the_resolved_window() {
    let player = std::env::var_os("LIVELY_WEB_PLAYER")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| {
            std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../target-lively-player-web/debug/lively-player-web.exe")
        });
    assert!(
        player.is_file(),
        "build the web player: {}",
        player.display()
    );
    let root = tempfile::tempdir().unwrap();
    let folder = root.path().join("page");
    std::fs::create_dir(&folder).unwrap();
    std::fs::write(
        folder.join("LivelyInfo.json"),
        r#"{"Type":1,"FileName":"index.html"}"#,
    )
    .unwrap();
    std::fs::write(
        folder.join("index.html"),
        r#"<!doctype html><title>waiting</title><script>
const got={};function set(k,v){got[k]=v;document.title=JSON.stringify(got)}
addEventListener('mousemove',e=>set('mousemove',[e.clientX,e.clientY]));
addEventListener('mousedown',e=>set('mousedown',[e.clientX,e.clientY,e.button]));
addEventListener('mouseup',e=>set('mouseup',1));
addEventListener('keydown',e=>set('keydown',e.key));
addEventListener('keyup',e=>set('keyup',e.key));</script>"#,
    )
    .unwrap();
    let settings = SettingsModel {
        wallpaper_dir: Some(root.path().join("Library").to_string_lossy().into_owned()),
        ..Default::default()
    };
    let paths = lively_common::CommonPaths::new(root.path(), root.path());
    let display = DisplayMonitor {
        device_id: Some("virtual-1".into()),
        index: 1,
        is_primary: true,
        bounds: Rectangle::new(0, 0, 320, 240),
        ..Default::default()
    };
    let events = Rc::new(RefCell::new(VecDeque::new()));
    let seen = events.clone();
    let (sender, receiver) = tokio::sync::mpsc::unbounded_channel();
    let host = WebHost::new(player, receiver, Duration::from_secs(30), move |event| {
        seen.borrow_mut().push_back(event)
    });
    let mut wallpapers = Wallpapers::new(vec![display], Box::new(Nowhere), sender);
    wallpapers
        .set(&paths, &settings, &folder, "virtual-1", true)
        .unwrap();
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    runtime.block_on(async {
        let driver = async {
            let arrangement = settings.wallpaper_arrangement;
            let started = std::time::Instant::now();
            let pump = |wallpapers: &mut Wallpapers| {
                while let Some(event) = events.borrow_mut().pop_front() {
                    wallpapers.event(event, arrangement).unwrap();
                }
            };
            let surface = loop {
                pump(&mut wallpapers);
                if let Some(surface) = wallpapers.surfaces().pop() {
                    break surface;
                }
                assert!(
                    started.elapsed() < Duration::from_secs(40),
                    "page never loaded"
                );
                tokio::time::sleep(Duration::from_millis(50)).await;
            };
            let target = surface.input.expect("a web wallpaper takes input");
            assert_ne!(target, surface.window, "the widget window was not found");
            assert_eq!(
                lively_common::platform::class_name(target),
                "Chrome_WidgetWin_1"
            );
            // Asked for again, the same window comes back.
            assert_eq!(wallpapers.surfaces()[0].input, Some(target));

            let mouse = |x, message, buttons| {
                lively_common::platform::forward_mouse(target, x, 40, message, buttons).unwrap()
            };
            // The core reloads a web wallpaper once it is attached (DESK-20), which can land after
            // the first load reported ready and wipe what the page has seen. Post again until one
            // pass is seen whole.
            let started = std::time::Instant::now();
            let complete = |text: &str| {
                serde_json::from_str::<serde_json::Value>(text).is_ok_and(|page| {
                    ["mousedown", "mouseup", "keydown", "keyup"]
                        .iter()
                        .all(|key| page.get(key).is_some())
                })
            };
            while !complete(&title(surface.window)) {
                mouse(50, WM_MOUSEMOVE, 0);
                mouse(60, WM_MOUSEMOVE, 0);
                mouse(60, WM_LBUTTONDOWN, 1);
                mouse(60, WM_LBUTTONUP, 0);
                lively_common::platform::forward_keyboard(
                    target, WM_KEYDOWN, 0x41, 0x1e, false, true,
                )
                .unwrap();
                lively_common::platform::forward_keyboard(
                    target, WM_KEYUP, 0x41, 0x1e, false, false,
                )
                .unwrap();
                let pass = std::time::Instant::now();
                while pass.elapsed() < Duration::from_millis(600)
                    && !complete(&title(surface.window))
                {
                    pump(&mut wallpapers);
                    tokio::time::sleep(Duration::from_millis(50)).await;
                }
                assert!(
                    started.elapsed() < Duration::from_secs(15),
                    "input did not arrive: {}",
                    title(surface.window)
                );
            }
            let page: serde_json::Value = serde_json::from_str(&title(surface.window)).unwrap();
            assert_eq!(page["mousedown"], serde_json::json!([60, 40, 0]));
            assert_eq!(page["keydown"], "a");
            assert_eq!(page["mouseup"], 1);

            wallpapers.close_all().unwrap();
            let started = std::time::Instant::now();
            while !wallpapers.idle() {
                pump(&mut wallpapers);
                assert!(
                    started.elapsed() < Duration::from_secs(15),
                    "close not confirmed"
                );
                tokio::time::sleep(Duration::from_millis(50)).await;
            }
            drop(wallpapers);
        };
        let (result, ()) = tokio::join!(host.run(), driver);
        result.unwrap();
    });
}
