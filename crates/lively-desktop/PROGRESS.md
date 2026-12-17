# lively-desktop progress

Contract unchanged. Windows 0.62 is obtained through the workspace. No real
desktop attachment, picture mutation or Explorer hook has been executed.

## Upstream source map

| C# source | Rust item |
|---|---|
| Core/Display/DisplayManager.cs | display::enumerate, DisplayManager, fallback_id, same_display, virtual_bounds |
| Views/WindowMsg/WndProcMsgWindow.xaml.cs | DisplayManager::on_message, events::taskbar_created_message |
| Core/WinDesktopCore.cs (layer) | layer::WinDesktopLayer, placement, ExplorerEvents; events::WorkerWatch/WorkerSubscription |
| Views/WindowMsg/RawInputMsgWindow.xaml.cs | input::RawInputRegistration, decode, RawEvent |
| Core/WinDesktopCore.cs (forwarding) | input::InputForwarder, InputContext, allowed, map_position, MoveCoalescer, button_messages |
| Core/Suspend/Playback.cs | playback::evaluate, Snapshot, CommandChanges, ProcessNameCache; monitor::PlaybackMonitor; session module |
| Core/Wallpapers/PictureWinAPI.cs, IDesktopWallpaper.cs | picture::PictureWallpaper (workspace-generated COM interface) |
| DwmThumbnailPlayer.cs, DwmThumbnailWindow, DwmThumbnailWrapper.cs | thumbnail::Thumbnail (registration/update only; destination-window lifecycle remains caller-owned) |
| Helpers/CaptureScreen.cs | capture::screen, capture::window (BGRA capture only; common handles image export) |

## Implemented and tested in pure code

- PAUSE-02/03/04/06/07/08/09/10/11/12/13/15/16/22/23: `playback::evaluate`,
  `CommandChanges`; system rules, algorithm dispatch, focus/fullscreen gating,
  span/duplicate decisions, global/per-display command transitions.
- PAUSE-17/18/19: common's coverage implementation is reused; desktop regression
  checks exact 5% uncovered boundary, both sides, non-default threshold/tile size,
  negative coordinates and maximized shortcut. The native collector is separate.
- PAUSE-09/14/22: opposing foreground and per-display snapshots select distinct
  outcomes, a secondary display can cause a global pause, and only exclusive
  Direct3D pauses in game mode. The coverage cache tracks grid settings so an
  algorithm or threshold change recalculates coverage with stationary windows.
- AUD-01/02/03/04: volume selection, desktop muting and unplugged-selection primary
  fallback for all/grid. Upstream foreground ignores audio selection; preserved.
- APPR-01/02/03: pure case-insensitive, last-match-wins app-name rule evaluator.
  `PlaybackMonitor::set_app_rules` enables native lookup through common, cached
  once per relevant PID (including failed lookups), with a regression proving
  unchanged ticks do not reopen processes. Without that call the core may
  continue to supply `state.app_pause` itself.
- INP-01/03/04/05/07: gating, swapped buttons, combined-button packets, physical
  coordinate mapping, bounded latest-position coalescing. Only the primary
  button is forwarded, as upstream does.
- INP-08/09: the router and frame flush use common's category allowlist.
  Wheel packets emit neither a scroll nor a synthetic movement message.
- DESK-05/07/16/21/22, DISP-15: layer choice/geometry decisions; actual native
  parent/style/z-order changes remain unverified.
- DESK-10: generic hook replacement regression covers repeated WorkerW
  replacements and install-before-unhook ordering. Native rebuild installs a new
  hook if `watch_explorer` was enabled. Actual Explorer behavior unverified.
- DESK-12/13: same-PID suppression and rapid-crash action ordering.
- DISP-11: explicit deferral snapshot forces play while evaluation is deferred;
  core owns scheduling and guard lifetime.

## Implemented native adapters; integration verification open

- `display`: DISP-01/02/03/04, enumeration, interface/fallback IDs, work area,
  primary, virtual bounds, DPI, WM_DISPLAYCHANGE/SETTINGCHANGE/DPICHANGED refresh.
  A monitor-info failure propagates and the previous list survives a failed
  refresh. A failed effective-DPI query explicitly falls back to 96 DPI.
- `layer::WinDesktopLayer`: DESK-01/02/03/04/05/07/10/16/21/22/23.
  `watch_explorer` must be called once to enable destruction notifications;
  core handles the posted message and calls `rebuild` on its message thread.
- `events`: TaskbarCreated identifier and owned, thread-confined destruction hook.
  `ExplorerEvents` returns actions, never claims a rebuild already happened.
- `session`: initial lock query via WTS (Windows 8+ semantics), owned session
  notification registration, remote-connect/disconnect and lock/unlock changes.
- `monitor`: foreground/window rectangle snapshot, nearest-monitor grouping,
  reused common coverage, power, remote state and game notification state. Grid
  work is skipped if rectangles, maximized state, and grid settings are unchanged.
  Only all/grid enumerate visible windows. Foreground uses the native nearest
  monitor and gamemode falls back to normal playback if the shell query fails.
- `input`: INP-02/06/09, scoped raw registration, decoding and forwarding through
  common helpers. Caller supplies cursor display, desktop state and schedules
  one `frame` call per rendered frame. Registration must exist only for active
  input consumers. InputHandle=None and ineligible categories are skipped.
- PIC-01/02: `PictureWallpaper`, explicit COM setter, no player process, no restore
  on close/drop, matching upstream's disabled restore. COM apartment is caller-owned.
- PIC-03: owned DWM registration and updates; caller provides destination window.
- `capture`: screen/window BGRA capture with owned DC/bitmap cleanup; BMP export
  reuses common Thumbnail. JPEG/GIF encoding and thumbnail-window creation open.

## Open parity and differences

No listed pure test establishes end-to-end parity. In particular, the following
rows need implementation or core/UI/player wiring and integration tests:

- DESK-08/09/11/13(error UI and player close)/14/15/17/18/19/20/24/25/26/27.
  DESK-06 is explicitly out of scope. Classic WorkerW destruction currently
  attempts to reattach windows, rather than immediately returning all IDs for
  player restart. Startup retry after 500ms is not implemented in this crate.
- DISP-05 (process DPI manifest/setup), DISP-06/07/08/09/10/12/13/14/16/17/18/19/20/21
  require core/player/UI behavior. Display enumeration selects the first attached,
  non-mirroring child device. Hotplug, actual mixed DPI and live native errors
  remain unverified.
- PAUSE-01 timer ownership, PAUSE-05 startup lock verification, PAUSE-20/21 common
  predicate verification and live pause/resume.
- APPR-02 live per-app pause integration; APPR-03 JSON round trip and APPR-04 are
  provided by models/common and not independently verified here.
- AUD-05 duplicate-primary audio enforcement belongs to core; AUD-06 belongs to
  sysinfo. AUD-04 foreground selection differs from the prose parity row because
  upstream foreground evaluation always sets one global volume.
- INP-08 registration lifetime needs caller wiring. INP-10 always-on registration
  intentionally differs: the task explicitly requires registration only while
  an input consumer is active; a screensaver is another possible consumer.
- The 0.02% total CPU budget is unverified. Read-only example timing is provisional
  on this busy machine and is not an accepted benchmark result.

## Supervised tests

`tests::supervised_create_real_workerw` is ignored. It sends Progman 0x052C and
asserts discovery. It does not reparent any wallpaper or set a picture. Explorer
owns any WorkerW it creates, so this test cannot promise restoration of its prior
window tree after success or panic; run only in a disposable desktop session with
Lively closed. It is not a safe test to run on the user's active Lively desktop.

No attach/detach, picture mutation, or real hook test is provided with a claimed
panic-safe rollback. These remain open rather than disguising no-op tests as
coverage. Owned thumbnail, capture, hook and WTS handles have Drop cleanup, but
this does not constitute proof of full desktop-state rollback.

## Validation

All commands use CARGO_TARGET_DIR=D:\lively-rs\target-lively-desktop.

2026-12-17 rerun after the coverage, display and input changes. Package
formatting and `cargo clippy -p lively-desktop -j 2 --all-targets -- -D warnings`
passed. Clippy finished in 3.02s with two workspace manifest warnings.
`cargo test -p lively-desktop -j 2` passed with 28 tests and one supervised
WorkerW test ignored. Exact result:

```text
test result: ok. 28 passed; 0 failed; 1 ignored; 0 measured; 0 filtered out; finished in 0.18s
```

New and expanded coverage includes `tests::fullscreen_focus_table`,
`tests::all_display_pause_follows_the_affected_secondary`,
`monitor::tests::grid_settings_and_algorithm_choose_the_coverage_check`,
`monitor::tests::game_notification_state_requires_exclusive_d3d`,
`tests::only_the_primary_button_is_forwarded`,
`input::tests::movement_routes_to_eligible_surfaces_and_wheel_queues_nothing`,
and `display::device_tests::refresh_keeps_enumeration_order_and_previous_displays_on_query_error`.

Earlier verification:

- `cargo fmt -p lively-desktop`: passed.
- `cargo check -p lively-desktop`: passed standalone (3m 13s initial build).
- `cargo check -p lively-desktop --all-targets`: passed (4.47s).
- `cargo test -p lively-desktop`: passed; exact tail:

```text
test result: ok. 19 passed; 0 failed; 1 ignored; 0 measured; 0 filtered out; finished in 0.20s
   Doc-tests lively_desktop
running 0 tests
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
```

- `cargo clippy -p lively-desktop --all-targets --no-deps -- -D warnings`:
  passed, `Finished dev profile [unoptimized + debuginfo] target(s) in 6.87s`.
  The orchestrator requested --no-deps while sibling crates were being edited.
  The fixed shared contract's large enum is allowed at its module declaration;
  contract.rs itself is untouched. Workspace manifest unused-dependency warnings
  remain outside this crate.
- Final standard `cargo clippy -p lively-desktop --all-targets -- -D warnings`
  also passed after sibling fixes: `Finished dev profile [unoptimized + debuginfo]
  target(s) in 7.35s` (final run).
- `cargo run -p lively-desktop --example playback_readonly -- 5`: passed.
  Both monitors are 1920x1080, at (1920,0) and (0,0); the latter is primary.
  Work areas are 1920x1032 and both effective DPIs are 96. These bounds, work
  areas and primary flags match System.Windows.Forms.Screen on the same machine.
  One visible eligible window; remote=false, battery=false, saver=false,
  locked=false. Windows SystemInformation reports Online/RemoteSession=False,
  and `query session` reports the console session Active.
  Only initial changed commands were printed during the stationary run.
  Exact timing line:

```text
PROVISIONAL (busy machine): own CPU time 0.000000s across 5.028s wall time; no performance-budget claim
```

The zero CPU-time delta is below GetProcessTimes accounting granularity for this
short run; it does not establish zero CPU usage or the requested CPU budget.
