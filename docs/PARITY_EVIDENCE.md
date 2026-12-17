# Parity evidence

One line per row whose target is lively-models, -common, -desktop, -sysinfo,
-cli, -watchdog, -screensaver, -shell, -gallery, -ml or -player-media. Rows
already in PARITY_VERIFIED.md are not repeated. `proven` = the complete row,
checked by the named tests or by the stated check on this machine; `partly` =
part of it is shown, the rest is listed; `open` = not shown.

Test names are prefixed by crate (`models:`, `common:`, `desktop:`, `sys:`,
`media:`, `core:`, `ui:`). Native media tests are ignored by default and need
libVLC 3 (`LIVELY_TEST_LIBVLC_DIR`) and mpv (`LIVELY_TEST_MPV_EXE`); all nine
passed on 2026-12-16.

## IPC

| Row | Verdict | Tests | Missing or different |
|---|---|---|---|
| IPC-03 | proven | models: an_unknown_message_type_is_unknown_not_an_error; media: unknown_message_type_is_ignored_and_later_messages_still_act | - |
| IPC-04 | partly | models: messages_written_by_upstream_have_no_unknown_fields; media: handshake_sends_an_off_screen_window_then_loaded | Core must attach the reported window; web player needs its own handshake test. |
| IPC-06 | partly | same as IPC-04; media: failed_decode_and_missing_file_send_distinct_errors_and_never_report_success | Web player needs its own test. |

## DISP

| Row | Verdict | Tests | Missing or different |
|---|---|---|---|
| DISP-03 | proven | desktop: skips_detached_and_mirroring_devices, stable_display_identity; models: theme_and_display_identity_contracts; core: disconnected_layout_and_future_fields_survive_live_save | Fixed: the id was taken from the first child device instead of the first attached, non-mirroring one. The core test was not rerun by this agent. |
| DISP-05 | open | - | player-media, core and web host set per-monitor DPI awareness in code. Manual: 100 % and 150 % monitors, each wallpaper fills its monitor exactly. |
| DISP-09 | partly | models: layout_and_localization_contracts | Core: set a wallpaper, then read WallpaperLayout.json. |

## PAUSE

| Row | Verdict | Tests | Missing or different |
|---|---|---|---|
| PAUSE-07 | partly | desktop: fake_power_status_pauses_as_configured | Manual: unplug a laptop with BatteryPause = pause. |
| PAUSE-08 | proven | desktop: fake_power_status_pauses_as_configured | - |
| PAUSE-09 | proven | desktop: fullscreen_focus_table, gamemode_dispatch, grid_settings_and_algorithm_choose_the_coverage_check | - |
| PAUSE-17 | proven | common: single_window_coverage_and_exclusion_list; desktop: invalidated_coverage_is_recomputed_even_without_windows | Fixed: after invalidate() a pass with no windows kept the old coverage, so wallpapers could stay paused. |
| PAUSE-18 | proven | desktop: grid_threshold_boundaries; common: grid_matches_brute_force_randomized_and_boundary_cases | Upstream bug not copied: its integer division counts windows just left of or above a display in the first tiles. |
| PAUSE-19 | proven | desktop: grid_settings_and_algorithm_choose_the_coverage_check | - |
| PAUSE-20 | proven | common: visible_window_filter | - |
| PAUSE-21 | proven | common: single_window_coverage_and_exclusion_list | As upstream, only the foreground algorithm consults the list. |

## INP

| Row | Verdict | Tests | Missing or different |
|---|---|---|---|
| INP-01 | proven | desktop: input_modes | Core starts the forwarder (core/src/input.rs); no end-to-end run. |
| INP-05 | proven | desktop: only_the_primary_button_is_forwarded | Fixed: right, middle and side buttons were forwarded too. The row text says right button events are forwarded when swapped: upstream sends the swapped primary as a left click, which is what Rust does. Upstream bugs not copied: its move wParam is always MK_XBUTTON1 and its button-up carries MK_LBUTTON. |
| INP-06 | partly | common: input_signed_coordinates_and_exclusions | lParam bits proven. Manual: a page that shows keys, cursor on each display and span mode. |
| INP-07 | proven | desktop: input_negative_mapping; common: input_signed_coordinates_and_exclusions | - |
| INP-08 | partly | common: device_input_is_allowed_per_wallpaper_type | Core decides by backend (core/src/wallpapers.rs, `Backend::Web \| Backend::Application`); it should call `lively_common::factories::is_device_input_allowed`. |

## AUD and AV

| Row | Verdict | Tests | Missing or different |
|---|---|---|---|
| AUD-06 | partly | sys: device_selection_falls_back_to_the_default | Fixed: an unknown id was an error instead of the default device. Manual: choose a second output device. |
| AV-01 | open | - | Manual: play a tone with an audio wallpaper and see the bars move. |
| AV-02 | proven | sys: matches_upstream_output (fixture written by upstream's own NAudioVisualizerService, tests/fixtures/generate-spectrum.ps1), constant_reference, temporal_smoothing_reference, sine_reference, direct_dft_reference | Fixed: the transform used a quarter of upstream's samples. Kept difference: Rust sends one zero frame when audio turns silent. |
| AV-03 | open | - | Manual: switch the default output device while a visualiser runs. |
| AV-04 | proven | sys: device_selection_falls_back_to_the_default | - |

## HW

| Row | Verdict | Tests | Missing or different |
|---|---|---|---|
| HW-01 | proven | sys: samples_arrive_about_once_a_second_with_cpu_in_percent | - |
| HW-02 | proven | sys: gpu_load_matches_the_wildcard_query | - |
| HW-03 | proven | sys: memory_matches_windows | - |
| HW-04 | partly | - | Manual: download while sampling. As upstream, the default is the first adapter, which on this machine is an unplugged one that always reads zero. |
| HW-05 | proven | checked by hand against Get-PnpDevice on this machine (CPU i7-10750H, first video controller as upstream reports it) | - |

## WMF, LVLC, VLC, MPV

| Row | Verdict | Tests | Missing or different |
|---|---|---|---|
| WMF-01 | proven | media: video_first_frame_two_loops_pause_resume_volume_malformed_ipc_and_clean_shutdown, player_launch_arguments_round_trip_spaces_unicode_and_hardware_setting, video_scalers_match_reference_background_ring_and_crop_pixels | - |
| WMF-02 | proven | media: video_first_frame_two_loops_pause_resume_volume_malformed_ipc_and_clean_shutdown, volume_and_zero_volume_mute_reach_native_player_state | - |
| WMF-03 | partly | media: pictures_render_all_scalers_and_stdin_eof_closes_the_process, png_picture_is_shown_with_transparency_over_the_background | Manual: PicturePlayer = wmf on the desktop. |
| LVLC-01 | proven | media: libvlc_real_playback_loops_properties_snapshot_reload_pause_and_close, libvlc_close_around_the_loop_point_never_faults | - |
| LVLC-02 | proven | media: libvlc_property_messages_change_what_is_shown, libvlc_property_output_matches_direct_native_calls, libvlc_property_mapping_has_upstream_pivots_clamping_and_scalers | Upstream and libVLC behaviour on D3D11: saturation -100 tints and contrast -100 is black; the player matches direct libVLC pixel for pixel. |
| LVLC-03 | proven | media: libvlc_without_hardware_decoding_leaves_the_filters_off | - |
| LVLC-04 | proven | media: libvlc_reload_restarts_from_the_beginning | - |
| LVLC-05 | proven | media: libvlc_screenshot_answers_success_or_failure | - |
| LVLC-06 | partly | media: libvlc_corrupt_file_reports_failed_load_and_exit_87 | Core: report exit 87 as a player error. |
| MPV-19 | proven | media: a_gif_screenshot_comes_from_the_file (custom harness), wic_decodes_and_places_fixture_pixels_for_every_scaler | The test GIF is 2x1: it checks that a JPEG comes from the file, not from mpv; the output size is not asserted. |

## NP

| Row | Verdict | Tests | Missing or different |
|---|---|---|---|
| NP-01 | partly | sys: untitled_and_unchanged_tracks_are_not_reported | Fixed: any field change was reported; the type was "Music" where upstream says "Audio", and Image read as Unknown. Manual: skip tracks in a player. |
| NP-02 | proven | sys: untitled_and_unchanged_tracks_are_not_reported | - |
| NP-03 | open | - | Code reports a null track when there is no session. Manual: close the media player. |
| NP-04 | proven | sys: windows_10_artwork_with_a_transparent_corner_is_cropped | Fixed: the crop was missing. |

## LIB

| Row | Verdict | Tests | Missing or different |
|---|---|---|---|
| LIB-01 | partly | common: library_factory_uses_injected_paths_and_relative_metadata | UI scans both folders (ui/src/library.rs) and skips folders without LivelyInfo.json silently; needs a UI test with one good and one corrupt item. |
| LIB-02 | proven | common: metadata_errors_say_missing_or_corrupt | Fixed: the errors did not say which case it was. |
| LIB-03 | proven | common: library_path_modes_and_default_media_properties | - |
| LIB-04 | proven | common: library_path_modes_and_default_media_properties, library_factory_uses_injected_paths_and_relative_metadata (relative and URL items) | - |
| LIB-05 | proven | common: tile_shows_the_preview_else_the_thumbnail_and_flags_subscriptions | - |
| LIB-06 | partly | common: tile_shows_the_preview_else_the_thumbnail_and_flags_subscriptions | UI: cloud badge on the tile. |
| LIB-07 | partly | common: localization_fallback_and_corrupt_files | UI applies it in ui/src/library.rs; re-localise when the language changes, with a UI test. |
| LIB-10 | proven | common: all_upstream_file_extensions | - |
| LIB-11 | proven | common: all_upstream_file_extensions | - |
| LIB-13 | partly | common: link_and_web_parsing_cases | UI: prefill with SavedURL and save it. |
| LIB-18 | partly | common: truncated_package_is_refused_without_output, archive_roundtrip_and_numeric_bundles, zip_slip_preflight_rejects_windows_and_unix_paths | UI (ui/src/imports.rs): extract into a new random folder and remove it on failure, with a test. |
| LIB-22 | open | - | Animated .webp to .webm is not implemented anywhere; it needs an encoder (upstream uses ImageMagick). UI and a product decision. |
| LIB-31 | partly | common: link_and_web_parsing_cases | UI applies AutoDetectOnlineStreams; it needs the setting-on/off test. |
| LIB-32 | partly | common: media_package_has_a_shell_thumbnail_and_a_copy_of_the_file | Fixed: every picture or video import failed, because the shell was given a `\\?\` path (ui/src/shell_image.rs can now use `get_thumbnail`). UI: bulk import filtering and the mixed-folder test. |
| LIB-34 | proven | common: media_package_has_a_shell_thumbnail_and_a_copy_of_the_file | - |
| LIB-35 | partly | - | Core preview flow; not examined here. |
| LIB-36 | partly | core: partial_capture_never_publishes_and_gif_has_sixty_real_frames (not run here) | Core owns it. |
| LIB-37 | partly | common: converting_absolute_packages_copies_media_projects_and_keeps_urls | Core: confirm step calls the conversion. |
| LIB-50 | partly | common: export_packages_each_kind_of_item_and_imports_again | `WallpaperLibraryFactory::export` is new; the UI has no export yet. It must call it, suggesting the title as file name. |
| LIB-51 | partly | same as LIB-50 | UI must call export. |
| LIB-52 | partly | same as LIB-50 | UI must call export. |
| LIB-54 | partly | - | UI (ui/src/wallpaper_dir.rs); core must close wallpapers first. |

## PROP

| Row | Verdict | Tests | Missing or different |
|---|---|---|---|
| PROP-01 | proven | models: every_control_type_selects_its_control, property_order_defaults_and_case | - |
| PROP-02 | partly | models: property_order_defaults_and_case | UI: help as tooltip (manual hover). |
| PROP-03 | proven | models: property_order_defaults_and_case | - |
| PROP-04 | proven | models: realistic_golden_files | - |
| PROP-05 | partly | models: every_control_type_selects_its_control | UI sends the scaler message; record `lp_dropdown_scaler` in an integration test. |
| PROP-06 | partly | models: realistic_golden_files | UI: manual toggle. |
| PROP-07 | partly | models: realistic_golden_files | Models keep the string; the parse fallback is UI code, which has its own test. |
| PROP-08 | partly | models: realistic_golden_files | UI: long text wraps and scrolls (manual). |
| PROP-09 | partly | models: every_control_type_selects_its_control | UI: heading and caption (manual). |
| PROP-10 | partly | models: every_control_type_selects_its_control | UI: heading only, sends nothing (manual). |
| PROP-11 | proven | models: realistic_golden_files, every_control_type_selects_its_control | - |
| PROP-12 | partly | models: every_control_type_selects_its_control | An unknown type parses as `Unknown` and applying it errors; UI must show the error text with the link (upstream fails the whole file). |
| PROP-14 | partly | common: localization_keeps_user_values_and_property_order, localization_fallback_and_corrupt_files | UI must pass its language. |
| PROP-15 | proven | common: localization_keeps_user_values_and_property_order | - |
| PROP-16 | proven | common: localization_keeps_user_values_and_property_order | - |
| PROP-17 | proven | common: localization_fallback_and_corrupt_files | - |
| PROP-36 | proven | common: shipped_media_controls_match_upstream_defaults; media: shipped_media_controls_reach_both_players | - |
