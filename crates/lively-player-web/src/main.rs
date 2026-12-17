use clap::Parser;
/// Tell the core why the player is dying: as a console message of the error category.
fn report(message: String) {
    use std::io::Write;
    let value = serde_json::json!({"Type":1,"Category":1,"Message":message});
    let mut out = std::io::stdout();
    let _ = writeln!(out, "{value}");
    let _ = out.flush();
}
fn main() {
    let default = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        report(format!("web player panic: {info}"));
        default(info);
    }));
    // Lets the integration test see that hook work; not part of release builds.
    #[cfg(debug_assertions)]
    if std::env::var_os("LIVELY_WEB_TEST_PANIC").is_some() {
        panic!("requested by the test");
    }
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
        report(format!("web player failed: {e:#}"));
        eprintln!("{e:#}");
        std::process::exit(1)
    }
}
