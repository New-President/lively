//! What the web player is given: the options a wallpaper's metadata and the settings turn into
//! (WEB-20, WEB-22, WEB-23, TYPE-05, TYPE-06), and how the core starts the shared host (WEB-32).
//! A fixture stands in for the player and records the messages and the command line.
#![cfg(windows)]
mod support;

use serde_json::{Value, json};
use std::{
    path::Path,
    time::{Duration, Instant},
};
use support::harness::{Core, Data, example};

const WEB: i32 = 1;
const WEBAUDIO: i32 = 2;

async fn until(what: &str, mut condition: impl FnMut() -> bool) {
    let deadline = Instant::now() + Duration::from_secs(30);
    while !condition() {
        assert!(Instant::now() < deadline, "{what}");
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
}

fn creates(record: &Path) -> Vec<Value> {
    std::fs::read_to_string(record)
        .unwrap_or_default()
        .lines()
        .map(|line| serde_json::from_str::<Value>(line).unwrap()["create"].clone())
        .collect()
}

#[test]
#[ignore = "starts processes; build the examples and lively-watchdog first"]
// WEB-22, WEB-23, TYPE-05, TYPE-06: each opt-in in the metadata, and the `webaudio` type, reach
// the player as exactly that option, on a page of the web type or the web audio type.
fn metadata_opt_ins_reach_the_player_one_by_one() {
    // (name, type, arguments, hardware, now playing, audio, pause events)
    let cases = [
        ("plain", WEB, "", false, false, false, false),
        (
            "information-and-track",
            WEB,
            "--system-information --system-nowplaying",
            true,
            true,
            false,
            false,
        ),
        ("audio-flag", WEB, "--audio", false, false, true, false),
        ("web-audio-type", WEBAUDIO, "", false, false, true, false),
        (
            "pause-events",
            WEB,
            "--pause-event",
            false,
            false,
            false,
            true,
        ),
    ];
    let data = Data::new(cases.len() as i32, |_| {});
    for (name, kind, arguments, ..) in cases {
        let (folder, file) = data.wallpaper(name, kind, "index.html");
        std::fs::write(file, "<html></html>").unwrap();
        std::fs::write(
            Path::new(&folder).join("LivelyInfo.json"),
            json!({"Type":kind,"FileName":"index.html","Arguments":arguments}).to_string(),
        )
        .unwrap();
    }
    let record = data.temp.path().join("create.log");
    let fake = example("fake_web");
    lively_ipc::runtime().unwrap().block_on(async {
        let mut core = Core::start(
            &data,
            "WebOptIns",
            &[
                ("LIVELY_WEB_PLAYER", &fake),
                ("LIVELY_FAKE_WEB_RECORD", &record),
            ],
        )
        .await;
        for (index, (name, ..)) in cases.iter().enumerate() {
            let folder = data.temp.path().join("Library/wallpapers").join(name);
            core.set(&folder.to_string_lossy(), index as i32 + 1)
                .await
                .unwrap();
        }
        core.wait_running(cases.len()).await;
        until("every create arrived", || {
            creates(&record).len() == cases.len()
        })
        .await;
        core.shut_down().await;
    });
    // Each display's wallpaper is created in the order it was set.
    for ((name, _, _, hardware, track, audio, pause), create) in cases.iter().zip(creates(&record))
    {
        let flag = |key: &str| create[key].as_bool().unwrap_or(false);
        assert_eq!(
            flag("wallpaper_system_information"),
            *hardware,
            "{name}: {create}"
        );
        assert_eq!(
            flag("wallpaper_system_nowplaying"),
            *track,
            "{name}: {create}"
        );
        assert_eq!(flag("wallpaper_audio"), *audio, "{name}: {create}");
        assert_eq!(flag("wallpaper_pause_event"), *pause, "{name}: {create}");
        assert_eq!(create["wallpaper_type"], "local", "{name}");
        assert!(
            create["wallpaper_url"]
                .as_str()
                .unwrap()
                .ends_with("index.html"),
            "{name}: {create}"
        );
        // WEB-20: with no desktop there is no kept profile, only a temporary one.
        let profile = create["wallpaper_user_data"].as_str().unwrap();
        assert!(
            Path::new(profile).starts_with(data.temp.path()),
            "{name}: {profile}"
        );
        assert!(!profile.contains("PerScreen"), "{name}: {profile}");
        assert_eq!(create["wallpaper_temporary_profile"], true, "{name}");
    }
}

#[test]
#[ignore = "starts processes; build the examples and lively-watchdog first"]
// WEB-32, FIRST-19, TYPE-05: the shared host is started with the browser log of the profile's
// `Cef` folder, and a saved `WebBrowser = cef` is the WebView2 host again, which is what
// upstream does when CefSharp is not shipped.
fn host_gets_the_browser_log_and_a_saved_cef_choice_is_webview2() {
    let data = Data::new(1, |settings| {
        settings.web_browser = lively_models::LivelyWebBrowser::cef;
        settings.cef_disk_cache = true;
    });
    let (folder, file) = data.wallpaper("page", WEB, "index.html");
    std::fs::write(file, "<html></html>").unwrap();
    let record = data.temp.path().join("create.log");
    let arguments = data.temp.path().join("host-arguments.json");
    let fake = example("fake_web");
    lively_ipc::runtime().unwrap().block_on(async {
        let mut core = Core::start(
            &data,
            "WebBrowserLog",
            &[
                ("LIVELY_WEB_PLAYER", &fake),
                ("LIVELY_FAKE_WEB_RECORD", &record),
                ("LIVELY_FAKE_WEB_ARGS", &arguments),
            ],
        )
        .await;
        core.set(&folder, 1).await.unwrap();
        core.wait_running(1).await;
        core.shut_down().await;
    });
    let host: Vec<String> =
        serde_json::from_str(&std::fs::read_to_string(&arguments).unwrap()).unwrap();
    assert_eq!(host[0], "--multi", "{host:?}");
    assert_eq!(host[1], "--browser-log", "{host:?}");
    let log = Path::new(&host[2]);
    assert!(log.starts_with(data.temp.path()), "{host:?}");
    assert_eq!(
        log.strip_prefix(log.parent().unwrap().parent().unwrap())
            .unwrap(),
        Path::new("Cef").join("logfile.txt"),
        "{host:?}"
    );
    let created = creates(&record);
    assert_eq!(created.len(), 1);
    // Pop-ups open in the wallpaper itself only under the CefSharp choice.
    assert_eq!(
        created[0]["wallpaper_popups_in_view"],
        Value::Null,
        "{}",
        created[0]
    );
}
