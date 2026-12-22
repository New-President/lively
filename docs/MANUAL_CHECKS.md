# Manual parity checks

These **7 sessions** cover the **49** open rows in [PARITY.md](PARITY.md) that
genuinely require human visual/audio judgment, interactive Windows OS prompts,
or physical hardware. The other open rows are automated and tracked in
[AUTOMATED_CHECKS.md](AUTOMATED_CHECKS.md) (`DESK-06` for Windows 7 was dropped
by project decision).

Run one session at a time and record what you observe for each row. If a
control, fixture, or hardware setup is unavailable, record the row as blocked.

## Test setup

Stage the Rust build using [RUST_BUILD.md](RUST_BUILD.md). Use copies of sample
media and wallpapers. For isolated UI sessions (Sessions 1–2), run from the
repository root in PowerShell 7.2 or later with `$package` set to the staged
Rust directory:

```powershell
pwsh -File scripts/run-isolated.ps1 -PackageDirectory $package -ShowUi
```

To reopen just the UI against the same isolated core, set the profile and pipe
printed by the launcher in a second PowerShell window:

```powershell
$env:LIVELY_DATA_DIR = $profile
$env:LIVELY_UI_TEST_PIPE = $pipe
$env:LIVELY_UI_TEST_LIBRARY = Join-Path $profile 'Library/wallpapers'
& (Join-Path $package 'Lively.UI.exe')
```

For desktop, session, hardware, Windows 10 taskbar, and interactive installer
sessions (Sessions 3–7), use a disposable Windows account, VM snapshot, or
dedicated test machine so your live profile is untouched.

---

## 1. Core UI visuals, layout, animations & RTL (12 rows)

Prepare an isolated Rust profile with one animated-preview library tile, a bright
picture, a dark picture, a customisable web wallpaper with a colour control, and
three displays (or virtual layout with negative coordinates) where noted.

1. **UI-02** Drag, minimise, maximise, and close using the custom title bar. Confirm the custom title bar and Mica backdrop render cleanly and every window action works.
2. **UI-62** Launch a fresh isolated profile with bundled content staged. Confirm the topmost 300 × 300 splash has no taskbar button, shows a busy bar, appears at once and fades out in about half a second.
3. **UI-10** Apply a wallpaper for the first time on the fresh profile, then apply another and reopen the UI. Confirm the teaching tip visibly points at the Control Panel button once and never returns.
4. **UI-09** Apply and close wallpapers across Per Display, Span, and Duplicate arrangements and hover the Control Panel button. Confirm the active count, `"N active wallpapers"` tooltip, and short bounce animation (suppressed in Duplicate mode).
5. **UI-32** Open Control Panel > Wallpaper with three monitors positioned above and left of primary. Confirm the display map visually matches the physical arrangement with numbers, previews, primary pin, and hover tooltips.
6. **UI-36** Hover the animated library tile, turn UI animations off in Settings > General, and hover again. Confirm `UIMode` switches to Lite and the hover animation visibly stops.
7. **THEME-02** Switch `ApplicationTheme` across System, Light, and Dark while toggling Windows Light/Dark mode. Confirm the window palette visually matches each setting and follows Windows in System mode.
8. **THEME-14, THEME-15** In Appearance, select Default, then add and select the bright and dark custom pictures in turn. Confirm Default shows plain Mica with no image, and each custom picture sits behind a translucent overlay keeping text readable.
9. **L10N-08** Select Arabic, Persian, and Hebrew in turn and inspect every main and Settings page. Confirm letters join properly, mixed-direction text reads in the right order, and the window keeps its unmirrored layout.
10. **PROP-28, PROP-29** Open a colour control in Customise. Confirm the picker has a colour field, a hue slider and hex input, with no alpha control. Use the eyedropper over another application: confirm the cursor readout shows `rgb(r, g, b)`, left-click selects, and cancelling leaves both the colour and the underlying window untouched.

---

## 2. Live external web & hardware media keys (4 rows)

Prepare an isolated Rust profile with WebView2, a Shadertoy view URL, a short
embeddable YouTube URL with audio, and a separate desktop music player.

1. **WEB-03** Apply the Shadertoy view URL. Confirm the shader runs embedded, muted, and with its GUI hidden.
2. **WEB-04** Apply the YouTube URL and let it finish. Confirm it autoplays, loops without player controls, and loads with no referrer error.
3. **WEB-17** Pause wallpapers while the YouTube video is audible. Confirm both video frames and audio pause together.
4. **WEB-06** Play music in the separate player while the video page wallpaper runs and press physical keyboard media keys. Confirm the separate player responds and the web wallpaper does not hijack media keys.

---

## 3. Desktop/tray visuals & real session lifecycle (11 rows)

Prepare a normal Rust run on a disposable Windows 11/10 test machine or VM with
a moving video wallpaper (WMF), a visible desktop icon, a second monitor (or
unlocked taskbar for edge checks), and a single-monitor setup for screensaver preview.

1. **PLAY-04** Apply a picture and then a video wallpaper. Confirm neither player window visibly flashes on screen before attaching to the desktop.
2. **DESK-01** Inspect the desktop on Windows 10 and Windows 11. Confirm wallpaper motion renders cleanly behind desktop icons.
3. **TRAY-22** Switch between Light, Dark, and System (toggling Windows app mode) and open the tray menu. Confirm menu colours visibly match Light/Dark.
4. **TRAY-23** Move the taskbar to each screen edge (on Windows 10 / multi-monitor setup) and open the tray menu. Confirm it opens away from the nearest screen corner on the same display.
5. **UI-61** Toggle the display grid overlay from Diagnostics and move a window across displays. Confirm click-through tiles sized by `ProcessMonitorGridTileSize` turn red under the window at `ProcessTimerInterval`.
6. **PAUSE-04, DESK-15** Lock the Windows session (`Win+L`) and unlock; check player logs for pause on lock. With lock-screen restart off, end the wallpaper player in Task Manager, lock, and unlock; confirm the dead wallpaper restarts ~1 second after unlock.
7. **START-14, PLAY-13** Log off Windows with the video wallpaper running and sign back in. Confirm the logs show the core closing the player and restoring the desktop orderly (player did not self-exit) and no leftover player window appears.
8. **SCR-16** Configure idle screensaver with fade-in enabled and wait without touching input. Confirm the display fades smoothly to black over ~10 seconds, then the black layer fades out over ~0.5 seconds as the saver appears.
9. **SCR-24** Register the staged Rust screensaver on a single-display system and open Windows Screen Saver Settings. Confirm the preview box shows a spinning Lively icon and closes cleanly when the dialog closes.

---

## 4. Screensaver lock on resume (2 rows)

Prepare a normal Rust run in a disposable account with a password/PIN and the
default 5-second `ScreensaverGracePeriod`.

1. **SCR-21, SET-64** Enable `ScreensaverLockOnResume`. Start the screensaver and stop it once before 5 seconds and once after 5 seconds; confirm only the later dismissal locks the workstation. Turn `ScreensaverLockOnResume` off and repeat; confirm neither dismissal locks the session.

---

## 5. Physical hardware: audio, battery, RDP & multi-monitor (10 rows)

Use physical hardware (or dual-output audio, battery-powered laptop, real RDP
client, and two physical monitors at 100% and 150% DPI scaling).

1. **APP-06** Apply an audio-playing program wallpaper and adjust wallpaper volume. Confirm the program's Windows mixer session follows the setting and output loudness changes audibly.
2. **AUD-06, SET-82, AV-03** With two physical audio outputs playing distinct test tones and a visualizer wallpaper running: select the non-default output in Wallpaper settings (`VisualizerAudioDeviceId` updates and visualizer follows it), then select Default and switch the Windows default output between devices (capture restarts and follows the new default).
3. **PAUSE-07** On a charged test laptop with `BatteryPause` set to Pause and an animated wallpaper running, unplug AC power and plug it back in. Confirm the wallpaper pauses on battery and resumes on AC.
4. **PAUSE-06** On a host with `RemoteDesktopPause` set to Pause, connect via Remote Desktop from a separate client and disconnect. Confirm player logs record pause on connect and resume on disconnect.
5. **DISP-01, DISP-05, WEB-21, DISP-16** On a desktop with two physical monitors set to 100% and 150% scaling (secondary to the left of primary) and a `window.devicePixelRatio` web fixture:
   - Unplug and reconnect the secondary monitor with Control Panel > Screensaver open (`DISP-01`: display map and previews remove and restore it).
   - Apply one wallpaper per display (`DISP-05`: both fill exact physical bounds at mixed DPI; `WEB-21`: each wallpaper reports its display's `devicePixelRatio` while standalone preview uses window scale).
   - Change resolution and move the secondary display to the opposite side in Windows Display Settings (`DISP-16`: existing wallpapers reposition and resize cleanly).

---

## 6. Windows 10 visual taskbar theming & unlock (6 rows)

Prepare a normal Rust run with a disposable profile on a Windows 10 test machine
or VM, using a high-contrast background and a mostly solid-colour wallpaper.

1. **TASK-04, TASK-05, TASK-06** In Settings > System, select Clear, Blur, and Fluent in turn. Confirm Clear is fully transparent, Blur softens what is behind the taskbar, and Fluent applies acrylic.
2. **TASK-08, TASK-09** Select Wallpaper and Wallpaper (fluent). Confirm both tint the taskbar with the wallpaper's average colour and Fluent applies a more translucent acrylic tint.
3. **TASK-13** With a taskbar theme active, lock and unlock the Windows 10 session. Confirm the taskbar resets and reapplies the theme cleanly.

---

## 7. Interactive installer wizard & MSIX Store consent (4 rows)

Prepare clean VM snapshots for the built Rust Inno installer (and a signed MSIX
VM for `PKG-06`).

1. **INST-06, INST-07** Walk the interactive Inno Setup wizard in English and a second listed language. Confirm the chosen language renders cleanly, branding and Welcome appear, there is no program-group page, and English displays the licence page.
2. **INST-16** Uninstall interactively (and silently) across English, Russian, Spanish, Chinese, and Korean installer selections with sample data present. Confirm the delete-data prompt appears in the chosen language, defaults to No, and preserves sample data when declined.
3. **PKG-06** On an MSIX VM with no Inno installation, inspect `AppStartup` (starts disabled), enable startup in Lively (Windows shows no consent prompt to packaged desktop programs), then disable it in Windows Startup Apps and retry to confirm Windows' disable is respected.
