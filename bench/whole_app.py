"""Collect existing whole-app trees, then compare matched alternating runs.

Never starts, stops, or reconfigures Lively. Workload equivalence is declared by
the operator and still needs visual/functional review; resource ratios alone
cannot certify feature parity. See WHOLE_APP.md.
"""
from __future__ import annotations

import argparse
import contextlib
import datetime as dt
import hashlib
import json
import math
import pathlib
import platform
import statistics
import subprocess
import sys
import time
import uuid

from isolated import better_percent, classify

ROOT = pathlib.Path(__file__).resolve().parents[1]
SCOPE = "whole-application-process-tree"
METRICS = {"cpuPercent": "CPU", "privateMiB": "private working set", "gpu3dPercentMean": "GPU 3D"}
CAUTION = (
    "Workload equivalence is operator-declared and requires independent visual/functional review. "
    "These are application-tree costs, not incremental whole-machine or DWM costs. "
    "The collector rejects changes seen at endpoint snapshots; it cannot detect every transient child."
)


class Invalid(ValueError):
    pass


def require(condition, reason):
    if not condition:
        raise Invalid(reason)


def number(value, field):
    require(isinstance(value, (int, float)) and not isinstance(value, bool)
            and math.isfinite(value) and value >= 0, f"{field}: missing or invalid number")
    return value


def timestamp(value):
    try:
        result = dt.datetime.fromisoformat(value.replace("Z", "+00:00"))
        require(result.utcoffset() is not None, "timestamps must include a timezone")
        return result
    except (AttributeError, TypeError, ValueError) as error:
        raise Invalid(f"invalid timestamp: {value}") from error


def fingerprint(path):
    with pathlib.Path(path).open("rb") as stream:
        return hashlib.file_digest(stream, "sha256").hexdigest()


def workload_valid(workload):
    require(isinstance(workload, dict), "workload declaration is missing")
    require(workload.get("arrangement") in ("per", "span", "duplicate"), "missing arrangement")
    require(workload.get("cadence") == "native" and workload.get("mirror") is False,
            "reduced cadence/mirroring belongs in a separate comparison")
    require(workload.get("playback") == "running", "paused/hidden workloads must be reported separately")
    require(isinstance(workload.get("telemetry"), dict) and bool(workload["telemetry"]),
            "declare hardware/audio/now-playing delivery requirements")
    displays = workload.get("displays")
    require(isinstance(displays, list) and bool(displays), "declare active wallpaper displays")
    for display in displays:
        require(isinstance(display, dict), "invalid display declaration")
        bounds = display.get("bounds")
        require(isinstance(bounds, list) and len(bounds) == 4
                and all(isinstance(v, int) and not isinstance(v, bool) for v in bounds)
                and bounds[2] > 0 and bounds[3] > 0, "invalid display bounds")
        digest = display.get("wallpaperSha256", "")
        require(isinstance(digest, str) and len(digest) == 64
                and all(c in "0123456789abcdef" for c in digest), "missing wallpaper content SHA-256")
        require(isinstance(display.get("settings"), dict), "declare wallpaper properties/player settings")


def validate(report, min_seconds=30):
    require(isinstance(report, dict), "report must be an object")
    require(report.get("schemaVersion") == 1 and report.get("scope") == SCOPE,
            "a whole-app collection is required; legacy/player-only reports are insufficient")
    require(report.get("role") in ("upstream", "rewrite"), "invalid role")
    workload_valid(report.get("workload"))
    require(report.get("smoke") is False, "smoke runs are not performance evidence")
    raw = report.get("measurement", {})
    require(isinstance(raw, dict), "measurement must be an object")
    require(raw.get("schemaVersion") == 2 and raw.get("valid") is True,
            "measurement is missing or marked invalid")
    require(not raw.get("invalidReasons") and raw.get("treeChanged") is False, "process tree changed")
    require(raw.get("concurrentBuildRunning") is False and raw.get("concurrentLivelyRunning") is False,
            "concurrent builds or another Lively instance invalidate a replacement comparison")
    require(not raw.get("counterErrors"), "counter collection reported errors")
    require(number(raw.get("seconds"), "duration") >= min_seconds, "measurement is too short")
    require(number(raw.get("systemCpuPercent"), "machine CPU") <= 25, "machine CPU exceeded the quiet budget")
    require(raw.get("gpuAvailable") is True, "GPU counters unavailable")
    times = raw.get("gpuSampleTimes", [])
    require(isinstance(times, list) and all(isinstance(t, dict) for t in times), "invalid GPU sample times")
    require(len(times) >= 8, "at least eight GPU samples are required")
    offsets = [number(t.get("elapsedSeconds"), "GPU sample offset") for t in times]
    require(all(a < b for a, b in zip(offsets, offsets[1:])), "GPU sample times are not increasing")
    require(offsets[-1] <= raw["seconds"] + .1
            and offsets[-1] - offsets[0] >= raw["seconds"] * .5, "GPU samples cover too little of the run")
    rows = raw.get("byProcess", [])
    root = report.get("root", {})
    require(isinstance(root, dict) and isinstance(rows, list)
            and all(isinstance(row, dict) for row in rows), "invalid root/process metadata")
    require(isinstance(root.get("sha256"), str) and len(root["sha256"]) == 64, "missing root binary SHA-256")
    require(root.get("pid") == raw.get("rootProcessId"), "root PID does not match measurement")
    require(any(row.get("pid") == root.get("pid") and row.get("name", "").lower() == "lively.exe" for row in rows),
            "tree does not contain the full Lively core")
    require(len(rows) >= 2 and raw.get("processes") == len(rows), "loaded player tree is missing")
    require(any("player" in row.get("name", "").lower() or row.get("name", "").lower() in ("mpv.exe", "vlc.exe")
                for row in rows), "no wallpaper player in the tree")
    binaries = report.get("binaries")
    require(isinstance(binaries, dict) and bool(binaries), "process-tree binary fingerprints missing")
    for path, digest in binaries.items():
        require(isinstance(path, str) and isinstance(digest, str) and len(digest) == 64
                and all(c in "0123456789abcdef" for c in digest), "invalid binary fingerprint")
    require(binaries.get(root.get("path", "").lower()) == root["sha256"], "root binary fingerprint inconsistent")
    names = {pathlib.PureWindowsPath(path).name.lower() for path in binaries}
    require(all(row.get("name", "").lower() in names for row in rows), "a measured binary has no fingerprint")
    for metric in METRICS:
        value = number(raw.get(metric), metric)
        total = sum(number(row.get(metric), f"process {row.get('pid')} {metric}") for row in rows)
        require(math.isclose(total, value, rel_tol=1e-5, abs_tol=1e-5), f"inconsistent aggregate {metric}")
    begin, end = timestamp(raw.get("startedAt")), timestamp(raw.get("endedAt"))
    require(end > begin and abs((end - begin).total_seconds() - raw["seconds"]) <= 1,
            "duration does not match timestamps")
    require(isinstance(report.get("machine"), dict) and bool(report["machine"]), "machine identity missing")
    require(report["machine"].get("logicalProcessors") == raw.get("logicalProcessors")
            and isinstance(raw.get("logicalProcessors"), int) and raw["logicalProcessors"] > 0,
            "CPU normalization does not match machine metadata")
    return begin, end


def compare(reports):
    require(len(reports) >= 6 and len(reports) % 2 == 0, "at least three alternating pairs are required")
    ordered = sorted(((validate(report), report) for report in reports), key=lambda entry: entry[0][0])
    reference = ordered[0][1]
    for index, ((begin, _), report) in enumerate(ordered):
        require(report["workload"] == reference["workload"], "workloads differ")
        require(report["machine"] == reference["machine"], "machines/display configurations differ")
        if index:
            require(ordered[index - 1][0][1] <= begin, "measurement windows overlap")
    hashes = {role: {tuple(sorted(r["binaries"].items())) for _, r in ordered if r["role"] == role}
              for role in ("upstream", "rewrite")}
    require(all(len(values) == 1 for values in hashes.values()), "binary changed between repetitions")
    pairs, previous_first = [], None
    for index in range(0, len(ordered), 2):
        first, second = ordered[index][1], ordered[index + 1][1]
        require(first["role"] != second["role"], "each adjacent pair must contain both roles")
        require(first["role"] != previous_first, "alternate which role runs first in each pair")
        previous_first = first["role"]
        pair = {first["role"]: first, second["role"]: second}
        reductions = {}
        for metric in METRICS:
            baseline = pair["upstream"]["measurement"][metric]
            require(baseline > 0, f"zero upstream {metric}; reduction is undefined")
            reductions[metric] = 100 * (1 - pair["rewrite"]["measurement"][metric] / baseline)
        pairs.append(reductions)
    reductions = {metric: {"medianReductionPercent": statistics.median(p[metric] for p in pairs),
                           "minimumReductionPercent": min(p[metric] for p in pairs)} for metric in METRICS}
    return {"schemaVersion": 1, "scope": SCOPE, "validComparison": True,
            "pairs": pairs, "reductions": reductions,
            "resourceBudgetMetInEveryPair": all(v["minimumReductionPercent"] > 90 for v in reductions.values()),
            "fullRewriteGoalProven": False, "limitations": CAUTION}


def powershell(script, *arguments, timeout=30):
    completed = subprocess.run(["pwsh", "-NoProfile", "-NonInteractive", "-Command", script, *arguments],
                               text=True, capture_output=True, check=True, timeout=timeout)
    return json.loads(completed.stdout)


def inventory(timeout=30):
    return powershell(
        "Add-Type -AssemblyName System.Windows.Forms; "
        "@{processes=@(Get-CimInstance Win32_Process | Select-Object ProcessId,ParentProcessId,Name,ExecutablePath,"
        "@{n='createdAt';e={$_.CreationDate.ToUniversalTime().ToString('o')}}); "
        "screens=@([System.Windows.Forms.Screen]::AllScreens | ForEach-Object { "
        "@{device=$_.DeviceName; primary=$_.Primary; bounds=@($_.Bounds.X,$_.Bounds.Y,$_.Bounds.Width,$_.Bounds.Height)}}) "
        "} | ConvertTo-Json -Depth 5 -Compress", timeout=timeout)


def tree_processes(all_processes, root_pid):
    found = {p["ProcessId"]: p for p in all_processes if p["ProcessId"] == root_pid}
    while True:
        additions = {p["ProcessId"]: p for p in all_processes if p["ProcessId"] not in found
                     and p["ParentProcessId"] in found
                     and timestamp(p["createdAt"]) >= timestamp(found[p["ParentProcessId"]]["createdAt"])}
        if not additions:
            return list(found.values())
        found.update(additions)


def binary_fingerprints(processes):
    require(all(p.get("ExecutablePath") for p in processes), "a process executable path is unavailable")
    return {path.lower(): fingerprint(path) for path in {p["ExecutablePath"] for p in processes}}


def remaining(deadline, maximum):
    seconds = deadline - time.monotonic()
    require(seconds > 0, "collection deadline exceeded")
    return min(seconds, maximum)


def collect(args, deadline=None):
    # Leave cleanup margin inside the repository's twenty-minute quiet lease.
    deadline = deadline if deadline is not None else time.monotonic() + 1170
    require(sys.platform == "win32", "collection requires Windows")
    require(args.pid > 0 and 30 <= args.seconds <= 1100, "positive PID and duration 30..1100 seconds required")
    require(not args.out.exists(), "output already exists")
    workload = json.loads(args.workload.read_text(encoding="utf-8-sig"))
    workload_valid(workload)
    before = inventory(timeout=remaining(deadline, 30))
    roots = [p for p in before["processes"] if p["ProcessId"] == args.pid]
    require(len(roots) == 1 and roots[0]["Name"].lower() == "lively.exe", "PID must identify the actual Lively core")
    require(not any(p["Name"].lower() in ("cargo.exe", "rustc.exe", "cl.exe", "link.exe")
                    for p in before["processes"]), "builds are running")
    # Another core is never an equivalent isolated replacement, even if its
    # wallpaper happens to be paused. No process is stopped by this script.
    require(not any(p["Name"].lower() == "lively.exe" and p["ProcessId"] != args.pid
                    for p in before["processes"]), "another Lively core is running")
    actual_bounds = sorted(screen["bounds"] for screen in before["screens"])
    require(sorted(d["bounds"] for d in workload["displays"]) == actual_bounds,
            "workload must describe every connected display's measured bounds")
    path = roots[0].get("ExecutablePath")
    require(bool(path), "root executable path unavailable")
    digest = fingerprint(path)
    before_tree = tree_processes(before["processes"], args.pid)
    binaries = binary_fingerprints(before_tree)
    raw_path = args.out.with_suffix(args.out.suffix + ".measurement.json")
    require(not raw_path.exists(), "raw measurement output already exists")
    subprocess.run(["pwsh", "-NoProfile", "-NonInteractive", "-File", str(ROOT / "bench/measure.ps1"),
                    "-RootProcessId", str(args.pid), "-Seconds", str(args.seconds), "-GpuSamples", "12",
                    "-Out", str(raw_path), "-Label", f"whole-app {args.role}"], check=True, stdout=subprocess.DEVNULL,
                   timeout=remaining(deadline, args.seconds + 60))
    after = inventory(timeout=remaining(deadline, 30))
    require(before["screens"] == after["screens"], "display configuration changed")
    require(fingerprint(path) == digest, "root binary changed during collection")
    after_tree = tree_processes(after["processes"], args.pid)
    require(sorted((p["ProcessId"], p["createdAt"]) for p in before_tree)
            == sorted((p["ProcessId"], p["createdAt"]) for p in after_tree), "process identities changed during collection")
    require(binary_fingerprints(after_tree) == binaries, "a process-tree binary changed during collection")
    raw = json.loads(raw_path.read_text(encoding="utf-8-sig"))
    require(sorted((p["ProcessId"], timestamp(p["createdAt"])) for p in before_tree)
            == sorted((p["pid"], timestamp(p["createdAt"])) for p in raw["byProcess"]),
            "collector and measurement tree identities differ")
    report = {"schemaVersion": 1, "scope": SCOPE, "smoke": False, "role": args.role,
              "root": {"pid": args.pid, "path": path, "sha256": digest},
              "binaries": binaries,
              "machine": {"name": platform.node(), "windows": platform.version(),
                          "logicalProcessors": raw.get("logicalProcessors"),
                          "screens": sorted(before["screens"], key=lambda screen: screen["device"])},
              "workload": workload, "workloadSource": str(args.workload.resolve()),
              "measurement": raw, "limitations": CAUTION}
    # Keep rejected raw measurements for diagnosis, but never emit an accepted
    # wrapper for a failed check. No existing result file is overwritten.
    validate(report)
    remaining(deadline, 1)
    with args.out.open("x", encoding="utf-8") as stream:
        json.dump(report, stream, indent=2)


@contextlib.contextmanager
def quiet_window():
    """Exclude cooperating builds; never steal or remove someone else's lock."""
    lock = ROOT / "bench/QUIET"
    token = str(uuid.uuid4())
    with lock.open("x", encoding="utf-8") as stream:
        stream.write(json.dumps({"owner": "whole_app.py", "token": token,
                                 "createdAt": dt.datetime.now(dt.timezone.utc).isoformat()}))
    try:
        yield time.monotonic() + 1170
    finally:
        if lock.exists() and json.loads(lock.read_text(encoding="utf-8")).get("token") == token:
            lock.unlink()


SANDBOX_ORDER = ("upstream", "rewrite", "rewrite", "upstream", "upstream", "rewrite")
SANDBOX_STATES = {"idle": "Idle", "web": "Web", "video": "Video", "paused": "Paused", "interface": "Interface open"}
SANDBOX_METRICS = {
    "cpuPercent": "CPU (%)", "privateMiB": "Private working set (MiB)", "commitMiB": "Commit (MiB)",
    "gpuPercent": "GPU engine sum (%)", "dedicatedMiB": "Dedicated GPU memory (MiB)",
    "sharedMiB": "Shared GPU memory (MiB)", "contextSwitchesPerSecond": "Context switches/s",
    "processes": "Processes", "threads": "Threads", "handles": "Handles",
    "diskReadBytesPerSecond": "Disk read B/s", "diskWriteBytesPerSecond": "Disk write B/s",
    "networkBytes": "Network bytes per window", "powerWatts": "Physical package power (W)",
}
SANDBOX_REQUIRED = {"cpuPercent", "privateMiB", "commitMiB", "processes", "threads", "handles"}
SANDBOX_TIMES = {"ready": "Core to IPC ready", "visible": "Interface to visible", "library": "Interface to filled library",
                 "set": "Set wallpaper to first desktop frame", "switch": "Switch to first desktop frame",
                 "import": "Import to metadata and thumbnail"}
SANDBOX_SIZES = {"installer": "Installer", "installed": "Installed files",
                 "firstRunData": "App data after first background launch", "scenarioData": "App data after scenario"}


def sandbox_frame_rate(first, last, environment, field):
    resolution = environment["width"], environment["height"]
    for entry in (first, last):
        require((entry["width"], entry["height"]) == resolution, f"{field}: canvas differs from display")
        number(entry["frames"], f"{field}.frames")
        number(entry["ms"], f"{field}.ms")
        number(entry["systemUpdates"], f"{field}.systemUpdates")
    require(last["frames"] > first["frames"] and last["ms"] > first["ms"], f"{field}: animation stopped")
    require(last["systemUpdates"] > first["systemUpdates"] > 0, f"{field}: live system information missing")
    return (last["frames"] - first["frames"]) / ((last["ms"] - first["ms"]) / 1000)


def validate_sandbox(report, directory, *, app=None, index=None, seconds=None, repeats=None, paths=None):
    require(report.get("schema") == 1 and report.get("smoke") is False, "expected a full Sandbox run")
    require("error" in report and report["error"] is None, f"guest failure: {report.get('error')}")
    require(report["app"] in SANDBOX_ORDER and type(report["index"]) is int and 1 <= report["index"] <= 6,
            "missing Sandbox run identity")
    require(SANDBOX_ORDER[report["index"] - 1] == report["app"], "run is out of order")
    require(app is None or app == report["app"], "unexpected app")
    require(index is None or index == report["index"], "unexpected run index")
    require(timestamp(report["endUtc"]) > timestamp(report["startUtc"]), "invalid run timestamps")
    env = report["environment"]
    for key in ("width", "height", "logicalProcessors", "seconds", "repeats"):
        require(type(env[key]) is int and env[key] > 0, f"missing or invalid {key}")
    require(env["seconds"] >= 10 and env["repeats"] >= 3, "under-length measurement protocol")
    require(seconds is None or seconds == env["seconds"], "duration protocol changed")
    require(repeats is None or repeats == env["repeats"], "timing protocol changed")
    require(bool(env["osBuild"]) and bool(env["webViewVersion"]), "missing OS or runtime version")
    require(env["webViewSource"] in ("Sandbox image", "offline installer"), "unknown WebView2 source")
    require(len(env["webViewBinary"]) == 64 and all(c in "0123456789abcdef" for c in env["webViewBinary"]),
            "missing WebView2 executable fingerprint")
    fingerprints = report["fingerprints"]
    for key in ("installer", "runtime", "web", "video", "core"):
        digest = fingerprints[key]
        require(isinstance(digest, str) and len(digest) == 64 and all(c in "0123456789abcdef" for c in digest),
                f"bad fingerprint: {key}")
    for key, path in (paths or {}).items():
        require(fingerprints[key] == fingerprint(path), f"guest used a different {key}")
    for key in SANDBOX_SIZES:
        require(number(report["sizes"][key], key) > 0, f"missing byte count: {key}")
    for key in SANDBOX_TIMES:
        values = report["times"][key]
        require(isinstance(values, list) and len(values) == env["repeats"], f"{key}: wrong repeat count")
        require(all(number(value, key) > 0 for value in values), f"{key}: invalid duration")
    require(all(a <= b for a, b in zip(report["times"]["visible"], report["times"]["library"])),
            "library precedes interface window")

    proof = report["proof"]
    require(proof["libraryCards"] == ["Bench A Animation", "Bench B Video"], "benchmark library differs")
    rates = {key: sandbox_frame_rate(*proof[key], env, key) for key in ("web", "interface")}
    stopped = proof["paused"]
    require(0 < stopped["before"] <= stopped["after"] < stopped["resumed"], "paused counter never resumed")
    require(stopped["frozen"] is (stopped["before"] == stopped["after"]), "paused counter contradicts the run")
    # Upstream can fail to freeze the page on some systems; the table says so.
    require(stopped["frozen"] or report["app"] == "upstream", "paused counter changed")
    require(len(proof["video"]) == 2 and all(len(item) == 96 for item in proof["video"])
            and proof["video"][0] != proof["video"][1], "video frames did not change")
    require(all(proof[f"import{i}"] for i in range(1, env["repeats"] + 1)), "missing imported packages")
    screenshots = {}
    for name in ("web", "paused-a", "paused-b", "video-a", "video-b", "library"):
        path = directory / f"{name}.png"
        with path.open("rb") as image:
            header = image.read(24)
        require(header[:8] == b"\x89PNG\r\n\x1a\n" and header[16:24] ==
                env["width"].to_bytes(4, "big") + env["height"].to_bytes(4, "big"), f"invalid screenshot {name}")
        screenshots[name] = fingerprint(path)
    require(screenshots["video-a"] != screenshots["video-b"], "duplicate video screenshots")

    require(set(report["states"]) == set(SANDBOX_STATES), "missing benchmark states")
    for key, state in report["states"].items():
        require(number(state["elapsed"], f"{key} elapsed") >= env["seconds"] * 0.9, f"{key}: short window")
        require(state["samples"] >= 2 and state["jobStartProcesses"] >= 1, f"{key}: missing process samples")
        require(number(state["cpuPercent"], f"{key} CPU") <= 100, f"{key}: invalid job CPU")
        number(state["guestCpuPercent"], f"{key} guest CPU")
        rows = state["processes"]
        require(len({row["pid"] for row in rows}) == len(rows), f"{key}: duplicate PID")
        names = {row["name"].lower() for row in rows}
        require("lively.exe" in names, f"{key}: missing Lively core")
        if key != "idle":
            require(any("watchdog" in name for name in names), f"{key}: missing watchdog during playback")
        if key in ("web", "interface", "paused"):
            require("msedgewebview2.exe" in names, f"{key}: missing browser runtime")
        if key == "video":
            require("mpv.exe" in names, "video: missing mpv")
        if key == "interface":
            require(any(name.startswith("lively.ui") for name in names), "interface: missing UI process")
        unavailable = state["unavailable"]
        require(isinstance(unavailable, dict) and not SANDBOX_REQUIRED.intersection(unavailable),
                f"{key}: missing required counters")
        require("powerWatts" in unavailable, f"{key}: physical power must be unavailable")
        for field in SANDBOX_METRICS:
            for row in rows:
                if field in unavailable:
                    require(bool(unavailable[field]) and row[field] is None, f"{key}: invalid unavailable {field}")
                else:
                    number(row[field], f"{key}.{field}")
        require(math.isclose(state["cpuRemainder"], state["cpuPercent"] - sum(row["cpuPercent"] for row in rows),
                             abs_tol=0.00001), f"{key}: job CPU reconciliation is inconsistent")
    return rates


def sandbox_group(row):
    group = classify(row["name"])
    return {"ours": "Lively", "helper": "Helpers", "webview2": "WebView2", "mpv": "mpv",
            "vlc": "VLC", "unknown": "Other"}[group]


def sandbox_value(state, metric):
    if metric in state["unavailable"]:
        return None
    return state["cpuPercent"] if metric == "cpuPercent" else sum(row[metric] for row in state["processes"])


def sandbox_range(values):
    if any(value is None for value in values):
        return "not measured"
    return f"{statistics.median(values):.3f} ({min(values):.3f}–{max(values):.3f})"


def sandbox_row(label, original, rewrite, split="—", *, lower_is_better=True):
    if not lower_is_better:
        improvement = "—"
    elif None in original + rewrite:
        improvement = "not measured"
    else:
        better = better_percent(statistics.median(original), statistics.median(rewrite))
        improvement = f"{better:+.1f}%" if better is not None else "undefined"
    return f"| {label} | {sandbox_range(original)} | {sandbox_range(rewrite)} | {improvement} | {split} |"


def sandbox_compare(runs):
    require(len(runs) == 6, "exactly six fresh Sandbox runs are required")
    ordered = sorted(runs, key=lambda item: item[0]["index"])
    first = ordered[0][0]
    groups = {"upstream": [], "rewrite": []}
    versions = {}
    for index, (run, directory) in enumerate(ordered, 1):
        rates = validate_sandbox(run, directory, app=SANDBOX_ORDER[index - 1], index=index)
        require(run["environment"] == first["environment"], "guest configuration or WebView2 version changed")
        hashes = run["fingerprints"]
        require(all(hashes[key] == first["fingerprints"][key] for key in ("runtime", "web", "video")),
                "runtime installer or fixtures changed")
        identity = (hashes["installer"], hashes["core"])
        require(versions.setdefault(run["app"], identity) == identity, "app installer or core changed between runs")
        if index > 1:
            require(timestamp(ordered[index - 2][0]["endUtc"]) <= timestamp(run["startUtc"]), "guest runs overlapped")
        groups[run["app"]].append((run, rates))
    original, rewrite = groups["upstream"], groups["rewrite"]
    table = ["| Metric | Original median (range) | Rewrite median (range) | % better | Rewrite process split, median |",
             "|---|---:|---:|---:|---|"]
    for key, label in SANDBOX_STATES.items():
        for metric, description in SANDBOX_METRICS.items():
            old = [sandbox_value(run["states"][key], metric) for run, _ in original]
            new = [sandbox_value(run["states"][key], metric) for run, _ in rewrite]
            split = "not measured"
            if None not in new:
                splits = [{name: 0.0 for name in ("Lively", "Helpers", "WebView2", "mpv", "VLC", "Other")} for _ in rewrite]
                for totals, (run, _) in zip(splits, rewrite):
                    state = run["states"][key]
                    for row in state["processes"]:
                        totals[sandbox_group(row)] += row[metric]
                    if metric == "cpuPercent":
                        totals["Job less attributed CPU"] = state["cpuRemainder"]
                split = ", ".join(f"{name} {statistics.median(row[name] for row in splits):.3f}"
                                  for name in splits[0] if any(row[name] for row in splits) or name in ("Lively", "WebView2", "mpv"))
            table.append(sandbox_row(f"{label} · {description}", old, new, split))
        table.append(sandbox_row(f"{label} · guest CPU (%)",
                                 [r["states"][key]["guestCpuPercent"] for r, _ in original],
                                 [r["states"][key]["guestCpuPercent"] for r, _ in rewrite], lower_is_better=False))
    for key, label in SANDBOX_TIMES.items():
        table.append(sandbox_row(f"{label} (s)", [statistics.median(r["times"][key]) for r, _ in original],
                                 [statistics.median(r["times"][key]) for r, _ in rewrite]))
    for key, label in SANDBOX_SIZES.items():
        table.append(sandbox_row(f"{label} (MiB)", [r["sizes"][key] / 2**20 for r, _ in original],
                                 [r["sizes"][key] / 2**20 for r, _ in rewrite]))
    for key in ("web", "interface"):
        table.append(sandbox_row(f"{SANDBOX_STATES[key]} · rendered FPS", [fps[key] for _, fps in original],
                                 [fps[key] for _, fps in rewrite], lower_is_better=False))
    moving = sum(not run["proof"]["paused"]["frozen"] for run, _ in original)
    if moving:
        table += ["", f"The original kept drawing the web wallpaper while paused in {moving} of {len(original)} runs."]
    return "\n".join(table)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    commands = parser.add_subparsers(dest="command", required=True)
    collection = commands.add_parser("collect", help="measure an already configured core; controls no apps")
    collection.add_argument("--role", choices=["upstream", "rewrite"], required=True)
    collection.add_argument("--pid", type=int, required=True)
    collection.add_argument("--workload", type=pathlib.Path, required=True)
    collection.add_argument("--seconds", type=int, default=120)
    collection.add_argument("--out", type=pathlib.Path, required=True)
    comparison = commands.add_parser("compare", help="compare at least three separately collected alternating pairs")
    comparison.add_argument("reports", type=pathlib.Path, nargs="+")
    comparison.add_argument("--out", type=pathlib.Path, required=True)
    sandbox_run = commands.add_parser("sandbox-validate", help="validate one Windows Sandbox guest result")
    sandbox_run.add_argument("report", type=pathlib.Path)
    sandbox_run.add_argument("--app", choices=["upstream", "rewrite"], required=True)
    for key in ("index", "seconds", "repeats"):
        sandbox_run.add_argument(f"--{key}", type=int, required=True)
    for key in ("installer", "runtime", "video", "web"):
        sandbox_run.add_argument(f"--{key}", type=pathlib.Path, required=True)
    sandbox_suite = commands.add_parser("sandbox-compare", help="validate and summarize six Windows Sandbox runs")
    sandbox_suite.add_argument("reports", type=pathlib.Path, nargs="+")
    args = parser.parse_args()
    try:
        if args.command == "collect":
            with quiet_window() as deadline:
                collect(args, deadline)
        elif args.command == "compare":
            result = compare([json.loads(path.read_text(encoding="utf-8-sig")) for path in args.reports])
            with args.out.open("x", encoding="utf-8") as stream:
                json.dump(result, stream, indent=2)
        elif args.command == "sandbox-validate":
            paths = {key: getattr(args, key) for key in ("installer", "runtime", "video", "web")}
            report = json.loads(args.report.read_text(encoding="utf-8-sig"))
            validate_sandbox(report, args.report.parent, app=args.app, index=args.index, seconds=args.seconds,
                             repeats=args.repeats, paths=paths)
            print(f"Accepted Sandbox run {args.index} ({args.app})")
        else:
            print(sandbox_compare([(json.loads(path.read_text(encoding="utf-8-sig")), path.parent) for path in args.reports]))
    except (ValueError, OSError, subprocess.SubprocessError, KeyError, TypeError) as error:
        parser.exit(1, f"Rejected: {error}\n")


if __name__ == "__main__":
    main()
