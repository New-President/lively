# Whole-app comparison: `old-lively` vs. `lively-rs` (2026-12-17)

Simple System on two 1920×1080 displays, arrangement Duplicate, native speed, live hardware data, release build. The apps took turns on the real desktop, 45 s to settle and 120 s measured. Values cover the complete process tree.

| Run | App | CPU % | Memory MiB | GPU 3D % | Whole PC CPU % | Collector |
|---|---|---:|---:|---:|---:|---|
| 1 | `old-lively` (2.2.1.0) | 7.57 | 434 | 1.21 | 26.3 | rejected |
| 2 | `lively-rs` | 2.54 | 275 | 1.07 | 20.1 | accepted |
| 3 | `lively-rs` | 2.24 | 279 | 1.07 | 24.3 | accepted |
| 4 | `old-lively` (2.2.1.0) | 7.23 | 427 | 1.23 | 21.7 | rejected |
| 5 | `old-lively` (2.2.1.0) | 7.81 | 447 | 1.21 | 31.6 | rejected |
| 6 | `lively-rs` | 2.48 | 279 | 1.12 | 18.9 | accepted |

Raw CPU differences before applying the acceptance checks: 66.4 %, 69.0 %, and 68.2 %. Means (`old-lively` → `lively-rs`): CPU **7.54 % → 2.42 %** (**67.9 % less**), memory **436.09 → 277.84 MiB** (**36.3 % less**), GPU 3D **1.218 % → 1.086 %** (**10.8 % less**).

Limits:
- `whole_app.py compare` accepts no result: all three `old-lively` runs were rejected because the counter collection reported errors. Their process trees were stable.
- Neither app was measured over multi-hour soak runs.
- The cost in `dwm.exe` is not included. Window cover was not controlled.
- Accepted performance improvements require new paired runs. All six process counts were stable at 16 for upstream and 11 for Rust.
