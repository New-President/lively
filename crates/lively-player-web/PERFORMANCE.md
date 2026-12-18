# Web-host measurements, 2026-12-18

Release builds, isolated rewrite core with `--no-desktop`, temporary data,
two virtual 1920x1080 displays, Duplicate, Simple System, native cadence and
live hardware callbacks. Each run settled for 45 seconds and sampled for
65-69 seconds. The same preserved core executable launched every variant.
All reported endpoint process trees were stable.

Private is committed private bytes. WS is total working set, including shared
resident pages counted per process. Neither is the private-working-set metric
used by the earlier whole-app report. CPU is normalized across logical CPUs.
The machine was heavily contended; these CPU values do not establish a speedup.

A is the original player. B adds the candidate service switches plus the other
changes. C removes only those service switches and is the retained implementation.

## Original A/B/A/B experiment

| Run | Variant | CPU % | Private MiB | WS MiB | Processes | Threads | Handles | PC CPU % |
|---|---|---:|---:|---:|---:|---:|---:|---:|
| 1 | A original | 3.52 | 390.39 | 727.05 | 9 | 209 | 3914 | 97.91 |
| 2 | B candidate | 3.97 | 428.14 | 648.18 | 9 | 205 | 3960 | 99.52 |
| 3 | A original | 3.55 | 405.91 | 633.18 | 9 | 209 | 3925 | 97.44 |
| 4 | B candidate | 3.32 | 423.14 | 714.48 | 9 | 204 | 3962 | 87.98 |

## Flags-only B/C/B/C control

Screenshots from both displays verified the wallpaper before each control sample.

| Run | Variant | CPU % | Private MiB | WS MiB | Processes | Threads | Handles | PC CPU % |
|---|---|---:|---:|---:|---:|---:|---:|---:|
| 1 | B flags on | 3.25 | 399.07 | 729.05 | 9 | 213 | 3981 | 99.74 |
| 2 | C flags off | 3.58 | 397.95 | 645.11 | 9 | 204 | 3933 | 92.98 |
| 3 | B flags on | 3.38 | 394.70 | 640.46 | 9 | 206 | 3956 | 99.31 |
| 4 | C flags off | 3.39 | 413.58 | 650.63 | 9 | 208 | 3977 | 99.85 |

The switch batch showed no consistent net memory or process-count benefit and
was removed. User-supplied switches and quote/feature merging remain supported.
In the original experiment, GPU-process private commit rose from 125.72 to
154.53 MiB and from 137.14 to 158.50 MiB. Browser and network-process commit fell.
In the first control pair, GPU commit was 127.67 versus 126.35 MiB. The underlying
GPU allocation/driver cause was not established; the first increase cannot be
attributed to a particular flag.

Every sample retained two renderers and one browser/GPU/utility group. The release
player has GUI PE subsystem 2, and redirected protocol/screenshot tests passed.
The remaining candidate `conhost.exe` was a child of the WebView2 browser, not
of the player. No process-count saving was observed.

The player used below 0.01 percent CPU. WebView2 dominated the tree. A separate,
untimed control diagnostic found 246.66 MiB private working set; its renderers
alone used 84.36 and 80.70 MiB. The 44 MiB target was not met. GPU utilization and
DWM costs were not measured, so the 0.12 percent GPU target remains unverified.
The contended CPU figures do not validate the 0.75 percent CPU target.

Raw per-process rows, hashes, console parentage, screenshots and the local sampler
are in `target-review/perf-web/` (outside the tracked benchmark tooling). The files
are `pairs.json`, `flags-control.json`, `process-roles.json`, and
`private-ws-diagnostic.json`. All timed temporary wallpaper/profile directories
are removed after sampling.
