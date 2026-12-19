# Web wallpaper player

Windows-only Win32 STA host, without an async runtime. `webview2-com` 0.39.1 and
`windows` 0.62 must remain matched. Run with the Evergreen WebView2 runtime installed.

## Core protocol

UTF-8 newline-delimited JSON on stdin and stdout; diagnostics use `msg_console`,
not arbitrary stdout text. Closing stdin closes every owned controller and window.

Single mode accepts all upstream `StartArgs.cs` `--wallpaper-*` switches. URL is
required outside multi mode. Incoming and outgoing messages are upstream numeric
`lively_models::IpcMessage` JSON directly. `cmd_close` exits this mode.

Start `lively-player-web --multi` for one process hosting all wallpapers. IDs are
strings. Each request has exactly one operation:

```json
{"id":"left","create":{"wallpaper_url":"C:\\temp\\wallpaper\\index.html","wallpaper_type":"local","wallpaper_geometry":"1920x1080","wallpaper_user_data":"C:\\temp\\web-profile","wallpaper_property":"C:\\temp\\wallpaper\\LivelyProperties.json","wallpaper_pause_event":true}}
{"id":"left","msg":{"Type":13,"Name":"text","Value":"Hello"}}
{"id":"left","msg":{"Type":10,"Info":{"CurrentCpu":12.5}}}
{"id":"left","audio":[0.0,0.5,1.0]}
{"id":"left","msg":{"Type":7}}
{"id":"left","msg":{"Type":8}}
{"id":"left","msg":{"Type":6,"Format":1,"FilePath":"C:\\temp\\capture.png"}}
{"id":"left","msg":{"Type":5}}
```

Create keys are Rust argument names (underscores). Defaults match the command line.
Replies are `{"id":"left","msg":<upstream message>}`. `msg_hwnd` returns the owned
host HWND as a 64-bit integer, which the core can reparent and size; there is no
unique process-main-window assumption in multi mode. `msg_wploaded` follows local
property restoration. `msg_console` Category 1 reports failures, including a panic or a
fatal host error (the latter two have no `id`); Category 0 is for the log only and is
also used to echo requests of an instance with `wallpaper_verbose_log`. A failed
instance request does not exit the host. An unknown or duplicate ID is an error.

An `online` address that cannot be loaded shows "Unable to load webpage :'(" and then
reports loaded, so that it stays on screen; a server's own error page is shown as it is.
A new-window request from a user click opens `http`, `https` and `mailto` links in the
default browser. With `wallpaper_popups_in_view` (set it for `WebBrowser=cef`) every
new-window request loads in the wallpaper itself. Downloads are cancelled.

Callbacks, property changes and audio are queued without waiting, so a page stuck in a
script does not stall the other wallpapers or close requests. Pause, resume and property
restoration still wait for their page.

Audio frames are a **player protocol extension** because `lively-models` has no
audio variant. Values are finite JSON numbers; the argument to
`livelyAudioListener` is the numeric array. The core owns audio, hardware and
now-playing acquisition. The player never samples them. System and now-playing
callbacks receive JSON strings, matching upstream; playback receives a JSON string
containing `IsPaused`. Property values retain their JSON types. All callback names
and arguments are JSON encoded before script execution.

Environment sharing is keyed by user-data root, browser arguments and color
scheme. The first environment uses the exact supplied root, preserving the existing profile. Incompatible later option fingerprints use separate subfolders under that root,
preventing WebView2's incompatible-environment-options error and preventing one
profile's preferred scheme from changing another wallpaper. Supply different roots
to force separate browser/GPU processes. An omitted root uses a process-specific
temporary path. Never pass the live installed Lively data directory to tests.

## Optional experiments

All picture-changing options default off:

* `fps` / `--fps`: 1..240; wraps requestAnimationFrame at document creation. This
  changes animation smoothness. It does not cap CSS animations, video playback,
  timers, worker animation or the Chromium compositor itself.
* `show` / `--show`: ordinary nonactivating bottom-of-z-order benchmark window;
  `window_x` / `--window-x` sets its horizontal position. Production starts offscreen.
* `browser_flags` / `--browser-flags`: additional Chromium arguments for controlled
  experiments; unsupported flags may be silently ignored by Chromium.
  Defaults always include `--autoplay-policy=no-user-gesture-required`,
  `--process-per-site`, and `--disable-features=HardwareMediaKeyHandling`.
  `--process-per-site` shares one renderer process across views of the same wallpaper
  origin (such as Duplicate mode across displays) while keeping distinct wallpapers in
  separate renderers and preserving independent pause, resume, and screenshot behavior.
  Quoted user values are retained, duplicate `--process-per-site` tokens are removed,
  and `--disable-features` lists are merged. Web-host performance notes are documented below, and the `old-lively` vs. `lively-rs` comparison is in
  `../../bench/RESULTS.md`.
* `{"id":"right","mirror":"left"}`: creates a second ordinary nonactivating window displaying
  a live DWM thumbnail of left. It has no renderer or independent input/state.
  When `show` is enabled (inherited from source by default or explicitly passed),
  it discovers connected monitors and DPI via `EnumDisplayMonitors`/`GetMonitorInfoW`
  and places the target on a secondary monitor, or accepts explicit validated
  `display`, `x`, `y`, `width`, `height`, `show` fields (rejecting single-monitor
  auto-placement or off-monitor visible geometry). `WM_SIZE` and `WM_DPICHANGED`
  update the thumbnail destination rect, `visible` toggles window/thumbnail
  visibility, and closing a source cleans up any remaining mirrors referencing it.
  Close mirrors before their source. Mirroring deliberately changes independent
  wallpaper state into one shared picture; intended for identical monitors only,
  and DWM composition runs outside the player tree.
* `{"id":"left","visible":false}` hides just this controller, without suspension;
  `true` shows it. Core coverage policy is responsible for calling this only when
  an opaque window fully covers the monitor.
* `{"id":"left","state":true}` returns `msg:{"state":{"paused","visible","muted",
  "memoryTarget","devTools","contextMenus","acceleratorKeys"}}`, read only,
  for tests and diagnosis. `memoryTarget` is `"low"`, `"normal"`, or `null` on
  runtimes without the memory-target API.
* `{"id":"left","devtools":"SystemInfo.getInfo","params":{}}` forwards a CDP
  method and returns `msg:{"devtools":method,"result":<JSON>}`. Unsupported domains
  report console errors. This is a trusted core diagnostic interface.

Pause (`Type` 7) first pauses page media (when asked to, and always for YouTube) and
delivers the playback event, then hides the controller, mutes it and asks for
`TrySuspend`. If WebView2 refuses, this is logged and the page stays paused, hidden and
muted. Resume (8) calls `Resume`, shows the controller unless `visible:false` holds,
restores the volume, applies what arrived while paused (properties, a reload), delivers
media and playback events and sends the latest track again. `visible` and pause are
independent: neither undoes the other. No debugger attaches to any Chromium process.
Covered pages receive a Low memory target without suspension; uncover restores
Normal. Successful suspension already sets Low. If suspension is refused, the
host requests Low explicitly; resume restores Normal unless the page stays covered.
CPU/GPU claims require a quiet measured run; implementation alone is not evidence of
zero resource use.

A screenshot requested during pause temporarily wakes/shows that controller, then
hides and suspends it again before replying. Logical pause, queued properties and
playback/media events remain unchanged. Capture/write errors return correlated
`Type:3,Success:false`; a failed capture also restores suspension.

## Verification and benchmark

`cargo test -p lively-player-web` includes a real WebView2 integration test using a
temporary HTML/profile directory and ordinary nonactivating window. It asserts the
screenshot pixel turns green only after property, system, audio and pause callbacks
all receive expected data. `tests/parity.rs` covers the rows of `docs/PARITY.md`; see
`../../docs/PARITY_EVIDENCE.md`. All windows/processes are closed by guards. A separate integration test reopens the same virtual origin and browser profile across process restarts to verify localStorage survives.

`python crates/lively-player-web/benchmark.py --seconds 3 --smoke --repeats 1` checks variants;
`--only shared-native-default` limits the selection. Window 1 uses
`--window 1 --seconds 45 --settle 5 --require-quiet` after other builds stop:
Simple System, separate/native and shared/native/30/15/10, three rotated rounds,
15 runs. Window 2 uses `--window 2 --repeats 2 --selected shared-native,shared-15`:
baseline plus selected variants on Fluids and Rain, explicit controller hiding
(`visible:false`) and pause/resume, with a 30 minute deadline. Hiding is not a
native window-occlusion test. `--window all` retains the optional full matrix.
The runner never exceeds its 45 minute measurement-window limit and responds to
`bench/STOP-WEB`; cleanup follows either stop. `--max-minutes` may shorten the limit.

The script copies Simple System, Fluids (WebGL-heavy) and Rain into temp folders.
Only requested callbacks receive data: deterministic changing hardware information
at 1 Hz for `--system-information`, and synthetic 128-bin audio at 30 Hz for
`--audio`. Fluids' copied properties retain its audio-reactive setting. This is
a player workload, excluding real hardware/audio acquisition and the core. Audio
is synthetic and does not establish equivalence with any particular real audio.
The installed upstream Lively keeps running and its process identities are recorded.
Those comparisons are provisional player rankings, never a whole-app 90% claim.
Timed runs reject concurrent cargo/rustc; `--require-quiet` also applies this guard
to smoke runs. Machine CPU and concurrent process context come from `bench/measure.ps1`.

Each invocation writes a unique `bench/results/web-session-*.json` manifest naming
its current results. Use that manifest, rather than globbing older diagnostics.
Historical artifacts remain intact. `smoke:true` disqualifies a result from
performance conclusions. Mirror rows are omitted by default (preserving independent
wallpapers): opt in with `--include-mirror` (`--include-unverified-mirror` alias).
`benchmark.py` discovers monitor geometry/DPI dynamically and verifies mirror
target HWNDs natively using Win32 `PrintWindow(PW_RENDERFULLCONTENT)` (non-uniform,
changing between before/after, matching source image, and matching target
geometry/DPI). Mirror rows record that DWM composition runs in `dwm.exe` outside
the player process tree and must be reported separately before whole-machine
savings claims.

The matrix covers separate/shared/mirrored renderers at native/30/20/15/10/5 fps,
five compositor flags individually, controller hiding under an opaque window and
per-WebView suspension. Flags are experiments, not defaults or recommendations;
retain one only after measured cost and image comparison demonstrate its effect.


Host hashes are computed from the caller's original file path, before obtaining an
absolute path for folder mapping. A non-ASCII fixed Windows path is checked against
an independent Python SHA-1 fixture. Extended `\\?\` canonical paths are not passed
to WebView2: smoke testing demonstrated that they can load the top document while
silently breaking its sibling resources. The integration page fetches a sibling
JSON file and loads an external script to guard against that regression.

Every valid benchmark run requires nonuniform, changing screenshots and rAF cadence
checks. Visible measurement intervals start/end on the repository sampler's stdout
markers; FPS uses each renderer's own `performance.now()` interval, which must agree
with the CPU interval within max(0.5 s, 10%). This excludes PowerShell startup and
result serialization. Capped callbacks must be within 20% of the requested rate,
allowing two frames of endpoint quantization; native must exceed 20 FPS. These
counts describe JS callbacks, not compositor-presented frames. Hidden/suspended
rows validate before hiding and again after resume, without invoking JS during
their hidden/suspended measurement. Callback deliveries are counted for visible runs.
`measure_frames` enables the frame counter only for benchmarks. CDP captures prove
changing browser surfaces; native presentation, DPI and monitor mapping remain
outside this synthetic harness. Occlusion detection is deliberately disabled in
benchmark browser flags and the windows are ordinary nonactivating top-level windows.

The local measure.ps1 passes the exact host PID and timing-marker switch to the
repository's sampler, retaining its CPU, private-memory and GPU fields without
overriding Get-Counter. GPU sums all matching engines for compatibility, with a
separate 3D-only result and dated raw samples; missing GPU data stays unavailable.
CDP SystemInfo/HeadlessExperimental errors are recorded as unsupported.
`--plan` prints run count, time estimate, priority order and stop-file path.

PARITY.md review: WEB-01/02 have external-resource/fetch and storage-restart tests;
WEB-03/04/05/06/08/09/10/11/12/13/14/15/17/21/22/23/24 have implementation but still
need their specified dedicated/manual checks. WEB-07/16/18/27/28/29 have implementation
and partial integration coverage. WEB-19 (CefSharp error-page UX) and WEB-30/31/32
(CefSharp-specific compatibility/logging) are outside this WebView2 port and remain
unverified. WEB-20/26 require core/package integration. IPC numeric schemas come
from lively-models; unknown types are deliberately ignored as upstream does.
JS-01..13 are implemented; current tests exercise saved/runtime properties, sibling
resource loading, system JSON, audio, pause and storage. Per-control exhaustive,
media playback, crash/download and multi-monitor manual checks remain necessary.

---

## Performance Design Decisions & Desktop Mirroring Notes

_Consolidated from `crates/lively-player-web/PERFORMANCE.md` and `PERF_REPORT.md`._

For the single `old-lively` vs. `lively-rs` performance comparison (including CPU, memory, GPU 3D, VRAM, process/thread/handle counts, and latencies), see [../../bench/RESULTS.md](../../bench/RESULTS.md).

### Retained Design Decisions

* **Single multi-wallpaper host (`--multi`) with GUI PE subsystem:** One `Lively.Player.Web.exe` process hosts all active web wallpapers (`< 0.05 %` CPU for our Rust code).
* **Same-origin renderer sharing (`--process-per-site`):** Enabled by default in `browser_arguments()`, sharing one Chromium renderer across views of the same wallpaper origin (such as Duplicate mode across displays) while keeping distinct wallpapers in separate renderers and preserving independent pause, resume, and screenshot capture.
* **No extra Chromium background-service switches by default:** Exploratory Chromium service-disable switches showed no reliable net memory or process-count reduction and were not retained as defaults. User-supplied `--browser-flags` remain supported with quoted-value preservation and `--disable-features` merging.
* **Low memory target on cover/pause:** Covered views and pause/suspend paths request `MemoryUsageTargetLevel::Low` and restore `Normal` on resume/uncover.
* **WebView2 floor:** Active web wallpaper CPU, GPU, VRAM, and memory are dominated (~96–100 %) by Microsoft's `msedgewebview2.exe` processes (`browser`, `gpu-process`, `NetworkService`, `StorageService`, `crashpad-handler`, and shared `renderer`), plus `conhost.exe` spawned by WebView2 when `--enable-logging` is active.

For the single `old-lively` vs. `lively-rs` performance comparison, see [../../bench/RESULTS.md](../../bench/RESULTS.md).

### Why DWM Thumbnail Mirroring Cannot Be Used on the Desktop

Checked against real Win32 windows: `DwmRegisterThumbnail` returns `E_INVALIDARG` (`0x80070057`) whenever either the source **or** destination is a `WS_CHILD` window—including a top-level window later converted to `WS_CHILD` and reparented via `SetParent`. Because `lively-desktop/src/layer.rs` attaches desktop wallpapers to `WorkerW`/`Progman` as `WS_CHILD`, DWM thumbnail mirroring only works for ordinary non-desktop top-level windows and cannot be used for desktop wallpaper duplication.

Duplicate desktop web wallpapers instead use `--process-per-site` in a single shared `Lively.Player.Web.exe` host so identical wallpaper origins share one Chromium renderer process while retaining independent pause, resume, and screenshot behavior.

### Diagnostic Tools Kept in This Crate

* `player_client.py` — Interactive JSON-line test client for `lively-player-web --multi`.
* `pixels.py` — Pixel comparison and draw-rate inspection helpers (`uv run --with pillow python pixels.py ...`).
* `benchmark.py` — Opt-in player-only harness (`--plan` prints the run plan without executing).

---

## Upstream WebView2 Port Coverage

_Consolidated from `crates/lively-player-web/PORTING.md`._

| Upstream source / behavior | Rust implementation |
|---|---|
| StartArgs.cs | StartArgs, size, validate in src/lib.rs; main.rs preserves exit 87 |
| Program.cs runtime check | host::runtime_available, main.rs exit 2 |
| Form1.cs styles, geometry, theme, scaling, color scheme | host::Player::create/setup, wndproc |
| Form1.cs initialization, events, navigation and local properties | Player::setup/restore, run navigation completion processing |
| CoreWebView2Extensions.cs NavigateToLocalPath | Player::setup, common::links::stable_host_name on original input before mapping to a normal absolute folder |
| CoreWebView2Extensions.cs JSON script arguments | script and message_script in src/lib.rs |
| CoreWebView2Extensions.cs media pause/play and shader GUI | Player::message and run navigation completion |
| DevToolsExtensions.cs screenshot formats | devtools and Player::message; PNG/JPEG/WebP through CDP, BMP conversion through image |
| Form1.cs ListenToParent/ProcessMessage | run, Envelope/Request, Player::message; UI-thread COM with a blocking Win32 message loop |
| Form1.cs SendToParent | emit/error, msg_hwnd/msg_wploaded/msg_console/msg_screenshot |
| WebWebView2.cs process contract | legacy CLI and numeric IPC; multi-mode protocol documented in README.md |

Intentional changes: unknown message types are ignored as upstream; reload actually
reloads instead of retaining the upstream disabled/no-op code. All popups are
handled, with only user-initiated links delegated to the browser (upstream left
non-user popups unhandled). Script arguments and names are JSON data. Per-instance
pause uses media events, controller hiding and completed TrySuspend, never a GPU
process debugger. Failed requests return correlated errors while other instances
continue. Pre-load commands are queued. Property changes received during pause are
replayed on resume; telemetry/audio are suppressed and the latest track is retained.
Paused screenshots briefly wake the controller and restore suspension before
replying, preventing the upstream-compatible screenshot IPC from hanging while
retaining logical pause and its deferred callbacks. A real WebView2 test covers
successful/failed paused captures, deferred properties and unchanged playback events.

No player hardware/audio/now-playing samplers exist. Audio has the crate-local
`{id,audio:[...]}` envelope extension, because the shared models have no audio message.

Upstream defects not ported:
- A `file:` (or any other) link opened with a new window reached `ShellExecute`, so a
  wallpaper could start a local program after one click. Only http, https and mailto
  links go to the default browser.
- A wallpaper file name containing `#`, `?` or `%` loaded the wrong address.
- A callback declared with `const` or `let` is not a property of `window` and was skipped
  by this port's first version; upstream calls it by name, and so does this host now.

`../../docs/PARITY_EVIDENCE.md` lists every row checked and what is left. Of the CefSharp behaviours,
the error page (WEB-19) and in-view pop-ups (WEB-31) are ported; WEB-30 and WEB-32 are not.
This port does not establish core packaging, desktop reparenting, subscription
routing, multi-monitor DPI or the sampler's whole-app performance.

Runtime packaging: rename the release executable to `Lively.Player.Web.exe`.
Install Microsoft Evergreen WebView2 Runtime and the architecture-matched Microsoft
VC++ runtime (x64 build imports VCRUNTIME140.dll and VCRUNTIME140_1.dll, plus UCRT).
PE import inspection found no WebView2Loader.dll dependency: the loader is static.
No HTML, JavaScript, config files or extra player DLLs need shipping.

Benchmarks measure the **player and its browser-process tree, with requested
synthetic hardware-information/audio feeds**. They exclude the real core, sampler,
UI and installed upstream Lively from the measured tree. The installed upstream
continues running and is explicitly recorded as concurrent load: results support
provisional player rankings. A 90% whole-app claim requires a separate complete Rust app run.
Short smoke runs only validate loading, nonblank output, progressing frames, metrics
and cleanup; they are not final resource comparisons. Invalid blank-page smoke data
is explicitly marked invalid and retained as diagnostic evidence. Run-specific
manifests select current results. Mirror rows remain opt-in (`--include-mirror`),
discover actual monitor geometry/DPI, and verify target HWNDs natively via
`PrintWindow(PW_RENDERFULLCONTENT)`; DWM composition work runs in `dwm.exe`
outside the player process tree and must be reported separately before whole-machine
savings claims.

---

## Native Mirror Correctness & Verification Report

_Consolidated from `crates/lively-player-web/MIRROR_REPORT.md`._

### Summary & Approach

The WebView2 player mirror mode (`{"id": "<dst>", "mirror": "<src>", ...}`) renders a live DWM thumbnail (`DwmRegisterThumbnail` / `DwmUpdateThumbnailProperties`) inside a second ordinary owned nonactivating top-level window (`WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE`, `WS_POPUP`, `HWND_BOTTOM` when shown; no Explorer/`WorkerW`/`Progman` attachment).

Previously, mirror rows were excluded from benchmarks because:
1. Destination placement hardcoded `x = 1920, y = 0` and reused source size without discovering monitors or DPI.
2. `wndproc` did not update `DwmUpdateThumbnailProperties` `rcDestination` on `WM_SIZE` or `WM_DPICHANGED`.
3. `mirrors` was declared before `players` in `host::run`, risking dropping source windows before mirrors, and closing a source via `LivelyCloseCmd` left dependent mirrors dangling.
4. `benchmark.py` only captured the source WebView2 surface via CDP `Page.captureScreenshot`, never capturing or verifying the actual destination HWND output.

#### Key Findings & Changes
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

### Source Mapping

| Area | File | Symbols / Items |
|---|---|---|
| Protocol & geometry resolution | `crates/lively-player-web/src/lib.rs` | `Envelope::deserialize`, `Request::Mirror`, `MonitorInfo`, `MirrorSpec`, `MirrorPlacement`, `resolve_mirror_placement`, `best_monitor_for_rect`, `monitor_overlap_area` |
| Win32 DPI, monitor discovery, DWM mirror lifecycle | `crates/lively-player-web/src/host.rs` | `MIRRORS`, `wndproc` (`WM_SIZE`, `WM_DPICHANGED`), `enable_dpi_awareness`, `monitor_dpi`, `window_dpi`, `window_bounds_and_dpi`, `discover_monitors`, `Mirror::new`, `Mirror::set_visible`, `Mirror::drop`, `run` (`Request::Mirror`, `Request::Visible`, `Request::Message` close cascade, `Request::Devtools`/`Audio` guard) |
| Native target verification & lifecycle tests | `crates/lively-player-web/tests/webview.rs` | `capture_hwnd_native`, `is_window_alive`, `is_window_visible`, `real_webview_mirror_native_capture_resize_and_lifecycle`, `discovers_real_display_monitors_and_dpi` |
| Benchmark harness | `crates/lively-player-web/benchmark.py` | `enable_dpi_awareness`, `discover_monitors`, `move_window_noactivate`, `_write_png_bgra`, `capture_hwnd_native`, `image_mean_abs_diff`, `--include-mirror`, `dwmWorkOutsidePlayerTree`, `nativeMirrorVerification` |
| Documentation | `crates/lively-player-web/README.md` | Updated mirror protocol, monitor discovery, `--include-mirror`, and DWM attribution notes |

---

### Tests & Verification Results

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

### Artifacts, Hashes, & Next Steps

- **Preserved release binary**: `D:\lively-rs\target-lively-player-web\release\lively-player-web.exe` untouched (`SHA-256: BDE5B15A9FEF90915AC4E69AEFB936AA58268E334486960B75E33C576D6935E9`).
- **Preserved measurement artifacts**: all files in `bench/results/` remain intact.
- **Updated `benchmark.py` hash**: `FDD2282CB40333C75EA7FC9686A48875176C2C23E90E8B9CD789654CA34FCFBB`.
- **Re-build & future quiet re-smoke**: once coordinated with the parent after core e2e and concurrent crate builds finish, rebuild `lively-player-web` in release (`cargo build --release -p lively-player-web -j 2`), record the new release binary SHA-256, and run a future quiet re-smoke (`--smoke --seconds 3 --require-quiet`) plus an opt-in `--include-mirror` smoke/measurement when Monitor 1 presentation is acceptable.

---

### Remaining Limitations

1. **No Explorer/desktop attachment in crate**: mirror windows are verified as ordinary `WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE` top-level windows; `WorkerW`/`Progman` parenting belongs to `lively-desktop` / `lively-core`.
2. **DWM composition cost**: `dwm.exe` GPU/CPU work for `DwmRegisterThumbnail` lies outside the `lively-player-web.exe` process tree and is not attributed by `bench/measure.ps1`; whole-machine DWM cost must be measured separately before whole-app savings claims.
3. **Mixed-DPI physical test**: both displays on this machine run at 96 DPI (`100%`), so mixed-DPI `WM_DPICHANGED` and >100% scaling behavior are covered by unit placement tests (`resolve_mirror_placement`) and Win32 API inspection rather than physical multi-DPI hardware.
4. **Full `benchmark.py --include-mirror` live run deferred**: deferred per no-long-benchmarks rule while `core`/`UI`/`media` compile and to avoid unannounced full-screen presentation on Monitor 1 (`1920, 0`).
