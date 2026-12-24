# Size of the installer

Release build of 2026-12-25 against Lively Wallpaper 2.2.1.0. All values are bytes, read from the files themselves.
The installed files were measured after a real setup: the package plus the 4,421,536 bytes that setup adds.

| | Original | Rewrite | % better |
|---|---:|---:|---:|
| Installer | 218,063,717 | 14,646,459 | 93.3 |
| Installed files | 415,600,140 | 40,950,194 | 90.1 |

The goal is 90 %: at most 21,806,371 for the installer and 41,560,014 for the installed files. Both are met, the
installed files by 609,820 bytes.

## What it consists of

"In the installer" is each part compressed alone with the installer's settings (LZMA2, 64 MiB dictionary). The
installer compresses everything as one block, so the parts do not add up exactly to its size.

| Part | Installed | In the installer |
|---|---:|---:|
| `Lively.UI.exe`, the interface with all languages and the depth model's runtime | 17,284,608 | 6,099,253 |
| `lively-ffmpeg.dll`, the video decoders | 8,035,328 | 2,533,892 |
| `Lively.exe`, the core | 5,222,400 | 1,972,444 |
| WebView2 setup program, only run where WebView2 is missing | — | 1,872,508 |
| `Lively.Player.Web.exe` | 1,526,784 | 633,205 |
| Themes | 1,369,818 | 1,369,459 |
| `Lively.Player.Media.exe` | 971,264 | 417,208 |
| Three wallpapers, and the list and pictures of the nine that can be downloaded | 923,420 | 916,853 |
| `Livelycu.exe`, the command line | 733,184 | 300,606 |
| `Lively.Watchdog.exe` | 277,504 | 120,113 |
| Licences, documents, screen saver, the download list for mpv | 184,348 | 39,355 |

Setup's own program and uninstall data are the rest: 4,421,536 installed.

## What was done

| Change | Effect |
|---|---|
| Compile for small size, but drawing, pictures, the depth model, sound and video for speed, and optimise each program as a whole (`lto = "fat"`) | Most of 30.5 to 20.5 MB for the interface; every program is smaller |
| Build only the 18 texts per language into the core that it shows, not all 384 | −1.26 MB |
| Own code for the 128 frequencies of the sound spectrum instead of `rustfft` | about −0.7 MB; 78 instead of 43 µs, ten times a second, while a wallpaper listens |
| Leave out root certificates that were never used; decode pictures in one place | about −0.4 MB |
| Compress the languages into the interface instead of 47 files beside it | −0.9 MB |
| Halve the word lists for Thai, Chinese and similar scripts, without a change in where lines break | −1.5 MB |
| Draw the icons without all of SVG; share one JPEG decoder; build in only the image encoders in use; build each program on its own with shorter source paths | together −2.1 MB in the interface and −0.5 MB in the core |
| Fetch the Microsoft DLLs together with mpv, the only program that needs them | −0.9 MB |
| Build the video decoders without unused tables and names; the same decoders | −0.5 MB |

Compiling everything for small size had been measured before and dropped, because scrolling the library took more
processor time. With the hot code excepted and the interface's own waste removed, scrolling takes half the cycles it
took before. Building the depth model's runtime small as well would save 0.9 MB, but it then needs 1.7 times the
processor time.

## What could still go

| Change | Installed | What it costs |
|---|---:|---|
| One library for the code that the programs share | up to −2.2 MB | All programs must be rebuilt around it, and start and memory must not suffer. |
| Only the operators that today's depth model uses | −1.5 MB | A later model with other operators would not run. |
| Fetch each theme when it is wanted, like the wallpapers | −1.4 MB | A theme needs a connection once. Not decided. |
| Only the texts that the interface shows in its language files | −0.5 MB | Some names are put together while running, so a text could go missing unnoticed. |
| Let setup download the WebView2 setup program where WebView2 is missing | 0 (−1.9 MB in the installer) | That program needs the internet anyway. Not decided. |

## Reproduce

[RUST_BUILD.md](../docs/RUST_BUILD.md) builds the package and the installer. A new measurement of the
two totals comes from `sizes` in the `results.json` of a [Sandbox run](../bench/WHOLE_APP.md).
