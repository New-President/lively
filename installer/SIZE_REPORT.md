# Size of the installer

Release build of 2026-12-23 against Lively Wallpaper 2.2.1.0. All values are bytes, read from the files themselves.

| | Original | Rewrite | % better |
|---|---:|---:|---:|
| Installer | 218,063,717 | 36,590,094 | 83.2 |
| Installer and the wallpapers fetched at the first start | 218,063,717 | 68,286,406 | 68.7 |
| Installed files | 415,600,140 | 119,203,491 | 71.3 |

The goal is 90 %: at most 21,806,371 for the installer and 41,560,014 for the installed files.

## What it consists of

"In the installer" is each part compressed alone with the installer's settings (LZMA2, 64 MiB dictionary). The
installer compresses everything as one block, so the parts do not add up exactly to its size.

| Part | Installed | In the installer |
|---|---:|---:|
| mpv and the DLLs it needs | 67,484,736 | 20,860,808 |
| `Lively.UI.exe`, the interface with the depth model's runtime | 27,984,384 | 8,014,488 |
| `Lively.exe`, the core | 10,436,608 | 2,980,720 |
| WebView2 setup program, only run where WebView2 is missing | — | 1,872,508 |
| Themes | 1,369,818 | 1,369,520 |
| `Lively.Player.Web.exe` | 3,059,200 | 999,848 |
| One wallpaper and the download list of the others | 826,646 | 824,432 |
| `Livelycu.exe`, the command line | 1,209,856 | 396,684 |
| Languages, licences, documents | 1,473,447 | 294,984 |
| `Lively.Player.Media.exe` | 620,544 | 239,108 |
| `Lively.Watchdog.exe` | 297,984 | 122,432 |

Setup's own program and uninstall data are the rest: 4,425,410 installed.

## What could still go

| Change | Installed | In the installer | What it costs |
|---|---:|---:|---|
| Replace mpv by the app's own player | −67,484,736 | −20,860,808 | In work. Only without loss of formats and settings. |
| Let setup download the WebView2 setup program where WebView2 is missing | 0 | −1,872,508 | Nothing new: that program needs the internet anyway. Not decided. |
| Fetch the themes at the first start, like the wallpapers | −1,369,818 | −1,369,520 | No themes until the first connection. Not decided. |
| Only the operators that today's depth model uses | −1,519,104 | −403,976 | A later model with other operators would not run. Not done. |

Without mpv the installer would be about 15.7 MB (92.8 % better) and the installed files about 51.7 MB (87.6 %).

## Reproduce

[RUST_BUILD.md](../docs/RUST_BUILD.md) builds the package and the installer. The three totals come from
`sizes` in the `results.json` of a [Sandbox run](../bench/WHOLE_APP.md) and from `bundle/wallpapers/download.json`.
