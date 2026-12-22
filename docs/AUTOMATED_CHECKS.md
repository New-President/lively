# Automated parity verification backlog

This backlog tracks the **8** open rows in [PARITY.md](PARITY.md) that can be
verified automatically without human visual/audio judgment or physical hardware.
The remaining **49** open rows require a human or physical hardware and live in
[MANUAL_CHECKS.md](MANUAL_CHECKS.md) (`DESK-06` for Windows 7 was dropped by
project decision). Every row here stays `todo` in `PARITY.md`
until its automated check is implemented, executed, and reviewed in
[PARITY_VERIFIED.md](PARITY_VERIFIED.md).

| Tier | Open rows | Execution environment |
|---|---:|---|
| **Part 1 — Host-automated** | 0 | All host-automated checks verified (`cargo test --workspace --locked` + opt-in core/UI tests) |
| **Part 2 — VM / Sandbox-automated** | 8 | Unattended guest runs inside Windows Sandbox (`scripts/run-sandbox-tests.ps1` / `scripts/sandbox-verify*.ps1`) or disposable Windows 11 / 10 / MSIX VMs using Win32, UIA, `SendInput`, GSMTC publishers and silent Inno Setup |
| **Total automated open** | **8** | |

---

## Part 1: Host-automated checks (0 open — complete)

All Part 1 host-automated checks have been verified on a developer machine
without touching `%LOCALAPPDATA%\Lively Wallpaper`, the Windows Run key, or the
live desktop wallpaper:

```powershell
cargo test --workspace --locked
python -m unittest discover -s installer/tests -p "test_*.py" -v
```

The [reviewed evidence](PARITY_VERIFIED.md)
names the opt-in startup, debug log, and preview tests. Build the binaries and
examples before running those tests explicitly.

```powershell
cargo build --workspace --bins --examples --locked
cargo test -p lively-core --locked --test startup first_run_shows_and_closes_splash_while_installing_bundle -- --ignored
cargo test -p lively-core --locked --test windows wallpaper_preview_centers_on_ui_or_work_area -- --ignored
cargo test -p lively-core --locked --test windows debug_log_viewer_single_instance_cap_and_live_append -- --ignored
cargo test -p lively-core --locked --test screensaver preview_in_the_screensaver_dialog -- --ignored
```

---

## Part 2: VM / Sandbox-automated checks (8 rows)

Run unattended inside Windows Sandbox or disposable VMs (never on a live desktop
profile). Guest Rust tests that touch the real desktop, Explorer, registry, or
shell must remain `#[ignore]` on host runs per [RUST_BUILD.md](RUST_BUILD.md#contributing).

```powershell
pwsh -File scripts/run-sandbox-tests.ps1 -PackageDirectory 'dist\<staged-folder>' -InstallerPath 'dist\installer\lively_installer.exe'
```

This harness runs the available staged Windows 11 checks and writes per-group
results. Every check that one Windows 11 display can prove is verified. The remaining
**8** rows need special VM guests (`DESK-06` for Windows 7 was dropped):

- **Windows 10 1903 without the C++ runtime:** `INST-13`, `SCR2-09` (2 rows, `scripts/vm/verify-clean-setup.ps1`).
- **Windows 10 22H2 MSIX VM:** `WEB-26`, `SCR2-08`, `PKG-02`, `PKG-03`, `PKG-05`, `PKG-08` (6 rows, `scripts/vm/verify-msix.ps1`).

`scripts/vm/verify-installer.ps1` repeats the installer checks (`INST-05`, `INST-15`): upgrades
from the original and from an earlier rewrite, and uninstalling while a wallpaper runs. It needs
the original's installer as `upstream.exe`.

### 2.2 Desktop layer, WorkerW, WinAPI picture, pause, input & now playing (1 row)

| ID | Target crate | Automated check |
|---|---|---|
| **WEB-26** | `lively-core, lively-common` | VM/Sandbox automated: in MSIX VM, apply local web wallpaper and inspect player argv; assert paths resolve under `Packages\<family>\LocalCache\Local\Lively Wallpaper`. |

### 2.3 Screensaver & screensaver stub (2 rows)

| ID | Target crate | Automated check |
|---|---|---|
| **SCR2-08** | `lively-screensaver` | VM/Sandbox automated: in MSIX VM with no Inno install, run `Lively.scr` with package stopped then running; assert activation of `12030rocksdanister.LivelyWallpaper_97hta09mmv6hy!App` only when running. |
| **SCR2-09** | `lively-screensaver` | VM/Sandbox automated: copy standalone `Lively.scr` to `System32` on clean VM, verify file size (few KiB target) and invoke `/p` without missing-runtime error. |

### 2.5 MSIX packaged VM automation (4 rows)

| ID | Target crate | Automated check |
|---|---|---|
| **PKG-02** | `installer (no crate)` | VM/Sandbox automated: inspect built MSIX `AppxManifest.xml` (identity `12030rocksdanister.LivelyWallpaper`, fullTrust, MinVersion `10.0.17763`) and upgrade upstream Store install preserving library. |
| **PKG-03** | `lively-common` | VM/Sandbox automated: on Windows 10 22H2 MSIX VM, apply web wallpaper and desktop picture; assert resolved paths under `Packages\<family>\LocalCache\Local\Lively Wallpaper`. |
| **PKG-05** | `lively-core, lively-player-web` | VM/Sandbox automated: on Windows 10 22H2 MSIX VM, apply web wallpaper and assert WebView2 user-data and temp directories reside in resolved package-local path. |
| **PKG-08** | `lively-ui` | VM/Sandbox automated: in MSIX VM, trigger Show on Disk on local wallpaper and verify resolved path passed to Explorer launcher. |

### 2.6 Installer VM automation (1 row)

| ID | Target crate | Automated check |
|---|---|---|
| **INST-13** | `installer (no crate)` | VM/Sandbox automated: on clean Windows 10 1903 VM without manual downloads, run silent setup and apply one sample wallpaper of each supported type. |

