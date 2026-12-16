# Lively in Rust: architecture

The C# code in `src/` is the reference for behaviour. `crates/` replaces it.
`src/` stays until every row of `docs/PARITY.md` is verified.

## Processes

| Process | Crate | Lifetime |
|---|---|---|
| `Lively.exe` | lively-core | always |
| `Lively.Watchdog.exe` | lively-watchdog | always, blocked on a pipe read |
| `Lively.Player.Web.exe` | lively-player-web | only while a web wallpaper is set; one process hosts all of them |
| `Lively.Player.Media.exe` | lively-player-media | only for WMF / libVLC video |
| `mpv.exe` | third party, GPL | only for mpv video, controlled over its JSON pipe |
| `Lively.UI.exe` | lively-ui (Slint, Fluent style) | only while the window is open |

The core is two crates. `lively-desktop` handles windows and monitors: displays,
the desktop layer, input forwarding and playback rules. `lively-core` handles
everything else and drives it through `lively-desktop::contract`.

Core and UI talk through `lively-ipc`: the upstream `.proto` services over a
named pipe limited to the current user. Core and players exchange one JSON
`IpcMessage` per line on stdin/stdout, with the same field names and enum
numbers as upstream.

## Performance budget

Target: at least 90% less than the upstream baseline in `bench/results/`,
on the same wallpaper, monitors and settings.

Measured cause of upstream's cost: every web player runs its own
`HardwareUsageService`. Each second it lists every instance of the `GPU Engine`
counter category and builds new counter objects for each, once per monitor.

Rules:

1. One sampler for the machine, owned by the core. It holds one open PDH query
   with wildcard counters and collects once a second. Players never sample;
   they receive `lsp_perfcntr`.
2. No subscriber, no work. Sampler, audio capture and now-playing run only
   while an unpaused wallpaper asks for them.
3. Web wallpapers share one host process, and one WebView2 environment when
   their options allow it, so there is one browser and one GPU process.
4. No polling where Windows has an event. Where upstream polls (playback
   rules), do the cheap check first and skip work when nothing changed.
5. Anything that changes what the user sees (frame cap, mirroring one render to
   identical monitors) is a setting, off by default, and is benchmarked and
   reported separately from the default configuration.

Benchmark with `bench/measure.ps1`. Never quote a number that is not in
`bench/results/`.

## Compatibility

Existing users keep their data. These load unchanged and are written in the
form upstream reads: `Settings.json`, `WallpaperLayout.json`,
`ScreenSaverLayout.json`, `AppRules.json`, `LivelyInfo.json`,
`LivelyProperties.json`, `.zip` wallpaper packages. Unknown JSON fields survive
a load and save. Command line verbs and options match `CommandlineArgs.cs`.
The JavaScript API (`livelyPropertyListener`, `livelySystemInformation`,
`livelyAudioListener`, `livelyCurrentTrack`, `livelyWallpaperPlaybackChanged`)
keeps its names, arguments and JSON field names.
