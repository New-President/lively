# Upstream class inventory at the core checkpoint

This includes backend classes owned by other crates to make the boundary visible. Partial/open rows are not completed parity. No commits were made.

| Source | Class or interface | Rust counterpart / remaining work |
|---|---|---|
| [App.xaml.cs](D:/lively-rs/src/Lively/Lively/App.xaml.cs) | `App` | host::run, message_window, state; partial startup/exit, crash logging and first-run UI open |
| [AppInitializer.cs](D:/lively-rs/src/Lively/Lively/AppInitializer.cs) | `AppInitializer` | initializer::seed_player_defaults, State::open; bundles, migration, splash and cleanup open |
| [Commandline/CommandHandler.cs](D:/lively-rs/src/Lively/Lively/Commandline/CommandHandler.cs) | `CommandHandler` | commandline::execute with lively-cli grammar; web verbs partial, random/import/startup/icons/screensaver open |
| [Core/Wallpapers/DwmThumbnailPlayer.cs](D:/lively-rs/src/Lively/Lively/Core/Wallpapers/DwmThumbnailPlayer.cs) | `DwmThumbnailPlayer` | lively-desktop::thumbnail backend exists; core preview window orchestration OPEN |
| [Core/Wallpapers/ExtPrograms.cs](D:/lively-rs/src/Lively/Lively/Core/Wallpapers/ExtPrograms.cs) | `ExtPrograms` | OPEN: application wallpaper launcher/window readiness/controls |
| [Core/Wallpapers/PictureWinAPI.cs](D:/lively-rs/src/Lively/Lively/Core/Wallpapers/PictureWinAPI.cs) | `PictureWinApi` | lively-desktop::picture backend exists; core routing/automatic pictures OPEN |
| [Core/Wallpapers/PictureWinAPI.cs](D:/lively-rs/src/Lively/Lively/Core/Wallpapers/PictureWinAPI.cs) | `WinWallpaper` | lively-desktop::picture backend exists; core routing/automatic pictures OPEN |
| [Core/Wallpapers/VideoLibVlcPlayer.cs](D:/lively-rs/src/Lively/Lively/Core/Wallpapers/VideoLibVlcPlayer.cs) | `VideoLibVlcPlayer` | lively-player-media::launch libVLC process contract exists; core routing OPEN |
| [Core/Wallpapers/VideoMpvPlayer.cs](D:/lively-rs/src/Lively/Lively/Core/Wallpapers/VideoMpvPlayer.cs) | `VideoMpvPlayer` | lively-player-media::mpv backend exists; core routing OPEN |
| [Core/Wallpapers/VideoMpvPlayer.cs](D:/lively-rs/src/Lively/Lively/Core/Wallpapers/VideoMpvPlayer.cs) | `MpvCommand` | lively-player-media::mpv backend exists; core routing OPEN |
| [Core/Wallpapers/VideoVlcPlayer.cs](D:/lively-rs/src/Lively/Lively/Core/Wallpapers/VideoVlcPlayer.cs) | `VideoVlcPlayer` | lively-player-media::launch::vlc_exe_args exists; core routing OPEN |
| [Core/Wallpapers/VideoWmfProcess.cs](D:/lively-rs/src/Lively/Lively/Core/Wallpapers/VideoWmfProcess.cs) | `VideoWmfProcess` | lively-player-media::launch WMF process contract exists; core routing OPEN |
| [Core/Wallpapers/WebCefSharpProcess.cs](D:/lively-rs/src/Lively/Lively/Core/Wallpapers/WebCefSharpProcess.cs) | `WebCefSharpProcess` | same shared WebView2 backend; CEF-specific implementation intentionally not duplicated |
| [Core/Wallpapers/WebWebView2.cs](D:/lively-rs/src/Lively/Lively/Core/Wallpapers/WebWebView2.cs) | `WebWebView2` | player_host::WebHost + wallpapers::Wallpapers; actual browser implementation lively-player-web |
| [Core/Watchdog/IWatchdogService.cs](D:/lively-rs/src/Lively/Lively/Core/Watchdog/IWatchdogService.cs) | `IWatchdogService` | watchdog::Watchdog public command facade |
| [Core/Watchdog/WatchdogProcess.cs](D:/lively-rs/src/Lively/Lively/Core/Watchdog/WatchdogProcess.cs) | `WatchdogProcess` | watchdog::Watchdog/Worker; acknowledged lazy actor, no helper job, crash fixture passes |
| [Core/WinDesktopCore.cs](D:/lively-rs/src/Lively/Lively/Core/WinDesktopCore.cs) | `WinDesktopCore` | wallpapers::Wallpapers, host pending replies, playback/input and layouts; web path only, additional coverage open |
| [Factories/ILivelyPropertyFactory.cs](D:/lively-rs/src/Lively/Lively/Factories/ILivelyPropertyFactory.cs) | `ILivelyPropertyFactory` | wallpapers::set property-copy orchestration |
| [Factories/IWallpaperPluginFactory.cs](D:/lively-rs/src/Lively/Lively/Factories/IWallpaperPluginFactory.cs) | `IWallpaperPluginFactory` | wallpapers::set; partial web implementation |
| [Factories/IWebView2UserDataFactory.cs](D:/lively-rs/src/Lively/Lively/Factories/IWebView2UserDataFactory.cs) | `IWebView2UserDataFactory` | OPEN: core window or helper/factory integration |
| [Factories/LivelyPropertyFactory.cs](D:/lively-rs/src/Lively/Lively/Factories/LivelyPropertyFactory.cs) | `LivelyPropertyFactory` | wallpapers::set property-copy path and persist_property; web-tested, other player routing open |
| [Factories/WallpaperPluginFactory.cs](D:/lively-rs/src/Lively/Lively/Factories/WallpaperPluginFactory.cs) | `WallpaperPluginFactory` | wallpapers::set; typed shared web player only; media/program/picture routing OPEN |
| [Factories/WallpaperPluginFactory.cs](D:/lively-rs/src/Lively/Lively/Factories/WallpaperPluginFactory.cs) | `MsixNotAllowedException` | wallpapers::set; typed shared web player only; media/program/picture routing OPEN |
| [Factories/WallpaperPluginFactory.cs](D:/lively-rs/src/Lively/Lively/Factories/WallpaperPluginFactory.cs) | `DepreciatedException` | wallpapers::set; typed shared web player only; media/program/picture routing OPEN |
| [Factories/WallpaperPluginFactory.cs](D:/lively-rs/src/Lively/Lively/Factories/WallpaperPluginFactory.cs) | `PluginNotFoundException` | wallpapers::set; typed shared web player only; media/program/picture routing OPEN |
| [Factories/WebView2UserDataFactory.cs](D:/lively-rs/src/Lively/Lively/Factories/WebView2UserDataFactory.cs) | `WebView2UserDataFactory` | OPEN: core window or helper/factory integration |
| [Helpers/SystemIdleUtil.cs](D:/lively-rs/src/Lively/Lively/Helpers/SystemIdleUtil.cs) | `SystemIdleUtil` | lively-desktop session/playback provide lock/power snapshots; screensaver idle/audio checks OPEN |
| [Helpers/WindowsStartup.cs](D:/lively-rs/src/Lively/Lively/Helpers/WindowsStartup.cs) | `WindowsStartup` | OPEN: identity constants only; no Run-key writes performed |
| [RPC/AppUpdateServer.cs](D:/lively-rs/src/Lively/Lively/RPC/AppUpdateServer.cs) | `AppUpdateServer` | updater::Updater + host; fork-only repo config and SHA-256 gate, scheduling/channel-install/UI failure flow OPEN |
| [RPC/CommandsServer.cs](D:/lively-rs/src/Lively/Lively/RPC/CommandsServer.cs) | `CommandsServer` | rpc::Bridge + host::handle; UI/automation/shutdown implemented, debugger/screensaver OPEN |
| [RPC/DisplayManagerServer.cs](D:/lively-rs/src/Lively/Lively/RPC/DisplayManagerServer.cs) | `DisplayManagerServer` | rpc::Bridge, physical/virtual display queries and broadcast subscriptions; sequence coverage incomplete |
| [RPC/UserSettingsServer.cs](D:/lively-rs/src/Lively/Lively/RPC/UserSettingsServer.cs) | `UserSettingsServer` | settings_generated + host::handle; preserved hand edits, partial immediate side effects |
| [RPC/WinDesktopCoreServer.cs](D:/lively-rs/src/Lively/Lively/RPC/WinDesktopCoreServer.cs) | `WinDesktopCoreServer` | host pending load/screenshot replies and web lifecycle; preview/create/edit explicitly Unimplemented |
| [Services/ResourceService.cs](D:/lively-rs/src/Lively/Lively/Services/ResourceService.cs) | `ResourceService` | resources::Resources and convert_resources.py; active table only, original keys retained |
| [Services/RunnerService.cs](D:/lively-rs/src/Lively/Lively/Services/RunnerService.cs) | `RunnerService` | runner::Runner; owned UI job/stdin, show/close/restart/rectangle, watchdog PID tracking |
| [Services/ScreensaverService.cs](D:/lively-rs/src/Lively/Lively/Services/ScreensaverService.cs) | `ScreensaverService` | OPEN: fade/preview/idle/lock and screensaver lifecycle |
| [Services/Systray.cs](D:/lively-rs/src/Lively/Lively/Services/Systray.cs) | `Systray` | OPEN: tray icon/menu/balloons |
| [Services/Systray.cs](D:/lively-rs/src/Lively/Lively/Services/Systray.cs) | `TrayMenuItem` | OPEN: tray icon/menu/balloons |
| [Services/TranslucentTBService.cs](D:/lively-rs/src/Lively/Lively/Services/TranslucentTBService.cs) | `TranslucentTBService` | OPEN: taskbar theme integration |
| [Services/TranslucentTBService.cs](D:/lively-rs/src/Lively/Lively/Services/TranslucentTBService.cs) | `WindowCompositionAttribute` | OPEN: taskbar theme integration |
| [Services/TranslucentTBService.cs](D:/lively-rs/src/Lively/Lively/Services/TranslucentTBService.cs) | `AccentState` | OPEN: taskbar theme integration |
| [Services/UserSettingsService.cs](D:/lively-rs/src/Lively/Lively/Services/UserSettingsService.cs) | `UserSettingsService` | state::State, settings_generated, resolve_display; persistence/mapping, incomplete OS side effects and migration |
| [Services/WindowService.cs](D:/lively-rs/src/Lively/Lively/Services/WindowService.cs) | `WindowService` | message_window handles broadcasts only; diagnostic/debug/preview windows OPEN |
| [Themes/ToolStripRendererDark.cs](D:/lively-rs/src/Lively/Lively/Themes/ToolStripRendererDark.cs) | `ToolStripRendererDark` | OPEN: native tray renderer |
| [Themes/ToolStripRendererDark.cs](D:/lively-rs/src/Lively/Lively/Themes/ToolStripRendererDark.cs) | `DarkColorTable` | OPEN: native tray renderer |
| [Themes/ToolStripRendererLight.cs](D:/lively-rs/src/Lively/Lively/Themes/ToolStripRendererLight.cs) | `ToolStripRendererLight` | OPEN: native tray renderer |
| [Themes/ToolStripRendererLight.cs](D:/lively-rs/src/Lively/Lively/Themes/ToolStripRendererLight.cs) | `LightColorTable` | OPEN: native tray renderer |
| [Views/BlankWindow.xaml.cs](D:/lively-rs/src/Lively/Lively/Views/BlankWindow.xaml.cs) | `BlankWindow` | OPEN: core window or helper/factory integration |
| [Views/DebugLog.xaml.cs](D:/lively-rs/src/Lively/Lively/Views/DebugLog.xaml.cs) | `DebugLog` | OPEN: core window or helper/factory integration |
| [Views/DiagnosticMenu.xaml.cs](D:/lively-rs/src/Lively/Lively/Views/DiagnosticMenu.xaml.cs) | `DiagnosticMenu` | OPEN: core window or helper/factory integration |
| [Views/DwmThumbnailWindow.xaml.cs](D:/lively-rs/src/Lively/Lively/Views/DwmThumbnailWindow.xaml.cs) | `DwmThumbnailWindow` | OPEN: core window or helper/factory integration |
| [Views/LibraryPreview.xaml.cs](D:/lively-rs/src/Lively/Lively/Views/LibraryPreview.xaml.cs) | `LibraryPreview` | OPEN: core window or helper/factory integration |
| [Views/ScreenSaverPreview.xaml.cs](D:/lively-rs/src/Lively/Lively/Views/ScreenSaverPreview.xaml.cs) | `ScreenSaverPreview` | OPEN: core window or helper/factory integration |
| [Views/SplashWindow.xaml.cs](D:/lively-rs/src/Lively/Lively/Views/SplashWindow.xaml.cs) | `SplashWindow` | OPEN: core window or helper/factory integration |
| [Views/TransparentWindow.xaml.cs](D:/lively-rs/src/Lively/Lively/Views/TransparentWindow.xaml.cs) | `TransparentWindow` | Unused upstream window; no runtime behavior to reproduce (see PARITY unused section) |
| [Views/WallpaperPreview.xaml.cs](D:/lively-rs/src/Lively/Lively/Views/WallpaperPreview.xaml.cs) | `WallpaperPreview` | OPEN: core window or helper/factory integration |
| [Views/WindowCoverageDebugOverlay.xaml.cs](D:/lively-rs/src/Lively/Lively/Views/WindowCoverageDebugOverlay.xaml.cs) | `WindowCoverageDebugOverlay` | OPEN: core window or helper/factory integration |
