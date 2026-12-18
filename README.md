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
  <strong>Parity:</strong> 570 / 789 verified ·
  <strong>CI:</strong> <a href=".github/workflows/ci.yml">GitHub Actions (Windows)</a> ·
  <strong>License:</strong> <a href="LICENSE">GPL-3.0</a>
</p>

---

## Status

All automated implementation, parity, optimization, benchmarking, installer, and CI work is complete:

* **Parity:** **570 / 789** rows verified in [docs/PARITY.md](docs/PARITY.md) (**0** automated TODOs remaining; see [docs/PARITY_VERIFIED.md](docs/PARITY_VERIFIED.md)).
* **Only remaining TODO:** The **219** manual, hardware, and clean-VM verification items documented across 58 sessions in [docs/MANUAL_CHECKS.md](docs/MANUAL_CHECKS.md) (plus `scripts/run-sandbox-tests.ps1` / `scripts/sandbox-verify.ps1` in Windows Sandbox or a disposable VM).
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
* **Single shared WebView2 host:** One `Lively.Player.Web.exe` process hosts all web wallpapers with `--process-per-site` same-origin renderer sharing (cutting Duplicate-mode renderers in half while keeping distinct wallpapers isolated and preserving independent pause, resume, and screenshots).
* **Centralized telemetry:** One PDH hardware sampler, WASAPI audio visualizer, and GSMTC now-playing service in `Lively.exe`—zero polling when no active wallpaper subscribes.
* **Smart playback & pause rules:** Automatic pause on fullscreen apps, foreground app rules, battery power, power saver, or Remote Desktop sessions, plus multi-monitor `Per Display`, `Span`, and `Duplicate` layouts.
* **Screensavers & GPU-accelerated ML/media:** Lightweight native `Lively.scr` stub, ONNX Runtime MiDaS depth-map generation with DirectML GPU execution (and automatic CPU fallback), hardware-accelerated video decoding (`mpv`/`libVLC`/WMF), and D3D11 GPU `BGRA → NV12` + hardware Media Foundation H.264 transcoding for animated WebP imports (with automatic software encode and pure-Rust WebP decode fallbacks).
* **Drop-in upstream data & API compatibility:** Loads and saves upstream `Settings.json`, `WallpaperLayout.json`, `ScreenSaverLayout.json`, `AppRules.json`, `LivelyInfo.json`, `LivelyProperties.json`, and `.zip` packages while preserving unknown JSON fields. Supports upstream CLI verbs (`Livelycu.exe`), gRPC named-pipe services, and all JavaScript callbacks (`livelyPropertyListener`, `livelySystemInformation`, `livelyAudioListener`, `livelyCurrentTrack`, `livelyWallpaperPlaybackChanged`).

---

## `old-lively` vs. `lively-rs` Comparison

Measured comparison between **`old-lively`** (upstream C# Lively Wallpaper 2.2.1.0) and **`lively-rs`** (Rust rewrite) on 2× 1920×1080 displays (Duplicate arrangement, native FPS, live hardware telemetry). Full methodology, caveats, and per-process attribution live in [bench/RESULTS.md](bench/RESULTS.md) and [installer/SIZE_REPORT.md](installer/SIZE_REPORT.md).

| Metric | `old-lively` (2.2.1.0) | `lively-rs` | Improvement | Attribution (Rust Code vs. External Runtimes) |
|---|---:|---:|---:|---|
| **CPU — Playing (`Simple System`, matched)** | 7.54 % | **2.42 %** | **-67.9 %** | Rust + helpers: `0.046 %` · WebView2: `2.374 %` |
| **Memory (Private WS) — Playing (matched)** | 436.09 MiB | **277.84 MiB** | **-36.3 %** | Rust + helpers: `12.03 MiB` · WebView2: `265.81 MiB` |
| **GPU 3D — Playing (matched)** | 1.218 % | **1.086 %** | **-10.8 %** | Rust: `0.000 %` · WebView2: `1.086 %` |
| **Processes — Playing** | 16 | **10** | **-37.5 %** | Rust + helpers: `4` · WebView2: `6` |
| **Idle (no wallpaper, isolated release)** | — | **0.000 % CPU · 2.24 MiB WS · 1 proc** | — | 100 % Rust (`Lively.exe`, `0.07` wake-ups/s) |
| **Paused (isolated release)** | — | **0.161 % CPU · 11.19 MiB WS · 0.03 % GPU** | — | Rust: `0.035 %` CPU / `7.77 MiB` WS |
| **Responsiveness (isolated release)** | — | Core ready `0.04–0.32 s` · UI open `0.23 s` · Switch `0.30 s` | — | Graceful shutdown `0.46–0.51 s` (`0` forced kills) |
| **Compressed Installer** | 207.96 MiB | **153.98 MiB** | **-26.0 %** | Rust binaries: `37.35 MiB` uncompressed; rest is bundled players, runtimes & packs |
| **Staged Installed Payload (Uncompressed)** | — | **~330.10 MiB** *(with `-SharedVlc` default)* | — | Rust binaries: `37.35 MiB` · Third-party players/runtimes/bundles: `~292.75 MiB` |

> **Note on the 90 % stretch goal:** Our Rust binaries account for only `0.02–0.05 %` CPU, `0.00 %` GPU, `2.2–15.8 MiB` Private WS, and `37.35 MiB` uncompressed on disk. **96–100 %** of active HTML/Canvas wallpaper cost lives inside Microsoft's WebView2 Chromium runtime, and most of the installer payload is third-party media runtimes (VLC `179.72 MiB`, mpv `63.52 MiB`, ONNX Runtime `13.55 MiB`, VC++ redist `17.99 MiB`) plus bundled wallpaper/theme packs (`34.03 MiB`).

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

Follow the 58 guided sessions in [docs/MANUAL_CHECKS.md](docs/MANUAL_CHECKS.md), or run the automated sandbox/VM guest checks inside Windows Sandbox or a disposable Windows VM:

```powershell
pwsh -File scripts/run-sandbox-tests.ps1 -PackageDirectory 'dist\<staged-folder>'
```

---

## Documentation Index

* [docs/REWRITE_STATUS.md](docs/REWRITE_STATUS.md) — Milestone checkpoints and remaining TODO summary
* [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md) — Process model, IPC, compatibility, and performance rules
* [docs/RUST_BUILD.md](docs/RUST_BUILD.md) — Detailed build, staging, and isolated-run instructions
* [docs/PARITY.md](docs/PARITY.md) & [docs/PARITY_VERIFIED.md](docs/PARITY_VERIFIED.md) — Full 789-row parity matrix and verification log
* [docs/MANUAL_CHECKS.md](docs/MANUAL_CHECKS.md) — The 219 remaining manual, hardware, and VM verification steps
* [bench/RESULTS.md](bench/RESULTS.md) — `old-lively` vs. `lively-rs` runtime, latency, and size comparison
* [installer/SIZE_REPORT.md](installer/SIZE_REPORT.md) & [installer/THIRD_PARTY.md](installer/THIRD_PARTY.md) — `old-lively` vs. `lively-rs` installer size breakdown and locked crate notices

---

## License & Attribution

Licensed under [GPL-3.0](LICENSE).

Based on upstream Lively Wallpaper by Dani John (`rocksdanister/lively`, preserved in this repository on the `old-lively` branch). Not affiliated with Unity Technologies, Godot, Shadertoy, or Microsoft.
