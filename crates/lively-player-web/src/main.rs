#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use clap::Parser;
use lively_models::{ConsoleMessageType, LivelyMessageConsole};

/// Tell the core why the player is dying: as a console message of the error category.
fn report(multi: bool, message: String) {
    use std::io::Write;
    let message = LivelyMessageConsole {
        category: ConsoleMessageType::error,
        message: Some(message),
        ..Default::default()
    };
    let mut out = std::io::stdout().lock();
    if multi {
        // The shared host can fail outside any wallpaper request.
        let _ = writeln!(out, "{}", serde_json::json!({"msg": message}));
    } else if serde_json::to_writer(&mut out, &message).is_ok() {
        let _ = writeln!(out);
    }
    let _ = out.flush();
}
fn main() {
    lively_common::platform::system::refuse_foreign_dlls();
    let _ = lively_common::platform::system::set_eco_qos(true);
    let args = match lively_player_web::StartArgs::try_parse() {
        Ok(a) => a,
        Err(e) => {
            let success = matches!(
                e.kind(),
                clap::error::ErrorKind::DisplayHelp | clap::error::ErrorKind::DisplayVersion
            );
            let _ = e.print();
            std::process::exit(if success { 0 } else { 87 })
        }
    };
    let multi = args.multi;
    if let Err(error) = lively_common::platform::orphan::follow_core() {
        report(multi, format!("cannot follow the core: {error}"));
    }
    let default = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        report(multi, format!("Unhandled error: {info}"));
        default(info);
    }));
    // Lets the integration test see that hook work; not part of release builds.
    #[cfg(debug_assertions)]
    if std::env::var_os("LIVELY_WEB_TEST_PANIC").is_some() {
        panic!("requested by the test");
    }
    if !args.multi
        && let Err(e) = args.validate()
    {
        eprintln!("{e:#}");
        std::process::exit(87)
    }
    if !lively_player_web::host::runtime_available() {
        eprintln!("WebView2 not found");
        std::process::exit(2)
    }
    if let Err(e) = lively_player_web::host::run(args) {
        report(multi, format!("web player failed: {e:#}"));
        eprintln!("{e:#}");
        std::process::exit(1)
    }
    lively_common::platform::orphan::finish();
}
