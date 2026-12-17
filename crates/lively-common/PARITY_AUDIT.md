# Models and common parity audit

Scope: the lively-models/lively-common targets in docs/PARITY.md, reviewed 2026-12-16. Tests contain literal row IDs. These statuses describe the model/utility portion of each row, not end-to-end UI/player/startup signoff. Shared consumer behavior still needs its own integration or manual verification. The root parity document was not edited.

## Tested portions (102)

`FIRST-02`, `FIRST-03`, `FIRST-22`, `FIRST-23`, `FIRST-24`, `FIRST-25`, `FIRST-26`, `TYPE-01`, `TYPE-02`, `TYPE-03`, `TYPE-04`, `PLAY-11`, `APP-03`, `APP-04`, `WEB-02`, `WEB-04`, `WEB-32`, `DISP-03`, `PAUSE-17`, `PAUSE-18`, `PAUSE-19`, `PAUSE-20`, `PAUSE-21`, `APPR-04`, `INP-06`, `INP-07`, `SCR-01`, `SCR-30`, `SET-05`, `SET-06`, `SET-07`, `SET-17`, `SET-18`, `SET-19`, `SET-22`, `SET-25`, `SET-26`, `SET-29`, `SET-30`, `SET-37`, `SET-45`, `SET-48`, `SET-53`, `SET-54`, `SET-56`, `SET-60`, `SET-62`, `SET-63`, `SET-70`, `SET-74`, `IPC-01`, `IPC-02`, `IPC-04`, `IPC-05`, `IPC-06`, `IPC-07`, `IPC-08`, `IPC-09`, `IPC-10`, `IPC-11`, `IPC-12`, `RPC-01`, `JS-03`, `JS-06`, `JS-07`, `JS-08`, `UPD-04`, `UPD-09`, `PROP-01`, `PROP-02`, `PROP-03`, `PROP-04`, `PROP-05`, `PROP-06`, `PROP-08`, `PROP-09`, `PROP-10`, `PROP-11`, `PROP-14`, `PROP-15`, `PROP-16`, `PROP-17`, `PROP-36`, `LIB-02`, `LIB-03`, `LIB-04`, `LIB-05`, `LIB-06`, `LIB-07`, `LIB-10`, `LIB-11`, `LIB-13`, `LIB-31`, `LIB-34`, `LIB-37`, `LIB-50`, `GAL-05`, `ML-01`, `THEME-04`, `THEME-07`, `UI-52`, `PKG-04`

## Open or not exercised here (53)

`START-08`, `START-09`, `START-10`, `START-26`, `START-27`, `START-28`, `FIRST-14`, `FIRST-15`, `FIRST-21`, `FIRST-27`, `MPV-19`, `APP-02`, `APP-05`, `WEB-03`, `WEB-26`, `DESK-02`, `DESK-16`, `DISP-09`, `PAUSE-07`, `PAUSE-08`, `PAUSE-09`, `APPR-01`, `APPR-03`, `INP-01`, `INP-05`, `INP-08`, `SCR-08`, `SCR-28`, `CLI-04`, `CLI-05`, `CLI-09`, `CLI-25`, `SET-41`, `IPC-03`, `JS-01`, `UPD-03`, `PROP-07`, `PROP-12`, `LIB-01`, `LIB-18`, `LIB-22`, `LIB-32`, `LIB-35`, `LIB-36`, `LIB-51`, `LIB-52`, `LIB-54`, `THEME-06`, `THEME-10`, `UI-03`, `UI-42`, `PKG-01`, `PKG-03`

## Per-row evidence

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

## 2026-12-17 update

- Extracted `platform::system::probe_process_or_game_window` (non-blocking PID-scoped `EnumWindows` check used by both `wait_for_process_or_game_window` and `lively-core::native_players::process`), fixing upstream's global `"Engine"` lookup for Godot.
- Added `crates/lively-common/tests/game_windows.rs` covering `APP-03` and `APP-04` (uses `HINSTANCE::default()` and a `WINDOW_TEST_LOCK` mutex to serialize in-process tests).
- Validation (`CARGO_TARGET_DIR=D:\lively-rs\target-lively-common`, `bench/QUIET` absent): `cargo fmt -p lively-common`, `cargo clippy -p lively-common -j 2 --all-targets -- -D warnings` (0 warnings), `cargo test -p lively-common -j 2` (60 passed, 0 failed, 2 ignored: lib 1, compatibility 39/1, coverage 2, game_windows 2, identity 10, network 6/1).
