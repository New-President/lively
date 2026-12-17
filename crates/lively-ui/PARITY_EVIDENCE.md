# Parity evidence for lively-ui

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
