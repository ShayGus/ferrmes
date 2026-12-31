//! The parts of `config.yaml`, the settings of an administrator and the older `gateway.json` that say how a chat app is
//! set up. Each reader puts them together in the order of Hermes.
//!
//! Ported from `gateway/config_loader.py` of Hermes Agent v1.0.8 (MIT, see test-kit/HERMES-LICENSE).
use std::{collections::BTreeMap, fs, io, path::Path};

use ferrmes_yaml::{YamlError, granit_parser::ErrorKind, safe_load};
use serde_json::Value;
use tracing::warn;

use crate::python::{json_type, os_error, str_repr, strip, utf8_error};

fn optional(path: &Path) -> Result<Option<String>, String> {
    let bytes = match fs::read(path) {
        Ok(bytes) => bytes,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(error) => {
            return Err(error.raw_os_error().map_or_else(
                || error.to_string(),
                |n| format!("{}: {}", os_error(n), str_repr(&path.to_string_lossy())),
            ));
        }
    };
    let bytes = bytes.strip_prefix(b"\xef\xbb\xbf").unwrap_or(&bytes);
    let text = std::str::from_utf8(bytes).map_err(|e| utf8_error(bytes, e))?;
    Ok(Some(text.replace("\r\n", "\n").replace('\r', "\n")))
}

/// The older settings. A file that cannot be read counts as no file.
#[must_use]
pub fn legacy_settings(home: &Path) -> Value {
    let path = home.join("gateway.json");
    let loaded = optional(&path).and_then(|file| {
        file.as_deref()
            .map(crate::web_client::json::parse)
            .transpose()
    });
    match loaded {
        Ok(None) => Value::Null,
        Ok(Some(data)) => {
            tracing::info!(target:"gateway.config","Loaded legacy {} — consider moving settings to config.yaml", path.display());
            data
        }
        Err(error) => {
            warn!(target:"gateway.config","Failed to load {}: {error}", path.display());
            Value::Null
        }
    }
}

fn yaml_error(text: &str, error: &YamlError) -> String {
    if let YamlError::Syntax(parser) = error
        && matches!(
            parser.kind(),
            ErrorKind::UnclosedFlowCollection { .. }
                | ErrorKind::UnexpectedEofFlowSequence
                | ErrorKind::UnexpectedEofFlowMapping
        )
        && text.trim_end().ends_with(['[', '{', ','])
    {
        let mut lines = text.split('\n');
        let last = lines.next_back().unwrap_or_default();
        let line = lines.count() + 1;
        let column = last.chars().count() + 1;
        let marker = " ".repeat(column - 1);
        return format!(
            "while parsing a flow node\nexpected the node content, but found '<stream end>'\n  \
             in \"<unicode string>\", line {line}, column {column}:\n    {last}\n    {marker}^ (line: {line})"
        );
    }
    error.to_string()
}

fn layer(path: &Path, values: &BTreeMap<String, String>) -> Result<Value, String> {
    let Some(yaml) = optional(path)? else {
        return Ok(Value::Null);
    };
    let mut parsed = safe_load(&yaml)
        .map_err(|error| yaml_error(&yaml, &error))?
        .to_json();
    if parsed.is_object() {
        expand(&mut parsed, values);
    }
    Ok(parsed)
}

fn managed_layer(dir: Option<&Path>, values: &BTreeMap<String, String>) -> Value {
    let Some(dir) = dir else { return Value::Null };
    let path = dir.join("config.yaml");
    layer(&path, values).unwrap_or_else(|error| {
        warn!(target:"hermes_cli.managed_scope","managed scope: failed to parse {}: {error} — IGNORING this managed file. Admin policy from this file is NOT being applied. Fix and restart.", path.display());
        Value::Null
    })
}

fn validate_blocks(yaml: &Value) -> Result<(), String> {
    fn entries(layer: &Value) -> impl Iterator<Item = (&String, &Value)> {
        layer.as_object().into_iter().flatten()
    }
    let gateway = &yaml["gateway"];
    for (_, block) in entries(&gateway["platforms"])
        .chain(entries(&yaml["platforms"]))
        .chain(entries(gateway).filter(|(name, _)| crate::Platform::from_name(name).is_some()))
    {
        if let Some(extra) = block.get("extra").filter(|extra| !extra.is_object()) {
            return Err(format!("'{}' object is not a mapping", json_type(extra)));
        }
    }
    Ok(())
}

/// `config.yaml` with the settings of the administrator over it, and those settings alone.
///
/// # Errors
/// The text of the first mistake that keeps a gateway from using `config.yaml`.
pub fn yaml_layers(
    home: &Path,
    managed_dir: Option<&Path>,
    values: &BTreeMap<String, String>,
) -> Result<(Value, Value), String> {
    let mut yaml = layer(&home.join("config.yaml"), values)?;
    let overlay = managed_layer(managed_dir, values);
    if overlay.is_object() {
        crate::python::overlay(&mut yaml, &overlay);
    }
    validate_blocks(&yaml)?;
    // Hermes reads the managed document again to identify administrator
    // overrides across layouts. Neither pass expands a merged value.
    Ok((yaml, managed_layer(managed_dir, values)))
}

/// Says that the gateway goes on without `config.yaml`.
pub fn warn_unusable_yaml(home: &Path, error: &str) {
    warn!(target:"gateway.config","Failed to process config.yaml — falling back to .env / gateway.json values. Check {} for syntax errors. Error: {error}", home.join("config.yaml").display());
}

fn substitute(raw: &str, reference: &str, values: &BTreeMap<String, String>) -> String {
    let reference = strip(reference);
    let name = if let Some(name) = reference.strip_prefix("env:") {
        let name = strip(name);
        if name.is_empty() {
            return raw.to_owned();
        }
        name
    } else if let Some((source, _)) = reference.split_once(':')
        && source
            .as_bytes()
            .first()
            .is_some_and(u8::is_ascii_lowercase)
        && source
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'_' | b'-'))
    {
        warn!(target:"hermes_cli.config","Config ref {} uses source {} which is not resolvable in config.yaml — external secret sources inject env vars at startup, so reference the variable as ${{env:NAME}} instead", str_repr(raw), str_repr(source));
        return raw.to_owned();
    } else {
        reference
    };
    values.get(name).cloned().unwrap_or_else(|| {
        if reference.starts_with("env:") {
            warn!(target:"hermes_cli.config","Config ref {}: {name} is not set (check ~/.hermes/.env); keeping the literal placeholder", str_repr(raw));
        }
        raw.to_owned()
    })
}

#[expect(
    clippy::expect_used,
    reason = "static expression exercised by the setup configuration test"
)]
fn expand(value: &mut Value, values: &BTreeMap<String, String>) {
    static REF: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| {
        regex::Regex::new(r"\$\{([^}]+)\}").expect("environment reference pattern")
    });
    match value {
        Value::String(s) => {
            *s = REF
                .replace_all(s, |m: &regex::Captures<'_>| {
                    substitute(&m[0], &m[1], values)
                })
                .into_owned();
        }
        Value::Array(a) => a.iter_mut().for_each(|v| expand(v, values)),
        Value::Object(o) => o.values_mut().for_each(|v| expand(v, values)),
        _ => {}
    }
}
