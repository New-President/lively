# lively-common progress

## 2026-12-17 parity pass (22 rows across lively-common, lively-models, lively-ml)

Scope: `crates/lively-common`, `crates/lively-models`, `crates/lively-ml` (and `crates/lively-gallery` unchanged), verified from `docs/PARITY.md` and upstream C# sources without touching other crates.

### Differences fixed in `crates/lively-common/src/links.rs`
- `sanitize_url` (`LinkUtil.cs:36-57`): trimmed leading/trailing whitespace before prepending `https://` to scheme-less URLs.
- `youtube_id` (`WebContentUtil.cs:55-107`):
  - Mirrored `HttpUtility.ParseQueryString` (`parse_query_params`): repeated keys merge case-insensitively with `,` (rejecting repeated `v` params) and valueless flags like `?v` have no named key (falling through to path segments).
  - Matched `u=` attribution extraction (`watch_v_in_u`) to `/watch?v=([a-zA-Z0-9_-]{11})` instead of synthesizing a nested URL.
  - Matched `.NET` `Uri.Segments` (`uri_segments`) for legacy `v=<id>` segments at any depth and deeper `/v/<id>` or `/watch/<id>` paths while rejecting empty `//` segments.
- `shadertoy_id` (`WebContentUtil.cs:109-132`): accepted an optional single trailing slash (`/view/<id>/`) while keeping host validation and path-segment extraction.
- `is_supported_video_stream` (`WebContentUtil.cs:42-52`): required a valid absolute URI (`Url::parse`) instead of auto-prepending `https://`.

### Other production wiring for testability
- `crates/lively-common/src/platform/system.rs`: routed `windows_theme()` through `windows_theme_with` (`THEME-04`) and `package_name()` through `package_name_with` (`PKG-01`).
- `crates/lively-ml/src/midas.rs`: routed `MiDaS::estimate` through `estimate_with` (`ML-04`).

### Summary of 22 rows
- Proven (10): `TYPE-02`, `TYPE-03`, `TYPE-04`, `FIRST-22`, `FIRST-23` (`Identity::Upstream`), `SCR-30`, `THEME-07`, `THEME-04`, `PKG-01`, `UPD-09`. (Note: `FIRST-23` default `Identity::Rust` uses `Lively Wallpaper Rust` by design.)
- Partly (12):
  - `APPR-01`, `APPR-03`: `AppRules.json` load/save proven here; process matching and `AppRules::kill` no-op evaluation live in `lively-desktop` / `lively-core`, and `lively-core/src/host.rs:1693-1697` drops unknown `extra` fields on RPC save.
  - `APPR-04`: `ApplicationsRulesFactory::pause_rule` has no production caller (`lively-ui/src/main.rs:829-831` uses `apps::from_path` + `app_rules::add`).
  - `FIRST-25`: JSON round-trip proven; manual VM upgrade with wallpapers set remains open.
  - `FIRST-26`: JSON round-trip proven; no bundled wallpaper ZIPs exist in the repo, and `lively-core/src/preview.rs:731,890,979` use `serde_json::from_slice` instead of `lively_models::from_slice` (rejecting UTF-8 BOM on Edit).
  - `PKG-04`: `validate_and_resolve_path` has no production caller (`lively-core/src/wallpapers.rs:1115-1147`, `lively-core/src/shell.rs:89`, `lively-ui/src/shell.rs:20-38`).
  - `UPD-03`: `HttpDownloadService::get_json` + `installer_asset` proven; `latest_release` / `GithubUpdaterService` have no production caller, and `lively-core/src/updater.rs:20-48` refuses `rocksdanister/lively` by fork policy.
  - `WEB-02`, `WEB-03`, `WEB-04`, `LIB-31`: `lively-common` hashing/parsing/detection proven; browser embed/storage/manual checks and UI `AutoDetectOnlineStreams` routing live in `lively-player-web`, `lively-core`, and `lively-ui`.
  - `ML-04`: hand-calculated NCHW preprocessing, aspect-ignoring resize, min-max normalisation, and 8-bit greyscale conversion proven via `midas::tests::inference_pipeline_matches_hand_calculated_upstream_values`; live comparison against the real upstream MiDaS ONNX model remains open (`ORT_DYLIB_PATH` unset).

## 2026-12-17 parity pass (Groups A-D: 16 rows across lively-ipc, lively-common, lively-sysinfo, lively-models)

Scope: `crates/lively-ipc`, `crates/lively-common`, `crates/lively-sysinfo`, and `crates/lively-models`, verified against upstream C# and `.proto` sources without modifying unowned crates.

### Differences fixed and helpers added
- `LIB-18` (`crates/lively-common/src/archive.rs:89-121`): `extract_reader` now removes a newly created destination directory if extraction fails after preflight (e.g., CRC/stream corruption), while leaving pre-existing destination folders intact.
- `PAUSE-07` (`crates/lively-common/src/platform/system.rs:28-38`): added `is_on_battery_status(Option<SYSTEM_POWER_STATUS>)` and `is_on_battery()` matching `PowerUtil.cs:25-27` (`ACLineStatus == 0` with `BatteryFlag != 128`, defaulting `Online`/`Unknown`/`NoSystemBattery`/API failure to `false`).
- `DESK-02` (`crates/lively-common/src/platform/desktop.rs:19-54`): routed `desktop_shell_view()` through `desktop_shell_view_in(parent, manager)` and added `classic_worker_w(host)` / `classic_worker_w_in(parent, host)` so classic `SHELLDLL_DefView` host + trailing `WorkerW` discovery is verified against isolated hidden test windows.
- `SCR-05` (`crates/lively-sysinfo/src/now_playing.rs:124-174`): added `MEDIA_QUERY_TIMEOUT` (`5 s`), `any_playing_status`, `any_session_playing_with`, and `any_session_playing()` matching `SystemIdleUtil.IsSmtcPlayingAsync` with COM initialization on the worker thread and per-session error resilience.
- `JS-08` (`crates/lively-sysinfo/src/now_playing.rs:90-95,267`): routed thumbnail cropping and raw standard Base64 encoding through `encode_thumbnail`.

### Summary of 16 rows
- Proven (5): `RPC-02` (initial, accepted, and spare pipe DACLs), `LIB-18`, `PLAY-11`, `JS-07`, `JS-08`.
- Partly (11):
  - `RPC-01`: deliberate side-by-side pipe name `\\.\pipe\Grpc_LIVELY-RS:<sid>:<session>` (upstream `grpc_pipe_name` in `lively-common` has no production caller).
  - `RPC-05`, `RPC-07`, `RPC-20`: all `.proto` field numbers, types, and enum values proven in both directions with hand-encoded wire bytes in `crates/lively-ipc/tests/wire_format.rs`; core handler behaviour belongs to `lively-core`.
  - `PAUSE-07`: `lively-common` decision proven; wire `crates/lively-desktop/src/monitor.rs:76-78,221-227` to `lively_common::platform::system::{power_status, is_on_battery_status}`.
  - `INP-06`: `keyboard_lparam` bit layout and `forward_keyboard` `PostMessageW` delivery proven; display/span routing lives in `lively-desktop` / `lively-core`.
  - `DESK-02`: isolated hidden-window discovery proven; wire `crates/lively-desktop/src/layer.rs:91` to `lively_common::platform::desktop::classic_worker_w(host)`.
  - `SCR-05`: 5-second timeout and session-status decision proven in `lively-sysinfo`; wire `crates/lively-core/src/screensaver.rs:809` (replacing `:830-848`) to `lively_sysinfo::now_playing::any_session_playing()`.
  - `LIB-50`, `LIB-51`, `LIB-52`: `WallpaperLibraryFactory::export` and re-import proven for installed, URL/stream, external media, and external project items; wire `crates/lively-ui/src/worker.rs:1268-1278` (`Command::Export`) to `WallpaperLibraryFactory::export`.

