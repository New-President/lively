# Rust development build

[The parity ledger](PARITY.md) lists what is verified; open rows are in
[Automated checks](AUTOMATED_CHECKS.md) and [Manual checks](MANUAL_CHECKS.md). The C# source in
`src/` and on the `old-lively` branch remains the behavior reference.

Build on Windows x64 with the stable Rust MSVC toolchain, Visual Studio C++ build
tools and Windows SDK, and PowerShell 7.2 or later. Web wallpapers require the
Evergreen WebView2 Runtime. The executables need no separate Visual C++ runtime;
a release package carries the DLLs that mpv and ONNX Runtime need. The web loader is statically linked; no WebView2Loader.dll is
required. UI locale files are external and must stay beside the UI in `resources/`.
A release package also needs mpv, ONNX Runtime and their notices in one
folder, passed as `-RuntimeDirectory`; the script names every file that is missing.
The same folder holds upstream's themes in `bundle/themes` and, in `bundle/wallpapers`, the
`0.zip` and `download.json` that `scripts/build-wallpaper-packs.py` makes from upstream's
wallpapers. Publish the script's other files at the address given to it, as a prerelease.

The script never builds. From the repository root, build first, then package:

```powershell
cargo build --release
pwsh -File scripts/package.ps1 -RuntimeDirectory 'D:\path\to\runtimes'
```

The script stages a new directory under `dist/`, maps Cargo binary names to their
runtime filenames, copies locale files and the GPL license, and writes SHA-256
hashes to `package.json`. VLC is left out, as in upstream's releases: Settings offers the two
VLC players once a VLC is in `<app>/plugins/vlc`. `-IncludeVlc` packages it from
`plugins/vlc` and `libvlc/win-x64` of the runtime folder.
It fails on a missing input and never replaces an older package. Use `-Plan` to
inspect the mapping without building or writing files. See
[installer/SIZE_REPORT.md](../installer/SIZE_REPORT.md) and
[bench/RESULTS.md](../bench/RESULTS.md) for measured sizes and performance, and
`.github/workflows/ci.yml` for automated CI checks.

If each crate was built into its own `target-<crate>` directory, stage those binaries with:

```powershell
pwsh -File scripts/package.ps1 -Profile debug -UseAgentTargets
```

All seven executables must exist for the selected profile. Component tests and
integration checks remain separate from packaging. Do not launch a regular build
against installed user data while developing.

`-CoreExecutable <path>` takes `Lively.exe` from another place than the rest.

Run a staged build with an empty profile and private pipe, opening ordinary
wallpaper windows rather than attaching to Explorer:

```powershell
pwsh -File scripts/run-isolated.ps1 -PackageDirectory 'D:\path\to\package' -ShowUi
```

The launcher prints the new profile path, leaves it available for inspection, and
cleans up its own processes when the core exits or the run is interrupted. It
refuses an existing profile directory. `-Plan` shows the launch configuration
without starting processes or creating the profile. The test profile starts with
an empty wallpaper library.

The upstream baseline lives in `bench/results/baseline-upstream-*.json`. Web-player
smoke tests validate rendering and callbacks; short smoke measurements are not
performance results. The synthetic-feed web comparison measures the player and
browser processes. A whole-app improvement claim additionally requires the real
core, telemetry sources and helper processes under the same wallpaper, display
and rendering settings. Frame caps and mirroring are reported separately.

## Contributing

Read [ARCHITECTURE.md](ARCHITECTURE.md) first.

- The C# code in `src/` defines the behaviour. Read it before you port something,
  and do not edit it.
- Port behaviour, not bugs. Say so in the pull request when you differ from
  upstream on purpose, and add it to ARCHITECTURE.md if a maintainer could trip over it.
- Tests must not touch an installed Lively, its data folder, the registry Run keys
  or the real wallpaper. Use temporary folders and private pipes. A test that needs
  the real desktop is `#[ignore]`, with the reason.
- Do not leave stubs, silent fallbacks or tests that assert nothing. Leave out what
  does not work, and say so.
- Every `unsafe` block has a `// SAFETY:` comment. Handles are closed by `Drop`.
- Do not build or test while `bench/QUIET` exists: a measurement is running. A file
  older than 25 minutes is left over and can be ignored.

Before you open a pull request:

```powershell
cargo fmt --all
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```
