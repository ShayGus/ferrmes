//! `${NAME}` and `${env:NAME}` expansion for `config.yaml`, with the two warnings of Hermes v1.0.8.
//!
//! Ported from `_env_expand_match`, `_expand_env_vars`, and `_env_ref_snapshot` in `hermes_cli/config.py`
//! of Hermes Agent v1.0.8 (MIT, see `test-kit/HERMES-LICENSE`).

use std::{
    collections::BTreeSet,
    io::{self, Write as _},
    sync::LazyLock,
};

use ferrmes_types::str_repr;
use ferrmes_yaml::Yaml;
use regex::{Captures, Regex};
use serde_json::Value;
use tracing::warn;

use crate::python::strip;

#[expect(
    clippy::expect_used,
    reason = "static regex exercised by every variable-expansion test"
)]
static ENV_REF: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\$\{([^}]+)\}").expect("environment reference pattern"));

/// Replaces `${NAME}` and `${env:NAME}` with the value as it is, including an empty string.
///
/// Matches `_env_expand_match` in `hermes_cli/config.py` of Hermes v1.0.8:
/// - Unset `${env:NAME}` logs a warning on target `hermes_cli.config` and keeps the placeholder.
/// - Non-env sources such as `${vault:NAME}` log a warning on target `hermes_cli.config` and keep
///   the placeholder.
/// - Unset plain `${NAME}` and empty `${env:}` log nothing and keep the placeholder.
#[must_use]
pub fn expand_variables(text: &str, variable: impl Fn(&str) -> Option<String>) -> String {
    if !text.contains("${") {
        return text.to_owned();
    }
    ENV_REF
        .replace_all(text, |captures: &Captures<'_>| {
            substitute(&captures[0], &captures[1], &variable)
        })
        .into_owned()
}

fn substitute(raw: &str, inner: &str, variable: &impl Fn(&str) -> Option<String>) -> String {
    let reference = strip(inner);
    let name = if let Some(rest) = reference.strip_prefix("env:") {
        let name = strip(rest);
        if name.is_empty() {
            return raw.to_owned();
        }
        name
    } else if let Some((source, _)) = reference.split_once(':')
        && is_secret_source(source)
    {
        warn_config(&format!(
            "Config ref {} uses source {} which is not resolvable in config.yaml — external secret sources inject env vars at startup, so reference the variable as ${{env:NAME}} instead",
            str_repr(raw),
            str_repr(source),
        ));
        return raw.to_owned();
    } else {
        reference
    };
    if !name.is_empty()
        && let Some(value) = variable(name)
    {
        return value;
    }
    if reference.starts_with("env:") {
        warn_config(&format!(
            "Config ref {}: {name} is not set (check ~/.hermes/.env); keeping the literal placeholder",
            str_repr(raw),
        ));
    }
    raw.to_owned()
}

/// Whether a `tracing` subscriber is currently installed (false before `Log::start`).
pub(crate) fn has_log_subscriber() -> bool {
    tracing::dispatcher::get_default(|dispatch| !dispatch.is::<tracing::subscriber::NoSubscriber>())
}

/// Logs a `hermes_cli.config` warning, falling back to a bare `stderr` line when no tracing
/// subscriber is installed yet (matching Python's `logging.lastResort` before `setup_logging`).
pub(crate) fn warn_config(message: &str) {
    if has_log_subscriber() {
        warn!(target: "hermes_cli.config", "{message}");
    } else {
        writeln!(io::stderr(), "{message}").ok();
    }
}

/// True for a `SecretRef` source prefix matching `^[a-z][a-z0-9_-]*`.
fn is_secret_source(source: &str) -> bool {
    source
        .as_bytes()
        .first()
        .is_some_and(u8::is_ascii_lowercase)
        && source.bytes().all(|byte| {
            byte.is_ascii_lowercase() || byte.is_ascii_digit() || matches!(byte, b'_' | b'-')
        })
}

/// Collects every env-sourced `${NAME}` / `${env:NAME}` variable name referenced in `value`.
/// Mirrors `_env_ref_snapshot` in `hermes_cli/config.py` so cached expanded configs invalidate
/// when any referenced process or `.env` variable changes.
pub(crate) fn collect_env_ref_names(value: &Yaml, names: &mut BTreeSet<String>) {
    match value {
        Yaml::Text(text) if text.contains("${") => {
            for captures in ENV_REF.captures_iter(text) {
                let reference = strip(&captures[1]);
                let name = if let Some(rest) = reference.strip_prefix("env:") {
                    strip(rest)
                } else if let Some((source, _)) = reference.split_once(':')
                    && is_secret_source(source)
                {
                    continue;
                } else {
                    reference
                };
                if !name.is_empty() {
                    names.insert(name.to_owned());
                }
            }
        }
        Yaml::List(items) => {
            for item in items {
                collect_env_ref_names(item, names);
            }
        }
        Yaml::Map(pairs) => {
            for (_, value) in pairs {
                collect_env_ref_names(value, names);
            }
        }
        _ => {}
    }
}

/// Applies `expand` to every string value in a `Yaml` tree (leaving map keys and non-strings untouched).
#[must_use]
pub fn expand_texts(value: &Yaml, expand: &impl Fn(String) -> String) -> Yaml {
    match value {
        Yaml::Text(text) => Yaml::Text(expand(text.clone())),
        Yaml::List(items) => Yaml::List(
            items
                .iter()
                .map(|item| expand_texts(item, expand))
                .collect(),
        ),
        Yaml::Map(pairs) => Yaml::Map(
            pairs
                .iter()
                .map(|(key, value)| (key.clone(), expand_texts(value, expand)))
                .collect(),
        ),
        other => other.clone(),
    }
}

/// Recursively expands `${NAME}` and `${env:NAME}` in every string value of a JSON `Value` tree.
pub fn expand_json(value: &mut Value, variable: &impl Fn(&str) -> Option<String>) {
    match value {
        Value::String(text) => {
            if text.contains("${") {
                *text = expand_variables(text, variable);
            }
        }
        Value::Array(items) => {
            for item in items {
                expand_json(item, variable);
            }
        }
        Value::Object(entries) => {
            for value in entries.values_mut() {
                expand_json(value, variable);
            }
        }
        _ => {}
    }
}
