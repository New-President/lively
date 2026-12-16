"""Print one line per run of a benchmark session: python bench/show_web.py <session id prefix>"""
import glob, json, pathlib, sys
root = pathlib.Path(__file__).resolve().parent / 'results'
for f in sorted(glob.glob(str(root / f'web-{sys.argv[1]}*.json'))):
    d = json.load(open(f, encoding='utf-8-sig'))
    if not d.get('valid') or 'byProcess' not in d:
        print('INVALID', pathlib.Path(f).name, d.get('error') or d.get('validationError'))
        continue
    roles = {}
    for row in d['byProcess']:
        roles[row['role']] = roles.get(row['role'], 0) + row['cpuPercent']
    fmt = lambda values: '/'.join(f'{v:.0f}' for v in (values or {}).values())
    up = d.get('pairedUpstreamCpuPercent')
    print(f"{d['label']:62} cpu {d['cpuPercent']:.3f} dwm {d['dwmCpuPercent']:.3f} sum {d['cpuPercentWithDwm']:.3f} "
          + (f"upstream {up:.2f} ratio {d['cpuPercent'] / up:.3f} | " if up else '| ')
          + ' '.join(f'{k} {v:.2f}' for k, v in sorted(roles.items()) if v >= .005)
          + f" | gpu {d['gpuPercentMean']:.2f} MiB {d['privateMiB']:.0f} fps {fmt(d['observedFps'])} native {fmt(d.get('nativeRequestsPerSecond'))} system {d['systemCpuPercent']:.0f}%")
