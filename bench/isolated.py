"""Measure the rewrite alone, in full isolation. Needs no one at the computer.

It starts its own core with ``--no-desktop``, a throw-away data folder, a private pipe and
virtual displays, drives it through the core's real command path (the words ``Livelycu``
sends, forwarded over the private pipe) and measures process trees with ``measure.ps1``.
It never reads or writes the installed Lively, its data, its startup entry or the desktop
layer, and it only ever stops processes it started. See WHOLE_APP.md.
"""
from __future__ import annotations

import argparse
import contextlib
import datetime as dt
import hashlib
import json
import os
import pathlib
import platform
import shutil
import socket
import struct
import subprocess
import sys
import tempfile
import threading
import time
import uuid
import zlib

ROOT = pathlib.Path(__file__).resolve().parents[1]
BENCH = ROOT / "bench"
SCHEMA = 1
TARGET_PERCENT = 90.0
PORT_PLACEHOLDER = "__BENCH_PORT__"

CORE_NAMES = ("Lively.exe",)
PLAYER_NAMES = ("lively-player-web.exe", "Lively.Player.Web.exe")
MEDIA_NAMES = ("Lively_Player_Media.exe", "Lively.Player.Media.exe")
WATCHDOG_NAMES = ("lively-watchdog.exe", "Lively.Watchdog.exe")
UI_NAMES = ("lively-ui.exe", "Lively.UI.exe")

# Our code, by executable name. Helpers are processes our code starts for its own use.
OURS = {"lively.exe", "lively-player-web.exe", "lively.player.web.exe", "lively-ui.exe", "lively.ui.exe",
        "lively-watchdog.exe", "lively.watchdog.exe", "lively-screensaver.exe",
        "livelycu.exe", *(name.lower() for name in MEDIA_NAMES)}
HELPERS = {"powershell.exe", "pwsh.exe", "conhost.exe", "cmd.exe", "openconsole.exe"}
# Parts we do not control, by group.
THIRD_PARTY = {"webview2": {"msedgewebview2.exe"}, "mpv": {"mpv.exe"}, "vlc": {"vlc.exe"}}
GROUPS = ("ours", "helper", "webview2", "mpv", "vlc", "unknown")
SUM_FIELDS = ("cpuPercent", "privateBytesMeanMiB", "workingSetMeanMiB", "privateMiB", "handlesMean", "threadsMean",
              "gpu3dPercentMean", "gpuPercentMean", "gpuMaxEnginePercentMean", "gpuDedicatedMemoryMeanMiB",
              "ioReadBytes", "ioWriteBytes", "ioOtherBytes", "contextSwitchesPerSecond")


class Unsafe(RuntimeError):
    """The run would touch something that is not ours."""


# ----- safety ------------------------------------------------------------------------------------

def _norm(path) -> str:
    return os.path.normcase(os.path.abspath(os.path.realpath(str(path))))


def inside(path, root) -> bool:
    path, root = _norm(path), _norm(root)
    return path == root or path.startswith(root.rstrip("\\/") + os.sep)


def protected_roots(env=None) -> list[pathlib.Path]:
    """Folders of an installed Lively: upstream's data, the rewrite's own data, packaged apps, installs."""
    env = os.environ if env is None else env
    roots = []
    local = env.get("LOCALAPPDATA")
    if local:
        base = pathlib.Path(local)
        roots += [base / "Lively Wallpaper", base / "Lively Wallpaper Rust", base / "Packages",
                  base / "Programs" / "Lively Wallpaper", base / "Programs" / "Lively Wallpaper Rust"]
    for name in ("ProgramFiles", "ProgramFiles(x86)", "ProgramW6432"):
        if env.get(name):
            roots += [pathlib.Path(env[name]) / "Lively Wallpaper", pathlib.Path(env[name]) / "WindowsApps"]
    return roots


def refuse_protected(path, what, roots=None):
    for root in protected_roots() if roots is None else roots:
        if inside(path, root):
            raise Unsafe(f"{what} is inside a protected Lively folder ({root.name}); refusing to run")


def find_binary(folder: pathlib.Path, names) -> pathlib.Path | None:
    return next((folder / n for n in names if (folder / n).is_file()), None)


def resolve_binaries(build_dir, roots=None) -> dict:
    folder = pathlib.Path(build_dir).resolve()
    refuse_protected(folder, "the build folder", roots)
    core = find_binary(folder, CORE_NAMES)
    player = find_binary(folder, PLAYER_NAMES)
    if core is None or player is None:
        raise Unsafe(f"{folder} needs Lively.exe and the web player (release build)")
    return {"core": core, "player": player, "media": find_binary(folder, MEDIA_NAMES),
            "watchdog": find_binary(folder, WATCHDOG_NAMES), "ui": find_binary(folder, UI_NAMES)}


def check_temp_root(temp_root, roots=None) -> pathlib.Path:
    root = pathlib.Path(temp_root).resolve()
    refuse_protected(root, "the temporary folder", roots)
    return root


def safe_to_delete(path, temp_root) -> bool:
    """Only a folder this tool made, directly below the temp root."""
    path, root = pathlib.Path(path).resolve(), pathlib.Path(temp_root).resolve()
    return _norm(path.parent) == _norm(root) and path.name.startswith("LivelyRust.Isolated.")


# ----- command building --------------------------------------------------------------------------

def new_pipe() -> str:
    return r"\\.\pipe\LivelyRust.Isolated." + uuid.uuid4().hex


def core_arguments(data_dir, pipe, displays_file) -> list[str]:
    """Always private: no desktop attachment, own data, own pipe, virtual displays."""
    return ["--no-desktop", "--data-dir", str(data_dir), "--ipc-pipe", pipe, "--virtual-displays", str(displays_file)]


def forward_arguments(data_dir, pipe, words) -> list[str]:
    """The core forwards these words to the core owning ``pipe``, as ``Livelycu`` would."""
    return ["--no-desktop", "--data-dir", str(data_dir), "--ipc-pipe", pipe, *words]


def command_words(action, *, file=None, monitor=None) -> list[str]:
    words = {"set": ["setwp", "--file", str(file)], "play": ["app", "--play", "true"],
             "pause": ["app", "--play", "false"], "ui": ["app", "--showApp", "true"],
             "shutdown": ["app", "--shutdown", "true"], "close": ["closewp", "--monitor", "-1"]}[action]
    if monitor is not None and action == "set":
        words += ["--monitor", str(monitor)]
    return words


def child_environment(binaries, base=None) -> dict:
    env = {k: v for k, v in (os.environ if base is None else base).items() if not k.upper().startswith("LIVELY_")}
    env["LIVELY_WEB_PLAYER"] = str(binaries["player"])
    if binaries.get("media"):
        env["LIVELY_MEDIA_PLAYER"] = str(binaries["media"])
    if binaries.get("watchdog"):
        env["LIVELY_WATCHDOG"] = str(binaries["watchdog"])
    if binaries.get("ui"):
        env["LIVELY_UI"] = str(binaries["ui"])
    return env


def write_solid_png(path: pathlib.Path, width: int, height: int, rgb=(32, 160, 96)):
    """Write a minimal valid RGB PNG without external image libraries."""
    def chunk(kind: bytes, payload: bytes) -> bytes:
        body = kind + payload
        return struct.pack(">I", len(payload)) + body + struct.pack(">I", zlib.crc32(body) & 0xFFFFFFFF)

    row = b"\x00" + bytes(rgb) * width
    raw = zlib.compress(row * height, level=1)
    ihdr = struct.pack(">IIBBBBB", width, height, 8, 2, 0, 0, 0)
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_bytes(b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", ihdr) + chunk(b"IDAT", raw) + chunk(b"IEND", b""))


def populate_library(wallpapers_dir: pathlib.Path, count: int) -> int:
    """Create ``count`` lightweight valid web wallpapers with thumbnails inside ``wallpapers_dir``."""
    if count < 0 or count > 1000:
        raise Unsafe("library_wallpapers must be 0..1000")
    thumb_bytes = None
    for index in range(1, count + 1):
        folder = wallpapers_dir / f"lib-{index:03d}"
        folder.mkdir(parents=True, exist_ok=True)
        (folder / "index.html").write_text(f"<!doctype html><title>Library {index}</title>", encoding="utf-8")
        thumb = folder / "thumbnail.png"
        if thumb_bytes is None:
            write_solid_png(thumb, 160, 90, (24, 120, 180))
            thumb_bytes = thumb.read_bytes()
        else:
            thumb.write_bytes(thumb_bytes)
        info = {"AppVersion": "2.2.1.0", "Title": f"Library Fixture {index:03d}",
                "Desc": "Bench library item", "Author": "bench", "License": "",
                "Type": 1, "FileName": "index.html", "Thumbnail": "thumbnail.png"}
        (folder / "LivelyInfo.json").write_text(json.dumps(info), encoding="utf-8")
    return count


def prepare_import_source(root: pathlib.Path) -> pathlib.Path:
    """Create a standalone PNG outside ``Library`` to time a real core RPC import."""
    source = root / "import-source" / "bench-import.png"
    write_solid_png(source, 320, 180, (20, 190, 80))
    return source


def display_json(count, width, height, origin) -> list[dict]:
    out = []
    for index in range(1, count + 1):
        rect = f"{origin[0] + (index - 1) * width}, {origin[1]}, {width}, {height}"
        out.append({"Bounds": rect, "WorkingArea": rect, "DeviceId": f"virtual-{index}", "DeviceName": f"virtual-{index}",
                    "DisplayName": f"virtual-{index}", "HMonitor": {"value": 0}, "Index": index,
                    "IsPrimary": index == 1, "isStale": False})
    return out


ARRANGEMENTS = {"per": 0, "span": 1, "duplicate": 2}


def settings_json(library, arrangement) -> dict:
    """No startup entry, no tray, nothing that pauses because someone else is using the machine."""
    return {"IsFirstRun": False, "WallpaperDir": str(library), "Startup": False, "SysTrayIcon": False,
            "ControlPanelOpened": False, "AppFocusPause": 1, "AppFullscreenPause": 1, "BatteryPause": 1,
            "RemoteDesktopPause": 1, "PowerSaveModePause": 1, "AudioOnlyOnDesktop": False,
            "PicturePlayer": 3, "WallpaperArrangement": ARRANGEMENTS[arrangement]}


def measure_arguments(pid, seconds, samples, out, label) -> list[str]:
    return ["pwsh", "-NoProfile", "-NonInteractive", "-File", str(BENCH / "measure.ps1"), "-RootProcessId", str(pid),
            "-Seconds", str(seconds), "-GpuSamples", str(samples), "-Out", str(out), "-Label", label,
            "-AllowTreeChanges"]


def sample_count(seconds, step=5) -> int:
    return max(2, min(seconds, round(seconds / step)))


# ----- process trees and maths ---------------------------------------------------------------------

def descendants(processes, root_pid) -> list[dict]:
    """The root and everything started below it. A child must not be older than its parent (PID reuse)."""
    by_pid = {p["pid"]: p for p in processes}
    if root_pid not in by_pid:
        return []
    found = {root_pid: by_pid[root_pid]}
    while True:
        more = {p["pid"]: p for p in processes if p["pid"] not in found and p["ppid"] in found
                and p.get("created", 0) >= found[p["ppid"]].get("created", 0)}
        if not more:
            return list(found.values())
        found.update(more)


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


def split_rows(rows) -> dict:
    """Sum the per-process rows by group; ``ourCode`` is ours plus helpers, ``notOurs`` is the rest."""
    totals = {g: {"processes": 0, **{f: None for f in SUM_FIELDS}} for g in GROUPS}
    for row in rows:
        total = totals[classify(row.get("name", ""))]
        total["processes"] += 1
        for field in SUM_FIELDS:
            if isinstance(row.get(field), (int, float)):
                total[field] = (total[field] or 0) + row[field]
    def merge(groups):
        merged = {"processes": sum(totals[g]["processes"] for g in groups)}
        for field in SUM_FIELDS:
            values = [totals[g][field] for g in groups if totals[g][field] is not None]
            merged[field] = sum(values) if values else None
        return merged
    return {"groups": totals, "ourCode": merge(("ours", "helper")),
            "notOurs": merge(("webview2", "mpv", "vlc", "unknown")), "all": merge(GROUPS)}


def better_percent(original, rewrite):
    """How much better the rewrite is: 100 means nothing left, 0 equal, negative worse. None if undefined."""
    if not isinstance(original, (int, float)) or not isinstance(rewrite, (int, float)):
        return None
    if original <= 0 or rewrite < 0:
        return None
    return 100.0 * (1.0 - rewrite / original)


def meets_target(percent) -> bool:
    return percent is not None and percent >= TARGET_PERCENT


def summarize(measurement: dict) -> dict:
    rows = measurement.get("byProcess") or []
    split = split_rows(rows)
    keep = ("valid", "invalidReasons", "seconds", "processesMean", "spawnedDuringRun", "exitedDuringRun",
            "systemCpuPercent", "concurrentBuildRunning", "concurrentLivelyRunning", "counterErrors", "gpuAvailable",
            "optionalCounters", "machineNetworkBytesPerSecondMean", "machineDiskBytesPerSecondMean",
            "energyMeterWattsMean", "counterWarnings", "logicalProcessors")
    summary = {k: measurement.get(k) for k in keep}
    summary["processes"] = measurement.get("processes")
    summary["split"] = split
    summary["processTable"] = [{k: r.get(k) for k in ("name", "cpuPercent", "privateBytesMeanMiB", "threadsMean",
                                                     "handlesMean", "gpu3dPercentMean", "startedDuringRun")}
                               for r in rows]
    return summary


def format_table(scenarios: dict, timings: dict) -> str:
    cols = ("cpuPercent", "privateBytesMeanMiB", "gpu3dPercentMean", "gpuDedicatedMemoryMeanMiB", "threadsMean", "handlesMean")
    head = ["scenario", "procs", "CPU %", "private MiB", "GPU3D %", "VRAM MiB", "threads", "handles", "ours CPU %", "not ours CPU %"]
    lines = [head]
    def cell(v, digits=2):
        return "-" if v is None else f"{v:.{digits}f}"
    for name, data in scenarios.items():
        if "split" not in data:
            lines.append([name, "skipped"] + [""] * 8)
            continue
        total = data["split"]["all"]
        lines.append([name, str(total["processes"])] + [cell(total[c]) for c in cols]
                     + [cell(data["split"]["ourCode"]["cpuPercent"]), cell(data["split"]["notOurs"]["cpuPercent"])])
    widths = [max(len(r[i]) for r in lines) for i in range(len(head))]
    out = ["  ".join(c.ljust(w) for c, w in zip(r, widths)) for r in lines]
    out.append("")
    out += [f"{k}: {'-' if v is None else format(v, '.3f') + ' s'}" for k, v in timings.items()]
    return "\n".join(out)


# ----- Windows helpers (not used by the tests) -------------------------------------------------------

def _kernel32():
    import ctypes
    from ctypes import wintypes
    k = ctypes.WinDLL("kernel32", use_last_error=True)
    k.WaitNamedPipeW.argtypes = [wintypes.LPCWSTR, wintypes.DWORD]
    return k


def snapshot_processes() -> list[dict]:
    import ctypes
    from ctypes import wintypes

    class Entry(ctypes.Structure):
        _fields_ = [("dwSize", wintypes.DWORD), ("cntUsage", wintypes.DWORD), ("th32ProcessID", wintypes.DWORD),
                    ("th32DefaultHeapID", ctypes.c_size_t), ("th32ModuleID", wintypes.DWORD),
                    ("cntThreads", wintypes.DWORD), ("th32ParentProcessID", wintypes.DWORD),
                    ("pcPriClassBase", wintypes.LONG), ("dwFlags", wintypes.DWORD), ("szExeFile", wintypes.WCHAR * 260)]

    k = ctypes.WinDLL("kernel32", use_last_error=True)
    k.CreateToolhelp32Snapshot.restype = wintypes.HANDLE
    k.OpenProcess.restype = wintypes.HANDLE
    snap = k.CreateToolhelp32Snapshot(0x2, 0)
    entry = Entry(); entry.dwSize = ctypes.sizeof(Entry)
    out = []
    ok = k.Process32FirstW(snap, ctypes.byref(entry))
    while ok:
        created = 0
        handle = k.OpenProcess(0x1000, False, entry.th32ProcessID)
        if handle:
            times = (wintypes.FILETIME * 4)()
            if k.GetProcessTimes(handle, *[ctypes.byref(times[i]) for i in range(4)]):
                created = (times[0].dwHighDateTime << 32) | times[0].dwLowDateTime
            k.CloseHandle(handle)
        out.append({"pid": entry.th32ProcessID, "ppid": entry.th32ParentProcessID, "name": entry.szExeFile, "created": created})
        ok = k.Process32NextW(snap, ctypes.byref(entry))
    k.CloseHandle(snap)
    return out


def visible_window_pids() -> set[int]:
    import ctypes
    from ctypes import wintypes
    user = ctypes.WinDLL("user32")
    pids = set()
    callback_type = ctypes.WINFUNCTYPE(wintypes.BOOL, wintypes.HWND, wintypes.LPARAM)

    def each(hwnd, _):
        if user.IsWindowVisible(hwnd):
            pid = wintypes.DWORD()
            user.GetWindowThreadProcessId(hwnd, ctypes.byref(pid))
            pids.add(pid.value)
        return True
    user.EnumWindows(callback_type(each), 0)
    return pids


def library_seconds(marker, started_ns, expected_entries):
    """Time to populate the first grid model, including the command that opens the UI."""
    try:
        ready_ns, entries, warnings = map(int, marker.read_text(encoding="ascii").split())
    except (OSError, ValueError):
        return None
    if warnings or entries != expected_entries or not started_ns <= ready_ns <= time.time_ns():
        return None
    return (ready_ns - started_ns) / 1e9


class Run:
    """One isolated core and everything it started. Only its own processes are ever stopped."""

    def __init__(self, args, binaries):
        self.args, self.binaries = args, binaries
        self.temp_root = check_temp_root(tempfile.gettempdir())
        self.data = pathlib.Path(tempfile.mkdtemp(prefix="LivelyRust.Isolated.", dir=self.temp_root))
        self.pipe = new_pipe()
        self.core: subprocess.Popen | None = None
        self.owned: dict[int, int] = {}  # pid -> creation time of processes seen in our tree
        self.kernel = _kernel32()
        self.deadline_hits = 0
        # The bench fixture pages report their first painted frame to this loopback socket.
        self.signal = socket.socket()
        self.signal.bind(("127.0.0.1", 0))
        self.signal.listen(8)
        self.port = self.signal.getsockname()[1]

    # preparation
    def prepare(self):
        library = self.data / "Library"
        wallpapers = library / "wallpapers"
        wallpapers.mkdir(parents=True)
        for name in ("web-a", "web-b"):
            source = pathlib.Path(self.args.wallpaper_a if name == "web-a" and self.args.wallpaper_a else
                                  self.args.wallpaper_b if name == "web-b" and self.args.wallpaper_b else BENCH / "fixtures" / name)
            refuse_protected(source, f"wallpaper source {name}")
            shutil.copytree(source, wallpapers / name)
            page = wallpapers / name / "index.html"
            if page.is_file():
                page.write_text(page.read_text(encoding="utf-8").replace(PORT_PLACEHOLDER, str(self.port)), encoding="utf-8")
        (self.data / "Settings.json").write_text(json.dumps(settings_json(library, self.args.arrangement)), encoding="utf-8")
        displays = self.data / "displays.json"
        displays.write_text(json.dumps(display_json(self.args.displays, self.args.width, self.args.height, self.args.origin)),
                            encoding="utf-8")
        populate_library(wallpapers, self.args.library_wallpapers)
        self.import_source = prepare_import_source(self.data)
        self.displays_file = displays
        self.library = wallpapers
        self.library_root = library

    # control
    def start_core(self) -> float:
        started = time.perf_counter()
        self.core = subprocess.Popen([str(self.binaries["core"]), *core_arguments(self.data, self.pipe, self.displays_file)],
                                     env={**child_environment(self.binaries), "LIVELY_BENCH_LIBRARY": "1"}, stdin=subprocess.DEVNULL,
                                     stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, creationflags=0x08000000)
        deadline = started + 60
        while time.perf_counter() < deadline:  # one bounded wait, only while starting
            if self.core.poll() is not None:
                raise RuntimeError(f"core exited early with code {self.core.returncode}")
            if self.kernel.WaitNamedPipeW(self.pipe, 1):
                return time.perf_counter() - started
            time.sleep(0.005)
        raise RuntimeError("core did not become ready in 60 s")

    def send(self, words, timeout=30) -> float:
        started = time.perf_counter()
        done = subprocess.run([str(self.binaries["core"]), *forward_arguments(self.data, self.pipe, words)],
                              env=child_environment(self.binaries), stdin=subprocess.DEVNULL, capture_output=True,
                              text=True, timeout=timeout, creationflags=0x08000000)
        elapsed = time.perf_counter() - started
        if done.returncode and words[0] == "setwp" and "deadline has elapsed" in (done.stderr or ""):
            # The forwarding client gives up after 5 s while the core is still loading the page; the core goes on.
            self.deadline_hits += 1
            return elapsed
        if done.returncode:
            raise RuntimeError(f"forwarding {words[0]} failed with {done.returncode}: {(done.stderr or done.stdout).strip()[:300]}")
        return elapsed

    def wallpaper_path(self, name):
        return self.library / name

    def wait_first_frame(self, token, timeout=60) -> float | None:
        """Block on the loopback socket until the fixture page says its first frame is painted."""
        deadline = time.perf_counter() + timeout
        while True:
            left = deadline - time.perf_counter()
            if left <= 0 or self.core.poll() is not None:
                return None
            self.signal.settimeout(left)
            try:
                connection, _ = self.signal.accept()
            except OSError:
                return None
            arrived = time.perf_counter()
            with connection:
                connection.settimeout(1)
                try:
                    request = connection.recv(2048).decode("latin-1")
                    connection.sendall(b"HTTP/1.1 204 No Content\r\nAccess-Control-Allow-Origin: *\r\nContent-Length: 0\r\n\r\n")
                except OSError:
                    continue
            if f"first-frame?{token}" in request:
                return arrived

    def timed_set(self, commands, token):
        """Seconds from just before the first command to the page's first frame, and to the last command's return.

        The commands run on a helper thread so the first-frame report is stamped when it arrives, not when
        the command returns."""
        outcome = {}

        def work():
            try:
                for words in commands:
                    self.send(words)
                outcome["returned"] = time.perf_counter()
            except BaseException as error:  # reported by the caller
                outcome["error"] = error
        started = time.perf_counter()
        thread = threading.Thread(target=work, name="bench-send")
        thread.start()
        arrived = self.wait_first_frame(token)
        thread.join()
        if "error" in outcome:
            raise outcome["error"]
        return (None if arrived is None else arrived - started), outcome["returned"] - started

    def tree(self):
        processes = descendants(snapshot_processes(), self.core.pid)
        for p in processes:
            self.owned[p["pid"]] = p["created"]
        return processes

    def measure(self, name, seconds, label) -> dict:
        out = self.data / f"measure-{name}.json"
        subprocess.run(measure_arguments(self.core.pid, seconds, sample_count(seconds), out, f"isolated {label}"),
                       check=True, stdout=subprocess.DEVNULL, timeout=seconds + 180)
        raw = json.loads(out.read_text(encoding="utf-8-sig"))
        self.tree()
        return summarize(raw)

    def wait_ui(self, command_started, timeout=30) -> float | None:
        deadline = time.perf_counter() + timeout
        while time.perf_counter() < deadline:  # bounded; outside any measured window
            ui = [p for p in self.tree() if classify(p["name"]) == "ours" and p["name"].lower() in {n.lower() for n in UI_NAMES}]
            if ui and ui[0]["pid"] in visible_window_pids():
                return time.perf_counter() - command_started
            time.sleep(0.01)
        return None

    def timed_import(self) -> tuple[float, int]:
        """Import a standalone picture outside the library through the core's real ``setwp`` RPC."""
        wptmp = self.library_root / "SaveData" / "wptmp"
        before = {p.name for p in wptmp.iterdir() if p.is_dir()} if wptmp.is_dir() else set()
        elapsed = self.send(command_words("set", file=self.import_source), timeout=30)
        after = {p.name for p in wptmp.iterdir() if p.is_dir() and (p / "LivelyInfo.json").is_file()} if wptmp.is_dir() else set()
        created = len(after - before)
        if created < 1:
            raise RuntimeError("import RPC did not create a library entry in SaveData/wptmp")
        self.send(command_words("close"), timeout=20)
        return elapsed, created

    # cleanup
    def stop(self) -> dict:
        report = {"gracefulShutdown": None, "forceStoppedProcesses": 0}
        if self.core is not None and self.core.poll() is None:
            started = time.perf_counter()
            try:
                self.send(command_words("shutdown"), timeout=20)
                self.core.wait(timeout=15)
                report["gracefulShutdown"] = True
                report["shutdownSeconds"] = time.perf_counter() - started
            except (subprocess.SubprocessError, OSError):
                report["gracefulShutdown"] = False
        if self.core is not None and self.core.poll() is None:
            subprocess.run(["taskkill", "/PID", str(self.core.pid), "/T", "/F"], capture_output=True)
            report["forceStoppedProcesses"] += 1
        # Anything of our tree that outlived the core, matched by PID and creation time so a reused PID is safe.
        time.sleep(2)  # one bounded grace period for helpers that close themselves
        live = {p["pid"]: p for p in snapshot_processes()}
        report["leftOverAfterGrace"] = []
        for pid, created in self.owned.items():
            if pid in live and live[pid]["created"] == created and pid != os.getpid():
                report["leftOverAfterGrace"].append(live[pid]["name"])
                subprocess.run(["taskkill", "/PID", str(pid), "/T", "/F"], capture_output=True)
                report["forceStoppedProcesses"] += 1
        self.signal.close()
        return report

    def sizes(self) -> dict:
        def folder(path):
            return sum(f.stat().st_size for f in pathlib.Path(path).rglob("*") if f.is_file())
        build = self.binaries["core"].parent
        return {"buildFolderBytes": folder(build),
                "executableBytes": {b.name: b.stat().st_size for b in self.binaries.values() if b},
                "profileBytes": folder(self.data) - self.marker_bytes()}

    def marker_bytes(self):
        marker = self.data / "library-ready.txt"
        return marker.stat().st_size if marker.is_file() else 0

    def delete_data(self) -> bool:
        if not safe_to_delete(self.data, self.temp_root):
            raise Unsafe("temporary profile containment check failed; not deleting")
        for attempt in range(20):  # helpers may still be closing their files
            try:
                shutil.rmtree(self.data)
                break
            except OSError:
                if attempt == 19:
                    raise
                time.sleep(0.5)
        return not self.data.exists()


def sha256(path) -> str:
    with open(path, "rb") as stream:
        return hashlib.file_digest(stream, "sha256").hexdigest()


def run(args) -> dict:
    binaries = resolve_binaries(args.build_dir)
    if args.seconds < 10 or args.seconds > 600:
        raise Unsafe("seconds must be 10..600")
    if args.library_wallpapers < 0 or args.library_wallpapers > 1000:
        raise Unsafe("library-wallpapers must be 0..1000")
    result = {"schemaVersion": SCHEMA, "kind": "isolated-rewrite", "createdAt": dt.datetime.now(dt.timezone.utc).isoformat(),
              "machine": {"windows": platform.version(), "logicalProcessors": os.cpu_count()},
              "binaries": {name: {"file": p.name, "sha256": sha256(p)} for name, p in binaries.items() if p},
              "settings": {"displays": args.displays, "size": [args.width, args.height], "arrangement": args.arrangement,
                           "secondsPerScenario": args.seconds, "settleSeconds": args.settle,
                           "libraryWallpapers": args.library_wallpapers + 2,
                           "wallpapers": "bench fixtures" if not (args.wallpaper_a or args.wallpaper_b) else "operator supplied"},
              "scenarios": {}, "timings": {}, "warnings": []}
    state = Run(args, binaries)
    try:
        state.prepare()
        result["timings"]["coreStartToReadySeconds"] = state.start_core()
        time.sleep(args.settle)
        state.tree()
        result["scenarios"]["idle"] = state.measure("idle", args.seconds, "idle, no wallpaper")

        # A no-op command shows what the forwarding process itself costs; it is part of every number below.
        result["timings"]["forwardProcessOverheadSeconds"] = state.send(command_words("play"))
        sends = [command_words("set", file=state.wallpaper_path("web-a"),
                               monitor=None if args.arrangement != "per" else i) for i in range(1, args.displays + 1)]
        if args.arrangement != "per":
            sends = sends[:1]
        frame, returned = state.timed_set(sends, "A")
        result["timings"]["setWallpaperToFirstFrameSeconds"] = frame
        result["timings"]["setCommandReturnSeconds"] = returned
        if frame is None:
            result["warnings"].append("no first-frame report from wallpaper A")
        time.sleep(args.settle)
        result["scenarios"]["playing-web"] = state.measure("playing", args.seconds, "web wallpaper playing")

        switch = [w[:2] + [str(state.wallpaper_path("web-b"))] + w[3:] for w in sends]
        frame, returned = state.timed_set(switch, "B")
        result["timings"]["switchWallpaperToFirstFrameSeconds"] = frame
        result["timings"]["switchCommandReturnSeconds"] = returned
        if frame is None:
            result["warnings"].append("no first-frame report from wallpaper B")
        time.sleep(args.settle)

        state.send(command_words("pause"))
        time.sleep(args.settle)
        result["scenarios"]["paused"] = state.measure("paused", args.seconds, "wallpaper paused")
        state.send(command_words("play"))
        time.sleep(args.settle)

        result["timings"]["libraryOpenSeconds"] = None
        if binaries["ui"] and not args.no_ui:
            ui_started_ns = time.time_ns()
            ui_started = time.perf_counter()
            state.send(command_words("ui"))
            opened = state.wait_ui(ui_started)
            result["timings"]["interfaceOpenSeconds"] = opened
            if opened is None:
                result["warnings"].append("the interface window did not become visible")
            time.sleep(args.settle)
            result["scenarios"]["interface-open"] = state.measure("ui", args.seconds, "interface open, wallpaper playing")
            loaded = library_seconds(state.data / "library-ready.txt", ui_started_ns, args.library_wallpapers + 2)
            if loaded is None:
                result["warnings"].append("no complete library grid with the expected entry count was observed")
            result["timings"]["libraryOpenSeconds"] = loaded
        else:
            result["scenarios"]["interface-open"] = {"skipped": "no interface binary beside the core, or --no-ui"}

        if binaries.get("media"):
            imported_seconds, _ = state.timed_import()
            result["timings"]["importWallpaperSeconds"] = imported_seconds
        else:
            result["timings"]["importWallpaperSeconds"] = None
            result["warnings"].append("no media player binary beside the core; skipped picture import timing")
        result["sizes"] = state.sizes()
        if state.deadline_hits:
            result["warnings"].append(f"the forwarding client's 5 s deadline elapsed {state.deadline_hits} time(s) while the core loaded a wallpaper")
        result["ok"] = True
    except BaseException as error:  # still clean up; record why
        result["ok"] = False
        result["error"] = f"{type(error).__name__}: {error}"
        raise
    finally:
        cleanup = {}
        try:
            cleanup = state.stop()
            result["timings"]["coreShutdownSeconds"] = cleanup.get("shutdownSeconds")
        finally:
            try:
                cleanup["profileDeleted"] = state.delete_data()
            finally:
                result["cleanup"] = cleanup
                result["warnings"] += check_quiet(result)
                write_result(args, result)
    return result


def check_quiet(result) -> list[str]:
    notes = []
    for name, data in result["scenarios"].items():
        if data.get("concurrentLivelyRunning"):
            notes.append(f"{name}: another Lively was running; numbers are not quiet")
        if data.get("concurrentBuildRunning"):
            notes.append(f"{name}: a compiler was running; numbers are not quiet")
        if isinstance(data.get("systemCpuPercent"), (int, float)) and data["systemCpuPercent"] > 25:
            notes.append(f"{name}: whole-machine CPU was {data['systemCpuPercent']:.0f} %")
    return notes


def write_result(args, result):
    out = pathlib.Path(args.out) if args.out else BENCH / "results" / f"isolated-{dt.datetime.now():%Y%m%d-%H%M%S}.json"
    out.parent.mkdir(parents=True, exist_ok=True)
    with out.open("x", encoding="utf-8") as stream:
        json.dump(result, stream, indent=2)
    result["resultFile"] = out.name


def parse(argv=None):
    p = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    p.add_argument("--build-dir", type=pathlib.Path, required=True, help="release folder with Lively.exe and the web player")
    p.add_argument("--seconds", type=int, default=60, help="measured seconds per scenario (10..600)")
    p.add_argument("--settle", type=float, default=5, help="seconds to wait before each measurement")
    p.add_argument("--displays", type=int, default=2)
    p.add_argument("--width", type=int, default=1920)
    p.add_argument("--height", type=int, default=1080)
    p.add_argument("--origin", type=lambda s: tuple(int(v) for v in s.split(",")), default=(0, 0),
                   help="x,y of the first virtual display on the real screen (windows sit at the bottom of the z-order)")
    p.add_argument("--arrangement", choices=sorted(ARRANGEMENTS), default="duplicate")
    p.add_argument("--wallpaper-a", type=pathlib.Path, help="folder used in place of the bench fixture (copied)")
    p.add_argument("--wallpaper-b", type=pathlib.Path)
    p.add_argument("--library-wallpapers", type=int, default=24,
                   help="extra library wallpaper folders with thumbnails created before opening the UI (0..1000)")
    p.add_argument("--no-ui", action="store_true")
    p.add_argument("--out", type=pathlib.Path)
    p.add_argument("--plan", action="store_true", help="print what would run; start nothing")
    return p.parse_args(argv)


def main(argv=None):
    args = parse(argv)
    if sys.platform != "win32":
        sys.exit("Windows only")
    try:
        if args.plan:
            binaries = resolve_binaries(args.build_dir)
            print(json.dumps({"core": core_arguments("<temp>", "<pipe>", "<displays>"),
                              "forward": forward_arguments("<temp>", "<pipe>", command_words("pause")),
                              "binaries": {k: v.name for k, v in binaries.items() if v}}, indent=2))
            return
        result = run(args)
    except Unsafe as error:
        sys.exit(f"Refused: {error}")
    print(format_table(result["scenarios"], result["timings"]))
    for note in result["warnings"]:
        print("warning:", note)
    print("result:", result.get("resultFile"))


if __name__ == "__main__":
    main()
