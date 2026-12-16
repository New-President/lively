//! Loads exactly one active-language table. Missing keys remain visible as keys.
use std::{collections::BTreeMap, path::Path};
pub struct Resources {
    strings: BTreeMap<String, String>,
}
include!("resources_generated.rs");
impl Resources {
    pub fn active(language: &str) -> anyhow::Result<Self> {
        #[cfg(windows)]
        let system_language = if language.is_empty() {
            Some(system_language()?)
        } else {
            None
        };
        #[cfg(windows)]
        let language = system_language.as_deref().unwrap_or(language);
        Ok(Self {
            strings: serde_json::from_slice(embedded(language))?,
        })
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
            strings: serde_json::from_slice(&std::fs::read(file)?)?,
        })
    }
    pub fn get<'a>(&'a self, key: &'a str) -> &'a str {
        self.strings.get(key).map(String::as_str).unwrap_or(key)
    }
}

#[cfg(windows)]
fn system_language() -> anyhow::Result<String> {
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetUserDefaultUILanguage() -> u16;
        fn LCIDToLocaleName(locale: u32, name: *mut u16, count: i32, flags: u32) -> i32;
    }
    let mut buffer = [0u16; 85];
    // SAFETY: the buffer has LOCALE_NAME_MAX_LENGTH UTF-16 elements; the function writes at most count.
    let length = unsafe {
        LCIDToLocaleName(
            u32::from(GetUserDefaultUILanguage()),
            buffer.as_mut_ptr(),
            buffer.len() as i32,
            0,
        )
    };
    anyhow::ensure!(
        length > 0,
        "failed to resolve system UI locale: {}",
        std::io::Error::last_os_error()
    );
    Ok(String::from_utf16(&buffer[..length as usize - 1])?)
}
#[cfg(test)]
mod tests {
    use super::*;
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
}
