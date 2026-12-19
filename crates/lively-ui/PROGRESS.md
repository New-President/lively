# lively-ui implementation checkpoint

## 2026-12-17 evidence pass (property panel, display choice, themes)

- TASK-02: the taskbar section follows `taskbar_theme_supported_in` (older than 10.0.22621.1343, as
  `lively_shell::taskbar::supported`) with the real four-part version including the update revision.
  This deliberately follows the documented limit, not .NET's revision of 0, so the UI offers the
  setting exactly when the core honours it. The UBR is read like the core does (a missing value is 0).
- PROP-35: every file of a folder control can be deleted (`Delete...` opens the list, each file has its
  own Delete), selected or not; the selected one keeps the next/previous rule.
- Fixed differences: the unsupported-control error text (PROP-12), the display used by a library click
  when "remember the selected screen" is off and nothing can be chosen (SET-71), `--trayWidget` before
  `--appUpdate` (UI-22), and `open_target` no longer opens Explorer with an empty path.
- New tests: tests/property_messages.rs, `property_files.rs` (2), `settings_controls.rs`
  `buttons_and_links_*`, `view_models.rs` `start_flags_*`, settings_environment unit tests and six window
  tests in main.rs. Rows and what is still manual: ../../docs/PARITY_EVIDENCE.md.

## 2026-12-17 depth wallpaper and library checkpoint

- Gallery image caching uses the resolved profile's identity-specific temp
  directory. An injected profile keeps its cache inside its own root.
- The import picture choice and the Create route in Add wallpaper open the depth
  page. It decodes the preview off-thread, offers the MiDaS model when missing,
  and uses an HTTPS-only streaming client on a worker. Cancelling a transfer
  stops blocked reads and leaves the dialog available to retry. ONNX Runtime is
  loaded only on Continue. The localized template description and the core's
  settings version are passed to the generator. When the core omits its version,
  the UI uses the shared default application version. The generated item stays outside
  the scan folders until the depth preview has been shown, then follows the
  normal Created reply to refresh the library and apply to the selected display.
- The library reports bad folders to the runner's stderr, preserves explicit empty metadata
  translations, uses linguistic title sorting on Windows, and treats a blank
  search as no filter. The native picker exposes the upstream lists by type.
  Opening Add wallpaper reads the saved URL and completing the URL operation
  refreshes the UI's saved settings.
- The depth view is an in-window Slint page without the WinUI acrylic and
  background animation. On success it shows the depth preview immediately
  before the 1.5-second preview interval. ONNX Runtime's loaded library remains
  available to the process after first inference, while the model session is
  dropped. The download follows the upstream latest-release asset selection
  without an independent publisher checksum. The native picker remains classic
  for ordinary users as well as elevated users, and its filter labels are in
  English. Search uses Rust Unicode lowercasing for case-insensitive comparison.
Source mapping:

- App.xaml.cs and DiskCacheService.cs -> window_gallery::ensure and DiskCache::profile_dir.
- DepthEstimateWallpaperViewModel.cs and DepthEstimateWallpaperView.xaml ->
  window_depth::open, download and run, depth_download::download, and the Slint
  depth page. DialogService.cs and MainViewModel.cs -> window_depth::choose,
  window_library::import_one, the picture picker, and the Created reply.
- LibraryViewModel.cs and LivelyInfoUtil.cs -> library::scan, library::entry,
  the subscription tile field, and LibraryViewModel::filtered. MainWindow.xaml.cs
  search uses the same view model in the Slint search callback.
- AddWallpaperViewModel.cs and FileService.cs -> the Add wallpaper view,
  pickers::WALLPAPER_FILTERS, and the saved URL in the settings bundle.

Every targeted test failed with its corresponding temporary change, then the
production source was restored:

| Row | Temporary change |
|---|---|
| GAL-13 | Passed the old profile-data temp directory directly. |
| ML-01 | Suppressed the final progress update. |
| ML-02 | Removed the cancellation signal. |
| ML-06 | Passed an empty description. |
| ML-07 | Left the source image in the preview. |
| LIB-01 | Silently skipped directories without metadata. |
| LIB-06 | Cleared the subscription flag on every tile. |
| LIB-07 | Discarded explicitly empty translations. |
| LIB-08 | Sorted lowercased title bytes. |
| LIB-09 | Treated only an empty string as a blank search. |
| LIB-12 | Removed the TIFF picker pattern. |
| LIB-13 | Kept unsaved input when reopening Add wallpaper. |
| LIB-17 | Skipped the picture choice for PNGs. |

The final checks passed using the dedicated UI target directory and offline Cargo:
`cargo fmt -p lively-ui -- --check`, `cargo clippy -p lively-ui --all-targets
--locked -- -D warnings`, `cargo test -p lively-ui --locked` (161 passed, 0
failed, 0 ignored), and `python crates/lively-ui/scripts/test_resources.py`
(3 passed). The default Rust data folder was absent before and after the tests.
The UI tests used isolated profiles, fake core IPC, loopback HTTP, and a fake
estimator. They did not run a real model or set the desktop wallpaper.

Manual checks and remaining cases are in ../../docs/PARITY_EVIDENCE.md. Browser URL drop,
administrator warning and the later library rows remain outside this checkpoint,
except for the single-picture choice shared with the depth work.

## 2026-12-16 (night): parity pass, in progress

Parity rows and their evidence: `../../docs/PARITY_EVIDENCE.md` (update it with every step).
Rules from the user: parity first; events instead of polling; images off the UI
thread; no drawing or timers while the window is hidden or minimized.

Done:
1. Interrupted app-rule/preview code repaired (Slint ids inside `if`).
2. App rules as upstream (pause rules only, added through the picker),
   application picker page, app music exclusion (`src/{app_rules,apps,
   music_exclusion,shell_image}.rs`, `ui/apps.slint`). 71 tests, clippy clean.

3. Import preview page follows `lively-core/PREVIEW_PROTOCOL.md`
   (`ui/preview.slint`).
4. Library grid with context menu, details, delete, launch options, bulk import
   with cancel, drag and drop (`ui/library.slint`, `src/{library,imports}.rs`,
   `src/window_library.rs`); core change streams, badges, error bars, minimized
   handling (`src/{events,window_events}.rs`). Tests and clippy clean.

Found outside this crate (report it): `lively-common`
`platform::thumbnail::get_thumbnail` passes `\\?\` paths to the shell, which
fails with 0x80070057, so `create_app_with_icon` and
`create_media_wallpaper_package` fail. `src/shell_image.rs` works around it.

Now: property texts and controls (PROP), screensaver layout (SCR), then
report-bug page, gallery, depth, screenshots.

5. Profile paths: `lively_ui::profile_paths(explicit)` = `lively_common::Profile::resolve`
   (explicit > `LIVELY_DATA_DIR` > the identity's folder, cache inside an isolated
   folder). Worker, library, imports, window import and mock_core use it; no
   `CommonPaths::new(.., temp_dir())` is left. Tests pass an isolated profile.
6. Property texts (PROP-14): the panel reads the wallpaper's `LivelyProperties.loc.json`,
   or the default media controls' one, for the language read from the core
   (`tests/property_localization.rs`, 4 tests).
7. Screensaver tab (SCR-26..33) in the control panel: `src/screensaver.rs` (pure
   decisions, `ScreenSaverLayout.json`, display geometry), worker command
   `ScreensaverTab`, `src/window_screensaver.rs`, `ui/screensaver.slint`
   (display picture, add through the library in choosing mode, remove, settings
   link). Tests: `tests/screensaver.rs` (16) and window test
   `screensaver_tab_follows_the_core`. Pictures: `screenshots-screensaver/`
   (control-panel-screensaver*, library-selecting; light and dark, reviewed).
   A layout file that cannot be read is shown empty and never overwritten
   (upstream would overwrite it); an empty entry of the same arrangement is reused.

Next: full suite result of the last run (see test.log), resource test, then eyedropper
(PROP-29), tooltips for help (PROP-02), report-bug page (check the new core
diagnostic interface first), gallery, depth, and the window-event refresh of the tab
when the language changes. Gaps: the arrangement flyout is buttons; the picture of a
display is not animated; the settings link click is untested.
## Current state, 2026-12-16 (typed settings + localisation)

This section wins over the historical ones below (`settings-pages.json`,
`settings-labels.json` and the `WORDS` array no longer exist).

`cargo fmt`, `clippy --all-targets -D warnings` and `cargo test -p lively-ui`
pass (63 tests). Resource check `scripts/test_resources.py`: 3 pass.
Pictures: `screenshots-typed/` (light and dark; `-small` = 760x480 minimum,
`-theme` = over a striped picture theme).

Code map:
- `src/settings_controls.rs` typed controls of the five pages, no I/O.
- `src/worker.rs` edit -> save -> read back -> effects; WallpaperDir move,
  themes, AddUrl, debugger, log export. `WorkerOptions` injects desktop icons,
  data folder and host facts.
- `src/{themes,wallpaper_dir,settings_effects,shell,pickers,thumbnails}.rs`.
- `ui/{main,settings,text}.slint`, `src/{main,ui_model,localization}.rs`.
  A new fixed string needs a line in `localization::TEXTS` and a field in
  `ui/text.slint` and `src/ui_model.rs`.
- `tests/common/mod.rs` fake core on a private pipe; `tests/settings_rpc.rs`,
  `tests/settings_controls.rs`, window test in `src/main.rs`.

Test rule learned here: the theme screenshot cache lives under the *temp* root.
One early run wrote a fake `plain.jpg` into `%TEMP%\Lively Wallpaper\themes`
(the installed app's folder); it was removed, and an injected `data_root` now
also holds the cache.

Open:
- Core dependencies: `create_wallpaper`/`edit_wallpaper` are Unimplemented
  (URL add and file import fail against the real core); a change of `Startup`
  is refused. Settings were tested against the fake core only, not the real one.
- English only: the worker's own error messages, `lib.rs` `Notification`
  titles (unused by the window), wallpaper property texts
  (`LivelyProperties.loc.json` not read).
- UI: app rules (UI-41..43), app music exclusion (UI-49), screensaver layout
  add/remove (SCR-28/29), gallery/ML, deletion outside `LIVELY_UI_TEST_LIBRARY`,
  core event subscriptions (dynamic theme and library only refresh after this
  UI's own actions), drag/drop, context menu, import progress, eyedropper.
- Not checked by hand: native dialogs with a selection, real tray/first-run.

Differences from upstream:
- Animated preview plays on the hovered tile only (upstream: all visible).
- The theme dialog is inline cards; the pause-algorithm and video/web wiki
  links are their own cards.
- Language applies at once, so the "restart required" text is not shown.
- The play glyph of the pause rules is the word "Nothing".
- First close shows the tray hint as text, without the animation.

Upstream bugs fixed: moving the library into itself is refused; a failed copy
is removed again; the dynamic-theme screenshot is taken of the primary display.

Every cargo run: not while `bench/QUIET` exists, and with
`CARGO_TARGET_DIR=D:\lively-rs\target-lively-ui`.

## 2026-12-16 continuation, verified UI increment

**UI parity remains incomplete. All source work stayed build/test/window-free
during the parent's benchmark hold. After explicit release, the focused UI
increment passed the checks below, including fresh real-core stopped-wallpaper
property smoke against the core owner's approved frozen binary. No
running-wallpaper workflow signoff is claimed.**

Source additions in this continuation:

- Runner stdin line protocol with a blocked reader and Slint event-loop dispatch:
  upstream SHOW, busy on/off, display control panel, Updates; Rust WM RECT physical
  rectangle extension. Protocol, EOF/error behavior and future creation contract
  are in COMMANDS.md. --trayWidget initially opens the display control panel.
- Running property-copy selection from GetWallpapers, matching upstream's
  index/span/duplicate folders, running-screen override and blank-monitor broadcast.
  Load/edit persistence/reset run on the worker; reset refreshes the UI and persists
  defaults before sending the reload. Direct original-file writes are rejected.
- Native owner-bound Windows file/color dialogs on a dedicated dialog thread;
  folder file lists/filter/import and collision-safe copies; no eyedropper yet.
- Off-thread static 320x180 previews with allocation limits and an 8 MiB LRU;
  viewport requests keep at most 24 tile previews in the UI. GIF/live previews are
  not implemented. PNG/JPEG/WebP/BMP static decoder paths are enabled.
- Multi-file picker dispatch, proper shared file-type inference, local ZIP import
  staging/validation/publication and library refresh. Ordinary file/URL imports
  still call the core RPC, whose acceptance lifecycle is not complete. Removed the
  old duplicate Create button. Import progress/cancellation remain unfinished.
- Control panel starts with the core's volume/arrangement. Removed the Rust footer.
- Added meaningful protocol/event-loop, copy targeting, cache, native buffer,
  folder import and ZIP staging tests; extended real-temp-core property smoke.
  33 Rust tests passed. The Slint event-loop test now launches its own test child
  and writes the protocol through real redirected stdin, using software rendering.
- Screenshot harness now creates a fresh window/renderer for each page/theme,
  with explicit synthetic thumbnail fixtures. All 32 new PNGs were individually
  opened and reviewed: captions/controls readable, no unwanted clipping beyond
  scroll viewport boundaries. General dark's System-tray Icon caption is visible.
  It was also visible in the older file currently on disk, so the prior missing
  caption report was not reproduced and no product-defect fix is claimed.

Generic media defaults live under the active core data root's Mpv directory,
distinct from WallpaperDir. The UI now reads LIVELY_DATA_DIR for these paths.
The core owner reports the runner/profile/default seeding implemented. This UI
smoke exercises a web wallpaper's own source property file; generic media and
owner-bound dialog accept paths still need a full UI/core workflow test.

Only crates/lively-ui was edited, plus Cargo's legitimate lockfile dependency
refresh. No installed Lively, user data, registry Run keys or wallpaper was
modified. Two temporary owned file/color dialogs were opened, programmatically
cancelled, and their threads joined. No native test process remained afterward.

Current validation outputs (all target-lively-ui):

```text
cargo fmt -p lively-ui: exit 0
cargo test -p lively-ui: 33 passed across all test executables, 0 failed
  Last full run finished test build in 20.33s; test groups: 1+5+2+2+1+4+2+16.
  The stdin test uses a real child process:
  test command_integration::redirected_stream_applies_each_action_on_slint_event_loop ... ok
  test result: ok. 1 passed; 0 failed; ... finished in 0.12s
cargo clippy -p lively-ui --all-targets -- -D warnings:
  Checking lively-ui v3.0.0-alpha.1 (D:\lively-rs\crates\lively-ui)
  Finished `dev` profile [unoptimized + debuginfo] target(s) in 4.45s
python crates/lively-ui/scripts/test_resources.py:
  Ran 3 tests in 0.460s
  OK
target-lively-ui/debug/examples/native_picker_cancel.exe:
  PASS: owned native file and color dialogs opened, cancelled and joined; no selection or file writes
target-lively-ui/debug/examples/screenshots.exe crates/lively-ui/screenshots-continuation:
  exit 0; 32 PNG files, all personally inspected with view_image
target-lively-ui/debug/examples/ipc_smoke.exe target-lively-core/ui-smoke/Lively.exe:
  2 displays reported
  PASS: temp-profile Rust core settings, screensaver wire mapping, displays, worker property copy/edit/reset with source protection, app rules, persistence and shutdown; no desktop effects
  exit 0; 4.49s wall time
Owned snapshot processes remaining: 0
Owned native smoke processes remaining: 0
```

The real-core executable was the frozen snapshot approved by the core owner:
`D:\lively-rs\target-lively-core\ui-smoke\Lively.exe`. Child arguments used
`--no-desktop --data-dir <owned temp> --ipc-pipe <unique test>`. Environment
overrides pointed only at the Rust watchdog, release web player and UI builds.
The fixture was a stopped local web wallpaper, so this proves RPC selection,
worker persistence/reset and original protection without launching a wallpaper.
The snapshot predates the core owner's watchdog ACK correction; this is no
watchdog crash/recovery test and makes no assertion about that lifecycle.

Unrelated root manifest unused-workspace-dependency warnings remain outside this
crate. A new cache test caught unintended upscaling of 1x1 previews; the decoder
now caps target dimensions at both tile size and original size, and the test passes.
Native accept-selection and eyedropper workflows remain unverified/unfinished.
The UI-only legacy package helper now copies JSON files directly, avoiding nested
resources/resources on repeat runs; the unified root package script is authoritative.

Upstream mapping for this increment:

- MainWindow.xaml.cs:154-206 / RunnerService.cs -> core_commands + apply_core_command.
- CustomiseWallpaperViewModel.CreatePropertyCopy -> property_target::select_property_target.
- CustomiseWallpaperViewModel.RestoreDefault -> worker ResetProperties + UI controls refresh.
- FolderDropdown.xaml.cs -> folder_items / import_folder_files + native file picker.
- LivelyPropertiesView.xaml ColorPickerTemplate -> native ChooseColorW + validated hex input.
- LibraryViewModel image paths -> static worker thumbnails and viewport tile images (live previews unfinished).
- Add wallpaper package flow -> imports::import_package via common archive validation.

Still substantial: typed/localized settings controls, gallery/ML integration,
Create/Edit independent cancellable final-accept operations, import progress/cancel,
drag/drop, native context menu, complete folder deletion/help/eyedropper, screen
layout selectors, event subscriptions, complete dialogs/accessibility and measured
UI cold-start/private-memory budgets. No complete-parity or performance claim.

## Previous checkpoint (historical; continuation above takes precedence)

The requested UI parity task is NOT complete. Continue step 1 before treating this as a replacement UI. No new pages were added after the parent's request to inspect first screenshots.

## Verified results

- Rust tests: 16 passed, 0 failed on last full execution (final repetition is running; see logs below).
- Python `python crates/lively-ui/scripts/test_resources.py`: 3 passed. Every key/value in all 47 converted JSON dictionaries equals upstream .resw exactly. English has 384 keys.
- Clippy `cargo clippy -p lively-ui --all-targets -- -D warnings`: passed after all functional changes; final repetition running with only the search field-boundary correction since that pass.
- Real-core integration PASSED using `cargo run -p lively-ui --example ipc_smoke -- D:\lively-rs\target-lively-core\debug\Lively.exe`. Its core child ran `--no-desktop --data-dir <temp> --ipc-pipe <unique test pipe>`; settings including five-minute screensaver conversion, displays, app rules, on-disk persistence and shutdown passed. Two displays reported. Afterwards only installed upstream Lively remained running. No installed settings, registry keys or wallpaper touched.
- 32 PNGs generated by the actual Slint software renderer under docs/screenshots, 16 existing surfaces light/dark. Initial eight step-1 images personally inspected; no clipped headings/controls or bad contrast. Also inspected action/delete/about surfaces. Found and corrected settings screenshot fixture selecting first twelve fields, checkbox caption position, misleading add multi-file hint, and exposed raw setting identifiers. Final regenerated set still needs remaining images reviewed; see review log appended below.
- No performance numbers measured. No release-performance claim. No native windows opened by renderer or smoke test.

## Build / packaging

- Own target only: `CARGO_TARGET_DIR=D:\lively-rs\target-lively-ui`; cargo `%USERPROFILE%\.cargo\bin\cargo.exe`.
- Cargo target `lively-ui.exe` -> packaged `Lively.UI.exe`. Parent owns root packaging; scripts/package.ps1 is an earlier local helper.
- Runtime files: all 47 JSON files from resources/ must sit in resources/ beside executable. Slint/Fluent assets compiled in, software renderer needs no separate graphics DLL. Normal lookup is executable-adjacent; source-tree fallback exists only in debug builds.
- Normal core pipe is lively_ipc::default_pipe_name(); `LIVELY_UI_TEST_PIPE` overrides it. Do NOT reintroduce test-only pipe rejection into product. Parent confirmed Rust default is separate from installed upstream.
- `LIVELY_UI_TEST_LIBRARY` overrides library root for tests; otherwise uses core settings WallpaperDir. Scan and metadata work now run in worker; standard wallpapers and SaveData/wptmp paths supported, flat test root supported when standard paths absent. Thumbnails are not implemented yet.
- No commit, push, branch changes. Only this crate and authorized docs/screenshots were written.

## Implemented source mapping

- Upstream LibraryViewModel.cs / MainWindow.xaml.cs -> LibraryViewModel filter (title, description, individual tags; case-insensitive, no cross-field matches), title/author sorting; worker Library scan; Slint adaptive virtualized rows (column count follows width). Main controller refreshes library after create/delete. Missing thumbnails/live tiles/pickers/drop is substantial.
- Settings*ViewModel.cs -> SettingsViewModel fake-core transactional edit and readback of every SettingsModel field; controller async save acknowledgment/rollback; src/settings_wire.rs maps wire fields, preserving previous selected-display objects and test_build absent from model. Idle selection index/minutes conversion tested. Main core settings load guards edits until ready and concurrent writes while pending.
- Settings XAML -> src/settings-pages.json and settings-labels.json reuse exact x:Uid resource headings. Only visible settings field groups (33) are surfaced, removing internal/unused/hidden fields. Current non-bool controls are still raw-value text fields, not parity-quality enums/selectors.
- CustomiseWallpaperViewModel.cs / LivelyPropertiesView.xaml -> CustomiseViewModel validates each control, suppresses unchanged values, emits all eight interactive wire types, buttons remain events, reset message name/IsDefault correct. load_copy keeps original untouched, creates independent display copy and atomically persists each change through JsonStorage. Main uses load_copy, but display switching/running-copy selection and UI reset still need completion. Text edits now sent on edit; label value and button caption fixed. Unknown types rejected on initial load. Folder/color actual pickers missing.
- MainWindow/ControlPanel views -> Fluent shell with navigation, library/add/actions/confirmation/customise/control panel/settings/update/about/help/share/gallery surfaces. Layout/readability foundation, not complete upstream workflows. Control panel set/display/arrangement/volume/stop commands wired; initial value synchronization/screensaver selector missing.
- StartArgs.cs -> parse --trayWidget/--appUpdate bools and update initial page; trayWidget actual behavior and UI single-instance forwarding missing.
- ResourceService.cs / Strings/* -> converter + Resources English/active dictionary fallback; exact translation checks. Main still English, system language/dynamic reload/RTL not wired.
- MainViewModel core errors -> Notification category mapping tested; subscriptions and action links not wired.
- GalleryConnection trait defined; current gallery surface defaults login hidden with Coming Soon. Must connect actual GalleryConfig.login_enabled and full gallery/login model later.

## Worker and examples

- Worker uses one blocked queue thread and a current-thread Tokio runtime. Commands cover settings/displays/library/set/create/close/delete/export/preview/properties/rules/updates/screensaver/stop. Each operation has 8-second timeout with explicit ambiguous-completion warning and no automatic mutation retries. Needs long-operation strategy and event subscriptions.
- Queue handles do not own worker thread; explicit ShutdownWorker command lets Drop join even with retained queue clones. Lifecycle regression test passes. Main keeps Worker in Rc so final Drop runs on UI thread.
- examples/mock_core.rs implements five test IPC services, sample displays, retained settings, 100 URL metadata packages in per-process temp root and imported metadata creation. Other effects are mock no-ops (never desktop effects). Needs stronger sample actions/event streams/integration running UI against it.
- examples/ipc_smoke.rs launches only its owned Rust core child in temp profile with no desktop, then validates worker RPCs and persisted settings; already passed.
- examples/screenshots.rs uses MinimalSoftwareWindow, no native window. Renders all 16 current surfaces in both themes from fixtures. Settings now share real grouping/heading catalogue and customise fixture includes representative controls.

## Resume order / substantial remaining work

1. Finish library thumbnails at tile size off-thread, image cache/live tiles/reduced motion, search UI polish, native context menu, drop/pickers/multi-import with progress/cancel/type detection/ZIP/create path; complete customize actual color picker/eyedropper/folder actions, help/empty/error states, per-display running copy/span/duplicate semantics and reset UI; control panel initial values/screensaver layouts. Validate against fake and real temp core. DO NOT claim step 1 complete.
2. Complete typed five settings pages, full upstream wording/descriptions, language selector and system culture, per-app rules/find apps, folder move, player choices/restart notices, audio choices, all real effects/rollback. Existing bool/text field skeleton is incomplete.
3. Screensaver layouts/themes/backgrounds/updater state+badges+subscriptions/about/help/share dialogs/first-run/tray help and core notifications/actions.
4. Connect finished lively-gallery and lively-ml. Respect GalleryConfig.login_enabled (release Coming Soon/account controls collapsed; debug login tested). HTTPS rather than upstream HTTP. Depth runtime/model download must be pinned/checksummed; load ONNX only while needed, work off UI thread, clear missing-runtime message. Parent provided this requirement.
5. All final pages light/dark screenshot review, keyboard/accessibility and provisional runtime benchmarks (<400 ms cold, <80 MiB private/100 items targets). Numbers only after measurement in bench/results. Parent preparing 45-minute benchmark; notify it once builds are idle and pause when requested.

## Known implementation gaps / risks

- Full UI parity is far from complete. All unfinished items above are work remaining, not impossible blockers. Do not disguise them as blocked on common/gallery/ml (those crates are ready).
- Property UI reset still sends direct IPC without invoking VM reset/persist; switching display changes vm.display but does not load different copy. Must fix before real customization use. Original source is protected by load_copy but correct running-copy path still absent.
- Import defaults every non-URL to video; Create same command as Import. No multi-import despite brief. Drag/drop and thumbnail decode absent.
- Delete validates direct child of explicit test root; normal product delete path must be designed safely for standard library subfolders (current UI only permits delete when test library env exists). Export is simple common ZIP, not full portable package export.
- Settings selected display object mapping retains previous wire; cannot currently edit that model through mapper. Unknown idle enum values forwarded conservatively; all 13 valid values tested.
- UI offers some unfinished actions with explicit unavailable notification. No stubs or todo! presented as finished.

## Row coverage

Fully unit-covered portions: LIB-08, LIB-09, PROP-23; resource-catalogue coverage L10N-01. Comments identify tests. Partial checks (not signed off as full rows): PROP-05/19/21/24/25/26/27, SET-61 (wire side), L10N-03 (fallback side), UI-11/UI-12 (category mapping only). Tests are in tests/view_models.rs, exact catalogue checks in scripts/test_resources.py. All manual/whole-workflow rows remain open. Do not edit docs/PARITY.md.

Open assigned ID inventory (includes partial rows, and catalogue row until full UI localization signoff):
START-08, TRAY-13, TRAY-17, DESK-09, SCR-01, SCR-26, SCR-27, SCR-28, SCR-29, SCR-31, SCR-32, SCR-33, SET-03, SET-04, SET-08, SET-09, SET-20, SET-21, SET-27, SET-28, SET-31, SET-32, SET-33, SET-35, SET-38, SET-39, SET-40, SET-41, SET-42, SET-43, SET-49, SET-50, SET-51, SET-52, SET-55, SET-57, SET-58, SET-59, SET-60, SET-61, SET-64, SET-65, SET-66, SET-71, SET-73, SET-75, SET-76, SET-81, SET-82, SET-83, SET-84, SET-85, RPC-21, RPC-22, RUN-02, RUN-03, RUN-04, PROP-02, PROP-05, PROP-06, PROP-07, PROP-08, PROP-09, PROP-10, PROP-12, PROP-13, PROP-14, PROP-18, PROP-19, PROP-20, PROP-21, PROP-22, PROP-23, PROP-24, PROP-25, PROP-26, PROP-27, PROP-28, PROP-29, PROP-30, PROP-31, PROP-32, PROP-33, PROP-34, PROP-35, PROP-37, LIB-01, LIB-06, LIB-07, LIB-08, LIB-09, LIB-12, LIB-13, LIB-14, LIB-15, LIB-16, LIB-17, LIB-18, LIB-19, LIB-20, LIB-21, LIB-22, LIB-23, LIB-24, LIB-27, LIB-29, LIB-30, LIB-31, LIB-32, LIB-33, LIB-38, LIB-39, LIB-40, LIB-41, LIB-42, LIB-43, LIB-44, LIB-45, LIB-46, LIB-47, LIB-48, LIB-49, LIB-50, LIB-51, LIB-52, LIB-53, LIB-54, LIB-55, LIB-56, GAL-01, GAL-06, GAL-09, GAL-10, GAL-11, GAL-12, GAL-14, GAL-15, GAL-17, GAL-18, GAL-19, GAL-20, GAL-21, ML-01, ML-02, ML-06, ML-07, THEME-01, THEME-02, THEME-03, THEME-05, THEME-06, THEME-08, THEME-09, THEME-10, THEME-11, THEME-12, THEME-13, THEME-14, THEME-15, THEME-16, THEME-17, THEME-18, THEME-19, TASK-02, TASK-03, L10N-01, L10N-02, L10N-03, L10N-04, L10N-06, L10N-07, L10N-08, L10N-09, UI-01, UI-02, UI-03, UI-04, UI-05, UI-06, UI-07, UI-08, UI-09, UI-10, UI-11, UI-12, UI-13, UI-14, UI-15, UI-16, UI-17, UI-18, UI-19, UI-20, UI-21, UI-22, UI-23, UI-24, UI-25, UI-26, UI-27, UI-28, UI-29, UI-30, UI-31, UI-32, UI-33, UI-34, UI-35, UI-36, UI-37, UI-38, UI-39, UI-40, UI-41, UI-42, UI-43, UI-44, UI-45, UI-46, UI-47, UI-48, UI-49, UI-50, UI-51, UI-52, UI-53, UI-54, UI-55, UI-56, UI-57, UI-58, UI-59, UI-60, UI-62, UI-63, UI-64, UI-66, UI-67, UI-68, PKG-08, PKG-09, PKG-10

## Final verification tails and review handoff

No Rust/Slint source changes after the following successful final pipeline. Builds are idle. Parent notified that it can run its 45-minute benchmark; do not start builds again until parent releases the pause.

`cargo fmt -p lively-ui`: exit 0.

`cargo clippy -p lively-ui --all-targets -- -D warnings`:

```text
    Checking lively-ui v3.0.0-alpha.1 (D:\lively-rs\crates\lively-ui)
    Finished `dev` profile [unoptimized + debuginfo] target(s) in 9.53s
```

Cargo emits unrelated root manifest unused-workspace-dependency warnings, outside this crate. No UI compiler/Clippy warnings.

`cargo test -p lively-ui`:

```text
test unchanged_properties_do_not_send ... ok
test worker_shutdown_closes_even_with_a_retained_queue ... ok
test active_language_uses_english_for_a_missing_key ... ok
test property_copies_persist_without_touching_source ... ok
test every_settings_field_roundtrips_through_core ... ok
test all_cultures_load_and_fallback ... ok

test result: ok. 16 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.17s
```

`python crates/lively-ui/scripts/test_resources.py`:

```text
...
----------------------------------------------------------------------
Ran 3 tests in 8.017s

OK
```

`cargo run -p lively-ui --example ipc_smoke -- D:\lively-rs\target-lively-core\debug\Lively.exe`:

```text
2 displays reported
PASS: temp-profile Rust core settings, screensaver wire mapping, displays, app rules, persistence and shutdown; no desktop effects
```

`cargo run -p lively-ui --example screenshots -- D:\lively-rs\docs\screenshots`:

```text
    Finished `dev` profile [unoptimized + debuginfo] target(s) in 1.18s
     Running `target-lively-ui\debug\examples\screenshots.exe D:\lively-rs\docs\screenshots`
```

Exit 0, 32 PNG files. Personally opened every final PNG with view_image (not just a contact sheet): Library, Gallery, General, Performance, Wallpaper, Screensaver, System, Add wallpaper, Control panel, Customise, Wallpaper actions, Confirm delete, Updates, About, Help, Share; each light and dark.

Review outcome: headings/controls readable and aligned in both themes, with expected list viewport clipping at the scroll boundary. Corrected fixture page selection, upstream resource headings, checkbox caption position and misleading multi-file hint before the final render. Functional gaps (empty thumbnail tiles, raw enum text fields, basic dialogs) remain explicitly unfinished.

**One remaining visual defect:** `general-dark.png` has no visible System-tray Icon caption at the row around y=490, while `general-light.png` shows it. This might be reused-window/ListView/software-renderer invalidation; do not mark screenshot review clean. First resume action after benchmark pause: render General dark in a fresh MainWindow/component, compare against reused-window output, fix the harness or binding cause and re-review. No fix was built after pause notification. All 32 images are current development evidence, not proof of full parity.

Follow-up cleanup: scripts/package.ps1 is an earlier local helper; parent owns the final unified packaging script. Ensure repeated copying cannot nest resources/resources if that helper is retained. `settings-pages.json` and `settings-labels.json` now contain 33 visible field mappings derived from upstream cards; review any fields whose effects are coupled through another selector before adding separate controls.

## Second pass (eyedropper, gallery, SET table)

- Added `eyedropper.rs` (colour from the screen, PROP-29), `gallery.rs` plus `window_gallery.rs` and `ui/gallery.slint` (GAL rows, mock server only, sign-in off in release builds), gallery placeholder tiles with progress and cancel, Share-page upload, screensaver arrangement flyout, name tooltips for property help.
- TRAY-20: nothing new; the core already owns the diagnostic window and the UI button sends `show_debugger`.
- `tests/settings_table.rs` checks per setting: page, control type, label, options and stored values, default, enabled state. `hover_clip` is split out of `tile_hover` and tested (SET-39).
- Found: upstream stores the idle-delay list position as the enum value; Rust stores the minutes shown.
- Not run in this pass: strict clippy over everything, the full test suite and the Python resource test (the usage limit came first). UI, LIB, PROP (other than 02 and 29), THEME and SCR rows are still "open" in ../../docs/PARITY_EVIDENCE.md.
