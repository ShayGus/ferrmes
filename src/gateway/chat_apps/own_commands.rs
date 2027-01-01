//! The commands that a person adds: those of `quick_commands` in `config.yaml`, and those of the plugins.
//!
//! The rules and texts are from `gateway/run_inbound_hooks.py`, `hermes_cli/commands.py` and `hermes_cli/plugins.py` of
//! Hermes Agent v1.0.8 (MIT, see test-kit/HERMES-LICENSE).

use std::{path::Path, sync::Arc};

use ferrmes_plugins::{CommandCall, PluginCommand, PluginError};
use ferrmes_redact::{Options, Redactor};
use ferrmes_settings::utf8_error;
use ferrmes_terminal_tool::QuickEnd;
use ferrmes_tools::{is_truthy_value, json_fmt::python_type_name};
use serde_json::{Map, Value};
use tokio::task::spawn_blocking;

use super::{
    chats,
    commands::{Order, Reply},
    strip,
};
use crate::gateway::{
    agent::{of_chat, permissions::Asker},
    plugins,
};

/// An entry of `quick_commands` that Hermes cannot use: it raises this error.
#[derive(Debug, PartialEq, Eq, thiserror::Error)]
#[error("'{kind}' object has no attribute '{attribute}'")]
pub(super) struct Unusable {
    /// The Python type of the value.
    kind: &'static str,
    attribute: &'static str,
}

/// A command of `quick_commands`.
#[derive(Clone, Copy, Debug)]
pub(super) struct Quick<'q> {
    /// The name in the settings.
    pub(super) name: &'q str,
    /// `None`: the settings have only the name.
    pub(super) entry: Option<&'q Value>,
}

/// What a command of `quick_commands` does.
#[derive(Debug, PartialEq, Eq)]
pub(super) enum Does {
    /// It starts `sh -c` with these words. The error is the one of a command that no shell can get.
    Runs(Result<Vec<String>, String>),
    /// It stands for this command line. `None`: the settings do not say for which.
    StandsFor(Option<String>),
    /// It has no command to run.
    Nothing,
    Unknown,
}

impl<'q> Quick<'q> {
    /// `_hm_quick_command`: the entry that a typed name means.
    pub(super) fn of(all: &'q Map<String, Value>, typed: &str) -> Option<Self> {
        let name = key_of(all.keys().map(String::as_str), typed)?;
        let entry = all.get(name).filter(|entry| !entry.is_null());
        Some(Self { name, entry })
    }

    /// `None`: nothing stands below the name.
    pub(super) fn does(self) -> Result<Option<Does>, Unusable> {
        let Some(entry) = self.entry else {
            return Ok(None);
        };
        let entry = entry.as_object().ok_or_else(|| Unusable {
            kind: python_type_name(entry),
            attribute: "get",
        })?;
        let set = |name| entry.get(name).filter(|value| is_truthy_value(value));
        let does = match entry.get("type").and_then(Value::as_str) {
            Some("exec") => set("command").map_or(Does::Nothing, |value| Does::Runs(words(value))),
            Some("alias") => Does::StandsFor(set("target").map(line_of).transpose()?.flatten()),
            _ => Does::Unknown,
        };
        Ok(Some(does))
    }
}

/// The command line that an alias stands for, with its `/`.
fn line_of(target: &Value) -> Result<Option<String>, Unusable> {
    let target = target.as_str().ok_or_else(|| Unusable {
        kind: python_type_name(target),
        attribute: "strip",
    })?;
    let target = strip(target);
    Ok((!target.is_empty()).then(|| {
        let slash = if target.starts_with('/') { "" } else { "/" };
        format!("{slash}{target}")
    }))
}

/// The arguments that `subprocess.Popen` with `shell=True` gives to the shell.
fn words(command: &Value) -> Result<Vec<String>, String> {
    let word = |value: &Value| {
        let text = value.as_str().map(str::to_owned);
        text.ok_or_else(|| {
            let kind = python_type_name(value);
            format!("expected str, bytes or os.PathLike object, not {kind}")
        })
    };
    let words = match command {
        Value::String(text) => vec![text.clone()],
        Value::Array(all) => all.iter().map(word).collect::<Result<_, _>>()?,
        // As in Python, the parts of a mapping are its names.
        Value::Object(all) => all.keys().cloned().collect(),
        other => {
            let kind = python_type_name(other);
            return Err(format!("'{kind}' object is not iterable"));
        }
    };
    if words.iter().any(|word| word.contains('\0')) {
        return Err("embedded null byte".to_owned());
    }
    Ok(words)
}

/// What the chat gets of a command that a shell ran.
pub(super) fn answer_of(end: QuickEnd, redactor: &Redactor) -> String {
    let failed = |problem: &str| format!("Quick command error: {problem}");
    let output = match end {
        QuickEnd::Output(output) => output,
        QuickEnd::TimedOut => return "Quick command timed out (30s).".to_owned(),
        QuickEnd::Failed(problem) => return failed(&problem),
    };
    let output = match str::from_utf8(&output) {
        Ok(output) => strip(output),
        Err(problem) => return failed(&utf8_error(&output, problem)),
    };
    if output.is_empty() {
        return "Command returned no output.".to_owned();
    }
    redactor.redact(output, Options::default())
}

/// `registered_command_key`: which of the names a person means who typed this one. The same spelling wins, then the one
/// with other capital letters, then the one with `_` for `-`.
fn key_of<'k>(names: impl Iterator<Item = &'k str>, typed: &str) -> Option<&'k str> {
    fn normal(name: &str) -> String {
        let name = strip(name).trim_start_matches('/');
        name.to_lowercase().replace('_', "-")
    }
    let typed = strip(typed).trim_start_matches('/');
    let names: Vec<_> = names.collect();
    if let Some(name) = names.iter().find(|name| **name == typed) {
        return Some(name);
    }
    let hyphens = normal(typed);
    let near: Vec<_> = names
        .into_iter()
        .filter(|name| normal(name) == hyphens)
        .collect();
    let small = |wanted: &str| near.iter().find(|name| name.to_lowercase() == wanted);
    small(&typed.to_lowercase())
        .or_else(|| small(&hyphens))
        .or(near.first())
        .copied()
}

/// The commands of all plugins. It can wait for the search at the start of Python. After a mistake there are none, and the
/// log says why.
pub(super) fn of_plugins(home: &Path) -> Vec<PluginCommand> {
    plugins::commands(home).unwrap_or_else(|problem| {
        log_failure(&problem);
        Vec::new()
    })
}

/// `registered_plugin_command`: the command of a plugin that a typed name means.
pub(super) fn of_plugin<'c>(
    commands: &'c [PluginCommand],
    typed: &str,
) -> Option<&'c PluginCommand> {
    let named = |name: &str| commands.iter().find(|command| command.name == name);
    let near = || key_of(commands.iter().map(|command| &*command.name), typed);
    named(typed)
        .or_else(|| named(near()?))
        .or_else(|| named(&typed.replace('_', "-")))
}

/// Why the command of a plugin gives no answer.
pub(super) enum Failure {
    /// The log says why, and the message counts as one without a command.
    OfCommand,
    /// What is no `Exception` of Python, and its message. A `SystemExit` and a Ctrl-C end the gateway.
    OfProgram(PluginError, String),
}

impl Order<'_> {
    /// Runs the command of a plugin for this message (`_hm_run_plugin_handler`).
    pub(super) async fn call_plugin(&self, name: String, args: &str) -> Result<Reply, Failure> {
        // A command never opens a chat.
        let chat = chats::entry(self.gateway, self.place).await;
        let chat = chat.unwrap_or_else(|problem| {
            tracing::warn!(target: "gateway.run", "{}", problem.log_message());
            None
        });
        let source = &self.event.source;
        let entry = chat.as_ref().unwrap_or(&Value::Null);
        let app = chats::chat_app(self.gateway, self.now, self.place, source, entry);
        let asker = Asker {
            route: self.place.route.clone(),
            person: app.actor_id.clone(),
            chat_app: Some(Arc::new(app)),
            ..Asker::default()
        };
        let id = chat.as_ref().and_then(|chat| chat["session_id"].as_str());
        let id = id.unwrap_or_default();
        let variables = of_chat(id, id, &asker);
        let call = CommandCall {
            name,
            arguments: strip(args).to_owned(),
            source: Value::Object(chats::origin_of(source)).to_string(),
            variables: variables
                .into_iter()
                .filter_map(|(name, value)| Some((name, value?)))
                .collect(),
        };
        let done = plugins::run_command(self.gateway.home.path(), call).await;
        let problem = match done {
            None | Some(Ok(None)) => return Ok(Reply::Nothing),
            Some(Ok(Some(text))) => return Ok(Reply::Text(text)),
            Some(Err(problem)) => problem,
        };
        // Python can be busy with other work.
        let judged = spawn_blocking(move || {
            if !problem.is_exception() {
                let message = problem.message();
                return Failure::OfProgram(problem, message);
            }
            log_failure(&problem);
            Failure::OfCommand
        });
        Err(judged.await.unwrap_or(Failure::OfCommand))
    }
}

fn log_failure(problem: &PluginError) {
    const WARNING: u8 = 30;
    let text = format!("Plugin command dispatch failed: {}", problem.message());
    plugins::log_command_failure("gateway.run", WARNING, &text, problem);
}
