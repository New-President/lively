# lively-core parity evidence

Only rows whose stated check in `docs/PARITY.md` was run and passed are in the first table.
Everything else is in the gaps below, with what is missing. Nothing here changes a status in
`docs/PARITY.md`; the orchestrator does that.

Run on 2026-12-17 with `CARGO_TARGET_DIR=D:\lively-rs\target-lively-core`, `CARGO_BUILD_JOBS=2`.
Integration tests use `--no-desktop`, a temp data directory and a unique private pipe. None
touches the installed Lively, `%LOCALAPPDATA%\Lively Wallpaper`, any Run key or the wallpaper.
Ignored tests are run with `cargo test -p lively-core --test <file> -- --include-ignored
--test-threads=1` after `cargo build -p lively-core --examples`.

## Verified

| Row | Test (file::name) | What it asserts |
|---|---|---|
| START-03 | `tests/launch.rs::second_launch_and_ui` | A second launch with no arguments leaves the one core running and the UI fixture records `STARTED`, then `WM SHOW` |
| START-05 | `tests/launch.rs::restore_after_a_kill_and_session_end` | The core is killed outright and started again on the same pipe and folder; it runs. The pipe replaces the mutex, so there is no mutex to abandon |
| START-12 | same | `WM_ENDSESSION` to the hidden window ends the core and its players |
| START-17 | same | The saved layout is running again after the restart |
| START-18 | `tests/launch.rs::first_run_shows_the_ui` | `IsFirstRun` starts the UI without a request |
| RUN-01 | `tests/launch.rs::second_launch_and_ui` | Two launches and `app --showApp true` give one UI start |
| RUN-02 | same | The running UI receives `WM SHOW` on its stdin |
| CLI-08 | same | `app --showApp true` shows it, `--showApp false` ends it |
| CLI-14 | same | `app --shutdown true` makes the core exit |
| CLI-41 | same | `screensaver --configure true` starts the UI again |
| PLAY-01 | `tests/playback.rs::failures_are_reported_and_cleaned_up` | A missing file fails with "file not found" and the file name |
| PLAY-02 | `tests/playback.rs::missing_player` | `PluginNotFound`, nothing running |
| PLAY-06 | `tests/playback.rs::failures_are_reported_and_cleaned_up` | Closing ends the player process |
| PLAY-07 | same | A player's console line reaches the core log |
| PLAY-10 | `tests/playback.rs::property_copies` | A program wallpaper without `LivelyProperties.json` gets no copy |
| RPC-04 | `tests/windows.rs::diagnostics_window` | `ShowDebugger` opens one window; a second call opens none |
| FIRST-20 | `host::tests::selected_display_resolution` | A disconnected or unset display resolves to the primary one |

## Added this session, not counted as verified

| Row | Test | Passed | Why it is not verified |
|---|---|---|---|
| WEB-20 | `wallpapers::tests::web_profile_folders` | yes | The stated unit check passes: `WebView2\Lively.Player.WebView2\PerScreen\Monitor_N`, `Span`, `Duplicate` only with `CefDiskCache` on and no window. Without it, upstream makes one fresh profile per wallpaper; core makes one per engine, so all its web wallpapers share one browser. Different origins stay isolated, two wallpapers of one origin share storage. Needs the owner's decision, and a run with the real player and the disk cache on |
| WEB-21 | `wallpapers::tests::web_scale_only_on_several_displays_outside_windows` | yes | The condition is tested. The row's check is manual: two displays at different scaling, `devicePixelRatio` per page. Not run |
| WEB-25 | `tests/web_runtime.rs::missing_runtime_is_reported_and_not_retried` | yes | Core side: exit code 2 gives `WebView2NotFound: WebView2 not found`, category 8, one `gave_up`, no restart wait. The player side has its own test (`lively-player-web`). Not run with a machine that lacks the runtime |

## Added in the follow-up (2026-12-17), not counted as verified

| Row | Test | Passed | Why it is not verified |
|---|---|---|---|
| INP-02 (core part) | `tests/web_input.rs::input_reaches_the_page_through_the_resolved_window` (ignored; real `target-lively-player-web/debug/lively-player-web.exe`, ordinary window, posted messages only) | yes | Input target is `Chrome_WidgetWin_1` below `Chrome_WidgetWin_0`, cached per window and looked up again only when gone (`wallpapers::tests::input_window_is_resolved_once_per_window`, `input_search_is_bounded`). Mouse and keyboard reach the page. The raw-input path from real devices to this target was not run: it needs the real cursor. |
| WEB-30, WEB-31 (core part) | `wallpapers::tests::online_streams_and_cef_popups`, `initializer::tests::player_fallbacks` | yes | `WebBrowser=cef` is kept (no longer forced to webview2) and sets `wallpaper_popups_in_view`; streams are `online`. WEB-31 is a manual row and needs the player. |
| WEB-23 follow-up | `wallpapers::tests::web_console_errors_do_not_fail_the_wallpaper` | yes | A web page's or browser process's category 1 message is logged only; the host's own failures carry `failed:true` and a native player's error still fail. |

## Gaps in rows these tests touch

- START-01: the second launch exits (`launch.rs`), but no assertion that it makes no second tray
  icon or second set of wallpapers; `--no-desktop` has no tray.
- RUN-05: the UI that ignores close is ended within 8 s; the 3.5 s limit is not measured.
- PLAY-03: the failed player is cleaned up; the reported message is not asserted.
- PLAY-05: the silent player is killed after at least 3 s (test setting); the report is not
  asserted and the 20 s default is not run.
- PLAY-09: copies per display are tested; `span` and `duplicate` folders are not.
- PLAY-12: arguments reach a program wallpaper; not a media player.
- RPC-05, RPC-14, DISP-21, START-08/18/20 with TRAY-03 (`private_profile`): tests exist and pass
  (`screensaver::screensaver_call`, `windows::wallpaper_preview_window`,
  `windows::diagnostics_window` grid, `private_profile`), but their rows are manual or need
  their assertions walked against the row text. Not audited.
- RPC-12/13/15 native and web lifecycle (`native_fixtures`, `close_completion`, `web_close`,
  `web_e2e`): pass with fixtures; `web_close` and `web_e2e` need the real web player build and
  were not rerun this session.
- Create/Edit staging (`tests/preview.rs`, 7 tests, protocol in `PREVIEW_PROTOCOL.md`): all
  pass, including the pixel check for a Media Foundation picture. No `PARITY.md` row names
  them, so none is claimed.

## Identity (not a `PARITY.md` row)

- `state::tests::explicit_profile_is_private_and_rust`: a folder given by the caller is a
  private profile of the Rust identity; Run value `LivelyRust`; cache inside the folder.
- `state::tests::default_profile_is_not_private_and_identity_names_the_run_value`: only the
  default folder is not private; the default Rust folder is `Lively Wallpaper Rust` and its
  cache sits in the temp root; an upstream-marked identity resolves `Lively Wallpaper` and
  Run value `Lively`.
- Not tested: reading the marker file in a real package; `apply_windows_startup` with either
  value (writes the real Run key, forbidden here).

# Second pass: rows of docs/PARITY.md (format: row | proven, partly or open | tests | what is missing)

`proven` means every clause of the row text. Tests are `file::name` for `tests/` and
`module::name` for unit tests inside `src/`. Tests under `tests/` are `#[ignore]` (they start
processes) and run with `--include-ignored --test-threads=1` after
`cargo build -p lively-core --examples`. Mutation: each new test was seen to fail once with the
code it checks broken (listed under "Broken once").

## Changes made in this pass (defects fixed)

- PLAY-10 (defect): the property folder `SaveData\wpdata\<name>\<index>` was created even for a
  wallpaper without `LivelyProperties.json`; upstream returns before creating anything.
  Now `wallpapers::property_copy`. The old test passed because it ignored the result of `set`.
- LVLC-06: exit code 87 of a protocol player before it showed a window is "Error initializing.
  Unknown options are passed." and is not restarted (`native_players::process`).
- PLAY-08 (defect): the web host waited 15 s for a screenshot; upstream gives the player 5 s.
- Test players: `fake_media` shows a window in mode `visible` and accepts `--wallpaper-path`;
  `preview_ui` has an optional window (`LIVELY_UI_WINDOW`).

## PLAY, TYPE, LVLC

| Row | Verdict | Tests | Missing |
|---|---|---|---|
| PLAY-03 | proven | playback::failures_are_reported_and_cleaned_up (exit at once: message "exit code 4", no process left) | - |
| PLAY-04 | partly | the player starts off screen (media crate); `layer.attach` shows the window with `SWP_SHOWWINDOW` (desktop: raised_desktop_attach_layers_orders_and_places_the_window) | manual: set wallpapers and watch for a flashing window |
| PLAY-05 | proven | playback::failures_are_reported_and_cleaned_up (silent player: `PlayerLoadTimeout`, after the 3 s setting, process gone; the default 20000 is asserted) | the 20 s default itself is not waited for |
| PLAY-08 | proven | screenshot_timeout::an_unanswered_screenshot_times_out (web host, 5 s), playback::native_screenshot_timeout (libVLC-kind player, 5 s) | a Media Foundation player is captured from its window and cannot time out |
| PLAY-09 | proven | wallpapers::tests::property_copies_per_display_span_and_duplicate (per 1, per 2, span, duplicate; the edit survives), playback::property_copies (two displays through the core) | - |
| PLAY-10 | proven | playback::property_copies (the program runs: `visible.mp4.args` exists and the display is running; then no copy and no folder), wallpapers::tests::property_copies_per_display_span_and_duplicate | Broken once: creating the folder without a source made the integration test fail ("a copy was made for a program") |
| PLAY-12 | partly | playback::program_arguments (arguments with spaces reach a program wallpaper); `wallpapers::tests::experiments_remain_off_without_metadata` and the web option parsing | web `Arguments` (`--fps`, browser flags) are tested through `web_options` only; no media player takes `Arguments` upstream either |
| PLAY-13 | partly | launch::restore_after_a_kill_and_session_end (the end of the session ends the core and its players) | the player's own refusal to end with the session is in the media crate; manual log off |
| TYPE-09 | proven | plugins::tests::media_routing_tables (wmf, libvlcExt, mpv, vlc; the three deprecated ones are errors) | Broken once: gif libvlcExt mapped to mpv failed it |
| TYPE-10 | proven | plugins::tests::media_routing_tables (`DeprecatedPlayer:` for libmpv, libmpvExt, libvlc) | upstream reports these as a general error (category 7), ours too |
| TYPE-11 | proven | plugins::tests::media_routing_tables (mpv, libvlcExt; libmpvExt deprecated; win10Img `PluginNotFound`) | - |
| TYPE-12 | proven | plugins::tests::media_routing_tables (mpv, wmf, winApi, `picture` is `PluginNotFound`; winApi becomes wmf only with `--no-desktop`) | - |
| LVLC-06 | proven | playback::failures_are_reported_and_cleaned_up (exit 87: "Unknown options are passed", not started again, nothing left) | Broken once: constant 86 failed it; the media crate side (exit code on a corrupt file) is its own test |

Other things the media evidence asked of the core: the Media Foundation player is started with
volume 0 (`native_factory::launch` passes `wmf_player_args(file, 0, ..)`, row WMF-01/02 is the
player side). The player window is shown only by `layer.attach` after its handle arrived.
Players are shut down at log off (START-12 test). Displays changing re-attach every window:
`Wallpapers::update_displays` calls `layer.attach` again (see DISP below).

## RUN

| Row | Verdict | Tests | Missing |
|---|---|---|---|
| RUN-03 | proven | launch::ui_window_position_is_remembered (a moved and resized window is passed back as `WM RECT 300 200 500 400` after a close and a new start) | - |
| RUN-04 | proven | runner::tests::lost_window_returns_to_the_primary_display | - |
| RUN-05 | proven | launch::second_launch_and_ui (a UI that ignores the close is ended after 3.3 to 6 s) | Broken once: limit 1000 ms failed it ("ended after 1.01 s"). A UI without a window is also waited for; upstream kills it at once |
| RUN-06 | partly | `Runner::show` returns the error and shows `startup_error` on its own thread unless the profile is private | manual: rename the UI exe |
| RUN-07 | partly | `runner::elevated`, logged as a warning at start | manual: run as administrator |

## START

| Row | Verdict | Tests | Missing |
|---|---|---|---|
| START-01 | proven | launch::restore_after_a_kill_and_session_end (a second core with an empty folder exits, leaves the folder empty, and the first keeps one wallpaper, one player, one hidden window); the election runs before logs, state, tray | the tray icon is not created with `--no-desktop` |
| START-02 | proven | pipes::all_services_over_real_pipe_and_clean_shutdown (`app --volume 10` is applied by the first core), rpc::services_over_the_pipe (automation command) | - |
| START-04 | partly | shell: error_boxes_carry_the_error; core calls `startup::forwarding_error` | manual: no pipe server behind the name |
| START-06 | proven | screensaver::exclusive_mode (no wallpapers, covers, commands ignored, core leaves with the screensaver) | - |
| START-07 | proven | shell: exclusive_screensaver_mode_is_never_used_when_packaged (core passes `system::packaged()`) | - |
| START-08 | proven (core) | startup::start_prepares_folders_and_log (name `yyyyMMdd_HHmmss.txt`), shell: rolls_over_by_size_and_keeps_four_files | the UI's own log under `UI\` is lively-ui's |
| START-09 | proven | startup::start_prepares_folders_and_log (version, x64, native, culture, OS, CPU, GPU in the first lines) | - |
| START-10 | partly | shell: a_panic_on_another_thread_is_logged; core installs the hook in `open_log` | no core test panics a worker thread |
| START-11 | partly | `startup::startup_error` is shown when the start fails (host.rs) | manual: unwritable data directory |
| START-13 | partly | shell: restart_manager_close_releases_and_registers; core releases the pipe through `ReleaseInstance` | manual: Restart Manager after an update |
| START-14 | partly | launch::restore_after_a_kill_and_session_end (`WM_ENDSESSION` ends core and players); shell: logoff_is_allowed_and_quits_at_end_session | manual: log off; the desktop refresh needs the real desktop |
| START-15 | partly | shell tray: wallpaper_errors_show_only_while_the_ui_is_hidden; core calls `Shell::wallpaper_error(ui_visible)` | manual: balloon for 4 s |
| START-16 | partly | screensaver::exclusive_mode | the fade is not asserted, manual |
| START-19 | partly | shell native: set_taskbar_theme tests; core passes `system_taskbar_theme` in `ShellConfig` | no core test (a real shell would touch the taskbar) |
| START-20 | partly | private_profile::private_profile_registers_and_shows_nothing (private: no Run value); shell system.rs tests with a private key | the registration at each launch is code (host.rs `apply_windows_startup`), never run for the real key here |
| START-21 | partly | shell: run_value_is_named_lively_and_quoted | deviation by identity: the Rust product's value is `LivelyRust` (IDENTITY.md) |
| START-22 | partly | shell: theme_follows_windows_only_while_auto | manual: switch the Windows theme |
| START-23 | proven | shell: updates_are_checked_at_30_seconds_then_periodically (core handles `UpdateCheckDue`) | - |
| START-24 | partly | shell tray: update_balloon_shows_once_per_run, update_seen_in_the_ui_uses_up_the_balloon | manual |
| START-25 | partly | launch::restore_after_a_kill_and_session_end, rpc::services_over_the_pipe (`shut_down`: no descendant left) | tray icon removal and the desktop refresh need the real desktop |
| START-26, 27, 28 | proven | startup::start_prepares_folders_and_log (stale files in temp, theme cache, CEF cache, screenshots are gone; every folder exists; `wallpapers`, `SaveData\wptmp`, `SaveData\wpdata`), shell: temporary_directories_are_emptied_and_missing_ones_created | Broken once: skipping `prepare_directories` failed both startup tests |
| START-29 | proven | startup::unusable_library_falls_back_and_is_saved (the saved `WallpaperDir` is `Library`) | - |

## CLI

The grammar rows are proven in `lively-cli` (`tests/grammar.rs`, with the recorded
CommandLineParser 2.9.1 oracle). What the core does with a parsed command is below.
Unit tests are `commandline::tests::*`; `cli_verbs::command_line_verbs` runs real players.

| Row | Verdict | Tests | Missing |
|---|---|---|---|
| CLI-06 | proven | commandline: unknown_and_ignored_lines (unknown verb is logged, nothing runs) | - |
| CLI-07 | proven | commandline: unknown_and_ignored_lines (exclusive mode ignores `app --shutdown`) | - |
| CLI-09 | partly | `commandline::execute` calls `desktop::set_desktop_icon_visibility` (skipped in a private profile) | manual: both values on the real desktop |
| CLI-10 | proven | commandline: application_options (150, -5, +30, 0, +7), cli: volume_follows_command_handler | - |
| CLI-11 | proven | same | - |
| CLI-12 | proven | commandline: application_options (`manual_pause`), cli_verbs::command_line_verbs (the player receives pause) | - |
| CLI-13 | partly | the core passes `state.run_value()` and the value to `system::apply_windows_startup` (shell tests it with a private key) | never run for the real key; a private profile skips it |
| CLI-15 | proven | commandline: application_options | - |
| CLI-16 | proven | commandline: layout_changes (span, duplicate, per, unknown), cli_verbs::command_line_verbs (saved, players end) | - |
| CLI-17 | proven | commandline: set_wallpaper_targets (index 1, 2; 9 does nothing) | - |
| CLI-18 | proven | commandline: set_wallpaper_targets (one create for display 2); cli_verbs::command_line_verbs (same wallpaper, new PID, old process gone at reply); reload_waits_for_old_player_close (a hung old player is terminated and its close failure is reported) | - |
| CLI-19, 20, 21 | proven | commandline: random_choice_avoids_current_and_used, random_seek_and_properties (per with and without monitor, duplicate keeps the only one) | - |
| CLI-22 | proven | commandline: random_seek_and_properties (a wallpaper only in `wptmp` is chosen) | - |
| CLI-23 | proven | commandline: set_wallpaper_targets (a folder beside the library whose name starts the same is refused) | - |
| CLI-24 | proven | commandline: set_wallpaper_targets (file found by path, upper case) | - |
| CLI-25 | proven | cli_verbs::command_line_verbs (a loose picture is imported into `SaveData\wptmp` and shown) | - |
| CLI-26, 27 | proven | commandline: close_targets (4 cases), cli_verbs::command_line_verbs | - |
| CLI-28, 29 | proven | cli: other_values_follow_command_handler (clamps 0..100 and -100..100); core: random_seek_and_properties (a web page replays on 0, ignores relative) | - |
| CLI-30 | proven | commandline: random_seek_and_properties (duplicate: both instances) | the per-player seek of mpv is in the media crate |
| CLI-31 | proven | commandline: random_seek_and_properties (`Speed` does nothing, `speed` works), cli_verbs::command_line_verbs | - |
| CLI-32, 33, 34, 36 | proven | commandline: property_values_follow_the_control (slider ++/--/clamp, dropdown plain, ++, --, clamp; checkbox `true`, `True`, `1`, `false`; folder dropdown; textbox; colour; button) | - |
| CLI-35 | proven | commandline: random_seek_and_properties and cli_verbs::command_line_verbs (`lively_default_settings_reload` restores the file) | - |
| CLI-37 | proven | commandline: random_seek_and_properties (copy and message; duplicate sends to both), cli_verbs::command_line_verbs | - |
| CLI-38 | proven | screensaver::show_and_stop, screensaver::screensaver_call | - |
| CLI-39 | partly | screensaver::show_and_stop (`--fadeIn true`), cli: option parsing | `--fadeIn false` against a default of true is not run |
| CLI-40 | partly | screensaver::preview_in_the_screensaver_dialog (a stand-in dialog window gets the preview, only on one display) | manual: the Windows screensaver dialog |
| CLI-42 | proven | cli: argument_table, screensaver::exclusive_mode | - |
| CLI-43 | proven | cli_verbs::command_line_verbs (`--file shot` writes `shot.jpg`), cli: other_values_follow_command_handler | - |
| CLI-44 | proven | cli_verbs::command_line_verbs (volume +15 is not saved; `--layout` saves, with the volume as it was then) | - |

## RPC

| Row | Verdict | Tests | Missing |
|---|---|---|---|
| RPC-01 | open | - | lively-ipc's row: `default_pipe_name` is `Grpc_LIVELY-RS:<sid>:<session>`, deliberately not upstream's name, so that the user's own Lively keeps its pipe |
| RPC-02 | partly | lively-ipc pipe.rs ACL test (its own crate) | not run by the core's tests |
| RPC-03 | proven | rpc::services_over_the_pipe (ShowUI twice, RestartUI, RestartUIWithArgs, SaveRectUI, CloseUI, AutomationCommand, ShutDown), windows::diagnostics_window (ShowDebugger) | - |
| RPC-05 | partly | screensaver::screensaver_call (start, stop, preview with a window, configure) | `fade_in` of the request is not asserted |
| RPC-06 | proven | rpc::services_over_the_pipe (two screens, joint bounds, a display change reaches the subscriber, screens follow) | Broken once: removing the notification failed it ("no event: display change") |
| RPC-07 | partly | host::tests::settings_mapping_preserves_unknown_and_idle_minutes, lively-ipc upstream_schemas_are_unchanged | no bytes written by the C# client |
| RPC-08 | partly | rpc::services_over_the_pipe (an application theme change restarts the UI); `Resources::active` on language change and `Screensaver::sync` for the idle timer are code; shell tests for tray and taskbar | startup, tray and taskbar are not applied in a private profile; none run for real |
| RPC-09 | proven | rpc::services_over_the_pipe (a bogus id is replaced by the primary display, in the answer and in `Settings.json`), host::tests::selected_display_resolution | Broken once: removing the replacement failed it ("gone" against "virtual-1") |
| RPC-10 | proven | pipes::all_services_over_real_pipe_and_clean_shutdown, state::tests (settings roundtrip) | - |
| RPC-11 | proven | rpc::services_over_the_pipe (base directory is the program's folder, version, initialised) | - |
| RPC-12 | proven | rpc::services_over_the_pipe, native_fixtures (per, span, duplicate), web_e2e | - |
| RPC-13 | proven | rpc::services_over_the_pipe (folder, display, thumbnail, preview, property copy, category of a running wallpaper), native_fixtures, web_e2e | - |
| RPC-14 | partly | windows::wallpaper_preview_window (own window and player, ends with the window, never listed), viewer::tests::window_placement (centred on the UI, kept in the work area) | manual: the centring on the real UI window |
| RPC-15 | proven | rpc::services_over_the_pipe (monitor, library, all), close_completion::close_is_completion_not_receipt (category) | - |
| RPC-16 | proven | rpc::services_over_the_pipe (after a set and after a close) | - |
| RPC-17 | proven | plugins::tests::error_categories (0 to 9; the exit-87 error is category 2), web_runtime (8) | - |
| RPC-18 | proven | rpc::services_over_the_pipe (one display and an empty display id reach the stand-in players), web_e2e | - |
| RPC-19 | proven | cli_verbs::command_line_verbs, web_e2e, native_media (real WMF picture and video, mpv picture and video, and libVLC video), playback::native_screenshot_timeout | - |
| RPC-20 | partly | rpc::services_over_the_pipe (status, check, switch, latest, start, subscription, in a build with no feed), updater unit tests | no fake feed behind the RPC (the unit tests use a loopback server) |
| RPC-21 | partly | rpc::services_over_the_pipe (wallpaper, display and update events arrive without a request); no timer in the core | the UI side is lively-ui's |
| RPC-22 | partly | preview::create_accept_cancel_and_edit_are_pending_until_final_publication (`LM SHOWBUSY` first, `LM HIDEBUSY` once per session and last; the core shows it a second time once the UI has started) | the overlay itself is lively-ui's |

## DISP

Defect fixed: DISP-12 (the core re-resolved the selected display only at start and on `SetSettings`,
not after a display change; upstream does it in `RefreshWallpaper` and saves).

| Row | Verdict | Tests | Missing |
|---|---|---|---|
| DISP-01 | partly | native_fixtures::display_disconnect_and_reconnect (`WM_DISPLAYCHANGE` to the hidden window; the list comes from the test's file), rpc::services_over_the_pipe | `lively_desktop::display::enumerate` is not run against a plugged monitor (manual) |
| DISP-03 | proven | layouts::tests (upstream layout schema, device ids kept), desktop: stable_display_identity | - |
| DISP-05 | partly | `host::run` sets per-monitor aware V2 first; media crate: player_is_per_monitor_dpi_aware_and_refuses_to_end_with_the_session | the web player and the 100 % / 150 % fill are manual |
| DISP-06 | proven | native_fixtures::span_uses_one_player_and_per_display_keeps_two, commandline: set_wallpaper_targets (setting display 2 leaves display 1) | - |
| DISP-07 | proven | native_fixtures::span_uses_one_player_and_per_display_keeps_two | - |
| DISP-08 | proven | native_fixtures::duplicate_syncs_three_players (three stand-in libVLC players get volume per PID, both secondary players stay muted, and all receive the restart command for position zero); duplicate_mutes_secondaries_and_restores (two displays, broadcast pause and restore) | - |
| DISP-09 | proven | commandline: layout_follows_what_runs (and START-17 tests) | - |
| DISP-10 | proven | commandline: layout_follows_what_runs | - |
| DISP-11 | partly | desktop: screensaver_and_deferral (state); the core handles a display change in one step of its single message loop and invalidates the pause decision afterwards (`host.rs`) | no timer tick can run inside the handler, so there is no deferrer object; no test shows a paused wallpaper unpaused by a display change |
| DISP-12 | proven | rpc::services_over_the_pipe (the selected second display falls back to the primary after its removal, in the answer and in `Settings.json`), host::tests::selected_display_resolution | Broken once: disabling the new check failed it ("virtual-2" against "virtual-1") |
| DISP-13 | proven | commandline: layout_follows_what_runs, native_fixtures::display_disconnect_and_reconnect | - |
| DISP-14 | proven | commandline: duplicate_and_span_follow_the_displays | - |
| DISP-15 | proven | wallpapers::tests::display_changes_move_and_resize_the_windows (span window gets the joint bounds 0,0,1200x300), commandline: duplicate_and_span_follow_the_displays | Broken once: dropping the span bounds failed it |
| DISP-16 | partly | wallpapers::tests::display_changes_move_and_resize_the_windows (a moved and a wider display get their window placed again, the other keeps its place) | manual: change the real resolution and swap monitors |
| DISP-17 | proven | startup::restores_readable_layout_entries_and_waits_for_missing_display (broken folder logged and skipped, good wallpaper starts, missing display's wallpaper starts on reconnect); commandline: restore_by_arrangement; layouts::tests | - |
| DISP-18 | proven | commandline: restore_by_arrangement (span: first entry on the primary display) | - |
| DISP-19 | proven | commandline: restore_by_arrangement (duplicate: both displays, from one entry), launch::restore_after_a_kill_and_session_end | - |
| DISP-20 | partly | rpc::services_over_the_pipe (all, display, library), close_completion::close_is_completion_not_receipt (category), commandline: close_targets | removal from the watchdog is only seen as "no player left" |
| DISP-21 | partly | windows::diagnostics_window (grid toggle covers every display and leaves), diagnostic: the overlay marks exactly the tiles a window touches | manual: look at the overlay on the real desktop |

### PAUSE

Tests: `lively-core playback::tests::timer_period_follows_the_settings_and_only_runs_while_needed` (real message window, real WM_TIMER), `lively-desktop` tests `fullscreen_focus_table`, `all_display_pause_follows_the_affected_secondary`, `system_rules_table`, `screensaver_and_deferral`, `span_and_duplicate_pause_in_all_and_grid` (new), `span_duplicate_pause`, `dedup_all_to_display`, `session::tests::session_changes_follow_the_notification_reason` (new), `monitor::tests::fake_power_status_pauses_as_configured`.

| row | status | test names | what is missing |
| --- | --- | --- | --- |
| PAUSE-01 | partly | `timer_period_follows_the_settings_and_only_runs_while_needed` (50 ms and 250 ms periods counted from real WM_TIMER; default 500; no timer while no wallpaper runs or after they stop) | Upstream reads the interval once at start; this core re-applies a changed `ProcessTimerInterval` at once (superset, harmless). |
| PAUSE-02 | proven | `screensaver_and_deferral` (screensaver flag only pauses for a separate screensaver process; deferral resumes) | none |
| PAUSE-03 | proven | `system_rules_table` (manual pause pauses under gamemode and with every rule set to ignore), `commandline` test `setplay` toggles `manual_pause`, `playback::tests` shows the core passes it to the monitor | none |
| PAUSE-04 | partly | `session_changes_follow_the_notification_reason` (lock/unlock reasons), `system_rules_table` (locked pauses under every rule), `host.rs` forwards `WM_WTSSESSION_CHANGE` | Manual: lock the PC, look at the player pause log, unlock and see it resume. |
| PAUSE-05 | partly | `session_changes_follow_the_notification_reason` calls `is_locked()` (WTS session flags read once at start) | Mechanism differs from upstream: a lock screen already showing is found through the session flags (WTSInfoEx), not by the foreground process name `LockApp`. The `true` result needs a locked session at start (manual). |
| PAUSE-06 | partly | `system_rules_table` (remote flag per rule), `session_changes_follow_the_notification_reason` (connect/disconnect reasons 3/4) | Manual: connect and disconnect by RDP with `RemoteDesktopPause` = pause. |
| PAUSE-07 | partly | `fake_power_status_pauses_as_configured` (AC line, battery, saver, unknown), `system_rules_table` | Manual: unplug a laptop. |
| PAUSE-10 | proven | desktop test at tests.rs "PAUSE-10" (desktop or invalid foreground resumes at global volume) | none |
| PAUSE-11 | proven | `fullscreen_focus_table` (all 3x3x4 combinations for foreground, all, grid) | none |
| PAUSE-12 | proven | `fullscreen_focus_table` (fullscreen = ignore/kill never pauses, per algorithm) | gamemode intentionally ignores windows (PAUSE-22). |
| PAUSE-13 | proven | `span_and_duplicate_pause_in_all_and_grid` (per arrangement pauses only the covered display), `fullscreen_focus_table` | none |
| PAUSE-15 | proven | `span_and_duplicate_pause_in_all_and_grid` (duplicate pauses all when any display is covered, with perdisplay) | none |
| PAUSE-16 | proven | `span_and_duplicate_pause_in_all_and_grid` (span pauses only when both displays are covered; broken once with `any`) | none |
| PAUSE-23 | partly | `dedup_all_to_display` (changes are emitted only on transition, both ways), `monitor` invalidation test | Manual: maximise and restore a window and see the wallpaper pause and resume. |

### FIRST

Tests (unit, `cargo test -p lively-core --lib`): `initializer::tests::{bundles_are_installed_once, default_properties_seed_profile_and_preserve_existing_until_update, migrations_by_previous_version, player_fallbacks}`, `state::tests::{missing_and_corrupt_data_files, version_change_and_language}`, `wallpapers::tests::property_copies_per_display_span_and_duplicate`; integration `startup::existing_property_copies_are_picked_up` (new; `fake_web` records its create message). Broken once: migration threshold, web-browser reset (the test now starts from cef; before it could not fail), notify flag, seeding overwrite, gif availability, property overwrite.

| row | status | test names | what is missing |
| --- | --- | --- | --- |
| FIRST-01 | open | `Splash` is created only when `first_run_or_update` runs on a non-private profile (code) | Manual: start with an empty default data folder and see the splash while bundles install (not allowed here: it would touch the real profile). |
| FIRST-02 | proven | `bundles_are_installed_once` (numbers 2 and 10 in numeric order, version saved, not extracted again) | none |
| FIRST-03 | proven | `bundles_are_installed_once` (themes) | none |
| FIRST-04 | proven | `default_properties_seed_profile_and_preserve_existing_until_update` | none |
| FIRST-05 | proven | `version_change_and_language` (previous version, IsUpdated, IsUpdatedNotify, saved) | none |
| FIRST-06 | proven | `version_change_and_language` (second launch clears IsUpdated, notify stays for the UI) | UI must clear `IsUpdatedNotify` after telling the user. |
| FIRST-07 | proven | `migrations_by_previous_version` (video copy removed, web copy kept, at 2.0.9 not at 2.1.0) | none |
| FIRST-08 | proven | `migrations_by_previous_version` | none |
| FIRST-09 | proven | `migrations_by_previous_version` (starts from cef) | none |
| FIRST-10 | proven | `migrations_by_previous_version` | none |
| FIRST-11 | proven | `migrations_by_previous_version` | none |
| FIRST-12 | proven | `migrations_by_previous_version` (memory and file) | none |
| FIRST-13 | proven | `migrations_by_previous_version` (below 2.2.1.5 only) | none |
| FIRST-14 | proven | `missing_and_corrupt_data_files` | none |
| FIRST-15 | proven | `missing_and_corrupt_data_files` (`{` and `null`, unreadable file kept as `.corrupt`) | none |
| FIRST-16 | proven | `player_fallbacks` (every video player, all and none installed) | none |
| FIRST-17 | proven | `player_fallbacks` (gif, with and without the binary) | none |
| FIRST-18 | partly | `player_fallbacks` (wmf/winApi/picture become mpv while mpv is installed) | Deviation, on purpose: with no mpv installed a working wmf/winApi player is kept instead of mpv, which is not there. |
| FIRST-19 | partly | `player_fallbacks` (cef and webview2 stay) | Deviation, on purpose: the Rust web host runs both, there is no CefSharp binary to be missing, so cef is not turned into webview2 (WEB-30/31). |
| FIRST-21 | proven | `version_change_and_language` (`xx-XX` becomes empty) | none |
| FIRST-27 | proven | `existing_property_copies_are_picked_up` (a seeded copy is the file the player is given and is not overwritten; the other display gets a fresh copy), `property_copies_per_display_span_and_duplicate` | A native player reading the same path is covered by `playback::property_copies`. |

### UPD

This fork updates only from its own configured repository and never from upstream (`never_install_upstream`); with none configured the status stays 3 and no request is made. Rows are proven against that rule, the upstream one named in the row text is not used.

| row | status | test names | what is missing |
| --- | --- | --- | --- |
| UPD-01 | proven | `updater::tests::disabled_builds_never_check` (status 3, zero requests), `rpc::services_over_the_pipe` (debug core: status 3) | none |
| UPD-02 | partly | lively-shell: `startup::tests::updates_are_checked_at_30_seconds_then_periodically`, `native::shell::tests::update_checks_are_due_on_schedule` (12 h, 30 min after an error, fake clock, sleep/resume); core: `shell::Glue::handle(UpdateCheckDue)` runs `updater.check` and updates the tray | The check runs on the main thread (blocks it for the length of the request); nothing here has a real network. |
| UPD-03 | partly | `unconfigured_never_requests_network`, `local_http_release_download_and_install` (loopback HTTP, release JSON) | Repository is the fork's (`LIVELY_UPDATE_REPO`), not `rocksdanister/lively`: a deliberate difference. |
| UPD-04 | proven | `tag_comparison_and_asset_fallback` (newer 1, equal 0, older 2, unreadable 4) | none |
| UPD-05 | proven | `tag_comparison_and_asset_fallback` (x64 takes the x86-named installer), `checksum_before_launch_and_channel_reset` | none |
| UPD-06 | proven | `installer_is_started_silently` (real child process records `/SILENT /CLOSEAPPLICATIONS /RESTARTAPPLICATIONS`), `checksum_before_launch_and_channel_reset`, `rpc::services_over_the_pipe` (`start_update` does nothing without a found update) | The core's quit after a successful launch is only in code (`install_update`). |
| UPD-07 | proven | updater::tests::missing_or_unstartable_installer_is_reported_without_quitting (missing download and verified bytes that Windows rejects at launch both report "Failed to update" with the OS error and return false to the shutdown caller); failed_update_is_shown (checksum failure) | Message box output is captured by a test double. |
| UPD-08 | partly | `rpc::services_over_the_pipe` (same channel ignored without repository, unknown channel refused, other channel needs a repository; broken once), `checksum_before_launch_and_channel_reset` (switch resets state), `updater::tests::channel_switch_decision_and_download` (the app's own `prepare_channel_switch` then `run_installer` -> `install`: packaged refused before any network, same channel ignored, other repository asked, SHA-256 verified, installer launched with `/SILENT /CLOSEAPPLICATIONS /RESTARTAPPLICATIONS`) | Packaged rejection tested with `packaged = true`: no packaged (MSIX) build here. |
| UPD-09 | partly | lively-common `downloads_success_http_error_and_cancellation` (cancel and HTTP error leave exactly the old directory content: temp file is dropped) | `Updater::install` removes a file whose checksum fails (`checksum_before_launch_and_channel_reset`); a cancel mid-download inside the core is not driven (no cancel path). |

### SCR (core rows; SCR-26..33 belong to the UI)

Unit tests in `screensaver::tests`, integration in `tests/screensaver.rs` (private profile: windows not topmost, input does not end it, the cursor is not moved, the workstation is never locked; that is why input, cursor, lock and topmost are manual rows). New: `idle_delay_changes_start_and_stop_the_wait` (real message window, 40 ms beat in test builds), `per_display_entries_with_a_broken_and_a_missing_one`, `no_layout_leaves_black_windows`, the SCR-14 geometry/style check in `show_and_stop`, defaults in `locking_waits_for_the_grace_period`. Fixed on the way: the ScreenSaverLayout test fixture used the key `Display`; the model's key is `LivelyScreen`.

| row | status | test names | what is missing |
| --- | --- | --- | --- |
| SCR-01 | proven | lively-models `compatibility` (numeric enum, 0,1,2,3,5,10..120), `idle_start_waits_for_the_delay` (minutes to time) | UI list order is lively-ui `settings_controls`. |
| SCR-02 | partly | `idle_start_waits_for_the_delay` (fake idle time), `idle_delay_changes_start_and_stop_the_wait` (the timer beat), `lib::poll_idle` re-checks idle time before starting | Manual: delay 1 minute, leave the PC alone, see it start (real last-input clock). |
| SCR-03 | proven | `idle_delay_changes_start_and_stop_the_wait` (set, change, stop; broken once by not killing the timer), `host.rs` calls `sync` after every settings change | none |
| SCR-04 | partly | `idle_start_waits_for_the_delay` (decision) | Manual: an exclusive Direct3D game running. |
| SCR-05 | partly | `idle_start_needs_silence_from_other_programs` (decision), the query has a 5 s limit in code (`recv_timeout`) | Manual: play music, wait for the delay. |
| SCR-06 | proven | `idle_start_needs_silence_from_other_programs` (pid sets, wallpaper pids allowed, switch off) | none |
| SCR-07 | proven | `layout_follows_the_screensaver_type` | none |
| SCR-08 | proven | `layout_follows_the_screensaver_type` (upstream-shaped file, entry chosen by `ScreensaverArragement`; key fixed) | none |
| SCR-09 | partly | `no_layout_leaves_black_windows` (no wallpaper, empty file: black windows, no player) | One black window per display instead of one across the virtual desktop; the same picture unless the displays leave gaps. |
| SCR-10 | proven | `screensaver_plan_follows_the_arrangement`, `show_and_stop` (a cover per display, players on top) | none |
| SCR-11 | proven | `per_display_entries_with_a_broken_and_a_missing_one` (broken folder: black, the other starts), `screensaver_plan_follows_the_arrangement` (missing display skipped, broken once) | none |
| SCR-12 | partly | `screensaver_plan_follows_the_arrangement` (one show, on the primary display), `display_changes_move_and_resize_the_windows` (a span window follows the joint bounds) | Manual: two monitors. |
| SCR-13 | partly | `screensaver_plan_follows_the_arrangement` (duplicate), `layout_follows_the_screensaver_type` | Manual: two monitors. |
| SCR-14 | partly | `show_and_stop` (rectangles equal the displays, popup without caption or frame, tool window, no-activate) | Topmost only outside a private profile: manual; the player windows' own rectangle is placed by the same layer code as wallpapers. |
| SCR-15 | proven | `screensaver_plan_follows_the_arrangement` (primary 30, other 0, span audible) | none |
| SCR-16 | partly | `show_and_stop` (fade: at least 10 s before the players, covers after) | The 0.5 s fade-out of the black layer is only in code: manual. |
| SCR-17 | open | code: `tick` ends a fade on input unless private | Manual: move the mouse during the fade (a private profile ignores input on purpose). |
| SCR-18 | open | code: `SetCursorPos(i32::MAX, 0)` unless private | Manual: the cursor is not visible. |
| SCR-19 | open | code: `tick` stops on a changed last-input time unless private | Manual: mouse move, button and key each. |
| SCR-20 | proven | `show_and_stop` (a display change calls a fade off), `exclusive_mode` (a display change ends a running one) | none |
| SCR-21 | partly | `locking_waits_for_the_grace_period` (table and defaults 5 / 5) | Manual: the real lock (never done in a private profile). |
| SCR-22 | proven | `lock_waits_for_the_session_event` (ends at the session event or at the limit) | Manual check of the real lock event with SCR-21. |
| SCR-23 | proven | `lock_waits_for_the_session_event` (requests during a lock), `show_and_stop` (stop during the fade, second start) | none |
| SCR-24 | partly | `preview_icon_spins`, `preview_in_the_screensaver_dialog` (child of the dialog, gone with it) | Manual: look at the Windows screensaver settings. |
| SCR-25 | proven | `preview_guard`, `preview_in_the_screensaver_dialog` (a second display removes it) | none |

### LIB (only what the core does; the library page, dialogs, tiles and menus are the UI's)

Core tests: `preview::tests::{what_an_item_copies_depends_on_its_kind, a_packaged_project_is_refused, create_is_private_until_atomic_accept_and_copies_source, cancellation_removes_only_owned_stage, edit_preserves_unknown_fields_and_source_and_replaces_captures_after_success, editing_an_absolute_item_copies_its_source_into_the_library, partial_capture_never_publishes_and_gif_has_sixty_real_frames}` and `tests/preview.rs` (seven tests; the accept path now also checks author, description, website and the JPEG thumbnail).

| row | status | test names | what is missing |
| --- | --- | --- | --- |
| LIB-25 | proven | `a_packaged_project_is_refused` (refused when staged, before anything is created; `finalize` refuses it again) | The UI shows the message. |
| LIB-26 | proven | `what_an_item_copies_depends_on_its_kind` (staged `FileName` absolute, title from the file name or last URL segment, `Contact` is the URL), `create_accept_cancel_and_edit_are_pending_until_final_publication` (staged under `SaveData\wptmp`) | none |
| LIB-27 | partly | `create_accept_cancel_and_edit_are_pending_until_final_publication` (the decision's title, author, description and website are stored) | The edit form itself is the UI's. |
| LIB-28 | partly | `create_accept...` (a cancelled create leaves no folder and no staging), `cancellation_removes_only_owned_stage`, `ui_exit_cancels_and_cleans_up`, `unanswered_preview_times_out_and_cleans_up`, `core_shutdown_removes_the_open_preview` | The preview's property copies live inside the staging folder (code) and go with it; no test seeds a wallpaper with properties. |
| LIB-29 | partly | `create_accept...` (the UI is told show busy at the start and hide at the end, once per session; RPC-22) | The overlay and the tray are the UI's and the shell's. |
| LIB-35 | proven | `create_accept...` (title, author, description, website; randomly named JPEG thumbnail that decodes as JPEG), `edit_preserves_unknown_fields...` (old capture removed, unknown fields kept) | none |
| LIB-36 | proven | `accepted_preview_records_sixty_gif_frames`, `partial_capture_never_publishes_and_gif_has_sixty_real_frames`, `png_receipt_in_jpeg_path_is_sniffed_and_gif_uses_actual_intervals` | The 256-colour optimisation is the encoder's; frame count and delays are tested. |
| LIB-37 | proven | create_is_private_until_atomic_accept_and_copies_source (media); what_an_item_copies_depends_on_its_kind (web and URL); accepting_program_copies_the_whole_project (program, sibling and nested files copied, program and thumbnail paths relative) | - |
| LIB-40 | partly | `create_accept...` (edit closes the running instance and does not restore it on cancel, a changed file blocks publication, a title edit is saved) | The tile refresh is the UI's. |
| LIB-45 | partly | `windows::wallpaper_preview_window` (own window with its own player, gone with the window or the core, never in the wallpaper list) | The menu entry is the UI's. |
| LIB-48 | open | The core has no delete call: the UI closes the wallpaper (`close_wallpaper_library`, tested in `rpc::services_over_the_pipe`) and removes the folder itself. | The UI must do the closing, the retries and the property cleanup. |
| other LIB rows | open here | not core work: LIB-01, 06..09, 12..24, 27 (form), 30..34, 38, 39, 41..44, 46, 47, 49..56 | UI, lively-common or manual. |

### TRAY

The tray icon itself, its menu and its texts are `lively-shell` code, with the tests in `crates/lively-shell/PROGRESS.md` (menu order, update item states, timer, packaged menu, theme, placement, ghost icon). The core wires the clicks (`shell.rs`, `Glue::menu`) and cannot show a tray in a private profile, so these rows stay partly proven by the shell tests plus code reading, and need the manual step on the real desktop.

| row | status | test names | what is missing |
| --- | --- | --- | --- |
| TRAY-01..04 | partly | lively-shell `tooltip_and_long_texts_are_terminated`, `double_click_opens_and_other_ids_are_ignored`, `a_hidden_icon_is_not_shown`, `menu_order_matches_upstream`; core: `Glue::sync` follows `SysTrayIcon` | Manual: hover, double-click, toggle the setting, right-click. |
| TRAY-05, 13, 17 | partly | lively-shell `ids_round_trip_and_ui_requests_match_the_runner`; core: `ui_request` goes to the runner (`runner::tests`, `launch::ui_window_position_is_remembered` shows the same request path) | Manual: click with the UI closed and open. |
| TRAY-06 | partly | core `Action::Close` = `close_all` + `sync_layouts` (same call as the CLI close, `cli_verbs`) | Manual with two displays. |
| TRAY-07, 08 | partly | core `Action::TogglePause` flips `manual_pause` and sends Pause/Play; `commandline` test for `setplay` (same flag), shell `pause_state_checks_the_item_and_greys_the_icon`, PAUSE-03 | Manual: `--play false` greys the icon. |
| TRAY-09..12 | proven in lively-shell | `per_display_gives_different_wallpapers_and_repeats_the_first`, `span_and_duplicate_set_one_wallpaper_or_nothing`, `random_choice_uses_both_folders_and_skips_broken_ones`, `customise_is_enabled_only_with_a_property_file`, `customise_follows_the_running_wallpapers` | The core runs `change_wallpaper` (shell.rs) on the same state; not driven without a tray. |
| TRAY-14..19 | proven in lively-shell | `packaged_menu_has_no_update_item_or_separator`, `update_status_decides_text_and_enabled_state`, `labels_are_looked_up_except_the_literal`; core feeds `updater.status` (UPD evidence) | TRAY-17: manual with a fake release feed. |
| TRAY-20 | partly | `windows::diagnostics_window` (one window however often it is opened); the tray calls the same `State::show_diagnostic` | Manual: click twice in the real tray. |
| TRAY-21 | partly | core `Action::Exit` closes the UI runner, shuts the shell down and quits (`runner` tests close the UI on exit) | Manual: exit with the UI open. |
| TRAY-22..25 | partly | lively-shell `menu_theme_loads_on_current_windows`, `menu_opens_away_from_the_nearest_corner`, `texts_follow_the_resolver_at_each_build`, `creation_shows_the_icon_and_drop_removes_it` | Manual looks on the real desktop. |

### SET (what the core does when a setting changes; UI controls are the UI's)

The "nothing reads it" rows (SET-05, 06, 07, 17, 18, 19, 22, 25, 26, 29, 30, 37, 45, 48, 53, 54, 56, 62, 63, 70, 74) are proven in lively-models `compatibility` (round trip) and `state::settings_unknown_fields_and_isolation` (a state load and save keeps them).

| row | status | test names | what is missing |
| --- | --- | --- | --- |
| SET-01, 02, 72 | proven | `version_change_and_language`, `migrations_by_previous_version` | none |
| SET-03 | partly | `Glue::sync` re-reads the texts when `Language` changes; `version_change_and_language` (unknown becomes system) | Manual: switch the language with the tray menu open. |
| SET-04 | partly | START-evidence rows (`lively-shell` startup tests with a test registry key) | the core never writes the real Run key in a private profile. |
| SET-08 | partly | `bundles_are_installed_once`, `first_run_or_update` (splash, bundles) | The wizard and opening the UI are the UI's and START rows. |
| SET-10..16, 50 | proven | the PAUSE tables | none |
| SET-20 | partly | `launch::restore_after_a_kill_and_session_end`, `commandline::restore_by_arrangement`, `display_changes_move_and_resize_the_windows`, `cli_verbs` (`--layout span`) | Duplicate on real displays: manual. |
| SET-23 | proven | `playback::tests::timer_period_follows_the_settings_and_only_runs_while_needed` | none |
| SET-24 | proven | `settings_reach_the_player_launches` (wait time reaches the launch), `failures_are_reported_and_cleaned_up` (20 s default, `PlayerLoadTimeout`) | none |
| SET-27, 28 | partly | lively-desktop input tests (`movement_routes_to_eligible_surfaces_and_wheel_queues_nothing`, `allowed`), core `Input::reconcile` registers only while wallpapers need input | Real mouse: manual. |
| SET-31, 33, 34, 35, 44 | proven | `media_routing_tables`, `routing_matches_upstream_and_keeps_desktop_picture_tests_isolated` (the stream flag is in `plugins::select`) | none |
| SET-32, 51 | proven | `settings_reach_the_player_launches` (hardware decoding and scaler change the arguments for libVLC, VLC, WMF, mpv); player behaviour is tested in lively-player-media | none |
| SET-36 | proven | `tests/preview.rs` runs with `GifCapture` off and on (`accepted_preview_records_sixty_gif_frames`) | none |
| SET-40, 41 | open | the core only reads `WallpaperDir` at start (`startup::unusable_library_falls_back_and_is_saved`) | The folder change with copy is the UI's (LIB-54). |
| SET-47, 77 | proven | `bundles_are_installed_once` | none |
| SET-49, 65 | proven | PAUSE volume rows, `screensaver_plan_follows_the_arrangement`, `cli_verbs` (volume kept across a layout change) | none |
| SET-52 | partly | `wallpapers::tests` WEB-20 (the profile is kept only with the disk-cache setting) | none |
| SET-59..61, 64, 66..69 | proven or partly | the SCR table (64 manual) | see SCR |
| SET-78 | proven in lively-shell | taskbar crash timer tests | none here |
| SET-79, 80 | proven | PAUSE-19 | none |
| SET-09, 21, 38, 39, 42, 43, 46, 55, 57, 58, 71, 73, 75, 76 | open here | UI, shell or manual (taskbar theme and tray rows in lively-shell) | see the owner |

### MPV-21 and VLC-03 pass (2026-12-17)

Defects fixed:
- `VLC-03`: `Backend::Vlc` previously shared `protocol: false` with `Backend::Application`, causing `LivelyVolumeCmd` to call `set_application_volume` on external VLC instead of doing nothing (`VideoVlcPlayer.cs:145`), and `Wallpapers::set` still created a `SaveData\wpdata` property copy even though `VideoVlcPlayer.LivelyPropertyCopyPath` is `null`. Added `ProcessLaunch::mixer_volume` (`true` only for `Backend::Application`) and skipped `property_copy` for `Backend::Vlc`.

| row | status | test names | what is missing |
| --- | --- | --- | --- |
| MPV-21 | proven | `wallpapers::tests::mpv_wallpapers_receive_no_forwarded_input` (`video`, `gif`, `picture`, `videostream`: `is_device_input_allowed` is false, attached and active `WallpaperSurface::input` is `None`, `InputForwarder` forwards nothing); `lively-common` `device_input_is_allowed_per_wallpaper_type` | none |
| VLC-03 | proven | `native_players::tests::external_vlc_controls_are_no_ops_or_unsupported_without_error` (pause, resume, volume, mute, slider, scaler are no-ops without touching the mixer; screenshot replies `Type: 3, Success: false` with unsupported reason), `native_factory::tests::settings_reach_the_player_launches` (`protocol: false`, `mixer_volume: false`, `Screenshot::Unsupported`), `wallpapers::tests::external_vlc_controls_succeed_or_report_unsupported_without_error` (no property copy created, seek ignored, control/property messages succeed, unsupported screenshot reply does not error to the user) | none |

### PLAY-14, WDOG-01/02, IPC-04/06, AUD-01, APP-01..05/07, TYPE-13, CLI-39, L10N-01/03/05/06, UPD-08 pass (2026-12-17)

Defects fixed:
- `PLAY-14`: `wallpapers::Wallpapers::event` returned early without logging when a shared web-host error envelope lacked `id` or had `id: ""`, and fatal `Category: 1` console errors hit `bail!` without logging. Extracted `log_console_message`, added `primary: bool` (true in `Wallpapers::new`, false in `start_ids_at`) so host-wide messages are logged once, and updated `native_players::process` to drain remaining stdout lines (200 ms timeout) when `child.wait()` finishes first.
- `APP-03`/`APP-04`: `native_players::process` previously called `lively_common::platform::process_window` instead of `lively_common::platform::system::probe_process_or_game_window`. Added `ProcessLaunch::window_kind` and switched non-protocol polling to `probe_process_or_game_window` (PID-scoped `"Engine"` check for Godot; `"Play!"` `BM_CLICK` dismissal for Unity).
- `L10N-05`/`L10N-03`/`L10N-06`: `resources.rs` previously called `GetUserDefaultUILanguage` + `LCIDToLocaleName` instead of `GetUserPreferredUILanguages(MUI_LANGUAGE_NAME = 0x8)` (`ResourceService.cs:88-113`), did not fall back to `en-US` on empty strings (present in `bn-BD`, `hi-IN`, `pt-PT`), and lacked culture-tag validation. Added `is_valid_culture_tag`, `resolve_language`, `Resources::active_with_preferred`, `Resources::set_culture`, and `Resources::set_culture_with_preferred`; `host.rs` calls `state.resources.set_culture(...)`.
- `UPD-08`: Extracted `Updater::prepare_channel_switch`; `host.rs` `"update.switch_release_channel"` runs it and then `install_update` -> `run_installer` -> `Updater::install`. `Updater::switch_channel`, which only its test called, is removed and the test drives the functions the app runs.
- Review pass (2026-12-17): `APP-04` the Unity `"Play!"` click is posted (`PostMessageW`), no longer sent, so a game that hangs in its click handler cannot freeze the one `current_thread` runtime (`lively-common` `game_windows.rs::unity_play_click_does_not_block_a_hung_dialog`: probe returns in < 500 ms against a 3 s handler; failed with `SendMessageW`: blocked 3.05 s). `PLAY-14` a console message of an id that is not running is logged only by the engine whose id range holds it (`Wallpapers::start_ids_at(range)`, `owns`), so open viewer windows no longer log the desktop's messages again; ids that are not numbers and messages without id stay with the primary engine. `L10N-06` `Resources::set_culture` now calls `set_culture_with_preferred`; no second copy.

| row | status | test names | what is missing |
| --- | --- | --- | --- |
| PLAY-14 | proven | `wallpapers::tests::host_and_native_console_errors_are_logged`, `wallpapers::tests::console_message_is_logged_once_with_secondary_engines` (one primary and four secondary engines, each fed every event: own-range ids, a non-numeric id, an empty id and no id are each logged once; failed with every engine logging), `tests/playback.rs::player_panics_reach_the_core_log` (`fake_media` panic + `fake_web` `--multi` panic envelope logged once per exit via `primary: bool`) | A late message of a closed viewer window, once the window itself is gone, is logged by no engine |
| WDOG-01 | proven | `tests/watchdog_crash.rs::watchdog_starts_lazily_with_core_pid_and_tracks_player_lifecycle` (absent before first wallpaper, started once with core PID on first set) | none |
| WDOG-02 | proven | `tests/watchdog_crash.rs::watchdog_starts_lazily_with_core_pid_and_tracks_player_lifecycle` (`ADD <pid>` on start, `RMV <pid>` on close via `LIVELY_WATCHDOG_RECORD`) | none |
| IPC-04 | proven (core `--no-desktop`) | `tests/playback.rs::ipc_handshake_attaches_hwnd_honors_wploaded_and_applies_default_volume` (`msg_hwnd` becomes visible at virtual display bounds `0,0,320,240`) | real Explorer/WorkerW attachment is covered by DESK manual checks |
| IPC-06 | proven | `tests/playback.rs::ipc_handshake_attaches_hwnd_honors_wploaded_and_applies_default_volume` (`load-fail` reports `PlayerLoadFailed` with nothing running; `clean` reaches ready and receives volume) | none |
| AUD-01 | proven | `tests/playback.rs::ipc_handshake_attaches_hwnd_honors_wploaded_and_applies_default_volume` (default `AudioVolumeGlobal == 75`, `{"Type":9,"Volume":75}` received by `fake_media`) | none |
| APP-01 | proven | `tests/app_wallpapers.rs::program_wallpaper_cwd_args_delay_styles_pause_and_close` (cwd equals program folder; quoted `--tag "hello world"` preserved) | none |
| APP-02 | proven | `tests/app_wallpapers.rs::program_wallpaper_cwd_args_delay_styles_pause_and_close` (`--delay-ms 350` within `WallpaperWaitTime = 5000`) | none |
| APP-03 | proven | `tests/app_wallpapers.rs::godot_engine_and_unity_play_dialog_wallpapers` (`--godot`: attaches `Engine` class window, ignores decoy) | none |
| APP-04 | proven | `tests/app_wallpapers.rs::godot_engine_and_unity_play_dialog_wallpapers` (`--unity-dialog`: clicks `"Play!"` and attaches follow-up game window), `lively-common` `tests/game_windows.rs::unity_play_click_does_not_block_a_hung_dialog` (click is posted: a hanging handler does not block the probe, the dialog is not returned and not clicked twice) | none |
| APP-05 | proven | `tests/app_wallpapers.rs::program_wallpaper_cwd_args_delay_styles_pause_and_close` (caption/thickframe/sysmenu cleared, menu item count 0, `WS_EX_TOOLWINDOW \| WS_EX_NOACTIVATE` set) | manual visual check of a real windowed program |
| APP-07 | proven | `tests/app_wallpapers.rs::program_wallpaper_cwd_args_delay_styles_pause_and_close` (heartbeat counter advances while paused; `close(1)` waits until process exits) | none |
| TYPE-13 | proven | `tests/app_wallpapers.rs::{program_wallpaper_cwd_args_delay_styles_pause_and_close, godot_engine_and_unity_play_dialog_wallpapers}`, `plugins::tests::routing_matches_upstream_and_keeps_desktop_picture_tests_isolated` | `bizhawk`/`unityaudio` exercised only by routing unit test, not dedicated fixtures |
| CLI-39 | proven | `commandline::tests::screensaver_fade_flag_overrides_setting` (`None`/`Some(true)`/`Some(false)` against setting `false`/`true`, plus `lively_cli::parse`) | none |
| L10N-01, L10N-03, L10N-05, L10N-06 | proven (core) | `resources::tests::preferred_languages_fallbacks_and_invalid_culture_setter`; Python diff of 47/47 `crates/lively-core/resources/*.json` vs `src/Lively/Lively/Properties/Resources*.resx` (`counts: 47 47 diff: set() mismatches: []`) | UI catalogues tracked in `crates/lively-ui/PARITY_EVIDENCE.md` |
| UPD-08 | proven (unit/logic) | `updater::tests::channel_switch_decision_and_download` (`prepare_channel_switch` + `run_installer`: packaged refusal `"msix not supported."`, same-channel no-op, cross-channel fetch + SHA-256 verify + launch of a script with upstream's silent arguments read back) | no real packaged (MSIX) build; the real Inno installer is not run |

Validation (`CARGO_TARGET_DIR=D:\lively-rs\target-lively-core`, `bench/QUIET` absent):
- After `PLAY-14`/`WDOG`/`IPC`/`AUD-01`: `cargo clippy -p lively-core -j 2 --all-targets -- -D warnings` (ok), `cargo test -p lively-core -j 2 --lib` (80 passed), `--test playback -- --include-ignored --test-threads=1` (7 passed), `--test watchdog_crash -- --include-ignored --test-threads=1` (2 passed).
- After `APP`/`CLI-39`/`primary`: `cargo clippy` (ok), `--lib` (81 passed), `--test app_wallpapers -- --include-ignored --test-threads=1` (2 passed).
- Review pass 2026-12-17 (`LIVELY_MPV` unset): `cargo fmt -- --check`, `cargo clippy -p lively-core --all-targets --locked -- -D warnings` (ok), `cargo test -p lively-core --locked` (lib 84 passed; `pipes` 1, `screenshot_timeout` 1, `web_runtime` 1 passed; the rest ignored), `--test app_wallpapers --test playback --test rpc -- --ignored --test-threads=1` after `cargo build -p lively-core -p lively-watchdog -p lively-player-media -p lively-player-web --bins --examples` (2 + 7 + 1 passed, 0 failed).
- Final after `primary: bool`, `L10N`, and `UPD-08`: `cargo fmt -p lively-core -- --check`, `cargo clippy -p lively-core -j 2 --all-targets -- -D warnings` (ok), `cargo test -p lively-core -j 2 --lib` (83 passed, 0 failed), `--test playback -- --include-ignored --test-threads=1` (7 passed, 0 failed), `--test watchdog_crash -- --include-ignored --test-threads=1` (2 passed, 0 failed), `--test app_wallpapers -- --include-ignored --test-threads=1` (2 passed, 0 failed).

### Tray, desktop reset, capture, and raw input pass (2026-12-17)

The C# references are the corresponding rows in `docs/PARITY.md`. The isolated tests reached the core handlers and intercepted the system setters where the real desktop was required. Each focused test failed under a temporary production-code mutation and passed with the production behavior restored.

| row | status | test | production call site | unproven |
| --- | --- | --- | --- | --- |
| TRAY-06 | partly | `tray_close_stops_all_displays_and_saves_layout` | `shell.rs:220`, `shell.rs:360` | Real tray click and on-screen close |
| TRAY-07 | partly | `tray_pause_toggles_between_always_paused_and_automatic` | `shell.rs:366`, `host.rs:1168` | Real tray indicator and pause rules after clicking Resume |
| TRAY-20 | partly | `tray_report_bug_opens_one_diagnostic_window` | `shell.rs:220`, `shell.rs:368` | Real tray click |
| TRAY-21 | partly | `tray_exit_requests_core_shutdown`, `shutdown_closes_both_players_ui_and_private_rpc_pipe` | `shell.rs:373`, `host.rs:1193` | Exit from the actual tray icon |
| START-25 | partly | `shutdown_closes_both_players_ui_and_private_rpc_pipe` | `host.rs:1193`, `host.rs:1206`, `host.rs:1220` | Real desktop refresh and icon removal |
| DESK-27 | partly | `dispose_closes_every_wallpaper_before_refreshing` | `host.rs:1193` | Explorer repaint after player teardown |
| DESK-08 | partly | `missing_worker_preserves_layout_for_one_reset_retry` | `host.rs:529`, `host.rs:541` | Live WorkerW recovery and timer timing. The raised-desktop reattachment path still uses the layer adapter's rebuild. |
| DESK-14 | partly | `only_unlock_with_the_setting_requests_an_immediate_reset` | `host.rs:500`, `host.rs:529` | Real session unlock and reattachment |
| DESK-15 | partly | `post_unlock_check_distinguishes_exited_from_loading_and_recovered` | `host.rs:516`, `host.rs:621` | Real session timing. The explicit invalid-WorkerW check still needs a validity accessor for the existing layer from `lively-desktop`. A fallible reattachment result from that crate would let core distinguish missing WorkerW from an individual surface attachment failure on the raised desktop. |
| DESK-19 | proven for concurrent set RPCs | `simultaneous_sets_wait_for_the_first_load_before_replacing_it` | `host.rs:736`, `host.rs:747` | Overlap with tray, CLI, and restore requests is not proven. |
| DESK-24 | partly | `desktop_picture_uses_the_loaded_players_capture_and_display` | `host.rs:1075`, `shell.rs:106`, `shell.rs:327` | Real `IDesktopWallpaper` setter and desktop image visible after quit |
| DESK-26 | partly | `accent_recomputes_from_the_primary_loaded_wallpapers_screenshot` | `host.rs:1075`, `shell.rs:320`, `shell.rs:327` | Visible taskbar accent on a supported Windows build |
| AUD-05 | partly | `duplicate_audio_uses_the_primary_display_before_and_after_volume_changes`, `duplicate_mutes_secondaries_and_restores` | `wallpapers.rs:349`, `wallpapers.rs:105` | Actual player output. External VLC and program wallpapers retain upstream's no-op mute behavior. |
| INP-03 | partly | `clicks_and_keys_only_reach_wallpapers_from_the_desktop` | `host.rs:471`, `input.rs:63` | Real foreground transitions and hardware clicks and keys |
| INP-04 | partly | `background_mouse_movement_follows_the_setting` | `host.rs:471`, `input.rs:96` | Real mouse movement with another app focused |
| INP-10 | partly | `screensaver_registers_mouse_and_keyboard_with_forwarding_off` | `host.rs:445`, `screensaver.rs:375` | Physical input closes the screensaver. The test queried both Win32 registrations and passed a decoded key to the production handler. |

The Rust core retains its player crash recovery. A player that recovers before the one-second unlock check keeps the recovered process. The reset keeps the saved layout and reports an error when WorkerW also fails on the retry. Screensaver raw-input registration is scoped to the active screensaver and released before wallpaper forwarding claims the devices again. Picture API wallpapers use their source image for the accent. The Rust core serializes concurrent set RPCs while other commands and player events can still be dispatched.

Manual verification belongs on a disposable Windows instance with the Rust build. Use two displays and an active UI for tray Close, Pause, Report bug twice, and Exit. For Pause, configure a rule that pauses while an editor is focused, then return the tray policy to automatic while that rule applies. Verify the tray indicator, both player exits, a refreshed desktop, and the disappearing RPC endpoint on Exit. Enable restart after lock, then lock and unlock with a wallpaper active and check for replacement player PIDs. With the setting off, compare a healthy player and one that exits during unlock. To check the WorkerW retry, return a missing-layer error from the first initialization in a debugger during a reset and observe the next attempt approximately 500 ms later. Enable desktop auto wallpaper, apply a distinctive video, quit, and compare the resulting Windows background on its monitor. On a Windows build supported by the taskbar adapter, apply distinguishable colors on primary and secondary displays and check that the taskbar follows changes on the primary. In duplicate mode, use an audio-enabled web wallpaper and verify that the secondary audio stays silent as the global volume changes. Use an input-logging wallpaper to compare clicks and keys on the desktop and in a focused editor, then repeat mouse movement with the always-forward option on and off. Set input forwarding and lock on resume off, start the screensaver, and press a physical key to check that it closes.

Part B was deferred under the brief's time allowance for Part A.

Validation used `CARGO_TARGET_DIR=D:\lively-rs\target-lively-core`. Formatting exited 0. Clippy ended with ``Finished `dev` profile [unoptimized + debuginfo] target(s) in 12.42s``. The default test command passed 98 library tests and three integration tests (`pipes`, `screenshot_timeout`, and `web_runtime`). The fixture build and ignored test command covered six suites, with tests run serially within each binary.

```text
cargo fmt -p lively-core -- --check
cargo clippy -p lively-core --all-targets --locked -- -D warnings
cargo test -p lively-core --locked
cargo build -p lively-core -p lively-watchdog --bins --examples --locked
cargo test -p lively-core --locked --test launch --test playback --test screensaver --test windows --test native_fixtures --test close_completion -- --ignored --test-threads=1
```

Exact test summaries in run order for the library, `close_completion`, `launch`, `native_fixtures`, `playback`, `screensaver`, and `windows`.

```text
test result: ok. 98 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 3.84s
test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 12.78s
test result: ok. 5 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 14.24s
test result: ok. 7 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 39.82s
test result: ok. 8 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 29.61s
test result: ok. 6 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 22.72s
test result: ok. 2 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 2.30s
```

The default Rust profile was absent after validation, and no process from the core test target remained.
