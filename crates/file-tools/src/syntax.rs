//! Checks the text of a file by the rules of its language (`LINTERS_INPROC`).
//!
//! The errors are those of Python and of its YAML reader, word for word. So the Python inside ferrmes checks Python, YAML
//! and TOML. JSON needs no Python.

use ferrmes_types::{Json, JsonError};
use pyo3::{
    PyResult, Python,
    types::{PyAnyMethods, PyBytes},
};

use crate::{
    python::{decode, encode},
    script::Script,
};

/// What a check found.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Syntax {
    Good,
    Bad(String),
    /// The check cannot run: this process has no Python, or its YAML reader is missing.
    Unknown,
}

pub(crate) fn has_check(extension: &str) -> bool {
    matches!(extension, ".py" | ".json" | ".yaml" | ".yml" | ".toml")
}

/// `_FAIL_CLOSED_INPROC_EXTS`: a bad text never becomes such a file. Python is not here, because tests write any text to
/// a file with that name.
pub(crate) fn must_be_good(extension: &str) -> bool {
    has_check(extension) && extension != ".py"
}

/// Checks a text in the form of [`decode`]. `extension` is one of [`has_check`].
pub(crate) fn check(extension: &str, content: &str) -> Syntax {
    if extension == ".json" {
        return match Json::parse(content) {
            Ok(_) => Syntax::Good,
            Err(JsonError::Syntax {
                what, line, column, ..
            }) => Syntax::Bad(format!(
                "JSONDecodeError: {what} (line {line}, column {column})"
            )),
            Err(error) => Syntax::Bad(format!("ValueError: {error}")),
        };
    }
    match Python::try_attach(|python| ask_python(python, extension, &encode(content))) {
        None => Syntax::Unknown,
        Some(Ok(None)) => Syntax::Good,
        Some(Ok(Some(error))) if error == b"__SKIP__" => Syntax::Unknown,
        Some(Ok(Some(error))) => Syntax::Bad(decode(&error)),
        Some(Err(error)) => {
            tracing::warn!(%error, "the syntax check did not run");
            Syntax::Unknown
        }
    }
}

fn ask_python(python: Python<'_>, extension: &str, content: &[u8]) -> PyResult<Option<Vec<u8>>> {
    static CHECKS: Script = Script::new(c"ferrmes_file_checks", include_str!("checks.py"));
    CHECKS
        .module(python)?
        .getattr("check")?
        .call1((extension, PyBytes::new(python, content)))?
        .extract()
}

/// `_json_nonstandard_constant`: the first `NaN` or `Infinity` of a text that is JSON in all other ways. Python reads
/// them, and most other programs do not.
pub(crate) fn json_constant(content: &str) -> Option<&'static str> {
    let content = content.strip_prefix('\u{feff}').unwrap_or(content);
    if !content.contains("NaN") && !content.contains("Infinity") || Json::parse(content).is_err() {
        return None;
    }
    let mut rest = content;
    // Outside of strings, the text has these letters only in the constants.
    while let Some(at) = rest.find(['"', 'N', 'I']) {
        if let Some(string) = rest[at..].strip_prefix('"') {
            let mut is_escaped = false;
            let end = string.find(|ch| {
                let ends = ch == '"' && !is_escaped;
                is_escaped = ch == '\\' && !is_escaped;
                ends
            })?;
            rest = &string[end + 1..];
        } else if rest[at..].starts_with('N') {
            return Some("NaN");
        } else {
            return Some(if rest[..at].ends_with('-') {
                "-Infinity"
            } else {
                "Infinity"
            });
        }
    }
    None
}
