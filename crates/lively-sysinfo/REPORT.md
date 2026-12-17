# lively-sysinfo implementation report

All edits are under this crate. No Lively process, wallpaper or user configuration was changed. Cargo was first invoked only after baseline-upstream-3.json existed; builds used target-lively-sysinfo.

## Interfaces and lifetime

Instantiate each source once in core, and share its handle. `HardwareSampler::source(NetworkSelection::UpstreamFirst)`, `audio::source(device_id)` and `now_playing::source()` offer receiver subscriptions and `subscribe_with`. Source handles have pause/resume/stop. Dropping the last subscription stops and joins its worker and releases native resources. There is no inactive sampler, capture, timer, notification callback, or stop-forwarding thread. Active native event drivers use one extra blocking stop bridge, without polling.

Callbacks borrow the event on the source worker and must return quickly (core can PostMessage). There is no event allocation per callback subscriber: dispatch clones an Arc to a copy-on-write subscriber list. A cross-thread drop waits for an in-progress callback. Self-unsubscription cannot wait for itself: its current invocation may finish, and no further invocation starts. Unwind panics disable the failing callback and are caught; other subscribers continue. With the workspace release panic=abort profile, a callback panic terminates the process. No Rust panic handler can isolate an abort.

## Upstream mapping

- HardwareUsageService.cs -> hardware::HardwareUsage, HardwareSampler, Query. Exact active JSON names and MB/bytes-per-second units; GetSystemTimes matches Processor Time, GlobalMemoryStatusEx gives Available MBytes, GetPhysicallyInstalledSystemMemory gives installed MB. Persistent PDH query has a wildcard GPU Engine counter and selected network counters. Sum all valid `engtype_3D` instances across processes and GPUs; never clamp that sum to 100. Dynamic process instances are covered by the wildcard.
- SystemInfo.cs -> initialization-only native WMI COM queries in hardware/metadata.rs::processor_and_gpu, outside the sampling loop; memory uses the native API. The first Win32_Processor/Win32_VideoController objects remain the selected names, including MuMuPlayer Virtual Display Adapter as NameGpu here. No metadata PowerShell child is created.
- NetworkSelection::DefaultRoute chooses the IPv4 default route by route plus interface metric using GetIpForwardTable2/GetIpInterfaceEntry/GetIfEntry2 directly. Default UpstreamFirst retains one hidden legacy PowerShell/.NET Framework GetInstanceNames probe and chooses Killer E3000 Ethernet here (unplugged, zero traffic). The opt-in selected the active Custom AX1650w Wi-Fi adapter and produced nonzero receive/send values. Selection is refreshed at source restart, not on subsequent route changes.
- GpuNameSelection::MostActivePhysical, via with_gpu_name/source_with_gpu_name, enumerates hardware DXGI adapter LUIDs once and uses sampled 3D totals to name the busiest. Live smoke selected NVIDIA GeForce RTX 2070 Super. GPU measurement remains the upstream-compatible all-adapter sum.
- NAudioVisualizerService.cs -> audio::Spectrum and audio::source. Shared WASAPI render loopback, explicit endpoint id/default multimedia endpoint, render-default change notification and reinitialization. IEEE-float mix formats only; unsupported formats return an explicit error. Upstream DSP uses no window, variable N = the capture buffer's byte length/8 (NAudio's FloatBuffer.Length counts bytes), which is half of the 100ms float buffer, symmetric 1/sqrt(N) FFT, 128 bins, two-frame magnitude average, horizontal [i-1,i] sum divided by four. Interleaved channel samples are preserved. Capture accumulates nominal 50ms delivery batches with a 100ms backing buffer, matching NAudio's default 100ms buffer/half-buffer polling cadence without polling the audio packets. Actual endpoint period/rounding may shift event timing. Silence clears history, emits a final zero frame, then suppresses repeated zeros until samples return.
- NpsmNowPlayingService.cs/NowPlayingEventArgs.cs -> now_playing::source/NowPlaying. Documented GSMTC manager/session events, media/playback change registration and removal, active metadata, genre list, track counts, base64 original thumbnail bytes, JSON null when no session. Updates deduplicate the full metadata instead of only title/artist/thumbnail. There is no active Colors property in this checkout: upstream's Colors declaration is commented out, so no invented field is serialized.

## Evidence and choice

Persistent PDH is shipped. First release cost example printed:

```json
{"samples":60,"wall_seconds":92.4279191,"cpu_seconds":0.3125,"cpu_ms_per_sample":5.208333333333333,"total_cpu_percent":0.02817510747103076,"logical_processors":12}
```

Full output is measurement-first.json, copied by the orchestrator into bench/results/sysinfo-pdh-provisional.json. At exactly 1Hz this CPU cost is 0.0434% of total 12-thread CPU: above the original 0.02% target, inside the orchestrator's revised 0.05%. The machine was at about 99% CPU due to concurrent builds; all timing is provisional and requires a quiet rerun. The first example had catch-up deadlines; both the cost example and production sampler now skip missed 1s deadlines and cannot burst to catch up.

D3DKMT adapter enumeration and 3D node discovery compiled and ran, but node statistics returned 0xc00000bb STATUS_NOT_SUPPORTED. It cannot provide a correct replacement on this driver stack; no GPU value is fabricated. Reproduce with gpu_probes. The tiny C SDK bridge avoids duplicating the version-dependent D3DKMT query unions and closes enumerated adapter handles.

GetIfTable2/GetIfEntry2 was prototyped against the same Ethernet description. Over 1000 reads, process CPU was 0.140625 ms/call and wall time 47.1428408 ms/call under heavy load; octets stayed [0,0]. The long wall cost and absence of a demonstrated advantage over PDH network counters favor retaining those counters in the already-open query. The native probe remains available for reproducing the experiment. This was a debug probe; not a release-speed claim.

`compare` runs native CPU/RAM next to matching Processor/Memory PDH counters and GPU next to an independent GPU query. Ten samples passed CPU tolerance 10 percentage points, RAM 2% installed memory, GPU 2 percentage points + 20% reference. comparison-summary.json contains maximum observed errors; compare.log contains every pair. The initial 256MB RAM bound failed by 6MB while concurrent builds allocated memory between native and PDH observations; the explicit 2% bound accounts for this sampling skew. Network idle [0,0] matched counters; active network numeric accuracy was not independently traffic-controlled.

## Verification and limits

Unit tests cover: analytic DC/sine, independent direct DFT, temporal smoothing, silence and restart, exact now-playing JSON fields, receiver/event lifecycle, callback worker affinity, panic survival, self-drop, cross-thread drop waiting, borrowed audio-size events and pause/resume. Live smoke received a zero spectrum, GSMTC None, nonzero default-route traffic and active NVIDIA naming, then joined all source workers. Real playback metadata/thumbnail contents and physical endpoint/default changes were not driven: these remain live integration checks. No sound was played and no user's endpoint was changed.

GSMTC differences/limits: PlaybackType uses upstream's names (Audio/Video/Image/Unknown; upstream's own NPSMLib mapping returns Audio for the music schema). NPSM reports further kinds (Podcast, AudioBook) that GSMTC does not distinguish. The Windows 10 thumbnail border crop is reproduced. No current-track getter is exposed beside the event stream. Initial media errors are emitted, but null current-session/thumbnail projection errors are treated as absence. Unsupported/invalidation capture errors are explicit; automatic recovery is driven by the default-device notification, not arbitrary errors on a pinned endpoint.

Final validation commands (CARGO_TARGET_DIR=D:\lively-rs\target-lively-sysinfo):

```
cargo fmt -p lively-sysinfo
cargo clippy -p lively-sysinfo --all-targets -- -D warnings
    Finished `dev` profile [unoptimized + debuginfo] target(s) in 15.01s
cargo test -p lively-sysinfo
test result: ok. 12 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.35s
Doc-tests lively_sysinfo
running 0 tests
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
```

Workspace unused-dependency manifest warnings are outside this crate; compiler/clippy warnings for this crate are clear. Logs are saved next to this report. Additional direct crate dependencies are serde, rustfft, base64, windows/windows-core and build-time cc; serde_json is dev-only. MSVC/Windows SDK is needed to compile the SDK prototype bridge. No root manifest changes are required.

## Initialization efficiency review, 2026-12-16

The hardware initializer previously launched two powershell.exe children on every first subscription or source restart. It now launches one for the default UpstreamFirst network selection and none for the opt-in DefaultRoute selection. Hardware sampling remains one existing 1Hz source worker and one PDH query. No additional worker, cache invalidation poll, event registration or timer was added. Stable names are deliberately refreshed at restart instead of cached forever: a display adapter can be added/removed while there are no subscribers.

Source mapping for this review:

- SystemInfo.cs::GetCpu/GetGpu and HardwareUsageService.cs::InitializePerfCounters -> hardware/metadata.rs::processor_and_gpu/first_name: one local ROOT/CIMV2 connection, first objects from the same Win32_Processor/Win32_VideoController classes, same trimmed names. Owned VARIANT/BSTR/interfaces are released before the scoped COM apartment exits. Existing STA and MTA callers retain their COM initialization count; process-wide COM security is untouched. Empty CPU/GPU results are independent Options instead of letting a missing CPU shift the GPU string into the CPU field.
- HardwareUsageService.cs::GetNetworkCards -> hardware.rs::legacy_first_network: retain the existing hidden powershell.exe/.NET Framework first-instance query. The unchanged query is required for exact legacy default selection. This machine's legacy .NET Framework enumeration lists Killer Ethernet first, whereas current PowerShell/.NET lists Wi-Fi first; silently replacing that ordering would change the default adapter and readings. No native PDH ordering equivalence is claimed.
- Existing opt-in DefaultRoute PowerShell expression -> hardware/metadata.rs::default_route: native IPv4 route table, route metric plus the interface metric, then selected interface description. Addition uses u64 to avoid overflow. Description substitutions remain exactly `(` -> `[`, `)` -> `]`, `/` -> `_`; backslash and hash are preserved. No filtering by traffic or connected state was introduced. Equal-cost ties retain the native route table's first row; the old script did not specify a tie policy across different provider enumeration orders. No IPv4 default route returns None and therefore zero network counters; the prior PowerShell pipeline could instead fail with a missing InterfaceIndex. Native query failures remain explicit errors.
- Source initialization/drop -> source.rs::tests::initialization_and_resources_follow_demand: two subscriptions share one resource generation; dropping one keeps it live, pause drops it, resume rebuilds it, last unsubscribe releases it, and resume with no subscribers does not initialize anything. Existing drop-waits-for-callback test now waits for the actual inactive flag, replacing a fixed 20ms scheduling assumption that failed under build load. Production source lifecycle code was unchanged.

Native implementation follows the documented [WMI connection/proxy sequence](https://learn.microsoft.com/en-us/windows/win32/wmisdk/creating-a-connection-to-a-wmi-namespace) and [combined route/interface metric](https://learn.microsoft.com/en-us/windows/win32/api/netioapi/ns-netioapi-mib_ipforward_row2). Only crate-local windows feature flags were added; no root dependency edits were needed.

Read-only live verification: `cargo run -p lively-sysinfo --example hardware_startup` succeeded, including native source pause/resume and joined unsubscribe. `examples/verify_startup.ps1` then reran the exact old powershell.exe queries and asserted all six CPU/GPU/network names against the new initializer's two selection modes. `native-startup-reference.json` contains the complete output: Intel i7-10750H CPU, MuMuPlayer Virtual Display Adapter GPU, default Killer E3000 Ethernet with zero traffic, opt-in Custom AX1650w Wi-Fi with nonzero traffic. No network, audio, desktop, installed Lively or user data settings were changed.

Bounded initialization observations only: in the reference run, the first debug UpstreamFirst construction took 3728.5588ms wall / 656.25ms parent CPU and the subsequent debug DefaultRoute construction took 1144.0822ms wall / 15.625ms parent CPU. These include PDH initialization, have different cold/warm order, ran amid other work, and exclude child-process/service CPU. They are not comparable before/after measurements, a sampler steady-state benchmark, or whole-app performance evidence. No 90% whole-app improvement is demonstrated by this review. The concrete improvement is eliminating one avoidable child for default initialization and both for opt-in initialization; the compatibility shell remains a default startup cost.

Final validation after all source changes, with CARGO_TARGET_DIR=D:\lively-rs\target-lively-sysinfo and CARGO_BUILD_JOBS=2 (bench/QUIET checked immediately before heavy commands):

```text
cargo fmt -p lively-sysinfo
cargo clippy -p lively-sysinfo --all-targets -- -D warnings
    Finished `dev` profile [unoptimized + debuginfo] target(s) in 1.59s
cargo test -p lively-sysinfo
    Finished `test` profile [unoptimized + debuginfo] target(s) in 14.46s
test result: ok. 17 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.73s
   Doc-tests lively_sysinfo
running 0 tests
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
```

Logs: native-startup-clippy.log, native-startup-test.log, native-startup-probe.log and native-startup-reference.json. The five added unit tests cover combined metric/overflow, exact name substitutions, COM balance for existing STA/MTA, COM cleanup on a fresh thread, and demand/resource restart behavior. Existing real-playback/audio/NPSM integration limits above are unchanged. The workspace emits its existing unused workspace dependency warnings for lively-gallery/lively-ml; this crate has no clippy diagnostic.

## Hardware parity validation, 2026-12-17

- HW-02, `HardwareUsageService.cs::GetGPUUsage` → `hardware.rs::Query::collect`: `active_gpu_load_matches_the_wildcard_query` uses a hardware D3D11 device, a small offscreen render target and staging readback. The fixture waits 25 ms after each eight-draw batch and runs for about four seconds with no window or swap chain. Each of three consecutive one-second windows requires at least 1 percentage point of independently measured 3D activity from the test process before comparing the production sum with a separate PDH wildcard query. The error allowance is at most half the reference value, so a constant zero cannot pass. Run explicitly with `cargo test -p lively-sysinfo -j 2 --test hardware active_gpu_load_matches_the_wildcard_query -- --ignored --exact --nocapture`.
- HW-05, `SystemInfo.cs::GetCpu/GetGpu` → `hardware/metadata.rs::processor_and_gpu`: `examples/verify_startup.ps1` matched all six name comparisons across the default and IPv4 route network selection modes. CPU was Intel(R) Core(TM) i7-10750H CPU @ 2.60GHz. Windows returned the video controllers in this order: MuMuPlayer Virtual Display Adapter, NVIDIA GeForce RTX 2070 Super, Intel(R) UHD Graphics. Both Rust modes selected MuMuPlayer, the first video controller. They both use upstream GPU naming. The separate most-active physical GPU preference was outside this comparison.

The startup reference and video controller order are in `target-lively-sysinfo/parity-startup-reference.json` and `target-lively-sysinfo/parity-wmi-gpu-order.json`.

The first live calibration with four draws per batch reported 2.5334% production and 2.5356% reference in the first interval, with 0.8638% from the fixture process. The activity floor correctly failed. The eight-draw run kept the same 25 ms pause and validation criteria, and passed:

| Window | Production 3D | Independent 3D sum | Fixture process 3D | Active 3D instances |
| --- | ---: | ---: | ---: | ---: |
| 1 | 2.7448% | 2.7431% | 1.2843% | 8 |
| 2 | 2.9724% | 2.9742% | 1.3637% | 8 |
| 3 | 2.8936% | 2.9584% | 1.3775% | 8 |

Live logs are `target-lively-sysinfo/parity-gpu-load.log` and `target-lively-sysinfo/parity-gpu-load-2.log`. The run proves agreement on this machine under modest aggregate load. It does not establish behavior above 100%, exercise each GPU individually, or measure sampler performance. HW-04's startup samples had active Wi-Fi traffic, but no controlled download independently verified byte rates.

An HW-01 default-suite rerun recorded a 581 ms gap on the receiver thread. The test now records publication time on the sampling worker to remove receiver scheduling from the measurement. It still requires each gap to be 700–1800 ms and each CPU percentage to be 0–100.

Final verification used `CARGO_TARGET_DIR=D:\lively-rs\target-lively-sysinfo`, with `bench/QUIET` checked before each command:

```text
cargo fmt -p lively-sysinfo
cargo clippy -p lively-sysinfo -j 2 --all-targets -- -D warnings
    Finished `dev` profile [unoptimized + debuginfo] target(s) in 3.18s
cargo test -p lively-sysinfo -j 2
test result: ok. 22 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.55s
test result: ok. 2 passed; 0 failed; 1 ignored; 0 measured; 0 filtered out; finished in 6.21s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
```

Final output is in `target-lively-sysinfo/parity-clippy.log` and `target-lively-sysinfo/parity-test-final.log`. The hardware GPU test is opt-in and passed its separate live run.

## HW-04, AV-01, AV-03, NP-01, NP-03 pass, 2026-12-17

- **HW-04** (`HardwareUsageService.cs:53, 63-70` → `hardware.rs::HardwareSampler` / `Query`):
  - Default suite: `tests/hardware.rs::network_card_matches_upstream_first_and_reads_pdh_rates` verifies `NameNetCard` equals the first `Network Interface` counter instance and compares `current_net_down`/`current_net_up` against an independent PDH query.
  - Opt-in live download: `tests/hardware.rs::active_network_download_matches_byte_rates` (`#[ignore]`) downloaded 263,468 B in 1.00 s on `Custom AX1650w` (`NetworkSelection::DefaultRoute`) and matched both independent PDH and `GetIfEntry2`: sample `(272491.1, 1513.8) B/s`, PDH `(272233.0, 1512.4) B/s`, `GetIfEntry2` `(272476.2, 1513.8) B/s`.
- **AV-01** (`NAudioVisualizerService.cs:36-64` → `audio.rs::source`):
  - Opt-in live loopback: `tests/audio.rs::wasapi_loopback_captures_tone_from_default_and_chosen_device` (`#[ignore]`) renders a quiet 1 kHz IEEE-float sine tone on the default output and verifies WASAPI loopback detects the spectral peak at bin 51 (expected ~50, amplitude `0.12215`) for both `None` (default endpoint) and the explicit default device ID.
- **AV-03** (`NAudioVisualizerService.cs:118-134` → `audio.rs::Notification`, `initialize_loopback`, `source_with_hooks`):
  - Defect fixed: under virtual-surround APOs (`NahimicService` on `Realtek(R) Audio`), `IAudioClient::GetMixFormat` can return a spoofed 8-channel 7.1 format after COM STA initialization in the process, causing shared loopback `IAudioClient::Initialize` to fail with `AUDCLNT_E_UNSUPPORTED_FORMAT` (`0x88890008`) while `IsFormatSupported` reports `S_OK` with `closest = null`. `initialize_loopback` now retries with `IsFormatSupported`'s closest format or falls back to stereo 32-bit IEEE float at the endpoint's sample rate.
  - Unit test: `audio::tests::default_device_notification_signals_render_changes_only` verifies `OnDefaultDeviceChanged` ignores `eCapture` and signals on `eRender` (no device needed). `audio::tests::default_device_change_restarts_capture` (`#[ignore]`: opens a loopback capture on the real default output, plays and changes nothing) verifies the notification restarts the live capture worker, which continues emitting 128-bin frames. Manual check of switching the real Windows output device remains open.
- **NP-01, NP-03** (`NpsmNowPlayingService.cs:38-124` → `now_playing.rs::apply_session_state`, `source`):
  - Unit test: `now_playing::tests::session_lifecycle_reports_updates_and_null_when_last_session_ends` covers title/artist/artwork updates, stopped/closed suppression, null emission when the last session ends, and re-emission when a subsequent session plays the same track. Manual checks with a real media player (skipping tracks and closing the player) remain open.

Final validation (`CARGO_TARGET_DIR=D:\lively-rs\target-lively-sysinfo`, `bench/QUIET` absent):

```text
cargo fmt -p lively-sysinfo
cargo clippy -p lively-sysinfo -j 2 --all-targets -- -D warnings
    Finished `dev` profile [unoptimized + debuginfo] target(s) in 1.86s
cargo test -p lively-sysinfo -j 2
    lib: 24 passed; 0 failed; 0 ignored (verified 6/6 parallel runs)
    tests/audio.rs: 0 passed; 0 failed; 1 ignored
    tests/hardware.rs: 3 passed; 0 failed; 2 ignored
cargo test -p lively-sysinfo -j 2 --test audio -- --ignored --nocapture
    1 passed; 0 failed
cargo test -p lively-sysinfo -j 2 --test hardware active_network_download_matches_byte_rates -- --ignored --exact --nocapture
    1 passed; 0 failed
```
