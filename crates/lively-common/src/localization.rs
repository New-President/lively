//! Localization lookup shared by metadata and property controls.
use indexmap::IndexMap;
use lively_models::{
    LivelyInfoLocalizationFile, LivelyInfoModel, LocalizationFile, LocalizationLanguage,
};
/// Exact culture first, then neutral language. The host supplies its UI culture.
pub fn select_language<'a, T>(languages: &'a IndexMap<String, T>, code: &str) -> Option<&'a T> {
    languages
        .get(code)
        .or_else(|| languages.get(code.split('-').next().unwrap_or(code)))
}
/// Clone the exact or neutral-language wallpaper metadata, when available.
pub fn localized_info(file: &LivelyInfoLocalizationFile, code: &str) -> Option<LivelyInfoModel> {
    select_language(file.languages.as_ref()?, code).cloned()
}
/// Select exact or neutral-language translations without cloning them.
pub fn localized_properties<'a>(
    file: &'a LocalizationFile,
    code: &str,
) -> Option<&'a LocalizationLanguage> {
    select_language(file.languages.as_ref()?, code)
}
/// Display names and language codes supported by upstream.
pub const LANGUAGES: &[(&str, &str)] = &[
    ("English", "en-US"),
    ("日本語", "ja-JP"),
    ("中文", "zh-CN"),
    ("中文 (繁體)", "zh-Hant"),
    ("한국어", "ko-KR"),
    ("Pусский", "ru-RU"),
    ("Українська", "uk-UA"),
    ("Español (España)", "es-ES"),
    ("Español (México)", "es-MX"),
    ("Italiano", "it-IT"),
    ("عربى", "ar-AE"),
    ("فارسی", "fa-IR"),
    ("עִברִית", "he-IL"),
    ("Français", "fr-FR"),
    ("Deutsch", "de-DE"),
    ("Polski", "pl-PL"),
    ("Português (Portugal)", "pt-PT"),
    ("Português (Brasil)", "pt-BR"),
    ("Filipino", "fil-PH"),
    ("Finnish", "fi-FI"),
    ("Bahasa Indonesia", "id-ID"),
    ("Magyar", "hu-HU"),
    ("Svenska", "sv-SE"),
    ("Bahasa Melayu", "ms-MY"),
    ("Nederlands", "nl-NL"),
    ("Tiếng Việt", "vi-VN"),
    ("Català", "ca-ES"),
    ("Türkçe", "tr-TR"),
    ("Српски језик", "sr-Latn"),
    ("Српска ћирилица", "sr-Cyrl"),
    ("Ελληνικά", "el-GR"),
    ("हिन्दी", "hi-IN"),
    ("Azərbaycan", "az-Latn"),
    ("Čeština", "cs-CZ"),
    ("Български", "bg-BG"),
    ("Norwegian Bokmål", "nb-NO"),
    ("Lietuvių", "lt-LT"),
    ("Afrikaans", "af-ZA"),
    ("Dansk", "da-DK"),
    ("беларуская мова", "be-BY"),
    ("Galego", "gl-ES"),
    ("қазақ тілі", "kk-KZ"),
    ("မြန်မာဘာသာ", "my-MM"),
    ("slovenčina", "sk-SK"),
    ("Gaeilge", "ga-IE"),
    ("Română", "ro-RO"),
    ("বাংলা", "bn-BD"),
];

/// Read metadata localization; missing, corrupt or unavailable translations return None.
pub fn load_localized_info(
    path: &std::path::Path,
    code: &str,
) -> crate::Result<Option<LivelyInfoModel>> {
    if !path.is_file() {
        return Ok(None);
    }
    match crate::JsonStorage::load::<LivelyInfoLocalizationFile>(path) {
        Ok(file) => Ok(localized_info(&file, code)),
        Err(error) => {
            tracing::warn!(%error, path = %path.display(), "Ignoring unreadable metadata localization");
            Ok(None)
        }
    }
}
