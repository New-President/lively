# Installer Size Report: `old-lively` vs. `lively-rs`

Measured installer and payload comparison between **`old-lively`** (upstream C# Lively Wallpaper 2.2.1.0) and **`lively-rs`** (Rust rewrite). The Rust measurements use the shared-VLC release build at `c782a01c`. Verification covered the staged files and the compressed archive. Installed size requires a separate test machine. All sizes use 1 MiB = 1,048,576 bytes.

## `old-lively` vs. `lively-rs` Size Comparison

| Component | `old-lively` (2.2.1.0) | `lively-rs` | Notes |
|---|---:|---:|---|
| **Complete compressed installer** | 207.96 MiB (218,063,717 B) | **123.53 MiB** (129,531,108 B) | **40.60% smaller** than `old-lively` |
| **Rust / app executables (uncompressed)** | — | 38.04 MiB | All 7 binaries (`Lively.exe`, `Lively.UI.exe`, web/media players, CLI, watchdog, screensaver) |
| **WebView2 prerequisite (uncompressed)** | not bundled | 1.90 MiB | Microsoft Evergreen bootstrapper (`MicrosoftEdgeWebview2Setup.exe`), skipped if runtime is already registered |
| **VC++ x64 prerequisite (temp at install)** | — | 17.99 MiB | `VC_redist.x64.exe`, not retained in app directory |
| **mpv directory (uncompressed)** | 108.81 MiB (`mpv.exe`: 114,091,008 B) | 63.52 MiB | Bundled mpv video player |
| **VLC / shared libVLC (uncompressed)** | not bundled | 179.72 MiB | `-SharedVlc` is enabled by default in `scripts/package.ps1` (`<app>/plugins/vlc` shared by standalone VLC and libVLC) |
| **ONNX Runtime DLLs (uncompressed)** | — | 13.55 MiB | Dynamically loaded for MiDaS depth wallpapers |
| **Bundled wallpaper & theme ZIPs (uncompressed)** | — | 34.03 MiB | `32.72 MiB` wallpapers + `1.31 MiB` themes (expand to `43.25 MiB` on first run) |
| **Staged installed-file payload (uncompressed)** | not measured | **330.71 MiB** | With `-SharedVlc` default (`466.53 MiB` before deduplicating the 136.43 MiB `libvlc/win-x64` copy) |

The seven Rust executables account for 38.04 MiB of the 330.71 MiB staged payload. Other staged files account for 292.67 MiB. Setup also carries the WebView2 bootstrapper and VC++ redistributable as temporary prerequisites. Solid compression shares a dictionary across files, so the compressed sizes cannot be attributed independently.

## Historical Packaging Configuration (`lively-rs` at `c782a01c`)

* **Evergreen WebView2 bootstrapper (`1.90 MiB`):** `installer/lively.iss` requires `MicrosoftEdgeWebview2Setup.exe` and `VC_redist.x64.exe` in `PrerequisitesDir` and rejects any bootstrapper larger than `10 MiB` at compile time. Setup checks `pv` registration across HKLM/HKCU 32- and 64-bit views and skips extracting/running the bootstrapper if WebView2 is already installed. A download/install failure aborts before uninstalling an existing app.
* **Solid LZMA2 compression:** `lzma2/ultra64`, `64 MiB` dictionary, `273` fast bytes, `1` block thread, separate compression process.
* **Shared VLC default (`-SharedVlc`):** Enabled by default in `scripts/package.ps1` when `-RuntimeDirectory` is supplied, matching `crates/lively-core/src/native_factory.rs` (`<app>/plugins/vlc`). Validates overlapping file hashes, merges unique libVLC files into `plugins/vlc`, retains notices, and rejects conflicting versions before creating output.

## Build & Inspection Evidence

* **Compiler:** Inno Setup 6.7.3 (`152.312 s` build time).
* **Installer SHA-256:** `29a2f40dbd047f11429c260c27eefb154945e601c2d9b573dc39cca63a81fba2`.
* **Inspection:** Verified the SHA-256 of all 654 manifest entries. The stage including the manifest contained 655 files totaling 346,771,474 bytes. The archive listing showed one shared VLC directory, mpv, and the Evergreen bootstrapper.
* **Automated validation:** `python -m unittest discover -s installer/tests -p "test_*.py" -v` — 19 / 19 tests passing (including Inno Setup release compile, oversized-bootstrapper rejection, `-SharedVlc` default checks, and `Cargo.lock` vs. `installer/THIRD_PARTY.md` verification).

## Remaining Size Choices (Why the 20.8 MiB Target Is Not Met)

`old-lively` 2.2.1.0 ships `mpv.exe` (`108.81 MiB`) and no VLC/libVLC or WebView2 runtime. In `lively-rs`, bundled third-party players and content alone exceed the `20.8 MiB` stretch target:

1. **Optional player downloads:** Moving standalone VLC (`179.72 MiB`) and/or `mpv` (`63.52 MiB`) to verified on-demand downloads (or a separate player pack) would shrink the initial installer significantly while keeping those backends available.
2. **Downloadable wallpaper/theme packs:** Bundled ZIPs total `34.03 MiB` (already above `20.8 MiB`) and expand to `43.25 MiB` on first run; moving them to first-run downloads requires defining offline behavior.
3. **Clean-VM verification:** Unattended VM/Sandbox checks for installed/missing WebView2, network failure, silent install modes, and in-place upgrade from `old-lively` are tracked in `docs/AUTOMATED_CHECKS.md`; interactive wizard and uninstall prompts remain in `docs/MANUAL_CHECKS.md`.

## App-Local MSVC Runtime

The `bcd6e0ba` release candidate payload built with Inno Setup 6.7.3 measured **123.73 MiB (129,739,063 bytes)** with `VC_redist.x64.exe` and **106.67 MiB (111,853,538 bytes)** with app-local CRT DLLs. The resulting installer saves **17.06 MiB (17,885,525 bytes)**, or **13.79%**. SHA-256 verification matched all 655 original packaged files across the two input directories. Both builds used the same WebView2 bootstrapper and compression settings.

`dumpbin /dependents` inspected all 377 PE images in the original candidate. The app-local files total 1,794,032 bytes uncompressed. ONNX Runtime needs `msvcp140.dll`, `msvcp140_1.dll`, `vcruntime140.dll` and `vcruntime140_1.dll` in the app directory. mpv and its Vulkan loader need the corresponding three DLLs without `msvcp140_1.dll` in `plugins/mpv`. The inspected VLC binaries and plugins had no imports of those DLLs or `concrt140.dll`. Both installers were compiled for inspection. Install-time and clean-VM behavior remain unverified.

## Reproduction

Download the Evergreen WebView2 bootstrapper and verify its Authenticode signature before placing `MicrosoftEdgeWebview2Setup.exe` in `PrerequisitesDir`. [Microsoft download](https://go.microsoft.com/fwlink/p/?LinkId=2124703)

Release staging audits the PE import tables and copies the required app-local MSVC CRT DLLs from the Visual Studio x64 redistributable directory. Install the Visual Studio C++ build tools and redistributable files on the build machine. [Microsoft local deployment](https://learn.microsoft.com/en-us/cpp/windows/redistributing-visual-cpp-files)

```powershell
cargo build --release --locked
pwsh -File scripts/package.ps1 -Profile release -RuntimeDirectory 'D:\path\to\runtimes'
ISCC.exe /DSideBySide /DPackageDir='<staged-dir>' /DPrerequisitesDir='<prereq-dir>' /O'<output-dir>' installer\lively.iss
python -m unittest discover -s installer/tests -p "test_*.py" -v
```

Use `-Identity Upstream` with `/DRelease` when building a replacement installer for `old-lively`.

Sources: [Microsoft WebView2 deployment](https://learn.microsoft.com/en-us/microsoft-edge/webview2/concepts/distribution), [Inno Setup compression](https://jrsoftware.org/inno-setup/documentation/topic_setup_compression.htm).
