//! What a person decides for all later chats. `config.yaml` keeps it.
//!
//! The texts are from Hermes (MIT, see `test-kit/HERMES-LICENSE`): `hermes_cli/config_store.py` and
//! `hermes_cli/config_backend.py`.

use std::{collections::HashSet, env, path::Path};

use ferrmes_approval::{ApprovalMode, ApprovalState, commands::ModeNotSaved};
use ferrmes_prompt::settings_file::{Setting, TextSetting, change_settings};
use ferrmes_yaml::Yaml;

use crate::gateway::{disk, live_settings::is_ignored, plugins::live_settings, privacy};

const LIST: &str = "command_allowlist";
/// `_config_version` of Hermes v1.0.8.
pub(in crate::gateway) const CONFIG_VERSION: u32 = 60;
pub(in crate::gateway) const IGNORED: &str = "config.yaml is ignored in this run (--ignore-user-config, --safe-mode): start ferrmes without it \
    to change settings";
/// Exact Hermes log text when `save_allowlist` fails and `approval.gate` logs the error (`ferrmes-3fk`).
const IGNORED_LOG: &str = "config.yaml is ignored in this run (--ignore-user-config, --safe-mode): start Hermes without it \
    to change settings";

/// Saves the word after `/approvals`. With a home that a package manager owns, nothing changes.
pub(in crate::gateway) fn save_mode(home: &Path, mode: ApprovalMode) -> Result<(), ModeNotSaved> {
    save_mode_with_ignored(home, mode, is_ignored())
}

fn save_mode_with_ignored(
    home: &Path,
    mode: ApprovalMode,
    ignored: bool,
) -> Result<(), ModeNotSaved> {
    if is_managed(home) {
        return Ok(());
    }
    if let Some(folder) = disk::owner_of_setting("approvals", Some("mode")) {
        return Err(ModeNotSaved::Managed(format!(
            "Cannot set 'approvals.mode': it is managed by your administrator ({}) and cannot be changed. Contact your \
             administrator to modify it.",
            folder.join("config.yaml").display()
        )));
    }
    if ignored {
        return Err(ModeNotSaved::Failed(IGNORED.to_owned()));
    }
    let setting = Setting::Text(TextSetting {
        section: "approvals",
        key: "mode",
        value: mode.as_str(),
        // Many programs read `off` without quotes as `false`.
        quote: (mode == ApprovalMode::Off).then_some('"'),
    });
    let change = |settings: &Yaml| match settings.get("approvals") {
        None | Some(Yaml::Null | Yaml::Map(_)) => Ok(vec![setting]),
        Some(_) => Err("approvals must be a section with names".to_owned()),
    };
    let saved = change_settings(&home.join("config.yaml"), true, change);
    saved.map_err(|problem| ModeNotSaved::Failed(problem.to_string()))
}

/// Adds what a person allowed for good to the list in the file. What they removed from the file stays away.
///
/// Hermes: `save_permanent_allowlist` in `approval/gate.py`.
pub(super) fn save_always(state: &ApprovalState, home: &Path) -> Result<(), String> {
    save_always_with_ignored(state, home, is_ignored())
}

fn save_always_with_ignored(
    state: &ApprovalState,
    home: &Path,
    ignored: bool,
) -> Result<(), String> {
    if ignored {
        return Err(IGNORED_LOG.to_owned());
    }
    let is_fixed = is_managed(home) || disk::owner_of_setting(LIST, None).is_some();
    let mut list = Vec::new();
    let mut take = |settings: &Yaml| {
        list = state.permanent_to_save(None, &entries(settings.get(LIST))?);
        Ok::<_, String>(list.clone())
    };
    if is_fixed {
        take(&live_settings().all(home))?;
    } else {
        let change = |settings: &Yaml| {
            let values = take(settings)?;
            let list = Setting::List { key: LIST, values };
            let version = Setting::Default {
                key: "_config_version",
                value: CONFIG_VERSION,
            };
            Ok(vec![list, version])
        };
        let saved = change_settings(&home.join("config.yaml"), false, change);
        saved.map_err(|problem| problem.to_string())?;
    }
    state.permanent_is_saved(None, &list);
    Ok(())
}

/// `set(value or [])` of Python for a list of texts. An old Hermes saved the list as a text, and then each letter counts.
fn entries(value: Option<&Yaml>) -> Result<HashSet<String>, String> {
    let text = |value: &Yaml| match value {
        Yaml::Text(text) => Ok(text.clone()),
        _ => Err(format!("{LIST} must be a list of texts")),
    };
    match value {
        None | Some(Yaml::Null | Yaml::Bool(false)) => Ok(HashSet::new()),
        Some(Yaml::Text(letters)) => Ok(letters.chars().map(String::from).collect()),
        Some(Yaml::List(items)) => items.iter().map(text).collect(),
        Some(Yaml::Map(entries)) => entries.iter().map(|(name, _)| text(name)).collect(),
        Some(other) => text(other).map(|text| HashSet::from([text])),
    }
}

pub(in crate::gateway) fn is_managed(home: &Path) -> bool {
    privacy::is_managed(home, |name| env::var(name).ok())
}

#[cfg(test)]
mod tests {
    use std::{fs, os::unix::fs::PermissionsExt as _};

    use ferrmes_approval::{AnswerPolicy, Answerer, SlashAccessPolicy, commands::approvals};
    use ferrmes_yaml::safe_load;
    use serde_json::{Map, Value, json};

    use super::*;
    use crate::gateway::agent::permissions;

    fn values(config: &str) -> Map<String, Value> {
        let Value::Object(mut values) = safe_load(config).unwrap().to_json() else {
            panic!("{config}");
        };
        // Hermes drops an empty section when it writes the file. Both mean the same.
        values.retain(|_, value| !value.is_null());
        values
    }

    /// Intent: `/approvals` and "always" change `config.yaml` as Hermes v1.0.8 does. The answers are from
    /// `test-kit/approval_settings_oracle.py`. In a case with `other_layout` Hermes also writes other lines anew, and only
    /// the values count.
    #[test]
    fn the_choices_of_a_person_stand_in_the_file_as_in_hermes() {
        let saved = include_str!("../../../tests/gateway/agent/approval_settings.json");
        let saved: Value = serde_json::from_str(saved).unwrap();
        let policy = SlashAccessPolicy::default();
        let owner = Answerer {
            actor_id: "uid:1000",
            policy: AnswerPolicy::Chat(&policy),
            admitted: true,
        };
        for case in saved["cases"].as_array().unwrap() {
            let folder = tempfile::tempdir().unwrap();
            let home = folder.path();
            let file = home.join("config.yaml");
            fs::write(&file, case["config"].as_str().unwrap()).unwrap();
            fs::set_permissions(&file, fs::Permissions::from_mode(0o640)).unwrap();
            let text = if let Some(allowed) = case["always"].as_array() {
                let state = permissions::state(home);
                for command in allowed {
                    state.approve_permanent(None, command.as_str().unwrap());
                }
                let saved = save_always(&state, home);
                let is_new = case["answer"]["config"] != case["config"];
                assert_eq!(saved.is_ok(), is_new, "{}: {saved:?}", case["name"]);
                Value::Null
            } else {
                let read = || permissions::config(home).mode;
                let save = |mode| save_mode(home, mode);
                let word = case["mode"].as_str().unwrap();
                approvals(&owner, word, read, save).into()
            };
            let (name, answer) = (&case["name"], &case["answer"]);
            assert_eq!(text, answer["text"], "{name}");
            let mode = fs::metadata(&file).unwrap().permissions().mode() & 0o7777;
            assert_eq!(json!(format!("{mode:o}")), answer["mode"], "{name}");
            let config = fs::read_to_string(&file).unwrap();
            let expected = answer["config"].as_str().unwrap();
            if case["other_layout"] == true {
                assert_eq!(values(&config), values(expected), "{name}");
            } else {
                assert_eq!(config, expected, "{name}");
            }
        }
    }

    #[test]
    fn ignored_config_shows_ferrmes_for_save_mode_and_logs_hermes_for_save_always() {
        let folder = tempfile::tempdir().unwrap();
        let home = folder.path();
        let mode_err = save_mode_with_ignored(home, ApprovalMode::Smart, true).unwrap_err();
        assert_eq!(
            mode_err,
            ModeNotSaved::Failed(
                "config.yaml is ignored in this run (--ignore-user-config, --safe-mode): start ferrmes without it to change settings"
                    .to_owned()
            )
        );
        let state = permissions::state(home);
        let always_err = save_always_with_ignored(&state, home, true).unwrap_err();
        assert_eq!(
            always_err,
            "config.yaml is ignored in this run (--ignore-user-config, --safe-mode): start Hermes without it to change settings"
        );
    }
}
