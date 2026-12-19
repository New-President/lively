# Parity Evidence (Consolidated)

Working crate- and subsystem-level parity evidence backing [PARITY.md](PARITY.md). Authoritative signed-off rows live in [PARITY_VERIFIED.md](PARITY_VERIFIED.md); remaining open items are tracked in [AUTOMATED_CHECKS.md](AUTOMATED_CHECKS.md) and [MANUAL_CHECKS.md](MANUAL_CHECKS.md).

## Contents

- [Shared Crates (IPC, DISP, PAUSE, INP, AUD/AV, HW, Media, NP, LIB, PROP)](#shared-crates-ipc-disp-pause-inp-audav-hw-media-np-lib-prop)
- [CLI, Gallery, ML, Shell, and Theme Pass](#cli-gallery-ml-shell-and-theme-pass)
- [Models and Common (`lively-models`, `lively-common`)](#models-and-common-lively-models-lively-common)
- [Core (`lively-core`)](#core-lively-core)
- [Core Checkpoint Coverage (`lively-core`)](#core-checkpoint-coverage-lively-core)
- [Machine Learning (`lively-ml`)](#machine-learning-lively-ml)
- [Media Player and Desktop (`lively-player-media`, `lively-desktop`)](#media-player-and-desktop-lively-player-media-lively-desktop)
- [Web Player (`lively-player-web`)](#web-player-lively-player-web)
- [User Interface (`lively-ui`)](#user-interface-lively-ui)
- [Installer (`installer/`)](#installer-installer)

---

## Shared Crates (IPC, DISP, PAUSE, INP, AUD/AV, HW, Media, NP, LIB, PROP)

_Consolidated from `docs/PARITY_EVIDENCE.md`._

One line per row whose target is lively-models, -common, -desktop, -sysinfo,
-cli, -watchdog, -screensaver, -shell, -gallery, -ml or -player-media. Rows
already in PARITY_VERIFIED.md are not repeated. `proven` = the complete row,
checked by the named tests or by the stated check on this machine; `partly` =
part of it is shown, the rest is listed; `open` = not shown.

Test names are prefixed by crate (`models:`, `common:`, `desktop:`, `sys:`,
`media:`, `core:`, `ui:`). Native media tests are ignored by default and need
libVLC 3 (`LIVELY_TEST_LIBVLC_DIR`) and mpv (`LIVELY_TEST_MPV_EXE`); all nine
passed on 2026-12-16.

### IPC

| Row | Verdict | Tests | Missing or different |
|---|---|---|---|
| IPC-03 | proven | models: an_unknown_message_type_is_unknown_not_an_error; media: unknown_message_type_is_ignored_and_later_messages_still_act | - |
| IPC-04 | partly | models: messages_written_by_upstream_have_no_unknown_fields; media: handshake_sends_an_off_screen_window_then_loaded | Core must attach the reported window; web player needs its own handshake test. |
| IPC-06 | partly | same as IPC-04; media: failed_decode_and_missing_file_send_distinct_errors_and_never_report_success | Web player needs its own test. |

### DISP

| Row | Verdict | Tests | Missing or different |
|---|---|---|---|
| DISP-03 | proven | desktop: skips_detached_and_mirroring_devices, stable_display_identity; models: theme_and_display_identity_contracts; core: disconnected_layout_and_future_fields_survive_live_save | Fixed: the id was taken from the first child device instead of the first attached, non-mirroring one. The core test was not rerun by this agent. |
| DISP-05 | open | - | player-media, core and web host set per-monitor DPI awareness in code. Manual: 100 % and 150 % monitors, each wallpaper fills its monitor exactly. |
| DISP-09 | partly | models: layout_and_localization_contracts | Core: set a wallpaper, then read WallpaperLayout.json. |

### PAUSE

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

### INP

| Row | Verdict | Tests | Missing or different |
|---|---|---|---|
| INP-01 | proven | desktop: input_modes | Core starts the forwarder (core/src/input.rs); no end-to-end run. |
| INP-05 | proven | desktop: only_the_primary_button_is_forwarded | Fixed: right, middle and side buttons were forwarded too. The row text says right button events are forwarded when swapped: upstream sends the swapped primary as a left click, which is what Rust does. Upstream bugs not copied: its move wParam is always MK_XBUTTON1 and its button-up carries MK_LBUTTON. |
| INP-06 | partly | common: input_signed_coordinates_and_exclusions | lParam bits proven. Manual: a page that shows keys, cursor on each display and span mode. |
| INP-07 | proven | desktop: input_negative_mapping; common: input_signed_coordinates_and_exclusions | - |
| INP-08 | partly | common: device_input_is_allowed_per_wallpaper_type | Core decides by backend (core/src/wallpapers.rs, `Backend::Web \| Backend::Application`); it should call `lively_common::factories::is_device_input_allowed`. |

### AUD and AV

| Row | Verdict | Tests | Missing or different |
|---|---|---|---|
| AUD-06 | partly | sys: device_selection_falls_back_to_the_default | Fixed: an unknown id was an error instead of the default device. Manual: choose a second output device. |
| AV-01 | open | - | Manual: play a tone with an audio wallpaper and see the bars move. |
| AV-02 | proven | sys: matches_upstream_output (fixture written by upstream's own NAudioVisualizerService, tests/fixtures/generate-spectrum.ps1), constant_reference, temporal_smoothing_reference, sine_reference, direct_dft_reference | Fixed: the transform used a quarter of upstream's samples. Kept difference: Rust sends one zero frame when audio turns silent. |
| AV-03 | open | - | Manual: switch the default output device while a visualiser runs. |
| AV-04 | proven | sys: device_selection_falls_back_to_the_default | - |

### HW

| Row | Verdict | Tests | Missing or different |
|---|---|---|---|
| HW-01 | proven | sys: samples_arrive_about_once_a_second_with_cpu_in_percent | - |
| HW-02 | proven | sys: gpu_load_matches_the_wildcard_query | - |
| HW-03 | proven | sys: memory_matches_windows | - |
| HW-04 | partly | - | Manual: download while sampling. As upstream, the default is the first adapter, which on this machine is an unplugged one that always reads zero. |
| HW-05 | proven | checked by hand against Get-PnpDevice on this machine (CPU i7-10750H, first video controller as upstream reports it) | - |

### WMF, LVLC, VLC, MPV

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

### NP

| Row | Verdict | Tests | Missing or different |
|---|---|---|---|
| NP-01 | partly | sys: untitled_and_unchanged_tracks_are_not_reported | Fixed: any field change was reported; the type was "Music" where upstream says "Audio", and Image read as Unknown. Manual: skip tracks in a player. |
| NP-02 | proven | sys: untitled_and_unchanged_tracks_are_not_reported | - |
| NP-03 | open | - | Code reports a null track when there is no session. Manual: close the media player. |
| NP-04 | proven | sys: windows_10_artwork_with_a_transparent_corner_is_cropped | Fixed: the crop was missing. |

### LIB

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

### PROP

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

---

## CLI, Gallery, ML, Shell, and Theme Pass

_Consolidated from `docs/PARITY_EVIDENCE_2.md`._

Status 2026-12-17: work stopped early to protect an account limit. CLI and GAL
are written and tested; ML, shell (TASK/TRAY/START) and THEME are not started.
`proven` = the complete row; `partly` = part shown, the rest listed; `open` = not shown.
Tests are named by file: `cli:lifecycle`, `cli:client`, `gal:pages` (crates/lively-gallery/tests/pages.rs),
`gal:token_store` (unit tests inside the crate).

### CLI

| Row | Verdict | Tests | Missing or different |
|---|---|---|---|
| CLI-04 | proven | cli:lifecycle `decision_table`, `the_pipe_is_only_looked_at_when_the_mutex_exists`, `real_mutex_and_pipe_give_nil_then_v1_then_v2` | New `lively_cli::lifecycle` (`classify`, `mutex_exists`, `pipe_exists`, `running_app_ver`). The Rust core does not create the upstream mutex yet; whoever starts the core must create it, or pass its own mutex name to `running_app_ver`. |
| CLI-08 | partly | cli:client `show_app_is_parsed_and_forwarded` | Core must act on `AppOptions::show_app` (`Some(true)` shows the UI, `Some(false)` closes it) and have a test that records the UI command. |

### GAL

| Row | Verdict | Tests | Missing or different |
|---|---|---|---|
| GAL-01 | partly | gal:pages `upstream_configuration` | `GalleryConfig::login_enabled` is `cfg!(debug_assertions)`. UI must show "Coming soon" when it is false and hide the sign-in buttons. |
| GAL-02 | proven | gal:pages `upstream_configuration`, `requests_go_below_the_configured_base` | - |
| GAL-05 | proven | gal:token_store `interoperates_with_dotnet_protected_data`, `file_round_trip_is_encrypted`; gal:pages `tokens_live_in_tokens_dat_of_the_data_directory` | The .NET side runs through Windows PowerShell on this machine. The core must pass `FileTokenStore::new(paths.tokens_path)`. |
| GAL-06 | partly | gal:pages `a_stored_session_is_restored_and_a_missing_or_expired_one_skipped` | UI calls `GalleryClient::restore_session()` once at start. |
| GAL-11 | partly | gal:pages `the_restore_dialog_lists_subscriptions_missing_from_the_library`, `nothing_is_offered_when_the_user_signed_out_meanwhile` | UI calls `restore_candidates(&client, RESTORE_DELAY, is_installed)` after `LoggedIn`, shows the dialog (all preselected, select all/none) and calls `Downloads::install` for the chosen. |
| GAL-12 | partly | gal:pages `the_collection_loads_newest_first_ten_at_a_time_until_a_page_is_empty`, `a_failed_page_is_an_error_and_the_counter_moves_on` | UI owns scrolling, the end-of-list note and showing `GalleryPager::count()`. |
| GAL-13 | proven | gal:pages `pictures_are_cached_for_twelve_hours`, `expired_pictures_are_swept_at_start_and_on_request`, `a_failed_picture_download_is_an_error_and_caches_nothing` | Uses `DiskCache::upstream_dir()`. Expiry follows last access time as upstream does. |
| GAL-14 | partly | gal:pages `a_download_is_subscribed_unpacked_stamped_and_cleaned_up`, `a_failed_subscription_does_not_stop_the_download` | UI/core: placeholder tile (use `progress_text`), add `Installed::folder` to the library, re-apply the wallpaper if it was selected. |
| GAL-15 | partly | gal:pages `cancelling_half_way_leaves_nothing_behind`, `cancel_all_stops_every_download_and_one_id_runs_once`, `a_server_error_is_reported_and_leaves_nothing` | UI removes the placeholder when `Downloads::install` returns; `Downloads::cancel(id)` / `cancel_all()`. |
| GAL-16 | proven | gal:pages `an_archive_that_is_not_a_lively_package_is_rejected`, `a_package_with_broken_info_is_removed_again` | Error is `GalleryError::NotWallpaperPackage`. |
| GAL-17 | partly | gal:pages `subscriptions_come_not_installed_first_with_their_state` | UI draws the rows and calls `Downloads::install`, library delete and unsubscribe. |
| GAL-18 | partly | gal:pages `deleting_from_the_library_unsubscribes_and_from_the_subscriptions_page_does_not` | Library delete calls `unsubscribe_deleted(id, true)`, the subscriptions page `unsubscribe_deleted(id, false)`. |
| GAL-19 | partly | gal:pages `deleting_the_account_signs_out_and_a_refusal_keeps_the_session` | UI owns the confirmation and error dialogs. Deviation: tokens are also cleared after deleting the account. |
| GAL-20 | partly | gal:pages `upload_needs_a_debug_build_and_a_session_and_removes_the_export` | UI exports to a temp zip, then calls `upload_and_remove`; enabled only while `can_upload()`. |

Mutations tried once, each failed a test: unsubscribe flag, install-folder cleanup, package check,
cache duration, subscription sorting.

### Not done yet

- ML-01, ML-03, ML-04, ML-06, ML-07, ML-08 (lively-ml): not started.
- TASK, TRAY, START, THEME: no row targets lively-shell as a todo row. The shell crate still needs
  a check that it offers what the core calls (menu model order TRAY-04, accent state TASK-04..09,
  Run-key value START-21, log file name START-08).
- Not yet run after the last edit: `cargo test` for lively-cli (passed earlier), and fmt, clippy,
  and tests for lively-ml and lively-shell.

---

## Models and Common (`lively-models`, `lively-common`)

_Consolidated from `crates/lively-common/PARITY_AUDIT.md`._

Scope: the lively-models/lively-common targets in docs/PARITY.md, reviewed 2026-12-16. Tests contain literal row IDs. These statuses describe the model/utility portion of each row, not end-to-end UI/player/startup signoff. Shared consumer behavior still needs its own integration or manual verification. The root parity document was not edited.

### Tested portions (102)

`FIRST-02`, `FIRST-03`, `FIRST-22`, `FIRST-23`, `FIRST-24`, `FIRST-25`, `FIRST-26`, `TYPE-01`, `TYPE-02`, `TYPE-03`, `TYPE-04`, `PLAY-11`, `APP-03`, `APP-04`, `WEB-02`, `WEB-04`, `WEB-32`, `DISP-03`, `PAUSE-17`, `PAUSE-18`, `PAUSE-19`, `PAUSE-20`, `PAUSE-21`, `APPR-04`, `INP-06`, `INP-07`, `SCR-01`, `SCR-30`, `SET-05`, `SET-06`, `SET-07`, `SET-17`, `SET-18`, `SET-19`, `SET-22`, `SET-25`, `SET-26`, `SET-29`, `SET-30`, `SET-37`, `SET-45`, `SET-48`, `SET-53`, `SET-54`, `SET-56`, `SET-60`, `SET-62`, `SET-63`, `SET-70`, `SET-74`, `IPC-01`, `IPC-02`, `IPC-04`, `IPC-05`, `IPC-06`, `IPC-07`, `IPC-08`, `IPC-09`, `IPC-10`, `IPC-11`, `IPC-12`, `RPC-01`, `JS-03`, `JS-06`, `JS-07`, `JS-08`, `UPD-04`, `UPD-09`, `PROP-01`, `PROP-02`, `PROP-03`, `PROP-04`, `PROP-05`, `PROP-06`, `PROP-08`, `PROP-09`, `PROP-10`, `PROP-11`, `PROP-14`, `PROP-15`, `PROP-16`, `PROP-17`, `PROP-36`, `LIB-02`, `LIB-03`, `LIB-04`, `LIB-05`, `LIB-06`, `LIB-07`, `LIB-10`, `LIB-11`, `LIB-13`, `LIB-31`, `LIB-34`, `LIB-37`, `LIB-50`, `GAL-05`, `ML-01`, `THEME-04`, `THEME-07`, `UI-52`, `PKG-04`

### Open or not exercised here (53)

`START-08`, `START-09`, `START-10`, `START-26`, `START-27`, `START-28`, `FIRST-14`, `FIRST-15`, `FIRST-21`, `FIRST-27`, `MPV-19`, `APP-02`, `APP-05`, `WEB-03`, `WEB-26`, `DESK-02`, `DESK-16`, `DISP-09`, `PAUSE-07`, `PAUSE-08`, `PAUSE-09`, `APPR-01`, `APPR-03`, `INP-01`, `INP-05`, `INP-08`, `SCR-08`, `SCR-28`, `CLI-04`, `CLI-05`, `CLI-09`, `CLI-25`, `SET-41`, `IPC-03`, `JS-01`, `UPD-03`, `PROP-07`, `PROP-12`, `LIB-01`, `LIB-18`, `LIB-22`, `LIB-32`, `LIB-35`, `LIB-36`, `LIB-51`, `LIB-52`, `LIB-54`, `THEME-06`, `THEME-10`, `UI-03`, `UI-42`, `PKG-01`, `PKG-03`

### Per-row evidence

| ID | This layer | Evidence / remaining work |
|---|---|---|
| START-08 | not signed off | Each core run writes a log `logs\yyyyMMdd_HHmmss.txt` (Debug level and up, 4 archives over 50 MB each), and each UI run writes its own under `UI\`. |
| START-09 | not signed off | At startup the log records app version, architecture, packaged or native, UI culture, OS, CPU and GPU. |
| START-10 | not signed off | Unhandled exceptions from any thread or task are written to the log. |
| START-26 | not signed off | Startup empties the temp directory, theme cache, CEF cache and screenshot directory. |
| START-27 | not signed off | Startup creates any missing app data directories. |
| START-28 | not signed off | The wallpaper directory gets the subdirectories `wallpapers`, `SaveData\wptmp` and `SaveData\wpdata`. |
| FIRST-02 | model/utility portion tested | `crates/lively-common/tests/compatibility.rs:archive_roundtrip_and_numeric_bundles` |
| FIRST-03 | model/utility portion tested | `crates/lively-common/tests/compatibility.rs:archive_roundtrip_and_numeric_bundles` |
| FIRST-14 | not signed off | A missing `Settings.json`, `AppRules.json` or `WallpaperLayout.json` is created with defaults. |
| FIRST-15 | not signed off | An unreadable or corrupt settings, rules or layout file is logged and replaced by defaults instead of stopping the app. |
| FIRST-21 | not signed off | An unsupported `Language` code is replaced by empty (system language). |
| FIRST-22 | model/utility portion tested | `crates/lively-models/tests/compatibility.rs:realistic_golden_files`; `crates/lively-common/tests/compatibility.rs:storage_atomic_overwrite_bom_unknown_and_failure` |
| FIRST-23 | model/utility portion tested | `crates/lively-common/tests/compatibility.rs:upstream_paths_are_exact` |
| FIRST-24 | model/utility portion tested | `crates/lively-models/tests/compatibility.rs:realistic_golden_files`; `crates/lively-models/tests/compatibility.rs:bom_case_missing_unknown_and_enum_values`; `crates/lively-common/tests/compatibility.rs:storage_atomic_overwrite_bom_unknown_and_failure` |
| FIRST-25 | model/utility portion tested | `crates/lively-models/tests/compatibility.rs:layout_and_localization_contracts` |
| FIRST-26 | model/utility portion tested | `crates/lively-models/tests/compatibility.rs:realistic_golden_files`; `crates/lively-models/tests/compatibility.rs:theme_and_display_identity_contracts` |
| FIRST-27 | not signed off | Existing property copies under `SaveData\wpdata` are picked up, so a user's customisations survive the upgrade. |
| TYPE-01 | model/utility portion tested | `crates/lively-models/tests/compatibility.rs:wallpaper_and_screensaver_enum_numbers` |
| TYPE-02 | model/utility portion tested | `crates/lively-common/tests/compatibility.rs:all_upstream_file_extensions` |
| TYPE-03 | model/utility portion tested | `crates/lively-common/tests/compatibility.rs:all_upstream_file_extensions` |
| TYPE-04 | model/utility portion tested | `crates/lively-common/tests/compatibility.rs:all_upstream_file_extensions` |
| PLAY-11 | model/utility portion tested | `crates/lively-common/tests/compatibility.rs:library_path_modes_and_default_media_properties` |
| MPV-19 | not signed off | A screenshot of a GIF is its first frame, upscaled to 1920 wide if smaller. |
| APP-02 | not signed off | Lively waits up to `WallpaperWaitTime` for the program's main window. |
| APP-03 | model/utility portion tested | `crates/lively-common/tests/game_windows.rs:godot_lookup_selects_engine_window_class` (`platform::system::probe_process_or_game_window` / `wait_for_process_or_game_window`, PID-scoped `"Engine"` check) |
| APP-04 | model/utility portion tested | `crates/lively-common/tests/game_windows.rs:unity_play_dialog_is_clicked_and_game_window_is_returned` (clicks `"Play!"` via a posted `BM_CLICK`, returns follow-up game window), `unity_play_click_does_not_block_a_hung_dialog` (a handler that hangs for 3 s does not block the probe; the dialog is neither returned nor clicked twice) |
| APP-05 | not signed off | The program window is made borderless, loses its menu and is removed from the taskbar and Alt+Tab. |
| WEB-02 | model/utility portion tested | `crates/lively-common/tests/compatibility.rs:stable_host_name_has_fixed_upstream_hash` |
| WEB-03 | not signed off | A shadertoy.com view URL is shown as the embedded shader, muted, running, with the GUI hidden. |
| WEB-04 | model/utility portion tested | `crates/lively-common/tests/compatibility.rs:link_and_web_parsing_cases` |
| WEB-26 | not signed off | In packaged builds the paths handed to the web player are resolved to the real package-local paths. |
| WEB-32 | model/utility portion tested | `crates/lively-common/tests/compatibility.rs:exported_logs_include_web_host_log` |
| DESK-02 | not signed off | On the classic desktop the target is the WorkerW that follows the window containing `SHELLDLL_DefView`.; interactive evidence is ignored: `crates/lively-common/tests/compatibility.rs:interactive_window_discovery` |
| DESK-16 | not signed off | `IsWorkerWParent` (hand-edited setting, read once at start) changes how the wallpaper is parented on the raised desktop. |
| DISP-03 | model/utility portion tested | `crates/lively-models/tests/compatibility.rs:theme_and_display_identity_contracts` |
| DISP-09 | not signed off | Every change of running wallpapers is saved to `WallpaperLayout.json` with the display and wallpaper folder. |
| PAUSE-07 | not signed off | With `BatteryPause` = pause, wallpapers pause while running on battery. |
| PAUSE-08 | not signed off | With `PowerSaveModePause` = pause, wallpapers pause while battery saver is on. |
| PAUSE-09 | not signed off | `ProcessMonitorAlgorithm` selects foreground, all, grid or gamemode evaluation. |
| PAUSE-17 | model/utility portion tested | `crates/lively-common/tests/compatibility.rs:single_window_coverage_and_exclusion_list` |
| PAUSE-18 | model/utility portion tested | `crates/lively-common/tests/coverage.rs:grid_matches_brute_force_randomized_and_boundary_cases`; `crates/lively-common/tests/coverage.rs:grid_reuses_allocation_and_compares_with_direct_port` |
| PAUSE-19 | model/utility portion tested | `crates/lively-common/tests/coverage.rs:grid_matches_brute_force_randomized_and_boundary_cases` |
| PAUSE-20 | model/utility portion tested | `crates/lively-common/tests/compatibility.rs:visible_window_filter`; interactive evidence is ignored: `crates/lively-common/tests/compatibility.rs:interactive_window_discovery` |
| PAUSE-21 | model/utility portion tested | `crates/lively-common/tests/compatibility.rs:input_signed_coordinates_and_exclusions`; `crates/lively-common/tests/compatibility.rs:single_window_coverage_and_exclusion_list` |
| APPR-01 | not signed off | `AppRules.json` entries match processes by name, ignoring case. |
| APPR-03 | not signed off | Rules with `ignore` or `kill` load and save unchanged and have no effect. |
| APPR-04 | model/utility portion tested | `crates/lively-common/tests/compatibility.rs:application_rules_use_executable_basename` |
| INP-01 | not signed off | `InputForward` selects off, mouse, or mouse and keyboard. |
| INP-05 | not signed off | Left button down and up are forwarded, and right button events when the system buttons are swapped. |
| INP-06 | model/utility portion tested | `crates/lively-common/tests/compatibility.rs:input_signed_coordinates_and_exclusions` |
| INP-07 | model/utility portion tested | `crates/lively-common/tests/compatibility.rs:input_signed_coordinates_and_exclusions` |
| INP-08 | not signed off | Only app, web, webaudio, url, bizhawk, unity, godot and unityaudio wallpapers receive input. |
| SCR-01 | model/utility portion tested | `crates/lively-models/tests/compatibility.rs:wallpaper_and_screensaver_enum_numbers` |
| SCR-08 | not signed off | `ScreensaverType` different shows the layout stored in `ScreenSaverLayout.json` for `ScreensaverArragement`. |
| SCR-28 | not signed off | "Add" lets the user pick a library wallpaper for the selected display (per) or for the whole arrangement (span, duplicate), replacing an existing choice, and saves `ScreenSaverLayout.json`. |
| SCR-30 | model/utility portion tested | `crates/lively-models/tests/compatibility.rs:layout_and_localization_contracts` |
| CLI-04 | not signed off | A core from the 1.x series is told apart from 2.x by the presence of the RPC pipe alongside the mutex. |
| CLI-05 | not signed off | The verbs are app (default), setwp, closewp, seekwp, setprop, screensaver and screenshot with the upstream option names. |
| CLI-09 | not signed off | `app --showIcons true/false` shows or hides the desktop icons. |
| CLI-25 | not signed off | `setwp --file <path>` of a new media file imports it into `SaveData\wptmp` and applies it. |
| SET-05 | model/utility portion tested | `crates/lively-models/tests/compatibility.rs:constructor_defaults_every_field` |
| SET-06 | model/utility portion tested | `crates/lively-models/tests/compatibility.rs:constructor_defaults_every_field` |
| SET-07 | model/utility portion tested | `crates/lively-models/tests/compatibility.rs:constructor_defaults_every_field` |
| SET-17 | model/utility portion tested | `crates/lively-models/tests/compatibility.rs:constructor_defaults_every_field` |
| SET-18 | model/utility portion tested | `crates/lively-models/tests/compatibility.rs:constructor_defaults_every_field` |
| SET-19 | model/utility portion tested | `crates/lively-models/tests/compatibility.rs:constructor_defaults_every_field` |
| SET-22 | model/utility portion tested | `crates/lively-models/tests/compatibility.rs:constructor_defaults_every_field` |
| SET-25 | model/utility portion tested | `crates/lively-models/tests/compatibility.rs:constructor_defaults_every_field` |
| SET-26 | model/utility portion tested | `crates/lively-models/tests/compatibility.rs:constructor_defaults_every_field` |
| SET-29 | model/utility portion tested | `crates/lively-models/tests/compatibility.rs:constructor_defaults_every_field` |
| SET-30 | model/utility portion tested | `crates/lively-models/tests/compatibility.rs:constructor_defaults_every_field` |
| SET-37 | model/utility portion tested | `crates/lively-models/tests/compatibility.rs:constructor_defaults_every_field` |
| SET-41 | not signed off | `WallpaperDirMoveExistingWallpaperNewDir` (default true) moves existing wallpapers when the library folder is changed. |
| SET-45 | model/utility portion tested | `crates/lively-models/tests/compatibility.rs:constructor_defaults_every_field` |
| SET-48 | model/utility portion tested | `crates/lively-models/tests/compatibility.rs:constructor_defaults_every_field` |
| SET-53 | model/utility portion tested | `crates/lively-models/tests/compatibility.rs:constructor_defaults_every_field` |
| SET-54 | model/utility portion tested | `crates/lively-models/tests/compatibility.rs:constructor_defaults_every_field` |
| SET-56 | model/utility portion tested | `crates/lively-models/tests/compatibility.rs:constructor_defaults_every_field` |
| SET-60 | model/utility portion tested | `crates/lively-models/tests/compatibility.rs:constructor_defaults_every_field` |
| SET-62 | model/utility portion tested | `crates/lively-models/tests/compatibility.rs:constructor_defaults_every_field` |
| SET-63 | model/utility portion tested | `crates/lively-models/tests/compatibility.rs:constructor_defaults_every_field` |
| SET-70 | model/utility portion tested | `crates/lively-models/tests/compatibility.rs:constructor_defaults_every_field` |
| SET-74 | model/utility portion tested | `crates/lively-models/tests/compatibility.rs:constructor_defaults_every_field` |
| IPC-01 | model/utility portion tested | `crates/lively-models/tests/compatibility.rs:every_ipc_message_round_trips_and_keeps_discriminator` |
| IPC-02 | model/utility portion tested | `crates/lively-models/tests/compatibility.rs:every_ipc_message_round_trips_and_keeps_discriminator` |
| IPC-03 | not signed off | An unknown message type deserialises to nothing and is ignored. |
| IPC-04 | model/utility portion tested | `crates/lively-models/tests/compatibility.rs:every_ipc_message_round_trips_and_keeps_discriminator` |
| IPC-05 | model/utility portion tested | `crates/lively-models/tests/compatibility.rs:every_ipc_message_round_trips_and_keeps_discriminator` |
| IPC-06 | model/utility portion tested | `crates/lively-models/tests/compatibility.rs:every_ipc_message_round_trips_and_keeps_discriminator` |
| IPC-07 | model/utility portion tested | `crates/lively-models/tests/compatibility.rs:every_ipc_message_round_trips_and_keeps_discriminator` |
| IPC-08 | model/utility portion tested | `crates/lively-models/tests/compatibility.rs:every_ipc_message_round_trips_and_keeps_discriminator` |
| IPC-09 | model/utility portion tested | `crates/lively-models/tests/compatibility.rs:every_ipc_message_round_trips_and_keeps_discriminator` |
| IPC-10 | model/utility portion tested | `crates/lively-models/tests/compatibility.rs:every_ipc_message_round_trips_and_keeps_discriminator` |
| IPC-11 | model/utility portion tested | `crates/lively-models/tests/compatibility.rs:every_ipc_message_round_trips_and_keeps_discriminator` |
| IPC-12 | model/utility portion tested | `crates/lively-models/tests/compatibility.rs:every_ipc_message_round_trips_and_keeps_discriminator` |
| RPC-01 | model/utility portion tested | `crates/lively-common/tests/compatibility.rs:upstream_paths_are_exact` |
| JS-01 | not signed off | `livelyPropertyListener(name, value)` is called for every saved property when a local page loads, and again on each later navigation. |
| JS-03 | model/utility portion tested | `crates/lively-common/tests/compatibility.rs:folder_dropdown_resolves_only_existing_relative_files` |
| JS-06 | model/utility portion tested | `crates/lively-common/tests/compatibility.rs:localization_keeps_user_values_and_property_order`; `crates/lively-common/tests/compatibility.rs:folder_dropdown_resolves_only_existing_relative_files` |
| JS-07 | model/utility portion tested | `crates/lively-models/tests/compatibility.rs:every_ipc_message_round_trips_and_keeps_discriminator` |
| JS-08 | model/utility portion tested | `crates/lively-models/tests/compatibility.rs:every_ipc_message_round_trips_and_keeps_discriminator` |
| UPD-03 | not signed off | The latest release is read from GitHub `rocksdanister/lively`, or `lively-beta` for test builds. |
| UPD-04 | model/utility portion tested | `crates/lively-common/tests/compatibility.rs:updater_release_comparison_and_retry_deadline` |
| UPD-09 | model/utility portion tested | `crates/lively-common/tests/compatibility.rs:downloads_success_http_error_and_cancellation`; `crates/lively-common/tests/network.rs:downloads_follow_cross_host_redirects`; `crates/lively-common/tests/network.rs:stalled_response_body_obeys_read_timeout_and_preserves_old_file`; `crates/lively-common/tests/network.rs:steady_download_outlives_json_total_deadline` |
| PROP-01 | model/utility portion tested | `crates/lively-models/tests/compatibility.rs:realistic_golden_files`; `crates/lively-models/tests/compatibility.rs:property_order_defaults_and_case` |
| PROP-02 | model/utility portion tested | `crates/lively-models/tests/compatibility.rs:realistic_golden_files` |
| PROP-03 | model/utility portion tested | `crates/lively-models/tests/compatibility.rs:realistic_golden_files`; `crates/lively-models/tests/compatibility.rs:property_order_defaults_and_case` |
| PROP-04 | model/utility portion tested | `crates/lively-models/tests/compatibility.rs:realistic_golden_files` |
| PROP-05 | model/utility portion tested | `crates/lively-models/tests/compatibility.rs:realistic_golden_files` |
| PROP-06 | model/utility portion tested | `crates/lively-models/tests/compatibility.rs:realistic_golden_files` |
| PROP-07 | not signed off | `color` has a `#RRGGBB` string `value` (`#AARRGGBB` is also read, alpha ignored); a value that does not parse shows as pink `#FFC0CB`. |
| PROP-08 | model/utility portion tested | `crates/lively-models/tests/compatibility.rs:realistic_golden_files` |
| PROP-09 | model/utility portion tested | `crates/lively-models/tests/compatibility.rs:realistic_golden_files` |
| PROP-10 | model/utility portion tested | `crates/lively-common/tests/compatibility.rs:localization_keeps_user_values_and_property_order` |
| PROP-11 | model/utility portion tested | `crates/lively-models/tests/compatibility.rs:realistic_golden_files` |
| PROP-12 | not signed off | An unsupported control type fails the whole file and the panel shows the error text with a link to the common-problems wiki page. |
| PROP-14 | model/utility portion tested | `crates/lively-common/tests/compatibility.rs:localization_keeps_user_values_and_property_order`; `crates/lively-common/tests/compatibility.rs:localization_fallback_and_corrupt_files` |
| PROP-15 | model/utility portion tested | `crates/lively-common/tests/compatibility.rs:prop15_text_and_help_are_replaced_only_when_not_blank`; `crates/lively-common/tests/compatibility.rs:localization_keeps_user_values_and_property_order`; `crates/lively-common/tests/compatibility.rs:localization_fallback_and_corrupt_files` |
| PROP-16 | model/utility portion tested | `crates/lively-common/tests/compatibility.rs:prop16_button_caption_is_replaced_only_when_not_blank`; `crates/lively-common/tests/compatibility.rs:localization_keeps_user_values_and_property_order`; `crates/lively-common/tests/compatibility.rs:localization_fallback_and_corrupt_files` |
| PROP-17 | model/utility portion tested | `crates/lively-common/tests/compatibility.rs:localization_fallback_and_corrupt_files` |
| PROP-36 | model/utility portion tested | `crates/lively-common/tests/compatibility.rs:shipped_media_controls_match_upstream_defaults` |
| LIB-01 | not signed off | The library is every top-level folder of `<WallpaperDir>\wallpapers` and `<WallpaperDir>\SaveData\wptmp` that has a readable `LivelyInfo.json`; a bad folder is logged and skipped. |
| LIB-02 | model/utility portion tested | `crates/lively-common/tests/compatibility.rs:library_path_modes_and_default_media_properties` |
| LIB-03 | model/utility portion tested | `crates/lively-common/tests/compatibility.rs:lib03_absolute_path_thumbnail_is_taken_by_name_from_the_item_folder`; `crates/lively-common/tests/compatibility.rs:library_path_modes_and_default_media_properties` |
| LIB-04 | model/utility portion tested | `crates/lively-common/tests/compatibility.rs:lib04_relative_item_uses_its_own_properties_and_videostream_the_default_media`; `crates/lively-common/tests/compatibility.rs:library_factory_uses_injected_paths_and_relative_metadata`; `crates/lively-common/tests/compatibility.rs:library_path_modes_and_default_media_properties` |
| LIB-05 | model/utility portion tested | `crates/lively-common/tests/compatibility.rs:library_factory_uses_injected_paths_and_relative_metadata`; `crates/lively-common/tests/compatibility.rs:library_path_modes_and_default_media_properties` |
| LIB-06 | model/utility portion tested | `crates/lively-common/tests/compatibility.rs:library_path_modes_and_default_media_properties` |
| LIB-07 | model/utility portion tested | `crates/lively-common/tests/compatibility.rs:localization_fallback_and_corrupt_files` |
| LIB-10 | model/utility portion tested | `crates/lively-common/tests/compatibility.rs:all_upstream_file_extensions` |
| LIB-11 | model/utility portion tested | `crates/lively-common/tests/compatibility.rs:all_upstream_file_extensions` |
| LIB-13 | model/utility portion tested | `crates/lively-common/tests/compatibility.rs:link_and_web_parsing_cases` |
| LIB-18 | not signed off | A `.zip` with `LivelyInfo.json` at its root is extracted into a new randomly named folder under `wallpapers`, added but not applied; a failed extraction removes the folder. |
| LIB-22 | not signed off | An animated `.webp` is converted to `.webm` after confirmation; a still `.webp` is imported as a picture. |
| LIB-31 | model/utility portion tested | `crates/lively-common/tests/compatibility.rs:link_and_web_parsing_cases` |
| LIB-32 | not signed off | Bulk import keeps only zips and media files, converts where needed, adds media without a preview dialog (copying the file into the item with a shell thumbnail) and applies nothing. |
| LIB-34 | model/utility portion tested | `crates/lively-common/tests/compatibility.rs:thumbnails_save_jpeg_with_requested_dimensions` |
| LIB-35 | not signed off | Confirming the preview deletes the old thumbnail and preview, writes title, author, description and website, and saves a randomly named JPEG thumbnail of the preview area. |
| LIB-36 | not signed off | With `GifCapture` on and a non-picture wallpaper, it also records 60 frames about 33 ms apart into a 256-colour optimised GIF preview. |
| LIB-37 | model/utility portion tested | `crates/lively-common/tests/compatibility.rs:converting_absolute_packages_copies_media_projects_and_keeps_urls` |
| LIB-50 | model/utility portion tested | `crates/lively-common/tests/compatibility.rs:archive_roundtrip_and_numeric_bundles` |
| LIB-51 | not signed off | Exporting a URL or stream item packages only metadata, thumbnail and preview. |
| LIB-52 | not signed off | Exporting an external-file item packages the media file, or the project's whole folder, with relative metadata. |
| LIB-54 | not signed off | Changing the wallpaper folder closes all wallpapers, creates the three subfolders, optionally copies the content across (then deletes the old subfolders, not the root) and rescans. |
| GAL-05 | model/utility portion tested | `crates/lively-common/tests/compatibility.rs:dpapi_roundtrip_and_dotnet_base64_container`; `crates/lively-common/tests/compatibility.rs:dpapi_interoperates_with_dotnet_protected_data` |
| ML-01 | model/utility portion tested | `crates/lively-common/tests/network.rs:downloads_follow_cross_host_redirects`; `crates/lively-common/tests/network.rs:steady_download_outlives_json_total_deadline` |
| THEME-04 | model/utility portion tested | `crates/lively-common/tests/compatibility.rs:windows_theme_preference_defaults` |
| THEME-06 | not signed off | A theme folder without a readable `theme.json` is skipped without an error. |
| THEME-07 | model/utility portion tested | `crates/lively-models/tests/compatibility.rs:theme_and_display_identity_contracts` |
| THEME-10 | not signed off | "Open" picks a jpg, jpeg, png or gif, copies it into a new random theme folder with a `theme.json` named after the file, and selects it. |
| UI-03 | not signed off | The window position and size are restored on the next launch. |
| UI-42 | not signed off | The app picker lists running non-UWP apps that have a visible main window, sorted by name, with their icons. |
| UI-52 | model/utility portion tested | `crates/lively-common/tests/compatibility.rs:exported_logs_include_web_host_log` |
| PKG-01 | not signed off | Packaged mode is detected from the process package identity (`GetCurrentPackageFullName` not returning `APPMODEL_ERROR_NO_PACKAGE`). |
| PKG-03 | not signed off | Paths given to processes outside the package are resolved to the real location under `Packages\<family>\LocalCache\Local\Lively Wallpaper` when virtualised. |
| PKG-04 | model/utility portion tested | `crates/lively-common/tests/compatibility.rs:unpackaged_paths_keep_their_spelling` |

### 2026-12-17 update

- Extracted `platform::system::probe_process_or_game_window` (non-blocking PID-scoped `EnumWindows` check used by both `wait_for_process_or_game_window` and `lively-core::native_players::process`), fixing upstream's global `"Engine"` lookup for Godot.
- Added `crates/lively-common/tests/game_windows.rs` covering `APP-03` and `APP-04` (uses `HINSTANCE::default()` and a `WINDOW_TEST_LOCK` mutex to serialize in-process tests).
- Validation (`CARGO_TARGET_DIR=D:\lively-rs\target-lively-common`, `bench/QUIET` absent): `cargo fmt -p lively-common`, `cargo clippy -p lively-common -j 2 --all-targets -- -D warnings` (0 warnings), `cargo test -p lively-common -j 2` (60 passed, 0 failed, 2 ignored: lib 1, compatibility 39/1, coverage 2, game_windows 2, identity 10, network 6/1).

---

## Core (`lively-core`)

_Consolidated from `crates/lively-core/PARITY_EVIDENCE.md`._

Only rows whose stated check in `docs/PARITY.md` was run and passed are in the first table.
Everything else is in the gaps below, with what is missing. Nothing here changes a status in
`docs/PARITY.md`; the orchestrator does that.

Run on 2026-12-17 with `CARGO_TARGET_DIR=D:\lively-rs\target-lively-core`, `CARGO_BUILD_JOBS=2`.
Integration tests use `--no-desktop`, a temp data directory and a unique private pipe. None
touches the installed Lively, `%LOCALAPPDATA%\Lively Wallpaper`, any Run key or the wallpaper.
Ignored tests are run with `cargo test -p lively-core --test <file> -- --include-ignored
--test-threads=1` after `cargo build -p lively-core --examples`.

### Verified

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

### Added this session, not counted as verified

| Row | Test | Passed | Why it is not verified |
|---|---|---|---|
| WEB-20 | `wallpapers::tests::web_profile_folders` | yes | The stated unit check passes: `WebView2\Lively.Player.WebView2\PerScreen\Monitor_N`, `Span`, `Duplicate` only with `CefDiskCache` on and no window. Without it, upstream makes one fresh profile per wallpaper; core makes one per engine, so all its web wallpapers share one browser. Different origins stay isolated, two wallpapers of one origin share storage. Needs the owner's decision, and a run with the real player and the disk cache on |
| WEB-21 | `wallpapers::tests::web_scale_only_on_several_displays_outside_windows` | yes | The condition is tested. The row's check is manual: two displays at different scaling, `devicePixelRatio` per page. Not run |
| WEB-25 | `tests/web_runtime.rs::missing_runtime_is_reported_and_not_retried` | yes | Core side: exit code 2 gives `WebView2NotFound: WebView2 not found`, category 8, one `gave_up`, no restart wait. The player side has its own test (`lively-player-web`). Not run with a machine that lacks the runtime |

### Added in the follow-up (2026-12-17), not counted as verified

| Row | Test | Passed | Why it is not verified |
|---|---|---|---|
| INP-02 (core part) | `tests/web_input.rs::input_reaches_the_page_through_the_resolved_window` (ignored; real `target-lively-player-web/debug/lively-player-web.exe`, ordinary window, posted messages only) | yes | Input target is `Chrome_WidgetWin_1` below `Chrome_WidgetWin_0`, cached per window and looked up again only when gone (`wallpapers::tests::input_window_is_resolved_once_per_window`, `input_search_is_bounded`). Mouse and keyboard reach the page. The raw-input path from real devices to this target was not run: it needs the real cursor. |
| WEB-30, WEB-31 (core part) | `wallpapers::tests::online_streams_and_cef_popups`, `initializer::tests::player_fallbacks` | yes | `WebBrowser=cef` is kept (no longer forced to webview2) and sets `wallpaper_popups_in_view`; streams are `online`. WEB-31 is a manual row and needs the player. |
| WEB-23 follow-up | `wallpapers::tests::web_console_errors_do_not_fail_the_wallpaper` | yes | A web page's or browser process's category 1 message is logged only; the host's own failures carry `failed:true` and a native player's error still fail. |

### Gaps in rows these tests touch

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

### Identity (not a `PARITY.md` row)

- `state::tests::explicit_profile_is_private_and_rust`: a folder given by the caller is a
  private profile of the Rust identity; Run value `LivelyRust`; cache inside the folder.
- `state::tests::default_profile_is_not_private_and_identity_names_the_run_value`: only the
  default folder is not private; the default Rust folder is `Lively Wallpaper Rust` and its
  cache sits in the temp root; an upstream-marked identity resolves `Lively Wallpaper` and
  Run value `Lively`.
- Not tested: reading the marker file in a real package; `apply_windows_startup` with either
  value (writes the real Run key, forbidden here).

## Second pass: rows of docs/PARITY.md (format: row | proven, partly or open | tests | what is missing)

`proven` means every clause of the row text. Tests are `file::name` for `tests/` and
`module::name` for unit tests inside `src/`. Tests under `tests/` are `#[ignore]` (they start
processes) and run with `--include-ignored --test-threads=1` after
`cargo build -p lively-core --examples`. Mutation: each new test was seen to fail once with the
code it checks broken (listed under "Broken once").

### Changes made in this pass (defects fixed)

- PLAY-10 (defect): the property folder `SaveData\wpdata\<name>\<index>` was created even for a
  wallpaper without `LivelyProperties.json`; upstream returns before creating anything.
  Now `wallpapers::property_copy`. The old test passed because it ignored the result of `set`.
- LVLC-06: exit code 87 of a protocol player before it showed a window is "Error initializing.
  Unknown options are passed." and is not restarted (`native_players::process`).
- PLAY-08 (defect): the web host waited 15 s for a screenshot; upstream gives the player 5 s.
- Test players: `fake_media` shows a window in mode `visible` and accepts `--wallpaper-path`;
  `preview_ui` has an optional window (`LIVELY_UI_WINDOW`).

### PLAY, TYPE, LVLC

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

### RUN

| Row | Verdict | Tests | Missing |
|---|---|---|---|
| RUN-03 | proven | launch::ui_window_position_is_remembered (a moved and resized window is passed back as `WM RECT 300 200 500 400` after a close and a new start) | - |
| RUN-04 | proven | runner::tests::lost_window_returns_to_the_primary_display | - |
| RUN-05 | proven | launch::second_launch_and_ui (a UI that ignores the close is ended after 3.3 to 6 s) | Broken once: limit 1000 ms failed it ("ended after 1.01 s"). A UI without a window is also waited for; upstream kills it at once |
| RUN-06 | partly | `Runner::show` returns the error and shows `startup_error` on its own thread unless the profile is private | manual: rename the UI exe |
| RUN-07 | partly | `runner::elevated`, logged as a warning at start | manual: run as administrator |

### START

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

### CLI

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

### RPC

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

### DISP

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

#### PAUSE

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

#### FIRST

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

#### UPD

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

#### SCR (core rows; SCR-26..33 belong to the UI)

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

#### LIB (only what the core does; the library page, dialogs, tiles and menus are the UI's)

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

#### TRAY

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

#### SET (what the core does when a setting changes; UI controls are the UI's)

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

#### MPV-21 and VLC-03 pass (2026-12-17)

Defects fixed:
- `VLC-03`: `Backend::Vlc` previously shared `protocol: false` with `Backend::Application`, causing `LivelyVolumeCmd` to call `set_application_volume` on external VLC instead of doing nothing (`VideoVlcPlayer.cs:145`), and `Wallpapers::set` still created a `SaveData\wpdata` property copy even though `VideoVlcPlayer.LivelyPropertyCopyPath` is `null`. Added `ProcessLaunch::mixer_volume` (`true` only for `Backend::Application`) and skipped `property_copy` for `Backend::Vlc`.

| row | status | test names | what is missing |
| --- | --- | --- | --- |
| MPV-21 | proven | `wallpapers::tests::mpv_wallpapers_receive_no_forwarded_input` (`video`, `gif`, `picture`, `videostream`: `is_device_input_allowed` is false, attached and active `WallpaperSurface::input` is `None`, `InputForwarder` forwards nothing); `lively-common` `device_input_is_allowed_per_wallpaper_type` | none |
| VLC-03 | proven | `native_players::tests::external_vlc_controls_are_no_ops_or_unsupported_without_error` (pause, resume, volume, mute, slider, scaler are no-ops without touching the mixer; screenshot replies `Type: 3, Success: false` with unsupported reason), `native_factory::tests::settings_reach_the_player_launches` (`protocol: false`, `mixer_volume: false`, `Screenshot::Unsupported`), `wallpapers::tests::external_vlc_controls_succeed_or_report_unsupported_without_error` (no property copy created, seek ignored, control/property messages succeed, unsupported screenshot reply does not error to the user) | none |

#### PLAY-14, WDOG-01/02, IPC-04/06, AUD-01, APP-01..05/07, TYPE-13, CLI-39, L10N-01/03/05/06, UPD-08 pass (2026-12-17)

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
| L10N-01, L10N-03, L10N-05, L10N-06 | proven (core) | `resources::tests::preferred_languages_fallbacks_and_invalid_culture_setter`; Python diff of 47/47 `crates/lively-core/resources/*.json` vs `src/Lively/Lively/Properties/Resources*.resx` (`counts: 47 47 diff: set() mismatches: []`) | UI catalogues tracked in the [User Interface](#user-interface-lively-ui) section below |
| UPD-08 | proven (unit/logic) | `updater::tests::channel_switch_decision_and_download` (`prepare_channel_switch` + `run_installer`: packaged refusal `"msix not supported."`, same-channel no-op, cross-channel fetch + SHA-256 verify + launch of a script with upstream's silent arguments read back) | no real packaged (MSIX) build; the real Inno installer is not run |

Validation (`CARGO_TARGET_DIR=D:\lively-rs\target-lively-core`, `bench/QUIET` absent):
- After `PLAY-14`/`WDOG`/`IPC`/`AUD-01`: `cargo clippy -p lively-core -j 2 --all-targets -- -D warnings` (ok), `cargo test -p lively-core -j 2 --lib` (80 passed), `--test playback -- --include-ignored --test-threads=1` (7 passed), `--test watchdog_crash -- --include-ignored --test-threads=1` (2 passed).
- After `APP`/`CLI-39`/`primary`: `cargo clippy` (ok), `--lib` (81 passed), `--test app_wallpapers -- --include-ignored --test-threads=1` (2 passed).
- Review pass 2026-12-17 (`LIVELY_MPV` unset): `cargo fmt -- --check`, `cargo clippy -p lively-core --all-targets --locked -- -D warnings` (ok), `cargo test -p lively-core --locked` (lib 84 passed; `pipes` 1, `screenshot_timeout` 1, `web_runtime` 1 passed; the rest ignored), `--test app_wallpapers --test playback --test rpc -- --ignored --test-threads=1` after `cargo build -p lively-core -p lively-watchdog -p lively-player-media -p lively-player-web --bins --examples` (2 + 7 + 1 passed, 0 failed).
- Final after `primary: bool`, `L10N`, and `UPD-08`: `cargo fmt -p lively-core -- --check`, `cargo clippy -p lively-core -j 2 --all-targets -- -D warnings` (ok), `cargo test -p lively-core -j 2 --lib` (83 passed, 0 failed), `--test playback -- --include-ignored --test-threads=1` (7 passed, 0 failed), `--test watchdog_crash -- --include-ignored --test-threads=1` (2 passed, 0 failed), `--test app_wallpapers -- --include-ignored --test-threads=1` (2 passed, 0 failed).

#### Tray, desktop reset, capture, and raw input pass (2026-12-17)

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

---

## Core Checkpoint Coverage (`lively-core`)

_Consolidated from `crates/lively-core/COVERAGE.md`._

The orchestrator owns authoritative statuses in docs/PARITY.md. This file does not mark rows verified.

Specific completed evidence: FIRST-04 profile defaults; RPC-10 real-pipe preservation of fields absent from protobuf; WDOG-04 acknowledged helper/parked non-job child after actual parent crash.

Additional partial-row evidence: START-01/02/17, RPC-07/11/12/13/15/18/19, UPD-03/05/06, DISP-16/17, HW-01/02, AV-01, NP-01. Tests contain row comments. Partial evidence does not close those rows.

All core-assigned IDs below remain open for complete parity review; implementation and native-integration gaps are detailed in `crates/lively-core/PROGRESS.md`.

**START:** START-01, START-02, START-03, START-04, START-05, START-06, START-07, START-08, START-09, START-10, START-11, START-12, START-13, START-14, START-15, START-16, START-17, START-18, START-19, START-20, START-21, START-22, START-23, START-24, START-25, START-26, START-27, START-28, START-29

**FIRST:** FIRST-01, FIRST-02, FIRST-03, FIRST-04, FIRST-05, FIRST-06, FIRST-07, FIRST-08, FIRST-09, FIRST-10, FIRST-11, FIRST-12, FIRST-13, FIRST-14, FIRST-15, FIRST-16, FIRST-17, FIRST-18, FIRST-19, FIRST-20, FIRST-21, FIRST-27

**WDOG:** WDOG-01, WDOG-02

**TRAY:** TRAY-01, TRAY-02, TRAY-03, TRAY-04, TRAY-05, TRAY-06, TRAY-07, TRAY-08, TRAY-09, TRAY-10, TRAY-11, TRAY-12, TRAY-13, TRAY-14, TRAY-15, TRAY-16, TRAY-17, TRAY-18, TRAY-19, TRAY-20, TRAY-21, TRAY-22, TRAY-23, TRAY-24, TRAY-25

**TYPE:** TYPE-05, TYPE-06, TYPE-07, TYPE-08, TYPE-09, TYPE-10, TYPE-11, TYPE-12, TYPE-13, TYPE-14

**PLAY:** PLAY-01, PLAY-02, PLAY-03, PLAY-04, PLAY-05, PLAY-06, PLAY-07, PLAY-08, PLAY-09, PLAY-10, PLAY-12

**MPV:** MPV-01, MPV-02, MPV-03, MPV-04, MPV-05, MPV-06, MPV-07, MPV-08, MPV-09, MPV-10, MPV-11, MPV-12, MPV-13, MPV-14, MPV-15, MPV-16, MPV-17, MPV-18, MPV-19, MPV-20, MPV-21

**WMF:** WMF-01, WMF-04

**VLC:** VLC-01, VLC-02, VLC-03

**LVLC:** LVLC-06

**APP:** APP-01, APP-02, APP-05, APP-06, APP-07

**PIC:** PIC-01, PIC-02, PIC-03

**WEB:** WEB-18, WEB-20, WEB-21, WEB-22, WEB-23, WEB-24, WEB-25, WEB-26, WEB-30

**DESK:** DESK-01, DESK-02, DESK-03, DESK-04, DESK-05, DESK-06, DESK-07, DESK-08, DESK-09, DESK-10, DESK-11, DESK-12, DESK-13, DESK-14, DESK-15, DESK-16, DESK-17, DESK-18, DESK-19, DESK-20, DESK-21, DESK-22, DESK-23, DESK-24, DESK-25, DESK-26, DESK-27

**DISP:** DISP-01, DISP-02, DISP-03, DISP-04, DISP-05, DISP-06, DISP-07, DISP-08, DISP-09, DISP-10, DISP-11, DISP-12, DISP-13, DISP-14, DISP-15, DISP-16, DISP-17, DISP-18, DISP-19, DISP-20, DISP-21

**PAUSE:** PAUSE-01, PAUSE-02, PAUSE-03, PAUSE-04, PAUSE-05, PAUSE-06, PAUSE-07, PAUSE-08, PAUSE-09, PAUSE-10, PAUSE-11, PAUSE-12, PAUSE-13, PAUSE-14, PAUSE-15, PAUSE-16, PAUSE-17, PAUSE-19, PAUSE-22, PAUSE-23

**APPR:** APPR-01, APPR-02, APPR-03

**AUD:** AUD-01, AUD-02, AUD-03, AUD-04, AUD-05

**INP:** INP-01, INP-02, INP-03, INP-04, INP-05, INP-06, INP-09, INP-10

**SCR:** SCR-02, SCR-03, SCR-04, SCR-05, SCR-06, SCR-07, SCR-08, SCR-09, SCR-10, SCR-11, SCR-12, SCR-13, SCR-14, SCR-15, SCR-16, SCR-17, SCR-18, SCR-19, SCR-20, SCR-21, SCR-22, SCR-23, SCR-24, SCR-25

**CLI:** CLI-06, CLI-07, CLI-08, CLI-09, CLI-10, CLI-11, CLI-12, CLI-13, CLI-14, CLI-15, CLI-16, CLI-17, CLI-18, CLI-19, CLI-20, CLI-21, CLI-22, CLI-23, CLI-24, CLI-25, CLI-26, CLI-27, CLI-28, CLI-29, CLI-30, CLI-31, CLI-32, CLI-33, CLI-34, CLI-35, CLI-36, CLI-37, CLI-38, CLI-39, CLI-40, CLI-41, CLI-42, CLI-43, CLI-44

**SET:** SET-01, SET-02, SET-03, SET-04, SET-08, SET-10, SET-11, SET-12, SET-13, SET-14, SET-15, SET-16, SET-20, SET-23, SET-24, SET-27, SET-28, SET-31, SET-32, SET-33, SET-34, SET-35, SET-36, SET-40, SET-42, SET-44, SET-46, SET-47, SET-49, SET-50, SET-51, SET-52, SET-55, SET-57, SET-58, SET-59, SET-60, SET-61, SET-64, SET-65, SET-66, SET-67, SET-68, SET-69, SET-72, SET-77, SET-78, SET-79, SET-80, SET-81, SET-82, SET-83, SET-84, SET-85, SET-86

**IPC:** IPC-04, IPC-11, IPC-12

**RPC:** RPC-03, RPC-04, RPC-05, RPC-06, RPC-07, RPC-08, RPC-09, RPC-10, RPC-11, RPC-12, RPC-13, RPC-14, RPC-15, RPC-16, RPC-17, RPC-18, RPC-19, RPC-20, RPC-22

**RUN:** RUN-01, RUN-02, RUN-03, RUN-04, RUN-05, RUN-06, RUN-07

**UPD:** UPD-01, UPD-02, UPD-03, UPD-04, UPD-05, UPD-06, UPD-07, UPD-08

**PROP:** PROP-18, PROP-19, PROP-20, PROP-36

**LIB:** LIB-25, LIB-26, LIB-27, LIB-28, LIB-29, LIB-35, LIB-36, LIB-37, LIB-40, LIB-45, LIB-48

**THEME:** THEME-03, THEME-17

**TASK:** TASK-01, TASK-04, TASK-05, TASK-06, TASK-07, TASK-08, TASK-09, TASK-10, TASK-11, TASK-12, TASK-13, TASK-14, TASK-15

**UI:** UI-19, UI-47, UI-59, UI-60, UI-61, UI-62, UI-63, UI-64, UI-65, UI-67

**PKG:** PKG-05, PKG-06, PKG-07

**INST:** INST-03, INST-11

---

## Machine Learning (`lively-ml`)

_Consolidated from `crates/lively-ml/PARITY_EVIDENCE.md`._

| Row | Status | Test name | What is missing |
|---|---|---|---|
| ML-01 | partly | `missing_model_downloads_latest_asset_with_progress_and_safe_extraction` | The store handles the download flow with an injected HTTP transport. Application HTTPS wiring remains open. |
| ML-03 | proven | `wallpaper_images_drop_source_exif_metadata`, `large_pictures_are_fitted_into_3840`, `writes_the_files_the_template_expects` | None for the requested image handling. Rust applies EXIF orientation before dropping metadata. |
| ML-04 | partly | `resize_keeps_width_and_height_apart`, `resize_enlarges_a_non_square_image`, `preprocessing_matches_hand_computed_values`, `normalisation_matches_hand_computed_values`, `runs_a_non_square_model` | A comparison with the real upstream MiDaS model remains open. |
| ML-06 | proven | `writes_the_files_the_template_expects`, `thumbnail_fills_the_frame_with_a_centred_crop` | None in the ML crate. The caller supplies the description and application version. |
| ML-08 | proven | `a_corrupt_onnx_model_returns_the_runtime_error_without_a_wallpaper`, `a_failure_removes_the_unfinished_folder` | Both failure paths were verified. Cleanup can still fail if the filesystem refuses both deletion attempts. |
| GAL-13 | partly | `gallery_cache_uses_the_selected_profile`, `pictures_are_cached_for_twelve_hours` | The gallery crate resolves the identity path and tests expiry. The UI must use the profile-based path. |

---

## Media Player and Desktop (`lively-player-media`, `lively-desktop`)

_Consolidated from `crates/lively-player-media/PARITY_EVIDENCE.md`._

Written by the media/desktop agent. Format: row | proven, partly or open | test names | what is missing.
`proven` = the whole row. Test names: `media:` = lively-player-media, `desktop:` = lively-desktop.
Tests marked (ign) are `#[ignore]` and need libVLC 3 (`LIVELY_TEST_LIBVLC_DIR`) or mpv
(`LIVELY_TEST_MPV_EXE`); both are copies/read-only uses of the installed files.

STATUS: saved part-way (account limit). Done: groups below marked "checked". Not yet
done: the remaining rows are listed under "Next".

### Changes made in this pass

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

### Rows (checked)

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

### Next (not done)

- DESK-01, 04, 06 (no Windows 7 branch exists; target is Windows 10+), 08 (retry once after 500 ms is core),
  09, 10, 11, 14, 15, 17, 18, 19, 20, 23, 24, 26, 27, DISP-01, 06-10, 12-14, 16-21: the logic is in
  lively-core; the desktop crate only has the pieces named above. Their lines still have to be written.
- Possible small parity change: upstream's `EnsureWorkerWZOrder` only moves WorkerW when it is not the
  last child; ours always sends it to the bottom (same result, one extra call per attach).
- Rerun the ignored libVLC and mpv suites in full and write the tails below.

### Last runs

- desktop: `cargo test -p lively-desktop -- tests::` = 32 passed, 0 failed, 1 ignored (supervised, real Progman).
- media: `cargo test -p lively-player-media` (not ignored) passed, including the new tests;
  `libvlc_screenshot_answers_success_or_failure` (ign) passed after the change (30 s).
- Strict clippy was not run in this pass.

### Real player follow-up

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

---

## Web Player (`lively-player-web`)

_Consolidated from `crates/lively-player-web/PARITY_EVIDENCE.md`._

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

### WEB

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

### JS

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

### TYPE, PLAY, PROP, AUD, HW, NP, INP, PAUSE (web parts)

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

### INST and PKG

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

### What the core and the UI must change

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
   (details in `crates/lively-player-web/README.md`).
9. A release install runs without `--data-dir`. The core treats `--data-dir` and
   `LIVELY_DATA_DIR` as a private test profile (no tray icon, first-run window or startup
   registration), so a `/DSideBySide` install is not usable as a daily app until the core can
   take a data folder without that.
10. The core's Run value is `LivelyRust`; a release build needs `Lively`, or the startup
    setting and the installer manage two different entries (INST-09).

### Real player follow-up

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

---

## User Interface (`lively-ui`)

_Consolidated from `crates/lively-ui/PARITY_EVIDENCE.md`._

One line per `docs/PARITY.md` row whose target includes lively-ui. "proven" means
the complete row; "partly" says what is still missing (also when another crate
must do its part).

| Row | State | Tests or pictures | Missing |
| --- | --- | --- | --- |
| START-08 | open | - | not reviewed yet |
| TRAY-13 | open | - | not reviewed yet |
| TRAY-17 | open | - | not reviewed yet |
| DESK-09 | open | - | not reviewed yet |
| SCR-01 | open | - | not reviewed yet |
| SCR-26 | proven | tests/screensaver.rs `adding_needs_the_different_type`, window test `screensaver_tab_follows_the_core` | - |
| SCR-27 | partly | tests/screensaver.rs; flyout in ui/main.slint | flyout click and the (n) screen index not driven |
| SCR-28 | proven | tests/screensaver.rs `the_tab_adds_replaces_and_removes_through_a_temp_layout_file`, window test `screensaver_tab_follows_the_core` | - |
| SCR-29 | proven | tests/screensaver.rs `remove_*`, window test `screensaver_tab_follows_the_core` | - |
| SCR-31 | proven | tests/screensaver.rs `a_missing_*`, window test (folder deleted) | - |
| SCR-32 | partly | window test (core change redraws) | still frame by design: no timers |
| SCR-33 | proven | main.rs `screensaver_tab_follows_the_core` (activate key) | - |
| SET-03 | partly | tests/settings_table.rs `every_setting_has_its_upstream_control_and_default`, `choices_store_their_own_value_only`, `switches_store_their_own_value_only`, `language_choice_stores_the_code`; settings_rpc.rs `language_change_reloads_texts` | core must switch tray and wallpaper metadata language |
| SET-04 | partly | tests/settings_table.rs `every_setting_has_its_upstream_control_and_default`, `choices_store_their_own_value_only`, `switches_store_their_own_value_only`; settings_rpc.rs `rejected_save_has_no_effects` | core must register the Windows startup entry |
| SET-08 | partly | main.rs `window_follows_the_core` (first run cleared on close) | upstream shows a 4 s tray-help dialog, the UI a notice; core runs bundle install and splash |
| SET-09 | proven | main.rs `window_follows_the_core` (first wallpaper sets the flag once) | - |
| SET-20 | partly | settings_rpc.rs `arrangement_change_rearranges_wallpapers`, `span_and_duplicate_restart_one_wallpaper` | core must place wallpapers per arrangement |
| SET-21 | proven | settings_rpc.rs `added_address_is_saved_and_typed` | - |
| SET-27 | partly | tests/settings_table.rs `every_setting_has_its_upstream_control_and_default`, `choices_store_their_own_value_only`, `switches_store_their_own_value_only`, `icons_hidden_note_follows_the_input_mode`; settings_rpc.rs `input_mode_drives_desktop_icons` | core must filter forwarded events |
| SET-28 | partly | tests/settings_table.rs `every_setting_has_its_upstream_control_and_default`, `choices_store_their_own_value_only`, `switches_store_their_own_value_only` | core must forward mouse movement |
| SET-31 | partly | tests/settings_table.rs `every_setting_has_its_upstream_control_and_default`, `choices_store_their_own_value_only`, `switches_store_their_own_value_only`, `a_missing_player_is_named_only_when_newly_picked`; settings_rpc.rs `setting_change_restarts_listed_wallpapers` | core must route the player |
| SET-32 | partly | tests/settings_table.rs `every_setting_has_its_upstream_control_and_default`, `choices_store_their_own_value_only`, `switches_store_their_own_value_only`; settings_rpc.rs `span_and_duplicate_restart_one_wallpaper` | core must pass the player argument |
| SET-33 | partly | tests/settings_table.rs `gif_and_picture_players_have_no_control` (upstream card is commented out of the XAML) | no control by design; core must route GIF wallpapers |
| SET-35 | partly | tests/settings_table.rs `every_setting_has_its_upstream_control_and_default`, `choices_store_their_own_value_only`, `switches_store_their_own_value_only`, `a_missing_player_is_named_only_when_newly_picked`; settings_rpc.rs `setting_change_restarts_listed_wallpapers` | core must start the chosen engine |
| SET-38 | proven | main.rs `a_library_click_applies_to_the_remembered_display_or_asks` (display 2 selected and stored, the next library click sets on it), tests/settings_rpc.rs `window_settings_save_and_read_back` | - |
| SET-39 | proven | main.rs `reduced_motion_keeps_library_cards_still` (broken guard fails it); tests/settings_table.rs `every_setting_has_its_upstream_control_and_default`, `choices_store_their_own_value_only`, `switches_store_their_own_value_only` | - |
| SET-40 | partly | tests/settings_rpc.rs `wallpaper_folder_moves_with_the_library`; tests/settings_controls.rs `buttons_and_links_hand_windows_the_upstream_target` (the open button targets the library folder) | Opening Explorer is not tested: click Open next to the library folder |
| SET-41 | partly | tests/settings_table.rs `every_setting_has_its_upstream_control_and_default`, `choices_store_their_own_value_only`, `switches_store_their_own_value_only`; settings_rpc.rs `wallpaper_folder_moves_with_the_library`, `wallpaper_folder_can_change_without_moving` | - |
| SET-42 | partly | tests/settings_table.rs `every_setting_has_its_upstream_control_and_default`, `choices_store_their_own_value_only`, `switches_store_their_own_value_only` | core must show and hide the tray icon |
| SET-43 | proven | settings_rpc.rs `added_address_is_saved_and_typed` | - |
| SET-49 | partly | tests/settings_table.rs `every_setting_has_its_upstream_control_and_default`, `choices_store_their_own_value_only`, `switches_store_their_own_value_only`, `volume_sliders_cover_zero_to_one_hundred` | core must send the volume to players |
| SET-50 | partly | tests/settings_table.rs `every_setting_has_its_upstream_control_and_default`, `choices_store_their_own_value_only`, `switches_store_their_own_value_only` | core rule engine must mute while apps are in front |
| SET-51 | partly | tests/settings_table.rs `every_setting_has_its_upstream_control_and_default`, `choices_store_their_own_value_only`, `switches_store_their_own_value_only`; settings_rpc.rs `setting_change_restarts_listed_wallpapers` | core must pass the scaler and the Windows picture position |
| SET-52 | partly | tests/settings_table.rs `every_setting_has_its_upstream_control_and_default`, `choices_store_their_own_value_only`, `switches_store_their_own_value_only` | core must keep the browser profile |
| SET-55 | partly | tests/settings_table.rs `application_theme_offers_system_light_dark` | core must apply it to tray and web wallpapers |
| SET-57 | partly | tests/settings_table.rs `every_setting_has_its_upstream_control_and_default`, `choices_store_their_own_value_only`, `switches_store_their_own_value_only` | core must copy a frame to the Windows wallpaper |
| SET-58 | partly | tests/settings_table.rs `every_setting_has_its_upstream_control_and_default`, `choices_store_their_own_value_only`, `switches_store_their_own_value_only`, `taskbar_theme_needs_a_supported_system` | core must apply the taskbar theme |
| SET-59 | partly | settings_rpc.rs `window_settings_save_and_read_back`; tests/screensaver.rs | core layout selection |
| SET-60 | partly | settings_rpc.rs `window_settings_save_and_read_back`; tests/screensaver.rs | core layout selection |
| SET-61 | partly | tests/settings_table.rs `idle_delay_stores_the_listed_minutes` | core timer. Upstream defect: the list position is stored as the enum value (picking 10 stores 5); Rust stores the minutes shown |
| SET-64 | partly | tests/settings_table.rs `every_setting_has_its_upstream_control_and_default`, `choices_store_their_own_value_only`, `switches_store_their_own_value_only` | core must lock on resume |
| SET-65 | partly | tests/settings_table.rs `every_setting_has_its_upstream_control_and_default`, `choices_store_their_own_value_only`, `switches_store_their_own_value_only`, `volume_sliders_cover_zero_to_one_hundred` | core must use it as the screensaver volume |
| SET-66 | partly | tests/settings_table.rs `every_setting_has_its_upstream_control_and_default`, `choices_store_their_own_value_only`, `switches_store_their_own_value_only` | core must fade before the screensaver |
| SET-71 | proven | main.rs `a_library_click_applies_to_the_remembered_display_or_asks` (two displays: on -> the selected display, off -> asked, off in span -> the primary display, on again; broken once). Real defect fixed: with the setting off and nothing to choose, the selected display was used, upstream uses the primary one | - |
| SET-73 | proven | main.rs `window_follows_the_core` (notice cleared on close) | - |
| SET-75 | partly | tests/settings_rpc.rs `picture_theme_is_added_shown_and_deleted`; main.rs `the_palette_and_the_background_follow_the_settings` (the choice is stored and drawn again when the settings are read again, as at a start) | A real restart of the UI process: choose a theme, close and reopen the UI |
| SET-76 | partly | main.rs `the_palette_and_the_background_follow_the_settings` (default draws no picture, a picture theme and the dynamic theme draw theirs, rendered by the software renderer; broken once) | Mica against acrylic is the system backdrop: look at the window with each value |
| SET-81 | partly | tests/settings_table.rs `every_setting_has_its_upstream_control_and_default`, `choices_store_their_own_value_only`, `switches_store_their_own_value_only` | core must pass the colour-space hint |
| SET-82 | partly | tests/settings_table.rs `every_setting_has_its_upstream_control_and_default`, `choices_store_their_own_value_only`, `switches_store_their_own_value_only` | core must listen on the device |
| SET-83 | partly | tests/settings_table.rs `every_setting_has_its_upstream_control_and_default`, `choices_store_their_own_value_only`, `switches_store_their_own_value_only` | core volume plan |
| SET-84 | partly | tests/settings_table.rs `enabled_state_follows_the_controlling_setting`, `missing_output_display_shows_the_primary_one` | core volume plan |
| SET-85 | partly | tests/settings_table.rs `every_setting_has_its_upstream_control_and_default`, `choices_store_their_own_value_only`, `switches_store_their_own_value_only` | core must restart wallpapers on unlock |
| RPC-21 | open | - | not reviewed yet |
| RPC-22 | open | - | not reviewed yet |
| RUN-02 | open | - | not reviewed yet |
| RUN-03 | open | - | not reviewed yet |
| RUN-04 | open | - | not reviewed yet |
| PROP-02 | partly | tests/property_localization.rs; name tooltip in ui/main.slint | hover not driven by a test |
| PROP-05 | proven | tests/property_messages.rs `each_control_kind_sends_its_message_when_changed` (type 19 for `scalerDropdown`, 14 for `dropdown`; broken once: 19 -> 14), main.rs `the_panel_sends_each_change_as_it_is_made` (the window callback) | - |
| PROP-06 | proven | main.rs `the_customise_panel_shows_each_control_error_and_empty_state` (row kind, text and state), tests/property_messages.rs `each_control_kind_sends_its_message_when_changed`, main.rs `the_panel_sends_each_change_as_it_is_made` | - |
| PROP-07 | proven | main.rs `colour_swatches_and_export_names` (`#RRGGBB`, `#AARRGGBB` ignoring alpha, invalid strings render `#FFC0CB`) | - |
| PROP-08 | partly | main.rs `the_customise_panel_shows_each_control_error_and_empty_state` (text), `the_panel_sends_each_change_as_it_is_made` | Wrapping and scrolling are the Slint TextEdit's: paste a long text into a textbox control and check it wraps |
| PROP-09 | proven | main.rs `the_customise_panel_shows_each_control_error_and_empty_state` (text as heading, value as caption), `the_panel_sends_each_change_as_it_is_made` (each press sends type 16 and the name) | - |
| PROP-10 | proven | main.rs `the_customise_panel_shows_each_control_error_and_empty_state` (value as heading), tests/property_messages.rs `each_control_kind_sends_its_message_when_changed` (a label cannot change, nothing is sent) | - |
| PROP-12 | partly | main.rs `the_customise_panel_shows_each_control_error_and_empty_state` (`Control type 'foo' is not supported.`, no control shown; broken once). Real defect fixed: the text was our own wording | Learn more click not driven (the address is in ui/main.slint): open a file with type `foo` and click Learn more |
| PROP-13 | partly | main.rs `the_customise_panel_shows_each_control_error_and_empty_state` (`{}` shows the empty state) | Learn more click not driven: open `{}` and click the link |
| PROP-14 | proven | tests/property_localization.rs (exact code, base language, none, media default file; PROP-15..17 at the panel) | - |
| PROP-18 | proven | tests/property_messages.rs `the_running_copy_on_another_display_is_the_one_edited` (display 2 runs, display 1 selected: its copy is edited and display-2 gets the message; broken once) | - |
| PROP-19 | proven (model/persistence) | tests/view_models.rs `property_copies_persist_without_touching_source`; tests/property_target.rs `stopped_wallpaper_uses_upstream_index_span_and_duplicate_paths` | - |
| PROP-20 | proven | tests/property_messages.rs `changes_reach_one_display_or_every_instance` (per: that display; span and duplicate: empty display = every instance; broken once) | - |
| PROP-21 | partly | main.rs `the_panel_sends_each_change_as_it_is_made` (three positions in 50 ms are one message with the latest, the release sends the final value and nothing stays pending) | A real pointer drag on a running wallpaper |
| PROP-22 | partly | tests/property_messages.rs `each_control_kind_sends_its_message_when_changed` (every edit), main.rs `the_panel_sends_each_change_as_it_is_made` | Type in a textbox of a running web wallpaper and watch it change per key (the widget signal is Slint's) |
| PROP-23 | proven | tests/view_models.rs `unchanged_properties_do_not_send` | - |
| PROP-24 | partly | main.rs `the_panel_sends_each_change_as_it_is_made` (checkbox, dropdown, scaler, colour through the window callback; colour parsing broken once), tests/property_messages.rs | Change each widget with the pointer on a running wallpaper |
| PROP-25 | proven | tests/property_messages.rs `each_control_kind_sends_its_message_when_changed` (type 16, name, `IsDefault` false, no value, every press), main.rs `the_panel_sends_each_change_as_it_is_made` | - |
| PROP-26 | partly | tests/view_models.rs `property_copies_persist_without_touching_source` | persists immediately on change rather than on dialog close (deliberate fix for upstream bug `docs/PARITY.md:1155`) |
| PROP-27 | proven (model/core) | tests/view_models.rs `property_copies_persist_without_touching_source` (copies original over copy, emits `lively_default_settings_reload` with `IsDefault: true`) | - |
| PROP-28 | open | - | not reviewed yet |
| PROP-29 | partly | src/eyedropper.rs 13 tests (state machine, hook procedures with synthetic events, native preview paint) | button click path, real input and a pixel read from another app not driven |
| PROP-30 | proven | tests/folder_controls.rs `folder_control_lists_filtered_files_and_imports_without_overwriting`, `folder_control_missing_selection_multi_add_and_delete_next_previous` | - |
| PROP-31 | open | - | not reviewed yet |
| PROP-32 | proven | tests/folder_controls.rs `folder_control_missing_selection_multi_add_and_delete_next_previous` | - |
| PROP-33 | proven | tests/property_files.rs `adding_the_same_file_again_numbers_the_copy` (`a (1).png`, `a (2).png`, `a (3).png`, two files at once, filter refusal; broken once), tests/folder_controls.rs | The Add button opens the native picker: pick a file twice by hand |
| PROP-34 | proven | tests/folder_controls.rs `folder_control_missing_selection_multi_add_and_delete_next_previous` | - |
| PROP-35 | proven (worker, window) | tests/property_files.rs `deleting_the_selected_file_selects_next_then_previous_then_nothing`, `deleting_another_file_keeps_the_selection` (an unselected file goes, the selection, stored copy, preview and player message stay; a name outside the list is refused; broken once), main.rs `deleting_a_folder_file_from_the_panel_moves_the_selection` (the window callback with a file name, both cases), tests/folder_controls.rs | Per-file deletion as upstream: the Delete... button of a folder control opens the list of files, each with its own Delete. Manual: open the list and click Delete on an unselected file. No PNG thumbnail cache exists to delete |
| PROP-37 | open | - | not reviewed yet |
| LIB-01 | proven | `both_library_folders_are_read_and_bad_items_are_skipped` | The scanner retains its flat-root fallback for existing fixtures. |
| LIB-06 | proven | `gallery_id_marks_only_the_subscribed_tile` | The existing badge mapping required no production change. |
| LIB-07 | proven | `metadata_translations_follow_the_culture_without_changing_the_file` | The culture-change rescan already exists in apply_bundle. |
| LIB-08 | proven | `library_orders_display_titles_using_linguistic_comparison` | Windows uses system linguistic collation. |
| LIB-09 | proven | `library_search_matches_fields_and_ignores_blank_queries` | None. |
| LIB-12 | partly | `wallpaper_picker_filters_cover_upstream_file_types`; `single_picture_offers_depth_or_normal_import` | Use the real per-type picker with multiple files and drag a browser URL. Browser URL drop remains open. |
| LIB-13 | proven | `add_url_prefills_saved_address_on_each_open`; `added_address_is_saved_and_typed` | None. |
| LIB-14 | open | - | not reviewed yet |
| LIB-15 | partly | window test library_menu_events_and_drops (files) | a dropped web link is not reported by winit on Windows |
| LIB-16 | proven | `dropped_paths_without_an_extension_are_ignored` drives `window_library::dropped`, called by `window_events.rs:86`. Failed with the original extension check on `notes.`. | Native drag untested. With an isolated profile, drag a file named `notes` from a file manager onto Library and check that no import starts. |
| LIB-17 | partly | `single_picture_offers_depth_or_normal_import` | Pick or drag a real PNG into the isolated UI and check both choices, then exercise Create with the native picture picker. |
| LIB-18 | proven | `bulk_publishes_good_zip_and_cleans_up_after_an_extraction_failure` drives the import worker at `window_library.rs:187`. Failed when the extraction error retained the staging folder. `valid_package_is_committed_to_explicit_library_and_can_be_imported_twice` covers unique names. | Native drop and progress rendering untested. With an isolated profile and fake core, import a valid ZIP and check for a new tile without a set request. |
| LIB-19 | proven | `a_zip_without_root_metadata_shows_the_localized_refusal` invokes the `import` action and observes `window_library::finish_import`. Failed when the single-file result retained the bulk filename prefix. | Rust shows the resource text in the window notification. |
| LIB-20 | partly | picture library-bars-* | bar shown for packages over 10 MiB, no percentage inside one package |
| LIB-21 | proven | `library_menu_events_and_drops` invokes `import` and observes `window_library::import_original`. Failed when the unsupported-file notification omitted `.txt`. | Rust uses a notification for the upstream error text. |
| LIB-22 | partly | `still_webp_uses_the_picture_import` drives `window_library::import_one` through `import` and `picture-open`. Failed when WebP bypassed the picture choice. | Animated WebP confirmation and conversion need a packaged WebM encoder. |
| LIB-23 | proven | window test library_menu_events_and_drops, picture launch-options-* | - |
| LIB-24 | partly | tests/library.rs, window_follows_the_core | core supplies source_folder |
| LIB-27 | partly | window_follows_the_core | core stages the item and shows the player window |
| LIB-29 | partly | - | core sends the busy state |
| LIB-30 | proven | window test library_menu_events_and_drops | - |
| LIB-31 | partly | `added_address_is_saved_and_typed` sends `Command::AddUrl` to `worker.rs` and captures the core's create category. Failed when the worker ignored the setting. | Shared URL parsing differs for some legacy paths and repeated query parameters. |
| LIB-32 | partly | `library_menu_events_and_drops` exercises `window_library::start_import` and checks both install folders, the media copy, thumbnail and lack of create/set requests. Failed when media went to `wallpapers`. | Animated WebP conversion is missing. Native multi-file drag untested. |
| LIB-33 | partly | main.rs `importing_many_files_shows_progress_and_can_be_cancelled` (progress by file count), picture library-bars-*, imports::bulk | No percentage inside one package |
| LIB-38 | partly | window_follows_the_core | progress shown |
| LIB-39 | partly | window_follows_the_core | core removes the staged files |
| LIB-40 | partly | code (Reply::Edited) | no UI test of the edit reply |
| LIB-41 | partly | window test library_menu_events_and_drops (actions), ui/library.slint | menu itself is not driven by a test |
| LIB-42 | open | - | not reviewed yet |
| LIB-43 | proven | window test library_menu_events_and_drops | - |
| LIB-44 | open | - | not reviewed yet |
| LIB-45 | open | - | not reviewed yet |
| LIB-46 | partly | tests/library.rs (reveal_target) | opening Explorer is not tested |
| LIB-47 | proven | window test library_menu_events_and_drops, picture details-* | - |
| LIB-48 | partly | `library_menu_events_and_drops` drives `item_action` and `worker.rs` `Command::Delete`. Failed when saved-property cleanup was skipped. | The running player is faked. Hold a file in an item open without delete sharing, confirm deletion against an isolated profile, release the handle before the last retry and confirm both folders disappear. |
| LIB-49 | proven | tests/library.rs | - |
| LIB-50 | open | - | not reviewed yet |
| LIB-51 | open | - | not reviewed yet |
| LIB-52 | open | - | not reviewed yet |
| LIB-53 | open | - | not reviewed yet |
| LIB-54 | partly | tests/settings_rpc.rs `wallpaper_folder_moves_with_the_library`, `wallpaper_folder_can_change_without_moving`, `failed_wallpaper_move_keeps_the_old_folder` | live-window library rescan not driven |
| LIB-55 | proven | src/wallpaper_dir.rs `tests::destination_resolves_parent_and_current_folder` | - |
| LIB-56 | open | - | not reviewed yet |
| GAL-01 | proven | main.rs `gallery_page_without_login_says_coming_soon`; tests/gallery.rs refusal | release build not run |
| GAL-06 | proven | tests/gallery.rs (mock server) | - |
| GAL-09 | proven | tests/gallery.rs (mock server) | - |
| GAL-10 | partly | tests/gallery.rs | error shown inline in red, not as a dialog |
| GAL-11 | proven | tests/gallery.rs (mock server) | - |
| GAL-12 | proven | tests/gallery.rs (mock server) | - |
| GAL-13 | proven | `gallery_window_creates_cache_under_its_profile_identity` | Gallery crate covers the twelve-hour expiry. |
| GAL-14 | partly | tests/gallery.rs; main.rs `gallery_page_follows_the_gallery` | re-applying a selected wallpaper after install is the core's |
| GAL-15 | proven | tests/gallery.rs; main.rs `a_running_gallery_download_holds_a_tile_until_it_is_cancelled` | - |
| GAL-17 | proven | tests/gallery.rs (mock server) | - |
| GAL-18 | proven | tests/gallery.rs (mock server) | - |
| GAL-19 | proven | tests/gallery.rs (mock server) | - |
| GAL-20 | proven | tests/gallery.rs (mock server) | - |
| GAL-21 | partly | window glue: Upload enabled only when signed in with login on | not driven end to end |
| ML-01 | proven | `depth_download_installs_loopback_asset_and_reports_progress` | The release and asset are tested over loopback. The production client requires HTTPS. |
| ML-02 | partly | `depth_download_cancels_stalled_body_and_shows_http_error_with_wiki` | In an isolated profile, go offline, press Download, then open the wiki link from the error. |
| ML-06 | proven | `depth_wallpaper_receives_localized_description_and_core_version` | The template, thumbnail and metadata are checked with a fake estimator. |
| ML-07 | partly | `depth_dialog_previews_before_adding_and_applying`; `depth_dialog_reports_a_missing_runtime_without_publishing` | In an isolated profile, run with compatible ONNX and MiDaS, observe both previews and disabled buttons, and verify the selected display with an isolated core. |
| THEME-01 | partly | tests/settings_table.rs `application_theme_offers_system_light_dark` | manual pick, restart, and selection check |
| THEME-02 | partly | main.rs `the_palette_and_the_background_follow_the_settings` (Light and Dark change the drawn window; broken once) | "System" follows Windows through Slint: switch Windows between light and dark with System chosen |
| THEME-03 | partly | main.rs `the_palette_and_the_background_follow_the_settings` (the palette changes at once, without a restart) | Differs on purpose: the window applies the palette live and does not restart; the core's restart request is not asserted |
| THEME-05 | proven | tests/settings_controls.rs `theme_list_order_and_reselection` | - |
| THEME-06 | proven | tests/settings_controls.rs `theme_list_order_and_reselection` | - |
| THEME-08 | proven | tests/settings_controls.rs `theme_list_order_and_reselection` | - |
| THEME-09 | proven (logic/RPC) | tests/settings_rpc.rs `picture_theme_is_added_shown_and_deleted`; tests/settings_table.rs `theme_background_lists_default_dynamic_then_themes` | manual visual check |
| THEME-10 | proven | tests/settings_rpc.rs `picture_theme_is_added_shown_and_deleted`; tests/settings_controls.rs `only_pictures_become_themes` | - |
| THEME-11 | proven | tests/settings_rpc.rs `picture_theme_is_added_shown_and_deleted`; tests/settings_controls.rs `conditional_cards` | - |
| THEME-12 | partly | tests/settings_controls.rs `buttons_and_links_hand_windows_the_upstream_target` (a user theme opens its own folder, a built-in entry has no row and no target), `conditional_cards` | Opening Explorer is not tested: click Open on a user theme |
| THEME-13 | partly | tests/settings_controls.rs `buttons_and_links_hand_windows_the_upstream_target` (`ms-settings:colors`; broken once) | Launching the Settings page is not tested: click the link |
| THEME-14 | partly | tests/settings_rpc.rs `picture_theme_is_added_shown_and_deleted` (`background` is `None` for Default) | visual check of Mica backdrop |
| THEME-15 | partly | tests/settings_rpc.rs `picture_theme_is_added_shown_and_deleted` (`background` is `Some` for custom picture) | visual readability check |
| THEME-16 | proven (logic/RPC) | tests/settings_rpc.rs `dynamic_theme_follows_the_primary_wallpaper` | - |
| THEME-17 | proven (logic/RPC) | tests/settings_rpc.rs `dynamic_theme_follows_the_primary_wallpaper` | - |
| THEME-18 | proven (logic/RPC) | tests/settings_rpc.rs `dynamic_theme_follows_the_primary_wallpaper` | - |
| THEME-19 | proven | window test library_menu_events_and_drops (Running), window_events::wallpapers_changed | - |
| TASK-02 | proven (logic) | src/settings_environment.rs `tests::taskbar_section_follows_the_upstream_version_comparison` (22000, 22621, 22622, 26100 and the 22621.1342/1343 limit through `taskbar_theme_supported_in`), `tests::the_windows_version_read_includes_the_update_revision` (the value the settings read equals `cmd /C ver`, UBR included; broken once with a zero revision); tests/settings_table.rs `taskbar_theme_needs_a_supported_system`; tests/settings_controls.rs `conditional_cards` | Deliberately follows the documented limit (TASK-01, the core's `lively_shell::taskbar::supported` with the UBR), not .NET's revision of 0, so the setting is offered exactly when the core honours it. Manual check on Windows 11 24H2 |
| TASK-03 | open | - | not reviewed yet |
| L10N-01 | partly | tests/settings_controls.rs `every_text_comes_from_the_language_files`; tests/view_models.rs `all_cultures_load_and_fallback`; `scripts/test_resources.py` (3/3 passed) | core `.resx` catalogues tracked in `lively-core` |
| L10N-02 | proven | tests/settings_controls.rs `language_list_and_translation_link`; tests/settings_table.rs `language_choice_stores_the_code` | - |
| L10N-03 | proven | tests/settings_controls.rs `culture_selection_falls_back_to_english`; tests/view_models.rs `all_cultures_load_and_fallback`, `active_language_uses_english_for_a_missing_key` | - |
| L10N-04 | partly | tests/settings_rpc.rs `language_change_reloads_texts` (`de-DE` reloads title and control labels) | manual live switch in open window |
| L10N-06 | proven | tests/settings_rpc.rs `invalid_saved_language_keeps_the_texts_in_use` (the worker's settings reads: a malformed code keeps the texts in use, the system's language before any was applied; `xx-XX` gives English; broken once by loading the code directly), `invalid_saved_language_does_not_fail_metadata_texts` (`metadata_culture("not a culture")` and a wallpaper created under it), tests/settings_controls.rs `invalid_culture_code_is_ignored_by_setter` | - |
| L10N-07 | proven | tests/settings_controls.rs `wallpaper_type_labels_keep_product_names_untranslated` | - |
| L10N-08 | open | - | not reviewed yet |
| L10N-09 | partly | tests/settings_controls.rs `buttons_and_links_hand_windows_the_upstream_target` (the General page row opens `https://rocksdanister.github.io/lively/translation`), `language_list_and_translation_link` | Opening the browser is not tested: click Learn more |
| UI-01 | open | - | not reviewed yet |
| UI-02 | open | - | not reviewed yet |
| UI-03 | open | - | not reviewed yet |
| UI-04 | open | - | not reviewed yet |
| UI-05 | proven | window test library_menu_events_and_drops, picture library-* | - |
| UI-06 | open | - | not reviewed yet |
| UI-07 | open | - | not reviewed yet |
| UI-08 | open | - | not reviewed yet |
| UI-09 | partly | window test library_menu_events_and_drops | no tooltip and no bounce |
| UI-10 | open | - | not reviewed yet |
| UI-11 | proven | window test library_menu_events_and_drops, picture library-bars-* | - |
| UI-12 | partly | window test library_menu_events_and_drops, picture library-bars-* | button opens the download page instead of installing |
| UI-13 | proven | main.rs `importing_many_files_shows_progress_and_can_be_cancelled` (the bar names each file and its place, Cancel stops after the current file, no half item stays, the next import is accepted; broken once) | - |
| UI-14 | open | - | not reviewed yet |
| UI-15 | open | - | not reviewed yet |
| UI-16 | open | - | not reviewed yet |
| UI-17 | open | - | not reviewed yet |
| UI-18 | proven | window test library_menu_events_and_drops | - |
| UI-19 | open | - | not reviewed yet |
| UI-20 | partly | main.rs command_integration | show-customise-panel shows the control panel page |
| UI-21 | partly | main.rs `starting_without_a_core_is_refused_with_the_upstream_text` (no pipe: refused within the timeout; the upstream text) | The message box and the exit code: start the UI with no core running |
| UI-22 | proven | tests/view_models.rs `start_flags_choose_the_first_page` (`--appUpdate` -> Updates; broken once). Real defect fixed: `--trayWidget` now wins over `--appUpdate` as upstream | - |
| UI-23 | open | - | not reviewed yet |
| UI-24 | open | - | not reviewed yet |
| UI-25 | open | - | not reviewed yet |
| UI-26 | open | - | not reviewed yet |
| UI-27 | open | - | not reviewed yet |
| UI-28 | open | - | not reviewed yet |
| UI-29 | open | - | not reviewed yet |
| UI-30 | partly | main.rs `a_library_click_applies_to_the_remembered_display_or_asks` (the panel's "ask which screen" is the inverse of the setting after each change) | The checkbox's own click sends the inverse in ui/main.slint: toggle it by hand |
| UI-31 | open | - | not reviewed yet |
| UI-32 | open | - | not reviewed yet |
| UI-33 | open | - | not reviewed yet |
| UI-34 | open | - | not reviewed yet |
| UI-35 | open | - | not reviewed yet |
| UI-36 | open | - | not reviewed yet |
| UI-37 | open | - | not reviewed yet |
| UI-38 | open | - | not reviewed yet |
| UI-39 | partly | tests/settings_table.rs `enabled_state_follows_the_controlling_setting`; tests/settings_controls.rs `dependent_controls_are_disabled` | manual visual check on Performance page |
| UI-40 | open | - | not reviewed yet |
| UI-41 | proven | app_rules.rs `valid_process_keys_and_duplicates`, `worker_reads_back_authoritative_rules_and_propagates_failures` | main.rs `window_follows_the_core` |
| UI-42 | partly | apps.rs `apps_are_listed_once_each_by_name`, `a_program_file_gets_its_stem_and_shell_icon` | choose-application-*.png |
| UI-43 | partly | main.rs `window_follows_the_core` (accept path) | the native file dialog is not exercised |
| UI-44 | open | - | not reviewed yet |
| UI-45 | open | - | not reviewed yet |
| UI-46 | open | - | not reviewed yet |
| UI-47 | open | - | not reviewed yet |
| UI-48 | open | - | not reviewed yet |
| UI-49 | proven | app_rules.rs `music_exclusion_list_is_the_upstream_file` | main.rs `window_follows_the_core` |
| UI-50 | open | - | not reviewed yet |
| UI-51 | open | - | not reviewed yet |
| UI-52 | open | - | not reviewed yet |
| UI-53 | open | - | not reviewed yet |
| UI-54 | open | - | not reviewed yet |
| UI-55 | open | - | not reviewed yet |
| UI-56 | open | - | not reviewed yet |
| UI-57 | open | - | not reviewed yet |
| UI-58 | open | - | not reviewed yet |
| UI-59 | open | - | not reviewed yet |
| UI-60 | open | - | not reviewed yet |
| UI-62 | open | - | not reviewed yet |
| UI-63 | open | - | not reviewed yet |
| UI-64 | open | - | not reviewed yet |
| UI-66 | proven | window_follows_the_core, preview.rs limits | - |
| UI-67 | partly | window_follows_the_core | page inside the main window |
| UI-68 | open | - | not reviewed yet |
| PKG-08 | open | - | not reviewed yet |
| PKG-09 | open | - | not reviewed yet |
| PKG-10 | open | - | not reviewed yet |
| TRAY-20 | partly | settings_rpc.rs `debugger_and_log_export` (show_debugger sent); the core already has diagnostic.rs | core must prove one window on a second click |

---

## Installer (`installer/`)

_Consolidated from `installer/PARITY_EVIDENCE.md`._

The original audit inspected the installer source. Packaging and compiler checks
are covered by `python -m unittest -v` from `installer/tests`. The Windows Sandbox
run on 2026-12-20 adds install, upgrade and uninstall evidence for five rows.
See [reviewed parity evidence](PARITY_VERIFIED.md#2026-12-20-windows-sandbox),
[installer size results](../installer/SIZE_REPORT.md), [automated checks](AUTOMATED_CHECKS.md)
(`INST-02`, `INST-12` host-automated; `INST-01`, `INST-03`, `INST-08`, `INST-10`,
`INST-11`, `INST-13`, `PKG-02` VM/Sandbox-automated), and
[manual checks](MANUAL_CHECKS.md) (`INST-06`, `INST-07`, `INST-16`).

| Row | Status | Evidence | Remaining step |
|---|---|---|---|
| INST-01 | partly | `Installer.test_release_matches_upstream`: `PrivilegesRequired`, `PrivilegesRequiredOverridesAllowed`, `DefaultDirName` equal to upstream's | compile, run per user and all users |
| INST-02 | partly | same test, `MinVersion=10.0.18362` | compile, read the version check |
| INST-03 | partly | same test (`AppMutex` in a release build); `test_running_app_names_match_the_core`, `test_pipe_patterns_find_a_running_core` (window class and pipe pattern that detect the Rust core) | run setup with Lively running |
| INST-04 | verified | Sandbox upgrade from upstream 2.2.1.0 used the same Inno Setup AppId | — |
| INST-05 | verified | Per-user 64-bit upgrade removed the previous install and 52 obsolete files and preserved five profile file hashes | Other registry views were outside this run |
| INST-06 | partly | `DisableProgramGroupPage`, `DisableWelcomePage`, images, icon and licence compared with upstream; `Packaging.test_assets` (every referenced file exists) | walk the wizard |
| INST-07 | proven for the list | `Packaging.test_languages` (the 30 language entries equal upstream's) | pick two languages |
| INST-08 | partly | `test_release_matches_upstream` (the `desktopicon` task and both icon rows) | install with and without the task |
| INST-09 | verified | Sandbox clean install and uninstall checked the quoted HKCU `Lively` Run value and its removal | — |
| INST-10 | partly | same test (`postinstall; Check: AutoLaunch`, `/NOAUTOLAUNCH`) | silent install with and without the switch |
| INST-11 | open | a silent Setup waits up to 30 s for the app to exit (`WaitUntilClosed(60)`); upstream relies on Inno's retry. Not exercised | run while the app is quitting |
| INST-12 | partly | `OutputBaseFilename=lively_installer` equal to upstream | build, check the updater finds the asset (`lively-core` updater) |
| INST-13 | open | offline `VC_redist.x64.exe` and the small Evergreen WebView2 bootstrapper are supplied by the release builder; Setup checks per-user/per-machine runtime registration, runs the bootstrapper only when missing, verifies success before uninstalling the previous app; no .NET runtime is needed | clean Windows 10 1903 VM with and without WebView2, including download failure, one wallpaper of each type |
| INST-14 | verified | All 654 installed files matched the manifest, including the app, players, UI, wallpaper bundles and theme bundles | — |
| INST-15 | verified | The Sandbox uninstaller logged the close prompt, accepted it in silent mode, closed the running upgrade and completed | — |
| INST-16 | partly | `test_release_matches_upstream` (`DeleteEverythigMsgBox` in five languages, `DelTree` path, default No) | uninstall interactively and silently |
| PKG-02 | open | the Rust build makes no MSIX and has no package manifest | none until a Store build is planned |
