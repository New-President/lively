# Lively.scr

Built as `lively-screensaver.exe`, packaged as `Lively.scr`. It turns the words Windows gives a
screensaver into the app's own command line and starts the app with them; a second start hands
them to the running core. It has its own entry point and calls only Windows, so the release build
is about 15 KB and needs no runtime (SCR2-09).

- `/s`: `screensaver --show true`, or `--showExclusive true` when the app is not running.
- `/p <hwnd>` or `/p:<hwnd>`: `screensaver --preview <hwnd>`, only when the app is running.
- `/c`, `/c:<hwnd>` or nothing: `screensaver --configure true`, only when the app is running.
- On the lock screen, and for anything else, it does nothing.
- The app is looked for beside the stub, then under the uninstall keys of the side-by-side package
  and of upstream (HKCU 64-bit, HKLM 64-bit, HKCU 32-bit, HKLM 32-bit). `Lively.identity` beside the
  stub limits this to upstream's keys. Without an installed app, a running Store package is
  activated instead.

Upstream: `src/Lively/Lively.Utility.Screensaver/Program.cs`.
