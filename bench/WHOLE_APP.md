# Measuring the whole application

## The comparison in Windows Sandbox

`scripts/sandbox-bench-run.ps1` compares the original with the rewrite. Six fresh Sandboxes run in the
order original, rewrite, rewrite, original, original, rewrite. Each installs one app with its own Setup
program and takes both through the same steps with the app's own commands. Nothing is installed on or
started on the PC itself.
A run that fails is repeated, at most twice in all, and its files are kept as `<run>-rejected-<n>`.

```powershell
pwsh -NoProfile -File scripts/sandbox-bench-run.ps1 -Smoke `
    -RewriteInstaller <installer> -RewritePackage <staged package> `
    -UpstreamInstaller <installer> -WebViewInstaller <offline installer> -Video <mp4>
```

`-Smoke` runs each app once with short windows and two rounds of times, through the same steps, counters and checks. Its times and
loads are not results. File sizes are, because they do not depend on the load of the PC. Without
`-Smoke` the full comparison runs; leave the PC alone during it. The script waits while another
Sandbox or a VMware machine is running. A full comparison stops if another machine starts during it.
Every run must have the same screen size, so leave the size of the Sandbox window alone.

| Line | How it is measured |
|---|---|
| CPU | Processor cycles of every process in the app's job object. Processes that came and went between two samples are added from the job's own total. |
| Memory, processes, threads, handles | Windows' performance counters of each process in the job, once a second. Memory is the private working set: what the app holds in RAM and no other program can have. The second memory line is everything it has allocated; giving pages back to Windows makes only the first smaller. |
| GPU, video memory | The PC's counters for the Sandbox's virtual machine, because the Sandbox cannot see them. The empty desktop of the same Sandbox is taken off. |
| Power | The energy meter of the PC's processor, once a second. It counts every program on the PC, whose bursts reach 80 W. The lower quartile of each state leaves them out. It was chosen on 2026-12-25 after the first full comparison, where means depended on which runs the bursts hit. RESULTS.md shows watts with the empty desktop, and no percentages. |
| Test video | Ten seconds of ffmpeg's `testsrc2`, 1920×1080, 30 frames per second, H.264 at 6 Mbit/s: `mpv --no-config av://lavfi:testsrc2=size=1920x1080:rate=30:duration=10 --no-audio --ovc=h264_mf --ovcopts=b=6000000,g=60 --vf=format=nv12 -o bench.mp4`. |
| Wake-ups | Thread switches per second, the closest value Windows counts per process. |
| Disk | Physical transfers from a kernel trace, and all file and pipe traffic of the processes. Windows writes much of the data later in its own name, so the trace alone would miss it. |
| Times | From starting the command until the result is seen on the screen, or in the library folder for an import. The time of a command that does nothing is taken off, because people click. Both apps get the same command through a second `Lively.exe`. Compiled code looks for the result again and again; a look at the screen takes about 30 ms, the others a few. The library is filled when both cards show their pictures. |
| Sizes | Setup program, installed files and everything written for the user, less the benchmark's own wallpapers. The wallpapers that the rewrite downloads when they are asked for are not in it; RESULTS.md names their size. |
| Frames per second | Counted by the page and read from the screen, so that a slower picture cannot pass as a saving. |

States: no wallpaper, web wallpaper playing and paused, video playing and paused, interface open over a
playing web wallpaper. Both apps use the same WebView2, the same settings and the same wallpapers.
Each value of the rewrite is split into our code and the parts this project does not control (WebView2, mpv).
A process with an unknown name counts as our code.

The **network** is not measured, because the Sandbox runs without one. Power, GPU and video memory cannot be split
into processes. The meter covers the processor only, not the graphics card, the memory or the screen.
The load of the Windows compositor belongs to no app. RESULTS.md adds it to the app's
load in lines of their own, because an app can move its work there. It is counted in processor cycles:
process times miss most of the work of a program that runs in time with the screen.

Each run leaves `results.json`, a log and screenshots under `bench/results/`. `comparison.md` has every
measured value. RESULTS.md is generated from the same files:

```powershell
python bench/whole_app.py sandbox-report --sizes <original results.json> <rewrite results.json> `
    --package <staged package> [--runs <the six results.json>]
```

## On an installed app

`whole_app.py` collects an **already configured, running** Lively core and its
process tree through `measure.ps1`. It never launches, stops, pauses, changes or
reconfigures either application. This is the collection path for a future matched
replacement comparison; no performance result is implied by its tests.

The installed wallpaper must remain untouched until the user authorizes a
replacement session. While both cores are running, collection refuses to proceed.
Prepare a tested release build and a disposable profile before requesting that
session. Do not benchmark development builds as the final rewrite result.

## Workload declaration

Make a JSON declaration for the complete workload. Use the same file for both
roles. Include **every connected display** and the actual source-content digest
of each wallpaper (not a digest of an arbitrary filename). Put all relevant
property, volume, player, scale, hardware-decoding and browser options in
`settings`. For directory wallpapers, use a deterministic content-manifest hash
covering the entry page and dependencies, excluding writable cache/storage files.
The tool checks this declaration for consistency, not its truth; a visual and
functional review must verify that the two apps actually match it.

Example shape, with the content hash replaced before use:

```json
{
  "arrangement": "per",
  "cadence": "native",
  "mirror": false,
  "playback": "running",
  "telemetry": {"hardware": true, "audio": false, "nowPlaying": false},
  "displays": [
    {"bounds": [0, 0, 1920, 1080], "wallpaperSha256": "<64 lowercase hex characters>",
     "settings": {"properties": {}, "volume": 75, "hardwareDecoding": true, "scale": "uniform"}}
  ]
}
```

Capture reference images and verify live hardware/audio/media callbacks where
requested. A synthetic constant telemetry feed, an empty core, an unloaded page,
or an occluded/paused wallpaper is not equivalent to an active wallpaper.
Reduced cadence and mirroring remain separate opt-in experiments.

## Collect and compare

With the one intended core already configured and settled, collect by its exact
PID. These commands do not switch applications for you:

```powershell
python bench/whole_app.py collect --role upstream --pid <corePID> --workload workload.json --seconds 120 --out bench/results/whole-upstream-1.json
python bench/whole_app.py collect --role rewrite --pid <corePID> --workload workload.json --seconds 120 --out bench/results/whole-rewrite-1.json
```

Collect at least three **nonoverlapping pairs** in alternating order: upstream,
rewrite; rewrite, upstream; upstream, rewrite. Both apps must render the same
complete workload in their respective runs. Leave the UI closed consistently.
The core, samplers, helper and real browser/player descendants are included;
requesting hardware data must exercise the real sampler, not a test feed.

```powershell
python bench/whole_app.py compare bench/results/whole-upstream-1.json bench/results/whole-rewrite-1.json bench/results/whole-rewrite-2.json bench/results/whole-upstream-2.json bench/results/whole-upstream-3.json bench/results/whole-rewrite-3.json --out bench/results/whole-comparison.json
```

The collector holds `bench/QUIET` for one bounded run (30–1100 measured seconds,
with a 1170-second overall collection deadline inside the 20-minute lease) and
refuses concurrent compiler processes or another Lively core. It does not stop
them or take over someone else's lock. Root/player/helper executable hashes and
process creation identities must remain stable; the comparator also rejects
binary drift between repetitions. Existing output files are never overwritten.
Inventory helpers have 30-second timeouts and the measurement helper has a
timeout bounded by the overall deadline. A timeout terminates and waits for the
helper before the owned quiet lock is removed; rejected raw output is retained.

Acceptance rejects missing/invalid counters, fewer than eight GPU samples,
insufficient sampling coverage, durations below 30 seconds, overlapping runs,
different machines/displays/workloads, detected process-tree changes, reported
counter errors, and mean total machine CPU above 25%. That last threshold only
rejects obvious contention; inspect the recorded context and background workload
before treating a run as quiet. Endpoint process identity checks cannot catch a
child that both starts and exits between snapshots. These restrictions do not
turn observational measurements into a controlled laboratory experiment.

Each metric reports the median and worst pair's reduction. The resource budget
flag requires **strictly greater than 90%** reduction in CPU, private working set,
and GPU 3D in **every pair**. Zero upstream denominators are rejected. Memory is
end-of-run private working set; peak total working set/private bytes and all-engine
GPU data remain in the underlying raw measurement for inspection. Neither this
flag nor the ratios certify feature parity: `fullRewriteGoalProven` stays false.

Shared DWM cost and unrelated machine activity are outside the application-tree
totals. Report that boundary; do not attribute all DWM usage to the rewrite or
pretend it has no incremental cost. Inspect raw process rows and compare wider
machine behavior separately before making a whole-machine savings claim.

Validation (no workloads launched or measurements collected):

```powershell
python -m unittest discover -s bench -p test_whole_app.py -v
```

## Isolated run of the rewrite (no one needs to be present)

`isolated.py` measures only the rewrite and never touches the installed Lively. It
starts its own core with `--no-desktop`, a temporary data folder, a private pipe and
virtual displays, sends commands through the core's own command path (the same words
`Livelycu` sends, forwarded over the private pipe), and measures with `measure.ps1`.

```powershell
python bench/isolated.py --build-dir <release folder> --seconds 60
python bench/isolated.py --build-dir <release folder> --plan      # prints the commands, starts nothing
```

The release folder needs `Lively.exe` and the web player; `lively-ui` and the watchdog
are used if they are there. Scenarios: idle, web wallpaper playing, paused, interface
open. Timings: core start to ready, set to first frame, switching, interface opening,
core shutdown. Result: `bench/results/isolated-<time>.json` and a short table.
Every row is split into our code (core, player, UI, watchdog, helpers) and parts we
do not control (WebView2, mpv, libVLC).

Safety:
- It refuses a build folder, wallpaper source or temp folder inside `%LOCALAPPDATA%\Lively
  Wallpaper`, `...\Lively Wallpaper Rust`, `...\Packages`, a Lively install or WindowsApps.
- Settings in the temporary profile switch startup and the tray icon off. It never
  uses the desktop layer: wallpaper windows are ordinary windows at the bottom of the
  z-order, placed at the virtual display bounds on the real screen (`--origin x,y`).
  Leave the screen alone while it runs: covered windows may not render.
- Only processes of its own tree are stopped (matched by PID and start time), and the
  temporary folder is deleted in `finally`, even after a failure.
- The numbers are only quiet if nothing else loads the machine. Warnings in the result
  list another Lively, a compiler, or machine CPU above 25 %.

How the timings are taken:
- Core ready: first moment the private pipe accepts connections (bounded 5 ms retries,
  start-up only).
- First frame: the bench fixture pages (`bench/fixtures`) call a loopback socket of
  the script after their second animation frame. The time is taken from just before
  the command is forwarded, so it includes the forwarding process
  (`forwardProcessOverheadSeconds`, measured with a no-op command). Operator-supplied
  wallpapers (`--wallpaper-a/-b`) have no such page, so these timings stay empty.
- The forwarding client gives up after 5 s. If the core is still loading the page, the
  script goes on and notes it in `warnings`.
- Interface open: time from before sending the open command until the script confirms a visible UI window.
- Library time runs from the open command to the first grid model populated by the UI. The isolated runner enables a timestamp in its private profile and accepts only the expected entry count with zero scan warnings. Thumbnails load lazily after that point. Older binaries leave the timing empty.
- The import check measures the real `setwp` RPC and checks that it created a library entry.
- Process transfer bytes include general I/O. Disk, network and energy meter readings are machine-wide. Context switches are reported separately from wake-ups.

`measure.ps1` now also samples memory, handles and threads at every tick, follows
children that start during the run, and reports GPU video memory, max-engine GPU,
I/O bytes, context switches and machine-wide network/disk/power. `-AllowTreeChanges`
keeps a run valid when children come and go; without it the run is invalid as before
(the whole-app comparison needs that). A counter error caused by another process's
vanished GPU instance is a warning in `counterWarnings`; invalid samples of our own
processes are still errors.

```powershell
python -m unittest discover -s bench -p "test_*.py" -v
```

## On GitHub's computers

`.github/workflows/benchmark.yml` runs the same guest script on several rented computers at once:
`gh workflow run benchmark.yml --ref <branch>`. It builds the branch first; `-f candidate=<run>`
takes the installer of a finished Candidate run instead. Each computer measures both apps, and the
summary of the run shows the median percentage.

Use it to find out whether a change helps while this PC does something else. The computers have no
graphics card, so they draw with the processor and say nothing about GPU, video memory and power, and
the CPU of a playing wallpaper is higher for both apps. `RESULTS.md` only takes runs of this PC.
