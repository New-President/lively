# Screensaver recovery progress

Scope: only `crates/lively-screensaver`; tests are pure decisions with fake registry lookups. No real app activation, registry write, desktop update, or session lock is performed by tests.

## Runtime contract

Cargo binary `lively-screensaver.exe` is packaged as `Lively.scr`. The native entrypoint has the Windows subsystem and uses the existing user/session-scoped `lively_ipc::default_pipe_name()`, `lively_cli::client::core_running`, and `lively_cli::client::send`; no alternative wire protocol exists.

- `/s`: existing desktop core receives `screensaver --show true`; absent core starts the resolved desktop `Lively.exe` with `screensaver --showExclusive true`.
- `/p <hwnd>` or `/p:<hwnd>`: `screensaver --preview <hwnd>`, only with an existing core.
- `/c`, `/c:<hwnd>` or no argument: `screensaver --configure true`, only with an existing core.
- LockApp foreground guard: no action. Invalid arguments and malformed/zero/negative preview handles: no action.
- Prefer sibling `Lively.exe`, including a replacement package identified by its adjacent `Lively.identity` marker. A standalone stub checks the side-by-side Rust Inno AppId first, then the upstream AppId. For each variant, it reads `Inno Setup: App Path` in HKCU64, HKLM64, HKCU32, HKLM32 order. An explicit upstream package marker restricts fallback to the upstream AppId. Invalid package markers stop selection. Registry paths must be absolute and contain a file named `Lively.exe`.
- Without desktop installation, activate `12030rocksdanister.LivelyWallpaper_97hta09mmv6hy!App` through the Windows COM activation manager only when the core was already running. It never starts a missing packaged core.

## Mapping and parity limits

`src/Lively/Lively.Utility.Screensaver/Program.cs` -> `Mode`, `parse`, `is_lock_process`, `foreground_locked`, `invocation`, `find_install`, `installed_executable`, `execute`; upstream COM activation -> `activate_packaged`.

SCR2-01 through SCR2-07 have implementation and pure policy coverage for guard, argument forms/mapping, exclusive desktop startup decision and exact registry precedence. SCR2-08 remains open pending live MSIX activation. Real foreground LockApp, native installed launch and the Windows screensaver dialog remain unverified. Both Rust package identities use the existing per-user/session IPC endpoint.

Preview parsing fails closed and HWND uses 64 bits. The prior progress entry incorrectly described the extra closing brace in upstream's lookup as a bug. Upstream's actual Inno uninstall key ends in `{E3E43E1B-DEC8-44BF-84A6-243DBA3F2CB1}}_is1`, and the current side-by-side installer uses the same AppId escaping for `{A68C1F48-B5AB-4A8E-82B9-4BF076D186F9}}_is1`. A conventional single-brace key is a compatibility fallback after each canonical key.

SCR2-09 remains open. The stub is native and its existing MSVC build script links the C runtime without the redistributable. The earlier release artifact in `target-lively-cli` measured 1,199,616 bytes before this lookup change. The release profile already uses Thin LTO and strips debuginfo. A few-kilobyte build would require replacing or moving substantial startup/IPC code. The current implementation shares the CLI adapter and IPC transport to preserve the existing core protocol. A clean-machine package verification remains open.

## Verification

2026-12-17 lookup rerun uses `target-lively-cli` and at most two jobs. Package
formatting and `cargo clippy -p lively-screensaver -j 2 --all-targets -- -D warnings`
passed. Clippy finished in 1m 13s with two workspace manifest warnings.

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
