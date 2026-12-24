# Core to UI command channel

The Rust core launches `Lively.UI.exe` with redirected stdin. Write one UTF-8
line per command, ending in LF or CRLF, and **flush each write**. Commands are
case-insensitive. The UI blocks on a dedicated stdin reader and queues every
recognized command onto Slint's event loop. It has no timer or polling loop.

| Command | Effect |
| --- | --- |
| `WM SHOW` | Show, restore from minimized and request focus of the existing window. |
| `LM SHOWBUSY` | Set the library's restoration busy indicator. |
| `LM HIDEBUSY` | Clear the library's restoration busy indicator. |
| `LM SHOWCUSTOMISEPANEL` | Navigate to the display Control panel, matching upstream's dialog target. |
| `LM SHOWAPPUPDATEPAGE` | Navigate to Updates. |
| `LM RELOADSETTINGS` | Rust extension: read the settings from the core again. |
| `LM RELOADLIBRARY` | Rust extension: built-in wallpapers were added; read the library again. |
| `LM DOWNLOAD <0-100>` | Rust extension: per cent of the built-in wallpapers downloaded, shown as a bar in the library. |
| `LM DOWNLOADEND` | Rust extension: hide that bar. |
| `WM LIBRARY_PREVIEW <json>` | Rust extension: open the Create or Edit dialog. |
| `WM LIBRARY_PREVIEW_CLOSED <json>` | Rust extension: that dialog's session has ended. |
| `WM RECT <x> <y> <width> <height>` | Rust extension: restore the window rectangle in physical pixels. x/y are signed i32, width/height positive u32. |

The first five commands match upstream `RunnerService.cs` and
`MainWindow.xaml.cs:154-206`. The two preview commands are described in
[PREVIEW_PROTOCOL.md](../lively-core/PREVIEW_PROTOCOL.md). Navigation
commands clear stale settings rows. `--trayWidget true` initially opens Control
panel; `--appUpdate true` initially opens Updates and takes precedence.

EOF ends only the listener. The UI continues until its window is closed. Blank,
unknown, invalid UTF-8 and oversized (over 64 KiB) records are ignored, so a bad
record cannot break later commands. Ignoring blank/malformed input corrects
upstream's early listener exit and unsafe two-token indexing.

The protobuf request channel remains separate: the default Rust pipe comes from
`lively_ipc::default_pipe_name()`. `LIVELY_UI_TEST_PIPE` overrides it and is
inherited from the core environment. The program contains all languages; no files
are needed beside it. This protocol does not require stdout redirection.

The runner should also set `LIVELY_DATA_DIR` to its active data root, including
when selected by `--data-dir`. Media property defaults are resolved below that
root's `Mpv` folder, independently of the user-movable WallpaperDir. The UI never
guesses an installed application's profile to locate missing defaults.
