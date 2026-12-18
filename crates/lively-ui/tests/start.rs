//! The program as a person starts it, with nothing else running.

// UI-21: without a running core the window does not start: it says so, with upstream's words,
// and exits with an error, and builds no window first. The test pipe is a pipe nobody serves.
#[cfg(windows)]
#[test]
fn starting_without_a_core_says_so_and_exits() {
    let data = tempfile::tempdir().unwrap();
    let missing = format!(
        r"\\.\pipe\Grpc_LIVELY-RS:test:no-core-at-start-{}",
        std::process::id()
    );
    let started = std::time::Instant::now();
    let output = std::process::Command::new(env!("CARGO_BIN_EXE_lively-ui"))
        .env("LIVELY_UI_TEST_PIPE", &missing)
        .env("LIVELY_DATA_DIR", data.path())
        .stdin(std::process::Stdio::null())
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(1), "exits with an error");
    assert!(started.elapsed() < std::time::Duration::from_secs(15));
    let said = String::from_utf8_lossy(&output.stderr);
    assert!(
        said.contains("Wallpaper core is not running, run Lively.exe first before opening UI."),
        "{said}"
    );
    assert_eq!(
        std::fs::read_dir(data.path()).unwrap().count(),
        0,
        "nothing is written to the profile"
    );
}
