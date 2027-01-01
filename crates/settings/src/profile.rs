//! Layered `config.yaml` reading for chat platforms (user file + administrator overlay + `${NAME}` expansion).
//!
//! Ported from `gateway/config_loader.py` of Hermes Agent v1.0.8 (MIT, see `test-kit/HERMES-LICENSE`).

use std::{collections::BTreeMap, fs, io, path::Path};

use ferrmes_yaml::{YamlError, granit_parser::ErrorKind, safe_load};
use serde_json::Value;
use tracing::warn;

use crate::{
    expand::expand_json,
    managed::overlay_json,
    python::{PythonError, SettingsError, json_type, os_error_class, utf8_error},
};

/// Reads an optional UTF-8 file, stripping a leading UTF-8 BOM and normalizing line endings.
///
/// # Errors
///
/// Returns the `OSError` or `UnicodeDecodeError` of Python when the file exists but cannot be read or
/// decoded as UTF-8.
pub fn read_optional_utf8(path: &Path) -> Result<Option<String>, SettingsError> {
    let bytes = match fs::read(path) {
        Ok(bytes) => bytes,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(error) => {
            return Err(SettingsError::new(
                os_error_class(&error),
                PythonError(&error, path).to_string(),
            ));
        }
    };
    let bytes = bytes.strip_prefix(b"\xef\xbb\xbf").unwrap_or(&bytes);
    let text = std::str::from_utf8(bytes)
        .map_err(|error| SettingsError::new("UnicodeDecodeError", utf8_error(bytes, error)))?;
    Ok(Some(text.replace("\r\n", "\n").replace('\r', "\n")))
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

fn layer(path: &Path, values: &BTreeMap<String, String>) -> Result<Value, SettingsError> {
    let Some(yaml) = read_optional_utf8(path)? else {
        return Ok(Value::Null);
    };
    let mut parsed = safe_load(&yaml)
        .map_err(|error| SettingsError::new(error.class(), yaml_error(&yaml, &error)))?
        .to_json();
    if parsed.is_object() {
        expand_json(&mut parsed, &|name| values.get(name).cloned());
    }
    Ok(parsed)
}

fn managed_layer(dir: Option<&Path>, values: &BTreeMap<String, String>) -> Value {
    let Some(dir) = dir else {
        return Value::Null;
    };
    let path = dir.join("config.yaml");
    layer(&path, values).unwrap_or_else(|error| {
        warn!(
            target: "hermes_cli.managed_scope",
            "managed scope: failed to parse {}: {error} — IGNORING this managed file. Admin policy from this file is NOT being applied. Fix and restart.",
            path.display(),
        );
        Value::Null
    })
}

fn validate_blocks(yaml: &Value, is_platform: impl Fn(&str) -> bool) -> Result<(), SettingsError> {
    fn entries(layer: &Value) -> impl Iterator<Item = (&String, &Value)> {
        layer.as_object().into_iter().flatten()
    }
    let gateway = &yaml["gateway"];
    for (_, block) in entries(&gateway["platforms"])
        .chain(entries(&yaml["platforms"]))
        .chain(entries(gateway).filter(|(name, _)| is_platform(name)))
    {
        if let Some(extra) = block.get("extra").filter(|extra| !extra.is_object()) {
            return Err(SettingsError::new(
                "TypeError",
                format!("'{}' object is not a mapping", json_type(extra)),
            ));
        }
    }
    Ok(())
}

/// Reads `<home>/config.yaml` with the administrator overlay on top, and the administrator layer alone.
///
/// # Errors
///
/// Returns the first error that keeps a gateway or channel from using `config.yaml`.
pub fn yaml_layers(
    home: &Path,
    managed_dir: Option<&Path>,
    values: &BTreeMap<String, String>,
    is_platform: impl Fn(&str) -> bool,
) -> Result<(Value, Value), SettingsError> {
    let mut yaml = layer(&home.join("config.yaml"), values)?;
    let overlay = managed_layer(managed_dir, values);
    if overlay.is_object() {
        overlay_json(&mut yaml, &overlay);
    }
    validate_blocks(&yaml, is_platform)?;
    // Hermes reads the managed document again to identify administrator
    // overrides across layouts. Neither pass expands a merged value.
    Ok((yaml, managed_layer(managed_dir, values)))
}

/// Logs that the gateway continues without `config.yaml`.
pub fn warn_unusable_yaml(home: &Path, error: &SettingsError) {
    warn!(
        target: "gateway.config",
        "Failed to process config.yaml — falling back to .env / gateway.json values. Check {} for syntax errors. Error: {error}",
        home.join("config.yaml").display(),
    );
}
