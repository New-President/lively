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
| SCR-27 | partly | tests/screensaver.rs `the_shown_arrangement_is_the_wallpapers_unless_the_type_is_different`, pictures screenshots-screensaver/control-panel-screensaver-* | arrangement is chosen with buttons, not upstream flyout |
| SCR-28 | proven | tests/screensaver.rs `the_tab_adds_replaces_and_removes_through_a_temp_layout_file`, window test `screensaver_tab_follows_the_core` | - |
| SCR-29 | proven | tests/screensaver.rs `remove_*`, window test `screensaver_tab_follows_the_core` | - |
| SCR-31 | proven | tests/screensaver.rs `a_missing_*`, window test (folder deleted) | - |
| SCR-32 | partly | window test (core change event redraws the tab), pictures control-panel-screensaver-* | still frame of the preview, not animated |
| SCR-33 | partly | ui/main.slint LinkRow opens the Screensaver page | the click is not driven by a test |
| SET-03 | open | - | not reviewed yet |
| SET-04 | open | - | not reviewed yet |
| SET-08 | open | - | not reviewed yet |
| SET-09 | open | - | not reviewed yet |
| SET-20 | open | - | not reviewed yet |
| SET-21 | open | - | not reviewed yet |
| SET-27 | open | - | not reviewed yet |
| SET-28 | open | - | not reviewed yet |
| SET-31 | open | - | not reviewed yet |
| SET-32 | open | - | not reviewed yet |
| SET-33 | open | - | not reviewed yet |
| SET-35 | open | - | not reviewed yet |
| SET-38 | open | - | not reviewed yet |
| SET-39 | open | - | not reviewed yet |
| SET-40 | open | - | not reviewed yet |
| SET-41 | open | - | not reviewed yet |
| SET-42 | open | - | not reviewed yet |
| SET-43 | open | - | not reviewed yet |
| SET-49 | open | - | not reviewed yet |
| SET-50 | open | - | not reviewed yet |
| SET-51 | open | - | not reviewed yet |
| SET-52 | open | - | not reviewed yet |
| SET-55 | open | - | not reviewed yet |
| SET-57 | open | - | not reviewed yet |
| SET-58 | open | - | not reviewed yet |
| SET-59 | open | - | not reviewed yet |
| SET-60 | open | - | not reviewed yet |
| SET-61 | open | - | not reviewed yet |
| SET-64 | open | - | not reviewed yet |
| SET-65 | open | - | not reviewed yet |
| SET-66 | open | - | not reviewed yet |
| SET-71 | open | - | not reviewed yet |
| SET-73 | open | - | not reviewed yet |
| SET-75 | open | - | not reviewed yet |
| SET-76 | open | - | not reviewed yet |
| SET-81 | open | - | not reviewed yet |
| SET-82 | open | - | not reviewed yet |
| SET-83 | open | - | not reviewed yet |
| SET-84 | open | - | not reviewed yet |
| SET-85 | open | - | not reviewed yet |
| RPC-21 | open | - | not reviewed yet |
| RPC-22 | open | - | not reviewed yet |
| RUN-02 | open | - | not reviewed yet |
| RUN-03 | open | - | not reviewed yet |
| RUN-04 | open | - | not reviewed yet |
| PROP-02 | partly | tests/property_localization.rs (help read and translated) | help is always visible under the control, not a tooltip |
| PROP-05 | open | - | not reviewed yet |
| PROP-06 | open | - | not reviewed yet |
| PROP-07 | open | - | not reviewed yet |
| PROP-08 | open | - | not reviewed yet |
| PROP-09 | open | - | not reviewed yet |
| PROP-10 | open | - | not reviewed yet |
| PROP-12 | open | - | not reviewed yet |
| PROP-13 | open | - | not reviewed yet |
| PROP-14 | proven | tests/property_localization.rs (exact code, base language, none, media default file; PROP-15..17 at the panel) | - |
| PROP-18 | open | - | not reviewed yet |
| PROP-19 | open | - | not reviewed yet |
| PROP-20 | open | - | not reviewed yet |
| PROP-21 | open | - | not reviewed yet |
| PROP-22 | open | - | not reviewed yet |
| PROP-23 | open | - | not reviewed yet |
| PROP-24 | open | - | not reviewed yet |
| PROP-25 | open | - | not reviewed yet |
| PROP-26 | open | - | not reviewed yet |
| PROP-27 | open | - | not reviewed yet |
| PROP-28 | open | - | not reviewed yet |
| PROP-29 | open | - | not reviewed yet |
| PROP-31 | open | - | not reviewed yet |
| PROP-32 | open | - | not reviewed yet |
| PROP-33 | open | - | not reviewed yet |
| PROP-34 | open | - | not reviewed yet |
| PROP-35 | open | - | not reviewed yet |
| PROP-37 | open | - | not reviewed yet |
| LIB-01 | proven | tests/library.rs, window test library_menu_events_and_drops | - |
| LIB-06 | proven | tests/library.rs, pictures library-* | - |
| LIB-07 | proven | tests/library.rs | rescan on language change (apply_bundle) |
| LIB-08 | open | - | not reviewed yet |
| LIB-09 | open | - | not reviewed yet |
| LIB-12 | open | - | not reviewed yet |
| LIB-13 | open | - | not reviewed yet |
| LIB-14 | open | - | not reviewed yet |
| LIB-15 | partly | window test library_menu_events_and_drops (files) | a dropped web link is not reported by winit on Windows |
| LIB-16 | proven | window test library_menu_events_and_drops | - |
| LIB-17 | open | - | not reviewed yet |
| LIB-18 | proven | tests/imports.rs, window test library_menu_events_and_drops | - |
| LIB-19 | proven | window test library_menu_events_and_drops | - |
| LIB-20 | partly | picture library-bars-* | bar shown for packages over 10 MiB, no percentage inside one package |
| LIB-21 | proven | window test library_menu_events_and_drops | - |
| LIB-22 | open | - | animated webp is not converted (no converter) |
| LIB-23 | proven | window test library_menu_events_and_drops, picture launch-options-* | - |
| LIB-24 | partly | tests/library.rs, window_follows_the_core | core supplies source_folder |
| LIB-27 | partly | window_follows_the_core | core stages the item and shows the player window |
| LIB-29 | partly | - | core sends the busy state |
| LIB-30 | proven | window test library_menu_events_and_drops | - |
| LIB-31 | open | - | not reviewed yet |
| LIB-32 | partly | window test library_menu_events_and_drops | no webp conversion |
| LIB-33 | partly | picture library-bars-*, imports::bulk | progress by file count |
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
| LIB-48 | proven | tests/library.rs, window test library_menu_events_and_drops | - |
| LIB-49 | proven | tests/library.rs | - |
| LIB-50 | open | - | not reviewed yet |
| LIB-51 | open | - | not reviewed yet |
| LIB-52 | open | - | not reviewed yet |
| LIB-53 | open | - | not reviewed yet |
| LIB-54 | open | - | not reviewed yet |
| LIB-55 | open | - | not reviewed yet |
| LIB-56 | open | - | not reviewed yet |
| GAL-01 | open | - | not reviewed yet |
| GAL-06 | open | - | not reviewed yet |
| GAL-09 | open | - | not reviewed yet |
| GAL-10 | open | - | not reviewed yet |
| GAL-11 | open | - | not reviewed yet |
| GAL-12 | open | - | not reviewed yet |
| GAL-14 | open | - | not reviewed yet |
| GAL-15 | open | - | not reviewed yet |
| GAL-17 | open | - | not reviewed yet |
| GAL-18 | open | - | not reviewed yet |
| GAL-19 | open | - | not reviewed yet |
| GAL-20 | open | - | not reviewed yet |
| GAL-21 | open | - | not reviewed yet |
| ML-01 | open | - | not reviewed yet |
| ML-02 | open | - | not reviewed yet |
| ML-06 | open | - | not reviewed yet |
| ML-07 | open | - | not reviewed yet |
| THEME-01 | open | - | not reviewed yet |
| THEME-02 | open | - | not reviewed yet |
| THEME-03 | open | - | not reviewed yet |
| THEME-05 | open | - | not reviewed yet |
| THEME-06 | open | - | not reviewed yet |
| THEME-08 | open | - | not reviewed yet |
| THEME-09 | open | - | not reviewed yet |
| THEME-10 | open | - | not reviewed yet |
| THEME-11 | open | - | not reviewed yet |
| THEME-12 | open | - | not reviewed yet |
| THEME-13 | open | - | not reviewed yet |
| THEME-14 | open | - | not reviewed yet |
| THEME-15 | open | - | not reviewed yet |
| THEME-16 | open | - | not reviewed yet |
| THEME-17 | open | - | not reviewed yet |
| THEME-18 | open | - | not reviewed yet |
| THEME-19 | proven | window test library_menu_events_and_drops (Running), window_events::wallpapers_changed | - |
| TASK-02 | open | - | not reviewed yet |
| TASK-03 | open | - | not reviewed yet |
| L10N-01 | open | - | not reviewed yet |
| L10N-02 | open | - | not reviewed yet |
| L10N-03 | open | - | not reviewed yet |
| L10N-04 | open | - | not reviewed yet |
| L10N-06 | open | - | not reviewed yet |
| L10N-07 | open | - | not reviewed yet |
| L10N-08 | open | - | not reviewed yet |
| L10N-09 | open | - | not reviewed yet |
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
| UI-13 | partly | picture library-bars-* | cancel not covered by a test |
| UI-14 | open | - | not reviewed yet |
| UI-15 | open | - | not reviewed yet |
| UI-16 | open | - | not reviewed yet |
| UI-17 | open | - | not reviewed yet |
| UI-18 | proven | window test library_menu_events_and_drops | - |
| UI-19 | open | - | not reviewed yet |
| UI-20 | partly | main.rs command_integration | show-customise-panel shows the control panel page |
| UI-21 | partly | code (require_core) | message box not covered by a test |
| UI-22 | open | - | not reviewed yet |
| UI-23 | open | - | not reviewed yet |
| UI-24 | open | - | not reviewed yet |
| UI-25 | open | - | not reviewed yet |
| UI-26 | open | - | not reviewed yet |
| UI-27 | open | - | not reviewed yet |
| UI-28 | open | - | not reviewed yet |
| UI-29 | open | - | not reviewed yet |
| UI-30 | open | - | not reviewed yet |
| UI-31 | open | - | not reviewed yet |
| UI-32 | open | - | not reviewed yet |
| UI-33 | open | - | not reviewed yet |
| UI-34 | open | - | not reviewed yet |
| UI-35 | open | - | not reviewed yet |
| UI-36 | open | - | not reviewed yet |
| UI-37 | open | - | not reviewed yet |
| UI-38 | open | - | not reviewed yet |
| UI-39 | open | - | not reviewed yet |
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
