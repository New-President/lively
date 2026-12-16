"""Player-only synthetic benchmarks. Never builds or changes the installed wallpaper."""
import argparse
import ctypes
from ctypes import wintypes
import hashlib
import json
import math
import os
import pathlib
import queue
import shutil
import struct
import subprocess
import tempfile
import threading
import time
import uuid
import zlib

ROOT = pathlib.Path(__file__).resolve().parents[2]
P = argparse.ArgumentParser()
P.add_argument('--perf-stage', choices=['screen', 'repeat', 'covered', 'raster-mirror', 'raster-shared'])
P.add_argument('--perf-selected', default='')
P.add_argument('--seconds', type=int, default=45)
P.add_argument('--settle', type=int, default=5)
P.add_argument('--window', choices=['1', '2', 'all'], default='1')
P.add_argument('--selected', default='shared-native')
P.add_argument('--smoke', action='store_true')
P.add_argument('--only', default='')
P.add_argument('--repeats', type=int, default=3)
P.add_argument('--plan', action='store_true')
P.add_argument('--max-minutes', type=float)
P.add_argument('--require-quiet', action='store_true', help='Reject compiler contention, including during smoke runs')
P.add_argument('--include-mirror', '--include-unverified-mirror', action='store_true', dest='include_mirror', help='Opt-in mirror runs with native PrintWindow verification; DWM work runs outside player tree')
P.add_argument('--quiet-lock', action='store_true', help='Hold bench/QUIET for this session (at most 20 minutes) and wait for running builds to end')
P.add_argument('--stop-file', type=pathlib.Path, default=ROOT / 'bench/STOP-WEB')
P.add_argument('--exe', type=pathlib.Path, default=ROOT / 'target-lively-player-web/release/lively-player-web.exe')
A = P.parse_args()
if A.seconds < 3 or A.settle < 0 or A.repeats < 1 or (A.max_minutes is not None and (not math.isfinite(A.max_minutes) or A.max_minutes <= 0)):
    P.error('seconds must be >= 3, settle >= 0, repeats >= 1 and max-minutes > 0')
MAX_MINUTES = min(A.max_minutes or (30 if A.window == '2' else 45), 45)
DEADLINE = time.monotonic() + 60 * MAX_MINUTES
LIB = pathlib.Path(os.environ['LOCALAPPDATA']) / 'Lively Wallpaper/Library/wallpapers'
OUT = ROOT / 'bench/results'
SESSION = time.strftime('%Y%m%d-%H%M%S') + '-' + uuid.uuid4().hex[:8]


class Stopped(Exception):
    pass


def stopped():
    if A.stop_file.exists():
        raise Stopped(str(A.stop_file))
    if time.monotonic() > DEADLINE:
        raise Stopped('window time limit')


def pause(seconds):
    end = time.monotonic() + seconds
    while time.monotonic() < end:
        stopped()
        time.sleep(min(.1, max(0, end - time.monotonic())))


class _UNICODE_STRING(ctypes.Structure):
    _fields_ = [('Length', wintypes.USHORT), ('MaximumLength', wintypes.USHORT), ('Buffer', ctypes.c_void_p)]


class _PROCESS_HEAD(ctypes.Structure):
    """Documented start of SYSTEM_PROCESS_INFORMATION, up to the parent id."""
    _fields_ = [('NextEntryOffset', wintypes.ULONG), ('NumberOfThreads', wintypes.ULONG),
                ('Reserved', ctypes.c_longlong * 3), ('CreateTime', ctypes.c_longlong),
                ('UserTime', ctypes.c_longlong), ('KernelTime', ctypes.c_longlong),
                ('ImageName', _UNICODE_STRING), ('BasePriority', ctypes.c_long), ('ProcessId', ctypes.c_void_p), ('ParentId', ctypes.c_void_p)]


def process_table():
    """CPU seconds used so far by every process. Needs no access to the processes themselves."""
    size = 1 << 20
    while True:
        buffer = ctypes.create_string_buffer(size)
        needed = wintypes.ULONG()
        status = ctypes.windll.ntdll.NtQuerySystemInformation(5, buffer, size, ctypes.byref(needed)) & 0xffffffff
        if status != 0xC0000004:
            break
        size = needed.value + (1 << 18)
    if status:
        raise RuntimeError(f'NtQuerySystemInformation failed: {status:#x}')
    rows, offset = {}, 0
    while True:
        row = _PROCESS_HEAD.from_buffer(buffer, offset)
        name = ctypes.wstring_at(row.ImageName.Buffer, row.ImageName.Length // 2).lower() if row.ImageName.Buffer else ''
        rows[row.ProcessId or 0] = (name, row.ParentId or 0, row.CreateTime, (row.UserTime + row.KernelTime) / 1e7)
        if not row.NextEntryOffset:
            return {'time': time.perf_counter(), 'rows': rows}
        offset += row.NextEntryOffset


def percent_of(before, after, pids, what):
    """CPU percent of the whole machine used by these processes between two tables."""
    used = 0
    for pid in pids:
        old, new = before['rows'][pid], after['rows'].get(pid)
        if new is None or new[2] != old[2]:
            raise RuntimeError(f'{what} changed during the measurement')
        used += new[3] - old[3]
    return 100 * used / (after['time'] - before['time']) / os.cpu_count()


def named(table, name):
    return [pid for pid, row in table['rows'].items() if row[0] == name]


def upstream_tree(table):
    """The user's installed Lively with all its players and browsers; never our own processes."""
    owned = set(named(table, 'lively.exe'))
    while True:
        more = {pid for pid, row in table['rows'].items() if row[1] in owned and pid not in owned
                and row[2] >= table['rows'][row[1]][2]}
        if not more:
            return sorted(owned)
        owned |= more


class _RECT(ctypes.Structure):
    _fields_ = [('left', ctypes.c_long), ('top', ctypes.c_long), ('right', ctypes.c_long), ('bottom', ctypes.c_long)]


class _MONITORINFOEXW(ctypes.Structure):
    _fields_ = [
        ('cbSize', wintypes.DWORD),
        ('rcMonitor', _RECT),
        ('rcWork', _RECT),
        ('dwFlags', wintypes.DWORD),
        ('szDevice', wintypes.WCHAR * 32),
    ]


class _BITMAPINFOHEADER(ctypes.Structure):
    _fields_ = [
        ('biSize', wintypes.DWORD),
        ('biWidth', ctypes.c_long),
        ('biHeight', ctypes.c_long),
        ('biPlanes', wintypes.WORD),
        ('biBitCount', wintypes.WORD),
        ('biCompression', wintypes.DWORD),
        ('biSizeImage', wintypes.DWORD),
        ('biXPelsPerMeter', ctypes.c_long),
        ('biYPelsPerMeter', ctypes.c_long),
        ('biClrUsed', wintypes.DWORD),
        ('biClrImportant', wintypes.DWORD),
    ]


class _BITMAPINFO(ctypes.Structure):
    _fields_ = [('bmiHeader', _BITMAPINFOHEADER), ('bmiColors', wintypes.DWORD * 3)]


def enable_dpi_awareness():
    user32 = ctypes.windll.user32
    try:
        user32.SetProcessDpiAwarenessContext.argtypes = [ctypes.c_void_p]
        user32.SetProcessDpiAwarenessContext.restype = wintypes.BOOL
        user32.SetProcessDpiAwarenessContext(ctypes.c_void_p(-4))
    except AttributeError:
        pass


def discover_monitors():
    enable_dpi_awareness()
    user32 = ctypes.windll.user32
    shcore = ctypes.windll.shcore
    monitors = []
    MONITORENUMPROC = ctypes.WINFUNCTYPE(wintypes.BOOL, ctypes.c_void_p, ctypes.c_void_p, ctypes.POINTER(_RECT), ctypes.c_ssize_t)

    def callback(hmonitor, _hdc, _lprc, _data):
        info = _MONITORINFOEXW()
        info.cbSize = ctypes.sizeof(_MONITORINFOEXW)
        if not user32.GetMonitorInfoW(ctypes.c_void_p(hmonitor), ctypes.byref(info)):
            return True
        dx, dy = ctypes.c_uint(96), ctypes.c_uint(96)
        try:
            shcore.GetDpiForMonitor(ctypes.c_void_p(hmonitor), 0, ctypes.byref(dx), ctypes.byref(dy))
        except Exception:
            pass
        rc = info.rcMonitor
        w, h = int(rc.right - rc.left), int(rc.bottom - rc.top)
        if w > 0 and h > 0:
            monitors.append({
                'deviceName': info.szDevice,
                'left': int(rc.left),
                'top': int(rc.top),
                'width': w,
                'height': h,
                'dpi': [int(dx.value or 96), int(dy.value or 96)],
                'isPrimary': bool(info.dwFlags & 1),
            })
        return True

    proc = MONITORENUMPROC(callback)
    user32.EnumDisplayMonitors(None, None, proc, 0)
    monitors.sort(key=lambda m: (not m['isPrimary'], m['left'], m['top']))
    return monitors


def move_window_noactivate(hwnd, x, y):
    ctypes.windll.user32.SetWindowPos(ctypes.c_void_p(hwnd), None, int(x), int(y), 0, 0, 0x0001 | 0x0004 | 0x0010)


def _write_png_bgra(path, width, height, bgra):
    stride = width * 4
    opaque = b'\xff' * width
    raw = bytearray()
    for row in range(height):
        raw.append(0)
        off = row * stride
        chunk = bytearray(bgra[off:off + stride])
        chunk[0::4], chunk[2::4], chunk[3::4] = bgra[off + 2:off + stride:4], bgra[off:off + stride:4], opaque
        raw.extend(chunk)
    compressed = zlib.compress(bytes(raw), level=6)

    def png_chunk(kind, payload):
        return struct.pack('>I', len(payload)) + kind + payload + struct.pack('>I', zlib.crc32(kind + payload) & 0xFFFFFFFF)

    ihdr = struct.pack('>IIBBBBB', width, height, 8, 6, 0, 0, 0)
    data = b'\x89PNG\r\n\x1a\n' + png_chunk(b'IHDR', ihdr) + png_chunk(b'IDAT', compressed) + png_chunk(b'IEND', b'')
    path.write_bytes(data)
    return hashlib.sha256(data).hexdigest()


def capture_hwnd_native(hwnd, path):
    user32 = ctypes.windll.user32
    gdi32 = ctypes.windll.gdi32
    try:
        ctypes.windll.dwmapi.DwmFlush()
    except Exception:
        pass
    win_rect = _RECT()
    client_rect = _RECT()
    if not user32.GetWindowRect(ctypes.c_void_p(hwnd), ctypes.byref(win_rect)):
        raise RuntimeError(f'GetWindowRect failed for hwnd {hwnd}')
    if not user32.GetClientRect(ctypes.c_void_p(hwnd), ctypes.byref(client_rect)):
        raise RuntimeError(f'GetClientRect failed for hwnd {hwnd}')
    w = int(client_rect.right - client_rect.left)
    h = int(client_rect.bottom - client_rect.top)
    if w <= 0 or h <= 0:
        raise RuntimeError(f'invalid client rect {w}x{h} for hwnd {hwnd}')
    dpi = 96
    try:
        dpi = int(user32.GetDpiForWindow(ctypes.c_void_p(hwnd)) or 96)
    except AttributeError:
        pass
    screen_dc = user32.GetDC(None)
    mem_dc = gdi32.CreateCompatibleDC(screen_dc)
    bmi = _BITMAPINFO()
    bmi.bmiHeader.biSize = ctypes.sizeof(_BITMAPINFOHEADER)
    bmi.bmiHeader.biWidth = w
    bmi.bmiHeader.biHeight = -h
    bmi.bmiHeader.biPlanes = 1
    bmi.bmiHeader.biBitCount = 32
    bmi.bmiHeader.biCompression = 0
    bits = ctypes.c_void_p()
    hbmp = gdi32.CreateDIBSection(mem_dc, ctypes.byref(bmi), 0, ctypes.byref(bits), None, 0)
    if not hbmp or not bits.value:
        gdi32.DeleteDC(mem_dc)
        user32.ReleaseDC(None, screen_dc)
        raise RuntimeError('CreateDIBSection failed')
    old = gdi32.SelectObject(mem_dc, hbmp)
    try:
        if not user32.PrintWindow(ctypes.c_void_p(hwnd), mem_dc, 2):  # PW_RENDERFULLCONTENT
            raise RuntimeError(f'PrintWindow(PW_RENDERFULLCONTENT) failed for hwnd {hwnd}')
        gdi32.GdiFlush()
        bgra = ctypes.string_at(bits.value, w * h * 4)
    finally:
        gdi32.SelectObject(mem_dc, old)
        gdi32.DeleteObject(hbmp)
        gdi32.DeleteDC(mem_dc)
        user32.ReleaseDC(None, screen_dc)
    first = bgra[:3]
    non_uniform = any(bgra[i:i + 3] != first for i in range(4, len(bgra), max(4, (len(bgra) // 4096) * 4)))
    sha = _write_png_bgra(path, w, h, bgra)
    return {
        'width': w,
        'height': h,
        'bgra': bgra,
        'sha256': sha,
        'nonUniform': non_uniform,
        'windowRect': {
            'left': int(win_rect.left),
            'top': int(win_rect.top),
            'width': int(win_rect.right - win_rect.left),
            'height': int(win_rect.bottom - win_rect.top),
        },
        'dpi': [dpi, dpi],
    }


def image_mean_abs_diff(w1, h1, bgra1, w2, h2, bgra2, cols=32, rows=18):
    total = 0.0
    for gy in range(rows):
        y1 = min(h1 - 1, int((gy + 0.5) * h1 / rows))
        y2 = min(h2 - 1, int((gy + 0.5) * h2 / rows))
        for gx in range(cols):
            x1 = min(w1 - 1, int((gx + 0.5) * w1 / cols))
            x2 = min(w2 - 1, int((gx + 0.5) * w2 / cols))
            i1 = (y1 * w1 + x1) * 4
            i2 = (y2 * w2 + x2) * 4
            total += (abs(bgra1[i1] - bgra2[i2]) + abs(bgra1[i1 + 1] - bgra2[i2 + 1]) + abs(bgra1[i1 + 2] - bgra2[i2 + 2])) / 3.0
    return total / (cols * rows)


class Host:
    def __init__(self):
        self.p = subprocess.Popen([str(A.exe.resolve()), '--multi'], stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True, encoding='utf-8')
        self.q = queue.Queue()
        self.lock = threading.Lock()
        threading.Thread(target=self.read, daemon=True).start()

    def read(self):
        for line in self.p.stdout:
            try:
                self.q.put(json.loads(line))
            except ValueError:
                self.q.put({'msg': {'Category': 1, 'error': 'invalid host JSON: ' + line}})

    def send(self, **value):
        stopped()
        with self.lock:
            self.p.stdin.write(json.dumps(value) + '\n')
            self.p.stdin.flush()

    def receive(self, predicate, timeout=60, allow_error=False):
        end = time.monotonic() + timeout
        while time.monotonic() < end:
            stopped()
            try:
                value = self.q.get(timeout=.1)
            except queue.Empty:
                if self.p.poll() is not None:
                    raise RuntimeError('player exited')
                continue
            if value.get('msg', {}).get('Category') == 1:
                if allow_error:
                    return value
                raise RuntimeError(value)
            if predicate(value):
                return value
        raise TimeoutError('player reply')

    def wait(self, kind, id='a'):
        value = self.receive(lambda v: v.get('id') == id and v.get('msg', {}).get('Type') == kind)
        if kind in [2, 3] and not value['msg']['Success']:
            raise RuntimeError(value)
        return value

    def cdp(self, method, params, id='a', allow_error=False):
        self.send(id=id, devtools=method, params=params)
        return self.receive(lambda v: v.get('id') == id and v.get('msg', {}).get('devtools') == method, allow_error=allow_error)

    def evaluate(self, expression, id='a'):
        reply = self.cdp('Runtime.evaluate', {'expression': expression, 'returnByValue': True}, id)
        result = reply['msg']['result']
        if result.get('exceptionDetails'):
            raise RuntimeError(result['exceptionDetails'])
        return result['result']['value']

    def state(self, id):
        return self.evaluate('({frames:window.__livelyBenchFrames,nativeRequests:window.__livelyBenchNativeRequests,milliseconds:performance.now(),inputs:window.__livelyBenchInputs})', id)

    def capture(self, id, path):
        self.send(id=id, msg={'Type': 6, 'Format': 1, 'FilePath': str(path)})
        reply = self.wait(3, id)
        if not reply['msg'].get('NonUniform'):
            raise RuntimeError(f'blank/uniform screenshot: {path}')
        return hashlib.sha256(path.read_bytes()).hexdigest()

    def close(self):
        try:
            self.p.stdin.close()
        except (BrokenPipeError, OSError):
            pass
        try:
            self.p.wait(timeout=15)
        except subprocess.TimeoutExpired:
            subprocess.run(['taskkill', '/PID', str(self.p.pid), '/T', '/F'], capture_output=True)


class Feed:
    """Deterministic inputs only for requested subscriptions; acquisition is excluded."""
    def __init__(self, host, ids, arguments):
        self.host, self.ids = host, ids
        tokens = arguments.split()
        self.system = '--system-information' in tokens
        self.audio = '--audio' in tokens
        self.done = threading.Event()
        self.error = None
        self.thread = threading.Thread(target=self.run, daemon=True)

    def start(self):
        for id in self.ids:
            names = (['livelySystemInformation'] if self.system else []) + (['livelyAudioListener'] if self.audio else [])
            script = '''(()=>{window.__livelyBenchInputs={};for(const name of NAMES){const original=window[name];if(typeof original!=='function')throw Error('Missing callback '+name);window.__livelyBenchInputs[name]=0;window[name]=function(){++window.__livelyBenchInputs[name];return original.apply(this,arguments)}}return true})()'''.replace('NAMES', json.dumps(names))
            self.host.evaluate(script, id)
        self.thread.start()

    def run(self):
        start = time.monotonic()
        last_system = last_audio = -1
        try:
            while not self.done.is_set():
                elapsed = time.monotonic() - start
                tick = int(elapsed)
                if self.system and tick != last_system:
                    info = {'NameCpu': 'Synthetic CPU', 'NameGpu': 'Synthetic GPU', 'NameNetCard': 'Synthetic Network',
                            'CurrentCpu': 10 + (tick * 7) % 65, 'CurrentGpu3D': 5 + (tick * 3) % 55,
                            'CurrentRamAvail': 8192 + (tick * 137) % 4096, 'TotalRam': 32768,
                            'CurrentNetDown': 100000 + (tick * 120001) % 5000000, 'CurrentNetUp': 50000 + (tick * 70001) % 1000000}
                    for id in self.ids:
                        self.host.send(id=id, msg={'Type': 10, 'Info': info})
                    last_system = tick
                audio_tick = int(elapsed * 30)
                if self.audio and audio_tick != last_audio:
                    amplitude = .04 + .035 * (1 + math.sin(audio_tick * math.tau / 45))
                    bins = [round(amplitude * math.exp(-i / 32) * (1 + .2 * math.sin(i + audio_tick / 10)), 6) for i in range(128)]
                    for id in self.ids:
                        self.host.send(id=id, audio=bins)
                    last_audio = audio_tick
                self.done.wait(.005 if self.audio else .025)
        except Exception as error:
            self.error = error

    def check(self):
        if self.error:
            raise self.error

    def close(self):
        self.done.set()
        self.thread.join(timeout=5)

def snapshot():
    command = 'Get-CimInstance Win32_Process | Select-Object ProcessId,ParentProcessId,Name,CommandLine,CreationDate | ConvertTo-Json -Depth 3'
    raw = subprocess.check_output(['pwsh', '-NoProfile', '-Command', command], text=True, encoding='utf-8-sig', timeout=30)
    value = json.loads(raw)
    return value if isinstance(value, list) else [value]


def noise(processes):
    return {'concurrentBuildProcesses': [p for p in processes if p['Name'].lower() in ['cargo.exe', 'rustc.exe']],
            'concurrentLivelyProcesses': [p for p in processes if p['Name'].lower() in ['lively.exe', 'lively.player.webview2.exe', 'lively.watchdog.exe']]}


def descendants(processes, root_pid):
    owned = {root_pid}
    while True:
        expanded = owned | {p['ProcessId'] for p in processes if p['ParentProcessId'] in owned}
        if expanded == owned:
            return [p for p in processes if p['ProcessId'] in owned]
        owned = expanded


def cadence(before, after, fps):
    seconds = (after['milliseconds'] - before['milliseconds']) / 1000
    frames = after['frames'] - before['frames']
    actual = frames / seconds
    # Allow endpoint quantization; native must exceed severe-throttling floor.
    lower = max(1, fps * .8 - 2 / seconds) if fps else 20
    upper = fps * 1.2 + 2 / seconds if fps else None
    if actual < lower or (upper is not None and actual > upper):
        raise RuntimeError(f'cadence {actual:.2f} fps outside [{lower:.2f}, {upper}]')
    return seconds, actual


MAIN = [('separate', None, '', False, False), ('shared', None, '', False, False), ('mirror', None, '', False, False)]
MAIN += [(mode, fps, '', False, False) for fps in [30, 15, 10] for mode in ['shared', 'mirror']]
REST = [(mode, fps, '', False, False) for fps in [None, 30, 20, 15, 10, 5] for mode in ['separate', 'shared', 'mirror'] if (mode, fps, '', False, False) not in MAIN]
REST += [('shared', None, flag, False, False) for flag in ['--disable-gpu-vsync', '--disable-frame-rate-limit', '--disable-gpu-compositing', '--enable-features=CanvasOopRasterization', '--disable-features=UseSkiaRenderer']]
REST += [('shared', None, '', True, False), ('shared', None, '', False, True)]
FOLDERS = [LIB / '4yvhquwl.pcv', LIB / '0wj1biqk.f41', LIB / 'abqqpcp4.hv3']


def label_for(folder, variant, repeat):
    mode, fps, flags, hidden, paused = variant
    return ('smoke-' if A.smoke else '') + f'{folder.name}-{mode}-{fps or "native"}-{flags.replace("--", "").replace("=", "_") or "default"}{"-visible-false" if hidden else ""}{"-paused" if paused else ""}-r{repeat + 1}'


JOBS = []
groups = [[(FOLDERS[0], v) for v in MAIN]]
if A.window == '2':
    selected = set(A.selected.split(','))
    selection = [MAIN[0]] + [v for v in MAIN[1:] + REST if f'{v[0]}-{v[1] or "native"}' in selected and not any(v[2:])]
    groups = [[(f, v) for f in FOLDERS[1:] for v in selection] + [(FOLDERS[0], ('shared', None, '', True, False)), (FOLDERS[0], ('shared', None, '', False, True))]]
elif A.window == 'all':
    groups += [[(FOLDERS[0], v) for v in REST], [(f, v) for f in FOLDERS[1:] for v in MAIN + REST if not any(v[2:])]]
for group in groups:
    for repeat in range(A.repeats):
        shift = repeat % len(group)
        for folder, variant in group[shift:] + group[:shift]:
            if variant[0] == 'mirror' and not A.include_mirror:
                continue
            if not A.only or A.only in label_for(folder, variant, repeat):
                JOBS.append((folder, variant, repeat))
if A.perf_stage:
    variants = [('shared', None, '', False, False)]
    variants += [('shared', fps, '', False, False) for fps in [30,20,15,10]]
    variants += [('mirror', fps, '', False, False) for fps in [None,30,20,15]]
    variants += [('shared', None, flag, False, False) for flag in ['--disable-accelerated-2d-canvas','--disable-gpu-rasterization']]
    # Explicit candidate combinations, ranked only after individual screens.
    variants += [('mirror', 15, '--disable-gpu-rasterization', False, False), ('mirror', 15, '--disable-accelerated-2d-canvas', False, False)]
    if A.perf_stage == 'covered':
        # "hidden" is what the core would do while windows fully cover the wallpaper.
        variants = [('mirror', None, '', True, False), ('shared', None, '', True, False),
                    ('mirror', 15, '', False, False), ('mirror', 15, '--disable-gpu-rasterization', False, False)]
    if A.perf_stage.startswith('raster-'):
        # Each flag row runs next to the same setting without the flag.
        variants = [(A.perf_stage.split('-')[1], fps, flag, False, False)
                    for fps in [None, 15] for flag in ['', '--disable-gpu-rasterization']]
    if A.perf_selected:
        variants = [v for v in variants if f'{v[0]}-{v[1] or "native"}-{v[2] or "default"}' in A.perf_selected.split(',')]
    # Interleave mirror/control rows to expose DWM shifts.
    variants.sort(key=lambda v: (v[1] or 60, v[0], v[2]))
    JOBS = [(FOLDERS[0], v, r) for r in range(A.repeats) for v in variants[r % len(variants):] + variants[:r % len(variants)]]
print(json.dumps({'runs': len(JOBS), 'measuredMinutes': len(JOBS) * A.seconds / 60,
                  'estimatedMinutes': len(JOBS) * (A.seconds + 30) / 60, 'maxMinutes': MAX_MINUTES,
                  'stopFile': str(A.stop_file), 'releaseBinary': str(A.exe),
                  'mirrorExcludedByDefault': True, 'mirrorIncluded': A.include_mirror,
                  'priorityRuns': [label_for(*job) for job in JOBS[:9]]}), flush=True)
if A.plan:
    raise SystemExit(0)
if not JOBS:
    P.error('no matching runs')
OUT.mkdir(exist_ok=True)
BINARY_HASH = hashlib.sha256(A.exe.read_bytes()).hexdigest()
HARNESS_HASH = hashlib.sha256(pathlib.Path(__file__).read_bytes()).hexdigest()
MANIFEST = OUT / f'web-session-{SESSION}.json'
manifest = {'session': SESSION, 'smoke': A.smoke, 'binarySha256': BINARY_HASH, 'harnessSha256': HARNESS_HASH,
            'scope': 'player-only synthetic input; excludes core, telemetry/audio acquisition and watchdog',
            'planned': [label_for(*job) for job in JOBS], 'results': [], 'status': 'running'}


def save_manifest():
    MANIFEST.write_text(json.dumps(manifest, indent=2), encoding='utf-8')


def run(folder, variant, repeat):
    stopped()
    mode, fps, flags, hidden, paused = variant
    label = label_for(folder, variant, repeat)
    prefix = OUT / f'web-{SESSION}-{label}'
    out = pathlib.Path(str(prefix) + '.json')
    print(label, flush=True)
    tmp = pathlib.Path(tempfile.mkdtemp(prefix='lively-web-bench-'))
    host = feed = measure = None
    record = {'label': label, 'file': str(out), 'valid': False, 'performanceEligible': False}
    try:
        all_before = snapshot()
        noise_before = noise(all_before)
        if (A.require_quiet or not A.smoke) and noise_before['concurrentBuildProcesses']:
            raise RuntimeError('concurrent cargo/rustc; wait for builds to finish before a quiet run')
        if any(p['Name'].lower() == A.exe.name.lower() for p in all_before):
            raise RuntimeError('another benchmark web host is running')
        monitors = discover_monitors()
        if len(monitors) < 2:
            raise RuntimeError(f'multi-monitor benchmark requires at least 2 connected monitors, found {len(monitors)}')
        mon0, mon1 = monitors[0], monitors[1]
        wp = tmp / 'wallpaper'
        shutil.copytree(folder, wp)
        info = json.loads((wp / 'LivelyInfo.json').read_text(encoding='utf-8-sig'))
        html = wp / info['FileName']
        host = Host()
        ids = 'a' if mode == 'mirror' else 'ab'
        hwnds = {}
        for index, id in enumerate(ids):
            mon = monitors[index]
            args = dict(wallpaper_url=str(html), wallpaper_type='local', wallpaper_geometry=f"{mon['width']}x{mon['height']}",
                        wallpaper_user_data=str(tmp / ('profile' + (id if mode == 'separate' else ''))),
                        wallpaper_volume=0, wallpaper_pause_media=True, wallpaper_pause_event=True,
                        wallpaper_property=str(wp / 'LivelyProperties.json') if (wp / 'LivelyProperties.json').exists() else None,
                        show=True, window_x=mon['left'], browser_flags='--disable-features=CalculateNativeWinOcclusion ' + flags,
                        fps=fps, measure_frames=True)
            host.send(id=id, create=args)
            hwnd_msg = host.wait(0, id)
            hwnds[id] = hwnd_msg['msg']['Hwnd']
            if mon['top'] != 0:
                move_window_noactivate(hwnds[id], mon['left'], mon['top'])
            host.wait(2, id)
        if mode == 'mirror':
            host.send(id='b', mirror='a', display=mon1['deviceName'], x=mon1['left'], y=mon1['top'],
                      width=mon1['width'], height=mon1['height'], show=True)
            mirror_msg = host.wait(0, 'b')['msg']
            hwnds['b'] = mirror_msg['Hwnd']
            if mirror_msg.get('Dpi') != mon1['dpi']:
                raise RuntimeError(f"mirror DPI {mirror_msg.get('Dpi')} != discovered {mon1['dpi']}")
        arguments = info.get('Arguments') or ''
        feed = Feed(host, ids, arguments)
        feed.start()
        pause(A.settle)
        frame_initial = {id: host.state(id) for id in ids}
        pause(1)
        frame_warm = {id: host.state(id) for id in ids}
        for id in ids:
            cadence(frame_initial[id], frame_warm[id], fps)
        before_hashes = {id: host.capture(id, pathlib.Path(str(prefix) + f'-{id}-before.png')) for id in ids}
        native_before = {id: capture_hwnd_native(hwnds[id], pathlib.Path(str(prefix) + f'-{id}-presented-before.png')) for id in 'ab'}
        if mode == 'mirror':
            native_before['a'] = capture_hwnd_native(hwnds['a'], pathlib.Path(str(prefix) + '-a-native-before.png'))
            native_before['b'] = capture_hwnd_native(hwnds['b'], pathlib.Path(str(prefix) + '-b-native-before.png'))
            if not native_before['b']['nonUniform']:
                raise RuntimeError('mirror target native capture before measurement is blank/uniform')
            diff_before = image_mean_abs_diff(
                native_before['a']['width'], native_before['a']['height'], native_before['a']['bgra'],
                native_before['b']['width'], native_before['b']['height'], native_before['b']['bgra'],
            )
            if diff_before > 20.0:
                raise RuntimeError(f'mirror target image did not match source before measurement (mean diff {diff_before:.2f})')
        probes = [host.cdp(method, {}, allow_error=True) for method in ['SystemInfo.getInfo', 'HeadlessExperimental.beginFrame']]
        processes_before = descendants(snapshot(), host.p.pid)
        if hidden:
            for id in ids:
                host.send(id=id, visible=False)
        if paused:
            for id in ids:
                host.send(id=id, msg={'Type': 7})
        pause(1)
        events = queue.Queue()
        stderr_lines = []
        command = ['pwsh', '-NoProfile', '-File', str(ROOT / 'crates/lively-player-web/measure.ps1'),
                   '-Root', A.exe.stem, '-RootProcessId', str(host.p.pid), '-Seconds', str(A.seconds),
                   '-GpuSamples', '6', '-Out', str(out), '-Label', label, '-EmitMarkers']
        measure = subprocess.Popen(command, stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True, encoding='utf-8-sig')

        def read_events():
            for line in measure.stdout:
                try:
                    events.put(json.loads(line))
                except ValueError:
                    events.put({'event': 'invalid-output', 'line': line})

        def read_errors():
            stderr_lines.extend(measure.stderr.readlines())

        output_reader = threading.Thread(target=read_events, daemon=True)
        error_reader = threading.Thread(target=read_errors, daemon=True)
        output_reader.start()
        error_reader.start()
        markers = []
        states = {}
        dwm = {}
        while measure.poll() is None or not events.empty() or output_reader.is_alive():
            stopped()
            feed.check()
            try:
                event = events.get(timeout=.05)
            except queue.Empty:
                continue
            if event.get('event') not in ['sample-start', 'sample-end']:
                raise RuntimeError(f'unexpected measurement stdout: {event}')
            markers.append(event)
            dwm[event['event']] = process_table()
            if not hidden and not paused:
                states[event['event']] = {id: host.state(id) for id in ids}
        error_reader.join(timeout=5)
        if measure.returncode:
            raise RuntimeError(''.join(stderr_lines))
        if [event['event'] for event in markers] != ['sample-start', 'sample-end']:
            raise RuntimeError(f'missing/duplicate measurement boundary markers: {markers}')
        data = json.loads(out.read_text(encoding='utf-8-sig'))
        sampler_valid = data.get('valid', True)
        data['samplerValid'] = sampler_valid
        data['valid'] = False
        out.write_text(json.dumps(data, indent=2), encoding='utf-8')
        if data['treeChanged'] or not sampler_valid or data['cpuPercent'] is None:
            raise RuntimeError('process identity/accounting changed or measurement invalid')
        frame_before = states.get('sample-start')
        frame_after = states.get('sample-end')
        intervals, observed, deliveries, native_rates = {}, {}, {}, {}
        if frame_before:
            for id in ids:
                intervals[id], observed[id] = cadence(frame_before[id], frame_after[id], fps)
                if abs(intervals[id] - markers[-1]['seconds']) > max(.5, A.seconds * .1):
                    raise RuntimeError('renderer interval did not align with CPU measurement boundaries')
                native_rates[id] = (frame_after[id]['nativeRequests'] - frame_before[id]['nativeRequests']) / intervals[id]
                deliveries[id] = {name: frame_after[id]['inputs'][name] - count for name, count in frame_before[id]['inputs'].items()}
                if any(count <= 0 for count in deliveries[id].values()):
                    raise RuntimeError('requested synthetic input did not reach renderer during measurement')
        if hidden:
            for id in ids:
                host.send(id=id, visible=True)
        if paused:
            for id in ids:
                host.send(id=id, msg={'Type': 8})
        resume_before = {id: host.state(id) for id in ids}
        pause(1)
        resume_after = {id: host.state(id) for id in ids}
        for id in ids:
            cadence(resume_before[id], resume_after[id], fps)
        after_hashes = {id: host.capture(id, pathlib.Path(str(prefix) + f'-{id}-after.png')) for id in ids}
        if any(before_hashes[id] == after_hashes[id] for id in ids):
            raise RuntimeError('wallpaper screenshot did not change')
        presented_after = {id: capture_hwnd_native(hwnds[id], pathlib.Path(str(prefix) + f'-{id}-presented-after.png')) for id in 'ab'}
        for id in 'ab':
            if not native_before[id]['nonUniform'] or not presented_after[id]['nonUniform'] or native_before[id]['sha256'] == presented_after[id]['sha256']:
                raise RuntimeError('native monitor picture blank or unchanged: ' + id)
        mirror_verification = None
        if mode == 'mirror':
            native_after_a = capture_hwnd_native(hwnds['a'], pathlib.Path(str(prefix) + '-a-native-after.png'))
            native_after_b = capture_hwnd_native(hwnds['b'], pathlib.Path(str(prefix) + '-b-native-after.png'))
            if not native_after_b['nonUniform']:
                raise RuntimeError('mirror target native capture after measurement is blank/uniform')
            if native_before['b']['sha256'] == native_after_b['sha256']:
                raise RuntimeError('mirror target native capture did not change')
            diff_after = image_mean_abs_diff(
                native_after_a['width'], native_after_a['height'], native_after_a['bgra'],
                native_after_b['width'], native_after_b['height'], native_after_b['bgra'],
            )
            if diff_after > 20.0:
                raise RuntimeError(f'mirror target image did not match source after measurement (mean diff {diff_after:.2f})')
            expected_rect = {'left': mon1['left'], 'top': mon1['top'], 'width': mon1['width'], 'height': mon1['height']}
            if native_after_b['windowRect'] != expected_rect or native_after_b['dpi'] != mon1['dpi']:
                raise RuntimeError(f"mirror target geometry/DPI mismatch: {native_after_b['windowRect']} {native_after_b['dpi']} vs {expected_rect} {mon1['dpi']}")
            mirror_verification = {
                'captureMethod': 'PrintWindow(PW_RENDERFULLCONTENT)',
                'sourceHwnd': hwnds['a'],
                'targetHwnd': hwnds['b'],
                'targetBounds': native_after_b['windowRect'],
                'targetDpi': native_after_b['dpi'],
                'nonUniformBefore': native_before['b']['nonUniform'],
                'nonUniformAfter': native_after_b['nonUniform'],
                'changed': True,
                'beforeMeanAbsDiffRgb': round(diff_before, 3),
                'afterMeanAbsDiffRgb': round(diff_after, 3),
                'beforeSha256': native_before['b']['sha256'],
                'afterSha256': native_after_b['sha256'],
            }
        all_after = snapshot()
        noise_after = noise(all_after)
        processes_after = descendants(all_after, host.p.pid)
        build_running = bool(noise_before['concurrentBuildProcesses'] or noise_after['concurrentBuildProcesses'] or data.get('concurrentBuildRunning'))
        if build_running and (A.require_quiet or not A.smoke):
            raise RuntimeError('cargo/rustc contention observed during quiet run')
        upstream_running = bool(noise_before['concurrentLivelyProcesses'] or noise_after['concurrentLivelyProcesses'] or data.get('concurrentLivelyRunning'))
        commands = {p['ProcessId']: p.get('CommandLine') or '' for p in processes_after}
        for row in data['byProcess']:
            cmd = commands.get(row['pid'], '')
            row['role'] = next((role for switch, role in [('gpu-process', 'gpu'), ('renderer', 'renderer'), ('utility', 'utility'), ('crashpad-handler', 'crashpad')] if '--type=' + switch in cmd), 'browser' if row['name'].lower() == 'msedgewebview2.exe' else 'host')
        mirror_unverified = mode == 'mirror' and mirror_verification is None
        exclusions = (['smoke'] if A.smoke else []) + (['mirror-target-native-output-unverified'] if mirror_unverified else []) + (['concurrent-build'] if build_running else [])
        start, end = dwm['sample-start'], dwm['sample-end']
        data['dwmCpuPercent'] = percent_of(start, end, named(start, 'dwm.exe'), 'dwm.exe')
        # Upstream showing the same wallpaper in the same seconds: a paired reference that
        # shares the machine's load and clock speed. It also includes its core and sampling.
        upstream = upstream_tree(start)
        data['pairedUpstreamCpuPercent'] = percent_of(start, end, upstream, 'upstream Lively') if upstream else None
        data['pairedUpstreamProcesses'] = len(upstream)
        data['cpuPercentWithDwm'] = data['cpuPercent'] + data['dwmCpuPercent']
        # The sampler already keeps every process's GPU samples; this only sums dwm's.
        data['dwmGpuPercentMean'] = (sum(sample.get(str(pid), 0) for sample in data['gpuSamples'] for pid in named(start, 'dwm.exe'))
                                     / len(data['gpuSamples'])) if data['gpuSamples'] else None
        data.update(valid=True, performanceEligible=not exclusions, performanceExclusions=exclusions,
                    comparisonStatus='provisional-player-ranking-only' if upstream_running or build_running else 'player-ranking-only',
                    baselineComparable=False, scope=manifest['scope'], binarySha256=BINARY_HASH, harnessSha256=HARNESS_HASH,
                    session=SESSION, mode=mode, fps=fps, flags=flags, hidden=hidden, paused=paused,
                    wallpaper=info.get('Title'), smoke=A.smoke, repeat=repeat + 1, probes=probes,
                    processDetails=processes_after, processDetailsBefore=processes_before,
                    frameBefore=None if not frame_before else {id: value['frames'] for id, value in frame_before.items()},
                    frameAfter=None if not frame_after else {id: value['frames'] for id, value in frame_after.items()},
                    nativeRequestsPerSecond=native_rates,
                    frameCounterAddsRequests=False, nativePresentationVerified=True,
                    frameStates=states, frameIntervalSeconds=None if not intervals else sum(intervals.values()) / len(intervals),
                    frameIntervalsById=intervals, observedFps=observed or None, inputDeliveries=deliveries,
                    frameWarmup=[{id: state['frames'] for id, state in value.items()} for value in [frame_initial, frame_warm]],
                    frameWarmupStates=[frame_initial, frame_warm], resumeFrames=[resume_before, resume_after],
                    measurementMarkers=markers, screenshotHashes={'before': before_hashes, 'after': after_hashes},
                    nativeMirrorVerification=mirror_verification,
                    dwmWorkOutsidePlayerTree=(mode == 'mirror'),
                    dwmAttributionNote=('DWM thumbnail composition executes in dwm.exe outside the measured player tree and must be reported separately before whole-machine savings claims.' if mode == 'mirror' else None),
                    renderingValidation=('CDP source + Win32 PrintWindow(PW_RENDERFULLCONTENT) source/target HWND verified' if mode == 'mirror' else 'CDP surface only; native presentation/monitor mapping not verified'),
                    syntheticInputs={'systemHz': 1 if feed.system else 0, 'audioHz': 30 if feed.audio else 0,
                                     'audioBins': 128 if feed.audio else 0, 'deterministic': True, 'acquisitionIncluded': False,
                                     'arguments': arguments},
                    concurrentLivelyRunning=upstream_running, concurrentBuildRunning=build_running,
                    environmentBefore=noise_before, environmentAfter=noise_after,
                    monitors=[mon0, mon1],
                    geometry=f"{mon0['width']}x{mon0['height']}@({mon0['left']},{mon0['top']}) dpi={mon0['dpi']} + {mon1['width']}x{mon1['height']}@({mon1['left']},{mon1['top']}) dpi={mon1['dpi']}; top-level nonactivating windows",
                    browserOcclusionDisabled=True)
        out.write_text(json.dumps(data, indent=2), encoding='utf-8')
        record.update(valid=True, performanceEligible=data['performanceEligible'], comparisonStatus=data['comparisonStatus'])
    except Exception as error:
        failure = pathlib.Path(str(prefix) + '-failure.json')
        failure.write_text(json.dumps({'valid': False, 'performanceEligible': False, 'label': label, 'error': str(error), 'smoke': A.smoke, 'session': SESSION}, indent=2), encoding='utf-8')
        record.update(failureFile=str(failure), error=str(error))
        if out.exists():
            failed = json.loads(out.read_text(encoding='utf-8-sig'))
            failed.update(valid=False, performanceEligible=False, validationError=str(error), session=SESSION)
            out.write_text(json.dumps(failed, indent=2), encoding='utf-8')
        raise
    finally:
        if feed:
            feed.close()
        if measure is not None and measure.poll() is None:
            subprocess.run(['taskkill', '/PID', str(measure.pid), '/T', '/F'], capture_output=True)
            measure.wait(timeout=15)
        if host:
            host.close()
        # Remove only the exact disposable directory created above, in this process.
        assert tmp.resolve().parent == pathlib.Path(tempfile.gettempdir()).resolve() and tmp.name.startswith('lively-web-bench-')
        for attempt in range(30):
            try:
                shutil.rmtree(tmp)
                break
            except OSError:
                if attempt == 29:
                    print(f'Temporary browser profile still locked: {tmp}', flush=True)
                else:
                    time.sleep(.5)
        manifest['results'].append(record)
        save_manifest()


QUIET = ROOT / 'bench/QUIET'


def take_quiet_lock():
    """Other agents start no builds while the file exists; wait for running ones to end."""
    global DEADLINE
    with open(QUIET, 'x', encoding='utf-8') as lock:
        lock.write(f'{SESSION} {time.strftime("%H:%M:%S")} pid {os.getpid()}')
    DEADLINE = min(DEADLINE, time.monotonic() + 20 * 60)
    clear = 0
    while clear < 5:
        stopped()
        clear = 0 if noise(snapshot())['concurrentBuildProcesses'] else clear + 1
        time.sleep(2)
    print('quiet', flush=True)


save_manifest()
locked = False
try:
    if A.quiet_lock:
        take_quiet_lock()
        locked = True
    for job in JOBS:
        try:
            run(*job)
        except Stopped:
            raise
        except Exception as error:
            # A screening session reports a failed variant and goes on; other runs stop.
            if not A.perf_stage:
                raise
            print(f'FAILED {label_for(*job)}: {error}', flush=True)
    manifest['status'] = 'complete' if all(r['valid'] for r in manifest['results']) else 'complete-with-failures'
except Stopped as error:
    manifest['status'] = 'stopped'
    manifest['reason'] = str(error)
    print(f'Stopped by {error}', flush=True)
except Exception as error:
    manifest['status'] = 'failed'
    manifest['reason'] = str(error)
    raise
finally:
    # `locked` is false when somebody else holds the lock or the wait was stopped.
    if A.quiet_lock and (locked or (QUIET.exists() and QUIET.read_text(encoding='utf-8').startswith(SESSION))):
        QUIET.unlink(missing_ok=True)
    save_manifest()
    print(f'Manifest: {MANIFEST}', flush=True)
