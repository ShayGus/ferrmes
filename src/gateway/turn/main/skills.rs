//! A command that no skill answers: maybe the skill is switched off, or the person must install it first.

use std::{
    fs,
    path::{Path, PathBuf},
};

use serde_json::{Value, json};

use super::super::tools::quiet;
use crate::gateway::{
    access::ask::Done,
    commands::loose::split_lines,
    delivery::objects::translated,
    python::{str_of, strip},
    rules::{
        Rule,
        live::Live,
        macros::{flow, plain},
        values::{HermesPath, Set, Tuple},
    },
};

const FILE: &str = "SKILL.md";
const DISABLED: &str = "tools.skills_tool:_get_disabled_skill_names";

pub(in crate::gateway::turn) const RULES: &[Rule] = &[
    plain!(
        "gateway.run:_skill_slug_from_frontmatter",
        &[],
        |_call, skill_md: HermesPath| {
            let name = name_in(&skill_md.path);
            let command = name.as_deref().and_then(command_of);
            Tuple {
                items: (command, name),
            }
        }
    ),
    flow!(
        "gateway.run:_check_unavailable_skill",
        |call, command_name: Value| async {
            let near = Live::name(call, DISABLED);
            Ok(quiet(hint(&near, &command_name).await)?.flatten())
        }
    ),
];

/// The name that a skill gives itself at the start of its file. The name of its folder does not count.
fn name_in(file: &Path) -> Option<String> {
    let content = fs::read(file).ok()?;
    let content = String::from_utf8_lossy(&content);
    let content = content.trim_start_matches('\u{feff}').replace("\r\n", "\n");
    let head = content.strip_prefix("---")?;
    let head = &head[..head.find("\n---")?];
    let line = split_lines(head)
        .into_iter()
        .find_map(|line| strip(line).strip_prefix("name:"))?;
    let line = strip(line);
    let inner = ['"', '\''].into_iter().find_map(|mark| {
        let inner = line.strip_prefix(mark)?.strip_suffix(mark)?;
        Some(inner)
    });
    let name = strip(inner.unwrap_or(line));
    (!name.is_empty()).then(|| name.to_owned())
}

/// The command for a skill with this name.
fn command_of(name: &str) -> Option<String> {
    let mut command = String::new();
    for letter in name.to_lowercase().chars() {
        let letter = if [' ', '_'].contains(&letter) {
            '-'
        } else {
            letter
        };
        let is_double = letter == '-' && command.ends_with('-');
        if (letter.is_ascii_lowercase() || letter.is_ascii_digit() || letter == '-') && !is_double {
            command.push(letter);
        }
    }
    let command = command.trim_matches('-');
    (!command.is_empty()).then(|| command.to_owned())
}

/// The files of all skills in a folder and in the folders below it. A link to a folder does not count.
fn skills_in(folder: &Path) -> Vec<PathBuf> {
    let mut files = Vec::new();
    let mut folders = vec![folder.to_owned()];
    while let Some(folder) = folders.pop() {
        for entry in fs::read_dir(folder).into_iter().flatten().flatten() {
            if entry.file_name() == FILE {
                files.push(entry.path());
            }
            if entry.file_type().is_ok_and(|kind| kind.is_dir()) {
                folders.push(entry.path());
            }
        }
    }
    files.sort();
    files
}

/// What the person can do to use the skill.
async fn hint(near: &Live<'_>, command: &Value) -> Done<Option<String>> {
    let wanted = str_of(command).to_lowercase().replace('_', "-");
    let disabled: Set<String> = near.call("", ()).await?;
    let is_hidden = near.other("agent.skill_utils:is_excluded_skill_path");
    let fits = async |file: &Path, name: &str| -> Done<bool> {
        let path = file.to_owned();
        Ok(command_of(name).is_some_and(|command| command == wanted)
            && !is_hidden.call::<bool>("", [HermesPath { path }]).await?)
    };
    let folders = "agent.skill_utils:get_all_skills_dirs";
    let folders: Vec<HermesPath> = near.function(folders, ()).await?;
    for file in folders.iter().flat_map(|folder| skills_in(&folder.path)) {
        if let Some(name) = name_in(&file)
            && disabled.items.contains(&name)
            && fits(&file, &name).await?
        {
            let key = "gateway.skills.disabled";
            return translated(near, key, json!({"name": command}))
                .await
                .map(Some);
        }
    }
    // Hermes also comes with skills that a person must install first.
    let root: String = near.function("gateway.run:project_root_str", ()).await?;
    let path = Path::new(&root).join("optional-skills");
    let find = "hermes_constants:get_optional_skills_dir";
    let folder: HermesPath = near.function(find, [HermesPath { path }]).await?;
    for file in skills_in(&folder.path) {
        if let Some(name) = name_in(&file)
            && fits(&file, &name).await?
        {
            let place = file
                .parent()
                .and_then(|place| place.strip_prefix(&folder.path).ok());
            let place = place.unwrap_or(Path::new("")).display();
            let named = json!({"name": command, "install_name": format!("official/{place}")});
            return translated(near, "gateway.skills.not_installed", named)
                .await
                .map(Some);
        }
    }
    Ok(None)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_the_command_of_a_skill() {
        let folder = tempfile::tempdir().unwrap();
        let file = folder.path().join(FILE);
        fs::write(
            &file,
            "\u{feff}---\r\nabout: x\r\nname: 'My  Cool_Skill!'\r\n---\r\ntext",
        )
        .unwrap();
        let name = name_in(&file).unwrap();
        assert_eq!(name, "My  Cool_Skill!");
        assert_eq!(command_of(&name).as_deref(), Some("my-cool-skill"));
        assert_eq!(skills_in(folder.path()), [file]);
        assert_eq!(command_of("!?"), None);
    }

    #[test]
    fn a_file_without_a_head_has_no_name() {
        let folder = tempfile::tempdir().unwrap();
        let file = folder.path().join(FILE);
        for text in ["name: x", "---\nname: x\n", "---\nname:\n---\n"] {
            fs::write(&file, text).unwrap();
            assert_eq!(name_in(&file), None);
        }
    }
}
