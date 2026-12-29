//! The settings of the person for the file tools.

use std::path::PathBuf;

use serde_json::Value;

use crate::python::strip;

/// The part of `config.yaml` that the file tools use. The program reads it again for each call, so a change counts at once.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FileToolSettings {
    /// `file_read_max_chars`: how much text one answer of `read_file` can have.
    pub max_read_chars: usize,
    /// `security.protected_instruction_files`: ask the person before each change of the instructions for the agent.
    pub protect_instructions: bool,
    /// `security.protected_instruction_extra_patterns`: more names of such files, for example `*.mdc`.
    pub instruction_patterns: Vec<String>,
    /// The folders with skills outside the home of Hermes (`skills.create_dir` and `skills.external_dirs`), in the order in
    /// which Hermes looks for a skill. [`from_config`](Self::from_config) leaves it empty, because the part that loads the
    /// skills decides which of these folders count.
    pub skill_folders: Vec<PathBuf>,
    /// `lsp.trusted_workspaces`: in these folders, a check of a file can run programs that the checkout names.
    pub trusted_workspaces: Vec<String>,
    /// The folders that the person opened: the one where this program started, and the one of the chat before any `cd`.
    /// Their checkouts are trusted too. The part that starts the chat adds the second one.
    pub opened_folders: Vec<PathBuf>,
    /// The provider and the name of the model of the chat. The models of `OpenAI` get another description of `patch`. The
    /// configuration has them, and the part that runs the chat puts the ones that it uses in their place.
    pub provider: String,
    pub model: String,
}

impl Default for FileToolSettings {
    fn default() -> Self {
        Self {
            max_read_chars: 100_000,
            protect_instructions: true,
            instruction_patterns: Vec::new(),
            skill_folders: Vec::new(),
            trusted_workspaces: Vec::new(),
            opened_folders: std::env::current_dir().into_iter().collect(),
            provider: String::new(),
            model: String::new(),
        }
    }
}

impl FileToolSettings {
    /// Reads the whole configuration. A value of a wrong type counts as not set, as in Hermes.
    #[must_use]
    pub fn from_config(config: &Value) -> Self {
        let security = &config["security"];
        let defaults = Self::default();
        let model = &config["model"];
        let text = |value: &Value| strip(value.as_str().unwrap_or_default()).to_owned();
        Self {
            max_read_chars: whole_positive(&config["file_read_max_chars"])
                .unwrap_or(defaults.max_read_chars),
            protect_instructions: security["protected_instruction_files"]
                .as_bool()
                .unwrap_or(true),
            instruction_patterns: security["protected_instruction_extra_patterns"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(pattern)
                .collect(),
            trusted_workspaces: texts(&config["lsp"]["trusted_workspaces"]).unwrap_or_default(),
            provider: text(&model["provider"]),
            model: text(if model.is_string() {
                model
            } else {
                &model["default"]
            }),
            ..defaults
        }
    }
}

/// `int(value)` for a number above 0. For Python, `true` is the number 1.
fn whole_positive(value: &Value) -> Option<usize> {
    match value {
        Value::Bool(true) => Some(1),
        Value::Number(number) => match number.as_u64() {
            Some(0) => None,
            Some(whole) => Some(usize::try_from(whole).unwrap_or(usize::MAX)),
            None => number
                .as_f64()
                .filter(|number| *number > 0.0)
                .and_then(|number| format!("{:.0}", number.trunc()).parse().ok()),
        },
        _ => None,
    }
}

/// An entry of the list as text. Python drops an empty one.
fn pattern(value: &Value) -> Option<String> {
    match value {
        Value::String(text) => (!text.is_empty()).then(|| text.clone()),
        Value::Number(number) if number.as_f64() != Some(0.0) => Some(number.to_string()),
        Value::Bool(true) => Some("True".to_owned()),
        _ => None,
    }
}

/// `_path_list`: nothing if one entry is no text. An empty one does not count.
fn texts(value: &Value) -> Option<Vec<String>> {
    let entries = value.as_array()?;
    let texts: Option<Vec<_>> = entries.iter().map(Value::as_str).collect();
    Some(
        texts?
            .into_iter()
            .filter(|text| !text.is_empty())
            .map(str::to_owned)
            .collect(),
    )
}
