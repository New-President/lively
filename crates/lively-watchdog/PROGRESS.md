# Watchdog recovery progress

Scope: only `crates/lively-watchdog`, no installed Lively process/data/registry/desktop changes. Tests create their own hidden child processes and inject an inert refresh callback.

## Parent integration follow-up: optional receipt acknowledgements

The first actual core crash fixture exposed a startup race: flushing `ADD` did not
prove the helper had retained that process before parent exit began cleanup.
`LIVELY_WATCHDOG_ACK=1` now enables a nonbreaking stdout receipt mode. Redirect
stdout and await `READY` before sending commands, then await `OK ADD <pid>`,
`OK RMV <pid>` or `OK CLR` after each command. `ERR <single-line reason>` reports
invalid input or an operation that failed. ADD is acknowledged only after opening
the original process handle, not merely after parsing. Default behavior remains
stdin-only. Library additions are `apply_checked` and `listen_with_ack`.

Parent validation on 2026-12-16 passed fmt, strict all-target Clippy, 2 unit tests
and 8 lifecycle tests (10 total), and rebuilt the actual default debug binary in
`target-lively-cli/debug`. The new test checks READY, applied command receipts,
unopenable PIDs and malformed input. The existing legacy lifetime/scoped cleanup
tests still pass. This helper-level result does not sign off the separate core
crash test until the core uses the receipt protocol.

```text
cargo clippy -p lively-watchdog --all-targets -- -D warnings
    Finished `dev` profile [unoptimized + debuginfo] target(s) in 1.23s
cargo test -p lively-watchdog
test result: ok. 2 passed; 0 failed; 0 ignored
test result: ok. 8 passed; 0 failed; 0 ignored
cargo build -p lively-watchdog --bin lively-watchdog
    Finished `dev` profile [unoptimized + debuginfo] target(s) in 0.40s
```

## Runtime contract

- Cargo binary `lively-watchdog.exe`, packaged as `Lively.Watchdog.exe`.
- Original command is preserved: `Lively.Watchdog.exe <parentPID>`. Isolated runs must use `Lively.Watchdog.exe <parentPID> --no-desktop`; that explicit flag disables only the final desktop refresh, retaining every process-cleanup action.
- Redirect stdin and write newline-delimited `ADD <pid>`, `RMV <pid>`, `CLR`, case insensitive. Invalid lines are independently ignored. No response protocol was added.
- Open parent immediately; retain its handle and block in `WaitForSingleObject(INFINITE)`. One dedicated blocking stdin reader stops at EOF. No timers or periodic polling.
- ADD opens a process handle with terminate/synchronize/query access. Duplicate ADD retains the first handle; RMV/CLR release handles without terminating. Cleanup terminates the retained handles rather than reopening their PIDs.
- Automatic UI cleanup is restricted to direct children of the original core whose image exactly matches `Lively.UI.exe`, `Lively.UI.WinUI.exe`, or either under `plugins/UI` of that core installation. Snapshot/open races additionally check process creation time. The core should ADD UI PIDs explicitly, particularly for packaged layouts outside its executable directory.
- Production cleanup reloads the saved desktop wallpaper through the upstream SystemParametersInfoW call. Automated tests never invoke this function.

## Upstream mapping and remaining checks

`src/Lively/Lively.Utility.Watchdog/Program.cs` maps to `parse`, `Watchdog::{new,apply,listen,wait_and_cleanup}`, and `refresh_desktop` in `src/lib.rs`; `src/main.rs` wires stdin and parent lifetime. `Lively/Core/Watchdog/WatchdogProcess.cs` remains core-owned and uses the protocol above.

- WDOG-03: parser and actual blocking reader tests cover ADD/RMV/CLR, malformed input, duplicates and EOF.
- WDOG-04: own-child integration tests terminate a fake parent and verify tracked child termination, RMV/CLR preservation, unrelated-child preservation, and retained handles after a tracked child has exited.
- WDOG-05: deliberate safety improvement over upstream global process-name killing: direct parent plus exact installation path, or explicit ADD. Unit tests verify the path filter. Integration test copies its own executable to temporary Lively.exe / Lively.UI.exe fixtures and proves matching-installation child cleanup while an identically named same-parent UI in another temporary installation survives.
- WDOG-06: implemented production refresh; manual real-desktop verification remains open and was not run.
- WDOG-01/02: core lifecycle integration belongs to lively-core, outside this crate.

## Verification

Verified on 2026-12-16; commands use `CARGO_TARGET_DIR=D:\lively-rs\target-lively-cli`, `CARGO_BUILD_JOBS=2`:

```text
cargo fmt -p lively-cli -p lively-watchdog -p lively-screensaver
exit 0
cargo clippy -p lively-cli -p lively-watchdog -p lively-screensaver --all-targets -- -D warnings
    Finished `dev` profile [unoptimized + debuginfo] target(s) in 28.34s
cargo test -p lively-cli -p lively-watchdog -p lively-screensaver
test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 6 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.19s
```

After adding the focused named UI fixture test:

```text
cargo test -p lively-watchdog --test lifecycle
test automatic_ui_cleanup_is_scoped_to_original_parent_and_install ... ok
test result: ok. 7 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 1.03s
cargo build -p lively-cli -p lively-watchdog -p lively-screensaver --bins
    Finished `dev` profile [unoptimized + debuginfo] target(s) in 3.36s
```

Final watchdog total: 8 tests passed (one unit and seven integration), no failures/ignored tests. Workspace emits four existing unused-workspace-dependency manifest warnings; Rust/clippy emits no code warnings. A transient build was restarted after adding a Windows feature during an in-progress dependency build; final build and checks above passed. No performance benchmark was run.

## Isolated core integration follow-up

Added `parse_launch_args` / `LaunchOptions` and main wiring for `<parentPID> --no-desktop`, preserving legacy `<parentPID>`. Parser test covers both forms plus invalid flags, ordering and PIDs. Every automated cleanup still uses an inert callback; no desktop refresh was performed.

```text
cargo fmt -p lively-watchdog
exit 0
cargo test -p lively-watchdog
test result: ok. 2 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 7 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 1.23s
cargo clippy -p lively-watchdog --all-targets -- -D warnings
    Finished `dev` profile [unoptimized + debuginfo] target(s) in 6.67s
```

Updated watchdog total: 9 passed (2 unit, 7 integration); combined utility total is 24. Rebuilt `target-lively-cli/debug/lively-watchdog.exe` for isolated core use. Three existing unused-workspace-dependency manifest warnings remain; no code warnings.
