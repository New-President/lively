# Checks for a person

Every row in [PARITY.md](PARITY.md) is proven by a test or a script. The scripts compare pixels,
windows, sound levels and process ends, but they cannot say whether something looks or feels right.
This short tour is for that. Nothing in PARITY.md waits for it.

Use a spare account or a test machine, or run a copy with its own data. Close an installed Lively
first; quit the copy by its tray icon:

```powershell
pwsh -File scripts/run-isolated.ps1 -PackageDirectory '<staged-dir>' -ShowUi -Desktop
```

## 1. Interface (5 minutes)

1. Open every page and every settings group. Texts are readable, nothing overlaps or is cut off.
2. Move, resize, maximise and close the window. It follows without flicker and opens again where
   it was.
3. Switch between light, dark and an own picture as the theme. Texts stay easy to read.
4. Hover over the library. The previews start quickly and run smoothly.

## 2. Wallpapers (5 minutes)

1. Set a video, a picture, a GIF and a web page. Each appears without a black or white flash.
2. Open a full-screen program and close it. The wallpaper stops and goes on where it was.
3. Open Customise on a web wallpaper and move the sliders. The wallpaper follows at once.
4. Play a video with sound and change the volume.

## 3. Real hardware (when available)

The scripts use virtual displays, a virtual battery and virtual sound outputs.

1. Unplug a monitor and plug it in again.
2. Run on battery with the battery rule set to pause.
3. Switch the sound output while a visualiser wallpaper runs.
4. Use a pen or touch screen on the interface.
