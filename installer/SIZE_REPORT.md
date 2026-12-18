# Packaging size work, 2026-12-18

The installer is built and inspected without running Setup or any installed
Lively application. The 20.8 MiB target is still blocked by bundled native
players and content. All sizes below use 1 MiB = 1,048,576 bytes.

## Measurements

The previous installer is 473,110,891 bytes (451.19 MiB). The rebuilt installer
is 161,463,857 bytes (153.98 MiB), a 65.87% reduction from that build and 25.96%
smaller than upstream. It is
still 7.40 times the 20.8 MiB target. The actual upstream 2.2.1.0 installer is
218,063,717 bytes (207.96 MiB).

| Component | Before, MiB | After default, MiB |
|---|---:|---:|
| Complete compressed installer | 451.19 | 153.98 |
| WebView2 prerequisite, uncompressed | 281.72 | 1.90 |
| Standalone VLC | 179.72 | 179.72 |
| Separate libVLC copy | 136.43 | 136.43 |
| mpv directory | 63.52 | 63.52 |
| VC++ prerequisite, temporary at install | 17.99 | 17.99 |
| ONNX runtime DLLs | 13.55 | 13.55 |
| Wallpaper ZIPs | 32.72 | 32.72 |
| Theme ZIPs | 1.31 | 1.31 |
| Rust executables, including screensaver | 37.35 | 37.35 |
| Complete staged installed-file payload | 466.53 | 466.53 |
| Expanded bundle bytes, from ZIP metadata | 43.25 | 43.25 |

Component rows are uncompressed input bytes; they cannot be added to get a
solid-compressed installer size. The staged payload changes from 489,192,092 to
489,194,208 bytes due to manifest/documentation differences; executable bytes
are identical to the previous release package. Neither prerequisite is installed
in the app directory. No installed directory or app-data profile was created or
measured. WebView2's shared runtime size on a missing-runtime machine
is separate from the bootstrapper and was not measured by executing it.

With shared VLC now enabled by default in `scripts/package.ps1` (matching
`crates/lively-core/src/native_factory.rs`, which defaults libVLC to
`<app>/plugins/vlc` when `LIVELY_LIBVLC_DIR` is unset), newly staged packages
drop the duplicate 136.43 MiB `libvlc/win-x64` copy and total about 330.10 MiB
uncompressed installed files. The 153.98 MiB compressed installer figure above
was measured before `-SharedVlc` became the default; a rebuilt compressed
installer with shared VLC has not been timed or re-measured here.

Build: Inno Setup 6.7.3, 346.390 seconds on the active development machine.
`innounp -v` confirms the bootstrapper, mpv, standalone VLC and both libVLC DLL
paths, with no offline WebView2 installer. The installer SHA-256 is
`d938c0b0726fbeac94e122e917d7bd67902344c93d5cfeddfa453a76a39ec510`.
Extracting only the bootstrapper with `innounp -x` reproduces the downloaded
bootstrapper's SHA-256. Extraction does not run Setup or the extracted file.
The compiler reports the existing custom-message English fallbacks for
languages without their own `DeleteEverythigMsgBox` translation.

Validation: `python -m unittest -v` in `installer/tests`: 19 tests passed in
35.775 seconds, including a release compile and oversized-bootstrapper rejection.

Throwaway builds of three utilities compare the current release profile with
`opt-level=z`, fat LTO and `strip=symbols`; one codegen unit and `panic=abort`
remain in both. Sizes are measured executable bytes:

| Program | Current profile, bytes | Size profile, bytes |
|---|---:|---:|
| CLI | 1,113,600 | 612,864 |
| Watchdog | 200,192 | 178,688 |
| Screensaver | 1,204,224 | 709,632 |
| Total | 2,518,016 | 1,501,184 |

This saves 1,016,832 bytes (0.97 MiB, 40.38%) across those three binaries.
Builds took 7m32s and 6m33s on the active machine; these elapsed times are not
controlled compiler benchmarks. These builds were not executed. No UI, core or
player profile-size comparison or runtime-performance result is claimed, and
the installer continues to contain the original release binaries. Small
differences from the older utilities' baseline sizes do not establish a profile
effect; the table compares two builds of the same current sources.

## Changes

- Replace the 281.72 MiB offline WebView2 installer with the 1.90 MiB Microsoft
  Evergreen bootstrapper. `PrerequisitesDir` must contain
  `MicrosoftEdgeWebview2Setup.exe` and `VC_redist.x64.exe`. Setup rejects a
  bootstrapper larger than 10 MiB at compile time.
- Check the Evergreen runtime's `pv` registration in the user and machine
  registry views. If present, do not extract or execute the bootstrapper.
  Otherwise execute it synchronously and check runtime registration again.
  A download/install failure stops before uninstalling the previous app.
  Machines without the runtime need internet access. Clean-VM execution remains
  unverified; neither the bootstrapper nor Setup was run on the build machine.
- Use solid `lzma2/ultra64`, a 64 MiB dictionary, 273 fast bytes, one block thread,
  and a separate compression process. The dictionary bounds decompression memory
  while retaining matches across files. Larger dictionaries cost more build and
  install memory; no claim of an exhaustive compression search is made.
- Enable `package.ps1 -SharedVlc` by default when `-RuntimeDirectory` is
  supplied. It validates overlapping file hashes, merges unique libVLC files
  into `plugins/vlc`, and retains additional notices. It changes only the
  staged output. The supplied libVLC tree is an exact 143,061,317-byte subset
  of standalone VLC.

`SharedVlc` now defaults to `$true` in the package script's parameter block,
because `crates/lively-core/src/native_factory.rs` resolves libVLC from
`<app>/plugins/vlc` when `LIVELY_LIBVLC_DIR` is unset (preserving the legacy
`libvlc/win-x64` fallback). Pass `-SharedVlc:$false` when packaging older
core binaries that lack that lookup. The packaging test exercises both modes,
checks that the default shared mode contains one libVLC copy, preserves unique
files and notices, and rejects conflicting versions before creating output.

## Upstream comparison and remaining choices

The actual upstream 2.2.1.0 installer file list contains
`Plugins/Mpv/mpv.exe` (114,091,008 bytes). It contains no VLC executable,
libVLC DLL or WebView2 runtime installer. The current source installer script
under `src/installer/` labels itself 2.2.1.4 and recursively packages `Release/*`;
it has no player-download step. Neither the Rust core's `native_factory.rs` nor
the UI's `missing_players` path downloads absent players. Missing backends are
reported or filtered out. They cannot simply be removed without affecting
availability.

Options requiring a separate product decision or crate work:

1. Shared VLC is now enabled by default in `scripts/package.ps1` alongside the
   core lookup in `crates/lively-core/src/native_factory.rs`. This preserves
   both VLC backends and removes 136.43 MiB from newly staged installed files
   (compressed installer size savings remain to be measured on the next full
   release installer build).
2. Add verified player downloads and first-use progress/retry handling, or a
   separate optional-player installer. This makes the initial download smaller
   while preserving access to all backends, at the cost of network access and
   extra implementation. The player bytes still occupy disk when installed.
3. Make bundled wallpapers/themes downloadable, with a first-run library and
   offline behavior defined explicitly. Their current ZIPs total 34.02 MiB,
   already above the entire installer target, and expand to 43.25 MiB of profile
   content. The core currently extracts them into the user's library/themes;
   removing the ZIPs alone would remove that content. Cache retention and logs
   require separate runtime changes. No profile-size reduction is claimed here.
4. Consider Rust profile experiments only after measuring runtime performance.
   The existing release profile already uses `opt-level=3`, thin LTO, one codegen
   unit, aborting panics and stripped debug information. Size-oriented
   `opt-level="z"`/`"s"`, fat LTO and `strip="symbols"` may trade compile speed,
   debuggability or execution speed for size. Removing features is not part of
   this change. Root `Cargo.toml` is unchanged.

## Reproduction

The Rust profile experiment builds only `lively-cli`, `lively-watchdog` and
`lively-screensaver` twice with `cargo build --release -j 2`. Its target is
`CARGO_TARGET_DIR=D:/lively-rs/target-review/size-target`. The first build uses
the unchanged repository release profile. The second sets only process-local
`CARGO_PROFILE_RELEASE_OPT_LEVEL=z`, `CARGO_PROFILE_RELEASE_LTO=fat` and
`CARGO_PROFILE_RELEASE_STRIP=symbols`. Neither root profile settings nor the
programs in the measured installer are changed. This experiment cannot establish
the UI/core/player sizes or their runtime performance.
After recording the measurements and retaining the six executables under
`target-review/installer-size/rust-profiles/`, the temporary
`target-review/size-target/` build directory is removed.

Download the Evergreen bootstrapper from Microsoft's published link:
<https://go.microsoft.com/fwlink/p/?LinkId=2124703>. Verify its Authenticode
signature before packaging. The measured file is 1,993,952 bytes, SHA-256
`aa0d34bc63ae42c4f6164c2ee6ecfdf573004a2d073234ef23394a8d8ada2577`,
with Windows reporting a valid Microsoft Corporation signature. Evergreen
downloads may change over time.

Stage a release with `scripts/package.ps1`, then compile `installer/lively.iss`
with `/DSideBySide`, `/DPackageDir=<stage>`, `/DPrerequisitesDir=<prerequisites>`
and `/O<output>`. A replacement identity instead uses `-Identity Upstream` and
`/DRelease`. Build outputs for this audit are under
`target-review/installer-size/`. Use `innounp -v <installer>` to list files;
`innounp -l` lists languages, not files. No installer execution is necessary.

Run `python -m unittest -v` in `installer/tests`. Compiler tests validate the
release script and reject an oversized bootstrapper without running Setup.
Runtime checks for installed/missing WebView2, network failure, upgrades and
uninstallation still need an isolated Windows VM.

Sources: [Microsoft WebView2 deployment](https://learn.microsoft.com/en-us/microsoft-edge/webview2/concepts/distribution),
[Inno compression](https://jrsoftware.org/inno-setup/documentation/topic_setup_compression.htm).
