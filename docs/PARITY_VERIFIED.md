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

## Launcher checks, 2026-12-17

Ran `cargo test --locked -p lively-cli -p lively-screensaver -p lively-watchdog`
on Windows. All 26 tests passed, including the CLI documentation test. Formatting
and strict all-target Clippy passed for all three packages. These tests use
private pipes, test processes and fixture arguments. They do not register a
screensaver or start a wallpaper on the desktop.

| Rows | Reviewed evidence |
|---|---|
| SCR2-01 | `lock_guard_and_absent_core_never_invoke_configuration_or_preview` recognizes LockApp case-insensitively, rejects a lookalike and shows that a locked session suppresses every invocation with and without a running app. |
| SCR2-02, SCR2-03 | `parses_windows_arguments` and `commands_match_upstream_and_use_existing_cli_grammar` compare the exact command vectors for a running core and a new exclusive instance. The CLI parser accepts both. |
| SCR2-04, SCR2-05 | The same tests exercise both preview syntaxes, configure with and without a window handle, and the no-argument default. The lock and absent-core test rules out starting a new process for these requests. |
| SCR2-06 | `parses_windows_arguments` rejects unknown and malformed input. `needs_no_redistributable_and_ignores_unknown_arguments` runs the actual launcher with `/x` and checks its exit code. It also checks DLL imports, which leaves the clean-machine and size checks in SCR2-09 open. |
| CLI-03 | `help_lists_every_verb_and_option` checks the index and every verb's help. The executable test `forwards_help_and_bad_arguments_after_rendering_local_diagnostics` also checks the output sent to the user. |
| CLI-05 | `argument_table` and `matches_commandlineparser_2_9_1` exercise the default app command, the seven explicit verbs and their option names against the recorded C# parser results. The operator actions behind those commands have separate rows. |

## Web player and media checks, 2026-12-17 11:18

The manager read the tests against each row and ran the suites on the current
tree: web player 19 unit, 27 parity and 6 WebView2 tests, all with a real
WebView2 runtime; models 13; player-media 30 default tests. Formatting and strict
Clippy passed for each.

| Rows | Reviewed evidence |
|---|---|
| WEB-01, 05, 07 to 10, 14 to 16, 19, 27 to 29; JS-01 to 06, 10 to 13 | `crates/lively-player-web/PARITY_EVIDENCE.md` names the test for each row. JS-13 was held until `callbacks_wait_for_the_first_navigation` showed that nothing is delivered before the page has loaded. |
| WEB-08 | Asked for a manual look. The test reads the window's pixels in both themes while the page never answers. |
| IPC-03, WMF-01, WMF-02, MPV-19 | `docs/PARITY_EVIDENCE.md`; confirmed by a separate read-only review, then by this run. |

Held: LVLC-01 to 05. Their tests need the libVLC runtime and were ignored in this
run. WEB-16 leaves one untested case: WebView2 refusing to suspend a page.

## Core process checks, 2026-12-17 11:29

The manager read the tests and reran them on the current tree: the core's default
suite and nine isolated integration files (29 tests with real processes, private
pipes, temporary data and `--no-desktop`). All passed, as did formatting and strict
Clippy. No test process was left and the Run key was unchanged.

Rows: START-03, 05, 12, 17, 18; RUN-01, 02; CLI-08, 14, 41; PLAY-01, 02, 06, 07;
RPC-04; FIRST-20. The test for each is in `crates/lively-core/PARITY_EVIDENCE.md`.

Held: PLAY-10. Its test ignores whether the program wallpaper started, so a failed
start would pass too.

## Command line and gallery checks, 2026-12-17 11:32

Tests read and rerun by the manager; format, strict Clippy, 15 CLI and 55 gallery
tests pass. CLI-04: `tests/lifecycle.rs` with a real mutex and pipe. GAL-02, 05 and
16: `tests/pages.rs`, and for GAL-05 also the exchange with .NET's ProtectedData.

Held: GAL-13. `DiskCache::upstream_dir` is `%TEMP%\Lively Wallpaper\gallery`, which
belongs to an installed upstream Lively. The folder must come from the identity's
profile (`crates/lively-common/IDENTITY.md`).

## libVLC checks, 2026-12-17 11:40

All 11 tests that need the real libVLC 3.0.21 and mpv passed in one serial run
(503 seconds), with no player left behind. Default media and desktop suites, format
and strict Clippy pass too. LVLC-01 to 05 are verified: an earlier independent review
held 01 and 02 for missing volume and mute readback, which
`libvlc_volume_and_mute_reach_the_native_audio_session` now provides.

Claimed as proven but still to be read by the manager: MPV-01 to 20, VLC-01 and 02,
PLAY-13 and 14, and the DESK and DISP rows in
`crates/lively-player-media/PARITY_EVIDENCE.md`.

## Interface and combined checks, 2026-12-17 11:49

With all agents stopped, one run covered the current tree: 98 interface tests, 66
core tests, 33 isolated core integration tests (with the current web player, also
`web_input`, `web_close` and `web_e2e`), format, strict Clippy for both crates and
`cargo check --workspace --all-targets --locked`. All passed.

Rows: SCR-26, 28, 29, 31 (`crates/lively-ui/tests/screensaver.rs`) and PROP-14
(`crates/lively-ui/tests/property_localization.rs`).
