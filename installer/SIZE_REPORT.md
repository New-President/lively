# Size of the installer

Release build of 2026-12-24 against Lively Wallpaper 2.2.1.0. All values are bytes, read from the files themselves.
The installed files are the package plus the 4,425,410 bytes that setup adds, which were last measured on 2026-12-23.

| | Original | Rewrite | % better |
|---|---:|---:|---:|
| Installer | 218,063,717 | 16,188,365 | 92.6 |
| Installer and the wallpapers fetched at the first start | 218,063,717 | 47,884,677 | 78.0 |
| Installed files | 415,600,140 | 47,434,268 | 88.6 |

The goal is 90 %: at most 21,806,371 for the installer and 41,560,014 for the installed files. The installer is there;
the installed files are 5,874,254 too large.

## What it consists of

"In the installer" is each part compressed alone with the installer's settings (LZMA2, 64 MiB dictionary). The
installer compresses everything as one block, so the parts do not add up exactly to its size.

| Part | Installed | In the installer |
|---|---:|---:|
| `Lively.UI.exe`, the interface with the depth model's runtime | 20,482,560 | 6,665,821 |
| `lively-ffmpeg.dll`, the video decoders | 8,826,368 | 2,703,948 |
| `Lively.exe`, the core | 5,724,672 | 1,942,362 |
| WebView2 setup program, only run where WebView2 is missing | — | 1,872,508 |
| `Lively.Player.Web.exe` | 1,590,272 | 626,337 |
| Languages, licences, documents, screen saver | 1,427,754 | 287,467 |
| Themes | 1,369,818 | 1,369,464 |
| Microsoft DLLs for mpv, which is downloaded when a wallpaper needs it | 879,168 | 208,767 |
| `Lively.Player.Media.exe` | 849,408 | 356,488 |
| Three wallpapers and the download list of the others | 826,646 | 824,376 |
| `Livelycu.exe`, the command line | 753,152 | 292,446 |
| `Lively.Watchdog.exe` | 279,040 | 117,741 |

Setup's own program and uninstall data are the rest: 4,425,410 installed.

## What was done

| Change | Effect |
|---|---|
| Compile for small size, but drawing, pictures, the depth model, sound and video for speed, and optimise each program as a whole (`lto = "fat"`) | Most of 30.5 to 20.5 MB for the interface; every program is smaller |
| Build only the 18 texts per language into the core that it shows, not all 384 | −1.26 MB |
| Own code for the 128 frequencies of the sound spectrum instead of `rustfft` | about −0.7 MB; 78 instead of 43 µs, ten times a second, while a wallpaper listens |
| Leave out root certificates that were never used; decode pictures in one place | about −0.4 MB |

Compiling everything for small size had been measured before and dropped, because scrolling the library took more
processor time. With the hot code excepted and the interface's own waste removed, scrolling takes half the cycles it
took before. Building the depth model's runtime small as well would save 0.9 MB, but it then needs 1.7 times the
processor time.

## What is in the interface

By the linker's map, in MB: Slint with the generated pages and the interface's own code 5.8, word lists for Thai, Lao,
Khmer, Burmese, Chinese and Japanese 3.0, the depth model's runtime 2.4, text shaping and glyphs 1.6, picture formats
1.3, SVG 0.7. The rest is mostly the standard library and networking.

## What could still go

| Change | Installed | What it costs |
|---|---:|---|
| Compress or share the word lists for text | up to −3.0 MB | A patched text library. Leaving them out would break lines and select words worse in these languages. |
| One library for the code that the programs share | up to −2.2 MB | All programs must be rebuilt around it, and start and memory must not suffer. |
| Only the operators that today's depth model uses | −1.5 MB | A later model with other operators would not run. |
| Fetch the themes at the first start, like the wallpapers | −1.4 MB | No themes until the first connection. Not decided. |
| Fetch the Microsoft DLLs together with mpv | −0.9 MB | Only mpv needs them. |
| Draw the few SVG icons with own code | up to −0.9 MB | A patched Slint: its window code always brings SVG along. |
| Only the texts that the interface shows in its language files | −0.5 MB | Some names are put together while running, so a text could go missing unnoticed. |
| Let setup download the WebView2 setup program where WebView2 is missing | 0 (−1.9 MB in the installer) | That program needs the internet anyway. Not decided. |

## Reproduce

[RUST_BUILD.md](../docs/RUST_BUILD.md) builds the package and the installer. A new measurement of the
three totals comes from `sizes` in the `results.json` of a [Sandbox run](../bench/WHOLE_APP.md) and from `bundle/wallpapers/download.json`.
