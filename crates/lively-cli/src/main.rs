//! `Livelycu.exe`.

fn main() -> std::process::ExitCode {
    let args = std::env::args_os()
        .skip(1)
        .map(|arg| arg.to_string_lossy().into_owned())
        .collect();
    let code = match lively_ipc::default_pipe_name() {
        Ok(pipe) => {
            lively_cli::client::run(args, &pipe, &mut std::io::stdout(), &mut std::io::stderr())
        }
        Err(error) => {
            eprintln!("Failed to communicate with Core: {error}");
            lively_cli::client::EXIT_IPC
        }
    };
    code.into()
}
