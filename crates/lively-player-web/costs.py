"""What does a web wallpaper cost, by process?

Starts players of its own with temporary profiles and copies of the wallpapers, in ordinary windows at
the bottom of the z-order, and reads Windows' own per-process totals before and after each window: CPU
time and cycles, context switches, bytes, private memory, handles, threads, and the GPU's running time.
Variants run alternately, so that the load of the PC meets all of them.

  python costs.py --exe old=OLD.exe --exe new=NEW.exe --packs FOLDER [--page static,canvas,"Rain"]
                  [--flags name=--some-switch] [--state start,playing,covered,paused,data] [--screens 2]

--packs is a folder with the wallpaper packs unpacked (or any folder of wallpapers). The built-in pages
are blank, static, canvas, webgl, css and video. Every --flags entry is a variant of the last --exe.
"""
import argparse
import ctypes
from ctypes import wintypes
import json
import math
import os
import pathlib
import queue
import shutil
import statistics
import struct
import subprocess
import tempfile
import threading
import time

HEAD = '<!doctype html><meta charset="utf-8"><style>html,body{margin:0;height:100%;overflow:hidden;background:#123}'
PAGES = {
    'blank': '<!doctype html>',
    'static': HEAD + '''h1{color:#fff;font:80px sans-serif;margin:200px}body{background:linear-gradient(#123,#456)}</style>
<h1>A picture that never changes</h1>''',
    'canvas': HEAD + '''</style><canvas id="c"></canvas><script>const c=document.getElementById('c'),x=c.getContext('2d');
c.width=innerWidth;c.height=innerHeight;function f(t){x.fillStyle='rgba(16,24,32,0.18)';x.fillRect(0,0,c.width,c.height);
for(let i=0;i<40;i++){x.beginPath();x.arc(c.width*(.5+.35*Math.cos(t/900+i)),c.height*(.5+.35*Math.sin(t/1300+i*2)),20+i%7*9,0,6.2832);
x.fillStyle='hsl('+(t/40+i*9)%360+',70%,55%)';x.fill()}requestAnimationFrame(f)}requestAnimationFrame(f)</script>''',
    'webgl': HEAD + '''</style><canvas id="c"></canvas><script>const c=document.getElementById('c');c.width=innerWidth;c.height=innerHeight;
const g=c.getContext('webgl'),p=g.createProgram();for(const[k,s]of[[g.VERTEX_SHADER,'attribute vec2 a;void main(){gl_Position=vec4(a,0,1);}'],
[g.FRAGMENT_SHADER,'precision highp float;uniform float t;void main(){vec2 u=gl_FragCoord.xy/400.;float v=0.;for(int i=0;i<8;i++){u+=vec2(sin(u.y+t),cos(u.x+t));v+=sin(u.x+u.y);}gl_FragColor=vec4(.5+.5*sin(v+vec3(0,2,4)),1);}']])
{const h=g.createShader(k);g.shaderSource(h,s);g.compileShader(h);g.attachShader(p,h)}g.linkProgram(p);g.useProgram(p);
g.bindBuffer(g.ARRAY_BUFFER,g.createBuffer());g.bufferData(g.ARRAY_BUFFER,new Float32Array([-1,-1,3,-1,-1,3]),g.STATIC_DRAW);
g.enableVertexAttribArray(0);g.vertexAttribPointer(0,2,g.FLOAT,false,0,0);const u=g.getUniformLocation(p,'t');
function f(t){g.uniform1f(u,t/1000);g.drawArrays(g.TRIANGLES,0,3);requestAnimationFrame(f)}requestAnimationFrame(f)</script>''',
    'css': HEAD + '''i{position:absolute;width:200px;height:200px;border-radius:50%;background:#7af;animation:m 7s linear infinite alternate}
@keyframes m{to{transform:translate(1500px,700px) scale(1.5)}}</style><i></i><i style="animation-duration:11s;background:#fa7"></i>''',
}
VIDEO = HEAD + 'video{width:100%;height:100%;object-fit:cover}</style><video autoplay loop muted src="clip.mp4"></video>'
HARDWARE = {'NameCpu': 'Synthetic CPU', 'NameGpu': 'Synthetic GPU', 'NameNetCard': 'Synthetic Network', 'TotalRam': 32768}
TRACK = {'AlbumArtist': 'Artist', 'AlbumTitle': 'Album', 'Artist': 'Artist', 'Title': 'Title', 'Genres': [], 'TrackNumber': 1}
SUMS = ['cpu', 'cycles', 'switches', 'read', 'written', 'gpu', 'gpu3d']
LEVELS = ['private', 'workingSet', 'threads', 'handles', 'video', 'count']


class UnicodeString(ctypes.Structure):
    _fields_ = [('length', wintypes.USHORT), ('maximum', wintypes.USHORT), ('buffer', ctypes.c_void_p)]


def processes():
    """Windows' table of all processes (SYSTEM_PROCESS_INFORMATION, 64 bit), with one call."""
    size = 1 << 21
    while True:
        buffer = ctypes.create_string_buffer(size)
        status = ctypes.windll.ntdll.NtQuerySystemInformation(5, buffer, size, None) & 0xffffffff
        if status != 0xC0000004:
            break
        size *= 2
    if status:
        raise OSError(f'NtQuerySystemInformation: {status:#x}')
    rows, at, number = {}, 0, lambda offset, kind='q': struct.unpack_from(kind, buffer, at + offset)[0]
    while True:
        name = UnicodeString.from_buffer(buffer, at + 56)
        threads = {}
        for i in range(number(4, 'I')):
            base = 256 + 80 * i
            threads[number(base + 48)] = number(base + 64, 'I')
        rows[number(80)] = {
            'name': ctypes.wstring_at(name.buffer, name.length // 2).lower() if name.buffer else '',
            'parent': number(88), 'created': number(32), 'cpu': (number(40) + number(48)) / 1e4, 'cycles': number(24) / 1e6,
            'threads': len(threads), 'handles': number(96, 'I'), 'private': number(200) / 2**20, 'workingSet': number(8) / 2**20,
            'read': number(232) / 1024, 'written': number(240) / 1024, 'switchesByThread': threads}
        step = number(0, 'I')
        if not step:
            return rows
        at += step


def tree(rows, root):
    owned = {root}
    while True:
        more = {p for p, r in rows.items() if r['parent'] in owned and p not in owned and r['created'] >= rows[r['parent']]['created']}
        if not more:
            return owned
        owned |= more


def role(pid):
    """`renderer`, `gpu-process`, `network`, ... from the command line of one process of ours."""
    k = ctypes.windll.kernel32
    k.OpenProcess.restype = ctypes.c_void_p
    handle = k.OpenProcess(0x1000, False, pid)
    if not handle:
        return 'gone'
    buffer = ctypes.create_string_buffer(1 << 16)
    status = ctypes.windll.ntdll.NtQueryInformationProcess(ctypes.c_void_p(handle), 60, buffer, len(buffer), None)
    k.CloseHandle(ctypes.c_void_p(handle))
    text = UnicodeString.from_buffer(buffer)
    line = ctypes.wstring_at(text.buffer, text.length // 2) if not status and text.buffer else ''
    part = lambda key: line.split(f'--{key}=', 1)[1].split()[0].strip('"') if f'--{key}=' in line else ''
    if part('utility-sub-type'):
        return part('utility-sub-type').split('.')[0]
    return part('type') or ('browser' if 'msedgewebview2' in line.lower() else 'player')


class Gpu:
    """Running totals of the GPU engines, and video memory, of each process (PDH, raw values)."""
    class Item(ctypes.Structure):
        _fields_ = [('name', wintypes.LPWSTR), ('status', wintypes.DWORD), ('time', wintypes.FILETIME),
                    ('first', ctypes.c_longlong), ('second', ctypes.c_longlong), ('multi', wintypes.DWORD)]

    def __init__(self):
        self.pdh = ctypes.windll.pdh
        self.query = ctypes.c_void_p()
        self.pdh.PdhOpenQueryW(None, 0, ctypes.byref(self.query))
        self.engine, self.memory = (self.add(path) for path in (r'\GPU Engine(*)\Running Time', r'\GPU Process Memory(*)\Dedicated Usage'))

    def add(self, path):
        counter = ctypes.c_void_p()
        status = self.pdh.PdhAddEnglishCounterW(self.query, path, 0, ctypes.byref(counter))
        if status:
            raise OSError(f'{path}: {status & 0xffffffff:#x}')
        return counter

    def items(self, counter):
        size, count = wintypes.DWORD(0), wintypes.DWORD(0)
        self.pdh.PdhGetRawCounterArrayW(counter, ctypes.byref(size), ctypes.byref(count), None)
        buffer = ctypes.create_string_buffer(size.value + 65536)
        size = wintypes.DWORD(len(buffer))
        if self.pdh.PdhGetRawCounterArrayW(counter, ctypes.byref(size), ctypes.byref(count), buffer):
            return
        for item in (self.Item * count.value).from_buffer(buffer):
            if item.name and item.name.startswith('pid_'):
                yield int(item.name.split('_')[1]), item.name, item.first

    def read(self):
        self.pdh.PdhCollectQueryData(self.query)
        result = {}
        for pid, name, value in self.items(self.engine):
            row = result.setdefault(pid, {'gpu': 0, 'gpu3d': 0, 'video': 0})
            row['gpu'] += value / 1e4
            row['gpu3d'] += value / 1e4 if name.endswith('_3D') else 0
        for pid, _, value in self.items(self.memory):
            result.setdefault(pid, {'gpu': 0, 'gpu3d': 0, 'video': 0})['video'] += value / 2**20
        return result


class Player:
    def __init__(self, exe, arguments=('--multi',)):
        self.started = time.time()
        self.process = subprocess.Popen([str(exe), *arguments], stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True, encoding='utf-8')
        self.replies, self.lock = queue.Queue(), threading.Lock()
        threading.Thread(target=lambda: [self.replies.put(json.loads(line)) for line in self.process.stdout], daemon=True).start()

    def send(self, **value):
        with self.lock:
            self.process.stdin.write(json.dumps(value) + '\n')
            self.process.stdin.flush()

    def until(self, wanted, timeout=60):
        end = time.monotonic() + timeout
        while time.monotonic() < end:
            try:
                value = self.replies.get(timeout=.2)
            except queue.Empty:
                if self.process.poll() is not None:
                    raise RuntimeError('player exited')
                continue
            if value.get('msg', {}).get('Category') == 1:
                raise RuntimeError(value)
            if wanted(value):
                return value
        raise TimeoutError('no reply')

    def evaluate(self, id, code):
        self.send(id=id, devtools='Runtime.evaluate', params={'expression': code, 'returnByValue': True, 'awaitPromise': True})
        return self.until(lambda v: v.get('id') == id and 'devtools' in v.get('msg', {}))['msg']['result']['result'].get('value')

    def close(self):
        try:
            self.process.stdin.close()
            self.process.wait(timeout=20)
        except (OSError, subprocess.TimeoutExpired):
            subprocess.run(['taskkill', '/PID', str(self.process.pid), '/T', '/F'], capture_output=True)


class Feed:
    """Hardware data once and audio 20 times a second, the rates of the core, and one track."""
    def __init__(self, targets, arguments, digits):
        self.done = threading.Event()
        self.targets, self.arguments, self.digits = targets, arguments, digits
        self.thread = threading.Thread(target=self.run, daemon=True)
        self.thread.start()

    def run(self):
        send = lambda **value: [player.send(id=id, **value) for player, id in self.targets]
        if '--system-nowplaying' in self.arguments:
            send(msg={'Type': 11, 'Info': TRACK})
        tick, start = 0, time.monotonic()
        while not self.done.wait(max(0, start + tick * .05 - time.monotonic())):
            if '--system-information' in self.arguments and tick % 20 == 0:
                s = tick // 20
                send(msg={'Type': 10, 'Info': HARDWARE | {'CurrentCpu': 10 + s * 7 % 65, 'CurrentGpu3D': 5 + s * 3 % 55, 'CurrentRamAvail': 8192 + s * 137 % 4096,
                                                          'CurrentNetDown': 100000 + s * 120001 % 5000000, 'CurrentNetUp': 50000 + s * 70001 % 1000000}})
            if '--audio' in self.arguments:
                loud = .04 + .035 * (1 + math.sin(tick / 5))
                send(audio=[round(loud * math.exp(-i / 32) * (1 + .2 * math.sin(i + tick / 3)), self.digits) for i in range(128)])
            tick += 1

    def close(self):
        self.done.set()
        self.thread.join()


def measure(roots, gpu, seconds):
    def snapshot():
        rows, cards = processes(), gpu.read()
        for pid, row in rows.items():
            row.update(cards.get(pid, {'gpu': 0, 'gpu3d': 0, 'video': 0}))
        return time.perf_counter(), rows
    began, before = snapshot()
    time.sleep(seconds)
    ended, after = snapshot()
    span, result = ended - began, {}
    owned = set().union(*(tree(after, root) for root in roots))
    for pid in owned | {p for p, r in after.items() if r['name'] == 'dwm.exe'}:
        new, old = after[pid], before.get(pid)
        if old and old['created'] != new['created']:
            old = None
        row = result.setdefault(role(pid) if pid in owned else 'dwm (not counted)', dict.fromkeys(SUMS + LEVELS, 0))
        new['switches'] = sum(n - (old['switchesByThread'].get(t, 0) if old else 0) for t, n in new['switchesByThread'].items())
        for key in SUMS:
            row[key] += (new[key] - (old[key] if old and key != 'switches' else 0)) / span
        for key in LEVELS:
            row[key] += 1 if key == 'count' else new[key]
    total = dict.fromkeys(SUMS + LEVELS, 0)
    for name, row in result.items():
        if not name.startswith('dwm'):
            for key in total:
                total[key] += row[key]
    # Both in ms per second; a share of the whole PC is easier to read.
    for row in [*result.values(), total]:
        row['cpu'] = row['cpu'] / 10 / os.cpu_count()
        row['gpu'], row['gpu3d'] = row['gpu'] / 10, row['gpu3d'] / 10
    result['total'] = total
    return result


def spent(roots):
    """CPU time, cycles and bytes since the player was started: what starting costs."""
    rows, result = processes(), {'total': dict.fromkeys(SUMS + LEVELS, 0)}
    for pid in set().union(*(tree(rows, root) for root in roots)):
        for row in (result['total'], result.setdefault(role(pid), dict.fromkeys(SUMS + LEVELS, 0))):
            for key in ('cpu', 'cycles', 'read', 'written', 'private', 'workingSet', 'threads', 'handles'):
                row[key] += rows[pid][key]
            row['count'] += 1
    return result


def folders():
    found = {}
    if A.packs:
        for info in sorted(A.packs.rglob('LivelyInfo.json')):
            data = json.loads(info.read_text(encoding='utf-8-sig'))
            if data.get('Type') in (1, 2):
                found[data['Title']] = info.parent
    return found


def prepare(page, temp):
    """A copy of the page: its entry file, its arguments and its property file."""
    target = temp / 'wallpaper'
    if page in PAGES or page == 'video':
        target.mkdir()
        if page == 'video':
            shutil.copy(A.video, target / 'clip.mp4')
        (target / 'index.html').write_text(PAGES.get(page, VIDEO), encoding='utf-8')
        return target / 'index.html', '', None
    shutil.copytree(folders()[page], target)
    info = json.loads((target / 'LivelyInfo.json').read_text(encoding='utf-8-sig'))
    properties = target / 'LivelyProperties.json'
    return target / info['FileName'], info.get('Arguments') or '', str(properties) if properties.exists() else None


def run(name, exe, flags, page, gpu, extra, digits):
    temp = pathlib.Path(tempfile.mkdtemp(prefix='lively-web-costs-'))
    players, result = [], {'variant': name, 'page': page, 'states': {}}
    try:
        file, arguments, properties = prepare(page, temp)
        targets = []
        for screen in range(A.screens):
            separate = name.startswith('separate')
            if separate or not players:
                players.append(Player(exe))
            id = str(screen)
            targets.append((players[-1], id))
            players[-1].send(id=id, create=dict(
                wallpaper_url=str(file), wallpaper_type='local', wallpaper_geometry=A.size, wallpaper_volume=0 if page != 'video' else 100,
                wallpaper_user_data=str(temp / f'profile{screen if separate else ""}'), wallpaper_property=properties,
                wallpaper_audio='--audio' in arguments, wallpaper_system_information='--system-information' in arguments,
                wallpaper_system_nowplaying='--system-nowplaying' in arguments, wallpaper_pause_event='--pause-event' in arguments,
                show=True, window_x=A.x + screen * int(A.size.split('x')[0]),
                browser_flags=('--disable-features=CalculateNativeWinOcclusion ' + flags).strip(), **extra))
        # Pages of one player load in any order.
        for player in players:
            loading = {id for owner, id in targets if owner is player}
            player.until(lambda v: v.get('msg', {}).get('Type') == 2 and (loading.discard(v['id']) or not loading))
        result['loadedMs'] = (time.time() - players[0].started) * 1000
        time.sleep(A.settle)
        paint = targets[0][0].evaluate(targets[0][1], "performance.timeOrigin+Math.min(...performance.getEntriesByType('paint').map(e=>e.startTime))")
        result['firstPaintMs'] = paint - players[0].started * 1000 if paint else None
        result['states']['start'] = spent([p.process.pid for p in players])
        everyone = lambda **value: [player.send(id=id, **value) for player, id in targets]
        for state in A.state.split(','):
            feed = None
            if state == 'start':
                continue
            if state == 'data':
                if not any(x in arguments for x in ('--audio', '--system-')):
                    continue
                feed = Feed(targets, arguments, digits)
            elif state == 'covered':
                everyone(visible=False)
            elif state == 'paused':
                everyone(msg={'Type': 7})
            time.sleep(3 if state != 'playing' else 0)
            result['states'][state] = measure([p.process.pid for p in players], gpu, A.seconds)
            if feed:
                feed.close()
            if state == 'covered':
                everyone(visible=True)
            elif state == 'paused':
                everyone(msg={'Type': 8})
            else:
                result['states'][state]['framesPerSecond'] = targets[0][0].evaluate(
                    targets[0][1], 'new Promise(r=>{let n=0,s;const f=t=>{s??=t;t-s<1000?(n++,requestAnimationFrame(f)):r(n)};requestAnimationFrame(f)})')
            time.sleep(1)
    finally:
        for player in players:
            player.close()
        for _ in range(40):
            shutil.rmtree(temp, ignore_errors=True)
            if not temp.exists():
                break
            time.sleep(.25)
    return result


def table(results):
    lines = []
    for page in dict.fromkeys(r['page'] for r in results):
        for state in A.state.split(','):
            groups = {}
            for r in results:
                if r['page'] == page and state in r['states']:
                    groups.setdefault(r['variant'], []).append(r)
            if not groups:
                continue
            lines += ['', f'{page}, {state}: ' + ('CPU in ms, million cycles and KiB since the start' if state == 'start' else 'per second') + f' (median of {A.repeats}, lowest to highest CPU)',
                      f'{"":31}{"CPU %":>8}{"Mcyc/s":>8}{"GPU %":>7}{"switch/s":>9}{"KiB/s r":>8}{"KiB/s w":>8}{"private":>8}{"WS priv":>8}{"video":>7}{"proc":>5}{"thr":>5}{"handles":>8}{"fps":>5}']
            for variant, rows in groups.items():
                roles = ['total'] + sorted({k for r in rows for k in r['states'][state] if k not in ('total', 'framesPerSecond')})
                for name in roles:
                    if name != 'total' and A.totals:
                        continue
                    get = lambda key: statistics.median(r['states'][state].get(name, {}).get(key, 0) for r in rows)
                    text = f'{variant if name == "total" else "  " + name:31.31}{get("cpu"):8.3f}{get("cycles"):8.1f}{get("gpu"):7.2f}{get("switches"):9.0f}{get("read"):8.1f}{get("written"):8.1f}{get("private"):8.1f}{get("workingSet"):8.1f}{get("video"):7.1f}{get("count"):5.0f}{get("threads"):5.0f}{get("handles"):8.0f}'
                    if name == 'total':
                        cpu = [r['states'][state]['total']['cpu'] for r in rows]
                        text += f'{statistics.median(r["states"][state].get("framesPerSecond") or 0 for r in rows):5.0f}  {min(cpu):.3f}..{max(cpu):.3f}'
                        text += f'  paint {statistics.median(r["firstPaintMs"] or 0 for r in rows):.0f} ms, loaded {statistics.median(r["loadedMs"] for r in rows):.0f} ms' if state == 'playing' else ''
                    lines.append(text)
    return '\n'.join(lines)


if __name__ == '__main__':
    P = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    P.add_argument('--exe', action='append', required=True, metavar='NAME=PATH')
    P.add_argument('--flags', action='append', default=[], metavar='NAME=SWITCHES')
    P.add_argument('--create', action='append', default=[], metavar='NAME=JSON', help='more keys of the create request for one variant')
    P.add_argument('--digits', action='append', default=[], metavar='NAME=N', help='decimals of the audio samples for one variant')
    P.add_argument('--packs', type=pathlib.Path)
    P.add_argument('--video', type=pathlib.Path, help='an .mp4 for the page `video`')
    P.add_argument('--page', default='blank,static,canvas,webgl,css')
    P.add_argument('--state', default='start,playing,covered,paused,data')
    P.add_argument('--screens', type=int, default=1, help='show the page this many times, side by side')
    P.add_argument('--size', default='1920x1080')
    P.add_argument('--x', type=int, default=0, help='left edge of the first window')
    P.add_argument('--seconds', type=float, default=10)
    P.add_argument('--settle', type=float, default=8)
    P.add_argument('--repeats', type=int, default=3)
    P.add_argument('--totals', action='store_true', help='do not list the single processes')
    P.add_argument('--out', type=pathlib.Path)
    A = P.parse_args()
    ctypes.windll.user32.SetProcessDpiAwarenessContext(ctypes.c_void_p(-4))
    exes = [(name, pathlib.Path(path).resolve()) for name, path in (e.split('=', 1) for e in A.exe)]
    VARIANTS = [(name, exe, '') for name, exe in exes] + [(name, exes[-1][1], flags) for name, flags in (f.split('=', 1) for f in A.flags)]
    extras, decimals = (dict(x.split('=', 1) for x in given) for given in (A.create, A.digits))
    results, counters = [], Gpu()
    pages = list(folders()) if A.page == 'packs' else A.page.split(',')
    for repeat in range(A.repeats):
        for page in pages:
            turn = repeat % len(VARIANTS)
            for name, exe, flags in VARIANTS[turn:] + VARIANTS[:turn]:
                try:
                    results.append(run(name, exe, flags, page, counters, json.loads(extras.get(name, '{}')), int(decimals.get(name, 17))))
                except (RuntimeError, TimeoutError, OSError) as error:
                    print(f'FAILED {name} {page}: {error}', flush=True)
        if A.out:
            A.out.parent.mkdir(parents=True, exist_ok=True)
            A.out.write_text(json.dumps(results, indent=1), encoding='utf-8')
    print(table(results))
