# lively-shell progress

READY TO WIRE

The API is stable. `cargo fmt`, `cargo clippy -p lively-shell --all-targets -- -D
warnings` and `cargo test -p lively-shell` pass (75 passed, 1 ignored). The
ignored test (real tray icon, real backends, taskbar untouched) was run and
passed. `examples/wiring.rs` compiles; it was not run.

## Layout

| File | Content |
|---|---|
| `src/tray.rs` | menu model, icon state, random wallpaper choice |
| `src/startup.rs` | Run value and MSIX task policy, directories, session end, error boxes, update schedule, theme |
| `src/logging.rs` | per-run log files, panic hook, startup record |
| `src/taskbar.rs` | taskbar theme policy, average colour |
| `src/native/shell.rs` | `Shell`: hidden window, events, timers |
| `src/native/{icon,menu,system,taskbar}.rs` | Win32 adapters |
| `assets/` | upstream tray and menu icons, copied from `src/Lively/Lively/Resources` |

## Wiring guide

Depend on `lively-shell.workspace = true`. All calls are on the main thread.

1. Only after winning the single-instance election (a forwarding instance must
   not create logs or empty directories):
   - `RunLog::open(&paths.log_dir, &logging::local_stamp())`, `install()`,
     `system_record(&native::system::system_record(version))`.
   - After loading settings and before restoring wallpapers:
     `startup::prepare_directories(&paths, wallpaper_dir, save_fallback)`.
   - Not with `--no-desktop` or in tests:
     `native::system::apply_windows_startup(name, settings.startup, exe)`.
2. `Shell::new(ShellConfig, texts, handler)`. `texts` looks up a key in the
   converted RESX table. Drop order: the shell before anything the handler uses.
3. Handle events:

   | Event | Core does |
   |---|---|
   | `Menu(a)` with `a.ui_request()` | UI running: send `running_line`; else start it with `launch_args` |
   | `Menu(Close)` | close all wallpapers |
   | `Menu(TogglePause)` | flip the policy, then `set_paused` |
   | `Menu(Change)` | `tray::change_wallpaper(dir, arrangement, displays, tray::library_wallpaper(paths), tray::random_below())`, set each |
   | `Menu(ReportBug)` | open the diagnostic window, one at a time |
   | `Menu(Exit)` | close the UI, `shell.shutdown()`, quit |
   | `UpdateCheckDue` | check, then `shell.update_checked(AppUpdateStatus(status), ui_visible)` |
   | `ThemeChanged` | restyle anything else that has a theme |
   | `ReleaseInstance` | give up the pipe or mutex, **inside the handler** |
   | `EndSession` | close wallpapers and restore the desktop, **inside the handler** |

4. Feed state:
   - `set_paused` on every policy change, also from CLI and RPC.
   - `wallpapers_changed(paths)` after wallpapers load or close.
   - `update_checked` after every check, also manual ones. A scheduled check
     that is never reported stops the schedule.
   - On a setting that **changed**: `set_tray_visible`, `set_app_theme`,
     `set_taskbar_theme`, `set_texts`.
   - `wallpaper_error(ui_visible, message)` where a wallpaper error is published.
     `ui_visible` means the UI window is visible.
   - After a screenshot, if `taskbar::needs_accent(..)`:
     `taskbar::average_image(path)` (may run on a worker), `set_taskbar_color`.
5. Errors: `startup::startup_error(&mut ErrorBox, &error)` around startup;
   `startup::forwarding_error(&mut ErrorBox, &error)` when forwarding fails.

Things to change in `lively-core` while wiring:

- Remove the `WM_QUERYENDSESSION` and `WM_ENDSESSION` arms from
  `message_window.rs`; the shell answers them and quits in order.
- Core messages use `eprintln!`; only `tracing` events reach the log.
- Make the process per-monitor-V2 DPI aware (upstream's `app.manifest`), or the
  tray icon is loaded at 16 px and scaled.
- `settings.set_settings` rejects a `startup` change; call
  `apply_windows_startup` there.
- On first run, show the UI (START-18).
- Private window messages `WM_APP + 0x150..0x160` are the shell's. When core
  matches broadcasts in its loop, also compare `msg.hwnd` with its own window.
- While the tray menu is open, its modal loop discards thread messages. The
  queued RPC calls are handled when the menu closes.

`state.rs` has `RUN_VALUE = "LivelyRust"`, START-21 asks for `Lively`
(`startup::RUN_VALUE_NAME`). With `Lively`, enabling or disabling startup in a
development build overwrites or removes the installed upstream's entry. Decide
before wiring.

## Parity

"Shell" means done and tested here; the row closes when core makes the call in
the guide. Test names are in the module of the Rust item.

### Tray

| Row | Rust item | Test, or manual check |
|---|---|---|
| TRAY-01 | `tray::TOOLTIP`, `WinIcon` | `tooltip_and_long_texts_are_terminated`; hover |
| TRAY-02 | `Shell` callback -> `Menu(Open)` | `double_click_opens_and_other_ids_are_ignored` |
| TRAY-03 | `Shell::set_tray_visible` | `a_hidden_icon_is_not_shown` |
| TRAY-04 | `Menu::items`, `menu::Popup` | `menu_order_matches_upstream`, `popup_mirrors_the_model` |
| TRAY-05 | `Action::Open`, `ui_request` | `ids_round_trip_and_ui_requests_match_the_runner`; click |
| TRAY-06 | `Action::Close` (core closes) | click with two displays |
| TRAY-07 | `Action::TogglePause` (core flips) | `pause_state_checks_the_item_and_greys_the_icon`; click |
| TRAY-08 | `Shell::set_paused` | same test; `--play false` from the CLI |
| TRAY-09 | `tray::change_wallpaper` | `per_display_gives_different_wallpapers_and_repeats_the_first` |
| TRAY-10 | `tray::change_wallpaper` | `span_and_duplicate_set_one_wallpaper_or_nothing` |
| TRAY-11 | `random_wallpapers`, `library_wallpaper` | `random_choice_uses_both_folders_and_skips_broken_ones`, `default_validator_loads_only_real_wallpaper_folders` |
| TRAY-12 | `Shell::wallpapers_changed` | `customise_is_enabled_only_with_a_property_file`, `customise_follows_the_running_wallpapers` |
| TRAY-13 | `Action::Customise.ui_request()` | `ids_round_trip_...`; click with UI closed and open |
| TRAY-14 | `Menu::packaged` | `packaged_menu_has_no_update_item_or_separator` |
| TRAY-15, 16, 18, 19 | `Menu::items` | `update_status_decides_text_and_enabled_state`, `labels_are_looked_up_except_the_literal` |
| TRAY-17 | `Action::Update.ui_request()` | same; click with a fake release feed |
| TRAY-20 | **open**: `Menu(ReportBug)` only | no Rust diagnostic window exists; core or UI must add it, single instance |
| TRAY-21 | `Action::Exit` (core quits) | exit with the UI open |
| TRAY-22 | `menu::MenuTheme`, `ThemeState` | `menu_theme_loads_on_current_windows`; **look** at the menu in both themes |
| TRAY-23 | `tray::popup_alignment` | `menu_opens_away_from_the_nearest_corner`; taskbar on each edge |
| TRAY-24 | `Shell::set_texts` | `texts_follow_the_resolver_at_each_build`, `balloons_use_the_callers_texts` |
| TRAY-25 | `Drop for Tray` | `creation_shows_the_icon_and_drop_removes_it`; exit |

### Start

| Row | Rust item | Test, or status |
|---|---|---|
| START-01, 02, 03 | lively-core / lively-ipc | already there, not repeated here |
| START-04 | `startup::forwarding_error` | `error_boxes_carry_the_error`; **core does not call it yet** |
| START-05 | lively-core (named pipe, no mutex to abandon) | left to core |
| START-06, 07 | `startup::exclusive_screensaver_mode` | `exclusive_screensaver_mode_is_never_used_when_packaged`; **mode itself open in core** |
| START-08 | `logging::RunLog` | `rolls_over_by_size_...`, `a_new_run_keeps_...`, `lines_use_the_nlog_layout_...`, `tracing_events_reach_...`; **UI log is lively-ui's** (`RunLog::open(&paths.log_dir_ui, ..)`) |
| START-09 | `system::system_record` | `system_record_is_filled_in`, `system_record_has_every_field`; read a real log |
| START-10 | `RunLog::install_panic_hook` | `a_panic_on_another_thread_is_logged` |
| START-11 | `startup_error`, `ErrorBox` | `error_boxes_carry_the_error`; unwritable data directory |
| START-12 | `Shell`, `session_message` | `end_session_cleans_up_before_the_core_quits` |
| START-13 | same | `restart_manager_query_releases_and_answers_yes`; install an update over it |
| START-14 | `ShellEvent::EndSession` | same as START-12; log off with wallpapers running |
| START-15 | `Shell::wallpaper_error` | `wallpaper_errors_show_only_while_the_ui_is_hidden` |
| START-16 | **open** | needs the screensaver service in core |
| START-17 | lively-core | already there |
| START-18 | **open** | core does not show the UI on first run |
| START-19 | `ShellConfig::taskbar_theme` | `timer_runs_only_while_a_theme_is_active` |
| START-20 | `system::apply_windows_startup` | `run_value_is_written_and_removed_in_a_private_key`, `packaged_task_respects_user_and_policy_blocks`; sign in again (MSIX task untested in a package) |
| START-21 | `startup::register_startup` | `run_value_is_named_lively_and_quoted` |
| START-22 | `ThemeState`, `Shell` | `windows_theme_changes_are_followed_while_auto` |
| START-23 | `UpdateSchedule` | `updates_are_checked_at_30_seconds_then_periodically`, `update_checks_are_due_on_schedule` |
| START-24 | `Tray::update_checked` | `update_balloon_shows_once_per_run`, `update_seen_in_the_ui_uses_up_the_balloon` |
| START-25 | `Shell::shutdown` (icon, taskbar) | `end_session_...`; wallpapers, desktop and RPC are core's |
| START-26 | `startup::prepare_directories` | `temporary_directories_are_emptied_...`, `emptying_removes_a_junction_but_not_its_target` |
| START-27, 28 | same | `temporary_directories_are_emptied_and_missing_ones_created` |
| START-29 | same | `unusable_wallpaper_directory_falls_back_and_is_saved` |

### Taskbar

This computer runs build 28020, where theming is off by design, so **no row was
checked on a real taskbar**. All manual checks need Windows 10.

| Row | Rust item | Test |
|---|---|---|
| TASK-01 | `taskbar::supported`, `system::windows_version` | `version_gate_is_at_22621_1343` |
| TASK-04 | `Taskbar::start` | `clear_is_fully_transparent` |
| TASK-05 | same | `blur_uses_blur_behind` |
| TASK-06 | same | `fluent_is_acrylic` |
| TASK-07 | same | `color_keeps_the_previous_accent` |
| TASK-08, 09 | `Taskbar::set_color`, `pack` | `wallpaper_themes_tint_with_the_screenshot_colour` |
| TASK-10 | `average_image` | `average_colour_is_the_mean_of_the_image`; **core must take the screenshot** |
| TASK-11 | `WinTaskbars`, `Shell` timer | `primary_and_every_secondary_taskbar_are_addressed` (stand-in windows), `the_taskbar_timer_runs_only_while_a_theme_is_active` |
| TASK-12 | `Taskbar::stop`, `Drop` | `timer_runs_only_...`, `end_session_...` |
| TASK-13 | `Taskbar::unlocked` | `unlock_and_drop_reset_the_taskbar`, `the_taskbar_timer_...`; lock and unlock |
| TASK-14 | `incompatible`, `WinConflicts` | `another_taskbar_tool_disables_the_service`, `other_tools_are_detected_by_mutex_and_process` |
| TASK-15 | `Taskbar::tick` | `a_failed_apply_stops_the_service` |

## Differences from upstream

- The menu is a native popup in Windows' own light or dark style, not the
  WinForms renderer's colours. Dark mode uses `uxtheme` ordinals 135 and 136.
- Its modal loop holds up the core's main loop while it is open.
- The taskbar gate includes the update revision. Upstream compares
  `Environment.OSVersion`, which as far as known carries none, so it treats
  every 22621.x as supported.
- Logoff and shutdown are never vetoed, and the quit happens at
  `WM_ENDSESSION`; upstream quits already at the query. A cancelled session end
  (`wParam` 0) does not quit.
- Log cleanup deletes only files named like logs (NLog deletes any `*.txt`).
  There is no debugger target. Other libraries log from Warn up.
- Directory cleanup continues past a locked file or failed directory. An empty
  `WallpaperDir` falls back instead of creating folders in the current directory.
- "Change wallpaper" per display never repeats while there are enough
  wallpapers; upstream reshuffles on every access and can.
- A screenshot colour arriving after the user chose None does not restart the
  taskbar service.
- A vanished taskbar window is skipped; a refused accent on a live one stops the
  service (upstream ignores the result). Reset is posted, not sent.
- A tray icon Explorer refuses is retried after 2 to 60 s instead of given up.
- Update checks use exact deadlines, not a 5 minute tick.
- A release build aborts on panic: it is logged, but the icon stays until
  hovered.

## For other owners

- `lively_common::logging::rolling_dispatch` rotates daily with a different name
  and does not match START-08; this crate does not use it.

## Row audit, 2026-12-17 (rows still `todo` in PARITY.md)

Status words: **proven** = the whole row's stated check passes; **partly** = the
code is proven by the test named, the row also lists a manual step that was not
done (it is written out); **core** = the missing piece is in `lively-core`.
"Broken" = the code was changed on purpose, the test failed, the code was
restored. Build: `CARGO_TARGET_DIR=D:\lively-rs\target-lively-shell`, 76 passed,
1 ignored (real tray icon, not run). This computer runs build 28020, where
taskbar theming is off by design: no TASK row was checked on a real taskbar.

| Row | Status | Test | Broken | Remaining step |
|---|---|---|---|---|
| TASK-01 | proven | `taskbar::tests::version_gate_is_at_22621_1343`, `native::system::tests::the_windows_version_includes_the_update_revision` (new: compares `windows_version()` with what `cmd /c ver` prints) | yes, both | none. See "Version gate" below |
| TASK-02, 03 | lively-ui | | | see "Version gate" |
| TASK-04, 05, 06 | partly | `clear_is_fully_transparent`, `blur_uses_blur_behind`, `fluent_is_acrylic` | yes | Windows 10: set the theme, the taskbar becomes transparent, blurred, acrylic |
| TASK-07 | proven | `color_keeps_the_previous_accent` | yes | none (saving the setting is lively-ui) |
| TASK-08, 09 | partly | `wallpaper_themes_tint_with_the_screenshot_colour` (AABBGGRR, alpha 200 and 125) | yes | Windows 10: apply a red wallpaper, the taskbar tints red |
| TASK-10 | proven | `average_colour_is_the_mean_of_the_image`. ImageMagick's rounding of its 16-bit scale is not reproduced bit for bit (at most 1 off) | yes | none; `lively-core/src/shell.rs:273` calls `average_image` |
| TASK-11 | partly | `native::taskbar::tests::primary_and_every_secondary_taskbar_are_addressed` (stand-in windows, real calls), `native::shell::tests::the_taskbar_timer_runs_only_while_a_theme_is_active` (real window timer, 500 ms interval asserted in `taskbar::tests::timer_runs_only_while_a_theme_is_active`) | yes | Windows 10 with two monitors: open Start, the theme returns within 0.5 s |
| TASK-12, 13 | partly | `timer_runs_only_while_a_theme_is_active`, `unlock_and_drop_reset_the_taskbar`, `native::shell::tests::end_session_cleans_up_before_the_core_quits` | yes | Windows 10: choose None, quit, lock and unlock |
| TASK-14 | proven | `another_taskbar_tool_disables_the_service` (probe order and failure), `native::taskbar::tests::other_tools_are_detected_by_mutex_and_process` (real mutex and process) | yes | none |
| TASK-15 | proven | `a_failed_apply_stops_the_service` (log entry and stopped timer) | yes | none |
| TRAY-01 | partly | `native::icon::tests::tooltip_and_long_texts_are_terminated` (the text in `NOTIFYICONDATA`) | yes | hover the icon |
| TRAY-02 | partly | `native::shell::tests::double_click_opens_and_other_ids_are_ignored` | no | double-click the icon |
| TRAY-03 | partly | `a_hidden_icon_is_not_shown`, `tray::tests::visibility_follows_the_setting_and_drop_removes_the_icon` | no | toggle the setting in the UI |
| TRAY-04 | partly | `tray::tests::menu_order_matches_upstream`, `native::menu::tests::popup_mirrors_the_model` | yes | right-click the icon |
| TRAY-05, 13, 17 | partly | `ids_round_trip_and_ui_requests_match_the_runner` | no | click with the UI closed and open |
| TRAY-06 | core | the menu event is `Menu(Close)`; closing is `lively-core` | | click with wallpapers on two displays |
| TRAY-07 | partly | `pause_state_checks_the_item_and_greys_the_icon` (check mark and grey icon); the flip of the policy is `lively-core` | | click the item twice |
| TRAY-08 | partly | same test | | run `Livelycu app --play false` and look at the tray |
| TRAY-20, 21 | core | the shell only reports `Menu(ReportBug)` and `Menu(Exit)` | | click twice / exit with the UI open |
| TRAY-22 | partly | `native::menu::tests::menu_theme_loads_on_current_windows` | no | open the menu in both Windows themes and look |
| TRAY-23 | partly | `tray::tests::menu_opens_away_from_the_nearest_corner`. Fixed: the middle was compared with `width / 2` rounded down, upstream's `x < width * 0.5` puts the middle pixel of an odd-sized monitor in the left half | yes | taskbar on each edge, two monitors |
| TRAY-24 | partly | `texts_follow_the_resolver_at_each_build` | no | change the language, reopen the menu |
| TRAY-25 | partly | `creation_shows_the_icon_and_drop_removes_it` | no | exit, look at the notification area |
| START-04 | core | `error_boxes_carry_the_error`; `lively-core/src/host.rs:228` now calls `forwarding_error` | | hold the single-instance pipe with no server, start the core |
| START-10 | proven in the shell | `logging::tests::a_panic_on_another_thread_is_logged`; `host.rs:1070` installs the hook | yes | none |
| START-11 | partly | `error_boxes_carry_the_error`; wired at `host.rs:1056` and `runner.rs:156` | no | unwritable data directory, start |
| START-13, 14 | partly | `restart_manager_query_releases_and_answers_yes`, `logoff_is_allowed_and_quits_at_end_session` | no | install an update over a running core / log off with wallpapers |
| START-15 | partly | `wallpaper_errors_show_only_while_the_ui_is_hidden`, `tray::tests::wallpaper_errors_show_only_while_the_ui_is_hidden` | yes | delete a wallpaper file, set it with the UI closed, then open |
| START-19 | proven | `timer_runs_only_while_a_theme_is_active` (no timer, no taskbar call for `none`) | yes | none; core passes the theme at start |
| START-20, 21 | partly | `native::system::tests::run_value_is_written_and_removed_in_a_private_key`, `startup::tests::run_value_is_named_lively_and_quoted`. The app's default Run value is `LivelyRust` (identity); `Lively` is used with the upstream identity | no | sign in again with startup on |
| START-22 | partly | `windows_theme_changes_are_followed_while_auto` | no | switch the Windows app theme, open the menu |
| START-24 | proven | `tray::tests::update_balloon_shows_once_per_run`, `update_seen_in_the_ui_uses_up_the_balloon` | yes | none |
| START-25 | core | icon and taskbar are the shell's (`end_session_...`); wallpapers, desktop and RPC are core's | | quit with wallpapers running |

Version gate. Upstream compares `Environment.OSVersion.Version`, which .NET fills
with revision 0, both in the core service (`TranslucentTBService.cs:293`) and in
the settings page (`SettingsSystemViewModel.cs:52`). Effectively upstream treats
every build up to and including 22621 as supported, whatever the update
revision. `taskbar::supported` follows the documented gate instead (below
22621.1343, the revision read from `UBR`), so 22621.1343 and later do nothing.
That is the row's text and the evident intent; it differs from upstream only on
22621.1343 and later 22H2 updates. To follow upstream's effective behaviour
change one line: `(version.0, version.1, version.2) <= (10, 0, 22621)`.
`lively-ui` must use the same predicate as the core service, or the page shows a
section that does nothing. `lively-ui/src/settings_environment.rs:70`
(`taskbar_supported`) hides the section on the whole 22621 build and so hides it
on 22621.0 to 22621.1342 where theming works. It should call
`lively_shell::taskbar::supported(lively_shell::native::system::windows_version())`
(needs a `lively-shell` dependency in `lively-ui`, or the answer over RPC), or
use the same test with `UBR` read from `HKLM\SOFTWARE\Microsoft\Windows NT\CurrentVersion`:
`(major, minor, build, ubr) < (10, 0, 22621, 1343)`.
