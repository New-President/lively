# Rust development build

[The parity ledger](PARITY.md) has 717 of 788 active rows marked verified
(`DESK-06` for Windows 7 dropped by project decision).
[Automated checks](AUTOMATED_CHECKS.md) tracks 22 automated open rows (0 host,
22 VM/Sandbox), and [Manual checks](MANUAL_CHECKS.md) covers the 49 remaining
manual rows. The C# source in
`src/` and on the `old-lively` branch remains the behavior reference.

Build on Windows x64 with the stable Rust MSVC toolchain, Visual Studio C++ build
tools and Windows SDK, and PowerShell 7.2 or later. Web wallpapers require the
Evergreen WebView2 Runtime. The executables need the Microsoft Visual C++ x64
runtime and UCRT. The web loader is statically linked; no WebView2Loader.dll is
required. UI locale files are external and must stay beside the UI in `resources/`.
A release package also needs mpv, VLC, libVLC, ONNX Runtime and their notices in one
folder, passed as `-RuntimeDirectory`; the script names every file that is missing.

The script never builds. From the repository root, build first, then package:

```powershell
cargo build --release
pwsh -File scripts/package.ps1 -RuntimeDirectory 'D:\path\to\runtimes'
```

The script stages a new directory under `dist/`, maps Cargo binary names to their
runtime filenames, copies locale files and the GPL license, and writes SHA-256
hashes to `package.json`. When `-RuntimeDirectory` is supplied, `-SharedVlc` is
enabled by default so libVLC shares `<app>/plugins/vlc` without duplicating the
136.43 MiB runtime copy (pass `-SharedVlc:$false` for the legacy two-copy layout).
It fails on a missing input and never replaces an older package. Use `-Plan` to
inspect the mapping without building or writing files. See
[installer/SIZE_REPORT.md](../installer/SIZE_REPORT.md) and
[bench/RESULTS.md](../bench/RESULTS.md) for measured sizes and performance, and
`.github/workflows/ci.yml` for automated CI checks.

While agents use separate build directories, stage their existing debug binaries:

```powershell
pwsh -File scripts/package.ps1 -Profile debug -UseAgentTargets
```

All seven executables must exist for the selected profile. Component tests and
integration checks remain separate from packaging. Do not launch a regular build
against installed user data while developing.

When the core owner provides a frozen validated executable during other builds,
add `-CoreExecutable 'D:\path\to\checkpoint\Lively.exe'`.
The package manifest records each binary input path.

Run a staged build with an empty profile and private pipe, opening ordinary
wallpaper windows rather than attaching to Explorer:

```powershell
pwsh -File scripts/run-isolated.ps1 -PackageDirectory 'D:\path\to\package' -ShowUi
```

The launcher prints the new profile path, leaves it available for inspection, and
cleans up its own processes when the core exits or the run is interrupted. It
refuses an existing profile directory. `-Plan` shows the launch configuration
without starting processes or creating the profile. The test profile starts with
an empty wallpaper library. The core and UI may still report unavailable actions
for features that have not been implemented.

The upstream baseline lives in `bench/results/baseline-upstream-*.json`. Web-player
smoke tests validate rendering and callbacks; short smoke measurements are not
performance results. The synthetic-feed web comparison measures the player and
browser processes. A whole-app improvement claim additionally requires the real
core, telemetry sources and helper processes under the same wallpaper, display
and rendering settings. Frame caps and mirroring are reported separately.
