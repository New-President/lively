//! What `Lively.scr` does: start the installed app with the words for the requested mode. A
//! running core receives them from that second start, as it does for any other.
//!
//! Upstream: `src/Lively/Lively.Utility.Screensaver/Program.cs`.
//!
//! No allocation, formatting or panic path is used below: each would link parts of the Rust
//! runtime into a file that should stay at a few kilobytes.
#![cfg_attr(not(test), no_std)]
mod native;
mod text;

pub use native::run;
pub use text::Text;

pub const APP_ID: &str = "{E3E43E1B-DEC8-44BF-84A6-243DBA3F2CB1}";
const RUST_APP_ID: &str = "{A68C1F48-B5AB-4A8E-82B9-4BF076D186F9}";
pub const APP_USER_MODEL_ID: &str = "12030rocksdanister.LivelyWallpaper_97hta09mmv6hy!App";
pub const INSTALL_VALUE: &str = "Inno Setup: App Path";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    Show,
    Configure,
    /// The window handle of the preview area.
    Preview(u64),
    Ignore,
}

/// The arguments after the program name. Windows supplies `/p hwnd` or `/p:hwnd`. An invalid
/// preview does nothing, where upstream's `int.Parse` ends the process with an exception.
pub fn parse(arguments: &[u16]) -> Mode {
    let mut words = arguments
        .split(|unit| *unit == u16::from(b' ') || *unit == u16::from(b'\t'))
        .filter(|word| !word.is_empty());
    let Some(first) = words.next() else {
        return Mode::Configure;
    };
    let mut parts = first.splitn(2, |unit| *unit == u16::from(b':'));
    let option = parts.next().unwrap_or_default();
    let inline = parts.next().filter(|value| !value.is_empty());
    if text::same(option, "/s") {
        Mode::Show
    } else if text::same(option, "/c") {
        Mode::Configure
    } else if text::same(option, "/p") {
        inline
            .or_else(|| words.next())
            .and_then(text::number)
            .filter(|window| *window > 0 && *window <= i64::MAX as u64)
            .map_or(Mode::Ignore, Mode::Preview)
    } else {
        Mode::Ignore
    }
}

/// The app's words for a mode. Only the full-screen mode may start an app that is not running;
/// it then shows nothing but the screensaver.
pub fn words(mode: Mode, running: bool) -> Option<Text> {
    let mut words = Text::default();
    match (mode, running) {
        (Mode::Show, true) => words.push("screensaver --show true"),
        (Mode::Show, false) => words.push("screensaver --showExclusive true"),
        (Mode::Configure, true) => words.push("screensaver --configure true"),
        (Mode::Preview(window), true) => {
            words.push("screensaver --preview ");
            words.push_number(window);
        }
        _ => return None,
    }
    Some(words)
}

/// Whether this executable is the lock screen, where the app cannot show anything.
pub fn is_lock_process(executable: &[u16]) -> bool {
    let name = executable
        .rsplit(|unit| *unit == u16::from(b'\\'))
        .next()
        .unwrap_or_default();
    text::same(name, "LockApp.exe")
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hive {
    CurrentUser,
    LocalMachine,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum View {
    X64,
    X86,
}

pub const INSTALL_LOOKUP_ORDER: [(Hive, View); 4] = [
    (Hive::CurrentUser, View::X64),
    (Hive::LocalMachine, View::X64),
    (Hive::CurrentUser, View::X86),
    (Hive::LocalMachine, View::X86),
];

/// What the package beside the stub is, see `lively_common::identity`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Marker {
    Missing,
    Upstream,
    Invalid,
}

/// `Lively.exe` beside the stub, else the installed one. A copy without a marker looks for the
/// side-by-side installation first and then for upstream's.
pub fn find_app(
    directory: &Text,
    marker: Marker,
    mut read: impl FnMut(Hive, View, &Text) -> Option<Text>,
    is_file: impl Fn(&Text) -> bool,
) -> Option<Text> {
    if marker == Marker::Invalid {
        return None;
    }
    let sibling = directory.join("Lively.exe");
    if is_file(&sibling) {
        return Some(sibling);
    }
    // Inno Setup expands the doubled opening brace of the AppId and keeps both closing ones.
    // The conventional key with one is accepted too.
    let ids = [
        (RUST_APP_ID, "}"),
        (RUST_APP_ID, ""),
        (APP_ID, "}"),
        (APP_ID, ""),
    ];
    let skipped = if marker == Marker::Upstream { 2 } else { 0 };
    for (id, brace) in ids.into_iter().skip(skipped) {
        let mut key = Text::default();
        key.push(r"SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\");
        key.push(id);
        key.push(brace);
        key.push("_is1");
        for (hive, view) in INSTALL_LOOKUP_ORDER {
            if let Some(directory) = read(hive, view, &key)
                && directory.is_absolute()
            {
                let app = directory.join("Lively.exe");
                if is_file(&app) {
                    return Some(app);
                }
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wide(text: &str) -> Vec<u16> {
        text.encode_utf16().collect()
    }
    fn text(from: &str) -> Text {
        let mut text = Text::default();
        text.push(from);
        text
    }

    #[test]
    fn parses_windows_arguments() {
        for (arguments, mode) in [
            ("", Mode::Configure),
            ("  ", Mode::Configure),
            ("/c", Mode::Configure),
            ("/C:123", Mode::Configure),
            (" /c  123", Mode::Configure),
            ("/s", Mode::Show),
            (" /S ", Mode::Show),
            ("/p 123", Mode::Preview(123)),
            ("/P:123", Mode::Preview(123)),
            (" /p:  123 ", Mode::Preview(123)),
            ("/p:4294967296", Mode::Preview(4_294_967_296)),
            ("/x", Mode::Ignore),
            ("/p", Mode::Ignore),
            ("/p:bad", Mode::Ignore),
            ("/p:0", Mode::Ignore),
            ("/p:-1", Mode::Ignore),
            ("/p:99999999999999999999999", Mode::Ignore),
            ("/preview", Mode::Ignore),
            ("/something", Mode::Ignore),
        ] {
            assert_eq!(parse(&wide(arguments)), mode, "{arguments:?}");
        }
    }

    #[test]
    fn words_match_upstream_and_the_command_line_grammar() {
        for (mode, running, expected) in [
            (Mode::Show, true, Some("screensaver --show true")),
            (Mode::Show, false, Some("screensaver --showExclusive true")),
            (Mode::Configure, true, Some("screensaver --configure true")),
            (
                Mode::Preview(1230),
                true,
                Some("screensaver --preview 1230"),
            ),
            (Mode::Configure, false, None),
            (Mode::Preview(1230), false, None),
            (Mode::Ignore, true, None),
            (Mode::Ignore, false, None),
        ] {
            let words = words(mode, running).map(|words| words.to_string());
            assert_eq!(words.as_deref(), expected, "{mode:?} {running}");
            if let Some(words) = words {
                let words: Vec<_> = words.split(' ').map(str::to_owned).collect();
                assert!(lively_cli::parse(&words).is_ok(), "{words:?}");
            }
        }
    }

    #[test]
    fn only_the_lock_screen_stops_the_stub() {
        for name in [r"C:\Windows\SystemApps\LockApp.exe", r"C:\x\LOCKAPP.EXE"] {
            assert!(is_lock_process(&wide(name)));
        }
        for name in [r"C:\LockApp.exe\explorer.exe", r"C:\x\LockAppOther.exe", ""] {
            assert!(!is_lock_process(&wide(name)));
        }
    }

    #[test]
    fn registry_lookup_preserves_precedence() {
        let keys = [
            r"SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\{A68C1F48-B5AB-4A8E-82B9-4BF076D186F9}}_is1",
            r"SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\{A68C1F48-B5AB-4A8E-82B9-4BF076D186F9}_is1",
            r"SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\{E3E43E1B-DEC8-44BF-84A6-243DBA3F2CB1}}_is1",
            r"SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\{E3E43E1B-DEC8-44BF-84A6-243DBA3F2CB1}_is1",
        ];
        let order: Vec<_> = keys
            .into_iter()
            .flat_map(|key| {
                [
                    (Hive::CurrentUser, View::X64, key.to_owned()),
                    (Hive::LocalMachine, View::X64, key.to_owned()),
                    (Hive::CurrentUser, View::X86, key.to_owned()),
                    (Hive::LocalMachine, View::X86, key.to_owned()),
                ]
            })
            .collect();
        for (marker, order) in [
            (Marker::Missing, &order[..]),
            (Marker::Upstream, &order[8..]),
        ] {
            for found in 0..=order.len() {
                let mut calls = Vec::new();
                let app = find_app(
                    &text(r"C:\Windows"),
                    marker,
                    |hive, view, key| {
                        calls.push((hive, view, key.to_string()));
                        (calls.len() == found + 1).then(|| text(r"C:\isolated"))
                    },
                    |path| path.to_string() == r"C:\isolated\Lively.exe",
                );
                assert_eq!(calls, order[..(found + 1).min(order.len())]);
                assert_eq!(
                    app.map(|app| app.to_string()),
                    (found < order.len()).then(|| r"C:\isolated\Lively.exe".to_owned())
                );
            }
        }
    }

    #[test]
    fn lookup_skips_relative_and_stale_paths() {
        let mut calls = 0;
        let app = find_app(
            &text(r"C:\Windows"),
            Marker::Missing,
            |_, _, _| {
                calls += 1;
                Some(text(match calls {
                    1 => "relative",
                    2 => r"C:\stale",
                    _ => r"C:\valid\",
                }))
            },
            |path| path.to_string().contains("valid") || path.to_string().contains("relative"),
        );
        assert_eq!(calls, 3);
        assert_eq!(app.unwrap().to_string(), r"C:\valid\Lively.exe");
    }

    #[test]
    fn the_package_beside_the_stub_comes_first_and_a_wrong_marker_stops_it() {
        let find = |marker| {
            find_app(
                &text(r"C:\package"),
                marker,
                |_, _, _| panic!("looked further"),
                |_| true,
            )
        };
        let sibling = r"C:\package\Lively.exe";
        assert_eq!(find(Marker::Missing).unwrap().to_string(), sibling);
        assert_eq!(find(Marker::Upstream).unwrap().to_string(), sibling);
        assert!(find(Marker::Invalid).is_none());
    }
}
