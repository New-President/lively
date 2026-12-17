# Parity evidence 2 (CLI, GAL, ML, TASK, TRAY, START, THEME)

Status 2026-12-17: work stopped early to protect an account limit. CLI and GAL
are written and tested; ML, shell (TASK/TRAY/START) and THEME are not started.
`proven` = the complete row; `partly` = part shown, the rest listed; `open` = not shown.
Tests are named by file: `cli:lifecycle`, `cli:client`, `gal:pages` (crates/lively-gallery/tests/pages.rs),
`gal:token_store` (unit tests inside the crate).

## CLI

| Row | Verdict | Tests | Missing or different |
|---|---|---|---|
| CLI-04 | proven | cli:lifecycle `decision_table`, `the_pipe_is_only_looked_at_when_the_mutex_exists`, `real_mutex_and_pipe_give_nil_then_v1_then_v2` | New `lively_cli::lifecycle` (`classify`, `mutex_exists`, `pipe_exists`, `running_app_ver`). The Rust core does not create the upstream mutex yet; whoever starts the core must create it, or pass its own mutex name to `running_app_ver`. |
| CLI-08 | partly | cli:client `show_app_is_parsed_and_forwarded` | Core must act on `AppOptions::show_app` (`Some(true)` shows the UI, `Some(false)` closes it) and have a test that records the UI command. |

## GAL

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

## Not done yet

- ML-01, ML-03, ML-04, ML-06, ML-07, ML-08 (lively-ml): not started.
- TASK, TRAY, START, THEME: no row targets lively-shell as a todo row. The shell crate still needs
  a check that it offers what the core calls (menu model order TRAY-04, accent state TASK-04..09,
  Run-key value START-21, log file name START-08).
- Not yet run after the last edit: `cargo test` for lively-cli (passed earlier), and fmt, clippy,
  and tests for lively-ml and lively-shell.
