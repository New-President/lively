//! The stub has to start from the Windows folder of a clean machine.
#![cfg(all(windows, target_env = "msvc"))]

#[test]
// PARITY: SCR2-09 (imports), SCR2-06 (an unknown argument does nothing).
fn needs_no_redistributable_and_ignores_unknown_arguments() {
    let path = env!("CARGO_BIN_EXE_lively-screensaver");
    let image = std::fs::read(path).unwrap().to_ascii_lowercase();
    for library in ["vcruntime", "msvcp140"] {
        assert!(
            !image
                .windows(library.len())
                .any(|w| w == library.as_bytes()),
            "imports {library}"
        );
    }
    let status = std::process::Command::new(path).arg("/x").status().unwrap();
    assert!(status.success());
}
