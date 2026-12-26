# Rustly in Rust: architecture

How the programs work together, what each crate does, and where the app differs from upstream. "Upstream" is Lively
Wallpaper 2.2.1.0, whose C# source is on the branch
[`old-lively`](https://github.com/New-President/Rustly/tree/old-lively). See [BUILD.md](BUILD.md) to build the app
and [TESTING.md](TESTING.md) to test it.

## Processes

| Process | Crate | Lifetime |
|---|---|---|
| `Lively.exe` | lively-core | always |
| `Lively.Watchdog.exe` | lively-watchdog | only while mpv, VLC or a program is the wallpaper, blocked on a pipe read |
| `Lively.Player.Web.exe` | lively-player-web | only while a web wallpaper is set; one process hosts all of them |
| `Lively.Player.Media.exe` | lively-player-media | only for videos, GIFs and pictures; one process per wallpaper, or one shared process across displays for duplicate native video |
| `mpv.exe` | third party, GPL, downloaded | only for wallpapers that need it, controlled over its JSON pipe |
| `Lively.UI.exe` | lively-ui (Slint) | only while the window is open |
| `Livelycu.exe` | lively-cli | one command |
| `Lively.scr` | lively-screensaver | started by Windows |

Core, UI and command line talk through `lively-ipc`: the upstream `.proto`
services over a named pipe limited to the current user. Core and players exchange
one JSON `IpcMessage` per line on stdin and stdout, with upstream's field names
and enum numbers. The core also sends the UI [text commands](../crates/lively-ui/COMMANDS.md)
on stdin.

## Performance rules

The app should need at least 90 % less than upstream for the same wallpapers and settings
([RESULTS.md](../bench/RESULTS.md)). Most of upstream's cost comes from each web player
running its own hardware sampler, which rebuilds every GPU counter each second.

1. The core owns the only sampler. It keeps one PDH query open and collects once
   a second. Players never sample.
2. No subscriber, no work. The sampler, audio capture and now-playing run only
   while an unpaused wallpaper asks for them.
3. Web wallpapers share one host process, and one WebView2 environment when their
   options allow it.
4. Do not poll where Windows has an event. Where polling is needed (playback
   rules), do the cheap check first and skip work when nothing changed.
5. Anything that changes the picture, such as a frame cap, is off by default and
   is measured separately.

## Compatibility

These files load unchanged and are written in the form upstream reads:
`Settings.json`, `WallpaperLayout.json`, `ScreenSaverLayout.json`, `AppRules.json`,
`LivelyInfo.json`, `LivelyProperties.json` and `.zip` wallpaper packages. Unknown
JSON fields survive a load and save. Command line verbs and options match
`CommandlineArgs.cs`. The JavaScript API keeps its names, arguments and field names.

The Rust app is a separate product by default, with its own data folder, pipe and
Run value. [IDENTITY.md](../crates/lively-common/IDENTITY.md) has the rules for
replacing upstream instead.

## Crates

### lively-common

Files, JSON, archives, HTTP, paths and small Windows helpers.

- JSON is written to a temporary file in the same folder, which then replaces the
  target. A byte order mark is accepted.
- Every zip entry is checked before anything is written. Path traversal, alternate
  data streams, reserved names and links are refused.
- HTTPS uses Schannel and the Windows certificate store. Redirects from HTTPS to
  HTTP are refused. Downloads have a read timeout but no total time limit.
- Animated WebP becomes H.264 `.mp4` through Media Foundation. Upstream makes
  `.webm` with ffmpeg.
- The Windows shell refuses `\\?\` paths. Pass them through `shell_path` first.

### lively-models

The shared data types. Enums stored as numbers are wrappers around `i32`, so an
unknown number survives a save. Unknown controls and messages are kept as raw JSON.

### lively-ipc

The gRPC services over a named pipe. The `.proto` files are compiled by `protox`,
so `protoc` is not needed. The first instance of the pipe also decides which core
is the single instance. The pipe name differs from upstream's. See its
[README](../crates/lively-ipc/README.md).

### lively-cli

Forwards commands to a running core and never starts one. The core gets the
original words even if local parsing rejects them, as in upstream. Exit codes:
0 success, 1 usage, 2 core not running, 3 IPC failure.
`tests/oracle/regenerate.ps1` rebuilds the parser fixtures from upstream's parser.

### lively-core

The main thread owns all state and the Win32 message loop. One other thread runs
Tokio for the pipe server, the players and the watchdog. `child.rs` gives Tokio the pipes of the
players as named pipes, because its own types for them keep a thread for each. Five seconds after a
command or a change of a player, `memory.rs` gives back what only that needed. The manifest
(`build.rs`) asks for the newer heap, which lets go of memory that is no longer used.

- Players run in jobs that end them with the core. The watchdog does not, because
  it must outlive a crash. Rustly's own players share their job: when the core dies they
  repaint the desktop and end, and Windows ends one that hangs after three seconds
  (`lively-common/src/platform/orphan.rs`). So they need no watchdog.
- At session end (`WM_ENDSESSION`), the core asks for an early shutdown order (`0x300`)
  and waits up to 4 seconds for players to close before answering Windows.
- A crashed player is restarted at most three times, with growing delays. Web
  player exit code 2 means that WebView2 is missing, and is not retried. A desktop
  wallpaper that had loaded stays in the layout after hitting the restart limit so
  the next unlock reset can restore it.
- The diagnostic coverage grid draws one layered overlay per display at that
  display's DPI, counting only windows on that monitor.
- Telemetry refreshes across desktop, preview, viewer and screensaver players
  together so screensaver-only subscriptions survive core RPCs.
- Invalid JSON in a settings file is backed up as `*.json.corrupt` before defaults are written.
  Temporary file-access errors or a failed backup leave the existing file untouched.
- With the web disk cache off, all web wallpapers share one temporary browser
  profile. Upstream uses one per wallpaper. With it on, there is one per display,
  span or duplicate layout.
- `WebBrowser=cef` is accepted but runs on WebView2.
- The updater only uses the repositories compiled in through `LIVELY_UPDATE_REPO`
  and `LIVELY_UPDATE_REPO_BETA`. It refuses upstream's repository and any release
  without a SHA-256 digest. Scheduled and manual update checks run off the core's
  main thread, and cancelling a release-channel switch stops the switch end-to-end.
  Debug and Store builds do not update themselves.
- Create and Edit use the [preview protocol](../crates/lively-core/PREVIEW_PROTOCOL.md).
  Files are staged beside the destination, so publishing is a rename.
- `offers.rs` of the interface downloads the built-in wallpapers that are not in the package,
  each only when the user asks for it. The list with sizes and SHA-256 values is
  `bundle/wallpapers/download.json` in the package, with a small picture of each beside it. The
  library shows them behind the installed ones. One is not offered if it is in the library, if
  `WallpaperBundleVersion` says that upstream brought it, or if the user removed the offer
  (`HiddenWallpapers.json` in the data folder). A file is downloaded over 16 connections once
  requested, unpacked beside the library, and added by renaming so a half-written wallpaper is
  never seen.
- `rpc_generated.rs` and the resources are generated by `crates/lively-core/scripts/`.

Developer switches: `--no-desktop` opens ordinary windows and leaves the tray,
taskbar and startup entry alone. `--data-dir` and `--ipc-pipe` choose the profile
and pipe. `--no-desktop` alone still uses the default data folder, so always add
`--data-dir`. A core with its own `--data-dir` on the real desktop has a tray icon, but registers
no startup entry and shows no message boxes. `--virtual-displays <json>` and `--persistent-web-profile` need
`--no-desktop`.

Where the settings say mpv (their default, shown as "Rustly"), Rustly's own player shows videos,
GIFs and pictures. `native_factory.rs` gives a wallpaper to mpv only when it has mpv arguments, a
`portable_config` or a property that the player lacks, when the player cannot load the file, and
for online videos if the settings send them to a video player.
mpv is not in the package. `mpv_download.rs` fetches mpv's own release once, and the C++ runtime
it needs from Microsoft, checks both against the sizes and SHA-256 values in
`plugins/mpv/download.json` and keeps them in the profile under `plugins/`. Until then Rustly's player shows the wallpaper, and mpv takes over when it is there.

### lively-desktop

Displays, the desktop layer, input forwarding and playback rules. The core drives
it through `lively_desktop::contract`.

- Message `0x052C` asks Progman to create the wallpaper layer. On the classic
  desktop, wallpapers are children of a WorkerW. On the raised desktop (Windows 11
  24H2) they are layered children of Progman, below the icons. The style
  `WS_EX_NOREDIRECTIONBITMAP` on Progman tells the two apart.
- On the raised desktop a player's window must change its size when it is attached. If it already
  has the size of the display, the compositor needs about 1.5 times as much for each frame. The web
  player's window is therefore one pixel taller than its page until then.
- When WorkerW disappears, the raised desktop reattaches the windows. The classic
  one closes the wallpapers, rebuilds the layer and restores them. The event hook
  is installed again after each rebuild.
- `TaskbarCreated` also arrives after a DPI change. It counts as an Explorer
  restart only when Explorer's process id changed.
- The audio display setting applies to every pause algorithm. Upstream ignores it
  in the foreground and game mode algorithms.
- Raw input is registered only while a wallpaper or screensaver uses it.

### lively-gallery

The online gallery client. Sign-in exists only in debug builds, as in upstream.
Upstream's API address is plain HTTP. The token file is protected with DPAPI and
can be read by upstream.

### lively-ml

Depth estimation with RTen, a model runtime in Rust that is part of the interface
program. Its depth values differ from ONNX Runtime's by at most 0.000002 of the full
range. RTen does not read the `Resize` nodes of the model's old file version, so
`onnx.rs` updates them in memory. The model comes from upstream's `lively-ml-models`
releases, which publish no separate checksum.

### lively-player-media

Video through Media Foundation or libVLC, and pictures through WIC.

- `d3d11.dll` is pinned in memory. libVLC 3.0.21 unloads it too early and crashes
  on close.
- libVLC snapshots use a temporary player with software decoding, because
  snapshots of hardware-decoded video come out green.
- Input that ends before any picture appears is reported as a failure.
- The hardware decoding setting also reaches libVLC, unlike upstream.
- Exit codes: 87 bad arguments or libVLC failure, 126 plugin missing, 1 other errors.

Rustly's own player (`src/native/`):

- **Reading:** `lively-ffmpeg.dll` (`scripts/ffmpeg/`, built by the workflow of that name) reads
  the file and decodes on the graphics card if that knows the format. Without the DLL, Windows'
  own decoders do it. If the card has no decoders at all, as in a virtual machine, or a decoder
  refuses the card, pictures are decoded in memory and drawn by the shader. A card below DirectX
  level 10 is not used at all; Windows then draws on the processor. With
  `LIVELY_PLAYER_GRAPHICS=software` the player leaves the graphics card alone; the tests use that
  as such a card.
- **Picture:** one thread decodes a picture, sleeps until it is due and draws it into a swap
  chain of the size of the window. With `--outputs N` (used for duplicate native video across
  displays), one decode thread drives all windows and shares one swap chain per unique
  `(size, output)` pair via DirectComposition. One shader (`filter.hlsl`) does everything at once:
  the place and the size (`scale.rs` tells it which points to read), colours, HDR, `deband` and
  `sharpen`. The desktop compositor can scale and convert as well, but needs about twice the
  processor and graphics card for it. A test keeps the compiled shader up to date.
- **Start:** a graphics driver can need 0.3 seconds to load. `preview.rs` calculates
  the first picture without it, as the shader would draw it. A layered window that nobody sees
  hands it to the compositor, which needs no graphics device. The compositor must have its picture
  before the window of the player shows it, or one frame is black. That picture stands until the card is
  ready, and then the video starts. After 100 pictures the player gives back the memory that only
  the start needed. HDR, `deband`, `sharpen` and quarter turns wait for the card.
- **Sound:** a thread and an audio stream exist only while sound can be heard. Windows gets two
  seconds in advance, so the thread wakes about once a second.
- **Pause:** nothing runs. After ten seconds the player gives back the graphics card and the
  decoder. The compositor keeps the last picture, as at the start; playing again takes a few tenths of a second.
  Another size of the window or another property needs the decoder again for ten seconds.
- **GIF:** each frame is decoded when it is due, by a small decoder of its own that shows the same
  as Windows' in half the time. The compositor gets the part that changed, without the graphics
  card's driver. The window's own thread waits for the next frame.
- **Pictures:** the window draws the file once and keeps nothing.
- **HDR:** a compute shader measures how bright each picture is, and `hdr.rs` fits that to the
  screen with the formulas of the mpv that `download.json` names. On a normal screen the colours
  of BT.2020 are brought closer together in the same way. A screen in HDR mode gets PQ values,
  fitted to its brightness (`target`) or unchanged (`source`, `source-dynamic`).
- **Subtitles:** the player shows none, but mpv, the original's player, does. With
  `--subtitles-by-mpv` it refuses a video whose default or forced subtitles mpv would show, and
  the core starts mpv. For a subtitle file with the video's name the core does so at once. Until
  mpv has been fetched, the video plays without subtitles.
- **Properties:** sliders and checkboxes of `LivelyProperties.json` with mpv's names and ranges:
  volume, speed, colour, the place of the picture (`panscan`, `video-zoom`, `video-pan-x` ...,
  `video-rotate` in quarter turns), `deband...`, `sharpen` and `audio-delay`. `sharpen` works as
  in mpv's older output `gpu`; its present one takes the property and ignores it.
- **Start and end:** the system libraries for video, sound and drawing are loaded when they are
  first needed (`build.rs`). At the end the process ends itself at once, because the graphics
  driver can take seconds to be closed properly.
- `tests/native_compare.rs` measures both players side by side: cost, start, colours, sharpness,
  loops, HDR and the options. It needs an `mpv.exe`, so it only runs when it is asked for.

### lively-player-web

One process hosts all web wallpapers. The [README](../crates/lively-player-web/README.md)
describes the protocol.

- Wallpapers share an environment if data folder, browser flags and colour scheme
  match. Others get a subfolder, because WebView2 refuses mixed options.
- `--process-per-site` lets copies of one wallpaper share a renderer.
- On a temporary profile, local pages share a browser without a network process, component
  downloads, background networking, sync, default apps, first-run work or a shader cache on disk.
  Websites and kept profiles never do.
- A paused page is replaced by a still picture, then hidden, muted and suspended. When media
  pausing is enabled, only `<audio>` and `<video>` elements that were playing before pause are
  resumed.
- Both `lively-player-media` and `lively-player-web` enable Windows EcoQoS (`ProcessPowerThrottling`)
  on startup so background playback can run on efficiency cores.
- Never give WebView2 a `\\?\` path. The page loads, but its other files fail silently.
- Only `http`, `https` and `mailto` links open outside the wallpaper. Upstream
  could start a local program through a `file:` link.

### lively-screensaver

`Lively.scr`. It has its own entry point and does not use the Rust runtime, which
keeps the file at about 11 KB. Keep new dependencies out of it.

### lively-shell

Tray icon, menu, taskbar themes, startup entry, logging and system messages.

- The tray window reserves messages `WM_APP+0x150` to `WM_APP+0x160`.
- The next start removes a dead tray icon using the previous run's saved callback
  window. Upstream removes the icon on normal exit through `Systray.Dispose`.
- Work for `ReleaseInstance` and `EndSession` must finish inside the handler.
  Windows may end the process right after it.
- Taskbar themes work only below build 10.0.22621.1343. The UI has a copy of this
  rule; change both.
- The dark menu uses undocumented `uxtheme.dll` ordinals 135 and 136.
- Each run writes its own log, which rolls over at 50 MB. Four older logs are kept.
- `examples/wiring.rs` shows how the parts fit together.

### lively-sysinfo

Hardware readings, audio capture and now-playing. The network reading uses the
adapter with the best default route, unlike upstream. A PC without GPU counters
reports zero GPU use.

### lively-ui

The Slint window. One thread runs requests in order and another receives core
events; nothing polls.

- `build.rs` compresses the languages in `resources/` into the program.
- Text that upstream does not have is in `localization::TEXTS`, not in the
  locale files.
- `settings_wire.rs` is generated by `scripts/generate_settings_wire.py`.
- The idle delay is minutes in the model and a list index on the wire.
- Moving the library to an overlapping folder is refused. A failed copy is undone.
- Slint allows one platform per process, so window tests run in child processes.
- Slint's text library comes from `third_party/icu_segmenter`: the same words for Thai, Chinese
  and similar scripts in half the size. `third_party/resvg`
  draws the icons and nothing else of SVG. Their READMEs say what differs and how to update them.

### lively-watchdog

Ends leftover programs of others (mpv, VLC, program wallpapers) and restores the desktop
after the core dies. It keeps
process handles, because a process id can be reused. It ends only a UI that this
core started; upstream ends any process with that name. `LIVELY_WATCHDOG_ACK=1`
makes it answer each command, for tests.

## Differences from upstream

The rewrite differs from upstream on purpose in these points. Faults of upstream that it does not repeat are in
[PARITY.md](PARITY.md#upstream-bugs-not-to-copy).

| Difference | Reason |
|---|---|
| Three built-in wallpapers come with the installer. The library offers the other nine and downloads each one when it is asked for. | The installer is about 32 MB smaller, nobody stores wallpapers they never use, and an update never carries wallpapers again that the user has. |
| Rustly's own player shows videos, GIFs and pictures. mpv is downloaded when a wallpaper needs it. | It starts faster and needs less memory and processor time, and the installer is about 18 MB smaller. |
| Duplicate native video wallpapers share one decoder process (`--outputs N`) and share one swap chain per matching output. | Avoids decoding the same video once per monitor. |
| Background media and web players request Windows EcoQoS (`ProcessPowerThrottling`). | Lets Windows schedule background wallpaper playback on efficiency cores. |
| A video that has been paused for ten seconds is closed and opened again later. | A covered wallpaper then needs neither the graphics card nor its memory. |
| In the duplicate layout, "per display" pauses only the covered copy. Upstream pauses all copies. | The setting does what it says, and the screen in use keeps its wallpaper. A video or an animated picture that was paused goes on where the other copies are, so all show the same again. Web pages just go on. |
| The first time the window closes, a large notice in the middle says for one second where Rustly is. Upstream plays an animation of four seconds. | It cannot be missed and does not hold anybody up. |
| Customise saves each change at once, not when the panel closes. | A crash loses nothing. |
| When the uninstaller asks whether to delete the data folder, No is preselected. Upstream preselects Yes, and answers No only when silent. | A quick Enter must not delete the user's wallpapers. |
| The interface keeps upstream's top bar and improves on it: rows `LOOK-01` to `LOOK-16` of the checklist say in what. | Common actions take fewer presses, and nothing has to be searched for. |
| Updates, Help, About and the themes are in the list of the settings, not in the navigation and an overflow menu. The update badge is on the settings button. | One place instead of three. The top bar keeps what is used daily. |
| The window draws its own caption buttons from Windows 11 on. Windows still handles the presses, so snap layouts work. | The search box and the buttons share one bar of 48 pixels, and the buttons follow the app's theme. |
| Subscription and promotion parts of the Store version are left out. | Everything in the app is free. |
| Core, interface and players refuse DLLs that other programs load through window hooks. | Overlays of audio and graphics tools are such DLLs. That of Nahimic ended the interface now and then with a stack overflow. Programs that Lively starts are not affected. |
| Saving a file waits up to a second while another program has it open. | A virus scanner that reads a settings file at that moment would otherwise lose the change. |
| Closing the interface during an app update does not ask. | The core does the download, so it goes on. |
| The core looks at the pause rules when Windows reports a changed window, and at most once per `ProcessTimerInterval`. Upstream looks twice a second all the time. | Nothing wakes the core while nothing changes, and a wallpaper pauses sooner. Every ten seconds the core looks anyway. |
| The watchdog runs only for wallpapers that are programs of others. Upstream starts it with the first wallpaper. | Rustly's own players clean up after a crash themselves, which saves a process. |
| The core listens to the mouse and the keyboard only while a wallpaper runs that reacts to them. Upstream always does. | Moving the mouse costs nothing while a video or a picture is shown. |
| The chosen idle delay is stored in minutes. Upstream stores the position in the list. | In upstream, a choice of 10 minutes became 5. |
| The Windows version check for taskbar themes includes the update revision. | .NET always reports revision 0, so upstream's check for 22621.1343 lets later revisions pass. |
| The gallery address uses HTTPS. The server's name no longer exists (2026-12-22), so the gallery finds nothing in upstream either. | Sign-in tokens must not travel unencrypted. |
| Web wallpapers get one frame of zeros when the sound stops. | Visualizers would otherwise stand still at the last values. |
| The browser of local web wallpapers downloads no component updates while its profile is a temporary one. | Every start would download and unpack them again, only to throw them away. |
| Forwarded keys carry their real extended-key bit. Upstream marks every key as extended. | Pages would get an empty `KeyboardEvent.code` for letters. |
| A packaged app keeps temporary WebView2 data in its own `temp\CEF`, not in `%TEMP%`. | Windows 10 does not redirect `%TEMP%`, so uninstalling the package would leave it behind. |
| The app has its own data folder, pipe and Run value by default. | The rewrite and an installed upstream can run side by side. |
| The Help, About, source code, and installer links lead to this project's repository (with upstream attribution preserved). | Its bugs and community questions must not be reported to upstream, and disabled repository tabs (such as GitHub Discussions) are avoided in favour of working destinations. |
| The app is called Rustly and has a logo in other colours. Programs, commands, data folder, startup entry and the names in wallpapers stay Lively's. | It is a fork, not the original. With the old names, setup can take over an installed original, and wallpapers, shortcuts and scripts made for Lively work. |
| Updates come from this project's repository. | A build of this project must never install upstream over itself. |
| The Updates page shows the notes of this project's releases, fetched from GitHub, on a page without scripts. | Upstream's page lists the changes of another app. |
| Animated WebP becomes `.mp4`. Upstream makes `.webm`. | Windows can encode H.264, so no ffmpeg program is needed. |
| `WebBrowser=cef` runs on WebView2. | One web engine and one host process serve all pages. |
| The network reading uses the adapter with the best route. | .NET orders the adapters differently at each start, so upstream may show an idle one. |

## Environment variables

| Variable | Purpose |
|---|---|
| `LIVELY_DATA_DIR` | data folder |
| `LIVELY_WEB_PLAYER`, `LIVELY_MEDIA_PLAYER`, `LIVELY_WATCHDOG`, `LIVELY_UI` | path of that program |
| `LIVELY_MPV`, `LIVELY_VLC`, `LIVELY_LIBVLC_DIR` | mpv, VLC and the libVLC folder; default is under `plugins/` |
| `LIVELY_MPV_DOWNLOAD` | another `download.json` for mpv |
| `LIVELY_MEDIA_CONVERT_FORCE_CPU` | `1` converts animated pictures without the GPU |
| `LIVELY_UI_TEST_PIPE` | pipe the UI connects to; the core sets it for its own UI |
| `LIVELY_PLAYER_GRAPHICS` | `software` keeps Rustly's own player off the graphics card |
| `LIVELY_UPDATE_LOOPBACK_URL` | local update server; needs the feature `test-loopback-updater` |

`LIVELY_WEB_TEST_*` are fault switches that work only in debug builds of the web player.
So do `LIVELY_TEST_BUNDLE_DIR`, `LIVELY_TEST_SPLASH` and `LIVELY_PREVIEW_TIMEOUT_MS` in
the core and `LIVELY_CHANGELOG_URL` in the UI.
