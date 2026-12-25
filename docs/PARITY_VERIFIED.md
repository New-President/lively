# Parity evidence

One line for every row that [PARITY.md](PARITY.md) marks `verified`: the check that proves it
and, where it helps, a remark. PARITY.md says what each row means.

- A Rust test is written as file and function. Paths are below `crates/lively-`, so
  `core/tests/launch.rs` is `crates/lively-core/tests/launch.rs`. Paths that start with
  `installer/` or `scripts/` are below the repository root.
- An asterisk marks an opt-in test. `cargo test` skips it.
  [ARCHITECTURE.md](ARCHITECTURE.md#opt-in-tests) says what these tests need.
- For a script, the name is the check inside it. `scripts/run-sandbox-tests.ps1` starts these
  scripts in Windows Sandbox.
- "None today" means that the row was checked once and nothing in the repository repeats it.
- "Difference" marks behaviour that is not upstream's on purpose. The reasons are in
  [ARCHITECTURE.md](ARCHITECTURE.md#differences-from-upstream).

When a row becomes `verified`, add its line here, sorted by row ID.

| Row | Check | Remark |
|---|---|---|
| APP-01 | `core/tests/app_wallpapers.rs`: `program_wallpaper_cwd_args_delay_styles_pause_and_close`\* | |
| APP-02 | `core/tests/app_wallpapers.rs`: `program_wallpaper_cwd_args_delay_styles_pause_and_close`\* | |
| APP-03 | `core/tests/app_wallpapers.rs`: `godot_engine_and_unity_play_dialog_wallpapers`\* | |
| APP-04 | `core/tests/app_wallpapers.rs`: `godot_engine_and_unity_play_dialog_wallpapers`\* | |
| APP-05 | `core/tests/app_wallpapers.rs`: `program_wallpaper_cwd_args_delay_styles_pause_and_close`\* | |
| APP-06 | `scripts/vm/verify-online.ps1`: `APP-06` | |
| APP-07 | `core/tests/app_wallpapers.rs`: `program_wallpaper_cwd_args_delay_styles_pause_and_close`\* | |
| APPR-01 | `desktop/src/tests.rs`: `app_rule_lookup_is_cached`, `app_rule_last_match` | |
| APPR-02 | `core/src/playback.rs`: `matching_process_rule_pauses_all_displays_in_window_algorithms` | |
| APPR-03 | `core/src/playback.rs`: `ignore_and_kill_rules_never_pause`; `common/tests/compatibility.rs`: `app_rules_json_round_trips_pause_ignore_kill_and_unknown_fields` | |
| APPR-04 | `ui/tests/app_rules.rs`: `a_chosen_executable_becomes_a_pause_rule_by_file_stem` | |
| AUD-01 | `core/tests/playback.rs`: `ipc_handshake_attaches_hwnd_honors_wploaded_and_applies_default_volume`\* | |
| AUD-02 | `desktop/src/tests.rs`: `foreground_desktop_volume`, `audio_display_table` | |
| AUD-03 | `desktop/src/tests.rs`: `audio_display_table` | |
| AUD-04 | `desktop/src/tests.rs`: `audio_selection_applies_in_every_algorithm` | Difference: the setting applies in every pause algorithm. |
| AUD-05 | `core/src/wallpapers.rs`: `duplicate_audio_uses_the_primary_display_before_and_after_volume_changes` | |
| AUD-06 | `scripts/vm/verify-hardware.ps1`: `AUD-06` | |
| AV-01 | `sysinfo/tests/audio.rs`: `wasapi_loopback_captures_tone_from_default_and_chosen_device`\* | |
| AV-02 | `sysinfo/src/audio.rs`: `matches_upstream_output` | Difference: one frame of zeros is sent when the sound stops. |
| AV-03 | `scripts/vm/verify-hardware.ps1`: `AV-03` | |
| AV-04 | `sysinfo/src/audio.rs`: `device_selection_falls_back_to_the_default` | |
| CLI-01 | `cli/tests/client.rs`: `warns_like_upstream_when_the_core_is_not_running` | |
| CLI-02 | `cli/tests/client.rs`: `forwards_the_arguments_unchanged` | |
| CLI-03 | `cli/tests/grammar.rs`: `help_lists_every_verb_and_option` | |
| CLI-04 | `cli/tests/lifecycle.rs`: `decision_table`, `real_mutex_and_pipe_give_nil_then_v1_then_v2`; `cli/tests/client.rs`: `v1_mutex_without_pipe_is_not_treated_as_running_until_pipe_exists` | |
| CLI-05 | `cli/tests/grammar.rs`: `argument_table`, `matches_commandlineparser_2_9_1` | |
| CLI-06 | `core/src/commandline.rs`: `unknown_and_ignored_lines` | |
| CLI-07 | `core/src/commandline.rs`: `unknown_and_ignored_lines` | |
| CLI-08 | `core/tests/launch.rs`: `second_launch_and_ui`\* | |
| CLI-09 | `scripts/sandbox-verify.ps1`: `CLI-09` | |
| CLI-10 | `core/src/commandline.rs`: `application_options` | |
| CLI-11 | `core/src/commandline.rs`: `application_options` | |
| CLI-12 | `core/src/commandline.rs`: `application_options` | |
| CLI-13 | `core/src/commandline.rs`: `startup_verb_passes_true_and_false_to_registration` | |
| CLI-14 | `core/tests/launch.rs`: `second_launch_and_ui`\* | |
| CLI-15 | `core/src/commandline.rs`: `application_options` | |
| CLI-16 | `core/src/commandline.rs`: `layout_changes` | |
| CLI-17 | `core/src/commandline.rs`: `set_wallpaper_targets` | |
| CLI-18 | `core/tests/cli_verbs.rs`: `command_line_verbs`\*, `reload_waits_for_old_player_close`\* | |
| CLI-19 | `core/src/commandline.rs`: `random_choice_avoids_current_and_used`, `random_seek_and_properties` | |
| CLI-20 | `core/src/commandline.rs`: `random_choice_avoids_current_and_used`, `random_seek_and_properties` | |
| CLI-21 | `core/src/commandline.rs`: `random_choice_avoids_current_and_used`, `random_seek_and_properties` | |
| CLI-22 | `core/src/commandline.rs`: `random_seek_and_properties` | |
| CLI-23 | `core/src/commandline.rs`: `set_wallpaper_targets` | |
| CLI-24 | `core/src/commandline.rs`: `set_wallpaper_targets` | |
| CLI-25 | `core/tests/cli_verbs.rs`: `command_line_verbs`\* | |
| CLI-26 | `core/src/commandline.rs`: `close_targets` | |
| CLI-27 | `core/src/commandline.rs`: `close_targets` | |
| CLI-28 | `cli/tests/grammar.rs`: `other_values_follow_command_handler` | |
| CLI-29 | `cli/tests/grammar.rs`: `other_values_follow_command_handler` | |
| CLI-30 | `core/src/commandline.rs`: `random_seek_and_properties` | |
| CLI-31 | `core/src/commandline.rs`: `random_seek_and_properties` | |
| CLI-32 | `core/src/commandline.rs`: `property_values_follow_the_control` | |
| CLI-33 | `core/src/commandline.rs`: `property_values_follow_the_control` | |
| CLI-34 | `core/src/commandline.rs`: `property_values_follow_the_control` | |
| CLI-35 | `core/tests/cli_verbs.rs`: `command_line_verbs`\* | |
| CLI-36 | `core/src/commandline.rs`: `property_values_follow_the_control` | |
| CLI-37 | `core/tests/cli_verbs.rs`: `command_line_verbs`\* | |
| CLI-38 | `core/tests/screensaver.rs`: `show_and_stop`\*, `screensaver_call`\* | |
| CLI-39 | `core/src/commandline.rs`: `screensaver_fade_flag_overrides_setting` | |
| CLI-40 | `core/tests/screensaver.rs`: `preview_in_the_screensaver_dialog`\* | |
| CLI-41 | `core/tests/launch.rs`: `second_launch_and_ui`\* | |
| CLI-42 | `cli/tests/grammar.rs`: `argument_table`; `core/tests/screensaver.rs`: `exclusive_mode`\* | |
| CLI-43 | `core/tests/cli_verbs.rs`: `command_line_verbs`\* | The extension check is case-sensitive, as upstream: `a.JPG` becomes `a.JPG.jpg`. |
| CLI-44 | `core/tests/cli_verbs.rs`: `command_line_verbs`\* | |
| DESK-01 | `scripts/vm/verify-desktop.ps1`: `DESK-01` | |
| DESK-02 | `scripts/vm/verify-win10.ps1`: `DESK-02` | |
| DESK-03 | `desktop/src/tests.rs`: `the_raised_desktop_is_detected_by_the_no_redirection_style` | |
| DESK-04 | `scripts/sandbox-verify.ps1`: `DESK-04` | |
| DESK-05 | `scripts/sandbox-verify.ps1`: `DESK-05` | |
| DESK-07 | `desktop/src/tests.rs`: `classic_and_worker_parent_modes_parent_to_the_worker` | |
| DESK-08 | `core/src/host.rs`: `missing_worker_preserves_layout_for_one_reset_retry` | |
| DESK-09 | `core/src/host.rs`: `desktop_core_stats_reports_real_desktop_layer_initialization_state`; `ui/src/main.rs`: `an_uninitialized_core_shows_the_workerw_error` | |
| DESK-10 | `scripts/sandbox-verify-part2-b.ps1`: `DESK-10` | |
| DESK-11 | `scripts/sandbox-verify.ps1`: `DESK-11`; `core/src/host.rs`: `slow_explorer_restart_restores_parked_layout_on_taskbar_created` | |
| DESK-12 | `scripts/sandbox-verify.ps1`: `DESK-12`; `desktop/src/tests.rs`: `explorer_event_order` | |
| DESK-13 | `core/src/host.rs`: `second_explorer_crash_warns_closes_every_wallpaper_and_resets` | |
| DESK-14 | `core/src/host.rs`: `only_unlock_with_the_setting_requests_an_immediate_reset` | |
| DESK-15 | `scripts/vm/verify-session.ps1`: `DESK-15` | |
| DESK-16 | `desktop/src/tests.rs`: `classic_and_worker_parent_modes_parent_to_the_worker` | |
| DESK-17 | `scripts/sandbox-verify-part2-b.ps1`: `DESK-17` | |
| DESK-18 | `core/src/host.rs`: `exclusive_screensaver_skips_desktop_initialization` | |
| DESK-19 | `core/tests/playback.rs`: `simultaneous_sets_wait_for_the_first_load_before_replacing_it`\* | |
| DESK-20 | `core/src/wallpapers.rs`: `web_wallpaper_reloads_after_it_is_attached` | |
| DESK-21 | `scripts/vm/verify-win10.ps1`: `DESK-21` | |
| DESK-22 | `scripts/vm/verify-win10.ps1`: `DESK-22` | |
| DESK-23 | `scripts/vm/verify-win10.ps1`: `DESK-23` | |
| DESK-24 | `scripts/sandbox-verify-part2-b.ps1`: `DESK-24` | |
| DESK-25 | `desktop/src/tests.rs`: `windows_wallpaper_position_follows_scaler_and_span` | |
| DESK-26 | `scripts/vm/verify-win10.ps1`: `DESK-26` | |
| DESK-27 | `core/src/wallpapers.rs`: `dispose_closes_every_wallpaper_before_refreshing` | |
| DISP-01 | `scripts/vm/verify-desktop.ps1`: `DISP-01` | |
| DISP-02 | `desktop/src/tests.rs`: `stable_display_identity` | |
| DISP-03 | `desktop/src/tests.rs`: `stable_display_identity`; `desktop/src/display.rs`: `skips_detached_and_mirroring_devices` | |
| DISP-04 | `desktop/src/tests.rs`: `stable_display_identity` | |
| DISP-05 | `scripts/vm/verify-desktop.ps1`: `DISP-05` | |
| DISP-06 | `core/tests/native_fixtures.rs`: `span_uses_one_player_and_per_display_keeps_two`\* | |
| DISP-07 | `core/tests/native_fixtures.rs`: `span_uses_one_player_and_per_display_keeps_two`\* | |
| DISP-08 | `core/tests/native_fixtures.rs`: `duplicate_syncs_three_players`\* | |
| DISP-09 | `core/src/commandline.rs`: `saved_layout_follows_the_displays` | |
| DISP-10 | `core/src/commandline.rs`: `saved_layout_follows_the_displays` | |
| DISP-11 | `core/src/playback.rs`: `deferral_gates_the_real_timer`, `deferred_closes_on_every_path` | |
| DISP-12 | `core/tests/rpc.rs`: `services_over_the_pipe`\* | |
| DISP-13 | `core/src/commandline.rs`: `saved_layout_follows_the_displays`; `core/tests/native_fixtures.rs`: `display_disconnect_and_reconnect`\* | |
| DISP-14 | `core/src/commandline.rs`: `duplicate_and_span_follow_the_displays` | |
| DISP-15 | `core/src/wallpapers.rs`: `display_changes_move_and_resize_the_windows` | |
| DISP-16 | `scripts/vm/verify-desktop.ps1`: `DISP-16` | |
| DISP-17 | `core/tests/startup.rs`: `restores_readable_layout_entries_and_waits_for_missing_display`\* | |
| DISP-18 | `core/src/commandline.rs`: `restore_by_arrangement` | |
| DISP-19 | `core/src/commandline.rs`: `restore_by_arrangement` | |
| DISP-20 | `core/tests/rpc.rs`: `every_close_variant_closes_only_what_it_names`\* | |
| DISP-21 | `scripts/sandbox-verify-part2.ps1`: `DISP-21` | |
| FIRST-01 | `core/tests/startup.rs`: `first_run_shows_and_closes_splash_while_installing_bundle`\* | |
| FIRST-02 | `core/src/initializer.rs`: `bundles_are_installed_once`; `ui/tests/offers.rs`: all; `ui/src/main.rs`: `an_offered_wallpaper_is_downloaded_by_its_button_or_a_click` | Difference: nine wallpapers are downloaded when they are asked for. |
| FIRST-03 | `core/src/initializer.rs`: `bundles_are_installed_once` | |
| FIRST-04 | `core/src/initializer.rs`: `default_properties_seed_profile_and_preserve_existing_until_update` | |
| FIRST-05 | `core/src/state.rs`: `version_change_and_language` | |
| FIRST-06 | `core/src/state.rs`: `version_change_and_language` | |
| FIRST-07 | `core/src/initializer.rs`: `migrations_by_previous_version` | |
| FIRST-08 | `core/src/initializer.rs`: `migrations_by_previous_version` | |
| FIRST-09 | `core/src/initializer.rs`: `migrations_by_previous_version` | |
| FIRST-10 | `core/src/initializer.rs`: `migrations_by_previous_version` | |
| FIRST-11 | `core/src/initializer.rs`: `migrations_by_previous_version` | |
| FIRST-12 | `core/src/initializer.rs`: `migrations_by_previous_version` | |
| FIRST-13 | `core/src/initializer.rs`: `migrations_by_previous_version` | |
| FIRST-14 | `core/src/state.rs`: `missing_and_corrupt_data_files` | |
| FIRST-15 | `core/src/state.rs`: `missing_and_corrupt_data_files` | |
| FIRST-16 | `core/src/initializer.rs`: `player_fallbacks` | |
| FIRST-17 | `core/src/initializer.rs`: `player_fallbacks` | |
| FIRST-18 | `core/src/initializer.rs`: `player_fallbacks` | Difference: a saved wmf or winApi player is kept while mpv is missing. |
| FIRST-19 | `core/src/initializer.rs`: `player_fallbacks` | A saved `cef` always becomes `webview2`; there is no CEF engine. |
| FIRST-20 | `core/src/host.rs`: `selected_display_resolution` | |
| FIRST-21 | `core/src/state.rs`: `version_change_and_language` | |
| FIRST-22 | `common/tests/compatibility.rs`: `json_storage_writes_indented_json_with_nulls_and_round_trips_upstream_fixtures` | |
| FIRST-23 | `common/tests/identity.rs`: `upstream_identity_paths_match_all_constants` | The test uses the replacement identity. By default the folder is `Lively Wallpaper Rust`. |
| FIRST-24 | `models/tests/compatibility.rs`: `realistic_golden_files`; `common/tests/compatibility.rs`: `storage_atomic_overwrite_bom_unknown_and_failure` | |
| FIRST-25 | `scripts/sandbox-verify-part2-c.ps1`: `FIRST-25` | |
| FIRST-26 | `common/tests/compatibility.rs`: `lively_info_json_round_trips_relative_absolute_and_url_with_bom_and_edits`; `common/tests/upstream_metadata.rs`: `bundled_upstream_wallpaper_metadata_round_trips`\* | Needs a copy of upstream's bundled wallpapers. |
| FIRST-27 | `core/tests/startup.rs`: `existing_property_copies_are_picked_up`\* | |
| GAL-01 | `ui/src/main.rs`: `gallery_page_without_login_says_coming_soon` | |
| GAL-02 | `gallery/tests/pages.rs`: `upstream_configuration` | Difference: HTTPS, so that tokens are encrypted. On 2026-12-22 the server name no longer existed. |
| GAL-03 | `gallery/tests/client.rs`: `sign_in_through_the_browser_redirect`; `gallery/src/login.rs`: `reads_the_code_from_the_redirect` | |
| GAL-04 | `gallery/tests/client.rs`: `sign_in_through_the_browser_redirect` | |
| GAL-05 | `gallery/src/token_store.rs`: `file_round_trip_is_encrypted`, `interoperates_with_dotnet_protected_data`; `gallery/tests/pages.rs`: `tokens_live_in_tokens_dat_of_the_data_directory` | |
| GAL-06 | `ui/tests/gallery.rs`: `a_stored_session_is_restored_at_start_and_the_avatar_cached`, `a_refused_session_is_skipped_quietly` | |
| GAL-07 | `gallery/tests/client.rs`: `concurrent_401s_refresh_once`, `a_second_401_means_expired` | |
| GAL-08 | `gallery/tests/client.rs`: `logout_clears_tokens_but_not_when_the_server_is_down` | |
| GAL-09 | `ui/tests/gallery.rs`: `signing_in_greets_by_name_and_offers_the_missing_subscriptions` | |
| GAL-10 | `ui/src/main.rs`: `gallery_sign_in_access_denied_shows_error_dialog` | |
| GAL-11 | `ui/tests/gallery.rs`: `signing_in_greets_by_name_and_offers_the_missing_subscriptions` | |
| GAL-12 | `ui/tests/gallery.rs`: `the_collection_loads_newest_first_ten_at_a_time_until_a_page_is_empty` | |
| GAL-13 | `gallery/tests/pages.rs`: `pictures_are_cached_for_twelve_hours`; `ui/src/main.rs`: `gallery_window_creates_cache_under_its_profile_identity` | |
| GAL-14 | `ui/tests/gallery.rs`: `a_download_is_subscribed_unpacked_stamped_and_reported`; `ui/src/main.rs`: `gallery_page_follows_the_gallery` | |
| GAL-15 | `ui/src/main.rs`: `a_running_gallery_download_holds_a_tile_until_it_is_cancelled` | |
| GAL-16 | `gallery/tests/pages.rs`: `an_archive_that_is_not_a_lively_package_is_rejected` | |
| GAL-17 | `ui/tests/gallery.rs`: `subscriptions_come_not_installed_first_with_their_state` | |
| GAL-18 | `ui/tests/gallery.rs`: `deleting_from_the_library_unsubscribes_and_from_the_subscriptions_page_does_not` | |
| GAL-19 | `ui/tests/gallery.rs`: `deleting_the_account_signs_out_and_a_refusal_keeps_the_session` | |
| GAL-20 | `ui/tests/gallery.rs`: `upload_needs_a_session_and_login_and_removes_the_export` | |
| GAL-21 | `ui/src/main.rs`: `help_settings_links_and_share_dialog_controls` | |
| HW-01 | `sysinfo/tests/hardware.rs`: `samples_arrive_about_once_a_second_with_cpu_in_percent` | |
| HW-02 | `sysinfo/tests/hardware.rs`: `active_gpu_load_matches_the_wildcard_query`\* | |
| HW-03 | `sysinfo/tests/hardware.rs`: `memory_matches_windows` | |
| HW-04 | `sysinfo/tests/hardware.rs`: `network_card_carries_the_route_and_reads_pdh_rates`, `active_network_download_matches_byte_rates`\* | Difference: the card with the default route is used. |
| HW-05 | `sysinfo/tests/hardware.rs`: `device_names_match_windows` | |
| INP-01 | `desktop/src/tests.rs`: `input_modes` | |
| INP-02 | `scripts/sandbox-verify-part2-b.ps1`: `INP-02` | |
| INP-03 | `scripts/sandbox-verify-part2-b.ps1`: `INP-03` | |
| INP-04 | `core/src/input.rs`: `background_mouse_movement_follows_the_setting` | |
| INP-05 | `desktop/src/tests.rs`: `only_the_primary_button_is_forwarded` | |
| INP-06 | `scripts/vm/verify-win10.ps1`: `INP-06` | Difference: web pages get the focus without a click. |
| INP-07 | `desktop/src/tests.rs`: `input_negative_mapping` | |
| INP-08 | `common/tests/compatibility.rs`: `device_input_is_allowed_per_wallpaper_type` | |
| INP-09 | `scripts/sandbox-verify-part2-b.ps1`: `INP-09` | |
| INP-10 | `scripts/sandbox-verify.ps1`: `INP-10` | |
| INST-01 | `scripts/sandbox-verify-part2-c.ps1`: `INST-01` | |
| INST-02 | `installer/tests/test_package.py`: `test_compiled_min_version_enforces_10_0_18362` | |
| INST-03 | `scripts/sandbox-verify-part2-c.ps1`: `INST-03` | |
| INST-04 | `installer/tests/test_package.py`: `test_release_matches_upstream`, `test_screensaver_stub_looks_for_the_key_setup_writes` | The tests compare the AppId with upstream's script. The upgrade from 2.2.1.0 was run once in Windows Sandbox; no script repeats it. |
| INST-05 | None today | The upgrade from 2.2.1.0 (per user, 64-bit) was run once in Windows Sandbox. Other registry views were not tried. |
| INST-06 | `scripts/vm/verify-setup.ps1`: `INST-06` | |
| INST-07 | `scripts/vm/verify-setup.ps1`: `INST-07` | |
| INST-08 | `scripts/sandbox-verify.ps1`: `INST-08` | |
| INST-09 | `scripts/sandbox-verify.ps1`: `INST-01/09/14/16` | |
| INST-10 | `scripts/sandbox-verify.ps1`: `INST-10` | |
| INST-11 | `scripts/sandbox-verify-part2-c.ps1`: `INST-11` | |
| INST-12 | `installer/tests/test_package.py`: `test_compiled_output_filename_matches_core_updater`; `core/src/updater.rs`: `compiled_installer_filename_matches_updater_asset` | |
| INST-13 | `scripts/vm/verify-clean-setup.ps1`: `INST-13` | |
| INST-14 | `scripts/sandbox-verify.ps1`: `INST-01/09/14/16` | The check compares the hash of every installed file with the package. |
| INST-15 | None today | Uninstalling while the app runs was checked once in Windows Sandbox. |
| INST-16 | `scripts/vm/verify-setup.ps1`: `INST-16` | |
| IPC-01 | `models/tests/compatibility.rs`: `messages_written_by_upstream_have_no_unknown_fields` | |
| IPC-02 | `models/tests/compatibility.rs`: `every_ipc_message_round_trips_and_keeps_discriminator` | |
| IPC-03 | `models/tests/compatibility.rs`: `an_unknown_message_type_is_unknown_not_an_error`; `player-media/tests/wmf_playback.rs`: `unknown_message_type_is_ignored_and_later_messages_still_act` | |
| IPC-04 | `core/tests/playback.rs`: `ipc_handshake_attaches_hwnd_honors_wploaded_and_applies_default_volume`\* | |
| IPC-05 | `models/tests/compatibility.rs`: `messages_written_by_upstream_have_no_unknown_fields` | |
| IPC-06 | `core/tests/playback.rs`: `ipc_handshake_attaches_hwnd_honors_wploaded_and_applies_default_volume`\* | |
| IPC-07 | `models/tests/compatibility.rs`: `messages_written_by_upstream_have_no_unknown_fields` | |
| IPC-08 | `models/tests/compatibility.rs`: `messages_written_by_upstream_have_no_unknown_fields` | |
| IPC-09 | `models/tests/compatibility.rs`: `messages_written_by_upstream_have_no_unknown_fields` | |
| IPC-10 | `models/tests/compatibility.rs`: `messages_written_by_upstream_have_no_unknown_fields` | |
| IPC-11 | `models/tests/compatibility.rs`: `messages_written_by_upstream_have_no_unknown_fields` | |
| IPC-12 | `models/tests/compatibility.rs`: `messages_written_by_upstream_have_no_unknown_fields` | |
| JS-01 | `player-web/tests/parity.rs`: `saved_properties_load_in_order_and_again_after_reload` | |
| JS-02 | `player-web/tests/parity.rs`: `changes_reach_the_listener_with_upstream_types` | |
| JS-03 | `player-web/tests/parity.rs`: `changes_reach_the_listener_with_upstream_types`; `common/tests/compatibility.rs`: `folder_dropdown_resolves_only_existing_relative_files` | |
| JS-04 | `player-web/tests/parity.rs`: `changes_reach_the_listener_with_upstream_types` | |
| JS-05 | `player-web/tests/parity.rs`: `changes_reach_the_listener_with_upstream_types` | |
| JS-06 | `player-web/tests/parity.rs`: `saved_properties_load_in_order_and_again_after_reload` | |
| JS-07 | `player-web/tests/parity.rs`: `callback_payloads_match_upstream_and_missing_callbacks_are_harmless` | |
| JS-08 | `player-web/tests/parity.rs`: `callback_payloads_match_upstream_and_missing_callbacks_are_harmless` | |
| JS-09 | `player-web/tests/parity.rs`: `callback_payloads_match_upstream_and_missing_callbacks_are_harmless`; `sysinfo/tests/audio.rs`: `loopback_spectrum_reaches_the_wallpaper_at_capture_rate`\* | |
| JS-10 | `player-web/tests/parity.rs`: `paused_pages_get_no_data_and_the_track_returns_on_resume` | |
| JS-11 | `player-web/tests/parity.rs`: `paused_pages_get_no_data_and_the_track_returns_on_resume` | |
| JS-12 | `player-web/tests/parity.rs`: `paused_pages_get_no_data_and_the_track_returns_on_resume`, `resume_reports_that_there_is_no_track` | |
| JS-13 | `player-web/tests/parity.rs`: `callbacks_wait_for_the_first_navigation` | |
| L10N-01 | `ui/scripts/test_resources.py`: `test_every_upstream_translation_is_unchanged`; `ui/tests/settings_controls.rs`: `every_text_comes_from_the_language_files` | |
| L10N-02 | `ui/tests/settings_controls.rs`: `language_list_and_translation_link` | |
| L10N-03 | `ui/tests/settings_controls.rs`: `culture_selection_falls_back_to_english`; `core/src/resources.rs`: `preferred_languages_fallbacks_and_invalid_culture_setter` | |
| L10N-04 | `ui/src/main.rs`: `window_follows_the_core`; `ui/tests/settings_rpc.rs`: `language_change_reloads_texts` | |
| L10N-05 | `scripts/sandbox-verify-part2-d.ps1`: `L10N-05` | |
| L10N-06 | `ui/tests/settings_controls.rs`: `invalid_culture_code_is_ignored_by_setter` | |
| L10N-07 | `ui/tests/settings_controls.rs`: `wallpaper_type_labels_keep_product_names_untranslated` | |
| L10N-08 | `ui/examples/screenshots.rs` (every page drawn in Arabic, Persian and Hebrew, pictures read); `ui/src/window_page_tests.rs`: `a_long_description_fits_its_card` | The pictures have to be looked at again after a change of fonts or layout |
| L10N-09 | `ui/src/main.rs`: `help_settings_links_and_share_dialog_controls` | |
| LIB-01 | `ui/tests/library.rs`: `both_library_folders_are_read_and_bad_items_are_skipped` | |
| LIB-02 | `common/tests/compatibility.rs`: `metadata_errors_say_missing_or_corrupt` | |
| LIB-03 | `common/tests/compatibility.rs`: `lib03_absolute_path_thumbnail_is_taken_by_name_from_the_item_folder` | |
| LIB-04 | `common/tests/compatibility.rs`: `lib04_relative_item_uses_its_own_properties_and_videostream_the_default_media` | |
| LIB-05 | `common/tests/compatibility.rs`: `tile_shows_the_preview_else_the_thumbnail_and_flags_subscriptions` | |
| LIB-06 | `ui/src/main.rs`: `gallery_id_marks_only_the_subscribed_tile` | |
| LIB-07 | `ui/tests/library.rs`: `metadata_translations_follow_the_culture_without_changing_the_file` | |
| LIB-08 | `ui/tests/view_models.rs`: `library_orders_display_titles_using_linguistic_comparison` | |
| LIB-09 | `ui/tests/view_models.rs`: `library_search_matches_fields_and_ignores_blank_queries` | |
| LIB-10 | `common/tests/compatibility.rs`: `all_upstream_file_extensions` | |
| LIB-11 | `common/tests/compatibility.rs`: `all_upstream_file_extensions` | |
| LIB-12 | `ui/src/main.rs`: `library_tile_menu_show_about_export_and_import_flows` | |
| LIB-13 | `ui/src/main.rs`: `add_url_prefills_saved_address_on_each_open` | |
| LIB-14 | `scripts/sandbox-verify-part2-d2.ps1`: `LIB-14` | |
| LIB-15 | `ui/src/main.rs`: `library_menu_events_and_drops` | |
| LIB-16 | `ui/src/main.rs`: `dropped_paths_without_an_extension_are_ignored` | |
| LIB-17 | `ui/src/main.rs`: `single_picture_offers_depth_or_normal_import` | |
| LIB-18 | `common/tests/compatibility.rs`: `lib18_import_good_truncated_corrupt_and_zip_slip_packages`; `ui/tests/imports.rs`: `bulk_publishes_good_zip_and_cleans_up_after_an_extraction_failure` | |
| LIB-19 | `ui/src/main.rs`: `a_zip_without_root_metadata_shows_the_localized_refusal` | |
| LIB-20 | `ui/src/main.rs`: `library_tile_menu_show_about_export_and_import_flows` | |
| LIB-21 | `ui/src/main.rs`: `library_menu_events_and_drops` | |
| LIB-22 | `ui/src/main.rs`: `animated_webp_asks_confirmation_then_converts_to_mp4`, `still_webp_uses_the_picture_import` | Difference: the result is H.264 `.mp4`, not `.webm`. |
| LIB-23 | `ui/src/main.rs`: `library_menu_events_and_drops` | |
| LIB-24 | `ui/tests/library.rs`: `project_tree_lists_two_levels_only_for_folders_with_more_than_one_entry`; `ui/src/main.rs`: `window_follows_the_core` | |
| LIB-25 | `core/src/preview.rs`: `a_packaged_project_is_refused` | |
| LIB-26 | `core/src/preview.rs`: `what_an_item_copies_depends_on_its_kind` | |
| LIB-27 | `core/tests/preview.rs`: `create_accept_cancel_and_edit_are_pending_until_final_publication`\* | |
| LIB-28 | `core/tests/preview.rs`: `cancelling_a_web_preview_removes_the_folder_and_its_property_copies`\* | |
| LIB-29 | `scripts/sandbox-verify-part2-d2.ps1`: `LIB-29` | |
| LIB-30 | `ui/src/main.rs`: `library_tile_menu_show_about_export_and_import_flows` | |
| LIB-31 | `common/tests/compatibility.rs`: `link_parsers_match_upstream_forms_including_legacy_and_repeated_queries`; `ui/tests/settings_rpc.rs`: `added_address_is_saved_and_typed` | |
| LIB-32 | `ui/tests/imports.rs`: `bulk_converts_animated_webp_and_keeps_still_webp_as_picture`; `ui/src/main.rs`: `library_menu_events_and_drops` | Difference: the result is H.264 `.mp4`, not `.webm`. |
| LIB-33 | `ui/tests/imports.rs`: `bulk_with_a_broken_file_cancels_halfway_and_reports_percentages` | |
| LIB-34 | `common/tests/compatibility.rs`: `thumbnails_save_jpeg_with_requested_dimensions`, `media_package_has_a_thumbnail_and_a_copy_of_the_file` | |
| LIB-35 | `core/tests/preview.rs`: `create_accept_cancel_and_edit_are_pending_until_final_publication`\* | |
| LIB-36 | `core/tests/preview.rs`: `accepted_preview_records_sixty_gif_frames`\* | |
| LIB-37 | `core/src/preview.rs`: `accepting_program_copies_the_whole_project`, `create_is_private_until_atomic_accept_and_copies_source` | |
| LIB-38 | `ui/src/main.rs`: `preview_capture_lock_dialogs_and_folder_dropdown_cache` | |
| LIB-39 | `ui/src/main.rs`: `window_follows_the_core` | |
| LIB-40 | `ui/src/main.rs`: `real_core_edit_closes_playing_wallpaper_and_refreshes_tile`\* | |
| LIB-41 | `ui/src/main.rs`: `library_tile_menu_show_about_export_and_import_flows` | |
| LIB-42 | `ui/src/main.rs`: `a_library_click_applies_to_the_remembered_display_or_asks` | |
| LIB-43 | `ui/src/main.rs`: `a_library_click_applies_to_the_remembered_display_or_asks` | |
| LIB-44 | `ui/src/main.rs`: `library_tile_menu_show_about_export_and_import_flows` | |
| LIB-45 | `core/tests/windows.rs`: `wallpaper_preview_window`\* | |
| LIB-46 | `ui/src/main.rs`: `library_tile_menu_show_about_export_and_import_flows` | |
| LIB-47 | `ui/src/main.rs`: `library_tile_menu_show_about_export_and_import_flows` | |
| LIB-48 | `ui/src/main.rs`: `library_menu_events_and_drops`; `ui/tests/library.rs`: `delete_removes_the_item_and_its_properties_but_never_outside_files` | |
| LIB-49 | `ui/tests/library.rs`: `delete_removes_the_item_and_its_properties_but_never_outside_files`; `ui/src/main.rs`: `deleting_an_external_item_preserves_the_original_project` | |
| LIB-50 | `common/tests/compatibility.rs`: `lib50_lib51_lib52_export_and_reimport_preserves_entries_and_metadata` | |
| LIB-51 | `common/tests/compatibility.rs`: `lib50_lib51_lib52_export_and_reimport_preserves_entries_and_metadata` | |
| LIB-52 | `common/tests/compatibility.rs`: `lib50_lib51_lib52_export_and_reimport_preserves_entries_and_metadata` | |
| LIB-53 | `ui/src/main.rs`: `library_tile_menu_show_about_export_and_import_flows` | |
| LIB-54 | `ui/tests/settings_rpc.rs`: `wallpaper_folder_moves_with_the_library`; `ui/src/main.rs`: `changing_the_library_folder_rescans_the_open_window` | |
| LIB-55 | `ui/src/wallpaper_dir.rs`: `destination_resolves_parent_and_current_folder` | |
| LIB-56 | `ui/src/main.rs`: `closing_asks_only_while_the_update_runs`, `window_limits_customise_title_download_close_and_web_restart` | |
| LOOK-01 | `ui/src/window_page_tests.rs`: `the_library_is_filtered_and_ordered` | |
| LOOK-02 | `ui/src/window_page_tests.rs`: `the_search_box_is_one_key_away` | |
| LOOK-03 | `ui/src/window_page_tests.rs`: `the_tiles_follow_the_keyboard` | |
| LOOK-04 | `ui/src/window_page_tests.rs`: `a_tile_shows_its_menu_and_its_displays` | |
| LOOK-05 | `ui/src/window_page_tests.rs`: `the_volume_is_in_the_top_bar` | |
| LOOK-06 | `ui/src/window_page_tests.rs`: `the_settings_are_one_list` | |
| LOOK-07 | `ui/src/window_page_tests.rs`: `the_settings_search_covers_every_page` | |
| LOOK-08 | `ui/src/window_page_tests.rs`: `themes_are_pictures` | |
| LOOK-09 | `ui/src/window_page_tests.rs`: `dialogs_are_sheets_over_the_library` | |
| LOOK-10 | `ui/src/window_page_tests.rs`: `the_control_panel_opens_over_the_library` | |
| LOOK-11 | `ui/src/window_page_tests.rs`: `messages_go_by_themselves` | |
| LOOK-12 | `ui/src/window_page_tests.rs`: `dropped_files_are_expected` | |
| LOOK-13 | `ui/src/window_page_tests.rs`: `an_empty_library_offers_a_start` | |
| LOOK-14 | `ui/src/window_page_tests.rs`: `the_top_bar_fits_the_smallest_window`, `the_settings_fit_the_smallest_window_in_every_language` | |
| LOOK-15 | `ui/src/window_page_tests.rs`: `settings_use_the_whole_width` | |
| LOOK-16 | `ui/src/window_page_tests.rs`: `a_setting_and_its_details_share_a_card` | |
| LVLC-01 | `player-media/tests/native_players.rs`: `libvlc_real_playback_loops_properties_snapshot_reload_pause_and_close`\*, `libvlc_volume_and_mute_reach_the_native_audio_session`\* | |
| LVLC-02 | `player-media/tests/native_players.rs`: `libvlc_property_messages_change_what_is_shown`\* | |
| LVLC-03 | `player-media/tests/native_players.rs`: `libvlc_without_hardware_decoding_leaves_the_filters_off`\* | |
| LVLC-04 | `player-media/tests/native_players.rs`: `libvlc_reload_restarts_from_the_beginning`\* | |
| LVLC-05 | `player-media/tests/native_players.rs`: `libvlc_screenshot_answers_success_or_failure`\* | |
| LVLC-06 | `player-media/tests/native_players.rs`: `libvlc_corrupt_file_reports_failed_load_and_exit_87`\*; `core/tests/playback.rs`: `failures_are_reported_and_cleaned_up`\* | |
| ML-01 | `ui/src/main.rs`: `depth_download_installs_loopback_asset_and_reports_progress`; `ml/tests/model_download.rs`: `missing_model_downloads_latest_asset_with_progress_and_safe_extraction` | |
| ML-02 | `ui/src/main.rs`: `depth_download_cancels_stalled_body_and_shows_http_error_with_wiki` | |
| ML-03 | `ml/tests/wallpaper.rs`: `wallpaper_images_drop_source_exif_metadata`, `large_pictures_are_fitted_into_3840` | |
| ML-04 | `ml/tests/inference.rs`: `midas_depth_matches_upstream`\* | |
| ML-05 | `ml/tests/wallpaper.rs`: `writes_the_files_the_template_expects` | |
| ML-06 | `ml/tests/wallpaper.rs`: `thumbnail_fills_the_frame_with_a_centred_crop`; `ui/src/main.rs`: `depth_wallpaper_receives_localized_description_and_core_version` | |
| ML-07 | `ui/src/main.rs`: `depth_dialog_previews_before_adding_and_applying` | |
| ML-08 | `ml/tests/inference.rs`: `a_corrupt_onnx_model_returns_the_runtime_error_without_a_wallpaper`; `ml/tests/wallpaper.rs`: `a_failure_removes_the_unfinished_folder` | |
| MPV-01 | `player-media/tests/contracts.rs`: `mpv_arguments_match_upstream_and_preserve_preview_gif_color_space_settings` | |
| MPV-02 | `player-media/tests/mpv_player.rs`: `commands_reach_mpv_and_close_quits`, `every_player_has_its_own_pipe` | |
| MPV-03 | `player-media/tests/contracts.rs`: `mpv_arguments_match_upstream_and_preserve_preview_gif_color_space_settings` | |
| MPV-04 | `player-media/tests/contracts.rs`: `mpv_arguments_match_upstream_and_preserve_preview_gif_color_space_settings` | |
| MPV-05 | `player-media/tests/contracts.rs`: `mpv_arguments_match_upstream_and_preserve_preview_gif_color_space_settings` | |
| MPV-06 | `player-media/tests/contracts.rs`: `mpv_arguments_match_upstream_and_preserve_preview_gif_color_space_settings` | |
| MPV-07 | `player-media/tests/contracts.rs`: `mpv_portable_config_resolution_uses_first_existing_directory`, `mpv_config_candidates_are_the_bundled_then_the_app_data_folder` | |
| MPV-08 | `player-media/tests/mpv_player.rs`: `commands_reach_mpv_and_close_quits`; `player-media/tests/contracts.rs`: `mpv_saved_properties_ignore_unknown_controls_and_apply_later_values_in_order` | |
| MPV-09 | `player-media/tests/contracts.rs`: `mpv_commands_keep_protocol_types_and_clear_crop_when_scaler_changes` | |
| MPV-10 | `player-media/tests/contracts.rs`: `mpv_commands_keep_protocol_types_and_clear_crop_when_scaler_changes` | |
| MPV-11 | `player-media/tests/mpv_player.rs`: `commands_reach_mpv_and_close_quits` | |
| MPV-12 | `player-media/tests/contracts.rs`: `mpv_commands_keep_protocol_types_and_clear_crop_when_scaler_changes` | Difference: none and fill also reset `panscan`. |
| MPV-13 | `player-media/tests/mpv_player.rs`: `commands_reach_mpv_and_close_quits` | |
| MPV-14 | `player-media/tests/mpv_player.rs`: `commands_reach_mpv_and_close_quits` | |
| MPV-15 | `player-media/tests/mpv_player.rs`: `commands_reach_mpv_and_close_quits` | |
| MPV-16 | `player-media/tests/mpv_player.rs`: `commands_reach_mpv_and_close_quits`, `a_picture_is_not_seeked` | |
| MPV-17 | `player-media/tests/mpv_player.rs`: `commands_reach_mpv_and_close_quits` | |
| MPV-18 | `player-media/tests/mpv_player.rs`: `screenshot_answers_or_times_out` | |
| MPV-19 | `player-media/tests/mpv_player.rs`: `a_gif_screenshot_comes_from_the_file` | |
| MPV-20 | `player-media/tests/mpv_player.rs`: `start_failures_are_told_apart` | |
| MPV-21 | `core/src/wallpapers.rs`: `mpv_wallpapers_receive_no_forwarded_input` | |
| NP-01 | `scripts/sandbox-verify-gsmtc.ps1`: `NP-01`; again after a pause, `scripts/sandbox-verify-win11.ps1`: `NP-01` | |
| NP-02 | `sysinfo/src/now_playing.rs`: `untitled_and_unchanged_tracks_are_not_reported` | |
| NP-03 | `scripts/sandbox-verify-gsmtc.ps1`: `NP-03` | |
| NP-04 | `sysinfo/src/now_playing.rs`: `windows_10_artwork_with_a_transparent_corner_is_cropped` | |
| PAUSE-01 | `scripts/vm/verify-session.ps1`: `PAUSE-01`; `core/src/playback.rs`: `timer_period_follows_the_settings_and_only_runs_while_needed`, `the_rules_rest_until_something_happens`, `a_reported_window_is_waited_for_until_it_is_in_front`; `desktop/src/events.rs`: `the_first_change_of_a_window_is_told_once`, `the_hooks_cover_the_windows_that_matter` | Difference: the rules are looked at when a window changed, at most once per interval, and every ten seconds without a change. |
| PAUSE-02 | `desktop/src/tests.rs`: `screensaver_and_deferral` | |
| PAUSE-03 | `desktop/src/tests.rs`: `system_rules_table` | |
| PAUSE-04 | `scripts/vm/verify-session.ps1`: `PAUSE-04` | |
| PAUSE-05 | `core/src/playback.rs`: `foreground_lock_app_is_recognized_by_process_name`; `desktop/src/session.rs`: `session_changes_follow_the_notification_reason` | |
| PAUSE-06 | `scripts/vm/verify-remote.ps1`: `PAUSE-06` | |
| PAUSE-07 | `scripts/vm/verify-hardware.ps1`: `PAUSE-07` | |
| PAUSE-08 | `desktop/src/monitor.rs`: `fake_power_status_pauses_as_configured` | |
| PAUSE-09 | `desktop/src/tests.rs`: `gamemode_dispatch`; `desktop/src/monitor.rs`: `grid_settings_and_algorithm_choose_the_coverage_check` | |
| PAUSE-10 | `desktop/src/tests.rs`: `foreground_desktop_volume` | |
| PAUSE-11 | `desktop/src/tests.rs`: `fullscreen_focus_table` | |
| PAUSE-12 | `desktop/src/tests.rs`: `fullscreen_focus_table` | |
| PAUSE-13 | `desktop/src/tests.rs`: `span_and_duplicate_pause_in_all_and_grid` | |
| PAUSE-14 | `desktop/src/tests.rs`: `all_display_pause_follows_the_affected_secondary` | |
| PAUSE-15 | `desktop/src/tests.rs`: `span_and_duplicate_pause_in_all_and_grid`; `core/src/wallpapers.rs`: `duplicate_instances_attach_message_close_and_layout_restore`; `player-media/tests/native_playback.rs`: `a_copy_goes_on_where_the_others_are`, `two_copies_stay_together`\*; `scripts/vm/verify-desktop.ps1`: `PAUSE-15` | |
| PAUSE-16 | `desktop/src/tests.rs`: `span_and_duplicate_pause_in_all_and_grid` | |
| PAUSE-17 | `common/tests/compatibility.rs`: `single_window_coverage_and_exclusion_list` | |
| PAUSE-18 | `desktop/src/tests.rs`: `grid_threshold_boundaries`; `common/tests/coverage.rs`: `grid_matches_brute_force_randomized_and_boundary_cases` | |
| PAUSE-19 | `desktop/src/monitor.rs`: `grid_settings_and_algorithm_choose_the_coverage_check` | |
| PAUSE-20 | `common/tests/compatibility.rs`: `visible_window_filter` | |
| PAUSE-21 | `common/tests/compatibility.rs`: `single_window_coverage_and_exclusion_list` | |
| PAUSE-22 | `desktop/src/tests.rs`: `gamemode_dispatch`; `desktop/src/monitor.rs`: `game_notification_state_requires_exclusive_d3d` | |
| PAUSE-23 | `scripts/sandbox-verify-part2-b.ps1`: `PAUSE-23` | |
| PIC-01 | `scripts/sandbox-verify.ps1`: `PIC-01` | |
| PIC-02 | `scripts/sandbox-verify.ps1`: `PIC-02` | |
| PIC-03 | `scripts/sandbox-verify-part2-d2.ps1`: `PIC-03` | |
| PKG-01 | `common/src/platform/system.rs`: `package_identity_follows_win32_result_codes` | |
| PKG-02 | `scripts/vm/verify-msix.ps1`: `PKG-02` | |
| PKG-03 | `scripts/vm/verify-msix.ps1`: `PKG-03` | |
| PKG-04 | `common/src/platform/system.rs`: `validate_and_resolve_path_handles_packaged_junction_and_missing` | |
| PKG-05 | `scripts/vm/verify-msix.ps1`: `PKG-05` | |
| PKG-06 | `scripts/vm/verify-msix.ps1`: `PKG-06` | |
| PKG-07 | `core/src/runner.rs`: `ui_path_follows_the_package_layout` | |
| PKG-08 | `scripts/vm/verify-msix.ps1`: `PKG-08` | |
| PKG-09 | `ui/src/webview.rs`: `a_packaged_app_does_not_install` | |
| PKG-10 | `ui/src/main.rs`: `updates_store_link_debug_audio_devices_and_app_picker` | |
| PLAY-01 | `core/tests/playback.rs`: `failures_are_reported_and_cleaned_up`\* | |
| PLAY-02 | `core/tests/playback.rs`: `missing_player`\* | |
| PLAY-03 | `core/tests/playback.rs`: `failures_are_reported_and_cleaned_up`\* | |
| PLAY-04 | `scripts/vm/verify-desktop.ps1`: `PLAY-04` | |
| PLAY-05 | `core/tests/playback.rs`: `failures_are_reported_and_cleaned_up`\* | |
| PLAY-06 | `core/tests/playback.rs`: `failures_are_reported_and_cleaned_up`\* | |
| PLAY-07 | `core/tests/playback.rs`: `failures_are_reported_and_cleaned_up`\* | |
| PLAY-08 | `core/tests/screenshot_timeout.rs`: `an_unanswered_screenshot_times_out`; `core/tests/playback.rs`: `native_screenshot_timeout`\* | |
| PLAY-09 | `core/src/wallpapers.rs`: `property_copies_per_display_span_and_duplicate` | |
| PLAY-10 | `core/tests/playback.rs`: `property_copies`\* | |
| PLAY-11 | `common/tests/compatibility.rs`: `play11_media_wallpapers_use_default_mpv_properties_when_own_missing` | |
| PLAY-12 | `core/tests/playback.rs`: `program_arguments`\*, `web_arguments`\* | |
| PLAY-13 | `scripts/vm/verify-signout.ps1`: `PLAY-13` | |
| PLAY-14 | `core/tests/playback.rs`: `player_panics_reach_the_core_log`\* | |
| PROP-01 | `models/tests/compatibility.rs`: `every_control_type_selects_its_control`, `property_order_defaults_and_case`, `a_bundled_file_with_a_comment_is_read`; `models/src/relaxed.rs`: `hand_written_files_are_read_like_newtonsoft_does` | |
| PROP-02 | `ui/src/main.rs`: `the_customise_panel_shows_each_control_error_and_empty_state` | |
| PROP-03 | `models/tests/compatibility.rs`: `property_order_defaults_and_case` | |
| PROP-04 | `models/tests/compatibility.rs`: `realistic_golden_files` | |
| PROP-05 | `ui/tests/property_messages.rs`: `each_control_kind_sends_its_message_when_changed` | |
| PROP-06 | `ui/src/main.rs`: `the_customise_panel_shows_each_control_error_and_empty_state` | |
| PROP-07 | `ui/src/main.rs`: `colour_swatches_and_export_names` | |
| PROP-08 | `ui/src/main.rs`: `the_customise_panel_shows_each_control_error_and_empty_state` | |
| PROP-09 | `ui/src/main.rs`: `the_customise_panel_shows_each_control_error_and_empty_state` | |
| PROP-10 | `ui/src/main.rs`: `the_customise_panel_shows_each_control_error_and_empty_state` | |
| PROP-11 | `models/tests/compatibility.rs`: `realistic_golden_files` | |
| PROP-12 | `ui/src/main.rs`: `the_customise_panel_shows_each_control_error_and_empty_state` | |
| PROP-13 | `ui/src/main.rs`: `the_customise_panel_shows_each_control_error_and_empty_state` | |
| PROP-14 | `ui/tests/property_localization.rs`: `an_exact_code_wins_and_an_unknown_language_changes_nothing`, `texts_use_the_ui_language_with_the_base_language_as_fallback` | |
| PROP-15 | `common/tests/compatibility.rs`: `prop15_text_and_help_are_replaced_only_when_not_blank` | |
| PROP-16 | `common/tests/compatibility.rs`: `prop16_button_caption_is_replaced_only_when_not_blank`, `localization_keeps_user_values_and_property_order` | |
| PROP-17 | `common/tests/compatibility.rs`: `localization_fallback_and_corrupt_files` | |
| PROP-18 | `ui/tests/property_messages.rs`: `the_running_copy_on_another_display_is_the_one_edited` | |
| PROP-19 | `ui/tests/property_target.rs`: `stopped_wallpaper_uses_upstream_index_span_and_duplicate_paths` | |
| PROP-20 | `ui/tests/property_messages.rs`: `changes_reach_one_display_or_every_instance` | |
| PROP-21 | `ui/src/main.rs`: `the_panel_sends_each_change_as_it_is_made` | |
| PROP-22 | `ui/tests/property_messages.rs`: `each_control_kind_sends_its_message_when_changed` | |
| PROP-23 | `ui/tests/view_models.rs`: `unchanged_properties_do_not_send` | |
| PROP-24 | `ui/src/main.rs`: `the_panel_sends_each_change_as_it_is_made`; `ui/tests/property_messages.rs`: `each_control_kind_sends_its_message_when_changed` | |
| PROP-25 | `ui/tests/property_messages.rs`: `each_control_kind_sends_its_message_when_changed` | |
| PROP-26 | `ui/tests/property_files.rs`: `a_changed_value_is_in_the_indented_copy` | Difference: each change is saved at once, not when the panel closes. |
| PROP-27 | `ui/tests/view_models.rs`: `property_copies_persist_without_touching_source` | |
| PROP-28 | `scripts/vm/verify-interface.ps1`: `PROP-28` | |
| PROP-29 | `scripts/vm/verify-interface.ps1`: `PROP-29` | |
| PROP-30 | `ui/tests/folder_controls.rs`: `folder_control_lists_filtered_files_and_imports_without_overwriting` | |
| PROP-31 | `ui/src/main.rs`: `preview_capture_lock_dialogs_and_folder_dropdown_cache` | |
| PROP-32 | `ui/tests/folder_controls.rs`: `folder_control_missing_selection_multi_add_and_delete_next_previous` | |
| PROP-33 | `ui/tests/property_files.rs`: `adding_the_same_file_again_numbers_the_copy` | |
| PROP-34 | `ui/tests/folder_controls.rs`: `folder_control_missing_selection_multi_add_and_delete_next_previous` | |
| PROP-35 | `ui/tests/property_files.rs`: `deleting_the_selected_file_selects_next_then_previous_then_nothing`, `deleting_another_file_keeps_the_selection` | |
| PROP-36 | `common/tests/compatibility.rs`: `shipped_media_controls_match_upstream_defaults` | |
| PROP-37 | `scripts/sandbox-verify-part2-b.ps1`: `PROP-37` | |
| RPC-01 | `ipc/src/pipe.rs`: `default_pipe_name_is_scoped_to_current_user_and_session` | Difference: the app has its own pipe name. |
| RPC-02 | `ipc/src/pipe.rs`: `acl_has_only_current_user_and_election_is_exclusive` | |
| RPC-03 | `core/tests/rpc.rs`: `services_over_the_pipe`\* | |
| RPC-04 | `core/tests/windows.rs`: `diagnostics_window`\* | |
| RPC-05 | `core/tests/screensaver.rs`: `screensaver_call`\*; `ipc/tests/wire_format.rs`: `rpc05_screensaver_request_and_state_wire_format` | |
| RPC-06 | `core/tests/rpc.rs`: `services_over_the_pipe`\* | |
| RPC-07 | `ipc/tests/wire_format.rs`: `rpc07_settings_and_app_rules_all_fields_wire_format`; `core/tests/rpc.rs`: `settings_and_rules_round_trip_upstream_wire_values`\* | |
| RPC-08 | `core/src/host.rs`: `set_settings_applies_all_side_effects_at_once_through_test_seam` | |
| RPC-09 | `core/tests/rpc.rs`: `services_over_the_pipe`\* | |
| RPC-10 | `core/tests/pipes.rs`: `all_services_over_real_pipe_and_clean_shutdown` | |
| RPC-11 | `core/tests/rpc.rs`: `services_over_the_pipe`\* | |
| RPC-12 | `core/tests/rpc.rs`: `services_over_the_pipe`\* | |
| RPC-13 | `core/tests/rpc.rs`: `services_over_the_pipe`\* | |
| RPC-14 | `core/tests/windows.rs`: `wallpaper_preview_centers_on_ui_or_work_area`\* | |
| RPC-15 | `core/tests/rpc.rs`: `services_over_the_pipe`\* | |
| RPC-16 | `core/tests/rpc.rs`: `services_over_the_pipe`\* | |
| RPC-17 | `core/src/plugins.rs`: `error_categories` | |
| RPC-18 | `core/tests/rpc.rs`: `services_over_the_pipe`\* | |
| RPC-19 | `core/tests/web_e2e.rs`: `two_displays_receive_information_property_pause_and_screenshot`\* | |
| RPC-20 | `core/src/host.rs`: `update_rpc_routes_stable_and_beta_with_a_fake_feed`; `ipc/tests/wire_format.rs`: `rpc20_update_messages_and_enums_wire_format` | |
| RPC-21 | `core/tests/rpc.rs`: `change_streams_deliver_and_release_disconnected_subscribers`\* | |
| RPC-22 | `core/tests/preview.rs`: `successful_edit_publishes_title_and_brackets_busy_commands`\*, `create_accept_cancel_and_edit_are_pending_until_final_publication`\* | |
| RUN-01 | `core/tests/launch.rs`: `second_launch_and_ui`\*, `ui_opens_again_right_after_it_was_closed`\* | |
| RUN-02 | `core/tests/launch.rs`: `second_launch_and_ui`\* | |
| RUN-03 | `core/tests/launch.rs`: `ui_window_position_is_remembered`\* | |
| RUN-04 | `core/src/runner.rs`: `lost_window_returns_to_the_primary_display` | |
| RUN-05 | `core/tests/launch.rs`: `second_launch_and_ui`\* | |
| RUN-06 | `scripts/sandbox-verify-part2.ps1`: `RUN-06` | |
| RUN-07 | `scripts/sandbox-verify.ps1`: `RUN-07` | |
| SCR-01 | `models/tests/compatibility.rs`: `wallpaper_and_screensaver_enum_numbers`; `ui/tests/settings_controls.rs`: `idle_delay_choices` | |
| SCR-02 | `core/src/screensaver.rs`: `idle_start_waits_for_the_delay` | |
| SCR-03 | `core/src/screensaver.rs`: `idle_delay_changes_start_and_stop_the_wait` | |
| SCR-04 | `core/src/screensaver.rs`: `idle_start_waits_for_the_delay` | |
| SCR-05 | `scripts/sandbox-verify-gsmtc.ps1`: `SCR-05` | |
| SCR-06 | `core/src/screensaver.rs`: `idle_start_needs_silence_from_other_programs` | |
| SCR-07 | `core/src/screensaver.rs`: `layout_follows_the_screensaver_type` | |
| SCR-08 | `core/src/screensaver.rs`: `layout_follows_the_screensaver_type` | |
| SCR-09 | `scripts/sandbox-verify.ps1`: `SCR-09` | |
| SCR-10 | `core/tests/screensaver.rs`: `per_display_entries_with_a_broken_and_a_missing_one`\* | |
| SCR-11 | `core/tests/screensaver.rs`: `per_display_entries_with_a_broken_and_a_missing_one`\* | |
| SCR-12 | `scripts/vm/verify-win10.ps1`: `SCR-12` | |
| SCR-13 | `scripts/vm/verify-win10.ps1`: `SCR-13` | |
| SCR-14 | `core/tests/screensaver.rs`: `screensaver_windows_cover_each_display_rectangle_exactly`\*; `core/src/screensaver.rs`: `cover_windows_are_topmost_except_in_a_private_profile` | |
| SCR-15 | `core/src/screensaver.rs`: `screensaver_plan_follows_the_arrangement` | |
| SCR-16 | `scripts/vm/verify-desktop.ps1`: `SCR-16` | |
| SCR-17 | `scripts/sandbox-verify-part2-b.ps1`: `SCR-17` | |
| SCR-18 | `scripts/sandbox-verify-part2-b.ps1`: `SCR-18` | |
| SCR-19 | `scripts/sandbox-verify.ps1`: `SCR-19` | |
| SCR-20 | `core/tests/screensaver.rs`: `show_and_stop`\*, `exclusive_mode`\* | |
| SCR-21 | `scripts/vm/verify-session.ps1`: `SCR-21` | |
| SCR-22 | `core/src/screensaver.rs`: `lock_waits_for_the_session_event` | |
| SCR-23 | `core/src/screensaver.rs`: `lock_waits_for_the_session_event` | |
| SCR-24 | `scripts/vm/verify-desktop.ps1`: `SCR-24` | |
| SCR-25 | `core/src/screensaver.rs`: `preview_guard` | |
| SCR-26 | `ui/tests/screensaver.rs`: `adding_needs_the_different_type` | |
| SCR-27 | `ui/tests/screensaver.rs`: `the_shown_arrangement_is_the_wallpapers_unless_the_type_is_different`; `ui/src/main.rs`: `screensaver_tab_follows_the_core` | |
| SCR-28 | `ui/tests/screensaver.rs`: `the_tab_adds_replaces_and_removes_through_a_temp_layout_file` | |
| SCR-29 | `ui/tests/screensaver.rs`: `remove_is_enabled_only_for_a_saved_choice_in_different`, `remove_deletes_one_display_or_the_whole_arrangement` | |
| SCR-30 | `common/tests/compatibility.rs`: `screensaver_layout_json_round_trips_all_arrangements_with_bom_nulls_and_extra` | |
| SCR-31 | `ui/tests/screensaver.rs`: `a_missing_saved_wallpaper_is_left_out_without_an_error_and_not_saved` | |
| SCR-32 | `ui/src/main.rs`: `screensaver_tab_follows_the_core` | |
| SCR-33 | `ui/src/main.rs`: `screensaver_tab_follows_the_core` | |
| SCR2-01 | `screensaver/src/lib.rs`: `only_the_lock_screen_stops_the_stub` | |
| SCR2-02 | `screensaver/src/lib.rs`: `parses_windows_arguments`, `words_match_upstream_and_the_command_line_grammar` | |
| SCR2-03 | `screensaver/src/lib.rs`: `parses_windows_arguments`, `words_match_upstream_and_the_command_line_grammar` | |
| SCR2-04 | `screensaver/src/lib.rs`: `parses_windows_arguments`, `words_match_upstream_and_the_command_line_grammar` | |
| SCR2-05 | `screensaver/src/lib.rs`: `parses_windows_arguments`, `words_match_upstream_and_the_command_line_grammar` | |
| SCR2-06 | `screensaver/tests/standalone.rs`: `needs_no_redistributable_and_ignores_unknown_arguments` | |
| SCR2-07 | `screensaver/src/lib.rs`: `registry_lookup_preserves_precedence` | |
| SCR2-08 | `scripts/vm/verify-msix.ps1`: `SCR2-08` | |
| SCR2-09 | `scripts/vm/verify-clean-setup.ps1`: `SCR2-09` | |
| SET-01 | `core/src/state.rs`: `version_change_and_language` | |
| SET-02 | `core/src/initializer.rs`: `migrations_by_previous_version` | |
| SET-03 | `scripts/sandbox-verify-part2-d.ps1`: `SET-03` | |
| SET-04 | `scripts/sandbox-verify.ps1`: `START-21/SET-04`; `core/src/host.rs`: `set_settings_applies_all_side_effects_at_once_through_test_seam` | |
| SET-05 | `models/tests/unused_settings.rs`: `unused_settings_round_trip_non_default_values`, `unused_settings_match_upstream_names_and_defaults` | |
| SET-06 | `models/tests/unused_settings.rs`: `unused_settings_round_trip_non_default_values`, `unused_settings_match_upstream_names_and_defaults` | |
| SET-07 | `models/tests/unused_settings.rs`: `unused_settings_round_trip_non_default_values`, `unused_settings_match_upstream_names_and_defaults` | |
| SET-08 | `core/src/initializer.rs`: `first_run_plan_follows_first_run_update_and_profile_isolation`; `ui/src/main.rs`: `the_first_close_explains_the_tray_icon_and_ends_the_first_run` | |
| SET-09 | `ui/src/main.rs`: `window_follows_the_core` | |
| SET-10 | `desktop/src/tests.rs`: `fullscreen_focus_table` | |
| SET-11 | `desktop/src/tests.rs`: `fullscreen_focus_table` | |
| SET-12 | `desktop/src/monitor.rs`: `fake_power_status_pauses_as_configured` | |
| SET-13 | `desktop/src/tests.rs`: `system_rules_table` | |
| SET-14 | `desktop/src/monitor.rs`: `fake_power_status_pauses_as_configured` | |
| SET-15 | `desktop/src/tests.rs`: `span_and_duplicate_pause_in_all_and_grid` | |
| SET-16 | `desktop/src/tests.rs`: `gamemode_dispatch`; `desktop/src/monitor.rs`: `grid_settings_and_algorithm_choose_the_coverage_check` | |
| SET-17 | `models/tests/unused_settings.rs`: `unused_settings_round_trip_non_default_values`, `unused_settings_match_upstream_names_and_defaults` | |
| SET-18 | `models/tests/unused_settings.rs`: `unused_settings_round_trip_non_default_values`, `unused_settings_match_upstream_names_and_defaults` | |
| SET-19 | `models/tests/unused_settings.rs`: `unused_settings_round_trip_non_default_values`, `unused_settings_match_upstream_names_and_defaults` | |
| SET-20 | `core/src/wallpapers.rs`: `arrangements_create_and_place_the_expected_surfaces` | |
| SET-21 | `ui/tests/settings_rpc.rs`: `added_address_is_saved_and_typed` | |
| SET-22 | `models/tests/unused_settings.rs`: `unused_settings_round_trip_non_default_values`, `unused_settings_match_upstream_names_and_defaults` | |
| SET-23 | `core/src/playback.rs`: `timer_period_follows_the_settings_and_only_runs_while_needed` | |
| SET-24 | `core/src/native_factory.rs`: `settings_reach_the_player_launches` | |
| SET-25 | `models/tests/unused_settings.rs`: `unused_settings_round_trip_non_default_values`, `unused_settings_match_upstream_names_and_defaults` | |
| SET-26 | `models/tests/unused_settings.rs`: `unused_settings_round_trip_non_default_values`, `unused_settings_match_upstream_names_and_defaults` | |
| SET-27 | `desktop/src/tests.rs`: `input_modes` | |
| SET-28 | `core/src/input.rs`: `background_mouse_movement_follows_the_setting` | |
| SET-29 | `models/tests/unused_settings.rs`: `unused_settings_round_trip_non_default_values`, `unused_settings_match_upstream_names_and_defaults` | |
| SET-30 | `models/tests/unused_settings.rs`: `unused_settings_round_trip_non_default_values`, `unused_settings_match_upstream_names_and_defaults` | |
| SET-31 | `core/src/plugins.rs`: `media_routing_tables` | |
| SET-32 | `core/src/native_factory.rs`: `settings_reach_the_player_launches` | |
| SET-33 | `core/src/plugins.rs`: `media_routing_tables` | |
| SET-34 | `core/src/plugins.rs`: `media_routing_tables` | |
| SET-35 | `core/src/plugins.rs`: `routing_matches_upstream_and_keeps_desktop_picture_tests_isolated` | `cef` is accepted and runs on WebView2. |
| SET-36 | `core/tests/preview.rs`: `accepted_preview_records_sixty_gif_frames`\* | |
| SET-37 | `models/tests/unused_settings.rs`: `unused_settings_round_trip_non_default_values`, `unused_settings_match_upstream_names_and_defaults` | |
| SET-38 | `ui/src/main.rs`: `a_library_click_applies_to_the_remembered_display_or_asks` | |
| SET-39 | `ui/src/main.rs`: `reduced_motion_keeps_library_cards_still` | |
| SET-40 | `core/src/host.rs`: `library_preparation_uses_configured_folder_and_persists_default_fallback` | The default library is below the app's own data folder. |
| SET-41 | `ui/tests/settings_rpc.rs`: `wallpaper_folder_moves_with_the_library`, `wallpaper_folder_can_change_without_moving` | |
| SET-42 | `scripts/sandbox-verify-part2-d.ps1`: `SET-42` | |
| SET-43 | `ui/tests/settings_rpc.rs`: `added_address_is_saved_and_typed` | |
| SET-44 | `core/src/wallpapers.rs`: `videostream_routes_on_the_streams_setting` | |
| SET-45 | `models/tests/unused_settings.rs`: `unused_settings_round_trip_non_default_values`, `unused_settings_match_upstream_names_and_defaults` | |
| SET-46 | `core/tests/web_real.rs`: `type07_web12_set46_url_wallpaper_and_debug_port_on_real_player`\* | |
| SET-47 | `core/src/initializer.rs`: `bundles_are_installed_once` | |
| SET-48 | `models/tests/unused_settings.rs`: `unused_settings_round_trip_non_default_values`, `unused_settings_match_upstream_names_and_defaults` | |
| SET-49 | `core/tests/playback.rs`: `ipc_handshake_attaches_hwnd_honors_wploaded_and_applies_default_volume`\* | |
| SET-50 | `desktop/src/tests.rs`: `foreground_desktop_volume` | |
| SET-51 | `core/src/native_factory.rs`: `settings_reach_the_player_launches` | |
| SET-52 | `core/tests/web_real.rs`: `web20_and_set52_real_player_creates_kept_and_temporary_profiles`\* | |
| SET-53 | `models/tests/unused_settings.rs`: `unused_settings_round_trip_non_default_values`, `unused_settings_match_upstream_names_and_defaults` | |
| SET-54 | `models/tests/unused_settings.rs`: `unused_settings_round_trip_non_default_values`, `unused_settings_match_upstream_names_and_defaults` | |
| SET-55 | `scripts/sandbox-verify-part2-d.ps1`: `SET-55` | |
| SET-56 | `models/tests/unused_settings.rs`: `unused_settings_round_trip_non_default_values`, `unused_settings_match_upstream_names_and_defaults` | |
| SET-57 | `scripts/sandbox-verify-part2-b.ps1`: `SET-57` | |
| SET-58 | `ui/src/main.rs`: `settings_pages_persistence_links_and_taskbar_modes` | |
| SET-59 | `core/src/screensaver.rs`: `layout_follows_the_screensaver_type` | |
| SET-60 | `core/src/screensaver.rs`: `layout_follows_the_screensaver_type` | |
| SET-61 | `ui/tests/settings_table.rs`: `idle_delay_stores_the_listed_minutes` | Difference: the chosen minutes are stored, not the position in the list. |
| SET-62 | `models/tests/unused_settings.rs`: `unused_settings_round_trip_non_default_values`, `unused_settings_match_upstream_names_and_defaults` | |
| SET-63 | `models/tests/unused_settings.rs`: `unused_settings_round_trip_non_default_values`, `unused_settings_match_upstream_names_and_defaults` | |
| SET-64 | `scripts/vm/verify-session.ps1`: `SET-64` | |
| SET-65 | `core/src/screensaver.rs`: `screensaver_plan_follows_the_arrangement` | |
| SET-66 | `core/src/commandline.rs`: `screensaver_fade_flag_overrides_setting` | |
| SET-67 | `core/src/screensaver.rs`: `locking_waits_for_the_grace_period`, `stopping_locks_only_after_the_grace_period` | |
| SET-68 | `core/src/screensaver.rs`: `lock_wait_deadline_follows_saved_timeout` | |
| SET-69 | `core/src/screensaver.rs`: `idle_start_needs_silence_from_other_programs` | |
| SET-70 | `models/tests/unused_settings.rs`: `unused_settings_round_trip_non_default_values`, `unused_settings_match_upstream_names_and_defaults` | |
| SET-71 | `ui/src/main.rs`: `a_library_click_applies_to_the_remembered_display_or_asks` | |
| SET-72 | `core/src/state.rs`: `version_change_and_language` | |
| SET-73 | `ui/src/main.rs`: `window_follows_the_core` | |
| SET-74 | `models/tests/unused_settings.rs`: `unused_settings_round_trip_non_default_values`, `unused_settings_match_upstream_names_and_defaults` | |
| SET-75 | `ui/src/main.rs`: `theme_persistence_menu_actions_and_dynamic_events` | |
| SET-76 | `ui/tests/settings_rpc.rs`: `legacy_acrylic_background_loads_as_the_default_choice` | |
| SET-77 | `core/src/initializer.rs`: `bundles_are_installed_once` | |
| SET-78 | `desktop/src/tests.rs`: `explorer_crash_window_boundaries` | |
| SET-79 | `desktop/src/monitor.rs`: `grid_settings_and_algorithm_choose_the_coverage_check`; `desktop/src/tests.rs`: `grid_threshold_boundaries` | |
| SET-80 | `desktop/src/monitor.rs`: `grid_settings_and_algorithm_choose_the_coverage_check`; `desktop/src/tests.rs`: `grid_threshold_boundaries` | |
| SET-81 | `core/src/native_factory.rs`: `color_space_setting_reaches_generated_mpv_arguments` | |
| SET-82 | `scripts/vm/verify-hardware.ps1`: `SET-82` | |
| SET-83 | `desktop/src/tests.rs`: `audio_display_table`, `audio_selection_applies_in_every_algorithm` | |
| SET-84 | `desktop/src/tests.rs`: `audio_display_table`, `audio_selection_applies_in_every_algorithm` | |
| SET-85 | `core/src/host.rs`: `only_unlock_with_the_setting_requests_an_immediate_reset` | |
| SET-86 | `core/src/host.rs`: `raised_desktop_parenting_controls_worker_recovery`; `desktop/src/tests.rs`: `classic_and_worker_parent_modes_parent_to_the_worker` | |
| START-01 | `core/tests/launch.rs`: `restore_after_a_kill_and_session_end`\* | |
| START-02 | `core/tests/pipes.rs`: `all_services_over_real_pipe_and_clean_shutdown` | |
| START-03 | `core/tests/launch.rs`: `second_launch_and_ui`\* | |
| START-04 | `scripts/sandbox-verify-part2.ps1`: `START-04` | |
| START-05 | `core/tests/launch.rs`: `restore_after_a_kill_and_session_end`\* | |
| START-06 | `core/tests/screensaver.rs`: `exclusive_mode`\* | |
| START-07 | `shell/src/startup.rs`: `exclusive_screensaver_mode_is_never_used_when_packaged` | |
| START-08 | `core/tests/startup.rs`: `start_prepares_folders_and_log`\*; `shell/src/logging.rs`: `rolls_over_by_size_and_keeps_four_files` | |
| START-09 | `core/tests/startup.rs`: `start_prepares_folders_and_log`\* | |
| START-10 | `shell/src/logging.rs`: `a_panic_on_another_thread_is_logged` | |
| START-11 | `scripts/sandbox-verify-part2.ps1`: `START-11` | |
| START-12 | `core/tests/launch.rs`: `restore_after_a_kill_and_session_end`\* | |
| START-13 | `scripts/sandbox-verify-part2-c.ps1`: `START-13` | |
| START-14 | `scripts/vm/verify-signout.ps1`: `START-14` | |
| START-15 | `scripts/sandbox-verify-part2-d2.ps1`: `START-15` | |
| START-16 | `scripts/sandbox-verify-part2.ps1`: `START-16` | |
| START-17 | `core/tests/launch.rs`: `restore_after_a_kill_and_session_end`\* | |
| START-18 | `core/tests/launch.rs`: `first_run_shows_the_ui`\* | |
| START-19 | `shell/src/native/shell.rs`: `the_taskbar_timer_runs_only_while_a_theme_is_active` | |
| START-20 | `core/src/host.rs`: `launch_reapplies_startup_to_a_private_registry_key` | |
| START-21 | `core/src/host.rs`: `startup_run_value_is_lively_rust_and_quoted_for_default_identity`; `scripts/sandbox-verify.ps1`: `START-21/SET-04` | The Run value is `LivelyRust`. With the replacement identity it is `Lively`, as upstream. |
| START-22 | `scripts/sandbox-verify-part2.ps1`: `START-22` | |
| START-23 | `shell/src/startup.rs`: `updates_are_checked_at_30_seconds_then_periodically` | |
| START-24 | `shell/src/tray.rs`: `update_balloon_shows_once_per_run` | |
| START-25 | `scripts/sandbox-verify-part2-b.ps1`: `START-25` | |
| START-26 | `core/tests/startup.rs`: `start_prepares_folders_and_log`\* | |
| START-27 | `core/tests/startup.rs`: `start_prepares_folders_and_log`\* | |
| START-28 | `core/tests/startup.rs`: `start_prepares_folders_and_log`\* | |
| START-29 | `core/tests/startup.rs`: `unusable_library_falls_back_and_is_saved`\* | |
| TASK-01 | `shell/src/taskbar.rs`: `version_gate_is_at_22621_1343` | |
| TASK-02 | `ui/src/settings_environment.rs`: `taskbar_section_follows_the_upstream_version_comparison` | |
| TASK-03 | `ui/src/main.rs`: `settings_pages_persistence_links_and_taskbar_modes` | |
| TASK-04 | `scripts/vm/verify-session.ps1`: `TASK-04` | |
| TASK-05 | `scripts/vm/verify-session.ps1`: `TASK-05` | |
| TASK-06 | `scripts/vm/verify-session.ps1`: `TASK-06` | |
| TASK-07 | `shell/src/taskbar.rs`: `color_keeps_the_previous_accent` | |
| TASK-08 | `scripts/vm/verify-session.ps1`: `TASK-08` | |
| TASK-09 | `scripts/vm/verify-session.ps1`: `TASK-09` | |
| TASK-10 | `shell/src/taskbar.rs`: `average_colour_is_the_mean_of_the_image` | |
| TASK-11 | `scripts/vm/verify-win10.ps1`: `TASK-11` | |
| TASK-12 | `scripts/vm/verify-win10.ps1`: `TASK-12` | |
| TASK-13 | `scripts/vm/verify-session.ps1`: `TASK-13` | |
| TASK-14 | `shell/src/taskbar.rs`: `another_taskbar_tool_disables_the_service`; `shell/src/native/taskbar.rs`: `other_tools_are_detected_by_mutex_and_process` | |
| TASK-15 | `shell/src/taskbar.rs`: `a_failed_apply_stops_the_service` | |
| THEME-01 | `ui/src/main.rs`: `theme_persistence_menu_actions_and_dynamic_events` | |
| THEME-02 | `scripts/vm/verify-interface.ps1`: `THEME-02` | |
| THEME-03 | `scripts/sandbox-verify-part2-d.ps1`: `THEME-03`; `core/src/host.rs`: `theme_change_restarts_the_ui_after_saving_and_unchanged_theme_does_not` | |
| THEME-04 | `common/src/platform/system.rs`: `windows_theme_maps_registry_status_and_value` | |
| THEME-05 | `ui/tests/settings_controls.rs`: `theme_list_order_and_reselection` | |
| THEME-06 | `ui/tests/settings_controls.rs`: `theme_list_order_and_reselection` | |
| THEME-07 | `common/tests/compatibility.rs`: `theme_json_round_trips_picture_and_shader_with_bom_nulls_and_extra` | |
| THEME-08 | `ui/tests/settings_controls.rs`: `theme_list_order_and_reselection` | |
| THEME-09 | `ui/src/main.rs`: `choosing_a_theme_saves_it_and_changes_the_background_at_once` | |
| THEME-10 | `ui/tests/settings_rpc.rs`: `picture_theme_is_added_shown_and_deleted` | |
| THEME-11 | `ui/tests/settings_rpc.rs`: `picture_theme_is_added_shown_and_deleted` | |
| THEME-12 | `ui/src/main.rs`: `theme_persistence_menu_actions_and_dynamic_events` | |
| THEME-13 | `ui/src/main.rs`: `help_settings_links_and_share_dialog_controls` | |
| THEME-14 | `scripts/sandbox-verify-win11.ps1`: `THEME-14` | |
| THEME-15 | `scripts/vm/verify-interface.ps1`: `THEME-15` | |
| THEME-16 | `ui/tests/settings_rpc.rs`: `dynamic_theme_follows_the_primary_wallpaper` | |
| THEME-17 | `ui/tests/settings_rpc.rs`: `dynamic_theme_follows_the_primary_wallpaper` | |
| THEME-18 | `ui/tests/settings_rpc.rs`: `dynamic_theme_follows_the_primary_wallpaper` | |
| THEME-19 | `ui/src/main.rs`: `theme_persistence_menu_actions_and_dynamic_events` | |
| TRAY-01 | `scripts/sandbox-verify-part2-b.ps1`: `TRAY-01` | |
| TRAY-02 | `scripts/sandbox-verify-part2.ps1`: `TRAY-02` | |
| TRAY-03 | `scripts/sandbox-verify-part2-d.ps1`: `TRAY-03` | |
| TRAY-04 | `scripts/sandbox-verify-part2.ps1`: `TRAY-04` | |
| TRAY-05 | `scripts/sandbox-verify-part2.ps1`: `TRAY-05` | |
| TRAY-06 | `scripts/vm/verify-win10.ps1`: `TRAY-06` | |
| TRAY-07 | `core/src/shell.rs`: `tray_pause_toggles_between_always_paused_and_automatic` | |
| TRAY-08 | `scripts/sandbox-verify-part2.ps1`: `TRAY-08` | |
| TRAY-09 | `shell/src/tray.rs`: `per_display_gives_different_wallpapers_and_repeats_the_first` | |
| TRAY-10 | `shell/src/tray.rs`: `span_and_duplicate_set_one_wallpaper_or_nothing` | |
| TRAY-11 | `shell/src/tray.rs`: `random_choice_uses_both_folders_and_skips_broken_ones` | |
| TRAY-12 | `shell/src/tray.rs`: `customise_is_enabled_only_with_a_property_file` | |
| TRAY-13 | `scripts/sandbox-verify-part2-b.ps1`: `TRAY-13` | |
| TRAY-14 | `shell/src/tray.rs`: `packaged_menu_has_no_update_item_or_separator` | |
| TRAY-15 | `shell/src/tray.rs`: `update_status_decides_text_and_enabled_state` | |
| TRAY-16 | `shell/src/tray.rs`: `update_status_decides_text_and_enabled_state` | |
| TRAY-17 | `scripts/sandbox-verify-part2-d2.ps1`: `TRAY-17` | |
| TRAY-18 | `shell/src/tray.rs`: `update_status_decides_text_and_enabled_state`, `labels_are_looked_up_except_the_literal` | |
| TRAY-19 | `shell/src/tray.rs`: `update_status_decides_text_and_enabled_state` | |
| TRAY-20 | `scripts/sandbox-verify-part2.ps1`: `TRAY-20` | |
| TRAY-21 | `scripts/sandbox-verify-part2.ps1`: `TRAY-21` | |
| TRAY-22 | `scripts/vm/verify-desktop.ps1`: `TRAY-22` | |
| TRAY-23 | `scripts/vm/verify-desktop.ps1`: `TRAY-23` | |
| TRAY-24 | `scripts/sandbox-verify-part2-d.ps1`: `TRAY-24` | |
| TRAY-25 | `scripts/sandbox-verify-part2.ps1`: `TRAY-25` | |
| TYPE-01 | `models/tests/compatibility.rs`: `wallpaper_and_screensaver_enum_numbers` | |
| TYPE-02 | `common/tests/compatibility.rs`: `all_upstream_file_extensions` | |
| TYPE-03 | `common/tests/compatibility.rs`: `all_upstream_file_extensions` | |
| TYPE-04 | `common/tests/compatibility.rs`: `all_upstream_file_extensions` | |
| TYPE-05 | `core/tests/web_real.rs`: `type05_local_html_loads_in_real_web_player_and_reports_back`\* | |
| TYPE-06 | `core/tests/web_real.rs`: `type06_and_web23_audio_spectrum_reaches_only_opted_in_wallpapers`\* | |
| TYPE-07 | `core/tests/web_real.rs`: `type07_web12_set46_url_wallpaper_and_debug_port_on_real_player`\* | |
| TYPE-08 | `core/src/wallpapers.rs`: `videostream_routes_on_the_streams_setting` | |
| TYPE-09 | `core/src/plugins.rs`: `media_routing_tables` | |
| TYPE-10 | `core/src/plugins.rs`: `media_routing_tables` | |
| TYPE-11 | `core/src/plugins.rs`: `media_routing_tables` | |
| TYPE-12 | `core/src/plugins.rs`: `media_routing_tables` | |
| TYPE-13 | `core/tests/app_wallpapers.rs`: `program_wallpaper_cwd_args_delay_styles_pause_and_close`\*, `godot_engine_and_unity_play_dialog_wallpapers`\* | |
| TYPE-14 | `core/src/wallpapers.rs`: `program_wallpapers_are_refused_when_packaged` | |
| UI-01 | `ui/src/main.rs`: `window_limits_customise_title_download_close_and_web_restart` | |
| UI-02 | `scripts/sandbox-verify-win11.ps1`: `UI-02` | |
| UI-03 | `ui/src/main.rs`: `ui03_window_bounds_persist_and_restore_through_main_window` | |
| UI-04 | `ui/src/window_page_tests.rs`: `the_settings_are_one_list` | Settings, Updates, Help and About share one list; see ARCHITECTURE.md. |
| UI-05 | `ui/src/events.rs`: `only_an_available_update_badges` | |
| UI-06 | `ui/src/window_page_tests.rs`: `the_settings_are_one_list`, `themes_are_pictures`, `dialogs_are_sheets_over_the_library`, `the_control_panel_opens_over_the_library` | The entries of the overflow menu are in the list of the settings. |
| UI-07 | `ui/src/main.rs`: `navigation_search_about_and_control_panel_flows` | |
| UI-08 | `ui/src/main.rs`: `navigation_search_about_and_control_panel_flows` | |
| UI-09 | `scripts/vm/verify-interface.ps1`: `UI-09` | |
| UI-10 | `scripts/vm/verify-interface.ps1`: `UI-10` | |
| UI-11 | `ui/src/main.rs`: `the_error_bar_and_the_runtime_bar_follow_the_core` | |
| UI-12 | `ui/src/main.rs`: `the_error_bar_and_the_runtime_bar_follow_the_core` | |
| UI-13 | `ui/src/main.rs`: `importing_many_files_shows_progress_and_can_be_cancelled` | |
| UI-14 | `ui/src/main.rs`: `screensaver_tab_follows_the_core` | |
| UI-15 | `ui/src/main.rs`: `the_update_tip_stays_until_the_window_closes` | |
| UI-16 | `ui/src/main.rs`: `the_first_close_explains_the_tray_icon_and_ends_the_first_run` | |
| UI-17 | `ui/src/main.rs`: `closing_asks_only_while_the_update_runs` | Difference: closing during an app update does not ask, because the core downloads it. |
| UI-18 | `ui/src/main.rs`: `library_menu_events_and_drops` | |
| UI-19 | `core/tests/launch.rs`: `closing_ui_leaves_running_wallpapers_alive`\* | |
| UI-20 | `ui/src/main.rs`: `core_lines_drive_the_window_one_by_one` | |
| UI-21 | `ui/tests/start.rs`: `starting_without_a_core_says_so_and_exits` | |
| UI-22 | `ui/tests/view_models.rs`: `start_flags_choose_the_first_page` | |
| UI-23 | `ui/src/main.rs`: `unhandled_ui_panic_writes_to_ui_log_and_is_exported` | |
| UI-24 | `ui/src/main.rs`: `native_dialog_requests_wait_in_order` | |
| UI-25 | `ui/src/main.rs`: `a_library_click_applies_to_the_remembered_display_or_asks` | |
| UI-26 | `ui/src/main.rs`: `window_limits_customise_title_download_close_and_web_restart` | |
| UI-27 | `ui/src/window_page_tests.rs`: `the_control_panel_opens_over_the_library` | |
| UI-28 | `ui/src/main.rs`: `screensaver_tab_follows_the_core` | |
| UI-29 | `ui/src/main.rs`: `navigation_search_about_and_control_panel_flows` | |
| UI-30 | `ui/src/main.rs`: `a_library_click_applies_to_the_remembered_display_or_asks` | |
| UI-31 | `ui/src/main.rs`: `the_selected_display_survives_a_reload` | |
| UI-32 | `scripts/vm/verify-interface.ps1`: `UI-32` | |
| UI-33 | `ui/src/main.rs`: `navigation_search_about_and_control_panel_flows` | |
| UI-34 | `ui/src/main.rs`: `settings_pages_persistence_links_and_taskbar_modes` | |
| UI-35 | `ui/src/main.rs`: `settings_pages_persistence_links_and_taskbar_modes` | |
| UI-36 | `scripts/vm/verify-interface.ps1`: `UI-36` | |
| UI-37 | `ui/tests/settings_controls.rs`: `volume_glyph_follows_the_level` | |
| UI-38 | `ui/tests/settings_rpc.rs`: `audio_display_choice_survives_switching_to_all_displays` | |
| UI-39 | `ui/src/main.rs`: `the_focus_rule_is_disabled_while_fullscreen_is_ignored` | |
| UI-40 | `ui/src/main.rs`: `settings_pages_persistence_links_and_taskbar_modes` | |
| UI-41 | `ui/tests/app_rules.rs`: `valid_process_keys_and_duplicates` | |
| UI-42 | `ui/src/apps.rs`: `apps_are_listed_once_each_by_name` | |
| UI-43 | `ui/src/main.rs`: `updates_store_link_debug_audio_devices_and_app_picker` | |
| UI-44 | `ui/src/main.rs`: `settings_pages_persistence_links_and_taskbar_modes` | |
| UI-45 | `ui/src/main.rs`: `window_limits_customise_title_download_close_and_web_restart` | |
| UI-46 | `ui/tests/settings_rpc.rs`: `missing_player_is_not_saved`; `ui/tests/settings_controls.rs`: `deprecated_video_players_are_not_listed` | The VLC players are offered only while VLC is in `plugins/vlc`. |
| UI-47 | `ui/tests/settings_rpc.rs`: `web_setting_change_requires_and_performs_web_wallpaper_restart` | |
| UI-48 | `ui/src/main.rs`: `updates_store_link_debug_audio_devices_and_app_picker` | |
| UI-49 | `ui/tests/app_rules.rs`: `music_exclusion_list_is_the_upstream_file` | |
| UI-50 | `ui/src/main.rs`: `settings_pages_persistence_links_and_taskbar_modes` | |
| UI-51 | `ui/src/main.rs`: `updates_store_link_debug_audio_devices_and_app_picker` | |
| UI-52 | `ui/tests/settings_rpc.rs`: `debugger_and_log_export` | |
| UI-53 | `ui/src/main.rs`: `release_switch_progress_can_complete_fail_or_be_cancelled`; `ui/src/window_page_tests.rs`: `the_release_channel_is_chosen_from_a_list`; `ui/tests/settings_controls.rs`: `the_release_channel_is_on_the_updates_page_and_hidden_in_store` | |
| UI-54 | `ui/src/main.rs`: `updates_store_link_debug_audio_devices_and_app_picker` | |
| UI-55 | `ui/src/main.rs`: `ui55_updates_page_loads_embedded_changelog_and_routes_links` | |
| UI-56 | `scripts/sandbox-verify-part2-d2.ps1`: `UI-56` | |
| UI-57 | `ui/src/main.rs`: `navigation_search_about_and_control_panel_flows` | |
| UI-58 | `ui/src/main.rs`: `help_settings_links_and_share_dialog_controls` | |
| UI-59 | `scripts/sandbox-verify-part2.ps1`: `UI-59` | |
| UI-60 | `core/tests/windows.rs`: `debug_log_viewer_single_instance_cap_and_live_append`\* | |
| UI-61 | `scripts/vm/verify-desktop.ps1`: `UI-61` | |
| UI-62 | `scripts/vm/verify-interface.ps1`: `UI-62` | |
| UI-63 | `core/tests/windows.rs`: `wallpaper_preview_locks_close_while_loading_and_formats_title_on_resize`\* | |
| UI-64 | `core/tests/windows.rs`: `wallpaper_preview_locks_close_while_loading_and_formats_title_on_resize`\* | |
| UI-65 | `core/tests/windows.rs`: `wallpaper_preview_window`\* | |
| UI-66 | `ui/src/main.rs`: `window_follows_the_core` | |
| UI-67 | `ui/src/main.rs`: `ui67_import_preview_centers_topmost_and_taskbar_progress_clears` | |
| UI-68 | `ui/src/main.rs`: `preview_capture_lock_dialogs_and_folder_dropdown_cache`, `window_follows_the_core` | |
| UPD-01 | `core/src/updater.rs`: `disabled_builds_never_check` | |
| UPD-02 | `core/src/shell.rs`: `update_schedule_repeats_after_30_minutes_on_error_and_12_hours_on_success` | |
| UPD-03 | `core/src/updater.rs`: `local_http_release_download_and_install`, `never_install_upstream` | Difference: only the repositories compiled into the build are used, never upstream's. |
| UPD-04 | `core/src/updater.rs`: `tag_comparison_and_asset_fallback` | |
| UPD-05 | `core/src/updater.rs`: `tag_comparison_and_asset_fallback` | |
| UPD-06 | `core/src/updater.rs`: `installer_is_started_silently` | |
| UPD-07 | `core/src/updater.rs`: `missing_or_unstartable_installer_is_reported_without_quitting` | |
| UPD-08 | `core/src/updater.rs`: `channel_switch_decision_and_download` | |
| UPD-09 | `common/tests/network.rs`: `aborted_and_truncated_downloads_leave_no_partial_file` | |
| VLC-01 | `player-media/tests/contracts.rs`: `external_vlc_arguments_match_upstream` | |
| VLC-02 | `player-media/tests/contracts.rs`: `external_vlc_arguments_match_upstream` | |
| VLC-03 | `core/src/native_players.rs`: `external_vlc_controls_are_no_ops_or_unsupported_without_error` | |
| WDOG-01 | `core/tests/watchdog_crash.rs`: `watchdog_starts_lazily_with_core_pid_and_tracks_player_lifecycle`\* | Difference: only for programs of others. Lively's own players clean up themselves. |
| WDOG-02 | `core/tests/watchdog_crash.rs`: `watchdog_starts_lazily_with_core_pid_and_tracks_player_lifecycle`\* | |
| WDOG-03 | `watchdog/tests/lifecycle.rs`: `command_protocol_handles_bad_lines_and_case`, `stdin_applies_add_remove_clear_and_stops_reading_at_eof` | |
| WDOG-04 | `watchdog/tests/lifecycle.rs`: `parent_exit_kills_only_retained_children_and_refreshes_once`; `core/tests/watchdog_crash.rs`: `helper_survives_parent_job_lifetime_and_cleans_tracked_fixture`\*, `our_own_players_end_after_the_core_died`\*; `common/src/platform/orphan.rs`: `a_player_that_hangs_ends_after_the_core` | |
| WDOG-05 | `watchdog/tests/lifecycle.rs`: `automatic_ui_cleanup_is_scoped_to_original_parent_and_install` | Difference: only UI processes of the same core or installation are ended. |
| WDOG-06 | `scripts/sandbox-verify-part2-b.ps1`: `WDOG-06`; `vm/verify-desktop.ps1`: `WDOG-06`; `watchdog/tests/lifecycle.rs`: `parent_exit_kills_only_retained_children_and_refreshes_once` | |
| WEB-01 | `player-web/tests/parity.rs`: `entry_files_with_reserved_characters_load` | |
| WEB-02 | `common/tests/compatibility.rs`: `stable_host_name_has_fixed_upstream_hash`; `player-web/tests/webview.rs`: `virtual_origin_storage_survives_restart` | |
| WEB-03 | `scripts/vm/verify-online.ps1`: `WEB-03` | |
| WEB-04 | `scripts/vm/verify-online.ps1`: `WEB-04` | |
| WEB-05 | `player-web/tests/parity.rs`: `pause_stops_frames_and_media` | |
| WEB-06 | `scripts/vm/verify-online.ps1`: `WEB-06` | |
| WEB-07 | `player-web/tests/parity.rs`: `window_is_a_hidden_tool_window_until_placed` | |
| WEB-08 | `player-web/tests/parity.rs`: `background_before_load_follows_the_theme` | |
| WEB-09 | `player-web/tests/parity.rs`: `colour_scheme_and_scale_reach_the_page` | |
| WEB-10 | `player-web/tests/parity.rs`: `volume_mutes_and_browser_ui_is_disabled` | |
| WEB-11 | `player-web/tests/parity.rs`: `volume_mutes_and_browser_ui_is_disabled`, `numeric_debug_port_enables_browser_ui_and_requests_devtools` | |
| WEB-12 | `core/tests/web_real.rs`: `type07_web12_set46_url_wallpaper_and_debug_port_on_real_player`\* | |
| WEB-13 | `scripts/sandbox-verify-part2-c.ps1`: `WEB-13` | |
| WEB-14 | `player-web/tests/parity.rs`: `downloads_are_cancelled` | |
| WEB-15 | `player-web/tests/parity.rs`: `a_dead_render_process_is_reported` | |
| WEB-16 | `player-web/tests/parity.rs`: `pause_stops_frames_and_media` | |
| WEB-17 | `scripts/vm/verify-online.ps1`: `WEB-17` | |
| WEB-18 | `player-web/tests/parity.rs`: `pause_before_load_is_not_lost` | |
| WEB-19 | `player-web/tests/parity.rs`: `online_pages_load_and_failures_show_the_error_page` | |
| WEB-20 | `core/tests/web_real.rs`: `web20_and_set52_real_player_creates_kept_and_temporary_profiles`\* | Uses the test switch `--persistent-web-profile`. |
| WEB-21 | `scripts/vm/verify-desktop.ps1`: `WEB-21` | |
| WEB-22 | `core/tests/web_create.rs`: `metadata_opt_ins_reach_the_player_one_by_one`\*; `player-web/tests/parity.rs`: `each_wallpaper_only_receives_subscribed_callbacks` | |
| WEB-23 | `core/tests/web_real.rs`: `type06_and_web23_audio_spectrum_reaches_only_opted_in_wallpapers`\* | |
| WEB-24 | `player-web/tests/parity.rs`: `prefixed_command_line_options_reach_the_player` | |
| WEB-25 | `scripts/sandbox-verify-part2-b.ps1`: `WEB-25` | |
| WEB-26 | `scripts/vm/verify-msix.ps1`: `WEB-26` | |
| WEB-27 | `player-web/tests/parity.rs`: `closing_input_leaves_no_process` | |
| WEB-28 | `player-web/tests/parity.rs`: `screenshots_decode_in_every_format` | |
| WEB-29 | `player-web/tests/parity.rs`: `reload_fetches_cached_resources_again` | |
| WEB-30 | `core/tests/web_create.rs`: `host_gets_the_browser_log_and_a_saved_cef_choice_is_webview2`\* | `cef` is accepted and runs on WebView2. |
| WEB-31 | `core/tests/web_real.rs`: `web31_popup_opens_in_same_view_under_cef_setting`\* | |
| WEB-32 | `core/tests/web_real.rs`: `web32_real_player_writes_browser_log_and_log_export_includes_it`\* | |
| WMF-01 | `player-media/tests/wmf_playback.rs`: `video_first_frame_two_loops_pause_resume_volume_malformed_ipc_and_clean_shutdown` | |
| WMF-02 | `player-media/tests/wmf_playback.rs`: `video_first_frame_two_loops_pause_resume_volume_malformed_ipc_and_clean_shutdown`; `player-media/src/wmf/video.rs`: `volume_and_zero_volume_mute_reach_native_player_state` | |
| WMF-03 | `scripts/sandbox-verify.ps1`: `DESK-01/WMF-03` | |
| WMF-04 | `scripts/sandbox-verify.ps1`: `WMF-04` | |
