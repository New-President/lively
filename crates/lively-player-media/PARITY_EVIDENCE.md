# Parity evidence: lively-player-media and lively-desktop

Written by the media/desktop agent. Format: row | proven, partly or open | test names | what is missing.
`proven` = the whole row. Test names: `media:` = lively-player-media, `desktop:` = lively-desktop.
Tests marked (ign) are `#[ignore]` and need libVLC 3 (`LIVELY_TEST_LIBVLC_DIR`) or mpv
(`LIVELY_TEST_MPV_EXE`); both are copies/read-only uses of the installed files.

STATUS: saved part-way (account limit). Done: groups below marked "checked". Not yet
done: the remaining rows are listed under "Next".

## Changes made in this pass

- media: `mpv::seek` now writes the float as Json.NET does (`12.3`, not `12.300000190734863`).
  Test: `mpv_commands_keep_protocol_types_and_clear_crop_when_scaler_changes`.
- desktop: `picture::position` extracted from `PictureWallpaper::set` so DESK-25 is testable.
- desktop: `WinDesktopLayer::over_windows` (test only) lets the real window calls run on
  hidden stand-in windows; nothing on the user's desktop is touched.
- libVLC screenshot `.jpg` question: NOT changed. Upstream hands the `.jpg` name to
  `libvlc_video_take_snapshot` unchanged and libVLC 3.0.21 writes PNG data into it. Measured
  with a direct libVLC call: `libvlc_direct_snapshot_to_a_jpg_name_shows_what_upstream_writes`
  (ign) printed `89 50 4E 47` (PNG) for a `.jpg` name. Our player does the same. The player
  test now checks the `.jpg` file decodes as the frame (WIC reads by content). If the core
  needs true JPEG, convert with `picture::save_first_frame_jpeg(source, dest, 0)` after the
  snapshot; that was not done because upstream has the same behaviour.

## Rows (checked)

| Row | Verdict | Tests | Missing |
|---|---|---|---|
| MPV-01 | proven | media: mpv_arguments_match_upstream_and_preserve_preview_gif_color_space_settings; (ign) mpv_real_playback_pipe_pause_seek_volume_properties_screenshot_and_quit (real mpv accepts the list) | real-mpv ign test not rerun in this pass |
| MPV-02 | proven | media: commands_reach_mpv_and_close_quits, every_player_has_its_own_pipe (fake mpv harness) | - |
| MPV-03, MPV-04, MPV-05, MPV-06 | proven | media: mpv_arguments_match_upstream_and_preserve_preview_gif_color_space_settings | - |
| MPV-07 | proven | media: mpv_portable_config_resolution_uses_first_existing_directory, mpv_config_candidates_are_the_bundled_then_the_app_data_folder (new) | - |
| MPV-08, MPV-09, MPV-10, MPV-11 | proven | media: commands_reach_mpv_and_close_quits, mpv_saved_properties_ignore_unknown_controls_and_apply_later_values_in_order, mpv_commands_keep_protocol_types_and_clear_crop_when_scaler_changes | - |
| MPV-12 | proven | same plus scaler commands in commands_reach_mpv_and_close_quits | Fixed upstream gap: none and fill also clear panscan (upstream only uniform), as the row demands |
| MPV-13, MPV-14, MPV-15, MPV-17 | proven | media: commands_reach_mpv_and_close_quits | - |
| MPV-16 | proven | media: commands_reach_mpv_and_close_quits, a_picture_is_not_seeked, mpv_commands_keep_protocol_types_and_clear_crop_when_scaler_changes (new wire-text assertion) | Fixed: float wire text |
| MPV-18 | proven | media: screenshot_answers_or_times_out | - |
| MPV-19 | proven | media: a_gif_screenshot_comes_from_the_file | 2x1 test GIF; output size not asserted |
| MPV-20 | proven | media: start_failures_are_told_apart | - |
| MPV-21 | partly | common (not mine): is_device_input_allowed | needs its test in lively-common |
| WMF-01, WMF-02 | proven | media: video_first_frame_two_loops_pause_resume_volume_malformed_ipc_and_clean_shutdown, video_scalers_match_reference_background_ring_and_crop_pixels | core must start the player with volume 0 (launch::wmf_player_args) |
| WMF-03 | partly | media: pictures_render_all_scalers_and_stdin_eof_closes_the_process, png_picture_is_shown_with_transparency_over_the_background | Manual: select PicturePlayer wmf and apply a PNG through the core on the desktop. The off-screen player test checks opaque and transparent pixels. |
| LVLC-01 | proven | (ign) libvlc_real_playback_loops_properties_snapshot_reload_pause_and_close, libvlc_close_around_the_loop_point_never_faults, libvlc_volume_and_mute_reach_the_native_audio_session | - |
| LVLC-02 | proven | (ign) libvlc_property_messages_change_what_is_shown, libvlc_property_output_matches_direct_native_calls; media: libvlc_property_mapping_has_upstream_pivots_clamping_and_scalers | D3D11 tint/black at extremes is upstream libVLC behaviour |
| LVLC-03 | proven | (ign) libvlc_without_hardware_decoding_leaves_the_filters_off | - |
| LVLC-04 | proven | (ign) libvlc_reload_restarts_from_the_beginning | - |
| LVLC-05 | proven | (ign) libvlc_screenshot_answers_success_or_failure (PNG name, `.jpg` name decodes, missing folder fails, no temp file) , libvlc_direct_snapshot_to_a_jpg_name_shows_what_upstream_writes | `.jpg` holds PNG data, as upstream |
| LVLC-06 | partly | (ign) libvlc_corrupt_file_reports_failed_load_and_exit_87 | core must report exit 87 as a player error |
| VLC-01, VLC-02 | proven | media: external_vlc_arguments_match_upstream (4 scalers x 2 hardware values) | real vlc.exe not installed; argument list only |
| VLC-03 | open | - | upstream's external VLC does nothing for most calls, throws on screenshot and KILLS the process on seek; that is core code (lively-core). Not copied here. |
| PIC-01, PIC-02 | open | - | desktop crate has `PictureWallpaper` but writing the real wallpaper is manual only; upstream leaves the picture on close |
| PIC-03 | partly | desktop: dwm_thumbnail_registers_between_two_windows_and_reports_a_missing_source (new, hidden own windows) | manual: what DWM draws |
| TYPE-09, TYPE-11, TYPE-12 | partly | media: player_launch_arguments_round_trip_spaces_unicode_and_hardware_setting, external_vlc_arguments_match_upstream | routing table by `VideoPlayer`/`GifPlayer`/`PicturePlayer` and the plugin errors are lively-core |
| PLAY-04 | partly | media: handshake_sends_an_off_screen_window_then_loaded | core shows the window after attach; manual flash check |
| PLAY-13 | proven | media: player_is_per_monitor_dpi_aware_and_refuses_to_end_with_the_session (new: logoff and shutdown flags answer 0 and the window stays), video_first_frame_... | core must still shut players down itself |
| PLAY-14 | partly | media: panic_reaches_the_core_as_an_error_console_message | Forced subprocess panic emits an error console message. Core log capture was not tested. |
| IPC-04 | partly | media: handshake_sends_an_off_screen_window_then_loaded | The real player sends a valid off-screen HWND. Core desktop attachment was not tested. |
| IPC-06 | proven | media: handshake_sends_an_off_screen_window_then_loaded, failed_decode_and_missing_file_send_distinct_errors_and_never_report_success | |
| DISP-05 | partly | media: player_is_per_monitor_dpi_aware_and_refuses_to_end_with_the_session (new, reads the child window's DPI context), (ign) libvlc_screenshot_answers_success_or_failure (same check for libVLC) | mpv uses its own manifest; core and web host need their own check; manual 100%/150% fill |
| DESK-02 | partly | desktop: raised_and_classic_selection | tree search is in lively-common `desktop_shell_view` |
| DESK-03 | open | - | `WS_EX_NOREDIRECTIONBITMAP` read in `WinDesktopLayer::initialize` needs a real Progman |
| DESK-05 | proven (fake windows) | desktop: raised_desktop_attach_layers_orders_and_places_the_window (new; broken once with alpha 200 and HWND_TOP: failed) | manual on 24H2 for what Explorer does |
| DESK-07 | proven (fake windows) | desktop: classic_and_worker_parent_modes_parent_to_the_worker (new) | manual |
| DESK-12, DESK-13 | proven | desktop: explorer_event_order | the error box and the reset are core |
| DESK-16 | proven | desktop: classic_and_worker_parent_modes_parent_to_the_worker, raised_and_classic_selection | - |
| DESK-21, DESK-22 | proven | desktop: negative_portrait_layout, raised_desktop_attach_layers_orders_and_places_the_window (negative origin, portrait, span rectangle on real windows) | - |
| DESK-25 | proven | desktop: windows_wallpaper_position_follows_scaler_and_span (new) | - |
| DISP-02, DISP-03, DISP-04 | proven | desktop: stable_display_identity, skips_detached_and_mirroring_devices | - |
| DISP-11 | partly | desktop: screensaver_and_deferral | deferral trigger is core |
| DISP-15 | partly | desktop: raised_desktop_attach_layers_orders_and_places_the_window (span relayout) | core must call relayout on display change |

## Next (not done)

- DESK-01, 04, 06 (no Windows 7 branch exists; target is Windows 10+), 08 (retry once after 500 ms is core),
  09, 10, 11, 14, 15, 17, 18, 19, 20, 23, 24, 26, 27, DISP-01, 06-10, 12-14, 16-21: the logic is in
  lively-core; the desktop crate only has the pieces named above. Their lines still have to be written.
- Possible small parity change: upstream's `EnsureWorkerWZOrder` only moves WorkerW when it is not the
  last child; ours always sends it to the bottom (same result, one extra call per attach).
- Rerun the ignored libVLC and mpv suites in full and write the tails below.

## Last runs

- desktop: `cargo test -p lively-desktop -- tests::` = 32 passed, 0 failed, 1 ignored (supervised, real Progman).
- media: `cargo test -p lively-player-media` (not ignored) passed, including the new tests;
  `libvlc_screenshot_answers_success_or_failure` (ign) passed after the change (30 s).
- Strict clippy was not run in this pass.

## Real player follow-up

| Row | Status | Test in `tests/wmf_playback.rs` | Production call site | What is unproven |
| --- | --- | --- | --- | --- |
| WMF-03 | Partly | `png_picture_is_shown_with_transparency_over_the_background` | `src/wmf.rs:61`, `src/wmf.rs:93`, `src/picture.rs:122` | Selection and placement through the core on the desktop. |
| WMF-04 | Not done | | `lively-core/src/native_players.rs:456` | The core must capture the WMF window and save the JPEG. The WMF picture test reads window pixels only. |
| PLAY-13 | Partly | `player_is_per_monitor_dpi_aware_and_refuses_to_end_with_the_session` | `src/window.rs:310` | Real Windows logoff and shutdown with the core running. |
| DISP-05 | Partly | `player_is_per_monitor_dpi_aware_and_refuses_to_end_with_the_session` | `src/wmf.rs:36`, `src/window.rs:84` | Physical placement across mixed-scale monitors. |

The owned WMF process displayed opaque PNG pixels and composited transparent pixels over its
background. Its window reported per-monitor v2 awareness, rejected synthetic logoff and shutdown
queries, and then closed on IPC. Each test caught a separate production mutation for each row
it proves. Discarding the underlying pixel color failed the transparency assertion. Accepting
a session query failed the cancellation assertion. Disabling DPI awareness failed the DPI
context assertion. The original production code was restored for every run.

On a disposable Windows installation, set PicturePlayer to WMF and apply a PNG. Check that
it fills the selected display according to the scaler. Take a screenshot through the core
and open the JPEG to verify its dimensions and content. Put wallpapers on monitors at 100%
and 150% scaling and inspect both physical bounds. Log off with a WMF video running, then
review logs for a core-initiated close of the player.

The debug `cargo fmt -p lively-player-media -- --check` and
`cargo clippy -p lively-player-media --all-targets --locked -- -D warnings` checks passed.
`cargo test -p lively-player-media --locked` passed 32 tests with 11 existing ignored
native-runtime cases. Output tail:

```text
   Doc-tests lively_player_media

running 1 test
test crates\lively-player-media\src\mpv\mod.rs - mpv (line 5) - compile ... ok

test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s

all doctests ran in 6.81s; merged doctests compilation took 6.58s
```
