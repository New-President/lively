# Installer rows, audit of 2026-12-17

Inno Setup is not installed on the build computer and was not installed for this
audit, so `lively.iss` has **never been compiled**. What can be shown without the
compiler is shown by `python -I installer/tests/test_package.py` (15 tests, all
pass; the log is `test-results.txt`). Every row below that depends on a running
Setup stays *partly* or *open* until the script is compiled and run once in a
virtual machine.

| Row | Status | Evidence | Remaining step |
|---|---|---|---|
| INST-01 | partly | `Installer.test_release_matches_upstream`: `PrivilegesRequired`, `PrivilegesRequiredOverridesAllowed`, `DefaultDirName` equal to upstream's | compile, run per user and all users |
| INST-02 | partly | same test, `MinVersion=10.0.18362` | compile, read the version check |
| INST-03 | partly | same test (`AppMutex` in a release build); `test_running_app_names_match_the_core`, `test_pipe_patterns_find_a_running_core` (window class and pipe pattern that detect the Rust core) | run setup with Lively running |
| INST-04 | partly | same test (`AppId`), `test_screensaver_stub_looks_for_the_key_setup_writes` (the stub and the script agree on the GUIDs and on the `}}_is1` key) | install over an upstream 2.2.1 in a VM |
| INST-05 | open | the script copies upstream's lookup and silent uninstall; nothing can run it | upgrade and check no stale files and the library intact |
| INST-06 | partly | `DisableProgramGroupPage`, `DisableWelcomePage`, images, icon and licence compared with upstream; `Packaging.test_assets` (every referenced file exists) | walk the wizard |
| INST-07 | proven for the list | `Packaging.test_languages` (the 30 language entries equal upstream's) | pick two languages |
| INST-08 | partly | `test_release_matches_upstream` (the `desktopicon` task and both icon rows) | install with and without the task |
| INST-09 | partly | same test (the HKCU Run row), `test_installer_names_match_the_apps_identity` (value name = what the app writes) | check the registry in a VM |
| INST-10 | partly | same test (`postinstall; Check: AutoLaunch`, `/NOAUTOLAUNCH`) | silent install with and without the switch |
| INST-11 | open | a silent Setup waits up to 30 s for the app to exit (`WaitUntilClosed(60)`); upstream relies on Inno's retry. Not exercised | run while the app is quitting |
| INST-12 | partly | `OutputBaseFilename=lively_installer` equal to upstream | build, check the updater finds the asset (`lively-core` updater) |
| INST-13 | open | offline `VC_redist.x64.exe` and WebView2 runtime are supplied by the release builder; no .NET runtime is needed | clean Windows 10 1903 VM, one wallpaper of each type |
| INST-14 | partly | `Packaging.test_core_layout`, `test_release_bundle` (programs, plugins, wallpaper and theme bundles) | list installed files |
| INST-15 | open | uninstall offers to close, then ends only the `Lively.exe` of the install folder (upstream: `taskkill /im Lively.exe`, which also ends other copies) | uninstall while running |
| INST-16 | partly | `test_release_matches_upstream` (`DeleteEverythigMsgBox` in five languages, `DelTree` path, default No) | uninstall interactively and silently |
| PKG-02 | open | the Rust build makes no MSIX and has no package manifest | none until a Store build is planned |
