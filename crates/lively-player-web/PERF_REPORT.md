# Web player performance: partial results (2026-12-16)

**Partial.** The priority changed to feature parity, with a 50 % CPU reduction as the
target for now (upstream baseline 10.72 % of the machine, so under 5.36 % for the
whole app). The covered stage was stopped part-way. No whole-app run exists.

All rows: Simple System, two 1920x1080 monitors, player and browser only, upstream
Lively running alongside. Real telemetry, audio, core and watchdog are not included.
CPU is percent of the whole machine. `dwm.exe` is its whole use, not the increment.

## Complete (session 20261216-190007, 3 runs of 45 s)

| setting | CPU median (runs) | ratio to upstream | dwm.exe | GPU % | MiB | frame callbacks | picture |
|---|---|---|---|---|---|---|---|
| two pages, native | 2.75 (2.83, 2.75, 2.64) | 0.30-0.31 | 0.58-1.08 | 1.02-1.09 | 258-262 | 60/s | unchanged |
| two pages, 15 FPS cap | 1.48 (1.14, 1.48, 1.55) | 0.14-0.18 | 0.61-1.01 | 0.52-0.56 | 254-258 | 15/s | changed: slower redraws |
| mirror, native | 1.39 (1.66, 1.39, 1.28) | 0.14-0.17 | 1.19-1.55 | 0.56-0.61 | 165-167 | 60/s | not usable on the desktop, see below |
| mirror, 15 FPS cap | 0.78 (0.78, 0.94, 0.78) | 0.094-0.108 | 0.71-1.10 | 0.29-0.31 | 163-166 | 15/s | changed, and not usable on the desktop |

## Stopped covered stage (session 20261216-230216, one run each, not evidence)

| setting | CPU | ratio | dwm.exe | GPU % | MiB |
|---|---|---|---|---|---|
| two pages, hidden (`visible:false`) | 0.16 | 0.018 | 0.60 | 0.00 | 136 |
| mirror, hidden | 0.08 | 0.008 | 0.82 | 0.00 | 109 |

Two runs of that session were rejected and are kept in `bench/results`: one for a
concurrent cargo/rustc during the quiet window, one for a changed process tree.

## The DWM thumbnail mirror cannot work on the desktop

Checked with own off-screen windows (2026-12-16): `DwmRegisterThumbnail` returns
`E_INVALIDARG` (0x80070057) when the source **or** the destination is a child window,
also for a top-level window that was afterwards made `WS_CHILD` and reparented. The
core does exactly that to wallpaper windows (`lively-desktop/src/layer.rs`: adds
`WS_CHILD`, then `SetParent`). So every mirror number above describes a setting that
works for ordinary windows only. The core should not offer `mirror` for desktop
wallpapers.

## Ideas for later, and what is unproven

* **Covered wallpaper:** `visible:false` per instance drops the player to near zero.
  Unproven: the core's coverage rule, resume without a visible flash, a 3-run median.
* **`--disable-gpu-rasterization`:** a 5 s smoke run suggested less CPU. Unproven:
  everything that counts (pixels, WebGL and video wallpapers, their cost, 3 runs).
  Not a default. `pixels.py compare` is written for the picture check; never run.
* **Mirroring one render:** needs another mechanism. A candidate is WebView2
  composition hosting with a redirect visual in one player; untried. Rules for when a
  mirror looks like two pages: same wallpaper and property values, same pixel size and
  DPI, both running or the differing one covered, and no pointer-reactive or random
  content (two pages react and differ independently). The core would also have to
  split the mirror when a property changes on one monitor, and move or recreate the
  source when its monitor is removed.
* **Simple System redraws 30 times a second natively** (`chartjs-plugin-streaming`
  1.8.0, `frameRate: 30`), while the page keeps a 60 Hz `requestAnimationFrame`
  chain per chart. One `pixels.py draw-rate` probe: 30.0-30.1 chart redraws/s native,
  29.5 with a 30 FPS cap. So a 30 FPS cap may save CPU with almost the same visible
  update rate. Unproven: its CPU cost (no run exists), smoothness, and other
  wallpapers, where a cap does change the picture.
* **Renderer and GPU process costs:** not traced. `trace.py` can record one
  (Chromium startup tracing); only its summary step has run, on a hand-made file, so
  whether WebView2 writes the trace is unknown.

## Tools kept

`player_client.py` + `pixels.py draw-rate` run. `pixels.py compare`/`video` and
`trace.py` recording have never run. `compare` needs Pillow
(`uv run --with pillow python pixels.py ...`).
`benchmark.py` gained the `raster-mirror`/`raster-shared` stages and records
`dwmGpuPercentMean`; `--plan` ran, no session with them has.

Binary measured in session 230216: SHA-256
`c781ddf8bbe824c6e851124251e7e2dfa5497258eadec1c08da4c039efb119e0`
(`target-web-perf/measured/base-c781ddf8/`).
