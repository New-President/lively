# Performance Results

Single status table across every performance line. Target: at least **90 % better** than upstream Lively 2.2.1.0 on every line without lowering quality or dropping features.

## Data Sources & Caveats

* **Matched whole-app playing runs (2026-12-17):** `bench/WHOLE_APP_RESULTS.md` (`pair-20261217-1207-1/4/5` upstream, `2/3/6` rewrite). Simple System wallpaper on 2x 1920x1080 displays, Duplicate, native FPS, live hardware data, release build, 120 s measured on the real desktop. Mean values across the 3 runs are shown; upstream runs were rejected by `whole_app.py` due to non-owned PDH counter sample warnings, though process trees were stable.
* **Isolated release alternating A/B/A/B runs (2026-12-18, Task D+E):** `bench/results/isolated-20261218-taske-{1A,2B,3A,4B}.json`. Release builds (`--no-desktop`, 2 virtual 1920x1080 displays, Duplicate, bench canvas fixtures `web-a`/`web-b`, 26 library wallpapers, 20 s per scenario, 3 s settle). `A` (`1A`, `3A`) is pre-Task-D/E baseline (`target-review/gemini-release-base`); `B` (`2B`, `4B`) is current release (`target-review/gemini-release/release` with `WebHost` command draining, Duplicate single-reload, concurrent `--multi` controller create, pipelined `restore`, and `--process-per-site`). Machine had no concurrent compiler builds, but installed upstream Lively was running and whole-machine CPU was 16.8–37.5 %; isolated numbers are therefore not quiet baselines.
* **Earlier contended isolated run (2026-12-18):** `bench/results/isolated-20261218-161500.json` ran under 85.6–99.9 % machine CPU (concurrent Rust builds), hitting the 5 s CLI deadline (`5.18 s` `set`, `5.15 s` `switch`). Under uncontended release runs (`2B`/`4B`), `set` is `1.17–1.33 s` and `switch` is `0.31–0.33 s` with zero deadline warnings.
* **Package & installer sizes (2026-12-18):** `installer/SIZE_REPORT.md` (1 MiB = 1,048,576 bytes). Compressed installer size `153.98 MiB` was measured before `-SharedVlc` became default in `scripts/package.ps1`.

## Performance Table

| Performance Line | Original (Upstream 2.2.1.0) | Rewrite (Measured) | % Better | Our Code vs. Parts We Don't Control (WebView2 / mpv / VLC) |
|---|---:|---:|---:|---|
| **CPU — Playing (matched Simple System, 2x 1080p Dup)** | 7.54 % (7.57 / 7.23 / 7.81) | 2.42 % (2.54 / 2.24 / 2.48) | 67.9 % | Ours + helpers: 0.046 % vs. WebView2: 2.374 % (mpv/VLC: 0) |
| **CPU — Playing (isolated canvas fixture, 2B/4B)** | not measured (needs user present) | 3.43 % (3.32 / 3.54; PC CPU 26–35 %) | not measured | Ours + helpers: 0.044 % vs. WebView2: 3.385 % (mpv/VLC: 0) |
| **CPU — Idle (no wallpaper, 2B/4B)** | not measured (needs user present) | 0.000 % (0.000 / 0.000; PC CPU 19–28 %) | not measured | Ours: 0.000 % vs. WebView2/mpv/VLC: not running (0 procs) |
| **CPU — Paused (2B/4B)** | not measured (needs user present) | 0.161 % (0.188 / 0.134; PC CPU 26–27 %) | not measured | Ours + helpers: 0.035 % vs. WebView2: 0.126 % (mpv/VLC: 0) |
| **CPU — Interface Open (playing, 2B/4B)** | not measured (needs user present) | 3.325 % (3.368 / 3.282; PC CPU 31–32 %) | not measured | Ours + helpers: 0.021 % vs. WebView2: 3.305 % (mpv/VLC: 0) |
| **Memory (Private WS) — Playing (matched Simple System)** | 436.09 MiB (434 / 427 / 447) | 277.84 MiB (275 / 279 / 279) | 36.3 % | Ours + helpers: 12.03 MiB vs. WebView2: 265.81 MiB (mpv/VLC: 0) |
| **Memory (Private WS / Commit) — Playing (isolated, 2B/4B)** | not measured (needs user present) | 149.01 MiB WS (147.57 / 150.45) / 275.50 MiB commit (271.08 / 279.93) | not measured | Ours + helpers: 7.68 / 11.02 MiB vs. WebView2: 141.33 / 264.49 MiB |
| **Memory (Private WS / Commit) — Idle (2B/4B)** | not measured (needs user present) | 2.24 MiB WS (2.25 / 2.23) / 3.03 MiB commit (3.04 / 3.02) | not measured | Ours: 2.24 / 3.03 MiB vs. WebView2/mpv/VLC: not running |
| **Memory (Private WS / Commit) — Paused (2B/4B)** | not measured (needs user present) | 11.19 MiB WS (11.21 / 11.18) / 226.78 MiB commit (231.65 / 221.91) | not measured | Ours + helpers: 7.77 / 11.08 MiB vs. WebView2: 3.42 / 215.70 MiB |
| **Memory (Private WS / Commit) — Interface Open (2B/4B)** | not measured (needs user present) | 81.49 MiB WS (80.11 / 82.88) / 278.19 MiB commit (271.51 / 284.87) | not measured | Ours + helpers: 15.82 / 20.88 MiB vs. WebView2: 65.67 / 257.30 MiB |
| **GPU 3D — Playing (matched Simple System)** | 1.218 % (1.21 / 1.23 / 1.21) | 1.086 % (1.07 / 1.07 / 1.12) | 10.8 % | Ours: 0.000 % vs. WebView2: 1.086 % (mpv/VLC: 0) |
| **GPU 3D — Playing (isolated canvas fixture, 2B/4B)** | not measured (needs user present) | 3.107 % (3.095 / 3.118) | not measured | Ours: 0.000 % vs. WebView2: 3.107 % |
| **GPU 3D — Idle / Paused (2B/4B)** | not measured (needs user present) | 0.000 % / 0.033 % (0.065 / 0.000) | not measured | Ours: 0.000 % vs. WebView2: 0.000 % / 0.033 % |
| **GPU 3D — Interface Open (playing, 2B/4B)** | not measured (needs user present) | 2.896 % (2.907 / 2.885) | not measured | Ours: 0.000 % vs. WebView2: 2.896 % |
| **Dedicated VRAM — Idle / Playing / Paused / UI Open (2B/4B)** | not measured (needs user present) | 0.00 / 97.84 / 89.07 (97.17 / 80.96) / 97.34 (92.62 / 102.06) MiB | not measured | Ours: 0.00 MiB vs. WebView2: 100 % of VRAM |
| **Power (RAPL Package Watts)** | not measured (machine-wide counter; needs quiet paired runs with user present) | not measured cleanly (machine had installed Lively active; 17–38 % PC CPU) | not measured | Machine-wide counter; cannot be split per process without quiet A/B runs |
| **Disk I/O (Read / Write bytes over 20 s isolated, 2B/4B mean)** | not measured (needs user present) | Idle: 0 / 0; Playing: 2.98 MB / 3.08 MB; Paused: 70 KB / 340 KB; UI: 2.94 MB / 3.10 MB | not measured | Ours: Idle/Playing 0 / 0 B; Paused ~2 KB; UI ~0.9 KB vs. WebView2: >99.9 % of I/O |
| **Network Use** | not measured (machine-wide counter; needs quiet paired runs) | not measured per-process (only machine-wide counter available; fixtures are local) | not measured | Machine-wide counter only |
| **Wake-ups (Context Switches/s — isolated, 2B/4B)** | not measured (needs user present) | Idle: 0.07/s (0.074 / 0.073); Playing: 2710.7/s (2648 / 2773); Paused: 153.6/s (197 / 110); UI: 2502.1/s (2526 / 2478) | not measured | Playing: Ours 75.9/s vs. WebView2 2634.8/s; UI: Ours 78.8/s vs. WebView2 2423.3/s |
| **Processes — Playing (matched / isolated 2B/4B)** | 16 (matched Simple System) | 11 (matched pre-Task-E) / **10** (isolated playing, 2B/4B) / 1 (idle) / **12** (UI open, 2B/4B) | 31.3 % (matched; `--process-per-site` cuts 1 more renderer on Duplicate) | Isolated playing: Ours + helpers 4 vs. WebView2 **6** (down from 7); UI: Ours+helpers 6, WebView2 **6** |
| **Threads — Idle / Playing / Paused / UI Open (isolated, 2B/4B)** | not measured (needs user present) | 6.5 / **205.9** (207.3 / 204.5) / **199.5** (199.5 / 199.5) / **205.9** (207.5 / 204.3) | not measured | Playing: Ours + helpers 29.0 vs. WebView2 **176.9** (down from 202.8); UI: Ours+helpers 37.0 vs. WebView2 **168.9** |
| **Handles — Idle / Playing / Paused / UI Open (isolated, 2B/4B)** | not measured (needs user present) | 209.3 / **3841.1** (3829.5 / 3852.8) / **3891.3** (3878.0 / 3904.5) / **4324.3** (4316.0 / 4332.5) | not measured | Playing: Ours + helpers 774.0 vs. WebView2 **3067.1** (down from 3435.8); UI: Ours+helpers 1215.5 vs. WebView2 **3108.8** |
| **Speed — Core Start to Ready (2B/4B)** | not measured (needs user present) | 0.316 s / 0.044 s | not measured | Ours: 100 % (`Lively.exe`) |
| **Speed — Set Wallpaper to First Frame / RPC Return (2B/4B)** | not measured (needs user present) | 1.559 s / 1.367 s first frame; 1.332 s / 1.174 s return (0 deadline hits) | not measured | Split across core, player spawn, WebView2 init and page load |
| **Speed — Switch Wallpaper to First Frame / RPC Return (2B/4B)** | not measured (needs user present) | 0.304 s / 0.300 s first frame; 0.327 s / 0.310 s return (0 deadline hits) | not measured | Split across close, create, WebView2 load |
| **Speed — Interface Open (2B/4B)** | not measured (needs user present) | 0.228 s / 0.229 s | not measured | Ours: 100 % (`Lively.UI.exe`) |
| **Speed — Library Open (26 wallpapers, 2B/4B)** | not measured (needs user present) | 0.967 s / 0.288 s | not measured | Ours: `Lively.UI.exe` + `Lively.exe` |
| **Speed — Import Wallpaper (real `setwp` RPC, 2B/4B)** | not measured (needs user present) | 0.718 s / 0.660 s | not measured | Ours + Windows Shell thumbnailer + WMF media player |
| **Speed — Core Shutdown (2B/4B)** | not measured (needs user present) | 0.458 s / 0.505 s (`gracefulShutdown: true`, `forceStoppedProcesses: 0`) | not measured | Core + WebView2 graceful exit |
| **Size — Compressed Installer** | 207.96 MiB (218,063,717 B) | 153.98 MiB (161,463,857 B; pre-`-SharedVlc` default) | 26.0 % | Ours (Rust exes): 37.35 MiB uncomp. vs. VLC 179.72 + libVLC 136.43 + mpv 63.52 + VC++ 17.99 + ONNX 13.55 + WebView2 bootstrapper 1.90 + bundles 34.03 MiB uncomp. |
| **Size — Installed Payload (Uncompressed)** | not measured (installed upstream directory not inspected) | 466.53 MiB measured (calculated ~330.10 MiB with `-SharedVlc` default; rebuild pending) | not measured | Ours: 37.35 MiB (current `4B` exes: `Lively.exe` 8.66 + `lively-player-web.exe` 2.02 + `Lively_Player_Media.exe` 0.50 + `lively-watchdog.exe` 0.19 + `lively-ui.exe` 22.48 MiB) vs. third-party players/runtimes/bundles |
| **Size — App Data Profile** | not measured (installed upstream data folder is protected) | 6.96 MiB (7,300,489 B in isolated `4B`; 43.25 MiB expanded bundle ZIPs on first run) | not measured | Isolated run profile is mostly WebView2 cache + fixture copies |

## Alternating Release A/B/A/B Summary (Task D + Task E, 2026-12-18)

Comparing `A` (`1A`/`3A`, pre-Task-D/E baseline `target-review/gemini-release-base`) against `B` (`2B`/`4B`, current `target-review/gemini-release/release` with Task D + `--process-per-site`), 2x 1920x1080 Duplicate web fixtures, 20 s per scenario, 3 s settle:

| Scenario / Metric | 1A (base) | 2B (new) | 3A (base) | 4B (new) | Mean Delta (B vs A) |
|---|---:|---:|---:|---:|---:|
| **Playing — Processes** | 11 | **10** | 11 | **10** | **-1 process (-9.1 %)** |
| **Playing — Private Commit (MiB)** | 299.55 | **271.08** | 283.97 | **279.93** | **-16.25 MiB (-5.6 %)** |
| **Playing — Private WS (MiB)** | 141.36 | 147.57 | 136.65 | 150.45 | +10.00 MiB (+7.2 %) |
| **Playing — Threads** | 231.50 | **207.25** | 230.00 | **204.50** | **-24.88 (-10.8 %)** |
| **Playing — Handles** | 4213.25 | **3829.50** | 4206.25 | **3852.75** | **-368.63 (-8.8 %)** |
| **Playing — CPU %** | 3.331 | 3.317 | 3.647 | 3.539 | -0.061 pp (-1.7 %) |
| **Paused — Processes** | 11 | **10** | 11 | **10** | **-1 process (-9.1 %)** |
| **Paused — Private WS (MiB)** | 11.40 | **11.21** | 11.36 | **11.18** | **-0.19 MiB (-1.7 %)** |
| **Paused — Private Commit (MiB)** | 235.24 | **231.65** | 237.70 | **221.91** | **-9.69 MiB (-4.1 %)** |
| **Paused — Threads / Handles** | 218.0 / 4221.5 | **199.5 / 3878.0** | 218.0 / 4220.5 | **199.5 / 3904.5** | **-18.5 thr / -329.8 hdl** |
| **Interface Open — Processes** | 13 | **12** | 14 | **12** | **-1.5 procs (-11.1 %)** |
| **Interface Open — Private WS (MiB)** | 105.11 | **80.11** | 100.42 | **82.88** | **-21.27 MiB (-20.7 %)** |
| **Interface Open — Private Commit (MiB)** | 298.41 | **271.51** | 372.47 | **284.87** | **-57.25 MiB (-17.1 %)** |
| **Interface Open — CPU %** | 3.750 | **3.368** | 4.018 | **3.282** | **-0.559 pp (-14.4 %)** |
| **Interface Open — Context Switches/s** | 3225.9 | **2525.9** | 3211.8 | **2478.2** | **-716.8/s (-22.3 %)** |
| **Interface Open — Threads / Handles** | 227.8 / 4670.5 | **207.5 / 4316.0** | 243.8 / 5081.0 | **204.3 / 4332.5** | **-29.9 thr / -551.5 hdl** |
| **Switch — First Frame / RPC Return (s)** | 0.342 / 0.365 | **0.304 / 0.327** | 0.264 / 0.311 | 0.300 / 0.310 | 0.302 s / 0.319 s |
