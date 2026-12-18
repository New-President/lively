//! UI-41..43: process-key validation and actual private-pipe rule persistence.
use lively_ipc::settings::{AppRulesDataModel, AppRulesSettings};
use lively_ui::app_rules::{add, add_app, executable_name, listed, remove};
use std::path::Path;

#[test]
fn valid_process_keys_and_duplicates() {
    for (input, expected) in [
        ("notepad.exe", "notepad"),
        ("Game.EXE", "Game"),
        ("My Game", "My Game"),
    ] {
        assert_eq!(executable_name(input).unwrap(), expected);
    }
    for input in [
        "",
        ".exe",
        "..",
        "game.",
        "bad\\path.exe",
        "C:/game.exe",
        "bad:game",
        "bad*game",
        "bad\n.exe",
    ] {
        assert!(executable_name(input).is_err(), "{input:?}");
    }
    let rules = add(&AppRulesSettings::default(), "Notepad.exe").unwrap();
    assert_eq!(rules.app_rules[0].rule, 0);
    assert_eq!(add(&rules, "notepad.EXE").unwrap(), rules);
    // Only pause rules are listed; the others stay in the file.
    let mut mixed = rules.clone();
    mixed.app_rules.insert(
        0,
        AppRulesDataModel {
            app_name: "other".into(),
            rule: 2,
        },
    );
    assert_eq!(listed(&mixed), ["Notepad"]);
    assert!(remove(&mixed, 1).is_err());
    let removed = remove(&mixed, 0).unwrap();
    assert_eq!(removed.app_rules.len(), 1);
    assert_eq!(removed.app_rules[0].app_name, "other");
    assert_eq!(listed(&add(&mixed, "other").unwrap()), ["other", "Notepad"]);
}

#[test]
// APPR-04: the picker's path becomes a pause rule named by the file name without its extension.
fn a_chosen_executable_becomes_a_pause_rule_by_file_stem() {
    let rules = add_app(
        &AppRulesSettings::default(),
        Path::new(r"C:\Games\My Game.v2.exe"),
    )
    .unwrap();
    assert_eq!(rules.app_rules.len(), 1);
    assert_eq!(rules.app_rules[0].app_name, "My Game.v2");
    assert_eq!(rules.app_rules[0].rule, 0);
    // Only the last extension goes, and the folder never becomes part of the name.
    let rules = add_app(&rules, Path::new(r"D:\x\notepad.exe")).unwrap();
    assert_eq!(listed(&rules), ["My Game.v2", "notepad"]);
    // The same program again changes nothing.
    assert_eq!(
        add_app(&rules, Path::new(r"E:\NOTEPAD.EXE")).unwrap(),
        rules
    );
    assert!(add_app(&rules, Path::new("")).is_err());
}

#[cfg(windows)]
#[allow(dead_code)]
mod common;

#[cfg(windows)]
#[test]
fn worker_reads_back_authoritative_rules_and_propagates_failures() {
    use lively_ui::worker::{Command, Reply};
    let rig = common::Rig::new(|_| {});
    let unknown = AppRulesDataModel {
        app_name: "future".into(),
        rule: 99,
    };
    rig.core().rules.app_rules.push(unknown.clone());
    let snapshot = match rig.send(Command::Rules).unwrap() {
        Reply::Rules(rules) => rules,
        other => panic!("{other:?}"),
    };
    let proposed = add(&snapshot, "game.exe").unwrap();
    rig.core().canonical_rule_name = Some("core canonical name".into());
    let saved = match rig.send(Command::SaveRules(proposed)).unwrap() {
        Reply::Rules(rules) => rules,
        other => panic!("{other:?}"),
    };
    assert_eq!(saved.app_rules[0].app_name, "core canonical name");
    assert_eq!(saved.app_rules[0].rule, 99);
    assert_eq!(rig.take_log(), ["get_rules", "set_rules", "get_rules"]);
    rig.core().reject_rules = true;
    let error = rig
        .send(Command::SaveRules(remove(&saved, 0).unwrap()))
        .unwrap_err();
    assert!(error.0.contains("rule save rejected"));
    assert_eq!(rig.core().rules, saved);
    assert_eq!(rig.take_log(), ["set_rules"]);
    rig.core().reject_rules = false;
    rig.core().fail_rule_read = true;
    let error = rig
        .send(Command::SaveRules(AppRulesSettings::default()))
        .unwrap_err();
    assert!(error.0.contains("rule read failed"));
    assert!(
        rig.core().rules.app_rules.is_empty(),
        "save succeeded but readback failed"
    );
    assert_eq!(rig.take_log(), ["set_rules", "get_rules"]);
}

// UI-49
#[test]
fn music_exclusion_list_is_the_upstream_file() {
    use lively_ui::music_exclusion::{add, load, remove};
    let data = tempfile::tempdir().unwrap();
    let file = data.path().join("MusicAppExclusionRules.json");
    assert!(load(&file).unwrap().is_empty());
    let program = data.path().join("player.exe");
    let (rules, added) = add(&file, &program).unwrap();
    assert!(added);
    assert_eq!(rules[0].app_name.as_deref(), Some("player"));
    assert_eq!(rules[0].app_path.as_deref(), program.to_str());
    // The same name from another folder is ignored.
    assert!(!add(&file, &data.path().join("other/player.exe")).unwrap().1);
    let text = std::fs::read_to_string(&file).unwrap();
    assert!(text.contains("\"AppName\"") && text.contains("\"AppPath\""));
    assert!(remove(&file, 0, "someone else").is_err());
    assert!(remove(&file, 0, "player").unwrap().is_empty());
    assert!(load(&file).unwrap().is_empty());
    // A damaged file is reported, never silently replaced.
    std::fs::write(&file, "not json").unwrap();
    assert!(add(&file, &program).is_err());
    assert_eq!(std::fs::read_to_string(&file).unwrap(), "not json");
}
