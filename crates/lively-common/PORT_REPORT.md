# Models/common implementation handoff

Implemented in `crates/lively-models` and `crates/lively-common`; no commits, branch changes, edits to another crate, installed-app configuration changes, or subagents. Cargo remained idle until `bench/results/baseline-upstream-3.json` existed. Builds used the assigned target directories and are now idle.

## Public API

All model types are exported at the crate root. Struct fields use snake_case; the upstream `Type` property is named `kind` in Rust. Every JSON object has a public flattened `extra: ExtraFields` map. Structs implement `Default`, `Clone`, `Debug`, `PartialEq`, `Serialize`, and case-insensitive `Deserialize`. Nullable references use `Option<T>`. Numeric enum types are `i32` newtypes with upstream-named associated constants, so unknown numbers survive.

| Crate/module | Public surface |
|---|---|
| lively-models JSON | `from_slice<T>(&[u8])` strips a UTF-8 BOM; `default_app_version()` produces the numeric four-component version expected by System.Version. |
| Settings | `SettingsModel::{default, for_environment(version, local_app_data)}`; all 86 fields and constructor defaults. |
| Library/layout | `LivelyInfoModel`, `LibraryModel::{set_title,set_author,set_desc}`, `DisplayMonitor::same_device`, `ApplicationModel`, `ApplicationRulesModel`, `AppMusicExclusionRuleModel`, `WallpaperLayoutModel`, `ScreenSaverLayoutModel`, `ScreenLayoutModel`, `ThemeModel`, `LanguageModel`. |
| Geometry | `Rectangle { x,y,width,height }::{new,right,bottom}` serializes as `"x, y, width, height"`; `IntPtr { value, extra }` serializes as the upstream `{"value":N}` object. |
| Enums | All 38 enums in Lively.Models, including the gallery/UI enums; e.g. `WallpaperType::video`, `WallpaperArrangement::per`, `AppRules::pause`, `MessageType::lp_chekbox`. `.0` exposes the numeric value. |
| Property controls | `LivelyProperties = IndexMap<String, ControlModel>` preserves key order. `ControlModel` variants wrap `ButtonModel`, `CheckboxModel`, `ColorPickerModel`, `DropdownModel`, `FolderDropdownModel`, `LabelModel`, `ScalerDropdownModel`, `SliderModel`, `TextboxModel`; `Unknown(Value)` retains unsupported controls for a consumer to reject or forward. The dictionary key supplies the control name. |
| Localization | `LivelyInfoLocalizationFile`, `LocalizationFile`, `LocalizationLanguage`, `LocalizedStrings`. |
| IPC | `IpcMessage` variants are named after all 20 concrete upstream message classes, each wrapping the identically named payload struct; `Unknown(Value)` preserves unknown messages. `HardwareUsageEventArgs`, `NowPlayingEventArgs` are also exported. `Type` is serialized first. |
| common root | `Error`, `Result<T>`, `CommonPaths`, `JsonStorage` re-exports. |
| constants | `CommonPaths::{new(app_data_root,temp_root),for_current_user}`, the upstream path/name constants, `grpc_pipe_name(username)`, `player_paths`. Constructors do not create directories. |
| storage | `JsonStorage::{load<T>,store<T>}`; BOM-aware loading and same-directory temporary-file + sync + atomic replacement. |
| archive | `FileData { parent_directory, files }`, `create`, `create_from_folders`, `extract`, `extract_reader`, `extract_asset_bundle`, `safe_relative_path`, `is_wallpaper_package`. |
| file_util | `safe_filename`, `next_available_filename`, `files`, `matching_files`, `reject_link`, `copy_new`, `directory_copy`, `directory_size`, `empty_directory`, `delete_directory_with_retry`, `size_suffix`, `file_type`, `is_file_greater`, `is_package_extension`; Windows `checksum_sha256` uses CNG. |
| links | `sanitize_url`, `last_segment_url`, `stable_host_name`, `youtube_id`, `shadertoy_id`, `content_type`, `is_supported_video_stream`. |
| localization | `select_language`, `localized_info`, `localized_properties`, `load_localized_info`, `LANGUAGES` (47 upstream languages). Callers supply their current UI culture explicitly. |
| properties | `get_controls`, `load_property`, `apply_properties`, `localize_controls`, `localize_controls_from_file`. Listener callback: `FnMut(&str, Value) -> Result<()>`. |
| factories | `WallpaperLibraryFactory { paths }::{get_metadata,create_from_directory,create_from_metadata,create_wallpaper_package,convert_absolute_to_relative}`; Windows `create_media_wallpaper_package`. `ApplicationsFactory::{create_app,create_app_with_icon,create_app_from_window}`; `ApplicationsRulesFactory::{pause_rule,music_exclusion_rule}`. |
| window (pure) | `WindowSnapshot`, `WindowAttributes`, `is_visible_window`, `is_window_covering_target`, `is_display_covered_by_any_window`, `CoverageGrid::{is_display_covered_by_window_grid,capacity}`, `DESKTOP_CLASS_EXCLUSIONS`, `is_excluded_desktop_class`, `mouse_lparam`, `keyboard_lparam`, `mouse_local`. Reuse a CoverageGrid across passes. |
| platform (Windows) | Re-exports `native_window` operations: geometry, classes/styles, visibility, `visible_top_level_windows(&mut Vec<HWND>)`, `snapshot_windows`, single/any-window coverage, `WindowCoverage::{refresh,covered}`, process-window lookup, input posting, parenting, borderless/taskbar/transparency operations, desktop exclusions, last child, browser launch. HWND values are borrowed. |
| platform::system | `power_status`, DPI queries, `windows_theme() -> AppTheme`, package names/path resolution, `application_from_pid`, window waits including Unity/Godot, `open_folder`, `checksum_sha256`. |
| platform::desktop | `progman`, `desktop_shell_view`, `desktop_worker_w`, `desktop_icon_visibility`, `set_desktop_icon_visibility`. |
| platform::encrypt | `protect`, `unprotect`, `protect_json`, `unprotect_json`, `store`, `load`; CurrentUser DPAPI with upstream entropy and Newtonsoft-compatible Base64 JSON byte-array storage. |
| platform::thumbnail | `get_thumbnail(path,width,height,SIIGBF) -> Thumbnail { width,height,bgra }`, `Thumbnail::{save_bmp,save_jpeg}`. Shell/GDI/COM resources have scoped owners. Media packages use JPEG. |
| platform::volume | `application_volume`, `application_mute`, `set_application_volume`, `set_application_mute`; return Option/false when no session matches. |
| theme | `from_registry(Result<Option<u32>, ()>)` implements Light when missing, Dark on error. |
| network | `HttpDownloadService::{default,with_timeouts,get_json<T>,download_file}`, `HttpTimeouts { connect, read, total }`, `redirect_target`, `Release`, `ReleaseAsset`, `Version`, `asset_url`, `installer_asset`, `latest_release`, `GithubUpdaterService::{new,start,stop,check_due,check_update,accept_release}`. |
| logging | `rolling_dispatch(directory,prefix) -> (Dispatch, WorkerGuard)`, `property_list`, `win32_error`, `extract_log_files`. Keep WorkerGuard alive until shutdown. |

HTTP construction is centralized. NativeTls explicitly selects Schannel and Windows platform roots, with certificate and hostname verification enabled. JSON has a total deadline carried across redirects. Downloads have **no total deadline**, but retain connect and no-progress/read deadlines, cancellation, a temporary file and atomic replacement. Redirects may cross hosts; HTTPS-to-HTTP, non-HTTP schemes, credentials, and excessive hops are refused. Downloads report byte counts and optional total length.

## Upstream file-to-item mapping

| Upstream source | Rust implementation / covered behavior |
|---|---|
| Models/SettingsModel.cs | `SettingsModel`, all constructor defaults, exact legacy names and nullable values. |
| Models/Enums/*.cs and other Models enums | Numeric newtypes and all upstream values; unknown values retain their numbers. |
| Models/LivelyInfoModel.cs, LibraryModel.cs, DisplayMonitor.cs | Root types, library text placeholders and explicit monitor identity comparison. |
| Models/*LayoutModel.cs, *RulesModel.cs, ThemeModel.cs | Root layout/rule/theme contracts; `Display` uses the backward-compatible `LivelyScreen` wire name. |
| Models/LivelyControls/*.cs, localization files | Ordered controls and localization contracts, step default 1. |
| Models/Message/*.cs, Services event data | Every message and payload shape, all 20 discriminator values. |
| Common/JsonConverters/*.cs | `IpcMessage` and `ControlModel` custom deserializers. |
| Constants.cs | `constants`, injectable path roots. |
| Helpers/Storage/*.cs | `storage::JsonStorage`, serde_json Value for generic JSON operations. |
| Helpers/Files/FileUtil.cs, FileTypes.cs | `file_util`, including extension tables, safe filenames, copying, size, SHA-256, enumeration and deletion helpers. |
| Helpers/Archive/ZipCreate.cs, ZipExtract.cs | `archive`, numeric bundles and Windows-aware zip-slip/reparse-point protection. |
| Helpers/LinkUtil.cs, WebContentUtil.cs | `links`, including exact stable hostname hashing and supported stream parsing. |
| Helpers/LivelyInfoUtil.cs, LivelyPropertyUtil.cs | `localization`, `properties`, listener values, missing dropdown files, exact/base translations. |
| Factories/*.cs | `factories`, resolved library paths, property fallback, packaging/copying and application/rule models. |
| Helpers/EncryptUtil.cs | `platform::encrypt`; bidirectional .NET interoperability tested. |
| Helpers/DpiUtil.cs, InputUtil.cs, Hardware/PowerUtil.cs | `platform::system`, input posting and pure coordinate/message packing. |
| Helpers/WindowUtil.cs, WindowClassExclusions.cs | `window`, `platform::native_window`; reusable enumeration and allocation-free grid state. |
| Helpers/Shell/DesktopUtil.cs, ThumbnailUtil.cs | `platform::desktop`, `platform::thumbnail`; explicit desktop setters and Shell thumbnail extraction. |
| Helpers/VolumeMixerUtil.cs | `platform::volume`; scoped COM audio-session interfaces. |
| Extensions/ProcessExtensions.cs | Bounded/cancellable process-window waits and process-owned Godot/Unity handling. |
| Helpers/ThemeUtil.cs, PackageUtil.cs | `theme`, `platform::system`; registry preference and package identity/path behavior. |
| Helpers/LogUtil.cs | `logging`; tracing files, diagnostics formatting and ZIP export. Hardware diagnostic text belongs to lively-sysinfo/core. |
| Helpers/GithubUtil.cs, Services/GithubUpdaterService.cs | `network`; releases, version and architecture selection, update state and scheduling policy. |
| Common.Services/HttpDownloadService.cs | Blocking NativeTls HTTP with atomic downloads, progress, cancellation and deadlines. No async runtime. |
| Languages.cs, Exceptions/*.cs | `localization::LANGUAGES`, typed `Error` variants preserving the common error categories. |

## Deliberate differences and outstanding verification

- The performance IPC constructor uses the correct type 10 (`lsp_perfcntr`), fixing upstream's accidental `cmd_reload` discriminator.
- Unknown fields and enum numbers survive a save. Unsupported IPC messages/controls are retained as `Unknown(Value)`; consumers can ignore messages or report unsupported controls. This extends upstream's converter behavior. IPC-03 and the complete PROP-12 UI behavior are not signed off here.
- Asset bundles sort numerically and propagate extraction errors. This fixes lexicographic ordering that could skip bundle 2 after bundle 10. The test gives each bundle its own marker file.
- Zip extraction rejects traversal, absolute/drive/UNC paths, alternate streams, reserved Windows names, symlinks and existing reparse points. File writes are atomic. Recursive copy refuses nested destinations and links.
- Coverage clips rectangles before converting them to tiles, fixing negative-division false coverage from off-screen windows; intersection calculations use wide arithmetic. The reusable grid is tested against a brute-force reference in 5,000 generated cases. A timing test compares with a direct allocating port; these debug timings under concurrent builds are diagnostics, not a project benchmark claim.
- Negative mouse coordinates pack correctly. Window waits have actual deadlines and cancellation, use a 10 ms interval, avoid unbounded WaitForInputIdle, and verify Godot's PID.
- JSON/storage/network errors are generally explicit Result values instead of being swallowed. Optional corrupt localization is ignored with a tracing warning. Application icon extraction errors are explicit; callers can choose the useful icon-free model.
- Package family-name lookup uses the actual family API, correcting upstream's misleading family/full-name helper. Numeric assembly versions are used instead of prerelease semver strings.
- **START-08 remains open:** the current logger rotates daily with seven retained files; it does not yet implement upstream's per-run filename plus four 50 MB archives. It writes DEBUG and higher. Startup hardware lines and global panic handlers remain consumer integration work.
- Native visibility/DPI/power/volume/parenting/desktop/Shell adapters compile, but full interactive behavior has not been tested against the user's desktop. The desktop discovery test remains ignored. Only synthetic temporary directories and test processes were used. DPAPI, CNG hashing and unpackaged path handling have automated Windows coverage.
- Screenshots/GIF preview capture, animated WebP conversion, UI workflows, startup lifecycle, player behavior, package/MSIX deployment and persistent settings recovery are shared/other-crate integration work, not implemented by adding hidden application side effects to these utilities.
- `DisplayMonitor` derives value-based PartialEq; use `same_device` for upstream identity semantics. Localization helpers expect the host's resolved UI language. Updater timing is exposed as `check_due` for the host scheduler instead of creating a background timer.
- Windows uses the shared workspace 0.62 dependency at the parent's request, replacing the original 0.101 request to keep cross-crate HWND and COM types compatible.

See `PARITY_AUDIT.md` for all 155 assigned row IDs, explicit test links, 100 tested model/utility portions and 55 rows still open here. A shared row's UI/player/startup part is not signed off by its utility test.

## Validation

- `cargo fmt -p lively-models -p lively-common`: passes.
- `cargo clippy -p lively-models -p lively-common --all-targets -- -D warnings`: passes. Cargo reports unrelated unused workspace-dependency manifest warnings; there are no crate diagnostics.
- `cargo test -p lively-models -p lively-common -- --nocapture`: 47 passed, 0 failed, 2 ignored (9 model + 38 common tests).
- The strengthened numeric-bundle test was rerun separately after adding unique bundle markers: passes.
- `cargo test -p lively-common --test network native_tls_https_get -- --ignored --exact --nocapture`: 1 passed, proving real HTTPS with NativeTls/platform roots. The other ignored test requires an interactive Explorer desktop and was not run.
- `cargo tree --workspace -i aws-lc-sys`: `error: package ID specification aws-lc-sys did not match any packages` confirms it is absent.
- Metadata was checked after manifest changes. Additional crate-local dependencies can be centralized by the orchestrator if desired; only `windows` needed cross-crate type unification.

Full outputs: `clippy-output.txt`, `test-output.txt`, `bundle-output.txt`, `https-output.txt`. The allocator assertion verifies zero allocations across 1,000 warmed-up grid calls.

### Exact command output tails

`clippy-output.txt`

```text
help: consider removing the workspace dependency `lively-ml`
warning: unused workspace dependency `lively-player-media`
  --> Cargo.toml:20:1
   |
20 | lively-player-media = { path = "crates/lively-player-media" }
   | ^^^^^^^^^^^^^^^^^^^
   |
help: consider removing the workspace dependency `lively-player-media`
warning: workspace (manifest) generated 4 warnings
    Checking lively-common v3.0.0-alpha.1 (D:\lively-rs\crates\lively-common)
    Finished `dev` profile [unoptimized + debuginfo] target(s) in 4.64s
```

`test-output.txt`

```text

running 0 tests

test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s

   Doc-tests lively_models

running 0 tests

test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s

```

`bundle-output.txt`

```text
help: consider removing the workspace dependency `lively-player-media`
warning: workspace (manifest) generated 4 warnings
   Compiling lively-common v3.0.0-alpha.1 (D:\lively-rs\crates\lively-common)
    Finished `test` profile [unoptimized + debuginfo] target(s) in 12.01s
     Running tests\compatibility.rs (target-lively-common\debug\build\lively-common/c729f8afdfde86cd\out\compatibility-c729f8afdfde86cd.exe)

running 1 test
test archive_roundtrip_and_numeric_bundles ... ok

test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 29 filtered out; finished in 0.14s

```

`https-output.txt`

```text
    Blocking waiting for file lock on package cache
    Blocking waiting for file lock on package cache
    Blocking waiting for file lock on build directory
    Finished `test` profile [unoptimized + debuginfo] target(s) in 31.28s
     Running tests\network.rs (target-lively-common\debug\build\lively-common/a46088a4758863b7\out\network-a46088a4758863b7.exe)

running 1 test
test native_tls_https_get ... ok

test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 4 filtered out; finished in 1.12s

```

