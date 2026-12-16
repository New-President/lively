//! Property application and localization without UI or scripting dependencies.
use crate::{Result, archive::safe_relative_path, localization::localized_properties};
use lively_models::{ControlModel as C, LivelyProperties, LocalizationFile, LocalizedStrings};
use serde_json::{Value, json};
use std::path::Path;
/// Visit listener values in file order. Buttons and labels require user interaction.
pub fn apply_properties(
    properties: &LivelyProperties,
    root: &Path,
    mut execute: impl FnMut(&str, Value) -> Result<()>,
) -> Result<()> {
    for (name, control) in properties {
        let value = match control {
            C::SliderModel(v) => json!(v.value),
            C::DropdownModel(v) => json!(v.value),
            C::ScalerDropdownModel(v) => json!(v.value),
            C::CheckboxModel(v) => json!(v.value),
            C::TextboxModel(v) => json!(v.value),
            C::ColorPickerModel(v) => json!(v.value),
            C::FolderDropdownModel(v) => {
                let relative =
                    v.folder
                        .as_ref()
                        .zip(v.value.as_ref())
                        .and_then(|(folder, file)| {
                            safe_relative_path(&format!("{folder}/{file}")).ok()
                        });
                match relative {
                    Some(p) if root.join(&p).is_file() => json!(p.to_string_lossy()),
                    _ => Value::Null,
                }
            }
            C::LabelModel(_) | C::ButtonModel(_) => continue,
            C::Unknown(v) => {
                return Err(crate::Error::InvalidInput(format!(
                    "unsupported property control: {v}"
                )));
            }
        };
        execute(name, value)?;
    }
    Ok(())
}
fn replace_nonblank(target: &mut Option<String>, value: &Option<String>) {
    if value.as_ref().is_some_and(|s| !s.trim().is_empty()) {
        target.clone_from(value)
    }
}
fn texts(text: &mut Option<String>, help: &mut Option<String>, loc: &LocalizedStrings) {
    replace_nonblank(text, &loc.text);
    replace_nonblank(help, &loc.help)
}
/// Translate labels without overwriting the user's selected values.
pub fn localize_controls(
    properties: &mut LivelyProperties,
    localization: &LocalizationFile,
    code: &str,
) {
    let Some(language) = localized_properties(localization, code) else {
        return;
    };
    for (name, loc) in language {
        let Some(control) = properties.get_mut(name) else {
            continue;
        };
        match control {
            C::SliderModel(v) => texts(&mut v.text, &mut v.help, loc),
            C::CheckboxModel(v) => texts(&mut v.text, &mut v.help, loc),
            C::TextboxModel(v) => texts(&mut v.text, &mut v.help, loc),
            C::ColorPickerModel(v) => texts(&mut v.text, &mut v.help, loc),
            C::FolderDropdownModel(v) => texts(&mut v.text, &mut v.help, loc),
            C::LabelModel(v) => {
                texts(&mut v.text, &mut v.help, loc);
                replace_nonblank(&mut v.value, &loc.value)
            }
            C::ButtonModel(v) => {
                texts(&mut v.text, &mut v.help, loc);
                replace_nonblank(&mut v.value, &loc.value)
            }
            C::DropdownModel(v) => {
                texts(&mut v.text, &mut v.help, loc);
                if let Some((items, translated)) = v.items.as_mut().zip(loc.items.as_ref()) {
                    for (a, b) in items.iter_mut().zip(translated) {
                        a.clone_from(b)
                    }
                }
            }
            C::ScalerDropdownModel(v) => {
                texts(&mut v.text, &mut v.help, loc);
                if let Some((items, translated)) = v.items.as_mut().zip(loc.items.as_ref()) {
                    for (a, b) in items.iter_mut().zip(translated) {
                        a.clone_from(b)
                    }
                }
            }
            C::Unknown(_) => {}
        }
    }
}

/// Load ordered controls from a BOM-tolerant LivelyProperties.json file.
pub fn get_controls(path: &Path) -> Result<LivelyProperties> {
    crate::JsonStorage::load(path)
}
/// Load and apply a property file; missing files are normal for noncustomizable wallpapers.
pub fn load_property(
    path: &Path,
    root: &Path,
    execute: impl FnMut(&str, Value) -> Result<()>,
) -> Result<()> {
    if !path.is_file() {
        return Ok(());
    }
    apply_properties(&get_controls(path)?, root, execute)
}

/// Load and apply property translations, ignoring missing/corrupt files as upstream does.
/// A warning records failures instead of hiding the diagnostic.
pub fn localize_controls_from_file(properties: &mut LivelyProperties, path: &Path, code: &str) {
    if !path.is_file() {
        return;
    }
    match crate::JsonStorage::load::<LocalizationFile>(path) {
        Ok(localization) => localize_controls(properties, &localization, code),
        Err(error) => {
            tracing::warn!(%error,path=%path.display(),"Ignoring unreadable property localization")
        }
    }
}
