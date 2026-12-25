# Rust build, packaging, and test guide

This guide covers building, staging, packaging, running isolated, and testing `lively-rs` on Windows x64. For process design and crate responsibilities, see [ARCHITECTURE.md](ARCHITECTURE.md). For parity status, see [PARITY.md](PARITY.md).

## Prerequisites

- **OS:** Windows 10 version 1903 (build 18362) or later, x64.
- **Rust:** Stable MSVC toolchain (`rustfmt`, `clippy`, Rust 2024 edition).
- **C++ toolchain and SDK:** Visual Studio C++ Build Tools (x64 toolset and x64 CRT redistributable, used by `dumpbin.exe` and `installer/AppLocalCrt.ps1` during release staging) and Windows SDK (also provides `makeappx.exe` and `signtool.exe` for MSIX builds).
- **PowerShell:** PowerShell 7.2 or later (`pwsh`).
- **WebView2:** Evergreen WebView2 Runtime for web wallpapers. No `WebView2Loader.dll` is packaged.
- **Python:** Python 3 for `scripts/build-wallpaper-packs.py` and the `bench/` and `installer/tests/` unit test suites.
- **Optional:** Inno Setup 6 (`ISCC.exe`) for building `lively_installer.exe`; Windows Sandbox (`wsb.exe` or `WindowsSandbox.exe`) or VMware Workstation (`vmrun.exe`) for Sandbox and VM parity checks.

`.cargo/config.toml` sets `jobs = 2` and static CRT linking (`-C target-feature=+crt-static`) for `x86_64-pc-windows-msvc`. Rust executables need no separate Visual C++ runtime. Depth estimation uses pure-Rust `rten` in `crates/lively-ml`, so no ONNX Runtime DLLs are required or shipped.

## Build

Run all commands from the repository root:

```powershell
# Debug build
cargo build --workspace --locked

# Release build: each program on its own, which makes them smaller
pwsh -File scripts/build-release.ps1
```

The script also shortens the source paths in the programs. Plain Cargo works too, but then they contain the path of your user folder; `package.ps1` warns about it.

Optional build-time settings for release builds:

- Set `LIVELY_UPDATE_REPO` (and optionally `LIVELY_UPDATE_REPO_BETA`) to `owner/repo` before the release build if you want the updater to check a fork's GitHub Releases. Without these variables, the updater makes no network requests.
- `target\release\lively-screensaver.exe` (`Lively.scr`) has no Rust runtime and stays under 32 KB (checked by `.github/workflows/candidate.yml`).

## Stage a package

`scripts/package.ps1` never builds. It checks that all seven compiled binaries exist, maps Cargo names to runtime filenames (`Lively.exe`, `Lively.UI.exe`, `Lively.Player.Web.exe`, `Lively.Player.Media.exe`, `Livelycu.exe`, `Lively.Watchdog.exe`, `Lively.scr`), copies `LICENSE` and `installer/THIRD_PARTY.md`, and writes SHA-256 hashes to `package.json`. It fails on missing inputs and refuses an existing output directory.

### Runtime directory layout

Release staging (`-Profile release`) requires `-RuntimeDirectory` containing only allowed top-level entries (`plugins`, `libvlc`, `THIRD_PARTY_NOTICES.txt`, `bundle`, `licenses`, `lively-ffmpeg.dll`):

- `lively-ffmpeg.dll` and its `licenses`, from the workflow `FFmpeg for the video player` or `scripts/ffmpeg/build.sh`
- If `-IncludeMpv` is passed: `plugins/mpv/mpv.exe` from the release that `installer/mpv-download.json` names, for use offline. Without it, the app downloads mpv and the Microsoft DLLs that mpv imports when a wallpaper needs them. For another release of mpv, check with `dumpbin /dependents` that the list names all of them.
- `THIRD_PARTY_NOTICES.txt`
- `bundle/themes/` (upstream theme archives)
- `bundle/wallpapers/` (`0.zip`, `download.json` and the pictures of the wallpapers listed in it)
- If `-IncludeVlc` is passed: `plugins/vlc/vlc.exe`, `libvlc/win-x64/libvlc.dll`, `libvlc/win-x64/libvlccore.dll`, and `libvlc/win-x64/plugins` from matching VLC and libVLC builds. Without `-IncludeVlc`, VLC is omitted (matching upstream releases); Settings offers the VLC players when VLC is placed in `<app>\plugins\vlc`.

To generate `bundle/wallpapers` from upstream's wallpaper archives so only three small wallpapers ship in `0.zip` and the library offers the others for download (needs `pip install pillow`):

```powershell
python scripts/build-wallpaper-packs.py '<upstream-wallpapers-dir>' '<packs-output-dir>' '<download-base-url>'
```

Copy the files of `<packs-output-dir>\bundle` into `<runtime-dir>\bundle\wallpapers\`, and host `<packs-output-dir>\packs\*.zip` at `<download-base-url>`.

During release staging, `installer/AppLocalCrt.ps1` scans every `.exe`, `.dll`, and `.scr` in the package with `dumpbin.exe` and copies any required MSVC x64 CRT DLLs into the package app-locally. Lively's own programs need none; `mpv.exe` does.

### Staging commands

```powershell
# Release stage with side-by-side identity (default: -Identity Rust)
pwsh -File scripts/package.ps1 -Profile release -RuntimeDirectory '<runtime-dir>'

# Release stage for replacing an upstream Lively install (writes Lively.identity)
pwsh -File scripts/package.ps1 -Profile release -Identity Upstream -RuntimeDirectory '<runtime-dir>'

# Release stage with VLC included and an explicit output folder
pwsh -File scripts/package.ps1 -Profile release -RuntimeDirectory '<runtime-dir>' -IncludeVlc -OutputDirectory '<output-dir>'

# Debug stage (no -RuntimeDirectory required)
pwsh -File scripts/package.ps1 -Profile debug

# Preview source and destination paths without writing files
pwsh -File scripts/package.ps1 -Profile release -RuntimeDirectory '<runtime-dir>' -Plan
```

Additional `scripts/package.ps1` parameters:

- `-TargetDirectory '<dir>'` reads Cargo output from a custom target folder.
- `-CoreExecutable '<path>'` takes `Lively.exe` from another path than the rest.
- `-UseAgentTargets` reads per-crate `target-<crate>` folders (`Livelycu.exe`, `lively-watchdog.exe`, and `lively-screensaver.exe` are read from `target-lively-cli`).

## Build the installer

`installer/lively.iss` requires Inno Setup 6 (`ISCC.exe`). Setup downloads Microsoft's WebView2 bootstrapper itself, and only where WebView2 is missing.

Pass an absolute staged path for `/DPackageDir` and choose exactly one identity define:

```powershell
# Side-by-side installer (requires a package staged with -Identity Rust, no Lively.identity)
ISCC.exe /DSideBySide /DPackageDir='<staged-dir>' /O'<output-dir>' installer\lively.iss

# Release replacement installer (requires a package staged with -Identity Upstream)
ISCC.exe /DRelease /DPackageDir='<staged-dir>' /O'<output-dir>' installer\lively.iss
```

Pass `/DAppVersion='<version>'` to override the default version (`3.0.0`). Both modes output `lively_installer.exe` in `<output-dir>`.

## Publish a release

1. Set the version in `Cargo.toml` and `installer/lively.iss` to three numbers. The update check compares it with the
   release's tag and cannot read words such as "beta". Rewrite [RELEASE_NOTES.md](RELEASE_NOTES.md).
2. `gh workflow run candidate.yml` builds the programs, the package and the installer.
3. `gh workflow run release.yml -f candidate=<run> -f draft=false` publishes that very installer with the notes and the tag.

## Build the MSIX

`scripts/package-msix.ps1` packs a release staged with `scripts/package.ps1 -Profile release -Identity Upstream` using `installer/AppxManifest.xml`, icons from `installer/assets/msix`, and the Windows SDK's `makeappx.exe` (plus `signtool.exe` when signing). It does not install or register packages or certificates.

```powershell
# Build an unsigned MSIX
pwsh -File scripts/package-msix.ps1 -PackageDirectory '<staged-dir>' -OutputPath '<output-dir>\lively.msix'

# Build and sign with a four-part version (set $env:LIVELY_MSIX_PFX_PASSWORD if the PFX needs one)
pwsh -File scripts/package-msix.ps1 -PackageDirectory '<staged-dir>' -OutputPath '<output-dir>\lively.msix' -Version 3.0.0.0 -PfxPath '<cert.pfx>'

# Inspect manifest settings and layout without writing files
pwsh -File scripts/package-msix.ps1 -PackageDirectory '<staged-dir>' -Plan
```

Only upstream's publisher certificate can sign an MSIX that upgrades the Microsoft Store package.

## Run isolated beside an installed Lively

Do not launch a development build against your live `%LOCALAPPDATA%\Lively Wallpaper` profile. Use `scripts/run-isolated.ps1` to start the core with `--no-desktop`, a fresh data folder, an empty wallpaper library, ordinary windows instead of Explorer attachment, and a private named pipe:

```powershell
pwsh -File scripts/run-isolated.ps1 -PackageDirectory '<staged-dir>' -ShowUi
```

To try it as it will be, add `-Desktop`: the wallpapers are behind the icons of the real desktop, and the tray icon is there. Close every other Lively first, and leave this one by its tray icon.

Optional parameters: `-DataDirectory '<new-dir>'` (must not exist yet and must be outside `%LOCALAPPDATA%\Lively Wallpaper`) and `-Plan` (prints the launch configuration without starting processes or creating folders). The script prints the profile path and pipe name, leaves the profile on disk for inspection, and stops its UI and core processes when the core exits or on Ctrl+C.

To reopen only the UI against that running isolated core from a second PowerShell window, set the printed values and start `Lively.UI.exe`:

```powershell
$env:LIVELY_DATA_DIR = '<printed-profile-dir>'
$env:LIVELY_UI_TEST_PIPE = '<printed-pipe-name>'
& (Join-Path '<staged-dir>' 'Lively.UI.exe')
```

## Tests

### Normal host checks

These check the same as `.github/workflows/ci.yml` and do not touch an installed Lively or the real desktop:

```powershell
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked
python -m unittest discover -s bench -p "test_*.py" -v
python -m unittest discover -s installer/tests -p "test_*.py" -v
```

The CI runs them on twelve computers at once. `scripts/ci.py` puts every test program into a group by itself, so a new test needs no change there, and each computer builds only what its group needs. The programs have no debug information. The CI keeps the built dependencies in the cache, and runs the tests with the programs of an earlier run when a push changes nothing that they are built from.

### Opt-in tests

Tests that spawn helper processes, open windows, play audio, or need external binaries or models are marked `#[ignore]` with the reason. Build workspace binaries and examples first:

```powershell
cargo build --workspace --bins --examples --locked
```

Common opt-in test commands:

```powershell
# Core RPC and process lifecycle tests
cargo test -p lively-core --locked --test rpc -- --ignored --test-threads=1

# First-run splash, preview window, debug log viewer, and screensaver dialog preview
cargo test -p lively-core --locked --test startup first_run_shows_and_closes_splash_while_installing_bundle -- --ignored
cargo test -p lively-core --locked --test windows wallpaper_preview_centers_on_ui_or_work_area -- --ignored
cargo test -p lively-core --locked --test windows debug_log_viewer_single_instance_cap_and_live_append -- --ignored
cargo test -p lively-core --locked --test screensaver preview_in_the_screensaver_dialog -- --ignored

# MiDaS depth model parity against upstream reference files (needs LIVELY_ORIGINAL, see below)
pwsh -File crates/lively-ml/tests/fetch-midas-reference.ps1 -Destination '<midas-dir>'
$env:LIVELY_MIDAS_MODEL = Join-Path '<midas-dir>' 'model.onnx'
cargo test -p lively-ml --locked --test inference midas_depth_matches_upstream -- --ignored --exact --test-threads=1
```

Additional opt-in suites and their environment variables are listed in [ARCHITECTURE.md](ARCHITECTURE.md#opt-in-tests) (`lively-core` `web_real`, `web_e2e`, `web_close`, `web_input`, `native_media`; `lively-player-media` `native_players`; `lively-common` `upstream_metadata`; `lively-sysinfo` `hardware` and `audio`; and `lively-desktop` `supervised_create_real_workerw` for disposable Windows sessions only).

### Comparing with the original source

A few scripts read the C# source of the original. They take it from a checkout of the branch
`old-lively`, whose folder is in `LIVELY_ORIGINAL`:

```powershell
git worktree add ../lively-original old-lively
$env:LIVELY_ORIGINAL = Resolve-Path ../lively-original
python crates/lively-ui/scripts/test_resources.py
```

They are `scripts/convert_resources.py` of `lively-core` and `lively-ui`, which make the language
files, `test_resources.py` of `lively-ui`, and the references of the tests of the command line
(`regenerate.ps1`) and the depth model (`midas-reference.ps1`).

### Windows Sandbox checks

`scripts/run-sandbox-tests.ps1` maps a staged package read-only into Windows Sandbox, runs a guest verification script, verifies candidate SHA-256 hashes, and prints a pass/fail summary:

```powershell
# Default Sandbox suite (sandbox-verify.ps1); sandbox_rpc.exe comes from: cargo build -p lively-core --example sandbox_rpc --locked
pwsh -File scripts/run-sandbox-tests.ps1 -PackageDirectory '<staged-dir>' -RpcToolPath 'target\debug\examples\sandbox_rpc.exe'

# Installer checks inside Sandbox
pwsh -File scripts/run-sandbox-tests.ps1 -PackageDirectory '<staged-dir>' -InstallerPath '<installer-path>' -VerifyScript sandbox-verify-part2-c.ps1

# Language, theme and tray. sandbox-verify-part2-d2.ps1 also needs two files beside sandbox_rpc.exe: a short video
# sample_lib29.mp4, and Lively.TestUpdater.exe, which is the core built with --features test-loopback-updater
pwsh -File scripts/run-sandbox-tests.ps1 -PackageDirectory '<staged-dir>' -RpcToolPath 'target\debug\examples\sandbox_rpc.exe' -VerifyScript sandbox-verify-part2-d.ps1

# System media sessions; gsmtc_publisher.exe must be beside sandbox_rpc.exe (cargo build -p lively-sysinfo --example gsmtc_publisher --locked)
pwsh -File scripts/run-sandbox-tests.ps1 -PackageDirectory '<staged-dir>' -InstallerPath '<installer>' -RpcToolPath 'target\debug\examples\sandbox_rpc.exe' -WebView2Path '<fixed-runtime-dir>' -VerifyScript sandbox-verify-gsmtc.ps1

# Preview the generated .wsb manifest without starting Sandbox
pwsh -File scripts/run-sandbox-tests.ps1 -PackageDirectory '<staged-dir>' -Plan
```

The pictures of the README come from the real app. `-VerifyScript sandbox-screenshots.ps1` takes them in
Windows Sandbox; the staged package needs a `packs` folder with the archives of
`scripts/build-wallpaper-packs.py`. They are cut and saved as WebP in `docs/images/`.

All `scripts/run-sandbox-tests.ps1` parameters: `-PackageDirectory`, `-InstallerPath`, `-WebView2Path`, `-RpcToolPath`, `-OutputDirectory`, `-VerifyScript` (default `sandbox-verify.ps1`; also `sandbox-verify-part2.ps1`, `sandbox-verify-part2-b.ps1`, `sandbox-verify-part2-c.ps1`, `sandbox-verify-part2-d.ps1`, `sandbox-verify-part2-d2.ps1`, `sandbox-verify-win11.ps1`, `sandbox-verify-gsmtc.ps1`), `-Only`, `-ExpectedRows`, `-TimeoutSeconds` (default `300`), and `-Plan`.

### Disposable VM checks

The scripts in `scripts/vm/` check what Windows Sandbox cannot show: Windows 10, several displays,
locking, signing out, an MSIX package, Remote Desktop, a battery and more sound outputs. They need
VMware Workstation and run without a person. `new-vm.ps1` creates a Windows 10 VM with a snapshot
named `clean`, and `run-guest.ps1` returns to that snapshot, runs one script and collects its
results. `-Files` takes one string with commas between the paths:

```powershell
pwsh -File scripts/vm/new-vm.ps1 -Iso '<win10.iso>' -Directory '<vm-dir>'
pwsh -File scripts/vm/run-guest.ps1 -Vmx '<vm-dir>\<vm>.vmx' -Script verify-desktop.ps1 -Files '<dir>\lively_installer.exe,<dir>\sandbox_rpc.exe,<dir>\sample.mp4,<dir>\Lively.scr' -OutputDirectory '<out-dir>'
```

| Script | What it checks |
|---|---|
| `verify-clean-setup.ps1` | Setup and one wallpaper of each kind on Windows 10 1903 with nothing preinstalled |
| `verify-installer.ps1` | Upgrades from the original and from an earlier rewrite, uninstalling while the app runs |
| `verify-setup.ps1` | Setup's pages, languages and the question after uninstalling, beside the original's Setup |
| `verify-msix.ps1` | The MSIX package: upgrade, paths, start with Windows |
| `verify-interface.ps1` | The interface with real clicks and keys (`-Displays 3`) |
| `verify-desktop.ps1` | Tray, player start, grid overlay, mixed scaling, screensaver |
| `verify-win10.ps1` | Desktop layer, taskbar and input on two displays |
| `verify-session.ps1` | Taskbar themes, locking and unlocking |
| `verify-signout.ps1` | Signing out with a video running |
| `verify-online.ps1` | Program volume, Shadertoy, YouTube and media keys (`-Displays 1`, needs internet) |
| `verify-remote.ps1` | A real Remote Desktop connection; build its client from `scripts/vm/rdp-client/` |
| `verify-hardware.ps1` | A virtual battery and virtual sound outputs; build the drivers with `new-virtual-hardware.ps1` |

The head of each script names its input files. With Microsoft's offline WebView2 installer among
them as `webview-offline.exe`, Setup downloads nothing.

Optional `scripts/vm/run-guest.ps1` parameters: `-Only`, `-Snapshot` (default `clean`), `-KeepRunning`, `-Reuse`, `-Displays` (default `0`), `-Minutes` (default `45`), and `-VMware`. Optional `scripts/vm/new-vm.ps1` parameters: `-MemoryMB` (default `4096`) and `-VMware`.

What only a person can judge is in [MANUAL_CHECKS.md](MANUAL_CHECKS.md).

## Benchmarks

[bench/RESULTS.md](../bench/RESULTS.md) compares the rewrite with upstream Lively 2.2.1.0. [bench/WHOLE_APP.md](../bench/WHOLE_APP.md) says how it is measured.

## Contributing

See [CONTRIBUTING.md](../CONTRIBUTING.md) for contribution rules and pre-PR checks. Tests must not touch an installed Lively, its data folder, the Windows Run keys, or the live desktop wallpaper; any test that needs the real desktop must stay `#[ignore]` with a reason.
