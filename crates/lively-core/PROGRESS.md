# lively-core progress

Older checkpoints: PROGRESS_ARCHIVE.md. Parity rows: PARITY_EVIDENCE.md.
UI contract for Create/Edit: PREVIEW_PROTOCOL.md.

## Priorities (2026-12-17)

Feature parity first; the CPU target for the whole app is 50 % less than upstream for now.
No polling and no allocation while idle: the diagnostic window, the wallpaper previews and
the temporary web profile exist only after something asks for them.

## Works

- Web, video, GIF, picture, stream and application wallpapers; per, span and duplicate;
  restore; acknowledged close; watchdog; crash restart limit.
- All 37 RPC methods are handled. New since the last checkpoint:
  `commands.show_debugger` (`diagnostic.rs`), `commands.screensaver` (start, stop, preview,
  configure), `desktop.preview_wallpaper` (`viewer.rs`).
- Tray "Report bug" opens the diagnostic window; its grid overlay shows window coverage.
- CLI verbs, app rules and pause rules (lively-desktop), tray/session/taskbar (lively-shell),
  screensaver, updater (an installer is downloaded and run off the main thread).
- First run and update bookkeeping (`initializer.rs`): player fallbacks, migrations, bundles.
- Staged Create/Edit import. Nothing reaches the library before accept and a successful
  capture; every way a session can end removes the staging directory, sends
  `WM LIBRARY_PREVIEW_CLOSED`, then answers the call. 7 ignored tests pass.
- Product identity from `lively_common::identity` (`State::profile`, `State::run_value()`):
  `--data-dir`, then `LIVELY_DATA_DIR`, then the package's folder (`Lively Wallpaper Rust`,
  Run value `LivelyRust`; `Lively Wallpaper` and `Lively` only for a package marked
  `upstream`). `private_profile` is `--no-desktop` or any folder that is not the default.
  The UI child gets `LIVELY_DATA_DIR` only for a private folder; the default is found by
  the UI itself. The upstream-running guard before desktop changes is unchanged.
- Web profile and scale (WEB-20, WEB-21): see PARITY_EVIDENCE.md for the one deviation.
- Web input goes to `Chrome_WidgetWin_1` under `Chrome_WidgetWin_0`, cached per window
  (`wallpapers.rs`, `input_window`); real-device raw input not exercised.
- `WebBrowser=cef` is kept and gives `wallpaper_popups_in_view`; streams are `online`; a web
  page's category 1 message is logged, not a failure (the host's `failed` flag is).
- A web player that exits with code 2 is "WebView2 not found" (WEB-25, category 8) and is
  not restarted.

## Checked (2026-12-17)

`cargo fmt -p lively-core --check`, `cargo clippy -p lively-core --all-targets -- -D warnings`
and `cargo test -p lively-core` pass: 60 unit tests (including
`layouts::tests::disconnected_layout_and_future_fields_survive_live_save`), the pipe
integration and `web_runtime`. The ignored tests that start only owned fixtures pass with
`--include-ignored --test-threads=1`: `preview` 7, `launch` 3, `playback` 4, `windows` 2,
`private_profile` 1, `screensaver` 4, `close_completion` 1, `native_fixtures` 6,
`cli_verbs` 1. Not rerun: `native_media`, `watchdog_crash` (need
the real web player, mpv/libVLC or other crates' binaries).

## Next (in order)

1. Close the test gaps listed in PARITY_EVIDENCE.md: RUN-05 (3.5 s), PLAY-03 and PLAY-05
   (reported message), PLAY-09 (span, duplicate), PLAY-12 (media player), START-01; walk
   RPC-05, RPC-14, DISP-21 against their row text.
2. `tests/playback.rs::property_copies` ignores the result of `core.set(&plain, 2)`; assert
   that the program runs, or the PLAY-10 check also passes when it never starts.
3. `web_close` and `web_e2e` passed with the current web player (2026-12-17); rerun after player changes.
4. Remaining todo rows: RUN, RPC, CLI, PAUSE, DISP, SCR, UPD, FIRST, LIB.
5. WEB-20: pass the per-wallpaper storage separation only when the web player supports it.

## Open

- Parity rows to walk and the exact gaps: PARITY_EVIDENCE.md.
- WEB-20: one temporary browser profile per engine, upstream has one per wallpaper. Chosen to
  keep one browser process; owner to confirm.
- `--no-desktop` alone, with no folder given, uses the real default Rust profile folder.
  Tests and tools must always pass `--data-dir`.
- Message box titles ("Lively Wallpaper" in `diagnostic.rs`, `initializer.rs`, `updater.rs`)
  do not follow the identity.
- `crates/lively-shell/PROGRESS.md` still mentions the old `RUN_VALUE`; it is another
  crate's file.

## Later optimization (not started, by decision)

Stop web players drawing while opaque windows fully cover their display, using window events
(not a faster poll): send `{"id","visible":false}` and `true` before any part can be seen.
Sound, data delivery, playback state and pause settings unchanged; translucent and cloaked
windows and the taskbar strip do not count as cover; a Settings.json switch, on by default;
test the decision with fake windows.
