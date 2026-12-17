# Media player progress — session of 2026-12-16 evening (Sonnet)

## libVLC audio parity (2026-12-17)

`libvlc_volume_and_mute_reach_the_native_audio_session` covers startup volume
(LVLC-01) and saved/live mute (LVLC-02). Media Foundation writes an H.264/AAC
fixture with stereo silence. The test launches a copy of the player under a
unique temporary path, moves its window off screen and reads only the active
Core Audio session for that process ID. It uses the default console render
endpoint, as libVLC 3.0.21's MMDevice output does.

The focused run passed in 24.52 seconds. Native readback gave `(0.0, true)`
at startup after ready and `(0.125, true)` after the volume command set 50
percent. libVLC's MMDevice output cubes the percentage before passing it to
Core Audio. Checkbox messages alternated mute while keeping the same volume.
After the end notification and a fresh video frame, the active session still
reported `(0.125, true)`. Unmute worked again after replay and the child exited
with code 0. See `target-lively-player-media/audio-econsole-validation.txt`.
An earlier attempt timed out before receiving the player's HWND.

Upstream references are `Form1.cs::SetVolume`, `Form1.cs::SetMute`,
`Form1.cs::MediaPlayer_EndReached`, and
[libVLC 3.0.21 MMDevice](https://github.com/videolan/vlc/blob/3.0.21/modules/audio_output/mmdevice.c).
This covers session state on the tested Windows endpoint and runtime. Other
output backends and device changes during playback remain unverified.

## Upstream behaviour: libVLC colour filters on D3D11 (resolved 2026-12-16)

With hardware decoding, libVLC 3.0.21 hands the `adjust` filter to the D3D11
video processor. On this machine saturation -100 leaves a tint (not neutral
grey), and contrast -100 and hue 100 (180 degrees) give black after other
adjustments. Direct libVLC calls, which is what upstream makes, show the same
pixels as this player, so it is upstream and libVLC behaviour and is not
corrected here. The neutral-grey expectations are replaced by comparisons with
a libVLC window driven in step with the player
(`libvlc_property_messages_change_what_is_shown`); the same values are also
compared by `libvlc_property_output_matches_direct_native_calls`. The older
notes below that call the grey assertion failing are superseded. All nine
external-runtime tests pass (libVLC 3.0.21 and mpv).

## Saturation diagnosis (later continuation)

Added and ran `libvlc_property_output_matches_direct_native_calls`, an ignored
external-runtime regression that compares the player's saved-property and live
IPC paths against direct libVLC 3 C calls, independently of our property mapper.
The final expanded test passed (27.56s): native default RGB `[226, 80, 44]`, native minimum
`[134, 116, 111]`; the player matched both exactly and also passed the live minimum
comparison. It also compares brightness/contrast minima, hue maximum and
saturation maximum with direct native calls, checks each changes the image,
and verifies both paths restore the original default after each change.
See `saturation-reference-validation.txt`. Strict all-target Clippy
passes (`saturation-clippy-validation.txt`).

The existing neutral-grey assertion remains unchanged and failing. The direct
reference shows the same tint on this machine's libVLC 3.0.21 D3D11 path; this
particular failure does not establish an incorrect Rust slider/file mapping.
The reference comparison validates these sampled API endpoints, not ideal colour
response, every intermediate value, scaler/speed behavior, or other drivers.
VLC's native implementation delegates adjustment to its D3D11 video processor:
https://github.com/videolan/vlc/blob/3.0.21/modules/hw/d3d11/d3d11_filters.c

Temporary diagnostic builds tried replay after video-output creation and other
decoder paths. All temporary runtime edits were restored; hardware decoding and
output defaults are unchanged. Source was explicitly touched and rebuilt after
restoration to invalidate Cargo artifacts from the diagnostic builds.
The default suite now has nine external-runtime tests ignored (previously eight).
Final validation after the expanded comparison: formatting check and strict
all-target Clippy pass; the full default suite passes 30 tests (including the
custom fake-mpv harness and doctest), with nine native-runtime tests ignored.
Exact outputs are `saturation-clippy-validation.txt` and
`saturation-default-validation.txt`. No owned media-player process remained.

## Latest validation (2026-12-16, late continuation)

The interrupted implementation was compiled and checked directly by the parent.
Formatting and strict all-target Clippy pass after formatting the new mpv tests
and replacing a constant-sized chunks iterator in the test video generator.
The default suite passes 30 tests including the custom fake-mpv harness and
doctest; eight external-runtime tests are ignored by default.

The explicit `libvlc_close_around_the_loop_point_never_faults` regression passed:
**0 failures in 120 closes**, hardware decoding enabled, default deterministic
seed, libVLC 3.0.21. Runtime 401.38 seconds; test process exit code 0. Each attempt
checked process exit code 0 and destruction of its owned window. This validates
the D3D11 module-lifetime fix for the reproduced case; it does not prove every
driver/version or all libVLC behavior.

The remaining seven explicit native-runtime cases completed: six passed (including
mpv, corrupt input, reload, snapshots, software-decoding behavior and playback),
one failed: `libvlc_property_messages_change_what_is_shown`. Its initial saved
saturation check observed RGB `[134, 116, 111]`, outside the existing grey-image
predicate. The assertion was not relaxed. Full libVLC property/visual parity
remains open independently of the passing crash regression. Full output is in
`native-runtime-validation.txt`. No installed app/data was modified.

## Earlier Step 1: libVLC close crash — cause found, fix in

* Cause: libVLC 3.0.21 frees `d3d11.dll` while its D3D11 `adjust` video filter
  (`libdirect3d11_filters_plugin.dll+0x155a`, an `IUnknown::Release` in its
  close function) still holds video-processor views. The method table is then
  unmapped (fault address = d3d11.dll+0x1bb878). Traced with a temporary
  vectored exception handler (removed). Not specific to the loop: a close right
  after load faulted too. Without the filter: 0 of 3.
* Fix: `vlc/ffi.rs::pin_direct3d11` keeps d3d11.dll mapped for the process's
  life. Filter, hardware decoding and teardown order are unchanged.
* Before: **120 of 120** closes exited 0xC0000005
  (`libvlc_close_around_the_loop_point_never_faults`, ignored test in
  tests/native_players.rs; env LIVELY_TEST_CLOSE_ITERATIONS / _SEED /
  _HARDWARE). After: 0 of 3; the 120 run is next.

## Steps 2 and 3: written 19:00-19:05 while bench/QUIET held, NOT yet compiled

* `ipc::report_panics` (moved out of main.rs) + contracts test.
* tests/mpv_player.rs (harness=false): the test binary doubles as a fake mpv
  (window + IPC pipe). Evidence for MPV-02/08..18/20 without mpv.
* wmf_playback.rs: type 99 (IPC-03), handshake off screen (IPC-04/06, PLAY-04),
  transparent PNG (WMF-03).
* native_players.rs: libVLC property effects by window capture, filters off
  without hardware decoding, reload, screenshot success/failure.
* tests/fixtures/media-LivelyProperties.json = upstream's shipped media controls.

## Previous checkpoint (the libVLC fault described below is the one above)

### Media player tested checkpoint — 2026-12-16

WMF and mpv focused checks pass. libVLC remains **partially verified**: its
3.0.21 D3D11VA decoder reproducibly crashes inside native `player_stop` when
closed immediately after a loop restart. Full parity and the 90% performance
target are not claimed. No long performance benchmark was run by this agent.

## Stable artifact and commands

Validated debug binary:
`D:\lively-rs\target-lively-player-media\debug\Lively_Player_Media.exe`.
Packaging must rename it to **Lively.Player.Media.exe** (`launch::PLAYER_EXE`).
Root owns packaging/release builds; this checkpoint does not claim release
binary validation. Only this crate was edited; no commits were made.

All commands used PowerShell, cwd `D:\lively-rs`:

```powershell
$env:CARGO_TARGET_DIR='D:\lively-rs\target-lively-player-media'
$cargo="$env:USERPROFILE\.cargo\bin\cargo.exe"
& $cargo fmt -p lively-player-media
& $cargo clippy -p lively-player-media -j 2 --all-targets -- -D warnings
& $cargo test -p lively-player-media -j 2 -- --test-threads=1
```

Final fmt/clippy exit codes: **0/0**. Clippy tail:

```text
Checking lively-player-media v3.0.0-alpha.1 (D:\lively-rs\crates\lively-player-media)
Finished `dev` profile [unoptimized + debuginfo] target(s) in 3.37s
```

Cargo still emits existing root-manifest unused workspace dependency warnings
for lively-gallery, lively-ml and lively-player-media. No Rust/clippy warning
was suppressed to obtain the result.

Final full suite: **19 passed including one doctest; 3 external-runtime tests
explicitly ignored; 0 failures**. Breakdown: native volume/mute unit 1,
contracts 10, real Windows fake-mpv-pipe integration 1, WIC/GDI/GIF test 1,
native WMF process tests 5, doctest 1. Tail:

```text
test result: ok. 5 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 23.86s
Doc-tests lively_player_media
running 1 test
test crates\lively-player-media\src\mpv\mod.rs - mpv (line 5) - compile ... ok
test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
all doctests ran in 1.72s; merged doctests compilation took 1.60s
```

## Explicit native runtime tests

```powershell
$env:LIVELY_TEST_MPV_EXE="$env:LOCALAPPDATA\Programs\Lively Wallpaper\Plugins\Mpv\mpv.exe"
$env:LIVELY_TEST_LIBVLC_DIR=Join-Path $env:TEMP 'lively-rs-media-native-3.0.21'
& $cargo test -p lively-player-media -j 2 --test native_players mpv_real -- --ignored --test-threads=1 --nocapture
& $cargo test -p lively-player-media -j 2 --test native_players libvlc_corrupt -- --ignored --test-threads=1 --nocapture
```

Both **pass** individually:

```text
test mpv_real_playback_pipe_pause_seek_volume_properties_screenshot_and_quit ... ok
test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 2 filtered out; finished in 3.04s
test libvlc_corrupt_file_reports_failed_load_and_exit_87 ... ok
test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 2 filtered out; finished in 1.33s
```

The mpv test copies the executable/adjacent DLLs into its temp directory,
redirects shader caches there, and uses no configuration. Its explicit
`--hr-seek=yes` makes the percent-seek timestamp assertion independent of the
generated two-second fixture's keyframe/GOP layout. Production defaults keep
upstream's seek arguments. Saved properties, pause/frozen position, resume,
volume, aid mute, percent seek, JPEG content, quit=0 were read back from real
mpv. Its protocol returns volume as 35.0 and a disabled aid as JSON false.

The **failing/open** hardware libVLC reproduction is:

```powershell
& $cargo test -p lively-player-media -j 2 --test native_players libvlc_real -- --ignored --test-threads=1 --nocapture
```

It reaches successful first-frame PNG validation (correct grey pixels,
not green), all property/reload/pause/resume commands, two real EndReached
replays and a second successful snapshot. On immediate close after restart:

```text
assertion `left == right` failed
  left: Some(-1073741819)
 right: Some(0)
test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 1 filtered out; finished in 7.83s
```

`-1073741819` is `0xC0000005`. Temporary teardown tracing localized this inside
`libvlc_media_player_stop`, before player_release/FreeLibrary, while D3D11VA
initialization was still allocating decoder surfaces. Tracing was removed.
Keeping callback userdata alive through stop did not fix the fault. Core must
retain process isolation and timeout/kill cleanup; LVLC is not fully verified.
The failing hardware log is `%TEMP%\lively-rs-media-native-validation.log`;
the passing corrupt-file log is `%TEMP%\lively-rs-media-corrupt-validation.log`.

## Behaviors implemented and verified

| Reference / parity rows | Rust items and evidence |
| --- | --- |
| Wmf MainWindow.xaml/.cs; WMF-01/02 | `wmf::{run,run_picture}`, `wmf::video::Player`: generated H.264, native first frame within deadline, two observed loop wraps, frozen pixels while paused and advancing after resume, native volume/mute readback, clean close/window destruction. |
| WMF-01/03, scaler settings | `geometry`, MFPlay/EVR child surface, `picture`: independent background/ring/crop pixel references for all four video and picture scalers. |
| VideoWmfProcess codec contract | Unknown codec versus missing file sends distinct errors and loaded=false, never success. Literal #, %, Unicode media filenames work via MF byte streams. |
| Wmf App; PLAY-04/13 | `window::HostWindow`: off-screen/no-activate host, taskbar exclusion, owned-window session-ending query returns zero, EOF/close cleanup. Real logoff remains manual. |
| IPC-04/06; PLAY-14 | `ipc`, main panic hook: real HWND/loaded handshake, BOM/CRLF/malformed input/EOF tests, error reporting then continued commands. Forced panic propagation is not yet exercised. |
| VideoMpvPlayer.cs; MPV-01..18/20 | `mpv::{MpvPlayer,build_args,property_commands,translate_message,IpcClient}`: upstream arguments/options, config precedence, rounding/types, defaults restore translation, scaler reset, exit mapping; actual Windows pipe fragmented replies/events/errors/timeout/disconnect; real mpv lifecycle test above. |
| MPV-19 | WIC first-frame JPEG from a real two-frame red/blue GIF, verifies first red frame and actual 1920x960 output metadata. |
| VideoVlcPlayer.cs; VLC-01/02 | `launch::vlc_exe_args`: exact scaler, screensaver and hardware-decoding arguments. External VLC control no-ops remain core's responsibility. |
| Vlc Form1.cs; LVLC-01..06 | `vlc::Session`, `vlc::properties`, `vlc::snapshot`: mappings and scaler unit checks; hardware native playback/loop/properties/reload/snapshots reached, but close race stays open. Corrupt input now exits 87 with loaded=false. Hardware-off visual validation remains open. |

## Intentional fixes and renderer changes

The prior legacy-HWND IMFMediaEngine output ignored destination offsets and
preserved aspect ratio in fill mode. WMF now uses MFPlay/EVR in an owned child
window, with explicit source crop and aspect mode. Windows schedules/decodes/
renders it; Rust has no frame polling or pixel-copy loop. WIC images are
decoded on load/resize and painted with GDI. Native callback events are filtered
to those the window loop consumes.

Off-screen DWM full-content capture omits GDI pixels on this machine. Tests use
standard WM_PRINT for image/background pixels and full-content capture for
swap-chain video pixels; they do not silently accept black picture output.
WM_PRINT handling flushes GDI before the requesting process reads the bitmap.
WMF-04's complete core screenshot path remains an end-to-end integration gap.

libVLC 3.0.21 D3D11 adjust snapshots were green; upstream's filter disable/
re-enable workaround also races native filter recreation. Snapshot requests
now create an on-demand software/dummy-output/no-audio instance at the live
timestamp, wait on native events and SnapshotTaken within five seconds, and
release it immediately. A separate instance is necessary because libVLC 3's
snapshot completion callback is instance-global. Normal playback keeps its
hardware setting. No extra snapshot work exists without a request.

Other fixes: preserve mpv preview borders after readiness; clear stale panscan
for every scaler; preserve/skip unknown future saved property controls while
applying later known controls; GUID pipe names; pass libVLC hardware=false
through launch; announce libVLC load only on video-output creation; treat
EndReached before any vout as failed input rather than infinitely reopening a
corrupt file. Native property values persist across vout recreation, so bulk
restore no longer toggles filters during playback.

## Core API and runtime requirements

* `launch::{wmf_player_args,libvlc_player_args,vlc_exe_args}` return individual
  unquoted arguments for `Command::args`. `LibVlcLaunch` includes media,
  property path, hardware flag, theme, geometry and optional libvlc directory.
* One upstream JSON `IpcMessage` per stdout/stdin line. `msg_hwnd` precedes
  `msg_wploaded`. Start with volume zero, attach/move HWND, then set volume.
  Empty stdin/EOF or close requests shutdown. Malformed lines report errors.
* `launch::codec_error` recognizes `MediaCodecMissing: ` before loaded=false.
  CLI errors=87, missing native plugin/exports=126, native VLC failure=87,
  normal WMF close=0. The documented native VLC close fault violates normal
  close on the affected runtime and remains visible to core's process watcher.
* `mpv::MpvOptions`, `MpvPlayer::{spawn,wait_ready,start}` expose HWND/PID,
  cancellation/terminate, play/pause, volume/mute, percent seek, properties,
  scaler, screenshot, process/output events and exit status. Drop kills only
  the process that instance started. Synchronous APIs can be shared by core.
* WMF/MFPlay/EVR and WIC are Windows components; decoding needs installed
  codecs. libVLC is optional and dynamically loads x64 libVLC 3 DLL exports.
  Supply libvlc.dll, libvlccore.dll and plugins/. Search explicit directory,
  else working/executable directories, also trying libvlc/win-x64 layout.
* Upstream-pinned VideoLAN.LibVLC.Windows 3.0.21 was extracted for tests only
  to `%TEMP%\lively-rs-media-native-3.0.21` (NuGet package 89,989,754 bytes).
  No installed Lively data, registry or desktop wallpaper was changed.

Remaining manual/integration gaps: mixed-monitor DPI, real OS logoff,
graphics-device loss, core WMF screenshots, alternate codecs/streams/audio,
external VLC executable controls and native libVLC hardware-off visual output.
No PARITY.md row was edited; root owns the global parity ledger.
