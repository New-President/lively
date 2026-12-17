# lively-core: older checkpoints (archive)

Superseded by PROGRESS.md. Kept for the measurements and past test output.

## Late continuation validation (supersedes older test counts)

Parent ran the current source directly after delegated runs stopped. Default
`cargo test -p lively-core` passes 20 unit tests and one pipe integration; external
tests stay ignored by default. Strict all-target Clippy passes after a semantics-
preserving `contains` simplification and a local dead-code annotation for a
shared crash-injection test helper unused by other integration binaries.

Explicit `private_profile` passed (1.25s): first-run/startup/tray requests in an
isolated profile leave real startup and tray state unchanged. Explicit `web_close`
passed (2.76s) with `target-web-perf/release/lively-player-web.exe`: closing one
instance waits for its acknowledgement, keeps the other alive, and closes the
host after the final instance. No installed wallpaper/data was changed.
Exact outputs: `continuation-test-output.txt`, `continuation-clippy-output.txt`,
`continuation-external-output.txt`. This is not a full parity sign-off.

## Current state (2026-12-16, 19:00)

Read this first. The sections below "Older checkpoint" describe the earlier web-only build.

Done and verified: native orchestration (video, GIF, picture, stream, application: job and watchdog tracking per instance, per/span/duplicate, pause, volume, screenshot, crash recovery with a limit of 3 restarts), truthful CloseWallpaper (also by category), restore of the saved layout.

Evidence (`cargo fmt --check`, clippy `-D warnings`, `cargo test -p lively-core`: 15 unit + 1 pipe test pass). Ignored tests, all passing; build `--examples` first:

| Test | Needs | Covers |
|---|---|---|
| `close_completion` | watchdog | late, missing and failed web acknowledgement (fake host) |
| `native_fixtures` (5, passed 5 runs in a row) | watchdog | application lifecycle and restart limit, player crash/hang on close, crash loop, load failure, duplicate mute/pause/restore, span, per display |
| `native_media` | `LIVELY_MPV`, `LIVELY_LIBVLC_DIR`, built media player | real WMF and mpv picture/video, mpv crash recovery, libVLC |
| `web_e2e` | `LIVELY_WEB_PLAYER=target-web-perf/release` | two real instances, host crash recovery |
| `watchdog_crash` | `--example watchdog_fixture` | helper cleans up after the core dies |

Observed: libVLC 3.0.21 did crash during close after a loop restart (exit 0xC0000005); the close reported it and the process was gone. libVLC also writes PNG data into a `.jpg` screenshot name (media player crate, not changed here).

Next, in order:
1. Run `tests/web_close.rs` (real acknowledgements; written, not yet built).
2. Wire `lively-shell` following its PROGRESS.md (`RUN_VALUE` stays "LivelyRust"; nothing registered, no tray, taskbar untouched with `--no-desktop` or a private profile).
3. Remaining CLI verbs, Create/Edit wallpaper, screensaver.

## Older checkpoint

This is a working web-wallpaper checkpoint, not full upstream feature parity. No commits, installed-app changes, Run-key writes or real desktop-layer tests were performed.

## Frozen executable

- Package checkpoint: [Lively.exe](D:/lively-rs/target-lively-core/checkpoint/Lively.exe)
- SHA-256: `B2835A0E380FE646F8913F64C7AC19A1F045FC800985296B957184659B77DCF9`
- Current build: `target-lively-core/debug/Lively.exe`; build with CARGO_TARGET_DIR=D:\lively-rs\target-lively-core and CARGO_BUILD_JOBS=2.
- Older UI smoke copy remains under `target-lively-core/ui-smoke`; UI owner completed its isolated smoke against that copy. It predates the ACK actor. Do not package it instead of checkpoint.
- External test dependencies: stable `target-lively-player-web/release/lively-player-web.exe`, helper `target-lively-cli/debug/lively-watchdog.exe`. Packaged names remain Lively.Player.Web.exe and Lively.Watchdog.exe.

## Implemented

- Plain main-thread Win32 message loop; one current-thread Tokio IPC background thread owns all five typed services, shared web-host actor and acknowledged watchdog actor.
- Fork pipe/window identity, single-instance argument forwarding, explicit data-directory/env override, upstream-running guard before desktop mutation. All tests use --no-desktop/temp roots/unique pipes.
- Settings/rules/layout storage through common atomic JSON; unknown fields retained; real-pipe test preserves hand-edited IsWorkerWParent and future JSON. Selected displays normalize to current/primary; partial language/volume/theme effects.
- 47 RESX languages converted by checked-in script with original keys; one active table parsed, Windows UI locale/neutral fallback.
- Embedded mpv default properties/localization seed only resolved profile/Mpv; ticks preserved; existing defaults retained outside first-run/update.
- Shared web process with typed StartArgs, per-instance envelopes, explicit metadata FPS/browser flags off by default, per/span/duplicate targeting, property copies/persistence, normal-window no-desktop layer, native-layer adapter, load and screenshot completion replies, load deadlines, bounded crash backoff/recreation, job cleanup.
- One hardware/audio/track source; demand only from loaded, unpaused requesting wallpapers. Optional hand-edit-only booleans HardwarePreferActiveGpu and HardwarePreferDefaultRoute default false/upstream behavior.
- Lazy watchdog with READY/OK receipts and bounded5s I/O; no helper job; parent-crash cleanup survives core. Same IPC runtime, no extra core reader thread; normal acknowledged CLR/stdin close/detach; limited helper restart/replay.
- UI runner owns job/PID/stdin, show/close/restart/save rectangle, exact UI commands and WM RECT. Explicit resolved LIVELY_DATA_DIR plus custom UI pipe environment.
- CLI library used for parsing; web app/volume/play/layout/shutdown/set/reload/close/seek-reset/property/screenshot portions connected.
- Playback timer only while wallpapers exist, WTS session updates, app-rule cache, scoped raw-input registration/posted coalescing, Explorer watch/rebuild and basic display reconciliation.
- Updater disabled without fork repository build configuration; common HTTP, architecture selection, published SHA-256 required before launching, local mock transport/installer tests. Remaining updater lifecycle is open.

## Verification

```text
cargo fmt -p lively-core
exit 0

cargo clippy -p lively-core --all-targets -- -D warnings
Finished dev profile [unoptimized + debuginfo] target(s) in 1.23s

cargo test -p lively-core
14 unit passed; 0 failed
1 real-pipe integration passed; 0 failed
2 external integrations ignored by default

cargo build -p lively-core --example watchdog_fixture
Finished dev profile [unoptimized + debuginfo] target(s) in 20.69s

cargo test -p lively-core --test watchdog_crash -- --ignored --nocapture
1 passed; 0 failed; finished in 0.27s

LIVELY_WEB_PLAYER=<stable release player>
cargo test -p lively-core --test web_e2e -- --ignored --nocapture
1 passed; 0 failed; finished in 14.15s
```

17 unique tests executed successfully counting the two external integrations. Workspace manifest still emits unused-dependency warnings outside this crate; strict code clippy exits0.

The final real web test verifies two virtual displays receive actual machine information and property values (PNG pixels), forced shared-host crash/recreation, persisted property restoration, resumed information delivery, pause/capture completion, and pinned descendant exit after shutdown. Intermediate observer handles are released without killing the healthy helper. The watchdog fixture has no job or self-exit trigger: it waits for confirmed ADD before publishing readiness, then parent termination must cause the real helper to kill the parked child. No arbitrary readiness sleeps.

## Provisional idle measurement

[Raw result](D:/lively-rs/bench/results/core-empty-idle-debug-provisional-20261216-174432.json), [metadata](D:/lively-rs/bench/results/core-empty-idle-debug-provisional-20261216-174432.json.meta.json), [teardown audit](D:/lively-rs/bench/results/core-empty-idle-debug-provisional-20261216-174432.json.teardown.json).

Owned PID13848, stable11.612s window, debug EMPTY core without wallpapers; installed upstream remained running, machine busy (~25% system CPU). Observer used explicit RootProcessId, never shared filename selection. Recorded0.0% CPU (short-window resolution, not a universal zero-CPU claim). Core private working set2.06MiB/private bytes2.84MiB; tree private working set2.98MiB including debug conhost (tree private bytes4.28MiB). No GPU/performance comparison or90% claim. Teardown audit found zero remaining owned process identities. Reproduce with scripts/measure_idle.ps1.

## Source map and open parity

[Every assigned source class/interface and counterpart](D:/lively-rs/crates/lively-core/CLASS_MAP.md). [Test evidence and all core-assigned open IDs](D:/lively-rs/crates/lively-core/COVERAGE.md). The orchestrator owns docs/PARITY.md statuses.

Open work remains substantial: native media/application/picture orchestration; remaining CLI verbs/options; tray and light/dark menus; Windows startup; first-run bundles/migrations/splash/logging/crash windows; full taskbar/settings side effects; screensaver fade/preview/idle/lock; automatic desktop/lock-screen pictures; small diagnostic/debug/preview/capture windows; updater scheduling/channel-install/download UI; accepted-final Create/Edit preview lifecycle. Create/Edit explicitly return Unimplemented rather than metadata-only success.

Remaining lifecycle hardening/coverage: display connect/disconnect native sequence tests, timeout and restart-limit tests, atomic process/job assignment (currently spawn then assign), bounded/coalesced telemetry queues, client cancellation guards, source reconfiguration after audio-device changes, CLI screenshot completion and disconnected-layout preservation audit, raw-input registration reconciliation after timer-induced pause. Corrupt files are currently preserved with startup failure, not backup-and-default recovery. Some failure paths can replace the old same-display wallpaper before a new one finishes. Do not describe these as completed parity.

No new product feature work is needed for this checkpoint. Continue from this validated state when the orchestrator resumes the remaining scope.

