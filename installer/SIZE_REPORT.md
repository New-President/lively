# Installer Size Report: `old-lively` vs. `lively-rs`

Measured installer and payload comparison between **`old-lively`** (upstream C# Lively Wallpaper 2.2.1.0) and **`lively-rs`** (Rust rewrite). The installer is compiled and inspected without running Setup or any installed Lively application. All sizes use 1 MiB = 1,048,576 bytes.

## `old-lively` vs. `lively-rs` Size Comparison

| Component | `old-lively` (2.2.1.0) | `lively-rs` | Notes |
|---|---:|---:|---|
| **Complete compressed installer** | 207.96 MiB (218,063,717 B) | **153.98 MiB** (161,463,857 B) | **-25.96 %** smaller than `old-lively` (7.40× the 20.8 MiB stretch target) |
| **Rust / app executables (uncompressed)** | — | 37.35 MiB | All 7 binaries (`Lively.exe`, `Lively.UI.exe`, web/media players, CLI, watchdog, screensaver) |
| **WebView2 prerequisite (uncompressed)** | not bundled | 1.90 MiB | Microsoft Evergreen bootstrapper (`MicrosoftEdgeWebview2Setup.exe`), skipped if runtime is already registered |
| **VC++ x64 prerequisite (temp at install)** | — | 17.99 MiB | `VC_redist.x64.exe`, not retained in app directory |
| **mpv directory (uncompressed)** | 108.81 MiB (`mpv.exe`: 114,091,008 B) | 63.52 MiB | Bundled mpv video player |
| **VLC / shared libVLC (uncompressed)** | not bundled | 179.72 MiB | `-SharedVlc` is enabled by default in `scripts/package.ps1` (`<app>/plugins/vlc` shared by standalone VLC and libVLC) |
| **ONNX Runtime DLLs (uncompressed)** | — | 13.55 MiB | Dynamically loaded for MiDaS depth wallpapers |
| **Bundled wallpaper & theme ZIPs (uncompressed)** | — | 34.03 MiB | `32.72 MiB` wallpapers + `1.31 MiB` themes (expand to `43.25 MiB` on first run) |
| **Staged installed-file payload (uncompressed)** | not measured | **~330.10 MiB** | With `-SharedVlc` default (`466.53 MiB` before deduplicating the 136.43 MiB `libvlc/win-x64` copy) |

Component rows are uncompressed input bytes and cannot be added to get the solid-compressed installer size. Neither prerequisite (`VC_redist.x64.exe` or `MicrosoftEdgeWebview2Setup.exe`) is installed into the app directory. The `153.98 MiB` compressed `.exe` was measured with solid `lzma2/ultra64` compression prior to making `-SharedVlc` the default in `scripts/package.ps1`; rebuilding with `-SharedVlc` enabled will confirm any additional compressed savings (solid LZMA2 already deduplicates identical files across the archive, while installed disk usage drops by the full `136.43 MiB`).

## Packaging Configuration (`lively-rs`)

* **Evergreen WebView2 bootstrapper (`1.90 MiB`):** `installer/lively.iss` requires `MicrosoftEdgeWebview2Setup.exe` and `VC_redist.x64.exe` in `PrerequisitesDir` and rejects any bootstrapper larger than `10 MiB` at compile time. Setup checks `pv` registration across HKLM/HKCU 32- and 64-bit views and skips extracting/running the bootstrapper if WebView2 is already installed. A download/install failure aborts before uninstalling an existing app.
* **Solid LZMA2 compression:** `lzma2/ultra64`, `64 MiB` dictionary, `273` fast bytes, `1` block thread, separate compression process.
* **Shared VLC default (`-SharedVlc`):** Enabled by default in `scripts/package.ps1` when `-RuntimeDirectory` is supplied, matching `crates/lively-core/src/native_factory.rs` (`<app>/plugins/vlc`). Validates overlapping file hashes, merges unique libVLC files into `plugins/vlc`, retains notices, and rejects conflicting versions before creating output.

## Build & Inspection Evidence

* **Compiler:** Inno Setup 6.7.3 (`346.390 s` build time).
* **Installer SHA-256:** `d938c0b0726fbeac94e122e917d7bd67902344c93d5cfeddfa453a76a39ec510`.
* **Inspection:** `innounp -v` confirmed the Evergreen bootstrapper, `mpv`, VLC/libVLC, and no offline WebView2 installer; extracting the bootstrapper with `innounp -x` reproduced the downloaded bootstrapper's SHA-256 (`aa0d34bc63ae42c4f6164c2ee6ecfdf573004a2d073234ef23394a8d8ada2577`, `1,993,952 B`, valid Microsoft Corporation Authenticode signature).
* **Automated validation:** `python -m unittest discover -s installer/tests -p "test_*.py" -v` — 19 / 19 tests passing (including Inno Setup release compile, oversized-bootstrapper rejection, `-SharedVlc` default checks, and `Cargo.lock` vs. `installer/THIRD_PARTY.md` verification).

## Remaining Size Choices (Why the 20.8 MiB Target Is Not Met)

`old-lively` 2.2.1.0 ships `mpv.exe` (`108.81 MiB`) and no VLC/libVLC or WebView2 runtime. In `lively-rs`, bundled third-party players and content alone exceed the `20.8 MiB` stretch target:

1. **Optional player downloads:** Moving standalone VLC (`179.72 MiB`) and/or `mpv` (`63.52 MiB`) to verified on-demand downloads (or a separate player pack) would shrink the initial installer significantly while keeping those backends available.
2. **Downloadable wallpaper/theme packs:** Bundled ZIPs total `34.03 MiB` (already above `20.8 MiB`) and expand to `43.25 MiB` on first run; moving them to first-run downloads requires defining offline behavior.
3. **Clean-VM verification:** Runtime checks for installed/missing WebView2, network failure, in-place upgrade from `old-lively`, and uninstallation remain part of the VM checklist in `docs/MANUAL_CHECKS.md`.

## Reproduction

Download the Evergreen WebView2 bootstrapper from <https://go.microsoft.com/fwlink/p/?LinkId=2124703> and verify its Authenticode signature before placing it alongside `VC_redist.x64.exe` in `PrerequisitesDir`.

```powershell
cargo build --release --locked
pwsh -File scripts/package.ps1 -Profile release -RuntimeDirectory 'D:\path\to\runtimes'
ISCC.exe /DSideBySide /DPackageDir='<staged-dir>' /DPrerequisitesDir='<prereq-dir>' /O'<output-dir>' installer\lively.iss
python -m unittest discover -s installer/tests -p "test_*.py" -v
```

Use `-Identity Upstream` with `/DRelease` when building a replacement installer for `old-lively`.

Sources: [Microsoft WebView2 deployment](https://learn.microsoft.com/en-us/microsoft-edge/webview2/concepts/distribution), [Inno Setup compression](https://jrsoftware.org/inno-setup/documentation/topic_setup_compression.htm).
