# Testing Rustly

[PARITY.md](PARITY.md) names the check of every behaviour. This page says how to run them.

## Every change

These are the checks of `.github/workflows/ci.yml`. They touch neither an installed Rustly nor the desktop:

```powershell
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked
python -m unittest discover -s bench -p "test_*.py"
python -m unittest discover -s installer/tests -p "test_*.py"
```

GitHub runs them on twelve computers at once. `scripts/ci.py` puts each test program into a group by itself, so a new one
needs no change there. A computer reuses the test programs of an earlier run when nothing changed that they are built from.
The workflow `repeat.yml` runs one test program several times, to find tests that fail only now and then.

## Tests that need more

Tests that start the real programs, open windows, play sound or need other files are marked `#[ignore]` with the reason.
Build the programs and helpers first, then name the test file:

```powershell
cargo build --workspace --bins --examples --locked
cargo test -p lively-core --locked --test rpc -- --ignored --test-threads=1
```

| Tests | What they need |
|---|---|
| lively-core: `web_real`, `web_e2e`, `web_close`, `web_input` | `LIVELY_WEB_PLAYER` and WebView2 |
| lively-core: `native_media` | `LIVELY_MPV`, `LIVELY_LIBVLC_DIR` |
| lively-core: all others | Nothing else |
| lively-player-media: `native_players` | `LIVELY_TEST_MPV_EXE`, `LIVELY_TEST_LIBVLC_DIR` |
| lively-player-media: `native_playback` | `LIVELY_FFMPEG`, some also `LIVELY_TEST_MEDIA`; a quiet PC |
| lively-player-media: `native_compare` | An `mpv.exe`; it measures and proves nothing by itself |
| lively-ml: `inference` | `LIVELY_MIDAS_MODEL` and `LIVELY_ORIGINAL`; `tests/fetch-midas-reference.ps1` fetches the model |
| lively-common: `upstream_metadata` | `LIVELY_UPSTREAM_DATA_SAMPLES`, `LIVELY_UPSTREAM_WALLPAPER_BUNDLES` |
| lively-sysinfo: `hardware`, `audio` | A graphics card, a network, a sound output; plays a quiet tone |
| lively-desktop: `supervised_create_real_workerw` | A Windows session to throw away, because it changes the real desktop |

| Variable | What it names |
|---|---|
| `LIVELY_WEB_PLAYER`, `LIVELY_MEDIA_PLAYER`, `LIVELY_WATCHDOG`, `LIVELY_UI` | That program |
| `LIVELY_MPV`, `LIVELY_TEST_MPV_EXE` | `mpv.exe` |
| `LIVELY_LIBVLC_DIR`, `LIVELY_TEST_LIBVLC_DIR` | The folder with `libvlc.dll` of VLC 3 |
| `LIVELY_FFMPEG` | `lively-ffmpeg.dll` |
| `LIVELY_TEST_MEDIA` | Videos, separated by `;` |
| `LIVELY_ORIGINAL` | A checkout of the branch `old-lively` |

### Comparing with the original source

A few scripts read the C# source of the original:

```powershell
git worktree add ../lively-original old-lively
$env:LIVELY_ORIGINAL = Resolve-Path ../lively-original
python crates/lively-ui/scripts/test_resources.py
```

They are `scripts/convert_resources.py` of `lively-core` and `lively-ui`, which make the language files,
`test_resources.py` of `lively-ui`, and the references of the tests of the command line (`regenerate.ps1`) and the depth
model (`midas-reference.ps1`).

## Checks of the installed app

These scripts use the app as a person does, with real clicks, and look at the screen, the sound and the files. They run
only in Windows Sandbox or a virtual machine. Do nothing else on the PC meanwhile: a busy one makes checks of times fail.

### In Windows Sandbox

```powershell
pwsh -File scripts/run-sandbox-tests.ps1 -PackageDirectory '<package>' -InstallerPath '<installer>' `
    -RpcToolPath '<folder>\sandbox_rpc.exe' -WebView2Path '<folder of msedgewebview2.exe>' -VerifyScript sandbox-verify.ps1
```

| Script | What it checks |
|---|---|
| `sandbox-verify.ps1` | Desktop layer, a crash of Explorer, watchdog, screensaver, silent setup |
| `sandbox-verify-part2.ps1` | Errors at the start, tray menu, diagnosis, shutdown |
| `sandbox-verify-part2-b.ps1` | Input, desktop icons, pausing on the lock screen, screensaver |
| `sandbox-verify-part2-c.ps1` | Setup while the app runs, restart by Windows, web wallpapers |
| `sandbox-verify-part2-d.ps1` | Language, theme and tray |
| `sandbox-verify-part2-d2.ps1` | Updates, messages, previews |
| `sandbox-verify-win11.ps1` | What only Windows 11 shows |
| `sandbox-verify-gsmtc.ps1` | The song that plays |

`sandbox_rpc.exe` is an example of `lively-core`. Some scripts want more files beside it: `gsmtc_publisher.exe`, an example
of `lively-sysinfo`, for the song; a short video `sample_lib29.mp4` and `Lively.TestUpdater.exe`, the core built with
`--features test-loopback-updater`, for `part2-d2`.

`sandbox-screenshots.ps1` takes the pictures of the README the same way. Its package needs one more folder, `packs`, with the
archives of `scripts/build-wallpaper-packs.py`.

### In a virtual machine

The scripts in `scripts/vm/` check what the Sandbox cannot show. They need VMware Workstation. `new-vm.ps1` makes a machine
with Windows 10 and a snapshot named `clean`. `run-guest.ps1` returns to that snapshot, runs one script and collects the
results:

```powershell
pwsh -File scripts/vm/new-vm.ps1 -Iso '<win10.iso>' -Directory '<folder>'
pwsh -File scripts/vm/run-guest.ps1 -Vmx '<folder>\<vm>.vmx' -Script verify-desktop.ps1 -OutputDirectory '<output>' `
    -Files '<folder>\lively_installer.exe,<folder>\sandbox_rpc.exe,<folder>\sample.mp4,<folder>\Lively.scr'
```

| Script | What it checks |
|---|---|
| `verify-clean-setup.ps1` | Setup and one wallpaper of each kind on Windows 10 1903 with nothing installed |
| `verify-installer.ps1` | Upgrades from the original and from an earlier rewrite, uninstalling while the app runs |
| `verify-setup.ps1` | Pages and languages of Setup, and the question after uninstalling |
| `verify-msix.ps1` | The MSIX package |
| `verify-interface.ps1` | The interface with real clicks and keys (`-Displays 3`) |
| `verify-desktop.ps1` | Tray, two displays with different scaling, screensaver |
| `verify-win10.ps1` | Desktop layer, taskbar and input on two displays |
| `verify-session.ps1` | Taskbar themes, locking and unlocking |
| `verify-signout.ps1` | Signing out while a video plays |
| `verify-online.ps1` | Volume, Shadertoy, YouTube and media keys (`-Displays 1`, needs the internet) |
| `verify-remote.ps1` | A real Remote Desktop connection, with the client from `scripts/vm/rdp-client/` |
| `verify-hardware.ps1` | A battery and sound outputs, with the virtual drivers of `new-virtual-hardware.ps1` |

The head of each script names its files. With Microsoft's offline WebView2 installer among them, as `webview-offline.exe`,
Setup downloads nothing.

### By hand

Scripts cannot say whether something looks or feels right. Before a release, take ten minutes with
`run-isolated.ps1 -Desktop` ([how](BUILD.md#try-it-beside-an-installed-lively)):

1. Open every page and every group of the settings, in light and dark. Nothing overlaps or is cut off.
2. Set a video, a picture, a GIF and a web page. None appears with a flash.
3. Open a full-screen program and close it. The wallpaper stops, and goes on where it was.
4. Move the sliders of a web wallpaper. It follows at once.
5. If you have them: unplug a monitor, run on battery, use a touch screen or a pen.

## Speed

[bench/WHOLE_APP.md](../bench/WHOLE_APP.md) says how the app is measured against the original, and
[bench/RESULTS.md](../bench/RESULTS.md) has the values.
