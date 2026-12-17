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
