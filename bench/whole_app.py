"""Check and compare the Windows Sandbox runs of both apps, and write RESULTS.md. See WHOLE_APP.md."""
from __future__ import annotations

import argparse
import csv
import datetime as dt
import hashlib
import json
import math
import pathlib
import statistics
import struct
import subprocess
import sys
import zipfile
import zlib

ROOT = pathlib.Path(__file__).resolve().parents[1]
# Our code, by executable name. Helpers are processes our code starts for its own use.
MEDIA_NAMES = ("Lively_Player_Media.exe", "Lively.Player.Media.exe")
OURS = {"lively.exe", "lively-player-web.exe", "lively.player.web.exe", "lively-ui.exe", "lively.ui.exe",
        "lively-watchdog.exe", "lively.watchdog.exe", "lively-screensaver.exe",
        "livelycu.exe", *(name.lower() for name in MEDIA_NAMES)}
HELPERS = {"powershell.exe", "pwsh.exe", "conhost.exe", "cmd.exe", "openconsole.exe"}
# Parts we do not control, by group.
THIRD_PARTY = {"webview2": {"msedgewebview2.exe"}, "mpv": {"mpv.exe"}, "vlc": {"vlc.exe"}}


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


def classify(name: str) -> str:
    n = name.lower()
    if n in OURS:
        return "ours"
    if n in HELPERS:
        return "helper"
    for group, names in THIRD_PARTY.items():
        if n in names or (group == "vlc" and n.startswith("libvlc")):
            return group
    return "unknown"


def better_percent(original, rewrite):
    """How much better the rewrite is: 100 means nothing left, 0 equal, negative worse. None if undefined."""
    if not isinstance(original, (int, float)) or not isinstance(rewrite, (int, float)):
        return None
    if original <= 0 or rewrite < 0:
        return None
    return 100.0 * (1.0 - rewrite / original)


SANDBOX_ORDER = ("upstream", "rewrite", "rewrite", "upstream", "upstream", "rewrite")
SMOKE_ORDER = ("upstream", "rewrite")
SANDBOX_STATES = {"idle": "Idle", "web": "Web wallpaper playing", "paused": "Web wallpaper paused",
                  "video": "Video playing", "pausedVideo": "Video paused", "picture": "Picture wallpaper",
                  "interface": "Interface open"}
SANDBOX_OPTIONAL_STATES = {"picture"}
SANDBOX_METRICS = {
    "cyclePercent": "CPU from processor cycles (%)", "cpuPercent": "CPU from process times, steps of 15.6 ms (%)",
    "privateMiB": "Private working set (MiB)", "commitMiB": "Commit (MiB)",
    "gpuPercent": "GPU engine sum (%)", "dedicatedMiB": "Dedicated GPU memory (MiB)",
    "sharedMiB": "Shared GPU memory (MiB)", "contextSwitchesPerSecond": "Context switches/s",
    "processes": "Processes", "threads": "Threads", "handles": "Handles",
    "ioReadBytesPerSecond": "Read by the processes, files and pipes, B/s",
    "ioWriteBytesPerSecond": "Written by the processes, files and pipes, B/s",
    "diskReadBytesPerSecond": "Physical disk read B/s", "diskWriteBytesPerSecond": "Physical disk write B/s",
    "networkBytes": "Network bytes per window", "powerWatts": "Physical package power (W)",
}
SANDBOX_REQUIRED = {"cyclePercent", "cpuPercent", "privateMiB", "commitMiB", "processes", "threads", "handles"}
SANDBOX_TIMES = {"command": "Command that does nothing", "ready": "Core to IPC ready", "visible": "Interface to visible", "library": "Interface to filled library",
                 "set": "Set wallpaper to first desktop frame", "switch": "Switch to first desktop frame",
                 "import": "Import to metadata and thumbnail"}
SANDBOX_SIZES = {"installer": "Installer", "installed": "Installed files",
                 "firstRunData": "App data after first background launch", "scenarioData": "App data after scenario"}
# These start with a command, whose own time is taken off: people click, they do not type commands.
SANDBOX_COMMAND_TIMES = ("visible", "library", "set", "switch", "import")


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


PICTURE_TARGET_RGB = (29, 115, 147)
PICTURE_TOLERANCE = 12
PICTURE_MIN_MATCHES = 60


def _paeth(a: int, b: int, c: int) -> int:
    p = a + b - c
    pa, pb, pc = abs(p - a), abs(p - b), abs(p - c)
    if pa <= pb and pa <= pc:
        return a
    return b if pb <= pc else c


def decode_png_rgb(path: pathlib.Path) -> tuple[int, int, int, bytearray]:
    """Decode an 8-bit non-interlaced RGB or RGBA PNG into (width, height, bpp, raw_bytes)."""
    data = path.read_bytes()
    require(data[:8] == b"\x89PNG\r\n\x1a\n", f"invalid PNG signature: {path.name}")
    pos = 8
    width = height = bit_depth = color_type = interlace = 0
    idat = bytearray()
    while pos + 8 <= len(data):
        length, kind = struct.unpack(">I4s", data[pos:pos + 8])
        chunk = data[pos + 8:pos + 8 + length]
        pos += 12 + length
        if kind == b"IHDR":
            width, height, bit_depth, color_type, _comp, _filt, interlace = struct.unpack(">IIBBBBB", chunk)
        elif kind == b"IDAT":
            idat.extend(chunk)
        elif kind == b"IEND":
            break
    require(width > 0 and height > 0 and bit_depth == 8 and color_type in (2, 6) and interlace == 0,
            f"unsupported PNG format in {path.name}")
    bpp = 3 if color_type == 2 else 4
    stride = width * bpp
    raw = zlib.decompress(bytes(idat))
    require(len(raw) == height * (1 + stride), f"corrupt PNG image data in {path.name}")
    out = bytearray(height * stride)
    for y in range(height):
        filt = raw[y * (1 + stride)]
        src_off = y * (1 + stride) + 1
        dst_off = y * stride
        for x in range(stride):
            val = raw[src_off + x]
            a = out[dst_off + x - bpp] if x >= bpp else 0
            b = out[dst_off - stride + x] if y > 0 else 0
            c = out[dst_off - stride + x - bpp] if (y > 0 and x >= bpp) else 0
            if filt == 0:
                out[dst_off + x] = val
            elif filt == 1:
                out[dst_off + x] = (val + a) & 0xFF
            elif filt == 2:
                out[dst_off + x] = (val + b) & 0xFF
            elif filt == 3:
                out[dst_off + x] = (val + ((a + b) >> 1)) & 0xFF
            elif filt == 4:
                out[dst_off + x] = (val + _paeth(a, b, c)) & 0xFF
            else:
                raise Invalid(f"unsupported PNG filter {filt} in {path.name}")
    return width, height, bpp, out


def picture_match_count(path: pathlib.Path, target=PICTURE_TARGET_RGB, tolerance=PICTURE_TOLERANCE) -> int:
    """Count how many of 70 inner-screen sample points match target RGB within tolerance."""
    width, height, bpp, pixels = decode_png_rgb(path)
    stride = width * bpp
    tr, tg, tb = target
    matched = 0
    for row in range(7):
        y = int(height * (0.14 + row * 0.11))
        row_off = y * stride
        for col in range(10):
            x = int(width * (0.16 + col * 0.075))
            off = row_off + x * bpp
            if (abs(pixels[off] - tr) <= tolerance
                    and abs(pixels[off + 1] - tg) <= tolerance
                    and abs(pixels[off + 2] - tb) <= tolerance):
                matched += 1
    return matched


def validate_sandbox(report, directory, *, app=None, index=None, seconds=None, repeats=None, paths=None, smoke=False):
    """Check one guest result and return its frame rates. ``smoke`` accepts only short trial runs."""
    order = SMOKE_ORDER if smoke else SANDBOX_ORDER
    require(report.get("schema") == 2, "result of another harness version")
    require(report.get("smoke") is smoke, f"expected a {'smoke' if smoke else 'full Sandbox'} run")
    require("error" in report and report["error"] is None, f"guest failure: {report.get('error')}")
    require(report["app"] in order and type(report["index"]) is int and 1 <= report["index"] <= len(order),
            "missing Sandbox run identity")
    # A smoke run may be for one app alone.
    require(smoke or order[report["index"] - 1] == report["app"], "run is out of order")
    require(app is None or app == report["app"], "unexpected app")
    require(index is None or index == report["index"], "unexpected run index")
    require(timestamp(report["endUtc"]) > timestamp(report["startUtc"]), "invalid run timestamps")
    env = report["environment"]
    for key in ("width", "height", "logicalProcessors", "seconds", "repeats"):
        require(type(env[key]) is int and env[key] > 0, f"missing or invalid {key}")
    require(smoke or env["seconds"] >= 10 and env["repeats"] >= 3, "under-length measurement protocol")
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
    require(0 < number(report["sizes"]["installedPlugins"], "installedPlugins") < report["sizes"]["installed"],
            "invalid plugin size")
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
    require(proof["pausedVideo"]["frozen"] is True or report["app"] == "upstream", "paused video kept moving")
    require(len(proof["video"]) == 2 and all(len(item) == 96 for item in proof["video"])
            and proof["video"][0] != proof["video"][1], "video frames did not change")
    require(all(proof[f"import{i}"] for i in range(1, env["repeats"] + 1)), "missing imported packages")
    screenshots = {}
    screenshot_names = ["web", "paused-a", "paused-b", "video-a", "video-b", "library"]
    if "picture" in report["states"]:
        screenshot_names.append("picture")
    for name in screenshot_names:
        path = directory / f"{name}.png"
        with path.open("rb") as image:
            header = image.read(24)
        require(header[:8] == b"\x89PNG\r\n\x1a\n" and header[16:24] ==
                env["width"].to_bytes(4, "big") + env["height"].to_bytes(4, "big"), f"invalid screenshot {name}")
        screenshots[name] = fingerprint(path)
    require(screenshots["video-a"] != screenshots["video-b"], "duplicate video screenshots")
    if "picture" in report["states"]:
        matched = picture_match_count(directory / "picture.png")
        require(matched >= PICTURE_MIN_MATCHES,
                f"picture screenshot does not show expected wallpaper ({matched}/70 matched)")
        pic_proof = proof.get("picture")
        if pic_proof is not None:
            require(isinstance(pic_proof, dict)
                    and pic_proof.get("beforeMatches", 0) >= PICTURE_MIN_MATCHES
                    and pic_proof.get("afterMatches", 0) >= PICTURE_MIN_MATCHES,
                    "picture wallpaper was not visibly applied before and after measurement")

    required_states = set(SANDBOX_STATES) - SANDBOX_OPTIONAL_STATES
    actual_states = set(report["states"])
    require(required_states <= actual_states <= set(SANDBOX_STATES), "missing benchmark states")
    for key, state in report["states"].items():
        require(number(state["elapsed"], f"{key} elapsed") >= env["seconds"] * 0.9, f"{key}: short window")
        require(state["samples"] >= 2 and state["jobStartProcesses"] >= 1, f"{key}: missing process samples")
        require(number(state["cpuPercent"], f"{key} CPU") <= 100, f"{key}: invalid job CPU")
        number(state["guestCpuPercent"], f"{key} guest CPU")
        rows = state["processes"]
        require(len({row["pid"] for row in rows}) == len(rows), f"{key}: duplicate PID")
        names = {row["name"].lower() for row in rows}
        require("lively.exe" in names, f"{key}: missing Lively core")
        # The players of the rewrite end by themselves when the core is gone. Upstream needs a watchdog.
        watched = any("watchdog" in name for name in names)
        if report["app"] == "upstream":
            require(watched or key in ("idle", "picture"), f"{key}: missing watchdog during playback")
        else:
            require(not watched, f"{key}: a watchdog runs for a player of our own")
        if key in ("web", "interface", "paused"):
            require("msedgewebview2.exe" in names, f"{key}: missing browser runtime")
        if key in ("video", "pausedVideo"):
            require(names & {"mpv.exe", "lively.player.media.exe"}, f"{key}: missing video player")
        if key == "interface":
            require(any(name.startswith("lively.ui") for name in names), "interface: missing UI process")
        unavailable = state["unavailable"]
        require(isinstance(unavailable, dict) and not SANDBOX_REQUIRED.intersection(unavailable),
                f"{key}: missing required counters")
        require({"powerWatts", "networkBytes"} <= set(unavailable), f"{key}: a Sandbox cannot measure power or network")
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


HOST_METRICS = {"pcWatts": ("host-power.csv", "watts", "Power of the PC's processor, empty desktop included (W)"),
                "vmGpuPercent": ("host-gpu.csv", "gpuPercent", "GPU of the whole Sandbox (%)"),
                "vmVideoMiB": ("host-gpu.csv", "videoMiB", "Video memory of the whole Sandbox (MiB)")}


def host_window(rows, field, window):
    """What the PC recorded during one window, or None. The first second belongs to the time before it.

    The mean, but for power the lower quartile: other programs on the PC only ever add to it, in bursts of
    several seconds that hit some windows and miss others.
    """
    begin, end = timestamp(window["startUtc"]) + dt.timedelta(seconds=1), timestamp(window["endUtc"])
    values = [float(row[field]) for row in rows if row[field] and begin <= timestamp(row["utc"]) <= end]
    if len(values) < 2:
        return None
    return statistics.quantiles(values, n=4, method="inclusive")[0] if field == "watts" else statistics.fmean(values)


def add_host_values(run, directory):
    """Add to each state what the PC measured, less the empty desktop of the same Sandbox.

    Power stays whole, because the rest of the PC changes it more than an app does.
    """
    for metric, (name, field, _) in HOST_METRICS.items():
        rows = []
        if (directory / name).is_file():
            with (directory / name).open(encoding="ascii", newline="") as stream:
                rows = list(csv.DictReader(stream))
        empty = host_window(rows, field, run["baseline"]) if "baseline" in run else None
        if metric == "pcWatts" and empty is not None:
            run["baseline"][metric], empty = empty, 0
        for state in run["states"].values():
            value = host_window(rows, field, state) if empty is not None else None
            state[metric] = None if value is None else value - empty
    return run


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


def matched_runs(runs, smoke=False):
    """Check that the runs belong together. Returns the (report, frame rates) pairs of each app."""
    order = SMOKE_ORDER if smoke else SANDBOX_ORDER
    require(len(runs) == len(order), f"exactly {len(order)} fresh Sandbox runs are required")
    ordered = sorted(runs, key=lambda item: item[0]["index"])
    first = ordered[0][0]
    groups = {"upstream": [], "rewrite": []}
    versions = {}
    for index, (run, directory) in enumerate(ordered, 1):
        rates = validate_sandbox(run, directory, app=order[index - 1], index=index, smoke=smoke)
        require(run["environment"] == first["environment"], "guest configuration or WebView2 version changed")
        hashes = run["fingerprints"]
        require(all(hashes[key] == first["fingerprints"][key] for key in ("runtime", "web", "video")),
                "runtime installer or fixtures changed")
        identity = (hashes["installer"], hashes["core"])
        require(versions.setdefault(run["app"], identity) == identity, "app installer or core changed between runs")
        if index > 1:
            require(timestamp(ordered[index - 2][0]["endUtc"]) <= timestamp(run["startUtc"]), "guest runs overlapped")
        groups[run["app"]].append((run, rates))
    return groups["upstream"], groups["rewrite"]


def sandbox_time(run, key):
    """Median seconds of one run, without the time of the command that started the action."""
    seconds = statistics.median(run["times"][key])
    if key in SANDBOX_COMMAND_TIMES:
        seconds -= statistics.median(run["times"]["command"])
        require(seconds > 0, f"{key}: shorter than the command that started it")
    return seconds


def sandbox_compare(runs, smoke=False):
    """Every measured value of one set of runs."""
    original, rewrite = matched_runs(runs, smoke)
    table = ["Trial run with short windows on a busy PC. These figures are not results.", ""] if smoke else []
    table += ["| Metric | Original median (range) | Rewrite median (range) | % better | Rewrite process split, median |",
             "|---|---:|---:|---:|---|"]
    for key, label in SANDBOX_STATES.items():
        if not all(key in run["states"] for run, _ in original + rewrite):
            continue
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
        for field, (_, _, description) in HOST_METRICS.items():
            power = field == "pcWatts"
            table.append(sandbox_row(f"{label} · {description}" + ("" if power else ", less the empty desktop"),
                                     *([r["states"][key].get(field) for r, _ in group] for group in (original, rewrite)),
                                     lower_is_better=not power))
        for field, description in (("dwmCpuPercent", "CPU of the Windows compositor, outside the app (%)"),
                                   ("guestCpuPercent", "CPU of the whole guest, with the collector (%)")):
            table.append(sandbox_row(f"{label} · {description}", [r["states"][key][field] for r, _ in original],
                                     [r["states"][key][field] for r, _ in rewrite], lower_is_better=False))
    for key, label in SANDBOX_TIMES.items():
        table.append(sandbox_row(f"{label} (s)", [sandbox_time(r, key) for r, _ in original],
                                 [sandbox_time(r, key) for r, _ in rewrite]))
    for key, label in SANDBOX_SIZES.items():
        table.append(sandbox_row(f"{label} (MiB)", [r["sizes"][key] / 2**20 for r, _ in original],
                                 [r["sizes"][key] / 2**20 for r, _ in rewrite]))
    for key in ("web", "interface"):
        table.append(sandbox_row(f"{SANDBOX_STATES[key]} · rendered FPS", [fps[key] for _, fps in original],
                                 [fps[key] for _, fps in rewrite], lower_is_better=False))
    return "\n".join(table + paused_notes(original))


def paused_notes(original):
    notes = []
    for key, name in (("paused", "web wallpaper"), ("pausedVideo", "video")):
        moving = sum(not run["proof"][key]["frozen"] for run, _ in original)
        if moving:
            notes += ["", f"The original kept drawing the {name} while paused in {moving} of {len(original)} runs."]
    return notes


ALL_STATES = tuple(SANDBOX_STATES)
# The lines of RESULTS.md: heading, metric, decimals and the states that say something about it.
REPORT_METRICS = (
    ("CPU, % of the PC", "cyclePercent", 3, ALL_STATES),
    ("CPU with the Windows compositor, % of the PC", "withCompositor", 3, ("web", "video", "interface")),
    ("Memory, MiB", "privateMiB", 1, ALL_STATES),
    ("Memory with what Windows may move to the disk, MiB", "commitMiB", 1, ALL_STATES),
    ("GPU, %", "vmGpuPercent", 2, ALL_STATES[1:]),
    ("Video memory, MiB", "vmVideoMiB", 1, ALL_STATES[1:]),
    ("Thread switches per second (wake-ups)", "contextSwitchesPerSecond", 1, ALL_STATES),
    ("Disk and pipe traffic, KiB/s", ("ioReadBytesPerSecond", "ioWriteBytesPerSecond"), 1, ("idle", "web", "paused")),
    ("Processes", "processes", 0, ("idle", "web", "video", "interface")),
    ("Threads", "threads", 0, ("idle", "web", "video", "interface")),
    ("Handles", "handles", 0, ("idle", "web", "video", "interface")),
)
REPORT_TIMES = {"ready": "Start", "visible": "Open the interface", "library": "Open the interface with a filled library",
                "set": "Show a web wallpaper", "switch": "Switch to a video", "import": "Import a picture",
                "command": "Command line call"}
PENDING = "not measured yet"


def report_row(label, old, new, decimals, parts=(None, None)):
    """``None`` instead of a list: not measured yet. ``None`` in a list: the guest had no such counter."""
    def cell(values):
        if values is None:
            return PENDING
        return "no counter" if None in values else f"{statistics.median(values):.{decimals}f}"
    better = "—"
    if old and new and None not in old + new:
        percent = better_percent(statistics.median(old), statistics.median(new))
        better = "—" if percent is None else f"{percent:.1f}"
    cells = [PENDING if new is None and part is None else "—" if part is None else f"{statistics.median(part):.{decimals}f}"
             for part in parts]
    return f"| {label} | {cell(old)} | {cell(new)} | {better} | {cells[0]} | {cells[1]} |"


def report_metric(run, state, fields):
    """(all, our code, other parts) of one run. Only named third-party programs count as other parts."""
    name, state = state, run["states"][state]
    if fields in HOST_METRICS:
        return state.get(fields), None, None
    if fields == "withCompositor":
        # The compositor works for the app, but belongs to neither side. It makes the colours of a video.
        total, ours, other = report_metric(run, name, "cyclePercent")
        return (None, None, None) if state["dwmCpuPercent"] is None else (total + state["dwmCpuPercent"], ours, other)
    fields = (fields,) if isinstance(fields, str) else fields
    if any(field in state["unavailable"] for field in fields):
        return None, None, None
    total = sum(sandbox_value(state, field) for field in fields)
    if "cyclePercent" in fields:
        # Processes that came and went between two samples are only in the job's own time.
        total += max(0, state["cpuRemainder"])
    other = sum(row[field] for field in fields for row in state["processes"]
                if classify(row["name"]) in ("webview2", "mpv", "vlc"))
    scale = 1024 if fields[0].startswith("io") else 1
    return total / scale, max(0, total - other) / scale, other / scale


def power_table(original, rewrite):
    """The processor's power in each state. No percentages: most of it belongs to other programs."""
    def cell(group, state):
        values = [(run["states"].get(state) or run.get("baseline", {})).get("pcWatts") for run, _ in group]
        return "no counter" if None in values else f"{statistics.median(values):.0f} ({min(values):.0f}–{max(values):.0f})"
    return ["", "## Power", "",
            "What the PC's whole processor draws in watts, median and range of the runs. The meter counts every program",
            "on the PC, and bursts of other programs reach 80 W. The table therefore takes the lower quartile of each",
            "state, which leaves the bursts out for both apps. Differences inside the ranges say nothing.", "",
            "| State | Original | Rewrite |", "|---|---:|---:|"] + [
            f"| {label} | {cell(original, state)} | {cell(rewrite, state)} |"
            for state, label in {None: "Empty desktop", **SANDBOX_STATES}.items()]


def offered(package):
    """How many wallpapers the rewrite's library offers to download, and their size together."""
    listed = json.loads((package / "bundle/wallpapers/download.json").read_text(encoding="utf-8"))["wallpapers"]
    return len(listed), sum(wallpaper["size"] for wallpaper in listed)


def results_page(sizes, offers, runs=None):
    """RESULTS.md. ``sizes`` are one run of each app; file sizes do not depend on the load of the PC."""
    original, rewrite = matched_runs(runs) if runs else (None, None)
    if runs:
        sizes = original[0][0], rewrite[0][0]
    old_sizes, new_sizes = (run["sizes"] for run in sizes)
    lines = ["# Results", "",
             "Lively Wallpaper 2.2.1.0 against the rewrite. Generated by `whole_app.py sandbox-report`; do not edit.",
             "How it is measured: [WHOLE_APP.md](WHOLE_APP.md).", ""]
    if runs:
        env = original[0][0]["environment"]
        lines += [f"Medians of {len(original)} fresh Windows Sandbox runs per app, {env['seconds']} s per state, "
                  f"{env['width']}×{env['height']}, {env['logicalProcessors']} processors, WebView2 {env['webViewVersion']}."]
    else:
        lines += ["Only the sizes are measured so far. The full run needs a quiet PC."]
    lines += ["Goal: at least 90 % better in every line. \"Our code\" and \"other parts\" split the rewrite's value.",
              "Other parts are WebView2, and mpv or VLC where a wallpaper uses them; this project does not control them.", "",
              "| Line | Original | Rewrite | % better | Our code | Other parts |", "|---|---:|---:|---:|---:|---:|"]
    for heading, fields, decimals, states in REPORT_METRICS:
        for state in states:
            old = new = None
            parts = (None, None)
            if runs and all(state in run["states"] for run, _ in original + rewrite):
                old = [report_metric(run, state, fields)[0] for run, _ in original]
                new, *parts = zip(*(report_metric(run, state, fields) for run, _ in rewrite))
                old, new = list(old), list(new)
                parts = [None if None in part else part for part in parts]
            elif runs and state in SANDBOX_OPTIONAL_STATES:
                continue
            lines.append(report_row(f"{heading}: {SANDBOX_STATES[state].lower()}", old, new, decimals, parts))
    for key, label in REPORT_TIMES.items():
        old, new = ([sandbox_time(run, key) for run, _ in group] if runs else None for group in (original, rewrite))
        lines.append(report_row(f"{label}, s", old, new, 2))
    mib = 2**20
    plugins = new_sizes["installedPlugins"] / mib
    count, download = offers
    for label, old, new, parts in (
            ("Installer, MiB", old_sizes["installer"], new_sizes["installer"], (None, None)),
            ("Installed files, MiB", old_sizes["installed"], new_sizes["installed"],
             ([new_sizes["installed"] / mib - plugins], [plugins])),
            ("App data after the first start, MiB", old_sizes["firstRunData"], new_sizes["firstRunData"],
             (None, None))):
        lines.append(report_row(label, [old / mib], [new / mib], 1, parts))
    lines += ["", "GPU and video memory are measured from outside for the whole Sandbox, because it cannot see them itself.",
              "The empty desktop is taken off, and no process split exists.", "",
              "The network cannot be measured, because the Sandbox runs without one.", "",
              f"The original installs all its wallpapers. The rewrite installs three, and its library offers the other {count}:",
              f"each is downloaded when it is asked for, {download / mib:.1f} MiB if all of them are."]
    if runs:
        rates = {key: [statistics.median(fps[key] for _, fps in group) for group in (original, rewrite)]
                 for key in ("web", "interface")}
        lines += ["", "Frames per second of the web wallpaper, original and rewrite: " +
                  ", ".join(f"{old:.0f} and {new:.0f} ({SANDBOX_STATES[key].lower()})" for key, (old, new) in rates.items()) + "."]
        lines += paused_notes(original)
        lines += power_table(original, rewrite)
    return "\n".join(lines) + "\n"


def machines_compare(folder):
    """Compare both apps on each rented computer of .github/workflows/benchmark.yml.

    The computers differ, so each one gives its own percentage and the table shows their median.
    """
    machines, notes = [], []
    for place in sorted(path for path in folder.iterdir() if path.is_dir()):
        pair = {}
        for app in SMOKE_ORDER:
            try:
                run = json.loads((place / app / "results.json").read_text(encoding="utf-8-sig"))
                validate_sandbox(run, place / app, app=app, smoke=True)
                pair[app] = run
            except (ValueError, OSError, KeyError, TypeError) as error:
                notes.append(f"- Computer {place.name}, {app}: {type(error).__name__}: {error}")
        if len(pair) == 2:
            machines.append((pair["upstream"], pair["rewrite"]))
    require(machines, "no computer measured both apps:\n" + "\n".join(notes))

    def row(label, value, decimals):
        old, new = ([value(pair[side]) for pair in machines] for side in (0, 1))
        if None in old + new:
            return None
        better = [better_percent(a, b) for a, b in zip(old, new)]
        better = [value for value in better if value is not None]
        cells = f"{statistics.median(old):.{decimals}f} | {statistics.median(new):.{decimals}f}"
        spread = f"{statistics.median(better):.1f} | {min(better):.1f} to {max(better):.1f}" if better else "— | —"
        return f"| {label} | {cells} | {spread} |"

    lines = [f"Both apps on {len(machines)} rented computers without a graphics card. These figures show which change",
             "helps. They are no results: see bench/RESULTS.md.", "",
             "| | Original | Rewrite | % better | Range |", "|---|---:|---:|---:|---:|"]
    rows = []
    for heading, metric, decimals, states in REPORT_METRICS:
        if metric not in HOST_METRICS:
            rows += [row(f"{heading} · {SANDBOX_STATES[state]}",
                         lambda run, state=state, metric=metric: report_metric(run, state, metric)[0], decimals)
                     for state in states]
    rows += [row(f"{label}, s", lambda run, key=key: sandbox_time(run, key), 3) for key, label in REPORT_TIMES.items()]
    rows += [row(f"{label}, MiB", lambda run, key=key: run["sizes"][key] / 2**20, 1) for key, label in SANDBOX_SIZES.items()]
    return "\n".join(lines + [line for line in rows if line] + ([""] + notes if notes else []))


def load_runs(paths):
    return [(add_host_values(json.loads(path.read_text(encoding="utf-8-sig")), path.parent), path.parent) for path in paths]


def main():
    sys.stdout.reconfigure(encoding="utf-8")
    parser = argparse.ArgumentParser(description=__doc__)
    commands = parser.add_subparsers(dest="command", required=True)
    sandbox_run = commands.add_parser("sandbox-validate", help="validate one Windows Sandbox guest result")
    sandbox_run.add_argument("report", type=pathlib.Path)
    sandbox_run.add_argument("--app", choices=["upstream", "rewrite"], required=True)
    for key in ("index", "seconds", "repeats"):
        sandbox_run.add_argument(f"--{key}", type=int, required=True)
    for key in ("installer", "runtime", "video", "web"):
        sandbox_run.add_argument(f"--{key}", type=pathlib.Path, required=True)
    sandbox_suite = commands.add_parser("sandbox-compare", help="validate and summarize six Windows Sandbox runs")
    sandbox_suite.add_argument("reports", type=pathlib.Path, nargs="+")
    for command in (sandbox_run, sandbox_suite):
        command.add_argument("--smoke", action="store_true", help="short trial runs, which are never results")
    machines = commands.add_parser("machines-compare", help="summarize the runs on rented computers")
    machines.add_argument("folder", type=pathlib.Path)
    page = commands.add_parser("sandbox-report", help="write RESULTS.md")
    page.add_argument("--sizes", type=pathlib.Path, nargs=2, required=True, metavar=("ORIGINAL", "REWRITE"),
                      help="results.json of one run of each app; a smoke run is enough")
    page.add_argument("--package", type=pathlib.Path, required=True, help="staged rewrite, for its list of wallpapers to download")
    page.add_argument("--runs", type=pathlib.Path, nargs=6, help="results.json of a complete comparison")
    page.add_argument("--out", type=pathlib.Path, default=ROOT / "bench/RESULTS.md")
    args = parser.parse_args()
    try:
        if args.command == "sandbox-validate":
            paths = {key: getattr(args, key) for key in ("installer", "runtime", "video", "web")}
            report = json.loads(args.report.read_text(encoding="utf-8-sig"))
            validate_sandbox(report, args.report.parent, app=args.app, index=args.index, seconds=args.seconds,
                             repeats=args.repeats, paths=paths, smoke=args.smoke)
            print(f"Accepted Sandbox run {args.index} ({args.app})")
        elif args.command == "sandbox-compare":
            print(sandbox_compare(load_runs(args.reports), args.smoke))
        elif args.command == "machines-compare":
            print(machines_compare(args.folder))
        else:
            sizes = load_runs(args.sizes)
            for (run, directory), app in zip(sizes, SMOKE_ORDER):
                validate_sandbox(run, directory, app=app, smoke=run["smoke"])
            args.out.write_text(results_page([run for run, _ in sizes], offered(args.package),
                                             load_runs(args.runs) if args.runs else None), encoding="utf-8", newline="\n")
    except (ValueError, OSError, subprocess.SubprocessError, KeyError, TypeError) as error:
        parser.exit(1, f"Rejected: {error}\n")


if __name__ == "__main__":
    main()
