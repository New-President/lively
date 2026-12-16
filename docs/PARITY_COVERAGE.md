# Parity coverage

Every file under `src/` (from `git ls-files src`) and the rows of `docs/PARITY.md` taken from it. `A..B` means every ID from A to B.

A file with rows was a source for them. A file without rows has the reason beside it. Rows cite the main source of a behaviour, so a helper used by many rows may list only a few.

## Lively.Common.Services

| File | Rows, or why there are none |
|---|---|
| `Lively.Common.Services/GithubUpdaterService.cs` | UPD-01..05 |
| `Lively.Common.Services/HardwareUsageService.cs` | HW-01..05 |
| `Lively.Common.Services/HttpDownloadService.cs` | UPD-09 |
| `Lively.Common.Services/NAudioVisualizerService.cs` | AUD-06, JS-09, AV-01..04 |
| `Lively.Common.Services/NpsmNowPlayingService.cs` | NP-01..04 |

## Lively.Common

| File | Rows, or why there are none |
|---|---|
| `Lively.Common/Com/ApplicationActivationManager.cs` | None. COM declaration for packaged app activation. No behaviour of its own. |
| `Lively.Common/Com/IApplicationActivationManager.cs` | None. COM declaration for packaged app activation. No behaviour of its own. |
| `Lively.Common/Com/IDesktopWallpaper.cs` | PIC-01, SET-57 |
| `Lively.Common/CommandlineArgs.cs` | CLI-03, CLI-05, CLI-17, CLI-42 |
| `Lively.Common/Constants.cs` | START-01, FIRST-23, RPC-01, ML-01 |
| `Lively.Common/Exceptions/ScreenNotFoundException.cs` | None. Exception type. The user-visible errors are covered where thrown (PLAY, TYPE, WEB, LIB, DESK and UI rows). |
| `Lively.Common/Exceptions/WallpaperFileException.cs` | None. Exception type. The user-visible errors are covered where thrown (PLAY, TYPE, WEB, LIB, DESK and UI rows). |
| `Lively.Common/Exceptions/WallpaperNotAllowedException.cs` | None. Exception type. The user-visible errors are covered where thrown (PLAY, TYPE, WEB, LIB, DESK and UI rows). |
| `Lively.Common/Exceptions/WallpaperNotFoundException.cs` | None. Exception type. The user-visible errors are covered where thrown (PLAY, TYPE, WEB, LIB, DESK and UI rows). |
| `Lively.Common/Exceptions/WallpaperPluginException.cs` | None. Exception type. The user-visible errors are covered where thrown (PLAY, TYPE, WEB, LIB, DESK and UI rows). |
| `Lively.Common/Exceptions/WallpaperPluginMediaCodecException.cs` | None. Exception type. The user-visible errors are covered where thrown (PLAY, TYPE, WEB, LIB, DESK and UI rows). |
| `Lively.Common/Exceptions/WallpaperPluginNotFoundException.cs` | None. Exception type. The user-visible errors are covered where thrown (PLAY, TYPE, WEB, LIB, DESK and UI rows). |
| `Lively.Common/Exceptions/WallpaperWebView2NotFoundException.cs` | None. Exception type. The user-visible errors are covered where thrown (PLAY, TYPE, WEB, LIB, DESK and UI rows). |
| `Lively.Common/Exceptions/WorkerWException.cs` | None. Exception type. The user-visible errors are covered where thrown (PLAY, TYPE, WEB, LIB, DESK and UI rows). |
| `Lively.Common/Extensions/EnumExtensions.cs` | None. Enum helpers. No behaviour of its own. |
| `Lively.Common/Extensions/IpcMessageExtensions.cs` | PLAY-14 |
| `Lively.Common/Extensions/ProcessExtensions.cs` | APP-03..04 |
| `Lively.Common/Extensions/TaskExtensions.cs` | None. Async helpers. No behaviour of its own. |
| `Lively.Common/Extensions/WallpaperExtensions.cs` | MPV-21, INP-08 |
| `Lively.Common/Factories/ApplicationsFactory.cs` | UI-42 |
| `Lively.Common/Factories/ApplicationsRulesFactory.cs` | APPR-04 |
| `Lively.Common/Factories/IApplicationsFactory.cs` | None. Interface only. Implementation: `Lively.Common/Factories/ApplicationsFactory.cs` (UI-42). |
| `Lively.Common/Factories/IApplicationsRulesFactory.cs` | None. Interface only. Implementation: `Lively.Common/Factories/ApplicationsRulesFactory.cs` (APPR-04). |
| `Lively.Common/Factories/IWallpaperLibraryFactory.cs` | None. Interface only. Implementation: `Lively.Common/Factories/WallpaperLibraryFactory.cs` (PLAY-11, PROP-36, LIB-02..06, LIB-25..26, LIB-32, LIB-34, LIB-37). |
| `Lively.Common/Factories/WallpaperLibraryFactory.cs` | PLAY-11, PROP-36, LIB-02..06, LIB-25..26, LIB-32, LIB-34, LIB-37 |
| `Lively.Common/FileTypes.cs` | TYPE-02..04, LIB-10..11, LIB-18 |
| `Lively.Common/Helpers/AppLifeCycleUtil.cs` | CLI-04 |
| `Lively.Common/Helpers/Archive/ZipCreate.cs` | LIB-50 |
| `Lively.Common/Helpers/Archive/ZipExtract.cs` | FIRST-02, LIB-18 |
| `Lively.Common/Helpers/BuildInfoUtil.cs` | None. Debug-build test, used by the update check (UPD) and player debug logging. No user behaviour of its own. |
| `Lively.Common/Helpers/DpiUtil.cs` | WEB-21 |
| `Lively.Common/Helpers/EncryptUtil.cs` | GAL-05 |
| `Lively.Common/Helpers/Files/FileDialogNative.cs` | LIB-14 |
| `Lively.Common/Helpers/Files/FileUtil.cs` | PROP-33, LIB-46, LIB-48 |
| `Lively.Common/Helpers/GithubUtil.cs` | UPD-04 |
| `Lively.Common/Helpers/Hardware/PowerUtil.cs` | PAUSE-07..08 |
| `Lively.Common/Helpers/Hardware/SystemInfo.cs` | HW-03, HW-05 |
| `Lively.Common/Helpers/IPC/PipeClient.cs` | MPV-02 |
| `Lively.Common/Helpers/InputUtil.cs` | INP-05..07 |
| `Lively.Common/Helpers/LinkUtil.cs` | WEB-01..02, LIB-13, LIB-26 |
| `Lively.Common/Helpers/LivelyInfoUtil.cs` | LIB-07 |
| `Lively.Common/Helpers/LivelyPropertyUtil.cs` | JS-01, JS-03, JS-06, PROP-01, PROP-14..17 |
| `Lively.Common/Helpers/LogUtil.cs` | START-09, WEB-32 |
| `Lively.Common/Helpers/MVVM/ObservableObject.cs` | None. UI data-binding base class. No behaviour. |
| `Lively.Common/Helpers/PackageUtil.cs` | WEB-26, PKG-01, PKG-03..04 |
| `Lively.Common/Helpers/Pinvoke/DwmThumbnailWrapper.cs` | PIC-03 |
| `Lively.Common/Helpers/Pinvoke/NativeMethods.cs` | None. Win32 declarations only. The body was skipped as the brief allowed; behaviour is in the callers. |
| `Lively.Common/Helpers/ScreensaverUtil.cs` | None. Reads the selected Windows screensaver; its only callers are commented out. |
| `Lively.Common/Helpers/Shell/DesktopUtil.cs` | CLI-09 |
| `Lively.Common/Helpers/Shell/ThumbnailUtil.cs` | LIB-34 |
| `Lively.Common/Helpers/Storage/JsonStorage.cs` | FIRST-15, FIRST-22, FIRST-24 |
| `Lively.Common/Helpers/Storage/JsonUtil.cs` | CLI-35 |
| `Lively.Common/Helpers/ThemeUtil.cs` | THEME-04 |
| `Lively.Common/Helpers/VolumeMixerUtil.cs` | APP-06 |
| `Lively.Common/Helpers/WebContentUtil.cs` | WEB-03..04, LIB-31 |
| `Lively.Common/Helpers/WindowUtil.cs` | APP-05, PAUSE-17..18, PAUSE-20 |
| `Lively.Common/JsonConverters/IpcMessageConverter.cs` | IPC-01, IPC-03 |
| `Lively.Common/JsonConverters/LivelyControlModelConverter.cs` | PROP-01, PROP-12 |
| `Lively.Common/Languages.cs` | L10N-01..02, L10N-08 |
| `Lively.Common/Services/IAppUpdaterService.cs` | None. Interface only. Behaviour is in the implementing class. |
| `Lively.Common/Services/IAudioVisualizerService.cs` | None. Interface only. Behaviour is in the implementing class. |
| `Lively.Common/Services/ICacheService.cs` | None. Interface only. Behaviour is in the implementing class. |
| `Lively.Common/Services/IDialogNavigator.cs` | None. Interface only. Behaviour is in the implementing class. |
| `Lively.Common/Services/IDialogService.cs` | None. Interface only. Implementation: `Lively.UI.WinUI/Services/DialogService.cs` (PROP-26, LIB-17, LIB-23..24, LIB-42, LIB-48, GAL-11, ML-07, UI-24..28, UI-68). |
| `Lively.Common/Services/IDispatcherService.cs` | None. Interface only. Behaviour is in the implementing class. |
| `Lively.Common/Services/IDownloadService.cs` | None. Interface only. Behaviour is in the implementing class. |
| `Lively.Common/Services/IFileService.cs` | None. Interface only. Implementation: `Lively.UI.WinUI/Services/FileService.cs` (LIB-12, LIB-14, LIB-46, PKG-08). |
| `Lively.Common/Services/IHardwareUsageService.cs` | None. Interface only. Implementation: `Lively.Common.Services/HardwareUsageService.cs` (HW-01..05). |
| `Lively.Common/Services/IMainNavigator.cs` | None. Interface only. Behaviour is in the implementing class. |
| `Lively.Common/Services/IMediaFormatConverter.cs` | None. Interface only. Implementation: `Lively.UI.WinUI/Services/MediaFormatConverter.cs` (LIB-22). |
| `Lively.Common/Services/INavigator.cs` | None. Interface only. Behaviour is in the implementing class. |
| `Lively.Common/Services/INowPlayingService.cs` | None. Interface only. Behaviour is in the implementing class. |
| `Lively.Common/Services/IResourceService.cs` | None. Interface only. Implementation: `Lively.UI.WinUI/Services/ResourceService.cs` (L10N-03..04, L10N-06..07); `Lively/Services/ResourceService.cs` (L10N-05). |
| `Lively.Common/Services/IRunnerService.cs` | None. Interface only. Implementation: `Lively/Services/RunnerService.cs` (TRAY-13, TRAY-21, RPC-22, RUN-01..07, PKG-07). |
| `Lively.Common/Services/IScreensaverService.cs` | None. Interface only. Implementation: `Lively/Services/ScreensaverService.cs` (INP-10, SCR-07..25, SET-59..60, SET-64..65, SET-67..68). |
| `Lively.Common/Services/ISystray.cs` | None. Interface only. Implementation: `Lively/Services/Systray.cs` (TRAY-01..25, SET-42). |
| `Lively.Common/Services/ITransparentTbService.cs` | None. Interface only. Behaviour is in the implementing class. |
| `Lively.Common/Services/IUserSettingsService.cs` | None. Interface only. Implementation: `Lively/Services/UserSettingsService.cs` (FIRST-05..06, FIRST-14..21, FIRST-24..25, SET-01, SET-72). |
| `Lively.Common/Services/IWindowService.cs` | None. Interface only. Implementation: `Lively/Services/WindowService.cs` (TRAY-20, DISP-21, LIB-27, UI-59..61, UI-67). |
| `Lively.Common/WindowClassExclusions.cs` | PAUSE-21 |

## Lively.Gallery.Client

| File | Rows, or why there are none |
|---|---|
| `Lively.Gallery.Client/ApiException.cs` | None. Gallery HTTP plumbing; behaviour is in the GAL rows. |
| `Lively.Gallery.Client/GalleryClient.cs` | GAL-03..04, GAL-06..08, GAL-14, GAL-17, GAL-19..20 |
| `Lively.Gallery.Client/HttpRequestMessageExtensions.cs` | None. Gallery HTTP plumbing; behaviour is in the GAL rows. |
| `Lively.Gallery.Client/Interfaces/ITokenStore.cs` | GAL-05 |
| `Lively.Gallery.Client/JsonTokenStore.cs` | GAL-05 |
| `Lively.Gallery.Client/SearchQuery.cs` | GAL-12 |
| `Lively.Gallery.Client/SearchQueryBuilder.cs` | GAL-12 |

## Lively.Grpc.Client

| File | Rows, or why there are none |
|---|---|
| `Lively.Grpc.Client/AppUpdaterClient.cs` | None. Client wrapper for the RPC services; behaviour is in the RPC rows. |
| `Lively.Grpc.Client/CommandsClient.cs` | None. Client wrapper for the RPC services; behaviour is in the RPC rows. |
| `Lively.Grpc.Client/DisplayManagerClient.cs` | RPC-21 |
| `Lively.Grpc.Client/IAppUpdaterClient.cs` | None. Interface only. Behaviour is in the implementing class. |
| `Lively.Grpc.Client/ICommandsClient.cs` | None. Interface only. Behaviour is in the implementing class. |
| `Lively.Grpc.Client/IDesktopCoreClient.cs` | None. Interface only. Behaviour is in the implementing class. |
| `Lively.Grpc.Client/IDisplayManagerClient.cs` | None. Interface only. Implementation: `Lively.Grpc.Client/DisplayManagerClient.cs` (RPC-21). |
| `Lively.Grpc.Client/IUserSettingsClient.cs` | None. Interface only. Behaviour is in the implementing class. |
| `Lively.Grpc.Client/UserSettingsClient.cs` | None. Client wrapper for the RPC services; behaviour is in the RPC rows. |
| `Lively.Grpc.Client/WinDesktopCoreClient.cs` | RPC-21 |

## Lively.Grpc.Common

| File | Rows, or why there are none |
|---|---|
| `Lively.Grpc.Common/Proto/commands.proto` | RPC-03 |
| `Lively.Grpc.Common/Proto/display.proto` | RPC-06 |
| `Lively.Grpc.Common/Proto/settings.proto` | RPC-07 |
| `Lively.Grpc.Common/Proto/update.proto` | RPC-20 |
| `Lively.Grpc.Common/Proto/wallpaper.proto` | None. RPC schema; `crates/lively-ipc/proto` carries it. Behaviour is in the RPC rows. |

## Lively.ML

| File | Rows, or why there are none |
|---|---|
| `Lively.ML/DepthEstimate/IDepthEstimate.cs` | ML-04 |
| `Lively.ML/DepthEstimate/MiDaS.cs` | ML-04 |
| `Lively.ML/DepthEstimate/ModelInput.cs` | ML-04 |
| `Lively.ML/DepthEstimate/ModelOutput.cs` | ML-04 |
| `Lively.ML/Helpers/ImageUtil.cs` | ML-05 |

## Lively.Models

| File | Rows, or why there are none |
|---|---|
| `Lively.Models/AddWallpaperCreateModel.cs` | None. In-memory UI data shape; behaviour is in the UI, LIB and PROP rows that use it. |
| `Lively.Models/AppMusicExclusionRuleModel.cs` | None. Data shape. JSON files must round-trip; behaviour is in the rows of the code that uses it. |
| `Lively.Models/ApplicationModel.cs` | None. Data shape. JSON files must round-trip; behaviour is in the rows of the code that uses it. |
| `Lively.Models/ApplicationRulesModel.cs` | FIRST-25 |
| `Lively.Models/AudioDevice.cs` | None. Data shape. JSON files must round-trip; behaviour is in the rows of the code that uses it. |
| `Lively.Models/DisplayMonitor.cs` | DISP-03 |
| `Lively.Models/Enums/AppRules.cs` | APPR-03 |
| `Lively.Models/Enums/AppTheme.cs` | None. Enum values. Persisted and IPC values are covered by the SET, CLI, RPC and IPC rows; keep names and numbers. |
| `Lively.Models/Enums/AppThemeBackground.cs` | None. Enum values. Persisted and IPC values are covered by the SET, CLI, RPC and IPC rows; keep names and numbers. |
| `Lively.Models/Enums/AudioPauseAlgorithm.cs` | None. Enum values. Persisted and IPC values are covered by the SET, CLI, RPC and IPC rows; keep names and numbers. |
| `Lively.Models/Enums/ContentPageType.cs` | None. Enum values. Persisted and IPC values are covered by the SET, CLI, RPC and IPC rows; keep names and numbers. |
| `Lively.Models/Enums/DialogPageType.cs` | None. Enum values. Persisted and IPC values are covered by the SET, CLI, RPC and IPC rows; keep names and numbers. |
| `Lively.Models/Enums/DisplayAudioMode.cs` | None. Enum values. Persisted and IPC values are covered by the SET, CLI, RPC and IPC rows; keep names and numbers. |
| `Lively.Models/Enums/DisplayIdentificationMode.cs` | None. Enum values. Persisted and IPC values are covered by the SET, CLI, RPC and IPC rows; keep names and numbers. |
| `Lively.Models/Enums/DisplayPause.cs` | None. Enum values. Persisted and IPC values are covered by the SET, CLI, RPC and IPC rows; keep names and numbers. |
| `Lively.Models/Enums/InputForwardMode.cs` | INP-01 |
| `Lively.Models/Enums/LivelyGUIState.cs` | None. Enum values. Persisted and IPC values are covered by the SET, CLI, RPC and IPC rows; keep names and numbers. |
| `Lively.Models/Enums/LivelyGifPlayer.cs` | None. Enum values. Persisted and IPC values are covered by the SET, CLI, RPC and IPC rows; keep names and numbers. |
| `Lively.Models/Enums/LivelyMediaPlayer.cs` | None. Enum values. Persisted and IPC values are covered by the SET, CLI, RPC and IPC rows; keep names and numbers. |
| `Lively.Models/Enums/LivelyPicturePlayer.cs` | None. Enum values. Persisted and IPC values are covered by the SET, CLI, RPC and IPC rows; keep names and numbers. |
| `Lively.Models/Enums/LivelyWebBrowser.cs` | None. Enum values. Persisted and IPC values are covered by the SET, CLI, RPC and IPC rows; keep names and numbers. |
| `Lively.Models/Enums/PlaybackPolicy.cs` | None. Enum values. Persisted and IPC values are covered by the SET, CLI, RPC and IPC rows; keep names and numbers. |
| `Lively.Models/Enums/ProcessMonitorAlgorithm.cs` | PAUSE-09 |
| `Lively.Models/Enums/ScreensaverIdleTime.cs` | SCR-01 |
| `Lively.Models/Enums/ScreensaverType.cs` | None. Enum values. Persisted and IPC values are covered by the SET, CLI, RPC and IPC rows; keep names and numbers. |
| `Lively.Models/Enums/StreamQualitySuggestion.cs` | None. Enum values. Persisted and IPC values are covered by the SET, CLI, RPC and IPC rows; keep names and numbers. |
| `Lively.Models/Enums/TargetColorspaceHintMode.cs` | None. Enum values. Persisted and IPC values are covered by the SET, CLI, RPC and IPC rows; keep names and numbers. |
| `Lively.Models/Enums/TaskbarTheme.cs` | None. Enum values. Persisted and IPC values are covered by the SET, CLI, RPC and IPC rows; keep names and numbers. |
| `Lively.Models/Enums/UpdateWallpaperType.cs` | None. Enum values. Persisted and IPC values are covered by the SET, CLI, RPC and IPC rows; keep names and numbers. |
| `Lively.Models/Enums/WallpaperArrangement.cs` | None. Enum values. Persisted and IPC values are covered by the SET, CLI, RPC and IPC rows; keep names and numbers. |
| `Lively.Models/Enums/WallpaperScaler.cs` | None. Enum values. Persisted and IPC values are covered by the SET, CLI, RPC and IPC rows; keep names and numbers. |
| `Lively.Models/Enums/WallpaperType.cs` | TYPE-01 |
| `Lively.Models/Enums/WebContentType.cs` | None. Enum values. Persisted and IPC values are covered by the SET, CLI, RPC and IPC rows; keep names and numbers. |
| `Lively.Models/Enums/WebPageType.cs` | None. Enum values. Persisted and IPC values are covered by the SET, CLI, RPC and IPC rows; keep names and numbers. |
| `Lively.Models/FileTypeModel.cs` | None. In-memory UI data shape; behaviour is in the UI, LIB and PROP rows that use it. |
| `Lively.Models/Gallery/API/ApiErrors.cs` | None. Gallery API data shapes; behaviour is in the GAL rows. |
| `Lively.Models/Gallery/API/HealthInfo.cs` | None. Gallery API data shapes; behaviour is in the GAL rows. |
| `Lively.Models/Gallery/API/HealthResult.cs` | None. Gallery API data shapes; behaviour is in the GAL rows. |
| `Lively.Models/Gallery/API/Page.cs` | None. Gallery API data shapes; behaviour is in the GAL rows. |
| `Lively.Models/Gallery/API/ProfileDto.cs` | None. Gallery API data shapes; behaviour is in the GAL rows. |
| `Lively.Models/Gallery/API/ReportModel.cs` | None. Gallery API data shapes; behaviour is in the GAL rows. |
| `Lively.Models/Gallery/API/SortingType.cs` | None. Gallery API data shapes; behaviour is in the GAL rows. |
| `Lively.Models/Gallery/API/TokensModel.cs` | None. Gallery API data shapes; behaviour is in the GAL rows. |
| `Lively.Models/Gallery/API/VoteType.cs` | None. Gallery API data shapes; behaviour is in the GAL rows. |
| `Lively.Models/Gallery/API/WallpaperDto.cs` | None. Gallery API data shapes; behaviour is in the GAL rows. |
| `Lively.Models/Gallery/ApiResponse.cs` | None. Gallery API data shapes; behaviour is in the GAL rows. |
| `Lively.Models/GalleryModel.cs` | None. Gallery API data shapes; behaviour is in the GAL rows. |
| `Lively.Models/InAppNotificationModel.cs` | None. In-memory UI data shape; behaviour is in the UI, LIB and PROP rows that use it. |
| `Lively.Models/LanguageModel.cs` | None. Data shape. JSON files must round-trip; behaviour is in the rows of the code that uses it. |
| `Lively.Models/LibraryModel.cs` | None. Data shape. JSON files must round-trip; behaviour is in the rows of the code that uses it. |
| `Lively.Models/LivelyControls/ButtonModel.cs` | PROP-09 |
| `Lively.Models/LivelyControls/CheckboxModel.cs` | PROP-06 |
| `Lively.Models/LivelyControls/ColorPickerModel.cs` | PROP-07 |
| `Lively.Models/LivelyControls/ControlModel.cs` | PROP-02 |
| `Lively.Models/LivelyControls/DropdownModel.cs` | PROP-04 |
| `Lively.Models/LivelyControls/FolderDropdownModel.cs` | PROP-11 |
| `Lively.Models/LivelyControls/IDropdownItem.cs` | None. Data shape. JSON files must round-trip; behaviour is in the rows of the code that uses it. |
| `Lively.Models/LivelyControls/LabelModel.cs` | PROP-10 |
| `Lively.Models/LivelyControls/LocalizationFile.cs` | PROP-14 |
| `Lively.Models/LivelyControls/LocalizationLanguage.cs` | PROP-14 |
| `Lively.Models/LivelyControls/LocalizedStrings.cs` | PROP-14 |
| `Lively.Models/LivelyControls/ScalerDropdownModel.cs` | PROP-05 |
| `Lively.Models/LivelyControls/SliderModel.cs` | PROP-03 |
| `Lively.Models/LivelyControls/TextboxModel.cs` | PROP-08 |
| `Lively.Models/LivelyInfoLocalizationFile.cs` | None. Data shape. JSON files must round-trip; behaviour is in the rows of the code that uses it. |
| `Lively.Models/LivelyInfoModel.cs` | FIRST-26 |
| `Lively.Models/Message/ConsoleMessageType.cs` | IPC-05 |
| `Lively.Models/Message/IpcMessage.cs` | IPC-01 |
| `Lively.Models/Message/LivelyButton.cs` | IPC-10 |
| `Lively.Models/Message/LivelyCheckbox.cs` | IPC-10 |
| `Lively.Models/Message/LivelyCloseCmd.cs` | IPC-08 |
| `Lively.Models/Message/LivelyColorPicker.cs` | IPC-10 |
| `Lively.Models/Message/LivelyDropdown.cs` | IPC-10 |
| `Lively.Models/Message/LivelyDropdownScaler.cs` | IPC-10 |
| `Lively.Models/Message/LivelyFolderDropdown.cs` | IPC-10 |
| `Lively.Models/Message/LivelyMessageConsole.cs` | IPC-05 |
| `Lively.Models/Message/LivelyMessageHwnd.cs` | IPC-04 |
| `Lively.Models/Message/LivelyMessageScreenshot.cs` | IPC-07 |
| `Lively.Models/Message/LivelyMessageWallpaperLoaded.cs` | IPC-06 |
| `Lively.Models/Message/LivelyReloadCmd.cs` | IPC-08 |
| `Lively.Models/Message/LivelyResumeCmd.cs` | IPC-08 |
| `Lively.Models/Message/LivelyScreenshotCmd.cs` | IPC-07 |
| `Lively.Models/Message/LivelySlider.cs` | IPC-10 |
| `Lively.Models/Message/LivelySuspendCmd.cs` | IPC-08 |
| `Lively.Models/Message/LivelySystemInformation.cs` | IPC-11 |
| `Lively.Models/Message/LivelySystemNowPlaying.cs` | IPC-12 |
| `Lively.Models/Message/LivelyTextBox.cs` | IPC-10 |
| `Lively.Models/Message/LivelyVolumeCmd.cs` | IPC-09 |
| `Lively.Models/Message/MessageType.cs` | IPC-02 |
| `Lively.Models/Message/ScreenshotFormat.cs` | IPC-07 |
| `Lively.Models/ScreenLayoutModel.cs` | None. Data shape. JSON files must round-trip; behaviour is in the rows of the code that uses it. |
| `Lively.Models/ScreenSaverLayoutModel.cs` | SCR-30 |
| `Lively.Models/Services/AppUpdaterEventArgs.cs` | None. Data shape. JSON files must round-trip; behaviour is in the rows of the code that uses it. |
| `Lively.Models/Services/ColorProperties.cs` | None. Data shape. JSON files must round-trip; behaviour is in the rows of the code that uses it. |
| `Lively.Models/Services/HardwareUsageEventArgs.cs` | JS-07 |
| `Lively.Models/Services/NowPlayingEventArgs.cs` | JS-08 |
| `Lively.Models/SettingsModel.cs` | FIRST-24, PLAY-05, PAUSE-01, PAUSE-19, AUD-06, SET-01..86 |
| `Lively.Models/ThemeModel.cs` | THEME-07 |
| `Lively.Models/UserControls/DialogNavigationItem.cs` | None. In-memory UI data shape; behaviour is in the UI, LIB and PROP rows that use it. |
| `Lively.Models/UserControls/ExplorerItem.cs` | None. In-memory UI data shape; behaviour is in the UI, LIB and PROP rows that use it. |
| `Lively.Models/UserControls/FolderDropdownUserControlModel.cs` | None. In-memory UI data shape; behaviour is in the UI, LIB and PROP rows that use it. |
| `Lively.Models/UserControls/MainNavigationItem.cs` | None. In-memory UI data shape; behaviour is in the UI, LIB and PROP rows that use it. |
| `Lively.Models/WallpaperLayoutModel.cs` | FIRST-25 |

## Lively.Player.CefSharp

| File | Rows, or why there are none |
|---|---|
| `Lively.Player.CefSharp/App.config` | None. .NET runtime configuration. No Rust equivalent. |
| `Lively.Player.CefSharp/Extensions/CefSharp/BrowserExtensions.cs` | None. Developer-tools protocol helpers used by the web player for screenshots and settings; covered by the WEB and PLAY rows. |
| `Lively.Player.CefSharp/Extensions/CefSharp/DevTools/DevToolsExtensions.cs` | None. Developer-tools protocol helpers used by the web player for screenshots and settings; covered by the WEB and PLAY rows. |
| `Lively.Player.CefSharp/Extensions/CefSharp/DevTools/TaskMethodDevToolsMessageObserver.cs` | None. Developer-tools protocol helpers used by the web player for screenshots and settings; covered by the WEB and PLAY rows. |
| `Lively.Player.CefSharp/Extensions/CefSharp/MenuHandler.cs` | WEB-11 |
| `Lively.Player.CefSharp/Extensions/CefSharp/PopUpHandle.cs` | WEB-31 |
| `Lively.Player.CefSharp/Extensions/CefSharp/YoutubeRequestHandler.cs` | WEB-04 |
| `Lively.Player.CefSharp/Extensions/CefSharp/YoutubeResourceRequestHandler.cs` | WEB-04 |
| `Lively.Player.CefSharp/Form1.Designer.cs` | None. Generated file, skipped as the brief allowed. |
| `Lively.Player.CefSharp/Form1.cs` | WEB-12, WEB-19, WEB-29, WEB-32 |
| `Lively.Player.CefSharp/Program.cs` | WEB-30 |
| `Lively.Player.CefSharp/Properties/AssemblyInfo.cs` | None. Assembly metadata. |
| `Lively.Player.CefSharp/Properties/Resources.Designer.cs` | None. Generated file, skipped as the brief allowed. |
| `Lively.Player.CefSharp/Properties/Settings.Designer.cs` | None. Generated file, skipped as the brief allowed. |
| `Lively.Player.CefSharp/StartArgs.cs` | None. Player command-line contract between core and player. Both ends are internal to the rewrite; the options are exercised by the PLAY, WEB, WMF and LVLC rows. |
| `Lively.Player.CefSharp/app.manifest` | None. Elevation and DPI awareness declaration. DPI behaviour is covered in DESK (from the core manifest); the Rust binaries need the same declaration. |

## Lively.Player.Vlc

| File | Rows, or why there are none |
|---|---|
| `Lively.Player.Vlc/App.config` | None. .NET runtime configuration. No Rust equivalent. |
| `Lively.Player.Vlc/Form1.Designer.cs` | None. Generated file, skipped as the brief allowed. |
| `Lively.Player.Vlc/Form1.cs` | LVLC-01..06 |
| `Lively.Player.Vlc/Program.cs` | None. Process entry point that starts the form; behaviour is in Form1.cs (LVLC rows). |
| `Lively.Player.Vlc/Properties/AssemblyInfo.cs` | None. Assembly metadata. |
| `Lively.Player.Vlc/Properties/Resources.Designer.cs` | None. Generated file, skipped as the brief allowed. |
| `Lively.Player.Vlc/Properties/Settings.Designer.cs` | None. Generated file, skipped as the brief allowed. |
| `Lively.Player.Vlc/StartArgs.cs` | None. Player command-line contract between core and player. Both ends are internal to the rewrite; the options are exercised by the PLAY, WEB, WMF and LVLC rows. |
| `Lively.Player.Vlc/app.manifest` | None. Elevation and DPI awareness declaration. DPI behaviour is covered in DESK (from the core manifest); the Rust binaries need the same declaration. |

## Lively.Player.WebView2

| File | Rows, or why there are none |
|---|---|
| `Lively.Player.WebView2/App.config` | None. .NET runtime configuration. No Rust equivalent. |
| `Lively.Player.WebView2/Extensions/WebView2/CoreWebView2Extensions.cs` | WEB-01, JS-13 |
| `Lively.Player.WebView2/Extensions/WebView2/DevToolsExtensions.cs` | None. Developer-tools protocol helpers used by the web player for screenshots and settings; covered by the WEB and PLAY rows. |
| `Lively.Player.WebView2/Form1.Designer.cs` | None. Generated file, skipped as the brief allowed. |
| `Lively.Player.WebView2/Form1.cs` | WEB-03..17, WEB-27..29, JS-01..02, JS-04..05, JS-07..13 |
| `Lively.Player.WebView2/Program.cs` | None. Process entry point that starts the form; behaviour is in Form1.cs (WEB rows). |
| `Lively.Player.WebView2/Properties/AssemblyInfo.cs` | None. Assembly metadata. |
| `Lively.Player.WebView2/Properties/Resources.Designer.cs` | None. Generated file, skipped as the brief allowed. |
| `Lively.Player.WebView2/Properties/Settings.Designer.cs` | None. Generated file, skipped as the brief allowed. |
| `Lively.Player.WebView2/StartArgs.cs` | WEB-22 |
| `Lively.Player.WebView2/app.manifest` | None. Elevation and DPI awareness declaration. DPI behaviour is covered in DESK (from the core manifest); the Rust binaries need the same declaration. |

## Lively.Player.Wmf

| File | Rows, or why there are none |
|---|---|
| `Lively.Player.Wmf/App.config` | None. .NET runtime configuration. No Rust equivalent. |
| `Lively.Player.Wmf/App.xaml` | None. Application declaration only; behaviour is in App.xaml.cs and MainWindow.xaml.cs. |
| `Lively.Player.Wmf/App.xaml.cs` | PLAY-13..14 |
| `Lively.Player.Wmf/MainWindow.xaml` | PLAY-04 |
| `Lively.Player.Wmf/MainWindow.xaml.cs` | WMF-01..02 |
| `Lively.Player.Wmf/Properties/AssemblyInfo.cs` | None. Assembly metadata. |
| `Lively.Player.Wmf/Properties/Resources.Designer.cs` | None. Generated file, skipped as the brief allowed. |
| `Lively.Player.Wmf/Properties/Settings.Designer.cs` | None. Generated file, skipped as the brief allowed. |
| `Lively.Player.Wmf/StartArgs.cs` | None. Player command-line contract between core and player. Both ends are internal to the rewrite; the options are exercised by the PLAY, WEB, WMF and LVLC rows. |
| `Lively.Player.Wmf/app.manifest` | None. Elevation and DPI awareness declaration. DPI behaviour is covered in DESK (from the core manifest); the Rust binaries need the same declaration. |

## Lively.UI.Shared

| File | Rows, or why there are none |
|---|---|
| `Lively.UI.Shared/Factories/AppThemeFactory.cs` | THEME-06..07, THEME-10 |
| `Lively.UI.Shared/Factories/AudioDeviceFactory.cs` | UI-48 |
| `Lively.UI.Shared/Factories/IAppThemeFactory.cs` | None. Interface only. Implementation: `Lively.UI.Shared/Factories/AppThemeFactory.cs` (THEME-06..07, THEME-10). |
| `Lively.UI.Shared/Factories/IAudioDeviceFactory.cs` | None. Interface only. Implementation: `Lively.UI.Shared/Factories/AudioDeviceFactory.cs` (UI-48). |
| `Lively.UI.Shared/Helpers/WebViewUtil.cs` | PKG-09 |
| `Lively.UI.Shared/ViewModels/AboutViewModel.cs` | UI-57 |
| `Lively.UI.Shared/ViewModels/AddWallpaperCreateViewModel.cs` | LIB-17 |
| `Lively.UI.Shared/ViewModels/AddWallpaperDataViewModel.cs` | None. Never used by a shown view (see "Declared upstream but not implemented"). |
| `Lively.UI.Shared/ViewModels/AddWallpaperViewModel.cs` | SET-21, LIB-12..13 |
| `Lively.UI.Shared/ViewModels/AppUpdateViewModel.cs` | UI-54, PKG-10 |
| `Lively.UI.Shared/ViewModels/ChooseDisplayViewModel.cs` | UI-25 |
| `Lively.UI.Shared/ViewModels/ControlPanel/ControlPanelViewModel.cs` | UI-27 |
| `Lively.UI.Shared/ViewModels/ControlPanel/ScreensaverLayoutViewModel.cs` | SCR-26..33 |
| `Lively.UI.Shared/ViewModels/ControlPanel/WallpaperLayoutViewModel.cs` | SET-71, UI-29, UI-31 |
| `Lively.UI.Shared/ViewModels/CustomiseWallpaperViewModel.cs` | PROP-05, PROP-12..13, PROP-18..21, PROP-23, PROP-25..27 |
| `Lively.UI.Shared/ViewModels/DepthEstimateWallpaperViewModel.cs` | ML-01..03, ML-05..08 |
| `Lively.UI.Shared/ViewModels/Gallery/GalleryLoginViewModel.cs` | GAL-01, GAL-09..11 |
| `Lively.UI.Shared/ViewModels/Gallery/GallerySubscriptionViewModel.cs` | GAL-17..18 |
| `Lively.UI.Shared/ViewModels/Gallery/GalleryViewModel.cs` | GAL-12 |
| `Lively.UI.Shared/ViewModels/Gallery/ManageAccountViewModel.cs` | GAL-19 |
| `Lively.UI.Shared/ViewModels/Gallery/ReportWallpaperViewModel.cs` | None. Report dialog with no effect (see "Declared upstream but not implemented"). |
| `Lively.UI.Shared/ViewModels/Gallery/RestoreWallpaperViewModel.cs` | GAL-11 |
| `Lively.UI.Shared/ViewModels/LibraryAboutViewModel.cs` | LIB-47 |
| `Lively.UI.Shared/ViewModels/LibraryViewModel.cs` | SET-38..40, SET-43, LIB-01, LIB-07..08, LIB-18..19, LIB-21..24, LIB-30..33, LIB-42..43, LIB-46, LIB-48..52, GAL-14..16, GAL-18, UI-36 |
| `Lively.UI.Shared/ViewModels/MainViewModel.cs` | DESK-09, SET-09, SET-73, SET-75..76, LIB-17, LIB-20, LIB-33, GAL-06, ML-07, THEME-14..19, L10N-04, UI-04..05, UI-08..12 |
| `Lively.UI.Shared/ViewModels/Settings/AppThemeViewModel.cs` | SET-75..76, THEME-01, THEME-05..06, THEME-08..12 |
| `Lively.UI.Shared/ViewModels/Settings/FindMoreAppsViewModel.cs` | UI-42..43 |
| `Lively.UI.Shared/ViewModels/Settings/SettingsGeneralViewModel.cs` | SET-03..04, SET-39, SET-41, LIB-54..55, L10N-02, L10N-04, UI-36, UI-38 |
| `Lively.UI.Shared/ViewModels/Settings/SettingsPerformanceViewModel.cs` | UI-39, UI-41 |
| `Lively.UI.Shared/ViewModels/Settings/SettingsScreensaverViewModel.cs` | UI-50 |
| `Lively.UI.Shared/ViewModels/Settings/SettingsSystemViewModel.cs` | TASK-02, UI-51..53 |
| `Lively.UI.Shared/ViewModels/Settings/SettingsWallpaperViewModel.cs` | UI-45..49 |
| `Lively.UI.Shared/ViewModels/ShareWallpaperViewModel.cs` | LIB-50, LIB-53, GAL-20..21 |

## Lively.UI.WinUI

| File | Rows, or why there are none |
|---|---|
| `Lively.UI.WinUI/App.xaml` | None. Style resources only. |
| `Lively.UI.WinUI/App.xaml.cs` | PROP-37, GAL-02..03, GAL-13, THEME-02..03, UI-21..23 |
| `Lively.UI.WinUI/Behaviors/CheckBoxCheckedChangedBehavior.cs` | PROP-24 |
| `Lively.UI.WinUI/Behaviors/ComboBoxSelectionChangedBehavior.cs` | PROP-24 |
| `Lively.UI.WinUI/Behaviors/GridViewItemClickBehavior.cs` | None. XAML binding glue. No behaviour beyond the control that uses it. |
| `Lively.UI.WinUI/Behaviors/SliderValueChangedBehavior.cs` | PROP-21 |
| `Lively.UI.WinUI/Behaviors/TextBoxTextChangedBehavior.cs` | PROP-22 |
| `Lively.UI.WinUI/Extensions/ColorExtensions.cs` | PROP-07 |
| `Lively.UI.WinUI/Extensions/ContentDialogExtensions.cs` | UI-24 |
| `Lively.UI.WinUI/Extensions/WindowExtensions.cs` | None. Helper code (window placement, title bar, pickers, localised strings, unit conversion). No behaviour beyond its callers. |
| `Lively.UI.WinUI/Extensions/WindowsStoragePickersExtensions.cs` | None. Helper code (window placement, title bar, pickers, localised strings, unit conversion). No behaviour beyond its callers. |
| `Lively.UI.WinUI/Helpers/Converters/AudioVolumeGlyphConverter.cs` | UI-37 |
| `Lively.UI.WinUI/Helpers/Converters/BoolToBackButtonVisibilityConverter.cs` | None. XAML binding glue. No behaviour beyond the control that uses it. |
| `Lively.UI.WinUI/Helpers/Converters/BoolToVisibilityConverter.cs` | None. XAML binding glue. No behaviour beyond the control that uses it. |
| `Lively.UI.WinUI/Helpers/Converters/FloatToBoolConverter.cs` | None. XAML binding glue. No behaviour beyond the control that uses it. |
| `Lively.UI.WinUI/Helpers/Converters/HexStringToColorConverter.cs` | PROP-07 |
| `Lively.UI.WinUI/Helpers/Converters/ListViewSelectionModeStringToEnumConverter.cs` | None. XAML binding glue. No behaviour beyond the control that uses it. |
| `Lively.UI.WinUI/Helpers/Converters/NullVisibilityConverter.cs` | None. XAML binding glue. No behaviour beyond the control that uses it. |
| `Lively.UI.WinUI/Helpers/Converters/StringToInfoBarSeverityConverter.cs` | None. XAML binding glue. No behaviour beyond the control that uses it. |
| `Lively.UI.WinUI/Helpers/Converters/StringToInfoBarSeverityIconConverter.cs` | None. XAML binding glue. No behaviour beyond the control that uses it. |
| `Lively.UI.WinUI/Helpers/Converters/StringTruncateConverter.cs` | None. XAML binding glue. No behaviour beyond the control that uses it. |
| `Lively.UI.WinUI/Helpers/Converters/UriToBitmapImageConverter.cs` | None. XAML binding glue. No behaviour beyond the control that uses it. |
| `Lively.UI.WinUI/Helpers/Converters/WallpaperTypeEnumToStringConverter.cs` | None. XAML binding glue. No behaviour beyond the control that uses it. |
| `Lively.UI.WinUI/Helpers/ExplorerItemTemplateSelector.cs` | None. XAML binding glue. No behaviour beyond the control that uses it. |
| `Lively.UI.WinUI/Helpers/LivelyControlTemplateSelector.cs` | None. XAML binding glue. No behaviour beyond the control that uses it. |
| `Lively.UI.WinUI/Helpers/MicaCustomBackdrop.cs` | UI-02 |
| `Lively.UI.WinUI/Helpers/NavigationMenuItemTemplateSelector.cs` | None. XAML binding glue. No behaviour beyond the control that uses it. |
| `Lively.UI.WinUI/Nlog.config` | START-08, UI-23 |
| `Lively.UI.WinUI/Package.appxmanifest` | PKG-02, PKG-06 |
| `Lively.UI.WinUI/Services/DialogNavigator.cs` | None. Navigation and dispatch plumbing for the UI rows. |
| `Lively.UI.WinUI/Services/DialogService.cs` | PROP-26, LIB-17, LIB-23..24, LIB-42, LIB-48, GAL-11, ML-07, UI-24..28, UI-68 |
| `Lively.UI.WinUI/Services/DiskCacheService.cs` | GAL-13 |
| `Lively.UI.WinUI/Services/DispatcherService.cs` | None. Navigation and dispatch plumbing for the UI rows. |
| `Lively.UI.WinUI/Services/FileService.cs` | LIB-12, LIB-14, LIB-46, PKG-08 |
| `Lively.UI.WinUI/Services/MainNavigator.cs` | None. Navigation and dispatch plumbing for the UI rows. |
| `Lively.UI.WinUI/Services/MediaFormatConverter.cs` | LIB-22 |
| `Lively.UI.WinUI/Services/ResourceService.cs` | L10N-03..04, L10N-06..07 |
| `Lively.UI.WinUI/StartArgs.cs` | PROP-37, UI-22 |
| `Lively.UI.WinUI/Strings/en-US/Resources.resw` | L10N-01 |
| `Lively.UI.WinUI/UserControls/ColorPickerButton.xaml` | PROP-28 |
| `Lively.UI.WinUI/UserControls/ColorPickerButton.xaml.cs` | PROP-24, PROP-29 |
| `Lively.UI.WinUI/UserControls/DisplaySelector.xaml` | UI-32 |
| `Lively.UI.WinUI/UserControls/DisplaySelector.xaml.cs` | UI-32..34 |
| `Lively.UI.WinUI/UserControls/FolderDropdown.xaml` | None. Layout of the folder dropdown property control; PROP folder rows. |
| `Lively.UI.WinUI/UserControls/FolderDropdown.xaml.cs` | PROP-30..35 |
| `Lively.UI.WinUI/UserControls/FolderView.xaml` | None. Layout of the folder browser used when importing; see the LIB and PROP rows. |
| `Lively.UI.WinUI/UserControls/FolderView.xaml.cs` | LIB-24 |
| `Lively.UI.WinUI/Views/LivelyProperty/EyeDropper.xaml` | None. View file. Paired file rows: PROP-29. |
| `Lively.UI.WinUI/Views/LivelyProperty/EyeDropper.xaml.cs` | PROP-29 |
| `Lively.UI.WinUI/Views/LivelyProperty/LivelyPropertiesTray.xaml` | PROP-37 |
| `Lively.UI.WinUI/Views/LivelyProperty/LivelyPropertiesTray.xaml.cs` | PROP-37 |
| `Lively.UI.WinUI/Views/LivelyProperty/LivelyPropertiesView.xaml` | PROP-02, PROP-06, PROP-08..10, PROP-12..13, PROP-22 |
| `Lively.UI.WinUI/Views/LivelyProperty/LivelyPropertiesView.xaml.cs` | None. View file. Paired file rows: PROP-02, PROP-06, PROP-08..10, PROP-12..13, PROP-22. |
| `Lively.UI.WinUI/Views/MainWindow.xaml` | THEME-14..15, UI-01, UI-04, UI-06..08, UI-10..15 |
| `Lively.UI.WinUI/Views/MainWindow.xaml.cs` | SET-08, SET-73, LIB-09, LIB-56, THEME-02, UI-02..03, UI-09, UI-15..20 |
| `Lively.UI.WinUI/Views/Pages/AboutView.xaml` | UI-57 |
| `Lively.UI.WinUI/Views/Pages/AboutView.xaml.cs` | None. View file. Behaviour is in `AboutViewModel.cs` (UI-57). Paired file rows: UI-57. |
| `Lively.UI.WinUI/Views/Pages/AddWallpaperCreateView.xaml` | None. View file. Behaviour is in `AddWallpaperCreateViewModel.cs` (LIB-17). |
| `Lively.UI.WinUI/Views/Pages/AddWallpaperCreateView.xaml.cs` | None. View file. Behaviour is in `AddWallpaperCreateViewModel.cs` (LIB-17). |
| `Lively.UI.WinUI/Views/Pages/AddWallpaperDataView.xaml` | None. Never shown (see "Declared upstream but not implemented"). |
| `Lively.UI.WinUI/Views/Pages/AddWallpaperDataView.xaml.cs` | None. Never shown (see "Declared upstream but not implemented"). |
| `Lively.UI.WinUI/Views/Pages/AddWallpaperView.xaml` | LIB-12, LIB-14 |
| `Lively.UI.WinUI/Views/Pages/AddWallpaperView.xaml.cs` | LIB-12 |
| `Lively.UI.WinUI/Views/Pages/AppThemeView.xaml` | THEME-01, THEME-12 |
| `Lively.UI.WinUI/Views/Pages/AppThemeView.xaml.cs` | THEME-13 |
| `Lively.UI.WinUI/Views/Pages/AppUpdateView.xaml` | UI-54 |
| `Lively.UI.WinUI/Views/Pages/AppUpdateView.xaml.cs` | UI-55..56, PKG-10 |
| `Lively.UI.WinUI/Views/Pages/ChooseDisplayView.xaml` | UI-25 |
| `Lively.UI.WinUI/Views/Pages/ChooseDisplayView.xaml.cs` | None. View file. Behaviour is in `ChooseDisplayViewModel.cs` (UI-25). Paired file rows: UI-25. |
| `Lively.UI.WinUI/Views/Pages/ControlPanel/ControlPanelView.xaml` | UI-27 |
| `Lively.UI.WinUI/Views/Pages/ControlPanel/ControlPanelView.xaml.cs` | None. View file. Behaviour is in `ControlPanelViewModel.cs` (UI-27). Paired file rows: UI-27. |
| `Lively.UI.WinUI/Views/Pages/ControlPanel/ScreensaverLayoutView.xaml` | SCR-26..27, SCR-33 |
| `Lively.UI.WinUI/Views/Pages/ControlPanel/ScreensaverLayoutView.xaml.cs` | None. View file. Behaviour is in `ScreensaverLayoutViewModel.cs` (SCR-26..33). Paired file rows: SCR-26..27, SCR-33. |
| `Lively.UI.WinUI/Views/Pages/ControlPanel/WallpaperLayoutCustomiseView.xaml` | None. View file. Hosts behaviour covered in PROP rows. |
| `Lively.UI.WinUI/Views/Pages/ControlPanel/WallpaperLayoutCustomiseView.xaml.cs` | None. View file. Hosts behaviour covered in PROP rows. |
| `Lively.UI.WinUI/Views/Pages/ControlPanel/WallpaperLayoutView.xaml` | UI-29..30 |
| `Lively.UI.WinUI/Views/Pages/ControlPanel/WallpaperLayoutView.xaml.cs` | None. View file. Behaviour is in `WallpaperLayoutViewModel.cs` (SET-71, UI-29, UI-31). Paired file rows: UI-29..30. |
| `Lively.UI.WinUI/Views/Pages/DepthEstimateWallpaperView.xaml` | ML-02, ML-07 |
| `Lively.UI.WinUI/Views/Pages/DepthEstimateWallpaperView.xaml.cs` | None. View file. Behaviour is in `DepthEstimateWallpaperViewModel.cs` (ML-01..03, ML-05..08). Paired file rows: ML-02, ML-07. |
| `Lively.UI.WinUI/Views/Pages/Gallery/GalleryFeaturedView.xaml` | None. Empty page with its navigation disabled. |
| `Lively.UI.WinUI/Views/Pages/Gallery/GalleryFeaturedView.xaml.cs` | None. Empty page with its navigation disabled. |
| `Lively.UI.WinUI/Views/Pages/Gallery/GalleryLibraryView.xaml` | GAL-12 |
| `Lively.UI.WinUI/Views/Pages/Gallery/GalleryLibraryView.xaml.cs` | GAL-12 |
| `Lively.UI.WinUI/Views/Pages/Gallery/GalleryLoginView.xaml` | GAL-01 |
| `Lively.UI.WinUI/Views/Pages/Gallery/GalleryLoginView.xaml.cs` | None. View file. Behaviour is in `GalleryLoginViewModel.cs` (GAL-01, GAL-09..11). Paired file rows: GAL-01. |
| `Lively.UI.WinUI/Views/Pages/Gallery/GallerySubscriptionView.xaml` | GAL-17 |
| `Lively.UI.WinUI/Views/Pages/Gallery/GallerySubscriptionView.xaml.cs` | None. View file. Behaviour is in `GallerySubscriptionViewModel.cs` (GAL-17..18). Paired file rows: GAL-17. |
| `Lively.UI.WinUI/Views/Pages/Gallery/GalleryView.xaml` | None. View file. Behaviour is in `GalleryViewModel.cs` (GAL-12). Paired file rows: GAL-09. |
| `Lively.UI.WinUI/Views/Pages/Gallery/GalleryView.xaml.cs` | GAL-09 |
| `Lively.UI.WinUI/Views/Pages/Gallery/ManageAccountView.xaml` | GAL-19 |
| `Lively.UI.WinUI/Views/Pages/Gallery/ManageAccountView.xaml.cs` | None. View file. Behaviour is in `ManageAccountViewModel.cs` (GAL-19). Paired file rows: GAL-19. |
| `Lively.UI.WinUI/Views/Pages/Gallery/ReportWallpaperView.xaml` | None. Report dialog with no effect (see "Declared upstream but not implemented"). |
| `Lively.UI.WinUI/Views/Pages/Gallery/ReportWallpaperView.xaml.cs` | None. Report dialog with no effect (see "Declared upstream but not implemented"). |
| `Lively.UI.WinUI/Views/Pages/Gallery/RestoreWallpaperView.xaml` | GAL-11 |
| `Lively.UI.WinUI/Views/Pages/Gallery/RestoreWallpaperView.xaml.cs` | None. View file. Behaviour is in `RestoreWallpaperViewModel.cs` (GAL-11). Paired file rows: GAL-11. |
| `Lively.UI.WinUI/Views/Pages/Gallery/ShareWallpaperView.xaml` | GAL-21 |
| `Lively.UI.WinUI/Views/Pages/Gallery/ShareWallpaperView.xaml.cs` | None. View file. Behaviour is in `ShareWallpaperViewModel.cs` (LIB-50, LIB-53, GAL-20..21). Paired file rows: GAL-21. |
| `Lively.UI.WinUI/Views/Pages/HelpView.xaml` | UI-58 |
| `Lively.UI.WinUI/Views/Pages/HelpView.xaml.cs` | UI-58 |
| `Lively.UI.WinUI/Views/Pages/LibraryAboutView.xaml` | LIB-47 |
| `Lively.UI.WinUI/Views/Pages/LibraryAboutView.xaml.cs` | None. View file. Behaviour is in `LibraryAboutViewModel.cs` (LIB-47). Paired file rows: LIB-47. |
| `Lively.UI.WinUI/Views/Pages/LibraryView.xaml` | LIB-06, LIB-41 |
| `Lively.UI.WinUI/Views/Pages/LibraryView.xaml.cs` | SET-71, LIB-15..16, LIB-40..41, LIB-44..45 |
| `Lively.UI.WinUI/Views/Pages/Settings/FindMoreAppsView.xaml` | UI-42 |
| `Lively.UI.WinUI/Views/Pages/Settings/FindMoreAppsView.xaml.cs` | None. View file. Behaviour is in `FindMoreAppsViewModel.cs` (UI-42..43). Paired file rows: UI-42. |
| `Lively.UI.WinUI/Views/Pages/Settings/SettingsGeneralView.xaml` | L10N-09, UI-35, UI-37 |
| `Lively.UI.WinUI/Views/Pages/Settings/SettingsGeneralView.xaml.cs` | None. View file. Behaviour is in `SettingsGeneralViewModel.cs` (SET-03..04, SET-39, SET-41, LIB-54..55, L10N-02, L10N-04, UI-36, UI-38). Paired file rows: L10N-09, UI-35, UI-37. |
| `Lively.UI.WinUI/Views/Pages/Settings/SettingsPerformanceView.xaml` | UI-39..40 |
| `Lively.UI.WinUI/Views/Pages/Settings/SettingsPerformanceView.xaml.cs` | None. View file. Behaviour is in `SettingsPerformanceViewModel.cs` (UI-39, UI-41). Paired file rows: UI-39..40. |
| `Lively.UI.WinUI/Views/Pages/Settings/SettingsScreensaverView.xaml` | UI-50 |
| `Lively.UI.WinUI/Views/Pages/Settings/SettingsScreensaverView.xaml.cs` | None. View file. Behaviour is in `SettingsScreensaverViewModel.cs` (UI-50). Paired file rows: UI-50. |
| `Lively.UI.WinUI/Views/Pages/Settings/SettingsSystemView.xaml` | TASK-02..03, UI-51 |
| `Lively.UI.WinUI/Views/Pages/Settings/SettingsSystemView.xaml.cs` | None. View file. Behaviour is in `SettingsSystemViewModel.cs` (TASK-02, UI-51..53). Paired file rows: TASK-02..03, UI-51. |
| `Lively.UI.WinUI/Views/Pages/Settings/SettingsWallpaperView.xaml` | UI-44 |
| `Lively.UI.WinUI/Views/Pages/Settings/SettingsWallpaperView.xaml.cs` | None. View file. Behaviour is in `SettingsWallpaperViewModel.cs` (UI-45..49). Paired file rows: UI-44. |
| `Lively.UI.WinUI/Views/Pages/TrayMenuHelp.xaml` | UI-16 |
| `Lively.UI.WinUI/Views/Pages/TrayMenuHelp.xaml.cs` | None. View file. Paired file rows: UI-16. |
| `Lively.UI.WinUI/app.manifest` | None. Elevation and DPI awareness declaration. DPI behaviour is covered in DESK (from the core manifest); the Rust binaries need the same declaration. |

## Lively.Utility.Commandline

| File | Rows, or why there are none |
|---|---|
| `Lively.Utility.Commandline/Program.cs` | CLI-01..02 |

## Lively.Utility.ConsoleDemo

| File | Rows, or why there are none |
|---|---|
| `Lively.Utility.ConsoleDemo/Program.cs` | None. Developer demo of the gRPC client (set, list, close, settings, screensaver, command line). Not shipped; the operations it calls are RPC and CLI rows. |

## Lively.Utility.Screensaver

| File | Rows, or why there are none |
|---|---|
| `Lively.Utility.Screensaver/App.config` | None. .NET runtime configuration. No Rust equivalent. |
| `Lively.Utility.Screensaver/Com/ApplicationActivationManager.cs` | None. COM declaration used by the screensaver stub (SCR2 rows, from its Program.cs). |
| `Lively.Utility.Screensaver/Com/IApplicationActivationManager.cs` | None. COM declaration used by the screensaver stub (SCR2 rows, from its Program.cs). |
| `Lively.Utility.Screensaver/Program.cs` | SCR2-01..09 |
| `Lively.Utility.Screensaver/Properties/AssemblyInfo.cs` | None. Assembly metadata. |

## Lively.Utility.Watchdog

| File | Rows, or why there are none |
|---|---|
| `Lively.Utility.Watchdog/App.config` | None. .NET runtime configuration. No Rust equivalent. |
| `Lively.Utility.Watchdog/Program.cs` | WDOG-03..06 |
| `Lively.Utility.Watchdog/Properties/AssemblyInfo.cs` | None. Assembly metadata. |

## Lively

| File | Rows, or why there are none |
|---|---|
| `Lively/App.xaml` | None. Loads the dark theme dictionary by default (THEME and TRAY rows cover theme switching). |
| `Lively/App.xaml.cs` | START-01..07, START-09..20, START-22..25, SET-03..04, SET-55, SET-58, RPC-02 |
| `Lively/AppInitializer.cs` | START-26..29, FIRST-01..04, FIRST-07..13, SET-02, SET-08, SET-40, SET-47, SET-72, SET-77, INST-14 |
| `Lively/AssemblyInfo.cs` | None. Assembly metadata. |
| `Lively/Assets/Plugins/Mpv/LivelyProperties.json` | PROP-36 |
| `Lively/Assets/Plugins/Mpv/LivelyProperties.loc.json` | PROP-36 |
| `Lively/Commandline/CommandHandler.cs` | CLI-05..41, CLI-43..44, SET-66 |
| `Lively/Commandline/ICommandHandler.cs` | None. Interface only. Implementation: `Lively/Commandline/CommandHandler.cs` (CLI-05..41, CLI-43..44, SET-66). |
| `Lively/Converters/BoolToVisibilityConverter.cs` | None. XAML binding glue. No behaviour beyond the control that uses it. |
| `Lively/Converters/TaskbarProgressConverter.cs` | None. XAML binding glue. No behaviour beyond the control that uses it. |
| `Lively/Core/Display/DisplayManager.cs` | DISP-01..04 |
| `Lively/Core/Display/IDisplayManager.cs` | None. Interface only. Implementation: `Lively/Core/Display/DisplayManager.cs` (DISP-01..04). |
| `Lively/Core/IDesktopCore.cs` | None. Interface only. Behaviour is in the implementing class. |
| `Lively/Core/IWallpaper.cs` | None. Interface only. Behaviour is in the implementing class. |
| `Lively/Core/Suspend/IPlayback.cs` | None. Interface only. Implementation: `Lively/Core/Suspend/Playback.cs` (PAUSE-01..17, PAUSE-19, PAUSE-22..23, APPR-01..03, AUD-01..04, SET-10..16, SET-23, SET-49..50, SET-79..80, SET-83..84). |
| `Lively/Core/Suspend/Playback.cs` | PAUSE-01..17, PAUSE-19, PAUSE-22..23, APPR-01..03, AUD-01..04, SET-10..16, SET-23, SET-49..50, SET-79..80, SET-83..84 |
| `Lively/Core/Suspend/PlaybackDeferrer.cs` | DISP-11 |
| `Lively/Core/Wallpapers/DwmThumbnailPlayer.cs` | PIC-03 |
| `Lively/Core/Wallpapers/ExtPrograms.cs` | PLAY-12, APP-01..02, APP-05..07 |
| `Lively/Core/Wallpapers/PictureWinAPI.cs` | PIC-01..02 |
| `Lively/Core/Wallpapers/VideoLibVlcPlayer.cs` | LVLC-06 |
| `Lively/Core/Wallpapers/VideoMpvPlayer.cs` | PLAY-04, MPV-01..21 |
| `Lively/Core/Wallpapers/VideoVlcPlayer.cs` | VLC-01..03 |
| `Lively/Core/Wallpapers/VideoWmfProcess.cs` | WMF-01, WMF-04 |
| `Lively/Core/Wallpapers/WebCefSharpProcess.cs` | PLAY-08, PLAY-12, WEB-18, WEB-23..24 |
| `Lively/Core/Wallpapers/WebWebView2.cs` | PLAY-07, WEB-22..26 |
| `Lively/Core/Watchdog/IWatchdogService.cs` | None. Interface only. Behaviour is in the implementing class. |
| `Lively/Core/Watchdog/WatchdogProcess.cs` | WDOG-01..02 |
| `Lively/Core/WinDesktopCore.cs` | WDOG-02, PLAY-01..03, PLAY-06, DESK-01..08, DESK-10..27, DISP-06..10, DISP-12..20, AUD-05, INP-01, INP-03..06, SCR-02, SCR-04..06, SET-20, SET-27..28, SET-51, SET-57..58, SET-61, SET-66, SET-69, SET-78, SET-85..86, TASK-10 |
| `Lively/Extensions/LocalizedStringExtension.cs` | None. Helper code (window placement, title bar, pickers, localised strings, unit conversion). No behaviour beyond its callers. |
| `Lively/Extensions/ScreensaverIdleTimeExtensions.cs` | SCR-01 |
| `Lively/Extensions/WindowExtensions.cs` | None. Helper code (window placement, title bar, pickers, localised strings, unit conversion). No behaviour beyond its callers. |
| `Lively/Factories/ILivelyPropertyFactory.cs` | None. Interface only. Implementation: `Lively/Factories/LivelyPropertyFactory.cs` (FIRST-27, PLAY-09..10). |
| `Lively/Factories/IWallpaperPluginFactory.cs` | None. Interface only. Implementation: `Lively/Factories/WallpaperPluginFactory.cs` (TYPE-05..14, PLAY-05, WMF-03, WEB-20..21, WEB-30, SET-24, SET-31..35, SET-44, SET-46, SET-51..52, SET-55, SET-81..82). |
| `Lively/Factories/IWebView2UserDataFactory.cs` | None. Interface only. Implementation: `Lively/Factories/WebView2UserDataFactory.cs` (WEB-20, PKG-05). |
| `Lively/Factories/LivelyPropertyFactory.cs` | FIRST-27, PLAY-09..10 |
| `Lively/Factories/WallpaperPluginFactory.cs` | TYPE-05..14, PLAY-05, WMF-03, WEB-20..21, WEB-30, SET-24, SET-31..35, SET-44, SET-46, SET-51..52, SET-55, SET-81..82 |
| `Lively/Factories/WebView2UserDataFactory.cs` | WEB-20, PKG-05 |
| `Lively/Helpers/CaptureScreen.cs` | LIB-35..36 |
| `Lively/Helpers/SystemIdleUtil.cs` | SCR-02, SCR-04..06 |
| `Lively/Helpers/WindowsStartup.cs` | START-20..21, PKG-06 |
| `Lively/Nlog.config` | START-08 |
| `Lively/Properties/Icons.Designer.cs` | None. Generated file, skipped as the brief allowed. |
| `Lively/Properties/Resources.Designer.cs` | None. Generated file, skipped as the brief allowed. |
| `Lively/Properties/Resources.resx` | L10N-01 |
| `Lively/RPC/AppUpdateServer.cs` | RPC-20, UPD-06..08, INST-11 |
| `Lively/RPC/CommandsServer.cs` | RPC-03..05 |
| `Lively/RPC/DisplayManagerServer.cs` | RPC-06 |
| `Lively/RPC/UserSettingsServer.cs` | TRAY-03, SCR-03, RPC-07..10, THEME-03 |
| `Lively/RPC/WinDesktopCoreServer.cs` | DESK-09, RPC-11..19, RPC-22, LIB-26..29, LIB-40 |
| `Lively/Services/ResourceService.cs` | L10N-05 |
| `Lively/Services/RunnerService.cs` | TRAY-13, TRAY-21, RPC-22, RUN-01..07, PKG-07 |
| `Lively/Services/ScreensaverService.cs` | INP-10, SCR-07..25, SET-59..60, SET-64..65, SET-67..68 |
| `Lively/Services/Systray.cs` | TRAY-01..25, SET-42 |
| `Lively/Services/TranslucentTBService.cs` | TASK-01, TASK-04..15 |
| `Lively/Services/UserSettingsService.cs` | FIRST-05..06, FIRST-14..21, FIRST-24..25, SET-01, SET-72 |
| `Lively/Services/WindowService.cs` | TRAY-20, DISP-21, LIB-27, UI-59..61, UI-67 |
| `Lively/Themes/Dark.xaml` | None. WPF styles for core windows (diagnostics, log, preview). Visual only. |
| `Lively/Themes/Light.xaml` | None. WPF styles for core windows (diagnostics, log, preview). Visual only. |
| `Lively/Themes/ToolStripRendererDark.cs` | None. Tray menu colours; covered by the TRAY theme row. |
| `Lively/Themes/ToolStripRendererLight.cs` | None. Tray menu colours; covered by the TRAY theme row. |
| `Lively/ViewModels/DiagnosticViewModel.cs` | UI-59 |
| `Lively/ViewModels/LibraryPreviewViewModel.cs` | SET-36, LIB-27, LIB-35..38 |
| `Lively/Views/BlankWindow.xaml` | None. View file. Paired file rows: SCR-16. |
| `Lively/Views/BlankWindow.xaml.cs` | SCR-16 |
| `Lively/Views/DebugLog.xaml` | UI-60 |
| `Lively/Views/DebugLog.xaml.cs` | None. View file. Paired file rows: UI-60. |
| `Lively/Views/DiagnosticMenu.xaml` | UI-59 |
| `Lively/Views/DiagnosticMenu.xaml.cs` | None. View file. Paired file rows: UI-59. |
| `Lively/Views/DwmThumbnailWindow.xaml` | None. View file. Hosts behaviour covered in PIC and SCR rows. |
| `Lively/Views/DwmThumbnailWindow.xaml.cs` | None. View file. Hosts behaviour covered in PIC and SCR rows. |
| `Lively/Views/LibraryPreview.xaml` | LIB-27, UI-66..67 |
| `Lively/Views/LibraryPreview.xaml.cs` | LIB-27, LIB-38..39 |
| `Lively/Views/ScreenSaverPreview.xaml` | SCR-24 |
| `Lively/Views/ScreenSaverPreview.xaml.cs` | None. View file. Paired file rows: SCR-24. |
| `Lively/Views/SplashWindow.xaml` | UI-62 |
| `Lively/Views/SplashWindow.xaml.cs` | UI-62 |
| `Lively/Views/TransparentWindow.xaml` | None. Never created (see "Declared upstream but not implemented"). |
| `Lively/Views/TransparentWindow.xaml.cs` | None. Never created (see "Declared upstream but not implemented"). |
| `Lively/Views/WallpaperPreview.xaml` | UI-63 |
| `Lively/Views/WallpaperPreview.xaml.cs` | UI-63..65 |
| `Lively/Views/WindowCoverageDebugOverlay.xaml` | None. View file. Paired file rows: DISP-21, SET-23, SET-80, UI-61. |
| `Lively/Views/WindowCoverageDebugOverlay.xaml.cs` | DISP-21, SET-23, SET-80, UI-61 |
| `Lively/Views/WindowMsg/RawInputMsgWindow.xaml` | None. View file. Paired file rows: INP-02, INP-09..10. |
| `Lively/Views/WindowMsg/RawInputMsgWindow.xaml.cs` | INP-02, INP-09..10 |
| `Lively/Views/WindowMsg/WndProcMsgWindow.xaml` | None. View file. Paired file rows: DESK-11. |
| `Lively/Views/WindowMsg/WndProcMsgWindow.xaml.cs` | DESK-11 |
| `Lively/app.manifest` | DISP-05 |

## installer

| File | Rows, or why there are none |
|---|---|
| `installer/Languages/Arabic.isl` | INST-07 |
| `installer/License/License.txt` | INST-06 |
| `installer/Script.iss` | None. Older x86 installer (2.0.7.2). Differs from Script_x64.iss in runtimes, a "start with Windows" task and no Turkish. INST rows follow the x64 script. |
| `installer/Script_x64.iss` | INST-01..10, INST-12..16 |

## Files that are not code

Listed by project and type. None of these define behaviour beyond what is noted.

| Project | Type | Files | Why no rows |
|---|---|---|---|
| Lively.Common.Services | .csproj (1) | `Lively.Common.Services.csproj` | Build project files. |
| Lively.Common | .csproj (1) | `Lively.Common.csproj` | Build project files. |
| Lively.Gallery.Client | .csproj (1) | `Lively.Gallery.Client.csproj` | Build project files. |
| Lively.Grpc.Client | .csproj (1) | `Lively.Grpc.Client.csproj` | Build project files. |
| Lively.Grpc.Common | .csproj (1) | `Lively.Grpc.Common.csproj` | Build project files. |
| Lively.ML | .csproj (1) | `Lively.ML.csproj` | Build project files. |
| Lively.Models | .csproj (1) | `Lively.Models.csproj` | Build project files. |
| Lively.Player.CefSharp | .resx (2) | `Form1.resx`, `Resources.resx` | Core string tables; L10N rows. |
| Lively.Player.CefSharp | .csproj (1) | `Lively.Player.CefSharp.csproj` | Build project files. |
| Lively.Player.CefSharp | .settings (1) | `Settings.settings` | .NET designer settings files. |
| Lively.Player.CefSharp | .ico (1) | `appicon.ico` | Icons. |
| Lively.Player.Vlc | .resx (2) | `Form1.resx`, `Resources.resx` | Core string tables; L10N rows. |
| Lively.Player.Vlc | .csproj (1) | `Lively.Player.Vlc.csproj` | Build project files. |
| Lively.Player.Vlc | .settings (1) | `Settings.settings` | .NET designer settings files. |
| Lively.Player.Vlc | .png (1) | `icons8-loading-96.png` | Image assets. |
| Lively.Player.Vlc | .ico (1) | `appicon.ico` | Icons. |
| Lively.Player.WebView2 | .resx (2) | `Form1.resx`, `Resources.resx` | Core string tables; L10N rows. |
| Lively.Player.WebView2 | .csproj (1) | `Lively.Player.WebView2.csproj` | Build project files. |
| Lively.Player.WebView2 | .settings (1) | `Settings.settings` | .NET designer settings files. |
| Lively.Player.WebView2 | .ico (1) | `appicon.ico` | Icons. |
| Lively.Player.Wmf | .csproj (1) | `Lively.Player.Wmf.csproj` | Build project files. |
| Lively.Player.Wmf | .resx (1) | `Resources.resx` | Core string tables; L10N rows. |
| Lively.Player.Wmf | .settings (1) | `Settings.settings` | .NET designer settings files. |
| Lively.UI.Shared | .projitems (1) | `Lively.UI.Shared.projitems` | Shared-project build file. |
| Lively.UI.Shared | .shproj (1) | `Lively.UI.Shared.shproj` | Shared-project build file. |
| Lively.UI.WinUI | .ttf (1) | `CustomIcons.ttf` | Icon font. |
| Lively.UI.WinUI | .svg (4) | `icons8-error.svg`, `icons8-info.svg`, `icons8-ok.svg`, `icons8-warn.svg` | Image assets. |
| Lively.UI.WinUI | .png (68) | `LargeTile.scale-100.png`, `LargeTile.scale-125.png`, `LargeTile.scale-150.png`, `LargeTile.scale-200.png`, `LargeTile.scale-400.png`, `LockScreenLogo.scale-200.png`, `SmallTile.scale-100.png`, `SmallTile.scale-125.png`, `SmallTile.scale-150.png`, `SmallTile.scale-200.png`, `SmallTile.scale-400.png`, `SplashScreen.scale-100.png`, `SplashScreen.scale-125.png`, `SplashScreen.scale-150.png`, `SplashScreen.scale-200.png`, `SplashScreen.scale-400.png`, `Square150x150Logo.scale-100.png`, `Square150x150Logo.scale-125.png`, `Square150x150Logo.scale-150.png`, `Square150x150Logo.scale-200.png`, `Square150x150Logo.scale-400.png`, `Square44x44Logo.altform-lightunplated_targetsize-16.png`, `Square44x44Logo.altform-lightunplated_targetsize-24.png`, `Square44x44Logo.altform-lightunplated_targetsize-256.png`, `Square44x44Logo.altform-lightunplated_targetsize-32.png`, `Square44x44Logo.altform-lightunplated_targetsize-48.png`, `Square44x44Logo.altform-unplated_targetsize-16.png`, `Square44x44Logo.altform-unplated_targetsize-256.png`, `Square44x44Logo.altform-unplated_targetsize-32.png`, `Square44x44Logo.altform-unplated_targetsize-48.png`, `Square44x44Logo.scale-100.png`, `Square44x44Logo.scale-125.png`, `Square44x44Logo.scale-150.png`, `Square44x44Logo.scale-200.png`, `Square44x44Logo.scale-400.png`, `Square44x44Logo.targetsize-16.png`, `Square44x44Logo.targetsize-24.png`, `Square44x44Logo.targetsize-24_altform-unplated.png`, `Square44x44Logo.targetsize-256.png`, `Square44x44Logo.targetsize-32.png`, `Square44x44Logo.targetsize-48.png`, `StoreLogo.backup.png`, `StoreLogo.scale-100.png`, `StoreLogo.scale-125.png`, `StoreLogo.scale-150.png`, `StoreLogo.scale-200.png`, `StoreLogo.scale-400.png`, `Wide310x150Logo.scale-100.png`, `Wide310x150Logo.scale-125.png`, `Wide310x150Logo.scale-150.png`, `Wide310x150Logo.scale-200.png`, `Wide310x150Logo.scale-400.png`, `folder.png`, `icon-lively-48.png`, `icons8-application-window-96.png`, `icons8-artificial-intelligence-100.png`, `icons8-audio-96.png`, `icons8-cat-back-view-64.png`, `icons8-depth-effect-96.png`, `icons8-github-96.png`, `icons8-google-96.png`, `icons8-landscape-64.png`, `icons8-mail-96.png`, `icons8-panorama-96.png`, `icons8-reddit-96.png`, `icons8-twitter-96.png`, `icons8-wallpaper-96.png`, `icons8-youtube-96.png` | Image assets. |
| Lively.UI.WinUI | .jpg (3) | `banner-lively-1080.jpg`, `changelog-page-preview.jpg`, `patreon-page-preview.jpg` | Image assets. |
| Lively.UI.WinUI | .gif (1) | `tray-tutorial.gif` | Image asset (tray help animation). |
| Lively.UI.WinUI | .props (1) | `Directory.Build.props` | Build properties. |
| Lively.UI.WinUI | .csproj (1) | `Lively.UI.WinUI.csproj` | Build project files. |
| Lively.UI.WinUI | .resw (46) | `Resources.resw`, `Resources.resw`, `Resources.resw`, `Resources.resw`, `Resources.resw`, `Resources.resw`, `Resources.resw`, `Resources.resw`, `Resources.resw`, `Resources.resw`, `Resources.resw`, `Resources.resw`, `Resources.resw`, `Resources.resw`, `Resources.resw`, `Resources.resw`, `Resources.resw`, `Resources.resw`, `Resources.resw`, `Resources.resw`, `Resources.resw`, `Resources.resw`, `Resources.resw`, `Resources.resw`, `Resources.resw`, `Resources.resw`, `Resources.resw`, `Resources.resw`, `Resources.resw`, `Resources.resw`, `Resources.resw`, `Resources.resw`, `Resources.resw`, `Resources.resw`, `Resources.resw`, `Resources.resw`, `Resources.resw`, `Resources.resw`, `Resources.resw`, `Resources.resw`, `Resources.resw`, `Resources.resw`, `Resources.resw`, `Resources.resw`, `Resources.resw`, `Resources.resw` | UI string tables; L10N rows. |
| Lively.UI.WinUI | .ico (1) | `appicon.ico` | Icons. |
| Lively.Utility.Commandline | .csproj (1) | `Lively.Utility.Commandline.csproj` | Build project files. |
| Lively.Utility.ConsoleDemo | .csproj (1) | `Lively.Utility.ConsoleDemo.csproj` | Build project files. |
| Lively.Utility.Screensaver | .csproj (1) | `Lively.Utility.Screensaver.csproj` | Build project files. |
| Lively.Utility.Watchdog | .csproj (1) | `Lively.Utility.Watchdog.csproj` | Build project files. |
| Solution root | .sln (1) | `Lively.sln` | Solution file. |
| Lively | .csproj (1) | `Lively.csproj` | Build project files. |
| Lively | .resx (47) | `Icons.resx`, `Resources.af-ZA.resx`, `Resources.ar-AE.resx`, `Resources.az-Latn.resx`, `Resources.be-BY.resx`, `Resources.bg-BG.resx`, `Resources.bn-BD.resx`, `Resources.ca-ES.resx`, `Resources.cs-CZ.resx`, `Resources.da-DK.resx`, `Resources.de-DE.resx`, `Resources.el-GR.resx`, `Resources.es-ES.resx`, `Resources.es-MX.resx`, `Resources.fa-IR.resx`, `Resources.fi-FI.resx`, `Resources.fil-PH.resx`, `Resources.fr-FR.resx`, `Resources.ga-IE.resx`, `Resources.gl-ES.resx`, `Resources.he-IL.resx`, `Resources.hi-IN.resx`, `Resources.hu-HU.resx`, `Resources.id-ID.resx`, `Resources.it-IT.resx`, `Resources.ja-JP.resx`, `Resources.kk-KZ.resx`, `Resources.ko-KR.resx`, `Resources.lt-LT.resx`, `Resources.ms-MY.resx`, `Resources.my-MM.resx`, `Resources.nb-NO.resx`, `Resources.nl-NL.resx`, `Resources.pl-PL.resx`, `Resources.pt-BR.resx`, `Resources.pt-PT.resx`, `Resources.ro-RO.resx`, `Resources.ru-RU.resx`, `Resources.sk-SK.resx`, `Resources.sr-Cyrl.resx`, `Resources.sr-Latn.resx`, `Resources.sv-SE.resx`, `Resources.tr-TR.resx`, `Resources.uk-UA.resx`, `Resources.vi-VN.resx`, `Resources.zh-CN.resx`, `Resources.zh-Hant.resx` | Core string tables; L10N rows. |
| Lively | .ico (3) | `appicon.ico`, `appicon_grey.ico`, `appicon.ico` | Icons. |
| Lively | .png (6) | `appicon_96.png`, `icons8-application-window-96.png`, `icons8-close-96.png`, `icons8-home-screen-96.png`, `icons8-website-bug-96.png`, `splash.png` | Image assets. |
| installer | .ico (1) | `appicon_96.ico` | Icons. |
| installer | .isl (10) | `ChineseSimplified.isl`, `ChineseTraditional.isl`, `Greek.isl`, `Indonesian.isl`, `Korean.isl`, `Lithuanian.isl`, `SerbianCyrillic.isl`, `SerbianLatin.isl`, `Swedish.isl`, `Vietnamese.isl` | Installer translations; INST rows. |
| installer | .bmp (2) | `wizard_large.bmp`, `wizard_small.bmp` | Installer images. |

## Totals

- Files under `src/`: 743
- Code, XAML, proto, installer script and manifest files: 514, of which 279 have rows and 235 are explained above
- Other files: 229
