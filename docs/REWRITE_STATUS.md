# State of the rewrite

The rewrite does everything that Lively Wallpaper 2.2.1.0 does, and is
[released](https://github.com/New-President/lively/releases/latest). [PARITY.md](PARITY.md) lists each behaviour with
its check. Only Windows 7 was dropped.

## Known limits

- Windows 10 version 1903 or later, 64-bit x86 only.
- Web wallpapers need Microsoft's WebView2. Setup installs it where it is missing.
- The gallery is empty, as in the original: the name of its server no longer exists (checked on 2026-12-22). The tests
  use a server of their own.
- Taskbar themes work only below Windows build 22621.1343, as in the original.
- Depth wallpapers are calculated on the processor. The graphics card gave results that differ too much from the original's.
- The two VLC players are offered only while a VLC is in the folder `plugins/vlc`, as in the original's releases.
- Only upstream's publisher can sign an MSIX package that updates the app of the Microsoft Store.
- The Updates page shows the original's list of changes, not this project's.
- Touch and pen were never tried on a real screen.

## Speed

The goal was to be at least 90 % better than the original in every measured value ([RESULTS.md](../bench/RESULTS.md)).

- **Reached:** processor, memory and wake-ups while idle; processor and wake-ups while paused; start, opening the interface,
  commands; the size of the installer, the installed files and the app data.
- **Nearly reached (89 %):** the memory of a playing video, importing a picture.
- **Not reached:** a playing video (50 to 80 %) and switching to one (80 %); web wallpapers while they play, where WebView2
  alone is above the limit; the numbers of threads, handles and processes.
- **Not known:** with a playing web wallpaper the PC drew 38 W with the rewrite and 34 W with the original. Three runs per
  app are too few to tell whether that is chance.

## Ideas for later

- Decode a video once when several screens show it
- Tell Windows that the player may run on the processor's economical cores
- Start more carefully after the graphics driver has crashed several times
- A fade between wallpapers that can be turned off
- A gallery of its own
