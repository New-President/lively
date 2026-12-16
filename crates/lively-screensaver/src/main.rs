#![windows_subsystem = "windows"]

fn main() {
    let args: Vec<_> = std::env::args().skip(1).collect();
    let mode = lively_screensaver::parse(&args);
    if mode == lively_screensaver::Mode::Ignore || lively_screensaver::foreground_locked() {
        return;
    }
    let Ok(pipe) = lively_ipc::default_pipe_name() else {
        return;
    };
    let running = lively_cli::client::core_running(&pipe);
    let executable = std::env::current_exe()
        .ok()
        .and_then(|path| lively_screensaver::desktop_executable(&path));
    let action = lively_screensaver::invocation(mode, false, running, executable);
    if let Err(error) = lively_screensaver::execute(action, &pipe) {
        eprintln!("Lively screensaver: {error}");
    }
}
