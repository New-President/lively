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
| `WM RECT <x> <y> <width> <height>` | Rust extension: restore the window rectangle in physical pixels. x/y are signed i32, width/height positive u32. |

The first five commands match upstream `RunnerService.cs` and
`MainWindow.xaml.cs:154-206`. `WM RECT` is a Rust runner extension. Navigation
commands clear stale settings rows. `--trayWidget true` initially opens Control
panel; `--appUpdate true` initially opens Updates and takes precedence.

EOF ends only the listener. The UI continues until its window is closed. Blank,
unknown, invalid UTF-8 and oversized (>1024 byte) records are ignored, so a bad
record cannot break later commands. Ignoring blank/malformed input corrects
upstream's early listener exit and unsafe two-token indexing.

The protobuf request channel remains separate: the default Rust pipe comes from
`lively_ipc::default_pipe_name()`. `LIVELY_UI_TEST_PIPE` overrides it and is
inherited from the core environment. Runtime `resources/*.json` must be beside
`Lively.UI.exe`. This protocol does not require stdout redirection.

The runner should also set `LIVELY_DATA_DIR` to its active data root, including
when selected by `--data-dir`. Media property defaults are resolved below that
root's `Mpv` folder, independently of the user-movable WallpaperDir. The UI never
guesses an installed application's profile to locate missing defaults.

Validation: protocol parser tests and a real redirected-child-stdin integration
test apply every command through the actual Slint dispatcher on a software
backend. All passed after the parent's benchmark hold was explicitly released.

## Creation lifecycle contract

Regular file/URL imports call the core's `CreateWallpaper` RPC with the detected
wallpaper category. ZIP imports use the common safe extraction code into the
explicit library root. No regular file is silently accepted by the UI.

The core's planned Create/Edit implementation returns only after final user
acceptance/cancellation. It is still unimplemented in the core snapshot inspected
during this continuation. Before enabling that lifecycle, move Create/Edit onto
an independent cancellable operation so the normal worker queue remains available
for settings and cancellation. Dropping the tonic future will cancel the core's
request-ID operation. The current generic eight-second timeout is unsuitable for
that interactive future. UI source must not be presented as completing this flow.
