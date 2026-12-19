# Installer rows, audit of 2026-12-17

The original audit inspected the installer source. Packaging and compiler checks
are covered by `python -m unittest -v` from `installer/tests`. The Windows Sandbox
run on 2026-12-20 adds install, upgrade and uninstall evidence for five rows.
See [reviewed parity evidence](../docs/PARITY_VERIFIED.md#2026-12-20-windows-sandbox),
[installer size results](SIZE_REPORT.md), [automated checks](../docs/AUTOMATED_CHECKS.md)
(`INST-02`, `INST-12` host-automated; `INST-01`, `INST-03`, `INST-08`, `INST-10`,
`INST-11`, `INST-13`, `PKG-02` VM/Sandbox-automated), and
[manual checks](../docs/MANUAL_CHECKS.md) (`INST-06`, `INST-07`, `INST-16`).

| Row | Status | Evidence | Remaining step |
|---|---|---|---|
| INST-01 | partly | `Installer.test_release_matches_upstream`: `PrivilegesRequired`, `PrivilegesRequiredOverridesAllowed`, `DefaultDirName` equal to upstream's | compile, run per user and all users |
| INST-02 | partly | same test, `MinVersion=10.0.18362` | compile, read the version check |
| INST-03 | partly | same test (`AppMutex` in a release build); `test_running_app_names_match_the_core`, `test_pipe_patterns_find_a_running_core` (window class and pipe pattern that detect the Rust core) | run setup with Lively running |
| INST-04 | verified | Sandbox upgrade from upstream 2.2.1.0 used the same Inno Setup AppId | — |
| INST-05 | verified | Per-user 64-bit upgrade removed the previous install and 52 obsolete files and preserved five profile file hashes | Other registry views were outside this run |
| INST-06 | partly | `DisableProgramGroupPage`, `DisableWelcomePage`, images, icon and licence compared with upstream; `Packaging.test_assets` (every referenced file exists) | walk the wizard |
| INST-07 | proven for the list | `Packaging.test_languages` (the 30 language entries equal upstream's) | pick two languages |
| INST-08 | partly | `test_release_matches_upstream` (the `desktopicon` task and both icon rows) | install with and without the task |
| INST-09 | verified | Sandbox clean install and uninstall checked the quoted HKCU `Lively` Run value and its removal | — |
| INST-10 | partly | same test (`postinstall; Check: AutoLaunch`, `/NOAUTOLAUNCH`) | silent install with and without the switch |
| INST-11 | open | a silent Setup waits up to 30 s for the app to exit (`WaitUntilClosed(60)`); upstream relies on Inno's retry. Not exercised | run while the app is quitting |
| INST-12 | partly | `OutputBaseFilename=lively_installer` equal to upstream | build, check the updater finds the asset (`lively-core` updater) |
| INST-13 | open | offline `VC_redist.x64.exe` and the small Evergreen WebView2 bootstrapper are supplied by the release builder; Setup checks per-user/per-machine runtime registration, runs the bootstrapper only when missing, verifies success before uninstalling the previous app; no .NET runtime is needed | clean Windows 10 1903 VM with and without WebView2, including download failure, one wallpaper of each type |
| INST-14 | verified | All 654 installed files matched the manifest, including the app, players, UI, wallpaper bundles and theme bundles | — |
| INST-15 | verified | The Sandbox uninstaller logged the close prompt, accepted it in silent mode, closed the running upgrade and completed | — |
| INST-16 | partly | `test_release_matches_upstream` (`DeleteEverythigMsgBox` in five languages, `DelTree` path, default No) | uninstall interactively and silently |
| PKG-02 | open | the Rust build makes no MSIX and has no package manifest | none until a Store build is planned |
