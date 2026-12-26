<p align="center">
  <img src="assets/icons/rustly-300.png" width="112" alt="">
</p>

<h1 align="center">Rustly Wallpaper</h1>

<p align="center">
  <b>Animated and interactive wallpapers for Windows, powered by Rust.</b><br>
  Forked from <a href="https://github.com/rocksdanister/lively">Lively</a>. Everything the original does.<br>
  It starts in 0.04 seconds and takes up less than 1 MiB of memory while idle.
</p>

<p align="center">
  <a href="https://github.com/New-President/Rustly/actions/workflows/ci.yml"><img src="https://img.shields.io/github/actions/workflow/status/New-President/Rustly/ci.yml?branch=lively-rs&style=flat-square&label=tests" alt="State of the tests"></a>
  <img src="https://img.shields.io/badge/Windows-10%20%7C%2011-0078d4?style=flat-square" alt="Windows 10 and 11">
  <img src="https://img.shields.io/badge/Rust-2024-b7410e?style=flat-square" alt="Rust 2024">
  <a href="https://github.com/New-President/Rustly/releases/latest"><img src="https://img.shields.io/github/v/release/New-President/Rustly?style=flat-square&label=download" alt="Newest release"></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-GPL--3.0-3da639?style=flat-square" alt="GPL-3.0"></a>
</p>

<p align="center">
  <a href="#wallpapers">Wallpapers</a> ·
  <a href="#features">Features</a> ·
  <a href="#faster-and-smaller">Speed</a> ·
  <a href="#install">Install</a> ·
  <a href="#build">Build</a> ·
  <a href="#documentation">Documentation</a>
</p>

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: light)" srcset="docs/images/library-light.webp">
    <img src="docs/images/library-dark.webp" width="100%" alt="The library of Rustly over a running wallpaper on Windows 11">
  </picture>
</p>

## Wallpapers

<p align="center">
  <img src="docs/images/wallpapers.webp" width="100%" alt="Five of the wallpapers in motion">
</p>

Videos, GIFs, pictures, web pages, shaders and whole games can live behind your desktop icons. All twelve
official wallpapers are here. Three come with the installer, and the library downloads the others with one click.

<table>
  <tr>
    <td width="25%"><img src="docs/images/fluids.webp" alt=""><br><b>Fluids</b><br><sub>PavelDoGreat</sub></td>
    <td width="25%"><img src="docs/images/living-room.webp" alt=""><br><b>Living Room</b><br><sub>rocksdanister</sub></td>
    <td width="25%"><img src="docs/images/matrix-rain.webp" alt=""><br><b>Matrix Rain</b><br><sub>parambirs, khuong</sub></td>
    <td width="25%"><img src="docs/images/medusae.webp" alt=""><br><b>Medusae</b><br><sub>Jay Weeks</sub></td>
  </tr>
  <tr>
    <td><img src="docs/images/music-tunnel.webp" alt=""><br><b>Music Tunnel</b><br><sub>rocksdanister</sub></td>
    <td><img src="docs/images/music-tv.webp" alt=""><br><b>Music TV</b><br><sub>rocksdanister</sub></td>
    <td><img src="docs/images/parallax.webp" alt=""><br><b>Parallax.js</b><br><sub>Matthew Wagerfield</sub></td>
    <td><img src="docs/images/periodic-table.webp" alt=""><br><b>Periodic Table</b><br><sub>Mike Golus</sub></td>
  </tr>
  <tr>
    <td><img src="docs/images/rain.webp" alt=""><br><b>Rain</b><br><sub>rocksdanister</sub></td>
    <td><img src="docs/images/simple-system.webp" alt=""><br><b>Simple System</b><br><sub>rocksdanister</sub></td>
    <td><img src="docs/images/the-hill.webp" alt=""><br><b>The Hill</b><br><sub>Yoichi Kobayashi</sub></td>
    <td><img src="docs/images/triangles.webp" alt=""><br><b>Triangles &amp; Light</b><br><sub>Maksim Surguy</sub></td>
  </tr>
</table>

## Features

- **Any kind of wallpaper:** video, GIF and pictures, web pages with WebGL and sound, YouTube and Shadertoy links, Unity and Godot games, and other programs
- **Make it yours:** change colours, speed and text of a wallpaper with its own controls, and save them for each screen
- **Several screens:** a wallpaper for each screen, one across all of them, or the same on every screen
- **Steps aside:** pauses for full-screen apps and games, on battery, in Remote Desktop, or by your own rule for each app
- **Reacts to your PC:** wallpapers can show the sound that plays, the current song, and the load of the processor, graphics card and memory
- **Screensaver:** every wallpaper also works as a Windows screensaver
- **Depth pictures:** turns a photo into a 3D wallpaper that follows the mouse, computed on your own PC
- **Automation:** control everything from the command line with `Livelycu.exe`

<table>
  <tr>
    <td width="50%"><img src="docs/images/customise.webp" alt="The controls of a wallpaper"><br><sub>Every wallpaper can bring its own controls</sub></td>
    <td width="50%"><img src="docs/images/control-panel.webp" alt="The control panel"><br><sub>Choose what runs on which screen</sub></td>
  </tr>
  <tr>
    <td><img src="docs/images/performance.webp" alt="The rules for pausing"><br><sub>Decide when wallpapers pause</sub></td>
    <td><img src="docs/images/offers.webp" alt="The library after the first start"><br><sub>Get the other official wallpapers with one click</sub></td>
  </tr>
</table>

## Faster and smaller

Measured against Lively Wallpaper 2.2.1.0 in fresh Windows Sandboxes on the same PC:

| What | Original | Rustly | Saved |
|---|---:|---:|---:|
| Start | 2.16 s | **0.04 s** | 98 % |
| Open the library | 1.52 s | **0.09 s** | 94 % |
| Memory while idle | 26.5 MiB | **0.6 MiB** | 98 % |
| Memory with a picture wallpaper | 64.7 MiB | **1.1 MiB** | 98 % |
| Memory with a playing video | 86.1 MiB | **9.3 MiB** | 89 % |
| Processor with a playing video | 0.60 % | **0.23 %** | 62 % |
| Processor with a paused web page | 1.28 % | **0.05 %** | 96 % |
| Installer | 208 MiB | **14 MiB** | 93 % |
| Installed files | 396 MiB | **39 MiB** | 90 % |

A **playing web wallpaper** gains less: 22 % less processor time and half the memory. Nearly all of that work
happens inside Microsoft's WebView2, which both apps use. All values, also the few that are worse, are in
[bench/RESULTS.md](bench/RESULTS.md), and [bench/WHOLE_APP.md](bench/WHOLE_APP.md) explains how they are measured.

## Install

**[Download the installer](https://github.com/New-President/Rustly/releases/latest/download/rustly_installer.exe)**
(14 MiB) and run it. It is not signed, so Windows may warn you: choose *More info*, then *Run anyway*.
What is new is on the page of the [release](https://github.com/New-President/Rustly/releases/latest).

You need Windows 10 version 1903 or later, 64-bit. Nothing else has to be installed first: no .NET, no Windows
App SDK. Setup only fetches Microsoft's WebView2 if your PC does not have it.

- **Coming from the original?** Setup replaces it and keeps your wallpapers and settings.
- **Want to try it first?** You can [build](#build) a side-by-side edition. It installs next to the original with its own settings and leaves the original alone.
- **Uninstalling** asks before it deletes your wallpapers and settings. The default is to keep them.

Existing settings, layouts, `.zip` wallpapers, `Livelycu` commands and the wallpaper API work as before.
The online gallery is empty in both apps, because the server of the original no longer answers.

## Build

You need Rust, the Visual Studio C++ build tools and PowerShell 7. [docs/BUILD.md](docs/BUILD.md) has the
details, the runtime files, the installer and the checks in virtual machines.

```powershell
pwsh -File scripts/build-release.ps1
pwsh -File scripts/package.ps1 -Profile release -RuntimeDirectory '<runtime-dir>'
pwsh -File scripts/run-isolated.ps1 -PackageDirectory '<staged-dir>' -ShowUi
```

`run-isolated.ps1` uses a data folder of its own, so an installed Rustly or Lively is not touched. Before a pull request:

```powershell
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked
```

<details>
<summary><b>Which program does what</b></summary>
<br>

| Program | Crate | Job |
|---|---|---|
| `Lively.exe` | `lively-core` | Runs in the background: wallpapers, pause rules, tray icon |
| `Lively.UI.exe` | `lively-ui` | The window with library and settings, only running while it is open |
| `Lively.Player.Web.exe` | `lively-player-web` | Web pages, Shadertoy and YouTube through WebView2 |
| `Lively.Player.Media.exe` | `lively-player-media` | Videos, GIFs and pictures |
| `Lively.Watchdog.exe` | `lively-watchdog` | Cleans up if the app crashes |
| `Livelycu.exe` | `lively-cli` | The command line |
| `Lively.scr` | `lively-screensaver` | The Windows screensaver |

</details>

## Documentation

- [Architecture](docs/ARCHITECTURE.md): how the programs work together, and what differs from the original
- [Build guide](docs/BUILD.md): programs, package, installer and releases
- [Test guide](docs/TESTING.md): all tests and checks, also in virtual machines
- [State of the rewrite](docs/REWRITE_STATUS.md): known limits, speed and ideas
- [Parity](docs/PARITY.md): 804 behaviours of the original, and the check of each
- [Results](bench/RESULTS.md): every measured value
- [Sizes](installer/SIZE_REPORT.md) and [third-party notices](installer/THIRD_PARTY.md): what is in the installer
- [Contributing](CONTRIBUTING.md): how to help
- [Privacy](PRIVACY.md): what the app looks at, and when it uses the internet

## Credits

Rustly is a fork of [Lively Wallpaper](https://github.com/rocksdanister/lively) by Dani John (rocksdanister), rewritten
in Rust from version 2.2.1.0. The programs keep their old names, such as `Lively.exe`, so that everything made for
Lively still works. The original C# source is kept on the
[`old-lively`](https://github.com/New-President/Rustly/tree/old-lively) branch. If you like Lively, please
[support the original project](https://github.com/rocksdanister/lively). The wallpapers belong to the authors named above.

Licensed under the [GPL-3.0](LICENSE). Not affiliated with Microsoft, Unity Technologies, Godot or Shadertoy.
