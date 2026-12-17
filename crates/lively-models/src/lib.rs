//! Portable Lively 2.x data contracts. Field names and enum numbers match Newtonsoft.Json.
//! All objects retain unknown properties; use `from_slice` to accept a UTF-8 BOM.
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use serde_json::{Map, Value};
pub type ExtraFields = Map<String, Value>;
/// Read JSON, including files written with a UTF-8 BOM.
pub fn from_slice<T: serde::de::DeserializeOwned>(bytes: &[u8]) -> Result<T, serde_json::Error> {
    serde_json::from_slice(bytes.strip_prefix(&[0xef, 0xbb, 0xbf]).unwrap_or(bytes))
}
fn take_case(map: &mut ExtraFields, name: &str) -> Option<Value> {
    let keys: Vec<_> = map
        .keys()
        .filter(|k| k.eq_ignore_ascii_case(name))
        .cloned()
        .collect();
    let mut value = None;
    for key in keys {
        value = map.shift_remove(&key);
    }
    value
}
macro_rules! model {
    ($name:ident { $($field:ident : $ty:ty => $wire:literal = $default:expr),* $(,)? }) => {
        #[doc = concat!("JSON contract for upstream `", stringify!($name), "`.")]
        #[derive(Debug, Clone, PartialEq, Serialize)]
        pub struct $name {
            $(#[doc = concat!("Upstream `", $wire, "` property.")]
            #[serde(rename = $wire)] pub $field: $ty,)*
            /// Unrecognized properties, preserved when saving.
            #[serde(flatten)] pub extra: ExtraFields,
        }
        impl Default for $name {
            fn default() -> Self { Self { $($field: $default,)* extra: ExtraFields::new() } }
        }
        impl<'de> Deserialize<'de> for $name {
            fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
                let mut map = ExtraFields::deserialize(d)?;
                let mut result = Self::default();
                $(if let Some(value) = take_case(&mut map, $wire) {
                    result.$field = serde_json::from_value(value).map_err(serde::de::Error::custom)?;
                })*
                result.extra = map;
                Ok(result)
            }
        }
    }
}
macro_rules! numeric_enum {
    ($name:ident { $($variant:ident = $number:expr),* $(,)? }) => {
        #[doc = concat!("Upstream `", stringify!($name), "`; unknown integer values are retained.")]
        #[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize)]
        #[serde(transparent)]
        pub struct $name(pub i32);
        #[allow(non_upper_case_globals)]
        impl $name { $(#[doc = stringify!($variant)] pub const $variant: Self = Self($number);)* }
        impl<'de> Deserialize<'de> for $name {
            fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
                let value = Value::deserialize(d)?;
                if let Some(n) = value.as_i64().and_then(|n| i32::try_from(n).ok()) { return Ok(Self(n)); }
                if let Some(s) = value.as_str() {
                    $(if s.eq_ignore_ascii_case(stringify!($variant)) { return Ok(Self::$variant); })*
                    if let Ok(n) = s.parse() { return Ok(Self(n)); }
                }
                Err(serde::de::Error::custom(concat!("invalid ", stringify!($name))))
            }
        }
    }
}

numeric_enum! { WallpaperCreateType { none = 0, depthmap = 1 } }

numeric_enum! { AppRules { pause = 0, ignore = 1, kill = 2 } }

numeric_enum! { AppTheme { Auto = 0, Light = 1, Dark = 2 } }

numeric_enum! { AppThemeBackground { default_mica = 0, default_acrylic = 1, dynamic = 2, custom = 3 } }

numeric_enum! { AudioPauseAlgorithm { none = 0, cursor = 1, primaryscreen = 2 } }

numeric_enum! { ContentPageType { library = 0, gallery = 1, appupdate = 2, settingsGeneral = 3, settingsPerformance = 4, settingsWallpaper = 5, settingsScreensaver = 6, settingsSystem = 7 } }

numeric_enum! { DialogPageType { controlPanelWallpaper = 0, controlPanelScreensaver = 1, controlPanelCustomise = 2 } }

numeric_enum! { DisplayAudioMode { selection = 0, all = 1 } }

numeric_enum! { DisplayIdentificationMode { deviceName = 0, deviceId = 1, screenLayout = 2 } }

numeric_enum! { DisplayPause { perdisplay = 0, all = 1 } }

numeric_enum! { InputForwardMode { off = 0, mouse = 1, mousekeyboard = 2 } }

numeric_enum! { LivelyGifPlayer { win10Img = 0, libmpvExt = 1, mpv = 2, libvlcExt = 3 } }

numeric_enum! { LivelyGUIState { normal = 0, lite = 1, headless = 2 } }

numeric_enum! { LivelyMediaPlayer { wmf = 0, libvlc = 1, libvlcExt = 2, libmpv = 3, libmpvExt = 4, mpv = 5, vlc = 6 } }

numeric_enum! { LivelyPicturePlayer { picture = 0, winApi = 1, mpv = 2, wmf = 3 } }

numeric_enum! { LivelyWebBrowser { cef = 0, webview2 = 1 } }

numeric_enum! { PlaybackPolicy { automatic = 0, alwaysPaused = 1 } }

numeric_enum! { ProcessMonitorAlgorithm { foreground = 0, all = 1, gamemode = 2, grid = 3 } }

numeric_enum! { ScreensaverIdleTime { none = 0, min1 = 1, min2 = 2, min3 = 3, min5 = 5, min10 = 10, min15 = 15, min20 = 20, min25 = 25, min30 = 30, min45 = 45, min60 = 60, min120 = 120 } }

numeric_enum! { ScreensaverType { wallpaper = 0, different = 1 } }

numeric_enum! { StreamQualitySuggestion { Lowest = 0, Low = 1, LowMedium = 2, Medium = 3, MediumHigh = 4, High = 5, Highest = 6 } }

numeric_enum! { TargetColorspaceHintMode { target = 0, source = 1, sourceDynamic = 2 } }

numeric_enum! { TaskbarTheme { none = 0, clear = 1, blur = 2, fluent = 3, color = 4, wallpaper = 5, wallpaperFluent = 6 } }

numeric_enum! { UpdateWallpaperType { changed = 0, remove = 1, done = 2 } }

numeric_enum! { WallpaperArrangement { per = 0, span = 1, duplicate = 2 } }

numeric_enum! { WallpaperScaler { none = 0, fill = 1, uniform = 2, uniformFill = 3, auto = 4 } }

numeric_enum! { WallpaperType { app = 0, web = 1, webaudio = 2, url = 3, bizhawk = 4, unity = 5, godot = 6, video = 7, gif = 8, unityaudio = 9, videostream = 10, picture = 11 } }

numeric_enum! { WebContentType { none = 0, shadertoy = 1, youtube = 2, generic = 3 } }

numeric_enum! { WebPageType { online = 0, local = 1 } }

numeric_enum! { ReportType { Other = 0, WrongGenre = 1, NudityViolence = 2, CopyrightViolation = 3, Spam = 4 } }

numeric_enum! { SortingType { AllTimeTop = 0, Newest = 1, Trending = 2 } }

numeric_enum! { VoteType { Downvote = 0, Upvote = 1 } }

numeric_enum! { ConsoleMessageType { log = 0, error = 1, console = 2 } }

numeric_enum! { MessageType { msg_hwnd = 0, msg_console = 1, msg_wploaded = 2, msg_screenshot = 3, cmd_reload = 4, cmd_close = 5, cmd_screenshot = 6, cmd_suspend = 7, cmd_resume = 8, cmd_volume = 9, lsp_perfcntr = 10, lsp_nowplaying = 11, lp_slider = 12, lp_textbox = 13, lp_dropdown = 14, lp_fdropdown = 15, lp_button = 16, lp_cpicker = 17, lp_chekbox = 18, lp_dropdown_scaler = 19 } }

numeric_enum! { ScreenshotFormat { jpeg = 0, png = 1, webp = 2, bmp = 3 } }

numeric_enum! { AppUpdateStatus { uptodate = 0, available = 1, invalid = 2, notchecked = 3, error = 4 } }

numeric_enum! { ThemeType { picture = 0, shader = 1 } }

numeric_enum! { ExplorerItemType { Folder = 0, File = 1 } }

model! { SettingsModel {
    app_version: Option<String> => "AppVersion" = Some(default_app_version()),
    app_previous_version: Option<String> => "AppPreviousVersion" = Some(String::new()),
    language: Option<String> => "Language" = Some(String::new()),
    startup: bool => "Startup" = true,
    generate_tile: bool => "GenerateTile" = true,
    lively_zip_generate: bool => "LivelyZipGenerate" = false,
    water_mark_tile: bool => "WaterMarkTile" = true,
    is_first_run: bool => "IsFirstRun" = true,
    control_panel_opened: bool => "ControlPanelOpened" = false,
    app_focus_pause: AppRules => "AppFocusPause" = AppRules::ignore,
    app_fullscreen_pause: AppRules => "AppFullscreenPause" = AppRules::pause,
    battery_pause: AppRules => "BatteryPause" = AppRules::ignore,
    remote_desktop_pause: AppRules => "RemoteDesktopPause" = AppRules::pause,
    power_save_mode_pause: AppRules => "PowerSaveModePause" = AppRules::ignore,
    display_pause_settings: DisplayPause => "DisplayPauseSettings" = Default::default(),
    process_monitor_algorithm: ProcessMonitorAlgorithm => "ProcessMonitorAlgorithm" = ProcessMonitorAlgorithm::grid,
    live_tile: bool => "LiveTile" = Default::default(),
    scaler_video: WallpaperScaler => "ScalerVideo" = WallpaperScaler::fill,
    scaler_gif: WallpaperScaler => "ScalerGif" = WallpaperScaler::fill,
    wallpaper_arrangement: WallpaperArrangement => "WallpaperArrangement" = WallpaperArrangement::per,
    saved_url: Option<String> => "SavedURL" = Some("https://livelywallpaper.net/demo".into()),
    ignore_update_tag: Option<String> => "IgnoreUpdateTag" = None,
    process_timer_interval: i32 => "ProcessTimerInterval" = 500,
    wallpaper_wait_time: i32 => "WallpaperWaitTime" = 20000,
    safe_shutdown: bool => "SafeShutdown" = true,
    is_restart: bool => "IsRestart" = false,
    input_forward: InputForwardMode => "InputForward" = InputForwardMode::mouse,
    mouse_input_mov_always: bool => "MouseInputMovAlways" = true,
    tile_size: i32 => "TileSize" = 1,
    display_identification: DisplayIdentificationMode => "DisplayIdentification" = DisplayIdentificationMode::deviceId,
    video_player: LivelyMediaPlayer => "VideoPlayer" = LivelyMediaPlayer::mpv,
    video_player_hw_accel: bool => "VideoPlayerHwAccel" = true,
    gif_player: LivelyGifPlayer => "GifPlayer" = LivelyGifPlayer::mpv,
    picture_player: LivelyPicturePlayer => "PicturePlayer" = LivelyPicturePlayer::mpv,
    web_browser: LivelyWebBrowser => "WebBrowser" = LivelyWebBrowser::webview2,
    gif_capture: bool => "GifCapture" = true,
    multi_file_auto_import: bool => "MultiFileAutoImport" = true,
    selected_display: Option<DisplayMonitor> => "SelectedDisplay" = None,
    ui_mode: LivelyGUIState => "UIMode" = LivelyGUIState::normal,
    wallpaper_dir: Option<String> => "WallpaperDir" = Some(default_wallpaper_dir()),
    wallpaper_dir_move_existing_wallpaper_new_dir: bool => "WallpaperDirMoveExistingWallpaperNewDir" = true,
    sys_tray_icon: bool => "SysTrayIcon" = true,
    auto_detect_online_streams: bool => "AutoDetectOnlineStreams" = true,
    is_video_player_for_streams: bool => "IsVideoPlayerForStreams" = false,
    extract_stream_meta_data: bool => "ExtractStreamMetaData" = true,
    web_debug_port: Option<String> => "WebDebugPort" = Some(String::new()),
    wallpaper_bundle_version: i32 => "WallpaperBundleVersion" = -1,
    stream_quality: StreamQualitySuggestion => "StreamQuality" = StreamQualitySuggestion::High,
    audio_volume_global: i32 => "AudioVolumeGlobal" = 75,
    audio_only_on_desktop: bool => "AudioOnlyOnDesktop" = true,
    wallpaper_scaling: WallpaperScaler => "WallpaperScaling" = WallpaperScaler::fill,
    cef_disk_cache: bool => "CefDiskCache" = false,
    debug_menu: bool => "DebugMenu" = false,
    is_beta_opt_in: bool => "IsBetaOptIn" = false,
    application_theme: AppTheme => "ApplicationTheme" = AppTheme::Dark,
    lock_screen_auto_wallpaper: bool => "LockScreenAutoWallpaper" = false,
    desktop_auto_wallpaper: bool => "DesktopAutoWallpaper" = false,
    system_taskbar_theme: TaskbarTheme => "SystemTaskbarTheme" = TaskbarTheme::none,
    screensaver_type: ScreensaverType => "ScreensaverType" = ScreensaverType::wallpaper,
    screensaver_arragement: WallpaperArrangement => "ScreensaverArragement" = WallpaperArrangement::per,
    screensaver_idle_delay: ScreensaverIdleTime => "ScreensaverIdleDelay" = ScreensaverIdleTime::none,
    screensaver_oled_warning: bool => "ScreensaverOledWarning" = false,
    screensaver_empty_screen_show_black: bool => "ScreensaverEmptyScreenShowBlack" = true,
    screensaver_lock_on_resume: bool => "ScreensaverLockOnResume" = false,
    screensaver_global_volume: i32 => "ScreensaverGlobalVolume" = 0,
    screensaver_fade_in: bool => "ScreensaverFadeIn" = false,
    screensaver_grace_period: i32 => "ScreensaverGracePeriod" = 5,
    screensaver_lock_wait_timeout: i32 => "ScreensaverLockWaitTimeout" = 5,
    screensaver_audio_idle_check: bool => "ScreensaverAudioIdleCheck" = true,
    keep_awake_ui: bool => "KeepAwakeUI" = false,
    remember_selected_screen: bool => "RememberSelectedScreen" = true,
    is_updated: bool => "IsUpdated" = false,
    is_updated_notify: bool => "IsUpdatedNotify" = false,
    visualizer_audio_device_id: Option<String> => "VisualizerAudioDeviceId" = Some(String::new()),
    is_screensaver_plugin_notify: bool => "IsScreensaverPluginNotify" = true,
    application_theme_background_path: Option<String> => "ApplicationThemeBackgroundPath" = None,
    application_theme_background: AppThemeBackground => "ApplicationThemeBackground" = AppThemeBackground::default_mica,
    theme_bundle_version: i32 => "ThemeBundleVersion" = -1,
    taskbar_crash_time_out_delay: i32 => "TaskbarCrashTimeOutDelay" = 30,
    process_monitor_grid_tile_coverage_threshold: f64 => "ProcessMonitorGridTileCoverageThreshold" = 0.05,
    process_monitor_grid_tile_size: i32 => "ProcessMonitorGridTileSize" = 50,
    video_target_color_space_mode: TargetColorspaceHintMode => "VideoTargetColorSpaceMode" = TargetColorspaceHintMode::target,
    display_audio_output: DisplayAudioMode => "DisplayAudioOutput" = DisplayAudioMode::all,
    selected_audio_output_display: Option<DisplayMonitor> => "SelectedAudioOutputDisplay" = None,
    is_restart_after_lockscreen: bool => "IsRestartAfterLockscreen" = false,
    is_worker_w_parent: bool => "IsWorkerWParent" = false,
} }

/// The Rust product's folder below `%LOCALAPPDATA%` (`lively_common::Identity::Rust`).
/// A default must never point at an installed upstream Lively.
pub const RUST_DATA_FOLDER: &str = "Lively Wallpaper Rust";
/// Upstream's folder, for a fixture or a deliberate replacement install only.
pub const UPSTREAM_DATA_FOLDER: &str = "Lively Wallpaper";

fn default_wallpaper_dir() -> String {
    std::path::PathBuf::from(std::env::var_os("LOCALAPPDATA").unwrap_or_default())
        .join(RUST_DATA_FOLDER)
        .join("Library")
        .to_string_lossy()
        .into_owned()
}
impl SettingsModel {
    /// Supply host assembly version and local application-data root explicitly, with
    /// upstream's data folder: the layout of a legacy fixture. A real default profile uses
    /// [`Self::for_data_folder`] with [`RUST_DATA_FOLDER`].
    pub fn for_environment(
        version: impl Into<String>,
        local_app_data: impl AsRef<std::path::Path>,
    ) -> Self {
        Self::for_data_folder(version, local_app_data, UPSTREAM_DATA_FOLDER)
    }
    /// As [`Self::for_environment`], naming the data folder below the local application-data
    /// root.
    pub fn for_data_folder(
        version: impl Into<String>,
        local_app_data: impl AsRef<std::path::Path>,
        folder: &str,
    ) -> Self {
        Self {
            app_version: Some(version.into()),
            wallpaper_dir: Some(
                local_app_data
                    .as_ref()
                    .join(folder)
                    .join("Library")
                    .to_string_lossy()
                    .into_owned(),
            ),
            ..Self::default()
        }
    }
}

model! { LivelyInfoModel {
    app_version: Option<String> => "AppVersion" = Some(default_app_version()),
    title: Option<String> => "Title" = None,
    thumbnail: Option<String> => "Thumbnail" = None,
    preview: Option<String> => "Preview" = None,
    desc: Option<String> => "Desc" = None,
    author: Option<String> => "Author" = None,
    license: Option<String> => "License" = None,
    contact: Option<String> => "Contact" = None,
    kind: WallpaperType => "Type" = WallpaperType::web,
    file_name: Option<String> => "FileName" = None,
    arguments: Option<String> => "Arguments" = None,
    is_absolute_path: bool => "IsAbsolutePath" = Default::default(),
    id: Option<String> => "Id" = None,
    tags: Option<Vec<String>> => "Tags" = None,
    version: i32 => "Version" = Default::default(),
} }

model! { ThemeModel {
    app_version: Option<String> => "AppVersion" = Some(default_app_version()),
    name: Option<String> => "Name" = None,
    description: Option<String> => "Description" = None,
    contact: Option<String> => "Contact" = None,
    license: Option<String> => "License" = None,
    file: Option<String> => "File" = None,
    preview: Option<String> => "Preview" = None,
    accent_color: Option<String> => "AccentColor" = None,
    kind: ThemeType => "Type" = Default::default(),
    tags: Option<Vec<String>> => "Tags" = None,
} }

model! { LivelyInfoLocalizationFile {
    languages: Option<indexmap::IndexMap<String, LivelyInfoModel>> => "Languages" = None,
} }

model! { ScreenSaverLayoutModel {
    layout: WallpaperArrangement => "Layout" = Default::default(),
    wallpapers: Option<Vec<WallpaperLayoutModel>> => "Wallpapers" = None,
} }

model! { WallpaperLayoutModel {
    display: Option<DisplayMonitor> => "LivelyScreen" = None,
    lively_info_path: Option<String> => "LivelyInfoPath" = None,
} }

model! { ApplicationRulesModel {
    app_name: Option<String> => "AppName" = None,
    rule: AppRules => "Rule" = Default::default(),
} }

model! { AppMusicExclusionRuleModel {
    app_name: Option<String> => "AppName" = None,
    app_path: Option<String> => "AppPath" = None,
} }

model! { ApplicationModel {
    app_name: Option<String> => "AppName" = None,
    app_path: Option<String> => "AppPath" = None,
    app_icon: Option<String> => "AppIcon" = None,
} }

model! { LibraryModel {
    is_subscribed: bool => "IsSubscribed" = Default::default(),
    is_downloading: bool => "IsDownloading" = Default::default(),
    is_ready_to_set: bool => "IsReadyToSet" = true,
    downloading_progress: f32 => "DownloadingProgress" = Default::default(),
    downloading_progress_text: Option<String> => "DownloadingProgressText" = Some("-/- MB".into()),
    lively_info: Option<LivelyInfoModel> => "LivelyInfo" = None,
    file_path: Option<String> => "FilePath" = None,
    lively_info_folder_path: Option<String> => "LivelyInfoFolderPath" = None,
    lively_info_localization_path: Option<String> => "LivelyInfoLocalizationPath" = None,
    lively_property_localization_path: Option<String> => "LivelyPropertyLocalizationPath" = None,
    image_path: Option<String> => "ImagePath" = None,
    preview_clip_path: Option<String> => "PreviewClipPath" = None,
    thumbnail_path: Option<String> => "ThumbnailPath" = None,
    lively_property_path: Option<String> => "LivelyPropertyPath" = None,
    title: Option<String> => "Title" = None,
    author: Option<String> => "Author" = None,
    desc: Option<String> => "Desc" = None,
} }

model! { LanguageModel {
    display_name: Option<String> => "DisplayName" = None,
    code: Option<String> => "Code" = None,
} }

model! { ScreenLayoutModel {
    screen: Option<DisplayMonitor> => "Screen" = None,
    normalized_bounds: Rectangle => "NormalizedBounds" = Default::default(),
    is_selected: bool => "IsSelected" = Default::default(),
    screen_image_path: Option<String> => "ScreenImagePath" = None,
    lively_property_path: Option<String> => "LivelyPropertyPath" = None,
    screen_title: Option<String> => "ScreenTitle" = None,
} }

model! { HardwareUsageEventArgs {
    name_cpu: Option<String> => "NameCpu" = None,
    name_gpu: Option<String> => "NameGpu" = None,
    name_net_card: Option<String> => "NameNetCard" = None,
    current_cpu: f32 => "CurrentCpu" = Default::default(),
    current_gpu3_d: f32 => "CurrentGpu3D" = Default::default(),
    current_ram_avail: f32 => "CurrentRamAvail" = Default::default(),
    current_net_down: f32 => "CurrentNetDown" = Default::default(),
    current_net_up: f32 => "CurrentNetUp" = Default::default(),
    total_ram: i64 => "TotalRam" = Default::default(),
} }

model! { NowPlayingEventArgs {
    album_artist: Option<String> => "AlbumArtist" = None,
    album_title: Option<String> => "AlbumTitle" = None,
    album_track_count: i32 => "AlbumTrackCount" = Default::default(),
    artist: Option<String> => "Artist" = None,
    genres: Option<Vec<String>> => "Genres" = None,
    playback_type: Option<String> => "PlaybackType" = None,
    subtitle: Option<String> => "Subtitle" = None,
    thumbnail: Option<String> => "Thumbnail" = None,
    title: Option<String> => "Title" = None,
    track_number: i32 => "TrackNumber" = Default::default(),
} }

model! { IntPtr {
    value: i64 => "value" = 0,
} }

/// System.Drawing.Rectangle serializes using its invariant string converter.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Rectangle {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
}
impl Rectangle {
    pub const fn new(x: i32, y: i32, width: i32, height: i32) -> Self {
        Self {
            x,
            y,
            width,
            height,
        }
    }
    pub fn right(self) -> i64 {
        i64::from(self.x) + i64::from(self.width)
    }
    pub fn bottom(self) -> i64 {
        i64::from(self.y) + i64::from(self.height)
    }
}
impl Serialize for Rectangle {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(&format!(
            "{}, {}, {}, {}",
            self.x, self.y, self.width, self.height
        ))
    }
}
impl<'de> Deserialize<'de> for Rectangle {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let text = String::deserialize(d)?;
        let numbers: Result<Vec<i32>, _> = text.split(',').map(|n| n.trim().parse()).collect();
        let n = numbers.map_err(serde::de::Error::custom)?;
        match n.as_slice() {
            [x, y, w, h] => Ok(Self::new(*x, *y, *w, *h)),
            _ => Err(serde::de::Error::custom("expected x, y, width, height")),
        }
    }
}

model! { DisplayMonitor {
    bounds: Rectangle => "Bounds" = Rectangle::default(),
    device_id: Option<String> => "DeviceId" = Some(String::new()),
    device_name: Option<String> => "DeviceName" = Some(String::new()),
    display_name: Option<String> => "DisplayName" = Some(String::new()),
    h_monitor: IntPtr => "HMonitor" = IntPtr::default(),
    index: i32 => "Index" = 0,
    is_primary: bool => "IsPrimary" = false,
    working_area: Rectangle => "WorkingArea" = Rectangle::default(),
    is_stale: bool => "isStale" = false,
} }

model! { LivelyButton {
    kind: MessageType => "Type" = MessageType::lp_button,
    name: Option<String> => "Name" = None,
    is_default: bool => "IsDefault" = Default::default(),
} }

model! { LivelyCheckbox {
    kind: MessageType => "Type" = MessageType::lp_chekbox,
    name: Option<String> => "Name" = None,
    value: bool => "Value" = Default::default(),
} }

model! { LivelyCloseCmd {
    kind: MessageType => "Type" = MessageType::cmd_close,
} }

model! { LivelyColorPicker {
    kind: MessageType => "Type" = MessageType::lp_cpicker,
    name: Option<String> => "Name" = None,
    value: Option<String> => "Value" = None,
} }

model! { LivelyDropdown {
    kind: MessageType => "Type" = MessageType::lp_dropdown,
    name: Option<String> => "Name" = None,
    value: i32 => "Value" = Default::default(),
} }

model! { LivelyDropdownScaler {
    kind: MessageType => "Type" = MessageType::lp_dropdown_scaler,
    name: Option<String> => "Name" = None,
    value: i32 => "Value" = Default::default(),
} }

model! { LivelyFolderDropdown {
    kind: MessageType => "Type" = MessageType::lp_fdropdown,
    name: Option<String> => "Name" = None,
    value: Option<String> => "Value" = None,
} }

model! { LivelyMessageConsole {
    kind: MessageType => "Type" = MessageType::msg_console,
    message: Option<String> => "Message" = None,
    category: ConsoleMessageType => "Category" = Default::default(),
} }

model! { LivelyMessageHwnd {
    kind: MessageType => "Type" = MessageType::msg_hwnd,
    hwnd: i64 => "Hwnd" = Default::default(),
} }

model! { LivelyMessageScreenshot {
    kind: MessageType => "Type" = MessageType::msg_screenshot,
    file_name: Option<String> => "FileName" = None,
    success: bool => "Success" = Default::default(),
} }

model! { LivelyMessageWallpaperLoaded {
    kind: MessageType => "Type" = MessageType::msg_wploaded,
    success: bool => "Success" = Default::default(),
} }

model! { LivelyReloadCmd {
    kind: MessageType => "Type" = MessageType::cmd_reload,
} }

model! { LivelyResumeCmd {
    kind: MessageType => "Type" = MessageType::cmd_resume,
} }

model! { LivelyScreenshotCmd {
    kind: MessageType => "Type" = MessageType::cmd_screenshot,
    format: ScreenshotFormat => "Format" = Default::default(),
    file_path: Option<String> => "FilePath" = None,
    delay: u32 => "Delay" = Default::default(),
} }

model! { LivelySlider {
    kind: MessageType => "Type" = MessageType::lp_slider,
    name: Option<String> => "Name" = None,
    value: f64 => "Value" = Default::default(),
    step: f64 => "Step" = Default::default(),
} }

model! { LivelySuspendCmd {
    kind: MessageType => "Type" = MessageType::cmd_suspend,
} }

model! { LivelySystemInformation {
    kind: MessageType => "Type" = MessageType::lsp_perfcntr,
    info: Option<HardwareUsageEventArgs> => "Info" = None,
} }

model! { LivelySystemNowPlaying {
    kind: MessageType => "Type" = MessageType::lsp_nowplaying,
    info: Option<NowPlayingEventArgs> => "Info" = None,
} }

model! { LivelyTextBox {
    kind: MessageType => "Type" = MessageType::lp_textbox,
    name: Option<String> => "Name" = None,
    value: Option<String> => "Value" = None,
} }

model! { LivelyVolumeCmd {
    kind: MessageType => "Type" = MessageType::cmd_volume,
    volume: i32 => "Volume" = Default::default(),
} }

/// A player IPC message, dispatched by its numeric `Type`. Unknown messages survive forwarding.
#[derive(Debug, Clone, PartialEq)]
pub enum IpcMessage {
    LivelyButton(LivelyButton),
    LivelyCheckbox(LivelyCheckbox),
    LivelyCloseCmd(LivelyCloseCmd),
    LivelyColorPicker(LivelyColorPicker),
    LivelyDropdown(LivelyDropdown),
    LivelyDropdownScaler(LivelyDropdownScaler),
    LivelyFolderDropdown(LivelyFolderDropdown),
    LivelyMessageConsole(LivelyMessageConsole),
    LivelyMessageHwnd(LivelyMessageHwnd),
    LivelyMessageScreenshot(LivelyMessageScreenshot),
    LivelyMessageWallpaperLoaded(LivelyMessageWallpaperLoaded),
    LivelyReloadCmd(LivelyReloadCmd),
    LivelyResumeCmd(LivelyResumeCmd),
    LivelyScreenshotCmd(LivelyScreenshotCmd),
    LivelySlider(LivelySlider),
    LivelySuspendCmd(LivelySuspendCmd),
    LivelySystemInformation(LivelySystemInformation),
    LivelySystemNowPlaying(LivelySystemNowPlaying),
    LivelyTextBox(LivelyTextBox),
    LivelyVolumeCmd(LivelyVolumeCmd),
    Unknown(Value),
}
impl Serialize for IpcMessage {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        match self {
            Self::LivelyButton(m) => m.serialize(s),
            Self::LivelyCheckbox(m) => m.serialize(s),
            Self::LivelyCloseCmd(m) => m.serialize(s),
            Self::LivelyColorPicker(m) => m.serialize(s),
            Self::LivelyDropdown(m) => m.serialize(s),
            Self::LivelyDropdownScaler(m) => m.serialize(s),
            Self::LivelyFolderDropdown(m) => m.serialize(s),
            Self::LivelyMessageConsole(m) => m.serialize(s),
            Self::LivelyMessageHwnd(m) => m.serialize(s),
            Self::LivelyMessageScreenshot(m) => m.serialize(s),
            Self::LivelyMessageWallpaperLoaded(m) => m.serialize(s),
            Self::LivelyReloadCmd(m) => m.serialize(s),
            Self::LivelyResumeCmd(m) => m.serialize(s),
            Self::LivelyScreenshotCmd(m) => m.serialize(s),
            Self::LivelySlider(m) => m.serialize(s),
            Self::LivelySuspendCmd(m) => m.serialize(s),
            Self::LivelySystemInformation(m) => m.serialize(s),
            Self::LivelySystemNowPlaying(m) => m.serialize(s),
            Self::LivelyTextBox(m) => m.serialize(s),
            Self::LivelyVolumeCmd(m) => m.serialize(s),
            Self::Unknown(v) => v.serialize(s),
        }
    }
}
impl<'de> Deserialize<'de> for IpcMessage {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let value = Value::deserialize(d)?;
        let tag = value
            .as_object()
            .and_then(|o| o.iter().rev().find(|(k, _)| k.eq_ignore_ascii_case("Type")))
            .and_then(|(_, v)| v.as_i64());
        match tag {
            Some(16) => serde_json::from_value(value)
                .map(Self::LivelyButton)
                .map_err(serde::de::Error::custom),
            Some(18) => serde_json::from_value(value)
                .map(Self::LivelyCheckbox)
                .map_err(serde::de::Error::custom),
            Some(5) => serde_json::from_value(value)
                .map(Self::LivelyCloseCmd)
                .map_err(serde::de::Error::custom),
            Some(17) => serde_json::from_value(value)
                .map(Self::LivelyColorPicker)
                .map_err(serde::de::Error::custom),
            Some(14) => serde_json::from_value(value)
                .map(Self::LivelyDropdown)
                .map_err(serde::de::Error::custom),
            Some(19) => serde_json::from_value(value)
                .map(Self::LivelyDropdownScaler)
                .map_err(serde::de::Error::custom),
            Some(15) => serde_json::from_value(value)
                .map(Self::LivelyFolderDropdown)
                .map_err(serde::de::Error::custom),
            Some(1) => serde_json::from_value(value)
                .map(Self::LivelyMessageConsole)
                .map_err(serde::de::Error::custom),
            Some(0) => serde_json::from_value(value)
                .map(Self::LivelyMessageHwnd)
                .map_err(serde::de::Error::custom),
            Some(3) => serde_json::from_value(value)
                .map(Self::LivelyMessageScreenshot)
                .map_err(serde::de::Error::custom),
            Some(2) => serde_json::from_value(value)
                .map(Self::LivelyMessageWallpaperLoaded)
                .map_err(serde::de::Error::custom),
            Some(4) => serde_json::from_value(value)
                .map(Self::LivelyReloadCmd)
                .map_err(serde::de::Error::custom),
            Some(8) => serde_json::from_value(value)
                .map(Self::LivelyResumeCmd)
                .map_err(serde::de::Error::custom),
            Some(6) => serde_json::from_value(value)
                .map(Self::LivelyScreenshotCmd)
                .map_err(serde::de::Error::custom),
            Some(12) => serde_json::from_value(value)
                .map(Self::LivelySlider)
                .map_err(serde::de::Error::custom),
            Some(7) => serde_json::from_value(value)
                .map(Self::LivelySuspendCmd)
                .map_err(serde::de::Error::custom),
            Some(10) => serde_json::from_value(value)
                .map(Self::LivelySystemInformation)
                .map_err(serde::de::Error::custom),
            Some(11) => serde_json::from_value(value)
                .map(Self::LivelySystemNowPlaying)
                .map_err(serde::de::Error::custom),
            Some(13) => serde_json::from_value(value)
                .map(Self::LivelyTextBox)
                .map_err(serde::de::Error::custom),
            Some(9) => serde_json::from_value(value)
                .map(Self::LivelyVolumeCmd)
                .map_err(serde::de::Error::custom),
            _ => Ok(Self::Unknown(value)),
        }
    }
}

model! { ButtonModel {
    text: Option<String> => "text" = None,
    kind: String => "type" = "button".into(),
    help: Option<String> => "help" = None,
    value: Option<String> => "value" = None,
} }

model! { CheckboxModel {
    text: Option<String> => "text" = None,
    kind: String => "type" = "checkbox".into(),
    help: Option<String> => "help" = None,
    value: bool => "value" = Default::default(),
} }

model! { ColorPickerModel {
    text: Option<String> => "text" = None,
    kind: String => "type" = "color".into(),
    help: Option<String> => "help" = None,
    value: Option<String> => "value" = None,
} }

model! { DropdownModel {
    text: Option<String> => "text" = None,
    kind: String => "type" = "dropdown".into(),
    help: Option<String> => "help" = None,
    value: i32 => "value" = Default::default(),
    items: Option<Vec<String>> => "items" = None,
} }

model! { FolderDropdownModel {
    text: Option<String> => "text" = None,
    kind: String => "type" = "folderDropdown".into(),
    help: Option<String> => "help" = None,
    value: Option<String> => "value" = None,
    folder: Option<String> => "folder" = None,
    filter: Option<String> => "filter" = None,
} }

model! { LabelModel {
    text: Option<String> => "text" = None,
    kind: String => "type" = "label".into(),
    help: Option<String> => "help" = None,
    value: Option<String> => "value" = None,
} }

model! { ScalerDropdownModel {
    text: Option<String> => "text" = None,
    kind: String => "type" = "scalerDropdown".into(),
    help: Option<String> => "help" = None,
    value: i32 => "value" = Default::default(),
    items: Option<Vec<String>> => "items" = None,
} }

model! { SliderModel {
    text: Option<String> => "text" = None,
    kind: String => "type" = "slider".into(),
    help: Option<String> => "help" = None,
    min: f64 => "min" = Default::default(),
    max: f64 => "max" = Default::default(),
    value: f64 => "value" = Default::default(),
    step: f64 => "step" = 1.0,
} }

model! { TextboxModel {
    text: Option<String> => "text" = None,
    kind: String => "type" = "textbox".into(),
    help: Option<String> => "help" = None,
    value: Option<String> => "value" = None,
} }

/// Ordered property controls from LivelyProperties.json.
pub type LivelyProperties = indexmap::IndexMap<String, ControlModel>;
/// A polymorphic Lively property control. The dictionary key is its name.
#[derive(Debug, Clone, PartialEq)]
pub enum ControlModel {
    ButtonModel(ButtonModel),
    CheckboxModel(CheckboxModel),
    ColorPickerModel(ColorPickerModel),
    DropdownModel(DropdownModel),
    FolderDropdownModel(FolderDropdownModel),
    LabelModel(LabelModel),
    ScalerDropdownModel(ScalerDropdownModel),
    SliderModel(SliderModel),
    TextboxModel(TextboxModel),
    Unknown(Value),
}
impl Serialize for ControlModel {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        match self {
            Self::ButtonModel(v) => v.serialize(s),
            Self::CheckboxModel(v) => v.serialize(s),
            Self::ColorPickerModel(v) => v.serialize(s),
            Self::DropdownModel(v) => v.serialize(s),
            Self::FolderDropdownModel(v) => v.serialize(s),
            Self::LabelModel(v) => v.serialize(s),
            Self::ScalerDropdownModel(v) => v.serialize(s),
            Self::SliderModel(v) => v.serialize(s),
            Self::TextboxModel(v) => v.serialize(s),
            Self::Unknown(v) => v.serialize(s),
        }
    }
}
impl<'de> Deserialize<'de> for ControlModel {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let value = Value::deserialize(d)?;
        let tag = value
            .as_object()
            .and_then(|o| o.iter().rev().find(|(k, _)| k.eq_ignore_ascii_case("type")))
            .and_then(|(_, v)| v.as_str());
        match tag.map(str::to_ascii_lowercase).as_deref() {
            Some("button") => serde_json::from_value(value)
                .map(Self::ButtonModel)
                .map_err(serde::de::Error::custom),
            Some("checkbox") => serde_json::from_value(value)
                .map(Self::CheckboxModel)
                .map_err(serde::de::Error::custom),
            Some("color") => serde_json::from_value(value)
                .map(Self::ColorPickerModel)
                .map_err(serde::de::Error::custom),
            Some("dropdown") => serde_json::from_value(value)
                .map(Self::DropdownModel)
                .map_err(serde::de::Error::custom),
            Some("folderdropdown") => serde_json::from_value(value)
                .map(Self::FolderDropdownModel)
                .map_err(serde::de::Error::custom),
            Some("label") => serde_json::from_value(value)
                .map(Self::LabelModel)
                .map_err(serde::de::Error::custom),
            Some("scalerdropdown") => serde_json::from_value(value)
                .map(Self::ScalerDropdownModel)
                .map_err(serde::de::Error::custom),
            Some("slider") => serde_json::from_value(value)
                .map(Self::SliderModel)
                .map_err(serde::de::Error::custom),
            Some("textbox") => serde_json::from_value(value)
                .map(Self::TextboxModel)
                .map_err(serde::de::Error::custom),
            _ => Ok(Self::Unknown(value)),
        }
    }
}

model! { LocalizedStrings {
    text: Option<String> => "text" = None,
    value: Option<String> => "value" = None,
    help: Option<String> => "help" = None,
    items: Option<Vec<String>> => "items" = None,
} }

pub type LocalizationLanguage = indexmap::IndexMap<String, LocalizedStrings>;

model! { LocalizationFile {
    languages: Option<indexmap::IndexMap<String, LocalizationLanguage>> => "Languages" = None,
} }

impl DisplayMonitor {
    /// Match upstream's display identity comparison independently of mutable bounds/labels.
    pub fn same_device(&self, other: &Self) -> bool {
        self.device_id == other.device_id
    }
}
impl LibraryModel {
    /// Set the display title, replacing blank or null text with upstream's placeholder.
    pub fn set_title(&mut self, value: Option<String>) {
        self.title = Some(library_text(value))
    }
    /// Set the displayed author, replacing blank or null text with a placeholder.
    pub fn set_author(&mut self, value: Option<String>) {
        self.author = Some(library_text(value))
    }
    /// Set the displayed description, replacing blank or null text with a placeholder.
    pub fn set_desc(&mut self, value: Option<String>) {
        self.desc = Some(library_text(value))
    }
}
fn library_text(value: Option<String>) -> String {
    value
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| "---".into())
}

/// Numeric assembly version understood by upstream System.Version consumers.
pub fn default_app_version() -> String {
    format!(
        "{}.{}.{}.0",
        env!("CARGO_PKG_VERSION_MAJOR"),
        env!("CARGO_PKG_VERSION_MINOR"),
        env!("CARGO_PKG_VERSION_PATCH")
    )
}
