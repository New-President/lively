# WebView2 port coverage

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

PARITY_EVIDENCE.md lists every row checked and what is left. Of the CefSharp behaviours,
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
