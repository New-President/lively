//! Resource loading is dispatched on the existing worker, including OS language lookup.
use crate::{Resources, UiError};
use lively_common::localization::LANGUAGES;
use std::{collections::BTreeMap, io::Read};

/// Every language of `resources`, as `build.rs` packed it.
static PACKED: &[(&str, &[u8])] = include!(concat!(env!("OUT_DIR"), "/languages.rs"));

/// The texts of a language by their upstream names.
pub(crate) fn texts(culture: &str) -> Result<Option<BTreeMap<String, String>>, UiError> {
    let unpack = |packed: &[u8]| {
        let mut texts = String::new();
        flate2::read::DeflateDecoder::new(packed)
            .read_to_string(&mut texts)
            .map_err(|e| UiError(e.to_string()))?;
        Ok::<_, UiError>(texts)
    };
    let Some((_, packed)) = PACKED
        .iter()
        .find(|(name, _)| name.eq_ignore_ascii_case(culture))
    else {
        return Ok(None);
    };
    let keys = unpack(include_bytes!(concat!(env!("OUT_DIR"), "/keys")))?;
    let texts = unpack(packed)?;
    let texts = keys.split('\0').zip(texts.split('\0'));
    Ok(Some(
        texts.map(|(key, text)| (key.into(), text.into())).collect(),
    ))
}

pub fn is_valid_culture_tag(language: &str) -> bool {
    !language.is_empty()
        && language
            .split('-')
            .all(|part| !part.is_empty() && part.bytes().all(|b| b.is_ascii_alphanumeric()))
}

pub fn resolve_culture(language: &str, preferred: &[String]) -> String {
    let candidate = if language.is_empty() {
        preferred.first().map_or("en-US", String::as_str)
    } else {
        language
    };
    LANGUAGES
        .iter()
        .find(|(_, code)| code.eq_ignore_ascii_case(candidate))
        .map_or("en-US", |(_, code)| *code)
        .into()
}

/// Update `resources` for `language`, resolving empty strings from `preferred`.
/// Invalid culture tags such as `"not a culture"` are ignored (`L10N-06`).
pub fn set_culture_with_preferred(
    resources: &mut Resources,
    language: &str,
    preferred: &[String],
) -> Result<bool, UiError> {
    if !language.is_empty() && !is_valid_culture_tag(language) {
        return Ok(false);
    }
    let culture = resolve_culture(language, preferred);
    *resources = Resources::load(&culture)?;
    Ok(true)
}

/// Upstream's `WallpaperType` names; product names stay untranslated (`L10N-07`).
pub fn wallpaper_type_label(kind: i32, resources: &Resources) -> String {
    use lively_models::WallpaperType as Type;
    let key = match Type(kind) {
        Type::unity | Type::unityaudio => return "Unity".into(),
        Type::godot => return "Godot".into(),
        Type::bizhawk => return "Bizhawk".into(),
        Type::gif => return "Gif".into(),
        Type::app => "Application.Text",
        Type::web | Type::url => "Website.Header",
        Type::webaudio => "AudioGroup.Text",
        Type::video => "TextVideo",
        Type::videostream => "TextWebStream",
        Type::picture => "TextPicture",
        _ => "TextError",
    };
    resources.get(key).into()
}

/// The culture of wallpaper texts. Unlike the window's texts they may exist in
/// any language, so an unset language is the one of Windows.
pub fn metadata_culture(language: &str) -> String {
    if !language.is_empty() {
        return language.into();
    }
    preferred_ui_languages()
        .ok()
        .and_then(|preferred| preferred.into_iter().next())
        .unwrap_or_else(|| "en-US".into())
}

pub fn load(language: &str) -> Result<Resources, UiError> {
    let culture = resolve_culture(language, &preferred_ui_languages()?);
    Resources::load(&culture)
}

#[cfg(windows)]
pub fn preferred_ui_languages() -> Result<Vec<String>, UiError> {
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetUserPreferredUILanguages(
            flags: u32,
            count: *mut u32,
            buffer: *mut u16,
            length: *mut u32,
        ) -> i32;
    }
    let (mut count, mut length) = (0, 0);
    // SAFETY: first call queries the size; all output pointers are valid.
    if unsafe { GetUserPreferredUILanguages(8, &mut count, std::ptr::null_mut(), &mut length) } == 0
    {
        return Err(UiError(std::io::Error::last_os_error().to_string()));
    }
    let mut buffer = vec![0u16; length as usize];
    // SAFETY: buffer is allocated for the requested UTF-16 MULTI_SZ length.
    if unsafe { GetUserPreferredUILanguages(8, &mut count, buffer.as_mut_ptr(), &mut length) } == 0
    {
        return Err(UiError(std::io::Error::last_os_error().to_string()));
    }
    Ok(buffer
        .split(|c| *c == 0)
        .filter(|s| !s.is_empty())
        .map(String::from_utf16_lossy)
        .collect())
}
#[cfg(not(windows))]
pub fn preferred_ui_languages() -> Result<Vec<String>, UiError> {
    Ok(vec!["en-US".into()])
}

/// Page ids used by the window and the upstream resource that names each.
pub const NAV: &[(&str, &str)] = &[
    ("Library", "TitleLibrary"),
    ("Gallery", "TitleGallery"),
    ("General", "TitleGeneral"),
    ("Performance", "TitlePerformance"),
    ("Wallpaper", "TitleWallpaper.Content"),
    ("Screensaver", "TitleScreensaver.Content"),
    ("System", "System.Text"),
    ("Updates", "TitleUpdates"),
    ("About", "About.Label"),
    ("Help", "Help.Label"),
];

/// Every fixed string of the window: the field of `UiText` in `ui/text.slint`
/// and its upstream resource. A key that starts with `=` is literal text that
/// upstream itself leaves untranslated.
pub const TEXTS: &[(&str, &str)] = &[
    ("about_wallpaper", "AboutMenu.Text"),
    ("show_on_disk", "ShowOnDisk.Text"),
    ("type", "WallpaperType.Text"),
    ("size", "WallpaperInstallSize.Text"),
    ("launch_options", "TextWallpaperCommandlineArgs"),
    ("external_app_warning", "DescriptionExternalAppWarning"),
    ("error", "TextError"),
    ("learn_more", "TextLearnMore.Text"),
    ("close", "TextClose"),
    ("webview_required", "WebViewRequired.Message"),
    ("admin_warning", "RunningAsAdminWarning.Message"),
    ("download", "TextDownload.Content"),
    ("delete_permanent", "DescriptionDeleteConfirmation"),
    ("app_rules", "AppRules.Header"),
    ("app_rules_description", "DescriptionAppRules"),
    ("choose_application", "TitleChooseApplication.Text"),
    ("music_exclusion", "AppMusicExclusion.Header"),
    (
        "music_exclusion_description",
        "AppMusicExclusion.Description",
    ),
    ("restart", "RestartCommand.Content"),
    ("restart_required", "WallpaperRestartRequiredNotify.Message"),
    ("remove", "TextRemove"),
    ("back", "TextBack"),
    ("refresh", "TextGo"),
    ("metadata_title", "Title.Text"),
    ("metadata_author", "Author.Text"),
    ("metadata_description", "Description.Text"),
    ("metadata_website", "Website.Header"),
    ("save", "TextSave.Content"),
    ("edit_metadata", "EditWallpaper.Text"),
    ("please_wait", "PleaseWait.Text"),
    ("project_confirm", "DescriptionConfirmProjectDirectory.Text"),
    ("all_files", "TextAllFiles"),
    ("restoring", "DescriptionRestoringWallpaper"),
    ("downloading", "TitleDownloadProgress.Text"),
    ("search", "SearchBox.PlaceholderText"),
    ("add_wallpaper", "AddWallpaperDrop.Text"),
    ("control_panel", "ControlPanel.Title"),
    ("control_panel_tip", "ControlPanel.Subtitle"),
    ("active_wallpapers", "ActiveWallpapers.Label"),
    ("set", "SetWallpaper.Text"),
    ("customise", "Customise.Text"),
    ("customise_title", "TitleCustomise.Content"),
    ("preview", "PreviewWallpaper.Text"),
    ("delete", "DeleteWallpaper.Text"),
    ("share", "TextShare.Text"),
    ("cancel", "Cancel.Content"),
    ("open", "TextOpen.Content"),
    ("browse", "TextBrowse"),
    ("add", "TextAdd"),
    ("create_wallpaper", "TitleCreateWallpaper.Content"),
    ("picture_open", "TextOpen.Content"),
    (
        "picture_open_description",
        "TitleCreateWallpaperOpenItem.Description",
    ),
    ("picture_depth", "TitleDepthWallpaperItem.Content"),
    (
        "picture_depth_description",
        "DescriptionDepthWallpaperItem.Content",
    ),
    ("depth_title", "TitleDepthWallpaper.Content"),
    ("depth_continue", "TextContinue.Content"),
    (
        "depth_download_required",
        "DescriptionDownloadRequired.Text",
    ),
    ("browse_title", "AddWallpaperFileBrowse.Header"),
    ("browse_description", "AddWallpaperFileBrowse.Description"),
    ("url_title", "EnterUrl.Header"),
    ("url_description", "EnterUrl.Description"),
    ("screen", "TextScreen"),
    ("layout_description", "WallpaperLayout.Description"),
    ("per_screen", "WallpaperLayoutPerScreen.Text"),
    ("span", "WallpaperLayoutSpan.Text"),
    ("duplicate", "WallpaperLayoutDuplicate.Text"),
    ("pick_screen", "WallpaperLayoutScreenPicker.Content"),
    ("choose_display", "DescriptionScreenLayout"),
    ("screensaver_type", "Screensaver.Header"),
    ("screensaver_type_description", "Screensaver.Description"),
    ("screensaver_same", "ScreensaverModeSameWallpaper.Text"),
    (
        "screensaver_custom",
        "ScreensaverModeDifferentWallpaper.Text",
    ),
    ("screensaver", "TitleScreensaver.Content"),
    ("select_screensaver", "SelectScreensaverCustomMode.Text"),
    ("screensaver_settings", "ScreensaverDialogSettings.Header"),
    ("wallpaper", "TitleWallpaper.Content"),
    ("volume", "Audio.Header"),
    ("close_wallpapers", "TextCloseWallpapers"),
    ("color", "AppThemeColor.Header"),
    ("restore_default", "=Restore default"),
    ("about", "AboutMe.Text"),
    ("license", "LicenseLink.Content"),
    ("privacy", "PrivacyPolicyLink.Content"),
    ("attribution", "AttributionLink.Content"),
    ("website", "Website.Header"),
    ("website_description", "Website.Description"),
    ("documentation", "Documentation.Header"),
    ("documentation_description", "Documentation.Description"),
    ("community", "Community.Header"),
    ("community_description", "Community.Description"),
    ("report_bug", "ReportBug.Header"),
    ("report_bug_description", "ReportBug.Description"),
    ("source_code", "SourceCode.Header"),
    ("check_update", "TextUpdateCheck.Content"),
    ("install_update", "TextInstall.Content"),
    ("delete_title", "TitleDeleteConfirmation"),
    ("delete_description", "DescriptionDeleteConfirmationLibrary"),
    ("share_title", "TitleShareWallpaper.Text"),
    ("export", "ExportWallpaperZip.Text"),
    ("upload", "ExportWallpaperGallery.Text"),
    ("copy_link", "ExportWallpaperLink.Text"),
    ("sign_in", "GalleryAccountLogin.Content"),
    ("coming_soon", "ComingSoon.Text"),
    ("unsubscribe", "=Unsubscribe"),
    ("gallery_collection", "GalleryPageCollection.Content"),
    ("gallery_manage", "GalleryPageManage.Content"),
    ("gallery_profile", "GalleryPageProfile.Content"),
    ("please_login", "GalleryPleaseLogin.Text"),
    ("welcome", "GalleryWelcomeMessage.Text"),
    ("welcome_back", "TitleWelcomeback.Text"),
    ("restore_wallpapers", "RestoreWallpaper.Text"),
    ("download_now", "TextDownloadNow.Content"),
    ("maybe_later", "TextMaybeLater.Content"),
    ("select_all", "TextSelectAll.Content"),
    ("select_none", "TextSelectNone.Content"),
    ("end_of_items", "TextEndOfItems.Text"),
    ("log_out", "GalleryAccountLogout.Content"),
    ("delete_account", "GalleryAccountDelete.Content"),
    ("delete_account_confirm", "GalleryAccountDeleteConfirm.Text"),
    ("delete_account_failed", "GalleryAccountDeleteFail.Text"),
    ("update_completed", "UpdateCompleted.Text"),
    ("whats_new", "UpdateWhatsNew.Text"),
    ("convert_title", "TextConvertVideo"),
    ("convert_confirm", "DescriptionConfirmFileConvertion.Text"),
    ("download_in_progress", "TitleDownloadProgress.Text"),
    ("confirm_cancel", "TextConfirmCancel.Text"),
    ("yes", "TextYes"),
    ("wait", "TextWait.Text"),
    ("settings", "TitleSettings"),
    ("mute", "TitleMute"),
    ("all", "TextAll.Text"),
    ("no_results", "TextNoResults.Text"),
    ("more_options", "TextMoreOptions.Text"),
    ("minimize", "TextMinimize.Text"),
    ("maximize", "TextMaximize.Text"),
    ("restore_window", "TextRestoreWindow.Text"),
    ("sort_by", "TextSortBy.Text"),
    ("drop_here", "DragDropFile.Text"),
    ("layout_title", "WallpaperLayout.Header"),
];

/// The text of one `TEXTS` key.
pub fn text<'a>(resources: &'a Resources, key: &'a str) -> &'a str {
    match key.strip_prefix('=') {
        Some(literal) => literal,
        None => resources.get(key),
    }
}
