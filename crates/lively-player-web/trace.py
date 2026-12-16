"""Where do the renderer and GPU process spend CPU while the wallpaper runs?

Starts one player with Chromium's own startup tracing (a diagnostic flag; the sandbox
and site isolation stay as they are), feeds system information at 1 Hz and sums each
event's own thread CPU time over the steady part of the trace.

  python trace.py --exe PLAYER [--wallpaper "Simple System"] [--fps N] [--flags ...]
"""
import argparse
import collections
import json
import os
import pathlib
import tempfile
import time

from player_client import LIBRARY, Wallpaper

P = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
P.add_argument('--exe', type=pathlib.Path)
P.add_argument('--wallpaper', default='Simple System')
P.add_argument('--fps', type=int)
P.add_argument('--flags', default='')
P.add_argument('--skip', type=float, default=10, help='seconds of start-up to ignore')
P.add_argument('--seconds', type=float, default=20)
P.add_argument('--analyze', type=pathlib.Path, help='only summarize an existing trace')
P.add_argument('--out', type=pathlib.Path, required=True, help='summary file')
A = P.parse_args()

CATEGORIES = 'toplevel,cc,viz,gpu,blink,v8,devtools.timeline,disabled-by-default-devtools.timeline,disabled-by-default-v8.cpu_profiler'


def record():
    folder = next(f for f in LIBRARY.iterdir() if (f / 'LivelyInfo.json').exists() and
                  json.loads((f / 'LivelyInfo.json').read_text(encoding='utf-8-sig'))['Title'] == A.wallpaper)
    path = pathlib.Path(tempfile.mkdtemp(prefix='lively-web-trace-')) / 'trace.json'
    total = A.skip + A.seconds + 3
    flags = (f'--trace-startup={CATEGORIES} --trace-startup-format=json --trace-startup-duration={int(total)} '
             f'--trace-startup-file={path} {A.flags}')
    info = {'Type': 10, 'Info': {'NameCpu': 'C', 'NameGpu': 'G', 'NameNetCard': 'N', 'CurrentCpu': 20,
                                 'CurrentGpu3D': 10, 'CurrentRamAvail': 8192, 'TotalRam': 32768,
                                 'CurrentNetDown': 1000, 'CurrentNetUp': 1000}}
    with Wallpaper(A.exe.resolve(), folder, flags, fps=A.fps) as page:
        end = time.monotonic() + total + 15
        while time.monotonic() < end and not (path.exists() and path.stat().st_size and time.monotonic() > end - 12):
            if '--system-information' in page.arguments:
                page.host.send(id='a', msg=info)
            time.sleep(1)
    if not path.exists() or not path.stat().st_size:
        raise SystemExit(f'the browser wrote no trace at {path}')
    return path


def summarize(path):
    text = path.read_text(encoding='utf-8', errors='replace')
    try:
        data = json.loads(text)
    except ValueError:  # an unterminated array when the browser closed early
        data = json.loads(text[:text.rfind('}') + 1] + ']}')
    events = data['traceEvents'] if isinstance(data, dict) else data
    processes, threads = {}, {}
    for e in events:
        if e.get('ph') == 'M' and e['name'] == 'process_name':
            processes[e['pid']] = e['args']['name']
        if e.get('ph') == 'M' and e['name'] == 'thread_name':
            threads[e['pid'], e['tid']] = e['args']['name']
    timed = [e for e in events if e.get('ph') in ('X', 'B', 'E') and e.get('ts')]
    first = min(e['ts'] for e in timed)
    low, high = first + A.skip * 1e6, first + (A.skip + A.seconds) * 1e6
    per_thread = collections.defaultdict(list)
    open_events = collections.defaultdict(list)
    for e in sorted(timed, key=lambda e: e['ts']):
        key = e['pid'], e['tid']
        if e['ph'] == 'B':
            open_events[key].append(e)
        elif e['ph'] == 'E':
            if open_events[key]:
                b = open_events[key].pop()
                if 'tts' in b and 'tts' in e:
                    per_thread[key].append((b['ts'], b.get('dur', e['ts'] - b['ts']), e['tts'] - b['tts'], b['name'], b.get('args')))
        elif 'tdur' in e:
            per_thread[key].append((e['ts'], e.get('dur', 0), e['tdur'], e['name'], e.get('args')))
    self_time = collections.Counter()
    counts = collections.Counter()
    thread_time = collections.Counter()
    for key, rows in per_thread.items():
        rows.sort(key=lambda r: (r[0], -r[1]))
        stack = []  # [end, label, own cpu]

        def close(upto):
            while stack and stack[-1][0] <= upto:
                _, label, own = stack.pop()
                self_time[label] += max(0, own)

        for ts, dur, cpu, name, args in rows:
            if not low <= ts < high:
                continue
            close(ts)
            detail = name
            if name == 'FunctionCall' and args:
                data_ = args.get('data', {})
                detail = f"FunctionCall {data_.get('functionName', '')} {data_.get('url', '').split('/')[-1]}:{data_.get('lineNumber', '')}"
            process = processes.get(key[0], str(key[0]))
            label = (process, threads.get(key, str(key[1])), detail)
            counts[label] += 1
            if stack:
                stack[-1][2] -= cpu
            else:
                thread_time[process, label[1]] += cpu
            stack.append([ts + dur, label, cpu])
        close(float('inf'))
    percent = lambda microseconds: 100 * microseconds / (A.seconds * 1e6) / os.cpu_count()
    lines = [f'trace window {A.skip:g}..{A.skip + A.seconds:g} s; CPU as percent of the whole machine; per second counts', '',
             'Threads:']
    lines += [f'  {percent(v):6.3f}  {p} / {t}' for (p, t), v in thread_time.most_common(12)]
    lines.append(f'  {percent(sum(thread_time.values())):6.3f}  all traced events')
    lines += ['', 'Events by own CPU time:']
    lines += [f'  {percent(v):6.3f}  {counts[k] / A.seconds:8.1f}/s  {k[0]} / {k[1]} / {k[2]}' for k, v in self_time.most_common(30)]
    A.out.write_text('\n'.join(lines) + '\n', encoding='utf-8')
    print('\n'.join(lines))


summarize(A.analyze or record())
