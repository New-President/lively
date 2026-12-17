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

## Row audit, 2026-12-17

`CARGO_TARGET_DIR=D:\lively-rs\target-lively-desktop`; 2 unit, 2 binary and 9 lifecycle tests pass.

| Row | Status | Test | Broken | Remaining step |
|---|---|---|---|---|
| WDOG-01 | core | the watchdog side (started with a parent id, ends at once for an unusable parent): `tests/binary.rs::an_unusable_parent_ends_the_watchdog_at_once`. Starting it on the first wallpaper is `lively-core` | | none in this crate |
| WDOG-02 | partly | `tests/binary.rs::added_processes_end_with_the_parent_and_removed_ones_survive` runs the real `lively-watchdog.exe` with a fake parent: ADD (also lower case) is acknowledged, an added process ends with the parent, a removed one survives, the watchdog ends | yes (RMV made a no-op: failed) | the core writes ADD on start and RMV on close: `lively-core` |
| WDOG-06 | partly | `lifecycle::the_desktop_refresh_runs_after_every_tracked_process_has_ended` (the refresh callback runs last, once, with every tracked process already gone); `parent_exit_kills_only_retained_children_and_refreshes_once` | yes (refresh moved first: failed) | `refresh_desktop` itself and `main.rs` passing it are not run by any test, because it reloads the user's wallpaper. Manual: end the core in Task Manager with a video wallpaper running; the desktop picture returns and no last frame stays |

Every run of the binary test passes `--no-desktop`.

## Refresh waits for ended processes, 2026-12-17

`TerminateProcess` is asynchronous, so the refresh could run while a player was still alive (the lifecycle refresh test failed once with `[(true, false)]`). Cleanup now terminates every tracked and UI process first, then waits on their retained SYNCHRONIZE handles with one shared 2 second deadline (processes that could not be terminated are not waited for), and refreshes in every case. Unit test `waiting_for_processes_that_stay_alive_shares_one_deadline` checks the wait is bounded. fmt, clippy `-D warnings`, 3 unit + 2 binary + 9 lifecycle tests pass; the lifecycle binary passed 30 of 30 consecutive runs.
