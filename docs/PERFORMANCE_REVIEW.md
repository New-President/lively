# Performance Measurement Audit (`lively-player-web` & `bench/measure.ps1`)

**Scope:** Review of [bench/measure.ps1](file:///D:/lively-rs/bench/measure.ps1), [crates/lively-player-web/measure.ps1](file:///D:/lively-rs/crates/lively-player-web/measure.ps1), [crates/lively-player-web/benchmark.py](file:///D:/lively-rs/crates/lively-player-web/benchmark.py), web player / core telemetry integration, [baseline-upstream-1..3.json](file:///D:/lively-rs/bench/results/baseline-upstream-1.json), and the existing `web-smoke-*` results in [bench/results](file:///D:/lively-rs/bench/results).

**Status:** Review only; no source files edited, no builds or timed benchmarks executed.

---

## Executive Summary

1. **The existing 9 valid `web-smoke-*` runs are functional smoke checks only — not valid performance evidence.** All 9 have `"smoke": true`, ran for `5.5s–13.3s` (`-Seconds 3`), captured **only 1 GPU sample each**, ran **while upstream Lively 2.2.1.0 was actively rendering on the desktop and GPU**, and reflect two different `benchmark.py` revisions.
2. **Window 1 (`27 × 45s`, up to 45 min) should not be treated as valid until P0/P1 measurement defects and the concurrent-upstream confounder are addressed.** Several bugs in `bench/measure.ps1` and `benchmark.py` will misalign the `45s` clock and `rAF` window, undercount GPU sampling coverage, silently misattribute or drop exited/respawned child processes, and likely push 27 runs past the 45-minute deadline.
3. **Player-only synthetic benchmarks cannot prove the `>90%` whole-app target in [docs/ARCHITECTURE.md](file:///D:/lively-rs/docs/ARCHITECTURE.md#L28).** Upstream's baseline in `baseline-upstream-1..3.json` is `10.00%–11.50%` CPU, `202.4–205.2 MiB` private working set, and `1.206%–1.209%` GPU (so `>90%` reduction requires `<= ~1.0–1.15%` CPU, `<= ~20.5 MiB`, `<= ~0.12%` GPU). `benchmark.py` measures `lively-player-web.exe` + `msedgewebview2.exe` only, feeds constant `lsp_perfcntr` JSON from Python, omits audio frames for audio-reactive wallpapers (`Fluids`), and omits `lively-core`, `lively-desktop`, `lively-sysinfo`, and `Lively.Watchdog.exe`.

---

## Smoke Validation vs. Valid Performance Evidence

| Artifact | Status | Observed Evidence | Why Not Valid Performance Evidence |
|---|---|---|---|
| [baseline-upstream-1.json](file:///D:/lively-rs/bench/results/baseline-upstream-1.json) .. `3.json` | Upstream baseline | `121.7–122.7s`, `10.0023–11.4996%` CPU, `202.4–205.2 MiB`, `1.206–1.209%` GPU across `16` processes (`2× Lively.Player.WebView2.exe` = `6.15–6.90%` CPU; `12× msedgewebview2.exe` = `3.83–4.59%` CPU) | Valid as upstream reference for `Simple System` on `2× 1920x1080`, subject to `bench/measure.ps1` caveats below (single end-of-run memory snapshot, un-filtered GPU engines, 10 GPU samples over 122s, unknown machine background load). |
| [web-smoke-4yvhquwl.pcv-shared-native-default-r1.json](file:///D:/lively-rs/bench/results/web-smoke-4yvhquwl.pcv-shared-native-default-r1.json) + 8 sibling `web-smoke-*-r1.json` | Smoke validation (`smoke: true`) | `seconds: 5.5–13.3` (target `3s`), `len(gpuSamples) == 1`, upstream PIDs `17732` & `27212` actively using GPU during runs, `shared-native` at `3.6247%` CPU / `249.4 MiB` / `0.922%` GPU | Short transient window (`5.5–13.3s`), 1 GPU snapshot, concurrent upstream Lively drawing, synthetic feed, and schema skew (only `shared-native-default-r1` at `16:33:57` has `binarySha256`, `frameIntervalSeconds`, `observedFps`, `role`; the other 8 from `16:24–16:29` lack them). Proves load, non-uniform capture, advancing `rAF`, and cleanup only. |
| [web-smoke-4yvhquwl.pcv-shared-native-default-r1-failure.json](file:///D:/lively-rs/bench/results/web-smoke-4yvhquwl.pcv-shared-native-default-r1-failure.json) | Failed run artifact | `valid: false`, null-valued expression error at [crates/lively-player-web/measure.ps1:15](file:///D:/lively-rs/crates/lively-player-web/measure.ps1#L15) | Stale failure artifact left in `bench/results/` after `shared-native-default-r1` was later re-run cleanly. |
| [web-smoke-4yvhquwl.pcv-shared-native-default.json](file:///D:/lively-rs/bench/results/web-smoke-4yvhquwl.pcv-shared-native-default.json) | Invalid diagnostic | `valid: false`, `"Blank page: canonical extended Windows path broke virtual-host subresource loading"`, `0.0957%` CPU, `0.0%` GPU | Explicitly disqualified blank-page diagnostic artifact; must never be cited as performance. |
| [sysinfo-pdh-provisional.json](file:///D:/lively-rs/bench/results/sysinfo-pdh-provisional.json) | Provisional sampler microbench | `provisional: true`, `60` samples in `92.43s`, `0.0282%` CPU (`5.21 ms/sample`), machine `CurrentCpu: 99.66%` | Busy machine (`~99%` CPU during concurrent workspace builds); measures `HardwareSampler` alone, not `Lively.exe` + web players. |

---

## Prioritized Findings (Factual Defects & Confounders)

### P0 — Critical (Invalidates Comparisons or Breaks Benchmarks)

#### 1. Concurrent Upstream Lively Drawing & Unchecked Machine Noise
* **Evidence:** [docs/AGENT_RULES.md:12](file:///D:/lively-rs/docs/AGENT_RULES.md#L12) notes user's Lively 2.2.1.0 is installed and running. Comparing `baseline-upstream-1.json` (`Lively.exe` PID `24196`, GPU `msedgewebview2.exe` PIDs `17732` and `27212`) against `gpuSamples` in all 9 valid `web-smoke-*.json` files (e.g., [web-smoke-4yvhquwl.pcv-shared-native-default-r1.json:83,97,111](file:///D:/lively-rs/bench/results/web-smoke-4yvhquwl.pcv-shared-native-default-r1.json#L83) and [web-smoke-4yvhquwl.pcv-mirror-native-default-r1.json:81,90-91](file:///D:/lively-rs/bench/results/web-smoke-4yvhquwl.pcv-mirror-native-default-r1.json#L81)) directly shows upstream's GPU processes `17732` (`0.460%–0.694%` GPU) and `27212` (`0.454%–0.700%` GPU) actively rendering during every smoke run.
* **Mechanism:** Upstream Lively's two `Lively.Player.WebView2.exe` processes (`~6.15–6.90%` CPU polling `\GPU Engine(*)\Utilization Percentage` every 1s) and two WebView2 trees (`~3.83–4.59%` CPU, `~1.21%` GPU) contend on CPU cores, PDH/WMI locks, GPU engines, and DWM composition during the `lively-player-web` benchmark. Meanwhile [benchmark.py:117](file:///D:/lively-rs/crates/lively-player-web/benchmark.py#L117) only checks for duplicate `lively-player-web.exe`, and neither `bench/measure.ps1` nor `benchmark.py` records total machine CPU/GPU load or active `Lively.exe` / compiler (`cargo`/`rustc`) processes.

#### 2. Elapsed Clock Skew, Blocking `Get-Counter`, and Interval Mismatch (`measure.ps1` vs `benchmark.py`)
* **Evidence:**
  * [bench/measure.ps1:42-49](file:///D:/lively-rs/bench/measure.ps1#L42-L49): `$step = [math]::Max(1, [int]($Seconds / $GpuSamples))`, then `Start-Sleep` followed by blocking `Get-Counter '\GPU Engine(*)\Utilization Percentage'`.
  * In all 9 valid smoke runs (`-Seconds 3 -GpuSamples 6`), actual `seconds` stretched to **`5.5s–13.3s`** (up to `4.4×` target) and recorded **`len(gpuSamples) == 1`**.
  * For Window 1 (`-Seconds 45 -GpuSamples 6`), `[int](45 / 6)` rounds to `8` (banker's rounding of `7.5`). Sleeping `8s` plus a blocking `Get-Counter` call (~2–6s) will collect only ~3–4 samples and overshoot `45s` by ~5–12s per run, risking exceeding the `45`-minute `DEADLINE` ([benchmark.py:17](file:///D:/lively-rs/crates/lively-player-web/benchmark.py#L17)) across 27 runs.
  * [bench/measure.ps1:39-40,50-51](file:///D:/lively-rs/bench/measure.ps1#L39-L51): `$sw` starts before `$before = Get-Cpu $tree` and stops after `$after = Get-Cpu $tree`, folding `Get-Process` enumeration latency into `$elapsed`.
  * [benchmark.py:131-140](file:///D:/lively-rs/crates/lively-player-web/benchmark.py#L131-L140): `frame_start` / `frame_after` wraps `subprocess.Popen(['pwsh', ..., 'measure.ps1'])`. In [web-smoke-4yvhquwl.pcv-shared-native-default-r1.json:5,202](file:///D:/lively-rs/bench/results/web-smoke-4yvhquwl.pcv-shared-native-default-r1.json#L5), `seconds` is **`5.5s`** while `frameIntervalSeconds` is **`11.161s`** (more than `2×` longer due to `pwsh` startup, CIM queries, JSON write, `pwsh` exit, and CDP round-trip). CPU/GPU and `observedFps` are therefore measured over non-identical intervals.

#### 3. Synthetic Scope (`lively-player-web` + Constant Feed) Cannot Validate Whole-App Target
* **Evidence:** [benchmark.py:107-108,135](file:///D:/lively-rs/crates/lively-player-web/benchmark.py#L107-L108) feeds constant static `Type: 10` JSON (`CurrentCpu: 12.5`, `CurrentGpu3D: 5.0`) to all `ids` every loop iteration regardless of wallpaper `Arguments`.
* **Gaps:**
  * Excludes `Lively.exe` (`lively-core`), `lively-desktop` (`WorkerW`/`Progman` attachment and playback rules), `Lively.Watchdog.exe`, `lively-ipc`, and `lively-sysinfo` (`HardwareSampler` + audio).
  * `Simple System` (`4yvhquwl.pcv/LivelyInfo.json`) specifies `--system-information`; constant telemetry values may under-exercise DOM/chart redraws compared to live fluctuating PDH data (*inferred* from static payload; not yet measured on `Simple System`).
  * `Fluids` (`0wj1biqk.f41/LivelyInfo.json`) specifies `--audio --pause-event true`, yet `benchmark.py` never sends `{"id":id,"audio":[...]}` frames, while sending unrequested `Type: 10` to `Fluids` and `Rain` (`abqqpcp4.hv3`).
  * In `lively-core`, [crates/lively-sysinfo/src/source.rs:157-182](file:///D:/lively-rs/crates/lively-sysinfo/src/source.rs#L157-L182) + [crates/lively-sysinfo/src/hardware.rs:243,320-323](file:///D:/lively-rs/crates/lively-sysinfo/src/hardware.rs#L243) start `HardwareSampler` on first subscription in [crates/lively-core/src/telemetry.rs:94-104](file:///D:/lively-rs/crates/lively-core/src/telemetry.rs#L94-L104), spawning **two `powershell.exe` child processes** every time the hardware subscription transitions from 0 -> 1 active consumer (e.g., startup or resume after all wallpapers paused). Measuring `Lively.exe` across startup or pause/resume will capture this child spawn spike and trip `treeChanged: true`.

#### 4. Mirror Visual Equivalence & Screen Presentation Are Unverified
* **Evidence:** [benchmark.py:102,113,146](file:///D:/lively-rs/crates/lively-player-web/benchmark.py#L102) sets `ids = 'a'` when `mode == 'mirror'`, and `host.capture()` calls CDP `Page.captureScreenshot` ([host.rs:631-635](file:///D:/lively-rs/crates/lively-player-web/src/host.rs#L631-L635)).
* **Defects:**
  * Monitor B (`Mirror::new` DWM thumbnail window at [host.rs:897-948](file:///D:/lively-rs/crates/lively-player-web/src/host.rs#L897-L948)) is **never captured or inspected** in `mirror` runs. There is zero verification that Monitor B displays non-blank, live, updating frames.
  * `Page.captureScreenshot` captures Chromium's internal WebView surface, not the actual Win32 HWND / DWM composited output on screen.
  * `before.png` and `after.png` are never compared (`before != after`), so a wallpaper frozen after its first non-uniform frame while `rAF` still ticks would pass `NonUniform` and `frameAfter > frameBefore`.
  * [host.rs:907,940](file:///D:/lively-rs/crates/lively-player-web/src/host.rs#L907) hardcodes `x = 1920, y = 0` in `Mirror::new`, and [benchmark.py:104](file:///D:/lively-rs/crates/lively-player-web/benchmark.py#L104) hardcodes `1920x1080` and `window_x = i * 1920` instead of reading monitor geometry/DPI.

---

### P1 — High (Distorts Metrics or Hides Process/Rendering Failures)

#### 5. Static Start-Only Process Tree: Lost Children, Dropped Exited CPU, and PID Reuse
* **Evidence:** [bench/measure.ps1:18-37,40,47,50-61,68](file:///D:/lively-rs/bench/measure.ps1#L18-L68).
* **Defects:**
  * **Lost spawned children:** `$tree` is snapshotted once at t=0 (`line 37`). Any child spawned mid-run (e.g., WebView2 renderer/GPU/utility crash+restart, or `lively-sysinfo`'s `powershell.exe` metadata calls) is excluded from `$before`, `$gpu`, `$after`, and `byProcess`. `bench/measure.ps1` only sets `treeChanged: true` without invalidating results (`benchmark.py:148` catches `treeChanged`, standalone `bench/measure.ps1` does not).
  * **Dropped exited children:** If a process in `$tree` exits mid-run, `if ($after.ContainsKey($id))` (`line 56`) omits it completely, **discarding 100% of CPU and GPU work it performed before exiting**.
  * **PID reuse hazard:** `Get-Cpu` (`line 33`) uses `Get-Process -Id $p.ProcessId` without verifying `StartTime` matches `CreationDate`, and `treeChanged` (`line 68`) compares raw `ProcessId` integers only. If a child exits and Windows reassigns its PID to an unrelated process, CPU deltas and GPU sums are corrupted and `treeChanged` can falsely read `false`.
  * **Stale `processDetails` & wrong role label:** [benchmark.py:115-122](file:///D:/lively-rs/crates/lively-player-web/benchmark.py#L115-L122) snapshots `Win32_Process` *before* `hidden`, `paused`, `pause(1)`, and `measure.ps1`, and [benchmark.py:151](file:///D:/lively-rs/crates/lively-player-web/benchmark.py#L151) lacks a `--type=crashpad-handler` branch, mislabeling crashpad-handler as `"browser"` (e.g., PID `49072` in [web-smoke-4yvhquwl.pcv-shared-native-default-r1.json:54-60,158-161](file:///D:/lively-rs/bench/results/web-smoke-4yvhquwl.pcv-shared-native-default-r1.json#L54-L60)).

#### 6. GPU Utilization Counter Mismatch & Low Temporal Coverage
* **Evidence:** [bench/measure.ps1:45-48](file:///D:/lively-rs/bench/measure.ps1#L45-L48) and [crates/lively-player-web/measure.ps1:7-12](file:///D:/lively-rs/crates/lively-player-web/measure.ps1#L7-L12).
* **Defects:**
  * Both scripts sum **all** `\GPU Engine(*)\Utilization Percentage` instances matching `pid_(\d+)_` regardless of engine type (`engtype_3D`, `engtype_Copy`, `engtype_VideoDecode`, etc.) or adapter (`luid_*`). This differs from upstream [HardwareUsageService.cs:170](file:///D:/lively-rs/src/Lively/Lively.Common.Services/HardwareUsageService.cs#L170) and [lively-sysinfo/src/hardware.rs:189](file:///D:/lively-rs/crates/lively-sysinfo/src/hardware.rs#L189) (`engtype_3D` only) and Windows Task Manager (max across engines); parallel 3D + Copy activity can sum past `100%`, and virtual adapters (e.g., `MuMuPlayer Virtual Display Adapter` observed in `sysinfo-pdh-provisional.json`) also sum in.
  * Point-in-time 1s `Get-Counter` snapshots (`1` sample in smoke, `~3–4` samples in 45s) miss bursty GPU work between ticks, unlike cumulative CPU time.
  * `bench/measure.ps1:67` averages empty `$gpu` to `0` instead of `$null` (only overridden when run via `crates/lively-player-web/measure.ps1:21`).

#### 7. Memory Metric Limitations & Null-Dereference / Zeroing Bug
* **Evidence:** [bench/measure.ps1:53,59](file:///D:/lively-rs/bench/measure.ps1#L53) queries `Win32_PerfFormattedData_PerfProc_Process` once at the end for `WorkingSetPrivate`.
* **Defects:**
  * Misses peak working set, committed/paged private bytes (`PrivateBytes`), shared WebView2 memory, and GPU VRAM. Fresh `5.5s` smoke runs (`249.4 MiB` on `shared-native`) appear higher than `122.7s` upstream (`203.3 MiB`) in part because Windows has had less time to trim idle pages *(speculation on trim contribution; actual difference observed in raw JSONs)*.
  * If a process exits between `$after` (`line 50`) and CIM query (`line 53`), `$mem[[uint32]$id]` is `$null`, so `$null.WorkingSetPrivate / 1MB` silently evaluates to `0.0` (or throws under `Set-StrictMode` / null-method calls; see [web-smoke-4yvhquwl.pcv-shared-native-default-r1-failure.json](file:///D:/lively-rs/bench/results/web-smoke-4yvhquwl.pcv-shared-native-default-r1-failure.json) at `measure.ps1:15`).

#### 8. Occlusion / Hidden Window Confounders vs. Production Rendering
* **Evidence:** [benchmark.py:104,123-127](file:///D:/lively-rs/crates/lively-player-web/benchmark.py#L104), [host.rs:179-192,471-480](file:///D:/lively-rs/crates/lively-player-web/src/host.rs#L179-L192), [wallpapers.rs:142](file:///D:/lively-rs/crates/lively-core/src/wallpapers.rs#L142).
* **Confounders:**
  * `benchmark.py:104` injects `--disable-features=CalculateNativeWinOcclusion`, whereas production `lively-core` ([wallpapers.rs:142](file:///D:/lively-rs/crates/lively-core/src/wallpapers.rs#L142)) does not pass `browser_flags`.
  * Benchmark windows sit as top-level `WS_POPUP` at `HWND_BOTTOM` rather than parented to `WorkerW`/`Progman` ([layer.rs](file:///D:/lively-rs/crates/lively-desktop/src/layer.rs)). If foreground editor/terminal windows cover the desktop during measurement, Chromium's `rAF` still fires (proven by `frameAfter > frameBefore`), *but* DWM may still skip or alter final compositor presentation for occluded top-level `HWND_BOTTOM` windows (*inferred* from Windows DWM occlusion behavior).
  * `-covered-hidden` (`hidden=True`) sets `visible=False` (`SetIsVisible(false)`) *while* `--disable-features=CalculateNativeWinOcclusion` is still active, so it measures explicit `SetIsVisible(false)`, not Chromium's native occlusion under `cover`. Additionally, the Win32 `STATIC` `cover` HWND (`benchmark.py:124-126`) has no Win32 message pump on the Python thread during the `45s` loop, risking Windows ghosting ("Not Responding").

#### 9. `rAF` Validation & `--fps` Wrapper Still Wakes V8 at Full Refresh Rate
* **Evidence:** [host.rs:398-411](file:///D:/lively-rs/crates/lively-player-web/src/host.rs#L398-L411), [benchmark.py:112,132,138,140](file:///D:/lively-rs/crates/lively-player-web/benchmark.py#L112).
* **Defects:**
  * `host.rs:400` reschedules native `raf(tick)` on every skipped frame (`else pending.set(id, raf(tick))`), so `--fps 10` still invokes Chromium's native `rAF` -> V8 JS `tick` callback **60+ times per second** (merely skipping the inner callback body 5/6 frames), and compares `performance.now()` (at `rAF` call time) against `t` (`rAF` beginFrame timestamp) on fixed grid slots (`Math.floor(t/period) > slot`), which can jitter near slot boundaries.
  * `benchmark.py:140` only asserts `frame_after[id] > frame_before[id]` (even 1 frame over 45s passes!), not that `observedFps` is within tolerance of target `fps` or comparable across variants. `paused` and `hidden` skip `frameBefore`/`frameAfter`, and after `Resume`/`visible=True` (`line 146`) only a static `capture()` is checked, not that `rAF` resumed advancing.

---

## Smallest Fixes & Precise Controls (Without Inflating Runtime)

These changes fix accuracy and controls while **reducing** per-run wall time (eliminating the `5.5–13.3s` overshoot in `measure.ps1`):

1. **Fix process-tree & PID-reuse accounting in [bench/measure.ps1](file:///D:/lively-rs/bench/measure.ps1):**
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
