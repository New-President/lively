# Parts by others

Rustly is licensed under the GPL-3.0 (file `LICENSE`). Its source, with all build scripts, is at
<https://github.com/New-President/Rustly>. The tag of each release is the exact source of that release.

The Rust libraries in the programs and their licence texts are in `THIRD_PARTY_LICENSES.txt`. This file lists the rest.

## In the installer

| Part | Licence | Notes |
|---|---|---|
| Icons, pictures and texts of Lively, the pictures of Setup | GPL-3.0 | From [Lively Wallpaper](https://github.com/rocksdanister/lively) by Dani John and its translators. The languages of Setup name their translators in their files. |
| FFmpeg n8.0, in `lively-ffmpeg.dll` | LGPL-2.1-or-later | Built without its GPL, version 3 and nonfree parts by `scripts/ffmpeg/`, which names the exact sources. You can replace the DLL by one of your own. Text in `licenses/`. |
| dav1d 1.5.1, in `lively-ffmpeg.dll` | BSD-2-Clause | Text in `licenses/`. |
| zlib 1.3.1, in `lively-ffmpeg.dll` | Zlib | Text in `licenses/`. |
| Wallpapers and themes | One for each | From upstream's release 2.2.1.0. Each wallpaper keeps its licence file. Matrix Rain has none in upstream either; its `LivelyInfo.json` names its source. |
| Setup | Inno Setup licence | Made with [Inno Setup](https://jrsoftware.org/isinfo.php). |

The colours of HDR videos are calculated with the formulas of libplacebo (LGPL-2.1-or-later), written anew in
`crates/lively-player-media/src/native/hdr.rs` and `filter.hlsl`.

## Fetched from their makers when they are needed

| Part | Licence | When |
|---|---|---|
| Microsoft Edge WebView2 | Microsoft's terms | By Setup, if the PC does not have it |
| mpv | GPL-2.0-or-later | For the first wallpaper that Rustly's own player cannot show |
| Microsoft Visual C++ runtime | [Microsoft's terms](https://learn.microsoft.com/en-us/cpp/windows/redistributing-visual-cpp-files) | With mpv, which needs it |
| MiDaS depth model | Its own | When you make the first depth wallpaper |

## If you build a package yourself

- `package.ps1 -IncludeMpv` and `-IncludeVlc` put mpv or VLC into the package. Both are under the GPL, and some
  plugins of VLC have licences of their own. Add their licence texts to `licenses/` and offer their source.
- Run `python scripts/third-party-licenses.py` after a change of `Cargo.lock`. A test tells you when it is needed.
