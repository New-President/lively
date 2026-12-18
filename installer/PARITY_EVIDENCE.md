# Installer rows, audit of 2026-12-17

The original audit did not have an Inno Setup compiler. The packaging size work
on 2026-12-18 compiles both product identities, builds and lists the installer
without running it. `python -m unittest -v` from `installer/tests` covers packaging
and compiler checks. See `SIZE_REPORT.md` for the measured build and its limits.
Every row below that depends on a running Setup stays *partly* or *open* until
the installer is exercised in a virtual machine.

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
| INST-13 | open | offline `VC_redist.x64.exe` and the small Evergreen WebView2 bootstrapper are supplied by the release builder; Setup checks per-user/per-machine runtime registration, runs the bootstrapper only when missing, verifies success before uninstalling the previous app; no .NET runtime is needed | clean Windows 10 1903 VM with and without WebView2, including download failure, one wallpaper of each type |
| INST-14 | partly | `Packaging.test_core_layout`, `test_release_bundle` (programs, plugins, wallpaper and theme bundles) | list installed files |
| INST-15 | open | uninstall offers to close, then ends only the `Lively.exe` of the install folder (upstream: `taskkill /im Lively.exe`, which also ends other copies) | uninstall while running |
| INST-16 | partly | `test_release_matches_upstream` (`DeleteEverythigMsgBox` in five languages, `DelTree` path, default No) | uninstall interactively and silently |
| PKG-02 | open | the Rust build makes no MSIX and has no package manifest | none until a Store build is planned |
