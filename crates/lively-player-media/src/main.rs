//! `Lively.Player.Media.exe --player wmf|vlc <upstream player arguments>`.
#![cfg_attr(windows, windows_subsystem = "windows")]

#[cfg(windows)]
fn main() {
    use lively_common::platform::orphan;
    use lively_models::ConsoleMessageType;
    use lively_player_media::{args, ipc, launch, native, vlc, wmf};

    lively_common::platform::system::refuse_foreign_dlls();
    let _ = lively_common::platform::system::set_eco_qos(true);
    ipc::report_panics();
    if let Err(error) = orphan::follow_core() {
        ipc::send_to_parent(&ipc::console(
            ConsoleMessageType::error,
            format!("cannot follow the core: {error}"),
        ));
    }

    let arguments = std::env::args_os()
        .skip(1)
        .map(|a| a.to_string_lossy().into_owned());
    let code = match args::parse(arguments) {
        Ok(args::Player::Native(options)) => native::run(options),
        Ok(args::Player::Wmf(options)) => wmf::run(options),
        Ok(args::Player::Vlc(options)) => vlc::run(options),
        Err(error) => {
            ipc::send_to_parent(&ipc::console(
                ConsoleMessageType::error,
                format!("Error parsing cmdline args: {error}"),
            ));
            launch::EXIT_INVALID_ARGUMENTS
        }
    };
    orphan::finish();
    std::process::exit(code);
}

#[cfg(not(windows))]
fn main() {
    eprintln!("Lively.Player.Media runs on Windows only.");
    std::process::exit(1);
}
