# Performance Results: `old-lively` vs. `lively-rs`

The target is at least 90% improvement over upstream Lively 2.2.1.0 for each metric, with the same workloads and quality. The current table records installer sizes and historical measurements. A complete accepted runtime comparison is pending.

## Data Sources & Caveats

* **Matched whole-app playing runs (2026-12-17):** `bench/WHOLE_APP_RESULTS.md` (`pair-20261217-1207-1/4/5` for `old-lively`, `2/3/6` for `lively-rs`). Simple System wallpaper on 2× 1920×1080 displays, Duplicate, native FPS, live hardware data, release build, 120 s measured on the real desktop. All three upstream runs failed the collector’s checks because it recorded invalid counter samples. The rows keep the raw means for diagnosis and omit improvement percentages. Both builds predate the verification fixes.
* **Isolated release runs (2026-12-18):** `bench/results/isolated-20261218-taske-{2B,4B}.json` (two release runs of `lively-rs` with `--no-desktop`, 2 virtual 1920×1080 displays, Duplicate, bench canvas fixtures `web-a`/`web-b`, 26 library wallpapers, 20 s per scenario, 3 s settle). No concurrent compiler builds were running, though installed `old-lively` remained active (whole-machine CPU 19–35 %); these are historical rewrite-only observations. CPU values came from the collector before the sampling-window fix.
* **Package and installer sizes:** The shared-VLC release build for `c782a01c` is documented in [SIZE_REPORT.md](../installer/SIZE_REPORT.md).

## `old-lively` vs. `lively-rs` Comparison

| Performance Line | `old-lively` (2.2.1.0) | `lively-rs` (Measured) | % Better | Rust Code vs. External Runtimes (WebView2 / mpv / VLC) |
|---|---:|---:|---:|---|
| **CPU — Playing (matched Simple System, 2× 1080p Dup)** | 7.54 % (7.57 / 7.23 / 7.81) | **2.42 %** (2.54 / 2.24 / 2.48) | rejected pair | Rust + helpers: 0.046 % vs. WebView2: 2.374 % (mpv/VLC: 0) |
| **CPU — Playing (isolated canvas fixture)** | not measured (needs user present) | 3.43 % (3.32 / 3.54; PC CPU 26–35 %) | not measured | Rust + helpers: 0.044 % vs. WebView2: 3.385 % (mpv/VLC: 0) |
| **CPU — Idle (no wallpaper, isolated)** | not measured (needs user present) | **0.000 %** (0.000 / 0.000; PC CPU 19–28 %) | not measured | Rust: 0.000 % vs. WebView2/mpv/VLC: not running (0 procs) |
| **CPU — Paused (isolated)** | not measured (needs user present) | 0.161 % (0.188 / 0.134; PC CPU 26–27 %) | not measured | Rust + helpers: 0.035 % vs. WebView2: 0.126 % (mpv/VLC: 0) |
| **CPU — Interface Open (playing, isolated)** | not measured (needs user present) | 3.325 % (3.368 / 3.282; PC CPU 31–32 %) | not measured | Rust + helpers: 0.021 % vs. WebView2: 3.305 % (mpv/VLC: 0) |
| **Memory (Private WS) — Playing (matched Simple System)** | 436.09 MiB (434 / 427 / 447) | **277.84 MiB** (275 / 279 / 279) | rejected pair | Rust + helpers: 12.03 MiB vs. WebView2: 265.81 MiB (mpv/VLC: 0) |
| **Memory (Private WS / Commit) — Playing (isolated)** | not measured (needs user present) | 149.01 MiB WS (147.57 / 150.45) / 275.50 MiB commit (271.08 / 279.93) | not measured | Rust + helpers: 7.68 / 11.02 MiB vs. WebView2: 141.33 / 264.49 MiB |
| **Memory (Private WS / Commit) — Idle (isolated)** | not measured (needs user present) | **2.24 MiB WS** (2.25 / 2.23) / **3.03 MiB commit** (3.04 / 3.02) | not measured | Rust: 2.24 / 3.03 MiB vs. WebView2/mpv/VLC: not running |
| **Memory (Private WS / Commit) — Paused (isolated)** | not measured (needs user present) | 11.19 MiB WS (11.21 / 11.18) / 226.78 MiB commit (231.65 / 221.91) | not measured | Rust + helpers: 7.77 / 11.08 MiB vs. WebView2: 3.42 / 215.70 MiB |
| **Memory (Private WS / Commit) — Interface Open (isolated)** | not measured (needs user present) | 81.49 MiB WS (80.11 / 82.88) / 278.19 MiB commit (271.51 / 284.87) | not measured | Rust + helpers: 15.82 / 20.88 MiB vs. WebView2: 65.67 / 257.30 MiB |
| **GPU 3D — Playing (matched Simple System)** | 1.218 % (1.21 / 1.23 / 1.21) | **1.086 %** (1.07 / 1.07 / 1.12) | rejected pair | Rust: 0.000 % vs. WebView2: 1.086 % (mpv/VLC: 0) |
| **GPU 3D — Playing (isolated canvas fixture)** | not measured (needs user present) | 3.107 % (3.095 / 3.118) | not measured | Rust: 0.000 % vs. WebView2: 3.107 % |
| **GPU 3D — Idle / Paused (isolated)** | not measured (needs user present) | 0.000 % / 0.033 % (0.065 / 0.000) | not measured | Rust: 0.000 % vs. WebView2: 0.000 % / 0.033 % |
| **GPU 3D — Interface Open (playing, isolated)** | not measured (needs user present) | 2.896 % (2.907 / 2.885) | not measured | Rust: 0.000 % vs. WebView2: 2.896 % |
| **Dedicated VRAM — Idle / Playing / Paused / UI Open** | not measured (needs user present) | 0.00 / 97.84 / 89.07 (97.17 / 80.96) / 97.34 (92.62 / 102.06) MiB | not measured | Rust: 0.00 MiB vs. WebView2: 100 % of VRAM |
| **Power (RAPL Package Watts)** | not measured (needs quiet paired runs) | not measured cleanly (installed `old-lively` active; 19–35 % PC CPU) | not measured | Machine-wide counter; requires quiet paired runs |
| **Process I/O transfers (20 s isolated)** | not measured (needs user present) | Idle: 0 / 0; Playing: 2.98 MB / 3.08 MB; Paused: 70 KB / 340 KB; UI: 2.94 MB / 3.10 MB | unpaired | Rust: Idle/Playing 0 / 0 B; Paused ~2 KB; UI ~0.9 KB vs. WebView2: >99.9 % |
| **Physical disk reads and writes** | pending | machine-level only in the collector | pending | Per-process disk attribution needs disk-specific measurements. |
| **Network Use** | not measured (needs quiet paired runs) | not measured per-process (local fixtures; machine-wide counter only) | not measured | Machine-wide counter only |
| **Context switches/s (isolated)** | not measured (needs user present) | Idle: 0.07/s; Playing: 2,710.7/s; Paused: 153.6/s; UI: 2,502.1/s | not measured | Playing: Rust 75.9/s vs. WebView2 2,634.8/s; UI: Rust 78.8/s vs. WebView2 2,423.3/s |
| **Processes — Playing (historical Simple System pair)** | 16 in all three runs | 11 in all three runs | rejected pair | Same runs as the CPU, memory and GPU rows. |
| **Processes — Isolated Canvas** | pending | 10 playing · 1 idle · 12 UI open | unpaired | Playing: 4 Rust and helpers, 6 WebView2. UI open: 6 Rust and helpers, 6 WebView2. |
| **Threads — Idle / Playing / Paused / UI Open** | not measured (needs user present) | 6.5 / 205.9 / 199.5 / 205.9 | not measured | Playing: Rust + helpers 29.0 vs. WebView2 176.9; UI: Rust + helpers 37.0 vs. WebView2 168.9 |
| **Handles — Idle / Playing / Paused / UI Open** | not measured (needs user present) | 209.3 / 3,841.1 / 3,891.3 / 4,324.3 | not measured | Playing: Rust + helpers 774.0 vs. WebView2 3,067.1; UI: Rust + helpers 1,215.5 vs. WebView2 3,108.8 |
| **Speed — Core Start to Ready** | not measured (needs user present) | 0.044–0.316 s | not measured | Rust: 100 % (`Lively.exe`) |
| **Speed — Set Wallpaper (First Frame / RPC Return)** | not measured (needs user present) | 1.367–1.559 s first frame · 1.174–1.332 s return | not measured | Core + player spawn + WebView2 init and page load |
| **Speed — Switch Wallpaper (First Frame / RPC Return)** | not measured (needs user present) | 0.300–0.304 s first frame · 0.310–0.327 s return | not measured | Close + create + WebView2 load |
| **Speed — Interface Open** | pending | pending | pending | From the open command to confirmed UI visibility. |
| **Speed — Library Open (26 wallpapers)** | pending | pending | pending | From the open command to a populated grid with the expected item count and no scan warnings. |
| **Speed — Import Wallpaper (real `setwp` RPC)** | not measured (needs user present) | 0.660–0.718 s | not measured | Rust + Windows Shell thumbnailer + WMF media player |
| **Speed — Core Shutdown** | not measured (needs user present) | 0.458–0.505 s (`gracefulShutdown: true`, `0` forced kills) | not measured | Core + WebView2 graceful exit |
| **Size — Compressed Installer** | 207.96 MiB (218,063,717 B) | 123.53 MiB (129,531,108 B) | 40.6% | Solid archive with one shared VLC copy. See the installer size report for uncompressed attribution. |
| **Size — Staged Payload** | pending | 330.71 MiB | pending | 38.04 MiB Rust binaries and 292.67 MiB other staged files. Installed size pending VM verification. |
| **Size — App Data Profile** | not measured (installed data folder is protected) | 6.96 MiB (isolated; 43.25 MiB expanded bundle ZIPs on first run) | not measured | Mostly WebView2 cache + wallpaper content |

Physical disk traffic, network, power, and actual wake-ups still need comparable runs with appropriate counters. The historical playing runs are web only. Video and picture playback baselines remain pending.
