# Native Mirror Correctness & Verification Report (`crates/lively-player-web`)

## Summary & Approach

The WebView2 player mirror mode (`{"id": "<dst>", "mirror": "<src>", ...}`) renders a live DWM thumbnail (`DwmRegisterThumbnail` / `DwmUpdateThumbnailProperties`) inside a second ordinary owned nonactivating top-level window (`WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE`, `WS_POPUP`, `HWND_BOTTOM` when shown; no Explorer/`WorkerW`/`Progman` attachment).

Previously, mirror rows were excluded from benchmarks because:
1. Destination placement hardcoded `x = 1920, y = 0` and reused source size without discovering monitors or DPI.
2. `wndproc` did not update `DwmUpdateThumbnailProperties` `rcDestination` on `WM_SIZE` or `WM_DPICHANGED`.
3. `mirrors` was declared before `players` in `host::run`, risking dropping source windows before mirrors, and closing a source via `LivelyCloseCmd` left dependent mirrors dangling.
4. `benchmark.py` only captured the source WebView2 surface via CDP `Page.captureScreenshot`, never capturing or verifying the actual destination HWND output.

### Key Findings & Changes
- **Native DWM thumbnail capture verified empirically**: `PrintWindow(hwnd, dc, 0)` only captures the destination window's own `WM_ERASEBKGND` brush, whereas `PrintWindow(hwnd, dc, PW_RENDERFULLCONTENT)` captures the live DWM-composited WebView2 thumbnail pixels from the actual destination `HWND` without needing to pop windows in front of active user windows.
- **Monitor & DPI discovery / explicit validated geometry**:
  - `host::run` enables Per-Monitor V2 DPI awareness (`SetProcessDpiAwarenessContext(-4)`) via `user32.dll` (no manifest or `Cargo.toml` churn).
  - `host::discover_monitors` enumerates displays via `EnumDisplayMonitors` + `GetMonitorInfoW` (`MONITORINFOEXW`) + `GetDpiForMonitor`.
  - `resolve_mirror_placement` discovers a distinct connected monitor when `show` is true without explicit coordinates (returning an error on single-monitor setups instead of hardcoding `x = 1920`), or validates explicit `display` / `(x, y, width, height, show)` parameters against connected monitors.
  - `StartArgs` is unchanged (`lively-core` compatibility preserved). `Envelope` remains 100% backwards-compatible with `{"id":"b","mirror":"a"}` and adds optional `display`, `x`, `y`, `width`, `height`, `show` fields on `Request::Mirror`.
- **Resize, DPI, visibility, and lifecycle**:
  - `wndproc` updates `DwmUpdateThumbnailProperties` (`DWM_TNP_RECTDESTINATION`) on `WM_SIZE` and applies the suggested rect on `WM_DPICHANGED`.
  - `Request::Visible` supports mirrors (`DWM_TNP_VISIBLE` + `SWP_SHOWWINDOW` / `SWP_HIDEWINDOW` with `SWP_NOACTIVATE`).
  - `players` is declared before `mirrors` in `host::run` so mirrors drop and unregister thumbnails before source windows on exit; `LivelyCloseCmd` on a source player removes and destroys all dependent mirrors before dropping the source `Player`.
- **Opt-in benchmark eligibility & DWM attribution**:
  - `benchmark.py` retains independent wallpapers as the default (`mirrorExcludedByDefault: true`); `--include-mirror` (`--include-unverified-mirror` alias) is required to opt in.
  - Default FPS (`native`) and default settings are unchanged.
  - When `--include-mirror` is enabled, `benchmark.py` discovers monitors/DPI via Win32, captures both source and target HWNDs natively via `PrintWindow(PW_RENDERFULLCONTENT)`, verifies target is non-uniform, changes between before/after, matches source image (`image_mean_abs_diff <= 20.0`), and matches discovered target `windowRect` and `dpi`.
  - Mirror output records `dwmWorkOutsidePlayerTree: true` and `dwmAttributionNote` stating that DWM thumbnail composition executes in `dwm.exe` outside the measured player process tree and must be measured/reported separately before whole-machine savings claims.

---

## Source Mapping

| Area | File | Symbols / Items |
|---|---|---|
| Protocol & geometry resolution | `crates/lively-player-web/src/lib.rs` | `Envelope::deserialize`, `Request::Mirror`, `MonitorInfo`, `MirrorSpec`, `MirrorPlacement`, `resolve_mirror_placement`, `best_monitor_for_rect`, `monitor_overlap_area` |
| Win32 DPI, monitor discovery, DWM mirror lifecycle | `crates/lively-player-web/src/host.rs` | `MIRRORS`, `wndproc` (`WM_SIZE`, `WM_DPICHANGED`), `enable_dpi_awareness`, `monitor_dpi`, `window_dpi`, `window_bounds_and_dpi`, `discover_monitors`, `Mirror::new`, `Mirror::set_visible`, `Mirror::drop`, `run` (`Request::Mirror`, `Request::Visible`, `Request::Message` close cascade, `Request::Devtools`/`Audio` guard) |
| Native target verification & lifecycle tests | `crates/lively-player-web/tests/webview.rs` | `capture_hwnd_native`, `is_window_alive`, `is_window_visible`, `real_webview_mirror_native_capture_resize_and_lifecycle`, `discovers_real_display_monitors_and_dpi` |
| Benchmark harness | `crates/lively-player-web/benchmark.py` | `enable_dpi_awareness`, `discover_monitors`, `move_window_noactivate`, `_write_png_bgra`, `capture_hwnd_native`, `image_mean_abs_diff`, `--include-mirror`, `dwmWorkOutsidePlayerTree`, `nativeMirrorVerification` |
| Documentation | `crates/lively-player-web/README.md`, `crates/lively-player-web/PORTING.md` | Updated mirror protocol, monitor discovery, `--include-mirror`, and DWM attribution notes |

---

## Tests & Verification Results

All checks ran in **debug** (`CARGO_TARGET_DIR=D:\lively-rs\target-lively-player-web`, `-j 2`), preserving the release binary (`BDE5B15A9FEF90915AC4E69AEFB936AA58268E334486960B75E33C576D6935E9`) and all historical `bench/results/*` artifacts.

1. **`cargo fmt -p lively-player-web`** — passed.
2. **`cargo clippy -p lively-player-web --all-targets -j 2 -- -D warnings`** — passed (0 crate warnings/errors).
3. **`cargo test -p lively-player-web -j 2`** — **15 passed, 0 failed**:
   - **Unit tests (`src/lib.rs`, 10 passed)**:
     - `tests::host_matches_dotnet_utf8_sha1`
     - `tests::feature_flags_merge`
     - `tests::protocol_rejects_multiple_operations`
     - `tests::args_compat`
     - `tests::bad_args`
     - `tests::encoding`
     - `tests::protocol`
     - `tests::audio`
     - `tests::mirror_protocol_and_validation`
     - `tests::mirror_placement_discovers_or_validates_geometry`
   - **Integration tests (`tests/webview.rs`, 5 passed)**:
     - `invalid_cli_uses_upstream_exit_code`
     - `real_webview_property_system_audio_pause_screenshot`
     - `virtual_origin_storage_survives_restart`
     - `discovers_real_display_monitors_and_dpi` — verified `\\.\DISPLAY2` and `\\.\DISPLAY1` discovery with valid bounds and DPI.
     - `real_webview_mirror_native_capture_resize_and_lifecycle` — verified with real WebView2 + `DwmRegisterThumbnail` + `PrintWindow(PW_RENDERFULLCONTENT)`:
       - Correlated errors for unknown source, off-monitor visible geometry, and mirror-of-mirror.
       - Non-uniform source (`top=red, bot=yellow`) matched on target HWND (`200x150`).
       - Dynamic update (`top=lime, bot=cyan`) propagated to target HWND.
       - Win32 `SetWindowPos` resize (`300x220` via `WM_SIZE`) updated thumbnail `rcDestination`, verified across center bands and right-edge corners (`top=blue, bot=magenta`).
       - `visible: false` / `true` toggled `IsWindowVisible(dst_hwnd)`.
       - Explicit close of `dst` before `src` destroyed `dst_hwnd`, and closing `src` while `dst2` remained active destroyed both `src_hwnd` and `dst2_hwnd` cleanly.
4. **Python harness checks (`benchmark.py`)**:
   - `--plan` reports `15` runs with `mirrorExcludedByDefault: true`, `mirrorIncluded: false`.
   - `--plan --include-mirror` reports `27` runs with `mirrorIncluded: true`.
   - Helper self-test confirmed `discover_monitors()` returns both connected monitors (`\\.\DISPLAY2` primary `(0,0) 1920x1080 dpi=[96,96]`, `\\.\DISPLAY1` `(1920,0) 1920x1080 dpi=[96,96]`), `_write_png_bgra`, and `image_mean_abs_diff`.

---

## Artifacts, Hashes, & Next Steps

- **Preserved release binary**: `D:\lively-rs\target-lively-player-web\release\lively-player-web.exe` untouched (`SHA-256: BDE5B15A9FEF90915AC4E69AEFB936AA58268E334486960B75E33C576D6935E9`).
- **Preserved measurement artifacts**: all files in `bench/results/` remain intact.
- **Updated `benchmark.py` hash**: `FDD2282CB40333C75EA7FC9686A48875176C2C23E90E8B9CD789654CA34FCFBB`.
- **Re-build & future quiet re-smoke**: once coordinated with the parent after core e2e and concurrent crate builds finish, rebuild `lively-player-web` in release (`cargo build --release -p lively-player-web -j 2`), record the new release binary SHA-256, and run a future quiet re-smoke (`--smoke --seconds 3 --require-quiet`) plus an opt-in `--include-mirror` smoke/measurement when Monitor 1 presentation is acceptable.

---

## Remaining Limitations

1. **No Explorer/desktop attachment in crate**: mirror windows are verified as ordinary `WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE` top-level windows; `WorkerW`/`Progman` parenting belongs to `lively-desktop` / `lively-core`.
2. **DWM composition cost**: `dwm.exe` GPU/CPU work for `DwmRegisterThumbnail` lies outside the `lively-player-web.exe` process tree and is not attributed by `bench/measure.ps1`; whole-machine DWM cost must be measured separately before whole-app savings claims.
3. **Mixed-DPI physical test**: both displays on this machine run at 96 DPI (`100%`), so mixed-DPI `WM_DPICHANGED` and >100% scaling behavior are covered by unit placement tests (`resolve_mirror_placement`) and Win32 API inspection rather than physical multi-DPI hardware.
4. **Full `benchmark.py --include-mirror` live run deferred**: deferred per no-long-benchmarks rule while `core`/`UI`/`media` compile and to avoid unannounced full-screen presentation on Monitor 1 (`1920, 0`).
