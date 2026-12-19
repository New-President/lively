# Automated parity verification backlog

This backlog tracks the **161** open rows in [PARITY.md](PARITY.md) that can be
verified automatically without human visual/audio judgment or physical hardware.
The remaining **49** open rows require a human or physical hardware and live in
[MANUAL_CHECKS.md](MANUAL_CHECKS.md). Every row here stays `todo` in `PARITY.md`
until its automated check is implemented, executed, and reviewed in
[PARITY_VERIFIED.md](PARITY_VERIFIED.md).

| Tier | Open rows | Execution environment |
|---|---:|---|
| **Part 1 — Host-automated** | 78 | Isolated Rust unit/integration tests, headless Slint UI tests, private named pipes, loopback HTTP mocks, ISCC compile checks |
| **Part 2 — VM / Sandbox-automated** | 83 | Unattended guest runs inside Windows Sandbox (`scripts/run-sandbox-tests.ps1` / `scripts/sandbox-verify.ps1`) or disposable Windows 11 / 10 / 7 / MSIX VMs using Win32, UIA, `SendInput`, GSMTC publishers and silent Inno Setup |
| **Total automated open** | **161** | |

---

## Part 1: Host-automated checks (78 rows)

Run safely on a developer machine without touching `%LOCALAPPDATA%\Lively Wallpaper`,
the Windows Run key, or the live desktop wallpaper:

```powershell
cargo test --workspace --locked
python -m unittest discover -s installer/tests -p "test_*.py" -v
```

### 1.1 Isolated core, first run, RPC & CLI (4 rows)

| ID | Target crate | Automated check |
|---|---|---|
| **FIRST-01** | `lively-core` | Integration test: launch isolated core with empty data directory and staged bundle; assert splash window opens while installing and closes on completion. |
| **RPC-14** | `lively-core` | Integration test: call `PreviewWallpaper` over isolated RPC pipe with UI visible and hidden; assert preview window spawns centred on UI HWND or work area. |
| **SCR-32** | `lively-ui` | UI test: open Control Panel Screensaver tab against isolated core; change running wallpaper and display list and assert screensaver preview tiles refresh. |
| **CLI-40** | `lively-core` | Integration test: pass `screensaver --preview <hwnd>` to isolated core with a test child host HWND; assert preview child window attaches and closes when host destroys. |

### 1.2 UI window state, navigation, dialogs & controls (33 rows)

| ID | Target crate | Automated check |
|---|---|---|
| **UI-03** | `lively-ui, lively-common` | UI test: move and resize UI window against isolated profile, close and relaunch; assert saved bounds restore from settings. |
| **UI-04** | `lively-ui` | UI test: traverse Library, Gallery, Updates and Settings (General, Performance, Wallpaper, Screensaver, System) plus Back; assert active route state at each step. |
| **UI-06** | `lively-ui` | UI test: open Add Wallpaper, Control Panel, Settings and footer overflow menu; assert Theme, Help and About items are present and open their targets. |
| **UI-07** | `lively-ui` | UI test: inspect main navigation footer model and widget tree; assert account and sign-in controls remain hidden. |
| **UI-08** | `lively-ui` | UI test: enter title substring in Library search and switch pages; assert filtered tile list and per-page search placeholder text. |
| **UI-14** | `lively-ui` | UI test: start picking a screensaver wallpaper from Control Panel; assert selection-only bar is visible and normal actions are suppressed. |
| **UI-16** | `lively-ui` | UI test: close UI window on a fresh profile with `IsFirstRun=true`; assert 4-second tray-help state triggers before exit and `IsFirstRun` persists as false. |
| **UI-18** | `lively-ui` | UI test: trigger window close while a modal confirmation dialog is open; assert the dialog and main window remain open. |
| **UI-25** | `lively-ui` | UI test: configure two virtual displays with Ask Which Screen enabled; assert choose-display dialog shows display map, Cancel returns none, and clicking a display returns its ID. |
| **UI-27** | `lively-ui` | UI test: open Control Panel; switch between Wallpaper and Screensaver tabs, open inner customise page, and assert Back returns to the tab. |
| **UI-28** | `lively-ui` | UI test: start picking a screensaver wallpaper from Control Panel and cancel; assert Control Panel hides during selection and reopens afterwards. |
| **UI-29** | `lively-ui` | UI test: switch Per Display, Span and Duplicate segmented controls on Control Panel Wallpaper tab and invoke Customise and Close; assert RPC commands match each layout. |
| **UI-33** | `lively-ui` | UI test: inspect display map selection and layout geometry across Per Display, Span and Duplicate modes; assert only Per Display allows tile selection. |
| **UI-34** | `lively-ui` | UI test: set audio output to all displays in General; assert disabled display map exposes 0.25 opacity state. |
| **UI-35** | `lively-ui` | UI test: change startup, hide tray icon, UI animations, theme, language, audio and wallpaper folder on General, reopen UI against isolated profile; assert saved values reload. |
| **UI-38** | `lively-ui` | UI test: with two virtual displays on General, toggle audio between all displays and a specific display; assert saved audio display ID persists. |
| **UI-40** | `lively-ui` | UI test: toggle battery, power-saving, remote-desktop, lock-screen restart, pause scope and algorithm on Performance and activate wiki link; assert persisted settings and wiki URI. |
| **UI-42** | `lively-ui, lively-common` | UI test: open app picker with injected/running visible non-UWP windows; assert entries are sorted by name with icon handles. |
| **UI-43** | `lively-ui` | UI test: invoke app picker browse handler with a test executable path; assert executable is selected for the rule. |
| **UI-44** | `lively-ui` | UI test: change desktop picture/fit, input mode, video player, hardware decoding, colour management, web player, visualizer device and app music exclusion on Wallpaper; assert saved fields. |
| **UI-48** | `lively-ui, lively-sysinfo` | UI test: open visualizer audio device list with mocked/enumerated outputs; assert first entry is Default with active device name followed by outputs with icons. |
| **UI-50** | `lively-ui` | UI test: verify Screensaver idle wait choices (Off, 1, 2, 3, 5, 10, 15, 20, 25, 30, 45, 60, 120 min), lock, fade-in, volume persistence and Windows screensaver launcher call. |
| **UI-51** | `lively-ui, lively-ipc` | UI test: press System > Debug against isolated core; assert RPC open-log-viewer command is sent and log viewer opens. |
| **UI-52** | `lively-ui, lively-common` | UI test: trigger Export logs to a temp folder; assert archive matches `lively_log_yyyyMMdd_HHmmss.zip` and extracts valid logs. |
| **UI-54** | `lively-ui` | UI test: point Updates page at loopback fake release feed (current, available, error, slow download); assert version/channel suffix, states, progress and Install action. |
| **UI-55** | `lively-ui, lively-player-web` | UI test: open Updates changelog against local test server; assert theme/channel URL, context menu and DevTools disabled, and `target=_blank` routed to URL opener. |
| **UI-57** | `lively-ui` | UI test: inspect About page contributor list and activate attribution, licence, privacy and website links; assert expected target URIs. |
| **UI-58** | `lively-ui` | UI test: activate Help page website, wiki, discussions, source code and Common Problems links; assert expected target URIs. |
| **UI-60** | `lively-ui, lively-core` | Integration test: trigger Debug log viewer twice against core with >1000 log lines; assert single instance, 1000-line cap, and live append. |
| **UI-66** | `lively-ui` | UI test: paste >100-char strings into title/author and >5000-char string into description in import preview; assert lengths clamp to 100 and 5000. |
| **UI-67** | `lively-ui, lively-core` | Integration test: start import preview with UI visible and hidden; assert topmost style, centering over UI or screen, and taskbar progress state during capture. |
| **UI-68** | `lively-ui` | UI test: trigger message, confirm, text-input, wait and progress dialogs across error, project confirm, exe args, channel cancel and first-run tray help flows; assert upstream titles and buttons. |
| **TASK-03** | `lively-ui` | UI test: render Settings > System taskbar section with mocked Windows 10 OS version; assert all 7 modes, default None, on-hold note and upstream issue URI. |

### 1.3 Settings, theme persistence & localisation (10 rows)

| ID | Target crate | Automated check |
|---|---|---|
| **SET-58** | `lively-core, lively-ui` | UI test: select each `SystemTaskbarTheme` value on Settings > System with mocked Windows 10 version; assert default `none` and saved value in `Settings.json`. |
| **SET-75** | `lively-ui` | UI test: select a custom picture theme, restart UI against isolated profile; assert `ApplicationThemeBackgroundPath` reloads and selects the folder. |
| **SET-76** | `lively-ui` | UI test: select Default, Dynamic, custom theme and load legacy `default_acrylic` profile; assert `ApplicationThemeBackground` value and background kind mapping. |
| **THEME-01** | `lively-ui` | UI test: pick System, Light and Dark on Appearance and restart UI against isolated profile; assert `ApplicationTheme` persists and reselects. |
| **THEME-09** | `lively-ui` | Unit test: fake settings; UI test: select a custom theme and assert `ApplicationThemeBackground`, folder path and window background image update immediately. |
| **THEME-12** | `lively-ui` | UI test: open context menu on user and built-in themes; assert user theme invokes Explorer open-folder and built-in themes hide open and delete. |
| **THEME-13** | `lively-ui` | UI test: click accent-colour link on Appearance; assert `ms-settings:colors` URI is launched. |
| **THEME-19** | `lively-ui` | UI test: select Dynamic theme, emit wallpaper-changed events from isolated core and reopen UI; assert background tracks active wallpaper on change and launch. |
| **L10N-04** | `lively-ui` | UI test: switch `Language` to `ja-JP` and back to `en-US` while UI is open; assert page names, search placeholder and active page strings update immediately. |
| **L10N-09** | `lively-ui` | UI test: activate translation-help link on Settings > General; assert translation help URI is launched. |

### 1.4 Wallpaper property controls (6 rows)

| ID | Target crate | Automated check |
|---|---|---|
| **PROP-02** | `lively-models, lively-ui` | UI test: load controls with help text in Customise panel; assert every control exposes its matching tooltip string. |
| **PROP-08** | `lively-models, lively-ui` | UI test: enter long text into `textbox` property control; assert wrapping/scroll state and saved string value. |
| **PROP-12** | `lively-models, lively-ui` | UI test: open `LivelyProperties.json` containing unknown control type `foo`; assert panel shows parse error text and Common Problems wiki URI. |
| **PROP-13** | `lively-ui` | UI test: open empty `{}` `LivelyProperties.json`; assert panel displays "No control(s) defined." and interaction guide URI. |
| **PROP-21** | `lively-ui` | UI test: step slider value during drag in Customise panel against isolated core; assert live `SetProperty` IPC messages fire before release. |
| **PROP-31** | `lively-ui` | UI test: open folder dropdown containing a PNG and a video; assert both names, PNG image source, and video shell thumbnail cached under `temp\folderDropdown\<wallpaper folder>`. |

### 1.5 Library, import, preview & export (18 rows)

| ID | Target crate | Automated check |
|---|---|---|
| **LIB-12** | `lively-ui` | UI test: exercise Add Wallpaper URL drop, single/multi file drop, file picker filters, URL input and Create button; assert each enters its matching import flow. |
| **LIB-15** | `lively-ui` | UI test: drop URL, single file, multiple files and unsupported file on Library page; assert apply, bulk import and error dialog routes. |
| **LIB-17** | `lively-ui` | UI test: import a single PNG; assert choice prompt offers open as-is or create depth wallpaper. |
| **LIB-20** | `lively-ui` | UI test: import a >10 MiB valid wallpaper ZIP; assert progress indicator and file name appear during extraction. |
| **LIB-23** | `lively-ui` | UI test: import a harmless `.exe` and enter launch arguments; assert `Arguments` field is saved in `LivelyInfo.json`. |
| **LIB-24** | `lively-ui` | UI test: import an HTML/exe project folder with nested files; assert confirmation dialog renders a 2-level folder tree before copying. |
| **LIB-27** | `lively-core, lively-ui` | Integration test: import a test video against isolated core; assert preview opens with editable title, description, author and website saved on confirm. |
| **LIB-30** | `lively-ui` | UI test: complete single file and URL imports with a target display selected; assert `SetWallpaper` RPC targets that display. |
| **LIB-38** | `lively-ui` | UI test: during active preview capture, attempt move, resize, cancel and close actions; assert progress remains visible and dialog stays locked until capture finishes. |
| **LIB-39** | `lively-ui` | UI test: press Esc in import preview before capture; assert preview closes and import is cancelled without adding to library. |
| **LIB-41** | `lively-ui` | UI test: inspect Library tile menu for customisable, non-customisable and downloading tiles; assert all 8 actions, Customise disabled without properties, and no menu while downloading. |
| **LIB-42** | `lively-ui` | UI test: click a Library tile with one display vs two displays in Per Display mode; assert immediate apply on primary vs display-chooser prompt. |
| **LIB-43** | `lively-ui` | UI test: enable `RememberSelectedScreen` with secondary display remembered and click tile; assert apply skips chooser and grid marks that display's item. |
| **LIB-44** | `lively-ui` | UI test: invoke Set as Wallpaper from tile menu with `RememberSelectedScreen` on and off; assert target display matches click/remember rules. |
| **LIB-45** | `lively-ui, lively-core` | UI test: invoke Preview from Library tile menu on a web wallpaper against isolated core; assert separate preview window opens. |
| **LIB-46** | `lively-ui` | UI test: invoke Show on Disk for a file-based item and a URL/stream item; assert Explorer command selects the local file vs opens the item folder. |
| **LIB-47** | `lively-ui` | UI test: open About for an installed item and an external item; assert title, description, type, author, source link, and folder size only for installed. |
| **LIB-53** | `lively-ui` | UI test: export a library item to ZIP; assert valid archive is written and Explorer launcher is called with `/select,<zip>`. |

### 1.6 Gallery, depth ML, Store link & installer metadata (7 rows)

| ID | Target crate | Automated check |
|---|---|---|
| **GAL-10** | `lively-ui` | UI test: trigger Gallery sign-in against loopback endpoint returning access denied; assert error dialog shows failure and Close button. |
| **GAL-21** | `lively-ui` | UI test: open Share dialog for a library item; assert Export ZIP is enabled and Upload and Copy Link are disabled. |
| **ML-02** | `lively-ui` | UI test: start MiDaS model download against loopback server, cancel once and force offline/HTTP error once; assert clean cancel and error state with wiki URI. |
| **ML-07** | `lively-ui, lively-ml` | Integration test: run depth wallpaper creation with staged MiDaS model and template against isolated core; assert input/depth previews, disabled buttons during inference, and added/applied result. |
| **PKG-10** | `lively-ui` | UI test: trigger Store update action with packaged flag enabled; assert Store URI for product `9NTM2QC6QWS7` is launched instead of downloader. |
| **INST-02** | `installer (no crate)` | Integration test: compile `installer/lively.iss` with ISCC and verify compiled setup metadata enforces `MinVersion=10.0.18362`. |
| **INST-12** | `installer (no crate)` | Integration test: compile `installer/lively.iss` and verify output filename `lively_installer.exe` matches `lively-core` updater asset matcher against a fake release JSON. |

---

## Part 2: VM / Sandbox-automated checks (83 rows)

Run unattended inside Windows Sandbox or disposable VMs (never on a live desktop
profile). Guest Rust tests that touch the real desktop, Explorer, registry, or
shell must remain `#[ignore]` on host runs per [AGENT_RULES.md](AGENT_RULES.md).

```powershell
pwsh -File scripts/run-sandbox-tests.ps1 -PackageDirectory 'dist\<staged-folder>'
```

Environment coverage required across Part 2:

- **Windows 11 24H2+ Sandbox / VM:** core startup errors, tray automation, raised desktop (`DESK-04/05/10/11/12/17`), input forwarding, GSMTC now-playing, screensaver automation, and silent Inno Setup / upstream upgrade (`INST-*`, `FIRST-25`).
- **Multi-virtual-display VM (2 displays, secondary at negative X):** `TRAY-06`, `DESK-21`, `DESK-22`, `INP-06`, `SCR-12`, `SCR-13`, `PROP-37`.
- **Windows 10 VM (single & dual display, plus clean 1903 snapshot):** `DESK-02`, `DESK-23`, `DESK-26`, `TASK-11`, `TASK-12`, `INST-13`, `SCR2-09`.
- **Windows 7 VM:** `DESK-06`.
- **No-WebView2 VM / Sandbox:** `WEB-25`, `UI-56`.
- **Windows 10 22H2 MSIX VM:** `WEB-26`, `SCR2-08`, `PKG-02`, `PKG-03`, `PKG-05`, `PKG-08`.

### 2.1 Core startup errors, lifecycle, watchdog, elevation & upgrade (12 rows)

| ID | Target crate | Automated check |
|---|---|---|
| **START-04** | `lively-core` | VM/Sandbox automated: hold single-instance mutex without pipe server, launch `Lively.exe`, assert message box text "Failed to communicate with Core" via UIA/Win32 hook. |
| **START-11** | `lively-core` | VM/Sandbox automated: deny write ACL on disposable data dir, launch `Lively.exe`, assert startup error message box and non-zero exit. |
| **START-13** | `lively-core` | VM/Sandbox automated: run silent upgrade with Restart Manager against running `Lively.exe` and `/NOAUTOLAUNCH`; assert `WM_QUERYENDSESSION` clean exit and RM relaunch in setup/core logs. |
| **START-15** | `lively-core` | VM/Sandbox automated: apply wallpaper with missing source file with UI closed then open; assert 4s "Error" tray balloon fires only when UI is closed. |
| **START-16** | `lively-core` | VM/Sandbox automated: run `Lively.exe screensaver --showExclusive true` with no running core, inject mouse input via `SendInput`; assert no desktop wallpaper restored, no fade, and core exits on stop. |
| **START-22** | `lively-core` | VM/Sandbox automated: set `ApplicationTheme=Auto`, toggle Windows `AppsUseLightTheme` registry + `WM_SETTINGCHANGE`; assert core and tray menu follow light/dark change. |
| **START-25** | `lively-core` | VM/Sandbox automated: quit core with wallpapers running; assert all player processes exit, desktop refreshes, RPC pipe closes and tray icon is removed. |
| **FIRST-25** | `lively-models, lively-common` | Unit test: round-trip files captured from upstream; VM/Sandbox automated: upgrade upstream 2.2.1.0 with saved `WallpaperLayout.json` and `AppRules.json` and assert both wallpapers and app rules take effect. |
| **WDOG-06** | `lively-watchdog` | VM/Sandbox automated: terminate `Lively.exe` abruptly while video wallpaper runs; assert `Lively.Watchdog.exe` closes player and refreshes desktop. |
| **RUN-06** | `lively-core` | VM/Sandbox automated: rename staged `Lively.UI.exe`, request UI launch from running core; assert error message box contains launch failure. |
| **LIB-14** | `lively-ui` | VM/Sandbox automated: launch core and UI elevated as administrator, open Add Wallpaper; assert drag-and-drop warning is shown and browse opens classic Win32 dialog. |
| **LIB-29** | `lively-core, lively-ui` | VM/Sandbox automated: trigger video import preview in guest and inspect tray icon + UI busy flags while preview is active and after close. |

### 2.2 Tray icon, menu & diagnostics (14 rows)

| ID | Target crate | Automated check |
|---|---|---|
| **TRAY-01** | `lively-core` | VM/Sandbox automated: inspect `NOTIFYICONDATA` / `Shell_TrayWnd` tooltip text for running core; assert "Lively Wallpaper". |
| **TRAY-02** | `lively-core` | VM/Sandbox automated: post double-click to tray icon message handler / UIA invoke; assert `Lively.UI.exe` launches. |
| **TRAY-03** | `lively-core` | VM/Sandbox automated: toggle `SysTrayIcon` via RPC/UI and query notification area presence; assert icon hides and reappears immediately. |
| **TRAY-04** | `lively-core` | Unit test: menu model order; VM/Sandbox automated: open tray popup menu in guest and inspect Win32 `HMENU` item order and separators. |
| **TRAY-05** | `lively-core` | VM/Sandbox automated: invoke "Open Lively" tray menu item with UI closed and already open; assert UI launches or comes to foreground. |
| **TRAY-06** | `lively-core` | VM/Sandbox automated: with wallpapers running on two virtual displays, invoke "Close wallpapers" from tray; assert all player processes exit. |
| **TRAY-08** | `lively-core` | VM/Sandbox automated: run `Livelycu.exe app --play false` then `true`; assert Pause menu item checked state and grey vs regular tray icon. |
| **TRAY-13** | `lively-core, lively-ui` | VM/Sandbox automated: invoke tray "Customise wallpaper" with UI closed and open; assert `--trayWidget` launches or activates customise panel. |
| **TRAY-17** | `lively-core, lively-ui` | VM/Sandbox automated: point core at loopback release feed with newer version, inspect tray update item enabled state and invoke it; assert UI opens Updates page. |
| **TRAY-20** | `lively-core` | VM/Sandbox automated: invoke tray "Report bug" twice; assert single diagnostic window HWND exists and comes to foreground. |
| **TRAY-21** | `lively-core` | VM/Sandbox automated: invoke tray "Exit" with UI open; assert both `Lively.UI.exe` and `Lively.exe` exit cleanly. |
| **TRAY-24** | `lively-core` | VM/Sandbox automated: change `Language` setting while running, inspect tray popup `HMENU` labels; assert immediate re-localisation. |
| **TRAY-25** | `lively-core` | VM/Sandbox automated: exit core and query `Shell_TrayWnd` notification icons; assert no orphaned tray icon remains. |
| **UI-59** | `lively-ui, lively-core` | VM/Sandbox automated: open diagnostics window, verify ~300x250 single instance and exercise Export Logs, Debug Log, Report bug URI and grid toggle. |

### 2.3 Desktop layer, WorkerW, WinAPI picture, pause, input & now playing (28 rows)

| ID | Target crate | Automated check |
|---|---|---|
| **PIC-01** | `lively-core` | VM/Sandbox automated: apply PNG with `PicturePlayer=winApi`; assert `IDesktopWallpaper::GetWallpaper` matches PNG on target monitor with no player process. |
| **PIC-02** | `lively-core` | VM/Sandbox automated: close `winApi` picture wallpaper; assert `IDesktopWallpaper::GetWallpaper` still returns the applied PNG. |
| **PIC-03** | `lively-core` | VM/Sandbox automated: open DWM thumbnail preview of a running wallpaper; assert live DWM thumbnail registration and no second player process. |
| **WEB-13** | `lively-player-web` | VM/Sandbox automated: enable mouse forwarding, click `target=_blank` link on desktop web wallpaper via `SendInput`; assert registered test browser handler receives URL. |
| **WEB-25** | `lively-core, lively-player-web` | VM/Sandbox automated: run on VM/Sandbox without WebView2 Runtime (or empty runtime folder) and apply local HTML; assert player reports "WebView2 not found". |
| **WEB-26** | `lively-core, lively-common` | VM/Sandbox automated: in MSIX VM, apply local web wallpaper and inspect player argv; assert paths resolve under `Packages\<family>\LocalCache\Local\Lively Wallpaper`. |
| **DESK-02** | `lively-core, lively-common` | Unit test: window-tree search over a fake tree; VM/Sandbox automated: on Windows 10 VM, apply wallpaper and assert parent HWND is WorkerW after `SHELLDLL_DefView`. |
| **DESK-04** | `lively-core` | VM/Sandbox automated: on Windows 11 24H2+ Sandbox/VM, apply wallpaper and assert WorkerW is a child of Progman. |
| **DESK-05** | `lively-core` | VM/Sandbox automated: on Windows 11 24H2+ Sandbox/VM, assert wallpaper is layered (`WS_EX_LAYERED` alpha 255) child of Progman below `SHELLDLL_DefView` and desktop hit-test reaches icons. |
| **DESK-06** | `lively-core` | VM/Sandbox automated: on Windows 7 VM, apply wallpaper and assert WorkerW is hidden and wallpaper parent HWND is Progman. |
| **DESK-10** | `lively-core` | VM/Sandbox automated: trigger Windows wallpaper/theme change while wallpaper runs; assert WorkerW replacement is detected and wallpaper reattaches (raised) or restarts (classic). |
| **DESK-11** | `lively-core` | VM/Sandbox automated: kill and restart `explorer.exe` in Windows Sandbox/VM; assert `TaskbarCreated` with new PID restores running wallpapers. |
| **DESK-12** | `lively-core` | Unit test: handler with the same pid; VM/Sandbox automated: broadcast `TaskbarCreated` or change DPI without changing `explorer.exe` PID and assert player PID stays unchanged. |
| **DESK-17** | `lively-core` | VM/Sandbox automated: enable Windows High Contrast via `SystemParametersInfo`, launch core, assert high-contrast warning in log and wallpaper still applies. |
| **DESK-21** | `lively-core` | Unit test: coordinate mapping; VM/Sandbox automated: on 2-virtual-display VM with secondary monitor left of primary (negative X), assert wallpaper `GetWindowRect` matches each monitor. |
| **DESK-22** | `lively-core` | VM/Sandbox automated: on 2-virtual-display VM in Span mode, assert single wallpaper HWND covers full virtual desktop bounds. |
| **DESK-23** | `lively-core` | VM/Sandbox automated: on classic desktop VM with `DesktopAutoWallpaper` off, apply and close video; assert player exits and desktop redraws cleanly. |
| **DESK-24** | `lively-core` | VM/Sandbox automated: enable `DesktopAutoWallpaper`, apply video, wait for load and quit; assert `IDesktopWallpaper::GetWallpaper` points to captured frame image. |
| **DESK-26** | `lively-core` | VM/Sandbox automated: on Windows 10 VM with Wallpaper taskbar theme, apply two differently coloured wallpapers and assert taskbar accent colour updates from primary wallpaper. |
| **DISP-21** | `lively-core` | VM/Sandbox automated: toggle grid overlay from diagnostics, verify click-through `WS_EX_TRANSPARENT` overlay HWNDs exist per display and destroy when toggled off. |
| **PAUSE-23** | `lively-core` | VM/Sandbox automated: set focused/maximised pause policy, maximise then restore a guest test window; assert player log records pause and automatic resume. |
| **INP-02** | `lively-core` | VM/Sandbox automated: enable mouse forwarding, move cursor over desktop web fixture via `SendInput`; assert page receives mouse coordinates while behind icons. |
| **INP-03** | `lively-core` | Unit test: foreground classes; VM/Sandbox automated: focus desktop vs test editor window and send keys/clicks; assert wallpaper receives input only when desktop is focused. |
| **INP-06** | `lively-core, lively-common` | Unit test: lParam bits; VM/Sandbox automated: enable keyboard forwarding on 2-virtual-display VM in Per Display and Span modes, send keys over desktop; assert scan code and key state arrive on target fixture. |
| **INP-09** | `lively-core` | VM/Sandbox automated: with mouse forwarding on, send `MOUSEEVENTF_WHEEL` over scrollable desktop web fixture; assert `scrollTop` remains 0. |
| **INP-10** | `lively-core` | VM/Sandbox automated: disable `InputForward`, start screensaver and send key via `SendInput`; assert screensaver exits. |
| **NP-01** | `lively-sysinfo` | VM/Sandbox automated: publish two tracks with distinct title, artist and thumbnail via a WinRT GSMTC test publisher; assert now-playing wallpaper receives both updates. |
| **NP-03** | `lively-sysinfo` | VM/Sandbox automated: close the GSMTC test publisher session; assert now-playing wallpaper receives null track payload. |

### 2.4 Screensaver & screensaver stub (9 rows)

| ID | Target crate | Automated check |
|---|---|---|
| **SCR-05** | `lively-core, lively-sysinfo` | Unit test: decision function; VM/Sandbox automated: run GSMTC test publisher through idle timeout, then stop it; assert screensaver suppresses during playback and starts after. |
| **SCR-09** | `lively-core` | VM/Sandbox automated: start screensaver with empty layout; assert black HWND covers full virtual desktop bounds. |
| **SCR-12** | `lively-core` | VM/Sandbox automated: on 2-virtual-display VM with Span layout, start screensaver; assert single window spans virtual desktop. |
| **SCR-13** | `lively-core` | VM/Sandbox automated: on 2-virtual-display VM with Duplicate layout, start screensaver; assert matching wallpaper windows cover both displays. |
| **SCR-17** | `lively-core` | VM/Sandbox automated: trigger idle fade-in and send mouse move, button click and key press on separate runs during fade; assert each cancels start. |
| **SCR-18** | `lively-core` | VM/Sandbox automated: start screensaver and query `GetCursorPos` / cursor visibility; assert cursor moves off-screen. |
| **SCR-19** | `lively-core` | VM/Sandbox automated: start screensaver and inject mouse move, mouse click and key press on separate runs via `SendInput`; assert each dismisses screensaver. |
| **SCR2-08** | `lively-screensaver` | VM/Sandbox automated: in MSIX VM with no Inno install, run `Lively.scr` with package stopped then running; assert activation of `12030rocksdanister.LivelyWallpaper_97hta09mmv6hy!App` only when running. |
| **SCR2-09** | `lively-screensaver` | VM/Sandbox automated: copy standalone `Lively.scr` to `System32` on clean VM, verify file size (few KiB target) and invoke `/p` without missing-runtime error. |

### 2.5 Settings, theme, taskbar, localisation, fallback UI & tray widget in guest (10 rows)

| ID | Target crate | Automated check |
|---|---|---|
| **SET-03** | `lively-core, lively-ui` | VM/Sandbox automated: switch `Language` via UI/RPC and verify UI strings, tray `HMENU` labels and translated wallpaper metadata update at once. |
| **SET-42** | `lively-core, lively-ui` | VM/Sandbox automated: verify `SysTrayIcon` defaults to true and toggling updates live tray icon presence. |
| **SET-55** | `lively-core, lively-ui, lively-player-web` | VM/Sandbox automated: set `ApplicationTheme` to Dark, Light and Auto while toggling Windows theme; assert UI palette, tray theme and web `prefers-color-scheme` match. |
| **SET-57** | `lively-core, lively-ui` | VM/Sandbox automated: toggle `DesktopAutoWallpaper` on, apply wallpaper and assert Windows desktop background updates to captured frame. |
| **PROP-37** | `lively-ui` | VM/Sandbox automated: on scaled display, invoke tray Customise with UI closed; assert window rect is at primary work area bottom-right (375 DIP wide, 75% height) and UI exits on close. |
| **THEME-03** | `lively-core, lively-ui` | Integration test: send the changed setting and assert a restart command; VM/Sandbox automated: switch Light/Dark with UI open and assert new UI PID launches with updated theme. |
| **TASK-11** | `lively-core` | VM/Sandbox automated: on 2-monitor Windows 10 VM, assert accent policy applies to `Shell_TrayWnd` and `Shell_SecondaryTrayWnd` and re-applies on 500 ms timer after Start opens/closes. |
| **TASK-12** | `lively-core` | VM/Sandbox automated: on Windows 10 VM, set `SystemTaskbarTheme` to None and quit core; assert `WM_DWMCOMPOSITIONCHANGED` restores normal taskbar accent. |
| **L10N-05** | `lively-core` | Unit test: injected language list; VM/Sandbox automated: set preferred Windows UI language distinct from regional format with empty `Language` setting; assert core/tray resolve UI language. |
| **UI-56** | `lively-ui` | VM/Sandbox automated: on VM without WebView2 Runtime, open Updates page; assert fallback message and install-runtime button render. |

### 2.6 MSIX packaged VM automation (4 rows)

| ID | Target crate | Automated check |
|---|---|---|
| **PKG-02** | `installer (no crate)` | VM/Sandbox automated: inspect built MSIX `AppxManifest.xml` (identity `12030rocksdanister.LivelyWallpaper`, fullTrust, MinVersion `10.0.17763`) and upgrade upstream Store install preserving library. |
| **PKG-03** | `lively-common` | VM/Sandbox automated: on Windows 10 22H2 MSIX VM, apply web wallpaper and desktop picture; assert resolved paths under `Packages\<family>\LocalCache\Local\Lively Wallpaper`. |
| **PKG-05** | `lively-core, lively-player-web` | VM/Sandbox automated: on Windows 10 22H2 MSIX VM, apply web wallpaper and assert WebView2 user-data and temp directories reside in resolved package-local path. |
| **PKG-08** | `lively-ui` | VM/Sandbox automated: in MSIX VM, trigger Show on Disk on local wallpaper and verify resolved path passed to Explorer launcher. |

### 2.7 Installer VM automation (6 rows)

| ID | Target crate | Automated check |
|---|---|---|
| **INST-01** | `installer (no crate)` | VM/Sandbox automated: run `lively_installer.exe` silently in default per-user mode (non-elevated) and `/ALLUSERS` mode (elevated) on clean snapshots; assert install paths end in `Lively Wallpaper`. |
| **INST-03** | `installer (no crate), lively-core` | VM/Sandbox automated: hold single-instance mutex `LIVELY:DESKTOPWALLPAPERSYSTEM` and run setup/uninstall; assert both refuse or wait until mutex is released. |
| **INST-08** | `installer (no crate)` | VM/Sandbox automated: run silent install with `/TASKS=desktopicon` and `/TASKS=!desktopicon` on clean snapshots; assert Start menu entry always exists and desktop shortcut matches task. |
| **INST-10** | `installer (no crate)` | VM/Sandbox automated: run silent install on clean snapshots without and with `/NOAUTOLAUNCH`; assert `Lively.exe` auto-launches only without the switch. |
| **INST-11** | `installer (no crate), lively-core` | VM/Sandbox automated: launch `/SILENT /CLOSEAPPLICATIONS /RESTARTAPPLICATIONS` while core is running/quitting; assert setup waits for exit and completes without prompts. |
| **INST-13** | `installer (no crate)` | VM/Sandbox automated: on clean Windows 10 1903 VM without manual downloads, run silent setup and apply one sample wallpaper of each supported type. |
