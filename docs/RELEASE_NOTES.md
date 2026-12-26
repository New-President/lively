Rustly Wallpaper is a fork of Lively Wallpaper, rewritten in Rust. It does everything that version 2.2.1.0 of the original does, starts in
0.04 seconds instead of 2.5, and takes up less than 1 MiB of memory while idle.

**Install:** download `rustly_installer.exe` below and run it. You need Windows 10 version 1903 or later, 64-bit.
The installer is not signed, so Windows may warn you: choose *More info*, then *Run anyway*.

- An installed original from GitHub is replaced. Your wallpapers and settings stay.
- The Microsoft Store version is a separate app. Close it and turn off its start with Windows before you use this one.

**New in 3.1.2**

- Native picture wallpapers now render through a DirectComposition surface so they remain visible on Windows 11 24H2+ raised desktop layers.
- Moving the wallpaper folder now migrates nested screensaver layouts and disconnected-monitor entries transactionally with rollback on failure.
- Shared duplicate native video playback now preserves mpv subtitle/fallback handoff across all displays, supports per-monitor pause/resume and partial close, and keeps paused slider adjustments responsive.
- Manual update checks run off the core's main thread with coalescing, and cancelling a release-channel switch stops it end-to-end across lookup, download, verification and launch.
- Fixed the Help page Community link to point to GitHub Issues, isolated download-progress updates to the active library tile, and guarded WebView2 media resume against restarting ended media.
- Re-verified whole-app Windows Sandbox benchmarks with 70-point desktop pixel validation for picture wallpapers.

**New compared to the original**

- A redesigned interface with a search box in the top bar and all settings in one place
- All twelve official wallpapers. Nine of them are downloaded only when you want them.
- In the duplicate layout, only the screen that is covered pauses
- 14 MiB to download instead of 208

**Good to know**

- The online gallery is empty, because the server of the original no longer answers.
- Taskbar themes work only below Windows build 22621.1343, as in the original.
- Touch and pen were not tested on a real screen.

All measurements, also the ones that are not better, are in
[RESULTS.md](https://github.com/New-President/Rustly/blob/lively-rs/bench/RESULTS.md).
