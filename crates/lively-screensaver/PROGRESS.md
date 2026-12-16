# Screensaver recovery progress

Scope: only `crates/lively-screensaver`; tests are pure decisions with fake registry lookups. No real app activation, registry write, desktop update, or session lock is performed by tests.

## Runtime contract

Cargo binary `lively-screensaver.exe` is packaged as `Lively.scr`. The native entrypoint has the Windows subsystem and uses the existing user/session-scoped `lively_ipc::default_pipe_name()`, `lively_cli::client::core_running`, and `lively_cli::client::send`; no alternative wire protocol exists.

- `/s`: existing desktop core receives `screensaver --show true`; absent core starts the resolved desktop `Lively.exe` with `screensaver --showExclusive true`.
- `/p <hwnd>` or `/p:<hwnd>`: `screensaver --preview <hwnd>`, only with an existing core.
- `/c`, `/c:<hwnd>` or no argument: `screensaver --configure true`, only with an existing core.
- LockApp foreground guard: no action. Invalid arguments and malformed/zero/negative preview handles: no action.
- Prefer sibling `Lively.exe` for a portable Rust deployment, otherwise read Inno uninstall `Inno Setup: App Path` in HKCU64, HKLM64, HKCU32, HKLM32 order.
- Without desktop installation, activate `12030rocksdanister.LivelyWallpaper_97hta09mmv6hy!App` through the Windows COM activation manager only when the core was already running. It never starts a missing packaged core.

## Mapping and parity limits

`src/Lively/Lively.Utility.Screensaver/Program.cs` -> `Mode`, `parse`, `is_lock_process`, `foreground_locked`, `invocation`, `find_install`, `installed_executable`, `execute`; upstream COM activation -> `activate_packaged`.

SCR2-01..08 have implementation and pure policy coverage for guard, argument forms/mapping, exclusive desktop startup decision, packaged/no-core refusal and registry precedence. Live MSIX activation, real foreground LockApp, installed registry data, actual desktop process launch, and Windows screensaver dialog remain manual/unverified.

Deliberate fixes: preview parsing fails closed instead of throwing; HWND uses 64 bits rather than upstream Int32; the Inno uninstall key has one closing brace instead of the extra brace in upstream interpolation. Path selection additionally prefers a colocated deployment to avoid launching another installed version.

SCR2-09 remains open: native code removes the .NET runtime dependency, but this implementation links the shared Rust IPC/common code and has not met or claimed the few-kilobyte single-file size target. Native Windows dependency/import and clean-machine checks remain open.

## Verification

Verified on 2026-12-16, all builds use `target-lively-cli` with at most two jobs:

```text
cargo fmt -p lively-cli -p lively-watchdog -p lively-screensaver
exit 0
cargo clippy -p lively-cli -p lively-watchdog -p lively-screensaver --all-targets -- -D warnings
    Finished `dev` profile [unoptimized + debuginfo] target(s) in 28.34s
cargo test -p lively-cli -p lively-watchdog -p lively-screensaver
test tests::lock_guard_and_absent_core_never_invoke_configuration_or_preview ... ok
test tests::parses_windows_arguments ... ok
test tests::commands_match_upstream_and_use_existing_cli_grammar ... ok
test tests::registry_lookup_is_read_only_and_preserves_precedence ... ok
test result: ok. 4 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
cargo build -p lively-cli -p lively-watchdog -p lively-screensaver --bins
    Finished `dev` profile [unoptimized + debuginfo] target(s) in 3.36s
```

Four pure tests passed; zero failures/ignored tests. Four existing workspace manifest warnings concern unused workspace dependencies; no Rust/clippy code warnings. Debug binary exists at `target-lively-cli/debug/lively-screensaver.exe`; release size/runtime import checks remain open.
