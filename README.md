<p align="center">
  <img alt="Lively Wallpaper" src="resources/figma_promo_16x9.jpg" width="480" />
</p>

<h1 align="center">Lively Wallpaper (<code>lively-rs</code>)</h1>

Lively Wallpaper (`lively-rs`) is a Windows x64 Rust rewrite of Lively Wallpaper 2.2.1.0. It runs animated and interactive desktop wallpapers on Windows 10 1903 or later without the .NET or WindowsAppSDK runtimes, using Rust 2024 and Slint under [GPL-3.0](LICENSE).

## Status

- **Parity:** all 802 rows that apply were verified. What is open is in [docs/REWRITE_STATUS.md](docs/REWRITE_STATUS.md).
- **Performance:** Against upstream Lively 2.2.1.0, the start takes 0.04 s instead of 2.50 s, an idle Lively holds 0.6 MiB instead of 26 MiB in RAM, and the installer has 14 MiB instead of 208 MiB. A paused wallpaper needs about 96 % less processor time. A playing web wallpaper gains little, because WebView2 does nearly all of its work in both apps. Every value, also the worse ones: [bench/RESULTS.md](bench/RESULTS.md).
- **Branches:** `lively-rs` is the active rewrite; `old-lively` preserves upstream C# 2.2.1.0 (`core-separation`). The C# source in `src/` stays as the reference until the remaining checks pass.

## Features

- **Wallpaper types:** Video, GIF, pictures (Lively's own player, Media Foundation, the Windows desktop picture API, mpv downloaded when a wallpaper needs it, optional VLC/libVLC), HTML/WebGL/WebAudio pages, URLs, YouTube and Shadertoy embeds, and apps or games (Unity, Godot, BizHawk).
- **Playback and displays:** Multi-monitor Per Display, Span, and Duplicate layouts; pause rules for fullscreen apps, per-app rules, battery, power saver, and Remote Desktop; screensaver stub; CPU depth-map wallpapers; animated WebP to H.264 `.mp4` conversion; hardware, audio, and now-playing feeds when a wallpaper subscribes.
- **Built-in wallpapers and gallery:** Three small wallpapers ship in the installer. The library offers the other nine with their picture and size, and downloads one when you click it. Upstream's gallery server no longer resolves, so the gallery is empty in both builds.
- **Upstream compatibility:** Reads and writes upstream config files, layouts, and `.zip` packages while preserving unknown JSON fields, and supports upstream `Livelycu.exe` commands and wallpaper JavaScript callbacks.

## Install and upgrade

Requires Windows 10 version 1903 (build 18362) or later on x64. Setup checks for Evergreen WebView2 Runtime and downloads and runs Microsoft's bootstrapper only if missing, before touching any older installation. No separate .NET, WindowsAppSDK, or Visual C++ runtime install is needed. Setup defaults to per-user, lets you choose all-users on startup, and adds a current-user Windows startup entry.

[installer/lively.iss](installer/lively.iss) builds two identities:

- **Side-by-side (`/DSideBySide`):** Installs as `Lively Wallpaper Rust` with its own data folder (`%LOCALAPPDATA%\Lively Wallpaper Rust`) and startup entry (`LivelyRust`). Existing upstream Lively, its settings, and its wallpapers are untouched.
- **Upgrade (`/DRelease`):** Installs as `Lively Wallpaper` and replaces an installed upstream Lively. Setup asks you to close any running Lively, silently uninstalls the previous program files, and keeps your existing settings and wallpapers in `%LOCALAPPDATA%\Lively Wallpaper`. Wallpapers already in your library are not redownloaded.
- **Uninstall:** Offers to close the running app, removes program files and the startup entry, and asks whether to delete the data folder (defaulting to No).
- **VLC:** Left out of default packages, matching upstream releases. Place VLC in `<app>\plugins\vlc` (or stage with `-IncludeVlc`) to enable the VLC players.

## Programs

| Binary | Crate | Role |
|---|---|---|
| `Lively.exe` | `lively-core` | Core service, desktop wallpaper layer, pause rules, tray, telemetry |
| `Lively.UI.exe` | `lively-ui` | Settings, library, customise panel, and preview window |
| `Lively.Player.Web.exe` | `lively-player-web` | Shared WebView2 host for web, URL, Shadertoy, and YouTube wallpapers |
| `Lively.Player.Media.exe` | `lively-player-media` | Media Foundation, WIC, and libVLC video, GIF, and picture player |
| `Lively.Watchdog.exe` | `lively-watchdog` | Crash cleanup watchdog |
| `Livelycu.exe` | `lively-cli` | Command-line client (`app`, `setwp`, `setprop`, `closewp`, `screensaver`, `seekwp`, `screenshot`) |
| `Lively.scr` | `lively-screensaver` | Windows screensaver stub |

## Building and testing

See [docs/RUST_BUILD.md](docs/RUST_BUILD.md) for prerequisites, runtime files, installer and MSIX builds, opt-in tests, and Sandbox/VM checks. Never run a development build against `%LOCALAPPDATA%\Lively Wallpaper`.

```powershell
pwsh -File scripts/build-release.ps1
pwsh -File scripts/package.ps1 -Profile release -RuntimeDirectory '<runtime-dir>'
pwsh -File scripts/run-isolated.ps1 -PackageDirectory '<staged-dir>' -ShowUi

cargo fmt --all -- --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked
python -m unittest discover -s bench -p "test_*.py" -v
python -m unittest discover -s installer/tests -p "test_*.py" -v
```

## Documentation

- [docs/RUST_BUILD.md](docs/RUST_BUILD.md): Build, staging, installer, MSIX, isolated runs, and tests
- [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md): Process model, crates, IPC, and differences from upstream
- [docs/REWRITE_STATUS.md](docs/REWRITE_STATUS.md): Done, open items, and known limits
- [docs/PARITY.md](docs/PARITY.md) and [docs/PARITY_VERIFIED.md](docs/PARITY_VERIFIED.md): Every behaviour of the original with its state, and the evidence
- [docs/MANUAL_CHECKS.md](docs/MANUAL_CHECKS.md): A short tour for what only a person can judge
- [bench/RESULTS.md](bench/RESULTS.md) and [bench/WHOLE_APP.md](bench/WHOLE_APP.md): Every measured value against upstream, and how it is measured
- [installer/SIZE_REPORT.md](installer/SIZE_REPORT.md) and [installer/THIRD_PARTY.md](installer/THIRD_PARTY.md): Installer sizes and third-party notices
- [CONTRIBUTING.md](CONTRIBUTING.md): Contribution rules and pre-PR checks

## License and credits

Licensed under [GPL-3.0](LICENSE).

Based on upstream Lively Wallpaper by Dani John (`rocksdanister/lively`, preserved in this repository on the `old-lively` branch). Not affiliated with Unity Technologies, Godot, Shadertoy, or Microsoft.
