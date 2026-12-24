//! Loads the active-language table with English fallback. Missing keys remain visible as keys.
use anyhow::Context as _;
use std::{collections::BTreeMap, io::Read as _, path::Path};

pub struct Resources {
    english: BTreeMap<String, String>,
    strings: BTreeMap<String, String>,
}

/// The built-in texts of a language: of its own file, else of the first file of its neutral
/// language, else English.
fn built_in(language: &str) -> anyhow::Result<BTreeMap<String, String>> {
    let packed = include_bytes!(concat!(env!("OUT_DIR"), "/languages"));
    let mut files = String::new();
    flate2::read::DeflateDecoder::new(packed.as_slice()).read_to_string(&mut files)?;
    // `build.rs` writes the name and the texts of every file in turn.
    let files: Vec<&str> = files.split('\0').collect();
    let (files, _) = files.as_chunks::<2>();
    let find = |fits: &dyn Fn(&str) -> bool| {
        let file = files.iter().find(|[culture, _]| fits(culture));
        file.map(|[_, texts]| *texts)
    };
    let neutral = |culture: &str| culture.split('-').next().map(str::to_owned);
    let texts = find(&|culture| culture == language)
        .or_else(|| find(&|culture| neutral(culture) == neutral(language)))
        .or_else(|| find(&|culture| culture == "en-US"))
        .context("the texts are missing")?;
    Ok(serde_json::from_str(texts)?)
}

pub fn is_valid_culture_tag(language: &str) -> bool {
    !language.is_empty()
        && language
            .split('-')
            .all(|part| !part.is_empty() && part.bytes().all(|b| b.is_ascii_alphanumeric()))
}

/// `SetCulture(null)` and `SetCulture("")` both ask for the preferred UI languages, so a
/// missing `Language` is an empty one, not English.
pub fn requested_language(language: Option<&str>) -> &str {
    language.unwrap_or_default()
}

pub fn resolve_language<'a>(language: &'a str, preferred: &'a [String]) -> &'a str {
    if language.is_empty() {
        preferred.first().map_or("en-US", String::as_str)
    } else {
        language
    }
}

impl Resources {
    pub fn active(language: &str) -> anyhow::Result<Self> {
        let preferred = if language.is_empty() {
            preferred_ui_languages()?
        } else {
            Vec::new()
        };
        Self::active_with_preferred(language, &preferred)
    }

    pub fn active_with_preferred(language: &str, preferred: &[String]) -> anyhow::Result<Self> {
        let resolved = resolve_language(language, preferred);
        Ok(Self {
            english: built_in("en-US")?,
            strings: built_in(resolved)?,
        })
    }

    /// Update the active culture (`ResourceService.SetCulture`). Invalid culture tags such as
    /// `"not a culture"` are ignored and return `Ok(false)`.
    pub fn set_culture(&mut self, language: &str) -> anyhow::Result<bool> {
        // Only an empty language asks Windows for its preferred languages.
        let preferred = if language.is_empty() {
            preferred_ui_languages()?
        } else {
            Vec::new()
        };
        self.set_culture_with_preferred(language, &preferred)
    }

    /// `set_culture` with the preferred UI languages supplied, for an empty `language`.
    pub fn set_culture_with_preferred(
        &mut self,
        language: &str,
        preferred: &[String],
    ) -> anyhow::Result<bool> {
        if !language.is_empty() && !is_valid_culture_tag(language) {
            return Ok(false);
        }
        *self = Self::active_with_preferred(language, preferred)?;
        Ok(true)
    }

    pub fn load(directory: &Path, language: &str) -> anyhow::Result<Self> {
        anyhow::ensure!(
            !language.contains(['/', '\\', ':']) && language != "..",
            "invalid language code"
        );
        let requested = directory.join(format!("{language}.json"));
        let file = if requested.is_file() {
            requested
        } else {
            directory.join("en-US.json")
        };
        Ok(Self {
            english: BTreeMap::new(),
            strings: serde_json::from_slice(&std::fs::read(file)?)?,
        })
    }

    pub fn get<'a>(&'a self, key: &'a str) -> &'a str {
        self.strings
            .get(key)
            .filter(|value| !value.is_empty())
            .or_else(|| self.english.get(key))
            .map(String::as_str)
            .unwrap_or(key)
    }
}

#[cfg(windows)]
pub fn preferred_ui_languages() -> anyhow::Result<Vec<String>> {
    const MUI_LANGUAGE_NAME: u32 = 0x8;
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetUserPreferredUILanguages(
            flags: u32,
            num_languages: *mut u32,
            languages_buffer: *mut u16,
            buffer_size: *mut u32,
        ) -> i32;
    }
    let (mut count, mut size) = (0u32, 0u32);
    // SAFETY: first call queries the required UTF-16 MULTI_SZ buffer size.
    if unsafe {
        GetUserPreferredUILanguages(
            MUI_LANGUAGE_NAME,
            &mut count,
            std::ptr::null_mut(),
            &mut size,
        )
    } == 0
    {
        anyhow::bail!(
            "failed to query preferred UI languages: {}",
            std::io::Error::last_os_error()
        );
    }
    let mut buffer = vec![0u16; size as usize];
    // SAFETY: `buffer` has `size` UTF-16 elements as requested by Windows.
    if unsafe {
        GetUserPreferredUILanguages(
            MUI_LANGUAGE_NAME,
            &mut count,
            buffer.as_mut_ptr(),
            &mut size,
        )
    } == 0
    {
        anyhow::bail!(
            "failed to read preferred UI languages: {}",
            std::io::Error::last_os_error()
        );
    }
    Ok(buffer
        .split(|&unit| unit == 0)
        .filter(|slice| !slice.is_empty())
        .map(String::from_utf16_lossy)
        .collect())
}

#[cfg(not(windows))]
pub fn preferred_ui_languages() -> anyhow::Result<Vec<String>> {
    Ok(vec!["en-US".into()])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    // L10N-05: no saved language, like an empty one, resolves from the preferred UI languages.
    fn a_missing_language_asks_for_the_preferred_languages() {
        assert_eq!(requested_language(None), "");
        assert_eq!(requested_language(Some("")), "");
        assert_eq!(requested_language(Some("fr-FR")), "fr-FR");
        let preferred = ["fr-FR".to_owned()];
        assert_eq!(
            resolve_language(requested_language(None), &preferred),
            "fr-FR"
        );
    }

    #[test]
    fn every_text_the_programs_use_is_built_in() {
        fn add_code(folder: &Path, code: &mut String) {
            for entry in std::fs::read_dir(folder).unwrap() {
                let path = entry.unwrap().path();
                if path.is_dir() {
                    add_code(&path, code);
                } else if path.extension().is_some_and(|extension| extension == "rs") {
                    code.push_str(&std::fs::read_to_string(path).unwrap());
                }
            }
        }
        let crates = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
        let mut code = String::new();
        for entry in std::fs::read_dir(crates).unwrap() {
            let entry = entry.unwrap();
            let source = entry.path().join("src");
            // The interface ships with its own files.
            if entry.file_name() != "lively-ui" && source.is_dir() {
                add_code(&source, &mut code);
            }
        }
        let upstream = crates.join("../src/Lively/Lively/Properties/Resources.resx");
        let upstream = std::fs::read_to_string(upstream).unwrap();
        let built_in = built_in("en-US").unwrap();
        for key in upstream.split("<data name=\"").skip(1) {
            let key = key.split('"').next().unwrap();
            assert!(
                built_in.contains_key(key) || !code.contains(&format!("\"{key}\"")),
                "{key} is missing: run scripts/convert_resources.py"
            );
        }
        assert!(built_in.contains_key("TextExit"));
    }

    #[test]
    fn every_language_has_the_texts_of_its_file() {
        let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("resources");
        let file = |culture: &str| -> BTreeMap<String, String> {
            let path = folder.join(format!("{culture}.json"));
            serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap()
        };
        let mut count = 0;
        for entry in std::fs::read_dir(&folder).unwrap() {
            let path = entry.unwrap().path();
            if path.extension().unwrap() != "json" {
                continue;
            }
            let culture = path.file_stem().unwrap().to_str().unwrap();
            assert_eq!(built_in(culture).unwrap(), file(culture), "{culture}");
            count += 1;
        }
        assert_eq!(count, 47);
        for (language, culture) in [
            ("en-GB", "en-US"),
            ("es", "es-ES"),
            ("es-AR", "es-ES"),
            ("fi", "fi-FI"),
            ("fil", "fil-PH"),
            ("pt", "pt-BR"),
            ("sr-Latn-RS", "sr-Cyrl"),
            ("zh-TW", "zh-CN"),
            ("zh-Hant", "zh-Hant"),
            ("xx-XX", "en-US"),
        ] {
            assert_eq!(built_in(language).unwrap(), file(culture), "{language}");
        }
    }

    #[test]
    fn only_active_table_is_loaded() {
        let root = tempfile::tempdir().unwrap();
        std::fs::write(root.path().join("en-US.json"), r#"{"Exit":"Exit"}"#).unwrap();
        std::fs::write(root.path().join("fr-FR.json"), r#"{"Exit":"Quitter"}"#).unwrap();
        let table = Resources::load(root.path(), "fr-FR").unwrap();
        std::fs::remove_file(root.path().join("en-US.json")).unwrap();
        assert_eq!(table.get("Exit"), "Quitter");
        assert_eq!(table.get("Missing"), "Missing");
        assert!(Resources::load(root.path(), "../escape").is_err());
    }

    #[test]
    // L10N-01, L10N-03, L10N-05, L10N-06: all 47 cultures embed cleanly, empty language uses
    // the injected preferred UI language list, unsupported/missing entries fall back to English,
    // and invalid culture strings are ignored by the culture setter.
    fn preferred_languages_fallbacks_and_invalid_culture_setter() {
        assert_eq!(lively_common::localization::LANGUAGES.len(), 47);
        let english = Resources::active("en-US").unwrap();
        for (_, code) in lively_common::localization::LANGUAGES {
            let loaded = Resources::active(code).unwrap();
            assert!(!loaded.get("TextExit").is_empty(), "{code}");
        }

        // L10N-05: empty Language resolves from the injected preferred UI language list.
        let preferred = vec!["fr-FR".to_owned(), "de-DE".to_owned()];
        let from_preferred = Resources::active_with_preferred("", &preferred).unwrap();
        let french = Resources::active("fr-FR").unwrap();
        assert_eq!(from_preferred.get("TextExit"), french.get("TextExit"));
        assert_ne!(from_preferred.get("TextExit"), english.get("TextExit"));

        // L10N-03: unsupported language falls back to English; empty/missing keys fall back to English.
        let unsupported = Resources::active_with_preferred("xx-XX", &preferred).unwrap();
        assert_eq!(unsupported.get("TextExit"), english.get("TextExit"));
        let portuguese = Resources::active("pt-PT").unwrap();
        assert_eq!(portuguese.get("NoSuchKey"), "NoSuchKey");
        // Empty entry in pt-PT falls back to English rather than returning "".
        for (key, en_val) in &english.english {
            if !en_val.is_empty() {
                assert!(!portuguese.get(key).is_empty(), "empty fallback for {key}");
            }
        }

        // L10N-06: invalid culture code is ignored and leaves the active language intact.
        let mut current = Resources::active("ja-JP").unwrap();
        let before = current.get("TextExit").to_owned();
        assert!(
            !current
                .set_culture_with_preferred("not a culture", &preferred)
                .unwrap()
        );
        assert_eq!(current.get("TextExit"), before);
        assert!(current.set_culture_with_preferred("", &preferred).unwrap());
        assert_eq!(current.get("TextExit"), french.get("TextExit"));
        // The setter the core calls (it reads Windows' languages only for an empty code).
        let mut current = Resources::active("ja-JP").unwrap();
        assert!(!current.set_culture("not a culture").unwrap());
        assert_eq!(current.get("TextExit"), before);
        assert!(current.set_culture("fr-FR").unwrap());
        assert_eq!(current.get("TextExit"), french.get("TextExit"));
    }
}
