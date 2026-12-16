# Whole-application replacement comparison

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

The previous concurrent/player-only sessions and empty debug core samples lack
these collection manifests and are intentionally rejected by this comparator.
See [PAIRED_COMPARISON_LIMITS.md](results/PAIRED_COMPARISON_LIMITS.md).

Validation (no workloads launched or measurements collected):

```powershell
python -m unittest discover -s bench -p test_whole_app.py -v
```
