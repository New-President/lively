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
| Picture visibility | The solid `#1D7393` (RGB 29, 115, 147) test picture is verified on the live desktop across 70 inner-screen sample points (avoiding icons and the taskbar) within ±12 per channel, requiring at least 60/70 matches before and after the measurement window; `whole_app.py` re-checks `picture.png` before accepting any run. |

States: no wallpaper, web wallpaper playing and paused, video playing and paused, picture wallpaper,
interface open over a playing web wallpaper. Both apps use the same WebView2, the same settings and the
same wallpapers.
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

The scripts that check and compare the runs have tests of their own:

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
