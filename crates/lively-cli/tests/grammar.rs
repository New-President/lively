//! The argument table. Expected values follow from `CommandlineArgs.cs` (which
//! options exist, their types and which are required), `CommandHandler.cs`
//! (what a value means) and the behaviour of CommandLineParser 2.9.1, which
//! `matches_commandlineparser_2_9_1` checks against recordings of the library.

use lively_cli::*;
use serde_json::{Map, Value, json};

fn app(options: AppOptions) -> Result<Command, Rejection> {
    Ok(Command::App(options))
}

fn set_wallpaper(file: &str, monitor: Option<i32>) -> Result<Command, Rejection> {
    Ok(Command::SetWallpaper(SetWallpaperOptions {
        file: file.into(),
        monitor,
    }))
}

fn close(monitor: i32) -> Result<Command, Rejection> {
    Ok(Command::CloseWallpaper(CloseWallpaperOptions { monitor }))
}

fn seek(value: &str, monitor: Option<i32>) -> Result<Command, Rejection> {
    Ok(Command::SeekWallpaper(SeekWallpaperOptions {
        value: value.into(),
        monitor,
    }))
}

fn property(property: &str, monitor: Option<i32>) -> Result<Command, Rejection> {
    Ok(Command::CustomiseWallpaper(CustomiseWallpaperOptions {
        property: property.into(),
        monitor,
    }))
}

fn saver(options: ScreenSaverOptions) -> Result<Command, Rejection> {
    Ok(Command::ScreenSaver(options))
}

fn shot(file: &str, monitor: Option<i32>) -> Result<Command, Rejection> {
    Ok(Command::Screenshot(ScreenshotOptions {
        file: file.into(),
        monitor,
    }))
}

fn invalid(verb: Verb, errors: &[ParseError]) -> Result<Command, Rejection> {
    Err(Rejection::Invalid {
        verb,
        errors: errors.to_vec(),
    })
}

fn unknown(name: &str) -> ParseError {
    ParseError::UnknownOption(name.into())
}

#[test]
fn argument_table() {
    use ParseError::{BadFormat, BadToken, MissingRequired, Repeated};
    let none = AppOptions::default;
    let cases: Vec<(&[&str], Result<Command, Rejection>)> = vec![
        // The default verb, with and without its name.
        (&[], app(none())),
        (&["app"], app(none())),
        (
            &["--showApp", "true"],
            app(AppOptions {
                show_app: Some(true),
                ..none()
            }),
        ),
        (
            &["app", "--showApp=False"],
            app(AppOptions {
                show_app: Some(false),
                ..none()
            }),
        ),
        (
            &[
                "--showIcons",
                "TRUE",
                "--play",
                " false ",
                "--startup=true",
                "--shutdown",
                "true",
                "--restart",
                "false",
                "--layout",
                "span",
            ],
            app(AppOptions {
                show_icons: Some(true),
                play: Some(false),
                startup: Some(true),
                shutdown: Some(true),
                restart: Some(false),
                layout: Some("span".into()),
                ..none()
            }),
        ),
        (
            &["--volume", "+10"],
            app(AppOptions {
                volume: Some("+10".into()),
                ..none()
            }),
        ),
        (
            &["--volume", "-10"],
            app(AppOptions {
                volume: Some("-10".into()),
                ..none()
            }),
        ),
        (
            &["--volume=-10"],
            app(AppOptions {
                volume: Some("-10".into()),
                ..none()
            }),
        ),
        // Nullable bools need a value that is `true` or `false`.
        (
            &["--showApp", "1"],
            invalid(Verb::App, &[BadFormat("showApp")]),
        ),
        (&["--play", "yes"], invalid(Verb::App, &[BadFormat("play")])),
        // Case matters for names and verbs.
        (
            &["--showapp", "true"],
            invalid(Verb::App, &[unknown("showapp")]),
        ),
        (
            &["CLOSEWP", "--monitor", "1"],
            invalid(Verb::App, &[unknown("monitor")]),
        ),
        // Unbound words and a lone `--` are ignored.
        (&["bogus", "words"], app(none())),
        (&["--"], app(none())),
        // A name without a value is dropped, or takes the next name as value.
        (&["--volume"], app(none())),
        (
            &["--volume", "--play", "true"],
            app(AppOptions {
                volume: Some("play".into()),
                ..none()
            }),
        ),
        (
            &["--showApp", "--play", "true"],
            invalid(Verb::App, &[BadFormat("showApp")]),
        ),
        (
            &["--showApp", "true", "--showApp", "false"],
            invalid(Verb::App, &[Repeated("showApp")]),
        ),
        // There are no short options.
        (&["-x"], invalid(Verb::App, &[unknown("x")])),
        (&["-showApp", "true"], invalid(Verb::App, &[unknown("s")])),
        // setwp
        (
            &["setwp", "--file", "random"],
            set_wallpaper("random", None),
        ),
        (
            &["setwp", "--file", r"C:\a b\c.mp4", "--monitor", "2"],
            set_wallpaper(r"C:\a b\c.mp4", Some(2)),
        ),
        (
            &["setwp", r"--file=C:\x=y.mp4"],
            set_wallpaper(r"C:\x=y.mp4", None),
        ),
        (&["setwp", "--file", ""], set_wallpaper("", None)),
        (
            &["setwp"],
            invalid(Verb::SetWallpaper, &[MissingRequired("file")]),
        ),
        (
            &["setwp", "--file="],
            invalid(
                Verb::SetWallpaper,
                &[BadToken("--file=".into()), MissingRequired("file")],
            ),
        ),
        (
            &["setwp", "--file", "a", "--monitor", "1.5"],
            invalid(Verb::SetWallpaper, &[BadFormat("monitor")]),
        ),
        // closewp
        (&["closewp", "--monitor", "-1"], close(-1)),
        (&["closewp", "--monitor=-1"], close(-1)),
        (&["closewp", "--monitor", " +3 "], close(3)),
        (
            &["closewp"],
            invalid(Verb::CloseWallpaper, &[MissingRequired("monitor")]),
        ),
        (
            &["closewp", "--monitor", "2147483648"],
            invalid(
                Verb::CloseWallpaper,
                &[BadFormat("monitor"), MissingRequired("monitor")],
            ),
        ),
        // seekwp
        (&["seekwp", "--value", "50"], seek("50", None)),
        (
            &["seekwp", "--value", "+10", "--monitor", "1"],
            seek("+10", Some(1)),
        ),
        (&["seekwp", "--value", "-10"], seek("-10", None)),
        (
            &["seekwp"],
            invalid(Verb::SeekWallpaper, &[MissingRequired("value")]),
        ),
        // setprop
        (
            &["setprop", "--property", "speed=++5", "--monitor", "1"],
            property("speed=++5", Some(1)),
        ),
        (
            &["setprop", "--property=text=a=b"],
            property("text=a=b", None),
        ),
        (
            &["setprop", "--monitor", "1"],
            invalid(Verb::CustomiseWallpaper, &[MissingRequired("property")]),
        ),
        // screensaver
        (&["screensaver"], saver(ScreenSaverOptions::default())),
        (
            &["screensaver", "--show", "true", "--fadeIn", "false"],
            saver(ScreenSaverOptions {
                show: Some(true),
                fade_in: Some(false),
                ..Default::default()
            }),
        ),
        (
            &["screensaver", "--showExclusive", "true"],
            saver(ScreenSaverOptions {
                show_exclusive: Some(true),
                ..Default::default()
            }),
        ),
        (
            &["screensaver", "--preview", "1311234", "--configure", "true"],
            saver(ScreenSaverOptions {
                preview: Some(1_311_234),
                configure: Some(true),
                ..Default::default()
            }),
        ),
        // screenshot
        (&["screenshot", "--file", "a.jpg"], shot("a.jpg", None)),
        (
            &["screenshot", "--file", "a", "--monitor", "2"],
            shot("a", Some(2)),
        ),
        (
            &["screenshot", "--monitor", "2"],
            invalid(Verb::Screenshot, &[MissingRequired("file")]),
        ),
        (
            &["screenshot", "--file", "a", "--bogus"],
            invalid(Verb::Screenshot, &[unknown("bogus")]),
        ),
        // Help and version.
        (&["help"], Err(Rejection::Help(None))),
        (&["--help"], Err(Rejection::Help(None))),
        (
            &["help", "seekwp"],
            Err(Rejection::Help(Some(Verb::SeekWallpaper))),
        ),
        (&["help", "bogus"], Err(Rejection::Help(None))),
        (
            &["setwp", "--help"],
            Err(Rejection::Help(Some(Verb::SetWallpaper))),
        ),
        (
            &["setwp", "--file", "a", "--help"],
            invalid(Verb::SetWallpaper, &[unknown("help")]),
        ),
        (&["version"], Err(Rejection::Version)),
        (&["closewp", "--version"], Err(Rejection::Version)),
    ];
    for (args, expected) in cases {
        assert_eq!(parse(args), expected, "{args:?}");
    }
}

fn app_with(name: &str, value: &str) -> AppOptions {
    let Ok(Command::App(options)) = parse(&[name, value]) else {
        panic!("{name} {value} did not parse");
    };
    options
}

#[test]
fn volume_follows_command_handler() {
    use VolumeChange::{Add, Set};
    for (text, expected) in [
        ("50", Some(Set(50))),
        ("150", Some(Set(100))),
        ("12.9", Some(Set(12))),
        ("1,000", Some(Set(100))),
        ("1e1", Some(Set(10))),
        ("NaN", Some(Set(0))),
        (" -5", Some(Set(0))),
        ("+10", Some(Add(10))),
        ("-10", Some(Add(-10))),
        ("+500", Some(Add(100))),
        ("+Infinity", Some(Add(100))),
        ("loud", None),
        ("1.2.3", None),
        ("", None),
    ] {
        assert_eq!(
            app_with("--volume", text).volume_change(),
            expected,
            "{text:?}"
        );
    }
    assert_eq!(Set(30).apply(90), 30);
    assert_eq!(Add(10).apply(95), 100);
    assert_eq!(Add(-10).apply(5), 0);
    assert_eq!(Add(-10).apply(50), 40);
}

#[test]
fn other_values_follow_command_handler() {
    for (text, expected) in [
        ("per", Some(Arrangement::Per)),
        ("span", Some(Arrangement::Span)),
        ("duplicate", Some(Arrangement::Duplicate)),
        ("Span", Some(Arrangement::Per)),
        ("grid", Some(Arrangement::Per)),
        ("", None),
    ] {
        assert_eq!(
            app_with("--layout", text).arrangement(),
            expected,
            "{text:?}"
        );
    }
    assert!(app_with("--shutdown", "true").quit_requested());
    assert!(!app_with("--shutdown", "false").quit_requested());

    let target = |file: &str| {
        let options = SetWallpaperOptions {
            file: file.into(),
            monitor: None,
        };
        match options.target() {
            WallpaperTarget::Reload => "reload".to_owned(),
            WallpaperTarget::Random => "random".to_owned(),
            WallpaperTarget::Path(path) => format!("path {path}"),
        }
    };
    assert_eq!(target("ReLoad"), "reload");
    assert_eq!(target("RANDOM"), "random");
    assert_eq!(target("random.mp4"), "path random.mp4");

    let seek = |value: &str| {
        SeekWallpaperOptions {
            value: value.into(),
            monitor: None,
        }
        .seek()
    };
    assert_eq!(seek("42.5"), Some(Seek::Absolute(42.5)));
    assert_eq!(seek("120"), Some(Seek::Absolute(100.0)));
    assert_eq!(seek("+5"), Some(Seek::Relative(5.0)));
    assert_eq!(seek("-250"), Some(Seek::Relative(-100.0)));
    assert_eq!(seek("end"), None);

    let assignment = |text: &str| {
        CustomiseWallpaperOptions {
            property: text.into(),
            monitor: None,
        }
        .assignment()
        .map(|(n, v)| (n.to_owned(), v.to_owned()))
    };
    assert_eq!(assignment("a=1"), Some(("a".into(), "1".into())));
    assert_eq!(assignment("a=b=c"), Some(("a".into(), "b=c".into())));
    assert_eq!(assignment("button"), None);
    assert_eq!(relative_step("++5"), Some(5.0));
    assert_eq!(relative_step("--2.5"), Some(-2.5));
    assert_eq!(relative_step("-5"), None);
    assert_eq!(relative_step("5"), None);

    let show = |show, show_exclusive| {
        ScreenSaverOptions {
            show,
            show_exclusive,
            ..Default::default()
        }
        .show_request()
    };
    assert_eq!(show(None, None), None);
    assert_eq!(show(Some(false), None), Some(false));
    assert_eq!(show(Some(false), Some(true)), Some(true));
    assert_eq!(show(None, Some(false)), Some(false));

    let output = |file: &str| {
        ScreenshotOptions {
            file: file.into(),
            monitor: None,
        }
        .output_path()
    };
    assert_eq!(output(r"C:\a.jpg"), r"C:\a.jpg");
    assert_eq!(output("a.png"), "a.png.jpg");
    assert_eq!(output("a.JPG"), "a.JPG.jpg");
}

#[test]
fn help_lists_every_verb_and_option() {
    let index = Rejection::Help(None).render("Livelycu", "1.0");
    for verb in Verb::ALL {
        assert!(index.contains(&format!("  {} ", verb.name())), "{index}");
        let text = Rejection::Help(Some(verb)).render("Livelycu", "1.0");
        for name in verb.option_names() {
            assert!(text.contains(&format!("  --{name} ")), "{text}");
        }
    }
    assert_eq!(
        Rejection::Version.render("Livelycu", "1.0"),
        "Livelycu 1.0\n"
    );
}

/// The parse result in the form the recording script writes it.
fn record(result: &Result<Command, Rejection>) -> Value {
    let command = match result {
        Ok(command) => command,
        Err(rejection) => {
            let errors: Vec<String> = match rejection {
                Rejection::Version => vec!["VersionRequested".into()],
                Rejection::Help(verb) => vec![match verb {
                    Some(verb) => format!("HelpVerbRequested:{}", verb.name()),
                    None => "HelpVerbRequested".into(),
                }],
                Rejection::Invalid { errors, .. } => errors
                    .iter()
                    .map(|error| match error {
                        ParseError::BadToken(token) => format!("BadFormatToken:{token}"),
                        ParseError::UnknownOption(name) => format!("UnknownOption:{name}"),
                        ParseError::BadFormat(name) => format!("BadFormatConversion:{name}"),
                        ParseError::MissingRequired(name) => {
                            format!("MissingRequiredOption:{name}")
                        }
                        ParseError::Repeated(name) => format!("RepeatedOption:{name}"),
                    })
                    .collect(),
            };
            return json!({ "ok": false, "errors": errors });
        }
    };
    fn record(map: &mut Map<String, Value>, name: &str, value: impl Into<Value>) {
        let value = value.into();
        if !value.is_null() {
            map.insert(name.into(), value);
        }
    }
    let mut map = Map::new();
    map.insert("ok".into(), true.into());
    let m = &mut map;
    let verb = match command {
        Command::App(o) => {
            record(m, "showApp", o.show_app);
            record(m, "showIcons", o.show_icons);
            record(m, "volume", o.volume.clone());
            record(m, "play", o.play);
            record(m, "startup", o.startup);
            record(m, "shutdown", o.shutdown);
            record(m, "restart", o.restart);
            record(m, "layout", o.layout.clone());
            Verb::App
        }
        Command::SetWallpaper(o) => {
            record(m, "file", o.file.clone());
            record(m, "monitor", o.monitor);
            Verb::SetWallpaper
        }
        Command::CustomiseWallpaper(o) => {
            record(m, "property", o.property.clone());
            record(m, "monitor", o.monitor);
            Verb::CustomiseWallpaper
        }
        Command::CloseWallpaper(o) => {
            record(m, "monitor", o.monitor);
            Verb::CloseWallpaper
        }
        Command::ScreenSaver(o) => {
            record(m, "preview", o.preview);
            record(m, "configure", o.configure);
            record(m, "show", o.show);
            record(m, "showExclusive", o.show_exclusive);
            record(m, "fadeIn", o.fade_in);
            Verb::ScreenSaver
        }
        Command::SeekWallpaper(o) => {
            record(m, "value", o.value.clone());
            record(m, "monitor", o.monitor);
            Verb::SeekWallpaper
        }
        Command::Screenshot(o) => {
            record(m, "file", o.file.clone());
            record(m, "monitor", o.monitor);
            Verb::Screenshot
        }
    };
    map.insert("verb".into(), verb.name().into());
    Value::Object(map)
}

/// Every line of the fixture was produced by the real library (see
/// `oracle/regenerate.ps1`). Set `LIVELY_CLI_ORACLE` to check another file.
#[test]
fn matches_commandlineparser_2_9_1() {
    let fixture = match std::env::var_os("LIVELY_CLI_ORACLE") {
        Some(path) => std::fs::read_to_string(path).unwrap(),
        None => include_str!("fixtures/commandline-2.9.1.jsonl").to_owned(),
    };
    let mut checked = 0;
    let mut failures = Vec::new();
    for line in fixture.lines() {
        let case: Value = serde_json::from_str(line).unwrap();
        let args: Vec<String> = serde_json::from_value(case["args"].clone()).unwrap();
        let mut expected = case["result"].clone();
        let text = expected
            .as_object_mut()
            .expect("unrecorded case: run regenerate.ps1")
            .remove("text");
        let result = parse(&args);
        let mut actual = record(&result);
        // `verb --help` is recorded without the verb; its help text names it.
        if expected["errors"] == json!(["HelpRequested"])
            && matches!(result, Err(Rejection::Help(Some(_))))
        {
            actual = expected.clone();
        }
        if actual != expected {
            failures.push(format!(
                "{args:?}\n  library {expected}\n  ours    {actual}"
            ));
        }
        if let (Some(text), Err(rejection)) = (&text, &result) {
            let rendered = rejection.render("x", "y");
            let heading = if *rejection == Rejection::Version {
                1
            } else {
                2
            };
            let body: Vec<&str> = rendered.split('\n').skip(heading).collect();
            if text.as_str().unwrap() != body.join("\n") {
                failures.push(format!(
                    "{args:?} text\n--- library\n{}\n--- ours\n{}",
                    text.as_str().unwrap(),
                    body.join("\n")
                ));
            }
        }
        checked += 1;
    }
    assert!(checked > 100, "only {checked} cases");
    assert!(
        failures.is_empty(),
        "{} of {checked} differ:\n{}",
        failures.len(),
        failures[..failures.len().min(12)].join("\n")
    );
}
