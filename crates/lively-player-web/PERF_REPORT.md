# Web player desktop-mirroring notes (`lively-player-web`)

For the single `old-lively` vs. `lively-rs` performance comparison, see [../../bench/RESULTS.md](../../bench/RESULTS.md).

## Why DWM Thumbnail Mirroring Cannot Be Used on the Desktop

Checked against real Win32 windows: `DwmRegisterThumbnail` returns `E_INVALIDARG` (`0x80070057`) whenever either the source **or** destination is a `WS_CHILD` window—including a top-level window later converted to `WS_CHILD` and reparented via `SetParent`. Because `lively-desktop/src/layer.rs` attaches desktop wallpapers to `WorkerW`/`Progman` as `WS_CHILD`, DWM thumbnail mirroring only works for ordinary non-desktop top-level windows and cannot be used for desktop wallpaper duplication.

Duplicate desktop web wallpapers instead use `--process-per-site` in a single shared `Lively.Player.Web.exe` host so identical wallpaper origins share one Chromium renderer process while retaining independent pause, resume, and screenshot behavior.

## Diagnostic Tools Kept in This Crate

* `player_client.py` — Interactive JSON-line test client for `lively-player-web --multi`.
* `pixels.py` — Pixel comparison and draw-rate inspection helpers (`uv run --with pillow python pixels.py ...`).
* `benchmark.py` — Opt-in player-only harness (`--plan` prints the run plan without executing).
