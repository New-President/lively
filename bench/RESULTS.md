# Performance Results: `old-lively` vs. `lively-rs`

The target is at least 90% improvement over upstream Lively 2.2.1.0 for each metric, with the same workloads and quality. The current table records installer sizes and historical measurements. A complete accepted runtime comparison is pending.

## Data Sources & Caveats

* **Matched whole-app playing runs (2026-12-17):** [Whole-App Comparison Details](#whole-app-comparison-details-2026-12-17) (`pair-20261217-1207-1/4/5` for `old-lively`, `2/3/6` for `lively-rs`). Simple System wallpaper on 2× 1920×1080 displays, Duplicate, native FPS, live hardware data, release build, 120 s measured on the real desktop. All three upstream runs failed the collector’s checks because it recorded invalid counter samples. The rows keep the raw means for diagnosis and omit improvement percentages. Both builds predate the verification fixes.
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

---

## Whole-App Comparison Details (2026-12-17)

_Consolidated from [Whole-App Comparison Details](#whole-app-comparison-details-2026-12-17)._

Simple System on two 1920×1080 displays, arrangement Duplicate, native speed, live hardware data, release build. The apps took turns on the real desktop, 45 s to settle and 120 s measured. Values cover the complete process tree.

| Run | App | CPU % | Memory MiB | GPU 3D % | Whole PC CPU % | Collector |
|---|---|---:|---:|---:|---:|---|
| 1 | `old-lively` (2.2.1.0) | 7.57 | 434 | 1.21 | 26.3 | rejected |
| 2 | `lively-rs` | 2.54 | 275 | 1.07 | 20.1 | accepted |
| 3 | `lively-rs` | 2.24 | 279 | 1.07 | 24.3 | accepted |
| 4 | `old-lively` (2.2.1.0) | 7.23 | 427 | 1.23 | 21.7 | rejected |
| 5 | `old-lively` (2.2.1.0) | 7.81 | 447 | 1.21 | 31.6 | rejected |
| 6 | `lively-rs` | 2.48 | 279 | 1.12 | 18.9 | accepted |

Raw CPU differences before applying the acceptance checks: 66.4 %, 69.0 %, and 68.2 %. Means (`old-lively` → `lively-rs`): CPU **7.54 % → 2.42 %** (**67.9 % less**), memory **436.09 → 277.84 MiB** (**36.3 % less**), GPU 3D **1.218 % → 1.086 %** (**10.8 % less**).

Limits:
- `whole_app.py compare` accepts no result: all three `old-lively` runs were rejected because the counter collection reported errors. Their process trees were stable.
- Neither app was measured over multi-hour soak runs.
- The cost in `dwm.exe` is not included. Window cover was not controlled.
- Accepted performance improvements require new paired runs. All six process counts were stable at 16 for upstream and 11 for Rust.

---

## Recovered Web-Player Comparison (2026-12-16)

_Consolidated from `bench/results/web-summary-20261216-170127-0c84c0f2-recovered.md`._

Synthetic inputs; excludes core/acquisition/watchdog. Separate means the Rust player with two browser environments. Installed upstream Lively remained active; this does not prove the whole-app 90% goal.

Medians and observed ranges across repetitions. CPU is percent of the whole machine. GPU sums all process engines; private memory is end-of-run private working set.

| Variant | Runs | CPU % (range) | Private MiB | GPU % |
|---|---:|---:|---:|---:|
| Separate browser environments, native FPS | 3 | 3.190 (3.089–3.214) | 325.7 | 1.116 |
| Shared browser environment, native FPS | 3 | 2.904 (2.855–3.421) | 255.1 | 1.082 |
| Shared browser environment, 30 FPS cap | 3 | 3.164 (2.629–3.377) | 254.9 | 1.074 |
| Shared browser environment, 15 FPS cap | 3 | 1.779 (1.686–1.854) | 257.3 | 0.559 |
| Shared browser environment, 10 FPS cap | 3 | 1.565 (1.383–1.767) | 148.6 | 0.362 |

Source manifest: `D:\lively-rs\bench\results\web-session-20261216-170127-0c84c0f2-recovered.json`

Binary SHA-256: `bde5b15a9fef90915ac4e69aefb936aa58268e334486960b75e33c576d6935e9`

---

## Interpretation & Limits of Paired Web Comparison

_Consolidated from `bench/results/PAIRED_COMPARISON_LIMITS.md`._

The completed `web-session-20261216-190007-b8956ee8.json` contains twelve accepted
runs. The later `web-session-20261216-191459-1ef7ad9c.json` is a short smoke session,
not a completed longer covered-wallpaper comparison.

The paired measurement is useful context, but measuring upstream and the Rust
player concurrently does not guarantee that noise affects them equally. The
workloads can contend for CPU/GPU resources, and adding browser processes can
change the GPU-engine enumeration work performed by upstream. Their ratio is
therefore not an isolated replacement benchmark.

The measured Rust tree excludes the real core, hardware/audio acquisition and
watchdog. Absolute dwm.exe CPU includes unrelated desktop work and the installed
upstream wallpaper; it is not the incremental cost of the Rust mirror. Neither
ignoring DWM nor attributing all of it to the Rust app establishes whole-machine
savings.

A near-90% player-only ratio, optional reduced frame cadence, or hiding a covered
wallpaper is not proof of a greater-than-90% whole-app improvement at equivalent
visible behavior. Keep native cadence, capped cadence and hidden workloads
separate. A final replacement comparison needs matched complete workloads and
explicit user approval before temporarily stopping the installed Lively, as
previously promised. Until then the target remains unproven.

---

## Historical Performance Measurement Audit

_Consolidated from `docs/PERFORMANCE_REVIEW.md`._

**Scope:** Review of [bench/measure.ps1](../bench/measure.ps1), [crates/lively-player-web/measure.ps1](../crates/lively-player-web/measure.ps1), [crates/lively-player-web/benchmark.py](../crates/lively-player-web/benchmark.py), web player / core telemetry integration, [baseline-upstream-1..3.json](../bench/results/baseline-upstream-1.json), and the existing `web-smoke-*` results in [bench/results](../bench/results).

**Status:** Review only; no source files edited, no builds or timed benchmarks executed.

---

### Executive Summary

1. **The existing 9 valid `web-smoke-*` runs are functional smoke checks only — not valid performance evidence.** All 9 have `"smoke": true`, ran for `5.5s–13.3s` (`-Seconds 3`), captured **only 1 GPU sample each**, ran **while upstream Lively 2.2.1.0 was actively rendering on the desktop and GPU**, and reflect two different `benchmark.py` revisions.
2. **Window 1 (`27 × 45s`, up to 45 min) should not be treated as valid until P0/P1 measurement defects and the concurrent-upstream confounder are addressed.** Several bugs in `bench/measure.ps1` and `benchmark.py` will misalign the `45s` clock and `rAF` window, undercount GPU sampling coverage, silently misattribute or drop exited/respawned child processes, and likely push 27 runs past the 45-minute deadline.
3. **Player-only synthetic benchmarks cannot prove the `>90%` whole-app target in [docs/ARCHITECTURE.md](../docs/ARCHITECTURE.md#L28).** Upstream's baseline in `baseline-upstream-1..3.json` is `10.00%–11.50%` CPU, `202.4–205.2 MiB` private working set, and `1.206%–1.209%` GPU (so `>90%` reduction requires `<= ~1.0–1.15%` CPU, `<= ~20.5 MiB`, `<= ~0.12%` GPU). `benchmark.py` measures `lively-player-web.exe` + `msedgewebview2.exe` only, feeds constant `lsp_perfcntr` JSON from Python, omits audio frames for audio-reactive wallpapers (`Fluids`), and omits `lively-core`, `lively-desktop`, `lively-sysinfo`, and `Lively.Watchdog.exe`.

---

### Smoke Validation vs. Valid Performance Evidence

| Artifact | Status | Observed Evidence | Why Not Valid Performance Evidence |
|---|---|---|---|
| [baseline-upstream-1.json](../bench/results/baseline-upstream-1.json) .. `3.json` | Upstream baseline | `121.7–122.7s`, `10.0023–11.4996%` CPU, `202.4–205.2 MiB`, `1.206–1.209%` GPU across `16` processes (`2× Lively.Player.WebView2.exe` = `6.15–6.90%` CPU; `12× msedgewebview2.exe` = `3.83–4.59%` CPU) | Valid as upstream reference for `Simple System` on `2× 1920x1080`, subject to `bench/measure.ps1` caveats below (single end-of-run memory snapshot, un-filtered GPU engines, 10 GPU samples over 122s, unknown machine background load). |
| [web-smoke-4yvhquwl.pcv-shared-native-default-r1.json](../bench/results/web-smoke-4yvhquwl.pcv-shared-native-default-r1.json) + 8 sibling `web-smoke-*-r1.json` | Smoke validation (`smoke: true`) | `seconds: 5.5–13.3` (target `3s`), `len(gpuSamples) == 1`, upstream PIDs `17732` & `27212` actively using GPU during runs, `shared-native` at `3.6247%` CPU / `249.4 MiB` / `0.922%` GPU | Short transient window (`5.5–13.3s`), 1 GPU snapshot, concurrent upstream Lively drawing, synthetic feed, and schema skew (only `shared-native-default-r1` at `16:33:57` has `binarySha256`, `frameIntervalSeconds`, `observedFps`, `role`; the other 8 from `16:24–16:29` lack them). Proves load, non-uniform capture, advancing `rAF`, and cleanup only. |
| [web-smoke-4yvhquwl.pcv-shared-native-default-r1-failure.json](../bench/results/web-smoke-4yvhquwl.pcv-shared-native-default-r1-failure.json) | Failed run artifact | `valid: false`, null-valued expression error at [crates/lively-player-web/measure.ps1:15](../crates/lively-player-web/measure.ps1#L15) | Stale failure artifact left in `bench/results/` after `shared-native-default-r1` was later re-run cleanly. |
| [web-smoke-4yvhquwl.pcv-shared-native-default.json](../bench/results/web-smoke-4yvhquwl.pcv-shared-native-default.json) | Invalid diagnostic | `valid: false`, `"Blank page: canonical extended Windows path broke virtual-host subresource loading"`, `0.0957%` CPU, `0.0%` GPU | Explicitly disqualified blank-page diagnostic artifact; must never be cited as performance. |
| [sysinfo-pdh-provisional.json](../bench/results/sysinfo-pdh-provisional.json) | Provisional sampler microbench | `provisional: true`, `60` samples in `92.43s`, `0.0282%` CPU (`5.21 ms/sample`), machine `CurrentCpu: 99.66%` | Busy machine (`~99%` CPU during concurrent workspace builds); measures `HardwareSampler` alone, not `Lively.exe` + web players. |

---

### Prioritized Findings (Factual Defects & Confounders)

#### P0 — Critical (Invalidates Comparisons or Breaks Benchmarks)

##### 1. Concurrent Upstream Lively Drawing & Unchecked Machine Noise
* **Evidence:** [docs/AGENT_RULES.md:12](../docs/AGENT_RULES.md#L12) notes user's Lively 2.2.1.0 is installed and running. Comparing `baseline-upstream-1.json` (`Lively.exe` PID `24196`, GPU `msedgewebview2.exe` PIDs `17732` and `27212`) against `gpuSamples` in all 9 valid `web-smoke-*.json` files (e.g., [web-smoke-4yvhquwl.pcv-shared-native-default-r1.json:83,97,111](../bench/results/web-smoke-4yvhquwl.pcv-shared-native-default-r1.json#L83) and [web-smoke-4yvhquwl.pcv-mirror-native-default-r1.json:81,90-91](../bench/results/web-smoke-4yvhquwl.pcv-mirror-native-default-r1.json#L81)) directly shows upstream's GPU processes `17732` (`0.460%–0.694%` GPU) and `27212` (`0.454%–0.700%` GPU) actively rendering during every smoke run.
* **Mechanism:** Upstream Lively's two `Lively.Player.WebView2.exe` processes (`~6.15–6.90%` CPU polling `\GPU Engine(*)\Utilization Percentage` every 1s) and two WebView2 trees (`~3.83–4.59%` CPU, `~1.21%` GPU) contend on CPU cores, PDH/WMI locks, GPU engines, and DWM composition during the `lively-player-web` benchmark. Meanwhile [benchmark.py:117](../crates/lively-player-web/benchmark.py#L117) only checks for duplicate `lively-player-web.exe`, and neither `bench/measure.ps1` nor `benchmark.py` records total machine CPU/GPU load or active `Lively.exe` / compiler (`cargo`/`rustc`) processes.

##### 2. Elapsed Clock Skew, Blocking `Get-Counter`, and Interval Mismatch (`measure.ps1` vs `benchmark.py`)
* **Evidence:**
  * [bench/measure.ps1:42-49](../bench/measure.ps1#L42-L49): `$step = [math]::Max(1, [int]($Seconds / $GpuSamples))`, then `Start-Sleep` followed by blocking `Get-Counter '\GPU Engine(*)\Utilization Percentage'`.
  * In all 9 valid smoke runs (`-Seconds 3 -GpuSamples 6`), actual `seconds` stretched to **`5.5s–13.3s`** (up to `4.4×` target) and recorded **`len(gpuSamples) == 1`**.
  * For Window 1 (`-Seconds 45 -GpuSamples 6`), `[int](45 / 6)` rounds to `8` (banker's rounding of `7.5`). Sleeping `8s` plus a blocking `Get-Counter` call (~2–6s) will collect only ~3–4 samples and overshoot `45s` by ~5–12s per run, risking exceeding the `45`-minute `DEADLINE` ([benchmark.py:17](../crates/lively-player-web/benchmark.py#L17)) across 27 runs.
  * [bench/measure.ps1:39-40,50-51](../bench/measure.ps1#L39-L51): `$sw` starts before `$before = Get-Cpu $tree` and stops after `$after = Get-Cpu $tree`, folding `Get-Process` enumeration latency into `$elapsed`.
  * [benchmark.py:131-140](../crates/lively-player-web/benchmark.py#L131-L140): `frame_start` / `frame_after` wraps `subprocess.Popen(['pwsh', ..., 'measure.ps1'])`. In [web-smoke-4yvhquwl.pcv-shared-native-default-r1.json:5,202](../bench/results/web-smoke-4yvhquwl.pcv-shared-native-default-r1.json#L5), `seconds` is **`5.5s`** while `frameIntervalSeconds` is **`11.161s`** (more than `2×` longer due to `pwsh` startup, CIM queries, JSON write, `pwsh` exit, and CDP round-trip). CPU/GPU and `observedFps` are therefore measured over non-identical intervals.

##### 3. Synthetic Scope (`lively-player-web` + Constant Feed) Cannot Validate Whole-App Target
* **Evidence:** [benchmark.py:107-108,135](../crates/lively-player-web/benchmark.py#L107-L108) feeds constant static `Type: 10` JSON (`CurrentCpu: 12.5`, `CurrentGpu3D: 5.0`) to all `ids` every loop iteration regardless of wallpaper `Arguments`.
* **Gaps:**
  * Excludes `Lively.exe` (`lively-core`), `lively-desktop` (`WorkerW`/`Progman` attachment and playback rules), `Lively.Watchdog.exe`, `lively-ipc`, and `lively-sysinfo` (`HardwareSampler` + audio).
  * `Simple System` (`4yvhquwl.pcv/LivelyInfo.json`) specifies `--system-information`; constant telemetry values may under-exercise DOM/chart redraws compared to live fluctuating PDH data (*inferred* from static payload; not yet measured on `Simple System`).
  * `Fluids` (`0wj1biqk.f41/LivelyInfo.json`) specifies `--audio --pause-event true`, yet `benchmark.py` never sends `{"id":id,"audio":[...]}` frames, while sending unrequested `Type: 10` to `Fluids` and `Rain` (`abqqpcp4.hv3`).
  * In `lively-core`, [crates/lively-sysinfo/src/source.rs:157-182](../crates/lively-sysinfo/src/source.rs#L157-L182) + [crates/lively-sysinfo/src/hardware.rs:243,320-323](../crates/lively-sysinfo/src/hardware.rs#L243) start `HardwareSampler` on first subscription in [crates/lively-core/src/telemetry.rs:94-104](../crates/lively-core/src/telemetry.rs#L94-L104), spawning **two `powershell.exe` child processes** every time the hardware subscription transitions from 0 -> 1 active consumer (e.g., startup or resume after all wallpapers paused). Measuring `Lively.exe` across startup or pause/resume will capture this child spawn spike and trip `treeChanged: true`.

##### 4. Mirror Visual Equivalence & Screen Presentation Are Unverified
* **Evidence:** [benchmark.py:102,113,146](../crates/lively-player-web/benchmark.py#L102) sets `ids = 'a'` when `mode == 'mirror'`, and `host.capture()` calls CDP `Page.captureScreenshot` ([host.rs:631-635](../crates/lively-player-web/src/host.rs#L631-L635)).
* **Defects:**
  * Monitor B (`Mirror::new` DWM thumbnail window at [host.rs:897-948](../crates/lively-player-web/src/host.rs#L897-L948)) is **never captured or inspected** in `mirror` runs. There is zero verification that Monitor B displays non-blank, live, updating frames.
  * `Page.captureScreenshot` captures Chromium's internal WebView surface, not the actual Win32 HWND / DWM composited output on screen.
  * `before.png` and `after.png` are never compared (`before != after`), so a wallpaper frozen after its first non-uniform frame while `rAF` still ticks would pass `NonUniform` and `frameAfter > frameBefore`.
  * [host.rs:907,940](../crates/lively-player-web/src/host.rs#L907) hardcodes `x = 1920, y = 0` in `Mirror::new`, and [benchmark.py:104](../crates/lively-player-web/benchmark.py#L104) hardcodes `1920x1080` and `window_x = i * 1920` instead of reading monitor geometry/DPI.

---

#### P1 — High (Distorts Metrics or Hides Process/Rendering Failures)

##### 5. Static Start-Only Process Tree: Lost Children, Dropped Exited CPU, and PID Reuse
* **Evidence:** [bench/measure.ps1:18-37,40,47,50-61,68](../bench/measure.ps1#L18-L68).
* **Defects:**
  * **Lost spawned children:** `$tree` is snapshotted once at t=0 (`line 37`). Any child spawned mid-run (e.g., WebView2 renderer/GPU/utility crash+restart, or `lively-sysinfo`'s `powershell.exe` metadata calls) is excluded from `$before`, `$gpu`, `$after`, and `byProcess`. `bench/measure.ps1` only sets `treeChanged: true` without invalidating results (`benchmark.py:148` catches `treeChanged`, standalone `bench/measure.ps1` does not).
  * **Dropped exited children:** If a process in `$tree` exits mid-run, `if ($after.ContainsKey($id))` (`line 56`) omits it completely, **discarding 100% of CPU and GPU work it performed before exiting**.
  * **PID reuse hazard:** `Get-Cpu` (`line 33`) uses `Get-Process -Id $p.ProcessId` without verifying `StartTime` matches `CreationDate`, and `treeChanged` (`line 68`) compares raw `ProcessId` integers only. If a child exits and Windows reassigns its PID to an unrelated process, CPU deltas and GPU sums are corrupted and `treeChanged` can falsely read `false`.
  * **Stale `processDetails` & wrong role label:** [benchmark.py:115-122](../crates/lively-player-web/benchmark.py#L115-L122) snapshots `Win32_Process` *before* `hidden`, `paused`, `pause(1)`, and `measure.ps1`, and [benchmark.py:151](../crates/lively-player-web/benchmark.py#L151) lacks a `--type=crashpad-handler` branch, mislabeling crashpad-handler as `"browser"` (e.g., PID `49072` in [web-smoke-4yvhquwl.pcv-shared-native-default-r1.json:54-60,158-161](../bench/results/web-smoke-4yvhquwl.pcv-shared-native-default-r1.json#L54-L60)).

##### 6. GPU Utilization Counter Mismatch & Low Temporal Coverage
* **Evidence:** [bench/measure.ps1:45-48](../bench/measure.ps1#L45-L48) and [crates/lively-player-web/measure.ps1:7-12](../crates/lively-player-web/measure.ps1#L7-L12).
* **Defects:**
  * Both scripts sum **all** `\GPU Engine(*)\Utilization Percentage` instances matching `pid_(\d+)_` regardless of engine type (`engtype_3D`, `engtype_Copy`, `engtype_VideoDecode`, etc.) or adapter (`luid_*`). This differs from upstream [HardwareUsageService.cs:170](../src/Lively/Lively.Common.Services/HardwareUsageService.cs#L170) and [lively-sysinfo/src/hardware.rs:189](../crates/lively-sysinfo/src/hardware.rs#L189) (`engtype_3D` only) and Windows Task Manager (max across engines); parallel 3D + Copy activity can sum past `100%`, and virtual adapters (e.g., `MuMuPlayer Virtual Display Adapter` observed in `sysinfo-pdh-provisional.json`) also sum in.
  * Point-in-time 1s `Get-Counter` snapshots (`1` sample in smoke, `~3–4` samples in 45s) miss bursty GPU work between ticks, unlike cumulative CPU time.
  * `bench/measure.ps1:67` averages empty `$gpu` to `0` instead of `$null` (only overridden when run via `crates/lively-player-web/measure.ps1:21`).

##### 7. Memory Metric Limitations & Null-Dereference / Zeroing Bug
* **Evidence:** [bench/measure.ps1:53,59](../bench/measure.ps1#L53) queries `Win32_PerfFormattedData_PerfProc_Process` once at the end for `WorkingSetPrivate`.
* **Defects:**
  * Misses peak working set, committed/paged private bytes (`PrivateBytes`), shared WebView2 memory, and GPU VRAM. Fresh `5.5s` smoke runs (`249.4 MiB` on `shared-native`) appear higher than `122.7s` upstream (`203.3 MiB`) in part because Windows has had less time to trim idle pages *(speculation on trim contribution; actual difference observed in raw JSONs)*.
  * If a process exits between `$after` (`line 50`) and CIM query (`line 53`), `$mem[[uint32]$id]` is `$null`, so `$null.WorkingSetPrivate / 1MB` silently evaluates to `0.0` (or throws under `Set-StrictMode` / null-method calls; see [web-smoke-4yvhquwl.pcv-shared-native-default-r1-failure.json](../bench/results/web-smoke-4yvhquwl.pcv-shared-native-default-r1-failure.json) at `measure.ps1:15`).

##### 8. Occlusion / Hidden Window Confounders vs. Production Rendering
* **Evidence:** [benchmark.py:104,123-127](../crates/lively-player-web/benchmark.py#L104), [host.rs:179-192,471-480](../crates/lively-player-web/src/host.rs#L179-L192), [wallpapers.rs:142](../crates/lively-core/src/wallpapers.rs#L142).
* **Confounders:**
  * `benchmark.py:104` injects `--disable-features=CalculateNativeWinOcclusion`, whereas production `lively-core` ([wallpapers.rs:142](../crates/lively-core/src/wallpapers.rs#L142)) does not pass `browser_flags`.
  * Benchmark windows sit as top-level `WS_POPUP` at `HWND_BOTTOM` rather than parented to `WorkerW`/`Progman` ([layer.rs](../crates/lively-desktop/src/layer.rs)). If foreground editor/terminal windows cover the desktop during measurement, Chromium's `rAF` still fires (proven by `frameAfter > frameBefore`), *but* DWM may still skip or alter final compositor presentation for occluded top-level `HWND_BOTTOM` windows (*inferred* from Windows DWM occlusion behavior).
  * `-covered-hidden` (`hidden=True`) sets `visible=False` (`SetIsVisible(false)`) *while* `--disable-features=CalculateNativeWinOcclusion` is still active, so it measures explicit `SetIsVisible(false)`, not Chromium's native occlusion under `cover`. Additionally, the Win32 `STATIC` `cover` HWND (`benchmark.py:124-126`) has no Win32 message pump on the Python thread during the `45s` loop, risking Windows ghosting ("Not Responding").

##### 9. `rAF` Validation & `--fps` Wrapper Still Wakes V8 at Full Refresh Rate
* **Evidence:** [host.rs:398-411](../crates/lively-player-web/src/host.rs#L398-L411), [benchmark.py:112,132,138,140](../crates/lively-player-web/benchmark.py#L112).
* **Defects:**
  * `host.rs:400` reschedules native `raf(tick)` on every skipped frame (`else pending.set(id, raf(tick))`), so `--fps 10` still invokes Chromium's native `rAF` -> V8 JS `tick` callback **60+ times per second** (merely skipping the inner callback body 5/6 frames), and compares `performance.now()` (at `rAF` call time) against `t` (`rAF` beginFrame timestamp) on fixed grid slots (`Math.floor(t/period) > slot`), which can jitter near slot boundaries.
  * `benchmark.py:140` only asserts `frame_after[id] > frame_before[id]` (even 1 frame over 45s passes!), not that `observedFps` is within tolerance of target `fps` or comparable across variants. `paused` and `hidden` skip `frameBefore`/`frameAfter`, and after `Resume`/`visible=True` (`line 146`) only a static `capture()` is checked, not that `rAF` resumed advancing.

---

### Smallest Fixes & Precise Controls (Without Inflating Runtime)

These changes fix accuracy and controls while **reducing** per-run wall time (eliminating the `5.5–13.3s` overshoot in `measure.ps1`):

1. **Fix process-tree & PID-reuse accounting in [bench/measure.ps1](../bench/measure.ps1):**
   * Store `CreationDate` in `Get-Tree` (`line 19`); verify `StartTime` (via `Get-Process`) matches before subtracting `$after[$id] - $before[$id]`, and compare `(ProcessId, CreationDate)` tuples for `treeChanged`.
   * Poll `Get-Tree` + `Get-Cpu` at each GPU loop tick (already waking every `step` seconds — negligible overhead) to fold CPU time of processes that exit mid-run or spawn mid-run, rather than silently dropping exited PIDs.
   * Guard `$mem[[uint32]$id]` against `$null` (`line 59`), and also record `PrivateMemorySize64` (`privateCommitMiB`) and `PeakWorkingSet64` (`peakWorkingSetMiB`) from the already-fetched `Get-Process` objects (zero extra runtime).
2. **Fix clock pacing, `frameIntervalSeconds`, and GPU engine filtering:**
   * In `bench/measure.ps1:42-49`, subtract `Get-Counter` duration from the sleep budget (`Start-Sleep -Milliseconds ...`) and stop sampling when remaining time `< 1s` so `45s` runs stay at `~45.0s` and always collect `GpuSamples` (`6` in `45s`, `3` in `3s` smoke). Report `gpu3dPercentMean` (`engtype_3D`, matching `HardwareUsageService`) alongside `gpuAllEnginesPercentMean`, and return `$null` when empty.
   * In `bench/measure.ps1:39-40,50-51`, start `$sw` immediately after `$before` (or track per-PID timestamps) and add a `ReadyMarker` / print `START` right before `$sw.StartNew()` so `benchmark.py` captures `frameBefore` at `START` and `frameAfter` right before `measure.ps1` exits — eliminating the `5.6s` `pwsh`/CIM inflation from `frameIntervalSeconds` at **zero extra runtime**.
3. **Detect & control background noise (`0s` runtime cost):**
   * In `bench/measure.ps1`, sample `Win32_PerfRawData_PerfOS_Processor` / `GetSystemTimes` across `$sw` to record `systemCpuPercent`, and check the already-fetched `Win32_Process` list (`line 19`) for `Lively.exe`, `Lively.Player.WebView2.exe`, `cargo.exe`, `rustc.exe`, emitting `concurrentLivelyRunning` and `concurrentBuildRunning`.
   * In `benchmark.py`, refuse to mark a non-smoke run as clean baseline-comparable (or fail fast with `--require-quiet`) if `concurrentLivelyRunning` or `concurrentBuildRunning` is true, or if `systemCpuPercent - tree.cpuPercent` exceeds a quiet threshold (e.g., `5%`).
4. **Fix `benchmark.py` visual, `rAF`, and protocol controls:**
   * Check `sha256(before.png) != sha256(after.png)` (`<5 ms`) and add a single Win32 window/screen-rect capture (`BitBlt` or `PrintWindow` on `Hwnd` from `Type: 0`) for both `a` and `b` in `mirror` (and `a` in `shared`/`separate`) after settle (`<50 ms`) to prove Monitor B's DWM thumbnail actually renders live non-blank output.
   * Enforce `observedFps` bounds (`fps * 0.85 <= observedFps <= fps * 1.15` for capped modes; warn/fail on severe throttling in `native`) and verify `rAF` increments again after `Resume` / `visible=True` (`1s` already spent in settle/post-resume, or `0.5s` check).
   * Parse `info.get('Arguments')` so `Simple System` gets deterministic varying `Type: 10` values (matching `--system-information`), `Fluids` gets synthetic `audio` frames (matching `--audio`), and `Rain` gets neither.
   * Pump `PeekMessageW`/`DispatchMessageW` on the Python thread when `cover` HWND is open; separate `native-occlusion` (without `--disable-features=CalculateNativeWinOcclusion`, under `cover`) from `visible-false` (`SetIsVisible(false)`).
   * Fix crashpad-handler `role` labeling (`--type=crashpad-handler` -> `'crashpad'`) in `benchmark.py:151`, and clean/re-run the 9 smoke variants on one unified `benchmark.py` revision (removing `web-smoke-4yvhquwl.pcv-shared-native-default-r1-failure.json`) before Window 1.
5. **Gate `>90%` claim on a separate quiet whole-app run:**
   * After Window 1 identifies the best web-player configuration, run a quiet whole-app benchmark (`bench/measure.ps1 -Root Lively` against `Lively.exe` with `lively-core`, `lively-desktop`, `lively-sysinfo`, `Lively.Player.Web.exe`, and `Lively.Watchdog.exe` on `Simple System`, `2× 1920x1080`, default settings, user's installed upstream Lively closed) to validate the `>90%` budget against `baseline-upstream-1..3.json`. (Also consider caching `HardwareSampler`'s one-time `powershell.exe` metadata queries in `lively-sysinfo` / `Telemetry` so resume after pause does not respawn `powershell.exe`.)
