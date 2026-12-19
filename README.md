<p align="center">
  <img alt="Lively Wallpaper" src="resources/figma_promo_16x9.jpg" width="480" />
</p>

<h1 align="center">Lively Wallpaper (Rust Rewrite — <code>lively-rs</code>)</h1>

<p align="center">
  A native Windows x64 Rust rewrite of Lively Wallpaper targeting v2.2.1.0 feature parity with drastically lower host overhead and no .NET or WindowsAppSDK runtime.
</p>

<p align="center">
  <strong>Platform:</strong> Windows x64 ·
  <strong>Toolchain:</strong> Rust 2024 Edition ·
  <strong>Parity:</strong> 579 / 789 verified ·
  <strong>CI:</strong> <a href=".github/workflows/ci.yml">GitHub Actions (Windows)</a> ·
  <strong>License:</strong> <a href="LICENSE">GPL-3.0</a>
</p>

---

## Status

The Rust rewrite builds on Windows x64. Feature parity, performance validation, and installer verification are in progress.

* **Parity:** **579 / 789** rows marked verified in [docs/PARITY.md](docs/PARITY.md). See [docs/PARITY_VERIFIED.md](docs/PARITY_VERIFIED.md) for the scope of the evidence.
* **Open checks (210 remaining):** **161** automated checks (78 host-automated, 83 VM/Sandbox-automated) are tracked in [docs/AUTOMATED_CHECKS.md](docs/AUTOMATED_CHECKS.md) (plus `scripts/run-sandbox-tests.ps1` / `scripts/sandbox-verify.ps1`); **49** manual human/hardware checks are grouped in [docs/MANUAL_CHECKS.md](docs/MANUAL_CHECKS.md).
* **Repository branches:**
  * **`lively-rs`** *(default branch)* — Active Rust rewrite.
  * **`old-lively`** — Original upstream C# Lively Wallpaper 2.2.1.0 codebase (`core-separation`).

> The C# reference source under `src/` remains in the repository until the remaining VM/manual checks are signed off.

---

## Key Features & Compatibility

<p align="center">
  <img src="resources/main_preview.gif" width="600" height="338" alt="Lively Wallpaper preview" />
</p>

* **Wallpaper types:** Video, GIF, pictures (WMF, mpv, libVLC, external VLC, Windows desktop picture API), interactive HTML/WebGL/WebAudio pages, URLs, YouTube & Shadertoy embeds, and desktop applications/games (Unity, Godot, BizHawk).
* **Native Rust core & Fluent UI:** Pure Rust core (`Lively.exe`) and Windows 11 Fluent-styled interface (`Lively.UI.exe`) built with Slint—no .NET or WindowsAppSDK required.
* **Single shared WebView2 host:** One `Lively.Player.Web.exe` process hosts all web wallpapers with `--process-per-site` same-origin renderer sharing, with distinct wallpapers isolated and independent pause, resume, and screenshots.
* **Centralized telemetry:** One PDH hardware sampler, WASAPI audio visualizer, and GSMTC now-playing service in `Lively.exe`—zero polling when no active wallpaper subscribes.
* **Smart playback & pause rules:** Automatic pause on fullscreen apps, foreground app rules, battery power, power saver, or Remote Desktop sessions, plus multi-monitor `Per Display`, `Span`, and `Duplicate` layouts.
* **Screensavers, depth wallpapers, and media:** Lightweight native `Lively.scr` stub, ONNX Runtime MiDaS depth-map generation on CPU, hardware-accelerated video decoding (`mpv`/`libVLC`/WMF), and D3D11 GPU `BGRA → NV12` + hardware Media Foundation H.264 transcoding for animated WebP imports (with automatic software encode and pure-Rust WebP decode fallbacks).
* **Drop-in upstream data & API compatibility:** Loads and saves upstream `Settings.json`, `WallpaperLayout.json`, `ScreenSaverLayout.json`, `AppRules.json`, `LivelyInfo.json`, `LivelyProperties.json`, and `.zip` packages while preserving unknown JSON fields. Supports upstream CLI verbs (`Livelycu.exe`), gRPC named-pipe services, and all JavaScript callbacks (`livelyPropertyListener`, `livelySystemInformation`, `livelyAudioListener`, `livelyCurrentTrack`, `livelyWallpaperPlaybackChanged`).

---

## `old-lively` vs. `lively-rs` Comparison

The historical whole-app runs and isolated measurements are recorded in [bench/RESULTS.md](bench/RESULTS.md). All three upstream runs in the historical comparison failed the collector’s checks. A fresh paired comparison is pending. See [installer/SIZE_REPORT.md](installer/SIZE_REPORT.md) for the staged payload and installer build.

---

## Architecture & Workspace Layout

See [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md) for the full process and IPC design.

### Runtime Processes

| Binary | Crate | Role |
|---|---|---|
| `Lively.exe` | `lively-core` | Core daemon, desktop `WorkerW`/Progman layer, playback rules, gRPC pipe server, tray, centralized telemetry |
| `Lively.UI.exe` | `lively-ui` | Slint Fluent settings, library, gallery, customise panel, and preview dialog (runs only while open) |
| `Lively.Player.Web.exe` | `lively-player-web` | Shared Win32 STA WebView2 host for all web/URL/Shadertoy/YouTube wallpapers |
| `Lively.Player.Media.exe` | `lively-player-media` | Native WMF / WIC and libVLC video, GIF, and picture player |
| `Lively.Watchdog.exe` | `lively-watchdog` | Lightweight pipe-blocked crash cleanup watchdog |
| `Livelycu.exe` | `lively-cli` | Command-line automation client (`setwp`, `app`, `setprop`, `seekwp`, `screensaver`, `screenshot`) |
| `Lively.scr` | `lively-screensaver` | Native Windows screensaver stub forwarding to the running core |

### Workspace Crates (`crates/`)

| Crate | Responsibility |
|---|---|
| `lively-models` | Upstream-compatible JSON schemas, settings, IPC message enums, and property models |
| `lively-common` | Paths, JSON storage, archive/ZIP import & export, URL parsers, localization, media conversion |
| `lively-ipc` | Tonic/Prost gRPC definitions and per-user Windows named-pipe transport |
| `lively-desktop` | Display enumeration, classic/raised `WorkerW` desktop layering, input forwarding, occlusion/pause rules |
| `lively-sysinfo` | Centralized PDH hardware usage, WASAPI FFT audio visualizer, and GSMTC now-playing monitor |
| `lively-shell` | System tray icon/menu, taskbar accent theming, startup registration |
| `lively-gallery` | Gallery API client, cache, and wallpaper downloads |
| `lively-ml` | ONNX Runtime MiDaS depth inference and depth-wallpaper packaging |
| `lively-core` | Main service host orchestrating players, RPC, preview staging, updater, and screensaver |
| `lively-ui` | Slint Fluent GUI application |
| `lively-player-web` | Shared WebView2 wallpaper host |
| `lively-player-media` | WMF/WIC and libVLC player process |
| `lively-cli` | Automation CLI binary |
| `lively-watchdog` | Orphan-process watchdog binary |
| `lively-screensaver` | Windows `.scr` screensaver stub |

---

## Building, Running & Testing

**Prerequisites:** Windows x64, stable Rust MSVC toolchain (`rustfmt`, `clippy`), Visual Studio C++ Build Tools + Windows SDK, Evergreen WebView2 Runtime, PowerShell 7.2+, and Python 3 (for benchmark/installer tests). Inno Setup 6 is optional for compiling `lively_installer.exe`.

### Build

```powershell
cargo build --release --locked
```

### Stage & Run Isolated (Safe Alongside Installed Lively)

Never run a development build against your live `%LOCALAPPDATA%\Lively Wallpaper` profile. Use the staging and isolated-run scripts instead (details in [docs/RUST_BUILD.md](docs/RUST_BUILD.md)):

```powershell
# Stage a package (add -RuntimeDirectory <path> for release bundles with -SharedVlc enabled by default)
pwsh -File scripts/package.ps1 -Profile release -RuntimeDirectory 'D:\path\to\runtimes'

# Launch with a private profile, private pipe, and non-desktop windows
pwsh -File scripts/run-isolated.ps1 -PackageDirectory 'dist\<staged-folder>' -ShowUi
```

### Run Automated Verification

```powershell
# Format & strict lints
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --locked -- -D warnings

# Rust workspace tests
cargo test --workspace --locked

# Benchmark & installer unit tests
python -m unittest discover -s bench -p "test_*.py" -v
python -m unittest discover -s installer/tests -p "test_*.py" -v
```

### Run Remaining VM / Manual Checks

Track the 161 automated open checks in [docs/AUTOMATED_CHECKS.md](docs/AUTOMATED_CHECKS.md), follow the 7 guided manual sessions (49 rows) in [docs/MANUAL_CHECKS.md](docs/MANUAL_CHECKS.md), or run the automated sandbox/VM guest checks inside Windows Sandbox or a disposable Windows VM:

```powershell
pwsh -File scripts/run-sandbox-tests.ps1 -PackageDirectory 'dist\<staged-folder>'
```

---

## Documentation Index

* [docs/REWRITE_STATUS.md](docs/REWRITE_STATUS.md) — Milestone checkpoints and remaining TODO summary
* [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md) — Process model, IPC, compatibility, and performance rules
* [docs/RUST_BUILD.md](docs/RUST_BUILD.md) — Detailed build, staging, and isolated-run instructions
* [docs/PARITY.md](docs/PARITY.md) & [docs/PARITY_VERIFIED.md](docs/PARITY_VERIFIED.md) — Full 789-row parity matrix and verification log
* [docs/AUTOMATED_CHECKS.md](docs/AUTOMATED_CHECKS.md) — Backlog for the 161 automated open parity rows (78 host, 83 VM/Sandbox)
* [docs/MANUAL_CHECKS.md](docs/MANUAL_CHECKS.md) — Guided checks for the 49 manual open parity rows
* [bench/RESULTS.md](bench/RESULTS.md) — `old-lively` vs. `lively-rs` runtime, latency, and size comparison
* [installer/SIZE_REPORT.md](installer/SIZE_REPORT.md) & [installer/THIRD_PARTY.md](installer/THIRD_PARTY.md) — `old-lively` vs. `lively-rs` installer size breakdown and locked crate notices

---

## License & Attribution

Licensed under [GPL-3.0](LICENSE).

Based on upstream Lively Wallpaper by Dani John (`rocksdanister/lively`, preserved in this repository on the `old-lively` branch). Not affiliated with Unity Technologies, Godot, Shadertoy, or Microsoft.
