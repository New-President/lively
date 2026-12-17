# Parity evidence: web player

Rows of `docs/PARITY.md`. **Proven** means the complete row. **Partly** means the web host's
part is proven, or the behaviour exists and is not fully tested; the last column says which.
Tests without a prefix are in `tests/parity.rs`. `[unit]` is `src/lib.rs`, `[webview]` is
`tests/webview.rs`, `[common]` is `crates/lively-common/tests`.

Every test in `tests/parity.rs` was checked once by breaking the behaviour in the source and
seeing it fail, unless its row says otherwise. Player windows in these tests are placed off
all monitors.
`tests/webview.rs::real_webview_native_frame_scheduler_semantics` shares that setup (off-screen window,
`--disable-features=CalculateNativeWinOcclusion`): a window at the bottom of the real desktop is
covered by the user's windows, Chromium then stops native frames, and the page reported
`Error: []` (no frame callback in 600 ms). The earlier failure was not reproduced afterwards with
the old setup, so the occlusion cause is the likely one, not proven. The test now polls
`window.result` (bounded, 30 s) instead of a fixed sleep; assertions and default player
visibility/cadence are unchanged.

## WEB

| row | status | tests | what is missing |
| --- | --- | --- | --- |
| WEB-01 | proven | `entry_files_with_reserved_characters_load`; [webview] `real_webview_property_system_audio_pause_screenshot` | |
| WEB-02 | partly | [common] `stable_host_name_has_fixed_upstream_hash`; [webview] `virtual_origin_storage_survives_restart` | Upgrade: localStorage also needs upstream's profile folder, which the core does not pass (WEB-20). |
| WEB-03 | partly | [unit] `online_addresses_are_rewritten_like_upstream` | Covers a trailing slash with share parameters. Manual: apply a shader and observe playback, mute and hidden controls. |
| WEB-04 | partly | [unit] `online_addresses_are_rewritten_like_upstream` | Manual: apply a video and verify playback. The `https://localhost/` Referer fallback is wired through the WebView2 request event but was not exercised against YouTube. |
| WEB-05 | proven | `pause_stops_frames_and_media` | |
| WEB-06 | partly | | Manual only. The `HardwareMediaKeyHandling` flag is set. |
| WEB-07 | proven | `window_is_a_hidden_tool_window_until_placed` | |
| WEB-08 | proven | `background_before_load_follows_the_theme` | The row asks for a manual check; the test reads the pixel of a page that never answers. |
| WEB-09 | proven | `colour_scheme_and_scale_reach_the_page` | Following a theme change of the app while running is the core's (upstream reads it at start too). |
| WEB-10 | proven | `volume_mutes_and_browser_ui_is_disabled` | |
| WEB-11 | partly | `volume_mutes_and_browser_ui_is_disabled`; [unit] `only_a_numeric_port_enables_debugging` | Manual: launch with a numeric debug port and confirm DevTools opens and context menus and accelerators are enabled. |
| WEB-12 | partly | [unit] `only_a_numeric_port_enables_debugging` | Manual: set a port; developer tools should open. |
| WEB-13 | partly | [unit] `only_web_and_mail_links_reach_the_default_browser`; `pop_ups_load_in_view_only_when_asked_to` (no gesture: nothing opens) | Manual: a real click with mouse forwarding. No test starts the default browser. |
| WEB-14 | proven | `downloads_are_cancelled` | |
| WEB-15 | proven | `a_dead_render_process_is_reported` | |
| WEB-16 | proven | `pause_stops_frames_and_media`, `a_page_playing_web_audio_still_pauses`, `hidden_and_paused_do_not_resume_each_other` | A refused `TrySuspend` (the page then stays paused, hidden and muted) could not be provoked and is not tested. |
| WEB-17 | partly | [unit] `media_is_paused_on_request_and_always_for_youtube` | Automatic media pause applies to online YouTube wallpapers. Manual: pause and resume an actual YouTube wallpaper. |
| WEB-18 | partly | `pause_before_load_is_not_lost` | A gated page stays unpaused during navigation and receives the queued pause after load. The core's send order and upstream CEF's extra one-second transition delay are outside the player check. |
| WEB-19 | proven | `online_pages_load_and_failures_show_the_error_page` | |
| WEB-20 | open | | Core: it passes one user-data folder for all wallpapers, not `PerScreen\Monitor_N`, `Span`, `Duplicate`, and ignores `CefDiskCache`. |
| WEB-21 | partly | `colour_scheme_and_scale_reach_the_page` | Core never passes `wallpaper_scale`. |
| WEB-22 | partly | `paused_pages_get_no_data_and_the_track_returns_on_resume` | Pause events are gated by the player. Statistics and track are gated by what the core sends. |
| WEB-23 | partly | `callback_payloads_match_upstream_and_missing_callbacks_are_harmless` (relay) | Core subscribes for `--audio` and `webaudio`; system capture is `lively-sysinfo`. |
| WEB-24 | partly | [unit] `upstream_launch_arguments_are_accepted` | The `--x` to `--wallpaper-x` rewrite is in the core. |
| WEB-25 | partly | `missing_runtime_exits_with_code_two` | Player exit and diagnostic covered using an empty runtime directory. Core mapping exists in `player_host.rs`; the resulting application error was not exercised here. |
| WEB-26 | open | | Core and packaging; out of the web host. |
| WEB-27 | proven | `closing_input_leaves_no_process` | |
| WEB-28 | proven | `screenshots_decode_in_every_format` | |
| WEB-29 | proven | `saved_properties_load_in_order_and_again_after_reload`, `reload_fetches_cached_resources_again` | The second test serves a script cacheable for an hour and counts server requests: a reload fetches it again (checked by turning `ignoreCache` off in the source: the test then fails). Reload while paused uses the same `reload()`; not separately tested. |
| WEB-30 | open | | Core: routing of `WebBrowser=cef` settings. |
| WEB-31 | partly | `pop_ups_load_in_view_only_when_asked_to` | Core sets `wallpaper_popups_in_view` for `WebBrowser=cef`. Manual: select `cef` and confirm a popup stays in the wallpaper through normal core launch. |
| WEB-32 | partly | [common] `exported_logs_include_web_host_log` | Export includes an existing `Cef/logfile.txt`. The WebView2 host leaves that file alone and does not create a replacement. WebView2 offers development-only error and network logging switches, with no documented equivalent to CEF's production log lifecycle. [Microsoft WebView2 browser flags](https://learn.microsoft.com/en-us/microsoft-edge/webview2/concepts/webview-features-flags) |

## JS

| row | status | tests | what is missing |
| --- | --- | --- | --- |
| JS-01 | proven | `saved_properties_load_in_order_and_again_after_reload` | |
| JS-02 | proven | `changes_reach_the_listener_with_upstream_types` | |
| JS-03 | proven | `saved_properties_load_in_order_and_again_after_reload` (load), `changes_reach_the_listener_with_upstream_types` (change) | |
| JS-04 | proven | `changes_reach_the_listener_with_upstream_types` | |
| JS-05 | proven | `changes_reach_the_listener_with_upstream_types` | Copying the original file over the copy is the UI's (PROP-27). |
| JS-06 | proven | `saved_properties_load_in_order_and_again_after_reload` | |
| JS-07 | partly | `callback_payloads_match_upstream_and_missing_callbacks_are_harmless` | The real page receives a JSON string with the fixture's keys and types. Live hardware samples come from `lively-sysinfo`. |
| JS-08 | partly | `callback_payloads_match_upstream_and_missing_callbacks_are_harmless` | A real page receives the complete fixture and the string `"null"`. Live media sessions and artwork are `lively-sysinfo`. |
| JS-09 | partly | `callback_payloads_match_upstream_and_missing_callbacks_are_harmless`, `a_hung_page_does_not_stall_the_host` | The real page receives three ordered 128-bin arrays. The capture rate and test tone belong to `lively-sysinfo`. |
| JS-10 | proven | `paused_pages_get_no_data_and_the_track_returns_on_resume` | |
| JS-11 | proven | `paused_pages_get_no_data_and_the_track_returns_on_resume` | |
| JS-12 | proven | `paused_pages_get_no_data_and_the_track_returns_on_resume`, `resume_reports_that_there_is_no_track` | |
| JS-13 | proven | `callback_payloads_match_upstream_and_missing_callbacks_are_harmless` (no callbacks, `const` callbacks), `callbacks_wait_for_the_first_navigation` (a page held in loading by an unanswered script receives state messages only after the load event, in order; audio samples sent meanwhile are dropped; checked by disabling the pre-load queue: calls then ran while the page was still `loading`) | |

## TYPE, PLAY, PROP, AUD, HW, NP, INP, PAUSE (web parts)

| row | status | tests | what is missing |
| --- | --- | --- | --- |
| TYPE-05 | partly | every test that loads a local page | Core routing by `WebBrowser`. |
| TYPE-06 | partly | `callback_payloads_match_upstream_and_missing_callbacks_are_harmless` | Core routing and `lively-sysinfo` capture. |
| TYPE-07 | partly | `online_pages_load_and_failures_show_the_error_page` | Core routing; manual add and apply. |
| TYPE-08 | open | | Core: it passes type `local` for `videostream`, so the address is read as a file path. It must pass `online`. |
| PLAY-04 | partly | `window_is_a_hidden_tool_window_until_placed` | Attaching and showing is the core's; manual check for flashes. |
| PLAY-05 | partly | every test waits for the window message | The 20 s kill is the core's. |
| PLAY-06 | partly | `closing_input_leaves_no_process` | The core must close or end the player. |
| PLAY-07 | partly | `a_panic_is_reported_before_the_player_dies`, `a_dead_render_process_is_reported` | Core writes the log. |
| PLAY-08 | partly | `screenshots_decode_in_every_format`, `hidden_and_paused_do_not_resume_each_other` | Timeouts are the core's. |
| PLAY-12 | partly | [unit] `upstream_launch_arguments_are_accepted` | Core passes the arguments. |
| PLAY-13 | open | | Manual: log off with a web wallpaper. The player does not exit by itself on the end-session message; Windows ends it. |
| PLAY-14 | partly | `a_panic_is_reported_before_the_player_dies` | The crashing binary sends an error console message on stdout in both modes. Shared-host errors have a `msg` envelope with no wallpaper `id`. Core forwards this event, but `wallpapers.rs` returns before logging when there is no `id`; core log integration remains open. |
| IPC-04 | partly | `window_is_a_hidden_tool_window_until_placed` | The emitted HWND belongs to the player process. Core desktop attachment remains to be tested. |
| IPC-06 | proven | `pause_before_load_is_not_lost`, `missing_local_wallpaper_reports_failed_load` | A gated navigation reports success after load and a missing local entry reports failure. |
| PROP-01 | partly | `saved_properties_load_in_order_and_again_after_reload` (with `FolderDropdown`) | The every-type model fixture is `lively-models`. |
| PROP-05 | partly | `changes_reach_the_listener_with_upstream_types` | UI must send `lp_dropdown_scaler`. |
| PROP-12 | partly | `unsupported_control_fails_the_whole_property_file` | UI error text and wiki link. |
| PROP-25 | partly | `changes_reach_the_listener_with_upstream_types` | UI sends the press. |
| PROP-27 | partly | `changes_reach_the_listener_with_upstream_types` | UI copies the file and reloads its panel. |
| other PROP | open | | No web host part. |
| TYPE-01..04, TYPE-09..14, PLAY-01..03, PLAY-09..11, AUD-01..04 | open | | No web host part; not worked on. |
| AUD-05 | partly | `volume_mutes_and_browser_ui_is_disabled` | Core chooses which copy gets volume 0. |
| AUD-06 | open | | `lively-sysinfo`. The player accepts `--wallpaper-audio-id` and does not use it. |
| HW-01..05 | open | | `lively-sysinfo`. The relay to the page is JS-07. |
| NP-01..04 | open | | `lively-sysinfo`. The relay is JS-08 and JS-12. |
| INP-02 | partly | `posted_mouse_and_keyboard_input_reaches_the_page` | Raw input is the core's. **Core defect, see below.** |
| INP-05 | partly | `posted_mouse_and_keyboard_input_reaches_the_page` (left button) | Swapped buttons are core/common. |
| INP-06 | partly | `posted_mouse_and_keyboard_input_reaches_the_page` | Choice of display is the core's; scan code not asserted by the page test. |
| other INP | open | | No web host part. |
| PAUSE-01..23 | open | | All in the core. The player's handling of pause is WEB-16, WEB-18, JS-10, JS-11. |

## INST and PKG

Inno Setup is not installed here, so `installer/lively.iss` has **not been compiled or run**.
Every behaviour of the setup program itself is therefore untested. The tests named below are
`installer/tests/test_package.py`; they read the script (resolved for `/DRelease` and
`/DSideBySide`), compare it with upstream's and try the pipe search against a real pipe.
"Upstream identity" rows hold for a `/DRelease` build.

| row | status | tests | what is missing |
| --- | --- | --- | --- |
| INST-01 | partly | `test_release_matches_upstream` | Run both install modes. |
| INST-02 | partly | `test_release_matches_upstream` | Inspect a built setup. |
| INST-03 | partly | `test_running_app_names_match_the_core`, `test_pipe_patterns_find_a_running_core` | Run setup and uninstall with each app running. |
| INST-04 | partly | `test_release_matches_upstream` | Install over upstream 2.2.1 in a VM. |
| INST-05 | partly | | Upgrade in a VM and check the library is intact. |
| INST-06 | partly | `test_assets` | Walk the wizard. |
| INST-07 | partly | `test_languages` | Pick two languages. |
| INST-08 | partly | `test_release_matches_upstream` | Install with and without the task. |
| INST-09 | partly | `test_release_matches_upstream`, `test_side_by_side_touches_nothing_of_upstream` | Core manages the value `LivelyRust`, not `Lively`. Registry check in a VM. |
| INST-10 | partly | `test_release_matches_upstream` | Silent install with and without the switch. |
| INST-11 | partly | | Run while the app is quitting; setup waits up to 30 s. |
| INST-12 | partly | `test_release_matches_upstream` | Build the output. |
| INST-13 | partly | | The builder supplies the offline runtimes; clean VM install. |
| INST-14 | partly | `test_release_bundle`, `test_core_layout` | No bundle zips or native runtime payload exist here; list installed files. |
| INST-15 | partly | `test_running_app_names_match_the_core` | Uninstall while running. The WMI termination has never run. |
| INST-16 | partly | `test_release_matches_upstream` | Uninstall interactively and silently. |
| PKG-01, 03, 04, 05, 07, 08, 09 | open | | Behaviour of `lively-common`, `lively-core` and `lively-ui`; nothing in `installer/` or `scripts/`. |
| PKG-02, 06, 10 | open | | Store identity: out of scope. |

## What the core and the UI must change

1. **Input does not reach web wallpapers.** The core posts to the last child window
   (`lively-core/src/wallpapers.rs`), which under WebView2 is `Intermediate D3D Window`;
   messages sent there never reach the page. Upstream posts to `Chrome_WidgetWin_0` →
   `Chrome_WidgetWin_1` (`WebWebView2.cs:276`), and the player receives those.
2. `videostream` must be passed as `wallpaper_type: "online"` (TYPE-08).
3. Pass `wallpaper_scale` on multi-monitor systems (WEB-21).
4. Profile folder per display and `CefDiskCache`; upstream's folder for upgrades (WEB-20, WEB-02).
5. Verify that the core's `WebBrowser=cef` setting opens popups in the same view (WEB-31).
6. Log shared-host console errors without a wallpaper `id` before handling the host exit (PLAY-14).
7. Verify the application reports "WebView2 not found" for player exit code 2 (WEB-25).
8. Desktop wallpapers cannot use mirror mode: `DwmRegisterThumbnail` refuses child windows
   (details in `PERF_REPORT.md`).
9. A release install runs without `--data-dir`. The core treats `--data-dir` and
   `LIVELY_DATA_DIR` as a private test profile (no tray icon, first-run window or startup
   registration), so a `/DSideBySide` install is not usable as a daily app until the core can
   take a data folder without that.
10. The core's Run value is `LivelyRust`; a release build needs `Lively`, or the startup
    setting and the installer manage two different entries (INST-09).

## Real player follow-up

The test names below refer to `tests/parity.rs` except where noted. Each cited row failed
an intentional production mutation and passed with the original behavior restored.
WEB-32 has no player test. Online fixtures return local HTML inside the real WebView2 request
event after the production URL and header code has run. The tests use temporary profiles and
block external requests. Debug-only stand-ins record requests to show DevTools or launch the
browser after the player makes those decisions.

| Row | Status | Test | Production call site | What is unproven |
| --- | --- | --- | --- | --- |
| WEB-11 | Proven | `volume_mutes_and_browser_ui_is_disabled`, `numeric_debug_port_enables_browser_ui_and_requests_devtools` | `src/host.rs:549` | |
| WEB-18 | Partly | `pause_before_load_is_not_lost` | `src/host.rs:890`, `src/host.rs:1086` | Core send order and the upstream CEF transition delay. |
| WEB-24 | Partly | `prefixed_command_line_options_reach_the_player` | `src/main.rs:22`, `src/host.rs:1133` | Core argument conversion and selecting a real audio device. |
| WEB-25 | Partly | `missing_runtime_exits_with_code_two` | `src/main.rs:50` | Core error display after exit 2. |
| WEB-12 | Partly | `numeric_debug_port_enables_browser_ui_and_requests_devtools` | `src/host.rs:556` | Opening and interacting with DevTools. |
| WEB-13 | Partly | `only_user_popup_reaches_the_browser_launcher` | `src/host.rs:583`, `src/host.rs:605` | Desktop mouse forwarding and the OS browser launch. |
| WEB-31 | Partly | `pop_ups_load_in_view_only_when_asked_to` | `src/host.rs:592` | Core launch from the CEF compatibility setting. |
| WEB-17 | Partly | `youtube_url_pauses_and_resumes_media_by_default` | `src/host.rs:795`, `src/host.rs:836` | Pause and resume of live YouTube playback. |
| WEB-06 | Partly | `browser_disables_hardware_media_keys_with_extra_features` | `src/host.rs:373`, `src/lib.rs:352` | Hardware media keys with another player active. |
| WEB-22 | Partly | `paused_pages_get_no_data_and_the_track_returns_on_resume` | `src/host.rs:801`, `src/host.rs:842` | Core subscription and isolation for hardware and now-playing data. |
| WEB-23 | Partly | `callback_payloads_match_upstream_and_missing_callbacks_are_harmless` | `src/host.rs:1298` | Core routing for both `--audio` and `webaudio`, including live capture. |
| JS-07 | Partly | `callback_payloads_match_upstream_and_missing_callbacks_are_harmless` | `src/host.rs:896`, `src/lib.rs:460` | Live hardware samples. The page received all fixture fields with their types. |
| JS-08 | Partly | `callback_payloads_match_upstream_and_missing_callbacks_are_harmless` | `src/host.rs:896`, `src/lib.rs:464` | Live sessions and artwork. The page received the fixture and the string `"null"`. |
| JS-09 | Partly | `callback_payloads_match_upstream_and_missing_callbacks_are_harmless` | `src/host.rs:1298` | Capture rate with a real output device. The page received three ordered 128-bin arrays. |
| WEB-02 | Partly | `tests/webview.rs::virtual_origin_storage_survives_restart` | `src/host.rs:714` | Migration of the original profile in a real upgrade. The test verifies the actual origin and storage across two processes. |
| WEB-03 | Partly | `shadertoy_embed_loads_and_hides_controls` | `src/host.rs:726`, `src/host.rs:1078` | Playback, mute and GUI against the live Shadertoy site. |
| WEB-04 | Partly | `youtube_embed_navigates_with_fallback_referer` | `src/host.rs:726`, `src/host.rs:740` | Live embed playback and YouTube acceptance of the referrer. |
| WEB-32 | Not done | | `lively-common/src/logging.rs:54` exports an existing log. | WebView2 does not produce or truncate the CEF browser log. A replacement needs a production logging contract and a path shared with the exporter. |
| PLAY-13 | Partly | `web_player_leaves_session_shutdown_to_the_core` | `src/host.rs:232` | Actual Windows session ending and core shutdown order. |
| DISP-05 | Partly | `web_player_window_is_per_monitor_dpi_aware` | `src/host.rs:998`, `src/host.rs:1319` | Core DPI mode and physical placement on mixed-scale displays. |

The host applies the pending pause on navigation completion. Upstream CEF delays its
content-ready signal one second for transitions. The numeric debug setting requests built-in
DevTools as upstream WebView2 does. Upstream CEF uses a remote debugging port. For YouTube the
host preserves a present Referer and supplies the fallback when absent, matching upstream
WebView2. Upstream CEF assigns the fallback unconditionally. The core owns system data
subscriptions and selected audio-device capture.

One full web run found two still-running WebView2 helpers at the existing stdin-close test's
deadline. The host now closes its views and pumps COM for at most one second for the
environment's browser-exit signal (`src/host.rs:174`). A shared profile can keep its browser
alive past that interval. The shutdown test passed in the full run with this change.
[Microsoft WebView2 BrowserProcessExited](https://learn.microsoft.com/en-us/microsoft-edge/webview2/reference/win32/icorewebview2environment5#add_browserprocessexited)

Manual checks, on a disposable Windows installation with a test profile:

- Apply one local page with `WebDebugPort=9222` and inspect its DOM in DevTools. Clear the
  setting, enable mouse forwarding, then click a local `target="_blank"` link and check
  that the configured browser receives the URL. In CEF compatibility mode call `window.open`
  with a local destination and verify that the wallpaper window navigates.
- Apply a Shadertoy view URL and observe moving visuals, mute and hidden controls. Apply a
  YouTube watch URL and verify autoplay, looping, hidden controls, and pause and resume of its
  video and audio. With a separate music player active, use hardware playback keys and
  confirm the music player receives them.
- Apply paired pages with and without `--system-information`, `--system-nowplaying` and
  `--pause-event`. Check callbacks through a playback transition, a media session with artwork
  and the end of that session. Play a test tone on the selected output, apply an `--audio` page
  and a `webaudio` page, and measure array lengths and arrival times in each page.
- In a clean upgrade test, write a localStorage value in upstream, keep the wallpaper at the
  same path, upgrade and check the value with the inherited profile. On a machine without
  WebView2 verify the core displays the missing-runtime error after selecting a web wallpaper.
- Start the core with a web wallpaper, log off and review logs for a core-initiated close.
  Apply wallpaper on 100% and 150% monitors and inspect whether both reach their physical
  edges.

The debug `cargo fmt -p lively-player-web -- --check` and
`cargo clippy -p lively-player-web --all-targets --locked -- -D warnings` checks passed.
`cargo test -p lively-player-web --locked` reported 19 library tests and 37 parity tests
passing. The WebView2 suite reported five passing and one failing. The existing
`real_webview_native_frame_scheduler_semantics` test returned `Error: []` before teardown,
the same symptom recorded earlier in this file. Its cause is not proven. Output tail:

```text
failures:
    real_webview_native_frame_scheduler_semantics

test result: FAILED. 5 passed; 1 failed; 0 ignored; 0 measured; 0 filtered out; finished in 6.67s

error: test failed, to rerun pass `-p lively-player-web --test webview`
```
