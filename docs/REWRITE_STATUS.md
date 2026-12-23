# Status of the Rust rewrite

The rewrite is measured against upstream Lively Wallpaper 2.2.1.0. The state of each row is in
[PARITY.md](PARITY.md), and the proof for it in [PARITY_VERIFIED.md](PARITY_VERIFIED.md).

## Done

- All programs exist and work together: core, interface, command line, media and web players,
  watchdog and screensaver. [ARCHITECTURE.md](ARCHITECTURE.md) describes them.
- The interface was redesigned from upstream's. What it does better is in the rows `LOOK-01` to
  `LOOK-14`, each with a test that uses the window.
- Every row that a test on a developer machine or in Windows Sandbox can prove is verified.
- Files, commands, messages and the JavaScript API of upstream work unchanged.
- `scripts/package.ps1` stages the app and `installer/` builds the Setup program from it. The
  Microsoft C++ runtime is in the package, so Setup does not install it.
- `scripts/package-msix.ps1` builds an MSIX package.

## Open

- Rows that need a Windows 10, two-display or MSIX virtual machine:
  [AUTOMATED_CHECKS.md](AUTOMATED_CHECKS.md). The scripts are in `scripts/vm/`.
- Rows that need a person or real hardware: [MANUAL_CHECKS.md](MANUAL_CHECKS.md).
- The app has a video player of its own (`--player native`). It starts faster and needs less memory
  than mpv. Next it becomes the default, and mpv is fetched only for wallpapers that need it.
- The performance goal, at least 90 % better than upstream in each measured value, is not
  proven. The comparison in Windows Sandbox is ready and has not been run in full. See
  [RESULTS.md](../bench/RESULTS.md).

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
- `HW-05`, `INST-05` and `INST-15` were checked once and have no check that can be repeated.
- The opt-in test suite `web_e2e` has failed once under heavy load.

## Next steps

1. Run the open virtual machine rows and record them in PARITY_VERIFIED.md.
2. Do the manual sessions.
3. Compare upstream and the rewrite in Windows Sandbox with `scripts/sandbox-bench-run.ps1`
   until all runs are accepted. Then generate RESULTS.md ([WHOLE_APP.md](../bench/WHOLE_APP.md)).
4. Remove `src/` when every row is verified.
