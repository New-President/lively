# Reviewed parity evidence

Reviewed on 2026-12-16 against the upstream source, Rust implementation, meaningful
test assertions and component validation output. Only these complete acceptance
rows have been marked `verified` in `PARITY.md`; this is not full product parity.
The tests below were run by the owning coding agents. Parent review inspected the
test bodies and upstream counterparts; it did not rerun Cargo during the benchmark
build hold. Relevant exact output tails are in the component reports.

| Row | Evidence |
|---|---|
| FIRST-24 | Models `realistic_golden_files` and `bom_case_missing_unknown_and_enum_values`; common `storage_atomic_overwrite_bom_unknown_and_failure`. Settings values, BOM/case behavior and unknown fields survive serialization and actual atomic disk save. Common `PORT_REPORT.md` records the passing suites. |
| TYPE-01 | Models `wallpaper_and_screensaver_enum_numbers` enumerates all twelve named wallpaper variants and checks serialized numbers. Parent compared Rust's named numeric definition with upstream `WallpaperType.cs`. This does not sign off individual player implementations. |
| IPC-02 | Models `every_ipc_message_round_trips_and_keeps_discriminator` covers tags 0 through 19 and retained extras. Parent also compared all named numeric constants and decode dispatch with upstream `MessageType.cs`; this row covers numbers, not every message consumer. |
| WDOG-03 | Watchdog `command_protocol_handles_bad_lines_and_case` and `stdin_applies_add_remove_clear_and_stops_reading_at_eof` verify parsing and actual reader application. |
| WDOG-04 | Watchdog `parent_exit_kills_only_retained_children_and_refreshes_once`, remove/clear preservation and vanished-handle tests verify actual process cleanup without invoking desktop refresh. Core launch/registration rows WDOG-01/02 remain open. |
| WDOG-05 | Watchdog `automatic_ui_cleanup_is_scoped_to_original_parent_and_install` launches renamed fixture executables in two temporary installations and verifies only the matching child UI is killed. The intended safety correction is documented under upstream bugs. |
| CLI-01 | CLI `warns_like_upstream_when_the_core_is_not_running` uses an absent unique pipe, checks exact warning and prompt return without launching a core. |
| CLI-02 | CLI `forwards_the_arguments_unchanged` and `forwards_help_and_bad_arguments_after_rendering_local_diagnostics` exercise a real mock named-pipe RPC server, including whitespace/Unicode paths, empty arguments, help and invalid input. |

Models/common final validation: 47 tests passed. Watchdog final validation: 10 tests
passed. CLI final validation: 11 tests passed including the saved 351-case parser
oracle fixture. These are crate suite counts, not additional parity-row counts.

Shared UI/startup/player behavior and every manual desktop check remain open unless
their full acceptance row is separately verified. The two-instance core wallpaper
test is still open pending its post-fix rerun. No benchmark result closes a feature
row by itself.

## Second review, 2026-12-16 18:20

The orchestrator ran these suites itself: models 11 passed; common 38 passed, 2 ignored; watchdog 10
passed; CLI 11 passed; gallery 30 passed; ML 19 passed, 1 ignored. This also confirms by a rerun the
eight rows above, which had been reviewed without one.

| Row | Evidence |
|---|---|
| IPC-01, 05, 07, 08, 09, 10, 11, 12 | Models `messages_written_by_upstream_have_no_unknown_fields`. The fixture `ipc-upstream-2.2.1.0.jsonl` was written by upstream's own `Lively.Models.dll` with every field filled (`generate-ipc-messages.ps1`). Input with lower-cased names must come back in upstream's spelling, which fails for any field the model does not know. Upstream's hardware message wrongly has type 4; ours has 10. These rows cover the wire format, not what each player does with it. |
| GAL-03, GAL-04 | Gallery `sign_in_through_the_browser_redirect`, `reads_the_code_from_the_redirect` and `refused_sign_in_is_an_error_and_other_requests_are_ignored`, compared with `GalleryClient.cs:74-151`. Mock server only; no real sign-in was made. |
| GAL-07 | Gallery `concurrent_401s_refresh_once`, `a_second_401_means_expired`, `a_failed_refresh_is_shared_and_retried_later`, compared with `GalleryClient.cs:292-315`. |
| GAL-08 | Gallery `logout_clears_tokens_but_not_when_the_server_is_down`, compared with `GalleryClient.cs:163-171`. |
| ML-05 | ML `writes_the_files_the_template_expects` and `large_pictures_are_fitted_into_3840`: names, sizes and the grey ramp of both files. |

Reviewed and left open: IPC-03 (the media player's handling of an unknown type was not checked), GAL-02 (no
test asserts the address), GAL-05 (the caller's file path is not proven), ML-03 (no test asserts that metadata
is removed), ML-04 (output was not compared with upstream's), ML-08 (the UI does not show the error yet).
