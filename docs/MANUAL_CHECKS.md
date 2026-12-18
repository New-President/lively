# Manual parity checks

Run one session at a time. Allow 10–15 minutes after preparing its files and build. The row IDs refer to [PARITY.md](PARITY.md). Record what you saw for each row. If a control, fixture or build is missing, record the row as blocked.

## Test setup

Stage the Rust build using [RUST_BUILD.md](RUST_BUILD.md). Use copies of sample media and wallpapers. For an isolated session, run the following from the repository root in PowerShell 7.2 or later. Set `$package` to the staged Rust directory. The launcher prints the private profile and pipe and retains the profile for inspection. It opens wallpaper windows without attaching to Explorer.

~~~powershell
pwsh -File scripts/run-isolated.ps1 -PackageDirectory $package -ShowUi
~~~

To reopen just the UI against the same isolated core, set the following in a second PowerShell window. Use the profile and pipe printed by the launcher.

~~~powershell
$env:LIVELY_DATA_DIR = $profile
$env:LIVELY_UI_TEST_PIPE = $pipe
$env:LIVELY_UI_TEST_LIBRARY = Join-Path $profile 'Library/wallpapers'
& (Join-Path $package 'Lively.UI.exe')
~~~

Use the Rust build in every session. For the labelled desktop, shell and installer sessions, use a disposable Windows account or VM with its own default Rust profile. The isolated launcher suppresses the tray and Windows integration. Launch the staged Rust core normally for those checks. Take a VM snapshot before installation or system changes. Use upstream Lively only when the session explicitly calls for an upgrade, and only on the separate test machine or VM. Restore the test machine's settings or snapshot after the session.

## 1. Main window and navigation

Prepare an isolated Rust profile with two library items with different titles. Use 100% scaling for the size checks.

1. **UI-01** Open the main window and drag its borders inward. It opens at 875 × 875 and stops shrinking at 700 × 700.
2. **UI-02** Drag, minimise, maximise and close using the title bar. The custom title bar and Mica backdrop are visible, and each action works.
3. **UI-03** Move and resize the UI, close it and reopen it against the same core. It returns to the saved position and size.
4. **UI-04** Visit Library, Gallery and Updates. Open Settings and visit General, Performance, Wallpaper, Screensaver and System. Back returns to the main navigation.
5. **UI-06, UI-07** Open Add Wallpaper, Control Panel, Settings and the overflow menu at the bottom. The overflow has Theme, Help and About, and the footer has no account or sign-in control.
6. **UI-08** Enter part of a title in Library search and switch pages. Only the matching library titles remain, and the search placeholder changes with the page.

## 2. First run and the control-panel tip

Prepare an isolated Rust run with bundled content staged and a fresh profile.

1. **FIRST-01, UI-62** Start the core and watch while it installs the bundle. A topmost 300 × 300 splash shows a busy bar with no taskbar button and fades in and out over about 200 ms each.
2. **UI-10** Apply a wallpaper for the first time. Apply another and reopen the UI. The tip points to the Control Panel button on the first apply and stays dismissed thereafter.
3. **UI-16** Close the main window on its first run. The tray help appears for four seconds before the window exits, and `IsFirstRun` is cleared in the private settings.

## 3. General settings

Prepare an isolated Rust profile with a library tile that has an animated preview. Create a second empty wallpaper folder under the test profile.

1. **UI-35** Open Settings > General. Change the startup, tray visibility, animation, theme, language, audio and wallpaper-folder choices, then reopen the UI. The saved selections reappear.
2. **UI-36** Hover the animated tile, turn UI animations off and hover again. `UIMode` is Lite and the hover animation stops.
3. **L10N-04** While the UI is open, select Japanese and then switch back. Page names, the search placeholder and the current page update immediately in both directions.
4. **L10N-09** Click the translation-help link on General. The browser opens the translation help page.

## 4. Right-to-left languages

Prepare an isolated Rust profile with one wallpaper. Keep the General language picker accessible.

1. **L10N-08** Select Arabic, Persian and Hebrew in turn. Read each main and Settings page in each language. Letters join correctly, mixed-direction text reads in the correct order, and the window keeps its existing layout.

## 5. Appearance backgrounds

Prepare an isolated Rust profile, one bright picture, one dark picture and two wallpapers with distinct preview images.

1. **THEME-09, THEME-15** In Appearance, add and select the bright and dark pictures in turn. Each picture appears immediately behind a translucent overlay, text remains readable, and the profile saves the custom background kind and folder.
2. **THEME-12** Open the menus on a user theme and a built-in theme. Open Folder on the user theme shows its folder in Explorer. Built-in themes offer neither opening nor deletion.
3. **THEME-13** Click the accent-colour link. Windows opens its Colors settings.
4. **SET-75** Select the custom theme, close the UI and reopen it with the same profile. The theme returns and `ApplicationThemeBackgroundPath` names its folder.
5. **SET-76, THEME-14** Select Default, Dynamic and a custom theme. Also load a copy of the profile with the legacy `default_acrylic` value. Default shows plain Mica, the legacy value has no background picture, Dynamic follows the wallpaper, and Custom uses the selected picture.
6. **THEME-19** Leave Dynamic selected and apply each wallpaper, then reopen the UI. The background changes with the running wallpaper and is already applied when the UI reopens.

## 6. Performance settings and app picker

Prepare an isolated Rust profile. Open two ordinary desktop apps with visible windows and have a test executable ready.

1. **UI-40** Change the battery, power-saving, remote-desktop, lock-screen restart, per-display or all, and pause-algorithm choices on Performance. Open the wiki link. The profile saves each choice and the link opens the performance wiki.
2. **UI-42** Open the app picker from the app rules. Running non-UWP apps with visible main windows appear in name order with their icons.
3. **UI-43** Use Browse to pick the test executable. The executable appears as the app selected for the rule.

## 7. Wallpaper settings

Prepare an isolated Rust profile with a local web wallpaper and a default audio output.

1. **UI-44** Change desktop picture and fit, input mode, video player, hardware decoding, colour management, web player, visualizer device and app music exclusion. The corresponding saved fields change in the profile.
2. **UI-45** Select Keyboard input and then Off. Keyboard shows the notice about hidden desktop icons, and Off clears it.
3. **UI-47** With a web wallpaper running, toggle disk cache. Click the restart button on the bar. The restart-required bar scrolls into view, and the web wallpaper reloads when pressed.
4. **UI-48** Open the visualizer audio device list. The first entry says Default with the current device name, followed by outputs with their icons.

## 8. Control panel and screensaver settings

Prepare an isolated Rust profile and two test wallpapers. Keep the Windows screensaver selection unchanged here.

1. **UI-27** Open Control Panel. Switch between Wallpaper and Screensaver and open a customisable wallpaper's inner settings. The two tabs are present and Back returns from the customise page.
2. **UI-14, UI-28** Start adding a screensaver wallpaper from Control Panel, then cancel. The panel hides while a selection-only bar is shown, and the panel returns afterwards.
3. **SCR-32** Set the screensaver to use the running wallpaper and leave its tab open. Apply a different wallpaper to the test display. The tile updates to the new screensaver preview. Repeat during the display hotplug session to check that the tiles also follow the display list.
4. **UI-50** Open Settings > Screensaver. Check Off and the 1, 2, 3, 5, 10, 15, 20, 25, 30, 45, 60 and 120 minute choices. Toggle lock and fade-in, change volume and press the Windows settings button. The controls retain their values and the Windows screensaver dialog opens.

## 9. Import routes and file types

Prepare an isolated Rust profile, a working web URL, a PNG, two playable clips, an unsupported file and a valid wallpaper ZIP over 10 MiB.

1. **LIB-12** Open Add Wallpaper. Drop a URL, one file and several files in separate attempts. Open the picker and try multi-select and its type filters. Try the URL box and Create. Each route accepts its input and opens the matching import or creation flow.
2. **LIB-15** Repeat the drops on the Library page, including the unsupported file. A URL and a single file are added and applied, several files start bulk import, and a bad input opens an error dialog.
3. **LIB-17** Import the PNG by itself. A choice offers to open the picture as it is or create a depth wallpaper.
4. **LIB-20** Import the large ZIP. The file name and a progress indicator are visible during import.

## 10. Project import and common dialogs

Prepare a fresh isolated Rust profile, a harmless executable, a self-contained HTML project with files in multiple folders, an invalid wallpaper and a fake release feed that holds the channel switch open.

1. **LIB-23** Import the executable and enter arguments. The prompt allows optional text, and the saved wallpaper metadata has those values in `Arguments`.
2. **LIB-24** Import the HTML project as a wallpaper. The confirmation shows a folder tree two levels deep before copying the project.
3. **UI-18** While the project confirmation is open, click the main window's Close button. The dialog and the main window stay open.
4. **UI-68** Try the bad import, project confirmation and executable arguments. The dialogs show “Error” with OK, “Confirm project structure?” with Yes and No, and “Launch Options” with OK. Cancel the release-channel switch while the fake feed is waiting, then close the fresh UI. The progress dialog says “Please wait” with Cancel, and the tray help says “Please wait” and counts down to OK.

## 11. Import preview and capture

Prepare an isolated Rust profile and a test video long enough to observe preview capture. Have text longer than 100 and 5,000 characters ready.

1. **LIB-27** Import the video. The preview shows the wallpaper and editable title, description, author and website before adding it.
2. **UI-66** Paste long text into title, author and description. Title and author stop at 100 characters and description stops at 5,000.
3. **UI-67** Import with the UI visible and again while it is hidden. The preview is topmost, centred over the visible UI or centred on screen when hidden, and shows taskbar progress while capturing.
4. **LIB-38** Start the capture and try to drag, resize, cancel and close. Progress remains visible, and the window stays in place until capture ends.
5. **LIB-39** Open a fresh preview and press Esc before capture. The preview closes and the import is cancelled.

## 12. Library menu and export

Prepare an isolated Rust profile with a customisable file-based wallpaper, a URL or stream wallpaper, an external item, a non-customisable item and a download in progress.

1. **LIB-41** Open the Library tile menu by right-clicking and by using More. It has About, Set as Wallpaper, Preview, Customise, Show on Disk, Share, Delete and Edit. Customise is disabled without properties and the downloading tile has no menu.
2. **LIB-46** Choose Show on Disk on a local item and a URL or stream item. Explorer selects the local file and opens the URL or stream item's folder.
3. **LIB-47** Open About for an imported item and an external item. Both show title, description, type, author and source link. The installed item also shows the folder size.
4. **GAL-21, LIB-53** Open Share and export a ZIP. The item is shown, Export ZIP is enabled, Upload and Copy Link are disabled, and Explorer opens with the exported ZIP selected.

## 13. Standalone wallpaper preview

Prepare an isolated Rust profile with a web wallpaper that takes a few seconds to load and a fixture that uses a DWM thumbnail preview.

1. **RPC-14, LIB-45** Open Preview from the library tile menu while the main UI is visible. A separate preview window shows the chosen item centred over the UI.
2. **UI-63, UI-64** Preview the slow wallpaper. Try to close it while it loads, then resize it. The roughly 1280 × 720 window shows “Please wait” and stays open during loading. After loading, the wallpaper resizes with the window and the title reads `WxH - title`.
3. **PIC-03** Open the DWM thumbnail preview and change the source window. The preview updates live, and Task Manager shows no second wallpaper player for it.

## 14. Wallpaper property controls

Prepare an isolated Rust profile with a running web wallpaper. Give it controls with help text, a wrapping textbox, a slider with a visible effect, a colour picker and a folder dropdown containing a PNG and a video.

1. **UI-26, PROP-02** Open Customise for a wallpaper whose title exceeds 35 characters. Hover each control. The dialog title uses the first 35 characters followed by an ellipsis, and each tooltip matches that control's help text.
2. **PROP-08, PROP-21** Paste long text and drag the slider. The text wraps and scrolls, and the wallpaper responds while the slider is still moving.
3. **PROP-28** Open the colour control. The picker offers a spectrum, sliders, channel values and hex input, with no alpha control.
4. **PROP-29** Use the eyedropper over another app. Select a colour once and repeat with a cancel key or another mouse button. The cursor label shows `rgb(r, g, b)`, left click selects, and cancelling leaves both the colour and the window underneath untouched.
5. **PROP-31** Open the folder dropdown. Both names are listed, the PNG uses its image, and the video uses a shell thumbnail cached under `temp\folderDropdown\<wallpaper folder>` in the test profile.

## 15. Invalid wallpaper properties

Prepare an isolated Rust profile with two local web wallpapers. Give one a `LivelyProperties.json` containing a control with type `foo` and the other an empty object `{}`.

1. **PROP-12** Open Customise for the unknown-type file. The whole panel shows the parse error and a link to the Common Problems wiki.
2. **PROP-13** Open Customise for the empty file. The panel says “No control(s) defined.” and links to the interaction guide.

## 16. Website and video wallpapers

Prepare an isolated Rust profile with WebView2, a plain website URL, a Shadertoy view URL and a short YouTube video with audio and embedding enabled.

1. **TYPE-07** Add the plain site as a URL wallpaper and apply it. The web player shows that address directly.
2. **WEB-03** Apply the Shadertoy URL. The shader runs embedded, muted and with its GUI hidden.
3. **WEB-04** Apply the YouTube URL and let the video finish. The embedded video autoplays, loops without controls and loads without a referrer error.
4. **WEB-17** Pause wallpapers while the video is audible. Its animation and audio pause together.

## 17. Web debugging and CEF pop-ups

Prepare an isolated Rust profile with WebView2, an unused local debug port, a browser and a test page that calls `window.open` for a distinct local page.

1. **WEB-12, SET-46** Set `WebDebugPort` in the test profile, restart the web wallpaper and connect the browser debugger. The configured endpoint lists the wallpaper page and lets you inspect it.
2. **WEB-31** Choose `cef` for the web player and apply the pop-up test page. The destination loads in the same wallpaper view.

## 18. System media and now playing

Prepare an isolated Rust profile. Use a now-playing wallpaper that shows title and artist, a separate media player with two tracks and different cover art, and a video page wallpaper.

1. **NP-01** Play the first track and skip to the second. The wallpaper updates the title, artist and artwork to match the current session.
2. **NP-03** Close the last media player session. The wallpaper clears the track and receives a null track.
3. **WEB-06** Apply the video page wallpaper and restart the music player. Press the keyboard media commands. The separate player responds and the wallpaper does not take over the keys.

## 19. Updates and closing during downloads

Prepare an isolated Rust profile with a test build connected to a fake update feed. Have responses for current, available and error states and a slow dummy download. Prepare a slow test wallpaper download as well.

1. **UI-54** Open Updates and check with each feed response. Start the available download and let the dummy file finish. The page shows the version, the beta or Store label where applicable, state changes, download progress and the Install action after the file is ready.
2. **UI-55** Open the channel's changelog. Click a link that opens a new window, right-click the page and try its browser developer tools shortcut. The changelog matches the app palette and channel, the link opens in the default browser and the embedded page has no browser menu or developer tools.
3. **UI-17** Close the main window during an update download. Choose Wait, then close it again and confirm cancellation. It prompts before closing, Wait keeps the download running, and confirmation cancels it and closes the UI.
4. **LIB-56** Repeat while a wallpaper is downloading. Wait leaves the window and download running, and confirmation cancels the download and closes the UI.

## 20. Gallery sign-in error

Prepare an isolated Rust profile and a test Gallery sign-in account or a test endpoint that returns a denied sign-in.

1. **GAL-10** Start Gallery sign-in and deny access. An error dialog shows the failure and offers Close.

## 21. Depth wallpaper creation

Prepare an isolated Rust profile, compatible ONNX Runtime, a test photo and the MiDaS model package including its wallpaper template. Start with the model missing. Use a test connection that can be taken offline independently.

1. **ML-02** Start downloading the model and cancel. Retry while offline. Cancellation stops the download and the error state links to the wiki.
2. **ML-07** Restore connectivity and complete the model download, or stage the model and template in the private profile. Start depth creation. The input and then depth preview appear, the buttons are disabled while inference runs, and the completed wallpaper is added and applied in the test run.

## 22. Logs and help

Prepare an isolated Rust profile with more than 1,000 test log lines and a test build that can trigger a UI panic.

1. **UI-51, UI-60** Press Settings > System > Debug twice. One log viewer opens and shows the most recent 1,000 lines at most, with new lines appearing live.
2. **UI-52** Export logs to a test folder and open the archive. Its name follows `lively_log_yyyyMMdd_HHmmss.zip` and the contents open.
3. **UI-57** Open About and follow the attribution, licence, privacy and website links. Contributors are listed and each link opens its named target.
4. **UI-58** Open Help and follow the website, wiki, discussions, source and Common Problems links. Each opens its named target.
5. **UI-23** Trigger the test UI panic and read the isolated UI log. It records the unhandled failure.

## Sessions requiring a separate test environment or hardware

### 23. Core startup errors — separate machine or VM

Prepare a separate Windows test machine or VM with a disposable Rust profile and a fault-injection build. Keep a spare copy of the staged UI executable.

1. **START-04** Use the test fixture to hold the single-instance mutex with no pipe server, then launch the test core. The error box says “Failed to communicate with Core.”
2. **START-11** Make the disposable profile's data folder unwritable and launch the test core. A startup error box shows the error and the core exits.
3. **DESK-09** Start the fault-injection core with desktop-layer setup forced to fail, then open its UI. The core reports that it is uninitialised and the UI shows the WorkerW setup error.
4. **RUN-06** Restore the normal test build. Rename the staged `Lively.UI.exe` copy, launch the core and ask it to open the UI. An error box contains the launch exception.

### 24. Elevated core and UI — separate machine or VM

Prepare a separate Windows test machine or VM, a disposable Rust profile and an administrator test account.

1. **RUN-07** Start the staged core as administrator and open its log. It warns that the UI may not work in an elevated run.
2. **LIB-14** Open the elevated UI and go to Add Wallpaper. It warns that drag and drop is unavailable and opens the classic Win32 file dialog when you browse.

### 25. Tray menu basics — separate machine or VM

Prepare a normal Rust run with a disposable profile and a running wallpaper. Open the Windows notification-area overflow if it contains the test icon.

1. **TRAY-01, TRAY-02** Hover the tray icon, then double-click. The tooltip reads “Lively Wallpaper” and the UI opens.
2. **TRAY-03, SET-42** In General, toggle tray visibility off and on. `SysTrayIcon` defaults to true and the icon disappears and returns immediately.
3. **TRAY-04** Right-click the icon. Read Open Lively, a separator, Close wallpapers, Pause wallpapers, Change wallpaper, Customise wallpaper, a separator and the update item, a separator, Report bug, then a separator and Exit.
4. **TRAY-05** Choose Open Lively with the UI closed and repeat with it open. The main window opens or comes to the foreground.
5. **TRAY-08** From the staged package run `Lively.exe app --play false`, then repeat with `true`. On false, Pause wallpapers is checked and the tray icon is grey. On true, the check clears and the regular icon returns.

### 26. Tray customisation, import and errors — separate machine with two monitors or equivalent VM

Prepare a normal Rust run with a disposable profile, a scaled primary display, a second display, a customisable wallpaper on each and a clip for import. Import a separate file-backed wallpaper, keep a copy and remove only its test source file.

1. **TRAY-13, PROP-37** Use tray Customise first with the main UI closed, then with it already open. Repeat with only the second display's wallpaper customisable. The widget shows the primary wallpaper's controls or the first customisable wallpaper's controls. It sits at the primary work area's bottom right, 375 DIP wide and three quarters of its height. Closing it ends a UI process launched just for the widget.
2. **LIB-29** Import the clip and watch the tray and UI during preview. Both show their busy state until preview ends.
3. **START-15** Try to apply the wallpaper with the missing file with the UI closed, then with it open. A tray balloon titled “Error” appears for four seconds only when the UI is closed.

### 27. Tray diagnostics and display overlay — separate machine or VM with two displays

Prepare a normal Rust run with a disposable profile, two displays, a test window you can move and an empty folder for exported logs.

1. **TRAY-20** Choose Report bug from the tray twice. One diagnostic window opens and the second action brings it forward.
2. **UI-59** In the roughly 300 × 250 window, try Export Logs, Debug Log, Report bug and the grid toggle. They open the export flow and log viewer, take you to the Common Problems wiki, and show or hide the grid.
3. **DISP-21, UI-61** Turn on the overlay. Move a window across both displays, click through the overlay and then turn it off. Every display shows tiles sized by `ProcessMonitorGridTileSize`, the tiles covered by the window go red at the configured refresh interval, clicks reach the window and the tiles disappear when disabled.

### 28. Language in the tray and library — separate machine or VM

Prepare a normal Rust run with a disposable profile and a wallpaper with translated metadata. Set the preferred Windows UI language to a different language from the regional format.

1. **L10N-05** Start with `Language` empty. Open the tray menu and a core window. Their language follows the Windows UI preference.
2. **SET-03, TRAY-24** Select another language in the app and reopen the tray menu. The open UI, tray labels and translated wallpaper metadata change immediately.

### 29. System, Light and Dark — separate machine or VM

Prepare a normal Rust run with a disposable profile and a web wallpaper that visibly reports `prefers-color-scheme`.

1. **THEME-01** In Appearance, choose System, Light and Dark in turn. Reopen the UI after each choice. The same choice is selected and persisted in `ApplicationTheme`.
2. **THEME-02, THEME-03** Change between Light and Dark with the UI open. The UI process restarts and uses the selected palette.
3. **START-22, TRAY-22, SET-55** Check the UI, tray menu and wallpaper in Light and Dark. Set System and switch Windows between light and dark app mode while the core stays running. Explicit modes use their chosen scheme and System follows the Windows change.

### 30. Tray update and exit — separate machine or VM

Prepare a normal Rust run with a disposable profile, a playing wallpaper and a fake release feed with a newer build. Keep the Rust UI open for exit.

1. **TRAY-17** Check the fake feed and open the tray. Click the available update item. It is enabled and opens the app's Updates page.
2. **START-25, TRAY-21, TRAY-25** Choose Exit. The main UI and wallpaper players close, the desktop refreshes, the test RPC server stops accepting connections and the tray icon disappears immediately.

### 31. Player windows, WMF and program volume — separate desktop or VM

Prepare a normal Rust run with a disposable profile, the WMF player, a PNG, a short video and a harmless program wallpaper that plays audio. Select WMF for pictures in a test package without mpv. Have a folder for the screenshot.

1. **WMF-03, PLAY-04** Apply the PNG and then the video. The picture and clip show as wallpapers without a player window flashing before attachment.
2. **WMF-04** Run `Lively.exe screenshot --file "$capture"` from the staged directory with `$capture` set to a test JPEG path. The output file opens and contains the player window's current image.
3. **APP-06** Apply the audio-playing program wallpaper and adjust wallpaper volume. The program's Windows mixer session follows the setting and its output changes audibly.

### 32. Windows wallpaper and icon changes — separate desktop or VM

Prepare a normal Rust run with a disposable profile, a known Windows background, a different PNG and a video. Use a classic Windows desktop for the close-and-redraw check.

1. **PIC-01, PIC-02** Select `winApi` for pictures, apply the PNG and close it from Lively. The selected display's Windows background changes without a player process and keeps the PNG after closing.
2. **DESK-23** Apply a video with Desktop Picture disabled, then close it. The desktop redraws to the current Windows background and no video frame remains.
3. **DESK-24, SET-57** Enable Desktop Picture, apply the video, let it load and quit the Rust app. The Windows background is a captured frame of the video.
4. **CLI-09** In a test Rust run, call `Lively.exe app --showIcons false` and then `Lively.exe app --showIcons true`. Windows desktop icons disappear and return.

### 33. Classic and raised desktop layers — Windows 10 and Windows 11 test machines or VMs

Prepare normal Rust runs with separate disposable profiles on Windows 10 and Windows 11 24H2 or later. Have a moving wallpaper, a desktop shortcut and a window-tree inspector.

1. **DESK-01** Apply the wallpaper on both systems. Motion is visible below the Windows icons on each desktop.
2. **DESK-02** On Windows 10, inspect the wallpaper window's parent. It is the WorkerW following the window that owns `SHELLDLL_DefView`.
3. **DESK-04, DESK-05** On Windows 11, inspect Progman's children and click the desktop shortcut. WorkerW is a Progman child at the bottom, the layered wallpaper sits below the icon view, and the shortcut is clickable.

### 34. Explorer, scaling and contrast — separate desktop or VM

Prepare a normal Rust run with a disposable profile and a visibly animated wallpaper. Use a raised desktop for reattachment or a classic desktop for restart. Note the player window and Explorer process ID.

1. **DESK-10** Change the Windows wallpaper or theme and watch for a WorkerW replacement. When the layer is replaced, the existing wallpaper window reattaches on the raised desktop or a new player window starts on the classic desktop.
2. **DESK-11** Restart Windows Explorer from Task Manager. With a new Explorer process ID, all the wallpapers return.
3. **DESK-12** Change display scaling without restarting Explorer and check the TaskbarCreated log and player. Explorer keeps the same process ID and the wallpaper player is unchanged.
4. **DESK-17** Enable a contrast theme and start the core. The log shows a high-contrast warning and the wallpaper feature remains available.

### 35. Windows 7 desktop layer — Windows 7 VM

Prepare a Windows 7 VM with a disposable profile, a Rust build that can run there, a test wallpaper and a window-tree inspector.

1. **DESK-06** Run the build, apply the wallpaper and inspect the desktop window tree. WorkerW is hidden and the wallpaper is parented to Progman.

### 36. Pause, unlock, logoff and watchdog — separate desktop or VM

Prepare a normal Rust run with a disposable profile, a video wallpaper using WMF, player and core logs, and access to Task Manager. Turn off forced restart on unlock for the player-crash step.

1. **PAUSE-23** Set the focused or maximised app policy to pause. Maximise a window and then restore it. The wallpaper pauses and resumes by itself.
2. **PAUSE-04, DESK-15** Lock the test session and check the player log after unlocking. Repeat after ending the owned wallpaper player in Task Manager. The log records pause on lock, and the dead wallpaper restarts about one second after unlock.
3. **START-14, PLAY-13** Log off with the video running and sign in again. The log shows the core orderly closing the player and restoring the desktop before exit, and the desktop has no leftover player window.
4. **WDOG-06** Restart the Rust run, apply the video and end only the test core in Task Manager. Its watchdog closes the player and refreshes the desktop, clearing the last frame.

### 37. Desktop mouse and keyboard — separate desktop with two displays or equivalent VM

Prepare a normal Rust run with a disposable profile, two displays, a text editor and web fixtures with parallax, key and click indicators, scrollable content and a `target="_blank"` link.

1. **INP-02** Turn on mouse input and move the cursor across a wallpaper behind the icons. Its parallax follows the cursor.
2. **INP-03, INP-06** Turn on keyboard forwarding. With the desktop focused, press and release keys on each display in Per Display and again in Span. With the editor focused, type and click there. The wallpaper under the cursor, or the spanning wallpaper, reports key down and up. Editor input reaches the editor and does not trigger wallpaper clicks or keys.
3. **INP-09** Scroll over the scrollable wallpaper. Its scroll position stays put.
4. **WEB-13** With mouse forwarding on and WebView2 selected, click the new-window link on the desktop wallpaper. The destination opens in the default browser.

### 38. Idle and fade — separate desktop or VM

Prepare a normal Rust run with a disposable profile, a visible screensaver wallpaper, a one-minute idle wait, fade-in enabled and lock-on-resume off. Use a media player that publishes a Windows media session.

1. **SCR-05** Play media through the idle threshold. Let that session end and stay idle again. The screensaver waits while the session plays and can start once it ends.
2. **SCR-16, SCR-18** Wait for the idle start without touching input. The display fades to black over about 10 seconds, the black layer fades away over about half a second as the saver appears, and the cursor is hidden.
3. **SCR-17** Repeat and move the mouse during the fade. Try a mouse button and a key on separate runs. Each input cancels the pending start and brings the desktop back.
4. **SCR-19** Start the saver and stop it with movement, a click and a key on separate starts. Each input dismisses the running saver.

### 39. Screensaver start and lock — separate desktop or VM

Prepare a normal Rust run with a disposable user who can unlock the desktop. Have an empty screensaver layout and a saved desktop wallpaper. Turn input forwarding off.

1. **SCR-09, INP-10** Start the screensaver with the layout empty and press a key. Black covers the virtual desktop and the key ends the saver even with forwarding off.
2. **SCR-21, SET-64** With the default five-second grace period, enable Lock on Resume. Stop once before the grace period and once after it. Repeat after turning the setting off. With it enabled, only the later dismissal locks the session. With it off, neither dismissal locks it.
3. **START-16** Close the test core and start `Lively.exe screensaver --showExclusive true`. Move the mouse when the saver appears. It starts without a fade or restored desktop wallpaper, and the core exits when the saver stops.

### 40. Windows screensaver preview — separate single-monitor desktop or VM

Prepare a normal Rust run with a disposable profile on a single-display test system. Register the staged Rust screensaver for that test user.

1. **SCR-24, CLI-40** Open Windows Screen Saver Settings and select the Rust Lively saver. The stub forwards `screensaver --preview <hwnd>`, and the preview box shows a small spinning Lively icon in the supplied child window. Close the settings dialog and the preview closes with it.

### 41. Standalone screensaver file — clean Windows VM

Prepare a clean Windows VM with a disposable user and the built Rust `Lively.scr`. Keep the file separate from the package.

1. **SCR2-09** Check the stub's size. Copy only that file to the VM's `System32` and try Preview from Screen Saver Settings. The stub is only a few kilobytes and Windows invokes it without a missing-runtime error.

### 42. Remote Desktop pause — two machines or a VM reachable by RDP

Prepare a test RDP host with a normal Rust run, a disposable profile, a moving wallpaper, player logs and `RemoteDesktopPause` set to Pause. Connect from a separate client.

1. **PAUSE-06** Connect to the test session by RDP, then disconnect. The player log records pause on remote connect and resume on disconnect.

### 43. Battery pause — battery-powered test laptop

Prepare a normal Rust run in a disposable account on a charged test laptop. Set `BatteryPause` to Pause and start an animated wallpaper while plugged in.

1. **PAUSE-07** Unplug the test laptop and then plug it back in. The wallpaper pauses on battery and resumes on AC.

### 44. Audio capture device — test system with two audio outputs

Prepare an isolated Rust profile, a visualizer wallpaper and two outputs with separate audio streams. Send a steady test tone to one output at a time.

1. **AUD-06, SET-82** Choose the non-default output under Wallpaper settings, then choose Default. The visualizer follows the chosen output and then the Windows default, and `VisualizerAudioDeviceId` reflects the choice.
2. **AV-03** Leave the visualizer set to Default and switch the Windows default between the two outputs. Capture resumes on the newly selected device and the visualizer follows the tone there.

### 45. Display hotplug, bounds and DPI — two monitors on a test desktop

Prepare a normal Rust run with a disposable profile, two displays that can use 100% and 150% scaling, two wallpapers with visible edges and a web page that displays `window.devicePixelRatio`. Place the secondary monitor to the left.

1. **DISP-01** Open the control panel to the Screensaver tab and unplug and reconnect the secondary monitor. The display map and screensaver previews lose that monitor and show it again after reconnection.
2. **DESK-21, DISP-05** Apply one wallpaper per display at the two scales. Both fill their own display bounds exactly, including the display left of the primary.
3. **WEB-21** Apply the pixel-ratio page on both displays and open a standalone preview. The wallpaper pages report their own display's scale, and the preview uses the normal window scale.
4. **DISP-16** Change resolution and put the secondary display on the other side in Windows settings. The existing wallpapers move and resize to the new bounds.
5. **DESK-22** Switch to Span. One wallpaper window covers the full virtual desktop.

### 46. Multi-display screensaver — two monitors on a test desktop or VM

Prepare a normal Rust run with a disposable profile, two displays and a screensaver wallpaper whose edges and content make duplication easy to see.

1. **SCR-12** Choose Span in the screensaver layout and start the saver. One window extends across both displays.
2. **SCR-13** Repeat with Duplicate. Both displays show matching copies of the wallpaper.

### 47. Display map and layout controls — three monitors on a test desktop or equivalent VM

Prepare a normal Rust run with a disposable profile and three displays. Place one above and one left of the primary. Have a customisable test wallpaper for each display.

1. **UI-29, UI-33** Open the Control Panel Wallpaper tab. Try Per Display, Span and Duplicate and use Customise and Close in each. The segmented controls change the layout, the buttons act on the selected wallpaper or arrangement, and the map is selectable only in Per Display. Span joins the displays and Duplicate overlaps them.
2. **UI-32** In Per Display, hover each display tile. The map follows the physical arrangement and shows numbers, preview images, the primary pin, names, resolutions and device IDs.
3. **UI-34** In General, set audio output to all displays. The disabled audio display map dims to 25% opacity.
4. **UI-09** Apply and close wallpapers in each arrangement and hover the Control Panel button. It shows the active count and “N active wallpapers.” The button bounces on changes outside Duplicate mode.
5. **UI-38** In General, select audio on all displays and then select one on the map. The settings retain each choice.

### 48. Which display receives a wallpaper — two monitors on a test desktop or VM

Prepare a normal Rust run with a disposable profile, two displays in Per Display mode, two library wallpapers, one test clip and a URL. Enable Ask Which Screen and start with Remember Selected Screen off.

1. **LIB-42, UI-25** Click a library tile. Check the map and Cancel, then click the second display. The chooser has Cancel, and the chosen monitor receives the wallpaper. With one display the item applies to the primary display.
2. **LIB-30** Add the clip as a single import and add the URL separately. Choose the second display each time. Each new item appears on the selected display.
3. **LIB-43, LIB-44** Enable Remember Selected Screen and select the secondary display. Click a tile and then use another tile's Set as Wallpaper menu action. They apply to the remembered display without asking and the library marks that display's wallpaper. With remember off, the menu action follows the tile's normal display choice.
4. **TRAY-06** Apply a wallpaper to both displays and choose Close Wallpapers from the tray. Both displays lose their running wallpapers.

### 49. Windows taskbar styles — Windows 10 test desktop or VM

Prepare a normal Rust run with a disposable profile on Windows 10. Use a high-contrast background pattern and a mostly solid-colour wallpaper so the blur and tints are visible.

1. **TASK-03, SET-58** Open the taskbar section in Settings > System. Select each mode and check the saved setting. It lists None, Clear, Blur, Fluent, Color, Wallpaper and Wallpaper (fluent), with the development-on-hold note and linked issue. None is the default.
2. **TASK-04, TASK-05, TASK-06** Try Clear, Blur and Fluent. Clear makes the taskbar transparent, Blur softens the background, and Fluent applies acrylic.
3. **TASK-08, TASK-09** Try Wallpaper and Wallpaper (fluent). Both pick up the wallpaper's average colour, and the Fluent version uses a more translucent acrylic tint.
4. **TASK-12** Select None, choose a themed mode again and then quit. The Windows taskbar returns to its normal appearance both times.

### 50. Taskbars on two displays — Windows 10 with two monitors or equivalent VM

Prepare a normal Rust run with a disposable profile on Windows 10. Turn on the secondary taskbar. Use two plainly different coloured wallpapers and unlock the test taskbar so it can be moved.

1. **DESK-26, TASK-11** Choose the Wallpaper taskbar style. Apply the two wallpapers in turn on the primary display, and open and close Start. Both taskbars take the primary wallpaper's average colour and the tint returns after the next refresh.
2. **TASK-13** Lock and unlock the test account. The taskbar theme resets and reapplies cleanly.
3. **TRAY-23** Move the taskbar to each edge and open the tray menu. It opens away from the cursor's nearest screen corner on the same display.

### 51. Missing WebView2 — Windows test machine or VM without WebView2

Prepare the Rust build with a disposable profile on a test system without the WebView2 Runtime. Have a local HTML wallpaper ready.

1. **WEB-25** Apply the local HTML wallpaper. The player error says “WebView2 not found.”
2. **UI-56** Open Updates. A fallback message is visible with a button to install the runtime.

### 52. Packaged paths and Store updates — Windows 10 22H2 MSIX test VM

Prepare a signed test MSIX containing the Rust build, a disposable Windows user, a local HTML wallpaper and a picture. Use a VM with package path virtualisation.

1. **WEB-26, PKG-03** Apply the web item and use the desktop picture option. Inspect the player command line and the resolved picture path. The files resolve under `Packages\<family>\LocalCache\Local\Lively Wallpaper` and the web page and Windows picture load.
2. **PKG-05** Inspect the WebView2 user-data and temporary folders after applying the web item. Both are in the resolved package-local directories.
3. **PKG-08** Choose Show on Disk on the local wallpaper. Explorer opens the resolved folder with the accessible file or folder selected.
4. **PKG-10** Press the Store update action. It opens product `9NTM2QC6QWS7` in the Microsoft Store.

### 53. Packaged startup and screensaver activation — MSIX test VM

Prepare a signed test MSIX with the Rust build, its screensaver stub and a disposable Windows account. Use a VM with no Inno Lively installation.

1. **PKG-06** Check the `AppStartup` task, enable startup in Lively, then disable it in Windows Startup Apps and try again. The task starts disabled, Windows handles the first consent prompt, and Windows' user or policy disable is respected.
2. **SCR2-08** Invoke the stub with the packaged core closed, then with it running. Only the running package is activated as `12030rocksdanister.LivelyWallpaper_97hta09mmv6hy!App`.

### 54. Store upgrade — separate test VM

Prepare a VM snapshot with a disposable upstream Store install and a sample library. Use the Rust upgrade MSIX signed for the matching package identity.

1. **PKG-02** Inspect the Rust MSIX manifest and perform the upgrade. It declares `12030rocksdanister.LivelyWallpaper`, full trust and minimum Windows `10.0.17763`. The installed package updates in place and keeps its sample library.

### 55. Installer wizard and shortcuts — separate test VM

Prepare the built Rust installer and its source, a fake update release, and a VM snapshot with a disposable user and no Lively installation.

1. **INST-12** Check the setup output and list it in the fake release. The asset is named `lively_installer.exe` and the updater finds it.
2. **INST-02** Inspect the minimum OS in the installer configuration. It is Windows `10.0.18362`.
3. **INST-01** Run the installer in the default per-user mode, then restore the snapshot and run for all users. Per-user setup does not elevate. The all-users mode asks for elevation and uses the corresponding program-files folder. Both paths end in `Lively Wallpaper`.
4. **INST-06, INST-07** Walk the wizard in English and a second listed language. The selected language appears, branding and Welcome are present, there is no program-group page, and English shows the licence.
5. **INST-08** Use the desktop icon task once enabled and once disabled on clean snapshots. The Start menu entry is present both times, and the desktop icon appears only when selected.

### 56. Clean installer payload — clean Windows 10 1903 VM

Prepare a clean Windows 10 1903 VM, a disposable user, the Rust installer with its offline prerequisites and local samples for the supported wallpaper types.

1. **INST-13** Install and launch without fetching prerequisites yourself. Exercise the supported wallpaper types. Setup installs needed runtimes and the app applies the sample wallpapers.
2. **INST-14** Inspect the installed files and first-run bundle. The directory contains the app, UI and players, and the bundles supply wallpapers and themes.

### 57. Installer while running and automatic launch — separate test VM

Prepare a disposable Rust install, an updated Rust installer, setup logs, and a test fixture that can hold the expected mutex. Take a snapshot before each setup variant.

1. **INST-03** Run setup and uninstall with the test app running and the expected single-instance mutex held. The operations wait for the test app to close or decline to proceed while it holds the mutex.
2. **INST-10** Run setup silently on clean snapshots, first normally and then with `/NOAUTOLAUNCH`. The app launches after the first run and stays closed after the second.
3. **INST-11** Start `/SILENT /CLOSEAPPLICATIONS /RESTARTAPPLICATIONS` while the test core is quitting. Setup waits for the core to exit and installs without prompts.
4. **START-13** Run an update again against a running test core with Restart Manager enabled and `/NOAUTOLAUNCH`. Inspect the setup log. The old core accepts the application-close request and exits, and Restart Manager relaunches the updated core.

### 58. Uninstall and data prompt — separate test VM

Prepare a snapshot of a disposable Rust install with sample data. Have installer variants or language selections for English, Russian, Spanish, Chinese and Korean.

1. **INST-15** Uninstall with the test app running. Accept the offer to close it. The owned `Lively.exe` ends and uninstall continues.
2. **INST-16** Uninstall interactively and silently from the test snapshots. Check the prompt in the five languages. The data-folder question appears in the selected language, defaults to No and retains the sample data when declined.

### 59. Upgrade from upstream Inno — separate test VM

Prepare a snapshot with upstream Lively 2.2.1 in a disposable Windows user, a sample wallpaper assignment and an app rule. Build the Rust installer for upstream replacement. Keep the test profile files and old payload list for comparison.

1. **INST-04, INST-05** Close the upstream test install and run the Rust upgrade. Check the same install's AppId `{E3E43E1B-DEC8-44BF-84A6-243DBA3F2CB1}` and setup log. The previous version is silently uninstalled, obsolete files disappear, and the sample library remains.
2. **FIRST-25** Launch the upgraded Rust build. The saved assignments and app rules are present, and the upstream `WallpaperLayout.json` and `AppRules.json` load with their existing values.
3. **INST-09** Inspect the test account's Run value after install and after uninstall. `Lively` points to the quoted executable path after install and is removed by uninstall.


