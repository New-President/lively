use lively_ipc::settings::SettingsDataModel;
use lively_models::SettingsModel;
pub fn from_wire(wire: &SettingsDataModel) -> SettingsModel {
    SettingsModel {
        app_version: Some(wire.app_version.clone()),
        selected_display: wire.selected_display.as_ref().map(display_from_wire),
        selected_audio_output_display: wire
            .selected_audio_output_display
            .as_ref()
            .map(display_from_wire),
        language: Some(wire.language.clone()),
        startup: wire.startup,
        lively_zip_generate: wire.lively_zip_generate,
        is_first_run: wire.is_first_run,
        control_panel_opened: wire.control_panel_opened,
        app_focus_pause: lively_models::AppRules(wire.app_focus_pause),
        app_fullscreen_pause: lively_models::AppRules(wire.app_fullscreen_pause),
        battery_pause: lively_models::AppRules(wire.battery_pause),
        remote_desktop_pause: lively_models::AppRules(wire.remote_desktop_pause),
        power_save_mode_pause: lively_models::AppRules(wire.power_save_mode_pause),
        display_pause_settings: lively_models::DisplayPause(wire.display_pause_settings),
        live_tile: wire.live_tile,
        scaler_video: lively_models::WallpaperScaler(wire.scaler_video),
        scaler_gif: lively_models::WallpaperScaler(wire.scaler_gif),
        wallpaper_arrangement: lively_models::WallpaperArrangement(wire.wallpaper_arrangement),
        saved_url: Some(wire.saved_url.clone()),
        process_timer_interval: wire.process_timer_interval,
        wallpaper_wait_time: wire.wallpaper_wait_time,
        safe_shutdown: wire.safe_shutdown,
        is_restart: wire.is_restart,
        input_forward: lively_models::InputForwardMode(wire.input_forward),
        mouse_input_mov_always: wire.mouse_input_mov_always,
        tile_size: wire.tile_size,
        video_player: lively_models::LivelyMediaPlayer(wire.video_player),
        video_player_hw_accel: wire.video_player_hw_accel,
        gif_player: lively_models::LivelyGifPlayer(wire.gif_player),
        web_browser: lively_models::LivelyWebBrowser(wire.web_browser),
        gif_capture: wire.gif_capture,
        multi_file_auto_import: wire.multi_file_auto_import,
        ui_mode: lively_models::LivelyGUIState(wire.lively_gui_rendering),
        wallpaper_dir: Some(wire.wallpaper_dir.clone()),
        wallpaper_dir_move_existing_wallpaper_new_dir: wire
            .wallpaper_dir_move_existing_wallpaper_new_dir,
        sys_tray_icon: wire.sys_tray_icon,
        auto_detect_online_streams: wire.auto_detect_online_streams,
        extract_stream_meta_data: wire.extract_stream_meta_data,
        web_debug_port: Some(wire.web_debug_port.clone()),
        wallpaper_bundle_version: wire.wallpaper_bundle_version,
        stream_quality: lively_models::StreamQualitySuggestion(wire.stream_quality),
        audio_volume_global: wire.audio_volume_global,
        audio_only_on_desktop: wire.audio_only_on_desktop,
        wallpaper_scaling: lively_models::WallpaperScaler(wire.wallpaper_scaling),
        cef_disk_cache: wire.cef_disk_cache,
        debug_menu: wire.debug_menu,
        application_theme: lively_models::AppTheme(wire.application_theme),
        lock_screen_auto_wallpaper: wire.lock_screen_auto_wallpaper,
        desktop_auto_wallpaper: wire.desktop_auto_wallpaper,
        system_taskbar_theme: lively_models::TaskbarTheme(wire.system_taskbar_theme),
        screensaver_idle_delay: lively_models::ScreensaverIdleTime(idle_minutes(
            wire.screensaver_idle_wait,
        )),
        screensaver_oled_warning: wire.screensaver_oled_warning,
        screensaver_empty_screen_show_black: wire.screensaver_empty_screen_show_black,
        screensaver_lock_on_resume: wire.screensaver_lock_on_resume,
        process_monitor_algorithm: lively_models::ProcessMonitorAlgorithm(
            wire.process_monitor_alogorithm,
        ),
        keep_awake_ui: wire.keep_awake_ui,
        picture_player: lively_models::LivelyPicturePlayer(wire.picture_player),
        remember_selected_screen: wire.remember_selected_screen,
        is_updated: wire.updated,
        application_theme_background: lively_models::AppThemeBackground(
            wire.application_theme_background,
        ),
        application_theme_background_path: Some(wire.application_theme_background_path.clone()),
        theme_bundle_version: wire.theme_bundle_version,
        app_previous_version: Some(wire.app_previous_version.clone()),
        screensaver_arragement: lively_models::WallpaperArrangement(wire.screensaver_arrangement),
        screensaver_type: lively_models::ScreensaverType(wire.screensaver_type),
        is_updated_notify: wire.updated_notify,
        is_screensaver_plugin_notify: wire.screensaver_plugin_notify,
        screensaver_global_volume: wire.screensaver_volume_global,
        screensaver_fade_in: wire.screensaver_fade_in,
        video_target_color_space_mode: lively_models::TargetColorspaceHintMode(
            wire.video_target_color_space_mode,
        ),
        display_audio_output: lively_models::DisplayAudioMode(wire.display_audio_output),
        visualizer_audio_device_id: Some(wire.visualizer_audio_device_id.clone()),
        is_restart_after_lockscreen: wire.restart_after_lockscreen,
        ..Default::default()
    }
}
pub fn to_wire(value: &SettingsModel, previous: &SettingsDataModel) -> SettingsDataModel {
    SettingsDataModel {
        app_version: value.app_version.clone().unwrap_or_default(),
        selected_display: value
            .selected_display
            .as_ref()
            .map(display_to_wire)
            .or_else(|| previous.selected_display.clone()),
        selected_audio_output_display: value
            .selected_audio_output_display
            .as_ref()
            .map(display_to_wire)
            .or_else(|| previous.selected_audio_output_display.clone()),
        language: value.language.clone().unwrap_or_default(),
        startup: value.startup,
        lively_zip_generate: value.lively_zip_generate,
        is_first_run: value.is_first_run,
        control_panel_opened: value.control_panel_opened,
        app_focus_pause: value.app_focus_pause.0,
        app_fullscreen_pause: value.app_fullscreen_pause.0,
        battery_pause: value.battery_pause.0,
        remote_desktop_pause: value.remote_desktop_pause.0,
        power_save_mode_pause: value.power_save_mode_pause.0,
        display_pause_settings: value.display_pause_settings.0,
        live_tile: value.live_tile,
        scaler_video: value.scaler_video.0,
        scaler_gif: value.scaler_gif.0,
        wallpaper_arrangement: value.wallpaper_arrangement.0,
        saved_url: value.saved_url.clone().unwrap_or_default(),
        process_timer_interval: value.process_timer_interval,
        wallpaper_wait_time: value.wallpaper_wait_time,
        safe_shutdown: value.safe_shutdown,
        is_restart: value.is_restart,
        input_forward: value.input_forward.0,
        mouse_input_mov_always: value.mouse_input_mov_always,
        tile_size: value.tile_size,
        video_player: value.video_player.0,
        video_player_hw_accel: value.video_player_hw_accel,
        gif_player: value.gif_player.0,
        web_browser: value.web_browser.0,
        gif_capture: value.gif_capture,
        multi_file_auto_import: value.multi_file_auto_import,
        lively_gui_rendering: value.ui_mode.0,
        wallpaper_dir: value.wallpaper_dir.clone().unwrap_or_default(),
        wallpaper_dir_move_existing_wallpaper_new_dir: value
            .wallpaper_dir_move_existing_wallpaper_new_dir,
        sys_tray_icon: value.sys_tray_icon,
        auto_detect_online_streams: value.auto_detect_online_streams,
        extract_stream_meta_data: value.extract_stream_meta_data,
        web_debug_port: value.web_debug_port.clone().unwrap_or_default(),
        wallpaper_bundle_version: value.wallpaper_bundle_version,
        stream_quality: value.stream_quality.0,
        audio_volume_global: value.audio_volume_global,
        audio_only_on_desktop: value.audio_only_on_desktop,
        wallpaper_scaling: value.wallpaper_scaling.0,
        cef_disk_cache: value.cef_disk_cache,
        debug_menu: value.debug_menu,
        application_theme: value.application_theme.0,
        lock_screen_auto_wallpaper: value.lock_screen_auto_wallpaper,
        desktop_auto_wallpaper: value.desktop_auto_wallpaper,
        system_taskbar_theme: value.system_taskbar_theme.0,
        screensaver_idle_wait: idle_index(value.screensaver_idle_delay.0),
        screensaver_oled_warning: value.screensaver_oled_warning,
        screensaver_empty_screen_show_black: value.screensaver_empty_screen_show_black,
        screensaver_lock_on_resume: value.screensaver_lock_on_resume,
        process_monitor_alogorithm: value.process_monitor_algorithm.0,
        keep_awake_ui: value.keep_awake_ui,
        picture_player: value.picture_player.0,
        remember_selected_screen: value.remember_selected_screen,
        updated: value.is_updated,
        application_theme_background: value.application_theme_background.0,
        application_theme_background_path: value
            .application_theme_background_path
            .clone()
            .unwrap_or_default(),
        theme_bundle_version: value.theme_bundle_version,
        app_previous_version: value.app_previous_version.clone().unwrap_or_default(),
        screensaver_arrangement: value.screensaver_arragement.0,
        screensaver_type: value.screensaver_type.0,
        updated_notify: value.is_updated_notify,
        screensaver_plugin_notify: value.is_screensaver_plugin_notify,
        screensaver_volume_global: value.screensaver_global_volume,
        screensaver_fade_in: value.screensaver_fade_in,
        video_target_color_space_mode: value.video_target_color_space_mode.0,
        display_audio_output: value.display_audio_output.0,
        visualizer_audio_device_id: value.visualizer_audio_device_id.clone().unwrap_or_default(),
        restart_after_lockscreen: value.is_restart_after_lockscreen,
        ..previous.clone()
    }
}

// RPC encodes the selection index; Settings.json uses minutes. Retain unknown values.
fn idle_minutes(index: i32) -> i32 {
    [0, 1, 2, 3, 5, 10, 15, 20, 25, 30, 45, 60, 120]
        .get(index as usize)
        .copied()
        .unwrap_or(index)
}
fn idle_index(minutes: i32) -> i32 {
    [0, 1, 2, 3, 5, 10, 15, 20, 25, 30, 45, 60, 120]
        .iter()
        .position(|n| *n == minutes)
        .map_or(minutes, |index| index as i32)
}

fn display_from_wire(
    d: &lively_ipc::settings::GetScreensResponse,
) -> lively_models::DisplayMonitor {
    let rect = |r: &Option<lively_ipc::settings::Rectangle>| {
        r.as_ref()
            .map(|r| lively_models::Rectangle::new(r.x, r.y, r.width, r.height))
            .unwrap_or_default()
    };
    lively_models::DisplayMonitor {
        device_id: Some(d.device_id.clone()),
        device_name: Some(d.device_name.clone()),
        display_name: Some(d.display_name.clone()),
        index: d.index,
        is_primary: d.is_primary,
        h_monitor: lively_models::IntPtr {
            value: i64::from(d.h_monitor),
            ..Default::default()
        },
        bounds: rect(&d.bounds),
        working_area: rect(&d.working_area),
        ..Default::default()
    }
}
fn display_to_wire(d: &lively_models::DisplayMonitor) -> lively_ipc::settings::GetScreensResponse {
    let rect = |r: lively_models::Rectangle| lively_ipc::settings::Rectangle {
        x: r.x,
        y: r.y,
        width: r.width,
        height: r.height,
    };
    lively_ipc::settings::GetScreensResponse {
        device_id: d.device_id.clone().unwrap_or_default(),
        device_name: d.device_name.clone().unwrap_or_default(),
        display_name: d.display_name.clone().unwrap_or_default(),
        index: d.index,
        is_primary: d.is_primary,
        h_monitor: d.h_monitor.value as i32,
        bounds: Some(rect(d.bounds)),
        working_area: Some(rect(d.working_area)),
    }
}
