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
  and `--disable-features` lists are merged. Web-host performance notes live in
  `PERFORMANCE.md`, and the `old-lively` vs. `lively-rs` comparison is in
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
`PARITY_EVIDENCE.md`. All windows/processes are closed by guards. A separate integration test reopens the same virtual origin and browser profile across process restarts to verify localStorage survives.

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
