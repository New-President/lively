# Product identity and default data folders

`lively_common::identity` decides which per-user folders and startup value a Lively Rust
process uses. Resolving never writes, migrates or reads an upstream folder.

| | `Identity::Rust` (default) | `Identity::Upstream` (deliberate replacement) |
|---|---|---|
| Product name | Lively Wallpaper Rust | Lively Wallpaper |
| Data folder | `%LOCALAPPDATA%\Lively Wallpaper Rust` | `%LOCALAPPDATA%\Lively Wallpaper` |
| Temp cache | `%TEMP%\Lively Wallpaper Rust` | `%TEMP%\Lively Wallpaper` |
| Run value | `LivelyRust` | `Lively` |

Both identities keep the per-user Rust pipe `Grpc_LIVELY-RS:<sid>:<session>` and the window
class `LivelyRust.Core.MessageWindow`; the legacy JSON, DPAPI entropy and
`grpc_pipe_name` helpers are unchanged.

**Selection.** `Upstream` is chosen only by the file `Lively.identity` (content exactly
`upstream`) beside `Lively.exe`. `scripts/package.ps1 -Identity Upstream` writes it, setup's
`/DRelease` requires it and `/DSideBySide` refuses it. No marker means `Rust`; any other
content is an error. There is no choice by environment variable, registry or an existing
upstream folder.

**Data folder precedence** (`Profile::resolve`): explicit `--data-dir` argument, then a
non-empty `LIVELY_DATA_DIR`, then the identity default. An explicit or environment folder
keeps its temp cache inside itself (`<data>\temp`); the default uses the OS temp folder.
`CommonPaths::for_current_user()` is the default profile of the current identity.
`CommonPaths::new` keeps upstream's cache layout for fixtures, and
`SettingsModel::default().wallpaper_dir` is below the Rust folder (`lively-models`
`RUST_DATA_FOLDER`).

Tests: `tests/identity.rs` (10, fixtures only) and the models test
`default_wallpaper_dir_is_the_rust_product_folder_never_upstream`.
