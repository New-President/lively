# Status of the Rust rewrite

The rewrite is measured against upstream Lively Wallpaper 2.2.1.0. The state of each row is in
[PARITY.md](PARITY.md), and the proof for it in [PARITY_VERIFIED.md](PARITY_VERIFIED.md).

## Done

- All programs exist and work together: core, interface, command line, media and web players,
  watchdog and screensaver. [ARCHITECTURE.md](ARCHITECTURE.md) describes them.
- The interface was redesigned from upstream's. What it does better is in the rows `LOOK-01` to
  `LOOK-16`, each with a test that uses the window.
- Every row of PARITY.md is verified, except `DESK-06` (Windows 7), which was dropped. The checks
  in virtual machines need no person: [RUST_BUILD.md](RUST_BUILD.md) lists them.
- Three official wallpapers are installed. The library offers the other nine, each with a
  download button.
- Videos play in a player of our own. mpv is fetched only for wallpapers that need it.
- Files, commands, messages and the JavaScript API of upstream work unchanged.
- `scripts/package.ps1` stages the app and `installer/` builds the Setup program from it. The
  programs need no Microsoft C++ runtime. mpv does; it is fetched together with it.
- The installer is 93 % and the installed files are 90 % smaller than upstream's:
  [SIZE_REPORT.md](../installer/SIZE_REPORT.md).
- `scripts/package-msix.ps1` builds an MSIX package.
- The owner did the tour of [MANUAL_CHECKS.md](MANUAL_CHECKS.md) on 2026-12-26, and what they
  reported is fixed. Touch and pen were not tried: there was no such screen.
- The C# source was removed from this branch. It is on `old-lively`.

- Version 3.0.0 is [released](https://github.com/New-President/lively/releases/latest).

## Open

- The last full run of all checks on the released build. Builds of the days before passed them.

## Performance

- The goal was at least 90 % better than upstream in each measured value. The newest full
  comparison ran on the morning of 2026-12-25: [RESULTS.md](../bench/RESULTS.md). The owner has
  seen it and accepted the lines below 90 %.
  - Met: processor time, memory and wake-ups while idle; processor time and wake-ups while
    paused; start, opening the interface, a filled library, commands, installer, installed size,
    app data.
  - Close: importing a picture (89.5 %), memory in use of a playing video (89.3 %), allocated
    memory of a paused video (89.6 %).
  - Not met: a playing video (50 to 80 %), switching to a video (80 %), a playing web wallpaper
    and showing it, the interface beside one, the memory of a paused one, counts of threads,
    handles and processes. WebView2 alone is above the limit in the lines of web wallpapers.
  - Power has no percentage: the meter counts the whole PC. The original draws clearly more
    while a web wallpaper is paused, because it keeps drawing. No saving was found in the other
    states, and with a playing web wallpaper the rewrite drew 38 W against 34 W. The cause of
    that is unknown; three runs per app are too few to call it certain.

## Known limits

- Windows 10 version 1903 or later, x64 only. Windows 7 was dropped (`DESK-06`): the Rust
  toolchain and Setup both need Windows 10.
- Web wallpapers need the WebView2 runtime. Setup installs it if it is missing.
- The two VLC players are offered only while a VLC is in `plugins/vlc`. Packages leave VLC
  out, as upstream's releases do. `package.ps1 -IncludeVlc` adds it.
- Taskbar themes work only below Windows build 22621.1343.
- Depth wallpapers are computed on the CPU. DirectML gave results that differ too much from
  upstream's.
- The gallery is empty: upstream's server name no longer exists (checked 2026-12-22), so
  upstream's gallery is empty too. Its tests use a local server. Sign-in exists only in debug
  builds, as in upstream.
- The app updates itself only if the build names an update repository. Store builds never do.
- Only upstream's publisher can sign an MSIX package that updates the Store app.
- `HW-05` was checked once and has no check that can be repeated.

## Next steps

1. Run all scripts in `scripts/vm/`, all Sandbox scripts and the tests that are ignored by default
   on the released build. If one finds a fault in the app, fix it and release 3.0.1.
2. Decode a video once when several monitors show it, Windows' power-saving
   hint for the player, a safer mode after repeated crashes of a graphics driver, and a fade
   between wallpapers that can be turned off.
