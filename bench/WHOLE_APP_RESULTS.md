# Whole-app comparison, 2026-12-17

Simple System on two 1920x1080 displays, arrangement duplicate, native speed, live
hardware data, release build. The apps took turns on the real desktop, 45 s to
settle and 120 s measured. Values cover the complete process tree.

| Run | App | CPU % | Memory MiB | GPU 3D % | Whole PC CPU % | Collector |
|---|---|---:|---:|---:|---:|---|
| 1 | upstream | 7.57 | 434 | 1.21 | 26.3 | rejected |
| 2 | rewrite | 2.54 | 275 | 1.07 | 20.1 | accepted |
| 3 | rewrite | 2.24 | 279 | 1.07 | 24.3 | accepted |
| 4 | upstream | 7.23 | 427 | 1.23 | 21.7 | rejected |
| 5 | upstream | 7.81 | 447 | 1.21 | 31.6 | rejected |
| 6 | rewrite | 2.48 | 279 | 1.12 | 18.9 | accepted |

CPU reduction per pair: 66.4 %, 69.0 % and 68.2 %. Means: CPU 7.54 to 2.42 (68 %
less), memory 436 to 278 MiB (36 % less), GPU 3D 1.22 to 1.09 (11 % less).

Limits:
- `whole_app.py compare` accepts no result: all three upstream runs were rejected
  because the counter collection reported errors. Their process trees were stable.
- The 2026-12-16 baseline (10.72 % CPU, 204 MiB) was an upstream process of unknown age.
  A fresh one uses less CPU and more memory. Neither app was measured over hours.
- The cost in dwm.exe is not included. Window cover was not controlled.
- The 50 % interim target is met in every pair. The 90 % goal is not.
