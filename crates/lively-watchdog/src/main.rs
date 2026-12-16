#![windows_subsystem = "windows"]

fn main() {
    let args: Vec<_> = std::env::args().skip(1).collect();
    let Some(options) = lively_watchdog::parse_launch_args(&args) else {
        return;
    };
    let Ok(watchdog) = lively_watchdog::Watchdog::new(options.parent_pid) else {
        return;
    };
    let reader = std::io::BufReader::new(std::io::stdin());
    let listening = if std::env::var_os("LIVELY_WATCHDOG_ACK").is_some_and(|value| value == "1") {
        watchdog.listen_with_ack(reader, std::io::stdout())
    } else {
        watchdog.listen(reader)
    };
    if listening.is_err() {
        return;
    }
    let _ = watchdog.wait_and_cleanup(|| {
        if options.refresh_desktop {
            lively_watchdog::refresh_desktop();
        }
    });
}
