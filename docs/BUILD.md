# Building Lively

How to build the programs, the package and the installer, and how to publish a release. [TESTING.md](TESTING.md) covers
the tests, and [ARCHITECTURE.md](ARCHITECTURE.md) how the programs work.

## What you need

- Windows 10 version 1903 or later, 64-bit, with PowerShell 7.2 or later
- Rust, the stable MSVC toolchain
- Visual Studio's C++ build tools and the Windows SDK
- Inno Setup 6 for the installer
- Python 3 for the tests of the scripts

The programs need no Visual C++ runtime. Web wallpapers need Microsoft's WebView2, which Setup fetches where it is missing.

## Build

```powershell
cargo build --workspace --locked              # for development
pwsh -File scripts/build-release.ps1          # for a release, into target/release
```

The script builds each program on its own, which makes them smaller, and keeps the path of your user folder out of them.

A release looks for updates only if you name the repository first. Without these variables it makes no such requests:

```powershell
$env:LIVELY_UPDATE_REPO = 'owner/repo'         # stable releases
$env:LIVELY_UPDATE_REPO_BETA = 'owner/repo'    # beta releases
```

## Try it beside an installed Lively

Never start a development build with the data of your own Lively. `run-isolated.ps1` gives it a new, empty data folder
and a pipe of its own:

```powershell
pwsh -File scripts/run-isolated.ps1 -PackageDirectory '<package>' -ShowUi
```

Wallpapers then open as ordinary windows. With `-Desktop` they are behind the icons of the real desktop, and the tray icon
is there too. Close every other Lively first, and quit this one by its tray icon. The data folder stays, and the script
prints where it is.

## Make a package

`package.ps1` collects the built programs and the files they carry with them in a new folder:

```powershell
pwsh -File scripts/package.ps1 -RuntimeDirectory '<runtime>' -OutputDirectory '<package>'
pwsh -File scripts/package.ps1 -RuntimeDirectory '<runtime>' -OutputDirectory '<package>' -Identity Upstream
```

The first package installs beside the original, as "Lively Wallpaper Rust" with its own data. The second replaces the
original and uses its data; this is what releases are made of. [IDENTITY.md](../crates/lively-common/IDENTITY.md) has the
details. `-Profile debug` takes a debug build and needs no runtime folder.

The runtime folder of the releases is `runtime-2.zip` in the release
[`benchmark-inputs-1`](https://github.com/New-President/lively/releases/tag/benchmark-inputs-1). It holds:

| Entry | What it is |
|---|---|
| `lively-ffmpeg.dll`, `licenses/` | The video decoders, built by the workflow `ffmpeg.yml` or `scripts/ffmpeg/build.sh` |
| `bundle/wallpapers/` | `0.zip` with three wallpapers, and the list and pictures of those that the library offers |
| `bundle/themes/` | The themes |
| `THIRD_PARTY_NOTICES.txt` | Where these parts come from |

`scripts/build-wallpaper-packs.py '<wallpapers of the original>' '<output>' '<address>'` makes `bundle/wallpapers/`, and in
`packs/` the archives to put at that address. It needs `pip install pillow`.

mpv and VLC are left out, as VLC is by the original. The app fetches mpv when a wallpaper needs it, from the addresses in
`installer/mpv-download.json`, together with the Microsoft DLLs that mpv needs. When you name another release of mpv there,
check with `dumpbin /dependents` that the list has all of them. `-IncludeMpv` and `-IncludeVlc` package them from the
folders `plugins/` and `libvlc/` of the runtime folder; see [THIRD_PARTY.md](../installer/THIRD_PARTY.md) for the licences.

## Build the installer

```powershell
ISCC.exe /DRelease /DPackageDir='<package>' /O'<output>' installer\lively.iss       # -Identity Upstream
ISCC.exe /DSideBySide /DPackageDir='<package>' /O'<output>' installer\lively.iss    # the default identity
```

Both need the full path of the package and write `lively_installer.exe`.

## Build the MSIX package

```powershell
pwsh -File scripts/package-msix.ps1 -PackageDirectory '<package>' -OutputPath '<output>\lively.msix'
```

It needs a package with `-Identity Upstream`. `-PfxPath` signs it, with the password in `LIVELY_MSIX_PFX_PASSWORD`. Only
upstream's publisher can sign one that updates the app of the Microsoft Store.

## Publish a release

1. Set the version in `Cargo.toml` and `installer/lively.iss` to three numbers. The update check compares it with the tag of
   the release and cannot read words such as "beta".
2. Write [RELEASE_NOTES.md](RELEASE_NOTES.md), and push.
3. `gh workflow run candidate.yml` builds the programs, the package and the installer.
4. Run the [checks](TESTING.md#checks-of-the-installed-app) with that installer.
5. `gh workflow run release.yml -f candidate=<number of the run> -f draft=false` publishes that very file.
