// Conversions into the generated Slint types. Included by the window binary and
// the screenshot example, after `slint::include_modules!()`.
use super::{SettingRow, UiText};

fn strings(items: impl IntoIterator<Item = String>) -> slint::ModelRc<slint::SharedString> {
    slint::ModelRc::new(slint::VecModel::from(
        items.into_iter().map(Into::into).collect::<Vec<_>>(),
    ))
}

pub fn hex(color: slint::Color) -> slint::SharedString {
    format!("#{:06X}", color.as_argb_encoded() & 0xff_ffff).into()
}

pub fn ui_text(resources: &lively_ui::Resources) -> UiText {
    let get = |field: &str| -> slint::SharedString {
        let key = lively_ui::localization::TEXTS
            .iter()
            .find(|(name, _)| *name == field)
            .map_or(field, |(_, key)| *key);
        lively_ui::localization::text(resources, key).into()
    };
    UiText {
        about_wallpaper: get("about_wallpaper"),
        show_on_disk: get("show_on_disk"),
        r#type: get("type"),
        size: get("size"),
        launch_options: get("launch_options"),
        external_app_warning: get("external_app_warning"),
        error: get("error"),
        learn_more: get("learn_more"),
        close: get("close"),
        webview_required: get("webview_required"),
        admin_warning: get("admin_warning"),
        download: get("download"),
        delete_permanent: get("delete_permanent"),
        app_rules: get("app_rules"),
        app_rules_description: get("app_rules_description"),
        choose_application: get("choose_application"),
        music_exclusion: get("music_exclusion"),
        music_exclusion_description: get("music_exclusion_description"),
        restart: get("restart"),
        restart_required: get("restart_required"),
        remove: get("remove"),
        back: get("back"),
        refresh: get("refresh"),
        metadata_title: get("metadata_title"),
        metadata_author: get("metadata_author"),
        metadata_description: get("metadata_description"),
        metadata_website: get("metadata_website"),
        save: get("save"),
        edit_metadata: get("edit_metadata"),
        please_wait: get("please_wait"),
        project_confirm: get("project_confirm"),
        all_files: get("all_files"),
        restoring: get("restoring"),
        downloading: get("downloading"),
        search: get("search"),
        add_wallpaper: get("add_wallpaper"),
        control_panel: get("control_panel"),
        right_to_left: resources.right_to_left,
        control_panel_tip: get("control_panel_tip"),
        active_wallpapers: get("active_wallpapers"),
        set: get("set"),
        customise: get("customise"),
        customise_title: get("customise_title"),
        preview: get("preview"),
        delete: get("delete"),
        share: get("share"),
        cancel: get("cancel"),
        open: get("open"),
        browse: get("browse"),
        add: get("add"),
        create_wallpaper: get("create_wallpaper"),
        picture_open: get("picture_open"),
        picture_open_description: get("picture_open_description"),
        picture_depth: get("picture_depth"),
        picture_depth_description: get("picture_depth_description"),
        depth_title: get("depth_title"),
        depth_continue: get("depth_continue"),
        depth_download_required: get("depth_download_required"),
        browse_title: get("browse_title"),
        browse_description: get("browse_description"),
        url_title: get("url_title"),
        url_description: get("url_description"),
        screen: get("screen"),
        layout_description: get("layout_description"),
        per_screen: get("per_screen"),
        span: get("span"),
        duplicate: get("duplicate"),
        pick_screen: get("pick_screen"),
        choose_display: get("choose_display"),
        screensaver_type: get("screensaver_type"),
        screensaver_type_description: get("screensaver_type_description"),
        screensaver_same: get("screensaver_same"),
        screensaver_custom: get("screensaver_custom"),
        screensaver: get("screensaver"),
        select_screensaver: get("select_screensaver"),
        screensaver_settings: get("screensaver_settings"),
        wallpaper: get("wallpaper"),
        volume: get("volume"),
        close_wallpapers: get("close_wallpapers"),
        color: get("color"),
        restore_default: get("restore_default"),
        about: get("about"),
        license: get("license"),
        privacy: get("privacy"),
        attribution: get("attribution"),
        website: get("website"),
        website_description: get("website_description"),
        documentation: get("documentation"),
        documentation_description: get("documentation_description"),
        community: get("community"),
        community_description: get("community_description"),
        report_bug: get("report_bug"),
        report_bug_description: get("report_bug_description"),
        source_code: get("source_code"),
        check_update: get("check_update"),
        install_update: get("install_update"),
        delete_title: get("delete_title"),
        delete_description: get("delete_description"),
        share_title: get("share_title"),
        export: get("export"),
        upload: get("upload"),
        copy_link: get("copy_link"),
        sign_in: get("sign_in"),
        coming_soon: get("coming_soon"),
        unsubscribe: get("unsubscribe"),
        gallery_collection: get("gallery_collection"),
        gallery_manage: get("gallery_manage"),
        gallery_profile: get("gallery_profile"),
        please_login: get("please_login"),
        welcome: get("welcome"),
        welcome_back: get("welcome_back"),
        restore_wallpapers: get("restore_wallpapers"),
        download_now: get("download_now"),
        maybe_later: get("maybe_later"),
        select_all: get("select_all"),
        select_none: get("select_none"),
        end_of_items: get("end_of_items"),
        log_out: get("log_out"),
        delete_account: get("delete_account"),
        delete_account_confirm: get("delete_account_confirm"),
        delete_account_failed: get("delete_account_failed"),
        update_completed: get("update_completed"),
        whats_new: get("whats_new"),
        convert_title: get("convert_title"),
        convert_confirm: get("convert_confirm"),
        download_in_progress: get("download_in_progress"),
        confirm_cancel: get("confirm_cancel"),
        yes: get("yes"),
        wait: get("wait"),
        settings: get("settings"),
        mute: get("mute"),
        all: get("all"),
        no_results: get("no_results"),
        more_options: get("more_options"),
        minimize: get("minimize"),
        maximize: get("maximize"),
        restore_window: get("restore_window"),
        sort_by: get("sort_by"),
        drop_here: get("drop_here"),
        layout_title: get("layout_title"),
    }
}

pub fn nav_labels(resources: &lively_ui::Resources) -> slint::ModelRc<slint::SharedString> {
    strings(
        lively_ui::localization::NAV
            .iter()
            .map(|(_, key)| resources.get(key).to_owned()),
    )
}

/// The icon of a setting (Segoe Fluent Icons).
fn setting_icon(key: &str) -> &'static str {
    use lively_ui::settings_controls::RELEASE_CHANNEL;
    match key {
        "Startup" => "\u{E7E8}",
        "SysTrayIcon" => "\u{E90D}",
        "UIMode" => "\u{E945}",
        "ApplicationTheme" => "\u{E793}",
        "ApplicationThemeBackground" => "\u{E771}",
        "Language" => "\u{E774}",
        "AudioVolumeGlobal" | "ScreensaverGlobalVolume" => "\u{E767}",
        "DisplayAudioOutput" => "\u{E7F5}",
        "WallpaperDir" => "\u{E8B7}",
        "AppFullscreenPause" => "\u{E740}",
        "AppFocusPause" => "\u{E7C4}",
        "BatteryPause" => "\u{E83F}",
        "PowerSaveModePause" => "\u{E863}",
        "RemoteDesktopPause" => "\u{E8AF}",
        "IsRestartAfterLockscreen" | "ScreensaverLockOnResume" => "\u{E72E}",
        "DisplayPauseSettings" => "\u{E7F4}",
        "ProcessMonitorAlgorithm" => "\u{E9D9}",
        "rules:open" | "music:open" => "\u{E71D}",
        "DesktopAutoWallpaper" => "\u{E91B}",
        "WallpaperScaling" => "\u{E799}",
        "InputForward" => "\u{E962}",
        "VideoPlayer" => "\u{E714}",
        "WebBrowser" => "\u{E774}",
        "VisualizerAudioDeviceId" => "\u{E8D6}",
        "ScreensaverIdleDelay" => "\u{E823}",
        "ScreensaverFadeIn" => "\u{E793}",
        "screensaver:windows" => "\u{E713}",
        "SystemTaskbarTheme" => "\u{E90E}",
        "debug:show" => "\u{EBE8}",
        "debug:export" => "\u{E74E}",
        RELEASE_CHANNEL => "\u{E895}",
        _ if key.starts_with("link:") => "\u{E897}",
        _ => "\u{E946}",
    }
}

/// Settings that only refine the one above them, and links and notices about it.
fn nested(key: &str) -> bool {
    [
        // The notice about the desktop's icons.
        "",
        "wallpapers:restart-web",
        "wallpapers:restart-music",
        "theme:colors",
        "theme:show",
        "theme:delete",
        "SelectedAudioOutputDisplay",
        "AudioOnlyOnDesktop",
        "WallpaperDirMoveExistingWallpaperNewDir",
        "MouseInputMovAlways",
        "VideoPlayerHwAccel",
        "VideoTargetColorSpaceMode",
        "CefDiskCache",
        "WebDebugPort",
    ]
    .contains(&key)
        || key.starts_with("link:")
}

/// The kind of the card that shows its choices as pictures.
const PICTURES: i32 = 8;

/// The cards of a settings page, or of every page that has something for `query`.
/// `picture` gives the picture of a theme, by its folder.
pub fn setting_rows(
    settings: &lively_models::SettingsModel,
    page: &str,
    query: &str,
    resources: &lively_ui::Resources,
    context: &lively_ui::settings_controls::Context,
    picture: impl Fn(&str) -> slint::Image,
) -> slint::ModelRc<SettingRow> {
    use lively_ui::settings_controls::{Kind, PAGES, RELEASE_CHANNEL, controls, header};
    let query = query.trim().to_lowercase();
    let mut rows = Vec::new();
    if query.is_empty() || !PAGES.contains(&page) {
        rows = controls(settings, page, resources, context);
    } else {
        for page in PAGES {
            let found: Vec<_> = controls(settings, page, resources, context)
                .into_iter()
                .filter(|row| {
                    row.kind != Kind::Header
                        && (row.label.to_lowercase().contains(&query)
                            || row.description.to_lowercase().contains(&query))
                })
                .collect();
            if found.is_empty() {
                continue;
            }
            let title = lively_ui::localization::NAV
                .iter()
                .find(|(name, _)| *name == page)
                .map_or(page, |(_, key)| resources.get(key));
            rows.push(header(title));
            rows.extend(found);
        }
    }
    // The last of the theme pictures adds one, so that needs no card of its own.
    if rows
        .iter()
        .any(|row| row.key == "ApplicationThemeBackground")
    {
        rows.retain(|row| row.key != "theme:open");
    }
    slint::ModelRc::new(slint::VecModel::from(
        rows.into_iter()
            .map(|row| {
                let themes = row.key == "ApplicationThemeBackground";
                let letters: usize = row
                    .choices
                    .iter()
                    .map(|choice| choice.label.chars().count())
                    .sum();
                let pictures: Vec<_> = if themes {
                    row.choices
                        .iter()
                        .map(|choice| picture(choice.value.as_str().unwrap_or_default()))
                        .collect()
                } else {
                    Vec::new()
                };
                SettingRow {
                    icon: setting_icon(&row.key).into(),
                    nested: query.is_empty() && row.kind != Kind::Header && nested(&row.key),
                    segmented: row.kind == Kind::Choice
                        && row.choices.len() <= 3
                        // What fits beside a long word in the smallest window; each choice also
                        // has a margin of 24 pixels.
                        && letters <= [30, 30, 30, 20][row.choices.len()]
                        && row.key != RELEASE_CHANNEL,
                    pictures: slint::ModelRc::new(slint::VecModel::from(pictures)),
                    kind: if themes { PICTURES } else { row.kind as i32 },
                    action: if themes {
                        resources.get("TextPicture").into()
                    } else {
                        row.action.into()
                    },
                    key: row.key.into(),
                    label: row.label.into(),
                    description: row.description.into(),
                    value: row.value.into(),
                    checked: row.checked,
                    number: row.number,
                    items: strings(row.choices.into_iter().map(|choice| choice.label)),
                    index: row.index,
                    enabled: row.enabled,
                    glyph: row.glyph.into(),
                }
            })
            .collect::<Vec<_>>(),
    ))
}
