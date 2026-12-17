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

## Checked (2026-12-17, second pass)

`cargo fmt`, `cargo clippy -p lively-core -p lively-desktop --all-targets -- -D warnings` and
`cargo test -p lively-core -p lively-desktop` pass (72 core unit tests, 35 desktop). The ignored
tests that start only owned fixtures pass with `--include-ignored --test-threads=1`:
`cli_verbs` 1, `close_completion` 1, `launch` 4, `native_fixtures` 6, `playback` 5, `preview` 7,
`private_profile` 1, `rpc` 1, `screensaver` 6, `screenshot_timeout` 1, `startup` 3, `windows` 2,
`pipes` 1, `web_runtime` 1, `watchdog_crash` 1; with the web player (`LIVELY_WEB_PLAYER`):
`web_close`, `web_e2e`, `web_input`. Cannot run here: `native_media` (needs `LIVELY_MPV`
and `LIVELY_LIBVLC_DIR`).

Defects fixed in this pass: the property folder was created for programs that have no
properties (PLAY-10); libVLC exit code 87 is a player error of category 2 (LVLC-06); the web
screenshot waits 5 s, not 15 (PLAY-08); a changed display list re-resolves the selected
display (DISP-12); `WorkerW:` and `WallpaperPluginFail:` have their upstream categories.
Every row's status and what is missing: PARITY_EVIDENCE.md, "Second pass".

## Next (in order)

1. Manual steps on the real desktop (not allowed in tests): splash (FIRST-01), lock/RDP/battery
   (PAUSE-04/06/07), real screensaver input, cursor, lock and topmost (SCR-14/17..19/21), tray
   rows. Each is written in PARITY_EVIDENCE.md next to its row.
2. Owners elsewhere: the UI deletes library items (LIB-48) and clears `IsUpdatedNotify`
   (FIRST-06); RPC-22 overlay; the pipe name differs from upstream on purpose (RPC-01).
3. Re-run `native_media` where mpv and libVLC exist.
4. WEB-20: pass the per-wallpaper storage separation only when the web player supports it.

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
