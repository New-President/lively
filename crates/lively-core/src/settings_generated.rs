pub fn settings_to_wire(model: &lively_models::SettingsModel) -> settings::SettingsDataModel {
let v = serde_json::to_value(model).expect("settings serialization");
settings::SettingsDataModel {
app_version: v["AppVersion"].as_str().unwrap_or_default().to_owned(),
language: v["Language"].as_str().unwrap_or_default().to_owned(),
startup: v["Startup"].as_bool().unwrap_or_default(),
lively_zip_generate: v["LivelyZipGenerate"].as_bool().unwrap_or_default(),
is_first_run: v["IsFirstRun"].as_bool().unwrap_or_default(),
control_panel_opened: v["ControlPanelOpened"].as_bool().unwrap_or_default(),
app_focus_pause: v["AppFocusPause"].as_i64().unwrap_or_default() as i32,
app_fullscreen_pause: v["AppFullscreenPause"].as_i64().unwrap_or_default() as i32,
battery_pause: v["BatteryPause"].as_i64().unwrap_or_default() as i32,
remote_desktop_pause: v["RemoteDesktopPause"].as_i64().unwrap_or_default() as i32,
power_save_mode_pause: v["PowerSaveModePause"].as_i64().unwrap_or_default() as i32,
display_pause_settings: v["DisplayPauseSettings"].as_i64().unwrap_or_default() as i32,
live_tile: v["LiveTile"].as_bool().unwrap_or_default(),
scaler_video: v["ScalerVideo"].as_i64().unwrap_or_default() as i32,
scaler_gif: v["ScalerGif"].as_i64().unwrap_or_default() as i32,
wallpaper_arrangement: v["WallpaperArrangement"].as_i64().unwrap_or_default() as i32,
saved_url: v["SavedURL"].as_str().unwrap_or_default().to_owned(),
process_timer_interval: v["ProcessTimerInterval"].as_i64().unwrap_or_default() as i32,
wallpaper_wait_time: v["WallpaperWaitTime"].as_i64().unwrap_or_default() as i32,
safe_shutdown: v["SafeShutdown"].as_bool().unwrap_or_default(),
is_restart: v["IsRestart"].as_bool().unwrap_or_default(),
input_forward: v["InputForward"].as_i64().unwrap_or_default() as i32,
mouse_input_mov_always: v["MouseInputMovAlways"].as_bool().unwrap_or_default(),
tile_size: v["TileSize"].as_i64().unwrap_or_default() as i32,
video_player: v["VideoPlayer"].as_i64().unwrap_or_default() as i32,
video_player_hw_accel: v["VideoPlayerHwAccel"].as_bool().unwrap_or_default(),
gif_player: v["GifPlayer"].as_i64().unwrap_or_default() as i32,
web_browser: v["WebBrowser"].as_i64().unwrap_or_default() as i32,
gif_capture: v["GifCapture"].as_bool().unwrap_or_default(),
multi_file_auto_import: v["MultiFileAutoImport"].as_bool().unwrap_or_default(),
selected_display: model.selected_display.as_ref().map(settings_display_to_wire),
lively_gui_rendering: v["UIMode"].as_i64().unwrap_or_default() as i32,
wallpaper_dir: v["WallpaperDir"].as_str().unwrap_or_default().to_owned(),
wallpaper_dir_move_existing_wallpaper_new_dir: v["WallpaperDirMoveExistingWallpaperNewDir"].as_bool().unwrap_or_default(),
sys_tray_icon: v["SysTrayIcon"].as_bool().unwrap_or_default(),
auto_detect_online_streams: v["AutoDetectOnlineStreams"].as_bool().unwrap_or_default(),
extract_stream_meta_data: v["ExtractStreamMetaData"].as_bool().unwrap_or_default(),
web_debug_port: v["WebDebugPort"].as_str().unwrap_or_default().to_owned(),
wallpaper_bundle_version: v["WallpaperBundleVersion"].as_i64().unwrap_or_default() as i32,
stream_quality: v["StreamQuality"].as_i64().unwrap_or_default() as i32,
audio_volume_global: v["AudioVolumeGlobal"].as_i64().unwrap_or_default() as i32,
audio_only_on_desktop: v["AudioOnlyOnDesktop"].as_bool().unwrap_or_default(),
wallpaper_scaling: v["WallpaperScaling"].as_i64().unwrap_or_default() as i32,
cef_disk_cache: v["CefDiskCache"].as_bool().unwrap_or_default(),
debug_menu: v["DebugMenu"].as_bool().unwrap_or_default(),
test_build: v["IsBetaOptIn"].as_bool().unwrap_or_default(),
application_theme: v["ApplicationTheme"].as_i64().unwrap_or_default() as i32,
lock_screen_auto_wallpaper: v["LockScreenAutoWallpaper"].as_bool().unwrap_or_default(),
desktop_auto_wallpaper: v["DesktopAutoWallpaper"].as_bool().unwrap_or_default(),
system_taskbar_theme: v["SystemTaskbarTheme"].as_i64().unwrap_or_default() as i32,
screensaver_idle_wait: idle_to_wire(v["ScreensaverIdleDelay"].as_i64().unwrap_or_default() as i32),
screensaver_oled_warning: v["ScreensaverOledWarning"].as_bool().unwrap_or_default(),
screensaver_empty_screen_show_black: v["ScreensaverEmptyScreenShowBlack"].as_bool().unwrap_or_default(),
screensaver_lock_on_resume: v["ScreensaverLockOnResume"].as_bool().unwrap_or_default(),
process_monitor_alogorithm: v["ProcessMonitorAlgorithm"].as_i64().unwrap_or_default() as i32,
keep_awake_ui: v["KeepAwakeUI"].as_bool().unwrap_or_default(),
picture_player: v["PicturePlayer"].as_i64().unwrap_or_default() as i32,
remember_selected_screen: v["RememberSelectedScreen"].as_bool().unwrap_or_default(),
updated: v["IsUpdated"].as_bool().unwrap_or_default(),
application_theme_background: v["ApplicationThemeBackground"].as_i64().unwrap_or_default() as i32,
application_theme_background_path: v["ApplicationThemeBackgroundPath"].as_str().unwrap_or_default().to_owned(),
theme_bundle_version: v["ThemeBundleVersion"].as_i64().unwrap_or_default() as i32,
app_previous_version: v["AppPreviousVersion"].as_str().unwrap_or_default().to_owned(),
screensaver_arrangement: v["ScreensaverArragement"].as_i64().unwrap_or_default() as i32,
screensaver_type: v["ScreensaverType"].as_i64().unwrap_or_default() as i32,
updated_notify: v["IsUpdatedNotify"].as_bool().unwrap_or_default(),
screensaver_plugin_notify: v["IsScreensaverPluginNotify"].as_bool().unwrap_or_default(),
screensaver_volume_global: v["ScreensaverGlobalVolume"].as_i64().unwrap_or_default() as i32,
screensaver_fade_in: v["ScreensaverFadeIn"].as_bool().unwrap_or_default(),
video_target_color_space_mode: v["VideoTargetColorSpaceMode"].as_i64().unwrap_or_default() as i32,
display_audio_output: v["DisplayAudioOutput"].as_i64().unwrap_or_default() as i32,
selected_audio_output_display: model.selected_audio_output_display.as_ref().map(settings_display_to_wire),
visualizer_audio_device_id: v["VisualizerAudioDeviceId"].as_str().unwrap_or_default().to_owned(),
restart_after_lockscreen: v["IsRestartAfterLockscreen"].as_bool().unwrap_or_default(),
}
}
pub fn settings_from_wire(wire: settings::SettingsDataModel, model: &lively_models::SettingsModel) -> Result<lively_models::SettingsModel, Status> {
let mut v = serde_json::to_value(model).map_err(|e| Status::internal(e.to_string()))?;
if !wire.app_version.is_empty() || !v["AppVersion"].is_null() { v["AppVersion"] = serde_json::json!(wire.app_version); }
if !wire.language.is_empty() || !v["Language"].is_null() { v["Language"] = serde_json::json!(wire.language); }
v["Startup"] = serde_json::json!(wire.startup);
v["LivelyZipGenerate"] = serde_json::json!(wire.lively_zip_generate);
v["IsFirstRun"] = serde_json::json!(wire.is_first_run);
v["ControlPanelOpened"] = serde_json::json!(wire.control_panel_opened);
v["AppFocusPause"] = serde_json::json!(wire.app_focus_pause);
v["AppFullscreenPause"] = serde_json::json!(wire.app_fullscreen_pause);
v["BatteryPause"] = serde_json::json!(wire.battery_pause);
v["RemoteDesktopPause"] = serde_json::json!(wire.remote_desktop_pause);
v["PowerSaveModePause"] = serde_json::json!(wire.power_save_mode_pause);
v["DisplayPauseSettings"] = serde_json::json!(wire.display_pause_settings);
v["LiveTile"] = serde_json::json!(wire.live_tile);
v["ScalerVideo"] = serde_json::json!(wire.scaler_video);
v["ScalerGif"] = serde_json::json!(wire.scaler_gif);
v["WallpaperArrangement"] = serde_json::json!(wire.wallpaper_arrangement);
if !wire.saved_url.is_empty() || !v["SavedURL"].is_null() { v["SavedURL"] = serde_json::json!(wire.saved_url); }
v["ProcessTimerInterval"] = serde_json::json!(wire.process_timer_interval);
v["WallpaperWaitTime"] = serde_json::json!(wire.wallpaper_wait_time);
v["SafeShutdown"] = serde_json::json!(wire.safe_shutdown);
v["IsRestart"] = serde_json::json!(wire.is_restart);
v["InputForward"] = serde_json::json!(wire.input_forward);
v["MouseInputMovAlways"] = serde_json::json!(wire.mouse_input_mov_always);
v["TileSize"] = serde_json::json!(wire.tile_size);
v["VideoPlayer"] = serde_json::json!(wire.video_player);
v["VideoPlayerHwAccel"] = serde_json::json!(wire.video_player_hw_accel);
v["GifPlayer"] = serde_json::json!(wire.gif_player);
v["WebBrowser"] = serde_json::json!(wire.web_browser);
v["GifCapture"] = serde_json::json!(wire.gif_capture);
v["MultiFileAutoImport"] = serde_json::json!(wire.multi_file_auto_import);
v["SelectedDisplay"] = serde_json::to_value(wire.selected_display.map(settings_display_from_wire)).map_err(|e|Status::internal(e.to_string()))?;
v["UIMode"] = serde_json::json!(wire.lively_gui_rendering);
if !wire.wallpaper_dir.is_empty() || !v["WallpaperDir"].is_null() { v["WallpaperDir"] = serde_json::json!(wire.wallpaper_dir); }
v["WallpaperDirMoveExistingWallpaperNewDir"] = serde_json::json!(wire.wallpaper_dir_move_existing_wallpaper_new_dir);
v["SysTrayIcon"] = serde_json::json!(wire.sys_tray_icon);
v["AutoDetectOnlineStreams"] = serde_json::json!(wire.auto_detect_online_streams);
v["ExtractStreamMetaData"] = serde_json::json!(wire.extract_stream_meta_data);
if !wire.web_debug_port.is_empty() || !v["WebDebugPort"].is_null() { v["WebDebugPort"] = serde_json::json!(wire.web_debug_port); }
v["WallpaperBundleVersion"] = serde_json::json!(wire.wallpaper_bundle_version);
v["StreamQuality"] = serde_json::json!(wire.stream_quality);
v["AudioVolumeGlobal"] = serde_json::json!(wire.audio_volume_global);
v["AudioOnlyOnDesktop"] = serde_json::json!(wire.audio_only_on_desktop);
v["WallpaperScaling"] = serde_json::json!(wire.wallpaper_scaling);
v["CefDiskCache"] = serde_json::json!(wire.cef_disk_cache);
v["DebugMenu"] = serde_json::json!(wire.debug_menu);
v["IsBetaOptIn"] = serde_json::json!(wire.test_build);
v["ApplicationTheme"] = serde_json::json!(wire.application_theme);
v["LockScreenAutoWallpaper"] = serde_json::json!(wire.lock_screen_auto_wallpaper);
v["DesktopAutoWallpaper"] = serde_json::json!(wire.desktop_auto_wallpaper);
v["SystemTaskbarTheme"] = serde_json::json!(wire.system_taskbar_theme);
v["ScreensaverIdleDelay"] = serde_json::json!(idle_from_wire(wire.screensaver_idle_wait)?);
v["ScreensaverOledWarning"] = serde_json::json!(wire.screensaver_oled_warning);
v["ScreensaverEmptyScreenShowBlack"] = serde_json::json!(wire.screensaver_empty_screen_show_black);
v["ScreensaverLockOnResume"] = serde_json::json!(wire.screensaver_lock_on_resume);
v["ProcessMonitorAlgorithm"] = serde_json::json!(wire.process_monitor_alogorithm);
v["KeepAwakeUI"] = serde_json::json!(wire.keep_awake_ui);
v["PicturePlayer"] = serde_json::json!(wire.picture_player);
v["RememberSelectedScreen"] = serde_json::json!(wire.remember_selected_screen);
v["IsUpdated"] = serde_json::json!(wire.updated);
v["ApplicationThemeBackground"] = serde_json::json!(wire.application_theme_background);
if !wire.application_theme_background_path.is_empty() || !v["ApplicationThemeBackgroundPath"].is_null() { v["ApplicationThemeBackgroundPath"] = serde_json::json!(wire.application_theme_background_path); }
v["ThemeBundleVersion"] = serde_json::json!(wire.theme_bundle_version);
if !wire.app_previous_version.is_empty() || !v["AppPreviousVersion"].is_null() { v["AppPreviousVersion"] = serde_json::json!(wire.app_previous_version); }
v["ScreensaverArragement"] = serde_json::json!(wire.screensaver_arrangement);
v["ScreensaverType"] = serde_json::json!(wire.screensaver_type);
v["IsUpdatedNotify"] = serde_json::json!(wire.updated_notify);
v["IsScreensaverPluginNotify"] = serde_json::json!(wire.screensaver_plugin_notify);
v["ScreensaverGlobalVolume"] = serde_json::json!(wire.screensaver_volume_global);
v["ScreensaverFadeIn"] = serde_json::json!(wire.screensaver_fade_in);
v["VideoTargetColorSpaceMode"] = serde_json::json!(wire.video_target_color_space_mode);
v["DisplayAudioOutput"] = serde_json::json!(wire.display_audio_output);
v["SelectedAudioOutputDisplay"] = serde_json::to_value(wire.selected_audio_output_display.map(settings_display_from_wire)).map_err(|e|Status::internal(e.to_string()))?;
if !wire.visualizer_audio_device_id.is_empty() || !v["VisualizerAudioDeviceId"].is_null() { v["VisualizerAudioDeviceId"] = serde_json::json!(wire.visualizer_audio_device_id); }
v["IsRestartAfterLockscreen"] = serde_json::json!(wire.restart_after_lockscreen);
serde_json::from_value(v).map_err(|e| Status::invalid_argument(e.to_string()))
}
