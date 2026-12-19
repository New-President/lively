# Feature parity checklist

The rewrite reaches parity when every row below is verified. The C# in `src/`
defines the behaviour; `docs/ARCHITECTURE.md` defines the target layout.

How to read a row:

- **Upstream source** paths are relative to `src/Lively/` unless they start with
  `src/`. The line number points at the start of the relevant code.
- **Target crate** is where the behaviour belongs. "installer (no crate)" means
  packaging work that no Rust crate owns yet.
- **How to verify** starts with the kind of check: unit test (pure logic),
  integration test (processes, pipes, files, temp directories) or manual step
  (needs a real desktop, hardware or a second machine). Tests that need the real
  desktop are `#[ignore]` with the reason, as `docs/AGENT_RULES.md` requires.
- **Status** is `todo` until somebody has run the check and seen it pass.
  `verified` means the entire row's stated check passed and its evidence was
  reviewed. Component-only coverage does not change the row. See
  `PARITY_VERIFIED.md` for the reviewed test names and remaining scope limits.

A row states what upstream does. Where upstream does it wrongly, the row states
the behaviour the rewrite should have and the defect is listed under
"Upstream bugs not to copy".

`docs/PARITY_COVERAGE.md` maps every upstream source file to the rows taken
from it.

## Areas

| Prefix | Area | Rows |
|---|---|---|
| START | Startup, single instance, lifecycle and crash handling | 29 |
| FIRST | First run, update and settings migration | 27 |
| WDOG | Watchdog | 6 |
| TRAY | Tray icon, menu and notifications | 25 |
| TYPE | Wallpaper types and which player runs them | 14 |
| PLAY | Behaviour common to all players | 14 |
| MPV | mpv player | 21 |
| WMF | Media Foundation player | 4 |
| VLC | External VLC player | 3 |
| LVLC | libVLC player | 6 |
| APP | Program wallpapers | 7 |
| PIC | Windows wallpaper API and preview player | 3 |
| WEB | Web player behaviour (both engines upstream) | 32 |
| DESK | Desktop layering and Explorer restarts | 27 |
| DISP | Displays and arrangements | 21 |
| PAUSE | Pause rules and monitor algorithms | 23 |
| APPR | Per-application rules | 4 |
| AUD | Audio rules | 6 |
| INP | Input forwarding | 10 |
| SCR | Screensaver | 33 |
| SCR2 | Screensaver stub (Lively.scr) | 9 |
| CLI | Command line | 44 |
| SET | Settings.json fields | 86 |
| IPC | Core to player messages | 12 |
| RPC | Core to UI and command-line services | 22 |
| RUN | UI process management | 7 |
| JS | JavaScript API for wallpaper authors | 13 |
| HW | Hardware statistics | 5 |
| AV | Audio spectrum | 4 |
| NP | Now playing | 4 |
| UPD | Updater | 9 |
| PROP | Property controls (LivelyProperties.json) | 37 |
| LIB | Library: scan, import, export, edit, delete, preview capture | 56 |
| GAL | Online gallery and accounts | 21 |
| ML | Depth wallpapers | 8 |
| THEME | Application themes | 19 |
| TASK | Taskbar theming | 15 |
| L10N | Localisation | 9 |
| UI | Windows, pages and dialogs | 68 |
| PKG | Packaged (MSIX) build | 10 |
| INST | Installer | 16 |
| | **Total** | **789** |

## Startup, single instance, lifecycle and crash handling (START)

| ID | Behaviour | Upstream source | Target crate | How to verify | Status |
|---|---|---|---|---|---|
| START-01 | Starting a second core exits without creating a second tray icon or second set of wallpapers. | `Lively/App.xaml.cs:355-372` `Lively.Common/Constants.cs:73` | lively-core | Integration test: start two cores against a temp data directory and assert the second exits. | verified |
| START-02 | A second launch with arguments forwards all of them to the running core over RPC, then exits. | `Lively/App.xaml.cs:67-83` | lively-core, lively-ipc | Integration test: run a second core with `app --volume 10` and assert the first receives those arguments. | verified |
| START-03 | A second launch without arguments makes the running core show the UI (`--showApp true`). | `Lively/App.xaml.cs:67-83` | lively-core | Integration test: run a second core with no arguments and assert a show-UI command arrives. | verified |
| START-04 | If forwarding to the running core fails, an error box saying "Failed to communicate with Core" is shown. | `Lively/App.xaml.cs:80` | lively-core | Manual: hold the single-instance mutex with no pipe server, then launch the core. | todo |
| START-05 | A mutex abandoned by a crashed core is taken over and startup continues. | `Lively/App.xaml.cs:86` | lively-core | Integration test: kill the owner of the mutex, start the core, assert it runs. | verified |
| START-06 | `screensaver --showExclusive true` on the first launch starts exclusive screensaver mode, in which only the screensaver runs. | `Lively/App.xaml.cs:95-104` | lively-core | Integration test: launch with the flag and assert exclusive mode is selected. | verified |
| START-07 | A packaged (MSIX) build never enters exclusive screensaver mode. | `Lively/App.xaml.cs:95-104` | lively-core | Unit test: the mode decision returns false when packaged. | verified |
| START-08 | Each core run writes a log `logs\yyyyMMdd_HHmmss.txt` (Debug level and up, 4 archives over 50 MB each), and each UI run writes its own under `UI\`. | `Lively/Nlog.config` `Lively.UI.WinUI/Nlog.config` | lively-common, lively-core, lively-ui | Integration test: temp data directory; assert file name pattern. | verified |
| START-09 | At startup the log records app version, architecture, packaged or native, UI culture, OS, CPU and GPU. | `Lively.Common/Helpers/LogUtil.cs:42-47` `Lively/App.xaml.cs:108` | lively-common, lively-core | Manual: start the core and read the first lines of the log. | verified |
| START-10 | Unhandled exceptions from any thread or task are written to the log. | `Lively/App.xaml.cs:339-353` | lively-core, lively-common | Integration test: force a panic in a worker thread and assert it is logged. | verified |
| START-11 | An exception during startup shows a message box with the error and the process exits. | `Lively/App.xaml.cs:115-131` | lively-core | Manual: make the data directory unwritable (test build) and launch. | todo |
| START-12 | `WM_ENDSESSION` makes the core quit. | `Lively/App.xaml.cs:136` | lively-core | Integration test: send the message to the core's hidden window and assert orderly exit. | verified |
| START-13 | `WM_QUERYENDSESSION` with `ENDSESSION_CLOSEAPP` releases the single-instance mutex, registers an application restart (no restart after crash, hang or reboot) and answers 1. | `Lively/App.xaml.cs:134-156` | lively-core | Manual: install an update over a running core and confirm Restart Manager relaunches it. | todo |
| START-14 | Windows logoff or shutdown runs the orderly quit (close wallpapers, restore desktop) before the process ends. | `Lively/App.xaml.cs:206-212` | lively-core | Manual: log off with wallpapers running; check the log and the desktop after logon. | todo |
| START-15 | A wallpaper error shows an "Error" tray balloon for 4 seconds only when the UI window is not visible. | `Lively/App.xaml.cs:159-163` | lively-core | Manual: set a wallpaper whose file was deleted with the UI closed, then with it open. | todo |
| START-16 | In exclusive screensaver mode no wallpapers are restored, the screensaver starts without fade and the process exits when it stops. | `Lively/App.xaml.cs:165-174` | lively-core | Manual: run `Lively.exe screensaver --showExclusive true` and move the mouse. | todo |
| START-17 | A normal start restores the wallpapers saved in `WallpaperLayout.json`. | `Lively/App.xaml.cs:178` | lively-core | Integration test: seed a layout in a temp directory and assert one set request per entry. | verified |
| START-18 | The first run opens the UI window automatically. | `Lively/App.xaml.cs:182-183` | lively-core | Integration test: start with no Settings.json and assert a show-UI command. | verified |
| START-19 | The taskbar theme service starts at launch only when `SystemTaskbarTheme` is not `none`. | `Lively/App.xaml.cs:185-186` | lively-core | Unit test: startup plan includes the service only for non-none themes. | verified |
| START-20 | Every launch re-applies the Windows-startup registration to match `Settings.Startup`. | `Lively/App.xaml.cs:188` `Lively/Helpers/WindowsStartup.cs:33-51` | lively-core | Integration test: run the registration function against a test registry key. | verified |
| START-21 | With startup enabled, the Run value is named after the core assembly (`Lively`) and holds the quoted exe path; disabled removes it. | `Lively/Helpers/WindowsStartup.cs:33-51` | lively-core | Unit test: value name and quoting; never write the real Run key in tests. | verified |
| START-22 | When `ApplicationTheme` is Auto the core follows Windows light/dark changes while running (tray menu included). | `Lively/App.xaml.cs:190-203` `Lively/App.xaml.cs:289-318` | lively-core | Manual: switch Windows app theme and open the tray menu. | todo |
| START-23 | An update check runs 30 seconds after start and then periodically. | `Lively/App.xaml.cs:214-217` | lively-core | Unit test: scheduler fires first at 30 s with a fake clock. | verified |
| START-24 | An "update available" tray balloon is shown at most once per run and only while the UI is hidden. | `Lively/App.xaml.cs:320-336` | lively-core | Unit test: feed two update-available events and assert one notification. | verified |
| START-25 | Quit closes every wallpaper, refreshes the desktop, removes the tray icon and stops the RPC server. | `Lively/App.xaml.cs:373-383` | lively-core | Manual: quit with wallpapers running; no player process or tray icon remains. | todo |
| START-26 | Startup empties the temp directory, theme cache, CEF cache and screenshot directory. | `Lively/AppInitializer.cs:37-48` | lively-core, lively-common | Integration test: seed files in temp copies of those directories and assert they are removed. | verified |
| START-27 | Startup creates any missing app data directories. | `Lively/AppInitializer.cs:50-63` | lively-core, lively-common | Integration test: start on an empty temp root and list the directories. | verified |
| START-28 | The wallpaper directory gets the subdirectories `wallpapers`, `SaveData\wptmp` and `SaveData\wpdata`. | `Lively/AppInitializer.cs:65-78` | lively-core, lively-common | Integration test: point WallpaperDir at a temp path and list it. | verified |
| START-29 | If the configured wallpaper directory cannot be created, the default `Library` directory is used and saved to settings. | `Lively/AppInitializer.cs:65-78` `Lively/AppInitializer.cs:202-207` | lively-core | Integration test: set WallpaperDir to an invalid drive and assert the fallback is saved. | verified |

## First run, update and settings migration (FIRST)

| ID | Behaviour | Upstream source | Target crate | How to verify | Status |
|---|---|---|---|---|---|
| FIRST-01 | On first run or after an update a splash window is shown while bundled content is installed. | `Lively/AppInitializer.cs:80` | lively-core | Manual: start with an empty data directory. | todo |
| FIRST-02 | On first run or update, wallpaper bundles `<app>\bundle\wallpapers\N.zip` with N greater than `WallpaperBundleVersion` are extracted into the library in order, and the highest N is saved. | `Lively/AppInitializer.cs:100-115` `Lively.Common/Helpers/Archive/ZipExtract.cs:83-105` | lively-core, lively-common | Integration test: run with bundles 0..2 and saved version 0; assert 1 and 2 extracted, version 2. | verified |
| FIRST-03 | On first run or update, theme bundles are extracted the same way into the theme directory under `ThemeBundleVersion`. | `Lively/AppInitializer.cs:100-115` | lively-core, lively-common | Integration test: as above with `bundle\themes`. | verified |
| FIRST-04 | On first run or update, the default mpv `LivelyProperties.json` and `LivelyProperties.loc.json` are copied to the app-data mpv directory. | `Lively/AppInitializer.cs:117-132` | lively-core | Integration test: temp app-data directory; assert both files appear. | verified |
| FIRST-05 | A change of app version stores the old value in `AppPreviousVersion`, sets `IsUpdated` and `IsUpdatedNotify`, and saves. | `Lively/Services/UserSettingsService.cs:42-50` | lively-core | Unit test: load settings with an older AppVersion. | verified |
| FIRST-06 | The launch after an update launch clears `IsUpdated`. | `Lively/Services/UserSettingsService.cs:52-56` | lively-core | Unit test: load with IsUpdated true and current version. | verified |
| FIRST-07 | Upgrading from below 2.1.0.0 deletes the saved property folders (`wpdata`) of media wallpapers. | `Lively/AppInitializer.cs:141-173` | lively-core | Integration test: seed wpdata for a video and a web wallpaper; only the video one is removed. | verified |
| FIRST-08 | Upgrading from below 2.2.0.0 resets `Language` to empty (system language). | `Lively/AppInitializer.cs:175-192` | lively-core | Unit test: migration over a settings fixture. | verified |
| FIRST-09 | Upgrading from below 2.2.0.0 resets `WebBrowser` to webview2. | `Lively/AppInitializer.cs:175-192` | lively-core | Unit test: migration over a settings fixture. | verified |
| FIRST-10 | Upgrading from below 2.2.0.0 resets `CefDiskCache` to false and `WebDebugPort` to empty. | `Lively/AppInitializer.cs:175-192` | lively-core | Unit test: migration over a settings fixture. | verified |
| FIRST-11 | Upgrading from below 2.2.0.0 resets the pause rules (algorithm grid, focus ignore, fullscreen pause, per display). | `Lively/AppInitializer.cs:175-192` | lively-core | Unit test: migration over a settings fixture. | verified |
| FIRST-12 | Upgrading from below 2.2.0.0 clears `AppRules.json`. | `Lively/AppInitializer.cs:175-192` | lively-core | Unit test: migration with seeded rules. | verified |
| FIRST-13 | Upgrading from below 2.2.1.5 resets `ScreensaverIdleDelay` to none. | `Lively/AppInitializer.cs:194-199` | lively-core | Unit test: migration over a settings fixture. | verified |
| FIRST-14 | A missing `Settings.json`, `AppRules.json` or `WallpaperLayout.json` is created with defaults. | `Lively/Services/UserSettingsService.cs:87-137` | lively-core, lively-models | Integration test: load from an empty temp directory and assert three files. | verified |
| FIRST-15 | An unreadable or corrupt settings, rules or layout file is logged and replaced by defaults instead of stopping the app. | `Lively/Services/UserSettingsService.cs:119-137` `Lively.Common/Helpers/Storage/JsonStorage.cs:9-20` | lively-core, lively-models | Integration test: write `{` and `null` to each file, then load. | verified |
| FIRST-16 | A saved video player that is deprecated or whose binary is missing is replaced by mpv at load. | `Lively/Services/UserSettingsService.cs:32-36` `Lively/Services/UserSettingsService.cs:140-155` | lively-core | Unit test: table of player value against availability. | verified |
| FIRST-17 | A saved GIF player that is deprecated or missing is replaced by mpv at load. | `Lively/Services/UserSettingsService.cs:157-168` | lively-core | Unit test: same table for GIF players. | verified |
| FIRST-18 | A saved picture player other than an available mpv is replaced by mpv at load (wmf and winApi included). | `Lively/Services/UserSettingsService.cs:170-181` | lively-core | Unit test: same table for picture players. | verified |
| FIRST-19 | A saved web browser whose binary is missing is replaced by webview2 at load. | `Lively/Services/UserSettingsService.cs:183-192` | lively-core | Unit test: same table for web players. | verified |
| FIRST-20 | A saved selected display or audio-output display that is not connected resolves to the primary display. | `Lively/Services/UserSettingsService.cs:37-39` `Lively/Services/UserSettingsService.cs:194-198` | lively-core | Unit test: resolve against a fake display list. | verified |
| FIRST-21 | An unsupported `Language` code is replaced by empty (system language). | `Lively/Services/UserSettingsService.cs:58-60` | lively-core, lively-models | Unit test: load `xx-XX`. | verified |
| FIRST-22 | JSON data files are written indented with null fields included, in the form upstream reads. | `Lively.Common/Helpers/Storage/JsonStorage.cs:23-35` | lively-models, lively-common | Unit test: round-trip upstream fixtures and compare the JSON values. | verified |
| FIRST-23 | App data lives under `%LOCALAPPDATA%\Lively Wallpaper` with the upstream file and folder names (Settings.json, WallpaperLayout.json, ScreenSaverLayout.json, AppRules.json, logs, temp, Cef, WebView2, Mpv, Themes, ML\Midas, Screenshots, Tokens.dat). | `Lively.Common/Constants.cs:10-30` | lively-common | Unit test: every path constant matches the upstream string. | verified |
| FIRST-24 | A `Settings.json` written by upstream loads with the same values, and fields the rewrite does not know survive a save. | `Lively.Models/SettingsModel.cs:9-145` `Lively.Common/Helpers/Storage/JsonStorage.cs` `Lively/Services/UserSettingsService.cs:84-95` | lively-models, lively-common | Unit test: load an upstream file plus an extra field, save, compare. | verified |
| FIRST-25 | `WallpaperLayout.json` and `AppRules.json` written by upstream load unchanged, so wallpapers and app rules carry over. | `Lively.Models/WallpaperLayoutModel.cs` `Lively.Models/ApplicationRulesModel.cs` `Lively/Services/UserSettingsService.cs:97-115` | lively-models, lively-common | Unit test: round-trip files captured from upstream; M: upgrade a VM with wallpapers set. | todo |
| FIRST-26 | `LivelyInfo.json` of every existing library item, with its relative or absolute paths, loads unchanged and keeps unknown fields when edited. | `Lively.Models/LivelyInfoModel.cs` | lively-models, lively-common | Unit test: round-trip the bundled wallpapers' files. | verified |
| FIRST-27 | Existing property copies under `SaveData\wpdata` are picked up, so a user's customisations survive the upgrade. | `Lively/Factories/LivelyPropertyFactory.cs:11-44` | lively-core, lively-common | Integration test: seeded upstream data directory; assert the saved values are applied. | verified |

## Watchdog (WDOG)

| ID | Behaviour | Upstream source | Target crate | How to verify | Status |
|---|---|---|---|---|---|
| WDOG-01 | The core starts the watchdog process only when the first wallpaper is set, passing its own process id. | `Lively/Core/Watchdog/WatchdogProcess.cs:21-49` | lively-core, lively-watchdog | Integration test: set a fake player and assert one watchdog with the core's pid. | verified |
| WDOG-02 | Each wallpaper process id is added to the watchdog when the wallpaper starts and removed when the core closes it. | `Lively/Core/Watchdog/WatchdogProcess.cs:54` `Lively/Core/WinDesktopCore.cs:332` | lively-core, lively-watchdog | Integration test: record the commands written to the watchdog pipe. | verified |
| WDOG-03 | The watchdog accepts `ADD`, `RMV` and `CLR` commands on standard input to maintain its process list. | `Lively.Utility.Watchdog/Program.cs:21-80` | lively-watchdog | Unit test: command parser. | verified |
| WDOG-04 | When the core exits for any reason the watchdog kills every tracked wallpaper process. | `Lively.Utility.Watchdog/Program.cs:21-80` | lively-watchdog | Integration test: kill a fake parent; assert the tracked child dies. | verified |
| WDOG-05 | When the core exits the watchdog also kills its UI processes, limited to explicitly tracked PIDs or direct UI children in that installation. Other installations' UI processes survive (see upstream bug below). | `Lively.Utility.Watchdog/Program.cs:21-80` | lively-watchdog | Integration test: fake parent with same-named UI children in two temporary installations; only its matching-installation UI dies. | verified |
| WDOG-06 | After cleaning up, the watchdog refreshes the desktop so no last wallpaper frame remains. | `Lively.Utility.Watchdog/Program.cs:21-80` | lively-watchdog | Manual: end the core in Task Manager with a video wallpaper running. | todo |

## Tray icon, menu and notifications (TRAY)

| ID | Behaviour | Upstream source | Target crate | How to verify | Status |
|---|---|---|---|---|---|
| TRAY-01 | The tray icon tooltip is "Lively Wallpaper". | `Lively/Services/Systray.cs:72` | lively-core | Manual: hover the icon. | todo |
| TRAY-02 | Double-clicking the tray icon opens the UI. | `Lively/Services/Systray.cs:69` | lively-core | Manual: double-click. | todo |
| TRAY-03 | The tray icon is visible only when `SysTrayIcon` is true, and follows changes to it at once. | `Lively/Services/Systray.cs:73` `Lively/Services/Systray.cs:149-151` `Lively/RPC/UserSettingsServer.cs:109` | lively-core | Manual: toggle the setting in the UI. | todo |
| TRAY-04 | The menu order is: Open Lively, separator, Close wallpapers, Pause wallpapers, Change wallpaper, Customise wallpaper, separator and update item, separator, Report bug, separator, Exit. | `Lively/Services/Systray.cs:84-141` | lively-core | Unit test: menu model order; M: right-click the icon. | todo |
| TRAY-05 | "Open Lively" shows the UI window. | `Lively/Services/Systray.cs:85-88` | lively-core | Manual: click the item with the UI closed and open. | todo |
| TRAY-06 | "Close wallpapers" closes every running wallpaper. | `Lively/Services/Systray.cs:90-94` | lively-core | Manual: click with wallpapers on two displays. | todo |
| TRAY-07 | "Pause wallpapers" toggles the playback policy between automatic and always paused. | `Lively/Services/Systray.cs:96-102` | lively-core | Unit test: toggling the menu model flips the policy. | verified |
| TRAY-08 | While always paused the menu item is checked and the tray icon is grey, whatever set the policy. | `Lively/Services/Systray.cs:232-239` | lively-core | Manual: run `--play false` from the CLI and look at the tray. | todo |
| TRAY-09 | "Change wallpaper" in per-display mode gives each display a different random library wallpaper, repeating the first when there are fewer wallpapers than displays. | `Lively/Services/Systray.cs:302-319` | lively-core | Unit test: assignment function for n displays and m wallpapers. | verified |
| TRAY-10 | "Change wallpaper" in span or duplicate mode sets one random wallpaper and does nothing when the library is empty. | `Lively/Services/Systray.cs:320-332` | lively-core | Unit test: empty and non-empty library. | verified |
| TRAY-11 | Random choice draws from the `wallpapers` and `SaveData\wptmp` folders and skips folders that cannot be read as wallpapers. | `Lively/Services/Systray.cs:336-376` | lively-core | Integration test: temp library with one broken folder. | verified |
| TRAY-12 | "Customise wallpaper" is enabled only while a running wallpaper has properties. | `Lively/Services/Systray.cs:242-247` | lively-core | Unit test: enabled state over a list of running wallpapers. | verified |
| TRAY-13 | "Customise wallpaper" opens the customise panel as a tray widget (UI started with `--trayWidget true`, or told to show the panel if already running). | `Lively/Services/Systray.cs:250-255` `Lively/Services/RunnerService.cs:57-84` | lively-core, lively-ui | Manual: click with the UI closed and open. | todo |
| TRAY-14 | The update item and its separator are absent in packaged builds. | `Lively/Services/Systray.cs:118-129` | lively-core | Unit test: menu model with packaged true. | verified |
| TRAY-15 | The update item shows "checking" (disabled) until a check completes. | `Lively/Services/Systray.cs:278-281` `Lively/Services/Systray.cs:404` | lively-core | Unit test: status to item state. | verified |
| TRAY-16 | When up to date the update item is disabled and says so. | `Lively/Services/Systray.cs:266-269` | lively-core | Unit test: status to item state. | verified |
| TRAY-17 | When an update is available the item is enabled and opens the app update page. | `Lively/Services/Systray.cs:270-273` `Lively/Services/Systray.cs:125` | lively-core, lively-ui | Manual: fake release feed, click the item. | todo |
| TRAY-18 | When the running version is newer than the latest release the item is disabled and reads "Fancy~". | `Lively/Services/Systray.cs:274-277` | lively-core | Unit test: status to item state. | verified |
| TRAY-19 | When the update check fails the item is enabled and says the check failed. | `Lively/Services/Systray.cs:282-285` | lively-core | Unit test: status to item state. | verified |
| TRAY-20 | "Report bug" opens the diagnostic window, and only one instance of it. | `Lively/Services/Systray.cs:131-135` `Lively/Services/WindowService.cs:39-46` | lively-core | Manual: click twice. | todo |
| TRAY-21 | "Exit" quits the whole application, UI included. | `Lively/Services/Systray.cs:137-141` `Lively/Services/RunnerService.cs:284-296` | lively-core | Manual: exit with the UI open. | todo |
| TRAY-22 | The menu uses dark or light colours per the app theme (Auto follows Windows). | `Lively/Services/Systray.cs:159-181` | lively-core | Manual: switch theme and open the menu. | todo |
| TRAY-23 | On multi-monitor systems the menu opens away from the screen corner nearest the cursor. | `Lively/Services/Systray.cs:190-228` | lively-core | Manual: open the menu with the taskbar on each edge. | todo |
| TRAY-24 | Menu texts are re-localised immediately when the app language changes. | `Lively/Services/Systray.cs:289-296` | lively-core | Manual: change language in the UI, reopen the menu. | todo |
| TRAY-25 | Disposing the tray removes the icon so no ghost icon is left after exit. | `Lively/Services/Systray.cs:426-430` | lively-core | Manual: exit and look at the notification area. | todo |

## Wallpaper types and which player runs them (TYPE)

Type order in JSON and on the wire: app, web, webaudio, url, bizhawk, unity, godot, video, gif, unityaudio, videostream, picture (0 to 11).

| ID | Behaviour | Upstream source | Target crate | How to verify | Status |
|---|---|---|---|---|---|
| TYPE-01 | The twelve wallpaper types keep their upstream names and numeric values in JSON and RPC. | `Lively.Models/Enums/WallpaperType.cs:6` | lively-models | Unit test: serialise every variant and compare numbers. | verified |
| TYPE-02 | File type is chosen by extension, ignoring case: wmv avi flv m4v mkv mov mp4 mp4v mpeg4 mpg webm ogm ogv ogx are video. | `Lively.Common/FileTypes.cs:12-15` | lively-common | Unit test: table of extensions. | verified |
| TYPE-03 | jpg jpeg png bmp tif tiff webp jfif are picture and gif is gif; anything unknown is rejected. | `Lively.Common/FileTypes.cs:16-18` `Lively.Common/FileTypes.cs:34-40` | lively-common | Unit test: table of extensions. | verified |
| TYPE-04 | html maps to web and exe maps to app when the type is guessed from the file alone. | `Lively.Common/FileTypes.cs:20-25` `Lively.Common/FileTypes.cs:34-40` | lively-common | Unit test: table of extensions. | verified |
| TYPE-05 | `web` wallpapers run in the web player chosen by `WebBrowser` (webview2 or cef). | `Lively/Factories/WallpaperPluginFactory.cs:47-74` | lively-core, lively-player-web | Integration test: set a local HTML wallpaper and assert the web host receives it. | verified |
| TYPE-06 | `webaudio` wallpapers run in the web player and are given the system audio spectrum. | `Lively/Factories/WallpaperPluginFactory.cs:47-74` | lively-core, lively-player-web, lively-sysinfo | Integration test: set a webaudio wallpaper while audio plays and assert non-zero samples. | verified |
| TYPE-07 | `url` wallpapers run in the web player and load the address directly. | `Lively/Factories/WallpaperPluginFactory.cs:47-74` | lively-core, lively-player-web | Manual: add a website and apply it. | verified |
| TYPE-08 | `videostream` wallpapers go to mpv when the video player for streams setting applies, otherwise to the web player. | `Lively/Factories/WallpaperPluginFactory.cs:170-203` | lively-core | Unit test: routing table over `IsVideoPlayerForStreams`. | verified |
| TYPE-09 | `video` wallpapers run in the player chosen by `VideoPlayer`: mpv, wmf, libvlcExt or vlc. | `Lively/Factories/WallpaperPluginFactory.cs:75-111` | lively-core, lively-player-media | Unit test: routing table. | verified |
| TYPE-10 | Selecting a deprecated video player (libmpv, libmpvExt, libvlc) reports a plugin error instead of starting anything. | `Lively/Factories/WallpaperPluginFactory.cs:83` | lively-core | Unit test: each deprecated value returns an error. | verified |
| TYPE-11 | `gif` wallpapers run in mpv or libvlcExt according to `GifPlayer`; win10Img and libmpvExt report a plugin error. | `Lively/Factories/WallpaperPluginFactory.cs:112-136` | lively-core, lively-player-media | Unit test: routing table. | verified |
| TYPE-12 | `picture` wallpapers run in mpv, wmf or the Windows wallpaper API according to `PicturePlayer`; the value `picture` reports a plugin error. | `Lively/Factories/WallpaperPluginFactory.cs:137-155` | lively-core, lively-player-media | Unit test: routing table. | verified |
| TYPE-13 | `app`, `bizhawk`, `unity`, `unityaudio` and `godot` wallpapers start the user's program as the wallpaper. | `Lively/Factories/WallpaperPluginFactory.cs:156-169` | lively-core | Integration test: package a small test exe and set it. | verified |
| TYPE-14 | Program wallpapers are refused with "not allowed" in packaged (MSIX) builds. | `Lively/Factories/WallpaperPluginFactory.cs:156-169` | lively-core | Unit test: factory with packaged true. | verified |

## Behaviour common to all players (PLAY)

| ID | Behaviour | Upstream source | Target crate | How to verify | Status |
|---|---|---|---|---|---|
| PLAY-01 | Setting a wallpaper whose local file does not exist fails with "file not found" and the file name (URLs are not checked). | `Lively/Core/WinDesktopCore.cs:298` | lively-core | Integration test: set a library item with its file removed. | verified |
| PLAY-02 | A missing player executable is reported as "plugin not found". | `Lively/Core/WinDesktopCore.cs:399` | lively-core | Integration test: point the player path at nothing. | verified |
| PLAY-03 | Any other player start failure is reported as a general wallpaper error with its message, and the failed player is cleaned up. | `Lively/Core/WinDesktopCore.cs:285-428` | lively-core | Integration test: a player that exits immediately. | verified |
| PLAY-04 | A player is started off screen (at x = -9999) and shown on the desktop only after it is attached, so no window flashes. | `Lively/Core/Wallpapers/VideoMpvPlayer.cs:99` `Lively.Player.Wmf/MainWindow.xaml:9` | lively-core, lively-player-media, lively-player-web | Manual: set wallpapers and watch for a flashing window. | todo |
| PLAY-05 | A player that shows no window within 20 seconds (`WallpaperWaitTime`) is killed and reported as failed. | `Lively/Factories/WallpaperPluginFactory.cs:156-169` `Lively.Models/SettingsModel.cs:172` | lively-core | Integration test: fake player that never reports a window. | verified |
| PLAY-06 | Closing a wallpaper ends its player process and leaves no orphan. | `Lively/Core/WinDesktopCore.cs:916-1005` | lively-core | Integration test: set and close; assert the process count returns to zero. | verified |
| PLAY-07 | A player's console, log and error messages are written to the core log. | `Lively/Core/Wallpapers/WebWebView2.cs:244` | lively-core | Integration test: fake player emits a console message. | verified |
| PLAY-08 | Screenshot requests time out instead of hanging when the player does not answer (5 s wait and 5 s timeout). | `Lively/Core/Wallpapers/WebCefSharpProcess.cs:335` | lively-core | Integration test: fake player that ignores the screenshot command. | verified |
| PLAY-09 | Each display (or span or duplicate) gets its own copy of `LivelyProperties.json` under `SaveData\wpdata\<folder>\<index\|span\|duplicate>`, created only if absent. | `Lively/Factories/LivelyPropertyFactory.cs:11-44` | lively-core | Integration test: apply twice with an edit in between; the edit survives. | verified |
| PLAY-10 | A wallpaper without `LivelyProperties.json` gets no property copy and cannot be customised. | `Lively/Factories/LivelyPropertyFactory.cs:11-44` | lively-core | Unit test: factory returns nothing. | verified |
| PLAY-11 | `picture`, `video` and `gif` wallpapers without their own properties use the default media properties file from the mpv app-data folder. | `Lively.Common/Factories/WallpaperLibraryFactory.cs:76-83` | lively-common | Unit test: metadata loader over a media item. | verified |
| PLAY-12 | `LivelyInfo.Arguments` is passed to the player or program when the wallpaper starts. | `Lively/Core/Wallpapers/ExtPrograms.cs:70` `Lively/Core/Wallpapers/WebCefSharpProcess.cs:78` | lively-core | Integration test: record the command line of a fake player. | verified |
| PLAY-13 | A player process does not exit on its own at Windows logoff or shutdown; the core shuts it down (upstream does this in the WMF player). | `Lively.Player.Wmf/App.xaml.cs:16-23` | lively-player-media, lively-player-web | Manual: log off with a video wallpaper and check the logs. | todo |
| PLAY-14 | Unhandled player errors are sent to the core as error console messages before the player dies. | `Lively.Player.Wmf/App.xaml.cs:29-52` `Lively.Common/Extensions/IpcMessageExtensions.cs:8-24` | lively-player-media, lively-player-web | Integration test: force a panic in a test player and read the core log. | verified |

## mpv player (MPV)

| ID | Behaviour | Upstream source | Target crate | How to verify | Status |
|---|---|---|---|---|---|
| MPV-01 | mpv is started with looping and keep-open, muted, no OSC, no input bindings, no border, no media controls, no window dragging, hidden cursor autohide off and screensaver not inhibited. | `Lively/Core/Wallpapers/VideoMpvPlayer.cs:84-129` | lively-core | Unit test: compare the built argument list with the upstream list. | verified |
| MPV-02 | mpv is controlled over a randomly named JSON IPC pipe. | `Lively/Core/Wallpapers/VideoMpvPlayer.cs:118` `Lively.Common/Helpers/IPC/PipeClient.cs` | lively-core | Integration test: fake mpv pipe server records commands. | verified |
| MPV-03 | Windowed (preview) mode starts mpv with a border instead of none. | `Lively/Core/Wallpapers/VideoMpvPlayer.cs:113` | lively-core | Unit test: argument list for windowed mode. | verified |
| MPV-04 | GIFs are scaled with nearest-neighbour filtering. | `Lively/Core/Wallpapers/VideoMpvPlayer.cs:121` | lively-core | Unit test: argument list for gif. | verified |
| MPV-05 | Hardware decoding follows the setting: `--hwdec=auto-safe` when on, `no` when off. | `Lively/Core/Wallpapers/VideoMpvPlayer.cs:123` | lively-core | Unit test: argument list for both values. | verified |
| MPV-06 | `ColorSpaceMode` sets `--target-colorspace-hint-mode` to target, source or source-dynamic. | `Lively/Core/Wallpapers/VideoMpvPlayer.cs:124` | lively-core | Unit test: argument list for each value. | verified |
| MPV-07 | mpv uses the bundled `portable_config`, else the app-data `portable_config`, else `--no-config`. | `Lively/Core/Wallpapers/VideoMpvPlayer.cs:544` | lively-core | Unit test: resolution order over a temp directory. | verified |
| MPV-08 | After the window appears the saved property values are applied to mpv. | `Lively/Core/Wallpapers/VideoMpvPlayer.cs:227` | lively-core | Integration test: fake pipe sees set_property commands for saved values. | verified |
| MPV-09 | A slider property sets the mpv property of the same name, as an integer unless the step is fractional. | `Lively/Core/Wallpapers/VideoMpvPlayer.cs:231` | lively-core | Unit test: command built for step 1 and 0.1. | verified |
| MPV-10 | A checkbox property sets the mpv property of the same name. | `Lively/Core/Wallpapers/VideoMpvPlayer.cs:238` | lively-core | Unit test: command built. | verified |
| MPV-11 | A "restore defaults" button reloads the saved defaults into mpv. | `Lively/Core/Wallpapers/VideoMpvPlayer.cs:426` | lively-core | Integration test: change then restore; values return. | verified |
| MPV-12 | The scaler dropdown maps none, fill, uniform and uniform-to-fill to the matching mpv video options. | `Lively/Core/Wallpapers/VideoMpvPlayer.cs:473-496` | lively-core | Unit test: command list per scaler; switching back from uniform-to-fill clears panscan. | verified |
| MPV-13 | Pause and resume set the mpv `pause` property. | `Lively/Core/Wallpapers/VideoMpvPlayer.cs:174` | lively-core | Integration test: fake pipe. | verified |
| MPV-14 | Volume sets the mpv `volume` property. | `Lively/Core/Wallpapers/VideoMpvPlayer.cs:193` | lively-core | Integration test: fake pipe. | verified |
| MPV-15 | Mute selects no audio track (`aid=no`) and unmute restores it. | `Lively/Core/Wallpapers/VideoMpvPlayer.cs:201` | lively-core | Integration test: fake pipe. | verified |
| MPV-16 | Seek supports absolute and relative percent and does nothing for pictures. | `Lively/Core/Wallpapers/VideoMpvPlayer.cs:214` | lively-core | Unit test: command built per type. | verified |
| MPV-17 | Close asks mpv to quit. | `Lively/Core/Wallpapers/VideoMpvPlayer.cs:163` | lively-core | Integration test: fake pipe sees quit; process gone. | verified |
| MPV-18 | A screenshot of a video or picture uses mpv's screenshot-to-file and fails after 5 seconds. | `Lively/Core/Wallpapers/VideoMpvPlayer.cs:294` | lively-core | Integration test: fake pipe that answers and one that does not. | verified |
| MPV-19 | A screenshot of a GIF is its first frame, upscaled to 1920 wide if smaller. | `Lively/Core/Wallpapers/VideoMpvPlayer.cs:262` | lively-core, lively-common | Unit test: convert a small GIF fixture. | verified |
| MPV-20 | mpv exit code 1 is reported as an initialisation error and 2 or 3 as a file error. | `Lively/Core/Wallpapers/VideoMpvPlayer.cs:563-569` | lively-core | Unit test: exit code mapping. | verified |
| MPV-21 | mpv wallpapers receive no forwarded input. | `Lively/Core/Wallpapers/VideoMpvPlayer.cs:68` `Lively.Common/Extensions/WallpaperExtensions.cs:45-49` | lively-core | Unit test: input eligibility per type. | verified |

## Media Foundation player (WMF)

| ID | Behaviour | Upstream source | Target crate | How to verify | Status |
|---|---|---|---|---|---|
| WMF-01 | The media player is started with the file path, volume 0 and the scaler (none, fill, uniform, uniform-to-fill) and loops the video. | `Lively/Core/Wallpapers/VideoWmfProcess.cs:56` `Lively.Player.Wmf/MainWindow.xaml.cs` | lively-player-media, lively-core | Integration test: play a short clip for two loop periods. | verified |
| WMF-02 | It accepts pause, resume, volume and close commands. | `Lively.Player.Wmf/MainWindow.xaml.cs:144` | lively-player-media | Integration test: send each command on stdin. | verified |
| WMF-03 | It can show pictures as wallpaper. | `Lively/Factories/WallpaperPluginFactory.cs:137-155` | lively-player-media | Manual: set a PNG with PicturePlayer wmf. | verified |
| WMF-04 | A screenshot captures the player window to a file. | `Lively/Core/Wallpapers/VideoWmfProcess.cs:244-249` | lively-core | Manual: take a screenshot of a WMF wallpaper. | verified |

## External VLC player (VLC)

| ID | Behaviour | Upstream source | Target crate | How to verify | Status |
|---|---|---|---|---|---|
| VLC-01 | VLC is started looping with no OSD, no Qt minimal chrome or tray, off screen, not inhibiting the screensaver, with the scaler arguments. | `Lively/Core/Wallpapers/VideoVlcPlayer.cs:65` | lively-core | Unit test: argument list. | verified |
| VLC-02 | Hardware decoding setting maps to `--avcodec-hw=any` or `none`. | `Lively/Core/Wallpapers/VideoVlcPlayer.cs:81` | lively-core | Unit test: argument list. | verified |
| VLC-03 | Pause, volume, mute, seek, properties and screenshot do nothing or report unsupported for external VLC. | `Lively/Core/Wallpapers/VideoVlcPlayer.cs:123` `Lively/Core/Wallpapers/VideoVlcPlayer.cs:202` | lively-core | Unit test: calls succeed or return unsupported without error to the user. | verified |

## libVLC player (LVLC)

| ID | Behaviour | Upstream source | Target crate | How to verify | Status |
|---|---|---|---|---|---|
| LVLC-01 | The libVLC player loops by replaying when the end is reached and starts at volume 0. | `Lively.Player.Vlc/Form1.cs:161` | lively-player-media | Integration test: short clip plays twice. | verified |
| LVLC-02 | It applies saturation, brightness, contrast, hue, speed, scaler and mute properties. | `Lively.Player.Vlc/Form1.cs:425-450` | lively-player-media | Integration test: send each property message. | verified |
| LVLC-03 | Image filters are disabled when hardware decoding is off. | `Lively.Player.Vlc/Form1.cs:200-216` | lively-player-media | Manual: change brightness with hardware decoding off and on. | verified |
| LVLC-04 | A reload command restarts playback from position 0. | `Lively.Player.Vlc/Form1.cs:315` | lively-player-media | Integration test: send reload mid-clip. | verified |
| LVLC-05 | A screenshot command writes a snapshot and answers with success or failure. | `Lively.Player.Vlc/Form1.cs:228` | lively-player-media | Integration test: send screenshot command. | verified |
| LVLC-06 | A start or playback error exits with code 87, which the core reports as a player error. | `Lively.Player.Vlc/Form1.cs:103` `Lively/Core/Wallpapers/VideoLibVlcPlayer.cs:156-158` | lively-player-media, lively-core | Integration test: give a corrupt file. | verified |

## Program wallpapers (APP)

| ID | Behaviour | Upstream source | Target crate | How to verify | Status |
|---|---|---|---|---|---|
| APP-01 | The program is started in its own folder with `LivelyInfo.Arguments`. | `Lively/Core/Wallpapers/ExtPrograms.cs:69` | lively-core | Integration test: test exe records cwd and args. | verified |
| APP-02 | Lively waits up to `WallpaperWaitTime` for the program's main window. | `Lively/Core/Wallpapers/ExtPrograms.cs:152` | lively-core, lively-common | Integration test: test exe that opens its window after a delay. | verified |
| APP-03 | For godot programs the window of class `Engine` is used. | `Lively.Common/Extensions/ProcessExtensions.cs:52-63` | lively-common | Integration test: test window with that class. | verified |
| APP-04 | A Unity configuration dialog with a "Play!" button is clicked automatically and the game window that follows is used. | `Lively.Common/Extensions/ProcessExtensions.cs:75-96` | lively-common | Integration test: test window with a "Play!" button. | verified |
| APP-05 | The program window is made borderless, loses its menu and is removed from the taskbar and Alt+Tab. | `Lively/Core/Wallpapers/ExtPrograms.cs:162` `Lively.Common/Helpers/WindowUtil.cs:216-294` | lively-core, lively-common | Manual: apply a windowed program as wallpaper. | verified |
| APP-06 | Volume changes are applied to the program's audio session through the system mixer. | `Lively/Core/Wallpapers/ExtPrograms.cs:199` `Lively.Common/Helpers/VolumeMixerUtil.cs:37-46` | lively-core, lively-sysinfo | Manual: change volume with a program that plays sound. | todo |
| APP-07 | Pause does not suspend the program (it keeps running), and closing kills it. | `Lively/Core/Wallpapers/ExtPrograms.cs:96` `Lively/Core/Wallpapers/ExtPrograms.cs:190` | lively-core | Integration test: pause keeps CPU time advancing; close ends the process. | verified |

## Windows wallpaper API and preview player (PIC)

| ID | Behaviour | Upstream source | Target crate | How to verify | Status |
|---|---|---|---|---|---|
| PIC-01 | The winApi picture player sets the picture as the Windows wallpaper for the target display through `IDesktopWallpaper`, with no player process. | `Lively/Core/Wallpapers/PictureWinAPI.cs:136` `Lively.Common/Com/IDesktopWallpaper.cs` | lively-core | Manual: apply a picture with PicturePlayer winApi (manual only; it changes the real wallpaper). | todo |
| PIC-02 | Closing a winApi picture leaves the picture as the Windows wallpaper. | `Lively/Core/Wallpapers/PictureWinAPI.cs:150-165` | lively-core | Manual: apply and close. | todo |
| PIC-03 | A preview can be drawn as a live DWM thumbnail of another window without starting a second player. | `Lively/Core/Wallpapers/DwmThumbnailPlayer.cs:19` `Lively.Common/Helpers/Pinvoke/DwmThumbnailWrapper.cs:20-57` | lively-core | Manual: open a preview that uses it. | todo |

## Web player behaviour (both engines upstream) (WEB)

| ID | Behaviour | Upstream source | Target crate | How to verify | Status |
|---|---|---|---|---|---|
| WEB-01 | Local HTML wallpapers load from a virtual origin so relative `fetch`, modules and media work without `file://` restrictions. | `Lively.Player.WebView2/Extensions/WebView2/CoreWebView2Extensions.cs:16-33` `Lively.Common/Helpers/LinkUtil.cs:103-110` | lively-player-web | Integration test: wallpaper that fetches a sibling JSON file. | verified |
| WEB-02 | The virtual host name is the lowercase hex of the first 8 bytes of SHA-1 over the wallpaper folder path, the same as upstream, so localStorage survives restarts and the upgrade. | `Lively.Common/Helpers/LinkUtil.cs:103-110` | lively-player-web, lively-common | Unit test: host name matches upstream for a fixed path; I: value written is read after restart. | verified |
| WEB-03 | A shadertoy.com view URL is shown as the embedded shader, muted, running, with the GUI hidden. | `Lively.Player.WebView2/Form1.cs:210` `Lively.Common/Helpers/WebContentUtil.cs:109-132` | lively-player-web, lively-common | Unit test: URL rewrite; M: apply a shader URL. | todo |
| WEB-04 | A YouTube URL is shown as the autoplaying, looping, control-less embed with a referrer YouTube accepts. | `Lively.Player.WebView2/Form1.cs:216` `Lively.Common/Helpers/WebContentUtil.cs:55-107` `Lively.Player.CefSharp/Extensions/CefSharp/YoutubeResourceRequestHandler.cs:10-14` `Lively.Player.CefSharp/Extensions/CefSharp/YoutubeRequestHandler.cs:8-11` | lively-player-web, lively-common | Unit test: video id parsing for the URL forms; M: apply a video. | todo |
| WEB-05 | Media may autoplay without a user gesture. | `Lively.Player.WebView2/Form1.cs:141` | lively-player-web | Integration test: page plays audio element on load. | verified |
| WEB-06 | Web wallpapers do not take over the keyboard media keys. | `Lively.Player.WebView2/Form1.cs:143` | lively-player-web | Manual: play music elsewhere and press media keys with a video page as wallpaper. | todo |
| WEB-07 | The web player window does not appear in the taskbar or Alt+Tab and never takes focus. | `Lively.Player.WebView2/Form1.cs:110` | lively-player-web | Integration test: check window styles. | verified |
| WEB-08 | The page background before load is dark grey or light grey to match the app theme. | `Lively.Player.WebView2/Form1.cs:87` | lively-player-web | Manual: load a slow URL in both themes. | verified |
| WEB-09 | `prefers-color-scheme` follows the app theme. | `Lively.Player.WebView2/Form1.cs:153` | lively-player-web | Integration test: page reports matchMedia result. | verified |
| WEB-10 | Volume 0 mutes the page and any other volume unmutes it. | `Lively.Player.WebView2/Form1.cs:512-515` | lively-player-web | Integration test: send volume 0 and 50; query mute state. | verified |
| WEB-11 | Context menu, developer tools and browser accelerator keys are disabled unless a debug port is set. | `Lively.Player.WebView2/Form1.cs:187` `Lively.Player.CefSharp/Extensions/CefSharp/MenuHandler.cs:10-14` | lively-player-web | Integration test: check the settings values. | verified |
| WEB-12 | With `WebDebugPort` set the page can be inspected (developer tools opened or remote debugging port). | `Lively.Player.WebView2/Form1.cs:193` `Lively.Player.CefSharp/Form1.cs:366` | lively-player-web | Manual: set a port and connect a browser. | verified |
| WEB-13 | A link that asks for a new window from a user click opens in the default browser. | `Lively.Player.WebView2/Form1.cs:278-287` | lively-player-web | Manual: click a target=_blank link with mouse forwarding on. | todo |
| WEB-14 | Downloads started by a page are cancelled. | `Lively.Player.WebView2/Form1.cs:289-293` | lively-player-web | Integration test: page triggers a download; no file is written. | verified |
| WEB-15 | A crashed browser or render process is reported to the core as an error. | `Lively.Player.WebView2/Form1.cs:198` | lively-player-web | Integration test: kill the render process. | verified |
| WEB-16 | Pause stops the page from rendering, and the media-pause option also pauses audio and video elements. | `Lively.Player.WebView2/Form1.cs:270` `Lively.Player.WebView2/Form1.cs:581-595` | lively-player-web | Integration test: rAF counter stops while paused; media currentTime stops when the option is on. | verified |
| WEB-17 | YouTube wallpapers are always paused with their media, not only their rendering. | `Lively.Player.WebView2/Form1.cs:581-595` | lively-player-web | Manual: pause and listen. | todo |
| WEB-18 | Play/pause commands take effect only after the page has loaded. | `Lively/Core/Wallpapers/WebCefSharpProcess.cs:238` | lively-core, lively-player-web | Integration test: pause sent before load is applied after it, not lost. | verified |
| WEB-19 | An online page that fails to load shows "Unable to load webpage :'(" with the URL and error. | `Lively.Player.CefSharp/Form1.cs:601-614` | lively-player-web | Integration test: load an unresolvable host. | verified |
| WEB-20 | With `CefDiskCache` on, the browser profile is kept per display (`PerScreen\Monitor_N`, `Span`, `Duplicate`); otherwise a fresh temporary profile is used. | `Lively/Factories/WallpaperPluginFactory.cs:208-212` `Lively/Factories/WebView2UserDataFactory.cs:25` | lively-core, lively-player-web | Unit test: path per arrangement and setting. | verified |
| WEB-21 | Per-monitor scale is passed to the web player only on multi-monitor systems outside preview windows. | `Lively/Factories/WallpaperPluginFactory.cs:214-221` `Lively.Common/Helpers/DpiUtil.cs` | lively-core, lively-player-web | Manual: two displays at different scaling; page devicePixelRatio matches each. | todo |
| WEB-22 | The wallpaper opts in to hardware statistics, now-playing data and pause events through `--system-information`, `--system-nowplaying` and `--pause-event` in `LivelyInfo.Arguments`. | `Lively.Player.WebView2/StartArgs.cs:65` `Lively/Core/Wallpapers/WebWebView2.cs:84` | lively-player-web, lively-core, lively-sysinfo | Integration test: page with each argument receives that callback, and no other page does. | verified |
| WEB-23 | `--audio` in the arguments, or type `webaudio`, turns on the audio spectrum for the page. | `Lively/Core/Wallpapers/WebCefSharpProcess.cs:73-74` `Lively/Core/Wallpapers/WebWebView2.cs:80-81` | lively-player-web, lively-core, lively-sysinfo | Integration test: both forms deliver samples. | verified |
| WEB-24 | User arguments beginning `--x` are accepted as `--wallpaper-x` player options (including verbose log and audio device). | `Lively/Core/Wallpapers/WebCefSharpProcess.cs:401` `Lively/Core/Wallpapers/WebWebView2.cs:423` | lively-core, lively-player-web | Unit test: argument rewrite. | verified |
| WEB-25 | A missing WebView2 runtime is reported as "WebView2 not found". | `Lively/Core/Wallpapers/WebWebView2.cs:211` | lively-core, lively-player-web | Manual: run on a machine without the runtime, or point at an empty runtime folder. | todo |
| WEB-26 | In packaged builds the paths handed to the web player are resolved to the real package-local paths. | `Lively/Core/Wallpapers/WebWebView2.cs:404` `Lively.Common/Helpers/PackageUtil.cs:57-81` | lively-core, lively-common | Manual: MSIX build, apply a local web wallpaper. | todo |
| WEB-27 | The web player exits when the core closes its standard input. | `Lively.Player.WebView2/Form1.cs:99` | lively-player-web | Integration test: close stdin and assert exit. | verified |
| WEB-28 | A screenshot command captures the page as jpeg, png, webp or bmp and answers with success or failure. | `Lively.Player.WebView2/Form1.cs:521` | lively-player-web | Integration test: each format produces a decodable file. | verified |
| WEB-29 | A reload command reloads the page. | `Lively.Player.CefSharp/Form1.cs:203` `Lively.Player.WebView2/Form1.cs:491-505` | lively-player-web | Integration test: page load counter increments. | verified |
| WEB-30 | The CefSharp engine setting (`WebBrowser=cef`) keeps working: pages that upstream ran in CEF run in the Rust web host. | `Lively.Player.CefSharp/Program.cs` `Lively/Factories/WallpaperPluginFactory.cs:47-74` | lively-core, lively-player-web | Integration test: settings with `cef` load and a web wallpaper runs. | verified |
| WEB-31 | Pop-ups opened by a page under CEF load in the same view. | `Lively.Player.CefSharp/Extensions/CefSharp/PopUpHandle.cs:25` | lively-player-web | Manual: page that calls window.open with `cef` selected. | verified |
| WEB-32 | CEF writes a browser log to `Cef\logfile.txt`, emptied at each start, which the log export includes. | `Lively.Player.CefSharp/Form1.cs:363` `Lively.Common/Helpers/LogUtil.cs:86-88` | lively-player-web, lively-common | Unit test: log export includes the web host log. | verified |

## Desktop layering and Explorer restarts (DESK)

| ID | Behaviour | Upstream source | Target crate | How to verify | Status |
|---|---|---|---|---|---|
| DESK-01 | The wallpaper layer is created by sending message 0x052C (wParam 0xD, lParam 1) to Progman with a 1 second timeout. | `Lively/Core/WinDesktopCore.cs:180-186` | lively-core | Manual: wallpapers appear behind the icons on Windows 10 and 11. | todo |
| DESK-02 | On the classic desktop the target is the WorkerW that follows the window containing `SHELLDLL_DefView`. | `Lively/Core/WinDesktopCore.cs:199-217` | lively-core, lively-common | Unit test: window-tree search over a fake tree; M: Windows 10. | todo |
| DESK-03 | The raised desktop (Windows 11 24H2) is detected by `WS_EX_NOREDIRECTIONBITMAP` on Progman. | `Lively/Core/WinDesktopCore.cs:173` | lively-core | Unit test: style flag test. | verified |
| DESK-04 | On the raised desktop the WorkerW is taken from Progman's children. | `Lively/Core/WinDesktopCore.cs:219-230` | lively-core | Manual: Windows 11 24H2 or later. | todo |
| DESK-05 | On the raised desktop a wallpaper window is made a layered child of Progman (alpha 255), placed below the icon view, with WorkerW kept at the bottom. | `Lively/Core/WinDesktopCore.cs:1037-1096` | lively-core | Manual: on 24H2 icons stay clickable and the wallpaper shows under them. | todo |
| DESK-06 | On Windows 7 the WorkerW is hidden and wallpapers are parented to Progman. | `Lively/Core/WinDesktopCore.cs:232-240` | lively-core | Manual: Windows 7 virtual machine. | todo |
| DESK-07 | Elsewhere the wallpaper window is parented to the WorkerW. | `Lively/Core/WinDesktopCore.cs:1037-1096` | lively-core | Integration test: parent of the player window after attach. | verified |
| DESK-08 | When restarting wallpapers finds no WorkerW, desktop setup is retried once after 500 ms. | `Lively/Core/WinDesktopCore.cs:593-598` | lively-core | Unit test: retry logic with a fake finder. | verified |
| DESK-09 | If desktop-layer setup failed, the core reports itself not initialised and the UI shows the WorkerW setup error when it opens. | `Lively.UI.Shared/ViewModels/MainViewModel.cs:95-96` `Lively/RPC/WinDesktopCoreServer.cs:69` | lively-core, lively-ui | Unit test: stats response; M: UI banner with a failing core. | verified |
| DESK-10 | Destroying the WorkerW is detected; on the raised desktop it is set up again and existing windows re-attached, otherwise all wallpapers are restarted. | `Lively/Core/WinDesktopCore.cs:249-280` | lively-core | Manual: change the Windows wallpaper or theme while a wallpaper runs. | todo |
| DESK-11 | After an Explorer restart (TaskbarCreated with a new Explorer process id) all wallpapers are restored. | `Lively/Core/WinDesktopCore.cs:1100-1123` `Lively/Views/WindowMsg/WndProcMsgWindow.xaml.cs:36-50` | lively-core | Manual: restart Explorer from Task Manager. | todo |
| DESK-12 | A TaskbarCreated message without an Explorer process change (for example a DPI change) restarts nothing. | `Lively/Core/WinDesktopCore.cs:1100-1123` | lively-core | Unit test: handler with the same pid; M: change display scaling. | todo |
| DESK-13 | A second Explorer crash within 30 seconds (`TaskbarCrashTimeOutDelay`) shows an error box, closes every wallpaper and resets. | `Lively/Core/WinDesktopCore.cs:1100-1123` | lively-core | Unit test: two events with a fake clock. | verified |
| DESK-14 | On session unlock, wallpapers are restarted when `IsRestartAfterLockscreen` is set. | `Lively/Core/WinDesktopCore.cs:1127-1153` | lively-core | Unit test: decision table. | verified |
| DESK-15 | On session unlock wallpapers are restarted if the WorkerW is no longer valid, or one second later if any wallpaper process has exited. | `Lively/Core/WinDesktopCore.cs:1127-1153` | lively-core | Unit test: decision table; M: kill a player, lock and unlock. | todo |
| DESK-16 | `IsWorkerWParent` (hand-edited setting, read once at start) changes how the wallpaper is parented on the raised desktop. | `Lively/Core/WinDesktopCore.cs:105` `Lively/Core/WinDesktopCore.cs:1037-1096` | lively-core, lively-models | Unit test: parenting choice with the flag set. | verified |
| DESK-17 | High-contrast mode only logs a warning. | `Lively/Core/WinDesktopCore.cs:101` | lively-core | Manual: enable a contrast theme and read the log. | todo |
| DESK-18 | In exclusive screensaver mode the desktop core does not touch the desktop. | `Lively/Core/WinDesktopCore.cs:98` | lively-core | Unit test: initialisation skipped. | verified |
| DESK-19 | Wallpaper set requests are processed one at a time. | `Lively/Core/WinDesktopCore.cs:285-428` | lively-core | Integration test: two concurrent requests for one display leave one player. | verified |
| DESK-20 | Web wallpapers are told to reload once attached so they lay out at the final size. | `Lively/Core/WinDesktopCore.cs:285-428` | lively-core, lively-player-web | Integration test: page sees the final window size. | verified |
| DESK-21 | Each wallpaper covers its display's bounds relative to the desktop layer, including negative monitor coordinates. | `Lively/Core/WinDesktopCore.cs:517-551` | lively-core | Unit test: coordinate mapping; M: secondary monitor left of the primary. | todo |
| DESK-22 | In span mode the single window covers the whole virtual desktop. | `Lively/Core/WinDesktopCore.cs:556-576` | lively-core | Manual: two monitors. | todo |
| DESK-23 | Closing a wallpaper redraws the desktop with the user's own wallpaper, except on the raised desktop. | `Lively/Core/WinDesktopCore.cs:1028-1035` | lively-core | Manual: close and check no frame remains. | todo |
| DESK-24 | With `DesktopAutoWallpaper` on, a screenshot of the new wallpaper becomes the Windows wallpaper after it loads. | `Lively/Core/WinDesktopCore.cs:440-509` | lively-core | Manual: enable, apply a video, quit, look at the desktop. | todo |
| DESK-25 | That Windows wallpaper uses position center, stretch, fit, fill or span matching the video scaler and arrangement. | `Lively/Core/WinDesktopCore.cs:440-509` | lively-core | Unit test: scaler to position mapping. | verified |
| DESK-26 | With the taskbar theme set to a wallpaper mode, the taskbar accent is recomputed from the primary (or only) wallpaper's screenshot. | `Lively/Core/WinDesktopCore.cs:440-509` | lively-core | Manual: apply differently coloured wallpapers. | todo |
| DESK-27 | Disposing the desktop core closes all wallpapers and refreshes the desktop. | `Lively/Core/WinDesktopCore.cs:1367-1402` | lively-core | Integration test: dispose with fake players. | verified |

## Displays and arrangements (DISP)

| ID | Behaviour | Upstream source | Target crate | How to verify | Status |
|---|---|---|---|---|---|
| DISP-01 | The display list is refreshed on `WM_DISPLAYCHANGE`. | `Lively/Core/Display/DisplayManager.cs:62-69` | lively-core | Manual: plug and unplug a monitor. | todo |
| DISP-02 | Display indexes are 1-based in enumeration order. | `Lively/Core/Display/DisplayManager.cs:113-117` | lively-core | Unit test: fake enumeration. | verified |
| DISP-03 | A display is identified by its monitor device interface id, which layout files store. | `Lively/Core/Display/DisplayManager.cs:242` `Lively.Models/DisplayMonitor.cs:90-92` | lively-core, lively-models | Unit test: equality; load an upstream WallpaperLayout.json. | verified |
| DISP-04 | A display without an interface id gets a synthetic id from a hash of its position and size, marked local or remote session. | `Lively/Core/Display/DisplayManager.cs:259-269` | lively-core | Unit test: the generated string matches upstream for the same rectangle. | verified |
| DISP-05 | The per-process DPI mode is per-monitor aware so all coordinates are physical pixels at mixed scaling. | `Lively/app.manifest:56` | lively-core, lively-player-web, lively-player-media | Manual: 100% and 150% monitors; wallpapers fill both exactly. | todo |
| DISP-06 | Per arrangement: each display runs its own wallpaper, and setting one replaces only that display's. | `Lively/Core/WinDesktopCore.cs:285-428` | lively-core | Integration test: two fake displays. | verified |
| DISP-07 | Span arrangement: setting a wallpaper closes all others and runs one across the virtual desktop. | `Lively/Core/WinDesktopCore.cs:285-428` | lively-core | Integration test: one player afterwards. | verified |
| DISP-08 | Duplicate arrangement: one player per display, all non-primary muted, and all sought to 0 together. | `Lively/Core/WinDesktopCore.cs:285-428` | lively-core | Integration test: three fake displays; record volume and seek messages. | verified |
| DISP-09 | Every change of running wallpapers is saved to `WallpaperLayout.json` with the display and wallpaper folder. | `Lively/Core/WinDesktopCore.cs:640-674` | lively-core, lively-models | Integration test: set then read the file. | verified |
| DISP-10 | In per mode the saved layout keeps entries for disconnected displays. | `Lively/Core/WinDesktopCore.cs:640-674` | lively-core | Integration test: remove a display, set another wallpaper, read the file. | verified |
| DISP-11 | While displays are being reconfigured, wallpapers are unpaused and pause evaluation is deferred. | `Lively/Core/Suspend/PlaybackDeferrer.cs` | lively-core | Unit test: deferrer state machine. | verified |
| DISP-12 | After a display change a selected display that disappeared falls back to the primary. | `Lively/Core/WinDesktopCore.cs:676-852` | lively-core | Unit test: resolution over display lists. | verified |
| DISP-13 | Per mode: a disconnected display's wallpaper is closed, remembered and restored when the display returns. | `Lively/Core/WinDesktopCore.cs:676-852` | lively-core | Integration test: fake remove then add. | verified |
| DISP-14 | Duplicate mode: a removed display's copy is closed and a new display gets a copy. | `Lively/Core/WinDesktopCore.cs:676-852` | lively-core | Integration test: fake add and remove. | verified |
| DISP-15 | Span mode: the window is resized to the new virtual desktop bounds. | `Lively/Core/WinDesktopCore.cs:676-852` | lively-core | Integration test: fake bounds change. | verified |
| DISP-16 | A resolution or position change moves and resizes existing wallpapers. | `Lively/Core/WinDesktopCore.cs:676-852` | lively-core | Manual: change resolution and swap monitor order. | todo |
| DISP-17 | At startup, per mode restores each saved display's wallpaper; entries for missing displays wait in the disconnected list and unreadable folders are skipped. | `Lively/Core/WinDesktopCore.cs:854-889` | lively-core | Integration test: seeded layout with one missing display and one broken folder. | verified |
| DISP-18 | At startup, span and duplicate modes restore the first saved entry on the primary display. | `Lively/Core/WinDesktopCore.cs:891-914` | lively-core | Integration test: seeded layout. | verified |
| DISP-19 | Restarting wallpapers (restore) re-creates each one, and a duplicate wallpaper only once. | `Lively/Core/WinDesktopCore.cs:581-637` | lively-core | Integration test: count set operations. | verified |
| DISP-20 | Wallpapers can be closed all at once, by display, by type or by library item, and are removed from the watchdog. | `Lively/Core/WinDesktopCore.cs:916-1005` | lively-core | Integration test: each close variant. | verified |
| DISP-21 | A grid overlay per display can be shown to debug window coverage. | `Lively/Services/WindowService.cs:49-112` `Lively/Views/WindowCoverageDebugOverlay.xaml.cs` | lively-core | Manual: toggle it from the diagnostic window. | todo |

## Pause rules and monitor algorithms (PAUSE)

| ID | Behaviour | Upstream source | Target crate | How to verify | Status |
|---|---|---|---|---|---|
| PAUSE-01 | Playback rules are evaluated every `ProcessTimerInterval` milliseconds (default 500), read once at start. | `Lively/Core/Suspend/Playback.cs:58` `Lively.Models/SettingsModel.cs:173` | lively-core | Unit test: timer period from settings. | verified |
| PAUSE-02 | A running screensaver pauses the desktop wallpapers (not the screensaver's own). | `Lively/Core/Suspend/Playback.cs:400-423` | lively-core | Unit test: rule engine with screensaver flag. | verified |
| PAUSE-03 | The "always paused" policy pauses everything and overrides all other rules. | `Lively/Core/Suspend/Playback.cs:400-423` | lively-core | Unit test: rule engine. | verified |
| PAUSE-04 | Wallpapers pause while the workstation is locked. | `Lively/Core/Suspend/Playback.cs:400-423` | lively-core | Manual: lock and check the player's pause log. | todo |
| PAUSE-05 | A lock screen already showing at start (LockApp foreground) is detected. | `Lively/Core/Suspend/Playback.cs:460-474` | lively-core | Unit test: foreground process name check. | verified |
| PAUSE-06 | With `RemoteDesktopPause` = pause, wallpapers pause after a remote session connects and resume when it disconnects. | `Lively/Core/Suspend/Playback.cs:400-423` `Lively/Core/Suspend/Playback.cs:64` | lively-core | Manual: connect by RDP. | todo |
| PAUSE-07 | With `BatteryPause` = pause, wallpapers pause while running on battery. | `Lively/Core/Suspend/Playback.cs:400-423` `Lively.Common/Helpers/Hardware/PowerUtil.cs:25-27` | lively-core, lively-common | Unit test: fake power status; M: unplug a laptop. | todo |
| PAUSE-08 | With `PowerSaveModePause` = pause, wallpapers pause while battery saver is on. | `Lively/Core/Suspend/Playback.cs:400-423` `Lively.Common/Helpers/Hardware/PowerUtil.cs:20-30` | lively-core, lively-common | Unit test: fake power status. | verified |
| PAUSE-09 | `ProcessMonitorAlgorithm` selects foreground, all, grid or gamemode evaluation. | `Lively/Core/Suspend/Playback.cs:131-142` `Lively.Models/Enums/ProcessMonitorAlgorithm.cs` | lively-core, lively-models | Unit test: dispatch. | verified |
| PAUSE-10 | Foreground algorithm: when the desktop or no valid window is in front, everything plays at the global volume. | `Lively/Core/Suspend/Playback.cs:155-222` | lively-core | Unit test: fake window state. | verified |
| PAUSE-11 | Foreground algorithm: a fullscreen rule pauses when the focus rule is pause or the foreground window covers the display's working area. | `Lively/Core/Suspend/Playback.cs:155-222` | lively-core | Unit test: truth table of both settings and coverage. | verified |
| PAUSE-12 | `AppFullscreenPause` = ignore means windows never pause wallpapers. | `Lively/Core/Suspend/Playback.cs:155-222` `Lively/Core/Suspend/Playback.cs:224-335` | lively-core | Unit test: rule engine for each algorithm. | verified |
| PAUSE-13 | With `DisplayPauseSettings` = perdisplay only the affected display's wallpaper pauses. | `Lively/Core/Suspend/Playback.cs:155-222` `Lively/Core/Suspend/Playback.cs:224-335` | lively-core | Unit test: two displays. | verified |
| PAUSE-14 | With `DisplayPauseSettings` = all any affected display pauses every wallpaper. | `Lively/Core/Suspend/Playback.cs:155-222` `Lively/Core/Suspend/Playback.cs:224-335` | lively-core | Unit test: two displays. | verified |
| PAUSE-15 | Duplicate arrangement always behaves as "pause all" in the all and grid algorithms. | `Lively/Core/Suspend/Playback.cs:224-335` | lively-core | Unit test: duplicate with perdisplay. | verified |
| PAUSE-16 | Span arrangement with perdisplay pauses only when every display is covered (all and grid). | `Lively/Core/Suspend/Playback.cs:224-335` | lively-core | Unit test: one of two displays covered. | verified |
| PAUSE-17 | All algorithm: a display counts as covered when any single window is maximised or covers at least 95% of it. | `Lively/Core/Suspend/Playback.cs:224-335` `Lively.Common/Helpers/WindowUtil.cs:66-74` | lively-core, lively-common | Unit test: rectangles. | verified |
| PAUSE-18 | Grid algorithm: a display counts as covered when a window is maximised or covers 95%, or when the visible windows together leave at most 5% of 50-pixel tiles free. | `Lively.Common/Helpers/WindowUtil.cs:13-64` | lively-common | Unit test: rectangle sets around the threshold. | verified |
| PAUSE-19 | `ProcessMonitorGridTileSize` and `ProcessMonitorGridTileCoverageThreshold` (hand-edited) change the grid computation. | `Lively/Core/Suspend/Playback.cs:140` `Lively.Models/SettingsModel.cs:170` | lively-core, lively-models | Unit test: non-default values. | verified |
| PAUSE-20 | Only visible, non-cloaked, non-layered, non-transparent, non-minimised, titled top-level windows that are not tool or no-activate windows count. | `Lively.Common/Helpers/WindowUtil.cs:76-105` | lively-common | Unit test: predicate over window attributes. | verified |
| PAUSE-21 | Desktop and shell window classes (WorkerW, Progman, CoreWindow, task view, Xaml islands, dashboard, taskbars, tray overflow, Rainmeter, `_cls_desk_`) never count. | `Lively.Common/WindowClassExclusions.cs:6-30` | lively-common | Unit test: class list equality. | verified |
| PAUSE-22 | Gamemode algorithm: wallpapers pause only while Windows reports an exclusive Direct3D fullscreen app; otherwise they play at the global volume. | `Lively/Core/Suspend/Playback.cs:337-356` | lively-core | Unit test: each notification state. | verified |
| PAUSE-23 | When a pause condition ends, wallpapers resume without user action. | `Lively/Core/Suspend/Playback.cs:131-142` | lively-core | Manual: maximise and restore a window. | todo |

## Per-application rules (APPR)

| ID | Behaviour | Upstream source | Target crate | How to verify | Status |
|---|---|---|---|---|---|
| APPR-01 | `AppRules.json` entries match processes by name, ignoring case. | `Lively/Core/Suspend/Playback.cs:425-451` | lively-core, lively-models | Unit test: rule match. | verified |
| APPR-02 | An app with a `pause` rule pauses wallpapers when it is in the foreground (foreground algorithm) or has a visible window (all and grid), pausing all displays. | `Lively/Core/Suspend/Playback.cs:155-222` `Lively/Core/Suspend/Playback.cs:224-250` | lively-core | Unit test: rule engine. | verified |
| APPR-03 | Rules with `ignore` or `kill` load and save unchanged and have no effect. | `Lively/Core/Suspend/Playback.cs:425-451` `Lively.Models/Enums/AppRules.cs` | lively-core, lively-models | Unit test: round trip and no action. | verified |
| APPR-04 | A rule is created from a chosen executable using its file name without extension. | `Lively.Common/Factories/ApplicationsRulesFactory.cs:9-13` | lively-common | Unit test: path to rule. | verified |

## Audio rules (AUD)

| ID | Behaviour | Upstream source | Target crate | How to verify | Status |
|---|---|---|---|---|---|
| AUD-01 | The global wallpaper volume (`AudioVolumeGlobal`, default 75) applies to playing wallpapers. | `Lively/Core/Suspend/Playback.cs:296-334` | lively-core | Integration test: fake player receives volume. | verified |
| AUD-02 | With `AudioOnlyOnDesktop` on, wallpapers are muted while an application window is in front or on their display, and unmuted on the bare desktop. | `Lively/Core/Suspend/Playback.cs:155-222` `Lively/Core/Suspend/Playback.cs:296-334` | lively-core | Unit test: desktop against window states. | verified |
| AUD-03 | `DisplayAudioOutput` = all gives every display's wallpaper the volume in per arrangement. | `Lively/Core/Suspend/Playback.cs:296-334` | lively-core | Unit test: two displays. | verified |
| AUD-04 | `DisplayAudioOutput` = selection gives the volume only to the selected display (primary if it is missing) and 0 to others, in per arrangement. | `Lively/Core/Suspend/Playback.cs:296-334` | lively-core | Unit test: two displays, with the foreground algorithm too. | verified |
| AUD-05 | In duplicate arrangement only the primary display's copy is audible. | `Lively/Core/WinDesktopCore.cs:285-428` | lively-core | Integration test: record volume and mute per display. | verified |
| AUD-06 | The audio visualiser captures the device in `VisualizerAudioDeviceId`, or the default output when empty. | `Lively.Common.Services/NAudioVisualizerService.cs:36` `Lively.Models/SettingsModel.cs:126` | lively-sysinfo | Manual: choose a second output device. | todo |

## Input forwarding (INP)

| ID | Behaviour | Upstream source | Target crate | How to verify | Status |
|---|---|---|---|---|---|
| INP-01 | `InputForward` selects off, mouse, or mouse and keyboard. | `Lively/Core/WinDesktopCore.cs:1157-1270` `Lively.Models/Enums/InputForwardMode.cs` | lively-core, lively-models | Unit test: event filter per mode. | verified |
| INP-02 | Input is read with raw input so it works while the wallpaper is behind the icons. | `Lively/Views/WindowMsg/RawInputMsgWindow.xaml.cs:42` | lively-core | Manual: move the mouse over a parallax wallpaper. | todo |
| INP-03 | Clicks and keys are forwarded only while the foreground window is the desktop. | `Lively/Core/WinDesktopCore.cs:1157-1270` | lively-core | Unit test: foreground classes; M: type in an editor. | todo |
| INP-04 | With `MouseInputMovAlways` on, mouse movement is forwarded even when another window is focused. | `Lively/Core/WinDesktopCore.cs:1157-1270` | lively-core | Unit test: filter. | verified |
| INP-05 | The physical primary button produces left-button down and up messages. With swapped buttons, the physical right button produces those same left-button messages. | `Lively/Core/WinDesktopCore.cs:1173-1215` `Lively.Common/Helpers/InputUtil.cs:13-29` | lively-core, lively-desktop | Unit test: message mapping. | verified |
| INP-06 | Keyboard events are forwarded with scan code and key state to the wallpaper on the cursor's display, or to all in span mode. | `Lively/Core/WinDesktopCore.cs:1157-1270` `Lively.Common/Helpers/InputUtil.cs:57-71` | lively-core, lively-common | Unit test: lParam bits; M: page that shows keys. | todo |
| INP-07 | Mouse coordinates are converted to display-local pixels, or virtual-desktop-local in span mode. | `Lively.Common/Helpers/InputUtil.cs:77-91` | lively-common | Unit test: negative-origin monitors. | verified |
| INP-08 | Only app, web, webaudio, url, bizhawk, unity, godot and unityaudio wallpapers receive input. | `Lively.Common/Extensions/WallpaperExtensions.cs:34-50` | lively-common | Unit test: all twelve types. | verified |
| INP-09 | The mouse wheel is not forwarded. | `Lively/Views/WindowMsg/RawInputMsgWindow.xaml.cs:123-151` | lively-core | Manual: scroll over a scrollable wallpaper page. | todo |
| INP-10 | Raw input is always registered for mouse and keyboard (the screensaver depends on it even when forwarding is off). | `Lively/Views/WindowMsg/RawInputMsgWindow.xaml.cs:27` `Lively/Services/ScreensaverService.cs:470-475` | lively-core | Manual: with InputForward off a key still ends the screensaver. | todo |

## Screensaver (SCR)

| ID | Behaviour | Upstream source | Target crate | How to verify | Status |
|---|---|---|---|---|---|
| SCR-01 | `ScreensaverIdleDelay` offers none, 1, 2, 3, 5, 10, 15, 20, 25, 30, 45, 60 and 120 minutes. | `Lively.Models/Enums/ScreensaverIdleTime.cs` `Lively/Extensions/ScreensaverIdleTimeExtensions.cs` | lively-models, lively-ui | Unit test: enum values and milliseconds. | verified |
| SCR-02 | With an idle delay set, the screensaver starts once user input has been idle that long (checked by a timer). | `Lively/Core/WinDesktopCore.cs:1302-1350` `Lively/Helpers/SystemIdleUtil.cs:21-37` | lively-core | Unit test: fake idle clock. | verified |
| SCR-03 | Changing the idle delay starts, restarts or stops the timer without a restart of the app. | `Lively/RPC/UserSettingsServer.cs:127-135` | lively-core | Integration test: set settings over RPC and observe the timer state. | verified |
| SCR-04 | Idle start is suppressed while an exclusive Direct3D fullscreen app runs. | `Lively/Core/WinDesktopCore.cs:1325-1345` `Lively/Helpers/SystemIdleUtil.cs:40-58` | lively-core | Unit test: decision function. | verified |
| SCR-05 | Idle start is suppressed while any system media session is playing (query limited to 5 s). | `Lively/Core/WinDesktopCore.cs:1325-1345` `Lively/Helpers/SystemIdleUtil.cs:61-83` | lively-core, lively-sysinfo | Unit test: decision function; M: play music and wait. | todo |
| SCR-06 | With `ScreensaverAudioIdleCheck` on, idle start is also suppressed while a process other than a wallpaper is producing sound. | `Lively/Core/WinDesktopCore.cs:1335-1337` `Lively/Helpers/SystemIdleUtil.cs:86-122` | lively-core, lively-sysinfo | Unit test: pid sets. | verified |
| SCR-07 | `ScreensaverType` wallpaper shows the current wallpaper layout and arrangement. | `Lively/Services/ScreensaverService.cs:199-204` | lively-core | Unit test: layout selection. | verified |
| SCR-08 | `ScreensaverType` different shows the layout stored in `ScreenSaverLayout.json` for `ScreensaverArragement`. | `Lively/Services/ScreensaverService.cs:205-218` | lively-core, lively-models | Unit test: load an upstream file and select the entry. | verified |
| SCR-09 | With no layout or an empty one, a black window covers the whole virtual desktop. | `Lively/Services/ScreensaverService.cs:223-228` | lively-core | Manual: start with no wallpaper set. | todo |
| SCR-10 | Per mode: each listed display shows its wallpaper and displays without one are black. | `Lively/Services/ScreensaverService.cs:232-260` | lively-core | Unit test: window plan for three displays. | verified |
| SCR-11 | Per mode: a wallpaper that fails to load is replaced by a black window on that display, and entries for missing displays are skipped. | `Lively/Services/ScreensaverService.cs:236-254` | lively-core | Unit test: window plan with a broken folder and a missing display. | verified |
| SCR-12 | Span mode shows one window across the virtual desktop. | `Lively/Services/ScreensaverService.cs:261-275` | lively-core | Manual: two monitors. | todo |
| SCR-13 | Duplicate mode shows the wallpaper on every display. | `Lively/Services/ScreensaverService.cs:276-293` | lively-core | Manual: two monitors. | todo |
| SCR-14 | Screensaver windows are borderless, topmost and cover their display completely. | `Lively/Services/ScreensaverService.cs:299-340` | lively-core | Integration test: window styles and rectangles. | verified |
| SCR-15 | `ScreensaverGlobalVolume` applies to the primary display (or the span window); other displays are silent. | `Lively/Services/ScreensaverService.cs:240` `Lively/Services/ScreensaverService.cs:266` `Lively/Services/ScreensaverService.cs:283` | lively-core | Unit test: volume plan. | verified |
| SCR-16 | With fade-in, the screen fades to black over 10 seconds before the screensaver shows, then the black layer fades out over 0.5 s. | `Lively/Services/ScreensaverService.cs:77-96` `Lively/Views/BlankWindow.xaml.cs` | lively-core | Manual: trigger by idle with fade-in on. | todo |
| SCR-17 | Any mouse move, button or key during the fade cancels the start. | `Lively/Services/ScreensaverService.cs:98-109` | lively-core | Manual: move the mouse during the fade. | todo |
| SCR-18 | Starting moves the mouse cursor off screen. | `Lively/Services/ScreensaverService.cs:114-115` | lively-core | Manual: cursor not visible during the screensaver. | todo |
| SCR-19 | Mouse movement, a mouse button or a key press stops the screensaver. | `Lively/Services/ScreensaverService.cs:470-488` | lively-core | Manual: each input type. | todo |
| SCR-20 | A display configuration change stops the screensaver. | `Lively/Services/ScreensaverService.cs:158-161` | lively-core | Unit test: display event while running. | verified |
| SCR-21 | With `ScreensaverLockOnResume`, stopping after more than `ScreensaverGracePeriod` seconds (default 5) locks the workstation. | `Lively/Services/ScreensaverService.cs:141-144` | lively-core | Unit test: elapsed time table; M: verify the lock. | todo |
| SCR-22 | The screensaver windows stay up until the lock happens or `ScreensaverLockWaitTimeout` (default 5 s) passes. | `Lively/Services/ScreensaverService.cs:490-523` | lively-core | Unit test: fake session event. | verified |
| SCR-23 | Start and stop requests while a transition is in progress are ignored. | `Lively/Services/ScreensaverService.cs:66-67` `Lively/Services/ScreensaverService.cs:130-131` | lively-core | Unit test: double start. | verified |
| SCR-24 | The Windows preview box shows a small spinning Lively icon as a child of the dialog, and closes with it. | `Lively/Services/ScreensaverService.cs:420-468` `Lively/Views/ScreenSaverPreview.xaml` | lively-core | Manual: open the Windows screensaver settings with one monitor. | todo |
| SCR-25 | The preview is shown only on single-monitor systems and only inside a window of class `SSDemoParent`. | `Lively/Services/ScreensaverService.cs:423-442` | lively-core | Unit test: guard function. | verified |
| SCR-26 | The control panel's screensaver tab offers "same as wallpaper" or "different", saved as `ScreensaverType`; adding is enabled only in "different". | `Lively.UI.Shared/ViewModels/ControlPanel/ScreensaverLayoutViewModel.cs:125-145` `Lively.UI.Shared/ViewModels/ControlPanel/ScreensaverLayoutViewModel.cs:268-270` `Lively.UI.WinUI/Views/Pages/ControlPanel/ScreensaverLayoutView.xaml:141-148` | lively-ui | Unit test: enabled state per type. | verified |
| SCR-27 | In "different" the arrangement (per, span, duplicate) is chosen in a flyout and saved as `ScreensaverArragement`; in "same" the wallpaper arrangement is shown. | `Lively.UI.Shared/ViewModels/ControlPanel/ScreensaverLayoutViewModel.cs:105-123` `Lively.UI.WinUI/Views/Pages/ControlPanel/ScreensaverLayoutView.xaml:52-75` | lively-ui | Unit test: effective arrangement function. | verified |
| SCR-28 | "Add" lets the user pick a library wallpaper for the selected display (per) or for the whole arrangement (span, duplicate), replacing an existing choice, and saves `ScreenSaverLayout.json`. | `Lively.UI.Shared/ViewModels/ControlPanel/ScreensaverLayoutViewModel.cs:147-218` `Lively.UI.Shared/ViewModels/ControlPanel/ScreensaverLayoutViewModel.cs:372-375` | lively-ui, lively-common | Integration test: temp layout file through add and replace. | verified |
| SCR-29 | "Remove" is enabled only when the selection has a screensaver wallpaper in "different", and deletes it for that display (per) or the whole arrangement. | `Lively.UI.Shared/ViewModels/ControlPanel/ScreensaverLayoutViewModel.cs:220-266` | lively-ui | Unit test: command state and removal per arrangement. | verified |
| SCR-30 | `ScreenSaverLayout.json` is a list of `Layout` plus `Wallpapers` (display and library folder), one entry per arrangement so each keeps its own choices; upstream files load unchanged. | `Lively.Models/ScreenSaverLayoutModel.cs:6-10` `Lively.UI.Shared/ViewModels/ControlPanel/ScreensaverLayoutViewModel.cs:377-389` | lively-models | Unit test: round-trip an upstream file. | verified |
| SCR-31 | A saved screensaver wallpaper whose folder can no longer be loaded is left out of the preview without an error dialog. | `Lively.UI.Shared/ViewModels/ControlPanel/ScreensaverLayoutViewModel.cs:329-355` | lively-ui | Unit test: missing folder. | verified |
| SCR-32 | The screensaver tab shows each display with the preview of its screensaver wallpaper and updates when wallpapers or displays change. | `Lively.UI.Shared/ViewModels/ControlPanel/ScreensaverLayoutViewModel.cs:288-370` | lively-ui | Manual: change a wallpaper with the tab open. | todo |
| SCR-33 | The screensaver tab has a button that opens the screensaver settings page. | `Lively.UI.Shared/ViewModels/ControlPanel/ScreensaverLayoutViewModel.cs:70-74` `Lively.UI.WinUI/Views/Pages/ControlPanel/ScreensaverLayoutView.xaml:150-153` | lively-ui | Manual: press it. | verified |

## Screensaver stub (Lively.scr) (SCR2)

| ID | Behaviour | Upstream source | Target crate | How to verify | Status |
|---|---|---|---|---|---|
| SCR2-01 | The `.scr` does nothing when the foreground process is the lock screen. | `Lively.Utility.Screensaver/Program.cs:21-22` `Lively.Utility.Screensaver/Program.cs:126-138` | lively-screensaver | Unit test: guard with a fake process name. | verified |
| SCR2-02 | `/s` runs `screensaver --show true` on the running app. | `Lively.Utility.Screensaver/Program.cs:28-32` `Lively.Utility.Screensaver/Program.cs:90-93` | lively-screensaver | Unit test: argument mapping. | verified |
| SCR2-03 | `/s` with the app not running starts it with `screensaver --showExclusive true`. | `Lively.Utility.Screensaver/Program.cs:32` `Lively.Utility.Screensaver/Program.cs:40-46` | lively-screensaver | Unit test: argument mapping. | verified |
| SCR2-04 | `/p <hwnd>` (or `/p:<hwnd>`) forwards `screensaver --preview <hwnd>` only when the app is running. | `Lively.Utility.Screensaver/Program.cs:74-89` | lively-screensaver | Unit test: both argument forms. | verified |
| SCR2-05 | `/c`, `/c:<hwnd>` or no argument forwards `screensaver --configure true` only when the app is running. | `Lively.Utility.Screensaver/Program.cs:82-103` | lively-screensaver | Unit test: forms. | verified |
| SCR2-06 | Any other argument does nothing. | `Lively.Utility.Screensaver/Program.cs:94-98` `Lively.Utility.Screensaver/Program.cs:40-41` | lively-screensaver | Unit test: `/x`. | verified |
| SCR2-07 | The installed app is found through the Inno uninstall key of AppId `{E3E43E1B-DEC8-44BF-84A6-243DBA3F2CB1}` in HKCU or HKLM, 64- then 32-bit view. | `Lively.Utility.Screensaver/Program.cs:110-124` | lively-screensaver | Unit test: lookup order with a fake registry. | verified |
| SCR2-08 | Without an Inno install the stub activates the MSIX app `12030rocksdanister.LivelyWallpaper_97hta09mmv6hy!App`, only if it is already running. | `Lively.Utility.Screensaver/Program.cs:48-58` | lively-screensaver | Manual: MSIX install. | todo |
| SCR2-09 | The stub is a few-kilobyte single file that needs no runtime beyond what Windows ships. | `Lively.Utility.Screensaver/Program.cs:11-15` | lively-screensaver | Manual: copy the file alone to System32 on a clean machine and select it. | todo |

## Command line (CLI)

| ID | Behaviour | Upstream source | Target crate | How to verify | Status |
|---|---|---|---|---|---|
| CLI-01 | `Livelycu` (command utility) prints "WARNING: Lively core is currently not running!" and does nothing else when the core is not running. | `Lively.Utility.Commandline/Program.cs:27-35` | lively-cli | Integration test: run with no core. | verified |
| CLI-02 | With the core running the utility forwards its arguments unchanged. | `Lively.Utility.Commandline/Program.cs:27-35` | lively-cli, lively-ipc | Integration test: fake core records arguments. | verified |
| CLI-03 | `--help` lists verbs and options. | `Lively.Common/CommandlineArgs.cs` | lively-cli | Unit test: help output contains every verb and option. | verified |
| CLI-04 | A core from the 1.x series is told apart from 2.x by the presence of the RPC pipe alongside the mutex. | `Lively.Common/Helpers/AppLifeCycleUtil.cs` | lively-common, lively-cli | Unit test: decision function. | verified |
| CLI-05 | The verbs are app (default), setwp, closewp, seekwp, setprop, screensaver and screenshot with the upstream option names. | `Lively.Common/CommandlineArgs.cs:12` `Lively/Commandline/CommandHandler.cs` | lively-cli, lively-common | Unit test: parse every upstream example. | verified |
| CLI-06 | Arguments that fail to parse are logged and otherwise ignored. | `Lively/Commandline/CommandHandler.cs:540-548` | lively-core | Unit test: unknown verb. | verified |
| CLI-07 | Commands are ignored while in exclusive screensaver mode. | `Lively/Commandline/CommandHandler.cs:64-65` | lively-core | Unit test: handler in exclusive mode. | verified |
| CLI-08 | `app --showApp true/false` shows or closes the UI window. | `Lively/Commandline/CommandHandler.cs:80` | lively-core, lively-cli | Integration test: record UI commands. | verified |
| CLI-09 | `app --showIcons true/false` shows or hides the desktop icons. | `Lively/Commandline/CommandHandler.cs:117` `Lively.Common/Helpers/Shell/DesktopUtil.cs:8-21` | lively-core, lively-common | Manual: run both values. | verified |
| CLI-10 | `app --volume N` sets the global wallpaper volume, clamped to 0..100. | `Lively/Commandline/CommandHandler.cs:93-105` | lively-core | Unit test: 150 and -5 inputs. | verified |
| CLI-11 | `app --volume +N` or `-N` changes the volume relative to the current value. | `Lively/Commandline/CommandHandler.cs:93-105` | lively-core | Unit test: relative forms. | verified |
| CLI-12 | `app --play false` sets the always-paused policy and `--play true` returns to automatic. | `Lively/Commandline/CommandHandler.cs:107-110` | lively-core | Unit test: policy after each. | verified |
| CLI-13 | `app --startup true/false` registers or removes the Windows-startup entry. | `Lively/Commandline/CommandHandler.cs:112-115` | lively-core | Unit test: startup function called with the value. | verified |
| CLI-14 | `app --shutdown true` quits the application. | `Lively/Commandline/CommandHandler.cs:122-125` | lively-core | Integration test: core exits. | verified |
| CLI-15 | `app --restart` is accepted without error. | `Lively/Commandline/CommandHandler.cs:127-130` | lively-core | Unit test: parse. | verified |
| CLI-16 | `app --layout per/span/duplicate` closes all wallpapers, changes the arrangement and saves it; an unknown value means per. | `Lively/Commandline/CommandHandler.cs:132-143` | lively-core | Unit test: each value. | verified |
| CLI-17 | `setwp --monitor` is a 1-based display index and defaults to the primary display. | `Lively/Commandline/CommandHandler.cs:250-285` `Lively.Common/CommandlineArgs.cs:69` | lively-core | Unit test: index mapping. | verified |
| CLI-18 | `setwp --file reload` restarts the wallpaper on the given display, or all wallpapers. | `Lively/Commandline/CommandHandler.cs:150-157` | lively-core | Integration test: player restarted. | verified |
| CLI-19 | `setwp --file random --monitor N` in per mode sets a random wallpaper different from the current one on that display. | `Lively/Commandline/CommandHandler.cs:160-211` | lively-core | Unit test: selection function. | verified |
| CLI-20 | `setwp --file random` without a monitor in per mode gives every display its own random wallpaper, different from its current one. | `Lively/Commandline/CommandHandler.cs:160-211` | lively-core | Unit test: selection function. | verified |
| CLI-21 | `setwp --file random` in span or duplicate mode sets one random wallpaper different from the current one. | `Lively/Commandline/CommandHandler.cs:212-230` | lively-core | Unit test: selection function. | verified |
| CLI-22 | Random selection draws from installed and temporary library folders. | `Lively/Commandline/CommandHandler.cs:595-635` | lively-core | Integration test: temp library. | verified |
| CLI-23 | `setwp --file <folder>` applies a wallpaper folder containing `LivelyInfo.json` when it lies inside the wallpaper directory. | `Lively/Commandline/CommandHandler.cs:233-248` | lively-core | Unit test: inside, outside and look-alike prefix paths. | verified |
| CLI-24 | `setwp --file <path>` applies the library item whose file path matches, ignoring case. | `Lively/Commandline/CommandHandler.cs:250-285` | lively-core | Integration test: temp library. | verified |
| CLI-25 | `setwp --file <path>` of a new media file imports it into `SaveData\wptmp` and applies it. | `Lively/Commandline/CommandHandler.cs:250-285` | lively-core, lively-common | Integration test: temp library; folder created. | verified |
| CLI-26 | `closewp --monitor -1`, or any value in span or duplicate mode, closes every wallpaper. | `Lively/Commandline/CommandHandler.cs:289-309` | lively-core | Unit test: decision function. | verified |
| CLI-27 | `closewp --monitor N` closes the wallpaper on display N. | `Lively/Commandline/CommandHandler.cs:289-309` | lively-core | Integration test: two fake displays. | verified |
| CLI-28 | `seekwp --value N` seeks to N percent, clamped to 0..100. | `Lively/Commandline/CommandHandler.cs:311-361` | lively-core | Unit test: parse and clamp. | verified |
| CLI-29 | `seekwp --value +N/-N` seeks relatively, clamped to -100..100. | `Lively/Commandline/CommandHandler.cs:311-361` | lively-core | Unit test: parse and clamp. | verified |
| CLI-30 | `seekwp --monitor` selects the display in per mode (default primary); in span or duplicate mode every instance of that wallpaper seeks. | `Lively/Commandline/CommandHandler.cs:311-361` | lively-core | Integration test: duplicate with two fakes. | verified |
| CLI-31 | `setprop --property name=value --monitor N` changes a property of the running wallpaper on display N (default primary); names are case-sensitive. | `Lively/Commandline/CommandHandler.cs:363-400` | lively-core | Unit test: lookup. | verified |
| CLI-32 | `setprop` accepts a slider value, or `++x` / `--x` to change it relatively, clamped to min and max. | `Lively/Commandline/CommandHandler.cs:400-430` | lively-core | Unit test: the three forms. | verified |
| CLI-33 | `setprop` accepts a dropdown index, or `++x` / `--x`, clamped to the item range. | `Lively/Commandline/CommandHandler.cs:400-460` | lively-core | Unit test: the three forms. | verified |
| CLI-34 | `setprop` checkbox is checked only for the value `true`. | `Lively/Commandline/CommandHandler.cs:400-460` | lively-core | Unit test: true, True, 1. | verified |
| CLI-35 | `setprop` button presses the button; `lively_default_settings_reload` restores the wallpaper's original property file. | `Lively/Commandline/CommandHandler.cs:363-486` `Lively.Common/Helpers/Storage/JsonUtil.cs` | lively-core | Integration test: change, restore, compare file. | verified |
| CLI-36 | `setprop` folder dropdown takes a file name inside the control's folder; textbox and color take the string. | `Lively/Commandline/CommandHandler.cs:363-486` | lively-core | Unit test: written values. | verified |
| CLI-37 | `setprop` writes the change to the per-display property copy and sends it to the player (every instance in span or duplicate). | `Lively/Commandline/CommandHandler.cs:363-486` | lively-core | Integration test: file and message. | verified |
| CLI-38 | `screensaver --show true/false` starts or stops the screensaver. | `Lively/Commandline/CommandHandler.cs:488-508` | lively-core | Integration test: fake screensaver service. | verified |
| CLI-39 | `screensaver --fadeIn` overrides `ScreensaverFadeIn` for that start. | `Lively/Commandline/CommandHandler.cs:488-508` | lively-core | Unit test: resolution of the flag. | verified |
| CLI-40 | `screensaver --preview <hwnd>` shows the preview in that window. | `Lively/Commandline/CommandHandler.cs:488-508` | lively-core | Manual: Windows screensaver dialog. | todo |
| CLI-41 | `screensaver --configure true` opens the UI. | `Lively/Commandline/CommandHandler.cs:488-508` | lively-core | Integration test: show-UI recorded. | verified |
| CLI-42 | `screensaver --showExclusive true` selects exclusive mode on the first instance. | `Lively.Common/CommandlineArgs.cs:133` | lively-core | Unit test: parse. | verified |
| CLI-43 | `screenshot --file <path> --monitor N` saves the wallpaper image as JPEG, appending `.jpg` when the extension differs. | `Lively/Commandline/CommandHandler.cs:510-538` | lively-core | Unit test: path rule; I: fake player. | verified |
| CLI-44 | Commands other than layout changes do not persist settings. | `Lively/Commandline/CommandHandler.cs:28` `Lively/Commandline/CommandHandler.cs:93-143` | lively-core | Integration test: run app volume, restart, read Settings.json. | verified |

## Settings.json fields (SET)

One row per field of `SettingsModel`. Every field, read or not, keeps its name, type, default and enum numbers, and unknown fields survive a save.
"hand edited" fields have no UI control. Enum values are written as numbers.

| ID | Behaviour | Upstream source | Target crate | How to verify | Status |
|---|---|---|---|---|---|
| SET-01 | `AppVersion` (default running version) records the version that last ran and triggers update handling when it differs. | `Lively.Models/SettingsModel.cs:9` `Lively/Services/UserSettingsService.cs:42-49` | lively-core | Unit test: older value. | verified |
| SET-02 | `AppPreviousVersion` (default empty) is the version migrations compare against. | `Lively.Models/SettingsModel.cs:10` `Lively/AppInitializer.cs:136-139` | lively-core | Unit test: migration thresholds. | verified |
| SET-03 | `Language` (default empty (system)) selects the language of tray, UI and wallpaper metadata, applied at once. | `Lively.Models/SettingsModel.cs:11` `Lively/App.xaml.cs:120` `Lively.UI.Shared/ViewModels/Settings/SettingsGeneralViewModel.cs:87-89` | lively-core, lively-ui | Manual: switch language. | todo |
| SET-04 | `Startup` (default true) controls the Windows-startup registration, applied at launch and on change. | `Lively.Models/SettingsModel.cs:12` `Lively/App.xaml.cs:188` `Lively.UI.Shared/ViewModels/Settings/SettingsGeneralViewModel.cs:69-71` | lively-core, lively-ui | Integration test: test registry key. | verified |
| SET-05 | `GenerateTile` (default true): **nothing reads it**; it loads and saves with its value unchanged. | `Lively.Models/SettingsModel.cs:16` | lively-models | Unit test: round trip a non-default value. | verified |
| SET-06 | `LivelyZipGenerate` (default false): **nothing reads it**; it loads and saves with its value unchanged. | `Lively.Models/SettingsModel.cs:17` | lively-models | Unit test: round trip a non-default value. | verified |
| SET-07 | `WaterMarkTile` (default true): **nothing reads it**; it loads and saves with its value unchanged. | `Lively.Models/SettingsModel.cs:21` | lively-models | Unit test: round trip a non-default value. | verified |
| SET-08 | `IsFirstRun` (default true) triggers bundle install, splash, opening the UI and the first-run wizard; the wizard clears it. | `Lively.Models/SettingsModel.cs:22` `Lively/AppInitializer.cs:83` `Lively.UI.WinUI/Views/MainWindow.xaml.cs:96-101` | lively-core, lively-ui | Unit test: startup plan. | verified |
| SET-09 | `ControlPanelOpened` (default false) remembers that the display panel has been opened once (first-time hint). | `Lively.Models/SettingsModel.cs:23` `Lively.UI.Shared/ViewModels/MainViewModel.cs:245-248` | lively-ui | Manual: first open of the panel. | verified |
| SET-10 | `AppFocusPause` (default ignore) when pause, a focused app window pauses wallpapers (with AppFullscreenPause pause). | `Lively.Models/SettingsModel.cs:24` `Lively/Core/Suspend/Playback.cs:162` | lively-core | Unit test: rule engine. | verified |
| SET-11 | `AppFullscreenPause` (default pause) when pause, fullscreen or covering windows pause wallpapers. | `Lively.Models/SettingsModel.cs:26` `Lively/Core/Suspend/Playback.cs:161` | lively-core | Unit test: rule engine. | verified |
| SET-12 | `BatteryPause` (default ignore) when pause, wallpapers pause on battery power. | `Lively.Models/SettingsModel.cs:27` `Lively/Core/Suspend/Playback.cs:412` | lively-core | Unit test: fake power. | verified |
| SET-13 | `RemoteDesktopPause` (default pause) when pause, wallpapers pause in a remote session. | `Lively.Models/SettingsModel.cs:28` `Lively/Core/Suspend/Playback.cs:408` | lively-core | Unit test: fake session event. | verified |
| SET-14 | `PowerSaveModePause` (default ignore) when pause, wallpapers pause in battery saver. | `Lively.Models/SettingsModel.cs:29` `Lively/Core/Suspend/Playback.cs:417` | lively-core | Unit test: fake power. | verified |
| SET-15 | `DisplayPauseSettings` (default perdisplay) chooses pausing per display or all together. | `Lively.Models/SettingsModel.cs:30` `Lively/Core/Suspend/Playback.cs:190` `Lively/Core/Suspend/Playback.cs:239` | lively-core | Unit test: rule engine. | verified |
| SET-16 | `ProcessMonitorAlgorithm` (default grid) chooses the window coverage algorithm. | `Lively.Models/SettingsModel.cs:31` `Lively/Core/Suspend/Playback.cs:129` | lively-core | Unit test: dispatch. | verified |
| SET-17 | `LiveTile` (default unset): **nothing reads it**; it loads and saves with its value unchanged. | `Lively.Models/SettingsModel.cs:35` | lively-models | Unit test: round trip a non-default value. | verified |
| SET-18 | `ScalerVideo` (default fill): **nothing reads it**; it loads and saves with its value unchanged. | `Lively.Models/SettingsModel.cs:36` | lively-models | Unit test: round trip a non-default value. | verified |
| SET-19 | `ScalerGif` (default fill): **nothing reads it**; it loads and saves with its value unchanged. | `Lively.Models/SettingsModel.cs:37` | lively-models | Unit test: round trip a non-default value. | verified |
| SET-20 | `WallpaperArrangement` (default per) selects per display, span or duplicate. | `Lively.Models/SettingsModel.cs:38` `Lively/Core/WinDesktopCore.cs:285-428` | lively-core, lively-ui | Integration test: each arrangement. | verified |
| SET-21 | `SavedURL` (default https://livelywallpaper.net/demo) prefills the website address box and stores the last URL added. | `Lively.Models/SettingsModel.cs:39` `Lively.UI.Shared/ViewModels/AddWallpaperViewModel.cs:33` `Lively.UI.Shared/ViewModels/AddWallpaperViewModel.cs:62` | lively-ui | Manual: add a URL, reopen the dialog. | verified |
| SET-22 | `IgnoreUpdateTag` (default null): **nothing reads it**; it loads and saves with its value unchanged. | `Lively.Models/SettingsModel.cs:40` | lively-models | Unit test: round trip a non-default value. | verified |
| SET-23 | `ProcessTimerInterval` (default 500) is the pause-rule and coverage-overlay timer period in ms (hand edited). | `Lively.Models/SettingsModel.cs:44` `Lively/Core/Suspend/Playback.cs:58` `Lively/Views/WindowCoverageDebugOverlay.xaml.cs:35` | lively-core | Unit test: timer period. | verified |
| SET-24 | `WallpaperWaitTime` (default 20000) is the longest wait in ms for a program wallpaper window (hand edited). | `Lively.Models/SettingsModel.cs:48` `Lively/Factories/WallpaperPluginFactory.cs:168` | lively-core | Unit test: passed to the launcher. | verified |
| SET-25 | `SafeShutdown` (default true): **nothing reads it**; it loads and saves with its value unchanged. | `Lively.Models/SettingsModel.cs:49` | lively-models | Unit test: round trip a non-default value. | verified |
| SET-26 | `IsRestart` (default false): **nothing reads it**; it loads and saves with its value unchanged. | `Lively.Models/SettingsModel.cs:50` | lively-models | Unit test: round trip a non-default value. | verified |
| SET-27 | `InputForward` (default mouse) selects what input reaches wallpapers. | `Lively.Models/SettingsModel.cs:51` `Lively/Core/WinDesktopCore.cs:1160-1228` | lively-core, lively-ui | Unit test: event filter. | verified |
| SET-28 | `MouseInputMovAlways` (default true) forwards mouse movement even when an app is focused. | `Lively.Models/SettingsModel.cs:56` `Lively/Core/WinDesktopCore.cs:1160` | lively-core, lively-ui | Unit test: event filter. | verified |
| SET-29 | `TileSize` (default 1): **nothing reads it**; it loads and saves with its value unchanged. | `Lively.Models/SettingsModel.cs:57` | lively-models | Unit test: round trip a non-default value. | verified |
| SET-30 | `DisplayIdentification` (default deviceId): **nothing reads it**; it loads and saves with its value unchanged. | `Lively.Models/SettingsModel.cs:58` | lively-models | Unit test: round trip a non-default value. | verified |
| SET-31 | `VideoPlayer` (default mpv) chooses the player for video wallpapers. | `Lively.Models/SettingsModel.cs:59` `Lively/Factories/WallpaperPluginFactory.cs:77` | lively-core, lively-ui | Unit test: routing. | verified |
| SET-32 | `VideoPlayerHwAccel` (default true) turns hardware video decoding on. | `Lively.Models/SettingsModel.cs:63` `Lively/Factories/WallpaperPluginFactory.cs:95` | lively-core, lively-ui | Unit test: player arguments. | verified |
| SET-33 | `GifPlayer` (default mpv) chooses the player for GIF wallpapers. | `Lively.Models/SettingsModel.cs:67` `Lively/Factories/WallpaperPluginFactory.cs:113` | lively-core, lively-ui | Unit test: routing. | verified |
| SET-34 | `PicturePlayer` (default mpv) chooses the player for picture wallpapers (no UI control). | `Lively.Models/SettingsModel.cs:68` `Lively/Factories/WallpaperPluginFactory.cs:138` | lively-core | Unit test: routing. | verified |
| SET-35 | `WebBrowser` (default webview2) chooses the web engine. | `Lively.Models/SettingsModel.cs:69` `Lively/Factories/WallpaperPluginFactory.cs:50` `Lively/Factories/WallpaperPluginFactory.cs:183` | lively-core, lively-ui | Unit test: routing. | verified |
| SET-36 | `GifCapture` (default true) records an animated preview GIF when a wallpaper is added or edited. | `Lively.Models/SettingsModel.cs:70` `Lively/ViewModels/LibraryPreviewViewModel.cs:90` | lively-core | Unit test: flag to capture plan. | verified |
| SET-37 | `MultiFileAutoImport` (default true): **nothing reads it**; it loads and saves with its value unchanged. | `Lively.Models/SettingsModel.cs:71` | lively-models | Unit test: round trip a non-default value. | verified |
| SET-38 | `SelectedDisplay` (default primary) is the display that library actions apply to. | `Lively.Models/SettingsModel.cs:72` `Lively.UI.Shared/ViewModels/LibraryViewModel.cs:118-140` | lively-ui | Manual: select display 2, apply. | verified |
| SET-39 | `UIMode` (default normal) lite (reduced motion) makes library cards use still thumbnails instead of animated previews. | `Lively.Models/SettingsModel.cs:73` `Lively.UI.Shared/ViewModels/Settings/SettingsGeneralViewModel.cs:119-122` `Lively.UI.Shared/ViewModels/LibraryViewModel.cs:727` | lively-ui | Manual: toggle reduced motion. | verified |
| SET-40 | `WallpaperDir` (default %LOCALAPPDATA%\Lively Wallpaper\Library) is the library root. | `Lively.Models/SettingsModel.cs:74` `Lively/AppInitializer.cs:65-78` `Lively.UI.Shared/ViewModels/LibraryViewModel.cs:77-78` | lively-core, lively-ui | Integration test: temp directory. | verified |
| SET-41 | `WallpaperDirMoveExistingWallpaperNewDir` (default true) moves existing wallpapers when the library folder is changed. | `Lively.Models/SettingsModel.cs:75` `Lively.UI.Shared/ViewModels/Settings/SettingsGeneralViewModel.cs:218-220` `Lively.UI.Shared/ViewModels/Settings/SettingsGeneralViewModel.cs:278` | lively-ui, lively-common | Integration test: change folder both ways. | verified |
| SET-42 | `SysTrayIcon` (default true) shows the tray icon. | `Lively.Models/SettingsModel.cs:76` `Lively/Services/Systray.cs:73` | lively-core, lively-ui | Manual: toggle. | todo |
| SET-43 | `AutoDetectOnlineStreams` (default true) adds recognised video-site URLs as video stream wallpapers instead of web pages. | `Lively.Models/SettingsModel.cs:77` `Lively.UI.Shared/ViewModels/LibraryViewModel.cs:678` | lively-ui | Unit test: URL type decision. | verified |
| SET-44 | `IsVideoPlayerForStreams` (default false) plays stream wallpapers with mpv instead of the web player (hand edited). | `Lively.Models/SettingsModel.cs:78` `Lively/Factories/WallpaperPluginFactory.cs:171` | lively-core | Unit test: routing. | verified |
| SET-45 | `ExtractStreamMetaData` (default true): **nothing reads it**; it loads and saves with its value unchanged. | `Lively.Models/SettingsModel.cs:79` | lively-models | Unit test: round trip a non-default value. | verified |
| SET-46 | `WebDebugPort` (default empty) enables web debugging on that port. | `Lively.Models/SettingsModel.cs:83` `Lively/Factories/WallpaperPluginFactory.cs:57` `Lively/Factories/WallpaperPluginFactory.cs:189` | lively-core, lively-player-web | Manual: connect a debugger. | verified |
| SET-47 | `WallpaperBundleVersion` (default -1) is the highest bundled wallpaper pack installed. | `Lively.Models/SettingsModel.cs:84` `Lively/AppInitializer.cs:103-111` | lively-core | Integration test: bundle extraction. | verified |
| SET-48 | `StreamQuality` (default High): **nothing reads it**; it loads and saves with its value unchanged. | `Lively.Models/SettingsModel.cs:85` | lively-models | Unit test: round trip a non-default value. | verified |
| SET-49 | `AudioVolumeGlobal` (default 75) is the wallpaper volume. | `Lively.Models/SettingsModel.cs:89` `Lively/Core/Suspend/Playback.cs:316` | lively-core, lively-ui | Integration test: volume message. | verified |
| SET-50 | `AudioOnlyOnDesktop` (default true) mutes wallpapers while apps are in front. | `Lively.Models/SettingsModel.cs:90` `Lively/Core/Suspend/Playback.cs:220` `Lively/Core/Suspend/Playback.cs:318` | lively-core, lively-ui | Unit test: rule engine. | verified |
| SET-51 | `WallpaperScaling` (default fill) is the scaler for media wallpapers and the matching Windows wallpaper position. | `Lively.Models/SettingsModel.cs:91` `Lively/Factories/WallpaperPluginFactory.cs:81` `Lively/Core/WinDesktopCore.cs:476` | lively-core, lively-ui | Unit test: arguments per value. | verified |
| SET-52 | `CefDiskCache` (default false) keeps the browser profile and cache between runs. | `Lively.Models/SettingsModel.cs:92` `Lively/Factories/WallpaperPluginFactory.cs:58` `Lively/Factories/WallpaperPluginFactory.cs:210` | lively-core, lively-player-web, lively-ui | Unit test: profile path. | verified |
| SET-53 | `DebugMenu` (default false): **nothing reads it**; it loads and saves with its value unchanged. | `Lively.Models/SettingsModel.cs:93` | lively-models | Unit test: round trip a non-default value. | verified |
| SET-54 | `IsBetaOptIn` (default false): **nothing reads it**; it loads and saves with its value unchanged. | `Lively.Models/SettingsModel.cs:97` | lively-models | Unit test: round trip a non-default value. | verified |
| SET-55 | `ApplicationTheme` (default Dark) sets UI, tray and web wallpaper colour scheme (Auto follows Windows). | `Lively.Models/SettingsModel.cs:101` `Lively/App.xaml.cs:192-199` `Lively/Factories/WallpaperPluginFactory.cs:59` | lively-core, lively-ui, lively-player-web | Manual: each value. | todo |
| SET-56 | `LockScreenAutoWallpaper` (default false): **nothing reads it**; it loads and saves with its value unchanged. | `Lively.Models/SettingsModel.cs:105` | lively-models | Unit test: round trip a non-default value. | verified |
| SET-57 | `DesktopAutoWallpaper` (default false) copies a frame of the wallpaper to the Windows wallpaper. | `Lively.Models/SettingsModel.cs:109` `Lively/Core/WinDesktopCore.cs:445-469` `Lively.Common/Com/IDesktopWallpaper.cs` | lively-core, lively-ui | Manual: enable and apply. | todo |
| SET-58 | `SystemTaskbarTheme` (default none) selects the taskbar theme. | `Lively.Models/SettingsModel.cs:110` `Lively/App.xaml.cs:185-186` `Lively/Core/WinDesktopCore.cs:443` | lively-core, lively-ui | Manual: each theme. | todo |
| SET-59 | `ScreensaverType` (default wallpaper) chooses current wallpapers or a separate screensaver layout. | `Lively.Models/SettingsModel.cs:111` `Lively/Services/ScreensaverService.cs:197` | lively-core, lively-ui | Unit test: layout selection. | verified |
| SET-60 | `ScreensaverArragement` (default per) is the arrangement of the separate screensaver layout (upstream spelling). | `Lively.Models/SettingsModel.cs:112` `Lively/Services/ScreensaverService.cs:210` `Lively/Services/ScreensaverService.cs:304` | lively-core, lively-models, lively-ui | Unit test: load upstream file. | verified |
| SET-61 | `ScreensaverIdleDelay` (default none) is the idle time before the screensaver starts. | `Lively.Models/SettingsModel.cs:113` `Lively/Core/WinDesktopCore.cs:143-144` | lively-core, lively-ui | Unit test: timer. | verified |
| SET-62 | `ScreensaverOledWarning` (default false): **nothing reads it**; it loads and saves with its value unchanged. | `Lively.Models/SettingsModel.cs:114` | lively-models | Unit test: round trip a non-default value. | verified |
| SET-63 | `ScreensaverEmptyScreenShowBlack` (default true): **nothing reads it**; it loads and saves with its value unchanged. | `Lively.Models/SettingsModel.cs:115` | lively-models | Unit test: round trip a non-default value. | verified |
| SET-64 | `ScreensaverLockOnResume` (default false) locks the PC when the screensaver ends. | `Lively.Models/SettingsModel.cs:116` `Lively/Services/ScreensaverService.cs:143` | lively-core, lively-ui | Manual: verify lock. | todo |
| SET-65 | `ScreensaverGlobalVolume` (default 0) is the screensaver volume. | `Lively.Models/SettingsModel.cs:117` `Lively/Services/ScreensaverService.cs:240` | lively-core, lively-ui | Unit test: volume plan. | verified |
| SET-66 | `ScreensaverFadeIn` (default false) fades to black before an idle screensaver. | `Lively.Models/SettingsModel.cs:118` `Lively/Core/WinDesktopCore.cs:1339` `Lively/Commandline/CommandHandler.cs:493` | lively-core, lively-ui | Unit test: flag resolution. | verified |
| SET-67 | `ScreensaverGracePeriod` (default 5) is the seconds within which resume does not lock (hand edited). | `Lively.Models/SettingsModel.cs:119` `Lively/Services/ScreensaverService.cs:143` | lively-core | Unit test: elapsed table. | verified |
| SET-68 | `ScreensaverLockWaitTimeout` (default 5) is the seconds waited for the lock (hand edited). | `Lively.Models/SettingsModel.cs:120` `Lively/Services/ScreensaverService.cs:144` | lively-core | Unit test: timeout. | verified |
| SET-69 | `ScreensaverAudioIdleCheck` (default true) counts other apps’ audio as activity (hand edited). | `Lively.Models/SettingsModel.cs:121` `Lively/Core/WinDesktopCore.cs:1335` | lively-core | Unit test: decision. | verified |
| SET-70 | `KeepAwakeUI` (default false): **nothing reads it**; it loads and saves with its value unchanged. | `Lively.Models/SettingsModel.cs:122` | lively-models | Unit test: round trip a non-default value. | verified |
| SET-71 | `RememberSelectedScreen` (default true) applies library clicks to the selected display without asking. | `Lively.Models/SettingsModel.cs:123` `Lively.UI.WinUI/Views/Pages/LibraryView.xaml.cs:63-64` `Lively.UI.Shared/ViewModels/ControlPanel/WallpaperLayoutViewModel.cs:107-109` | lively-ui | Manual: toggle and click a card with two displays. | verified |
| SET-72 | `IsUpdated` (default false) is true only on the first launch of a new version and runs bundle install and migrations. | `Lively.Models/SettingsModel.cs:124` `Lively/AppInitializer.cs:83` `Lively/Services/UserSettingsService.cs:46-55` | lively-core | Unit test: load sequence. | verified |
| SET-73 | `IsUpdatedNotify` (default false) makes the UI announce the update once, then clears. | `Lively.Models/SettingsModel.cs:125` `Lively.UI.WinUI/Views/MainWindow.xaml.cs:106-110` `Lively.UI.Shared/ViewModels/MainViewModel.cs:87` | lively-ui | Manual: after an update. | verified |
| SET-74 | `IsScreensaverPluginNotify` (default true): **nothing reads it**; it loads and saves with its value unchanged. | `Lively.Models/SettingsModel.cs:130` | lively-models | Unit test: round trip a non-default value. | verified |
| SET-75 | `ApplicationThemeBackgroundPath` (default null) is the chosen theme image folder for the UI background. | `Lively.Models/SettingsModel.cs:131` `Lively.UI.Shared/ViewModels/Settings/AppThemeViewModel.cs:61-96` `Lively.UI.Shared/ViewModels/MainViewModel.cs:495-500` | lively-ui | Manual: choose a theme, restart UI. | todo |
| SET-76 | `ApplicationThemeBackground` (default default_mica) selects the UI window background kind. | `Lively.Models/SettingsModel.cs:132` `Lively.UI.Shared/ViewModels/MainViewModel.cs:241-242` `Lively.UI.Shared/ViewModels/Settings/AppThemeViewModel.cs:56` | lively-ui | Manual: each value. | todo |
| SET-77 | `ThemeBundleVersion` (default -1) is the highest bundled theme pack installed. | `Lively.Models/SettingsModel.cs:133` `Lively/AppInitializer.cs:106-112` | lively-core | Integration test: bundle extraction. | verified |
| SET-78 | `TaskbarCrashTimeOutDelay` (default 30) is the seconds between Explorer crashes that stops all wallpapers (hand edited). | `Lively.Models/SettingsModel.cs:137` `Lively/Core/WinDesktopCore.cs:1108` | lively-core | Unit test: fake clock. | verified |
| SET-79 | `ProcessMonitorGridTileCoverageThreshold` (default 0.05) is the uncovered fraction under which the grid algorithm calls a display covered (hand edited). | `Lively.Models/SettingsModel.cs:138` `Lively/Core/Suspend/Playback.cs:141` | lively-core | Unit test: threshold. | verified |
| SET-80 | `ProcessMonitorGridTileSize` (default 50) is the grid tile size in pixels (hand edited). | `Lively.Models/SettingsModel.cs:139` `Lively/Core/Suspend/Playback.cs:140` `Lively/Views/WindowCoverageDebugOverlay.xaml.cs:38` | lively-core | Unit test: tile size. | verified |
| SET-81 | `VideoTargetColorSpaceMode` (default target) sets mpv colour-space hinting. | `Lively.Models/SettingsModel.cs:140` `Lively/Factories/WallpaperPluginFactory.cs:103` | lively-core, lively-ui | Unit test: player arguments. | verified |
| SET-82 | `VisualizerAudioDeviceId` (default empty) is the audio device the visualiser listens to. | `Lively.Models/SettingsModel.cs:126` `Lively/Factories/WallpaperPluginFactory.cs:61` `Lively/Factories/WallpaperPluginFactory.cs:72` | lively-core, lively-sysinfo, lively-ui | Manual: second device. | todo |
| SET-83 | `DisplayAudioOutput` (default all) plays audio on all displays or one. | `Lively.Models/SettingsModel.cs:141` `Lively/Core/Suspend/Playback.cs:299` | lively-core, lively-ui | Unit test: volume plan. | verified |
| SET-84 | `SelectedAudioOutputDisplay` (default primary) is that one display. | `Lively.Models/SettingsModel.cs:142` `Lively/Core/Suspend/Playback.cs:303` | lively-core, lively-ui | Unit test: volume plan. | verified |
| SET-85 | `IsRestartAfterLockscreen` (default false) restarts wallpapers on unlock. | `Lively.Models/SettingsModel.cs:143` `Lively/Core/WinDesktopCore.cs:1131` | lively-core, lively-ui | Unit test: decision. | verified |
| SET-86 | `IsWorkerWParent` (default false) changes parenting on the raised desktop (hand edited). | `Lively.Models/SettingsModel.cs:144` `Lively/Core/WinDesktopCore.cs:105` | lively-core | Unit test: parenting choice. | verified |

## Core to player messages (IPC)

One JSON object per line. `Type` is numeric and written first; other fields are PascalCase.

| ID | Behaviour | Upstream source | Target crate | How to verify | Status |
|---|---|---|---|---|---|
| IPC-01 | Each message is one JSON line with numeric `Type` first and PascalCase fields. | `Lively.Models/Message/IpcMessage.cs` `Lively.Common/JsonConverters/IpcMessageConverter.cs:15-42` | lively-models | Unit test: golden JSON per message. | verified |
| IPC-02 | `MessageType` numbers are msg_hwnd 0, msg_console 1, msg_wploaded 2, msg_screenshot 3, cmd_reload 4, cmd_close 5, cmd_screenshot 6, cmd_suspend 7, cmd_resume 8, cmd_volume 9, lsp_perfcntr 10, lsp_nowplaying 11, lp_slider 12, lp_textbox 13, lp_dropdown 14, lp_fdropdown 15, lp_button 16, lp_cpicker 17, lp_chekbox 18, lp_dropdown_scaler 19. | `Lively.Models/Message/MessageType.cs` | lively-models | Unit test: enum values. | verified |
| IPC-03 | An unknown message type deserialises to nothing and is ignored. | `Lively.Common/JsonConverters/IpcMessageConverter.cs:18-40` | lively-models | Unit test: type 99. | verified |
| IPC-04 | `msg_hwnd` carries `Hwnd`, the player's window handle, which the core uses to attach it. | `Lively.Models/Message/LivelyMessageHwnd.cs` | lively-models, lively-core, lively-player-web, lively-player-media | Integration test: fake player handshake. | verified |
| IPC-05 | `msg_console` carries `Message` and `Category` (log, error, console). | `Lively.Models/Message/LivelyMessageConsole.cs` `Lively.Models/Message/ConsoleMessageType.cs` | lively-models | Unit test: golden JSON. | verified |
| IPC-06 | `msg_wploaded` carries `Success` once the content has loaded. | `Lively.Models/Message/LivelyMessageWallpaperLoaded.cs` | lively-models, lively-player-web, lively-player-media | Integration test: fake player. | verified |
| IPC-07 | `cmd_screenshot` carries `Format` (jpeg, png, webp, bmp), `FilePath` and `Delay`; the answer is `msg_screenshot` with `FileName` and `Success`. | `Lively.Models/Message/LivelyScreenshotCmd.cs` `Lively.Models/Message/LivelyMessageScreenshot.cs` `Lively.Models/Message/ScreenshotFormat.cs` | lively-models | Unit test: golden JSON. | verified |
| IPC-08 | `cmd_reload`, `cmd_close`, `cmd_suspend` and `cmd_resume` have no payload beyond the type. | `Lively.Models/Message/LivelyReloadCmd.cs` `Lively.Models/Message/LivelyCloseCmd.cs` `Lively.Models/Message/LivelySuspendCmd.cs` `Lively.Models/Message/LivelyResumeCmd.cs` | lively-models | Unit test: golden JSON. | verified |
| IPC-09 | `cmd_volume` carries `Volume` 0..100. | `Lively.Models/Message/LivelyVolumeCmd.cs` | lively-models | Unit test: golden JSON. | verified |
| IPC-10 | Property messages carry `Name` and: slider `Value` (number) and `Step`; textbox, colour picker and folder dropdown `Value` (string); dropdown and scaler dropdown `Value` (index); checkbox `Value` (bool); button `IsDefault`. | `Lively.Models/Message/LivelySlider.cs` `Lively.Models/Message/LivelyTextBox.cs` `Lively.Models/Message/LivelyColorPicker.cs` `Lively.Models/Message/LivelyFolderDropdown.cs` `Lively.Models/Message/LivelyDropdown.cs` `Lively.Models/Message/LivelyDropdownScaler.cs` `Lively.Models/Message/LivelyCheckbox.cs` `Lively.Models/Message/LivelyButton.cs` | lively-models | Unit test: golden JSON for each. | verified |
| IPC-11 | `lsp_perfcntr` carries hardware statistics with type number 10. | `Lively.Models/Message/LivelySystemInformation.cs` | lively-models, lively-core | Unit test: type number. | verified |
| IPC-12 | `lsp_nowplaying` carries the current track. | `Lively.Models/Message/LivelySystemNowPlaying.cs` | lively-models, lively-core | Unit test: golden JSON. | verified |

## Core to UI and command-line services (RPC)

Upstream gRPC over named pipe `Grpc_LIVELY:DESKTOPWALLPAPERSYSTEM{user name}`.

| ID | Behaviour | Upstream source | Target crate | How to verify | Status |
|---|---|---|---|---|---|
| RPC-01 | The RPC pipe name is derived from the single-instance name and the user name. | `Lively.Common/Constants.cs:73-75` | lively-ipc, lively-common | Unit test: name equality. | verified |
| RPC-02 | The pipe accepts only the current user. | `Lively/App.xaml.cs:272-284` | lively-ipc | Integration test: inspect the pipe security descriptor. | verified |
| RPC-03 | `CommandsService` offers ShowUI, CloseUI, RestartUI, RestartUIWithArgs, ShowDebugger, ShutDown, AutomationCommand and SaveRectUI. | `Lively.Grpc.Common/Proto/commands.proto:6-14` `Lively/RPC/CommandsServer.cs:33-112` | lively-ipc, lively-core | Integration test: call each method. | verified |
| RPC-04 | `ShowDebugger` opens the diagnostic window. | `Lively/RPC/CommandsServer.cs:57-64` | lively-core | Integration test: call and observe. | verified |
| RPC-05 | `Screensaver` takes state start, stop, preview (with `preview_hwnd`) or configure, and `fade_in` for start. | `Lively/RPC/CommandsServer.cs:66-88` | lively-core, lively-ipc | Integration test: each state. | verified |
| RPC-06 | `DisplayService` offers GetScreens, GetVirtualScreenBounds and a stream that fires on every display change. | `Lively.Grpc.Common/Proto/display.proto:6-8` `Lively/RPC/DisplayManagerServer.cs` | lively-ipc, lively-core | Integration test: fake display change reaches a subscriber. | verified |
| RPC-07 | `SettingsService` gets and sets settings and application rules with the upstream field and enum numbering. | `Lively.Grpc.Common/Proto/settings.proto` `Lively/RPC/UserSettingsServer.cs:51-226` | lively-ipc, lively-core | Integration test: C# generated client fixture or byte-level golden messages. | verified |
| RPC-08 | `SetSettings` applies side effects at once: startup registration, language, tray visibility, taskbar theme, app theme (restarting the UI) and screensaver idle timer. | `Lively/RPC/UserSettingsServer.cs:86-224` | lively-core | Integration test: change each field over RPC. | verified |
| RPC-09 | `SetSettings` replaces an unknown selected display with the primary, then saves. | `Lively/RPC/UserSettingsServer.cs:86-224` | lively-core | Integration test: send a bogus device id. | verified |
| RPC-10 | Settings that are not part of the RPC message (hand-edited fields) keep their values when the UI saves. | `Lively/RPC/UserSettingsServer.cs:86-224` | lively-core | Integration test: set `IsWorkerWParent` in the file, save from UI, re-read. | verified |
| RPC-11 | `GetCoreStats` returns the base directory, assembly version and whether the desktop layer initialised. | `Lively/RPC/WinDesktopCoreServer.cs:63-71` | lively-core, lively-ipc | Integration test: call. | verified |
| RPC-12 | `SetWallpaper` applies a library folder to a display id. | `Lively/RPC/WinDesktopCoreServer.cs:73-87` | lively-core, lively-ipc | Integration test: temp library. | verified |
| RPC-13 | `GetWallpapers` streams each running wallpaper with folder, display, thumbnail, preview, property copy path and category. | `Lively/RPC/WinDesktopCoreServer.cs:197-241` | lively-core, lively-ipc | Integration test: two fake wallpapers. | verified |
| RPC-14 | `PreviewWallpaper` opens a preview window of a library folder, centred on the UI when visible. | `Lively/RPC/WinDesktopCoreServer.cs:243-267` | lively-core | Manual: preview from the library. | todo |
| RPC-15 | `CloseAllWallpapers`, `CloseWallpaperMonitor`, `CloseWallpaperLibrary` and `CloseWallpaperCategory` close the matching wallpapers. | `Lively/RPC/WinDesktopCoreServer.cs:269-311` | lively-core, lively-ipc | Integration test: each call. | verified |
| RPC-16 | `SubscribeWallpaperChanged` streams an event after every change of running wallpapers. | `Lively/RPC/WinDesktopCoreServer.cs:313-342` | lively-core, lively-ipc | Integration test: subscriber count. | verified |
| RPC-17 | `SubscribeWallpaperError` streams errors with a category 0..9 (workerw, not found, plugin fail, plugin not found, codec, not allowed, screen not found, general, webview2 not found, file error) and message. | `Lively/RPC/WinDesktopCoreServer.cs:344-377` `Lively/RPC/WinDesktopCoreServer.cs:431-445` | lively-core, lively-ipc | Unit test: error to category. | verified |
| RPC-18 | `SendMessageWallpaper` forwards a serialised player message to a wallpaper on one display, or all its instances when the display id is empty. | `Lively/RPC/WinDesktopCoreServer.cs:379-398` | lively-core, lively-ipc | Integration test: fake players. | verified |
| RPC-19 | `TakeScreenshot` captures the wallpaper of the given display (per) or the first wallpaper (span, duplicate). | `Lively/RPC/WinDesktopCoreServer.cs:400-429` | lively-core, lively-ipc | Integration test: fake players. | verified |
| RPC-20 | `UpdateService` offers CheckUpdate, GetUpdateStatus, StartUpdate, SubscribeUpdateChecked, GetLatestRelease (stable or beta) and SwitchReleaseChannel. | `Lively.Grpc.Common/Proto/update.proto:7-12` `Lively/RPC/AppUpdateServer.cs` | lively-ipc, lively-core | Integration test: fake updater. | verified |
| RPC-21 | The UI learns of wallpaper, display and update changes through these streams without polling. | `Lively.Grpc.Client/WinDesktopCoreClient.cs:214-258` `Lively.Grpc.Client/DisplayManagerClient.cs:88-117` | lively-ui, lively-ipc | Integration test: change state in the core, observe in a client. | verified |
| RPC-22 | A core busy creating or editing a wallpaper tells the UI to show and then hide a busy overlay. | `Lively/Services/RunnerService.cs:141` `Lively/RPC/WinDesktopCoreServer.cs:89-195` | lively-core, lively-ui | Integration test: record the commands during an edit. | verified |

## UI process management (RUN)

| ID | Behaviour | Upstream source | Target crate | How to verify | Status |
|---|---|---|---|---|---|
| RUN-01 | The UI runs as at most one child process of the core, started on demand. | `Lively/Services/RunnerService.cs:148-196` | lively-core | Integration test: two show requests start one process. | verified |
| RUN-02 | Showing an already running UI brings its window forward through a command on its standard input. | `Lively/Services/RunnerService.cs:47-50` `Lively/Services/RunnerService.cs:150-161` | lively-core, lively-ui | Integration test: record stdin of a fake UI. | verified |
| RUN-03 | The UI window position and size are remembered across close and reopen within a run. | `Lively/Services/RunnerService.cs:114-131` `Lively/Services/RunnerService.cs:197-208` | lively-core, lively-ui | Manual: move, close, reopen. | verified |
| RUN-04 | A remembered position that is off every display is moved to the primary display. | `Lively/Services/RunnerService.cs:250-260` | lively-core, lively-ui | Unit test: rectangle test. | verified |
| RUN-05 | Closing the UI waits up to 3.5 seconds and then kills it. | `Lively/Services/RunnerService.cs:114-131` | lively-core | Integration test: fake UI that ignores close. | verified |
| RUN-06 | Failing to start the UI shows an error box with the exception. | `Lively/Services/RunnerService.cs:187-194` | lively-core | Manual: rename the UI exe. | todo |
| RUN-07 | Running the core elevated logs a warning that the UI may not work. | `Lively/Services/RunnerService.cs:29-33` | lively-core | Manual: run as administrator. | verified |

## JavaScript API for wallpaper authors (JS)

| ID | Behaviour | Upstream source | Target crate | How to verify | Status |
|---|---|---|---|---|---|
| JS-01 | `livelyPropertyListener(name, value)` is called for every saved property when a local page loads, and again on each later navigation. | `Lively.Player.WebView2/Form1.cs:318-325` `Lively.Player.WebView2/Form1.cs:615-628` `Lively.Common/Helpers/LivelyPropertyUtil.cs:17-42` | lively-player-web, lively-common | Integration test: page records the calls. | verified |
| JS-02 | `livelyPropertyListener` is called when the user changes a property, with a number for slider and dropdown, string for textbox and colour, bool for checkbox. | `Lively.Player.WebView2/Form1.cs:539` | lively-player-web | Integration test: send each property message. | verified |
| JS-03 | A folder dropdown passes `folder\file` relative to the wallpaper, or null when nothing is selected or the file is missing. | `Lively.Common/Helpers/LivelyPropertyUtil.cs:133-139` | lively-player-web, lively-common | Unit test: present, missing and unset. | verified |
| JS-04 | A button press calls the listener with the button name and `true`. | `Lively.Player.WebView2/Form1.cs:539` | lively-player-web | Integration test: send button message. | verified |
| JS-05 | "Restore defaults" sends every property again with its default value. | `Lively.Player.WebView2/Form1.cs:564` | lively-player-web | Integration test: change then restore. | verified |
| JS-06 | Buttons and labels are not sent during the initial property load. | `Lively.Common/Helpers/LivelyPropertyUtil.cs:23-27` | lively-common, lively-player-web | Unit test: filtered list. | verified |
| JS-07 | `livelySystemInformation(json)` receives a JSON string with NameCpu, NameGpu, NameNetCard, CurrentCpu, CurrentGpu3D, CurrentRamAvail, CurrentNetDown, CurrentNetUp and TotalRam. | `Lively.Player.WebView2/Form1.cs:366` `Lively.Models/Services/HardwareUsageEventArgs.cs` | lively-player-web, lively-sysinfo, lively-models | Integration test: page asserts keys and types. | verified |
| JS-08 | `livelyCurrentTrack(json)` receives AlbumArtist, AlbumTitle, AlbumTrackCount, Artist, Genres, PlaybackType, Subtitle, Thumbnail (base64), Title and TrackNumber, or `null` when no session exists. | `Lively.Player.WebView2/Form1.cs:340` `Lively.Models/Services/NowPlayingEventArgs.cs` | lively-player-web, lively-sysinfo, lively-models | Integration test: fake now-playing source. | verified |
| JS-09 | `livelyAudioListener(array)` receives 128 spectrum magnitudes continuously while audio data arrives. | `Lively.Player.WebView2/Form1.cs:386` `Lively.Common.Services/NAudioVisualizerService.cs:66-95` | lively-player-web, lively-sysinfo | Integration test: array length and rate with a test tone. | verified |
| JS-10 | `livelyWallpaperPlaybackChanged(json)` receives `{"IsPaused":true\|false}` on pause and resume when the wallpaper opted in. | `Lively.Player.WebView2/Form1.cs:582-615` | lively-player-web | Integration test: pause and resume. | verified |
| JS-11 | No system information, track or audio callbacks are delivered while paused. | `Lively.Player.WebView2/Form1.cs:333` `Lively.Player.WebView2/Form1.cs:360` `Lively.Player.WebView2/Form1.cs:380` | lively-player-web, lively-sysinfo | Integration test: pause and count calls. | verified |
| JS-12 | On resume the current track is sent again. | `Lively.Player.WebView2/Form1.cs:597-615` | lively-player-web | Integration test: resume with a session. | verified |
| JS-13 | Callbacks start only after the first successful navigation, and a page that does not define one causes no error. | `Lively.Player.WebView2/Form1.cs:327-398` `Lively.Player.WebView2/Extensions/WebView2/CoreWebView2Extensions.cs:36` | lively-player-web | Integration test: page with no listeners. | verified |

## Hardware statistics (HW)

| ID | Behaviour | Upstream source | Target crate | How to verify | Status |
|---|---|---|---|---|---|
| HW-01 | CPU is total processor time percent, sampled about once a second. | `Lively.Common.Services/HardwareUsageService.cs:57-58` `Lively.Common.Services/HardwareUsageService.cs:79-111` | lively-sysinfo | Integration test: values between 0 and 100. | verified |
| HW-02 | GPU is the sum of "Utilization Percentage" over every `engtype_3D` GPU engine instance. | `Lively.Common.Services/HardwareUsageService.cs:159-203` | lively-sysinfo | Integration test: compare with the PDH wildcard query. | verified |
| HW-03 | Available RAM is in MB and total RAM is physically installed MB. | `Lively.Common.Services/HardwareUsageService.cs:60-61` `Lively.Common/Helpers/Hardware/SystemInfo.cs:126-129` | lively-sysinfo | Integration test: compare with GlobalMemoryStatusEx. | verified |
| HW-04 | Network rates are bytes per second of the first network interface instance, named in `NameNetCard`. | `Lively.Common.Services/HardwareUsageService.cs:53` `Lively.Common.Services/HardwareUsageService.cs:63-70` | lively-sysinfo | Integration test: download while sampling. | verified |
| HW-05 | CPU and GPU names are the first processor and video controller reported by Windows. | `Lively.Common.Services/HardwareUsageService.cs:51-52` `Lively.Common/Helpers/Hardware/SystemInfo.cs:33-79` | lively-sysinfo | Manual: compare with Device Manager. | verified |

## Audio spectrum (AV)

| ID | Behaviour | Upstream source | Target crate | How to verify | Status |
|---|---|---|---|---|---|
| AV-01 | The spectrum comes from WASAPI loopback of the chosen or default output device. | `Lively.Common.Services/NAudioVisualizerService.cs:36-64` | lively-sysinfo | Integration test: play a tone. | verified |
| AV-02 | Each block is Fourier transformed, the first 128 bins smoothed over 2 frames in time and neighbouring bins in frequency, with upstream's scaling. | `Lively.Common.Services/NAudioVisualizerService.cs:66-116` | lively-sysinfo | Unit test: fixed input buffer gives upstream's output within tolerance. | verified |
| AV-03 | A change of the default output device restarts capture. | `Lively.Common.Services/NAudioVisualizerService.cs:118-134` | lively-sysinfo | Manual: switch output device. | todo |
| AV-04 | A device id that no longer exists falls back to the default device. | `Lively.Common.Services/NAudioVisualizerService.cs:54-57` `Lively.Common.Services/NAudioVisualizerService.cs:165-175` | lively-sysinfo | Unit test: bogus id. | verified |

## Now playing (NP)

| ID | Behaviour | Upstream source | Target crate | How to verify | Status |
|---|---|---|---|---|---|
| NP-01 | The track of the current system media session is reported, and updates when title, artist or artwork change. | `Lively.Common.Services/NpsmNowPlayingService.cs:38-105` | lively-sysinfo | Manual: skip tracks in a player. | todo |
| NP-02 | Tracks without a title are ignored. | `Lively.Common.Services/NpsmNowPlayingService.cs:76-78` | lively-sysinfo | Unit test: filter. | verified |
| NP-03 | When the last session ends a null track is reported. | `Lively.Common.Services/NpsmNowPlayingService.cs:118-124` | lively-sysinfo | Manual: close the media player. | todo |
| NP-04 | On Windows 10, artwork with transparent borders is cropped to the 233x233 picture area. | `Lively.Common.Services/NpsmNowPlayingService.cs:128-159` | lively-sysinfo | Unit test: fixture image with alpha corner. | verified |

## Updater (UPD)

| ID | Behaviour | Upstream source | Target crate | How to verify | Status |
|---|---|---|---|---|---|
| UPD-01 | Update checks are disabled in packaged and debug builds. | `Lively.Common.Services/GithubUpdaterService.cs:65-69` | lively-core | Unit test: status stays notchecked. | verified |
| UPD-02 | After start the check repeats every 12 hours, or 30 minutes after an error, evaluated by a 5 minute timer against the clock. | `Lively.Common.Services/GithubUpdaterService.cs:14-15` `Lively.Common.Services/GithubUpdaterService.cs:57-63` | lively-core | Unit test: fake clock including sleep. | verified |
| UPD-03 | The latest release is read from GitHub `rocksdanister/lively`, or `lively-beta` for test builds. | `Lively.Common.Services/GithubUpdaterService.cs:111-116` | lively-core, lively-common | Unit test: fake release JSON. | verified |
| UPD-04 | The tag name with letters removed is compared with the running version: newer is available, older is "invalid" (beta), equal is up to date. | `Lively.Common/Helpers/GithubUtil.cs:30-39` `Lively.Common.Services/GithubUpdaterService.cs:74-89` | lively-core, lively-common | Unit test: three tags. | verified |
| UPD-05 | The installer asset is `lively_setup_<arch>_full*`, and x64 falls back to the x86-named asset. | `Lively.Common.Services/GithubUpdaterService.cs:118-128` | lively-core | Unit test: asset lists. | verified |
| UPD-06 | `StartUpdate` runs the already downloaded installer from the temp directory with `/SILENT /CLOSEAPPLICATIONS /RESTARTAPPLICATIONS` and quits, only when an update is available. | `Lively/RPC/AppUpdateServer.cs:55-88` | lively-core | Integration test: fake installer exe records its arguments. | verified |
| UPD-07 | A failure to start the installer shows an "update failed" message box. | `Lively/RPC/AppUpdateServer.cs:74-80` | lively-core | Integration test: missing file. | verified |
| UPD-08 | Switching release channel downloads the other channel's installer and runs it silently; it is rejected in packaged builds and ignored when already on that channel. | `Lively/RPC/AppUpdateServer.cs:90-118` | lively-core | Unit test: decision; I: fake downloader. | verified |
| UPD-09 | A cancelled or failed download leaves no partial file. | `Lively.Common.Services/HttpDownloadService.cs:35-53` | lively-common | Integration test: abort mid download. | verified |

## Property controls (LivelyProperties.json) (PROP)

A JSON object of `name -> control`. These rows cover parsing, the customise panel and saving. Delivery to players is in the JS, MPV, VLC and IPC areas.

| ID | Behaviour | Upstream source | Target crate | How to verify | Status |
|---|---|---|---|---|---|
| PROP-01 | `LivelyProperties.json` is read as an object whose key is the control name; `type` selects the control, compared without case. | `Lively.Common/JsonConverters/LivelyControlModelConverter.cs:18-40` `Lively.Common/Helpers/LivelyPropertyUtil.cs:61-65` | lively-models | Unit test: fixture with every type, one written `FolderDropdown`. | verified |
| PROP-02 | Every control has `text`, `type` and `help`; the panel shows `help` as a tooltip. | `Lively.Models/LivelyControls/ControlModel.cs` `Lively.UI.WinUI/Views/LivelyProperty/LivelyPropertiesView.xaml:22-129` | lively-models, lively-ui | Manual: hover each control. | todo |
| PROP-03 | `slider` has `min`, `max`, `value` and `step` (1 when missing); `tick` is read by nothing. | `Lively.Models/LivelyControls/SliderModel.cs` | lively-models | Unit test: slider without step. | verified |
| PROP-04 | `dropdown` has `items` and a zero-based integer `value`. | `Lively.Models/LivelyControls/DropdownModel.cs` | lively-models | Unit test: parse. | verified |
| PROP-05 | `scalerDropdown` has the same shape as `dropdown` but is sent as a scaler message. | `Lively.Models/LivelyControls/ScalerDropdownModel.cs` `Lively.UI.Shared/ViewModels/CustomiseWallpaperViewModel.cs:159-199` | lively-models, lively-ui, lively-ipc | Integration test: change it and record `lp_dropdown_scaler`. | verified |
| PROP-06 | `checkbox` has a boolean `value` and shows `text` beside the box. | `Lively.Models/LivelyControls/CheckboxModel.cs` `Lively.UI.WinUI/Views/LivelyProperty/LivelyPropertiesView.xaml:94-102` | lively-models, lively-ui | Manual: toggle it. | verified |
| PROP-07 | `color` has a `#RRGGBB` string `value` (`#AARRGGBB` is also read, alpha ignored); a value that does not parse shows as pink `#FFC0CB`. | `Lively.Models/LivelyControls/ColorPickerModel.cs` `Lively.UI.WinUI/Helpers/Converters/HexStringToColorConverter.cs` `Lively.UI.WinUI/Extensions/ColorExtensions.cs` | lively-models, lively-ui | Unit test: parse good and bad values. | verified |
| PROP-08 | `textbox` has a string `value` in a wrapping text box. | `Lively.Models/LivelyControls/TextboxModel.cs` `Lively.UI.WinUI/Views/LivelyProperty/LivelyPropertiesView.xaml:48-63` | lively-models, lively-ui | Manual: long text wraps and scrolls. | todo |
| PROP-09 | `button` shows `text` as a heading and `value` as the button caption. | `Lively.Models/LivelyControls/ButtonModel.cs` `Lively.UI.WinUI/Views/LivelyProperty/LivelyPropertiesView.xaml:104-116` | lively-models, lively-ui | Manual: check both strings. | verified |
| PROP-10 | `label` shows `value` as a heading and sends nothing. | `Lively.Models/LivelyControls/LabelModel.cs` `Lively.UI.WinUI/Views/LivelyProperty/LivelyPropertiesView.xaml:22-32` | lively-models, lively-ui | Manual: check display. | verified |
| PROP-11 | `folderDropdown` has `folder`, `filter` and a file-name `value`. | `Lively.Models/LivelyControls/FolderDropdownModel.cs` | lively-models | Unit test: parse. | verified |
| PROP-12 | An unsupported control type fails the whole file and the panel shows the error text with a link to the common-problems wiki page. | `Lively.Common/JsonConverters/LivelyControlModelConverter.cs:34` `Lively.UI.Shared/ViewModels/CustomiseWallpaperViewModel.cs:66-70` `Lively.UI.WinUI/Views/LivelyProperty/LivelyPropertiesView.xaml:157-172` | lively-models, lively-ui | Manual: open a file with type `foo`. | todo |
| PROP-13 | A file with no controls shows "No control(s) defined." with a link to the interaction guide. | `Lively.UI.Shared/ViewModels/CustomiseWallpaperViewModel.cs:61-62` `Lively.UI.WinUI/Views/LivelyProperty/LivelyPropertiesView.xaml:173-187` | lively-ui | Manual: open `{}`. | todo |
| PROP-14 | `LivelyProperties.loc.json` (`Languages -> code -> control -> text, value, help, items`) is looked up by the UI language (system language when unset), exact code first, then base language. | `Lively.Common/Helpers/LivelyPropertyUtil.cs:67-90` `Lively.Models/LivelyControls/LocalizationFile.cs` `Lively.Models/LivelyControls/LocalizationLanguage.cs` `Lively.Models/LivelyControls/LocalizedStrings.cs` | lively-models, lively-ui | Unit test: `zh-CN` exact, `zh` fallback, none. | verified |
| PROP-15 | Localisation replaces `text` and `help` only with non-blank strings. | `Lively.Common/Helpers/LivelyPropertyUtil.cs:128-129` | lively-models | Unit test: blank entry keeps the original. | verified |
| PROP-16 | Localisation replaces dropdown items position by position up to the shorter list, and label and button captions when non-blank. | `Lively.Common/Helpers/LivelyPropertyUtil.cs:92-127` | lively-models | Unit test: short item list. | verified |
| PROP-17 | A missing or unreadable localisation file is ignored. | `Lively.Common/Helpers/LivelyPropertyUtil.cs:69-84` | lively-models | Unit test: corrupt loc file. | verified |
| PROP-18 | The customise panel edits the running wallpaper's property copy, even when it runs on a display other than the selected one. | `Lively.UI.Shared/ViewModels/CustomiseWallpaperViewModel.cs:259-321` | lively-ui, lively-core | Manual: run on display 2, select display 1, customise. | verified |
| PROP-19 | For a wallpaper that is not running, the panel creates and edits the copy of the selected display (or `span`/`duplicate`). | `Lively.UI.Shared/ViewModels/CustomiseWallpaperViewModel.cs:267-291` | lively-ui, lively-core | Integration test: temp WallpaperDir, compare the path created. | verified |
| PROP-20 | A change goes to the wallpaper on that display in per-display mode, and to every instance of the wallpaper in span and duplicate. | `Lively.UI.Shared/ViewModels/CustomiseWallpaperViewModel.cs:237-250` | lively-ui, lively-core | Integration test: two fake players. | verified |
| PROP-21 | A change is sent live while the user drags a slider. | `Lively.UI.WinUI/Behaviors/SliderValueChangedBehavior.cs` `Lively.UI.Shared/ViewModels/CustomiseWallpaperViewModel.cs:98-111` | lively-ui | Manual: drag and watch the wallpaper. | todo |
| PROP-22 | A textbox change is sent on every edit, not only on Enter. | `Lively.UI.WinUI/Behaviors/TextBoxTextChangedBehavior.cs` `Lively.UI.WinUI/Views/LivelyProperty/LivelyPropertiesView.xaml:54-61` | lively-ui | Manual: type and watch. | verified |
| PROP-23 | Setting a control to its current value sends nothing. | `Lively.UI.Shared/ViewModels/CustomiseWallpaperViewModel.cs:106-107` | lively-ui | Unit test: view model. | verified |
| PROP-24 | Checkbox, dropdown and colour changes are sent when made. | `Lively.UI.WinUI/Behaviors/CheckBoxCheckedChangedBehavior.cs` `Lively.UI.WinUI/Behaviors/ComboBoxSelectionChangedBehavior.cs` `Lively.UI.WinUI/UserControls/ColorPickerButton.xaml.cs:23-31` | lively-ui | Manual: change each. | verified |
| PROP-25 | Pressing a button sends its name; the wallpaper decides what it does. | `Lively.UI.Shared/ViewModels/CustomiseWallpaperViewModel.cs:88-96` | lively-ui, lively-ipc | Integration test: record `lp_button`. | verified |
| PROP-26 | Changed values are written to the property copy, indented, when the panel closes. | `Lively.UI.Shared/ViewModels/CustomiseWallpaperViewModel.cs:216-235` `Lively.UI.WinUI/Services/DialogService.cs:157-160` | lively-ui | Integration test: change, close, reread the file. | verified |
| PROP-27 | Restore default copies the wallpaper's original file over the copy, sends button `lively_default_settings_reload` with `IsDefault`, and reloads the panel. | `Lively.UI.Shared/ViewModels/CustomiseWallpaperViewModel.cs:201-214` | lively-ui, lively-ipc | Integration test: change, restore, compare the file and messages. | verified |
| PROP-28 | The colour control offers a picker without alpha (spectrum, sliders, channel and hex inputs). | `Lively.UI.WinUI/UserControls/ColorPickerButton.xaml:19-43` | lively-ui | Manual: open it. | todo |
| PROP-29 | The eye-dropper follows the cursor showing the colour under it as `rgb(r, g, b)`; left click picks it and any other captured button or key cancels, without the click reaching the window below. | `Lively.UI.WinUI/Views/LivelyProperty/EyeDropper.xaml.cs:36-70` `Lively.UI.WinUI/UserControls/ColorPickerButton.xaml.cs:62-78` | lively-ui | Manual: pick from another app. | todo |
| PROP-30 | The folder dropdown creates the folder if missing and lists its top-level files matching `filter` (patterns joined by `\|`). | `Lively.UI.WinUI/UserControls/FolderDropdown.xaml.cs:147-169` | lively-ui | Unit test: temp folder with mixed files. | verified |
| PROP-31 | Folder dropdown entries show the file name and a thumbnail: the image itself for pictures and GIFs, otherwise a shell thumbnail cached under `temp\folderDropdown\<wallpaper folder>`. | `Lively.UI.WinUI/UserControls/FolderDropdown.xaml.cs:282-308` | lively-ui | Manual: folder with a video and a PNG. | todo |
| PROP-32 | A saved folder dropdown file that no longer exists makes the first file in the folder the selection. | `Lively.UI.WinUI/UserControls/FolderDropdown.xaml.cs:170-174` | lively-ui | Unit test: missing value. | verified |
| PROP-33 | Add copies the chosen files into the folder, naming clashes `name (n).ext`. | `Lively.UI.WinUI/UserControls/FolderDropdown.xaml.cs:211-240` `Lively.Common/Helpers/Files/FileUtil.cs:57-99` | lively-ui | Integration test: add the same file twice. | verified |
| PROP-34 | Adding one file selects it; adding several selects the last one only when nothing was selected. | `Lively.UI.WinUI/UserControls/FolderDropdown.xaml.cs:242-248` | lively-ui | Unit test: view model. | verified |
| PROP-35 | Deleting an entry deletes the file from disk and its cached thumbnail, first selecting the next (or previous) file if it was selected. | `Lively.UI.WinUI/UserControls/FolderDropdown.xaml.cs:178-208` `Lively.UI.WinUI/UserControls/FolderDropdown.xaml.cs:310-319` | lively-ui | Unit test: delete middle and last entries. | verified |
| PROP-36 | Video, GIF and picture wallpapers share default controls: saturation, hue, brightness, contrast, gamma (-100 to 100, default 0), speed (0.25 to 5, step 0.01, default 1), scaler (None, Fill, Uniform, Uniform Fill; default 3) and mute (default off). | `Lively/Assets/Plugins/Mpv/LivelyProperties.json` `Lively/Assets/Plugins/Mpv/LivelyProperties.loc.json` `Lively.Common/Factories/WallpaperLibraryFactory.cs:76-83` | lively-core, lively-models | Unit test: shipped JSON parses to these eight controls. | verified |
| PROP-37 | `--trayWidget` opens only the customise window for the primary display's customisable wallpaper (else the first), at the bottom right of the primary work area, 375 DIP wide and three quarters of its height, and the UI process exits when it closes. | `Lively.UI.WinUI/App.xaml.cs:88-114` `Lively.UI.WinUI/Views/LivelyProperty/LivelyPropertiesTray.xaml.cs:19-40` `Lively.UI.WinUI/Views/LivelyProperty/LivelyPropertiesTray.xaml` `Lively.UI.WinUI/StartArgs.cs:7-10` | lively-ui | Manual: tray customise on a scaled display. | todo |

## Library: scan, import, export, edit, delete, preview capture (LIB)

A library item is a folder with `LivelyInfo.json`.

| ID | Behaviour | Upstream source | Target crate | How to verify | Status |
|---|---|---|---|---|---|
| LIB-01 | The library is every top-level folder of `<WallpaperDir>\wallpapers` and `<WallpaperDir>\SaveData\wptmp` that has a readable `LivelyInfo.json`; a bad folder is logged and skipped. | `Lively.UI.Shared/ViewModels/LibraryViewModel.cs:75-89` `Lively.UI.Shared/ViewModels/LibraryViewModel.cs:748-784` | lively-models, lively-ui | Integration test: temp tree with one good and one corrupt item. | verified |
| LIB-02 | A folder without `LivelyInfo.json`, or whose file is empty, is reported as "not found" or "corrupted metadata". | `Lively.Common/Factories/WallpaperLibraryFactory.cs:16-22` | lively-models | Unit test: both cases. | verified |
| LIB-03 | With `IsAbsolutePath`, `FileName` is used as the full path, thumbnail and preview are taken by file name from the item folder, and properties are looked for beside the wallpaper file. | `Lively.Common/Factories/WallpaperLibraryFactory.cs:38-56` | lively-models | Unit test: absolute-path fixture. | verified |
| LIB-04 | Relative items resolve the file, thumbnail, preview and properties inside the item folder. Online items retain the URL in `FileName`. A web URL has no local properties. A video stream uses the default media properties. | `Lively.Common/Factories/WallpaperLibraryFactory.cs:57-85` | lively-common, lively-models | Unit test: relative, URL and video stream fixtures. | verified |
| LIB-05 | A missing thumbnail or preview file counts as none; the tile shows the preview, else the thumbnail. | `Lively.Common/Factories/WallpaperLibraryFactory.cs:71-75` | lively-models | Unit test: each combination. | verified |
| LIB-06 | An item with a non-empty `Id` is marked as a gallery subscription (cloud badge on its tile). | `Lively.Common/Factories/WallpaperLibraryFactory.cs:33` `Lively.UI.WinUI/Views/Pages/LibraryView.xaml:233-241` | lively-models, lively-ui | Unit test: flag. | verified |
| LIB-07 | `LivelyInfo.loc.json` localises the displayed title, description and author (exact culture, then base language) without changing the stored file, and again when the UI language changes. | `Lively.Common/Helpers/LivelyInfoUtil.cs:10-39` `Lively.UI.Shared/ViewModels/LibraryViewModel.cs:789-804` | lively-models, lively-ui | Unit test: localised fixture. | verified |
| LIB-08 | The library is sorted by title. | `Lively.UI.Shared/ViewModels/LibraryViewModel.cs:81-82` | lively-ui | Unit test: order. | verified |
| LIB-09 | Search filters by case-insensitive substring of title, description or any tag, as you type. | `Lively.UI.WinUI/Views/MainWindow.xaml.cs:241-283` | lively-ui | Unit test: filter function. | verified |
| LIB-10 | Supported files are video (wmv avi flv m4v mkv mov mp4 mp4v mpeg4 mpg webm ogm ogv ogx), picture (jpg jpeg png bmp tif tiff webp jfif), gif, html and exe, matched by extension without case. | `Lively.Common/FileTypes.cs:12-41` | lively-models | Unit test: table test. | verified |
| LIB-11 | `.html` is imported as web and `.exe` as application, the first type listed for the extension. | `Lively.Common/FileTypes.cs:20-25` `Lively.Common/FileTypes.cs:37-40` | lively-models | Unit test: both. | verified |
| LIB-12 | The import dialog accepts a drop (web link, one file or several), a file picker with multi-select and per-type filters, a URL box, and "create". | `Lively.UI.WinUI/Views/Pages/AddWallpaperView.xaml.cs:30-67` `Lively.UI.WinUI/Views/Pages/AddWallpaperView.xaml:79-129` `Lively.UI.Shared/ViewModels/AddWallpaperViewModel.cs:56-89` `Lively.UI.WinUI/Services/FileService.cs:59-65` | lively-ui | Manual: use each route. | todo |
| LIB-13 | The URL box is prefilled with `SavedURL`, adds `https://` when missing and saves what was entered. | `Lively.UI.Shared/ViewModels/AddWallpaperViewModel.cs:33` `Lively.UI.Shared/ViewModels/AddWallpaperViewModel.cs:56-66` `Lively.Common/Helpers/LinkUtil.cs:36-58` | lively-ui, lively-models | Unit test: URL without scheme. | verified |
| LIB-14 | Running the UI as administrator shows a warning that drag and drop is unavailable and uses the classic Win32 file dialogs. | `Lively.UI.WinUI/Views/Pages/AddWallpaperView.xaml:70-75` `Lively.UI.WinUI/Services/FileService.cs:33-51` `Lively.UI.WinUI/Services/FileService.cs:67-87` `Lively.Common/Helpers/Files/FileDialogNative.cs` | lively-ui | Manual: run elevated. | todo |
| LIB-15 | A file or link can be dropped on the library page; a link is added and applied, one file is added and applied, several are bulk imported, and errors show a dialog. | `Lively.UI.WinUI/Views/Pages/LibraryView.xaml.cs:149-219` | lively-ui | Manual: drop each. | todo |
| LIB-16 | A dropped file without an extension is ignored. | `Lively.UI.WinUI/Views/Pages/LibraryView.xaml.cs:175-184` | lively-ui | Unit test: handler. | verified |
| LIB-17 | Importing one picture first asks how to use it: open as it is, or make a depth wallpaper. | `Lively.UI.WinUI/Services/DialogService.cs:237-248` `Lively.UI.Shared/ViewModels/MainViewModel.cs:342-366` `Lively.UI.Shared/ViewModels/AddWallpaperCreateViewModel.cs:27-42` | lively-ui | Manual: import a PNG. | todo |
| LIB-18 | A `.zip` with `LivelyInfo.json` at its root is extracted into a new randomly named folder under `wallpapers`, added but not applied; a failed extraction removes the folder. | `Lively.UI.Shared/ViewModels/LibraryViewModel.cs:558-582` `Lively.Common/FileTypes.cs:46-61` `Lively.Common/Helpers/Archive/ZipExtract.cs:22-74` | lively-common, lively-ui | Integration test: import good and truncated archives. | verified |
| LIB-19 | A `.zip` without `LivelyInfo.json` is refused with "not a Lively zip". | `Lively.UI.Shared/ViewModels/LibraryViewModel.cs:584-587` | lively-ui | Integration test: plain zip. | verified |
| LIB-20 | Importing a zip over 10 MiB shows a progress bar with the file name. | `Lively.UI.Shared/ViewModels/MainViewModel.cs:369-394` | lively-ui | Manual: large package. | todo |
| LIB-21 | An unsupported extension is refused with a message naming it. | `Lively.UI.Shared/ViewModels/LibraryViewModel.cs:622` | lively-ui | Unit test: `.txt`. | verified |
| LIB-22 | An animated `.webp` is converted to `.webm` after confirmation; a still `.webp` is imported as a picture. | `Lively.UI.WinUI/Services/MediaFormatConverter.cs:13-68` `Lively.UI.Shared/ViewModels/LibraryViewModel.cs:591-604` | lively-ui, lively-common | Integration test: animated and still samples. | verified |
| LIB-23 | Importing an `.exe` asks for optional command-line arguments, stored in `Arguments`. | `Lively.UI.Shared/ViewModels/LibraryViewModel.cs:606-608` `Lively.UI.WinUI/Services/DialogService.cs:110-128` | lively-ui | Manual: import an exe with arguments. | todo |
| LIB-24 | Importing an html or exe project whose folder holds more than one entry shows its tree (two levels) and asks for confirmation, because the whole folder will be copied. | `Lively.UI.Shared/ViewModels/LibraryViewModel.cs:610-612` `Lively.UI.WinUI/Services/DialogService.cs:474-487` `Lively.UI.WinUI/UserControls/FolderView.xaml.cs:45-89` | lively-ui | Manual: import from a folder with many files. | todo |
| LIB-25 | A project folder that already contains `LivelyInfo.json` is refused with an "already packaged" message. | `Lively.Common/Factories/WallpaperLibraryFactory.cs:117-125` | lively-core | Unit test: temp project. | verified |
| LIB-26 | A single import or link builds a package in `SaveData\wptmp`, titled with the file name or last URL segment, with an absolute `FileName` and, for URLs, `Contact` set to the URL. | `Lively.Common/Factories/WallpaperLibraryFactory.cs:127-142` `Lively/RPC/WinDesktopCoreServer.cs:89-99` `Lively.Common/Helpers/LinkUtil.cs:74-98` | lively-core | Integration test: create from file and URL; inspect JSON. | verified |
| LIB-27 | After creation the wallpaper opens in a preview window where title, description, author and website can be edited before adding. | `Lively/RPC/WinDesktopCoreServer.cs:100-108` `Lively/Services/WindowService.cs` `Lively/Views/LibraryPreview.xaml` `Lively/Views/LibraryPreview.xaml.cs:20-55` `Lively/ViewModels/LibraryPreviewViewModel.cs:117-123` | lively-core, lively-ui | Manual: import a video. | todo |
| LIB-28 | Cancelling or failing the preview deletes the new item folder and its property copies. | `Lively/RPC/WinDesktopCoreServer.cs:119-144` | lively-core | Integration test: cancel and check the directories. | verified |
| LIB-29 | While the preview dialog runs the tray and UI show as busy. | `Lively/RPC/WinDesktopCoreServer.cs:97` `Lively/RPC/WinDesktopCoreServer.cs:121` | lively-core, lively-ui | Manual: observe during import. | todo |
| LIB-30 | After adding, a single import or link is applied to the selected display. | `Lively.UI.Shared/ViewModels/LibraryViewModel.cs:614-620` `Lively.UI.Shared/ViewModels/LibraryViewModel.cs:676-685` | lively-ui | Manual: import and watch. | todo |
| LIB-31 | A link becomes a `videostream` item when `AutoDetectOnlineStreams` is on and it is a YouTube video or `bilibili.com/video/` URL, else a `url` item. | `Lively.UI.Shared/ViewModels/LibraryViewModel.cs:676-679` `Lively.Common/Helpers/WebContentUtil.cs:11-52` | lively-ui, lively-models | Unit test: URL table with the setting on and off. | verified |
| LIB-32 | Bulk import keeps only zips and media files, converts where needed, adds media without a preview dialog (copying the file into the item with a shell thumbnail) and applies nothing. | `Lively.UI.Shared/ViewModels/LibraryViewModel.cs:628-664` `Lively.Common/Factories/WallpaperLibraryFactory.cs:145-176` | lively-ui, lively-common | Integration test: mixed folder. | verified |
| LIB-33 | Bulk import shows percentage progress and can be cancelled between files; a failing file does not stop the rest. | `Lively.UI.Shared/ViewModels/MainViewModel.cs:397-439` `Lively.UI.Shared/ViewModels/LibraryViewModel.cs:634-671` | lively-ui | Integration test: include a broken file and cancel half way. | verified |
| LIB-34 | Media thumbnails for bulk import are JPEG shell thumbnails fitted within 512×512 pixels, preserving the aspect ratio. | `Lively.Common/Factories/WallpaperLibraryFactory.cs:165-168` `Lively.Common/Helpers/Shell/ThumbnailUtil.cs` | lively-common | Integration test: check the file. | verified |
| LIB-35 | Confirming the preview deletes the old thumbnail and preview, writes title, author, description and website, and saves a randomly named JPEG thumbnail of the preview area. | `Lively/ViewModels/LibraryPreviewViewModel.cs:63-91` `Lively/ViewModels/LibraryPreviewViewModel.cs:136-141` `Lively/ViewModels/LibraryPreviewViewModel.cs:160-188` `Lively/Helpers/CaptureScreen.cs:25-35` | lively-core, lively-common | Integration test: fixed window, check files. | verified |
| LIB-36 | With `GifCapture` on and a non-picture wallpaper, it also records 60 frames about 33 ms apart into a 256-colour optimised GIF preview. | `Lively/ViewModels/LibraryPreviewViewModel.cs:25-27` `Lively/ViewModels/LibraryPreviewViewModel.cs:143-157` `Lively/Helpers/CaptureScreen.cs:104-151` | lively-core, lively-common | Integration test: capture, count frames. | verified |
| LIB-37 | Confirming copies the content into the item and makes paths relative: media copies the file, html and exe projects copy their whole folder, URL and stream items copy nothing. | `Lively.Common/Factories/WallpaperLibraryFactory.cs:178-227` `Lively/ViewModels/LibraryPreviewViewModel.cs:97-100` | lively-core, lively-common | Integration test: one item of each kind. | verified |
| LIB-38 | During capture the dialog shows progress and cannot be moved, resized, cancelled or closed. | `Lively/Views/LibraryPreview.xaml.cs:57-63` `Lively/Views/LibraryPreview.xaml.cs:88-99` `Lively/ViewModels/LibraryPreviewViewModel.cs:115` | lively-ui | Manual: try while capturing. | todo |
| LIB-39 | Esc cancels the preview dialog. | `Lively/Views/LibraryPreview.xaml.cs:71-78` | lively-ui | Manual: press Esc. | todo |
| LIB-40 | Edit closes the running instance, reopens the item in the preview dialog (after the folder confirmation for an external project) and refreshes its tile on success. | `Lively.UI.WinUI/Views/Pages/LibraryView.xaml.cs:83-95` `Lively/RPC/WinDesktopCoreServer.cs:155-195` | lively-core, lively-ui | Integration test: edit a title. | verified |
| LIB-41 | The tile context menu (right click or the more button) offers about, set as wallpaper, preview, customise, show on disk, share, delete and edit; customise is disabled without properties and a downloading tile has no menu. | `Lively.UI.WinUI/Views/Pages/LibraryView.xaml:54-130` `Lively.UI.WinUI/Views/Pages/LibraryView.xaml.cs:106-144` | lively-ui | Manual: check each state. | todo |
| LIB-42 | Clicking a tile applies it to the primary display, or asks for the display when there are several in per-display mode. | `Lively.UI.Shared/ViewModels/LibraryViewModel.cs:147-163` `Lively.UI.WinUI/Services/DialogService.cs:39-54` | lively-ui | Manual: two displays. | todo |
| LIB-43 | With `RememberSelectedScreen`, selecting a tile applies it to the remembered display without asking and the grid marks what runs there. | `Lively.UI.Shared/ViewModels/LibraryViewModel.cs:105-142` `Lively.UI.Shared/ViewModels/LibraryViewModel.cs:227-237` | lively-ui | Manual: enable and click. | todo |
| LIB-44 | Set as wallpaper applies to the remembered display, else follows the same rule as a click. | `Lively.UI.WinUI/Views/Pages/LibraryView.xaml.cs:61-72` | lively-ui | Manual: context menu. | todo |
| LIB-45 | Preview from the menu opens the wallpaper in a separate window. | `Lively.UI.WinUI/Views/Pages/LibraryView.xaml.cs:55-57` | lively-ui, lively-core | Manual: preview a web wallpaper. | todo |
| LIB-46 | Show on disk opens Explorer at the wallpaper file, or at the item folder for URL and stream items. | `Lively.UI.Shared/ViewModels/LibraryViewModel.cs:417-423` `Lively.UI.WinUI/Services/FileService.cs:100-116` `Lively.Common/Helpers/Files/FileUtil.cs:21-44` | lively-ui | Manual: both kinds. | todo |
| LIB-47 | About shows title, description, type, author, source link and, for installed items, the folder size. | `Lively.UI.Shared/ViewModels/LibraryAboutViewModel.cs` `Lively.UI.WinUI/Views/Pages/LibraryAboutView.xaml` | lively-ui | Manual: open for imported and external items. | todo |
| LIB-48 | Delete asks first (different wording for items whose file lives outside the library), closes the wallpaper, deletes the item folder with retries and then its saved properties. | `Lively.UI.WinUI/Services/DialogService.cs:390-402` `Lively.UI.Shared/ViewModels/LibraryViewModel.cs:248-295` `Lively.Common/Helpers/Files/FileUtil.cs:172-197` | lively-ui, lively-core | Integration test: delete a running item. | verified |
| LIB-49 | Deleting an item with an absolute path leaves the original files untouched. | `Lively.UI.Shared/ViewModels/LibraryViewModel.cs:261` | lively-ui | Integration test: check the source after delete. | verified |
| LIB-50 | Export writes a zip (adding `.zip` if missing), suggested name the title; an installed item is zipped as its folder at maximum compression. | `Lively.UI.Shared/ViewModels/ShareWallpaperViewModel.cs:61-85` `Lively.UI.Shared/ViewModels/LibraryViewModel.cs:312-321` `Lively.UI.Shared/ViewModels/LibraryViewModel.cs:409-413` `Lively.Common/Helpers/Archive/ZipCreate.cs:23-74` | lively-ui, lively-common | Integration test: export then import. | verified |
| LIB-51 | Exporting a URL or stream item packages only metadata, thumbnail and preview. | `Lively.UI.Shared/ViewModels/LibraryViewModel.cs:323-355` | lively-ui, lively-common | Integration test: list zip entries. | verified |
| LIB-52 | Exporting an external-file item packages the media file, or the project's whole folder, with relative metadata. | `Lively.UI.Shared/ViewModels/LibraryViewModel.cs:356-408` | lively-ui, lively-common | Integration test: export then import on a clean library. | verified |
| LIB-53 | After export Explorer opens with the zip selected. | `Lively.UI.Shared/ViewModels/ShareWallpaperViewModel.cs:72-73` | lively-ui | Manual: export. | todo |
| LIB-54 | Changing the wallpaper folder closes all wallpapers, creates the three subfolders, optionally copies the content across (then deletes the old subfolders, not the root) and rescans. | `Lively.UI.Shared/ViewModels/Settings/SettingsGeneralViewModel.cs:236-326` | lively-ui, lively-common | Integration test: two temp directories, with and without move. | verified |
| LIB-55 | Picking a folder that sits beside `wallpapers` and `SaveData` uses the parent; picking the current folder just rescans. | `Lively.UI.Shared/ViewModels/Settings/SettingsGeneralViewModel.cs:251-269` | lively-ui | Unit test: path choice. | verified |
| LIB-56 | Closing the window during a download asks whether to cancel it and close, or wait. | `Lively.UI.WinUI/Views/MainWindow.xaml.cs:115-138` | lively-ui | Manual: close while downloading. | verified |

## Online gallery and accounts (GAL)

Upstream shows "Coming soon" instead of the sign-in buttons in release builds, so most of this is reachable only in debug builds or with stored tokens.

| ID | Behaviour | Upstream source | Target crate | How to verify | Status |
|---|---|---|---|---|---|
| GAL-01 | The gallery page shows "Coming soon" in release builds; the Google and GitHub buttons exist only in debug builds. | `Lively.UI.Shared/ViewModels/Gallery/GalleryLoginViewModel.cs:28-31` `Lively.UI.WinUI/Views/Pages/Gallery/GalleryLoginView.xaml:49-71` | lively-gallery, lively-ui | Manual: open the page in a release build. | verified |
| GAL-02 | The API base is `http://api.livelywallpaper.net/api/`. | `Lively.UI.WinUI/App.xaml.cs:148-151` | lively-gallery | Unit test: configuration. | verified |
| GAL-03 | Sign-in opens the provider page in the browser and receives the code on `127.0.0.1:43821` (`signin-oidc`, `signin-oidc-github`), answering that the window can be closed. | `Lively.Gallery.Client/GalleryClient.cs:74-123` `Lively.Gallery.Client/GalleryClient.cs:385-406` `Lively.UI.WinUI/App.xaml.cs:148-151` | lively-gallery | Integration test: fake callback. | verified |
| GAL-04 | The code is exchanged at `auth/google-token?code=&provider=` for access and refresh tokens. | `Lively.Gallery.Client/GalleryClient.cs:124-152` | lively-gallery | Integration test: mock server. | verified |
| GAL-05 | Tokens are stored in `Tokens.dat`, DPAPI-protected for the current user with the app's unique name as entropy, and existing files are reused. | `Lively.Gallery.Client/JsonTokenStore.cs` `Lively.Common/Helpers/EncryptUtil.cs:12-30` `Lively.Gallery.Client/Interfaces/ITokenStore.cs` | lively-gallery, lively-common | Integration test: decrypt a fixture written by upstream's method. | verified |
| GAL-06 | At UI start a stored session is restored; an expired or missing one is skipped quietly. | `Lively.UI.Shared/ViewModels/MainViewModel.cs:516-530` `Lively.Gallery.Client/GalleryClient.cs:43-59` | lively-gallery, lively-ui | Integration test: mock server. | verified |
| GAL-07 | A 401 refreshes the tokens once and retries; a second 401 means logged out. | `Lively.Gallery.Client/GalleryClient.cs:153-162` `Lively.Gallery.Client/GalleryClient.cs:290-325` | lively-gallery | Integration test: mock 401 sequence. | verified |
| GAL-08 | Sign-out calls `auth/logout` and clears the stored tokens. | `Lively.Gallery.Client/GalleryClient.cs:163-173` | lively-gallery | Integration test: mock server. | verified |
| GAL-09 | After sign-in the page greets the user by name with their avatar and moves to the collection. | `Lively.UI.Shared/ViewModels/Gallery/GalleryLoginViewModel.cs:98-108` `Lively.UI.WinUI/Views/Pages/Gallery/GalleryView.xaml.cs:40-90` | lively-ui | Manual: debug sign-in. | verified |
| GAL-10 | Sign-in errors show a dialog. | `Lively.UI.Shared/ViewModels/Gallery/GalleryLoginViewModel.cs:87-97` | lively-ui | Manual: deny access. | todo |
| GAL-11 | About 3.5 s after sign-in, subscriptions missing from the library are offered in a restore dialog (all preselected, select all/none, download now or later). | `Lively.UI.Shared/ViewModels/Gallery/GalleryLoginViewModel.cs:110-126` `Lively.UI.WinUI/Services/DialogService.cs:420-436` `Lively.UI.WinUI/Views/Pages/Gallery/RestoreWallpaperView.xaml` `Lively.UI.Shared/ViewModels/Gallery/RestoreWallpaperViewModel.cs` | lively-gallery, lively-ui | Manual: debug sign-in with subscriptions. | verified |
| GAL-12 | The collection lists `gallery/search` results newest first, 10 per page, loading more on scroll, with an end-of-list note and a count. | `Lively.UI.Shared/ViewModels/Gallery/GalleryViewModel.cs:99-120` `Lively.UI.WinUI/Views/Pages/Gallery/GalleryLibraryView.xaml:214-250` `Lively.UI.WinUI/Views/Pages/Gallery/GalleryLibraryView.xaml.cs:29-51` `Lively.Gallery.Client/SearchQuery.cs` `Lively.Gallery.Client/SearchQueryBuilder.cs` | lively-gallery, lively-ui | Integration test: mock pages. | verified |
| GAL-13 | Gallery images are cached for 12 hours under `%TEMP%\Lively Wallpaper\gallery`. | `Lively.UI.WinUI/Services/DiskCacheService.cs` `Lively.UI.WinUI/App.xaml.cs:156` | lively-gallery | Unit test: expiry. | verified |
| GAL-14 | Downloading subscribes, adds a placeholder tile with progress in MB, extracts the zip into `wallpapers`, stamps the gallery `Id` into `LivelyInfo.json`, and reapplies it if it had been selected. | `Lively.UI.Shared/ViewModels/LibraryViewModel.cs:444-554` `Lively.Gallery.Client/GalleryClient.cs:174-179` `Lively.Gallery.Client/GalleryClient.cs:236-254` | lively-gallery, lively-ui | Integration test: mock download. | verified |
| GAL-15 | A download can be cancelled; cancel or failure removes the placeholder and temporary zip. | `Lively.UI.Shared/ViewModels/LibraryViewModel.cs:425-442` `Lively.UI.Shared/ViewModels/LibraryViewModel.cs:488-517` | lively-gallery, lively-ui | Integration test: cancel half way. | verified |
| GAL-16 | A downloaded archive that is not a Lively package is rejected. | `Lively.UI.Shared/ViewModels/LibraryViewModel.cs:521-553` | lively-gallery | Unit test: plain zip. | verified |
| GAL-17 | Manage subscriptions lists each with installed state, download, delete and unsubscribe actions, not-installed first. | `Lively.UI.Shared/ViewModels/Gallery/GallerySubscriptionViewModel.cs` `Lively.UI.WinUI/Views/Pages/Gallery/GallerySubscriptionView.xaml` `Lively.Gallery.Client/GalleryClient.cs:223-235` `Lively.Gallery.Client/GalleryClient.cs:255-263` | lively-gallery, lively-ui | Integration test: mock list. | verified |
| GAL-18 | Deleting a subscribed item from the library also unsubscribes it; deleting from the subscriptions page does not. | `Lively.UI.Shared/ViewModels/LibraryViewModel.cs:298-308` `Lively.UI.Shared/ViewModels/Gallery/GallerySubscriptionViewModel.cs:143-180` | lively-gallery, lively-ui | Integration test: mock and count DELETE calls. | verified |
| GAL-19 | The account page shows avatar and name with sign-out and delete account (confirmation, error dialog on failure). | `Lively.UI.Shared/ViewModels/Gallery/ManageAccountViewModel.cs` `Lively.UI.WinUI/Views/Pages/Gallery/ManageAccountView.xaml` `Lively.Gallery.Client/GalleryClient.cs:60-72` | lively-gallery, lively-ui | Integration test: mock delete. | verified |
| GAL-20 | Upload to the gallery (export then multipart post) is enabled only in debug builds when signed in. | `Lively.UI.Shared/ViewModels/ShareWallpaperViewModel.cs:35-40` `Lively.UI.Shared/ViewModels/ShareWallpaperViewModel.cs:87-109` `Lively.Gallery.Client/GalleryClient.cs:180-191` | lively-gallery, lively-ui | Integration test: mock upload. | verified |
| GAL-21 | The share dialog shows the item with "export zip" enabled and "upload" and "copy link" disabled. | `Lively.UI.WinUI/Views/Pages/Gallery/ShareWallpaperView.xaml` `Lively.UI.Shared/ViewModels/ShareWallpaperViewModel.cs:46-59` | lively-ui | Manual: open share. | todo |

## Depth wallpapers (ML)

| ID | Behaviour | Upstream source | Target crate | How to verify | Status |
|---|---|---|---|---|---|
| ML-01 | The depth model is offered for download when `ML\Midas\model.onnx` is missing: asset `midas_small.zip` of the latest `rocksdanister/lively-ml-models` release, with progress, extracted into `ML\Midas`. | `Lively.UI.Shared/ViewModels/DepthEstimateWallpaperViewModel.cs:189-222` `Lively.UI.Shared/ViewModels/DepthEstimateWallpaperViewModel.cs:242-252` `Lively.Common/Constants.cs:65-69` | lively-ml, lively-ui, lively-common | Integration test: mock release. | verified |
| ML-02 | The download can be cancelled and errors are shown with a link to the wiki page. | `Lively.UI.Shared/ViewModels/DepthEstimateWallpaperViewModel.cs:224-240` `Lively.UI.WinUI/Views/Pages/DepthEstimateWallpaperView.xaml:139-143` | lively-ui | Manual: go offline. | todo |
| ML-03 | The input has metadata stripped and is shrunk to fit 3840x3840, keeping aspect. | `Lively.UI.Shared/ViewModels/DepthEstimateWallpaperViewModel.cs:120-133` | lively-ml | Unit test: large image. | verified |
| ML-04 | Inference resizes to the model size ignoring aspect, feeds RGB/255 as NCHW floats and min-max normalises the output. | `Lively.ML/DepthEstimate/MiDaS.cs:24-82` `Lively.ML/DepthEstimate/ModelInput.cs` `Lively.ML/DepthEstimate/ModelOutput.cs` `Lively.ML/DepthEstimate/IDepthEstimate.cs` | lively-ml | Unit test: compare output with upstream for a fixture. | verified |
| ML-05 | The depth map is saved as grey `media\depth.jpg` at the input's size beside `media\image.jpg`. | `Lively.ML/Helpers/ImageUtil.cs:15-34` `Lively.UI.Shared/ViewModels/DepthEstimateWallpaperViewModel.cs:104-145` | lively-ml | Integration test: check sizes. | verified |
| ML-06 | The new wallpaper copies `ML\Midas\Templates\0`, gets a 480x270 centred thumbnail, the source file name as title, a fixed description and the app version. | `Lively.UI.Shared/ViewModels/DepthEstimateWallpaperViewModel.cs:142-161` | lively-ml, lively-ui | Integration test: inspect the folder. | verified |
| ML-07 | The dialog shows the input, then the depth result, then adds and applies the wallpaper; while running its buttons are disabled. | `Lively.UI.Shared/ViewModels/DepthEstimateWallpaperViewModel.cs:109-171` `Lively.UI.WinUI/Services/DialogService.cs:170-203` `Lively.UI.WinUI/Views/Pages/DepthEstimateWallpaperView.xaml` `Lively.UI.Shared/ViewModels/MainViewModel.cs:355-365` | lively-ui, lively-ml | Manual: run it. | todo |
| ML-08 | A failure shows the error and deletes the partly built folder. | `Lively.UI.Shared/ViewModels/DepthEstimateWallpaperViewModel.cs:173-180` | lively-ml | Integration test: corrupt model. | verified |

## Application themes (THEME)

The UI has a light/dark choice and a window background (theme). Theme folders live in `%LOCALAPPDATA%\Lively Wallpaper\Themes`.

| ID | Behaviour | Upstream source | Target crate | How to verify | Status |
|---|---|---|---|---|---|
| THEME-01 | The appearance page offers System, Light and Dark, and the choice is saved as `ApplicationTheme`. | `Lively.UI.Shared/ViewModels/Settings/AppThemeViewModel.cs:64` `Lively.UI.Shared/ViewModels/Settings/AppThemeViewModel.cs:104-117` `Lively.UI.WinUI/Views/Pages/AppThemeView.xaml` | lively-ui | Manual: pick each, restart, check the selection. | todo |
| THEME-02 | The UI window uses the Light or Dark palette per `ApplicationTheme`, and follows Windows when it is System. | `Lively.UI.WinUI/App.xaml.cs:197-211` `Lively.UI.WinUI/Views/MainWindow.xaml.cs:75` | lively-ui | Manual: each value with Windows in light and dark mode. | todo |
| THEME-03 | Changing `ApplicationTheme` while the UI is open restarts the UI so the new palette applies. | `Lively/RPC/UserSettingsServer.cs:88` `Lively/RPC/UserSettingsServer.cs:217-221` `Lively.UI.WinUI/App.xaml.cs:195-197` | lively-core, lively-ui | Integration test: send the changed setting and assert a restart command; M: see the new palette. | todo |
| THEME-04 | System theme is read from `AppsUseLightTheme`: a missing value means Light and a read error means Dark. | `Lively.Common/Helpers/ThemeUtil.cs:8-25` | lively-common | Unit test: injected registry reader for the three cases. | verified |
| THEME-05 | The theme list starts with the fixed entries "Default" and "Dynamic", followed by user themes ordered by folder last-write time, oldest first. | `Lively.UI.Shared/ViewModels/Settings/AppThemeViewModel.cs:42-54` | lively-ui | Unit test: fixture theme folders with set times. | verified |
| THEME-06 | A theme folder without a readable `theme.json` is skipped without an error. | `Lively.UI.Shared/ViewModels/Settings/AppThemeViewModel.cs:48-53` `Lively.UI.Shared/Factories/AppThemeFactory.cs:30-37` | lively-ui, lively-common | Unit test: fixture with a broken folder. | verified |
| THEME-07 | `theme.json` holds AppVersion, Name, Description, Contact, License, File, Preview, AccentColor, Type (picture or shader) and Tags, with File and Preview relative to the theme folder; upstream files load unchanged. | `Lively.Models/ThemeModel.cs:5-57` `Lively.UI.Shared/Factories/AppThemeFactory.cs:25-37` | lively-models | Unit test: round-trip an upstream theme.json. | verified |
| THEME-08 | The saved custom theme is reselected on reopening; if its folder is gone, "Default" is selected. | `Lively.UI.Shared/ViewModels/Settings/AppThemeViewModel.cs:56-63` | lively-ui | Unit test: selection function with present and missing paths. | verified |
| THEME-09 | Selecting a theme saves `ApplicationThemeBackground` (and the folder path for custom themes) and changes the window background at once. | `Lively.UI.Shared/ViewModels/Settings/AppThemeViewModel.cs:70-101` | lively-ui | Unit test: fake settings; M: watch the background change. | todo |
| THEME-10 | "Open" picks a jpg, jpeg, png or gif, copies it into a new random theme folder with a `theme.json` named after the file, and selects it. | `Lively.UI.Shared/ViewModels/Settings/AppThemeViewModel.cs:119-134` `Lively.UI.Shared/Factories/AppThemeFactory.cs:10-28` | lively-ui, lively-common | Integration test: temp theme directory. | verified |
| THEME-11 | A user theme can be deleted from its menu (the folder is removed); if it was selected, "Default" becomes selected first. | `Lively.UI.Shared/ViewModels/Settings/AppThemeViewModel.cs:136-145` | lively-ui | Integration test: temp theme directory. | verified |
| THEME-12 | A user theme's menu can show its folder in Explorer; built-in entries cannot be opened or deleted. | `Lively.UI.Shared/ViewModels/Settings/AppThemeViewModel.cs:136-154` `Lively.UI.WinUI/Views/Pages/AppThemeView.xaml` | lively-ui | Manual: open the menu on built-in and user entries. | todo |
| THEME-13 | The appearance page links to the Windows accent colour settings (`ms-settings:colors`). | `Lively.UI.WinUI/Views/Pages/AppThemeView.xaml.cs:24-25` | lively-ui | Manual: click the link. | todo |
| THEME-14 | "Default" shows the plain window material (Mica) with no background picture. | `Lively.UI.Shared/ViewModels/MainViewModel.cs:445-452` `Lively.UI.WinUI/Views/MainWindow.xaml:59-93` | lively-ui | Manual: select Default. | todo |
| THEME-15 | A custom picture theme is drawn as the window background behind a translucent overlay, so text stays readable. | `Lively.UI.Shared/ViewModels/MainViewModel.cs:493-506` `Lively.UI.WinUI/Views/MainWindow.xaml:59-93` | lively-ui | Manual: select a bright and a dark picture. | todo |
| THEME-16 | "Dynamic" uses the `lively_theme` folder of the primary display's wallpaper as the background when the wallpaper ships one. | `Lively.UI.Shared/ViewModels/MainViewModel.cs:453-474` | lively-ui | Integration test: fixture wallpaper with `lively_theme`; assert the chosen image. | verified |
| THEME-17 | "Dynamic" without a `lively_theme` folder uses a screenshot of the wallpaper, cached as `<folder>.jpg` in the theme cache directory and reused afterwards. | `Lively.UI.Shared/ViewModels/MainViewModel.cs:475-484` | lively-ui, lively-core | Integration test: two calls with a fake core; one screenshot request. | verified |
| THEME-18 | "Dynamic" shows no background when no wallpaper runs or the primary display has none. | `Lively.UI.Shared/ViewModels/MainViewModel.cs:455-461` `Lively.UI.Shared/ViewModels/MainViewModel.cs:487-490` | lively-ui | Unit test: fake wallpaper lists. | verified |
| THEME-19 | The dynamic background updates whenever the running wallpapers change, and is applied when the UI opens. | `Lively.UI.Shared/ViewModels/MainViewModel.cs:240-242` `Lively.UI.Shared/ViewModels/MainViewModel.cs:92` | lively-ui | Manual: change wallpaper with the UI open. | todo |

## Taskbar theming (TASK)

Undocumented `SetWindowCompositionAttribute` accent policy applied to every taskbar window.

| ID | Behaviour | Upstream source | Target crate | How to verify | Status |
|---|---|---|---|---|---|
| TASK-01 | Taskbar theming works only on Windows builds below 10.0.22621.1343; on newer builds the service does nothing. | `Lively/Services/TranslucentTBService.cs:56-59` `Lively/Services/TranslucentTBService.cs:224-225` `Lively/Services/TranslucentTBService.cs:293` | lively-core | Unit test: version gate at 22621.1342 and 22621.1343. | verified |
| TASK-02 | The System settings page shows the taskbar theme section only on those supported builds. | `Lively.UI.Shared/ViewModels/Settings/SettingsSystemViewModel.cs:52` `Lively.UI.WinUI/Views/Pages/Settings/SettingsSystemView.xaml:22-66` | lively-ui | Unit test: visibility flag from version; M: check on Windows 11 24H2. | verified |
| TASK-03 | The section offers None, Clear, Blur, Fluent, Color, Wallpaper and Wallpaper (fluent) and states that development is on hold, linking the upstream issue. | `Lively.UI.WinUI/Views/Pages/Settings/SettingsSystemView.xaml:22-66` | lively-ui | Manual: open the page on Windows 10. | todo |
| TASK-04 | "Clear" makes every taskbar fully transparent. | `Lively/Services/TranslucentTBService.cs:96-99` | lively-core | Unit test: accent policy state 2, gradient 0x00FFFFFF; M: Windows 10. | todo |
| TASK-05 | "Blur" blurs what is behind the taskbar. | `Lively/Services/TranslucentTBService.cs:100-103` | lively-core | Unit test: accent state 3; M: Windows 10. | todo |
| TASK-06 | "Fluent" applies the acrylic accent with gradient 0x0A000000. | `Lively/Services/TranslucentTBService.cs:107-110` | lively-core | Unit test: accent state 4 and gradient; M: Windows 10. | todo |
| TASK-07 | "Color" is accepted and saved but changes nothing beyond the previous accent. | `Lively/Services/TranslucentTBService.cs:104-106` | lively-core | Unit test: policy unchanged. | verified |
| TASK-08 | "Wallpaper" tints the taskbar with the wallpaper's average colour at alpha 200 (AABBGGRR). | `Lively/Services/TranslucentTBService.cs:111-114` `Lively/Services/TranslucentTBService.cs:122-126` | lively-core | Unit test: colour packing; M: Windows 10. | todo |
| TASK-09 | "Wallpaper (fluent)" uses the same colour with acrylic at alpha 125. | `Lively/Services/TranslucentTBService.cs:115-118` | lively-core | Unit test: colour packing; M: Windows 10. | todo |
| TASK-10 | The average colour is taken from the wallpaper screenshot scaled to one pixel. | `Lively/Services/TranslucentTBService.cs:277-291` `Lively/Core/WinDesktopCore.cs:455-461` | lively-core | Unit test: two-colour test image gives the mean. | verified |
| TASK-11 | The accent is applied to the primary and every secondary taskbar and re-applied every 500 ms. | `Lively/Services/TranslucentTBService.cs:42-46` `Lively/Services/TranslucentTBService.cs:201-220` | lively-core | Manual: two monitors, open Start and watch the theme return. | todo |
| TASK-12 | Choosing None or quitting restores the normal taskbar by sending `WM_DWMCOMPOSITIONCHANGED` to each taskbar. | `Lively/Services/TranslucentTBService.cs:61-64` `Lively/Services/TranslucentTBService.cs:76-85` `Lively/Services/TranslucentTBService.cs:222-231` | lively-core | Manual: switch to None and quit on Windows 10. | todo |
| TASK-13 | After unlocking the session the taskbar is reset so the theme is applied cleanly again. | `Lively/Services/TranslucentTBService.cs:48-53` | lively-core | Manual: lock and unlock. | todo |
| TASK-14 | The service is disabled for the whole run if TranslucentTB (by mutex) or TaskbarX (by process) is running when the core starts. | `Lively/Services/TranslucentTBService.cs:29-41` `Lively/Services/TranslucentTBService.cs:233-270` | lively-core | Unit test: injected probes. | verified |
| TASK-15 | An error while applying the accent stops the service and logs it. | `Lively/Services/TranslucentTBService.cs:156-160` | lively-core | Unit test: failing apply function stops the timer. | verified |

## Localisation (L10N)

Tray and core windows use resx; the UI uses resw. 47 languages including en-US.

| ID | Behaviour | Upstream source | Target crate | How to verify | Status |
|---|---|---|---|---|---|
| L10N-01 | All 47 upstream languages ship, with the upstream translations reused for every string that is kept. | `Lively.Common/Languages.cs:10-58` `Lively.UI.WinUI/Strings/en-US/Resources.resw` `Lively/Properties/Resources.resx` | lively-ui, lively-core | Unit test: per locale, every translated upstream key has the same text in the Rust catalogue. | verified |
| L10N-02 | The language list shows "system default" first, then each language under its own native display name. | `Lively.Common/Languages.cs:10-60` `Lively.UI.Shared/ViewModels/Settings/SettingsGeneralViewModel.cs:45-48` | lively-ui | Unit test: list equals upstream order and names. | verified |
| L10N-03 | An empty `Language` follows the Windows display language, falling back to English for unsupported languages and missing strings. | `Lively.UI.WinUI/Services/ResourceService.cs:50-62` | lively-ui, lively-core | Unit test: resolver with `xx-XX` and a missing key. | verified |
| L10N-04 | Changing the language updates the open UI at once: page names, search placeholder and the current page. | `Lively.UI.Shared/ViewModels/Settings/SettingsGeneralViewModel.cs:80-96` `Lively.UI.Shared/ViewModels/MainViewModel.cs:193-200` `Lively.UI.WinUI/Services/ResourceService.cs:72-79` | lively-ui | Manual: switch to Japanese and back. | todo |
| L10N-05 | Tray and core windows resolve an empty `Language` from the user's preferred Windows UI language list, not from the process culture. | `Lively/Services/ResourceService.cs:24-49` `Lively/Services/ResourceService.cs:88-113` | lively-core | Unit test: injected language list; M: Windows display language differs from the regional format. | todo |
| L10N-06 | An invalid language code passed to the culture setter is ignored. | `Lively.UI.WinUI/Services/ResourceService.cs:52-62` | lively-ui, lively-core | Unit test: set `not a culture`. | verified |
| L10N-07 | Wallpaper type names "Unity", "Godot", "Bizhawk" and "Gif" are never translated; the other types use translated names. | `Lively.UI.WinUI/Services/ResourceService.cs:29-48` | lively-ui | Unit test: type-to-label function. | verified |
| L10N-08 | Arabic, Persian and Hebrew text renders with correct shaping and bidirectional order; upstream does not mirror the window layout. | `Lively.Common/Languages.cs:21-23` | lively-ui | Manual: select each of the three and read every page. | todo |
| L10N-09 | The General page links to the translation help page. | `Lively.UI.WinUI/Views/Pages/Settings/SettingsGeneralView.xaml:62-86` | lively-ui | Manual: click the link. | todo |

## Windows, pages and dialogs (UI)

Settings effects are in SET rows, library actions in LIB rows and property controls in PROP rows. These rows cover the surfaces themselves.

| ID | Behaviour | Upstream source | Target crate | How to verify | Status |
|---|---|---|---|---|---|
| UI-01 | The main window opens at 875x875 and cannot be made smaller than 700x700. | `Lively.UI.WinUI/Views/MainWindow.xaml:18-24` | lively-ui | Manual: resize to the minimum. | verified |
| UI-02 | The main window has a custom title bar over a Mica backdrop. | `Lively.UI.WinUI/Views/MainWindow.xaml.cs` `Lively.UI.WinUI/Helpers/MicaCustomBackdrop.cs` | lively-ui | Manual: drag, minimise, maximise and close from the title bar. | todo |
| UI-03 | The window position and size are restored on the next launch. | `Lively.UI.WinUI/Views/MainWindow.xaml.cs:93-152` | lively-ui, lively-common | Manual: move, close, reopen. | todo |
| UI-04 | Top navigation offers Library, Gallery and Updates, and its settings mode offers General, Performance, Wallpaper, Screensaver and System with a back button. | `Lively.UI.WinUI/Views/MainWindow.xaml` `Lively.UI.Shared/ViewModels/MainViewModel.cs:573-591` | lively-ui | Manual: open every page and go back. | todo |
| UI-05 | The Updates item carries a badge while a newer version is available. | `Lively.UI.Shared/ViewModels/MainViewModel.cs:202-212` | lively-ui | Unit test: status to badge flag. | verified |
| UI-06 | The navigation footer has "add wallpaper", the control-panel button, settings, and an overflow menu with Theme, Help and About. | `Lively.UI.WinUI/Views/MainWindow.xaml` | lively-ui | Manual: open each. | todo |
| UI-07 | Account and sign-in buttons are hidden. | `Lively.UI.WinUI/Views/MainWindow.xaml:212-290` | lively-ui | Manual: no account control is visible. | todo |
| UI-08 | A search box filters the current library and shows a per-page placeholder. | `Lively.UI.WinUI/Views/MainWindow.xaml:119-132` `Lively.UI.Shared/ViewModels/MainViewModel.cs:195` `Lively.UI.Shared/ViewModels/MainViewModel.cs:594` | lively-ui | Manual: type part of a title. | todo |
| UI-09 | The control-panel button shows the number of displays with a wallpaper, a tooltip "N active wallpapers" and a short bounce when the number changes, but not in duplicate mode. | `Lively.UI.WinUI/Views/MainWindow.xaml.cs:82-90` `Lively.UI.Shared/ViewModels/MainViewModel.cs:237-238` | lively-ui | Manual: add and close wallpapers in each arrangement. | todo |
| UI-10 | The first time a wallpaper is set, a tip points at the control-panel button, and it is never shown again. | `Lively.UI.WinUI/Views/MainWindow.xaml:135-143` `Lively.UI.Shared/ViewModels/MainViewModel.cs:244-250` | lively-ui | Unit test: flag persisted; M: fresh profile. | todo |
| UI-11 | A wallpaper error from the core appears as an error bar with the message, the exception type and a "learn more" link. | `Lively.UI.WinUI/Views/MainWindow.xaml:325-338` `Lively.UI.Shared/ViewModels/MainViewModel.cs:214-231` | lively-ui | Integration test: fake core error event. | verified |
| UI-12 | A missing WebView2 runtime shows its own bar with an install button. | `Lively.UI.WinUI/Views/MainWindow.xaml:340-354` `Lively.UI.Shared/ViewModels/MainViewModel.cs:216-220` | lively-ui | Integration test: fake WebView2 error. | verified |
| UI-13 | Importing several files shows a progress bar with a cancel button. | `Lively.UI.WinUI/Views/MainWindow.xaml:357-371` | lively-ui | Manual: import many files and cancel. | verified |
| UI-14 | While picking a screensaver wallpaper the window shows a selection-only bar. | `Lively.UI.WinUI/Views/MainWindow.xaml:372-398` | lively-ui | Manual: add a screensaver wallpaper from the control panel. | todo |
| UI-15 | After an update a tip with a "What's new" button is shown until the window closes, then never again for that version. | `Lively.UI.WinUI/Views/MainWindow.xaml:399-436` `Lively.UI.WinUI/Views/MainWindow.xaml.cs:93-152` | lively-ui | Integration test: set `IsUpdatedNotify`, open and close. | verified |
| UI-16 | Closing the window on first run shows a 4 second tray-menu help animation before exiting and clears `IsFirstRun`. | `Lively.UI.WinUI/Views/MainWindow.xaml.cs:93-152` `Lively.UI.WinUI/Views/Pages/TrayMenuHelp.xaml` | lively-ui | Manual: fresh profile, close the window. | todo |
| UI-17 | Closing the window during a download asks for confirmation. | `Lively.UI.WinUI/Views/MainWindow.xaml.cs:93-152` | lively-ui | Manual: close during an update download. | verified |
| UI-18 | Closing the window while a dialog is open does nothing. | `Lively.UI.WinUI/Views/MainWindow.xaml.cs:93-152` | lively-ui | Manual: open a dialog and click close. | todo |
| UI-19 | The UI process exits when its window closes; wallpapers keep running in the core. | `Lively.UI.WinUI/Views/MainWindow.xaml.cs:93-152` | lively-ui, lively-core | Integration test: close the UI and assert players are alive. | verified |
| UI-20 | The UI obeys show, busy on/off, show-customise-panel and show-update-page commands from the core. | `Lively.UI.WinUI/Views/MainWindow.xaml.cs:154-206` | lively-ui, lively-ipc | Integration test: send each message on stdin. | verified |
| UI-21 | Starting the UI without a running core shows "Wallpaper core is not running, run Lively.exe first before opening UI." and exits. | `Lively.UI.WinUI/App.xaml.cs:56-63` | lively-ui | Integration test: launch with no core. | verified |
| UI-22 | `--appUpdate` opens the UI on the update page. | `Lively.UI.WinUI/App.xaml.cs:115-119` `Lively.UI.WinUI/StartArgs.cs` | lively-ui | Unit test: argument to start page. | verified |
| UI-23 | Unhandled UI exceptions are written to the UI log. | `Lively.UI.WinUI/App.xaml.cs` `Lively.UI.WinUI/Nlog.config` | lively-ui | Manual: trigger a test panic and read the log. | verified |
| UI-24 | Only one dialog is open at a time; further requests wait in order. | `Lively.UI.WinUI/Services/DialogService.cs:51` `Lively.UI.WinUI/Extensions/ContentDialogExtensions.cs` | lively-ui | Unit test: two queued requests. | verified |
| UI-25 | The choose-display dialog shows the display map and a Cancel button, and returns the clicked display. | `Lively.UI.WinUI/Services/DialogService.cs:39-54` `Lively.UI.Shared/ViewModels/ChooseDisplayViewModel.cs` `Lively.UI.WinUI/Views/Pages/ChooseDisplayView.xaml` | lively-ui | Manual: two monitors with "ask which screen" on. | todo |
| UI-26 | The customise dialog is titled with the wallpaper title cut to 35 characters. | `Lively.UI.WinUI/Services/DialogService.cs:142-168` | lively-ui | Manual: long title. | verified |
| UI-27 | The control-panel dialog has Wallpaper and Screensaver tabs and an inner customise page with back navigation. | `Lively.UI.WinUI/Services/DialogService.cs:290-344` `Lively.UI.Shared/ViewModels/ControlPanel/ControlPanelViewModel.cs` `Lively.UI.WinUI/Views/Pages/ControlPanel/ControlPanelView.xaml` | lively-ui | Manual: visit each. | todo |
| UI-28 | Picking a screensaver wallpaper hides the control panel and reopens it afterwards. | `Lively.UI.WinUI/Services/DialogService.cs:290-344` | lively-ui | Manual: add, then cancel. | todo |
| UI-29 | The wallpaper tab offers Per display, Span and Duplicate as a segmented control, the display map and buttons to customise and close. | `Lively.UI.Shared/ViewModels/ControlPanel/WallpaperLayoutViewModel.cs:127-207` `Lively.UI.WinUI/Views/Pages/ControlPanel/WallpaperLayoutView.xaml` | lively-ui | Manual: each button in each arrangement. | todo |
| UI-30 | "Ask which screen" is the inverse of `RememberSelectedScreen`. | `Lively.UI.WinUI/Views/Pages/ControlPanel/WallpaperLayoutView.xaml:82-84` | lively-ui | Unit test: binding in both directions. | verified |
| UI-31 | The display selected in the control panel is saved. | `Lively.UI.Shared/ViewModels/ControlPanel/WallpaperLayoutViewModel.cs:67-72` | lively-ui | Unit test: select, reload. | verified |
| UI-32 | The display map draws displays in their real relative positions with number, preview image, primary pin and a tooltip with name, resolution and device id. | `Lively.UI.WinUI/UserControls/DisplaySelector.xaml` `Lively.UI.WinUI/UserControls/DisplaySelector.xaml.cs:96-198` | lively-ui | Manual: three monitors at negative coordinates. | todo |
| UI-33 | Displays are selectable on the map only in per-display mode; span draws them joined and duplicate draws them overlapped. | `Lively.UI.WinUI/UserControls/DisplaySelector.xaml.cs:96-198` `Lively.UI.WinUI/UserControls/DisplaySelector.xaml.cs:219-226` | lively-ui | Manual: each arrangement. | todo |
| UI-34 | A disabled display map is drawn at 25% opacity. | `Lively.UI.WinUI/UserControls/DisplaySelector.xaml.cs:262-265` | lively-ui | Manual: disable the control. | todo |
| UI-35 | The General page has startup, hide tray icon, UI animations, theme, language, audio and wallpaper folder controls. | `Lively.UI.WinUI/Views/Pages/Settings/SettingsGeneralView.xaml` | lively-ui | Manual: change each and restart. | todo |
| UI-36 | Turning UI animations off sets `UIMode` lite and stops library hover animations. | `Lively.UI.Shared/ViewModels/Settings/SettingsGeneralViewModel.cs:113-127` `Lively.UI.Shared/ViewModels/LibraryViewModel.cs:711-716` | lively-ui | Unit test: toggle to mode mapping; M: hover a tile. | todo |
| UI-37 | The audio volume slider runs 0 to 100 with an icon that changes with the level. | `Lively.UI.WinUI/Views/Pages/Settings/SettingsGeneralView.xaml` `Lively.UI.WinUI/Helpers/Converters/AudioVolumeGlyphConverter.cs` | lively-ui | Unit test: glyph thresholds. | verified |
| UI-38 | Audio output can be all displays or one chosen on a display selector. | `Lively.UI.Shared/ViewModels/Settings/SettingsGeneralViewModel.cs:160-200` | lively-ui | Manual: two monitors. | todo |
| UI-39 | On the Performance page the "other app focused" rule is disabled while the fullscreen rule is set to ignore. | `Lively.UI.Shared/ViewModels/Settings/SettingsPerformanceViewModel.cs:60` `Lively.UI.WinUI/Views/Pages/Settings/SettingsPerformanceView.xaml` | lively-ui | Unit test: enabled-state function. | verified |
| UI-40 | The Performance page offers the battery, power-saving, remote-desktop, lock-screen restart, per-display or all pause and pause-algorithm choices, with a wiki link. | `Lively.UI.WinUI/Views/Pages/Settings/SettingsPerformanceView.xaml` | lively-ui | Manual: change each and check the saved field. | todo |
| UI-41 | Application rules can be added from a picker and removed; a second rule for the same app name is ignored and only pause rules are listed. | `Lively.UI.Shared/ViewModels/Settings/SettingsPerformanceViewModel.cs:42-43` `Lively.UI.Shared/ViewModels/Settings/SettingsPerformanceViewModel.cs:186-215` | lively-ui | Unit test: add duplicate. | verified |
| UI-42 | The app picker lists running non-UWP apps that have a visible main window, sorted by name, with their icons. | `Lively.UI.Shared/ViewModels/Settings/FindMoreAppsViewModel.cs:44-72` `Lively.UI.WinUI/Views/Pages/Settings/FindMoreAppsView.xaml` `Lively.Common/Factories/ApplicationsFactory.cs` | lively-ui, lively-common | Manual: open the picker. | todo |
| UI-43 | The app picker can also browse for an exe file. | `Lively.UI.Shared/ViewModels/Settings/FindMoreAppsViewModel.cs` | lively-ui | Manual: pick an exe. | todo |
| UI-44 | The Wallpaper page has desktop picture and fit, input, video player, hardware decoding, colour management, web player, visualizer device and app music exclusion controls. | `Lively.UI.WinUI/Views/Pages/Settings/SettingsWallpaperView.xaml` | lively-ui | Manual: change each and check the saved field. | todo |
| UI-45 | Choosing keyboard input shows a notice that desktop icons are hidden. | `Lively.UI.Shared/ViewModels/Settings/SettingsWallpaperViewModel.cs:118-138` | lively-ui | Manual: select Keyboard, then Off. | verified |
| UI-46 | Choosing a video player that is not installed shows "plugin not found" and keeps the previous value; deprecated players are not listed. | `Lively.UI.Shared/ViewModels/Settings/SettingsWallpaperViewModel.cs:169-176` | lively-ui | Unit test: availability filter. | verified |
| UI-47 | Changing web player settings shows a "restart required" bar, scrolled into view, whose button restarts the web wallpapers. | `Lively.UI.Shared/ViewModels/Settings/SettingsWallpaperViewModel.cs:427-432` `Lively.UI.Shared/ViewModels/Settings/SettingsWallpaperViewModel.cs:494-510` | lively-ui, lively-core | Manual: toggle disk cache and press the button. | verified |
| UI-48 | The visualizer device list shows "Default" with the current default device name first, then each output device with its icon. | `Lively.UI.Shared/ViewModels/Settings/SettingsWallpaperViewModel.cs:336-380` `Lively.UI.Shared/Factories/AudioDeviceFactory.cs` | lively-ui, lively-sysinfo | Manual: open the list. | todo |
| UI-49 | Apps whose music is excluded from the visualizer can be added from the app picker and removed, and the list is saved to its JSON file. | `Lively.UI.Shared/ViewModels/Settings/SettingsWallpaperViewModel.cs:397-447` | lively-ui | Integration test: temp file round-trip. | verified |
| UI-50 | The Screensaver page offers idle wait (Off, 1, 2, 3, 5, 10, 15, 20, 25, 30, 45, 60, 120 minutes), lock on resume, fade-in, volume and a button that opens the Windows screensaver settings. | `Lively.UI.WinUI/Views/Pages/Settings/SettingsScreensaverView.xaml` `Lively.UI.Shared/ViewModels/Settings/SettingsScreensaverViewModel.cs:96-110` | lively-ui | Manual: each control. | todo |
| UI-51 | The System page "Debug" button opens the core's log viewer. | `Lively.UI.WinUI/Views/Pages/Settings/SettingsSystemView.xaml:101-126` `Lively.UI.Shared/ViewModels/Settings/SettingsSystemViewModel.cs` | lively-ui, lively-ipc | Manual: press it. | todo |
| UI-52 | "Export logs" saves `lively_log_yyyyMMdd_HHmmss.zip` to a chosen place. | `Lively.UI.Shared/ViewModels/Settings/SettingsSystemViewModel.cs:117-132` | lively-ui, lively-common | Manual: open the zip. | todo |
| UI-53 | The System page can switch between stable and beta releases behind a cancellable progress dialog; the Store build hides it. | `Lively.UI.Shared/ViewModels/Settings/SettingsSystemViewModel.cs:75-115` | lively-ui | Unit test: channel switch with a fake updater. | verified |
| UI-54 | The Updates page shows the version ("(b)" for beta, a Store suffix for the Store build) with check, download and install buttons and download progress. | `Lively.UI.WinUI/Views/Pages/AppUpdateView.xaml:29-207` `Lively.UI.Shared/ViewModels/AppUpdateViewModel.cs:63-190` | lively-ui | Manual: each update state. | todo |
| UI-55 | The Updates page embeds the online changelog for the channel, themed to match, with context menu and developer tools off and popups opened in the default browser. | `Lively.UI.WinUI/Views/Pages/AppUpdateView.xaml.cs:31-93` | lively-ui, lively-player-web | Manual: open the page and click a link. | todo |
| UI-56 | Without WebView2 the Updates page shows a fallback message with an install button. | `Lively.UI.WinUI/Views/Pages/AppUpdateView.xaml.cs:31-93` | lively-ui | Manual: machine without the runtime. | todo |
| UI-57 | The About page lists contributors with attribution, licence, privacy and website links. | `Lively.UI.WinUI/Views/Pages/AboutView.xaml` `Lively.UI.Shared/ViewModels/AboutViewModel.cs` | lively-ui | Manual: click every link. | todo |
| UI-58 | The Help page links to the website, wiki, discussions, source code and common problems. | `Lively.UI.WinUI/Views/Pages/HelpView.xaml` `Lively.UI.WinUI/Views/Pages/HelpView.xaml.cs:32-40` | lively-ui | Manual: click every link. | todo |
| UI-59 | The diagnostics window (300x250, one instance) has export logs, debug log, report bug (opens the Common Problems wiki) and a grid overlay toggle. | `Lively/Views/DiagnosticMenu.xaml` `Lively/ViewModels/DiagnosticViewModel.cs` `Lively/Services/WindowService.cs:39-46` | lively-ui, lively-core | Manual: press each. | todo |
| UI-60 | The log viewer window shows the last 1000 log lines live and only one can be open. | `Lively/Views/DebugLog.xaml:9-19` `Lively/Services/WindowService.cs:29-37` | lively-ui, lively-core | Manual: open it twice. | todo |
| UI-61 | The grid overlay draws click-through tiles of `ProcessMonitorGridTileSize` over every display, red where a window covers them, refreshed every `ProcessTimerInterval`. | `Lively/Views/WindowCoverageDebugOverlay.xaml.cs:27-57` `Lively/Views/WindowCoverageDebugOverlay.xaml.cs:64-120` `Lively/Services/WindowService.cs:88-112` | lively-core | Manual: toggle it and move a window. | todo |
| UI-62 | The install splash is a 300x300 topmost window without a taskbar button, with a busy bar, fading in and out over 200 ms. | `Lively/Views/SplashWindow.xaml` `Lively/Views/SplashWindow.xaml.cs:23-51` | lively-ui, lively-core | Manual: fresh profile. | todo |
| UI-63 | The wallpaper preview window opens at about 1280x720, shows "please wait" while loading and cannot be closed until loading ends. | `Lively/Views/WallpaperPreview.xaml` `Lively/Views/WallpaperPreview.xaml.cs:48-77` `Lively/Views/WallpaperPreview.xaml.cs:103-108` | lively-core, lively-ui | Manual: preview a heavy web wallpaper. | verified |
| UI-64 | Resizing the preview window resizes the wallpaper and titles the window "WxH - title". | `Lively/Views/WallpaperPreview.xaml.cs:89-101` | lively-core, lively-ui | Manual: resize. | verified |
| UI-65 | Closing the preview window closes its player. | `Lively/Views/WallpaperPreview.xaml.cs:103-118` | lively-core | Integration test: fake player disposed. | verified |
| UI-66 | The import preview dialog limits title and author to 100 characters and description to 5000. | `Lively/Views/LibraryPreview.xaml:48-86` | lively-ui | Manual: paste long text. | todo |
| UI-67 | The import preview dialog opens topmost, centred over the UI when visible, else on screen, with taskbar progress during capture. | `Lively/Services/WindowService.cs:58-86` `Lively/Views/LibraryPreview.xaml:24-29` | lively-ui, lively-core | Manual: import with the UI open and hidden. | todo |
| UI-68 | The message, confirm, text-input, wait and progress dialogs used by the flows above show the upstream titles and buttons. | `Lively.UI.WinUI/Services/DialogService.cs:66-128` `Lively.UI.WinUI/Services/DialogService.cs:450-516` | lively-ui | Manual: trigger each from its flow. | todo |

## Packaged (MSIX) build (PKG)

Behaviours that differ when the process has a package identity. Related rows: START (exclusive screensaver), TRAY (no update item), TYPE (program wallpapers), UPD (no update check or channel switch).

| ID | Behaviour | Upstream source | Target crate | How to verify | Status |
|---|---|---|---|---|---|
| PKG-01 | Packaged mode is detected from the process package identity (`GetCurrentPackageFullName` not returning `APPMODEL_ERROR_NO_PACKAGE`). | `Lively.Common/Helpers/PackageUtil.cs:22` `Lively.Common/Helpers/PackageUtil.cs:83-91` | lively-common | Unit test: injected result codes. | verified |
| PKG-02 | The package identity is `12030rocksdanister.LivelyWallpaper` with full trust, minimum Windows 10.0.17763, so the Store build upgrades in place with its data. | `Lively.UI.WinUI/Package.appxmanifest` | installer (no crate) | Manual: inspect the built manifest and upgrade a Store install. | todo |
| PKG-03 | Paths given to processes outside the package are resolved to the real location under `Packages\<family>\LocalCache\Local\Lively Wallpaper` when virtualised. | `Lively.Common/Helpers/PackageUtil.cs:40-81` `Lively.Common/Helpers/PackageUtil.cs:93-114` | lively-common | Manual: packaged build, web wallpaper and desktop picture. | todo |
| PKG-04 | An unpackaged path lookup returns the same path when it exists and fails with "not found" when it does not. | `Lively.Common/Helpers/PackageUtil.cs:57-65` | lively-common | Unit test: temp directory. | verified |
| PKG-05 | WebView2 user-data and temporary folders are redirected to the resolved package path. | `Lively/Factories/WebView2UserDataFactory.cs:31-44` `Lively/Factories/WebView2UserDataFactory.cs:53-64` | lively-core, lively-player-web | Manual: packaged build on Windows 10 22H2. | todo |
| PKG-06 | Startup registration uses the `AppStartup` startup task (disabled by default): enabling asks Windows for consent, and a user or policy disable is left alone. | `Lively/Helpers/WindowsStartup.cs:17-20` `Lively/Helpers/WindowsStartup.cs:55-93` `Lively.UI.WinUI/Package.appxmanifest` | lively-core | Unit test: state table; M: packaged build. | todo |
| PKG-07 | The core starts the UI executable from the packaged layout (parent directory) instead of `plugins\UI`. | `Lively/Services/RunnerService.cs:35-44` | lively-core | Unit test: path function for both modes. | verified |
| PKG-08 | "Open folder" in the UI uses the Windows launcher on the resolved path so Explorer shows the real folder. | `Lively.UI.WinUI/Services/FileService.cs:100-118` | lively-ui | Manual: packaged build, "show on disk". | todo |
| PKG-09 | The app does not try to install WebView2 when packaged; the install call reports failure. | `Lively.UI.Shared/Helpers/WebViewUtil.cs:30-33` | lively-ui | Unit test: packaged flag. | verified |
| PKG-10 | The Updates page of the Store build opens the Store product page `9NTM2QC6QWS7` instead of downloading. | `Lively.UI.WinUI/Views/Pages/AppUpdateView.xaml.cs` `Lively.UI.Shared/ViewModels/AppUpdateViewModel.cs:57` | lively-ui | Manual: packaged build, press the button. | todo |

## Installer (INST)

`src/installer/Script_x64.iss` is current. `Script.iss` is the older x86 script (version 2.0.7.2).

| ID | Behaviour | Upstream source | Target crate | How to verify | Status |
|---|---|---|---|---|---|
| INST-01 | Setup installs per user by default without elevation, and offers an all-users install, into `{autopf}\Lively Wallpaper`. | `src/installer/Script_x64.iss:28-35` | installer (no crate) | Manual: run both modes. | todo |
| INST-02 | Setup refuses Windows older than 10.0.18362. | `src/installer/Script_x64.iss:44-46` | installer (no crate) | Manual: inspect the minimum version. | todo |
| INST-03 | Setup and uninstall will not proceed while the app's single-instance mutex `LIVELY:DESKTOPWALLPAPERSYSTEM` exists. | `src/installer/Script_x64.iss:42-43` | installer (no crate), lively-core | Manual: run setup with Lively running. | todo |
| INST-04 | Setup keeps upstream AppId `{E3E43E1B-DEC8-44BF-84A6-243DBA3F2CB1}`, so it upgrades an existing upstream install. | `src/installer/Script_x64.iss:20` | installer (no crate) | Manual: install over upstream 2.2.1 in a VM. | verified |
| INST-05 | Before installing files, a previous install (found under HKLM or HKCU, 64 or 32 bit) is uninstalled silently, keeping user data. | `src/installer/Script_x64.iss:170-243` | installer (no crate) | Manual: upgrade and check no stale files and the library is intact. | verified |
| INST-06 | The wizard shows a welcome page, has no program-group page, uses the Lively icons and images, and shows the licence page for English. | `src/installer/Script_x64.iss:30` `src/installer/Script_x64.iss:37-54` `src/installer/License/License.txt` | installer (no crate) | Manual: walk the wizard. | todo |
| INST-07 | The installer is offered in the same languages as upstream. | `src/installer/Script_x64.iss:53-83` `src/installer/Languages/Arabic.isl` | installer (no crate) | Unit test: compare the language list; M: pick two. | todo |
| INST-08 | A desktop icon is offered as a task and a Start menu entry is always created. | `src/installer/Script_x64.iss:85-86` `src/installer/Script_x64.iss:104-106` | installer (no crate) | Manual: install with and without the task. | todo |
| INST-09 | Setup writes the HKCU Run value `Lively` with the quoted exe path, and uninstall removes it. | `src/installer/Script_x64.iss:88-90` | installer (no crate) | Manual: check the registry in a VM. | verified |
| INST-10 | Setup offers to launch the app at the end unless `/NOAUTOLAUNCH` is passed. | `src/installer/Script_x64.iss:109` `src/installer/Script_x64.iss:281-297` | installer (no crate) | Manual: silent install with and without the switch. | todo |
| INST-11 | A silent run with `/SILENT /CLOSEAPPLICATIONS /RESTARTAPPLICATIONS` (as used by channel switching) installs without prompts and waits for the app to exit. | `Lively/RPC/AppUpdateServer.cs:105-110` | installer (no crate), lively-core | Manual: run while the app is quitting. | todo |
| INST-12 | The output file is `lively_installer.exe`. | `src/installer/Script_x64.iss:36` | installer (no crate) | Manual: build output; the updater must find the asset. | todo |
| INST-13 | Runtimes the app needs are installed by setup so that a clean Windows 10 1903 machine runs it with no manual download. | `src/installer/Script_x64.iss:94-103` `src/installer/Script_x64.iss:111-113` `src/installer/Script_x64.iss:146-149` `src/installer/Script_x64.iss:271-279` | installer (no crate) | Manual: clean VM install and set each wallpaper type. | todo |
| INST-14 | The payload includes the app, its player and UI plugins and the bundled wallpapers and themes. | `src/installer/Script_x64.iss:99-100` `Lively/AppInitializer.cs:100-115` | installer (no crate) | Manual: list installed files. | verified |
| INST-15 | Uninstall offers to close a running app and then kills `Lively.exe`. | `src/installer/Script_x64.iss:250-264` | installer (no crate) | Manual: uninstall while running. | verified |
| INST-16 | After uninstall the user is asked whether to delete `%LOCALAPPDATA%\Lively Wallpaper`, defaulting to No (also when silent); the question is localised for English, Russian, Spanish, Chinese and Korean. | `src/installer/Script_x64.iss:10-15` `src/installer/Script_x64.iss:152-168` | installer (no crate) | Manual: uninstall interactively and silently. | todo |

## Declared upstream but not implemented

Parity does not require building these. Paths are relative to `src/Lively/`.

| What | Where | What upstream really does |
|---|---|---|
| `app --restart` | `Lively/Commandline/CommandHandler.cs:127-130` | Parsed, then an empty TODO. |
| App music exclusion list | `Lively.UI.Shared/ViewModels/Settings/SettingsWallpaperViewModel.cs:397-447` | The UI edits and saves `MusicAppExclusionRules.json`; no other code reads it, so nothing is excluded. |
| App rules `ignore` and `kill` | `Lively/Core/Suspend/Playback.cs:439-445` | Both mean "do nothing"; only `pause` works. |
| Taskbar theme `color` | `Lively/Services/TranslucentTBService.cs:104-106` | TODO, no change. |
| Screensaver apply mode `dwmThumbnail` | `Lively/Services/ScreensaverService.cs:35` | `Mode` is fixed to `process`, so the DWM thumbnail path never runs. |
| Pausing program (exe) wallpapers | `Lively/Core/Wallpapers/ExtPrograms.cs:94-135` | `Pause` and `Play` bodies are commented out. |
| External VLC controls | `Lively/Core/Wallpapers/VideoVlcPlayer.cs` | Pause, volume, mute, seek, properties and screenshot do nothing or are unsupported. |
| Deprecated video players `libmpv`, `libmpvExt`, `libvlc` | `Lively/Factories/WallpaperPluginFactory.cs` | Selecting one throws a "deprecated" error. |
| Mouse wheel forwarding | `Lively/Views/WindowMsg/RawInputMsgWindow.xaml.cs:123-151` | Commented out. |
| `SubscribeUpdateWallpaper` RPC | `Lively.Grpc.Common/Proto/wallpaper.proto:15` | Marked deprecated. |
| `AudioPauseAlgorithm`, `WeatherSettingsPath` | `Lively.Models/Enums/AudioPauseAlgorithm.cs`, `Lively.Common/Constants.cs:24` | Declared, never used. |
| Gallery report dialog | `Lively.UI.Shared/ViewModels/Gallery/ReportWallpaperViewModel.cs` | Its menu entry is hidden and Send does nothing. |
| Gallery "copy link", account export, featured page | gallery view models and views | Copy link is always disabled, export only prints to debug output, the featured page is empty and its navigation is disabled. |
| Gallery sign-in and upload | `GalleryLoginViewModel.cs`, `ShareWallpaperViewModel.cs` | Available in debug builds only. |
| Account buttons | `Lively.UI.WinUI/Views/MainWindow.xaml:212-290` | Collapsed. |
| "Screensaver plugin" notice | `ScreensaverLayoutViewModel.cs:51-57` | Forced off. |
| `AddWallpaperDataView` and its view model | `Lively.UI.WinUI/Views/Pages/`, `Lively.UI.Shared/ViewModels/` | Registered, never shown. |
| `TransparentWindow` | `Lively/Views/TransparentWindow.xaml` | Never created. |
| Theme "Edit" menu item, debug port number box | `AppThemeView.xaml`, `SettingsWallpaperView.xaml` | Collapsed. |
| 21 `Settings.json` fields that nothing reads | see the SET table | `GenerateTile`, `LivelyZipGenerate`, `WaterMarkTile`, `LiveTile`, `ScalerVideo`, `ScalerGif`, `IgnoreUpdateTag`, `SafeShutdown`, `IsRestart`, `TileSize`, `DisplayIdentification`, `MultiFileAutoImport`, `ExtractStreamMetaData`, `StreamQuality`, `DebugMenu`, `IsBetaOptIn`, `LockScreenAutoWallpaper`, `ScreensaverOledWarning`, `ScreensaverEmptyScreenShowBlack`, `KeepAwakeUI`, `IsScreensaverPluginNotify`. Keep them so files round-trip. |

## Cannot be reproduced in Rust on Windows as it is

| Upstream | Problem | Closest alternative |
|---|---|---|
| IPC over `GrpcDotNetNamedPipes` | That library frames calls in its own way rather than as gRPC over HTTP/2 (library behaviour, not checked against its source here). `crates/lively-ipc` uses tonic over a current-user pipe, so the `.proto` messages match but upstream .NET clients cannot connect. | Keep the schema and the CLI as the public interface. If third-party clients matter, implement the upstream framing as a second listener. |
| Windows 7 layering branch (DESK-06) | Since Rust 1.78 the normal `windows-msvc` targets need Windows 10; Windows 7 needs the tier 3 `*-win7-windows-msvc` targets. The upstream installer also requires 10.0.18362. | Target Windows 10 and later; keep the branch only if a Windows 7 build is wanted. |
| CefSharp web engine | The architecture has one WebView2 host; CEF-only behaviour (its cache layout, log file, popup handling) does not exist there. | Accept `WebBrowser=cef` and run those pages in WebView2. |
| WinUI 3 and WPF interface | Controls, Mica and acrylic, teaching tips, info bars and content dialogs are framework features. | Slint Fluent widgets, DWM system backdrop attributes, hand-built tips and dialogs. Compare by behaviour, not pixels. |
| WinForms tray menu renderer | No WinForms. | Native or owner-drawn Win32 menu following the app theme. |
| `NPSMLib` now-playing | A .NET wrapper over an undocumented Windows component. | WinRT `GlobalSystemMediaTransportControlsSessionManager`; check artwork and source-app fields against upstream. |
| `Magick.NET` GIF and image processing | .NET binding. | The `image` and `gif` crates. Output is visually equivalent, not byte-identical. |
| Store (MSIX) identity `12030rocksdanister.LivelyWallpaper` | Only the upstream publisher can sign an update for it. | A fork ships its own identity and cannot upgrade a Store install in place. PKG rows that depend on the identity need the maintainer's decision. |
| Upstream gallery service and sign-in | The server and the OAuth client registrations belong to upstream. | Keep the client compatible; a fork needs permission or its own service. |

## Upstream bugs not to copy

| Bug | Where (`src/Lively/`) | Behaviour wanted |
|---|---|---|
| Watchdog kills UI processes globally by name and reopens tracked PIDs after the parent dies. | `Lively.Utility.Watchdog/Program.cs:57-75` | Retain original process handles; scope automatic UI cleanup to the original core's installation and children. Explicitly tracked UI handles are also cleaned. |
| The system-information message is constructed with type `cmd_reload` instead of `lsp_perfcntr`. | `Lively.Models/Message/LivelySystemInformation.cs:10` | Send `lsp_perfcntr`. |
| Reload does nothing in the WebView2 player (body commented out). | `Lively.Player.WebView2/Form1.cs:491-505` | Reload the page. |
| Zip extraction joins entry names to the output folder without checking them, including imported wallpaper archives. | `Lively.Common/Helpers/Archive/ZipExtract.cs:40-66` | Reject entries that escape the folder. |
| Gallery API, including its tokens, goes over plain HTTP. | `Lively.UI.WinUI/App.xaml.cs:148` | Use HTTPS. |
| `setwp` accepts any folder whose parent path merely contains the library path. | `Lively/Commandline/CommandHandler.cs:241` | Compare path components. |
| `setprop` without `=` throws, and a value containing `=` is cut off. | `Lively/Commandline/CommandHandler.cs:381-382` | Split once; report a missing `=`. |
| `app --shutdown false` still quits. | `Lively/Commandline/CommandHandler.cs:122-125` | Honour the value. |
| Screenshot path check is case-sensitive, so `a.JPG` becomes `a.JPG.jpg`. | `Lively/Commandline/CommandHandler.cs:514-517` | Compare ignoring case. |
| A remote session that already exists at startup is not detected. | `Lively/Core/Suspend/Playback.cs:83-94` | Query the session at start. |
| The foreground pause algorithm ignores the per-display audio selection. | `Lively/Core/Suspend/Playback.cs:220` | Apply the selection in every algorithm. |
| The WorkerW destroy hook is not attached to the new WorkerW. | `Lively/Core/WinDesktopCore.cs:249-280` | Re-hook after each desktop setup. |
| mpv "uniform fill" leaves `panscan` set when switching to fill or none. | `Lively/Core/Wallpapers/VideoMpvPlayer.cs:469-497` | Reset it for every scaler. |
| Saving properties drops slider `tick`, which is marked ignored. | `Lively.Models/LivelyControls/SliderModel.cs:7-8` | Keep unknown and existing fields. |
| Property changes reach disk only when the panel closes. | `Lively.UI.Shared/ViewModels/CustomiseWallpaperViewModel.cs:224-235` | Save as they change, so a crash loses nothing. |
| Corrupt settings are silently replaced by defaults. | `Lively/Services/UserSettingsService.cs:84-95` | Keep a copy of the bad file. |
| `--trayWidget` with nothing customisable shows no window and never shuts the UI down. | `Lively.UI.WinUI/App.xaml.cs:88-114` | Exit. |
| Moving the library hides copy errors and ignores failed deletes. | `Lively.UI.Shared/ViewModels/Settings/SettingsGeneralViewModel.cs:292-325` | Report both. |
| The folder picker does not work when elevated, unlike the file pickers. | `Lively.UI.WinUI/Services/FileService.cs:89-97` | Fall back to the Win32 dialog. |
| Re-capturing a preview deletes the old thumbnail and clip before the new ones exist. | `Lively/ViewModels/LibraryPreviewViewModel.cs:74-91` | Replace only after success. |
| Depth output is divided by zero when the map is flat. | `Lively.ML/DepthEstimate/MiDaS.cs:73-81` | Return a flat map. |
| The "Dynamic" theme screenshot is taken from the first running wallpaper, not the primary display's. | `Lively.UI.Shared/ViewModels/MainViewModel.cs:457-482` | Capture the primary display's wallpaper. |
