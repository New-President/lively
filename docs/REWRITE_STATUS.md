# Rust rewrite checkpoint

## Checkpoint 2026-12-22 (afternoon) — media sessions, test VM

**720 of 788** active rows are verified (`DESK-06`, Windows 7, is dropped; the owner confirmed this on 2026-12-22). Open: 19 rows that need
a Windows 10 or two-display VM and 49 manual rows.

- `NP-01`, `NP-03` and `SCR-05` passed in Windows Sandbox through the running app
  ([evidence](PARITY_VERIFIED.md)).
- `scripts/vm/` creates the Windows 10 test VM in VMware Workstation without input.
- VLC is no longer packaged by default, as in upstream's releases (`-IncludeVlc` adds it). The
  VLC players are offered, and a saved choice kept, only while a VLC is in `plugins/vlc`.
- In progress: a paired benchmark of upstream 2.2.1.0 and the rewrite inside Windows Sandbox, the
  MSIX package, and Setup without the VC++ redistributable.

## Checkpoint 2026-12-22 — Part 2 Windows 11 Sandbox Batch D-2, Product Fixes & Validation Hardening (6 rows verified)

All six rows of Part 2 Batch D-2 (`START-15`, `TRAY-17`, `UI-56`, `LIB-14`,
`PIC-03`, `LIB-29`) and all strengthened candidate-binary Sandbox checks
(`SET-03`, `PROP-37`, `DESK-24`, `INST-11`, `START-13`) passed live inside
clean Windows 11 Sandbox guests with SHA-256 candidate hash verification.
Windows 7 support (`DESK-06`) was dropped by project decision (Windows 10 1903+
target only). The ledger now has **717 of 788** active rows verified (**1**
dropped: `DESK-06`). The **71** open rows include **0** host-automated, **22**
VM/Sandbox-automated, and **49** manual checks.
See the [automated backlog](AUTOMATED_CHECKS.md) and
[reviewed evidence](PARITY_VERIFIED.md#2026-12-22-part-2-windows-11-sandbox-batch-d-2--strengthened-evidence-start-15-tray-17-ui-56-lib-14-pic-03-lib-29--set-03-prop-37-desk-24-inst-11-start-13-prop-31-ui-60).

- **Validation & release hardening**: Unified `scripts/run-sandbox-tests.ps1`
  and all guest scripts via `scripts/sandbox-common.ps1` (`DONE.marker` +
  `results.json`, fresh output per run, `-RpcToolPath` forwarding, expected row
  ID and candidate SHA-256 hash verification); gated `LIVELY_UPDATE_LOOPBACK_URL`
  behind `test-loopback-updater` / `cfg(test)` and configured
  `.github/workflows/release.yml` for the `New-President/lively` update channel;
  fixed CI runner assumptions in `lively-sysinfo`, `lively-player-media`, and
  `lively-ui`.
- **Product fixes verified (with mutation checks on `DESK-24`, `PROP-37`, `UI-60`)**:
  `DESK-24` (`crates/lively-desktop/src/picture.rs`), `PIC-03`
  (`crates/lively-core/src/viewer.rs`), `LIB-29`
  (`crates/lively-core/src/preview.rs`, `crates/lively-shell`, `crates/lively-ui`),
  `PROP-37` (`crates/lively-ui/src/property_target.rs`, `main.rs`, `ui/main.slint`),
  `PROP-31` (`crates/lively-ui/src/lib.rs`), and `UI-60`
  (`crates/lively-core/src/diagnostic.rs`).
- **Remaining 22 automated VM checks**: All single-display Windows 11
  Sandbox-automatable rows are now verified (`DESK-06` for Windows 7 dropped).
  Outstanding rows require:
  - 2-virtual-display VM (secondary at negative X): `TRAY-06`, `DESK-21`, `DESK-22`, `INP-06`, `SCR-12`, `SCR-13` (6 rows)
  - Windows 10 VM (single/dual display + clean 1903 snapshot): `DESK-02`, `DESK-23`, `DESK-26`, `TASK-11`, `TASK-12`, `INST-13`, `SCR2-09` (7 rows)
  - Windows 10 22H2 MSIX VM: `WEB-26`, `SCR2-08`, `PKG-02`, `PKG-03`, `PKG-05`, `PKG-08` (6 rows)
  - WinRT GSMTC test publisher guest: `NP-01`, `NP-03`, `SCR-05` (3 rows)

## Checkpoint 2026-12-21 — Part 2 Windows 11 Sandbox Batch D-1 (7 rows verified)

All seven rows of Part 2 Batch D-1 passed live inside a clean Windows 11 Sandbox
guest (`scripts/sandbox-verify-part2-d.ps1`, 7/7 passed). The ledger now has
**711 of 789** rows verified. The **78** open rows include **0** host-automated,
**29** VM/Sandbox-automated, and **49** manual checks. See the
[automated backlog](AUTOMATED_CHECKS.md) and
[reviewed evidence](PARITY_VERIFIED.md#2026-12-21-part-2-windows-11-sandbox-batch-d-1-set-42-tray-03-tray-24-set-03-theme-03-set-55--l10n-05).

- Added `crates/lively-core/examples/sandbox_rpc.rs` (gRPC helper for live
  guest settings/wallpaper calls) and `scripts/sandbox-verify-part2-d.ps1`.
- Verified `SET-42`, `TRAY-03`, `TRAY-24`, `SET-03`, `THEME-03`, `SET-55`, and
  `L10N-05` live in Windows Sandbox.

## Checkpoint 2026-12-21 — Part 2 Windows 11 Sandbox Batch C (6 rows verified)

All six rows of Part 2 Batch C passed live inside a clean Windows 11 Sandbox
guest (`scripts/sandbox-verify-part2-c.ps1`, 6/6 passed). The ledger now has
**704 of 789** rows verified. The **85** open rows include **0** host-automated,
**36** VM/Sandbox-automated, and **49** manual checks. See the
[automated backlog](AUTOMATED_CHECKS.md) and
[reviewed evidence](PARITY_VERIFIED.md#2026-12-21-part-2-windows-11-sandbox-batch-c-inst-01-inst-03-inst-11-start-13-first-25--web-13).

- Added `scripts/sandbox-verify-part2-c.ps1` verifying silent per-user/all-users
  install and uninstall (`INST-01`), single-instance mutex blocking on setup and
  uninstall (`INST-03`), silent upgrade waiting for core exit (`INST-11`),
  Windows Restart Manager close and relaunch (`START-13`), upstream 2.2.1.0
  `WallpaperLayout.json` and `AppRules.json` migration (`FIRST-25`), and
  desktop web wallpaper `target=_blank` external browser launch (`WEB-13`).

## Checkpoint 2026-12-21 — Part 2 Windows 11 Sandbox Batch B-2 (6 rows verified)

The remaining six rows of Part 2 Batch B passed live inside a clean Windows 11
Sandbox guest (`scripts/sandbox-verify-part2-b.ps1`). The ledger now has
**698 of 789** rows verified. The **91** open rows include **0** host-automated,
**42** VM/Sandbox-automated, and **49** manual checks. See the
[automated backlog](AUTOMATED_CHECKS.md) and
[reviewed evidence](PARITY_VERIFIED.md#2026-12-21-part-2-windows-11-sandbox-batch-b-2-set-57-desk-24-pause-23-inp-02-inp-03--inp-09).

- Added `use_all_monitors()` and `PCWSTR::null()` fallback in
  `crates/lively-desktop/src/picture.rs` so `DesktopAutoWallpaper` applies even
  when display enumeration returns a synthetic/fallback device ID (such as
  `REMOTEDISPLAY` / `LOCALDISPLAY` under RDP/Windows Sandbox), with unit test
  `picture::tests::synthetic_or_empty_device_ids_fall_back_to_all_monitors` (`DESK-24`).
- Updated `scripts/sandbox-verify-part2-b.ps1` to set `RemoteDesktopPause=1`
  (preventing Sandbox's RDP session from pre-suspending the wallpaper), pass
  `--pause-event true` with synchronous XHR in the web fixture, and support
  `-Only` subset runs.
- Verified `SET-57`, `DESK-24`, `PAUSE-23`, `INP-02`, `INP-03`, and `INP-09`
  live in Windows Sandbox (completing all 16/16 Batch B rows).

## Checkpoint 2026-12-20 — Part 2 Windows 11 Sandbox Batch B (10 rows verified)

Ten more Part 2 VM/Sandbox-automated rows passed live inside a clean Windows 11
Sandbox guest (`scripts/sandbox-verify-part2-b.ps1`). The ledger now has
**692 of 789** rows verified. The **97** open rows include **0** host-automated,
**48** VM/Sandbox-automated, and **49** manual checks. See the
[automated backlog](AUTOMATED_CHECKS.md) and
[reviewed evidence](PARITY_VERIFIED.md#2026-12-20-part-2-windows-11-sandbox-batch-b-start-25-wdog-06-tray-0113-web-25-desk-1017-scr-1718--prop-37).

- Added `is_high_contrast()` in `crates/lively-desktop/src/layer.rs` and
  high-contrast startup warning in `crates/lively-core/src/host.rs` (`DESK-17`).
- Fixed `--trayWidget` sizing and bottom-right work-area positioning in
  `crates/lively-ui/ui/main.slint` and `crates/lively-ui/src/main.rs` (`PROP-37`),
  and stripped UTF-8 BOM when reading `LivelyProperties.json` in
  `crates/lively-player-web/src/host.rs`.
- Verified `START-25`, `WDOG-06`, `TRAY-01`, `TRAY-13`, `WEB-25`, `DESK-10`,
  `DESK-17`, `SCR-17`, `SCR-18`, and `PROP-37` in Windows Sandbox. `DESK-24`,
  `SET-57`, `PAUSE-23`, `INP-02`, `INP-03`, and `INP-09` remain open for
  follow-up investigation.

## Checkpoint 2026-12-20 — Part 2 Windows 11 Sandbox Batch A (14 rows verified)

Fourteen Part 2 VM/Sandbox-automated rows passed live inside a clean Windows 11
Sandbox guest (`scripts/sandbox-verify-part2.ps1`, 14/14 passed). The ledger
now has **682 of 789** rows verified. The **107** open rows include **0**
host-automated, **58** VM/Sandbox-automated, and **49** manual checks. See the
[automated backlog](AUTOMATED_CHECKS.md) and
[reviewed evidence](PARITY_VERIFIED.md#2026-12-20-part-2-windows-11-sandbox-batch-a-start-04111622-run-06-tray-02040508202125-ui-59--disp-21).

- Fixed two real Win32 startup bugs in `crates/lively-core/src/host.rs`:
  `WakeMain` now arms only after winning primary election (preventing a
  spurious `WM_QUIT` from dismissing the `START-04` error MessageBox), and
  `open_log` failures now show `startup::startup_error` and drop worker
  channels cleanly before joining the IPC thread (`START-11`).
- Verified `START-04`, `START-11`, `START-16`, `START-22`, `RUN-06`,
  `TRAY-02`, `TRAY-04`, `TRAY-05`, `TRAY-08`, `TRAY-20`, `TRAY-21`, `TRAY-25`,
  `UI-59`, and `DISP-21` in Windows Sandbox.

## Checkpoint 2026-12-20 — Part 1 host-automated parity complete (UI-03, UI-55, UI-60, UI-67, LIB-27, LIB-45)

The final six Part 1 host-automated rows passed through their normal app entry
points. The ledger now has **668 of 789** rows verified. The **121** open rows
include **0** host-automated, **72** VM/Sandbox-automated, and **49** manual
checks. See the [automated backlog](AUTOMATED_CHECKS.md) and
[reviewed evidence](PARITY_VERIFIED.md#2026-12-20-part-1-host-automated-completion-ui-03-ui-55-ui-60-ui-67-lib-27--lib-45).

- Passed `cargo fmt --check`, strict Clippy (`-D warnings`) on `lively-core` and
  `lively-ui`, all `lively-ui` lib (29/29) and bin (62/62) tests, and
  `lively-core` opt-in diagnostics/preview tests.
- Fixed `PROP-31` `folderDropdown` cache key (`<wallpaper>-<fnv1a64>`) so
  per-display property copies with identical filenames never collide, added
  event-driven `FindFirstChangeNotificationW` + bounded tail reads for `UI-60`,
  scoped COM guard + full preview wiring for `UI-67`, embedded WebView2
  changelog wiring for `UI-55`, and `ui_bounds.json` window persistence for
  `UI-03`.
- Verified `UI-03`, `UI-55`, `UI-60`, `UI-67`, `LIB-27`, and `LIB-45`.

## Checkpoint 2026-12-20 — Updates, Store link, Debug, Audio devices, App picker, Preview lock, Dialogs, Folder dropdown & Gallery/Depth

Thirteen more host-automated `lively-ui` rows passed their acceptance checks.
The ledger now has 662 of 789 rows verified. The 127 open rows include 6
host-automated, 72 VM/Sandbox-automated, and 49 manual checks. See the
[automated backlog](AUTOMATED_CHECKS.md) and
[reviewed evidence](PARITY_VERIFIED.md#2026-12-20-updates-store-link-debug-audio-devices-app-picker-preview-lock-dialogs-folder-dropdown--gallerydepth).

- Passed `cargo fmt --check`, strict Clippy (`-D warnings`) on `lively-ui`,
  and all 223 `lively-ui` unit and integration tests (0 failed).
- Wired `PKG-10` Store product URI (`ms-windows-store://pdp/?productid=9NTM2QC6QWS7`)
  for packaged `"start-update"`, `UI-54` Updates page version suffixes (`(b)` /
  `(Store)`), status text, and download progress indicator, `LIB-38` preview
  capture lock (Cancel, Esc, and window close blocked while pending), `GAL-10`
  error dialog on sign-in failure, and `PROP-31` `temp\folderDropdown\<folder>`
  shell thumbnail caching for non-image folder dropdown items.
- Verified `PKG-10`, `UI-54`, `UI-51`, `UI-48`, `UI-42`, `UI-43`, `LIB-38`,
  `LIB-39`, `UI-68`, `PROP-31`, `GAL-10`, `ML-02`, and `ML-07`.

## Checkpoint 2026-12-20 — Themes, Library tile menu, Show on disk, About, Export & Imports

Sixteen more host-automated `lively-ui` rows passed their acceptance checks.
The ledger now has 649 of 789 rows verified. The 140 open rows include 19
host-automated, 72 VM/Sandbox-automated, and 49 manual checks. See the
[automated backlog](AUTOMATED_CHECKS.md) and
[reviewed evidence](PARITY_VERIFIED.md#2026-12-20-themes-library-tile-menu-show-on-disk-about-export--imports).

- Passed `cargo fmt --check`, strict Clippy (`-D warnings`) on `lively-ui`,
  and all 220 `lively-ui` unit and integration tests (0 failed).
- Disabled `ContextMenuArea` (and its `set` item) on downloading library tiles
  in `ui/library.slint` (`LIB-41`).
- Updated `PickerRequest::Export` in `src/main.rs` to reveal the exported `.zip`
  in Explorer (`/select,<zip>`) after export succeeds (`LIB-53`), and routed
  `open_folder` / `reveal` through `App` (`THEME-12`, `LIB-46`).
- Verified `SET-75`, `THEME-01`, `THEME-09`, `THEME-12`, `THEME-19`, `LIB-12`,
  `LIB-15`, `LIB-17`, `LIB-20`, `LIB-23`, `LIB-30`, `LIB-41`, `LIB-44`,
  `LIB-46`, `LIB-47`, and `LIB-53` via headless Slint UI tests.

## Checkpoint 2026-12-20 — Navigation, Control Panel, Settings persistence & Taskbar modes

Fifteen more host-automated `lively-ui` rows passed their acceptance checks.
The ledger now has 633 of 789 rows verified. The 156 open rows include 35
host-automated, 72 VM/Sandbox-automated, and 49 manual checks. See the
[automated backlog](AUTOMATED_CHECKS.md) and
[reviewed evidence](PARITY_VERIFIED.md#2026-12-20-navigation-control-panel-settings-persistence--taskbar-modes).

- Passed `cargo fmt --check`, strict Clippy (`-D warnings`) on `lively-ui`,
  and all 218 `lively-ui` unit and integration tests (0 failed).
- Added the Control Panel `Customise` button (`control-panel-customise`) and
  Customise `Back` button (`customise-back`) in `ui/main.slint` and `src/main.rs`
  so users can open wallpaper properties directly from Control Panel and return
  to their prior tab (`UI-27`, `UI-29`).
- Added `0.25` disabled opacity on `DisplaySelector` (`ui/screensaver.slint`)
  and `SelectedAudioOutputDisplay` (`ui/settings.slint`) (`UI-34`), and routed
  the Windows screensaver launcher through `App::open_screensaver_settings`
  (`UI-50`).
- Verified `UI-04`, `UI-06`, `UI-07`, `UI-08`, `UI-27`, `UI-29`, `UI-33`,
  `UI-34`, `UI-35`, `UI-40`, `UI-44`, `UI-50`, `UI-57`, `TASK-03`, and `SET-58`
  via headless Slint UI tests against isolated profiles and fake core IPC.

## Checkpoint 2026-12-20 — Screensaver picking, property controls, external links & Share dialog

Eleven more host-automated `lively-ui` rows passed their acceptance checks.
The ledger now has 618 of 789 rows verified. The 171 open rows include 50
host-automated, 72 VM/Sandbox-automated, and 49 manual checks. See the
[automated backlog](AUTOMATED_CHECKS.md) and
[reviewed evidence](PARITY_VERIFIED.md#2026-12-20-screensaver-picking-property-controls-external-links--share-dialog).

- Passed `cargo fmt --check`, strict Clippy (`-D warnings`) on `lively-ui`,
  and all 216 `lively-ui` unit and integration tests (0 failed).
- Fixed screensaver-picking mode (`UI-14`, `UI-28`) in `ui/main.slint`,
  `ui/library.slint`, and `src/window_screensaver.rs` to hide the top bar and
  `…` menu button, disable non-`set` menu items, and suppress normal library
  actions while picking.
- Routed `activate` external URLs through `App::open_url` so headless UI tests
  capture exact target URIs without launching a browser, verifying `PROP-02`,
  `PROP-08`, `PROP-12`, `PROP-13`, `PROP-21`, `UI-58`, `THEME-13`, `L10N-09`,
  and `GAL-21`.

## Checkpoint 2026-12-20 — Display chooser, screensaver & WinAPI picture

Thirteen more rows passed their acceptance checks. The ledger now has 607 of
789 rows verified. The 182 open rows include 61 host-automated, 72
VM/Sandbox-automated, and 49 manual checks. See the
[automated backlog](AUTOMATED_CHECKS.md) and
[reviewed evidence](PARITY_VERIFIED.md#2026-12-20-display-chooser-screensaver--winapi-picture).

- Passed `cargo fmt --check`, strict Clippy (`-D warnings`) on `lively-core`
  and `lively-ui`, the full `cargo test --locked --workspace` suite, the
  opt-in `SCR-09` screensaver test (`no_layout_leaves_black_windows`), all 21
  installer Python tests, and all 35 benchmark Python tests.
- Replaced the Choose display button list in `lively-ui` with the visual
  `DisplaySelector` map, Escape/Cancel handling, and `RememberSelectedScreen`
  active-tile checks (`UI-25`, `LIB-42`, `LIB-43`), plus `UI-38` audio-display
  persistence and `SET-76` legacy `default_acrylic` handling.
- Updated `lively-core` screensaver empty-layout mode to cover the full virtual
  desktop with a single black window (`SCR-09`).
- Fixed `crates/lively-core/src/host.rs` so synchronous `PictureApi`
  (`IDesktopWallpaper`) applies persist `WallpaperLayout.json` and notify
  `desktop.subscribe_wallpaper_changed`.
- Rebuilt release `Lively.exe` and `Lively.UI.exe`, restaged the package and
  installer, and passed all 20 Windows 11 Sandbox (build 28000) guest checks
  with 0 failures and 0 skips (`INST-10`, `SCR-09`, `INP-10`, `SCR-19`,
  `DESK-04`, `DESK-05`, `PIC-01`, `PIC-02`, plus all 12 prior groups).

## Checkpoint 2026-12-20 — Automated parity follow-up

Fifteen rows passed their acceptance checks. The ledger has 594 of 789 rows
verified. The 195 open rows include 66 host-automated, 80 VM/Sandbox-automated,
and 49 manual checks. See the [automated backlog](AUTOMATED_CHECKS.md) and
[reviewed evidence](PARITY_VERIFIED.md#2026-12-20-automated-parity-follow-up).

- An isolated export passed formatting, strict Clippy, and 881 default Rust
  tests. Fourteen opt-in startup, preview, native media and WebView2 tests also
  passed, along with 35 benchmark-harness tests and 21 installer tests.
- Explorer recovery preserves the wallpaper layout while the desktop layer is
  unavailable and restores it after the shell restarts. The Sandbox also
  confirmed that `TaskbarCreated` with the same shell PID leaves the player in
  place.
- The screensaver tab refreshes running wallpaper previews when the display
  list changes. The window test exercised that event without a wallpaper event.
- The final staged release and its installer passed all 12 Windows Sandbox
  groups. Silent install matched 654 payload hashes, and uninstall kept the
  seeded profile. The desktop shortcut followed the selected setup task.
- A separate Sandbox upgraded upstream Lively 2.2.1.0 under the same installer
  identity. Setup removed 52 obsolete files and preserved five seeded profile
  files byte for byte. The upgraded core restored the green fixture, confirmed
  by its screenshot, and uninstall kept the profile. FIRST-25 still needs
  confirmation that the preserved app rule takes effect.

## Checkpoint 2026-12-20 — Windows Sandbox verification

The Sandbox results close nine parity rows. The ledger now has 579 of 789 rows verified, with 210 open — split into 161 automated checks ([AUTOMATED_CHECKS.md](AUTOMATED_CHECKS.md): 78 host-automated, 83 VM/Sandbox-automated) and 49 manual checks ([MANUAL_CHECKS.md](MANUAL_CHECKS.md)). See [reviewed parity evidence](PARITY_VERIFIED.md#2026-12-20-windows-sandbox).

- Fixed startup detection of the packaged native media player. Startup and the player launcher now use the same filename. The Sandbox harness runs Setup first to provision the VC++ runtime and uses a fixture inside the guest library.
- On Windows 11 Sandbox build 28000, nine of ten automated groups passed. The clean install and uninstall verified all 654 payload hashes, shortcuts, startup registration and profile retention. WMF attached to the desktop and captured the fixture. Icon toggling, elevation logging, watchdog cleanup and orderly shutdown also passed.
- DESK-11 remains open. After Explorer restarted, the core reported that the desktop layer window could not be found, and the wallpaper did not reattach. The harness verified watchdog cleanup with a separate running wallpaper after that failure.
- In a disposable Windows 11 Sandbox, the Rust release installer replaced upstream Lively 2.2.1.0 under the same Inno Setup identity. It removed 52 obsolete files, matched all 654 staged file hashes and preserved five settings, layout, rules and wallpaper files byte for byte. The upgraded app restored the picture, and silent uninstall removed the executable and startup entry while preserving the profile. App-rule behavior still requires a separate check.
- The isolated screensaver stub launched successfully and measured 1,203,712 bytes. The size and Windows Screensaver Settings preview portions of SCR2-09 remain open.

## Checkpoint 2026-12-18 — Follow-up to the Gemini batch

The Rust rewrite is on `lively-rs`. The `old-lively` branch preserves upstream C# Lively 2.2.1.0. The parity ledger marks 570 of 789 rows verified. The open rows are grouped in [MANUAL_CHECKS.md](MANUAL_CHECKS.md).

- MiDaS uses ONNX Runtime CPU inference. A DirectML-capable runtime produced depth values outside the upstream reference tolerance during verification.
- Cancelling a WebView2 create now waits for controller and window teardown before the player acknowledges the close. The core pins job members before termination so it can wait for the original processes during a restart.
- The Windows Shell thumbnail test compares the file with the local Shell result. The JSON deadline test bounds the server wait and checks for the global timeout. CI runs the Python checks even after a Rust failure.
- The benchmark starts CPU sampling after counter warm-up, includes the open command in interface timing and attributes the packaged media player to Rust. The isolated UI reports when the library grid is populated. Physical disk attribution and actual wake-ups need separate measurements. The historical paired performance measurements were rejected. See [RESULTS.md](../bench/RESULTS.md).
- The installer uses the WebView2 bootstrapper and one shared copy of VLC. Install, migration and uninstall still require a disposable Windows machine. See [SIZE_REPORT.md](../installer/SIZE_REPORT.md).

## Checkpoint 2026-12-18 17:10

568 of 789 rows are verified. This batch: RPC-21 change events in the core and seven interface
rows, checked on a clean export.

Not committed yet (review and checks pending): web player performance changes, the isolated
benchmark `bench/isolated.py` and `measure.ps1` fixes, installer size work (WebView2
bootstrapper, 154 MiB installer, `installer/SIZE_REPORT.md`), and core performance work
(libVLC default folder, no console window for child processes, telemetry, skipped reload).

Waiting for the user: whether to stop bundling VLC, as upstream 2.2.1.0 does (about 316 MiB
uncompressed); the manual checks; the test-machine install, upgrade and uninstall.

## Checkpoint 2026-12-18 16:45

561 of 789 rows are verified (`PARITY_VERIFIED.md`), including the approved differences
RPC-01, UPD-03, PROP-26, UI-17 and WEB-30. The user moved the performance stage ahead of the
manual checks, which wait until the user can do them.

This batch: core settings and RPC tests (GPT 6.1 Sol), web player, model and installer tests
(GPT 6.1 Sol) and the UI-17 and LIB-56 fix (Sonnet 5.5), checked together on a clean export:
format, strict Clippy, 850 workspace tests, 70 ignored core tests and 16 installer tests.

Running when this was written: Sonnet 5.5 on `lively-ui` (interface rows), GPT 6.1 Sol on
`lively-player-web` (WebView2 cost), Sonnet 5.5 on `bench/` (an isolated rewrite benchmark).
The RPC-21 change events fix in `lively-core` is done and waits for the next checked batch.

Open problems: the Windows Sandbox scripts have not run (Windows Sandbox is not enabled); the
real mpv and libVLC tests need those players installed; 23 rows have a manual step left.

## Checkpoint 2026-12-18 15:30

545 of 789 rows are verified (`PARITY_VERIFIED.md`). Performance is measured only after all
parity work, automated and manual, is done (user decision).

This batch: the interface and web player and installer runs (GPT 6.1 Sol) and a run by
Gemini across core, common, desktop, web player and interface, checked together on a clean
export. The two web player tests listed as flaky passed three suite runs in a row.

Running when this was written: a Sonnet 5.5 agent on `lively-ui` for UI-17 and LIB-56 (update
status 2 means "invalid", not "downloading"). Its files are not in this commit.

Open problems: `docs/MANUAL_CHECKS.md` is still an unreviewed draft; the Windows Sandbox
scripts have not run (Windows Sandbox is not enabled); the real mpv and libVLC tests need those
players installed.

## Checkpoint 2026-12-18 04:30

512 of 789 rows are verified (`PARITY_VERIFIED.md`). Performance is measured only after all
parity work, automated and manual, is done (user decision).

Running when this was written: GPT 6.1 Sol on `lively-ui` (GAL-14, DESK-09, UI, SET, THEME and
RPC rows) and on `lively-player-web`, `installer/` and `scripts/` (two flaky web player tests,
then the first installer build). Their files are not in this commit. Inno Setup 6.7.3 is installed for it.

`docs/MANUAL_CHECKS.md` is a first draft of the manual checks (233 rows, 59 sessions), not
reviewed yet.

Open problems: flaky tests (two web player tests, `web_e2e` once in seven) (see `PARITY_VERIFIED.md`); LIB-22 and LIB-32
(animated WebP needs a WebM encoder); WEB-30 no longer reachable once FIRST-19 follows upstream.

## Checkpoint 2026-12-17 23:40

484 of 789 rows are verified (`PARITY_VERIFIED.md`). Performance was not measured again
since the 14:30 checkpoint.

Next: connect the new shared functions listed as held in `PARITY_VERIFIED.md` (23:40).

Not in this commit: the first run of a model comparison (Sonnet 5.5 medium) in `lively-core`
and `lively-ui`, not reviewed yet.

Open problems: those of 18:40 below, and `real_webview_native_frame_scheduler_semantics`,
which failed once with `Error: []` and passed on repeats, with the old code too.
`pause_stops_frames_and_media` failed once in four full runs (more than 2 frames counted
while paused) and then passed 10 of 10. Both web player tests need a cause.

## Checkpoint 2026-12-17 18:40

420 of 789 rows are verified (`PARITY_VERIFIED.md`). Performance was not measured again
since the 14:30 checkpoint.

Running: a Sonnet 5.5 agent on `lively-ui` (TASK-02, PROP-35, then UI, PROP, LIB and THEME
rows). Its unfinished files are not in this commit. The interrupted web player and
interface runs named under 14:40 below were read and checked; no deliberate break is left.

Next for core, found by the shell and desktop review: TRAY-06, 07, 20, 21, START-25,
DESK-08, 14, 15, 18 to 20, 24, 26, 27, AUD-05, INP-03 (only when the desktop is in front),
INP-10 (the screensaver must register raw input itself).

Open problems: one unexplained "watchdog receipt timed out"; ML-04 against the real model;
WEB-32; the installer was never compiled; rows that need a manual check on a real desktop.

## Checkpoint 2026-12-17 14:30

335 of 789 rows are verified (`PARITY_VERIFIED.md`). Core, desktop, shell, gallery, ML and
interface suites passed for the manager. The whole-app comparison measured 68 % less CPU
and 36 % less memory than upstream (`bench/RESULTS.md`, Whole-App Comparison Details, with its limits). The
50 % interim target is met; the 90 % goal is not.

Running: GPT 6.2 Sol on `lively-ui` (gallery cache folder, depth dialog, LIB rows). Its
files, `Cargo.lock` and the already checked 13:55 interface work are not in this commit;
they follow when that agent is done and checked.

14:40: Codex reached its limit (back at 18:42). The web player agent stopped DURING its
deliberate break checks: read `git diff crates/lively-player-web crates/lively-player-media
crates/lively-common` for a break left in the code before anything is marked or committed.
Treat unfinished desktop and interface runs the same way. The finished depth dialog work is
saved in `target-review/snapshots`.

Open problems: one unexplained "watchdog receipt timed out"; ML-04 against the real model;
WEB-32; a web player test for PLAY-14; the installer was never compiled; interface rows
for UI, LIB, THEME and PROP.

## Checkpoint 2026-12-17 11:50

123 of 789 rows are verified. The whole workspace compiles and all suites pass; see the
last sections of `PARITY_VERIFIED.md`. No agent is running. This section replaces
the agent table below.

Done since the first snapshot: the app has its own data folder and Run value by
default (`crates/lively-common/IDENTITY.md`), input reaches web wallpapers, staged
Create/Edit import, screensaver layout page, translated property texts, gallery
client functions, real libVLC and mpv checks.

Next, by crate:
- core: section "Next" in `crates/lively-core/PROGRESS.md` and `docs/PARITY_EVIDENCE.md`, exit code 87,
  routing for TYPE-09, 11 and 12, relayout on display changes.
- UI: color picker (PROP-29), bug report window, gallery and depth pages.
- gallery: cache folder from the identity (GAL-13). ML: ML-01, 03, 04, 06, 07, 08.
- web player: WEB-32, storage separation with one WebView2 profile per wallpaper.
- installer: compile with Inno Setup, third-party list.
- manager: read the tests for the claimed MPV, VLC, PLAY, DESK and DISP rows; whole-app
  comparison against the 50 % target (needs the user's agreement).

## Current work: Sonnet swarm, from 2026-12-16 23:00

This section replaces the "current" and "active" statements below. The user's rule
is now: Opus only manages, Sonnet 5.5 at high effort writes the code. Codex runs
have ended. Four Sonnet agents were started, each with its own files:

| Agent | Owns | Task |
|---|---|---|
| core | `crates/lively-core` | staged Create/Edit import, open core rows |
| UI | `crates/lively-ui` | application rules, import preview, open pages and rows |
| web and packaging | `crates/lively-player-web`, `bench/`, later `installer/` and `scripts/` | WEB and JS rows, then INST and PKG rows |
| parity | all other crates except those above, `docs/PARITY_EVIDENCE.md` | row-by-row checks against the C# source |

The core and UI agents share `crates/lively-core/PREVIEW_PROTOCOL.md`, which core
writes. Only the manager marks rows in `PARITY.md`. 21 of 789 rows are verified.

**Priorities, changed by the user at 23:07:** feature parity first. The performance
target for now is 50 % less CPU for the whole app, so under about 5.36 % against
the 10.72 % baseline. The original goal of more than 90 % comes later. New code
must still avoid polling, extra processes and work while paused or hidden. The 50 %
target also still needs the whole-app comparison before it counts as met.

**Hosted fork:** `New-President/lively`, branch `rust-rewrite`. The first push was a
work-in-progress snapshot. Raw benchmark results and test logs stay local because
they contain user paths. Only the manager commits and pushes. Later statements that
no fork exists or that everything is uncommitted are out of date.

## Earlier: Codex swarm continuation

The user renewed the full Rust rewrite/parity/testing goal and requested a Codex
agent swarm. Three Codex coding agents resumed disjoint core, UI and sysinfo work;
a later read-only review checks the completed sampler and measurement changes.
This section supersedes historical statements that no coding agents are active.

Completed sampler increment: native WMI retrieves CPU/GPU metadata and native IP
Helper queries implement opt-in default-route selection. Default initialization
retains the legacy network-enumeration shell to preserve its adapter ordering:
one shell launch instead of two; opt-in DefaultRoute uses none. Formatting,
strict all-target Clippy and 17 tests pass. Read-only verification matched all
six legacy names and exercised subscribe/pause/resume/unsubscribe. See
`crates/lively-sysinfo/PROGRESS.md` for exact output and limitations. Startup launch
counts are a structural improvement, not a measured whole-app speedup.

Added `bench/whole_app.py` and `bench/WHOLE_APP.md`: collection observes an
already configured complete core/player tree without controlling either app.
Comparison requires repeated alternating, nonoverlapping matched workloads,
stable binary hashes, usable counters and no concurrent Lively/build processes.
Twelve rejection/collection tests pass without launching benchmark workloads,
including a real timeout/termination/quiet-lock cleanup check for a disposable
helper. Read-only review found no native COM/table ownership blocker; its quiet
lease timeout finding was fixed with per-helper and overall collection deadlines.
No matched replacement benchmark has been collected; the >90% target remains
unproven. The tool explicitly cannot certify feature parity or DWM attribution.

Core staged Create/Edit acceptance and UI application rules/preview integration
are in progress. Their source changes are not acceptance evidence until the
owning agents and cross-crate checks finish. The installed Lively, its data,
startup settings and desktop remain outside all tests.

## Latest continuation, 2026-12-16 late evening

Later saturation diagnosis: a new direct-libVLC reference test passes. Both the
reference and Rust saved/live property paths produce the same residual tint on
the native D3D11 path, with exact sampled RGB agreement. The original neutral-grey
test remains unchanged and failing; no runtime defaults were changed. See
`crates/lively-player-media/saturation-reference-validation.txt` and its PROGRESS.

All previously delegated coding runs stopped at provider limits. This continuation
worked directly; no quota/spend-limit workaround or replacement agent was started.

Media formatting and strict all-target Clippy pass. The interrupted additions now
pass 30 default tests, including eight native WMF cases and the fake mpv harness.
The explicit hardware-decoded libVLC close regression passed 120 closes with zero
failures (401.38 seconds). Six other native VLC/mpv cases pass, but the saved
saturation image check fails; its assertion remains unchanged. Full VLC parity
is still open. See the current media PROGRESS and native-runtime-validation log.

The current core compiles with shell integration. Its default suite passes 20
unit tests and one real-pipe test. Strict all-target Clippy passes after replacing
a manual membership scan and documenting a shared test-only helper's unused case.
Explicit `private_profile` and `web_close` integration tests also pass: startup
and tray effects stay disabled for the private profile; closing one web instance
awaits actual teardown and preserves the other. Logs are in
`crates/lively-core/continuation-{test,clippy,external}-output.txt`.

The paired web session has twelve accepted runs, and the later covered-wallpaper
session is smoke-only. Neither proves the full-app 90% target; see
`bench/RESULTS.md` (Interpretation & Limits of Paired Web Comparison) for contention and DWM attribution limits.
The historical checkpoints below describe earlier binaries and test results.

Updated 2026-12-16. This is an active development checkpoint, not a completed rewrite.
The required full feature parity and greater-than-90% performance improvement have
not been demonstrated. `PARITY.md` remains the acceptance checklist; a unit-tested
utility portion does not complete the corresponding UI or end-to-end behavior.

## Verified in the continuation

- Models/common: formatting, strict Clippy and 47 tests passed. Native Windows TLS
  HTTPS smoke passed; AWS-LC is absent. See `crates/lively-common/PROGRESS.md`.
- Desktop: strict Clippy and 19 tests passed, one native test remains ignored.
  Read-only display/session queries matched Windows. No Explorer attachment test
  or real desktop mutation has been performed.
- Web: the measured stable release passed 8 unit and 3 real WebView2 integration tests, including local
  subresources, storage, property/system/audio delivery, and paused screenshots.
  The paused-capture fix temporarily resumes the controller, captures, then restores
  suspension without changing logical playback events or deferred properties.
- UI: 33 Rust and 3 resource checks passed. Its earlier actual-core smoke passed with a
  temporary profile, private pipe and `--no-desktop`, including settings, displays,
  app rules, persistence and shutdown. All 32 fresh development screenshots and
  owned native file/color cancellation dialogs were checked. New property-copy
  IPC validation is running against a frozen core snapshot; UI parity remains open.
- CLI/watchdog/screensaver: 11/10/4 tests respectively passed. CLI oracle evidence
  consists of 351 saved cases. Watchdog has retained process handles, scoped UI
  cleanup, and `<parentPID> --no-desktop` to suppress only the desktop refresh in
  isolated runs. Default debug binaries are in `target-lively-cli/debug`.
- Root package tooling: a fixture package verified 56 hashes and 47 locale files,
  rejected existing output and missing inputs, and created no output on preflight
  failure. The actual seven-binary debug checkpoint was staged at
  `dist/checkpoint-debug-20261216-165357`; its 56 hashes matched. The UI IPC smoke
  passed again against that packaged core. This contains existing development
  binaries and does not certify that every active source edit is included.
  A newer frozen development package is at
  `dist/checkpoint-debug-20261216-180145`, with all seven executable inputs and
  47 locales. Its packaged core passed the updated property-copy UI smoke. The
  packaged debug web player also passed the two-instance crash/recovery/paused
  screenshot test (19.44 seconds), using bit-identical tested core/helper inputs.
  The isolated launcher also passed an actual fresh-profile/private-pipe run and
  shutdown forwarding against a frozen validated core; its core/launcher exited
  cleanly with no UI or desktop effects.

## Active integration work

Core lifecycle integration remains open, but the corrected real two-instance web
e2e has passed against the stable release player: both displays produced green
screenshots only after live system information and properties arrived; pause,
paused screenshot completion and clean core shutdown passed (10.06 seconds).
The new actual crash fixture exposed a watchdog startup/registration race. The
helper now has an optional tested receipt protocol and the core uses an async
acknowledged actor on its existing runtime. Confirmed-ADD parent-crash cleanup
passed (0.27 seconds). The latest web e2e passed again (8.37 seconds), including
pinned helper/player/browser descendants all exiting after core shutdown.
Core strict Clippy, 14 unit tests and one real-pipe test passed; its two external
integration tests were also explicitly run and passed. This does not validate
real Explorer/desktop recovery or every player crash/backoff/display sequence.

Media native playback has verified first frames, two loops, pause/resume/close,
file/codec errors, all four video/picture scalers and independent image references.
The final default media suite passed 19 tests (3 external-runtime tests ignored by
default), and explicit native mpv plus corrupt-libVLC-input tests passed. One
explicit native test remains failed: libVLC 3.0.21 D3D11VA can crash inside native
stop immediately after loop restart (`0xC0000005`). Software snapshot capture fixes
the green-image defect, but does not cure that native close race. Full libVLC/media
parity is not signed off. No owned test processes remain. Other core features, tray/screensaver
orchestration, imports, thumbnails, native controls, gallery/depth UI and real
desktop recovery remain open as listed in the component reports.

During the timing hold, the UI continuation has added source for event-driven
stdin commands (including the fork's physical `WM RECT` restore), correct running
property-copy selection/reset persistence, and off-thread thumbnail caching.
These additions have since passed 33 UI tests, strict Clippy, actual redirected
stdin dispatch, and owned native file/color cancellation smoke. All 32 fresh
screenshots were reviewed; the previously reported missing General caption was
not reproducible and is not claimed as a product fix. The latest property IPC
smoke also passed against the refreshed frozen core, including stopped-web copy,
edit/reset persistence and original-source protection. Running-player UI copy
switching remains separate from that check.
Core runner, watchdog, playback/input/Explorer and CLI integration validation is
in progress. Create/Edit wallpaper explicitly return Unimplemented
until their staged preview/acceptance workflow is complete; a metadata-only save
is not treated as successful import parity.

## Benchmark state

Hydrogen ran through `antigravity_3` with `gemini-4-hydrogen`; its findings are in
`bench/RESULTS.md` (Historical Performance Measurement Audit). The review describes the pre-fix snapshot. Follow-up work
corrected the timing/context/rendering checks before the controlled run.

`bench/measure.ps1` now pins original process objects, compares creation identities
at endpoints, rejects changed-tree aggregates, uses one persistent GPU query,
records all-engine and 3D GPU metrics separately, preserves private-working-set
compatibility, adds private bytes/peak total working set, records machine CPU and
concurrent compiler/Lively context, and emits actual sampling-boundary markers.
A stable disposable process test passed; an exited-root test correctly yielded
`valid=false`, `treeChanged=true`, and a null CPU aggregate. Transient children
entirely between snapshots remain outside this steady-state observer's scope.

Eight functional smoke cases passed against the fixed player, including native and
10 FPS cadence, matched audio input, Rain, hiding, pause and resume. The 15-run
Window 1 comparison completed with 15 valid measurements (one final browser-tree
change was rejected and replaced by a matching successful run). Build holds are
released. Unverified mirror
output is excluded from the default ranking. New sessions use explicit manifests
and retain the historical invalid/failed smoke artifacts. No smoke measurement is
a performance result. The synthetic-feed comparison measures only the player and
browser tree. Installed upstream Lively keeps running, so comparisons that share
its CPU/GPU load remain provisional rankings. A whole-app claim requires a separate
controlled measurement including the real core, telemetry and helpers.

The complete source selection and medians are in
`bench/results/web-session-20261216-170127-0c84c0f2-recovered.json` and
`bench/RESULTS.md` (Recovered Web-Player Comparison). Median whole-machine
CPU for the player/browser tree was 3.190% separate/native, 2.904% shared/native,
3.164% shared/30 FPS, 1.779% shared/15 FPS, and 1.565% shared/10 FPS. All cases have
three accepted 45-second repetitions. These measurements do not meet the roughly
1.07% whole-app CPU target; even the cheapest measured player-only case exceeds it.
Memory and GPU results are recorded without claiming a whole-app reduction.

`bench/summarize_web.py` accepts only explicit complete non-smoke manifests,
rejects invalid runs, mixed binaries/harnesses and compiler contention, and requires
`--allow-provisional` for concurrent-upstream rankings. Rejection checks and the
recovered 15-run summary passed. A second Hydrogen task reached provider quota
after saving a native mirror implementation and report. Its debug fmt/strict
Clippy and 15 tests passed, including actual destination HWND image updates,
resize, visibility, geometry/DPI discovery and cleanup. The stable measured release
hash remains unchanged; no mirror timing or new-release result is accepted.
See `crates/lively-player-web/README.md` (Native Mirror Correctness & Verification Report). No provider fallback was started.

An empty-core debug observer sample is stored as
`bench/results/core-empty-idle-debug-provisional-20261216-174432.json` with metadata
and teardown evidence. It measured only the owned PID tree, with a busy machine
and installed upstream Lively still active. The recorded 0% CPU over 11.61 seconds
means below process-accounting granularity, not proof of zero CPU or a whole-app
budget. Core private working set was 2.06 MiB; the 2.98 MiB tree included conhost.
This is a labeled provisional idle check; the real wallpaper measurements remain
the relevant target comparison. All owned identities exited afterward.

## Resume order

The tested development snapshot is frozen. Codex core work continues on native
media/picture/mpv orchestration and lifecycle. A separate Codex UI continuation
owns typed/localized settings and language refresh. Neither may mutate the frozen
package or claim the remaining parity/performance goal complete.

1. Keep the completed ranking and its rejected/replacement artifacts intact.
2. Finish post-hold core/watchdog, native media and UI validation. The corrected
   two-instance web e2e and acknowledged helper crash fixture have passed.
3. Continue the open parity rows and integrated lifecycle tests. Do not tick rows
   merely from crate-level reports.
4. Build a consistent release package and measure the real complete process tree
   under matching workloads. Keep optional frame caps separate from defaults.

The working tree is local and uncommitted. Only the upstream Git remote exists;
no hosted fork or PR has been created in this continuation. Installed Lively, its
data, startup settings and desktop wallpaper have not been changed.
