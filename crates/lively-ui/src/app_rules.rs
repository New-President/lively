//! Application pause rules (`SettingsPerformanceViewModel`). Upstream lists and
//! edits only the pause rules; other rules in `AppRules.json` are kept as they
//! are. Edits leave the core's snapshot unchanged until it was read back.
use lively_common::factories::ApplicationsRulesFactory;
use lively_ipc::settings::{AppRulesDataModel, AppRulesSettings};
use std::path::Path;

/// `AppRules.pause`.
const PAUSE: i32 = 0;

/// Upstream `ApplicationsRulesFactory` uses the executable stem as its key.
/// Accept a process name with an optional .exe suffix; paths use the picker.
pub fn executable_name(input: &str) -> Result<String, &'static str> {
    let name = input.trim();
    let name = if name.to_ascii_lowercase().ends_with(".exe") {
        &name[..name.len() - 4]
    } else {
        name
    };
    if name.is_empty()
        || name.len() > 255
        || name.ends_with([' ', '.'])
        || name
            .chars()
            .any(|c| c.is_control() || "<>:\"/\\|?*".contains(c))
        || name == "."
        || name == ".."
    {
        return Err("TextUnsupportedFile");
    }
    Ok(name.into())
}

/// The names the window lists, in stored order.
pub fn listed(snapshot: &AppRulesSettings) -> Vec<&str> {
    snapshot
        .app_rules
        .iter()
        .filter(|rule| rule.rule == PAUSE)
        .map(|rule| rule.app_name.as_str())
        .collect()
}

/// A second rule for the same app is ignored. A rule of another kind for that
/// app, which the list does not show, becomes a pause rule, so that the add is
/// never silently lost.
pub fn add(snapshot: &AppRulesSettings, input: &str) -> Result<AppRulesSettings, &'static str> {
    Ok(with_pause_rule(snapshot, executable_name(input)?))
}

/// APPR-04: a rule from a chosen executable, keyed by its file name without the extension
/// (`ApplicationsRulesFactory.CreateAppPauseRule`). The add button of the application picker.
pub fn add_app(snapshot: &AppRulesSettings, path: &Path) -> Result<AppRulesSettings, &'static str> {
    let rule = ApplicationsRulesFactory::pause_rule(path, lively_models::AppRules::pause);
    match rule.app_name.filter(|name| !name.is_empty()) {
        Some(name) => Ok(with_pause_rule(snapshot, name)),
        None => Err("TextUnsupportedFile"),
    }
}

fn with_pause_rule(snapshot: &AppRulesSettings, name: String) -> AppRulesSettings {
    let mut next = snapshot.clone();
    match next
        .app_rules
        .iter_mut()
        .find(|rule| rule.app_name.eq_ignore_ascii_case(&name))
    {
        Some(rule) => rule.rule = PAUSE,
        None => next.app_rules.push(AppRulesDataModel {
            app_name: name,
            rule: PAUSE,
        }),
    }
    next
}

/// Remove the entry at `index` of [`listed`].
pub fn remove(snapshot: &AppRulesSettings, index: usize) -> Result<AppRulesSettings, &'static str> {
    let position = snapshot
        .app_rules
        .iter()
        .enumerate()
        .filter(|(_, rule)| rule.rule == PAUSE)
        .nth(index)
        .map(|(position, _)| position)
        .ok_or("TextError")?;
    let mut next = snapshot.clone();
    next.app_rules.remove(position);
    Ok(next)
}
