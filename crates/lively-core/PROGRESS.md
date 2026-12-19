# lively-core progress

Older checkpoints and class map are archived below. Consolidated parity rows: `../../docs/PARITY_EVIDENCE.md`.
UI contract for Create/Edit: PREVIEW_PROTOCOL.md.

## Priorities (2026-12-17)

Feature parity first; the CPU target for the whole app is 50 % less than upstream for now.
No polling and no allocation while idle: the diagnostic window, the wallpaper previews and
the temporary web profile exist only after something asks for them.

## Works

- Web, video, GIF, picture, stream and application wallpapers; per, span and duplicate;
  restore; acknowledged close; watchdog; crash restart limit.
- All 37 RPC methods are handled. New since the last checkpoint:
  `commands.show_debugger` (`diagnostic.rs`), `commands.screensaver` (start, stop, preview,
  configure), `desktop.preview_wallpaper` (`viewer.rs`).
- Tray "Report bug" opens the diagnostic window; its grid overlay shows window coverage.
- CLI verbs, app rules and pause rules (lively-desktop), tray/session/taskbar (lively-shell),
  screensaver, updater (an installer is downloaded and run off the main thread).
- First run and update bookkeeping (`initializer.rs`): player fallbacks, migrations, bundles.
- Staged Create/Edit import. Nothing reaches the library before accept and a successful
  capture; every way a session can end removes the staging directory, sends
  `WM LIBRARY_PREVIEW_CLOSED`, then answers the call. 7 ignored tests pass.
- Product identity from `lively_common::identity` (`State::profile`, `State::run_value()`):
  `--data-dir`, then `LIVELY_DATA_DIR`, then the package's folder (`Lively Wallpaper Rust`,
  Run value `LivelyRust`; `Lively Wallpaper` and `Lively` only for a package marked
  `upstream`). `private_profile` is `--no-desktop` or any folder that is not the default.
  The UI child gets `LIVELY_DATA_DIR` only for a private folder; the default is found by
  the UI itself. The upstream-running guard before desktop changes is unchanged.
- Web profile and scale (WEB-20, WEB-21): see `../../docs/PARITY_EVIDENCE.md` for the one deviation.
- Web input goes to `Chrome_WidgetWin_1` under `Chrome_WidgetWin_0`, cached per window
  (`wallpapers.rs`, `input_window`); real-device raw input not exercised.
- `WebBrowser=cef` is kept and gives `wallpaper_popups_in_view`; streams are `online`; a web
  page's category 1 message is logged, not a failure (the host's `failed` flag is).
- A web player that exits with code 2 is "WebView2 not found" (WEB-25, category 8) and is
  not restarted.

## Checked (2026-12-17, second pass)

`cargo fmt`, `cargo clippy -p lively-core -p lively-desktop --all-targets -- -D warnings` and
`cargo test -p lively-core -p lively-desktop` pass (72 core unit tests, 35 desktop). The ignored
tests that start only owned fixtures pass with `--include-ignored --test-threads=1`:
`cli_verbs` 1, `close_completion` 1, `launch` 4, `native_fixtures` 6, `playback` 5, `preview` 7,
`private_profile` 1, `rpc` 1, `screensaver` 6, `screenshot_timeout` 1, `startup` 3, `windows` 2,
`pipes` 1, `web_runtime` 1, `watchdog_crash` 1; with the web player (`LIVELY_WEB_PLAYER`):
`web_close`, `web_e2e`, `web_input`. Cannot run here: `native_media` (needs `LIVELY_MPV`
and `LIVELY_LIBVLC_DIR`).

Defects fixed in this pass: the property folder was created for programs that have no
properties (PLAY-10); libVLC exit code 87 is a player error of category 2 (LVLC-06); the web
screenshot waits 5 s, not 15 (PLAY-08); a changed display list re-resolves the selected
display (DISP-12); `WorkerW:` and `WallpaperPluginFail:` have their upstream categories.
Every row's status and what is missing: `../../docs/PARITY_EVIDENCE.md` (Core section).

## Next (in order)

1. Manual steps on the real desktop (not allowed in tests): splash (FIRST-01), lock/RDP/battery
   (PAUSE-04/06/07), real screensaver input, cursor, lock and topmost (SCR-14/17..19/21), tray
   rows. Each is written in `../../docs/PARITY_EVIDENCE.md` next to its row.
2. Owners elsewhere: the UI deletes library items (LIB-48) and clears `IsUpdatedNotify`
   (FIRST-06); RPC-22 overlay; the pipe name differs from upstream on purpose (RPC-01).
3. Re-run `native_media` where mpv and libVLC exist.
4. WEB-20: pass the per-wallpaper storage separation only when the web player supports it.

## Open

- Parity rows to walk and the exact gaps: `../../docs/PARITY_EVIDENCE.md`.
- WEB-20: one temporary browser profile per engine, upstream has one per wallpaper. Chosen to
  keep one browser process; owner to confirm.
- `--no-desktop` alone, with no folder given, uses the real default Rust profile folder.
  Tests and tools must always pass `--data-dir`.
- Message box titles ("Lively Wallpaper" in `diagnostic.rs`, `initializer.rs`, `updater.rs`)
  do not follow the identity.
- `crates/lively-shell/PROGRESS.md` still mentions the old `RUN_VALUE`; it is another
  crate's file.

## Later optimization (not started, by decision)

Stop web players drawing while opaque windows fully cover their display, using window events
(not a faster poll): send `{"id","visible":false}` and `true` before any part can be seen.
Sound, data delivery, playback state and pause settings unchanged; translucent and cloaked
windows and the taskbar strip do not count as cover; a Settings.json switch, on by default;
test the decision with fake windows.

---

## Older Checkpoints Archive

_Consolidated from `crates/lively-core/PROGRESS_ARCHIVE.md`._

Superseded by PROGRESS.md. Kept for the measurements and past test output.

### Late continuation validation (supersedes older test counts)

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

### Current state (2026-12-16, 19:00)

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

### Older checkpoint

This is a working web-wallpaper checkpoint, not full upstream feature parity. No commits, installed-app changes, Run-key writes or real desktop-layer tests were performed.

### Frozen executable

- Package checkpoint: [Lively.exe](D:/lively-rs/target-lively-core/checkpoint/Lively.exe)
- SHA-256: `B2835A0E380FE646F8913F64C7AC19A1F045FC800985296B957184659B77DCF9`
- Current build: `target-lively-core/debug/Lively.exe`; build with CARGO_TARGET_DIR=D:\lively-rs\target-lively-core and CARGO_BUILD_JOBS=2.
- Older UI smoke copy remains under `target-lively-core/ui-smoke`; UI owner completed its isolated smoke against that copy. It predates the ACK actor. Do not package it instead of checkpoint.
- External test dependencies: stable `target-lively-player-web/release/lively-player-web.exe`, helper `target-lively-cli/debug/lively-watchdog.exe`. Packaged names remain Lively.Player.Web.exe and Lively.Watchdog.exe.

### Implemented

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

### Verification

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

### Provisional idle measurement

[Raw result](D:/lively-rs/bench/results/core-empty-idle-debug-provisional-20261216-174432.json), [metadata](D:/lively-rs/bench/results/core-empty-idle-debug-provisional-20261216-174432.json.meta.json), [teardown audit](D:/lively-rs/bench/results/core-empty-idle-debug-provisional-20261216-174432.json.teardown.json).

Owned PID13848, stable11.612s window, debug EMPTY core without wallpapers; installed upstream remained running, machine busy (~25% system CPU). Observer used explicit RootProcessId, never shared filename selection. Recorded0.0% CPU (short-window resolution, not a universal zero-CPU claim). Core private working set2.06MiB/private bytes2.84MiB; tree private working set2.98MiB including debug conhost (tree private bytes4.28MiB). No GPU/performance comparison or90% claim. Teardown audit found zero remaining owned process identities. Reproduce with scripts/measure_idle.ps1.

### Source map and open parity

See [Upstream Class Map Snapshot](#upstream-class-map-snapshot) below and [consolidated parity evidence](../../docs/PARITY_EVIDENCE.md). The orchestrator owns docs/PARITY.md statuses.

Open work remains substantial: native media/application/picture orchestration; remaining CLI verbs/options; tray and light/dark menus; Windows startup; first-run bundles/migrations/splash/logging/crash windows; full taskbar/settings side effects; screensaver fade/preview/idle/lock; automatic desktop/lock-screen pictures; small diagnostic/debug/preview/capture windows; updater scheduling/channel-install/download UI; accepted-final Create/Edit preview lifecycle. Create/Edit explicitly return Unimplemented rather than metadata-only success.

Remaining lifecycle hardening/coverage: display connect/disconnect native sequence tests, timeout and restart-limit tests, atomic process/job assignment (currently spawn then assign), bounded/coalesced telemetry queues, client cancellation guards, source reconfiguration after audio-device changes, CLI screenshot completion and disconnected-layout preservation audit, raw-input registration reconciliation after timer-induced pause. Corrupt files are currently preserved with startup failure, not backup-and-default recovery. Some failure paths can replace the old same-display wallpaper before a new one finishes. Do not describe these as completed parity.

No new product feature work is needed for this checkpoint. Continue from this validated state when the orchestrator resumes the remaining scope.

---

## Upstream Class Map Snapshot

_Consolidated from `crates/lively-core/CLASS_MAP.md`._

This includes backend classes owned by other crates to make the boundary visible. Partial/open rows are not completed parity. No commits were made.

| Source | Class or interface | Rust counterpart / remaining work |
|---|---|---|
| [App.xaml.cs](../../src/Lively/Lively/App.xaml.cs) | `App` | host::run, message_window, state; partial startup/exit, crash logging and first-run UI open |
| [AppInitializer.cs](../../src/Lively/Lively/AppInitializer.cs) | `AppInitializer` | initializer::seed_player_defaults, State::open; bundles, migration, splash and cleanup open |
| [Commandline/CommandHandler.cs](../../src/Lively/Lively/Commandline/CommandHandler.cs) | `CommandHandler` | commandline::execute with lively-cli grammar; web verbs partial, random/import/startup/icons/screensaver open |
| [Core/Wallpapers/DwmThumbnailPlayer.cs](../../src/Lively/Lively/Core/Wallpapers/DwmThumbnailPlayer.cs) | `DwmThumbnailPlayer` | lively-desktop::thumbnail backend exists; core preview window orchestration OPEN |
| [Core/Wallpapers/ExtPrograms.cs](../../src/Lively/Lively/Core/Wallpapers/ExtPrograms.cs) | `ExtPrograms` | OPEN: application wallpaper launcher/window readiness/controls |
| [Core/Wallpapers/PictureWinAPI.cs](../../src/Lively/Lively/Core/Wallpapers/PictureWinAPI.cs) | `PictureWinApi` | lively-desktop::picture backend exists; core routing/automatic pictures OPEN |
| [Core/Wallpapers/PictureWinAPI.cs](../../src/Lively/Lively/Core/Wallpapers/PictureWinAPI.cs) | `WinWallpaper` | lively-desktop::picture backend exists; core routing/automatic pictures OPEN |
| [Core/Wallpapers/VideoLibVlcPlayer.cs](../../src/Lively/Lively/Core/Wallpapers/VideoLibVlcPlayer.cs) | `VideoLibVlcPlayer` | lively-player-media::launch libVLC process contract exists; core routing OPEN |
| [Core/Wallpapers/VideoMpvPlayer.cs](../../src/Lively/Lively/Core/Wallpapers/VideoMpvPlayer.cs) | `VideoMpvPlayer` | lively-player-media::mpv backend exists; core routing OPEN |
| [Core/Wallpapers/VideoMpvPlayer.cs](../../src/Lively/Lively/Core/Wallpapers/VideoMpvPlayer.cs) | `MpvCommand` | lively-player-media::mpv backend exists; core routing OPEN |
| [Core/Wallpapers/VideoVlcPlayer.cs](../../src/Lively/Lively/Core/Wallpapers/VideoVlcPlayer.cs) | `VideoVlcPlayer` | lively-player-media::launch::vlc_exe_args exists; core routing OPEN |
| [Core/Wallpapers/VideoWmfProcess.cs](../../src/Lively/Lively/Core/Wallpapers/VideoWmfProcess.cs) | `VideoWmfProcess` | lively-player-media::launch WMF process contract exists; core routing OPEN |
| [Core/Wallpapers/WebCefSharpProcess.cs](../../src/Lively/Lively/Core/Wallpapers/WebCefSharpProcess.cs) | `WebCefSharpProcess` | same shared WebView2 backend; CEF-specific implementation intentionally not duplicated |
| [Core/Wallpapers/WebWebView2.cs](../../src/Lively/Lively/Core/Wallpapers/WebWebView2.cs) | `WebWebView2` | player_host::WebHost + wallpapers::Wallpapers; actual browser implementation lively-player-web |
| [Core/Watchdog/IWatchdogService.cs](../../src/Lively/Lively/Core/Watchdog/IWatchdogService.cs) | `IWatchdogService` | watchdog::Watchdog public command facade |
| [Core/Watchdog/WatchdogProcess.cs](../../src/Lively/Lively/Core/Watchdog/WatchdogProcess.cs) | `WatchdogProcess` | watchdog::Watchdog/Worker; acknowledged lazy actor, no helper job, crash fixture passes |
| [Core/WinDesktopCore.cs](../../src/Lively/Lively/Core/WinDesktopCore.cs) | `WinDesktopCore` | wallpapers::Wallpapers, host pending replies, playback/input and layouts; web path only, additional coverage open |
| [Factories/ILivelyPropertyFactory.cs](../../src/Lively/Lively/Factories/ILivelyPropertyFactory.cs) | `ILivelyPropertyFactory` | wallpapers::set property-copy orchestration |
| [Factories/IWallpaperPluginFactory.cs](../../src/Lively/Lively/Factories/IWallpaperPluginFactory.cs) | `IWallpaperPluginFactory` | wallpapers::set; partial web implementation |
| [Factories/IWebView2UserDataFactory.cs](../../src/Lively/Lively/Factories/IWebView2UserDataFactory.cs) | `IWebView2UserDataFactory` | OPEN: core window or helper/factory integration |
| [Factories/LivelyPropertyFactory.cs](../../src/Lively/Lively/Factories/LivelyPropertyFactory.cs) | `LivelyPropertyFactory` | wallpapers::set property-copy path and persist_property; web-tested, other player routing open |
| [Factories/WallpaperPluginFactory.cs](../../src/Lively/Lively/Factories/WallpaperPluginFactory.cs) | `WallpaperPluginFactory` | wallpapers::set; typed shared web player only; media/program/picture routing OPEN |
| [Factories/WallpaperPluginFactory.cs](../../src/Lively/Lively/Factories/WallpaperPluginFactory.cs) | `MsixNotAllowedException` | wallpapers::set; typed shared web player only; media/program/picture routing OPEN |
| [Factories/WallpaperPluginFactory.cs](../../src/Lively/Lively/Factories/WallpaperPluginFactory.cs) | `DepreciatedException` | wallpapers::set; typed shared web player only; media/program/picture routing OPEN |
| [Factories/WallpaperPluginFactory.cs](../../src/Lively/Lively/Factories/WallpaperPluginFactory.cs) | `PluginNotFoundException` | wallpapers::set; typed shared web player only; media/program/picture routing OPEN |
| [Factories/WebView2UserDataFactory.cs](../../src/Lively/Lively/Factories/WebView2UserDataFactory.cs) | `WebView2UserDataFactory` | OPEN: core window or helper/factory integration |
| [Helpers/SystemIdleUtil.cs](../../src/Lively/Lively/Helpers/SystemIdleUtil.cs) | `SystemIdleUtil` | lively-desktop session/playback provide lock/power snapshots; screensaver idle/audio checks OPEN |
| [Helpers/WindowsStartup.cs](../../src/Lively/Lively/Helpers/WindowsStartup.cs) | `WindowsStartup` | OPEN: identity constants only; no Run-key writes performed |
| [RPC/AppUpdateServer.cs](../../src/Lively/Lively/RPC/AppUpdateServer.cs) | `AppUpdateServer` | updater::Updater + host; fork-only repo config and SHA-256 gate, scheduling/channel-install/UI failure flow OPEN |
| [RPC/CommandsServer.cs](../../src/Lively/Lively/RPC/CommandsServer.cs) | `CommandsServer` | rpc::Bridge + host::handle; UI/automation/shutdown implemented, debugger/screensaver OPEN |
| [RPC/DisplayManagerServer.cs](../../src/Lively/Lively/RPC/DisplayManagerServer.cs) | `DisplayManagerServer` | rpc::Bridge, physical/virtual display queries and broadcast subscriptions; sequence coverage incomplete |
| [RPC/UserSettingsServer.cs](../../src/Lively/Lively/RPC/UserSettingsServer.cs) | `UserSettingsServer` | settings_generated + host::handle; preserved hand edits, partial immediate side effects |
| [RPC/WinDesktopCoreServer.cs](../../src/Lively/Lively/RPC/WinDesktopCoreServer.cs) | `WinDesktopCoreServer` | host pending load/screenshot replies and web lifecycle; preview/create/edit explicitly Unimplemented |
| [Services/ResourceService.cs](../../src/Lively/Lively/Services/ResourceService.cs) | `ResourceService` | resources::Resources and convert_resources.py; active table only, original keys retained |
| [Services/RunnerService.cs](../../src/Lively/Lively/Services/RunnerService.cs) | `RunnerService` | runner::Runner; owned UI job/stdin, show/close/restart/rectangle, watchdog PID tracking |
| [Services/ScreensaverService.cs](../../src/Lively/Lively/Services/ScreensaverService.cs) | `ScreensaverService` | OPEN: fade/preview/idle/lock and screensaver lifecycle |
| [Services/Systray.cs](../../src/Lively/Lively/Services/Systray.cs) | `Systray` | OPEN: tray icon/menu/balloons |
| [Services/Systray.cs](../../src/Lively/Lively/Services/Systray.cs) | `TrayMenuItem` | OPEN: tray icon/menu/balloons |
| [Services/TranslucentTBService.cs](../../src/Lively/Lively/Services/TranslucentTBService.cs) | `TranslucentTBService` | OPEN: taskbar theme integration |
| [Services/TranslucentTBService.cs](../../src/Lively/Lively/Services/TranslucentTBService.cs) | `WindowCompositionAttribute` | OPEN: taskbar theme integration |
| [Services/TranslucentTBService.cs](../../src/Lively/Lively/Services/TranslucentTBService.cs) | `AccentState` | OPEN: taskbar theme integration |
| [Services/UserSettingsService.cs](../../src/Lively/Lively/Services/UserSettingsService.cs) | `UserSettingsService` | state::State, settings_generated, resolve_display; persistence/mapping, incomplete OS side effects and migration |
| [Services/WindowService.cs](../../src/Lively/Lively/Services/WindowService.cs) | `WindowService` | message_window handles broadcasts only; diagnostic/debug/preview windows OPEN |
| [Themes/ToolStripRendererDark.cs](../../src/Lively/Lively/Themes/ToolStripRendererDark.cs) | `ToolStripRendererDark` | OPEN: native tray renderer |
| [Themes/ToolStripRendererDark.cs](../../src/Lively/Lively/Themes/ToolStripRendererDark.cs) | `DarkColorTable` | OPEN: native tray renderer |
| [Themes/ToolStripRendererLight.cs](../../src/Lively/Lively/Themes/ToolStripRendererLight.cs) | `ToolStripRendererLight` | OPEN: native tray renderer |
| [Themes/ToolStripRendererLight.cs](../../src/Lively/Lively/Themes/ToolStripRendererLight.cs) | `LightColorTable` | OPEN: native tray renderer |
| [Views/BlankWindow.xaml.cs](../../src/Lively/Lively/Views/BlankWindow.xaml.cs) | `BlankWindow` | OPEN: core window or helper/factory integration |
| [Views/DebugLog.xaml.cs](../../src/Lively/Lively/Views/DebugLog.xaml.cs) | `DebugLog` | OPEN: core window or helper/factory integration |
| [Views/DiagnosticMenu.xaml.cs](../../src/Lively/Lively/Views/DiagnosticMenu.xaml.cs) | `DiagnosticMenu` | OPEN: core window or helper/factory integration |
| [Views/DwmThumbnailWindow.xaml.cs](../../src/Lively/Lively/Views/DwmThumbnailWindow.xaml.cs) | `DwmThumbnailWindow` | OPEN: core window or helper/factory integration |
| [Views/LibraryPreview.xaml.cs](../../src/Lively/Lively/Views/LibraryPreview.xaml.cs) | `LibraryPreview` | OPEN: core window or helper/factory integration |
| [Views/ScreenSaverPreview.xaml.cs](../../src/Lively/Lively/Views/ScreenSaverPreview.xaml.cs) | `ScreenSaverPreview` | OPEN: core window or helper/factory integration |
| [Views/SplashWindow.xaml.cs](../../src/Lively/Lively/Views/SplashWindow.xaml.cs) | `SplashWindow` | OPEN: core window or helper/factory integration |
| [Views/TransparentWindow.xaml.cs](../../src/Lively/Lively/Views/TransparentWindow.xaml.cs) | `TransparentWindow` | Unused upstream window; no runtime behavior to reproduce (see PARITY unused section) |
| [Views/WallpaperPreview.xaml.cs](../../src/Lively/Lively/Views/WallpaperPreview.xaml.cs) | `WallpaperPreview` | OPEN: core window or helper/factory integration |
| [Views/WindowCoverageDebugOverlay.xaml.cs](../../src/Lively/Lively/Views/WindowCoverageDebugOverlay.xaml.cs) | `WindowCoverageDebugOverlay` | OPEN: core window or helper/factory integration |
