# Web-host performance notes (`lively-player-web`)

For the single `old-lively` vs. `lively-rs` performance comparison (including CPU, memory, GPU 3D, VRAM, process/thread/handle counts, and latencies), see [../../bench/RESULTS.md](../../bench/RESULTS.md).

## Retained Design Decisions

* **Single multi-wallpaper host (`--multi`) with GUI PE subsystem:** One `Lively.Player.Web.exe` process hosts all active web wallpapers (`< 0.05 %` CPU for our Rust code).
* **Same-origin renderer sharing (`--process-per-site`):** Enabled by default in `browser_arguments()`, sharing one Chromium renderer across views of the same wallpaper origin (such as Duplicate mode across displays) while keeping distinct wallpapers in separate renderers and preserving independent pause, resume, and screenshot capture.
* **No extra Chromium background-service switches by default:** Exploratory Chromium service-disable switches showed no reliable net memory or process-count reduction and were not retained as defaults. User-supplied `--browser-flags` remain supported with quoted-value preservation and `--disable-features` merging.
* **Low memory target on cover/pause:** Covered views and pause/suspend paths request `MemoryUsageTargetLevel::Low` and restore `Normal` on resume/uncover.
* **WebView2 floor:** Active web wallpaper CPU, GPU, VRAM, and memory are dominated (~96–100 %) by Microsoft's `msedgewebview2.exe` processes (`browser`, `gpu-process`, `NetworkService`, `StorageService`, `crashpad-handler`, and shared `renderer`), plus `conhost.exe` spawned by WebView2 when `--enable-logging` is active.
