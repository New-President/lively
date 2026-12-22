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
    }
}

pub fn nav_labels(resources: &lively_ui::Resources) -> slint::ModelRc<slint::SharedString> {
    strings(
        lively_ui::localization::NAV
            .iter()
            .map(|(_, key)| resources.get(key).to_owned()),
    )
}

pub fn image(thumbnail: &lively_ui::thumbnails::Thumbnail) -> slint::Image {
    slint::Image::from_rgba8(
        slint::SharedPixelBuffer::<slint::Rgba8Pixel>::clone_from_slice(
            &thumbnail.rgba,
            thumbnail.width,
            thumbnail.height,
        ),
    )
}

pub fn setting_rows(
    settings: &lively_models::SettingsModel,
    page: &str,
    resources: &lively_ui::Resources,
    context: &lively_ui::settings_controls::Context,
) -> slint::ModelRc<SettingRow> {
    slint::ModelRc::new(slint::VecModel::from(
        lively_ui::settings_controls::controls(settings, page, resources, context)
            .into_iter()
            .map(|row| SettingRow {
                key: row.key.into(),
                kind: row.kind as i32,
                label: row.label.into(),
                description: row.description.into(),
                value: row.value.into(),
                action: row.action.into(),
                checked: row.checked,
                number: row.number,
                items: strings(row.choices.into_iter().map(|choice| choice.label)),
                index: row.index,
                enabled: row.enabled,
                glyph: row.glyph.into(),
            })
            .collect::<Vec<_>>(),
    ))
}
