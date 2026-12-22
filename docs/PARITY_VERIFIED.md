# Reviewed parity evidence

## 2026-12-22 System media sessions in Windows Sandbox (NP-01, NP-03, SCR-05)

`scripts/sandbox-verify-gsmtc.ps1` passed 3 of 3 against the staged release binaries, with their
SHA-256 hashes checked. A test program publishes real media sessions; only the app is observed.

| Row | Production entry point | Proving assertion |
|---|---|---|
| NP-01 | `now_playing::source` through `telemetry.rs` and the web player's `livelyCurrentTrack` | A running web wallpaper with `--system-nowplaying` received two tracks with their own title, artist and artwork. The page decoded each picture and reported its colour (`220,20,60`, then `65,105,225`). |
| NP-03 | The same path | After the only session closed, the last call the wallpaper received was a `null` track. |
| SCR-05 | `screensaver.rs` (`activity`, idle timer) | With a one-minute delay the screensaver window stayed away for 173 s of idle time while a session played. It appeared 19.9 s after the session closed, with no input in between. |

## 2026-12-22 Part 2 Windows 11 Sandbox Batch D-2 & Strengthened Evidence (START-15, TRAY-17, UI-56, LIB-14, PIC-03, LIB-29 + SET-03, PROP-37, DESK-24, INST-11, START-13, PROP-31, UI-60)

All six rows of Part 2 Batch D-2 (`START-15`, `TRAY-17`, `UI-56`, `LIB-14`,
`PIC-03`, `LIB-29`) and all strengthened guest/host checks passed against the
candidate release binaries and candidate-built installer with SHA-256 hash
validation (`scripts/run-sandbox-tests.ps1`, `scripts/sandbox-common.ps1`,
`scripts/sandbox-verify-part2-d2.ps1`, `scripts/sandbox-verify-part2-b.ps1`,
`scripts/sandbox-verify-part2-c.ps1`, `scripts/sandbox-verify-part2-d.ps1`).

### Newly verified rows (6 rows — ledger now 717 / 788 active, 1 dropped)

- **Scope decision (`DESK-06` dropped):** Windows 7 support (`DESK-06`) was
  explicitly dropped by project decision because the Rust `windows-msvc` target
  and Inno Setup installer (`MinVersion=10.0.18362`) target Windows 10 1903+
  only. Active ledger scope is **788** rows (**717** verified, **71** open:
  **22** automated VM + **49** manual; **1** dropped).

| Row | Production entry point | Proving assertion |
|---|---|---|
| START-15 | `crates/lively-core/src/host.rs` (`show_wallpaper_error` / tray balloon) + `crates/lively-shell/src/native/icon.rs` (`Shell_NotifyIconW` `NIF_INFO`, `uTimeout=4000ms`) | Verified in Windows Sandbox (`sandbox-verify-part2-d2.ps1`): release `Lively.exe` ignored `LIVELY_UPDATE_LOOPBACK_URL` (gated to test builds); applying a missing wallpaper source fired the `Shell_NotifyIconW` `"Error"` balloon (`requested_timeout_ms=4000`; actual display duration is Windows-controlled) when UI was closed (`0 -> 1`) and suppressed it while UI was open (`1 -> 1`). |
| TRAY-17 | `crates/lively-core/src/updater.rs` (`check_update`) + `crates/lively-shell/src/tray.rs` + `crates/lively-ui/src/main.rs` (`--appUpdate true`) | Verified in Windows Sandbox (`sandbox-verify-part2-d2.ps1`) with `test-loopback-updater` build: loopback release feed returned `status=1` `v9.9.9.0`, tray item `'Update available!'` was enabled, and clicking it opened the Updates page (`--appUpdate true`) with UIA content verified. Release `Lively.exe` compiles with `New-President/lively` update repository and ignores `LIVELY_UPDATE_LOOPBACK_URL`. |
| UI-56 | `crates/lively-ui/src/changelog_webview.rs` (`runtime_available`) + `crates/lively-ui/ui/main.slint` (`changelog-webview-missing`) | Verified in Windows Sandbox without WebView2 Runtime (`sandbox-verify-part2-d2.ps1`): no `Chrome_WidgetWin_0` child window created; UIA verified `'Microsoft WebView2 is required to view this content'` and the `'Install'` button. |
| LIB-14 | `crates/lively-ui/src/shell.rs` (`is_elevated`) + `crates/lively-ui/ui/main.slint` (`running-as-admin` / `pick-wallpaper`) | Verified in Windows Sandbox elevated as administrator (`sandbox-verify-part2-d2.ps1`): UIA verified `'Some functionalities may not be available when run as administrator'` and invoking `'Browse Choose a file'` opened the classic Win32 `#32770` `'Open'` dialog. |
| PIC-03 | `crates/lively-core/src/viewer.rs` (`resolve_dwm_source` / `relative_source_rect` / `DwmRegisterThumbnail` / `DwmUpdateThumbnailProperties`) | Verified in Windows Sandbox (`sandbox-verify-part2-d2.ps1`): resolved top-level ancestor HWND when the wallpaper window was already a child of the desktop layer, registered the live DWM thumbnail with moving preview pixels (`13,329` changed pixel samples), and kept player process count unchanged (`1 -> 1`). |
| LIB-29 | `crates/lively-core/src/preview.rs` (`Preview::begin`) + `crates/lively-shell/src/native/shell.rs` (tray busy) + `crates/lively-ui/ui/main.slint` (`preview-session` / `core-busy`) | Verified in Windows Sandbox (`sandbox-verify-part2-d2.ps1`): importing real H.264 video `sample_lib29.mp4` launched `mpv`, transitioned tray busy `true -> false`, visibly transitioned UI into the busy/preview dialog (`4,541` changed client samples + UIA controls verified and cleared after `Cancel`), and exited `create-wallpaper` cleanly (`exit=0`, `is_success=false`). |

### Strengthened product fixes, assertions & mutation checks

| Row | Fix & entry point | Proving assertion & mutation check |
|---|---|---|
| DESK-24 | `crates/lively-desktop/src/picture.rs` (`PictureWallpaper::set` / `set_with_backend` / `use_all_monitors`): restricted `PCWSTR::null()` all-monitors fallback strictly to synthetic/empty single-display IDs instead of retrying on per-monitor failure. | Unit test `picture::tests::per_monitor_failure_leaves_other_display_unchanged` + Windows Sandbox `sandbox-verify-part2-b.ps1 -Only PROP-37,DESK-24` (PASS). Mutation check: restoring `.or_else(\|_\| backend.set_wallpaper(None, &path))` failed `per_monitor_failure_leaves_other_display_unchanged`; restored -> PASS. |
| PROP-37 | `crates/lively-ui/src/property_target.rs` (`select_tray_widget_target`) + `crates/lively-ui/src/main.rs` (`position_tray_widget`) + `crates/lively-ui/ui/main.slint` (`tray-widget`): standalone Customise view without navigation sidebar, primary-display wallpaper preference with first-eligible fallback, DPI-scaled bottom-right placement, and clean exit on close. | Unit test `property_target::tests::tray_widget_selects_primary_then_first_eligible_fallback` + Windows Sandbox `sandbox-verify-part2-b.ps1 -Only PROP-37,DESK-24` (PASS: `'Speed'` control rendered without sidebar, `rect=375x581`, `rightDiff=0, bottomDiff=0`, clean exit on close). Mutation check: removing primary-display preference failed unit test (`"C:\\wp\\sec" != "C:\\wp\\pri"`); restored -> PASS. |
| PROP-31 | `crates/lively-ui/src/lib.rs` (`folder_entry_preview` / `folder_dropdown_sig_path` / `invalidate_folder_dropdown_cache`): invalidates cached folder-dropdown video thumbnail whenever source file signature changes or item is removed. | `crates/lively-ui/src/main.rs` (`preview_capture_lock_dialogs_and_folder_dropdown_cache`): verified replacing a video at the exact same path invalidates the sentinel cached thumbnail and loads the replacement preview, and explicit invalidation removes the cached file. |
| UI-60 | `crates/lively-core/src/diagnostic.rs` (`LogWatcher::start` / `LogWatcher::stop_inner`): keeps stop-event handle owned by `LogWatcher` through `SetEvent`, `thread.join()`, and single `CloseHandle` even when `FindFirstChangeNotificationW` setup fails. | Unit test `diagnostic::tests::log_watcher_stop_after_setup_failure_keeps_handle_valid` + opt-in `windows::debug_log_viewer_single_instance_cap_and_live_append`. Mutation check: re-adding premature `CloseHandle(stop)` on setup failure failed `SetEvent` with `HRESULT(0x80070006)` (invalid handle); restored -> PASS. |
| SET-03 | `crates/lively-ui/src/main.rs` (`set_text` / `set_nav_labels`) + `crates/lively-ui/src/library.rs` (`LivelyInfo.loc.json`) | Windows Sandbox `sandbox-verify-part2-d.ps1 -Only SET-03` (PASS): kept `Lively.UI.exe` open on the same PID across `en-US -> de-DE -> en-US` and verified live UIA label updates (`Library/General/Performance` <-> `Bibliothek/Allgemein/Leistung`), live wallpaper metadata (`English Fixture Title` <-> `Deutscher Fixture Titel`), and live tray `HMENU` updates without restarting the UI. |
| INST-11, START-13 | Candidate-built `lively_installer.exe` + `scripts/sandbox-verify-part2-c.ps1` | Windows Sandbox `sandbox-verify-part2-c.ps1` (6/6 PASS, 7 verified candidate SHA-256 hashes): verified installed payload SHA-256 hashes directly from the candidate installer (no staged executable overwrite) and exercised silent upgrade wait and Windows Restart Manager close/relaunch against the installed binaries. |

## 2026-12-21 Part 2 Windows 11 Sandbox Batch D-1 (SET-42, TRAY-03, TRAY-24, SET-03, THEME-03, SET-55 & L10N-05)

All seven rows of Part 2 Batch D-1 passed live inside a clean Windows 11 Sandbox
guest (`scripts/sandbox-verify-part2-d.ps1`, 7/7 passed, 0 failed, 0 skipped).

| Row | Evidence |
|---|---|
| SET-42 | Verified in Windows Sandbox: fresh `Settings.json` defaults `SysTrayIcon` to `true` and the tray icon is visible in the notification area (`Shell_NotifyIconGetRect` succeeds). |
| TRAY-03 | Verified in Windows Sandbox: toggling `SysTrayIcon` `false` -> `true` via live gRPC (`settings.set_settings`) immediately removed and restored the notification area icon. |
| TRAY-24 | Verified in Windows Sandbox: switching `Language` from `en-US` to `de-DE` via live gRPC immediately re-localised the tray popup `HMENU` labels (`Open Lively`..`Exit` -> `Lively öffnen`..`Beenden`). |
| SET-03 | Verified in Windows Sandbox: switching `Language` `de-DE` -> `en-US` updated `Settings.json`, tray `HMENU` labels, and the rendered Slint UI immediately. |
| THEME-03 | Verified in Windows Sandbox: switching `ApplicationTheme` Dark -> Light -> Dark with `Lively.UI.exe` open restarted `Lively.UI.exe` cleanly with a new PID each time. |
| SET-55 | Verified in Windows Sandbox: web wallpaper `prefers-color-scheme: dark` matched Dark (`1`), Light (`0`), Auto + Windows Dark (`1`), and Auto + Windows Light (`0`) across `AppsUseLightTheme` + `WM_SETTINGCHANGE`. |
| L10N-05 | Verified in Windows Sandbox: with `Language=""` and regional format `LocaleName="fr-FR"`, core and tray resolved the Windows UI language (`en-US`) rather than the regional format. |

## 2026-12-21 Part 2 Windows 11 Sandbox Batch C (INST-01, INST-03, INST-11, START-13, FIRST-25 & WEB-13)

All six rows of Part 2 Batch C passed live inside a clean Windows 11 Sandbox
guest (`scripts/sandbox-verify-part2-c.ps1`, 6/6 passed, 0 failed, 0 skipped).

| Row | Evidence |
|---|---|
| INST-01 | Verified in Windows Sandbox: `lively_installer.exe` silently installed and uninstalled in both `/CURRENTUSER` (`AppData\Local\Programs\Lively Wallpaper`) and `/ALLUSERS` (`Program Files\Lively Wallpaper`) modes. |
| INST-03 | Verified in Windows Sandbox: holding the `LIVELY:DESKTOPWALLPAPERSYSTEM` mutex caused both silent setup (`exit=1`) and silent uninstall (`exit=1`) to refuse to proceed. |
| INST-11 | Verified in Windows Sandbox: silent upgrade waited while installed `Lively.exe` ran, then completed `exit=0` without prompts once the core shut down cleanly. |
| START-13 | Verified in Windows Sandbox: Windows Restart Manager (`RmStartSession`/`RmRegisterResources`/`RmShutdown`/`RmRestart`, `shutRc=0`, `restRc=0`) closed the running `Lively.exe` and relaunched a new `Lively.exe` PID that became RPC-ready. |
| FIRST-25 | Verified in Windows Sandbox: upstream 2.2.1.0 `WallpaperLayout.json` restored the web wallpaper fixture at startup and upstream `AppRules.json` (`Rule=0`) paused the wallpaper (`paused=true`) when the target app received focus. |
| WEB-13 | Verified in Windows Sandbox: with mouse forwarding enabled, clicking a `target=_blank` link on a desktop web wallpaper opened the default browser to the loopback URL (`/web13-opened`). |

## 2026-12-21 Part 2 Windows 11 Sandbox Batch B-2 (SET-57, DESK-24, PAUSE-23, INP-02, INP-03 & INP-09)

The remaining six rows of Part 2 Batch B passed live inside a clean Windows 11
Sandbox guest (`scripts/sandbox-verify-part2-b.ps1 -Only SET-57,DESK-24,PAUSE-23,INP-02,INP-09,INP-03`
with `RemoteDesktopPause=1` so the Sandbox RDP session does not pre-suspend the
wallpaper).

| Row | Evidence |
|---|---|
| SET-57 | Verified in Windows Sandbox: fresh `Settings.json` defaults `DesktopAutoWallpaper` to `false`, and enabling it updates the Windows desktop wallpaper to the captured wallpaper frame. |
| DESK-24 | Added synthetic/empty device-ID and error fallback to `PCWSTR::null()` (all monitors) in `crates/lively-desktop/src/picture.rs` (`use_all_monitors`, unit test `picture::tests::synthetic_or_empty_device_ids_fall_back_to_all_monitors`); verified in Windows Sandbox that `IDesktopWallpaper::GetWallpaper` updates to `Screenshots\wallpaper-capture-1.jpg` and persists after core shutdown. |
| PAUSE-23 | Verified in Windows Sandbox: maximising a foreground test window delivers `livelyWallpaperPlaybackChanged` (`IsPaused: true`) and closing it automatically resumes (`IsPaused: false`). |
| INP-02 | Verified in Windows Sandbox: with `InputForward=2`, moving the cursor via `SendInput` over the desktop behind icons delivered `mousemove` events (`x=760, y=412`) to the web wallpaper fixture. |
| INP-03 | Verified in Windows Sandbox: sending key `'A'` while a foreground test app had focus leaked 0 keys to the wallpaper; focusing the desktop and sending `'B'` delivered `keydown` to the web fixture. |
| INP-09 | Verified in Windows Sandbox: with mouse forwarding active (`INP-02` verified in the same session), sending 4 `MOUSEEVENTF_WHEEL` events over a scrollable (`3000px`) web fixture left `scrollTop` at `0` with `0` wheel events forwarded. |

## 2026-12-20 Part 2 Windows 11 Sandbox Batch B (START-25, WDOG-06, TRAY-01/13, WEB-25, DESK-10/17, SCR-17/18 & PROP-37)

Ten Part 2 VM/Sandbox-automated rows passed live inside a clean Windows 11
Sandbox guest (`scripts/run-sandbox-tests.ps1 -VerifyScript sandbox-verify-part2-b.ps1`,
12/16 passed in run; 10 verified here while `DESK-24`, `SET-57`, `PAUSE-23`,
`INP-02`, `INP-03`, and `INP-09` remain open pending desktop capture and input
forwarding investigation).

| Row | Evidence |
|---|---|
| START-25 | Verified in Windows Sandbox: quitting core with a live wallpaper running exited core (`code=0`), exited the player process, closed the RPC pipe, and removed the tray icon. |
| WDOG-06 | Verified in Windows Sandbox: terminating `Lively.exe` abruptly while a wallpaper ran caused `Lively.Watchdog.exe` to terminate the player process and exit cleanly. |
| TRAY-01 | Verified in Windows Sandbox: `Shell_NotifyIconGetRect` succeeded and UIA reported the tray icon tooltip `'Lively Wallpaper'`. |
| TRAY-13 | Verified in Windows Sandbox: invoking tray "Customise wallpaper" launched `--trayWidget` when UI was closed and reused/activated the existing UI process when UI was open. |
| WEB-25 | Verified in Windows Sandbox without WebView2 Runtime: `setwp` returned `"WebView2NotFound: WebView2 not found"`. |
| DESK-10 | Verified in Windows Sandbox: triggering `SPI_SETDESKWALLPAPER` while a wallpaper ran kept the player alive and core responsive. |
| DESK-17 | Added `is_high_contrast()` in `crates/lively-desktop/src/layer.rs` and startup warning in `crates/lively-core/src/host.rs`; verified in Windows Sandbox with Windows High Contrast enabled that the high-contrast warning is logged and the wallpaper still applies. |
| SCR-17 | Verified in Windows Sandbox: idle screensaver fade-in cancelled cleanly on mouse move, mouse click, and key press on separate runs. |
| SCR-18 | Verified in Windows Sandbox: starting screensaver moved the cursor off-screen from center to `(1519,0)` on a `1520x823` display. |
| PROP-37 | Added `tray-widget` sizing in `crates/lively-ui/ui/main.slint` and `tray_widget_bounds` / `position_tray_widget` in `crates/lively-ui/src/main.rs` (plus unit test `command_integration::prop37_tray_widget_bounds_scales_and_anchors_bottom_right` for 100%/150% DPI scaling); verified in Windows Sandbox that `--trayWidget` opens at `375x581` anchored at primary work area bottom-right (`rightDiff=0, bottomDiff=0`) and exits cleanly on close. |

## 2026-12-20 Part 2 Windows 11 Sandbox Batch A (START-04/11/16/22, RUN-06, TRAY-02/04/05/08/20/21/25, UI-59 & DISP-21)

Fourteen Part 2 VM/Sandbox-automated rows passed live inside a clean Windows 11
Sandbox guest (`scripts/run-sandbox-tests.ps1 -VerifyScript sandbox-verify-part2.ps1`,
14/14 passed, 0 failed, 0 skipped).

| Row | Evidence |
|---|---|
| START-04 | Fixed `WakeMain` drop order in `crates/lively-core/src/host.rs` so `WM_QUIT` is only armed after `ready.send(true)` succeeds; verified in Windows Sandbox with the IPC pipe held busy (`All pipe instances are busy. (os error 231)`) that `Lively.exe` shows `"Failed to communicate with Core"` (`#32770`) and exits with code 1. |
| START-11 | Fixed `open_log` failure handling in `crates/lively-core/src/host.rs` to show `startup::startup_error` and drop IPC worker senders before `ipc.join()`; verified in Windows Sandbox with write ACL denied on `%LOCALAPPDATA%\Lively Wallpaper` that `Lively.exe` displays `"Access is denied. (os error 5)"` and exits with code 1 after OK. |
| START-16 | Verified in Windows Sandbox: `Lively.exe screensaver --showExclusive true --fadeIn false` with no running core opens `LivelyRust.Screensaver.Cover`, dismisses on `SendInput` mouse motion, and exits cleanly (`exit=0`). |
| START-22 | Verified in Windows Sandbox: with `ApplicationTheme=Auto`, toggling `HKCU\...\Personalize\AppsUseLightTheme` (`0 -> 1`) + broadcasting `WM_SETTINGCHANGE` (`ImmersiveColorSet`) updates core/tray theme cleanly with IPC responsive. |
| RUN-06 | Verified in Windows Sandbox: renaming staged `Lively.UI.exe` and requesting `Livelycu.exe app --showApp true` displays the `#32770` launch error dialog (`cannot start ...\Lively.UI.exe: The system cannot find the file specified. (os error 2)`). |
| TRAY-02 | Verified in Windows Sandbox: posting `TRAY_CALLBACK` (`wParam=1`, `WM_LBUTTONDBLCLK`) to `LivelyRust.Shell.Window` launches `Lively.UI.exe`. |
| TRAY-04 | Verified in Windows Sandbox: right-clicking tray (`WM_RBUTTONUP`) opens `#32768` popup `HMENU` with all 12 entries and separators in upstream order (`Open Lively`, `---`, `Close Wallpapers`, `Pause Wallpapers`, `Change Wallpapers`, `Customise Wallpaper`, `---`, `Checking for update`, `---`, `Report Bug`, `---`, `Exit`). |
| TRAY-05 | Verified in Windows Sandbox: invoking `Open Lively` from tray popup menu launches `Lively.UI.exe` when closed and activates the existing single instance when already open. |
| TRAY-08 | Verified in Windows Sandbox: `Livelycu.exe app --play false` checks `Pause Wallpapers` (`checked=True`) in live `HMENU`; `app --play true` clears it (`checked=False`). |
| TRAY-20 | Verified in Windows Sandbox: invoking `Report Bug` twice from tray popup menu creates and activates a single `LivelyRust.Diagnostics` HWND. |
| TRAY-21 | Verified in Windows Sandbox: invoking `Exit` from tray popup menu with `Lively.UI.exe` open cleanly exits both `Lively.UI.exe` and `Lively.exe` (`exit=0`). |
| TRAY-25 | Verified in Windows Sandbox: after tray `Exit`, RPC pipe refuses connections and no `LivelyRust.Shell.Window` remains. |
| UI-59 | Verified in Windows Sandbox: `LivelyRust.Diagnostics` opens at `300x250`, clicking Developer Log (`102`) opens `LivelyRust.DebugLog` and closes cleanly. |
| DISP-21 | Verified in Windows Sandbox: toggling Grid (`104`) from Diagnostics creates `LivelyRust.Diagnostics.Grid` with `WS_EX_TRANSPARENT` (`0x80800A8`) and destroys it when toggled off. |

## 2026-12-20 Part 1 host-automated completion (UI-03, UI-55, UI-60, UI-67, LIB-27 & LIB-45)

The final six Part 1 host-automated rows passed through their normal app entry
points (`cargo fmt --check`, strict Clippy `-D warnings` on `lively-core` and
`lively-ui`, `lively-ui` lib + bin test suites, and `lively-core` opt-in
diagnostics/preview tests).

| Row | Evidence |
|---|---|
| UI-03 | Added `ui_bounds.json` persistence (`load_ui_bounds`/`save_ui_bounds` with `700x700` minimum guard) wired into `MainWindow` startup (`restore_window_bounds`) and close/exit (`save_window_bounds`); verified on a real winit `MainWindow` in `command_integration::ui03_window_bounds_persist_and_restore_through_main_window` and `ui_bounds_tests::ui_bounds_roundtrip_and_min_size_guard`. |
| UI-55 | Wired embedded `ChangelogWebView` (`crates/lively-ui/src/changelog_webview.rs`) into Updates page navigation (`sync_changelog_webview` / `close_changelog_webview`) with `App::open_url` routing for user-initiated `target=_blank` popups; verified through `MainWindow::invoke_navigate("Updates")` against a loopback HTTP server in `command_integration::ui55_updates_page_loads_embedded_changelog_and_routes_links` and `changelog_webview::tests::changelog_webview_loopback_urls_restrictions_and_popup_routing` (light/dark/beta URLs, context menu/accelerator keys/DevTools disabled, non-user popups blocked, teardown on leaving Updates). |
| UI-60 | Replaced polling with event-driven `LogWatcher` (`FindFirstChangeNotificationW`) and bounded backward tail reads (`read_tail_lines`) in `crates/lively-core/src/diagnostic.rs`; verified through `CommandsClient::show_debugger` -> Diagnostics window -> Developer Log button (`102`) in `tests/windows.rs::debug_log_viewer_single_instance_cap_and_live_append` (single instance, 1,000-line cap, live append, exact same-size rotation, and close teardown). |
| UI-67 | Wired `center_rect`, `work_area_for_window`, `set_window_topmost`, and scoped-COM `set_taskbar_progress_indeterminate` into `CoreCommand::LibraryPreview`, `preview_decision`, and `finish_preview`; verified on a real winit `MainWindow` in `command_integration::ui67_import_preview_centers_topmost_and_taskbar_progress_clears` and `live_preview::tests::{center_rect_prefers_visible_ui_else_work_area, topmost_and_taskbar_progress_toggle_and_clear}` (centering with UI visible/hidden, topmost toggle, and taskbar progress clearing on completion, cancel, and error). |
| LIB-27 | Verified in `crates/lively-core/tests/windows.rs::create_accept_cancel_and_edit_are_pending_until_final_publication`: importing against an isolated core opens the preview with editable title, description, author, and website saved on confirm. |
| LIB-45 | Verified in `crates/lively-core/tests/windows.rs::wallpaper_preview_window`: invoking preview on a wallpaper opens a separate preview window against an isolated core. |

## 2026-12-20 Updates, Store link, Debug, Audio devices, App picker, Preview lock, Dialogs, Folder dropdown & Gallery/Depth

Thirteen host-automated `lively-ui` rows passed their headless Slint UI and
integration tests (`cargo fmt --check`, strict Clippy `-D warnings`, and all
223 `lively-ui` tests passing with 0 failures).

| Row | Evidence |
|---|---|
| PKG-10 | Updated `"start-update"` in `crates/lively-ui/src/main.rs` to open `ms-windows-store://pdp/?productid=9NTM2QC6QWS7` when `state.context.packaged` is true; verified in `command_integration::updates_store_link_debug_audio_devices_and_app_picker` that Store URI launches instead of `Command::StartUpdate`. |
| UI-54 | Added Updates version header (`v<ver>`, ` (b)` for beta, ` (Store)` for Store), status text (`uptodate`, `available`, `error`), Install enablement, and download progress indicator in `ui/main.slint`, `src/main.rs`, and `src/window_events.rs`; verified in `command_integration::updates_store_link_debug_audio_devices_and_app_picker`. |
| UI-51 | Verified in `command_integration::updates_store_link_debug_audio_devices_and_app_picker`: System > `debug:show` sends `Command::ShowDebugger` (`show_debugger`) to core. |
| UI-48 | Verified in `command_integration::updates_store_link_debug_audio_devices_and_app_picker`: `VisualizerAudioDeviceId` lists `Default [<active device>]` first followed by enumerated audio outputs. |
| UI-42 | Verified in `command_integration::updates_store_link_debug_audio_devices_and_app_picker` and `apps::tests::apps_are_listed_once_each_by_name`: app picker opens `Choose application` and lists visible non-UWP running apps sorted by name with icons. |
| UI-43 | Verified in `command_integration::updates_store_link_debug_audio_devices_and_app_picker`: `apps:browse` picks an `.exe` path, runs `Command::AppFromPath`, selects it, and `apps:accept` saves the pause rule. |
| LIB-38 | Disabled Cancel while `preview-pending` in `ui/preview.slint` and blocked cancel, Escape, and window close while capture is pending in `src/main.rs`; verified in `command_integration::preview_capture_lock_dialogs_and_folder_dropdown_cache`. |
| LIB-39 | Verified in `command_integration::window_follows_the_core`: pressing Escape in import preview before capture sends cancel (`library-preview` `"action":"cancel"`) and returns to Library without adding to library. |
| UI-68 | Verified in `command_integration::preview_capture_lock_dialogs_and_folder_dropdown_cache` and `window_follows_the_core`: error message, Confirm delete, Launch options, Confirm close download, Library preview project confirm, release-channel wait, and first-run tray help dialogs expose upstream localized titles and buttons. |
| PROP-31 | Updated `CustomiseViewModel::refresh_previews_in` (`crates/lively-ui/src/lib.rs`, `src/worker.rs`) to decode pictures/GIFs directly and cache video/non-image Windows shell thumbnails under `temp\folderDropdown\<wallpaper folder>\<file>.png`; verified in `command_integration::preview_capture_lock_dialogs_and_folder_dropdown_cache`. |
| GAL-10 | Updated `window_gallery.rs` `SignInFailed` to set `ui.set_error_message(...)` so the error dialog with Close button opens; verified against loopback `?error=access_denied` in `command_integration::gallery_sign_in_access_denied_shows_error_dialog`. |
| ML-02 | Verified in `command_integration::depth_download_cancels_stalled_body_and_shows_http_error_with_wiki`: loopback MiDaS download cancels cleanly with temp cleanup and surfaces HTTP 503 error state with wiki URI `https://github.com/rocksdanister/lively/wiki/machine-learning`. |
| ML-07 | Verified in `command_integration::depth_dialog_previews_before_adding_and_applying`: depth wallpaper creation shows input preview, disables buttons and Escape during inference, displays grayscale depth preview, then adds and applies wallpaper via core RPC. |

## 2026-12-20 Themes, Library tile menu, Show on disk, About, Export & Imports

Sixteen host-automated `lively-ui` rows passed their headless Slint UI tests
(`cargo fmt --check`, strict Clippy `-D warnings`, and all 220 `lively-ui` tests
passing with 0 failures).

| Row | Evidence |
|---|---|
| SET-75 | Verified by `command_integration::theme_persistence_menu_actions_and_dynamic_events` and `the_palette_and_the_background_follow_the_settings`: custom picture theme persists `ApplicationThemeBackgroundPath` and reloads selected. |
| THEME-01 | Verified by `command_integration::theme_persistence_menu_actions_and_dynamic_events`: System (`0`), Light (`1`), and Dark (`2`) persist as `ApplicationTheme` and reselect on reload. |
| THEME-09 | Verified by `command_integration::theme_persistence_menu_actions_and_dynamic_events`: selecting a custom picture theme saves `ApplicationThemeBackground`, `ApplicationThemeBackgroundPath`, and updates window background immediately. |
| THEME-12 | Routed folder open through `App::open_folder`; verified by `command_integration::theme_persistence_menu_actions_and_dynamic_events` that user themes expose `theme:show` (invoking Explorer on the theme folder) and `theme:delete`, while built-in Default and Dynamic hide both. |
| THEME-19 | Verified by `command_integration::theme_persistence_menu_actions_and_dynamic_events`: Dynamic theme updates live on `CoreEvent::Wallpapers` (`wallpapers_changed`) and stays applied on `SettingsUi` reload. |
| LIB-12 | Verified by `command_integration::library_tile_menu_show_about_export_and_import_flows`: `pickers::WALLPAPER_FILTERS` exposes per-type filters, Create button opens `Create wallpaper`, and URL input invokes `Command::AddUrl`. |
| LIB-15 | Verified by `command_integration::library_menu_events_and_drops`: dropping single/multiple files and unsupported files on Library routes to single apply, bulk import, and unsupported-file error notification. |
| LIB-17 | Verified by `command_integration::single_picture_offers_depth_or_normal_import`: importing a single PNG opens the choice prompt offering normal import or depth wallpaper creation. |
| LIB-20 | Verified by `command_integration::library_tile_menu_show_about_export_and_import_flows`: importing an >10 MiB valid wallpaper `.zip` displays `import_active` with the file name (`big-wallpaper.zip`) and imports into the library. |
| LIB-23 | Verified by `command_integration::library_menu_events_and_drops`: importing an `.exe` opens `Launch options` and passes entered command-line arguments (`--fast`) to `Command::Create`. |
| LIB-30 | Verified by `command_integration::library_tile_menu_show_about_export_and_import_flows` and `library_menu_events_and_drops`: single file and URL imports apply via `SetWallpaper` to the selected display (`display-2` / `display-1`). |
| LIB-41 | Disabled `ContextMenuArea` and `set` menu item when `row.progress[index] != ""` in `ui/library.slint`; verified customisable, non-customisable, and downloading tile states in `command_integration::library_tile_menu_show_about_export_and_import_flows`. |
| LIB-44 | Verified by `command_integration::library_tile_menu_show_about_export_and_import_flows`: `set` opens `Choose display` with `RememberSelectedScreen` off and applies directly to `display-2` when enabled. |
| LIB-46 | Routed `Show` through `App::reveal`; verified by `command_integration::library_tile_menu_show_about_export_and_import_flows` that file-based items reveal the local file (`index.html`) while URL items reveal the item folder. |
| LIB-47 | Verified by `command_integration::library_tile_menu_show_about_export_and_import_flows`: `Details` displays title, description, type, author, sanitized website, and folder size for installed items only (omitted for external items). |
| LIB-53 | Updated `PickerRequest::Export` handling in `src/main.rs` to call `app.reveal(Path::new(&dest))` after `Command::Export` succeeds; verified valid ZIP creation and Explorer reveal in `command_integration::library_tile_menu_show_about_export_and_import_flows`. |

## 2026-12-20 Navigation, Control Panel, Settings persistence & Taskbar modes

Fifteen host-automated `lively-ui` rows passed their headless Slint UI tests
(`cargo fmt --check`, strict Clippy `-D warnings`, and all 218 `lively-ui` tests
passing with 0 failures).

| Row | Evidence |
|---|---|
| UI-04 | Verified by `command_integration::navigation_search_about_and_control_panel_flows`: traversed Library, Gallery, Updates, and Settings (General, Performance, Wallpaper, Screensaver, System) and Back, asserting active route state at each step. |
| UI-06 | Verified by `command_integration::navigation_search_about_and_control_panel_flows`: opened Add Wallpaper, Control Panel, Settings, and footer overflow targets (`Theme`, `Help`, `About`) and confirmed each route opens. |
| UI-07 | Verified by `command_integration::navigation_search_about_and_control_panel_flows`: inspected main navigation footer items and confirmed no account/sign-in controls appear. |
| UI-08 | Verified by `command_integration::navigation_search_about_and_control_panel_flows`: entered title substring in Library search, asserted filtered tile list, and verified per-page search placeholder text across Library and Gallery. |
| UI-27 | Added `Customise` button (`control-panel-customise`) on Control Panel and `Back` button (`customise-back`) on Customise page in `ui/main.slint` and `src/main.rs`; verified switching Wallpaper/Screensaver tabs, opening Customise from Control Panel, and returning via Back in `command_integration::navigation_search_about_and_control_panel_flows`. |
| UI-29 | Verified by `command_integration::navigation_search_about_and_control_panel_flows`: switched Per Display, Span, and Duplicate layout arrangements on Control Panel Wallpaper tab, opened Customise on the running wallpaper, and invoked Close wallpapers, asserting matching RPC commands. |
| UI-33 | Verified by `command_integration::navigation_search_about_and_control_panel_flows`: inspected display map geometry and selection state across Per Display, Span, and Duplicate modes, confirming only Per Display allows tile selection. |
| UI-34 | Added `enabled` / `opacity: root.enabled ? 1.0 : 0.25` on `DisplaySelector` (`ui/screensaver.slint`) and disabled `Card` opacity (`ui/settings.slint`); verified by `command_integration::settings_pages_persistence_links_and_taskbar_modes` that setting audio output to all displays disables the display map at 0.25 opacity. |
| UI-35 | Verified by `command_integration::settings_pages_persistence_links_and_taskbar_modes`: changed General settings (startup, hide tray icon, UI animations, theme, language, audio, wallpaper folder) and confirmed saved values persist and reload in a fresh session. |
| UI-40 | Verified by `command_integration::settings_pages_persistence_links_and_taskbar_modes`: toggled Performance settings (battery, power saving, remote desktop, lock-screen restart, pause scope, pause algorithm) and activated the wiki link, asserting persisted fields and exact wiki URI. |
| UI-44 | Verified by `command_integration::settings_pages_persistence_links_and_taskbar_modes`: changed Wallpaper settings (desktop picture/fit, input mode, video player, hardware decoding, colour management, web player, visualizer device, app music exclusion) and asserted persisted fields. |
| UI-50 | Routed Windows screensaver settings button through `App::open_screensaver_settings` (`url_opener_fake` in tests); verified by `command_integration::settings_pages_persistence_links_and_taskbar_modes` all 13 idle wait choices (Off through 120 min), lock, fade-in, volume persistence, and Windows screensaver launcher call. |
| UI-57 | Verified by `command_integration::navigation_search_about_and_control_panel_flows`: inspected About page contributors and activated attribution, licence, privacy, and website links, asserting exact target URIs. |
| TASK-03 | Verified by `command_integration::settings_pages_persistence_links_and_taskbar_modes`: rendered Settings > System taskbar section under mocked Windows 10 OS version, asserting default `None`, all 6 visible modes (matching upstream `SettingsSystemView.xaml:35` where `Color` is `Collapsed`), preserved `Color` when stored, on-hold note, and `https://github.com/rocksdanister/lively/issues/1569`. |
| SET-58 | Verified by `command_integration::settings_pages_persistence_links_and_taskbar_modes`: selected each `SystemTaskbarTheme` value on Settings > System under mocked Windows 10 version, asserting default `none` and persisted value in `Settings.json`. |

## 2026-12-20 Screensaver picking, property controls, external links & Share dialog

Eleven host-automated `lively-ui` rows passed their headless Slint UI tests
(`cargo fmt --check`, strict Clippy `-D warnings`, and all 216 `lively-ui` tests
passing with 0 failures).

| Row | Evidence |
|---|---|
| UI-14 | Fixed `ui/main.slint`, `ui/library.slint`, and `src/window_screensaver.rs` so screensaver-picking mode hides the top bar and `…` button, disables non-`set` menu items, and suppresses `Details`, `Preview`, `Customise`, `Show`, `Share`, `Delete`, and `Edit`. Verified by `command_integration::screensaver_tab_follows_the_core`. |
| UI-28 | Verified by `command_integration::screensaver_tab_follows_the_core`: `screensaver-add` leaves `Control panel` for `Library` with `screensaver_picking == true`, and both `set` and `screensaver-cancel` restore `Control panel` with `screensaver_picking == false`. |
| PROP-02 | Verified by `command_integration::the_customise_panel_shows_each_control_error_and_empty_state`: loaded all 9 control kinds (`label`, `checkbox`, `textbox`, `button`, `slider`, `dropdown`, `scalerDropdown`, `color`, `folderDropdown`) with `help` strings and asserted every rendered control row exposes its exact tooltip string. |
| PROP-08 | Verified by `command_integration::the_customise_panel_shows_each_control_error_and_empty_state`: entered long multi-line wrapping text into `textbox` (`TextEdit { wrap: word-wrap }`), confirmed persistence in `SaveData/wpdata/kinds/1/LivelyProperties.json`, and confirmed reloading the panel displays the full string. |
| PROP-12 | Routed `activate` external URLs through `App::open_url` (`url_opener_fake` in tests); verified by `command_integration::the_customise_panel_shows_each_control_error_and_empty_state` that unknown control type `foo` clears controls, displays `"Control type 'foo' is not supported."`, and launches `https://github.com/rocksdanister/lively/wiki/Common-Problems`. |
| PROP-13 | Verified by `command_integration::the_customise_panel_shows_each_control_error_and_empty_state`: empty `{}` `LivelyProperties.json` sets `property_empty == true` (`"No control(s) defined."`) and launches `https://github.com/rocksdanister/lively/wiki/Web-Guide-IV-:-Interaction`. |
| PROP-21 | Verified by `command_integration::the_panel_sends_each_change_as_it_is_made`: stepped `invoke_property_live` slider positions (`4`, `5`, `6`), asserted throttled live `SetProperty` IPC message (`Value: 6`) fires before release, and final value (`7`) follows on release with nothing left pending. |
| UI-58 | Verified by `command_integration::help_settings_links_and_share_dialog_controls`: activated all 5 Help page links and asserted exact target URIs (`https://livelywallpaper.net`, `https://github.com/rocksdanister/lively/wiki`, `https://github.com/rocksdanister/lively/discussions`, `https://github.com/rocksdanister/lively`, `https://github.com/rocksdanister/lively/wiki/Common-Problems`). |
| THEME-13 | Verified by `command_integration::help_settings_links_and_share_dialog_controls`: confirmed `theme:colors` row on Settings > General and asserted activating it launches `ms-settings:colors`. |
| L10N-09 | Verified by `command_integration::help_settings_links_and_share_dialog_controls`: confirmed translation-help link row on Settings > General and asserted activating it launches `https://rocksdanister.github.io/lively/translation`. |
| GAL-21 | Verified by `command_integration::help_settings_links_and_share_dialog_controls`: opened Share dialog for a library item and asserted item title, Export enabled, Upload disabled (`share_upload_enabled == false`), and Copy Link disabled (`ui/main.slint`). |

## 2026-12-20 Display chooser, screensaver & WinAPI picture

Thirteen rows passed their acceptance checks across the workspace test suite and
a fresh Windows 11 Sandbox (build 28000) run using the staged release package
and freshly compiled installer (`20 passed, 0 failed, 0 skipped`).

| Row | Evidence |
|---|---|
| UI-25 | UI `command_integration::a_library_click_applies_to_the_remembered_display_or_asks` opened the Choose display page (`DisplaySelector`) with two virtual displays and Ask Which Screen enabled, verified Cancel (`cancel-display`) and Escape return without applying, and verified clicking a display applies to that display ID. |
| UI-38 | UI `tests/settings_rpc.rs::audio_display_choice_survives_switching_to_all_displays` toggled `DisplayAudioOutput` between all displays and a specific display (`display-2`) on General and verified the saved audio display ID persists across toggles. |
| SET-76 | UI `tests/settings_rpc.rs::legacy_acrylic_background_loads_as_the_default_choice` (together with `tests/settings_rpc.rs` Default/Dynamic/custom theme checks) verified `ApplicationThemeBackground` mapping including loading a legacy `default_acrylic` profile as the default choice. |
| LIB-42 | UI `command_integration::a_library_click_applies_to_the_remembered_display_or_asks` clicked a Library tile with one display vs two displays in Per Display mode and verified immediate apply on primary vs opening the display chooser. |
| LIB-43 | UI `command_integration::a_library_click_applies_to_the_remembered_display_or_asks` enabled `RememberSelectedScreen` with `display-2` remembered, clicked a tile, and verified apply skipped the chooser and the grid marked the running item on `display-2`. |
| INST-10 | `scripts/sandbox-verify.ps1` ran silent Setup on a clean Windows 11 Sandbox without and with `/NOAUTOLAUNCH`, confirming `Lively.exe` auto-launched only without `/NOAUTOLAUNCH`. |
| SCR-09 | `scripts/sandbox-verify.ps1` started the screensaver with an empty layout and verified the black cover HWND filled the 1520×823 virtual desktop; Core `tests/screensaver.rs::no_layout_leaves_black_windows` verified the single virtual-desktop cover across negative-origin multi-monitor bounds. |
| INP-10 | `scripts/sandbox-verify.ps1` disabled `InputForward`, started the screensaver, and sent `F24` via `SendInput`, confirming the screensaver exited. |
| SCR-19 | `scripts/sandbox-verify.ps1` started the screensaver and injected mouse movement, a mouse button press, and `F24` on separate runs via `SendInput`, confirming each dismissed the cover. |
| DESK-04 | `scripts/sandbox-verify.ps1` on Windows 11 build 28000 applied a wallpaper and confirmed Explorer's `WorkerW` was a direct child of raised `Progman`. |
| DESK-05 | `scripts/sandbox-verify.ps1` on Windows 11 build 28000 confirmed the wallpaper window was a layered (`WS_EX_LAYERED`, alpha 255) child of `Progman` beneath `SHELLDLL_DefView`, `WorkerW` was last, and screen hit-testing reached the desktop icons. |
| PIC-01 | `scripts/sandbox-verify.ps1` applied a PNG with `PicturePlayer=winApi` via `Livelycu.exe setwp`, confirmed `IDesktopWallpaper::GetWallpaper` returned the PNG on the guest monitor with no player process started, and confirmed `WallpaperLayout.json` recorded the running entry. Fixed `crates/lively-core/src/host.rs` so synchronous `PictureApi` applies persist the layout and emit `desktop.subscribe_wallpaper_changed`. |
| PIC-02 | `scripts/sandbox-verify.ps1` closed the `winApi` picture via `Livelycu.exe closewp`, confirmed `WallpaperLayout.json` became empty, and confirmed `IDesktopWallpaper::GetWallpaper` still returned the applied PNG. |

## 2026-12-20 Automated parity follow-up

The checks below exercised the Rust code from an isolated source export and a
Windows 11 Sandbox on build 28000. The host and guest backlogs list the
remaining acceptance checks.

| Row | Evidence |
|---|---|
| FIRST-01 | `first_run_shows_and_closes_splash_while_installing_bundle` launched the core with an empty private profile and a staged bundle. It observed the splash, checked that it was destroyed before the core handled RPCs, and verified the extracted bundle and saved version. `first_run_plan_follows_first_run_update_and_profile_isolation` checked the first-run and update decisions. |
| RPC-14 | `wallpaper_preview_centers_on_ui_or_work_area` sent `PreviewWallpaper` over the private pipe. It checked the native preview bounds against distinct expected rectangles with the UI hidden and visible. |
| CLI-40 | `preview_in_the_screensaver_dialog` sent the preview command to an isolated core. The preview filled its parent HWND, disappeared with the parent, and was skipped with two configured displays. |
| LIB-24 | `window_follows_the_core` applied the core's library preview command, checked the two-level folder tree in the window, and verified that the confirm callback did not send an acceptance before project confirmation. `project_tree_lists_two_levels_only_for_folders_with_more_than_one_entry` checked the depth limit on disk. |
| UI-16 | `the_first_close_explains_the_tray_icon_and_ends_the_first_run` dispatched the close event. The tray hint appeared, the core persisted `IsFirstRun=false`, and the window hid after the delay. The next close hid it immediately. |
| UI-18 | `library_menu_events_and_drops` dispatched Close while the delete confirmation was open and verified that the window and confirmation stayed visible. |
| UI-52 | `debugger_and_log_export` used the save dialog's suggested filename generator and the export worker against a temporary profile. The ZIP name matched `lively_log_yyyyMMdd_HHmmss.zip` and the extracted log matched the fixture. |
| UI-66 | `window_follows_the_core` drove the preview edit callback with oversized Unicode input and checked the 100-character title and author limits and the 5,000-character description limit. |
| L10N-04 | `window_follows_the_core` changed the language to Japanese and back to English through the settings callback. The open General page, its navigation label, the search placeholder and the language label updated together. |
| SCR-32 | `screensaver_tab_follows_the_core` exercised the Slint window, worker and private RPC subscriptions. Wallpaper events added and removed previews, and a display event on its own refreshed the previews across three displays. The latter assertion reproduced the stale mapping before the event handler was fixed. |
| INST-02 | Inno Setup 6.7 compiled the setup metadata with minimum Windows version `10.0.18362`. Compiling a temporary script with `10.0.19041` changed the same decoded header field. |
| INST-12 | Inno Setup compiled exactly `lively_installer.exe`. `compiled_installer_filename_matches_updater_asset` showed the x64 updater selecting it from a fake release with a similarly named signature asset. |
| DESK-11 | The Sandbox harness stopped Explorer and verified a new shell PID and an attached wallpaper player under the new desktop layer. The core log showed that it kept the layout when the first retry found no layer. `slow_explorer_restart_restores_parked_layout_on_taskbar_created` also restored two monitors through the core recovery handler. |
| DESK-12 | A `TaskbarCreated` message sent to the staged core's window in Sandbox left the Explorer PID and the attached player PID unchanged. The core's Explorer event test confirmed that the same PID requests no desktop reset. |
| INST-08 | Silent installs with and without the desktop icon task both created the Start menu shortcut. Only the first created the desktop shortcut. The test uninstalled between the two cases and checked that both shortcuts were removed. |

The final packaged binaries and installer passed all 12 harness groups in a
fresh guest. The host opt-in runs also passed six private startup cases, three
wallpaper preview cases, the hosted screensaver preview, three packaged native
playback cases (WMF, mpv and libVLC), and the packaged WebView2 smoke test.

One earlier WMF screenshot command reached its RPC deadline with a host-mapped
output path. The harness now captures to the guest disk and copies the validated JPEG
to the mapped results folder. The standalone screensaver launch, watchdog
process cleanup and orderly shutdown results cover portions of SCR2-09,
WDOG-06 and START-25. Those rows still require their remaining assertions.

## 2026-12-20 Windows Sandbox

These nine rows passed with the release build from `c26eb6de` on Windows 11
Sandbox build 28000. Setup installed the VC++ runtime before the desktop checks
launched the staged binaries. The upgrade ran in a separate guest with upstream
Lively 2.2.1.0 installed first.

| Row | Evidence |
|---|---|
| WMF-03 | `scripts/sandbox-verify.ps1` applied a PNG through `Livelycu.exe` and observed the WMF player's window attached to the desktop. |
| WMF-04 | The production screenshot command saved a 1920×1000 JPEG from that player. The center pixel matched the green fixture within JPEG tolerance. |
| CLI-09 | The production `app --showIcons` command hid and restored Explorer's desktop icon list. The test checked visibility after each call. |
| RUN-07 | The elevated core logged `Process is running elevated, UI may not function properly.` The test checked the log from that launch. |
| INST-04 | Rust Setup upgraded upstream 2.2.1.0 under the same registered Inno Setup AppId. |
| INST-05 | The per-user 64-bit upgrade silently removed the previous install and 52 obsolete files. The hashes of all five seeded profile files matched before and after Setup. Other registry views were outside this guest run. |
| INST-09 | The installer wrote the quoted path to the HKCU `Lively` Run value. The uninstaller removed it. |
| INST-14 | The 654 installed files matched the package manifest, including the core, UI, players, and wallpaper and theme bundles. |
| INST-15 | The uninstall log recorded the prompt to close Lively while the upgraded core was running. Silent uninstall accepted the prompt, the owned core exited, and uninstall completed. |

Explorer recovery (DESK-11) failed in the guest. The run confirmed process cleanup
after a core kill and after orderly shutdown. The WDOG-06 desktop redraw and
START-25 tray removal and desktop refresh still need checks. The upgrade restored
the test wallpaper and preserved the app-rule fixture. FIRST-25 still needs
upstream-created sample files and confirmation that the migrated rule takes effect.

## 2026-12-16 initial review

Reviewed on 2026-12-16 against the upstream source, Rust implementation, meaningful
test assertions and component validation output. Only these complete acceptance
rows have been marked `verified` in `PARITY.md`; this is not full product parity.
The tests below were run by the owning coding agents. Parent review inspected the
test bodies and upstream counterparts; it did not rerun Cargo during the benchmark
build hold. Relevant exact output tails are in the component reports.

| Row | Evidence |
|---|---|
| FIRST-24 | Models `realistic_golden_files` and `bom_case_missing_unknown_and_enum_values`; common `storage_atomic_overwrite_bom_unknown_and_failure`. Settings values, BOM/case behavior and unknown fields survive serialization and actual atomic disk save. `crates/lively-common/PROGRESS.md` records the passing suites. |
| TYPE-01 | Models `wallpaper_and_screensaver_enum_numbers` enumerates all twelve named wallpaper variants and checks serialized numbers. Parent compared Rust's named numeric definition with upstream `WallpaperType.cs`. This does not sign off individual player implementations. |
| IPC-02 | Models `every_ipc_message_round_trips_and_keeps_discriminator` covers tags 0 through 19 and retained extras. Parent also compared all named numeric constants and decode dispatch with upstream `MessageType.cs`; this row covers numbers, not every message consumer. |
| WDOG-03 | Watchdog `command_protocol_handles_bad_lines_and_case` and `stdin_applies_add_remove_clear_and_stops_reading_at_eof` verify parsing and actual reader application. |
| WDOG-04 | Watchdog `parent_exit_kills_only_retained_children_and_refreshes_once`, remove/clear preservation and vanished-handle tests verify actual process cleanup without invoking desktop refresh. Core launch/registration rows WDOG-01/02 remain open. |
| WDOG-05 | Watchdog `automatic_ui_cleanup_is_scoped_to_original_parent_and_install` launches renamed fixture executables in two temporary installations and verifies only the matching child UI is killed. The intended safety correction is documented under upstream bugs. |
| CLI-01 | CLI `warns_like_upstream_when_the_core_is_not_running` uses an absent unique pipe, checks exact warning and prompt return without launching a core. |
| CLI-02 | CLI `forwards_the_arguments_unchanged` and `forwards_help_and_bad_arguments_after_rendering_local_diagnostics` exercise a real mock named-pipe RPC server, including whitespace/Unicode paths, empty arguments, help and invalid input. |

Models/common final validation: 47 tests passed. Watchdog final validation: 10 tests
passed. CLI final validation: 11 tests passed including the saved 351-case parser
oracle fixture. These are crate suite counts, not additional parity-row counts.

Shared UI/startup/player behavior and every manual desktop check remain open unless
their full acceptance row is separately verified. The two-instance core wallpaper
test is still open pending its post-fix rerun. No benchmark result closes a feature
row by itself.

## Second review, 2026-12-16 18:20

The orchestrator ran these suites itself: models 11 passed; common 38 passed, 2 ignored; watchdog 10
passed; CLI 11 passed; gallery 30 passed; ML 19 passed, 1 ignored. This also confirms by a rerun the
eight rows above, which had been reviewed without one.

| Row | Evidence |
|---|---|
| IPC-01, 05, 07, 08, 09, 10, 11, 12 | Models `messages_written_by_upstream_have_no_unknown_fields`. The fixture `ipc-upstream-2.2.1.0.jsonl` was written by upstream's own `Lively.Models.dll` with every field filled (`generate-ipc-messages.ps1`). Input with lower-cased names must come back in upstream's spelling, which fails for any field the model does not know. Upstream's hardware message wrongly has type 4; ours has 10. These rows cover the wire format, not what each player does with it. |
| GAL-03, GAL-04 | Gallery `sign_in_through_the_browser_redirect`, `reads_the_code_from_the_redirect` and `refused_sign_in_is_an_error_and_other_requests_are_ignored`, compared with `GalleryClient.cs:74-151`. Mock server only; no real sign-in was made. |
| GAL-07 | Gallery `concurrent_401s_refresh_once`, `a_second_401_means_expired`, `a_failed_refresh_is_shared_and_retried_later`, compared with `GalleryClient.cs:292-315`. |
| GAL-08 | Gallery `logout_clears_tokens_but_not_when_the_server_is_down`, compared with `GalleryClient.cs:163-171`. |
| ML-05 | ML `writes_the_files_the_template_expects` and `large_pictures_are_fitted_into_3840`: names, sizes and the grey ramp of both files. |

Reviewed and left open: IPC-03 (the media player's handling of an unknown type was not checked), GAL-02 (no
test asserts the address), GAL-05 (the caller's file path is not proven), ML-03 (no test asserts that metadata
is removed), ML-04 (output was not compared with upstream's), ML-08 (the UI does not show the error yet).

## Launcher checks, 2026-12-17

Ran `cargo test --locked -p lively-cli -p lively-screensaver -p lively-watchdog`
on Windows. All 26 tests passed, including the CLI documentation test. Formatting
and strict all-target Clippy passed for all three packages. These tests use
private pipes, test processes and fixture arguments. They do not register a
screensaver or start a wallpaper on the desktop.

| Rows | Reviewed evidence |
|---|---|
| SCR2-01 | `lock_guard_and_absent_core_never_invoke_configuration_or_preview` recognizes LockApp case-insensitively, rejects a lookalike and shows that a locked session suppresses every invocation with and without a running app. |
| SCR2-02, SCR2-03 | `parses_windows_arguments` and `commands_match_upstream_and_use_existing_cli_grammar` compare the exact command vectors for a running core and a new exclusive instance. The CLI parser accepts both. |
| SCR2-04, SCR2-05 | The same tests exercise both preview syntaxes, configure with and without a window handle, and the no-argument default. The lock and absent-core test rules out starting a new process for these requests. |
| SCR2-06 | `parses_windows_arguments` rejects unknown and malformed input. `needs_no_redistributable_and_ignores_unknown_arguments` runs the actual launcher with `/x` and checks its exit code. It also checks DLL imports, which leaves the clean-machine and size checks in SCR2-09 open. |
| CLI-03 | `help_lists_every_verb_and_option` checks the index and every verb's help. The executable test `forwards_help_and_bad_arguments_after_rendering_local_diagnostics` also checks the output sent to the user. |
| CLI-05 | `argument_table` and `matches_commandlineparser_2_9_1` exercise the default app command, the seven explicit verbs and their option names against the recorded C# parser results. The operator actions behind those commands have separate rows. |

## Web player and media checks, 2026-12-17 11:18

The manager read the tests against each row and ran the suites on the current
tree: web player 19 unit, 27 parity and 6 WebView2 tests, all with a real
WebView2 runtime; models 13; player-media 30 default tests. Formatting and strict
Clippy passed for each.

| Rows | Reviewed evidence |
|---|---|
| WEB-01, 05, 07 to 10, 14 to 16, 19, 27 to 29; JS-01 to 06, 10 to 13 | `docs/PARITY_EVIDENCE.md` (Web Player section) names the test for each row. JS-13 was held until `callbacks_wait_for_the_first_navigation` showed that nothing is delivered before the page has loaded. |
| WEB-08 | Asked for a manual look. The test reads the window's pixels in both themes while the page never answers. |
| IPC-03, WMF-01, WMF-02, MPV-19 | `docs/PARITY_EVIDENCE.md`; confirmed by a separate read-only review, then by this run. |

Held: LVLC-01 to 05. Their tests need the libVLC runtime and were ignored in this
run. WEB-16 leaves one untested case: WebView2 refusing to suspend a page.

## Core process checks, 2026-12-17 11:29

The manager read the tests and reran them on the current tree: the core's default
suite and nine isolated integration files (29 tests with real processes, private
pipes, temporary data and `--no-desktop`). All passed, as did formatting and strict
Clippy. No test process was left and the Run key was unchanged.

Rows: START-03, 05, 12, 17, 18; RUN-01, 02; CLI-08, 14, 41; PLAY-01, 02, 06, 07;
RPC-04; FIRST-20. The test for each is in `docs/PARITY_EVIDENCE.md` (Core section).

Held: PLAY-10. Its test ignores whether the program wallpaper started, so a failed
start would pass too.

## Command line and gallery checks, 2026-12-17 11:32

Tests read and rerun by the manager; format, strict Clippy, 15 CLI and 55 gallery
tests pass. CLI-04: `tests/lifecycle.rs` with a real mutex and pipe. GAL-02, 05 and
16: `tests/pages.rs`, and for GAL-05 also the exchange with .NET's ProtectedData.

Held: GAL-13. `DiskCache::upstream_dir` is `%TEMP%\Lively Wallpaper\gallery`, which
belongs to an installed upstream Lively. The folder must come from the identity's
profile (`crates/lively-common/IDENTITY.md`).

## libVLC checks, 2026-12-17 11:40

All 11 tests that need the real libVLC 3.0.21 and mpv passed in one serial run
(503 seconds), with no player left behind. Default media and desktop suites, format
and strict Clippy pass too. LVLC-01 to 05 are verified: an earlier independent review
held 01 and 02 for missing volume and mute readback, which
`libvlc_volume_and_mute_reach_the_native_audio_session` now provides.

Claimed as proven but still to be read by the manager: MPV-01 to 20, VLC-01 and 02,
PLAY-13 and 14, and the DESK and DISP rows in
`docs/PARITY_EVIDENCE.md` (Media Player and Desktop section).

## Interface and combined checks, 2026-12-17 11:49

With all agents stopped, one run covered the current tree: 98 interface tests, 66
core tests, 33 isolated core integration tests (with the current web player, also
`web_input`, `web_close` and `web_e2e`), format, strict Clippy for both crates and
`cargo check --workspace --all-targets --locked`. All passed.

Rows: SCR-26, 28, 29, 31 (`crates/lively-ui/tests/screensaver.rs`) and PROP-14
(`crates/lively-ui/tests/property_localization.rs`).

## Media and desktop rows read by the manager, 2026-12-17 12:40

Read against the upstream source; the suites passed in the 11:40 run.

- MPV-01 to 18 and 20, VLC-01 and 02: argument lists, commands and exit codes match
  `VideoMpvPlayer.cs` and `VideoVlcPlayer.cs` (`tests/contracts.rs`, `tests/mpv_player.rs`).
- DESK-07, DESK-16: parent of real windows on a fake desktop; DESK-25: scaler to position.
- DISP-04: the synthetic id was recomputed separately from upstream's
  `X-Y-Width-Height` string.

Held: DESK-12 and DESK-21 (manual part open), DESK-13 (error box and reset in the core
not shown), DESK-05, DESK-22 and PLAY-13 (manual or core check), DISP-03 (the layout
fixture has no display in it) and PLAY-14 (only the media player is tested, not the web player).

## Core rows, 2026-12-17 13:40

161 rows from the second pass in `docs/PARITY_EVIDENCE.md` (Core section). The manager read
the source changes, the service, start, playback, launch, migration and bundle tests, and
accepted the other rows from the named tests and their results. Run again by the manager:
format, strict Clippy, 72 core and 34 desktop unit tests, 75 shell tests and every isolated
core integration test.

- PLAY: 03, 05, 08, 09, 10
- TYPE: 09, 10, 11, 12
- LVLC: 06
- RUN: 03, 04, 05
- START: 01, 02, 06, 07, 08, 09, 23, 26, 27, 28, 29
- CLI: 06, 07, 10, 11, 12, 15, 16, 17, 19, 20, 21, 22, 23, 24, 25, 26, 27, 28, 29, 30, 31, 32, 33, 34, 36, 35, 37, 38, 42, 43, 44
- RPC: 03, 06, 09, 10, 11, 12, 13, 15, 16, 17, 18, 19
- DISP: 03, 06, 07, 09, 10, 12, 13, 14, 15, 18, 19
- PAUSE: 02, 03, 10, 11, 12, 13, 15, 16
- FIRST: 02, 03, 04, 05, 06, 07, 08, 09, 10, 11, 12, 13, 14, 15, 16, 17, 21, 27
- UPD: 01, 04, 05, 06
- SCR: 01, 03, 06, 07, 08, 10, 11, 15, 20, 22, 23, 25
- LIB: 25, 26, 35, 36
- TRAY: 09, 10, 11, 12, 14, 15, 16, 18, 19
- SET: 01, 02, 72, 10, 11, 12, 13, 14, 15, 16, 50, 23, 24, 31, 33, 34, 35, 44, 32, 51, 36, 47, 77, 49, 65, 78, 79, 80

Two first-run failures came from the manager's `LIVELY_MPV` setting: with mpv present the
core replaces the Media Foundation picture player, as upstream does. `playback` passes
without it. `media_foundation_picture_and_video` still has to keep `LIVELY_MPV` away from
its core before it can pass. `cli_verbs` failed once with "watchdog receipt timed out" and
then passed four times; the cause of that 5-second stall is not known.

Held: CLI-18 (a new process is not asserted), DISP-08 (three displays not run), DISP-17
(unreadable folder not tested), LIB-37 (program project not run), UPD-07 (only a tampered
download is tested, not a failed start), TRAY-17 (manual).

## Interface rows, 2026-12-17 13:55

Format, strict Clippy and the full interface test run passed again for the manager. Rows:
SCR-33, SET-09, 21, 39, 43, 59, 60, 61, 73, GAL-01, 06, 09, 11, 12, 15, 17, 18, 19, 20.
The gallery tests use a local mock server. SET-59 to 61 combine the control (interface)
with the layout and timer (core).

Deviation kept, SET-61: upstream stores the list position as the number of minutes
(`SettingsScreensaverViewModel.cs:82-89`), so "10 minutes" becomes 5. Ours stores 10.

An early gallery test wrote mock wallpapers into the default Rust profile. The agent
removed them and passes the library folder explicitly now; after a full test run the
folder does not exist.

## Depth model and gallery cache (GPT 6.2 Sol trial), 2026-12-17

The manager read the whole diff against `DepthEstimateWallpaperViewModel.cs` and
`MiDaS.cs`, and ran format, Clippy, the tests of both crates and the two tests that need
ONNX Runtime 1.22. ML-03 and ML-08 are verified. Held: ML-01, 02, 06, 07 (dialog and
HTTPS download not built), ML-04 (no comparison with the real upstream model), GAL-13
(the interface still passes its own cache folder).

## Core gaps (GPT 6.2 Sol trial), 2026-12-17 14:15

The manager read the diff and ran format, Clippy, the default tests and every isolated core
suite again, with `native_media` on real players; all passed. Verified: CLI-18, DISP-08,
DISP-17, LIB-37, UPD-07. Reload now closes the old player before it replies, like
`WinDesktopCore.RestartWallpaper`.

Open: the single "watchdog receipt timed out" was not reproduced in 16 more runs, half of
them under CPU load. No cause was found and the 5-second limit is unchanged.

## Unused settings (Gemini 4 Neon trial), 2026-12-17 15:30

21 rows: SET-05, 06, 07, 17, 18, 19, 22, 25, 26, 29, 30, 37, 45, 48, 53, 54, 56, 62, 63,
70, 74. Test: `crates/lively-models/tests/unused_settings.rs`. The manager compared all 21
defaults with the C# constructor and enums, ran the crate's tests and strict Clippy, and saw
the test fail for a wrong number, a wrong enum default and a wrong name. Only the formatting
was corrected.

## System, interface and library pass, 2026-12-17 18:30

54 rows: MPV-21, VLC-03, PLAY-14, APP-01 to 05, APP-07, TYPE-13, AUD-01 to 04, CLI-39,
IPC-04, IPC-06, WDOG-01, WDOG-02, UPD-08, L10N-01, 02, 03, 06, 07, DESK-13, DESK-18,
HW-04, AV-01, PROP-07, 19, 23, 27, 30, 32, 34, THEME-05, 06, 08, 10, 11, 16, 17, 18,
LIB-01, 06, 07, 08, 09, 13, 55, GAL-13, ML-01, ML-06.

Most come from a Gemini 4 Neon pass. The manager read the whole diff and found four
problems behind passing tests, fixed by a Sonnet 5.5 agent before the rows were marked:
a blocking click on the Unity dialog from the core's async thread, console messages
logged once per open preview window, and two functions (interface language, update
channel) that only their own tests called. The player language tables were compared by
script with upstream's `.resx` and `.resw` files: 18,048 strings in 47 languages, no
difference. Format, strict Clippy and tests ran on an export of this commit, separate
from the files agents were editing.

Held: PROP-35, THEME-09, L10N-05, AV-03, NP-01, NP-03, ML-02, ML-07, LIB-12, 17, 54.

## Tray, startup, taskbar and desktop rows, 2026-12-17 18:40

10 rows: TASK-01, 07, 10, 14, 15, START-10, 19, 24, SCR2-07, DESK-03. The evidence per row is in the
PROGRESS files of `lively-shell`, `lively-desktop` and `lively-screensaver`. The manager
read the diff, checked that the core calls the code behind the START and TASK rows, and
ran every check of the four crates and the installer tests.

Two defects fixed: the tray menu opened on the wrong side in the middle of a monitor with
an odd size (TRAY-23, still manual), and the watchdog refreshed the desktop before the
processes it had ended were gone (WDOG-06, still manual). It now waits up to 2 seconds.

Deviation kept, TASK-01: the version limit includes the update revision, as the row says.
Upstream compares a .NET version whose revision is always 0, so it accepts every 22621
build. INST-07 is held: the language list is tested, the manual part is not done.

## Core, web player and interface pass, 2026-12-17 23:00

50 rows. Core, 21: TRAY-07, DESK-08, 14, 19, 27, AUD-05, INP-04, CLI-13, START-20, SET-67,
68, 69, 86, SCR-02, 04, PAUSE-01, 05, APPR-02, RPC-05, 07, 20. Web player, 6: WEB-02, 11,
18, 24, JS-07, 08. Interface, 23: TASK-02, PROP-05, 06, 09, 10, 18, 20, 22, 24, 25, 33, 35,
SET-38, 71, UI-13, 22, 30, LIB-16, 18, 19, 21, 48, 49.

Written by GPT 6.2 Sol (core, player, part of the interface) and Sonnet 5.5 (interface).
The manager read the whole diff and ran format, strict Clippy and tests on an export of
this commit. A row is marked only when the check in its own `PARITY.md` line was done;
where that check is manual, a passing automated test is not counted. The reach of each
test is in the PARITY_EVIDENCE files. The last core work has no entry there: its tests are
in `commandline.rs`, `host.rs`, `playback.rs`, `screensaver.rs` and `tests/rpc.rs`.

Held although code and automated tests exist: TRAY-06, 20, 21, START-25, DESK-15 (no check
that the WorkerW is still valid), DESK-24, 26, INP-03, 10, SCR-21, RPC-08, WEB-03, 04, 06,
12, 13, 17, 22, 23, 25, 31, JS-09, PLAY-13, DISP-05, LIB-22, 32 (animated WebP), LIB-33.

PLAY-13: the web player answers no to the Windows logoff question, as upstream's WMF player
does. It could delay a logoff and needs a check on a real one.

## Shared library, pipe and data format pass, 2026-12-17 23:40

14 rows: TYPE-02, 03, 04, APPR-01, FIRST-22, 23, SCR-30, THEME-04, 07, PKG-01, UPD-09, RPC-02,
PLAY-11, LIB-31. Written by Gemini 4 Neon. The manager read the whole diff, compared the link
rules with `WebContentUtil.cs`, and ran the workspace checks on an export of this commit.
The same pass adds the wire format of every settings field to RPC-05, 07 and 20.

Behaviour changed: YouTube links follow upstream for repeated, empty and `u=` parameters and
for old path forms; a stream link must be a full address; a wallpaper package that fails
half way no longer leaves its new folder behind.

Held because the app does not call the new code yet: PAUSE-07 (`is_on_battery_status`),
SCR-05 (`any_session_playing`), DESK-02 (`classic_worker_w`), LIB-50 to 52
(`WallpaperLibraryFactory::export`), APPR-04 (`pause_rule`), PKG-04
(`validate_and_resolve_path`). Also held: FIRST-26 (Edit rejects a `LivelyInfo.json` with a
byte order mark), APPR-03 (no test that `kill` does nothing), RPC-01 and UPD-03 (deliberate
differences of the fork), ML-04 (no comparison with the real model), and FIRST-25, INP-06,
WEB-03, WEB-04 (manual part). The places to connect are in `crates/lively-common/PROGRESS.md`.

Known difference: a Shadertoy link with more path after the id is refused; upstream accepts it.

## Core, interface, web player and ML pass, 2026-12-18 03:00

25 rows: ML-04, JS-09, DISP-11, TYPE-08, SET-85, APPR-03, TYPE-14, PLAY-12, LIB-28, UI-65,
UI-05, UI-46, APPR-04, LIB-50, LIB-51, LIB-52, PKG-09, UI-15, UI-31, UI-37, UI-41, UI-49,
LIB-54, SET-41, and FIRST-18 as an approved difference.

Written by Sonnet 5.5 (core, interface) and GPT 6.2 Sol (web player, sysinfo, ML, common).
The manager read every diff and ran format, strict Clippy and the tests of every changed crate
on an export of this commit, with the ignored core suites `rpc`, `playback` and `preview`, the
ignored audio suite and the MiDaS reference comparison.

- ML-04: `midas_depth_matches_upstream` compiles upstream's `MiDaS.cs` against the same model,
  ONNX Runtime 1.23.2 and Magick.NET 14.9.1 and compares the depth arrays: zero error on four
  pictures. `crates/lively-ml/tests/fetch-midas-reference.ps1` downloads the reference files
  with fixed hashes. The model input resize now matches Magick.NET's filter.
- DISP-11: the display-change body runs inside `Playback::deferred`, which closes the deferral
  on every path, errors included (`deferred_closes_on_every_path`).
- LIB-50 to 52: the interface's export calls `WallpaperLibraryFactory::export`; APPR-04: the
  add-rule path calls `ApplicationsRulesFactory::pause_rule`.
- UI-46: player paths follow the Rust layout (wmf and libvlcExt are both `Lively.Player.Media.exe`).

Approved differences (user decision): FIRST-18 keeps a saved wmf or winApi picture player when
mpv is missing. FIRST-19 will follow upstream (a saved `cef` becomes `webview2`); not done yet.

Partly done, the rest manual or in another crate: INP-03, INP-06, SCR-21, UI-10 (manual part),
DISP-20, SCR-14, SCR-05, PKG-04, DESK-12, RPC-08, START-21, TASK-04 to 09, TRAY-04, PKG-06, 07,
UPD-02, L10N-05, UI-11, PROP-26, UI-12, UI-21, UI-36, UI-39, WEB-03, 04, 20, 22, 23, 30, 32,
TYPE-05, TYPE-06, DESK-20, FIRST-25, 26, GAL-14, INST-07.

Fixed on the way: hidden web pages now get the current track when shown again; Shadertoy links
with more path after the id are accepted as upstream does; the two web player tests that failed
now and then (`real_webview_native_frame_scheduler_semantics`, `pause_stops_frames_and_media`)
had timing causes, now removed. Still flaky under load: `closing_input_leaves_no_process` and
`a_dead_render_process_is_reported`.

## Core and desktop follow-ups, 2026-12-18 04:30

3 rows: DESK-20, WEB-22, FIRST-19. Written by Sonnet 5.5. The manager read the diff and ran
format, strict Clippy, the core and desktop tests and the ignored core suites `web_create`,
`web_input`, `web_e2e`, `web_close`, `rpc`, `playback`, `preview`, `startup` and
`close_completion` on an export of this commit, with the real web player.

- DESK-20: core sends a reload to a web wallpaper right after attaching it, as upstream's
  `SetPlaybackPos(0)` after `TrySetWallpaperPerScreen` does; a second `loaded` from the same
  player is not a new event (upstream raises `Loaded` once). Cost: each web page loads twice at
  start, as upstream; a candidate for the performance stage.
- FIRST-19: a saved `cef` becomes `webview2` at load (user decision, follows upstream).
- WEB-22: the real page gets only the callbacks its arguments ask for (player test), and core
  passes each argument on its own (`metadata_opt_ins_reach_the_player_one_by_one`).

Partly done, manual part open: DESK-15, PAUSE-07, DESK-02, DESK-12, DESK-21, WEB-20, 23, 32,
TYPE-05, 06. FIRST-26 is done in code (Edit accepts a byte order mark); its check reads the
bundled wallpapers, which only the installed upstream app has, and was not rerun by the manager.

Known differences: `is_on_battery_status` in lively-common checks `BatteryFlag != 128`, which
upstream does not; the monitor uses upstream's logic directly. WEB-30 is not reachable any more
(a saved `cef` becomes `webview2`); waiting for the user's decision.

Test notes: the `web_e2e` and `close_completion` suites expect the watchdog in
`target-lively-cli/debug` next to the source; `web_e2e` failed once in seven runs under load.

## Core, web player, interface and installer pass, 2026-12-18 15:30

The orchestrator read every diff and ran the checks on a clean export of the working tree
(tree `c18cde65`): format and strict all-target Clippy for the workspace passed; `cargo test
--workspace` passed (835 tests, 0 failed). The ignored `lively-core` suites ran one at a time
with the real web player, media player and watchdog: 66 passed. `web_e2e` failed once only
because `LIVELY_WEB_PLAYER` was given with forward slashes (the test compares paths as text);
with a backslash path it passed three of three. `native_media::libvlc_video` and
`mpv_picture_video_and_crash_recovery` need the real libVLC and mpv and were not run. The web
player suite passed three runs in a row (the two tests listed as flaky on 2026-12-17 included).
Installer tests passed 16 of 16, including a compile with Inno Setup 6.7.3; the UI resource
tests passed 3 of 3. `Lively Wallpaper Rust` was not created under `%LOCALAPPDATA%`.

| Row | Evidence |
|---|---|
| DESK-09 | Core `desktop_core_stats_reports_real_desktop_layer_initialization_state` (a failed WorkerW setup keeps the core running with `is_core_initialized` false); UI `an_uninitialized_core_shows_the_workerw_error`. |
| DISP-20 | Core `every_close_variant_closes_only_what_it_names` (ignored suite): by display, type, library item and all, through the real RPC, with the watchdog record. |
| SCR-14 | Core `screensaver_windows_cover_each_display_rectangle_exactly` (ignored suite). |
| PKG-07 | Core `ui_path_follows_the_package_layout`. |
| START-21 | Core `startup_run_value_is_lively_rust_and_quoted_for_default_identity`. The Rust identity's value is `LivelyRust`; the replacement identity uses upstream's `Lively`. |
| UPD-02 | Core `update_schedule_repeats_after_30_minutes_on_error_and_12_hours_on_success`, through the shell's real timer with a fake clock and feed. |
| RPC-08 | Core `set_settings_applies_all_side_effects_at_once_through_test_seam`: startup, language, tray, taskbar, theme with UI restart, idle timer and volume in one call, with in-memory Run key, tray and taskbar. |
| PKG-04 | Common `validate_and_resolve_path_handles_packaged_junction_and_missing` (a directory junction stands in for package virtualisation; `\\?\` is stripped as in `PackageUtil.cs:111-113`). |
| UI-19 | Core `closing_ui_leaves_running_wallpapers_alive` (ignored suite). |
| FIRST-26 | Common `lively_info_json_round_trips_relative_absolute_and_url_with_bom_and_edits`, and `bundled_upstream_wallpaper_metadata_round_trips` run by the orchestrator on a temporary copy of the installed upstream `Bundle\wallpapers` (6 packages, read only; the copy was deleted). |
| LIB-22, LIB-32 | UI `animated_webp_asks_confirmation_then_converts_to_mp4` and the bulk import tests in `tests/imports.rs`; common `media_convert` tests. Approved difference: H.264 `.mp4` through Media Foundation instead of ffmpeg `.webm`. Decoding uses the Windows WebP codec. |
| TYPE-05, TYPE-06, TYPE-07, WEB-12, WEB-20, WEB-23, WEB-31, WEB-32, SET-46, SET-52 | Core `tests/web_real.rs` (6 tests, ignored suite) with the real web player and WebView2: local, webaudio and url types; audio spectrum with `--audio` (plays a quiet tone on the default output); per-display profiles with `CefDiskCache` (through the `--persistent-web-profile` test switch); the browser log; the debug port; pop-ups in the same view. WEB-31 also fixed a loop: an aborted navigation after a pop-up showed the error page again and again. |
| UI-01, UI-26, UI-45, UI-47 | UI window-limits test (875x875, minimum 700x700), `customise_title`, the keyboard-input notice and the web restart bar, in one `command_integration` test; UI `tests/settings_rpc.rs` for UI-47. |
| UI-23 | UI panic-log test: a panic is written to `UI\lively_ui_panic.txt`, which the log export includes. |
| UI-63, UI-64 | Core `wallpaper_preview_locks_close_while_loading_and_formats_title_on_resize` (ignored suite). |
| GAL-14, SCR-27, UI-53, LIB-33 | UI gallery placeholder and selected-download tests, screensaver display tests, `release_switch_progress_can_complete_fail_or_be_cancelled`, and the bulk import that continues after a broken package. |

Fixed on the way: mpv wallpapers ignored pause, resume, volume and reload (they were sent as
property messages); now they map to mpv's own commands, proven with the pure-Rust `fake_mpv`
example in `native_fixtures`. The core now ends a closed web host's browser processes and
waits for them before a restart, so a new host does not meet a locked profile.

Left open: UI-17 and LIB-56 (the interface took update status 2, which means "invalid", for
"downloading"; a fix is running), UI-20 (no test names it), PAUSE-07 and WMF-04 (a manual step
remains). The Windows Sandbox scripts `scripts/run-sandbox-tests.ps1` and
`scripts/sandbox-verify.ps1` have not run: Windows Sandbox is not enabled on this machine.

## Core settings, RPC and approved differences, 2026-12-18 16:30

Checked on a clean export of tree `922cf13e`: format, strict Clippy, the workspace tests, the
ignored core suites (without the two that need the real libVLC and mpv) and the installer tests.

| Row | Evidence |
|---|---|
| SET-04, SET-20, SET-27, SET-28, SET-40, SET-66, SET-81, SET-83, SET-84 | Core tests in `host.rs`, `shell.rs`, `wallpapers.rs` and `native_factory.rs` that drive each setting through the real `set_settings` handler and check its side effect; the first-run rules come from `initializer::first_run_plan`, which the startup path calls. |
| RPC-22 | Core `tests/preview.rs`: the preview request goes through the real RPC server and opens the preview window for the named wallpaper. |
| LIB-56 | UI `closing_asks_only_while_the_update_runs` and the wallpaper-download prompt test in the fake-core harness; status 2 ("invalid") no longer counts as downloading. |

Approved differences (user decision, 2026-12-18):

- RPC-01: the core keeps its own pipe name, so the rewrite and an installed upstream Lively can
  run side by side.
- UPD-03: the release check reads the fork's own releases.
- PROP-26: Customise saves each change as it happens, with no separate save step.
- UI-17: closing the interface during an app update does not ask "cancel download?". The update
  downloads in the core, so closing the window does not stop it.
- WEB-30: a saved `cef` engine setting becomes `webview2`; pages that upstream ran in CEF run in
  the Rust web host.

Partly proven, with a manual step left in `docs/MANUAL_CHECKS.md`: TRAY-04, DESK-02, DESK-12,
DESK-15, DESK-21, INP-03, INP-06, SCR-05, SCR-21, SET-08, LIB-40, THEME-03, TASK-04, TASK-05,
TASK-06, TASK-08, TASK-09, L10N-05, PKG-06, WEB-03, WEB-04, FIRST-25 and INST-07.

Installer size audit (uncompressed): the offline WebView2 runtime is 281.7 MiB and upstream does
not ship it; standalone VLC (179.7 MiB) and a byte-identical libVLC copy (136.4 MiB) are both
packed; mpv 63.5 MiB; VC++ runtime 18.0 MiB; ONNX 13.6 MiB; wallpapers 34.0 MiB; Rust programs
37.4 MiB. The next step is the WebView2 bootstrapper and a single VLC copy.

## Interface rows and RPC change events, 2026-12-18 17:10

Checked on a clean export of tree `139c90dc`: format, strict Clippy, the workspace tests and the
ignored core suites (without the two that need real libVLC and mpv).

| Row | Evidence |
|---|---|
| RPC-21 | Core `tests/rpc.rs` `change_streams_deliver_and_release_disconnected_subscribers`: all four change streams deliver repeatedly through the real RPC server, a cancelled subscriber is removed even while the core is idle, and a closed wallpaper sends the wallpaper-changed event. |
| UI-11 | UI `the_error_bar_and_the_runtime_bar_follow_the_core`: all 10 error categories from a fake core error event. |
| UI-20 | UI `core_lines_drive_the_window_one_by_one` through `follow_core_commands`, which `main()` uses for stdin. |
| UI-21 | UI `tests/start.rs` `starting_without_a_core_says_so_and_exits`; the core check now runs before the window is built. |
| UI-24 | UI `native_dialog_requests_wait_in_order` through the real `DialogQueue`. |
| UI-39 | UI `the_focus_rule_is_disabled_while_fullscreen_is_ignored`. |
| SET-08 | Core `initializer::first_run_plan` tests and UI `the_first_close_explains_the_tray_icon_and_ends_the_first_run`. |

Fixed on the way: turning animations off did not stop a card that was already playing (UI-36).
Still open: THEME-09, UI-10 and UI-36 need a person to look; UI-12 has no test of the failure
path; LIB-40 is proven only against the fake core.

## Automated verification update, 2026-12-18 20:15

Added test evidence for UI-12 and LIB-40. The ledger marks 570 of 789 rows verified. The manual checklist covers the 219 open rows.

| Row | Evidence |
|---|---|
| UI-12 | UI `the_error_bar_and_the_runtime_bar_follow_the_core` (both success restart path and failure-opens-`DOWNLOAD_URL` + opener-error notification via injectable `url_opener_fake` seam, break-once verified) and `webview::tests::the_install_button_downloads_and_runs_the_setup`. |
| LIB-40 | UI `real_core_edit_closes_playing_wallpaper_and_refreshes_tile` (real `Lively.exe` + headless Slint `MainWindow` closing the playing wallpaper, opening `WM LIBRARY_PREVIEW`, publishing `"After real edit"` on accept, and refreshing the live tile), `an_edit_reply_refreshes_the_library_title`, `a_cancelled_or_failed_edit_leaves_the_tile_as_it_was`, and Core `tests/preview.rs::successful_edit_publishes_title_and_brackets_busy_commands`. Fixed a real Windows path-comparison bug in `crates/lively-core/src/{commandline.rs, preview.rs, host.rs}` (`same_folder` case/separator/trailing-slash normalization) caught by the real-core UI edit test. The visible external-project confirmation dialog remains outside this headless check. |

Performance, installer, benchmark, and CI changes in this milestone:
- **Core (`lively-core`):** Windowless child spawning (`child.rs`), `WebHost` command draining before `stop_if_idle`, Duplicate `sync_pending` single-reload, no-op telemetry refresh skipping, and default `<app>/plugins/vlc` lookup for libVLC.
- **Web player (`lively-player-web`):** Default `--process-per-site` same-origin renderer sharing, concurrent `--multi` `CreateCoreWebView2Controller` startup, pipelined `Player::restore()`, and `MemoryUsageTargetLevel::Low` for covered/refused-suspend views.
- **GPU acceleration (`lively-ml`, `lively-common`):** CPU MiDaS inference reproduces the upstream depth maps. D3D11 `BGRA → NV12` and Media Foundation H.264 transcoding for animated WebP imports with pure-Rust WebP decode and software encode fallbacks.
- **Installer (`installer/`, `scripts/package.ps1`):** `1.90 MiB` Evergreen WebView2 bootstrapper, solid `lzma2/ultra64` compression, and `-SharedVlc` enabled by default; documented in `installer/SIZE_REPORT.md`.
- **Benchmarks (`bench/`):** Isolated rewrite runner (`bench/isolated.py` with real-RPC `importWallpaperSeconds`), `measure.ps1` negative context-switch delta guard, root-runnable Python unit tests, and consolidated `old-lively` vs. `lively-rs` comparison in `bench/RESULTS.md`.
- **CI (`.github/workflows/ci.yml`):** Automated Windows workflow running `cargo fmt`, strict `clippy`, workspace tests, and Python unit tests on `lively-rs`.
