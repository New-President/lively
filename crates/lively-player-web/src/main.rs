use clap::Parser;
fn main() {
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
        eprintln!("{e:#}");
        std::process::exit(1)
    }
}
