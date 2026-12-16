//! Apps whose music is not shown by wallpapers: `MusicAppExclusionRules.json`,
//! which upstream's settings page reads and writes itself.
use crate::UiError;
use lively_models::AppMusicExclusionRuleModel;
use std::path::Path;

pub type Rules = Vec<AppMusicExclusionRuleModel>;

/// A missing file is an empty list. Unlike upstream, an unreadable file is an
/// error, so that the next change does not overwrite it with an empty list.
pub fn load(file: &Path) -> Result<Rules, UiError> {
    if !file.exists() {
        return Ok(Rules::new());
    }
    lively_common::JsonStorage::load(file).map_err(|e| UiError(e.to_string()))
}

fn store(file: &Path, rules: &Rules) -> Result<(), UiError> {
    lively_common::JsonStorage::store(file, rules).map_err(|e| UiError(e.to_string()))
}

/// Add the program at `executable`. `false` when its name is already listed.
pub fn add(file: &Path, executable: &Path) -> Result<(Rules, bool), UiError> {
    let mut rules = load(file)?;
    let rule = lively_common::factories::ApplicationsRulesFactory::music_exclusion_rule(executable);
    if rules.iter().any(|old| old.app_name == rule.app_name) {
        return Ok((rules, false));
    }
    rules.push(rule);
    store(file, &rules)?;
    Ok((rules, true))
}

/// Remove the entry at `index`, when it still names `name`.
pub fn remove(file: &Path, index: usize, name: &str) -> Result<Rules, UiError> {
    let mut rules = load(file)?;
    if rules.get(index).and_then(|rule| rule.app_name.as_deref()) != Some(name) {
        return Err(UiError("The list changed; try again".into()));
    }
    rules.remove(index);
    store(file, &rules)?;
    Ok(rules)
}
